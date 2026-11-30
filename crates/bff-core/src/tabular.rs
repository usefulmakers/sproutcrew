//! Local deterministic data analytics engine for uploaded CSV and Excel sources.
//!
//! Runs 100% locally in pure Rust with zero external runtimes, zero network calls, and zero extra
//! crate dependencies. During source import, SproutCrew appends a verified summary table to each
//! tabular sheet so AI models anchor on exact computed totals, means, medians, ranges, missing
//! counts, and category rollups instead of estimating spreadsheet arithmetic. Users can also
//! inspect the exact profile interactively from Sources without spending tokens.

use crate::charts::{parse_numeric_cell, NumberFormat};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Heading that marks the verified summary appended to CSV/Excel source pages.
pub const SUMMARY_MARKER: &str = "## Computed Data Summary (verified by SproutCrew)";

const MAX_ROWS: usize = 50_000;
const MAX_COLS: usize = 200;
const MAX_TOP_CATEGORIES: usize = 5;
const MAX_GROUP_DISTINCT: usize = 12;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NumericStats {
    pub sum: f64,
    pub mean: f64,
    pub median: f64,
    pub min: f64,
    pub max: f64,
    pub format: NumberFormat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryCount {
    pub value: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColumnProfile {
    pub name: String,
    /// `"numeric"`, `"categorical"`, or `"empty"`.
    pub kind: String,
    pub non_empty: usize,
    pub missing: usize,
    pub distinct: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numeric: Option<NumericStats>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub top_values: Vec<CategoryCount>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupRow {
    pub group: String,
    pub count: usize,
    pub sum: f64,
    pub mean: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupedRollup {
    pub group_column: String,
    pub metric_column: String,
    pub format: NumberFormat,
    pub rows: Vec<GroupRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableProfile {
    pub label: String,
    pub rows: usize,
    pub columns: usize,
    pub truncated: bool,
    pub stats: Vec<ColumnProfile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rollup: Option<GroupedRollup>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceAnalysis {
    pub source_id: String,
    pub name: String,
    pub tables: Vec<TableProfile>,
}

/// Strips any previously appended `SUMMARY_MARKER` trailer so re-profiling a snapshot is idempotent.
pub fn strip_summary_trailer(page: &str) -> &str {
    match page.find(SUMMARY_MARKER) {
        Some(idx) => page[..idx].trim_end(),
        None => page,
    }
}

/// Parses RFC 4180 CSV text into rows of cells, supporting quoted fields, embedded commas,
/// escaped double quotes (`""`), and CRLF/LF line endings. Caps output at `MAX_ROWS` x `MAX_COLS`.
pub fn parse_csv(raw: &str) -> (Vec<Vec<String>>, bool) {
    let input = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut in_quotes = false;
    let mut truncated = false;
    let mut chars = input.chars().peekable();

    let push_row = |rows: &mut Vec<Vec<String>>, row: &mut Vec<String>, truncated: &mut bool| {
        if row.iter().any(|c| !c.trim().is_empty()) {
            if rows.len() > MAX_ROWS {
                *truncated = true;
            } else {
                if row.len() > MAX_COLS {
                    row.truncate(MAX_COLS);
                    *truncated = true;
                }
                rows.push(std::mem::take(row));
            }
        }
        row.clear();
    };

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cell.push(ch);
            }
        } else {
            match ch {
                '"' if cell.is_empty() => in_quotes = true,
                ',' => {
                    if row.len() < MAX_COLS {
                        row.push(std::mem::take(&mut cell));
                    } else {
                        cell.clear();
                        truncated = true;
                    }
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    if row.len() < MAX_COLS {
                        row.push(std::mem::take(&mut cell));
                    } else {
                        cell.clear();
                        truncated = true;
                    }
                    push_row(&mut rows, &mut row, &mut truncated);
                    if rows.len() > MAX_ROWS {
                        break;
                    }
                }
                '\n' => {
                    if row.len() < MAX_COLS {
                        row.push(std::mem::take(&mut cell));
                    } else {
                        cell.clear();
                        truncated = true;
                    }
                    push_row(&mut rows, &mut row, &mut truncated);
                    if rows.len() > MAX_ROWS {
                        break;
                    }
                }
                other => cell.push(other),
            }
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        if row.len() < MAX_COLS {
            row.push(cell);
        } else {
            truncated = true;
        }
        push_row(&mut rows, &mut row, &mut truncated);
    }

    (rows, truncated)
}

fn round4(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 10_000.0).round() / 10_000.0
}

fn format_with_commas(abs_val: f64, decimals: usize) -> String {
    let formatted = format!("{abs_val:.decimals$}");
    let (whole, frac) = match formatted.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (formatted.as_str(), None),
    };
    let mut out = String::with_capacity(whole.len() + whole.len() / 3 + 4);
    for (i, ch) in whole.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    let whole_grouped: String = out.chars().rev().collect();
    match frac {
        Some(f) => format!("{whole_grouped}.{f}"),
        None => whole_grouped,
    }
}

/// Formats a computed statistic cleanly using its detected column format.
pub fn format_number(value: f64, format: NumberFormat) -> String {
    if !value.is_finite() {
        return "0".into();
    }
    let sign = if value < -1e-12 { "-" } else { "" };
    let abs = value.abs();
    match format {
        NumberFormat::Currency => {
            let dec = if (abs - abs.round()).abs() < 1e-6 && abs >= 100.0 {
                0
            } else {
                2
            };
            format!("{sign}${}", format_with_commas(abs, dec))
        }
        NumberFormat::Percent => format!("{sign}{}%", format_with_commas(abs * 100.0, 1)),
        NumberFormat::Integer => {
            if (abs - abs.round()).abs() < 1e-6 {
                format!("{sign}{}", format_with_commas(abs.round(), 0))
            } else {
                format!("{sign}{}", format_with_commas(abs, 2))
            }
        }
        NumberFormat::Decimal => format!("{sign}{}", format_with_commas(abs, 2)),
    }
}

fn dominant_format(counts: &BTreeMap<&'static str, usize>) -> NumberFormat {
    if counts.get("currency").copied().unwrap_or(0) > 0 {
        NumberFormat::Currency
    } else if counts.get("percent").copied().unwrap_or(0) > 0 {
        NumberFormat::Percent
    } else if counts.get("decimal").copied().unwrap_or(0) > 0 {
        NumberFormat::Decimal
    } else {
        NumberFormat::Integer
    }
}

fn format_key(f: NumberFormat) -> &'static str {
    match f {
        NumberFormat::Currency => "currency",
        NumberFormat::Percent => "percent",
        NumberFormat::Decimal => "decimal",
        NumberFormat::Integer => "integer",
    }
}

/// Profiles a single CSV or Excel-sheet page. Returns `None` if there is not at least a header row
/// and one data row.
pub fn profile_page(page: &str, fallback_label: &str) -> Option<TableProfile> {
    let clean = strip_summary_trailer(page).trim();
    if clean.is_empty() {
        return None;
    }
    let (label, csv_body) = if let Some(rest) = clean.strip_prefix("Sheet: ") {
        match rest.split_once('\n') {
            Some((sheet_name, body)) => (sheet_name.trim().to_string(), body),
            None => return None,
        }
    } else {
        (fallback_label.to_string(), clean)
    };

    let (parsed, truncated) = parse_csv(csv_body);
    if parsed.len() < 2 {
        return None;
    }

    let header = &parsed[0];
    let data = &parsed[1..];
    let col_count = header
        .len()
        .max(data.iter().map(Vec::len).max().unwrap_or(0))
        .min(MAX_COLS);
    if col_count == 0 {
        return None;
    }

    let mut stats = Vec::with_capacity(col_count);
    let mut parsed_nums: Vec<Vec<Option<f64>>> = vec![vec![None; data.len()]; col_count];

    for (col, col_nums) in parsed_nums.iter_mut().enumerate().take(col_count) {
        let raw_name = header.get(col).map(String::as_str).unwrap_or("").trim();
        let name = if raw_name.is_empty() {
            format!("Column {}", col + 1)
        } else {
            raw_name.chars().take(64).collect()
        };

        let mut non_empty = 0usize;
        let mut numeric_vals: Vec<f64> = Vec::new();
        let mut fmt_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut freq: BTreeMap<String, usize> = BTreeMap::new();

        for (r_idx, r) in data.iter().enumerate() {
            let cell = r.get(col).map(String::as_str).unwrap_or("").trim();
            if cell.is_empty() {
                continue;
            }
            non_empty += 1;
            *freq.entry(cell.to_string()).or_insert(0) += 1;
            if let Some(nc) = parse_numeric_cell(cell) {
                numeric_vals.push(nc.value);
                col_nums[r_idx] = Some(nc.value);
                *fmt_counts.entry(format_key(nc.format)).or_insert(0) += 1;
            }
        }

        let missing = data.len().saturating_sub(non_empty);
        let distinct = freq.len();
        // Treat a column as numeric if at least 80% of its non-empty cells parse as numbers.
        let is_numeric = non_empty > 0 && numeric_vals.len() * 5 >= non_empty * 4;

        if non_empty == 0 {
            stats.push(ColumnProfile {
                name,
                kind: "empty".into(),
                non_empty: 0,
                missing,
                distinct: 0,
                numeric: None,
                top_values: vec![],
            });
        } else if is_numeric {
            let mut sorted = numeric_vals.clone();
            sorted.sort_by(|a, b| a.total_cmp(b));
            let sum: f64 = sorted.iter().sum();
            let mean = sum / sorted.len() as f64;
            let median = if sorted.len() % 2 == 1 {
                sorted[sorted.len() / 2]
            } else {
                (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2.0
            };
            let min = sorted[0];
            let max = *sorted.last().unwrap();
            let format = dominant_format(&fmt_counts);
            stats.push(ColumnProfile {
                name,
                kind: "numeric".into(),
                non_empty,
                missing,
                distinct,
                numeric: Some(NumericStats {
                    sum: round4(sum),
                    mean: round4(mean),
                    median: round4(median),
                    min: round4(min),
                    max: round4(max),
                    format,
                }),
                top_values: vec![],
            });
        } else {
            let mut entries: Vec<CategoryCount> = freq
                .into_iter()
                .map(|(value, count)| CategoryCount { value, count })
                .collect();
            entries.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.value.cmp(&b.value)));
            entries.truncate(MAX_TOP_CATEGORIES);
            stats.push(ColumnProfile {
                name,
                kind: "categorical".into(),
                non_empty,
                missing,
                distinct,
                numeric: None,
                top_values: entries,
            });
        }
    }

    // Build an automatic grouped rollup if we have a low-cardinality categorical column (2..=12
    // distinct values) and at least one numeric metric column.
    let group_col_idx = stats
        .iter()
        .position(|c| c.kind == "categorical" && (2..=MAX_GROUP_DISTINCT).contains(&c.distinct));
    let metric_col_idx = stats.iter().position(|c| c.kind == "numeric");

    let rollup = match (group_col_idx, metric_col_idx) {
        (Some(g_idx), Some(m_idx)) => {
            let fmt = stats[m_idx]
                .numeric
                .as_ref()
                .map_or(NumberFormat::Decimal, |n| n.format);
            let mut groups: BTreeMap<String, (usize, f64)> = BTreeMap::new();
            for (r_idx, r) in data.iter().enumerate() {
                let g_val = r.get(g_idx).map(String::as_str).unwrap_or("").trim();
                let key = if g_val.is_empty() {
                    "(blank)".to_string()
                } else {
                    g_val.to_string()
                };
                if let Some(m_val) = parsed_nums[m_idx][r_idx] {
                    let entry = groups.entry(key).or_insert((0, 0.0));
                    entry.0 += 1;
                    entry.1 += m_val;
                }
            }
            let mut rows: Vec<GroupRow> = groups
                .into_iter()
                .map(|(group, (count, sum))| GroupRow {
                    group,
                    count,
                    sum: round4(sum),
                    mean: round4(sum / count.max(1) as f64),
                })
                .collect();
            rows.sort_by(|a, b| b.sum.total_cmp(&a.sum).then_with(|| a.group.cmp(&b.group)));
            (!rows.is_empty()).then(|| GroupedRollup {
                group_column: stats[g_idx].name.clone(),
                metric_column: stats[m_idx].name.clone(),
                format: fmt,
                rows,
            })
        }
        _ => None,
    };

    Some(TableProfile {
        label,
        rows: data.len(),
        columns: col_count,
        truncated,
        stats,
        rollup,
    })
}

