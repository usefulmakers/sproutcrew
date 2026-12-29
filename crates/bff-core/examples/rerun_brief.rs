//! Runs a past project's brief again as a new project, on the guides in this build: the same brief, sources,
//! skills and notes, the same workflow and crew, through the app's own engines, stop rules and spend books, and
//! then makes the final files as the app does. The new project is made in the app's projects folder, so it can be
//! opened in the app afterwards. Do not open it in the app while this runs.
//!
//! Run: cargo run -p bff-core --example rerun_brief -- <old project> <new project> <workflow> \
//!        <writer route> <writer model> <checker route> <checker model> "<why it was approved>" [only step]
//! With an only step, such as web_research, no other step is sent and no sources are added. The step must not
//! need an earlier one.
//! The first live use was docs/issues.md 165, at Nitish's "Rerun the brief first".

use bff_core::api_engine::ApiEngine;
use bff_core::app::App;
use bff_core::claude_engine::ClaudeEngine;
use bff_core::codex_engine::CodexEngine;
use bff_core::engine::{Engine, Next, RoutedEngine};
use bff_core::http::HttpClient;
use bff_core::keychain::Keychain;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// A step's time limit, as in the app.
const STEP_SECS: u64 = 600;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn read_json(p: &Path) -> Value {
    std::fs::read_to_string(p)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

fn engine(data: &Path, home: &str, cancel: &Arc<AtomicBool>) -> Box<dyn Engine> {
    bff_core::profile::set_bridge(true);
    let cfg = std::fs::read_to_string(data.join("api-routes.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| bff_core::apiconfig::parse(&v).ok())
        .unwrap_or_default();
    let keys = Keychain::new();
    let states = bff_core::apiconfig::states_with(&cfg, &|n| keys.present(n), &|r| {
        bff_core::connections::refused(data, r)
    });
    let dollars = Arc::new(Mutex::new(
        bff_core::spend::SpendBook::open(&data.join("spend.json")).expect("spend book"),
    ));
    let tokens = Arc::new(Mutex::new(
        bff_core::spend::SpendBook::open_unit(
            &data.join("tokens.json"),
            bff_core::spend::Unit::Tokens,
        )
        .expect("tokens book"),
    ));
    let engines = bff_core::apiconfig::ready_engines_from(states, &cfg, &mut |p, c| {
        let e = ApiEngine::new(
            p,
            Box::new(HttpClient::for_models(&[p.host()])),
            Box::new(Keychain::new()),
            c.bounds,
            c.prices,
            c.allowance_micro,
        );
        let e = if p == bff_core::apiroute::Provider::OpenRouter {
            let (a, b, c2) = (data.to_path_buf(), data.to_path_buf(), data.to_path_buf());
            e.with_output_limits(Arc::new(move |m: &str| {
                bff_core::catalog::load(&a)?.find(m)?.max_output
            }))
            .with_project_limit(Arc::new(move |m: &str| {
                let m = bff_core::catalog::load(&b)?.find(m)?.clone();
                Some((m.input_per_mtok?, m.output_per_mtok?))
            }))
            .with_image_models(Arc::new(move |m: &str| {
                bff_core::catalog::load(&c2)
                    .and_then(|c| c.find(m).map(|x| x.sees_images))
                    .unwrap_or(false)
            }))
        } else {
            e
        };
        if c.token_mode {
            e.token_mode().with_book(tokens.clone())
        } else {
            e.with_book(dollars.clone())
        }
    });
    let found = |name: &str| bff_core::tools::find(name, home, None).map(|(p, _)| p);
    let codex: Box<dyn Engine> = Box::new(CodexEngine {
        codex: found("codex").expect("Codex was not found"),
        home: home.to_string(),
        scratch: data.join("scratch"),
        state_dir: data.to_path_buf(),
        lead_model: "gpt-6.1-terra".into(),
        lead_effort: bff_core::codex::DEFAULT_CODEX_EFFORT.into(),
        timeout_secs: STEP_SECS,
        cancel: cancel.clone(),
    });
    let claude: Box<dyn Engine> = Box::new(ClaudeEngine {
        claude: found("claude").expect("Claude Code was not found"),
        home: home.to_string(),
        scratch: data.join("scratch-claude"),
        state_dir: data.to_path_buf(),
        timeout_secs: STEP_SECS,
        cancel: cancel.clone(),
    });
    let mut routed = RoutedEngine::new(codex, claude).with_cancel(cancel.clone());
    for (route, e) in engines {
        routed = routed.with_route(route, e);
    }
    Box::new(routed)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // `--export <project>`: the files from the final step, as the Export button makes them, without waiting on
    // details the final step marked as missing.
    if a.len() == 2 && a[0] == "--export" {
        let home = std::env::var("HOME").unwrap_or_default();
        let data = PathBuf::from(&home).join("Library/Application Support/app.sproutcrew.mac");
        let root = data.join("projects").join(&a[1]);
        let finish = std::fs::read_dir(root.join("artifacts"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("finish-")
            })
            .expect("a final step result");
        let text = std::fs::read_to_string(finish).unwrap();
        let tools = bff_core::clientfiles::Tools::detect(&home);
        let out = std::env::temp_dir().join(format!("sproutcrew-files-{}", a[1]));
        let _ = std::fs::remove_dir_all(&out);
        let made = bff_core::clientfiles::make(
            &tools,
            &out,
            &a[1],
            "",
            Some(&text),
            Some(&bff_core::package::deck_from_document(&text)),
        );
        return match made {
            Ok((files, notes)) => {
                for f in files {
                    println!("{} {}", f.kind, f.path.display());
                }
                println!("notes: {notes:?}");
            }
            Err(e) => println!("files failed: {e}"),
        };
    }
    if a.len() != 8 && a.len() != 9 {
        return println!("usage: rerun_brief <old> <new> <workflow> <writer route> <writer model> <checker route> <checker model> <why> [only step]");
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let data = PathBuf::from(&home).join("Library/Application Support/app.sproutcrew.mac");
    let old = data.join("projects").join(&a[0]);
    if data.join("projects").join(&a[1]).exists() {
        return println!("{} already exists", a[1]);
    }
    let brief = read_json(&old.join("project.json"))["brief"]
        .as_str()
        .expect("old brief")
        .to_string();
    let mut app = App::new(data.join("projects"));
    app.create_project(&a[1], &brief, now()).unwrap();
    // The same sources, as files named after the pages they came from.
    let tmp = std::env::temp_dir().join(format!("sproutcrew-rerun-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let only = a.get(8);
    for e in std::fs::read_dir(old.join("sources"))
        .unwrap()
        .flatten()
        .filter(|_| only.is_none())
    {
        let snap = read_json(&e.path().join("snapshot.json"));
        let origin = snap["origin"].as_str().unwrap_or("source");
        let name = origin
            .trim_start_matches("https://")
            .trim_start_matches("www.")
            .trim_end_matches('/')
            .replace('/', "-");
        let file = tmp.join(format!("{name} home page.md"));
        std::fs::copy(e.path().join("original.md"), &file).unwrap();
        println!(
            "source {}: {:?}",
            file.display(),
            app.add_source_path(file.to_str().unwrap()).map(|_| "added")
        );
    }
    for s in read_json(&old.join("selection.json"))["skills"]
        .as_array()
        .cloned()
        .unwrap_or_default()
    {
        let name = s["name"].as_str().unwrap_or_default();
        println!(
            "skill {name}: {:?}",
            app.select_tool(Path::new(&home), "skill", name)
        );
    }
    if let Some(rules) = read_json(&old.join("exercise.json"))["text"].as_str() {
        app.set_exercise_rules(rules, now()).unwrap();
    }
    app.use_workflow(
        &a[2],
        (a[3].as_str(), a[4].as_str(), "medium"),
        (a[5].as_str(), a[6].as_str(), "medium"),
        now(),
    )
    .unwrap();
    app.set_web_research(true, now()).unwrap();
    app.set_runnable(vec!["R1".into(), "R2".into(), "R12".into()]);
    app.approve(&a[7], now()).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let mut e = engine(&data, &home, &cancel);
    let started = std::time::Instant::now();
    loop {
        app.skip_steps_without_input(now()).unwrap();
        let mut ready = app.ready_stages().unwrap();
        if let Some(only) = only {
            ready.retain(|s| s == only);
            if ready.is_empty() {
                return println!("{only} is not ready to run, so nothing was sent");
            }
        }
        if ready.is_empty() {
            break;
        }
        for step in ready {
            let t = std::time::Instant::now();
            let (mut who, mut used) = (None, 0);
            let outcome = loop {
                let p = match app.begin_stage(&step, who.take(), used, now()) {
                    Ok(p) => p,
                    Err(err) => break Err(err),
                };
                let (result, secs) = bff_core::engine::run_prepared(e.as_mut(), &p);
                match app.end_stage(p, result, secs, now()) {
                    Ok(Next::Over(o)) => break Ok(o),
                    Ok(Next::Again {
                        who: next,
                        fallbacks_used,
                    }) => {
                        println!("  {step}: moved to {} {}", next.route, next.model);
                        who = Some(next);
                        used = fallbacks_used;
                    }
                    Err(err) => break Err(err),
                }
            };
            let s = app.state("rerun").unwrap_or(Value::Null);
            match outcome {
                Ok(o) if o.artifact.is_some() => {
                    println!(
                        "{step}: done in {}s, spent {}",
                        t.elapsed().as_secs(),
                        s["meters"]["api_dollars"].as_str().unwrap_or("?")
                    );
                    if only.is_some() {
                        return println!("only {step} was run, as asked");
                    }
                }
                Ok(o) => return println!("STOPPED at {step}: {}", o.note),
                Err(err) => return println!("STOPPED at {step}: {err}"),
            }
        }
    }
    println!("all steps done in {} min", started.elapsed().as_secs() / 60);
    let tools = bff_core::clientfiles::Tools::detect(&home);
    match app.final_files(&tools) {
        Ok(v) => println!(
            "files: {}",
            serde_json::to_string_pretty(&v["files"]).unwrap()
        ),
        Err(err) => println!("files failed: {err}"),
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
