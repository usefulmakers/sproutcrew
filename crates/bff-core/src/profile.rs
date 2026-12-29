//! What the app knows about a model before it runs: who made it, which host its requests go to, and what pays
//! for it. These facts are worked out here, in the core, from the route and the model name, so no screen can
//! state them differently. A second check counts as independent by the model's maker, never by the route: two
//! models reached through one gateway can have different makers, and one maker can be reached on two routes.
//!
//! A route paid for by a provider's subscription is blocked: none is offered today, and [`blocked`] names each.

use crate::apiconfig::RouteConfig;
use crate::apiroute::Provider;
use crate::plan::{Assignment, Plan};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What pays for a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Funding {
    /// The person's own API key, billed by the provider or the gateway.
    Api,
    /// A provider's subscription allowance. Blocked: see [`blocked`].
    Plan,
    /// A service on this Mac, at `localhost` or `127.0.0.1`. Nothing is billed.
    Local,
    /// The person's own service at another address. Its billing is not known here.
    OwnService,
}

/// A model on a route, with what an approval binds about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub route: String,
    pub model: String,
    /// A short key for the maker, such as `anthropic` or `meta`. Empty when the name does not say.
    pub maker: String,
    /// The maker's name as shown to a person. Empty when the maker is not known.
    pub maker_name: String,
    /// The host the request is sent to. For OpenRouter this is the gateway; it chooses the inference host.
    pub host: String,
    pub funding: Funding,
}

/// Makers by the first part of an OpenRouter model id, then by family name for ids without one.
const MAKERS: &[(&str, &str, &str)] = &[
    // (key, shown name, OpenRouter prefix)
    ("anthropic", "Anthropic", "anthropic"),
    ("openai", "OpenAI", "openai"),
    ("google", "Google", "google"),
    ("xai", "xAI", "x-ai"),
    ("mistral", "Mistral AI", "mistralai"),
    ("meta", "Meta", "meta-llama"),
    ("deepseek", "DeepSeek", "deepseek"),
    ("alibaba", "Alibaba", "qwen"),
    ("zai", "Z.ai", "z-ai"),
    ("minimax", "MiniMax", "minimax"),
    ("moonshot", "Moonshot AI", "moonshotai"),
];

/// Family names that say who made a model when its id has no maker in front, as on a person's own service.
const FAMILIES: &[(&str, &str)] = &[
    ("claude", "anthropic"),
    ("gpt", "openai"),
    ("gemini", "google"),
    ("gemma", "google"),
    ("grok", "xai"),
    ("mistral", "mistral"),
    ("mixtral", "mistral"),
    ("ministral", "mistral"),
    ("llama", "meta"),
    ("deepseek", "deepseek"),
    ("qwen", "alibaba"),
    ("glm", "zai"),
    ("minimax", "minimax"),
    ("kimi", "moonshot"),
];

fn shown(key: &str) -> String {
    MAKERS
        .iter()
        .find(|m| m.0 == key)
        .map(|m| m.1.to_string())
        .unwrap_or_else(|| {
            let mut c = key.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
}

/// The maker's key for a model on a route, or an empty string when nothing says who made it. OpenRouter's own
/// routers (`openrouter/...`) pick a model per request, so they have no maker.
pub fn maker(route: &str, model: &str) -> String {
    let by_family = |name: &str| {
        let n = name.to_ascii_lowercase();
        FAMILIES
            .iter()
            .find(|(f, _)| n.contains(f))
            .map(|(_, k)| k.to_string())
            .unwrap_or_default()
    };
    match route {
        "R1" | "R5" => "openai".into(),
        "R2" | "R3" => "anthropic".into(),
        "R8" => "xai".into(),
        "R9" => "google".into(),
        "R10" => "deepseek".into(),
        "R11" => "moonshot".into(),
        "R12" => match model.split_once('/') {
            Some(("openrouter", _)) | None => String::new(),
            Some((prefix, _)) => MAKERS
                .iter()
                .find(|m| m.2 == prefix)
                .map(|m| m.0.to_string())
                .unwrap_or_else(|| prefix.to_string()),
        },
        "R13" => by_family(model.rsplit('/').next().unwrap_or(model)),
        _ => String::new(),
    }
}

/// Whether this run may start a provider's own signed-in command-line tool. Off unless the app shell turns it on,
/// which every build of the app does since 2.3.0; tests keep it off unless they say otherwise.
static BRIDGE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turns the bridge on or off for this run of the app.
pub fn set_bridge(on: bool) {
    BRIDGE.store(on, std::sync::atomic::Ordering::SeqCst);
}

pub fn bridge() -> bool {
    BRIDGE.load(std::sync::atomic::Ordering::SeqCst)
}

/// Why a route cannot run, or `None` when it can. Checked by the core before anything is dispatched.
pub fn blocked(route: &str) -> Option<&'static str> {
    blocked_with(route, bridge())
}

/// [`blocked`] for a stated build. A plan route runs only where the bridge is on.
pub fn blocked_with(route: &str, bridge: bool) -> Option<&'static str> {
    if bridge {
        return None;
    }
    match route {
        "R1" => Some("The ChatGPT plan connection is not available. Use an OpenAI API key, OpenRouter or a local model."),
        "R2" => Some("The Claude plan connection is not available. Use an Anthropic API key, OpenRouter or a local model."),
        _ => None,
    }
}

/// The first blocked route a plan would send to, as the reason to show. The app's entry points refuse to approve
/// or run such a plan; the engines for those routes also refuse on their own (`engine::SubscriptionUnavailable`).
pub fn blocked_in(plan: &Plan) -> Option<&'static str> {
    plan.team
        .iter()
        .map(|a| a.route.as_str())
        .chain(plan.fallbacks.iter().map(|f| f.route.as_str()))
        .chain(
            plan.stages
                .iter()
                .filter_map(|s| s.uses.as_ref().map(|u| u.route.as_str())),
        )
        .find_map(blocked)
}

