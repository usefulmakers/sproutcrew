//! A short live check of the crew workflow on OpenRouter: for each model, one draft and one structured second
//! opinion of that draft, through the same project, approval, prompt and report checks the app uses. It uses the
//! real key item and the app's token cap, so what it uses is recorded there. Projects are made in a temporary
//! folder, never in the app's own. It stops at the first refused key, empty account or limit, and when the cost
//! the provider reports passes STOP_USD.
//! Run: cargo run -p bff-core --example crew_live -- [model ...]

use bff_core::api_engine::ApiEngine;
use bff_core::app::App;
use bff_core::http::HttpClient;
use bff_core::keychain::Keychain;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// The most this check may cost in all, as OpenRouter reports it.
const STOP_USD: f64 = 0.15;
/// One step's time limit, from the stop rules for a check of mechanics.
const STEP_SECS: u64 = 180;

const MODELS: &[&str] = &[
    "qwen/qwen3.8-flash",
    "deepseek/deepseek-v4.1-flash",
    "mistralai/mistral-small-2603",
    "meta-llama/llama-4-maverick",
    "google/gemma-4-31b-it",
    "z-ai/glm-5.3-flash",
    "minimax/minimax-m3.1-flash",
    "x-ai/grok-4.7",
    "google/gemini-3.6-flash",
];

fn dollars(state: &Value) -> f64 {
    state["meters"]["api_dollars"]
        .as_str()
        .and_then(|s| s.trim_start_matches('$').split(' ').next()?.parse().ok())
        .unwrap_or(0.0)
}

fn main() {
    let home = std::env::var("HOME").unwrap_or_default();
    let data =
        std::path::PathBuf::from(&home).join("Library/Application Support/app.sproutcrew.mac");
    let cfg = std::fs::read_to_string(data.join("api-routes.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| bff_core::apiconfig::parse(&v).ok())
        .unwrap_or_default();
    let Some(c) = cfg.get("R12") else {
        return println!("R12 is not set up in api-routes.json");
    };
    if !Keychain::new().present("openrouter-api") {
        return println!("no OpenRouter key item");
    }
    let tokens = Arc::new(Mutex::new(
        bff_core::spend::SpendBook::open_unit(
            &data.join("tokens.json"),
            bff_core::spend::Unit::Tokens,
        )
        .expect("tokens book"),
    ));
    let want: Vec<String> = std::env::args().skip(1).collect();
    let base = std::env::temp_dir().join(format!("sproutcrew-crew-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("projects")).unwrap();
    // A tighter output limit than the app's own, so a check cannot run long.
    let mut bounds = c.bounds;
    bounds.max_output_tokens = bounds.max_output_tokens.min(2_000);
    let mut total = 0.0;
    for (i, model) in MODELS.iter().enumerate() {
        if !want.is_empty() && !want.iter().any(|w| w == model) {
            continue;
        }
        if bff_core::route::is_excluded(model) {
            println!("{model}: excluded, not run");
            continue;
        }
        let provider = bff_core::apiroute::Provider::OpenRouter;
        let mut engine = ApiEngine::new(
            provider,
            Box::new(HttpClient::for_models(&[provider.host()])),
            Box::new(Keychain::new()),
            bounds,
            c.prices,
            c.allowance_micro,
        );
        if c.token_mode {
            engine = engine.token_mode();
        }
        let mut engine = engine.with_book(tokens.clone());
        let mut app = App::new(base.join("projects"));
        let name = format!("live{i}");
        let brief = "Write a note of two or three sentences on why a small bakery should offer a weekly bread subscription. Say that 12 loaves and 13 loaves make 25 loaves.";
        app.create_project(&name, brief, 1).unwrap();
        app.save_plan(
            json!({"brief": brief,
                "stages": [{"id": "draft", "title": "Draft", "owner_role": "writer"}],
                "team": [
                    {"role": "writer", "route": "R12", "model": model, "effort": "low"},
                    {"role": "critic", "route": "R12", "model": model, "effort": "low"}]}),
            2,
        )
        .unwrap();
        app.approve("live check", 3).unwrap();

        let started = std::time::Instant::now();
        let wrote = app.run_stage(&mut engine, "draft", 4);
        let write_secs = started.elapsed().as_secs();
        let (write_ok, write_note) = match &wrote {
            Ok(o) => (o.artifact.is_some(), o.note.clone()),
            Err(e) => (false, e.clone()),
        };
        let words = wrote
            .ok()
            .and_then(|o| o.artifact)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| t.split_whitespace().count())
            .unwrap_or(0);
        let mut review = "not run".to_string();
        let mut review_secs = 0;
        if write_ok && write_secs <= STEP_SECS {
            let started = std::time::Instant::now();
            review = match app.review(&mut engine, "draft", "critic", 5) {
                Ok(v) => format!(
                    "{} ({} findings)",
                    v["outcome"].as_str().unwrap_or("?"),
                    v["findings"].as_array().map_or(0, Vec::len)
                ),
                Err(e) => format!("refused: {}", e.chars().take(140).collect::<String>()),
            };
            review_secs = started.elapsed().as_secs();
        }
        let state = app.state("live").unwrap();
        let cost = dollars(&state);
        total += cost;
        println!(
            "{model}\n  write: {} in {write_secs}s, {words} words{}\n  review: {review} in {review_secs}s\n  tokens {}, cost {} (running total ${total:.4})",
            if write_ok { "ok" } else { "FAILED" },
            if write_ok { String::new() } else { format!(", note: {}", write_note.chars().take(200).collect::<String>()) },
            state["meters"]["tokens"].as_str().unwrap_or("?"),
            state["meters"]["api_dollars"].as_str().unwrap_or("?"),
        );
        let stop = |why: &str| println!("STOPPED: {why}. No further model was run.");
        let note = format!("{write_note} {review}").to_lowercase();
        if note.contains("api key was refused")
            || note.contains("credit")
            || note.contains("key limit")
        {
            return stop("the provider refused the key or the account");
        }
        if note.contains("daily") {
            return stop("a daily limit was reached");
        }
        if write_secs > STEP_SECS || review_secs > STEP_SECS {
            return stop("a step passed its time limit");
        }
        if total > STOP_USD {
            return stop("the reported cost passed the limit for this check");
        }
    }
    let s = tokens.lock().unwrap().status();
    println!(
        "done. reported cost ${total:.4}. token cap: {} used of {}",
        s.spent, s.cap
    );
    let _ = std::fs::remove_dir_all(&base);
}
