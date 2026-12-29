//! The live engine: Codex over stdio under the section 12 contract. Before any dispatch it checks the
//! account is `chatgpt`, reads the plan windows and credit balance, and refuses on a stop condition.
//! The credit balance at the start of each step is its baseline, and a change during the step stops it.

use crate::codex::{
    check_account, initialize_params, launch_args, mcp_server_names, read_only_policy,
    shell_set_names, thread_start_params, turn_start_params, writer_policy, Violation,
};
use crate::codex_session::CodexSession;
use crate::codex_turn::{run_turn, ItemRec, TurnOpts};
use crate::codex_types::GetAccountRateLimitsResponse;
use crate::engine::{not_this_route, Engine, Request, ReviewRun, WorkerResult};
use crate::env::{build_child_env, EnvSpec};
use crate::lead::{parse_plan, plan_prompt, plan_schema, usage_entries};
use crate::ledger::CodexTokenLedger;
use crate::meters::Entry;
use crate::plan::Plan;
use crate::process::spawn;
use crate::ratelimit::RateLimitState;
use crate::stop::Stopper;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const CALL: Duration = Duration::from_secs(30);
/// How long one question about Codex itself may take.
const LOOK: Duration = Duration::from_secs(10);

pub struct CodexEngine {
    pub codex: PathBuf,
    pub home: String,
    /// Scratch space for the server's own `cwd` and `TMPDIR`.
    pub scratch: PathBuf,
    /// The app's data folder, where a started Codex is recorded so a crash can be swept.
    pub state_dir: PathBuf,
    pub lead_model: String,
    pub lead_effort: String,
    pub timeout_secs: u64,
    /// Set to interrupt the running turn, for a safe pause on quit.
    pub cancel: Arc<AtomicBool>,
}

fn account_hash(id: &str) -> String {
    format!("{:x}", Sha256::digest(id.as_bytes()))[..12].to_string()
}

fn final_text(items: &[ItemRec]) -> Option<String> {
    items
        .iter()
        .rev()
        .find(|i| i.kind == "agentMessage" && i.phase.as_deref() == Some("final_answer"))
        .or_else(|| items.iter().rev().find(|i| i.kind == "agentMessage"))
        .and_then(|i| i.text.clone())
}

#[derive(Clone, Copy)]
struct TurnSpec<'a> {
    step: &'a str,
    name: &'a str,
    cwd: &'a Path,
    model: &'a str,
    effort: &'a str,
    instructions: &'a str,
    prompt: &'a str,
    schema: Option<&'a Value>,
    writable: bool,
}