/// The facts for one model on one route. `cfg` gives the address of the person's own service.
pub fn profile(route: &str, model: &str, cfg: &BTreeMap<String, RouteConfig>) -> Profile {
    let key = maker(route, model);
    let (host, funding) = match route {
        "R1" => ("chatgpt.com".to_string(), Funding::Plan),
        "R2" => ("claude.ai".to_string(), Funding::Plan),
        "R13" => {
            let address = cfg
                .get("R13")
                .and_then(|c| c.base_url.as_deref())
                .and_then(|u| crate::custom_ai::check_address(u).ok());
            match address {
                // A local app can pass a request on to its maker's cloud, and such models say so in their name.
                Some(a) if a.local && !model.to_ascii_lowercase().contains("cloud") => {
                    (a.authority, Funding::Local)
                }
                Some(a) => (a.authority, Funding::OwnService),
                None => (String::new(), Funding::OwnService),
            }
        }
        r => (
            Provider::for_route(r)
                .map(|p| p.host().to_string())
                .unwrap_or_default(),
            Funding::Api,
        ),
    };
    Profile {
        route: route.into(),
        model: model.into(),
        maker_name: if key.is_empty() {
            String::new()
        } else {
            shown(&key)
        },
        maker: key,
        host,
        funding,
    }
}

/// Whether the plan's second check comes from a different maker than the writing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "maker", rename_all = "snake_case")]
pub enum Independence {
    /// Every checking model is made by a company that made none of the writing models.
    Independent,
    /// A checking model shares this maker with a writing model, or with a writing role's approved stand-in.
    SameMaker(String),
    /// A model's maker is not known, so independence is not established.
    Unknown,
    /// The plan has no checking step.
    NoCheck,
}

/// Each step's model, with its role: the step's own choice, or its role's.
fn hands(plan: &Plan) -> Vec<(&str, &str, &str)> {
    plan.stages
        .iter()
        .filter_map(|s| {
            let a = plan.team.iter().find(|a| a.role == s.owner_role)?;
            Some(match &s.uses {
                Some(u) => (s.owner_role.as_str(), u.route.as_str(), u.model.as_str()),
                None => (s.owner_role.as_str(), a.route.as_str(), a.model.as_str()),
            })
        })
        .collect()
}

/// Judged by maker. A writing role's approved stand-in counts as a writer, because it may write.
pub fn independence(plan: &Plan) -> Independence {
    let hands = hands(plan);
    let checking: Vec<String> = hands
        .iter()
        .filter(|h| crate::workflows::checks(h.0))
        .map(|h| maker(h.1, h.2))
        .collect();
    if checking.is_empty() {
        return Independence::NoCheck;
    }
    let mut writing: Vec<String> = hands
        .iter()
        .filter(|h| !crate::workflows::checks(h.0))
        .map(|h| maker(h.1, h.2))
        .collect();
    writing.extend(
        plan.fallbacks
            .iter()
            .filter(|f| !crate::workflows::checks(&f.role))
            .map(|f| maker(&f.route, &f.model)),
    );
    if let Some(same) = checking
        .iter()
        .find(|c| !c.is_empty() && writing.contains(c))
    {
        return Independence::SameMaker(shown(same));
    }
    if checking.iter().chain(writing.iter()).any(String::is_empty) {
        return Independence::Unknown;
    }
    Independence::Independent
}

/// A writer and a reviewer chosen before any plan exists, as the crew picker shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pair {
    pub writer: Profile,
    pub reviewer: Profile,
    pub independence: Independence,
    /// Why this pair cannot be approved or run, when a route is blocked.
    pub blocked: Option<&'static str>,
}

/// The facts for a chosen pair, judged the same way a plan is.
pub fn pair(
    writer: (&str, &str),
    reviewer: (&str, &str),
    cfg: &BTreeMap<String, RouteConfig>,
) -> Pair {
    let (w, r) = (maker(writer.0, writer.1), maker(reviewer.0, reviewer.1));
    let independence = if !w.is_empty() && w == r {
        Independence::SameMaker(shown(&w))
    } else if w.is_empty() || r.is_empty() {
        Independence::Unknown
    } else {
        Independence::Independent
    };
    Pair {
        writer: profile(writer.0, writer.1, cfg),
        reviewer: profile(reviewer.0, reviewer.1, cfg),
        independence,
        blocked: blocked(writer.0).or(blocked(reviewer.0)),
    }
}

/// One line of what an approval binds: the step, who does it, and that model's facts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bound {
    /// The step's id, or `fallback:<role>` for an approved stand-in.
    pub step: String,
    pub role: String,
    #[serde(flatten)]
    pub profile: Profile,
}

/// Everything the plan may send a request to: each step in order, roles with no step, then the stand-ins.
pub fn binding(plan: &Plan, cfg: &BTreeMap<String, RouteConfig>) -> Vec<Bound> {
    let steps = plan.stages.iter().filter_map(|s| {
        let a = plan.team.iter().find(|a| a.role == s.owner_role)?;
        let (route, model) = match &s.uses {
            Some(u) => (&u.route, &u.model),
            None => (&a.route, &a.model),
        };
        Some(Bound {
            step: s.id.clone(),
            role: s.owner_role.clone(),
            profile: profile(route, model, cfg),
        })
    });
    // A role with no step of its own can still be asked for a second check or a revision.
    let idle = plan
        .team
        .iter()
        .filter(|a| !plan.stages.iter().any(|s| s.owner_role == a.role))
        .map(|a| Bound {
            step: format!("role:{}", a.role),
            role: a.role.clone(),
            profile: profile(&a.route, &a.model, cfg),
        });
    let stand_ins = plan.fallbacks.iter().map(|f| Bound {
        step: format!("fallback:{}", f.role),
        role: f.role.clone(),
        profile: profile(&f.route, &f.model, cfg),
    });
    steps.chain(idle).chain(stand_ins).collect()
}

