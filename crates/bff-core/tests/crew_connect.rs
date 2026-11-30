//! The crew workflow end to end against a scripted HTTP double: a writer and a reviewer from different makers on
//! one connection, Write → Review → Revise, a second project on the same connection, and the ways it must stop.
//! No key, no network and no model: this tests requests, approval and records, not what a model would write.

use bff_core::{
    api_engine::{ApiEngine, ApiTransport, PostFailure},
    apiroute::Provider,
    app::App,
    connector::{Credential, Credentials},
    engine::{RoutedEngine, SubscriptionUnavailable},
};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

const WRITER: &str = "anthropic/claude-haiku-5.5";
const REVIEWER: &str = "mistralai/mistral-small-2603";

struct Keys;
impl Credentials for Keys {
    fn get(&self, _: &str) -> Option<Credential> {
        Some(Credential::new("test-key-only", &[]))
    }
}

/// How the scripted reviewer answers.
#[derive(Clone, Copy, PartialEq)]
enum Reviewer {
    /// A report on the version it was sent, with one finding.
    Finds,
    /// Prose with no report in it.
    Prose,
    /// A report whose finding has no evidence, so it does not match the report's shape.
    BadShape,
    /// A report about some other version.
    WrongVersion,
}

#[derive(Clone)]
struct Script {
    sent: Arc<Mutex<Vec<Value>>>,
    reviewer: Arc<Mutex<Reviewer>>,
    /// A status to answer every request with instead of a reply.
    status: Arc<Mutex<Option<u16>>>,
}

impl Script {
    fn new() -> Script {
        Script {
            sent: Arc::default(),
            reviewer: Arc::new(Mutex::new(Reviewer::Finds)),
            status: Arc::default(),
        }
    }
    fn count(&self) -> usize {
        self.sent.lock().unwrap().len()
    }
    fn models(&self) -> Vec<String> {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .map(|b| b["model"].as_str().unwrap().to_string())
            .collect()
    }
}

impl ApiTransport for Script {
    fn post(
        &mut self,
        url: &str,
        _: &[(String, String)],
        body: &Value,
    ) -> Result<(u16, Value), PostFailure> {
        assert_eq!(url, "https://openrouter.ai/api/v1/chat/completions");
        self.sent.lock().unwrap().push(body.clone());
        if let Some(status) = *self.status.lock().unwrap() {
            return Ok((status, json!({"error": {"message": "no"}})));
        }
        let text = body["messages"].to_string();
        let reply = if text.contains("You are a reviewer on a team") {
            let sha: String = text
                .split("Its SHA-256 is ")
                .nth(1)
                .map(|x| x.chars().take(64).collect())
                .unwrap();
            // The reviewer was sent the draft itself, as data.
            assert!(text.contains("The total is 25."), "the draft was not sent");
            match *self.reviewer.lock().unwrap() {
                Reviewer::Finds => json!({"reviewed_sha256": sha, "findings": [
                    {"id": "sum", "claim": "The total should be 20.", "evidence": "The total is 25."}]})
                .to_string(),
                Reviewer::Prose => "Looks good to me. Ship it.".to_string(),
                Reviewer::BadShape => {
                    json!({"reviewed_sha256": sha, "findings": [{"id": "sum", "claim": "Wrong."}]})
                        .to_string()
                }
                Reviewer::WrongVersion => json!({"reviewed_sha256": "0".repeat(64), "findings": []})
                    .to_string(),
            }
        } else if text.contains("Findings:") {
            assert!(text.contains("The total is 25."), "the draft was not sent");
            "The total is 20.\n".to_string()
        } else {
            "The total is 25.\n".to_string()
        };
        Ok((
            200,
            json!({"choices": [{"finish_reason": "stop", "message": {"content": reply}}],
                "usage": {"prompt_tokens": 400, "completion_tokens": 50}}),
        ))
    }
}

