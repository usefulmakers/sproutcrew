//! Excel workbook export powered by `rust_xlsxwriter`.
//!
//! Each Markdown table becomes a styled worksheet with:
//! - Word-boundary-aware sheet names (<= 31 chars, unique, valid in Excel/Numbers)
//! - Typed numeric cells (currency `$#,##0`, percent `0.0%`, comma integers/decimals)
//! - App-owned live `=SUM(...)` formulas on Total rows (never raw model-authored formulas, so formula
//!   injection from untrusted cells like `=SUM(A1)` remains impossible)
//! - Frozen header row, proportional column widths, zebra striping, and native Excel charts for numeric tables.

use crate::charts::{is_total_label, parse_numeric_cell, NumberFormat, NumericCell};
use crate::office_export::{Block, Document};
use rust_xlsxwriter::{
    Chart, ChartType, Color, Format, FormatAlign, FormatBorder, Formula, Workbook,
};
use std::path::Path;

/// A table's sheet name and its raw cell text, row by row.
pub type Table = (String, Vec<Vec<String>>);

/// App-owned formula kinds. Model strings are never evaluated as Excel formulas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormulaKind {
    Sum {
        start_row: u32,
        end_row: u32,
        col: u16,
    },
}

impl FormulaKind {
    pub fn to_excel(self) -> String {
        match self {
            FormulaKind::Sum {
                start_row,
                end_row,
                col,
            } => {
                let c = column(col as usize);
                // Excel rows are 1-based; rust_xlsxwriter rows are 0-based.
                format!("=SUM({c}{}:{c}{})", start_row + 1, end_row + 1)
            }
        }
    }
}

fn text_of(spans: &[crate::office_export::Span]) -> String {
    spans
        .iter()
        .map(|s| s.text.as_str())
        .collect::<String>()
        .trim()
        .to_string()
}

/// Truncates `s` to at most `max_chars` without splitting mid-word when a word boundary is nearby.
fn fit_word_boundary(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let taken: String = s.chars().take(max_chars).collect();
    if let Some(pos) = taken.rfind([' ', '-', ',']) {
        if pos >= max_chars / 2 {
            let trimmed = taken[..pos].trim_end_matches([' ', '-', ',', ':']);
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    taken.trim_end().to_string()
}

/// Excel's rules for a sheet name: at most 31 characters, none of `[]:*?/\`, not empty, and unique in the book.
fn sheet_name(want: &str, taken: &[String]) -> String {
    let clean: String = want
        .chars()
        .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\') && !c.is_control())
        .collect();
    let clean = clean.trim().trim_matches('\'').to_string();
    let base = if clean.is_empty() {
        "Table".to_string()
    } else {
        clean
    };
    let mut name = fit_word_boundary(&base, 31);
    let mut n = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
        let suffix = format!(" ({n})");
        let room = 31usize.saturating_sub(suffix.chars().count());
        name = format!("{}{suffix}", fit_word_boundary(&base, room));
        n += 1;
    }
    name
}

/// The document's tables, each named after the heading above it.
pub fn tables(document: &Document) -> Vec<Table> {
    let mut out: Vec<Table> = Vec::new();
    let mut heading = String::new();
    for b in &document.blocks {
        let Block {
            kind, runs, rows, ..
        } = b;
        match kind.as_str() {
            "heading" => heading = text_of(runs),
            "table" if !rows.is_empty() => {
                let taken: Vec<String> = out.iter().map(|t| t.0.clone()).collect();
                let name = sheet_name(&heading, &taken);
                let cells = rows
                    .iter()
                    .map(|r| r.iter().map(|c| text_of(c)).collect())
                    .collect();
                out.push((name, cells));
            }
            _ => {}
        }
    }
    out
}

fn column(mut n: usize) -> String {
    let mut s = String::new();
    n += 1;
    while n > 0 {
        let r = (n - 1) % 26;
        s.insert(0, (b'A' + r as u8) as char);
        n = (n - 1) / 26;
    }
    s
}

fn excel_num_format(fmt: NumberFormat, decimals: u8) -> &'static str {
    match fmt {
        NumberFormat::Currency => {
            if decimals > 0 {
                "$#,##0.00"
            } else {
                "$#,##0"
            }
        }
        NumberFormat::Percent => {
            if decimals > 0 {
                "0.0%"
            } else {
                "0%"
            }
        }
        NumberFormat::Integer => "#,##0",
        NumberFormat::Decimal => "#,##0.00",
    }
}

fn base_font(fmt: Format) -> Format {
    fmt.set_font_name("Helvetica Neue").set_font_size(10.5)
}