/// Refuses a request the approval did not bind. `approved` is the binding recorded when the person approved; an
/// approval made before bindings were recorded has none, and is held to its plan hash alone, as it always was.
pub fn check_bound(
    approved: Option<&[Bound]>,
    who: &Assignment,
    cfg: &BTreeMap<String, RouteConfig>,
) -> Result<(), String> {
    let Some(approved) = approved else {
        return Ok(());
    };
    let now = profile(&who.route, &who.model, cfg);
    let fresh = "Approve the plan again to go on.";
    let Some(was) = approved.iter().find(|b| {
        b.role == who.role && b.profile.route == now.route && b.profile.model == now.model
    }) else {
        return Err(format!(
            "{} on {} was not part of the approved plan for {}. {fresh}",
            who.model, who.route, who.role
        ));
    };
    if was.profile.funding != now.funding {
        return Err(format!(
            "What pays for {} changed after the plan was approved. {fresh}",
            who.model
        ));
    }
    if was.profile.host != now.host {
        return Err(format!(
            "The service that runs {} changed from {} to {} after the plan was approved. {fresh}",
            who.model, was.profile.host, now.host
        ));
    }
    if was.profile.maker != now.maker {
        return Err(format!(
            "The maker recorded for {} changed after the plan was approved. {fresh}",
            who.model
        ));
    }
    Ok(())
}

/// One starting model for each open-weight family, with the id OpenRouter listed on November 26, 2026. `checks`
/// is whether OpenRouter lists structured output for it, which a structured review needs. These are suggestions
/// in the picker. All seven wrote a short note and returned a valid structured second opinion on OpenRouter on
/// November 26, 2026 (`examples/crew_live.rs`, `docs/issues.md` entry 141). That checks the mechanics of each role,
/// not how good the writing or the checking is.
pub struct Family {
    pub family: &'static str,
    pub openrouter: &'static str,
    pub structured: bool,
    /// The licence or terms the weights are released under.
    pub terms: &'static str,
}

pub const OPEN_WEIGHT: &[Family] = &[
    Family {
        family: "Qwen",
        openrouter: "qwen/qwen3.8-flash",
        structured: true,
        terms: "https://huggingface.co/Qwen",
    },
    Family {
        family: "DeepSeek",
        openrouter: "deepseek/deepseek-v4.1-flash",
        structured: true,
        terms: "https://huggingface.co/deepseek-ai",
    },
    Family {
        family: "Mistral",
        openrouter: "mistralai/mistral-small-2603",
        structured: true,
        terms: "https://huggingface.co/mistralai",
    },
    Family {
        family: "Llama",
        openrouter: "meta-llama/llama-4-maverick",
        structured: true,
        terms: "https://www.llama.com/llama-downloads/",
    },
    Family {
        family: "Gemma",
        openrouter: "google/gemma-4-31b-it",
        structured: true,
        terms: "https://gemma.ai/resources/terms/",
    },
    Family {
        family: "GLM",
        openrouter: "z-ai/glm-5.3-flash",
        structured: true,
        terms: "https://huggingface.co/zai-org",
    },
    Family {
        family: "MiniMax",
        openrouter: "minimax/minimax-m3.1-flash",
        structured: true,
        terms: "https://huggingface.co/MiniMaxAI",
    },
];

use crate::model_lists::SignIn;

/// What pays for a model, in the words the crew rows and the picker show.
pub fn paid_by(route: &str, funding: Funding) -> String {
    match (route, funding) {
        ("R1", Funding::Plan) => "ChatGPT plan, through Codex on this Mac".into(),
        ("R2", Funding::Plan) => "Claude plan, through Claude Code on this Mac".into(),
        (_, Funding::Plan) => "Subscription".into(),
        (_, Funding::Local) => "Runs on this Mac, no charge".into(),
        ("R13", _) => "Your own service".into(),
        (r, _) => format!(
            "{} key",
            Provider::for_route(r).map_or("API", |p| match p {
                Provider::Xai => "xAI",
                other => other.name(),
            })
        ),
    }
}

/// One line of the crew picker: a model on a route, its facts, and whether its provider is connected.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CrewOption {
    pub route: String,
    pub model: String,
    /// The name to show. For a direct route this is the model's own id.
    pub name: String,
    pub maker: String,
    pub host: String,
    pub funding: Funding,
    pub paid_by: String,
    /// The provider to connect, as a name.
    pub provider: String,
    /// `ready`, `not_connected`, `signed_out`, `refused` or `not_available`.
    pub state: &'static str,
    /// A key for this provider can be pasted in the picker.
    pub can_connect: bool,
    pub open_weight: bool,
    /// Shown before anything is searched for. The rest of OpenRouter's list is found by searching.
    pub curated: bool,
    /// Listed by OpenRouter in the last few weeks. Shown under its own heading before a search.
    pub is_new: bool,
    /// Where a new crew starts on this route when nothing suggested is connected: 1 writes, 2 checks when no other
    /// maker is connected, and 0 is not used to start one.
    pub start: usize,
    /// The roles this model is suggested for: `writes`, `checks`, or neither.
    pub suggested: Vec<&'static str>,
    pub input_per_mtok: Option<f64>,
    pub output_per_mtok: Option<f64>,
    pub context_length: Option<u64>,
    /// Why it cannot be used, for a subscription.
    pub why_not: Option<&'static str>,
}

/// The routes whose key can be pasted in the app. The shell's `save_key` accepts the same list.
pub const KEY_ROUTES: [&str; 5] = ["R12", "R3", "R5", "R8", "R9"];

