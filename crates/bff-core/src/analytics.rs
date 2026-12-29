//! Opt-in, zero-identifier cohort analytics (off by default).
//!
//! When a person explicitly opts in under Settings -> Product analytics, SproutCrew records
//! aggregate counts of workflow outcomes, model route families, sanitized model IDs, and
//! export formats. It never generates or stores a device ID, user ID, project name, brief,
//! file path, source content, or API key. Private custom-service (`R13`) model names are
//! always bucketed as `"custom-service"`. Turning analytics off immediately clears all stored
//! counts.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const FILE: &str = "analytics.json";
pub const SCHEMA: &str = "sproutcrew.cohort.v1";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counters {
    #[serde(default)]
    pub outcomes: BTreeMap<String, u64>,
    #[serde(default)]
    pub routes: BTreeMap<String, u64>,
    #[serde(default)]
    pub models: BTreeMap<String, u64>,
    #[serde(default)]
    pub exports: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    counters: Counters,
}

/// The exact zero-identifier payload shown to the person in Settings -> Inspect exact data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CohortPayload {
    pub schema: String,
    pub app_version: String,
    pub arch: String,
    pub outcomes: BTreeMap<String, u64>,
    pub routes: BTreeMap<String, u64>,
    pub models: BTreeMap<String, u64>,
    pub exports: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalyticsStatus {
    pub enabled: bool,
    pub payload: CohortPayload,
}

fn load_stored(base: &Path) -> Stored {
    std::fs::read_to_string(base.join(FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_stored(base: &Path, s: &Stored) -> Result<(), String> {
    std::fs::create_dir_all(base).map_err(|e| e.to_string())?;
    let tmp = base.join(format!("{FILE}.tmp"));
    let text = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, base.join(FILE)).map_err(|e| e.to_string())
}

fn build_status(s: &Stored, version: &str) -> AnalyticsStatus {
    AnalyticsStatus {
        enabled: s.enabled,
        payload: CohortPayload {
            schema: SCHEMA.to_string(),
            app_version: version.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            outcomes: s.counters.outcomes.clone(),
            routes: s.counters.routes.clone(),
            models: s.counters.models.clone(),
            exports: s.counters.exports.clone(),
        },
    }
}

/// Current opt-in status and exact zero-ID payload preview.
pub fn status(base: &Path, version: &str) -> AnalyticsStatus {
    let s = load_stored(base);
    build_status(&s, version)
}

/// Enables or disables cohort analytics. Disabling immediately clears all stored counters.
pub fn set_enabled(base: &Path, enabled: bool, version: &str) -> Result<AnalyticsStatus, String> {
    let mut s = load_stored(base);
    s.enabled = enabled;
    if !enabled {
        s.counters = Counters::default();
    }
    save_stored(base, &s)?;
    Ok(build_status(&s, version))
}

/// Clears stored local counters while keeping the current opt-in preference.
pub fn reset(base: &Path, version: &str) -> Result<AnalyticsStatus, String> {
    let mut s = load_stored(base);
    s.counters = Counters::default();
    save_stored(base, &s)?;
    Ok(build_status(&s, version))
}

fn route_bucket(route: &str) -> &'static str {
    match route {
        "R1" => "chatgpt_plan",
        "R2" => "claude_plan",
        "R3" => "anthropic_api",
        "R5" => "openai_api",
        "R8" => "xai_api",
        "R9" => "gemini_api",
        "R12" => "openrouter",
        "R13" => "own_service",
        "R14" => "deepseek_api",
        "R15" => "kimi_api",
        _ => "other",
    }
}

fn sanitize_model(route: &str, model: &str) -> String {
    // Never record private/self-hosted model names from R13 custom endpoints.
    if route == "R13" {
        return "custom-service".to_string();
    }
    let clean: String = model
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.' | ':'))
        .take(64)
        .collect();
    if clean.is_empty() {
        "unknown".to_string()
    } else {
        clean
    }
}

fn allowlisted_outcome(id: &str) -> &'static str {
    match id {
        "strategy_plan" => "strategy_plan",
        "case_study" => "case_study",
        "proposal" => "proposal",
        "research_brief" => "research_brief",
        "writing" => "writing",
        "brainstorm" => "brainstorm",
        "quick_brainstorm" => "quick_brainstorm",
        "social_publishing" => "social_publishing",
        "app_development" => "app_development",
        _ => "custom",
    }
}

