//! Key-free bundled sample project so a first-time user can inspect a complete multi-step run,
//! second-check review, and real Word, PDF, PowerPoint, and Excel deliverables before connecting any AI key.
//! Uses zero network calls and zero provider credentials.

use crate::{
    app::App,
    engine::{Engine, ReplayEngine, Request, ReviewRun, WorkerResult, ARTIFACT_FILE},
    plan::Plan,
};
use serde_json::Value;

const BASE_NAME: &str = "sample-launch-plan";

const SAMPLE_BRIEF: &str = "Plan the 6-week launch of Northstar Desk, a native Mac menu-bar time tracker for independent consultants, with a $200 budget and a goal of 100 active weekly users. Decide our positioning, whether to invest in paid social ads, and provide a dated rollout plan, itemized budget table that adds up, and retention metrics.";

const SAMPLE_SOURCE: &str = r#"# Northstar Desk — Product Facts (Sample)

- Product: Northstar Desk (macOS 14+, Apple Silicon & Intel)
- Audience: Independent product, design, and engineering consultants billing 2–5 clients
- Pricing: Free for 1 client; $12/month or $96/year for unlimited clients and invoice export
- Core differentiator: 100% local SQLite storage, automatic active-window tagging, one-click Excel & PDF timesheets
- Launch budget: $200 hard cap
- Target: 100 retained weekly active users within 6 weeks of launch
- Launch window: January 12 – February 22, 2027
"#;

const STAGE_GATHER: &str = r#"# Market & Channel Research — Northstar Desk

## Target Buyer Context
Independent consultants bill by the hour or retainer and lose 3–5 hours per month reconstructing timesheets from calendars, Slack, and browser history. Existing cloud trackers require browser tabs, account logins, and monthly team plans priced at $15–$25 per seat.

## Competitive Landscape

| Competitor | Price / Month | Native Mac | Local-Only Data | Primary Weakness |
|---|---:|---|---|---|
| Toggl Track | $10 | Web wrapper | No | Requires cloud account and manual starts |
| Harvest | $12 | Menu-bar helper | No | Built for agency billing overhead |
| Timing | $11 | Yes | Optional | Complex rule setup for solo consultants |
| Northstar Desk | $12 | Yes | Yes | New entrant; zero organic brand awareness |

## Channel Benchmarks for a $200 Budget
- **Show HN & Mac indie forums**: Free distribution; strong launches drive 40–65 Mac downloads in 48 hours when paired with a 60-second demo video.
- **Focused Mac / indie-consultant newsletter slot**: $100–$120 for a single classified sponsorship reaching 12,000–18,000 subscribers (typical 1.5%–2.5% click rate).
- **Paid social ads (Instagram / Meta)**: Average B2B SaaS desktop CPC exceeds $2.40; a $200 budget yields fewer than 85 clicks and under 5 installs.
- **Creator & community seeding**: $40–$50 covers custom domain setup, demo recording polish, and 10 complimentary annual licenses for indie consultant reviewers.
"#;

const STAGE_WRITE_PLAN: &str = r#"# Northstar Desk 6-Week Launch Plan

## Executive Recommendation
Launch Northstar Desk as **the local-first Mac timesheet tool built for solo consultants**, focusing the full $200 budget on one targeted newsletter sponsorship, a high-craft Show HN and Product Hunt launch week, and direct seeding with 10 independent consultants. Do not spend any budget on paid social ads before reaching 100 weekly active users.

## Key Decisions

| Question | Decision | Rationale |
|---|---|---|
| Primary positioning | Local-first Mac timesheets for solo consultants | Beats cloud wrappers on speed, privacy, and zero-login setup |
| Paid Instagram / social ads | Decline for launch | $2.40+ desktop CPC burns $200 with fewer than 5 expected installs |
| Pricing lead | Free for 1 client, $96/year Pro | Removes trial friction while rewarding multi-client consultants |

## 6-Week Rollout Schedule (Jan 12 – Feb 22, 2027)

| Week | Dates | Milestone | Owner | Target Outcome |
|---|---|---|---|---|
| Week 1 | Jan 12 – Jan 18 | Ship demo video & seed 10 beta consultants | Founder | 8 active beta testers, 3 quotes |
| Week 2 | Jan 19 – Jan 25 | Show HN + Indie Mac forum launch | Founder | 45 new installs, 20 weekly active |
| Week 3 | Jan 26 – Feb 1 | Run Mac / consultant newsletter spot | Sponsorship | 40 new installs, 55 weekly active |
| Week 4 | Feb 2 – Feb 8 | Publish consultant invoice workflow guide | Founder | 20 new installs, 75 weekly active |
| Week 5 | Feb 9 – Feb 15 | Product Hunt launch + beta quote thread | Founder | 35 new installs, 95 weekly active |
| Week 6 | Feb 16 – Feb 22 | Follow-up onboarding emails & retention review | Founder | 100+ retained weekly active users |

