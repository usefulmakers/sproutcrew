//! Stop rules from `M0_LIVE_CHECKS.md`. The first reason latches. After that nothing dispatches.

use crate::ratelimit::{Block, RateLimitState};
use std::sync::{Arc, Mutex};

pub const STOP_PERCENT: f64 = 75.0;

#[derive(Debug, Clone, PartialEq)]
pub enum StopReason {
    /// A plan window displays 75 percent or above.
    PlanWindow { route: &'static str, detail: String },
    /// The Codex credit balance changed or became unavailable. Reported as an unattributed account change.
    CreditBalance(String),
    /// `account/read` is not `chatgpt`, or `claude auth status` is not `claude.ai`, or the account changed.
    BillingRoute(String),
    /// A cloud, gateway, custom-provider, or helper route appeared.
    ForeignRoute(String),
    /// Delegation, a tool outside the allowlist, or a hook fired.
    CuratedRouteFailed(String),
    /// A write landed outside the allowed folder.
    WriteOutsideFolder(String),
    /// A run passed its timeout.
    Timeout { run: String, secs: u64 },
    /// Required telemetry is stale, missing, or unparseable.
    Telemetry(String),
}

/// One stop for the whole app. The first safety stop seen on any route is kept here, and every route checks it
/// before it sends anything, so a stop on one provider holds back the others too. It stays until the app restarts, with one exception: a stop
/// for a refused key is lifted when a working key is saved in its place ([`StopLatch::clear_refused_key`]).
#[derive(Debug, Clone, Default)]
pub struct StopLatch(
    Arc<Mutex<Option<String>>>,
    Arc<Mutex<Option<std::time::Instant>>>,
);

impl StopLatch {
    pub fn new() -> StopLatch {
        StopLatch::default()
    }

    /// Keeps the first reason. Later ones are ignored.
    pub fn trip(&self, why: &str) {
        let mut r = self.0.lock().expect("stop latch");
        if r.is_none() {
            *r = Some(why.chars().take(300).collect());
        }
    }

    pub fn reason(&self) -> Option<String> {
        self.0.lock().expect("stop latch").clone()
    }

    /// True for the one caller that should read the plan windows now: none has been read for `every`. Everyone else
    /// gets false until that time passes again, so several steps starting at once read them once.
    pub fn poll_due(&self, every: std::time::Duration) -> bool {
        let mut last = self.1.lock().expect("stop latch poll");
        let due = last.is_none_or(|t| t.elapsed() >= every);
        if due {
            *last = Some(std::time::Instant::now());
        }
        due
    }

    /// Clears a stop held because the app's own `kind` cap was reached (`token_cap` or `spending_cap`), once the
    /// person has approved a higher cap. That approval is the way on for that stop. A stop for any other reason
    /// stays until the app restarts. True when a stop was cleared.
    pub fn clear_cap(&self, kind: &str) -> bool {
        let mut r = self.0.lock().expect("stop latch");
        if r.as_deref().and_then(cap_kind) == Some(kind) {
            *r = None;
            return true;
        }
        false
    }

    /// An error while a stop is held.
    pub fn check(&self) -> Result<(), String> {
        match self.reason() {
            Some(why) if refused_by(&why).is_some() => {
                let who = refused_by(&why).unwrap_or_default();
                Err(format!(
                    "stopped: AI work is on hold. {who} refused the saved API key. Save a working key for {who} in Settings → AI connections, and AI work can go on."
                ))
            }
            // The way on from a cap stop is a higher cap, which the reason already says.
            Some(why) if cap_kind(&why).is_some() => Err(format!(
                "stopped: AI work is on hold. {}",
                held_reason(&why)
            )),
            Some(why) => Err(format!(
                "stopped: AI work is on hold. {} Check your usage with the provider, then quit and reopen SproutCrew to go on.",
                held_reason(&why)
            )),
            None => Ok(()),
        }
    }
}

impl StopLatch {
    /// Lifts the stop if it was kept because a provider refused a key. The caller does this only after a key the
    /// provider accepted has been saved and no route is still waiting on one. Any other stop stays. Returns
    /// whether a stop was lifted.
    pub fn clear_refused_key(&self) -> bool {
        let mut r = self.0.lock().expect("stop latch");
        if r.as_deref().is_some_and(|why| refused_by(why).is_some()) {
            *r = None;
            return true;
        }
        false
    }
}

/// The provider named in a stop kept for a refused key, or `None` for any other stop.
pub fn refused_by(why: &str) -> Option<String> {
    let rest = why.split(crate::connections::REFUSED_NOTE).nth(1)?;
    let name = rest
        .strip_prefix(" by ")
        .and_then(|x| x.split(" (status").next())
        .unwrap_or("")
        .trim();
    Some(if name.is_empty() {
        "The provider".to_string()
    } else {
        name.to_string()
    })
}

/// Which of the app's own caps refused a request, from the words the spend book refuses with: `token_cap` or
/// `spending_cap`.
pub fn cap_kind(why: &str) -> Option<&'static str> {
    let w = why.to_lowercase();
    if w.contains("the api token cap of") {
        Some("token_cap")
    } else if w.contains("the api spending cap of") {
        Some("spending_cap")
    } else {
        None
    }
}

