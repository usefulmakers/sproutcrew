//! Asks Claude Code and Codex on this Mac what the app asks them: whether they are signed in, and which models they
//! offer. No prompt is sent, so no model runs and nothing is used.
use bff_core::{claude_engine::ClaudeEngine, codex_engine::CodexEngine, tools};

fn main() {
    let home = std::env::var("HOME").unwrap_or_default();
    let base = std::env::temp_dir().join(format!("sproutcrew-look-{}", std::process::id()));
    std::fs::create_dir_all(&base).expect("a scratch folder");
    let show = |name: &str, l: bff_core::model_lists::Look, began: std::time::Instant| {
        println!(
            "{name}: {:?} in {} ms",
            l.sign_in,
            began.elapsed().as_millis()
        );
        for m in l.models {
            println!("  {} ({})", m.name, m.efforts.join(", "));
        }
    };
    if let Some((path, _)) = tools::find("claude", &home, None) {
        let began = std::time::Instant::now();
        let e = ClaudeEngine {
            claude: path,
            home: home.clone(),
            scratch: base.join("claude"),
            state_dir: base.clone(),
            timeout_secs: 30,
            cancel: Default::default(),
        };
        show("Claude Code", e.look(), began);
    }
    if let Some((path, _)) = tools::find("codex", &home, None) {
        let began = std::time::Instant::now();
        let e = CodexEngine {
            codex: path,
            home,
            scratch: base.join("codex"),
            state_dir: base.clone(),
            lead_model: String::new(),
            lead_effort: String::new(),
            timeout_secs: 30,
            cancel: Default::default(),
        };
        show("Codex", e.look(), began);
    }
    let _ = std::fs::remove_dir_all(&base);
}