/// Suggested pairs for a new crew, writer then reviewer, each from a different maker. All are on OpenRouter, so
/// one key runs any of them.
pub const PAIRS: &[(&str, &str)] = &[
    (
        crate::catalog::DEFAULT_WRITING,
        crate::catalog::DEFAULT_CHECKING,
    ),
    ("openai/gpt-6.1-terra", "qwen/qwen3.8-flash"),
    (
        "anthropic/claude-haiku-5.5",
        crate::catalog::DEFAULT_CHECKING,
    ),
];

fn state_word(state: Option<&crate::apiconfig::RouteState>) -> &'static str {
    use crate::apiconfig::RouteState;
    match state {
        Some(RouteState::Ready) => "ready",
        Some(RouteState::Reconnect) => "refused",
        _ => "not_connected",
    }
}

/// The name a plan model is shown by: "claude-opus-5-5" is "Claude Opus 5.5" and "gpt-6.1-sol" is "GPT-6.1 Sol", so
/// it reads like the same model on OpenRouter and the plan row is not taken for an ID.
pub fn plan_model_name(model: &str) -> String {
    let cap = |w: &str| {
        let mut c = w.chars();
        c.next()
            .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
    };
    let parts: Vec<&str> = model.split('-').collect();
    match parts.as_slice() {
        ["claude", family, version @ ..] if !version.is_empty() => {
            format!("Claude {} {}", cap(family), version.join("."))
        }
        ["gpt", version, rest @ ..] if version.starts_with(|c: char| c.is_ascii_digit()) => {
            let rest: Vec<String> = rest.iter().map(|w| cap(w)).collect();
            format!("GPT-{version} {}", rest.join(" "))
                .trim_end()
                .to_string()
        }
        ["gpt", rest @ ..] => format!(
            "GPT {}",
            rest.iter().map(|w| cap(w)).collect::<Vec<_>>().join(" ")
        ),
        _ => parts.iter().map(|w| cap(w)).collect::<Vec<_>>().join(" "),
    }
}