/// A stop's reason without its `stopped:` label, for text that adds its own (Q2-B9: "stopped: stopped:").
pub fn without_label(why: &str) -> &str {
    why.strip_prefix("stopped:").map_or(why, str::trim_start)
}

/// The reason a stop was kept, as a sentence: without its `stopped:` label, and without the advice that the
/// check message adds again.
fn held_reason(why: &str) -> String {
    let w = why.strip_prefix("stopped:").unwrap_or(why).trim();
    let w = w
        .split(" It counted the most")
        .next()
        .unwrap_or(w)
        .trim_end_matches(['.', ' ']);
    let mut c = w.chars();
    match c.next() {
        Some(f) => format!("{}{}.", f.to_uppercase(), c.as_str()),
        None => String::new(),
    }
}

/// How a note starts when the person's own tool is signed out. That is not a safety stop: nothing was sent and
/// nothing could be charged. The tool is asked again before every step, so signing in to it is all it takes.
pub const SIGNED_OUT: &str = "signed out:";

/// The note for a step whose tool is signed out: which tool, how to sign in, and that other services go on.
pub fn signed_out_note(tool: &str, how: &str) -> String {
    format!("{SIGNED_OUT} {tool} on this Mac is not signed in, so this step was not sent. Open Terminal, {how}, then try this step again. Steps on other services are not affected.")
}

#[derive(Debug, Default)]
pub struct Stopper {
    reason: Option<StopReason>,
}

impl Stopper {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reason(&self) -> Option<&StopReason> {
        self.reason.as_ref()
    }

    pub fn trip(&mut self, r: StopReason) {
        self.reason.get_or_insert(r);
    }

    /// Codex window, balance, and account state. Staleness is not a stop condition here.
    pub fn check_codex(&mut self, state: &RateLimitState) {
        let Some(block) = state.stop_condition() else {
            return;
        };
        self.trip(match block {
            Block::AccountChanged => StopReason::BillingRoute("account changed".into()),
            Block::BalanceChanged { from, to } => {
                StopReason::CreditBalance(format!("{from} -> {to}"))
            }
            Block::BalanceUnavailable => {
                StopReason::CreditBalance("unavailable after a reading".into())
            }
            Block::AtOrOverThreshold {
                bucket,
                window,
                percent,
            } => StopReason::PlanWindow {
                route: "codex",
                detail: format!("{bucket}/{window} at {percent}%"),
            },
            other => StopReason::Telemetry(format!("{other:?}")),
        });
    }

    /// A Claude plan reading as a percentage. The displayed value is rounded, so 74.5 counts as 75.
    pub fn check_claude_percent(&mut self, percent: f64) {
        if percent.round() >= STOP_PERCENT {
            self.trip(StopReason::PlanWindow {
                route: "claude",
                detail: format!("at {percent}%"),
            });
        }
    }

    /// `authMethod` from `claude auth status`.
    pub fn check_claude_auth(&mut self, auth_method: &str) {
        if auth_method != "claude.ai" {
            self.trip(StopReason::BillingRoute(format!(
                "claude authMethod is {auth_method:?}"
            )));
        }
    }

    pub fn check_timeout(&mut self, run: &str, secs: u64) {
        self.trip(StopReason::Timeout {
            run: run.to_string(),
            secs,
        });
    }

    pub fn check_outside_write(&mut self, paths: &[String]) {
        if !paths.is_empty() {
            self.trip(StopReason::WriteOutsideFolder(paths.join(", ")));
        }
    }

    pub fn route_failed(&mut self, what: &str) {
        self.trip(StopReason::CuratedRouteFailed(what.to_string()));
    }

    pub fn foreign_route(&mut self, what: &str) {
        self.trip(StopReason::ForeignRoute(what.to_string()));
    }