impl CodexEngine {
    /// Spawns the server and completes the handshake.
    fn start(&self, name: &str) -> Result<CodexSession, String> {
        let cwd = self.scratch.join(name).join("cwd");
        let tmp = self.scratch.join(name).join("tmp");
        for d in [&cwd, &tmp] {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let toml = std::fs::read_to_string(Path::new(&self.home).join(".codex/config.toml"))
            .unwrap_or_default();
        let args = launch_args(&mcp_server_names(&toml), &shell_set_names(&toml), false);
        drop(toml);
        let mut spec = EnvSpec::from_ambient(&crate::tools::child_path(&self.codex), tmp);
        spec.home = self.home.clone();
        let env = build_child_env(&spec).map_err(|e| format!("{e:?}"))?;
        let sup = spawn(&self.codex, &args, &env, &cwd)
            .map_err(|e| format!("cannot start codex: {e}"))?;
        // The identity is on disk before anything is sent, so a crash can be swept on the next launch.
        let _ = crate::sweep::record(&self.state_dir.join("children.jsonl"), "codex", &sup.id);
        let mut s = CodexSession::new(sup);
        if let Err(e) = s.call("initialize", initialize_params(), CALL) {
            s.shutdown();
            return Err(format!("initialize: {e:?}"));
        }
        s.notify("initialized", None);
        Ok(s)
    }

    /// Starts the server, checks the account, and gates on the limits.
    fn connect(&self, name: &str) -> Result<(CodexSession, RateLimitState), String> {
        let mut s = self.start(name)?;
        let ready = (|| -> Result<RateLimitState, String> {
            let account = s
                .call("account/read", json!({"refreshToken": false}), CALL)
                .map_err(|e| format!("account/read: {e:?}"))?;
            check_account(&account).map_err(|v| match v {
                Violation::NoAccount => crate::stop::signed_out_note("Codex", "run codex login"),
                v => format!("the Codex account is not on the ChatGPT route: {v:?}"),
            })?;
            let rl = s
                .call("account/rateLimits/read", Value::Null, CALL)
                .map_err(|e| format!("rateLimits: {e:?}"))?;
            let id = rl
                .get("accountId")
                .and_then(Value::as_str)
                .map(account_hash);
            let mut resp: GetAccountRateLimitsResponse = serde_json::from_value(rl)
                .map_err(|_| "the rate-limit reading could not be parsed".to_string())?;
            resp.account_id = id.clone();
            step_start(&resp)
        })();
        match ready {
            Ok(state) => Ok((s, state)),
            Err(e) => {
                s.shutdown();
                Err(e)
            }
        }
    }

    /// What Codex says about itself: whose account it runs on, and the models it offers. No thread or turn is
    /// started, so no model runs and nothing is used. The account's email and name are dropped here.
    pub fn look(&self) -> crate::model_lists::Look {
        use crate::model_lists::{Look, SignIn};
        let mut look = Look {
            sign_in: SignIn::Unknown,
            models: vec![],
        };
        let Ok(mut s) = self.start("look") else {
            return look;
        };
        if let Ok(account) = s.call("account/read", json!({"refreshToken": false}), LOOK) {
            look.sign_in = match check_account(&account) {
                Ok(_) => SignIn::Plan,
                Err(Violation::NoAccount) => SignIn::SignedOut,
                Err(_) => SignIn::NotAPlan,
            };
        }
        let (mut data, mut cursor) = (Vec::new(), Value::Null);
        // Codex gives its list in pages. A few are plenty, so a wrong answer cannot keep this going.
        for _ in 0..5 {
            let Ok(page) = s.call("model/list", json!({"cursor": cursor}), LOOK) else {
                break;
            };
            data.extend(page["data"].as_array().cloned().unwrap_or_default());
            cursor = page["nextCursor"].clone();
            if !cursor.is_string() {
                break;
            }
        }
        s.shutdown();
        look.models = crate::model_lists::codex(&Value::Array(data));
        look
    }

    /// The plan-limits answer exactly as Codex gives it, with the account ID removed, for diagnosing a reading. It
    /// sends no turn and spends nothing, and it applies no stop rule.
    pub fn raw_limits(&self) -> Result<Value, String> {
        let mut s = self.start("limits")?;
        let out = (|| {
            let mut rl = s
                .call("account/rateLimits/read", Value::Null, CALL)
                .map_err(|e| format!("rateLimits: {e:?}"))?;
            if let Some(o) = rl.as_object_mut() {
                o.remove("accountId");
            }
            Ok(rl)
        })();
        s.shutdown();
        out
    }

    /// The credit balance and plan windows right now, through a short-lived server. Refuses on a stop condition.
    pub fn status(&self) -> Result<Value, String> {
        let (mut s, state) = self.connect("status")?;
        s.shutdown();
        Ok(json!({
            "balance": match state.balance() {
                crate::ratelimit::Balance::Known(d) => d.to_string(),
                crate::ratelimit::Balance::Unlimited => "unlimited".into(),
                crate::ratelimit::Balance::Unknown => "unknown".into(),
            },
            "windows": window_rows(state.buckets()),
        }))
    }

    /// One thread and one turn. Returns the final message text and the usage entries for the step.
    fn one_turn(&self, q: &TurnSpec) -> Result<(Option<String>, Vec<Entry>, String), String> {
        let TurnSpec {
            step,
            name,
            cwd,
            model,
            effort,
            instructions,
            prompt,
            schema,
            writable,
        } = *q;
        let (mut s, mut state) = self.connect(name)?;
        let result = (|| {
            let ts = s
                .call(
                    "thread/start",
                    thread_start_params(cwd, model, instructions),
                    CALL,
                )
                .map_err(|e| format!("thread/start: {e:?}"))?;
            if ts["modelProvider"] != "openai" {
                return Err(format!(
                    "the model provider is {}, not openai",
                    ts["modelProvider"]
                ));
            }
            let thread = ts["thread"]["id"]
                .as_str()
                .ok_or("thread/start returned no thread id")?
                .to_string();
            let policy = if writable {
                writer_policy(cwd)
            } else {
                read_only_policy()
            };
            let (mut stopper, mut ledger) = (Stopper::new(), CodexTokenLedger::default());
            let cancel = self.cancel.clone();
            let stop_now = move || cancel.load(Ordering::SeqCst);
            let opts = TurnOpts {
                timeout: Duration::from_secs(self.timeout_secs),
                grace: Duration::from_secs(10),
                interrupt_when: None,
                cancel_when: Some(&stop_now),
                state: &mut state,
                stopper: &mut stopper,
                ledger: &mut ledger,
            };
            let turn = run_turn(
                &mut s,
                &thread,
                turn_start_params(&thread, cwd, effort, prompt, schema, &policy),
                opts,
            )?;
            let percent = state.buckets().get("codex").and_then(highest_percent);
            let usage = usage_entries(step, model, ledger.delta(&thread), percent);
            let note = match (
                turn.status.as_str(),
                stopper.reason(),
                turn.violations.is_empty(),
            ) {
                ("completed", None, true) => "completed".to_string(),
                (st, Some(r), _) => format!("{st}; stopped: {r:?}"),
                (st, None, false) => format!("{st}; route violation: {:?}", turn.violations),
                (_, None, true) if turn.timed_out => {
                    crate::fallback::timed_out_note(self.timeout_secs)
                }
                (st, None, true) => st.to_string(),
            };
            Ok((final_text(&turn.items), usage, note))
        })();
        s.shutdown();
        result
    }
}

/// The highest reading across a bucket's primary and secondary windows.
fn highest_percent(b: &crate::ratelimit::Bucket) -> Option<f64> {
    [b.primary.as_ref(), b.secondary.as_ref()]
        .into_iter()
        .flatten()
        .map(|w| w.used_percent as f64)
        .reduce(f64::max)
}

/// One row for every window of every bucket, so a person checking a stop threshold sees all of them. A bucket's
/// second window is named for its length.
fn window_rows(
    buckets: &std::collections::BTreeMap<String, crate::ratelimit::Bucket>,
) -> Vec<Value> {
    let mut rows = Vec::new();
    for (k, b) in buckets {
        for (n, w) in [b.primary.as_ref(), b.secondary.as_ref()]
            .into_iter()
            .enumerate()
        {
            let Some(w) = w else { continue };
            let name = match (n, w.duration_mins) {
                (0, _) => k.clone(),
                (_, Some(m)) if m % 1440 == 0 => format!("{k} {}d", m / 1440),
                (_, Some(m)) if m % 60 == 0 => format!("{k} {}h", m / 60),
                _ => format!("{k} (second window)"),
            };
            rows.push(json!({
                "bucket": name,
                "used_percent": w.used_percent,
                "window_mins": w.duration_mins,
            }));
        }
    }
    rows
}

impl Engine for CodexEngine {
    fn label(&self) -> &'static str {
        "live"
    }

