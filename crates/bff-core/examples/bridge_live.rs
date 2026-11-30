//! A short live check of the personal bridge: one draft on one plan route and one structured second opinion on
//! the other, through a real project, with the person's own installed and signed-in tools. Nothing here reads a
//! sign-in. Each engine checks its own login and plan window first and refuses at 75 percent.
//! Run: cargo run -p bff-core --example bridge_live -- <claude path> <codex path> [writer route]

use bff_core::app::App;
use bff_core::claude_engine::ClaudeEngine;
use bff_core::codex_engine::CodexEngine;
use bff_core::engine::RoutedEngine;
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(claude), Some(codex)) = (args.first(), args.get(1)) else {
        return println!("usage: bridge_live <claude path> <codex path> [R1|R2]");
    };
    let writer_route = args.get(2).map(String::as_str).unwrap_or("R2");
    let home = std::env::var("HOME").unwrap_or_default();
    let data = PathBuf::from(&home).join("Library/Application Support/app.sproutcrew.mac");
    let cancel = Arc::new(AtomicBool::new(false));
    bff_core::profile::set_bridge(true);
    let mut engine = RoutedEngine::new(
        Box::new(CodexEngine {
            codex: PathBuf::from(codex),
            home: home.clone(),
            scratch: data.join("scratch"),
            state_dir: data.clone(),
            lead_model: "gpt-6.1-terra".into(),
            lead_effort: bff_core::codex::DEFAULT_CODEX_EFFORT.into(),
            timeout_secs: 180,
            cancel: cancel.clone(),
        }),
        Box::new(ClaudeEngine {
            claude: PathBuf::from(claude),
            home,
            scratch: data.join("scratch-claude"),
            state_dir: data.clone(),
            timeout_secs: 180,
            cancel,
        }),
    );
    let (writer, critic) = if writer_route == "R1" {
        (("R1", "gpt-6-luna"), ("R2", "claude-haiku-5-5"))
    } else {
        (("R2", "claude-haiku-5-5"), ("R1", "gpt-6-luna"))
    };
    let base = std::env::temp_dir().join(format!("sproutcrew-bridge-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("projects")).unwrap();
    let mut app = App::new(base.join("projects"));
    let brief = "Write a note of two or three sentences on why a small bakery should offer a weekly bread subscription. Say that 12 loaves and 13 loaves make 25 loaves.";
    app.create_project("bridge", brief, 1).unwrap();
    app.save_plan(
        json!({"brief": brief,
            "stages": [{"id": "draft", "title": "Draft", "owner_role": "writer"}],
            "team": [
                {"role": "writer", "route": writer.0, "model": writer.1, "effort": "low"},
                {"role": "critic", "route": critic.0, "model": critic.1, "effort": "low"}]}),
        2,
    )
    .unwrap();
    app.approve("live check", 3).unwrap();
    let started = std::time::Instant::now();
    let wrote = app.run_stage(&mut engine, "draft", 4);
    let (ok, note) = match &wrote {
        Ok(o) => (o.artifact.is_some(), o.note.clone()),
        Err(e) => (false, e.clone()),
    };
    println!(
        "write on {} {}: {} in {}s{}",
        writer.0,
        writer.1,
        if ok { "ok" } else { "FAILED" },
        started.elapsed().as_secs(),
        if ok {
            String::new()
        } else {
            format!(", note: {}", note.chars().take(400).collect::<String>())
        }
    );
    if ok {
        let started = std::time::Instant::now();
        let review = match app.review(&mut engine, "draft", "critic", 5) {
            Ok(v) => format!(
                "{} ({} findings)",
                v["outcome"].as_str().unwrap_or("?"),
                v["findings"].as_array().map_or(0, Vec::len)
            ),
            Err(e) => format!("refused: {}", e.chars().take(400).collect::<String>()),
        };
        println!(
            "review on {} {}: {review} in {}s",
            critic.0,
            critic.1,
            started.elapsed().as_secs()
        );
    }
    let state = app.state("live").unwrap();
    println!(
        "tokens {}, plan window {}, cost by route {}",
        state["meters"]["tokens"], state["meters"]["plan_window"], state["cost_by_route"]
    );
    let _ = std::fs::remove_dir_all(&base);
}