/// Every model the crew picker can show, in the order it lists them within a group. `states` are the route
/// states of this Mac and `catalog` is OpenRouter's saved list, which may be empty.
pub fn options(
    cfg: &BTreeMap<String, RouteConfig>,
    states: &[(String, crate::apiconfig::RouteState)],
    catalog: &[crate::catalog::Model],
    // The plan routes whose own command-line tool was found on this Mac, each with what the tool says about its
    // sign-in, when the bridge is on. `None` when it is off: subscriptions are then listed as not available.
    bridged: Option<&[(&str, SignIn)]>,
    now: u64,
) -> Vec<CrewOption> {
    let state_of =
        |route: &str| state_word(states.iter().find(|(r, _)| r == route).map(|(_, s)| s));
    let make = |route: &str, model: &str, name: String| {
        let p = profile(route, model, cfg);
        CrewOption {
            paid_by: paid_by(route, p.funding),
            provider: Provider::for_route(route).map_or(String::new(), |x| match x {
                Provider::Gemini => "Google Gemini".into(),
                other => other.name().to_string(),
            }),
            state: state_of(route),
            can_connect: KEY_ROUTES.contains(&route),
            route: route.into(),
            model: model.into(),
            name,
            maker: p.maker_name,
            host: p.host,
            funding: p.funding,
            open_weight: false,
            curated: true,
            is_new: false,
            start: 0,
            suggested: vec![],
            input_per_mtok: None,
            output_per_mtok: None,
            context_length: None,
            why_not: None,
        }
    };
    let mut out: Vec<CrewOption> = Vec::new();
    // OpenRouter: the suggested models and one per open-weight family first, then the rest of its list.
    let writing = crate::catalog::recommended(false);
    let checking = crate::catalog::recommended(true);
    let mut curated: Vec<&str> = Vec::new();
    for id in writing
        .iter()
        .chain(checking)
        .copied()
        .chain(PAIRS.iter().flat_map(|(w, c)| [*w, *c]))
        .chain(OPEN_WEIGHT.iter().map(|f| f.openrouter))
    {
        if !curated.contains(&id) {
            curated.push(id);
        }
    }
    let plain_name = |id: &str| {
        let listed = catalog.iter().find(|m| m.id == id).map(|m| m.name.as_str());
        // OpenRouter writes "Maker: Model". The maker has its own column.
        listed
            .map(|n| n.split_once(": ").map_or(n, |(_, rest)| rest).to_string())
            .unwrap_or_else(|| id.to_string())
    };
    let openrouter = |id: &str, is_curated: bool| {
        let mut o = make("R12", id, plain_name(id));
        let listed = catalog.iter().find(|m| m.id == id);
        o.input_per_mtok = listed.and_then(|m| m.input_per_mtok);
        o.output_per_mtok = listed.and_then(|m| m.output_per_mtok);
        o.context_length = listed.and_then(|m| m.context_length);
        o.open_weight = OPEN_WEIGHT.iter().any(|f| f.openrouter == id)
            || matches!(
                maker("R12", id).as_str(),
                "meta" | "alibaba" | "deepseek" | "zai" | "minimax"
            )
            || id.starts_with("google/gemma")
            || (id.starts_with("mistralai/") && !id.contains("large") && !id.contains("medium"));
        o.curated = is_curated;
        if writing.contains(&id) {
            o.suggested.push("writes");
        }
        if checking.contains(&id) {
            o.suggested.push("checks");
        }
        o
    };
    out.extend(curated.iter().map(|id| openrouter(id, true)));
    // Then what is new, so a model released this week is seen without knowing its name.
    let new: Vec<&str> = crate::catalog::newest(catalog, now)
        .into_iter()
        .filter(|id| !curated.contains(id))
        .collect();
    out.extend(new.iter().map(|id| CrewOption {
        is_new: true,
        ..openrouter(id, true)
    }));
    out.extend(
        catalog
            .iter()
            .map(|m| m.id.as_str())
            .filter(|id| {
                !curated.contains(id) && !new.contains(id) && !id.starts_with("openrouter/")
            })
            .map(|id| openrouter(id, false)),
    );
    let start_of = |route: &str, model: &str| {
        let usual = crate::route::planner_models(route);
        let at = usual.iter().take(2).position(|m| *m == model);
        at.map_or(0, |i| i + 1)
    };
    // Direct routes with a key screen, then any other the person set up by hand.
    for route in ["R3", "R5", "R8", "R9", "R10", "R11"] {
        let set_up = states
            .iter()
            .any(|(r, s)| r == route && *s != crate::apiconfig::RouteState::NotConfigured);
        if !KEY_ROUTES.contains(&route) && !set_up {
            continue;
        }
        for model in crate::route::models_for(route) {
            out.push(CrewOption {
                start: start_of(route, model),
                ..make(route, model, model.to_string())
            });
        }
    }
    // The person's own service, once they have saved one in Settings.
    if let Some(model) = cfg.get("R13").and_then(|c| c.model.as_deref()) {
        let mut o = make("R13", model, model.to_string());
        o.state = "ready";
        o.open_weight = !o.maker.is_empty();
        out.push(o);
    }
    for (route, name, tool) in [
        ("R1", "ChatGPT plan", "Codex"),
        ("R2", "Claude plan", "Claude Code"),
    ] {
        let Some(found) = bridged else {
            let mut o = make(route, "", name.to_string());
            o.state = "not_available";
            o.can_connect = false;
            o.why_not = blocked_with(route, false);
            out.push(o);
            continue;
        };
        // The person's own tool runs these, signed in by them. SproutCrew never sees that sign-in.
        for model in crate::route::models_for(route) {
            let mut o = make(route, model, plan_model_name(model));
            o.provider = tool.to_string();
            o.can_connect = false;
            o.start = start_of(route, model);
            let said = found.iter().find(|(r, _)| *r == route).map(|(_, s)| *s);
            let codex = route == "R1";
            (o.state, o.why_not) = match said {
                // A tool that did not answer in time is not called signed out. It is asked again before each step.
                Some(SignIn::Plan | SignIn::Unknown) => ("ready", None),
                Some(SignIn::SignedOut) => (
                    "signed_out",
                    Some(if codex {
                        "Codex is on this Mac but signed out. Open Terminal, run codex login, then open this again."
                    } else {
                        "Claude Code is on this Mac but signed out. Open Terminal, run claude and follow its sign-in, then open this again."
                    }),
                ),
                Some(SignIn::NotAPlan) => (
                    "not_connected",
                    Some(if codex {
                        "Codex is signed in, but not on a ChatGPT plan. SproutCrew runs it only on a plan. Sign in with your plan in Terminal, then open this again."
                    } else {
                        "Claude Code is signed in, but not on a Claude plan. SproutCrew runs it only on a plan. Sign in with your plan in Terminal, then open this again."
                    }),
                ),
                None => (
                    "not_connected",
                    Some(if codex {
                        "Codex was not found on this Mac. Install it and sign in to it in a terminal, then open this again."
                    } else {
                        "Claude Code was not found on this Mac. Install it and sign in to it in a terminal, then open this again."
                    }),
                ),
            };
            out.push(o);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Privacy, Stage, StepModel};

    #[test]
    fn plan_models_are_shown_by_name_and_not_by_id() {
        assert_eq!(plan_model_name("claude-opus-5-5"), "Claude Opus 5.5");
        assert_eq!(plan_model_name("claude-haiku-5-5"), "Claude Haiku 5.5");
        assert_eq!(plan_model_name("gpt-6.1-sol"), "GPT-6.1 Sol");
        assert_eq!(plan_model_name("gpt-reserve"), "GPT Reserve");
        assert_eq!(plan_model_name("codex-auto-review"), "Codex Auto Review");
        let opts = options(&BTreeMap::new(), &[], &[], Some(&[("R2", SignIn::Plan)]), 0);
        let opus = opts
            .iter()
            .find(|o| o.route == "R2" && o.model == "claude-opus-5-5")
            .unwrap();
        assert_eq!(
            (opus.name.as_str(), opus.state, opus.funding),
            ("Claude Opus 5.5", "ready", Funding::Plan)
        );
    }

    fn a(role: &str, route: &str, model: &str) -> Assignment {
        Assignment {
            role: role.into(),
            route: route.into(),
            model: model.into(),
            effort: "medium".into(),
        }
    }

    fn stage(id: &str, owner: &str) -> Stage {
        Stage {
            id: id.into(),
            title: id.into(),
            owner_role: owner.into(),
            guide: String::new(),
            after: vec![],
            uses: None,
        }
    }

    fn plan(writer: (&str, &str), reviewer: (&str, &str)) -> Plan {
        Plan {
            brief: "Write.".into(),
            stages: vec![stage("draft", "author"), stage("review", "reviewer")],
            team: vec![
                a("author", writer.0, writer.1),
                a("reviewer", reviewer.0, reviewer.1),
            ],
            fallbacks: vec![],
            privacy: Privacy::Standard,
        }
    }

    fn own(url: &str) -> BTreeMap<String, RouteConfig> {
        let text = crate::apiconfig::with_custom_ai(None, url, "qwen3:8b").unwrap();
        crate::apiconfig::parse(&serde_json::from_str(&text).unwrap()).unwrap()
    }

    #[test]
    fn the_maker_comes_from_the_model_and_not_from_the_gateway() {
        assert_eq!(maker("R12", "anthropic/claude-haiku-5.5"), "anthropic");
        assert_eq!(maker("R3", "claude-haiku-5-5"), "anthropic");
        assert_eq!(maker("R12", "meta-llama/llama-4-maverick"), "meta");
        assert_eq!(maker("R12", "google/gemma-4-31b-it"), "google");
        assert_eq!(maker("R9", "gemini-3.6-flash"), "google");
        assert_eq!(maker("R12", "x-ai/grok-4.7"), "xai");
        assert_eq!(maker("R8", "grok-4.7"), "xai");
        assert_eq!(maker("R12", "newlab/thing-1"), "newlab");
        assert_eq!(maker("R12", "openrouter/free"), "");
        assert_eq!(maker("R13", "qwen3:8b"), "alibaba");
        assert_eq!(maker("R13", "my-finetune"), "");
    }

    #[test]
    fn every_open_weight_family_has_a_usable_id_and_a_known_maker() {
        assert_eq!(OPEN_WEIGHT.len(), 7);
        let mut makers: Vec<String> = Vec::new();
        for f in OPEN_WEIGHT {
            assert!(
                crate::route::validate("R12", f.openrouter, "medium").is_ok(),
                "{}",
                f.openrouter
            );
            let p = profile("R12", f.openrouter, &BTreeMap::new());
            assert!(!p.maker_name.is_empty(), "{}", f.family);
            assert_eq!(p.host, "openrouter.ai");
            assert_eq!(p.funding, Funding::Api);
            assert!(f.terms.starts_with("https://"));
            makers.push(p.maker);
        }
        makers.sort();
        makers.dedup();
        assert_eq!(makers.len(), 7, "each family has its own maker");
    }

    #[test]
    fn two_models_on_one_gateway_are_independent_when_their_makers_differ() {
        let p = plan(
            ("R12", "anthropic/claude-haiku-5.5"),
            ("R12", "mistralai/mistral-small-2603"),
        );
        assert_eq!(independence(&p), Independence::Independent);
    }

    #[test]
    fn one_maker_on_two_routes_is_not_independent() {
        let p = plan(
            ("R3", "claude-sonnet-5-5"),
            ("R12", "anthropic/claude-haiku-5.5"),
        );
        assert_eq!(
            independence(&p),
            Independence::SameMaker("Anthropic".into())
        );
        let gemma = plan(("R9", "gemini-3.6-flash"), ("R12", "google/gemma-4-31b-it"));
        assert_eq!(
            independence(&gemma),
            Independence::SameMaker("Google".into())
        );
    }

    #[test]
    fn a_step_on_its_own_model_and_a_stand_in_both_count() {
        let mut p = plan(
            ("R12", "anthropic/claude-haiku-5.5"),
            ("R12", "mistralai/mistral-small-2603"),
        );
        p.stages[0].uses = Some(StepModel {
            route: "R12".into(),
            model: "mistralai/mistral-large-4-0".into(),
            effort: "medium".into(),
        });
        assert_eq!(
            independence(&p),
            Independence::SameMaker("Mistral AI".into())
        );
        p.stages[0].uses = None;
        p.fallbacks = vec![a("author", "R5", "gpt-6-luna")];
        assert_eq!(independence(&p), Independence::Independent);
        p.fallbacks = vec![a("author", "R3", "claude-haiku-5-5")];
        p.team[1] = a("reviewer", "R12", "anthropic/claude-haiku-5.5");
        assert!(matches!(independence(&p), Independence::SameMaker(_)));
    }

    #[test]
    fn an_unknown_maker_never_counts_as_independent() {
        let p = plan(
            ("R12", "openrouter/free"),
            ("R12", "mistralai/mistral-small-2603"),
        );
        assert_eq!(independence(&p), Independence::Unknown);
        let mut none = plan(("R3", "claude-haiku-5-5"), ("R5", "gpt-6-luna"));
        none.stages.pop();
        assert_eq!(independence(&none), Independence::NoCheck);
    }

    #[test]
    fn a_chosen_pair_is_judged_like_a_plan_before_any_plan_exists() {
        let cfg = BTreeMap::new();
        let ok = pair(
            ("R12", "anthropic/claude-haiku-5.5"),
            ("R12", "qwen/qwen3.8-flash"),
            &cfg,
        );
        assert_eq!(ok.independence, Independence::Independent);
        assert_eq!(ok.reviewer.maker_name, "Alibaba");
        assert!(ok.blocked.is_none());
        let same = pair(("R8", "grok-4.7"), ("R12", "x-ai/grok-4.3"), &cfg);
        assert_eq!(same.independence, Independence::SameMaker("xAI".into()));
        let plan_funded = pair(("R1", "gpt-6-luna"), ("R3", "claude-haiku-5-5"), &cfg);
        assert!(plan_funded.blocked.unwrap().contains("OpenAI"));
        assert_eq!(plan_funded.writer.funding, Funding::Plan);
    }

    #[test]
    fn the_picker_lists_each_model_with_its_facts_state_and_what_pays() {
        use crate::apiconfig::RouteState;
        let cfg = own("http://localhost:11434/v1");
        let states = vec![
            ("R12".to_string(), RouteState::Ready),
            ("R3".to_string(), RouteState::Reconnect),
            ("R8".to_string(), RouteState::NotConfigured),
            ("R10".to_string(), RouteState::NotConfigured),
            ("R13".to_string(), RouteState::Ready),
        ];
        let catalog = crate::catalog::parse(&serde_json::json!({"data": [
            {"id": "anthropic/claude-haiku-5.5", "name": "Anthropic: Claude Haiku 5.5", "context_length": 200000,
             "pricing": {"prompt": "0.000001", "completion": "0.000005"}},
            {"id": "x-ai/grok-4.3", "name": "xAI: Grok 4.3", "pricing": {"prompt": "0.00000125", "completion": "0.0000025"}},
            {"id": "openrouter/free", "name": "Free Models Router", "pricing": {"prompt": "0", "completion": "0"}}
        ]}));
        let all = options(&cfg, &states, &catalog, None, 0);
        let find = |route: &str, model: &str| {
            all.iter()
                .find(|o| o.route == route && o.model == model)
                .unwrap()
        };
        let haiku = find("R12", "anthropic/claude-haiku-5.5");
        assert_eq!(
            (
                haiku.name.as_str(),
                haiku.maker.as_str(),
                haiku.paid_by.as_str(),
                haiku.state
            ),
            ("Claude Haiku 5.5", "Anthropic", "OpenRouter key", "ready")
        );
        assert_eq!(haiku.suggested, ["writes"]);
        assert_eq!(
            (haiku.input_per_mtok, haiku.context_length),
            (Some(1.0), Some(200000))
        );
        assert!(haiku.curated && !haiku.open_weight);
        // A model the saved list does not have is still offered, with no price claimed.
        let qwen = find("R12", "qwen/qwen3.8-flash");
        assert!(qwen.open_weight && qwen.curated && qwen.input_per_mtok.is_none());
        assert_eq!(qwen.maker, "Alibaba");
        // The rest of OpenRouter's list is there to be searched, and its own routers are left out.
        assert!(!find("R12", "x-ai/grok-4.3").curated);
        assert!(!all.iter().any(|o| o.model == "openrouter/free"));
        let sonnet = find("R3", "claude-sonnet-5-5");
        assert_eq!(
            (sonnet.state, sonnet.paid_by.as_str(), sonnet.can_connect),
            ("refused", "Anthropic key", true)
        );
        let grok = find("R8", "grok-4.7");
        assert_eq!(
            (grok.state, grok.paid_by.as_str(), grok.host.as_str()),
            ("not_connected", "xAI key", "api.x.ai")
        );
        // A route with no key screen is offered only once the person has set it up by hand.
        assert!(!all.iter().any(|o| o.route == "R10"));
        let local = find("R13", "qwen3:8b");
        assert_eq!(
            (local.state, local.paid_by.as_str(), local.can_connect),
            ("ready", "Runs on this Mac, no charge", false)
        );
        // Subscriptions are listed and can never be used or connected.
        for route in ["R1", "R2"] {
            let plan = all.iter().find(|o| o.route == route).unwrap();
            assert_eq!((plan.state, plan.can_connect), ("not_available", false));
            assert!(plan.why_not.unwrap().contains("not available"));
        }
        // Every suggested pair is two different makers that one OpenRouter key can run.
        for (w, c) in PAIRS {
            assert_eq!(
                pair(("R12", w), ("R12", c), &cfg).independence,
                Independence::Independent,
                "{w} {c}"
            );
            assert!(
                all.iter().any(|o| o.model == *w && o.curated)
                    && all.iter().any(|o| o.model == *c && o.curated)
            );
        }
    }

    #[test]
    fn a_plan_route_runs_only_where_the_bridge_is_on_and_only_with_the_persons_own_tool() {
        // The default, and every released build: blocked, and listed as not available.
        assert!(blocked_with("R1", false).is_some() && blocked_with("R2", false).is_some());
        assert!(blocked_with("R1", true).is_none() && blocked_with("R2", true).is_none());
        assert!(blocked_with("R12", false).is_none());
        assert!(
            !bridge(),
            "the bridge is off unless the app shell turns it on"
        );
        let cfg = BTreeMap::new();
        // A build with the bridge on, Claude Code found and Codex not found.
        let all = options(&cfg, &[], &[], Some(&[("R2", SignIn::Plan)]), 0);
        let claude = all
            .iter()
            .find(|o| o.route == "R2" && o.model == "claude-sonnet-5-5")
            .unwrap();
        assert_eq!(
            (
                claude.state,
                claude.funding,
                claude.paid_by.as_str(),
                claude.can_connect
            ),
            (
                "ready",
                Funding::Plan,
                "Claude plan, through Claude Code on this Mac",
                false
            )
        );
        assert_eq!(claude.maker, "Anthropic");
        let codex = all.iter().find(|o| o.route == "R1").unwrap();
        assert_eq!(codex.state, "not_connected");
        assert!(codex
            .why_not
            .unwrap()
            .contains("sign in to it in a terminal"));
        // Fable and Astra are offered on the plan routes, and a hidden model is not.
        for (route, model) in [("R1", "gpt-6.3-astra"), ("R2", "claude-fable-5-2")] {
            assert!(all.iter().any(|o| o.route == route && o.model == model));
        }
        assert!(!all.iter().any(|o| o.model == "codex-auto-review"));
    }

    #[test]
    fn a_signed_out_tool_is_shown_as_signed_out_before_any_step_runs() {
        let cfg = BTreeMap::new();
        let seen = |s: SignIn| {
            let all = options(&cfg, &[], &[], Some(&[("R2", s)]), 0);
            let o = all.into_iter().find(|o| o.route == "R2").unwrap();
            (o.state, o.why_not.unwrap_or_default())
        };
        assert_eq!(seen(SignIn::Plan), ("ready", ""));
        // A tool that did not answer is not called signed out. The step asks it again.
        assert_eq!(seen(SignIn::Unknown), ("ready", ""));
        let (state, why) = seen(SignIn::SignedOut);
        assert_eq!(state, "signed_out");
        assert!(why.contains("run claude"), "{why}");
        let (state, why) = seen(SignIn::NotAPlan);
        assert_eq!(state, "not_connected");
        assert!(why.contains("not on a Claude plan"), "{why}");
        // The same for Codex, with its own way to sign in.
        let all = options(&cfg, &[], &[], Some(&[("R1", SignIn::SignedOut)]), 0);
        let codex = all.iter().find(|o| o.route == "R1").unwrap();
        assert!(codex.why_not.unwrap().contains("codex login"));
    }

    #[test]
    fn new_models_show_without_a_search_and_a_new_crew_never_starts_on_one() {
        use crate::route::{set_listed, Listed};
        let day = 24 * 60 * 60;
        let list = serde_json::json!({"data": [
            {"id": "openai/gpt-7-sol", "name": "OpenAI: GPT-7 Sol", "created": 99 * day, "architecture": {"output_modalities": ["text"]}},
            {"id": "openai/gpt-5-old", "name": "OpenAI: GPT-5", "created": day, "architecture": {"output_modalities": ["text"]}},
        ]});
        let l = |n: &str| Listed {
            name: n.into(),
            efforts: vec!["low".into()],
        };
        set_listed(
            "R1",
            &[l("gpt-7-astra"), l("gpt-6.1-terra"), l("gpt-6.1-sol")],
        );
        let all = options(
            &BTreeMap::new(),
            &[],
            &crate::catalog::parse(&list),
            Some(&[("R1", SignIn::Plan)]),
            100 * day,
        );
        let find = |r: &str, m: &str| all.iter().find(|o| o.route == r && o.model == m).unwrap();
        let new = find("R12", "openai/gpt-7-sol");
        assert!(new.is_new && new.curated && new.name == "GPT-7 Sol");
        let old = find("R12", "openai/gpt-5-old");
        assert!(!old.is_new && !old.curated);
        // Codex's own list, in its order and by name.
        let r1: Vec<_> = all.iter().filter(|o| o.route == "R1").collect();
        assert_eq!(r1[0].name, "GPT-7 Astra");
        assert!(r1.iter().all(|o| o.curated && o.state == "ready"));
        // Astra uses the most of a plan, so a crew SproutCrew fills in starts where it did before.
        let start: Vec<_> = r1.iter().map(|o| (o.model.as_str(), o.start)).collect();
        assert_eq!(
            start,
            [("gpt-7-astra", 0), ("gpt-6.1-terra", 2), ("gpt-6.1-sol", 1)]
        );
    }

    #[test]
    fn funding_is_local_only_for_a_service_on_this_mac() {
        let local = own("http://localhost:11434/v1");
        let p = profile("R13", "qwen3:8b", &local);
        assert_eq!(
            (p.funding, p.host.as_str()),
            (Funding::Local, "localhost:11434")
        );
        assert_eq!(
            profile("R13", "qwen3-coder:480b-cloud", &local).funding,
            Funding::OwnService
        );
        let away = own("https://api.together.xyz/v1");
        assert_eq!(
            profile("R13", "qwen3:8b", &away).funding,
            Funding::OwnService
        );
        assert_eq!(
            profile("R3", "claude-haiku-5-5", &BTreeMap::new()).funding,
            Funding::Api
        );
        assert_eq!(
            profile("R2", "claude-haiku-5-5", &BTreeMap::new()).funding,
            Funding::Plan
        );
    }

    #[test]
    fn a_plan_funded_route_is_blocked_wherever_the_plan_names_it() {
        let ok = plan(("R3", "claude-haiku-5-5"), ("R5", "gpt-6-luna"));
        assert!(blocked_in(&ok).is_none());
        let team = plan(("R2", "claude-haiku-5-5"), ("R5", "gpt-6-luna"));
        assert!(blocked_in(&team)
            .unwrap()
            .contains("Claude plan connection is not available"));
        let mut step = ok.clone();
        step.stages[0].uses = Some(StepModel {
            route: "R1".into(),
            model: "gpt-6-luna".into(),
            effort: "low".into(),
        });
        assert!(blocked_in(&step)
            .unwrap()
            .contains("ChatGPT plan connection is not available"));
        let mut stand_in = ok.clone();
        stand_in.fallbacks = vec![a("author", "R2", "claude-haiku-5-5")];
        assert!(blocked_in(&stand_in).is_some());
        assert!(blocked("R3").is_none() && blocked("R12").is_none() && blocked("R13").is_none());
    }

    #[test]
    fn a_request_must_match_what_the_approval_bound() {
        let p = plan(("R13", "qwen3:8b"), ("R12", "mistralai/mistral-small-2603"));
        let local = own("http://localhost:11434/v1");
        let approved = binding(&p, &local);
        let who = a("author", "R13", "qwen3:8b");
        assert!(check_bound(Some(&approved), &who, &local).is_ok());
        // The same model name, now served from somewhere that is not this Mac.
        let away = own("https://api.together.xyz/v1");
        assert!(check_bound(Some(&approved), &who, &away)
            .unwrap_err()
            .contains("What pays for"));
        // Another port on this Mac is another service.
        let moved = own("http://localhost:1234/v1");
        assert!(check_bound(Some(&approved), &who, &moved)
            .unwrap_err()
            .contains("changed from localhost:11434 to localhost:1234"));
        // A model, or a role's use of a model, that the approval never named.
        let other = a("author", "R12", "mistralai/mistral-small-2603");
        assert!(check_bound(Some(&approved), &other, &local)
            .unwrap_err()
            .contains("was not part of the approved plan"));
        // An approval from before bindings were recorded is held to its hash alone.
        assert!(check_bound(None, &who, &away).is_ok());
    }

    #[test]
    fn a_binding_reads_back_from_the_journal_as_it_was_written() {
        let mut p = plan(
            ("R12", "anthropic/claude-haiku-5.5"),
            ("R12", "mistralai/mistral-small-2603"),
        );
        p.fallbacks = vec![a("author", "R5", "gpt-6-luna")];
        let b = binding(&p, &BTreeMap::new());
        assert_eq!(b.len(), 3);
        assert_eq!(b[2].step, "fallback:author");
        let json = serde_json::to_value(&b).unwrap();
        assert_eq!(json[0]["maker_name"], "Anthropic");
        assert_eq!(json[0]["funding"], "api");
        let back: Vec<Bound> = serde_json::from_value(json).unwrap();
        assert_eq!(back, b);
    }
}
