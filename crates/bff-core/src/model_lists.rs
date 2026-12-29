//! The models each provider says it offers right now, so a new one shows in the picker without an app update. Codex and
//! Claude Code are asked through their own programs, and a provider with a saved key is asked for its model list. None
//! of these asks runs a model or costs anything. The lists are kept on this Mac, names and effort levels only, and a
//! name that does not look like a model name is dropped, because it is later passed to a program or put in an address.

use crate::apiroute::Provider;
use crate::route::Listed;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

pub const FILE: &str = "provider-models.json";

/// Whose account the person's own tool runs on, as the tool itself says. Its sign-in is never read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SignIn {
    /// The person's subscription: steps can run.
    Plan,
    SignedOut,
    /// An API key or another provider's account. SproutCrew runs no step on it, because it could be charged.
    NotAPlan,
    /// The tool did not say in time.
    Unknown,
}

/// What a tool on this Mac says about itself: its sign-in, and the models it offers (none when it did not say).
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub sign_in: SignIn,
    pub models: Vec<Listed>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteList {
    pub fetched_at: u64,
    pub models: Vec<Listed>,
}

/// The saved lists by route.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Saved(pub BTreeMap<String, RouteList>);

impl Saved {
    /// The saved lists, or none when the file is missing or damaged.
    pub fn load(dir: &Path) -> Saved {
        std::fs::read(dir.join(FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn store(&self, dir: &Path) -> Result<(), String> {
        let tmp = dir.join(format!("{FILE}.tmp"));
        let body = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, dir.join(FILE)).map_err(|e| e.to_string())
    }

    /// Keeps a fresh list and says whether it differs from the last one. An empty list never replaces a good one.
    pub fn put(&mut self, route: &str, models: Vec<Listed>, now: u64) -> bool {
        if models.is_empty() {
            return false;
        }
        let changed = self.0.get(route).is_none_or(|l| l.models != models);
        self.0.insert(
            route.to_string(),
            RouteList {
                fetched_at: now,
                models,
            },
        );
        changed
    }

    /// Whether the route's list is missing or over a day old.
    pub fn stale(&self, route: &str, now: u64) -> bool {
        self.0
            .get(route)
            .is_none_or(|l| now.saturating_sub(l.fetched_at) > crate::catalog::MAX_AGE_SECS)
    }

    /// Drops the list of every key route that has no settings, or whose one price the person set by hand: that price
    /// may not hold for a model that was not there when they set it. Says whether any was dropped.
    pub fn keep_priced(&mut self, cfg: &BTreeMap<String, crate::apiconfig::RouteConfig>) -> bool {
        let before = self.0.len();
        self.0.retain(|r, _| {
            matches!(r.as_str(), "R1" | "R2") || cfg.get(r).is_some_and(|c| c.token_mode)
        });
        self.0.len() != before
    }

    /// Goes back to the built-in list for a route, such as one whose key was removed.
    pub fn forget(&mut self, route: &str) -> bool {
        self.0.remove(route).is_some()
    }

    /// Puts every saved list in use, and the built-in list for each route without one.
    pub fn apply(&self) {
        for route in ROUTES {
            let models = self.0.get(route).map_or(&[][..], |l| &l.models);
            crate::route::set_listed(route, models);
        }
    }
}

/// The routes whose provider is asked: the two plans, and the providers with a key screen. OpenRouter has its own
/// list, with prices ([`crate::catalog`]).
pub const ROUTES: [&str; 6] = ["R1", "R2", "R3", "R5", "R8", "R9"];
const API_EFFORTS: [&str; 3] = ["low", "medium", "high"];

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect()
}

/// Keeps the first entry for each name, and drops names and efforts the app cannot use.
fn tidy(models: impl Iterator<Item = (String, Vec<String>)>) -> Vec<Listed> {
    let mut out: Vec<Listed> = Vec::new();
    for (name, mut efforts) in models {
        efforts.retain(|e| crate::route::known_effort(e));
        if crate::route::plain_name(&name)
            && !efforts.is_empty()
            && !out.iter().any(|m| m.name == name)
        {
            out.push(Listed { name, efforts });
        }
    }
    out
}

/// The `data` of Codex's `model/list` answers, in Codex's order. Models it hides are left out.
pub fn codex(data: &Value) -> Vec<Listed> {
    tidy(
        data.as_array()
            .into_iter()
            .flatten()
            .filter(|m| m["hidden"] != true)
            .filter_map(|m| {
                let efforts = m["supportedReasoningEfforts"]
                    .as_array()?
                    .iter()
                    .filter_map(|e| e["reasoningEffort"].as_str().map(str::to_string))
                    .collect();
                Some((m["model"].as_str()?.to_string(), efforts))
            }),
    )
}

/// The `models` of Claude Code's `initialize` answer. It lists aliases such as `opus`; the full name behind each is
/// kept, so a plan names the model it was approved on even after the alias moves.
pub fn claude_code(models: &Value) -> Vec<Listed> {
    tidy(
        models
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let name = m["resolvedModel"].as_str().or(m["value"].as_str())?;
                Some((name.to_string(), strings(&m["supportedEffortLevels"])))
            })
            .filter(|(name, _)| name.starts_with("claude-")),
    )
}