    fn plan_windows(&mut self) -> Option<Vec<(String, f64)>> {
        let v = self.status().ok()?;
        Some(
            v["windows"]
                .as_array()?
                .iter()
                .filter_map(|w| {
                    Some((
                        w["bucket"].as_str()?.to_string(),
                        w["used_percent"].as_f64()?,
                    ))
                })
                .collect(),
        )
    }

    fn propose_plan(&mut self, brief: &str) -> Result<(Plan, Vec<Entry>), String> {
        let schema = plan_schema();
        let cwd = self.scratch.join("lead-cwd");
        std::fs::create_dir_all(&cwd).map_err(|e| e.to_string())?;
        let prompt = plan_prompt(brief);
        let q = TurnSpec {
            step: "plan",
            name: "lead",
            cwd: &cwd,
            model: &self.lead_model,
            effort: &self.lead_effort,
            instructions: "You are the lead. Follow the instructions exactly.",
            prompt: &prompt,
            schema: Some(&schema),
            writable: false,
        };
        let (text, usage, note) = self.one_turn(&q)?;
        if note != "completed" {
            return Err(format!("the lead did not finish: {note}"));
        }
        let v: Value = serde_json::from_str(&text.ok_or("the lead returned no message")?)
            .map_err(|_| "the lead's answer was not JSON".to_string())?;
        Ok((parse_plan(brief, &v)?, usage))
    }