/// A data folder with `projects` inside it, as the app lays it out, so each test has its own request limits file.
fn data(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("sproutcrew-crew-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("projects")).unwrap();
    d
}

fn engine(script: &Script) -> ApiEngine {
    let c = bff_core::apiconfig::parse(
        &json!({"R12": {"max_input_tokens": 100000, "max_output_tokens": 8000}}),
    )
    .unwrap()["R12"]
        .clone();
    ApiEngine::new(
        Provider::OpenRouter,
        Box::new(script.clone()),
        Box::new(Keys),
        c.bounds,
        c.prices,
        c.allowance_micro,
    )
    .token_mode()
}

fn plan(writer: (&str, &str), reviewer: (&str, &str)) -> Value {
    json!({"brief": "Write a note with the total.",
        "stages": [{"id": "draft", "title": "Draft", "owner_role": "writer"}],
        "team": [
            {"role": "writer", "route": writer.0, "model": writer.1, "effort": "low"},
            {"role": "critic", "route": reviewer.0, "model": reviewer.1, "effort": "low"}]})
}

fn approved(app: &mut App, name: &str, now: u64) {
    app.create_project(name, "Write a note with the total.", now)
        .unwrap();
    app.save_plan(plan(("R12", WRITER), ("R12", REVIEWER)), now + 1)
        .unwrap();
    let seen = app.approval_preview().unwrap();
    app.approve_seen(name, &seen, "Tester", now + 2).unwrap();
}

/// Write, review, accept the finding, revise. Returns the state afterwards.
fn write_review_revise(app: &mut App, e: &mut ApiEngine, now: u64) -> Value {
    assert!(app.run_stage(e, "draft", now).unwrap().artifact.is_some());
    let r = app.review(e, "draft", "critic", now + 1).unwrap();
    assert_eq!(r["outcome"], "open");
    assert_eq!(r["findings"], json!(["sum"]));
    app.decide("draft", "sum", "accept", "", now + 2).unwrap();
    let base = app.state("live").unwrap()["review"]["draft"]["head"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(app.revise(e, "draft", "writer", &base, now + 3).unwrap(), 2);
    app.state("live").unwrap()
}

#[test]
fn two_projects_finish_write_review_revise_on_one_connection_with_no_handoff_by_the_person() {
    let d = data("two");
    let mut app = App::new(d.join("projects"));
    let script = Script::new();
    // One engine, made once: the same connection serves both roles and both projects.
    let mut e = engine(&script);

    approved(&mut app, "first", 1);
    let s = write_review_revise(&mut app, &mut e, 10);
    // The writer wrote, the reviewer from another maker reviewed, the writer revised.
    assert_eq!(script.models(), [WRITER, REVIEWER, WRITER]);
    assert_eq!(s["review"]["draft"]["version"], 2);
    assert_eq!(s["crew"]["binding"][0]["maker_name"], "Anthropic");
    assert_eq!(s["crew"]["binding"][1]["maker_name"], "Mistral AI");
    assert_eq!(s["crew"]["binding"][1]["host"], "openrouter.ai");
    assert_eq!(s["crew"]["binding"][1]["funding"], "api");
    // Who did each step: every task is on record with the route and model that ran it.
    let who: Vec<String> = ["t1", "t2", "t3"]
        .iter()
        .map(|t| s["timings"][t]["model"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(who, [WRITER, REVIEWER, WRITER]);
    // What changed is on record without asking a model: the decision log names the finding and the change.
    let log = app.export_decision_log(20).unwrap();
    let text = std::fs::read_to_string(log["path"].as_str().unwrap()).unwrap();
    assert!(text.contains("[sum] The total should be 20."), "{text}");
    assert!(text.contains("finding sum of draft") && text.contains("**accept**"));
    assert!(
        text.contains(&format!("by writer on {WRITER} (R12)"))
            && text.contains("- The total is 25.\n+ The total is 20."),
        "{text}"
    );

    approved(&mut app, "second", 30);
    let s2 = write_review_revise(&mut app, &mut e, 40);
    assert_eq!(s2["review"]["draft"]["version"], 2);
    assert_eq!(script.count(), 6);
    // The first project is as it was left.
    app.open_project("first").unwrap();
    assert_eq!(app.state("live").unwrap()["review"], s["review"]);
}

#[test]
fn a_malformed_review_counts_for_nothing_and_cannot_lead_to_a_revision() {
    let d = data("malformed");
    let mut app = App::new(d.join("projects"));
    let script = Script::new();
    let mut e = engine(&script);
    approved(&mut app, "case", 1);
    app.run_stage(&mut e, "draft", 10).unwrap();
    let head = app.state("live").unwrap()["review"]["draft"]["head"].clone();

    for (i, kind) in [Reviewer::Prose, Reviewer::BadShape, Reviewer::WrongVersion]
        .into_iter()
        .enumerate()
    {
        *script.reviewer.lock().unwrap() = kind;
        let err = app
            .review(&mut e, "draft", "critic", 20 + i as u64)
            .unwrap_err();
        assert!(!err.is_empty());
        let s = app.state("live").unwrap();
        // Nothing to decide, the draft is unchanged, and no reviewer counts as having reviewed it.
        assert_eq!(s["review"]["draft"]["findings"], json!([]), "{err}");
        assert_eq!(s["review"]["draft"]["head"], head);
        assert_ne!(s["review"]["draft"]["reviewers"]["critic"], "valid");
    }
    let before = script.count();
    let base = head.as_str().unwrap();
    assert!(app
        .revise(&mut e, "draft", "writer", base, 30)
        .unwrap_err()
        .contains("no accepted findings"));
    assert_eq!(script.count(), before, "a refused revision sends nothing");
    // The requests that were made are still paid for and on record.
    let s = app.state("live").unwrap();
    assert!(s["timings"].as_object().unwrap().len() >= 4);
}

#[test]
fn work_cut_off_by_a_quit_is_recorded_as_failed_and_is_never_sent_again_on_its_own() {
    let d = data("interrupted");
    let script = Script::new();
    let mut e = engine(&script);
    {
        let mut app = App::new(d.join("projects"));
        approved(&mut app, "case", 1);
    }
    // The app stops after the step was handed out and before any answer was recorded.
    {
        let project = bff_core::workspace::Project::open(&d.join("projects").join("case")).unwrap();
        let mut studio = bff_core::flow::Studio::open(project).unwrap();
        studio.dispatch("draft", 5).unwrap();
    }
    let mut app = App::new(d.join("projects"));
    app.open_project("case").unwrap();
    let s = app.state("live").unwrap();
    assert!(
        s["failures"]["draft"]
            .as_str()
            .unwrap()
            .contains("interrupted"),
        "{}",
        s["failures"]
    );
    assert_eq!(script.count(), 0, "reopening sends nothing");
    assert_eq!(s["artifacts"], json!([]));
    // Opening it a second time does not record the same interruption twice.
    app.open_project("case").unwrap();
    let again = app.state("live").unwrap();
    assert_eq!(again["failures"], s["failures"]);
    assert_eq!(again["timings"], s["timings"]);
    // The person runs the step again: one request, one result.
    assert!(app
        .run_stage(&mut e, "draft", 9)
        .unwrap()
        .artifact
        .is_some());
    assert_eq!(script.count(), 1);
    assert_eq!(
        app.state("live").unwrap()["artifacts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_revoked_key_or_an_empty_account_stops_the_step_after_one_request_with_no_stand_in() {
    for (status, kind, told) in [(401u16, None, 1), (402, Some("out_of_credits"), 0)] {
        let d = data(&format!("stop-{status}"));
        let mut app = App::new(d.join("projects"));
        let script = Script::new();
        let refused = Arc::new(Mutex::new(0));
        let count = refused.clone();
        let mut e = engine(&script).with_refusal_hook(Arc::new(move || {
            *count.lock().unwrap() += 1;
        }));
        app.create_project("case", "Write a note with the total.", 1)
            .unwrap();
        // The writer has an approved stand-in on another route. A refusal must not use it.
        let mut p = plan(("R12", WRITER), ("R12", REVIEWER));
        p["fallbacks"] =
            json!([{"role": "writer", "route": "R5", "model": "gpt-6-luna", "effort": "low"}]);
        app.save_plan(p, 2).unwrap();
        let seen = app.approval_preview().unwrap();
        app.approve_seen("case", &seen, "Tester", 3).unwrap();
        *script.status.lock().unwrap() = Some(status);
        let out = app.run_stage(&mut e, "draft", 10).unwrap();
        assert!(out.artifact.is_none(), "{}", out.note);
        assert_eq!(script.count(), 1, "status {status}: no retry");
        assert_eq!(script.models(), [WRITER], "no stand-in was tried");
        assert_eq!(*refused.lock().unwrap(), told);
        let s = app.state("live").unwrap();
        assert_eq!(
            s["failure_kinds"]["draft"].as_str(),
            kind,
            "{}",
            s["failures"]
        );
        assert_eq!(s["stand_ins"], json!({}));
    }
}

#[test]
fn a_spent_project_budget_refuses_the_next_step_before_anything_is_sent() {
    let d = data("budget");
    let mut app = App::new(d.join("projects"));
    let script = Script::new();
    let mut e = engine(&script);
    approved(&mut app, "case", 1);
    // Room for one task. Setting a budget changes what was approved, so it is approved again.
    app.set_budget(1_000, 1_000).unwrap();
    let seen = app.approval_preview().unwrap();
    app.approve_seen("case", &seen, "Tester", 4).unwrap();
    app.run_stage(&mut e, "draft", 10).unwrap();
    assert_eq!(script.count(), 1);
    let err = app.review(&mut e, "draft", "critic", 11).unwrap_err();
    assert!(err.to_lowercase().contains("budget"), "{err}");
    assert_eq!(script.count(), 1, "nothing was sent past the budget");
}

#[test]
fn a_changed_service_address_or_model_needs_a_fresh_approval_before_anything_is_sent() {
    let d = data("funding");
    let limits = d.join("api-routes.json");
    let own = |url: &str| {
        std::fs::write(
            &limits,
            bff_core::apiconfig::with_custom_ai(None, url, "qwen3:8b").unwrap(),
        )
        .unwrap()
    };
    own("http://localhost:11434/v1");
    let mut app = App::new(d.join("projects"));
    let script = Script::new();
    let mut e = engine(&script);
    app.create_project("case", "Write a note with the total.", 1)
        .unwrap();
    app.save_plan(plan(("R13", "qwen3:8b"), ("R12", REVIEWER)), 2)
        .unwrap();
    let s = app.state("live").unwrap();
    assert_eq!(s["crew"]["binding"][0]["funding"], "local");
    assert_eq!(s["crew"]["binding"][0]["host"], "localhost:11434");
    assert_eq!(s["crew"]["binding"][0]["maker_name"], "Alibaba");
    assert_eq!(s["crew"]["independence"]["kind"], "no_check");
    let seen = app.approval_preview().unwrap();
    app.approve_seen("case", &seen, "Tester", 3).unwrap();
    assert_eq!(app.state("live").unwrap()["gate"], "allowed");

    // The same model name is now served from a paid service somewhere else.
    own("https://api.together.xyz/v1");
    let s = app.state("live").unwrap();
    assert_eq!(s["gate"], "plan_changed");
    assert_eq!(s["crew"]["binding"][0]["funding"], "own_service");
    let err = app.run_stage(&mut e, "draft", 10).unwrap_err();
    assert!(err.contains("Approve it again"), "{err}");
    // The approval the person read is no longer the current one, so it cannot be used either.
    assert!(app
        .approve_seen("case", &seen, "Tester", 11)
        .unwrap_err()
        .contains("changed after you read it"));

    // Back on this Mac, the old approval holds again; a different model does not.
    own("http://localhost:11434/v1");
    assert_eq!(app.state("live").unwrap()["gate"], "allowed");
    app.save_plan(plan(("R12", WRITER), ("R12", REVIEWER)), 12)
        .unwrap();
    assert!(app.run_stage(&mut e, "draft", 13).is_err());
    assert_eq!(script.count(), 0);
}

#[test]
fn a_plan_funded_route_cannot_be_approved_or_run_through_the_apps_entry_points() {
    let d = data("blocked");
    let mut app = App::new(d.join("projects"));
    let script = Script::new();
    app.create_project("case", "Write a note with the total.", 1)
        .unwrap();
    for (route, model, maker) in [
        ("R2", "claude-haiku-5-5", "Anthropic"),
        ("R1", "gpt-6-luna", "OpenAI"),
    ] {
        app.save_plan(plan((route, model), ("R12", REVIEWER)), 2)
            .unwrap();
        let s = app.state("live").unwrap();
        assert!(s["crew"]["blocked"].as_str().unwrap().contains(maker));
        assert_eq!(s["crew"]["binding"][0]["funding"], "plan");
        let seen = app.approval_preview().unwrap();
        let err = app.approve_seen("case", &seen, "Tester", 3).unwrap_err();
        assert!(
            err.contains("not available") && err.contains("Nothing was approved"),
            "{err}"
        );
        assert_eq!(app.state("live").unwrap()["gate"], "not_approved");
    }
    // Even with an approval on record from an older build, the route's engine sends nothing.
    app.approve("Tester", 4).unwrap();
    let mut routed = RoutedEngine::new(
        Box::new(SubscriptionUnavailable),
        Box::new(SubscriptionUnavailable),
    )
    .with_route("R12", Box::new(engine(&script)));
    let out = app.run_stage(&mut routed, "draft", 5).unwrap();
    assert!(out.artifact.is_none());
    assert!(out.note.contains("unavailable"), "{}", out.note);
    assert_eq!(script.count(), 0);
}