/// The provider's model list, newest first, keeping the models that can write a step here: text models recent enough
/// to take an effort setting. Dated copies and moving names such as `latest` are left out, since the plain name is
/// listed too.
pub fn api(provider: Provider, list: &Value) -> Vec<Listed> {
    let standard = || API_EFFORTS.map(str::to_string).to_vec();
    let data = |key: &str| list[key].as_array().cloned().unwrap_or_default();
    let newest_first = |mut v: Vec<Value>| {
        v.sort_by_key(|m| std::cmp::Reverse(m["created"].as_u64().unwrap_or(0)));
        v
    };
    match provider {
        // Anthropic gives the newest first, and says which efforts each model takes.
        Provider::Anthropic => tidy(
            data("data")
                .iter()
                .filter(|m| m["lifecycle"].as_str().unwrap_or("active") == "active")
                .filter_map(|m| {
                    let e = &m["capabilities"]["effort"];
                    let efforts = API_EFFORTS
                        .into_iter()
                        .filter(|l| e[l]["supported"] == true)
                        .map(str::to_string)
                        .collect();
                    Some((m["id"].as_str()?.to_string(), efforts))
                }),
        ),
        // Efforts and image or audio output are not in these lists, so the name decides.
        Provider::OpenAi | Provider::Xai => {
            let (family, from) = if provider == Provider::OpenAi {
                ("gpt-", 5)
            } else {
                ("grok-", 4)
            };
            tidy(
                newest_first(data("data"))
                    .iter()
                    .filter(|m| m["shutdown_date"].is_null())
                    .filter_map(|m| m["id"].as_str())
                    .filter(|id| version(id, family).is_some_and(|v| v >= from) && writes_text(id))
                    .map(|id| (id.to_string(), standard())),
            )
        }
        Provider::Gemini => {
            let mut names: Vec<String> = data("models")
                .iter()
                .filter(|m| {
                    strings(&m["supportedGenerationMethods"]).contains(&"generateContent".into())
                })
                .filter_map(|m| {
                    m["name"]
                        .as_str()?
                        .strip_prefix("models/")
                        .map(str::to_string)
                })
                // Google also uses names with no number, which are recent.
                .filter(|id| {
                    id.starts_with("gemini-")
                        && version(id, "gemini-").is_none_or(|v| v >= 3)
                        && writes_text(id)
                })
                .collect();
            names.sort_by(|a, b| b.cmp(a));
            tidy(names.into_iter().map(|n| (n, standard())))
        }
        _ => vec![],
    }
}

/// The main version number after `family`, such as 6 for `gpt-6.1-sol`.
fn version(id: &str, family: &str) -> Option<u64> {
    let rest = id.strip_prefix(family)?;
    rest.split(['.', '-']).next()?.parse().ok()
}

