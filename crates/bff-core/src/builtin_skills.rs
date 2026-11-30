//! First-party knowledge-work skills bundled directly into SproutCrew.
//!
//! These are clean-room, original plain-text instruction sets authored for SproutCrew's multi-model
//! workflow. They carry no external license restrictions, require no local CLI or Python runtime,
//! work identically across Claude, OpenAI, OpenRouter, Gemini, and custom models, and are pinned
//! by SHA-256 hash just like user-installed skills.

use crate::discovery::SkillInfo;
use sha2::{Digest, Sha256};

/// The `SkillInfo::source` value used for skills bundled with SproutCrew.
pub const SOURCE: &str = "sproutcrew-builtin";

struct BuiltinSkill {
    name: &'static str,
    description: &'static str,
    body: &'static str,
}

const SKILLS: &[BuiltinSkill] = &[
    BuiltinSkill {
        name: "executive-deck",
        description: "Decision-ready slide decks with action titles, concise visuals, and one takeaway per slide.",
        body: r#"---
name: executive-deck
description: Decision-ready slide decks with action titles, concise visuals, and one takeaway per slide.
---

# Executive Deck Standard

Build a presentation that an executive can scan in three minutes and act on immediately.

## Core Rules
1. **Action titles only**: Every slide title must state the conclusion or decision, not the topic.
   - Bad: "Market Overview" or "Q3 Revenue"
   - Good: "Enterprise ARR grew 28% YoY, led by mid-market self-serve expansion"
2. **One claim per slide**: If a slide makes two unrelated arguments, split it into two slides.
3. **Pyramid order**: Slide 1 is the title; Slide 2 is the Executive Summary with the recommendation and top 3 supporting metrics; supporting evidence slides follow; the closing slide states the exact decision, owner, budget, and 90-day next steps.
4. **Scannable density**: Keep bullet lists to 3–5 concise bullets (max 15 words each). Put detailed comparisons into clean Markdown tables (max 5 columns, max 6 rows per slide) rather than walls of prose.
5. **Chart-ready numbers**: When comparing trends, budgets, or segments, include a clean numeric table with consistent units so SproutCrew's deck renderer can plot native charts automatically.
6. **Evidence discipline**: Cite the source file or page for every figure. Never invent benchmarks or hide missing numbers—state what is unknown and how to close the gap.
"#,
    },
    BuiltinSkill {
        name: "financial-model",
        description: "Structured budgets, unit economics, and sensitivity tables with live Excel formula compatibility.",
        body: r#"---
name: financial-model
description: Structured budgets, unit economics, and sensitivity tables with live Excel formula compatibility.
---

# Financial Model & Quantitative Table Standard

Produce transparent, auditable numeric tables that export cleanly to live Excel workbooks.

## Core Rules
1. **Consistent units per column**: Never mix `$K` and `$M` or dollars and percentages in the same column. State the unit in the column header (e.g., `Monthly Cost ($)`, `Share (%)`, `Units`).
2. **Formula-ready totals**: For every itemized cost, revenue, or headcount table, put additive numeric rows first and end with a `Total` row whose values match the exact sum of the rows above. SproutCrew's Excel exporter converts verified `Total` rows into live `=SUM()` formulas.
3. **Explicit assumptions table**: Separate inputs from outputs. Put every assumption (price, conversion rate, CAC, churn, headcount, timeline) in its own labeled table with its source or rationale (`Source` vs. `Assumption`).
4. **Three scenarios**: For forecasts and budgets, include a compact sensitivity table comparing **Conservative**, **Base**, and **Upside** cases on the 2–3 drivers that actually swing the outcome.
5. **Reconcile every figure**: Check that component percentages sum to 100%, monthly sums equal quarterly/annual totals, and narrative numbers match table cells exactly.
6. **Zero fabricated precision**: Round estimates realistically and explicitly flag any figure that comes from an assumption rather than an uploaded source file.
"#,
    },
    BuiltinSkill {
        name: "consulting-memo",
        description: "Pyramid-principle executive memos: answer first, concrete numbers, zero filler.",
        body: r#"---
name: consulting-memo
description: Pyramid-principle executive memos: answer first, concrete numbers, zero filler.
---

# Executive & Consulting Memo Standard

Write crisp, decision-oriented prose that respects a busy reader's time.

## Core Rules
1. **Lead with the answer**: Open with a short Executive Summary (3–5 sentences) stating the recommendation, the headline financial or operational impact, and the single biggest risk.
2. **MECE structure**: Organize body sections so arguments are Mutually Exclusive and Collectively Exhaustive. Every section heading should signal what the reader learns.
3. **Concrete over vague**: Replace soft adjectives ("significant", "robust", "seamless", "leverage", "landscape") with concrete quantities, dates, named owners, and explicit trade-offs.
4. **Decision tables**: Whenever comparing options, include a side-by-side matrix covering Cost, Timeline, Expected Impact, Key Risk, and Verdict—and commit to one clear recommendation rather than hedging.
5. **Actionable close**: End with a 30/60/90-day implementation table naming the milestone, owner role, deliverable, and measurable gate.
6. **Clean voice**: Keep sentences under 22 words on average, use active voice, and keep every claim anchored to its supporting source.
"#,
    },
    BuiltinSkill {
        name: "data-analysis",
        description: "Rigorous quantitative analysis grounded in SproutCrew's verified CSV and Excel statistics.",
        body: r#"---
name: data-analysis
description: Rigorous quantitative analysis grounded in SproutCrew's verified CSV and Excel statistics.
---

# Local Data Analysis Standard

Ground every quantitative claim in verifiable calculations from the uploaded tables.

## Core Rules
1. **Anchor on verified summaries**: When an uploaded CSV or Excel source includes a `Computed Data Summary (verified by SproutCrew)` section, treat those exact row counts, sums, means, medians, minimums, maximums, and category rollups as ground truth. Never override them with mental arithmetic.
2. **Report distribution, not just averages**: When a metric is skewed, report both mean and median plus min/max so outliers are visible.
3. **Check data quality first**: Note missing/blank cell counts, duplicate categories, inconsistent date ranges, or small sample sizes before drawing conclusions.
4. **Segment to explain variance**: Break headline totals down by region, tier, channel, or cohort (using the grouped rollups and raw rows) to identify what actually drives the total.
5. **Separate fact from inference**: Clearly label what the uploaded data proves directly versus hypotheses that need follow-up measurement.
6. **Flag gaps explicitly**: If a requested metric (e.g., margin or retention) cannot be computed from the provided columns, state exactly which column is missing instead of guessing.
"#,
    },
    BuiltinSkill {
        name: "product-prd",
        description: "Crisp product requirement specs with numbered requirements, non-goals, and launch gates.",
        body: r#"---
name: product-prd
description: Crisp product requirement specs with numbered requirements, non-goals, and launch gates.
---

# Product Requirements Document (PRD) Standard

Write a specification an engineering and design team can build from without guessing.

## Core Rules
1. **Problem before solution**: Start with the concrete user pain, who experiences it, how they cope today, and the measurable outcome that defines success.
2. **Numbered, testable requirements**: Give each functional requirement a stable ID (`R1`, `R2`, ...) written in unambiguous, testable language describing inputs, user-visible behavior, and error states.
3. **Explicit Non-Goals**: Include a dedicated `Non-Goals` section naming the adjacent features intentionally excluded from this release to prevent scope creep.
4. **Edge cases & failure modes**: Specify empty states, invalid inputs, permission boundaries, offline/timeout behavior, and recovery paths.
5. **Risk & mitigation table**: List the top 4–6 product, technical, and adoption risks with Likelihood (Low/Med/High), Impact (Low/Med/High), and concrete mitigation.
6. **Launch & measurement gates**: Define exact ship criteria, instrumentation metrics, and the post-launch check date.
"#,
    },
];