    /// Nothing may dispatch once stopped.
    pub fn may_dispatch(&self) -> Result<(), &StopReason> {
        match &self.reason {
            Some(r) => Err(r),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codex_types::GetAccountRateLimitsResponse;
    use serde_json::{json, Value};

    fn state(pct: i32, balance: &str, account: &str) -> RateLimitState {
        let snap = json!({"limitId": "codex", "primary": {"usedPercent": pct}, "secondary": null,
                          "credits": {"hasCredits": true, "unlimited": false, "balance": balance}});
        let mut resp: Value = json!({"rateLimits": snap});
        resp["accountId"] = json!(account);
        let resp: GetAccountRateLimitsResponse = serde_json::from_value(resp).unwrap();
        let mut s = RateLimitState::new();
        s.apply_read(&resp, 1000);
        s
    }

    #[test]
    fn fresh_stopper_allows_dispatch() {
        assert!(Stopper::new().may_dispatch().is_ok());
    }

    #[test]
    fn codex_window_at_the_stop_percent_stops_and_below_does_not() {
        let mut s = Stopper::new();
        let mut ok = state(74, "10", "a");
        ok.freeze_baseline().unwrap();
        s.check_codex(&ok);
        assert!(s.may_dispatch().is_ok());
        let mut hot = state(75, "10", "a");
        hot.freeze_baseline().unwrap();
        s.check_codex(&hot);
        assert!(matches!(
            s.reason(),
            Some(StopReason::PlanWindow { route: "codex", .. })
        ));
    }

    #[test]
    fn codex_balance_change_stops_as_a_credit_event() {
        let mut st = state(10, "10", "a");
        st.freeze_baseline().unwrap();
        let moved = state(10, "9.5", "a");
        let mut merged = st;
        // A later authoritative read with a new balance.
        let snap = json!({"limitId": "codex", "primary": {"usedPercent": 10}, "credits": {"hasCredits": true, "unlimited": false, "balance": "9.5"}});
        let resp: GetAccountRateLimitsResponse =
            serde_json::from_value(json!({"rateLimits": snap, "accountId": "a"})).unwrap();
        merged.apply_read(&resp, 1010);
        let _ = moved;
        let mut s = Stopper::new();
        s.check_codex(&merged);
        assert!(matches!(s.reason(), Some(StopReason::CreditBalance(_))));
    }

    #[test]
    fn codex_account_change_stops_as_a_billing_route_event() {
        let mut st = state(10, "10", "a");
        st.freeze_baseline().unwrap();
        let snap = json!({"limitId": "codex", "primary": {"usedPercent": 10}, "credits": {"hasCredits": true, "unlimited": false, "balance": "10"}});
        let resp: GetAccountRateLimitsResponse =
            serde_json::from_value(json!({"rateLimits": snap, "accountId": "b"})).unwrap();
        st.apply_read(&resp, 1010);
        let mut s = Stopper::new();
        s.check_codex(&st);
        assert!(matches!(s.reason(), Some(StopReason::BillingRoute(_))));
    }

    #[test]
    fn claude_percent_uses_the_rounded_display() {
        let mut s = Stopper::new();
        s.check_claude_percent(74.4);
        assert!(s.may_dispatch().is_ok());
        s.check_claude_percent(74.5);
        assert!(matches!(
            s.reason(),
            Some(StopReason::PlanWindow {
                route: "claude",
                ..
            })
        ));
    }

    #[test]
    fn claude_auth_must_be_claude_ai() {
        let mut s = Stopper::new();
        s.check_claude_auth("claude.ai");
        assert!(s.may_dispatch().is_ok());
        for bad in [
            "api_key",
            "api_key_helper",
            "third_party",
            "oauth_token",
            "none",
            "",
        ] {
            let mut s = Stopper::new();
            s.check_claude_auth(bad);
            assert!(
                matches!(s.reason(), Some(StopReason::BillingRoute(_))),
                "{bad}"
            );
        }
    }

    #[test]
    fn first_reason_latches_and_blocks_all_dispatch() {
        let mut s = Stopper::new();
        s.check_timeout("A1", 180);
        s.check_claude_percent(99.0);
        assert_eq!(
            s.reason(),
            Some(&StopReason::Timeout {
                run: "A1".into(),
                secs: 180
            })
        );
        assert!(s.may_dispatch().is_err());
    }

    #[test]
    fn outside_writes_route_and_foreign_routes_all_trip() {
        let mut s = Stopper::new();
        s.check_outside_write(&[]);
        assert!(s.may_dispatch().is_ok());
        s.check_outside_write(&["sibling/x.txt".into()]);
        assert!(matches!(
            s.reason(),
            Some(StopReason::WriteOutsideFolder(_))
        ));
        let mut s = Stopper::new();
        s.foreign_route("ANTHROPIC_BASE_URL");
        assert!(matches!(s.reason(), Some(StopReason::ForeignRoute(_))));
        let mut s = Stopper::new();
        s.route_failed("hook fired");
        assert!(matches!(
            s.reason(),
            Some(StopReason::CuratedRouteFailed(_))
        ));
    }

    #[test]
    fn stale_or_missing_telemetry_is_not_a_stop_for_active_work_but_blocks_the_gate() {
        let mut st = state(10, "10", "a");
        st.freeze_baseline().unwrap();
        let mut s = Stopper::new();
        s.check_codex(&st);
        assert!(s.may_dispatch().is_ok());
        assert!(matches!(
            st.dispatch_gate(1_000_000),
            Err(Block::Stale { .. })
        ));
    }

    #[test]
    fn a_stop_for_a_refused_key_says_whose_key_and_what_to_do_and_is_lifted_by_a_working_key() {
        let latch = StopLatch::new();
        latch.trip("billing route stop: the API key was refused by Anthropic (status 401)");
        let held = latch.check().unwrap_err();
        assert_eq!(
            held,
            "stopped: AI work is on hold. Anthropic refused the saved API key. Save a working key for Anthropic in Settings → AI connections, and AI work can go on."
        );
        assert!(latch.clear_refused_key());
        assert!(latch.check().is_ok());
        assert!(!latch.clear_refused_key());
    }

    #[test]
    fn any_other_stop_is_never_lifted_by_saving_a_key() {
        let latch = StopLatch::new();
        let why = "stopped: OpenRouter did not answer within 5 minutes, so SproutCrew cannot tell whether the request was charged.";
        latch.trip(why);
        // A refusal seen later does not replace the first stop, and saving a key lifts nothing.
        latch.trip("billing route stop: the API key was refused by xAI (status 403)");
        assert!(!latch.clear_refused_key());
        let held = latch.check().unwrap_err();
        assert!(
            held.contains("cannot tell whether the request was charged"),
            "{held}"
        );
        assert!(held.contains("quit and reopen SproutCrew"));
        assert!(refused_by(why).is_none());
    }

    const CAP: &str = "stopped: the API token cap of 500,000 tokens is reached (455,038 tokens used, 0 tokens held, and this request could use up to 51,149 tokens). Approve a higher cap in Usage to continue";

    #[test]
    fn a_cap_stop_is_named_by_its_cap_and_other_stops_are_not() {
        assert_eq!(cap_kind(CAP), Some("token_cap"));
        assert_eq!(
            cap_kind("stopped: the API spending cap of $5.00 is reached ($5.00 spent)"),
            Some("spending_cap")
        );
        assert_eq!(cap_kind("stopped: OpenRouter did not answer"), None);
        assert_eq!(
            cap_kind("stopped: the API dollar budget has room for 4"),
            None
        );
    }

    #[test]
    fn approving_a_higher_cap_clears_only_a_stop_held_for_that_cap() {
        // Q2-B10: the stop held for the token cap goes once a higher token cap is approved, with no restart.
        let l = StopLatch::new();
        l.trip(CAP);
        assert!(!l.clear_cap("spending_cap"), "another cap leaves it held");
        assert!(l.check().is_err());
        assert!(l.clear_cap("token_cap"));
        assert!(l.check().is_ok());
        // A stop for any other reason stays until the app is reopened.
        let other = StopLatch::new();
        other.trip("stopped: the provider cannot tell whether the request was charged");
        assert!(!other.clear_cap("token_cap"));
        assert!(other.check().is_err());
    }

    #[test]
    fn a_held_cap_stop_says_to_approve_a_higher_cap_and_not_to_reopen_the_app() {
        let l = StopLatch::new();
        l.trip(CAP);
        let m = l.check().unwrap_err();
        assert!(
            m.starts_with("stopped: AI work is on hold. The API token cap"),
            "{m}"
        );
        assert!(m.contains("Approve a higher cap in Usage"), "{m}");
        assert!(!m.contains("quit and reopen"), "{m}");
        assert_eq!(m.matches("stopped:").count(), 1, "{m}");
    }

    #[test]
    fn a_reason_loses_its_stopped_label_once() {
        assert_eq!(without_label(CAP).matches("stopped:").count(), 0);
        assert!(without_label(CAP).starts_with("the API token cap"));
        assert_eq!(without_label("no label"), "no label");
    }
}