/// Whether a name reads as a plain text model: no word for another kind of output, no moving name, no date or build.
fn writes_text(id: &str) -> bool {
    const OTHER: &[&str] = &[
        "audio",
        "realtime",
        "image",
        "imagine",
        "banana",
        "video",
        "tts",
        "transcribe",
        "live",
        "embedding",
        "robotics",
        "computer",
        "search",
        "codex",
        "chat",
        "instruct",
        "latest",
    ];
    id.split('-').skip(1).all(|w| {
        let digits = w.chars().all(|c| c.is_ascii_digit());
        !OTHER.contains(&w) && !(digits && (w.len() >= 4 || w.starts_with("00")))
    })
}

/// The request that lists a provider's models with the person's key. It costs nothing and sends nothing else.
pub fn request(provider: Provider, secret: &str) -> Option<crate::connector::Request> {
    let bearer = || ("Authorization".to_string(), format!("Bearer {secret}"));
    let (url, headers) = match provider {
        Provider::Anthropic => (
            "https://api.anthropic.com/v1/models?limit=1000",
            vec![
                ("x-api-key".to_string(), secret.to_string()),
                (
                    "anthropic-version".to_string(),
                    crate::apiroute::ANTHROPIC_VERSION.to_string(),
                ),
            ],
        ),
        Provider::OpenAi => ("https://api.openai.com/v1/models", vec![bearer()]),
        Provider::Xai => ("https://api.x.ai/v1/models", vec![bearer()]),
        Provider::Gemini => (
            "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000",
            vec![("x-goog-api-key".to_string(), secret.to_string())],
        ),
        _ => return None,
    };
    Some(crate::connector::Request {
        url: url.to_string(),
        headers,
    })
}