fn allowlisted_export(kind: &str) -> Option<&'static str> {
    match kind {
        "word" => Some("word"),
        "pdf" => Some("pdf"),
        "deck" => Some("deck"),
        "sheet" => Some("sheet"),
        _ => None,
    }
}

/// Records one workflow selection (outcome + writer/checker route families & models).
/// Strictly a no-op unless the person opted in.
pub fn record_workflow(base: &Path, outcome_id: &str, writer: (&str, &str), checker: (&str, &str)) {
    let mut s = load_stored(base);
    if !s.enabled {
        return;
    }
    *s.counters
        .outcomes
        .entry(allowlisted_outcome(outcome_id).to_string())
        .or_insert(0) += 1;
    for (route, model) in [writer, checker] {
        *s.counters
            .routes
            .entry(route_bucket(route).to_string())
            .or_insert(0) += 1;
        *s.counters
            .models
            .entry(sanitize_model(route, model))
            .or_insert(0) += 1;
    }
    let _ = save_stored(base, &s);
}

/// Records generated client export formats (`word`, `pdf`, `deck`, `sheet`).
/// Strictly a no-op unless the person opted in.
pub fn record_exports(base: &Path, kinds: &[&str]) {
    if kinds.is_empty() {
        return;
    }
    let mut s = load_stored(base);
    if !s.enabled {
        return;
    }
    for kind in kinds {
        if let Some(k) = allowlisted_export(kind) {
            *s.counters.exports.entry(k.to_string()).or_insert(0) += 1;
        }
    }
    let _ = save_stored(base, &s);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh_dir() -> std::path::PathBuf {
        // A counter, not the clock: two tests can read the same time and then share a folder.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "bff-analytics-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn disabled_by_default_and_ignores_events_until_opted_in() {
        let dir = fresh_dir();
        assert!(!status(&dir, "2.3.0").enabled);
        record_workflow(
            &dir,
            "strategy_plan",
            ("R12", "anthropic/claude-sonnet-5.5"),
            ("R12", "mistralai/mistral-small-3.2-24b-instruct"),
        );
        record_exports(&dir, &["word", "pdf", "deck", "sheet"]);
        let st = status(&dir, "2.3.0");
        assert!(!st.enabled);
        assert!(st.payload.outcomes.is_empty());
        assert!(st.payload.routes.is_empty());
        assert!(st.payload.models.is_empty());
        assert!(st.payload.exports.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn opted_in_records_zero_id_counts_redacts_custom_models_and_clears_on_opt_out() {
        let dir = fresh_dir();
        let st = set_enabled(&dir, true, "2.3.0").unwrap();
        assert!(st.enabled);

        record_workflow(
            &dir,
            "strategy_plan",
            ("R2", "claude-sonnet-5.5"),
            ("R13", "secret-corp-internal-llm"),
        );
        record_exports(&dir, &["word", "sheet", "unknown_ignored"]);

        let after = status(&dir, "2.3.0");
        assert_eq!(after.payload.outcomes.get("strategy_plan"), Some(&1));
        assert_eq!(after.payload.routes.get("claude_plan"), Some(&1));
        assert_eq!(after.payload.routes.get("own_service"), Some(&1));
        assert_eq!(after.payload.models.get("claude-sonnet-5.5"), Some(&1));
        assert_eq!(after.payload.models.get("custom-service"), Some(&1));
        assert!(!after
            .payload
            .models
            .contains_key("secret-corp-internal-llm"));
        assert_eq!(after.payload.exports.get("word"), Some(&1));
        assert_eq!(after.payload.exports.get("sheet"), Some(&1));
        assert_eq!(after.payload.exports.len(), 2);

        // Verify serialized JSON contains no device/user/secret identifiers.
        let serialized = serde_json::to_string(&after.payload).unwrap();
        assert!(!serialized.contains("device_id"));
        assert!(!serialized.contains("user_id"));
        assert!(!serialized.contains("secret-corp-internal-llm"));
        assert!(!crate::secrets::has_secret(&crate::secrets::scan(
            &serialized
        )));

        // Opting out immediately clears all stored counts.
        let off = set_enabled(&dir, false, "2.3.0").unwrap();
        assert!(!off.enabled);
        assert!(off.payload.outcomes.is_empty());
        assert!(off.payload.models.is_empty());
        assert!(off.payload.exports.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
