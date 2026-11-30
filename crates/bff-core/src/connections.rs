//! What is remembered about a provider connection between runs, apart from the key itself, which stays in the
//! Keychain. Today that is one fact: the provider refused the saved key. A refused route is not run again, and
//! shows as needing to be connected again, until the person saves a key for it. The file holds no secret.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub const FILE: &str = "connections.json";

/// The sentence the API engine writes when a provider answers 401 or 403. [`crate::fallback`] reads it as a safety
/// stop, so no stand-in is tried.
pub const REFUSED_NOTE: &str = "billing route stop: the API key was refused";

fn read(data: &Path) -> BTreeMap<String, u64> {
    std::fs::read_to_string(data.join(FILE))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["refused"].as_object().cloned())
        .map(|o| {
            o.into_iter()
                .filter_map(|(route, when)| Some((route, when.as_u64()?)))
                .collect()
        })
        .unwrap_or_default()
}

fn write(data: &Path, refused: &BTreeMap<String, u64>) -> Result<(), String> {
    let path = data.join(FILE);
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, json!({ "refused": refused }).to_string())
        .and_then(|()| std::fs::rename(&temporary, &path))
        .map_err(|e| e.to_string())
}

/// Whether the provider refused this route's saved key and no key has been saved since.
pub fn refused(data: &Path, route: &str) -> bool {
    read(data).contains_key(route)
}

/// Records that the provider refused the route's key. Only API routes are recorded.
pub fn mark_refused(data: &Path, route: &str, now: u64) -> Result<(), String> {
    if crate::apiroute::Provider::for_route(route).is_none() {
        return Ok(());
    }
    let mut all = read(data);
    all.entry(route.to_string()).or_insert(now);
    write(data, &all)
}

/// Whether any route's key is still refused.
pub fn any_refused(data: &Path) -> bool {
    !read(data).is_empty()
}

/// Forgets a refusal, when a key is saved or removed for the route.
pub fn clear(data: &Path, route: &str) -> Result<(), String> {
    let mut all = read(data);
    if all.remove(route).is_some() {
        write(data, &all)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("bff-conn-{}-{tag}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_refused_key_is_remembered_across_a_restart_until_a_key_is_saved() {
        let d = dir("refused");
        assert!(!refused(&d, "R3"));
        mark_refused(&d, "R3", 10).unwrap();
        mark_refused(&d, "R3", 20).unwrap();
        // Read again from the file, as after a restart. The first time is kept.
        assert!(refused(&d, "R3") && !refused(&d, "R5"));
        assert!(std::fs::read_to_string(d.join(FILE))
            .unwrap()
            .contains("\"R3\":10"));
        assert!(any_refused(&d));
        clear(&d, "R3").unwrap();
        assert!(!refused(&d, "R3") && !any_refused(&d));
        clear(&d, "R3").unwrap();
    }

    #[test]
    fn only_api_routes_are_recorded_and_a_damaged_file_reads_as_nothing() {
        let d = dir("odd");
        mark_refused(&d, "R2", 1).unwrap();
        assert!(!d.join(FILE).exists());
        std::fs::write(d.join(FILE), "not json").unwrap();
        assert!(!refused(&d, "R12"));
        mark_refused(&d, "R12", 2).unwrap();
        assert!(refused(&d, "R12"));
    }
}