/// Asks one provider for its models. `None` when it could not be reached or refused, so the last list stays.
pub fn fetch(
    provider: Provider,
    secret: &str,
    transport: &mut dyn crate::connector::Transport,
) -> Option<Vec<Listed>> {
    let r = transport.get(&request(provider, secret)?).ok()?;
    let list = (r.status == 200).then(|| serde_json::from_str::<Value>(&r.body).ok())??;
    Some(api(provider, &list)).filter(|l| !l.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn names(l: &[Listed]) -> Vec<&str> {
        l.iter().map(|m| m.name.as_str()).collect()
    }

    #[test]
    fn a_route_priced_by_hand_or_without_settings_gives_up_its_saved_list() {
        let one = |n: &str| {
            vec![Listed {
                name: n.into(),
                efforts: vec!["low".into()],
            }]
        };
        let mut s = Saved::default();
        for r in ["R1", "R3", "R5"] {
            s.put(r, one("gpt-7-sol"), 5);
        }
        let mut cfg = crate::apiconfig::parse(
            &serde_json::from_str(&crate::apiconfig::with_key_defaults(None, "R3").unwrap())
                .unwrap(),
        )
        .unwrap();
        let mut by_hand = cfg["R3"].clone();
        by_hand.token_mode = false;
        cfg.insert("R5".into(), by_hand);
        assert!(s.keep_priced(&cfg));
        assert_eq!(
            s.0.keys().collect::<Vec<_>>(),
            ["R1", "R3"],
            "a plan has no price"
        );
        assert!(!s.keep_priced(&cfg), "nothing more to give up");
    }

    #[test]
    fn codex_lists_its_visible_models_with_the_efforts_the_app_knows() {
        // The shape `model/list` gives in codex-cli 0.179 (`app-server generate-json-schema`).
        let e = |l: &[&str]| -> Vec<Value> {
            l.iter()
                .map(|x| json!({"reasoningEffort": x, "description": ""}))
                .collect()
        };
        let got = codex(&json!([
            {"id": "gpt-6.3-astra", "model": "gpt-6.3-astra", "hidden": false,
             "supportedReasoningEfforts": e(&["low", "medium", "high", "ultra", "persistent"])},
            {"id": "gpt-6-luna", "model": "gpt-6-luna", "hidden": false,
             "supportedReasoningEfforts": e(&["low", "medium"])},
            {"id": "gpt-reserve", "model": "gpt-reserve", "hidden": true,
             "supportedReasoningEfforts": e(&["low"])},
            {"id": "--config", "model": "--config", "hidden": false,
             "supportedReasoningEfforts": e(&["low"])},
            {"id": "gpt-7-none", "model": "gpt-7-none", "hidden": false,
             "supportedReasoningEfforts": []}
        ]));
        assert_eq!(names(&got), ["gpt-6.3-astra", "gpt-6-luna"]);
        assert_eq!(got[0].efforts, ["low", "medium", "high", "ultra"]);
        assert!(codex(&Value::Null).is_empty());
    }

    #[test]
    fn claude_code_lists_each_model_once_by_its_full_name() {
        // The shape the `initialize` answer gave in Claude Code 2.1.346 on December 29, 2026.
        let e = json!(["low", "medium", "high", "xhigh", "max"]);
        let got = claude_code(&json!([
            {"value": "default", "resolvedModel": "claude-opus-5-5", "supportedEffortLevels": e},
            {"value": "opus", "resolvedModel": "claude-opus-5-5", "supportedEffortLevels": e},
            {"value": "opus[1m]", "resolvedModel": "claude-opus-5-5[1m]", "supportedEffortLevels": e},
            {"value": "fable", "resolvedModel": "claude-fable-5-2", "supportedEffortLevels": e},
            {"value": "claude-sonnet-5-6", "supportedEffortLevels": e},
            {"value": "haiku"},
            {"value": "other", "resolvedModel": "someone-else-1", "supportedEffortLevels": e}
        ]));
        assert_eq!(
            names(&got),
            ["claude-opus-5-5", "claude-fable-5-2", "claude-sonnet-5-6"]
        );
        assert_eq!(got[0].efforts, ["low", "medium", "high", "xhigh", "max"]);
    }

    #[test]
    fn anthropic_lists_models_in_service_that_take_an_effort() {
        let m = |id: &str, life: &str, effort: bool| {
            json!({"id": id, "lifecycle": life, "capabilities": {"effort": {"supported": effort,
                "low": {"supported": effort}, "medium": {"supported": effort}, "high": {"supported": effort}}}})
        };
        let got = api(
            Provider::Anthropic,
            &json!({"data": [m("claude-opus-5-6", "active", true), m("claude-haiku-3-5", "active", false),
                m("claude-opus-4-5", "deprecated", true), {"id": "claude-odd-1"}]}),
        );
        assert_eq!(names(&got), ["claude-opus-5-6"]);
        assert_eq!(got[0].efforts, ["low", "medium", "high"]);
    }

    #[test]
    fn openai_lists_newest_first_and_leaves_out_what_cannot_write_a_step() {
        let m = |id: &str, at: u64| json!({"id": id, "created": at, "shutdown_date": null});
        let mut gone = m("gpt-5.9-sol", 90);
        gone["shutdown_date"] = json!("2027-01-15");
        let got = api(
            Provider::OpenAi,
            &json!({"data": [m("gpt-6-luna", 10), m("gpt-6.3-astra", 30), m("gpt-4o", 5), m("gpt-3.5-turbo", 1),
                m("gpt-6-audio", 40), m("gpt-realtime-2", 41), m("gpt-image-3", 42), m("text-embedding-4", 43),
                m("gpt-6.3-astra-2026-12-12", 31), m("gpt-6-chat-latest", 32), m("gpt-6.2-sol", 20), gone]}),
        );
        assert_eq!(names(&got), ["gpt-6.3-astra", "gpt-6.2-sol", "gpt-6-luna"]);
        assert_eq!(got[0].efforts, ["low", "medium", "high"]);
    }

    #[test]
    fn gemini_and_grok_list_their_text_models() {
        let g = |n: &str, how: &str| json!({"name": n, "supportedGenerationMethods": [how]});
        let got = api(
            Provider::Gemini,
            &json!({"models": [g("models/gemini-3.8-flash", "generateContent"), g("models/gemini-4-neon", "generateContent"),
                g("models/gemini-4-flash-image", "generateContent"), g("models/gemini-embedding-2", "embedContent"),
                g("models/gemini-2.5-pro", "generateContent"), g("models/gemini-flash-latest", "generateContent"),
                g("models/gemini-3.8-flash-001", "generateContent"), g("models/../secrets", "generateContent")]}),
        );
        assert_eq!(names(&got), ["gemini-4-neon", "gemini-3.8-flash"]);
        let x = |id: &str, at: u64| json!({"id": id, "created": at});
        let got = api(
            Provider::Xai,
            &json!({"data": [x("grok-4.7", 5), x("grok-imagine-image", 9), x("grok-420-reasoning", 7), x("grok-3", 1), x("latest", 8)]}),
        );
        assert_eq!(names(&got), ["grok-420-reasoning", "grok-4.7"]);
        assert!(api(Provider::OpenRouter, &json!({"data": [x("a/b", 1)]})).is_empty());
    }

    #[test]
    fn a_provider_is_asked_at_its_own_address_and_a_refusal_changes_nothing() {
        struct Says(u16, &'static str, Vec<String>);
        impl crate::connector::Transport for Says {
            fn get(
                &mut self,
                r: &crate::connector::Request,
            ) -> Result<crate::connector::Response, crate::connector::TransportError> {
                self.2.push(r.url.clone());
                assert!(!r.url.contains("k-1"), "the key is never in the address");
                Ok(crate::connector::Response {
                    status: self.0,
                    body: self.1.into(),
                })
            }
        }
        for p in [
            Provider::Anthropic,
            Provider::OpenAi,
            Provider::Xai,
            Provider::Gemini,
        ] {
            let mut t = Says(401, r#"{"data": []}"#, vec![]);
            assert_eq!(fetch(p, "k-1", &mut t), None);
            assert!(
                t.2[0].starts_with(&format!("https://{}/", p.host())),
                "{:?}",
                t.2
            );
        }
        let mut ok = Says(
            200,
            r#"{"data": [{"id": "gpt-7-sol", "created": 1}]}"#,
            vec![],
        );
        let got = fetch(Provider::OpenAi, "k-1", &mut ok).unwrap();
        assert_eq!(names(&got), ["gpt-7-sol"]);
        assert_eq!(fetch(Provider::OpenRouter, "k-1", &mut ok), None);
    }

    #[test]
    fn a_list_is_kept_put_to_use_and_never_replaced_by_an_empty_one() {
        let dir = std::env::temp_dir().join(format!("provider-models-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(Saved::load(&dir), Saved::default());
        let one = |n: &str| {
            vec![Listed {
                name: n.into(),
                efforts: vec!["low".into()],
            }]
        };
        let mut s = Saved::default();
        assert!(s.put("R5", one("gpt-7-sol"), 100));
        assert!(!s.put("R5", vec![], 200), "an empty answer changes nothing");
        assert!(
            !s.put("R5", one("gpt-7-sol"), 300),
            "the same list is not news"
        );
        assert_eq!(s.0["R5"].fetched_at, 300);
        assert!(!s.stale("R5", 300 + 24 * 3600) && s.stale("R5", 301 + 24 * 3600));
        assert!(s.stale("R3", 0), "a route never asked is due");
        s.store(&dir).unwrap();
        assert_eq!(Saved::load(&dir), s);
        Saved::load(&dir).apply();
        assert_eq!(crate::route::models_for("R5"), vec!["gpt-7-sol"]);
        s.forget("R5");
        s.apply();
        assert_eq!(
            crate::route::models_for("R5"),
            vec!["gpt-6.1-terra", "gpt-6-luna"]
        );
        std::fs::write(dir.join(FILE), b"{nope").unwrap();
        assert_eq!(Saved::load(&dir), Saved::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