fn md_escape(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

/// Renders a verified Markdown summary block suitable for appending to a CSV/Excel source page.
pub fn render_markdown_summary(profile: &TableProfile) -> String {
    let mut out = String::new();
    out.push_str(SUMMARY_MARKER);
    out.push('\n');
    out.push_str(&format!(
        "Table: {} — {} data rows, {} columns{}.\n",
        profile.label,
        profile.rows,
        profile.columns,
        if profile.truncated {
            " (capped at 50,000 rows / 200 columns)"
        } else {
            ""
        }
    ));

    let numeric_cols: Vec<&ColumnProfile> = profile
        .stats
        .iter()
        .filter(|c| c.numeric.is_some())
        .collect();
    if !numeric_cols.is_empty() {
        out.push_str("\n| Numeric column | Values | Missing | Sum | Mean | Median | Min | Max |\n");
        out.push_str("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");
        for c in numeric_cols {
            let n = c.numeric.as_ref().unwrap();
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} | {} |\n",
                md_escape(&c.name),
                c.non_empty,
                c.missing,
                format_number(n.sum, n.format),
                format_number(n.mean, n.format),
                format_number(n.median, n.format),
                format_number(n.min, n.format),
                format_number(n.max, n.format),
            ));
        }
    }

    let cat_cols: Vec<&ColumnProfile> = profile
        .stats
        .iter()
        .filter(|c| c.kind == "categorical" && !c.top_values.is_empty())
        .collect();
    if !cat_cols.is_empty() {
        out.push_str("\nCategory breakdown:\n");
        for c in cat_cols.iter().take(8) {
            let top: Vec<String> = c
                .top_values
                .iter()
                .map(|t| format!("{} ({})", t.value, t.count))
                .collect();
            out.push_str(&format!(
                "- {} ({} distinct, {} missing): {}\n",
                c.name,
                c.distinct,
                c.missing,
                top.join(", ")
            ));
        }
    }

    if let Some(r) = &profile.rollup {
        out.push_str(&format!(
            "\nGrouped by {} → {}:\n",
            r.group_column, r.metric_column
        ));
        out.push_str(&format!(
            "| {} | Rows | Sum ({}) | Mean ({}) |\n",
            md_escape(&r.group_column),
            md_escape(&r.metric_column),
            md_escape(&r.metric_column),
        ));
        out.push_str("| --- | ---: | ---: | ---: |\n");
        for row in &r.rows {
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                md_escape(&row.group),
                row.count,
                format_number(row.sum, r.format),
                format_number(row.mean, r.format),
            ));
        }
    }

    out
}

