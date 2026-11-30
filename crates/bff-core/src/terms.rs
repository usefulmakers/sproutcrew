//! Whether the person has agreed to the current terms. The app asks before it is used, and refuses to approve a
//! plan until they have. Only the version and the time of agreement are kept, in the app's data folder.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// The version of the terms the app shows. It matches `TERMS_VERSION` in the interface's `termsText.ts`.
pub const VERSION: &str = "2026-11-28";
const FILE: &str = "terms.json";

#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct Agreed {
    version: String,
    agreed_at: u64,
}

/// True when the current version was agreed to on this Mac.
pub fn agreed(data: &Path) -> bool {
    std::fs::read_to_string(data.join(FILE))
        .ok()
        .and_then(|t| serde_json::from_str::<Agreed>(&t).ok())
        .is_some_and(|a| a.version == VERSION)
}

/// Records agreement to the current version.
pub fn agree(data: &Path, now: u64) -> Result<(), String> {
    std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&Agreed {
        version: VERSION.to_string(),
        agreed_at: now,
    })
    .map_err(|e| e.to_string())?;
    let tmp = data.join("terms.json.tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, data.join(FILE)).map_err(|e| e.to_string())
}

/// The refusal while the terms are not agreed to.
pub const NOT_AGREED: &str =
    "Agree to the SproutCrew terms before approving a plan. They open when the app starts.";

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("bff-terms-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn nothing_is_agreed_until_the_current_version_is_recorded() {
        let d = dir("new");
        assert!(!agreed(&d), "a new install has agreed to nothing");
        agree(&d, 1_795_000_000).unwrap();
        assert!(agreed(&d));
        let saved = std::fs::read_to_string(d.join(FILE)).unwrap();
        assert!(
            saved.contains(VERSION) && saved.contains("1795000000"),
            "{saved}"
        );
    }

    #[test]
    fn an_older_version_or_an_unreadable_record_asks_again() {
        let d = dir("old");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(FILE), r#"{"version": "2026-01-01", "agreed_at": 1}"#).unwrap();
        assert!(!agreed(&d), "a new version of the terms is agreed to again");
        std::fs::write(d.join(FILE), "not json").unwrap();
        assert!(!agreed(&d));
    }

    #[test]
    fn the_version_matches_the_one_the_interface_shows() {
        let ui = include_str!("../../bff-app/ui/src/termsText.ts");
        assert!(
            ui.contains(&format!("TERMS_VERSION = \"{VERSION}\"")),
            "bff-core and termsText.ts must name the same version"
        );
    }
}