fn make_cell_format(num: Option<(NumberFormat, u8)>, zebra: bool, is_total: bool) -> Format {
    let mut f = base_font(Format::new()).set_align(FormatAlign::VerticalCenter);
    if let Some((nf, dec)) = num {
        f = f
            .set_num_format(excel_num_format(nf, dec))
            .set_align(FormatAlign::Right);
    } else {
        f = f.set_text_wrap();
    }
    if is_total {
        f = f
            .set_bold()
            .set_background_color(Color::RGB(0xF1F5F9))
            .set_border_top(FormatBorder::Thin)
            .set_border_top_color(Color::RGB(0x94A3B8))
            .set_border_bottom(FormatBorder::Double)
            .set_border_bottom_color(Color::RGB(0x64748B));
    } else {
        if zebra {
            f = f.set_background_color(Color::RGB(0xF8FAFC));
        }
        f = f
            .set_border_bottom(FormatBorder::Thin)
            .set_border_bottom_color(Color::RGB(0xE2E8F0));
    }
    f
}

/// Builds a styled `.xlsx` workbook in memory for `tables`. Returns `None` when `tables` is empty.
pub fn workbook(tables: &[Table]) -> Option<Vec<u8>> {
    if tables.is_empty() {
        return None;
    }
    let mut wb = Workbook::new();

    let header_left = base_font(Format::new())
        .set_bold()
        .set_font_color(Color::RGB(0x0F172A))
        .set_background_color(Color::RGB(0xF1F5F9))
        .set_border_top(FormatBorder::Thin)
        .set_border_top_color(Color::RGB(0xCBD5E1))
        .set_border_bottom(FormatBorder::Medium)
        .set_border_bottom_color(Color::RGB(0x94A3B8))
        .set_align(FormatAlign::VerticalCenter)
        .set_text_wrap();
    let header_right = header_left.clone().set_align(FormatAlign::Right);

    for (name, rows) in tables {
        let ws = wb.add_worksheet();
        let _ = ws.set_name(name);
        let _ = ws.set_freeze_panes(1, 0);
        ws.set_print_gridlines(true);

        let col_count = rows.iter().map(Vec::len).max().unwrap_or(0);
        if col_count == 0 {
            continue;
        }

        // Pre-parse every body cell so we know column types, alignments, totals, and chart ranges.
        let parsed: Vec<Vec<Option<NumericCell>>> = rows
            .iter()
            .enumerate()
            .map(|(r, row)| {
                (0..col_count)
                    .map(|c| {
                        if r == 0 {
                            None
                        } else {
                            row.get(c).and_then(|s| parse_numeric_cell(s))
                        }
                    })
                    .collect()
            })
            .collect();

        let is_numeric_col: Vec<bool> = (0..col_count)
            .map(|c| {
                let mut total_cells = 0usize;
                let mut num_cells = 0usize;
                for (r, row) in rows.iter().enumerate().skip(1) {
                    let s = row.get(c).map(String::as_str).unwrap_or("");
                    if !s.is_empty() {
                        total_cells += 1;
                        if parsed[r][c].is_some() {
                            num_cells += 1;
                        }
                    }
                }
                total_cells > 0 && num_cells * 4 >= total_cells * 3
            })
            .collect();

        let mut col_widths = vec![10usize; col_count];
        let mut last_data_row: Option<u32> = None;

        for (r_idx, row) in rows.iter().enumerate() {
            let r = r_idx as u32;
            let is_header = r_idx == 0;
            let is_total = !is_header && row.first().is_some_and(|first| is_total_label(first));
            if !is_header && !is_total {
                last_data_row = Some(r);
            }
            let zebra = !is_header && !is_total && r_idx % 2 == 0;
            let _ = ws.set_row_height(r, if is_header { 24.0 } else { 20.0 });

            for c_idx in 0..col_count {
                let c = c_idx as u16;
                let raw = row.get(c_idx).map(String::as_str).unwrap_or("");
                let char_len = raw.chars().count();
                col_widths[c_idx] = col_widths[c_idx].max(char_len + 4);

                if is_header {
                    let hfmt = if is_numeric_col[c_idx] {
                        &header_right
                    } else {
                        &header_left
                    };
                    let _ = ws.write_string_with_format(r, c, raw, hfmt);
                    continue;
                }

                // App-owned live =SUM() formula on Total rows ONLY when the column is genuinely
                // additive: >= 2 numeric rows above, not a weighted/non-summable rate/percentage,
                // and (when the document states a total figure) the sum reconciles with that figure.
                if is_total && c_idx > 0 {
                    if let Some(end_r) = last_data_row {
                        let numeric_above: Vec<NumericCell> = (1..=end_r as usize)
                            .filter(|&ri| {
                                !rows[ri].first().is_some_and(|first| is_total_label(first))
                            })
                            .filter_map(|ri| parsed[ri][c_idx])
                            .collect();
                        if numeric_above.len() >= 2 {
                            let primary_fmt = numeric_above[0].format;
                            let sum_val: f64 = numeric_above.iter().map(|n| n.value).sum();
                            let expected = parsed[r_idx][c_idx].map(|n| n.value);
                            let reconciles = match expected {
                                Some(exp) => {
                                    let tol = (exp.abs() * 0.01).max(0.02);
                                    (sum_val - exp).abs() <= tol
                                }
                                None => primary_fmt != NumberFormat::Percent,
                            };
                            if reconciles {
                                let max_dec =
                                    numeric_above.iter().map(|n| n.decimals).max().unwrap_or(0);
                                let fexpr = FormulaKind::Sum {
                                    start_row: 1,
                                    end_row: end_r,
                                    col: c,
                                }
                                .to_excel();
                                let formula = Formula::new(&fexpr).set_result(format!("{sum_val}"));
                                let cell_fmt =
                                    make_cell_format(Some((primary_fmt, max_dec)), false, true);
                                let _ = ws.write_formula_with_format(r, c, formula, &cell_fmt);
                                continue;
                            }
                        }
                    }
                }

                if let Some(num) = parsed[r_idx][c_idx] {
                    let cell_fmt =
                        make_cell_format(Some((num.format, num.decimals)), zebra, is_total);
                    let _ = ws.write_number_with_format(r, c, num.value, &cell_fmt);
                } else {
                    let cell_fmt = make_cell_format(None, zebra, is_total);
                    // Always write_string (never write_formula) so model text starting with `=` stays literal text.
                    let _ = ws.write_string_with_format(r, c, raw, &cell_fmt);
                }
            }
        }

        for (c_idx, w) in col_widths.iter().enumerate() {
            let clamped = (*w as f64).clamp(11.0, 44.0);
            let _ = ws.set_column_width(c_idx as u16, clamped);
        }

        // Attach a native Excel chart when the sheet has a label column + 1..=3 numeric columns and >= 2 data rows.
        if let Some(end_r) = last_data_row {
            let data_rows = end_r as usize; // row 1..=end_r -> end_r rows
            let chart_cols: Vec<usize> = (1..col_count)
                .filter(|&c| {
                    if !is_numeric_col[c] {
                        return false;
                    }
                    let h = rows[0].get(c).map(|s| s.to_lowercase()).unwrap_or_default();
                    !matches!(h.as_str(), "#" | "no" | "no." | "week" | "step")
                })
                .take(3)
                .collect();
            if (2..=16).contains(&data_rows) && !chart_cols.is_empty() {
                let kind = if data_rows > 6 {
                    ChartType::Bar
                } else {
                    ChartType::Column
                };
                let mut chart = Chart::new(kind);
                chart.title().set_name(name);
                for &c in &chart_cols {
                    let s = chart.add_series();
                    s.set_name((name.as_str(), 0, c as u16))
                        .set_categories((name.as_str(), 1, 0, end_r, 0))
                        .set_values((name.as_str(), 1, c as u16, end_r, c as u16));
                }
                if chart_cols.len() == 1 {
                    chart.legend().set_hidden();
                }
                chart.set_width(520);
                chart.set_height(320);
                let _ = ws.insert_chart(1, (col_count + 1) as u16, &chart);
            }
        }
    }

    wb.save_to_buffer().ok()
}