/// Computes structured analytics for every tabular page in a saved `Snapshot`.
pub fn analyze_snapshot(snap: &crate::sources::Snapshot) -> SourceAnalysis {
    let tables = snap
        .pages
        .iter()
        .enumerate()
        .filter_map(|(i, page)| {
            let fallback = if snap.pages.len() == 1 {
                snap.name.clone()
            } else {
                format!("{} (Sheet {})", snap.name, i + 1)
            };
            profile_page(page, &fallback)
        })
        .collect();
    SourceAnalysis {
        source_id: snap.id.clone(),
        name: snap.name.clone(),
        tables,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quoted_csv_and_computes_exact_stats_and_grouped_rollup() {
        let csv = "\u{feff}Region,Account,Revenue,Margin\n\
                   North,\"Acme, Inc.\",\"$1,200.00\",25.0%\n\
                   North,\"Beta \"\"Co\"\"\",$800.00,20.0%\n\
                   South,Gamma LLC,\"$1,500.00\",30.0%\n\
                   South,Delta LLC,,15.0%\n";
        let prof = profile_page(csv, "q3.csv").expect("profiled");
        assert_eq!(prof.label, "q3.csv");
        assert_eq!(prof.rows, 4);
        assert_eq!(prof.columns, 4);
        assert!(!prof.truncated);

        let rev = prof.stats.iter().find(|c| c.name == "Revenue").unwrap();
        assert_eq!(rev.kind, "numeric");
        assert_eq!(rev.non_empty, 3);
        assert_eq!(rev.missing, 1);
        let rn = rev.numeric.as_ref().unwrap();
        assert_eq!(rn.format, NumberFormat::Currency);
        assert_eq!(rn.sum, 3500.0);
        assert_eq!(rn.median, 1200.0);
        assert_eq!(rn.min, 800.0);
        assert_eq!(rn.max, 1500.0);

        let margin = prof.stats.iter().find(|c| c.name == "Margin").unwrap();
        let mn = margin.numeric.as_ref().unwrap();
        assert_eq!(mn.format, NumberFormat::Percent);
        assert_eq!(mn.mean, 0.225);
        assert_eq!(mn.median, 0.225);
        assert_eq!(format_number(mn.mean, mn.format), "22.5%");

        let rollup = prof.rollup.as_ref().expect("grouped rollup");
        assert_eq!(rollup.group_column, "Region");
        assert_eq!(rollup.metric_column, "Revenue");
        assert_eq!(rollup.rows.len(), 2);
        assert_eq!(rollup.rows[0].group, "North");
        assert_eq!(rollup.rows[0].sum, 2000.0);
        assert_eq!(rollup.rows[1].group, "South");
        assert_eq!(rollup.rows[1].sum, 1500.0);

        let md = render_markdown_summary(&prof);
        assert!(md.contains(SUMMARY_MARKER));
        assert!(md.contains("$3,500"));
        assert!(md.contains("Grouped by Region → Revenue:"));
    }

    #[test]
    fn handles_excel_sheet_prefix_and_is_idempotent_after_summary_append() {
        let sheet = "Sheet: Pipeline\nStage,Deals,ARR\nClosed,10,\"$50,000\"\nOpen,5,\"$25,000\"\n";
        let prof1 = profile_page(sheet, "fallback").expect("sheet profiled");
        assert_eq!(prof1.label, "Pipeline");
        let combined = format!("{sheet}\n\n{}", render_markdown_summary(&prof1));
        let prof2 = profile_page(&combined, "fallback").expect("re-profiled");
        assert_eq!(
            prof1, prof2,
            "re-profiling with summary trailer must be identical"
        );
    }

    #[test]
    fn returns_none_for_single_row_or_empty_input() {
        assert!(profile_page("", "empty.csv").is_none());
        assert!(profile_page("only,header,row\n", "one.csv").is_none());
        assert!(profile_page("Sheet: Empty\nheader,only\n", "x.xlsx").is_none());
    }
}
