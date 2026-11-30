//! The New project form as the person left it, kept on this Mac so that leaving the screen, connecting a provider
//! or quitting the app does not lose it. It holds the name, the outcome, the brief, each role's chosen model, and
//! the role that was waiting on a connection. It never holds a key: text that looks like one is not saved.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub const FILE: &str = "new-project-draft.json";
/// A brief is a few paragraphs. Anything far longer is not a brief, and is not written here.
const MAX_BRIEF: usize = 60_000;
const MAX_OTHER: usize = 20_000;

/// `[route, model, effort]`, as the pickers hold it.
pub type Choice = [String; 3];

/// A role that was waiting for its provider to be connected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    /// `writer` or `reviewer`.
    pub role: String,
    pub route: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub outcome: String,
    #[serde(default)]
    pub brief: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writer: Option<Choice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<Choice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<Pending>,
    /// The form's other switches, kept as the screen sent them. Read back only by the screen.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub other: Value,
    #[serde(default)]
    pub saved_at: u64,
}

fn check(d: &Draft) -> Result<(), String> {
    let other = d.other.to_string();
    if d.brief.len() > MAX_BRIEF || d.name.len() > 500 || d.outcome.len() > 200 {
        return Err("The draft is too long to keep.".into());
    }
    if other.len() > MAX_OTHER {
        return Err("The draft's settings are too long to keep.".into());
    }
    for text in [&d.name, &d.outcome, &d.brief, &other] {
        if crate::secrets::has_secret(&crate::secrets::scan(text)) {
            return Err("The draft was not kept, because part of it looks like a key or password. Take it out, and save keys under AI connections.".into());
        }
    }
    for (role, choice) in [("writer", &d.writer), ("reviewer", &d.reviewer)] {
        if let Some([route, model, effort]) = choice {
            crate::route::validate(route, model, effort)
                .map_err(|e| format!("The {role}'s model was not kept: {}", e.0))?;
        }
    }
    if let Some(p) = &d.pending {
        if !matches!(p.role.as_str(), "writer" | "reviewer") {
            return Err(format!(
                "{:?} is not a role that can wait for a connection.",
                p.role
            ));
        }
        if crate::apiroute::Provider::for_route(&p.route).is_none() {
            return Err("Only an API or local service can be waiting to be connected.".into());
        }
    }
    Ok(())
}

/// Keeps the draft, replacing the one before. A draft that fails a check is not written and the earlier one stays.
pub fn save(data: &Path, mut draft: Draft, now: u64) -> Result<(), String> {
    check(&draft)?;
    draft.saved_at = now;
    let path = data.join(FILE);
    let temporary = path.with_extension("json.tmp");
    let text = serde_json::to_string(&draft).map_err(|e| e.to_string())?;
    std::fs::write(&temporary, text)
        .and_then(|()| std::fs::rename(&temporary, &path))
        .map_err(|e| e.to_string())
}

/// The kept draft, or `None` when there is none or it no longer passes its checks (a model taken off the list,
/// say). A draft that cannot be used is left on disk untouched and simply not offered.
pub fn load(data: &Path) -> Option<Draft> {
    let text = std::fs::read_to_string(data.join(FILE)).ok()?;
    let draft: Draft = serde_json::from_str(&text).ok()?;
    check(&draft).ok()?;
    Some(draft)
}

/// Forgets the draft: the project was created, or the person discarded it.
pub fn clear(data: &Path) -> Result<(), String> {
    match std::fs::remove_file(data.join(FILE)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("bff-draft-{}-{tag}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn choice(route: &str, model: &str) -> Option<Choice> {
        Some([route.into(), model.into(), "medium".into()])
    }

    fn draft() -> Draft {
        Draft {
            name: "Harbor Lane case study".into(),
            outcome: "case_study".into(),
            brief: "Write a one-page case study from the notes.".into(),
            writer: choice("R12", "anthropic/claude-haiku-5.5"),
            reviewer: choice("R8", "grok-4.7"),
            pending: Some(Pending {
                role: "reviewer".into(),
                route: "R8".into(),
            }),
            other: json!({"web_research": false}),
            saved_at: 0,
        }
    }

    #[test]
    fn a_draft_comes_back_after_a_restart_with_the_role_that_was_waiting_to_connect() {
        let d = dir("restart");
        assert!(load(&d).is_none());
        save(&d, draft(), 42).unwrap();
        // Nothing is held in memory: this reads the file, as the app does when it opens again.
        let back = load(&d).unwrap();
        assert_eq!(back.saved_at, 42);
        assert_eq!(back.pending, draft().pending);
        assert_eq!(back.reviewer, draft().reviewer);
        assert_eq!(back.brief, draft().brief);
        clear(&d).unwrap();
        assert!(load(&d).is_none());
        clear(&d).unwrap();
    }

    #[test]
    fn a_cancelled_connection_leaves_the_draft_as_it_was() {
        let d = dir("cancel");
        save(&d, draft(), 1).unwrap();
        // The person backed out of connecting: nothing is cleared, and the role still waits.
        let back = load(&d).unwrap();
        assert_eq!(back.pending.unwrap().role, "reviewer");
        // They pick a connected model for that role, and the wait goes with the next save.
        let mut next = draft();
        next.reviewer = choice("R12", "mistralai/mistral-small-2603");
        next.pending = None;
        save(&d, next, 2).unwrap();
        assert!(load(&d).unwrap().pending.is_none());
    }

    #[test]
    fn a_key_in_the_brief_or_a_blocked_or_unknown_choice_is_never_written() {
        let d = dir("refuse");
        save(&d, draft(), 1).unwrap();
        let mut leaky = draft();
        leaky.brief =
            "Use sk-ant-api03-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789AbCdEfGhIjKlMnOp to write it."
                .into();
        assert!(save(&d, leaky, 2).unwrap_err().contains("looks like a key"));
        let mut odd = draft();
        odd.reviewer = choice("R12", "Not A Model");
        assert!(save(&d, odd, 3).unwrap_err().contains("reviewer"));
        let mut plan_funded = draft();
        plan_funded.pending = Some(Pending {
            role: "writer".into(),
            route: "R2".into(),
        });
        assert!(save(&d, plan_funded, 4).is_err());
        let mut excluded = draft();
        excluded.writer = choice("R12", "anthropic/claude-fable-5.2");
        assert!(save(&d, excluded, 5).is_err());
        // The earlier draft is still there, untouched.
        assert_eq!(load(&d).unwrap().saved_at, 1);
        assert!(!std::fs::read_to_string(d.join(FILE))
            .unwrap()
            .contains("sk-ant"));
    }
}