## Itemized Launch Budget

| Channel | Spend | Expected Signups | Notes |
|---|---:|---:|---|
| Mac & Consultant Newsletter Spot | $120 | 40 | $3.00 / signup |
| Show HN & Product Hunt Demo Assets | $40 | 45 | $0.89 / signup |
| Beta Seeding & Custom Domain | $40 | 25 | $1.60 / signup |
| Total | $200 | 110 | $1.82 blended |

## Weekly Retention & Success Measures
- **Activation (Day 1)**: At least 60% of installers log 2+ client blocks within 24 hours.
- **Week-4 Retention**: At least 45% of activated users export a weekly Excel or PDF timesheet in Week 4.
- **Goal Gate**: Reach 100 weekly active Mac users by February 22, 2027, with at least 12 paid annual upgrades ($1,152 ARR).
"#;

const STAGE_REVIEW: &str = r#"Verdict: Fix first

1. Budget table check: The channel spends add up cleanly ($120 + $40 + $40 = $200) and signups total 110 ($1.82 blended cost per signup). Add an explicit contingency rule stating what to do if the newsletter slot under-delivers below 20 signups.
2. Retention risk: The rollout schedule shows 140 cumulative installs across 6 weeks to reach 100 weekly active users, which implies 71% retention—higher than the 45% Week-4 retention target listed below. Reconcile the target installs or add a referral loop in Weeks 4–6 so the retention math holds.
"#;

const STAGE_FINISH: &str = r#"# Northstar Desk 6-Week Launch Plan

## Executive Recommendation
Launch Northstar Desk on January 12, 2027 as **the local-first Mac timesheet tracker for independent consultants**. Concentrate the entire $200 budget on one high-signal Mac/consultant newsletter sponsorship ($120), Show HN and Product Hunt demo polish ($40), and direct seeding with 10 solo consultants ($40). Decline paid Instagram and social ads during this 6-week window so every dollar reaches desktop Mac buyers who bill multiple clients.

> A $200 desktop launch wins through high-trust consultant channels and crisp demo proof, not paid social impressions.

## Key Decisions

| Question | Decision | Rationale |
|---|---|---|
| Core positioning | Local-first Mac timesheets for solo consultants | Differentiates immediately from cloud trackers on speed and privacy |
| Paid social ads | Decline until post-100 WAU | Desktop B2B CPC ($2.40+) yields under 5 installs on a $200 budget |
| Packaging & pricing | Free for 1 client; $12/mo or $96/yr Pro | Zero-friction trial with natural upgrade trigger at client #2 |
| Channel fallback | Shift $60 to a second micro-newsletter if Slot 1 < 20 clicks | Protects acquisition volume without exceeding the $200 cap |

## 6-Week Rollout Schedule (Jan 12 – Feb 22, 2027)

| Week | Dates | Focus | Expected Installs | New Active Users |
|---|---|---|---:|---:|
| Week 1 | Jan 12 – Jan 18 | Seed 10 beta consultants & record 60s demo | 15 | 12 |
| Week 2 | Jan 19 – Jan 25 | Show HN + Mac indie forum launch | 75 | 36 |
| Week 3 | Jan 26 – Feb 1 | Targeted Mac / consultant newsletter spot | 55 | 24 |
| Week 4 | Feb 2 – Feb 8 | Publish consultant billing workflow guide + referral link | 35 | 12 |
| Week 5 | Feb 9 – Feb 15 | Product Hunt launch + founder demo thread | 50 | 14 |
| Week 6 | Feb 16 – Feb 22 | Onboarding check-ins & annual upgrade offer | 20 | 7 |
| Total | 6 weeks | Full launch program | 250 | 105 |

## Itemized Launch Budget

| Channel | Budget | Expected Installs | Notes |
|---|---:|---:|---|
| Mac & Consultant Newsletter Spot | $120 | 55 | $2.18 per install |
| Show HN & Product Hunt Demo Assets | $40 | 125 | $0.32 per install |
| Beta Seeding, Guide & Domain | $40 | 70 | $0.57 per install |
| Total | $200 | 250 | $0.80 blended CAC |