/// Writes the document's tables as a workbook at `out`. Returns how many sheets it has; with no tables, writes
/// nothing and returns 0.
pub fn sheet(document: &Document, out: &Path) -> Result<usize, String> {
    let t = tables(document);
    match workbook(&t) {
        Some(bytes) => {
            crate::workspace::write_atomic(out, &bytes)?;
            Ok(t.len())
        }
        None => Ok(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MD: &str = "## Budget breakdown\n\n| Item | Cost | Share | Note |\n|---|---:|---:|---|\n| User interviews | $90 | 75% | =SUM(A1) |\n| OpenRouter credit | $20 | 16.7% | 4,200 |\n| Domain | $10 | 8.3% | 007 |\n| **Total** | **$120** | **100%** | $0–$10 |\n\n## Budget breakdown\n\n| A | B |\n|---|---|\n| x | 1 |\n";

    #[test]
    fn workbook_writes_typed_numbers_app_formulas_column_widths_and_native_charts() {
        let doc = crate::office_export::parse("Report", "", MD).unwrap();
        let t = tables(&doc);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].0, "Budget breakdown");
        assert_eq!(t[1].0, "Budget breakdown (2)", "sheet names stay unique");
        let bytes = workbook(&t).unwrap();
        assert!(bytes.starts_with(b"PK"), "valid xlsx zip");

        // Reads back cleanly via calamine (the app's own spreadsheet reader).
        let back = crate::office::read("xlsx", &bytes)
            .expect("Excel's format, read back by the app's own reader");
        let first = &back.pages[0];
        assert!(first.starts_with("Sheet: Budget breakdown"), "{first}");
        for v in ["User interviews", "90", "=SUM(A1)", "4200", "007", "120"] {
            assert!(first.contains(v), "expected {v} in {first}");
        }

        // Inspect generated XML directly for live SUM formulas, safe literal text, column widths, and chart part.
        let tmp = std::env::temp_dir().join(format!("bff-xlsx-test-{}.xlsx", std::process::id()));
        std::fs::write(&tmp, &bytes).unwrap();
        let unzip = |part: &str| {
            String::from_utf8_lossy(
                &std::process::Command::new("/usr/bin/unzip")
                    .args(["-p"])
                    .arg(&tmp)
                    .arg(part)
                    .output()
                    .unwrap()
                    .stdout,
            )
            .into_owned()
        };
        let sheet1 = unzip("xl/worksheets/sheet1.xml");
        let shared = unzip("xl/sharedStrings.xml");
        let chart1 = unzip("xl/charts/chart1.xml");
        let _ = std::fs::remove_file(&tmp);

        assert!(
            sheet1.contains("<f>SUM(B2:B4)</f>"),
            "Total row should have app-owned live SUM formula: {sheet1}"
        );
        assert!(
            sheet1.contains("<cols>"),
            "column widths must be set so cells do not clip"
        );
        assert!(
            shared.contains("=SUM(A1)"),
            "untrusted =SUM(A1) text must remain a literal shared string, never a formula"
        );
        assert!(
            !sheet1.contains("<f>SUM(A1)</f>"),
            "untrusted formula text must never become an XML <f> formula"
        );
        assert!(
            chart1.contains("<c:barChart>") || chart1.contains("<c:chart>"),
            "numeric table should include a native Excel chart"
        );
    }

    #[test]
    fn a_document_with_no_table_makes_no_workbook_and_sheet_names_respect_word_boundaries() {
        let doc = crate::office_export::parse("Report", "", "## Plain\n\nNo table here.").unwrap();
        assert!(workbook(&tables(&doc)).is_none());
        assert_eq!(sheet_name("A/B: [x]?", &[]), "AB x");
        assert_eq!(sheet_name("", &[]), "Table");
        let long = sheet_name("What does $100 buy, and what changes", &[]);
        assert!(long.chars().count() <= 31);
        assert_eq!(
            long, "What does $100 buy, and what",
            "truncates at word boundary"
        );
        assert_eq!(column(0), "A");
        assert_eq!(column(26), "AA");
    }

    #[test]
    fn total_row_sums_additive_dollars_but_preserves_weighted_rates_and_percentages() {
        let md = "## ARR\n\n| Region | Q3 ARR | YoY Growth | Win Rate |\n|---|---:|---:|---:|\n| NA | $2,790,000 | 31.2% | 29.5% |\n| EMEA | $1,285,000 | 24.8% | 24.0% |\n| APAC | $745,000 | 19.4% | 21.5% |\n| Total | $4,820,000 | 28.4% | 26.1% |\n";
        let doc = crate::office_export::parse("Board", "", md).unwrap();
        let tmp = std::env::temp_dir().join(format!("bff-xlsx-rates-{}.xlsx", std::process::id()));
        sheet(&doc, &tmp).unwrap();
        let xml = String::from_utf8_lossy(
            &std::process::Command::new("/usr/bin/unzip")
                .args(["-p"])
                .arg(&tmp)
                .arg("xl/worksheets/sheet1.xml")
                .output()
                .unwrap()
                .stdout,
        )
        .into_owned();
        let _ = std::fs::remove_file(&tmp);

        assert!(
            xml.contains("<f>SUM(B2:B4)</f>"),
            "additive ARR column must use live SUM formula"
        );
        assert!(
            !xml.contains("<f>SUM(C2:C4)</f>") && !xml.contains("<f>SUM(D2:D4)</f>"),
            "weighted YoY Growth and Win Rate must NOT be overwritten with SUM: {xml}"
        );
        assert!(
            xml.contains("<v>0.284</v>") && xml.contains("<v>0.261</v>"),
            "exact weighted percentages must be preserved as typed numbers"
        );
    }
}
