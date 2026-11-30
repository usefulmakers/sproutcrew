//! What a finished document shows of the problems the launch-plan comparison of November 27, 2026 found
//! (docs/plan/KNOWLEDGE_WORK_2026-11-27.md): claim labels and talk about the steps left in, details marked as
//! missing, weeks counted instead of dates, and table totals that do not add up. It reads the text only and
//! judges nothing else, so it is a floor for a comparison, not a score of quality.

use serde::Serialize;

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Report {
    pub words: usize,
    /// "Inference", "From file —" and "From page —" used as labels.
    pub claim_labels: usize,
    /// Mentions of the steps, sides, checks or models that made the document.
    pub process_talk: usize,
    /// `[NEEDED: ...]` markers.
    pub missing_marked: usize,
    /// Dates written as a month and a day, such as "December 15".
    pub dates: usize,
    /// Times counted instead of dated, such as "week 3" or "days 1–3".
    pub counted_times: usize,
    /// Each table total that is not the sum of the rows above it, as "total row: says X, rows add to Y".
    pub bad_totals: Vec<String>,
    /// Repetitive defensive hedging phrases (e.g. "planning assumptions, not guarantees").
    pub hedging_phrases: usize,
    /// Lines with an odd number of `**` bold markers (stray/broken bold formatting).
    pub unbalanced_bold: usize,
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const PROCESS: [&str; 9] = [
    "dissent",
    "both sides",
    "the reviewer",
    "the checker",
    "earlier step",
    "the step ",
    "this step",
    "two models",
    "the first side",
];
const HEDGES: [&str; 6] = [
    "planning assumptions, not",
    "planning targets, not",
    "not a guarantee",
    "not promised results",
    "illustrative only",
    "treat as directional",
];

fn count(hay: &str, needle: &str) -> usize {
    hay.matches(needle).count()
}

/// The number in a cell such as "$1,250", "110" or "$12.50", or None for text, ranges and empty cells.
fn amount(cell: &str) -> Option<f64> {
    let t = cell.trim().trim_matches('*').trim();
    let t = t.strip_prefix('$').unwrap_or(t).replace(',', "");
    if t.is_empty() || t.contains(['–', '-', ' ']) {
        return None;
    }
    t.parse().ok()
}

fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|c| c.trim().to_string())
        .collect()
}

fn check_tables(md: &str, out: &mut Vec<String>) {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let flush = |rows: &mut Vec<Vec<String>>, out: &mut Vec<String>| {
        for (i, row) in rows.iter().enumerate() {
            let first = row.first().map(|c| c.trim_matches('*').to_lowercase());
            if !first.is_some_and(|c| c.starts_with("total")) {
                continue;
            }
            for (col, cell) in row.iter().enumerate().skip(1) {
                let Some(said) = amount(cell) else { continue };
                let above: Vec<f64> = rows[..i]
                    .iter()
                    .filter(|r| {
                        !r.first().is_some_and(|c| {
                            c.trim_matches('*').to_lowercase().starts_with("total")
                        })
                    })
                    .filter_map(|r| r.get(col).and_then(|c| amount(c)))
                    .collect();
                let sum: f64 = above.iter().sum();
                if above.len() >= 2 && (sum - said).abs() > 0.005 {
                    out.push(format!("{}: says {said}, rows add to {sum}", row[0]));
                }
            }
        }
        rows.clear();
    };
    for line in md.lines() {
        let t = line.trim();
        if t.starts_with('|') {
            // The header's separator row and the header itself hold no amounts, so they never count.
            if !t.replace(['|', '-', ':', ' '], "").is_empty() {
                rows.push(cells(t));
            }
        } else {
            flush(&mut rows, out);
        }
    }
    flush(&mut rows, out);
}

pub fn check(md: &str) -> Report {
    let lower = md.to_lowercase();
    let mut r = Report {
        words: md.split_whitespace().count(),
        claim_labels: count(md, "Inference") + count(md, "From file —") + count(md, "From page —"),
        process_talk: PROCESS.iter().map(|p| count(&lower, p)).sum(),
        missing_marked: count(md, "[NEEDED:"),
        hedging_phrases: HEDGES.iter().map(|p| count(&lower, p)).sum(),
        unbalanced_bold: md
            .lines()
            .filter(|l| l.matches("**").count() % 2 == 1)
            .count(),
        ..Report::default()
    };
    let words: Vec<&str> = md.split_whitespace().collect();
    for pair in words.windows(2) {
        let next = pair[1].trim_start_matches(['(', '*']);
        let numbered = next.starts_with(|c: char| c.is_ascii_digit());
        let word = pair[0]
            .trim_start_matches(['(', '*'])
            .trim_end_matches([',', '.']);
        if MONTHS.contains(&word) && numbered {
            r.dates += 1;
        }
        let unit = word.to_lowercase();
        if matches!(
            unit.as_str(),
            "day" | "days" | "week" | "weeks" | "month" | "months"
        ) && numbered
        {
            r.counted_times += 1;
        }
    }
    check_tables(md, &mut r.bad_totals);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_process_talk_markers_and_dates_are_counted() {
        let md = "**Inference — recommendation:** start now.\n\n**From file — Check nothing good was dropped:** the dissent check restored it. Both sides agreed.\n\nLaunch on December 15 and (January 12, 2027). In week 3, and days 1–3, ask [NEEDED: the price].\n";
        let r = check(md);
        assert_eq!(
            (
                r.claim_labels,
                r.process_talk,
                r.missing_marked,
                r.dates,
                r.counted_times
            ),
            (2, 2, 1, 2, 2),
            "{r:?}"
        );
        assert!(r.bad_totals.is_empty());
    }

    #[test]
    fn a_total_that_is_not_the_sum_of_its_rows_is_reported() {
        let ok = "| Item | Cost |\n|---|---:|\n| Interviews | $90 |\n| Credit | $20 |\n| **Total** | **$110** |\n";
        assert!(check(ok).bad_totals.is_empty(), "{:?}", check(ok));
        let bad = "| Item | Cost |\n|---|---:|\n| Interviews | $90 |\n| Credit | $20 |\n| Total | $120 |\n\nText.\n\n| Week | Dates |\n|---|---|\n| 1 | Nov 30 – Dec 6 |\n";
        assert_eq!(check(bad).bad_totals, ["Total: says 120, rows add to 110"]);
        // A range is not an amount, so a total over ranges is not checked.
        let ranges = "| Item | Cost |\n|---|---|\n| A | $0–$10 |\n| B | $5 |\n| Total | $100 |\n";
        assert!(check(ranges).bad_totals.is_empty());
    }

    #[test]
    fn hedging_phrases_and_unbalanced_bold_are_counted() {
        let md = "**Decision: ship now.\nThese are planning assumptions, not guarantees. Treat as directional only.\n";
        let r = check(md);
        assert_eq!(r.unbalanced_bold, 1);
        assert_eq!(r.hedging_phrases, 2);
    }
}