## Retention & Conversion Targets
- **Activation**: 60% of installers log 2 or more client sessions within 24 hours (150 activated users).
- **Week-4 Retention**: 45% of activated users export an Excel or PDF timesheet in Week 4, combining with Weeks 5–6 launches to sustain **105 weekly active users** by February 22, 2027.
- **Revenue Signal**: Convert at least 12 retained multi-client consultants to the $96/year Pro plan ($1,152 ARR), validating paid demand before expanding marketing spend.
"#;

struct SampleEngine;

impl Engine for SampleEngine {
    fn label(&self) -> &'static str {
        "sample"
    }

    fn propose_plan(&mut self, brief: &str) -> Result<(Plan, Vec<crate::meters::Entry>), String> {
        ReplayEngine.propose_plan(brief)
    }

    fn run_worker(&mut self, request: &Request) -> WorkerResult {
        let mut result = ReplayEngine.run_worker(request);
        let body = match request.step {
            "gather" => STAGE_GATHER,
            "write_plan" => STAGE_WRITE_PLAN,
            "review" => STAGE_REVIEW,
            "finish" => STAGE_FINISH,
            _ => STAGE_FINISH,
        };
        if let Err(e) = std::fs::write(request.task_dir.join(ARTIFACT_FILE), body) {
            result.completed = false;
            result.note = e.to_string();
        }
        result
    }

    fn run_review(&mut self, request: &Request, schema: &Value) -> ReviewRun {
        ReplayEngine.run_review(request, schema)
    }
}

fn unique_sample_name(app: &App) -> String {
    if !app.project_exists(BASE_NAME) {
        return BASE_NAME.to_string();
    }
    for n in 2..=999 {
        let cand = format!("{BASE_NAME}-{n}");
        if !app.project_exists(&cand) {
            return cand;
        }
    }
    format!("{BASE_NAME}-demo")
}

/// Creates a completed, key-free sample launch-plan project using zero network calls
/// and opens it so the person can inspect steps, second-check notes, and real Office exports.
pub fn create_sample_project(app: &mut App, now: u64) -> Result<String, String> {
    let name = unique_sample_name(app);
    app.create_project(&name, SAMPLE_BRIEF, now)?;
    app.add_source_bytes("northstar-facts.md", SAMPLE_SOURCE.as_bytes())?;
    app.use_workflow(
        "strategy_plan",
        ("R12", "openrouter/free", "medium"),
        ("R12", "openrouter/free", "high"),
        now,
    )?;
    app.approve("Sample walkthrough", now)?;
    let mut engine = SampleEngine;
    for _ in 0..16 {
        let ready = app.ready_stages()?;
        if ready.is_empty() {
            break;
        }
        for id in ready {
            app.run_stage(&mut engine, &id, now)?;
        }
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{clientfiles::Tools, quality};

    #[test]
    fn sample_project_completes_without_keys_passes_quality_and_exports_office_files() {
        let dir = std::env::temp_dir().join(format!(
            "bff-sample-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new(dir.clone());
        let name = app.create_sample_project(1_700_000_000).unwrap();
        assert_eq!(name, "sample-launch-plan");

        // Final artifact passes quality::check cleanly.
        let state = app.state("sample").unwrap();
        let finish_file = state["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .find(|a| a["name"] == "finish")
            .and_then(|a| a["file"].as_str())
            .expect("finish artifact recorded");
        let finish = app.read_artifact(finish_file).unwrap();
        let report = quality::check(&finish);
        assert_eq!(report.claim_labels, 0, "{report:?}");
        assert_eq!(report.process_talk, 0, "{report:?}");
        assert_eq!(report.unbalanced_bold, 0, "{report:?}");
        assert!(report.bad_totals.is_empty(), "{report:?}");

        // Second call creates a distinct name without clobbering the first.
        let name2 = app.create_sample_project(1_700_000_010).unwrap();
        assert_eq!(name2, "sample-launch-plan-2");

        // Real Word and Excel exports succeed offline without external helpers.
        let tools = Tools { typst: None };
        let final_files = app.final_files(&tools).unwrap();
        let files = final_files["files"].as_array().unwrap();
        assert!(files.iter().any(|f| f["kind"] == "word"), "{final_files}");
        assert!(files.iter().any(|f| f["kind"] == "sheet"), "{final_files}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