/// Metadata for all bundled first-party SproutCrew skills.
pub fn list() -> Vec<SkillInfo> {
    SKILLS
        .iter()
        .map(|s| SkillInfo {
            name: s.name.to_string(),
            description: s.description.to_string(),
            source: SOURCE.to_string(),
            sha256: format!("{:x}", Sha256::digest(s.body.as_bytes())),
            path: format!("builtin:{}", s.name),
        })
        .collect()
}

/// Returns the full Markdown text (including YAML front matter) for a bundled skill by name.
pub fn text(name: &str) -> Option<&'static str> {
    SKILLS.iter().find(|s| s.name == name).map(|s| s.body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_skill_has_front_matter_hash_and_nonempty_body() {
        let items = list();
        assert_eq!(items.len(), 5);
        let mut names = std::collections::BTreeSet::new();
        for item in &items {
            assert!(names.insert(item.name.clone()), "duplicate {}", item.name);
            assert_eq!(item.source, SOURCE);
            assert!(!item.description.is_empty());
            assert_eq!(item.sha256.len(), 64);
            let raw = text(&item.name).expect("body exists");
            assert!(raw.starts_with("---\n"));
            assert!(raw.contains(&format!("name: {}", item.name)));
            assert!(raw.len() > 400, "skill {} too short", item.name);
        }
    }

    #[test]
    fn every_builtin_skill_is_listed_in_recommendations() {
        for item in list() {
            assert!(
                crate::recommend::FITS.iter().any(|f| f.skill == item.name),
                "built-in skill {} missing from recommend::FITS",
                item.name
            );
        }
    }
}