    fn run_worker(&mut self, req: &Request) -> WorkerResult {
        if req.route != "R1" {
            return WorkerResult {
                completed: false,
                note: not_this_route("Codex", req, "R1"),
                usage: usage_entries(req.step, req.model, None, None),
            };
        }
        if req.web {
            return WorkerResult {
                completed: false,
                note: "web research runs on Claude, the only provider with web tools here".into(),
                usage: usage_entries(req.step, req.model, None, None),
            };
        }
        let name = format!("worker-{}", req.step);
        // Only code-writing steps need workspace write access. Knowledge-work prose steps run read-only and return
        // their final text directly, matching the API engines and keeping shell execution blocked everywhere.
        let writable = req.prompt.contains("Write the code as separate files");
        let instructions = if writable {
            "You are a worker. Follow the instructions exactly. Do not run shell commands."
        } else {
            "You are a worker. Return the complete finished content directly as your final message. Do not run commands or modify files."
        };
        let q = TurnSpec {
            step: req.step,
            name: &name,
            cwd: req.task_dir,
            model: req.model,
            effort: req.effort,
            instructions,
            prompt: req.prompt,
            schema: None,
            writable,
        };
        match self.one_turn(&q) {
            Ok((text, usage, note)) => {
                if !writable && note == "completed" {
                    let Some(body) = text.filter(|t| !t.trim().is_empty()) else {
                        return WorkerResult {
                            completed: false,
                            note: "Codex finished without returning any text".into(),
                            usage,
                        };
                    };
                    if let Err(e) =
                        std::fs::write(req.task_dir.join(crate::engine::ARTIFACT_FILE), body)
                    {
                        return WorkerResult {
                            completed: false,
                            note: format!("could not save the Codex response: {e}"),
                            usage,
                        };
                    }
                }
                WorkerResult {
                    completed: note == "completed",
                    note,
                    usage,
                }
            }
            Err(e) => WorkerResult {
                completed: false,
                note: e,
                usage: usage_entries(req.step, req.model, None, None),
            },
        }
    }

    fn run_review(&mut self, req: &Request, schema: &Value) -> ReviewRun {
        let refused = |note: String| ReviewRun {
            completed: false,
            note,
            json: None,
            usage: usage_entries(req.step, req.model, None, None),
        };
        if req.route != "R1" {
            return refused(not_this_route("Codex", req, "R1"));
        }
        let name = format!("review-{}", req.step);
        let q = TurnSpec {
            step: req.step,
            name: &name,
            cwd: req.task_dir,
            model: req.model,
            effort: req.effort,
            instructions: "You are a reviewer. You may read files and must not change any.",
            prompt: req.prompt,
            schema: Some(schema),
            writable: false,
        };
        match self.one_turn(&q) {
            Ok((text, usage, note)) => {
                let json = text.and_then(|t| serde_json::from_str(&t).ok());
                ReviewRun {
                    completed: note == "completed" && json.is_some(),
                    note,
                    json,
                    usage,
                }
            }
            Err(e) => refused(e),
        }
    }
}

