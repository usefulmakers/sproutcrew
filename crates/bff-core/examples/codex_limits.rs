//! Prints what Codex answers about its plan limits and credit balance, with the account ID removed. It sends no
//! turn and spends nothing. Run: cargo run -p bff-core --example codex_limits -- <codex path>
use bff_core::codex_engine::CodexEngine;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn main() {
    let Some(codex) = std::env::args().nth(1) else {
        return println!("usage: codex_limits <codex path>");
    };
    let home = std::env::var("HOME").unwrap_or_default();
    let data = PathBuf::from(&home).join("Library/Application Support/app.sproutcrew.mac");
    let e = CodexEngine {
        codex: PathBuf::from(codex),
        home,
        scratch: data.join("scratch"),
        state_dir: data,
        lead_model: "gpt-6.1-terra".into(),
        lead_effort: bff_core::codex::DEFAULT_CODEX_EFFORT.into(),
        timeout_secs: 60,
        cancel: Arc::new(AtomicBool::new(false)),
    };
    match e.raw_limits() {
        Ok(v) => println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default()),
        Err(why) => println!("refused: {why}"),
    }
}