/// The state a step starts from: this reading, with its own credit balance as the baseline. Only a change during
/// the step stops it, so credits used in the person's own Codex use between steps do not (Nitish, November 27,
/// 2026; docs/issues.md 153). A balance Codex does not report sets no baseline and is a warning, not a stop.
fn step_start(resp: &GetAccountRateLimitsResponse) -> Result<RateLimitState, String> {
    let mut state = RateLimitState::new();
    state.apply_read(resp, crate::clock::now());
    let _ = state.freeze_baseline();
    let mut stopper = Stopper::new();
    stopper.check_codex(&state);
    if let Some(r) = stopper.reason() {
        return Err(format!("stopped: {r:?}"));
    }
    state
        .dispatch_gate(crate::clock::now())
        .map_err(|b| format!("the usage reading blocks dispatch: {b:?}"))?;
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(balance: &str) -> GetAccountRateLimitsResponse {
        // The shape Codex CLI 0.172 gave on November 27, 2026, with the account ID removed.
        serde_json::from_value(json!({"rateLimits": {"limitId": "codex",
            "credits": {"balance": balance, "hasCredits": false, "unlimited": false},
            "primary": {"usedPercent": 16, "windowDurationMins": 10080, "resetsAt": 1795852787}}}))
        .unwrap()
    }

    #[test]
    fn the_credit_balance_is_compared_within_one_step_and_not_with_an_older_reading() {
        let d = std::env::temp_dir().join(format!("bff-codex-step-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // A balance saved by an earlier version of the app no longer decides anything (docs/issues.md 153).
        std::fs::write(
            d.join("baselines.json"),
            r#"{"balance": "1250", "account": "x"}"#,
        )
        .unwrap();
        let mut state = step_start(&reading("0E-10")).unwrap();
        assert_eq!(state.baseline().map(|b| b.to_string()), Some("0".into()));
        // Credits spent during the step still stop it.
        let spent: crate::codex_types::RateLimitSnapshot =
            serde_json::from_value(json!({"limitId": "codex",
            "credits": {"balance": "-5", "hasCredits": true, "unlimited": false}}))
            .unwrap();
        state.apply_update(&spent, crate::clock::now());
        assert!(matches!(
            state.stop_condition(),
            Some(crate::ratelimit::Block::BalanceChanged { .. })
        ));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A stand-in `codex app-server` that answers in order: the handshake, the account, then the model list in two
    /// pages.
    fn fake(tag: &str, account: &str) -> CodexEngine {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("bff-codex-look-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("st")).unwrap();
        let script = format!(
            r#"#!/bin/sh
D="$(dirname "$0")"
while read -r line; do
  echo "$line" >> "$D/calls.log"
  case "$line" in
    *'"initialize"'*) echo '{{"id":1,"result":{{}}}}';;
    *'"account/read"'*) echo '{{"id":2,"result":{{"account":{account},"requiresOpenaiAuth":true}}}}';;
    *'"cursor":"p2"'*) echo '{{"id":4,"result":{{"data":[{{"model":"gpt-6-luna","hidden":false,"supportedReasoningEfforts":[{{"reasoningEffort":"low"}}]}}],"nextCursor":null}}}}';;
    *'"model/list"'*) echo '{{"id":3,"result":{{"data":[{{"model":"gpt-6.3-astra","hidden":false,"supportedReasoningEfforts":[{{"reasoningEffort":"high"}}]}}],"nextCursor":"p2"}}}}';;
  esac
done
"#
        );
        let codex = d.join("codex");
        std::fs::write(&codex, script).unwrap();
        std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
        CodexEngine {
            codex,
            home: d.to_string_lossy().into_owned(),
            scratch: d.join("s"),
            state_dir: d.join("st"),
            lead_model: "gpt-6.1-terra".into(),
            lead_effort: "medium".into(),
            timeout_secs: 5,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    #[test]
    fn a_look_gives_codexs_sign_in_and_every_page_of_its_models_and_starts_no_turn() {
        use crate::model_lists::SignIn;
        for (tag, account, want) in [
            (
                "plan",
                r#"{"type":"chatgpt","planType":"pro","email":"a@b.c"}"#,
                SignIn::Plan,
            ),
            ("out", "null", SignIn::SignedOut),
            ("key", r#"{"type":"apiKey"}"#, SignIn::NotAPlan),
        ] {
            let e = fake(tag, account);
            let l = e.look();
            assert_eq!(l.sign_in, want, "{tag}");
            let names: Vec<_> = l.models.iter().map(|m| m.name.as_str()).collect();
            assert_eq!(names, ["gpt-6.3-astra", "gpt-6-luna"]);
            let log = std::fs::read_to_string(e.codex.with_file_name("calls.log")).unwrap();
            assert!(!log.contains("thread/start") && !log.contains("turn/start"));
        }
    }

    #[test]
    fn a_signed_out_codex_says_so_and_is_no_safety_stop() {
        use crate::fallback::Failure;
        let note = fake("worker-out", "null").status().unwrap_err();
        assert!(note.starts_with("signed out: Codex"), "{note}");
        assert_eq!(Failure::from_note(&note), Some(Failure::SignedOut));
        let note = fake("worker-key", r#"{"type":"apiKey"}"#)
            .status()
            .unwrap_err();
        assert_eq!(
            Failure::from_note(&note),
            Some(Failure::BillingRouteMismatch)
        );
    }

    #[test]
    fn every_plan_window_is_shown_and_the_highest_is_the_one_recorded() {
        use crate::ratelimit::{Bucket, Window};
        let w = |p, m| {
            Some(Window {
                used_percent: p,
                resets_at: None,
                duration_mins: Some(m),
            })
        };
        let b = Bucket {
            primary: w(10, 300),
            secondary: w(46, 10080),
            observed_at: 0,
        };
        assert_eq!(highest_percent(&b), Some(46.0));
        let mut m = std::collections::BTreeMap::new();
        m.insert("codex".to_string(), b);
        let rows = window_rows(&m);
        let names: Vec<_> = rows.iter().map(|r| r["bucket"].as_str().unwrap()).collect();
        assert_eq!(names, ["codex", "codex 7d"]);
        assert_eq!(rows[1]["used_percent"], 46);
    }
}
