//! Unified chart specification and pure-Rust renderer (SVG for Typst PDF, PNG via `resvg` for Word,
//! and structured data for PptxGenJS and `rust_xlsxwriter`). One data model ensures identical numbers
//! across Word, PDF, PowerPoint, and Excel without spawning external chart subprocesses.

use crate::office_export::{Block, Document, Span};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

const MAX_CATEGORIES: usize = 16;
const MAX_SERIES: usize = 6;

/// How a cell's numeric value should be formatted across charts and Excel sheets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberFormat {
    Integer,
    Decimal,
    Currency,
    Percent,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumericCell {
    pub value: f64,
    pub format: NumberFormat,
    /// Decimal places seen in the source cell (used for currency/percent display fidelity).
    pub decimals: u8,
}

/// Parses a human-readable numeric cell (`$1,250`, `-$40.50`, `12.5%`, `4,200`, `-3.5`) into a typed
/// value and format. Explicitly returns `None` for ranges (`$0–$10`, `10-20`), leading-zero IDs (`007`),
/// and formula-like text (`=SUM(A1)`, `+CMD`, `@foo`) so formula injection and misparsing cannot occur.
pub fn parse_numeric_cell(raw: &str) -> Option<NumericCell> {
    let s = raw.trim().trim_matches('*').trim();
    if s.is_empty() || s.len() > 32 {
        return None;
    }
    if s.starts_with(['=', '+', '@']) {
        return None;
    }
    // Reject ranges like "$0–$10", "$5-$10", "10 to 20", or strings with interior spaces/letters.
    if s.contains(['–', '—', ' ', '/']) {
        return None;
    }

    let (neg, rest) = if let Some(r) = s.strip_prefix('-') {
        (true, r)
    } else {
        (false, s)
    };

    let (is_currency, rest) = if let Some(r) = rest.strip_prefix('$') {
        (true, r)
    } else if !neg {
        if let Some(r) = rest.strip_prefix("-$") {
            return parse_numeric_cell(&format!("-${r}"));
        }
        (false, rest)
    } else {
        (false, rest)
    };

    let (is_percent, rest) = if let Some(r) = rest.strip_suffix('%') {
        (true, r)
    } else {
        (false, rest)
    };

    if is_currency && is_percent {
        return None;
    }
    if rest.is_empty() || rest.contains('-') || rest.contains('$') || rest.contains('%') {
        return None;
    }

    // Validate comma grouping if commas are present (e.g. "1,250" or "1,250,000.50").
    let (whole_raw, frac_raw) = match rest.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (rest, None),
    };
    if whole_raw.is_empty() {
        return None;
    }
    if whole_raw.contains(',') {
        let parts: Vec<&str> = whole_raw.split(',').collect();
        if parts.len() < 2
            || parts[0].is_empty()
            || parts[0].len() > 3
            || !parts[0].chars().all(|c| c.is_ascii_digit())
            || !parts[1..]
                .iter()
                .all(|p| p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))
        {
            return None;
        }
    } else if !whole_raw.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if let Some(f) = frac_raw {
        if f.is_empty() || !f.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
    }

    let whole_clean = whole_raw.replace(',', "");
    // Keep leading-zero codes like "007" or ZIP codes as text, unless currency or explicit decimal like "0.5".
    if !is_currency && whole_clean.len() > 1 && whole_clean.starts_with('0') {
        return None;
    }
    let digits_total = whole_clean.len() + frac_raw.map_or(0, str::len);
    if digits_total > 15 {
        return None;
    }

    let num_str = match frac_raw {
        Some(f) => format!("{whole_clean}.{f}"),
        None => whole_clean,
    };
    let mut val: f64 = num_str.parse().ok()?;
    if !val.is_finite() {
        return None;
    }
    if neg {
        val = -val;
    }
    let decimals = frac_raw.map_or(0, |f| f.len().min(4) as u8);
    let format = if is_currency {
        NumberFormat::Currency
    } else if is_percent {
        val /= 100.0;
        NumberFormat::Percent
    } else if frac_raw.is_some() {
        NumberFormat::Decimal
    } else {
        NumberFormat::Integer
    };

    Some(NumericCell {
        value: val,
        format,
        decimals,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    Bar,
    HorizontalBar,
    GroupedBar,
    Line,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartSeries {
    pub name: String,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartSpec {
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    pub kind: ChartKind,
    #[serde(default)]
    pub format: Option<NumberFormat>,
    pub categories: Vec<String>,
    pub series: Vec<ChartSeries>,
}

impl ChartSpec {
    /// Parses and strictly bounds a model-authored JSON chart specification.
    pub fn from_json(raw: &str) -> Result<Self, String> {
        let mut spec: Self =
            serde_json::from_str(raw.trim()).map_err(|e| format!("invalid chart JSON: {e}"))?;
        spec.title = spec.title.trim().chars().take(120).collect();
        if spec.title.is_empty() {
            return Err("chart title is empty".into());
        }
        if spec.categories.len() < 2 || spec.categories.len() > MAX_CATEGORIES {
            return Err(format!(
                "chart must have between 2 and {MAX_CATEGORIES} categories"
            ));
        }
        if spec.series.is_empty() || spec.series.len() > MAX_SERIES {
            return Err(format!("chart must have between 1 and {MAX_SERIES} series"));
        }
        for c in &mut spec.categories {
            *c = c.trim().chars().take(48).collect();
        }
        for s in &mut spec.series {
            s.name = s.name.trim().chars().take(48).collect();
            if s.values.len() != spec.categories.len() {
                return Err(format!(
                    "series '{}' has {} values for {} categories",
                    s.name,
                    s.values.len(),
                    spec.categories.len()
                ));
            }
            if s.values.iter().any(|v| !v.is_finite()) {
                return Err("chart values must be finite numbers".into());
            }
        }
        Ok(spec)
    }
}

fn plain_text(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|s| s.text.as_str())
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn is_total_label(s: &str) -> bool {
    let low = s.trim().trim_matches('*').trim().to_lowercase();
    low == "total" || low.starts_with("total ") || low.starts_with("total:") || low == "subtotal"
}

/// Automatically derives a `ChartSpec` from a Markdown table when it has a label column and 1..=4
/// numeric columns with at least 2 non-Total rows and at least one non-zero value.
pub fn chart_from_table(title: &str, rows: &[Vec<Vec<Span>>]) -> Option<ChartSpec> {
    if rows.len() < 3 {
        return None;
    }
    let headers: Vec<String> = rows[0].iter().map(|c| plain_text(c)).collect();
    if headers.len() < 2 {
        return None;
    }
    // Filter out Total/Subtotal rows so totals do not dwarf individual items on the chart.
    let body: Vec<Vec<String>> = rows[1..]
        .iter()
        .map(|r| r.iter().map(|c| plain_text(c)).collect::<Vec<_>>())
        .filter(|r| {
            r.first()
                .is_some_and(|first| !first.is_empty() && !is_total_label(first))
        })
        .collect();
    if body.len() < 2 || body.len() > MAX_CATEGORIES {
        return None;
    }

    // Identify columns (index >= 1) where at least 80% of body cells parse as numbers.
    let mut numeric_cols: Vec<(usize, String, Vec<f64>, NumberFormat)> = Vec::new();
    for (col_idx, header) in headers.iter().enumerate().skip(1) {
        let mut parsed = Vec::with_capacity(body.len());
        let mut ok_count = 0usize;
        let mut fmt: Option<NumberFormat> = None;
        for row in &body {
            let cell = row.get(col_idx).map(String::as_str).unwrap_or("");
            if let Some(n) = parse_numeric_cell(cell) {
                ok_count += 1;
                fmt.get_or_insert(n.format);
                parsed.push(n.value);
            } else {
                parsed.push(0.0);
            }
        }
        // Skip columns that look like sequential numbering ("1, 2, 3, 4") or years ("2025, 2026").
        let header_low = header.to_lowercase();
        let skip_header = matches!(header_low.as_str(), "#" | "no" | "no." | "week" | "step");
        if !skip_header && ok_count * 5 >= body.len() * 4 && parsed.iter().any(|v| v.abs() > 1e-9) {
            numeric_cols.push((
                col_idx,
                header.clone(),
                parsed,
                fmt.unwrap_or(NumberFormat::Decimal),
            ));
        }
    }
    if numeric_cols.is_empty() {
        return None;
    }
    // Require compatible units across plotted series (do not plot raw counts next to percentages on one axis).
    let primary_fmt = numeric_cols[0].3;
    numeric_cols.retain(|c| {
        c.3 == primary_fmt
            || matches!(
                (c.3, primary_fmt),
                (NumberFormat::Integer, NumberFormat::Decimal)
                    | (NumberFormat::Decimal, NumberFormat::Integer)
            )
    });
    if numeric_cols.is_empty() {
        return None;
    }
    if numeric_cols.len() > 4 {
        numeric_cols.truncate(4);
    }

    let categories: Vec<String> = body
        .iter()
        .map(|r| {
            let label = r.first().cloned().unwrap_or_default();
            if label.chars().count() > 28 {
                format!("{}…", label.chars().take(27).collect::<String>().trim_end())
            } else {
                label
            }
        })
        .collect();

    let kind = if numeric_cols.len() > 1 {
        ChartKind::GroupedBar
    } else if categories.len() > 6 || categories.iter().any(|c| c.chars().count() > 18) {
        ChartKind::HorizontalBar
    } else {
        ChartKind::Bar
    };

    let series: Vec<ChartSeries> = numeric_cols
        .into_iter()
        .map(|(_, name, values, _)| ChartSeries { name, values })
        .collect();

    let chart_title = if title.trim().is_empty() {
        series
            .first()
            .map(|s: &ChartSeries| s.name.clone())
            .unwrap_or_else(|| "Overview".into())
    } else {
        title.trim().to_string()
    };

    Some(ChartSpec {
        title: chart_title,
        subtitle: None,
        kind,
        format: Some(primary_fmt),
        categories,
        series,
    })
}

/// Extracts chart specs associated with blocks in a parsed `Document`.
/// Returns `(block_index, ChartSpec)` pairs so Word and PDF can render each chart right after its table
/// or explicit `chart` block.
pub fn charts_for_document(doc: &Document) -> Vec<(usize, ChartSpec)> {
    let mut out = Vec::new();
    let mut heading = doc.title.clone();
    for (idx, block) in doc.blocks.iter().enumerate() {
        match block.kind.as_str() {
            "heading" => {
                let h = plain_text(&block.runs);
                if !h.is_empty() {
                    heading = h;
                }
            }
            "chart" => {
                let raw = plain_text(&block.runs);
                if let Ok(spec) = ChartSpec::from_json(&raw) {
                    out.push((idx, spec));
                }
            }
            "table" => {
                if let Some(spec) = chart_from_table(&heading, &block.rows) {
                    out.push((idx, spec));
                }
            }
            _ => {}
        }
    }
    out
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn format_value(val: f64, fmt: Option<NumberFormat>) -> String {
    match fmt {
        Some(NumberFormat::Currency) => {
            let abs = val.abs();
            let sign = if val < 0.0 { "-" } else { "" };
            if (abs - abs.round()).abs() < 0.005 {
                format!("{sign}${}", format_commas(abs.round() as u64))
            } else {
                format!("{sign}${abs:.2}")
            }
        }
        Some(NumberFormat::Percent) => {
            let pct = val * 100.0;
            if (pct - pct.round()).abs() < 0.05 {
                format!("{}%", pct.round() as i64)
            } else {
                format!("{pct:.1}%")
            }
        }
        Some(NumberFormat::Integer) => {
            let sign = if val < 0.0 { "-" } else { "" };
            format!("{sign}{}", format_commas(val.abs().round() as u64))
        }
        _ => {
            if (val - val.round()).abs() < 0.005 {
                let sign = if val < 0.0 { "-" } else { "" };
                format!("{sign}{}", format_commas(val.abs().round() as u64))
            } else {
                format!("{val:.1}")
            }
        }
    }
}

fn format_commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn nice_max(raw_max: f64) -> f64 {
    if raw_max <= 0.0 {
        return 1.0;
    }
    let exp = raw_max.log10().floor();
    let base = 10f64.powf(exp);
    let frac = raw_max / base;
    let nice = if frac <= 1.0 {
        1.0
    } else if frac <= 1.5 {
        1.5
    } else if frac <= 2.0 {
        2.0
    } else if frac <= 2.5 {
        2.5
    } else if frac <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * base
}

fn palette(accent_hex: &str) -> [String; 6] {
    let a = if accent_hex.len() == 6 && accent_hex.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{accent_hex}")
    } else {
        "#1B4DFF".into()
    };
    [
        a,
        "#0F766E".into(),
        "#D97706".into(),
        "#6366F1".into(),
        "#64748B".into(),
        "#BE123C".into(),
    ]
}

/// Renders a crisp, publication-grade SVG chart (`720x390` viewBox) with direct data labels,
/// subtle horizontal gridlines, clean sans typography, and zero decorative clutter.
pub fn render_svg(spec: &ChartSpec, accent_hex: &str) -> String {
    let w = 720.0_f64;
    let h = 390.0_f64;
    let colors = palette(accent_hex);
    let max_val = spec
        .series
        .iter()
        .flat_map(|s| s.values.iter().copied())
        .fold(0.0_f64, |a, b| a.max(b.max(0.0)));
    let min_val = spec
        .series
        .iter()
        .flat_map(|s| s.values.iter().copied())
        .fold(0.0_f64, |a, b| a.min(b.min(0.0)));
    let axis_max = if max_val > 0.0 {
        nice_max(max_val * 1.12)
    } else if min_val < 0.0 {
        0.0
    } else {
        1.0
    };
    let axis_min = if min_val < 0.0 {
        -nice_max(min_val.abs() * 1.12)
    } else {
        0.0
    };
    let axis_span = (axis_max - axis_min).max(1.0);

    let mut svg = String::with_capacity(4096);
    svg.push_str(&format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"##
    ));
    svg.push_str(
        r##"<rect x="0" y="0" width="720" height="390" rx="8" fill="#FFFFFF" stroke="#E5E7EB" stroke-width="1"/>"##,
    );
    // Title & optional subtitle
    svg.push_str(&format!(
        r##"<text x="28" y="34" font-family="Helvetica Neue, Arial, sans-serif" font-size="15" font-weight="700" fill="#111827">{}</text>"##,
        xml_esc(&spec.title)
    ));
    let plot_top = if let Some(sub) = &spec.subtitle {
        svg.push_str(&format!(
            r##"<text x="28" y="52" font-family="Helvetica Neue, Arial, sans-serif" font-size="11" fill="#6B7280">{}</text>"##,
            xml_esc(sub)
        ));
        74.0
    } else {
        60.0
    };

    // Legend for multi-series charts
    let plot_top = if spec.series.len() > 1 {
        let mut lx = 28.0;
        let ly = plot_top - 4.0;
        for (i, s) in spec.series.iter().enumerate() {
            let color = &colors[i % colors.len()];
            svg.push_str(&format!(
                r##"<rect x="{lx:.1}" y="{:.1}" width="10" height="10" rx="2" fill="{color}"/>"##,
                ly - 9.0
            ));
            svg.push_str(&format!(
                r##"<text x="{:.1}" y="{ly:.1}" font-family="Helvetica Neue, Arial, sans-serif" font-size="11" fill="#374151">{}</text>"##,
                lx + 15.0,
                xml_esc(&s.name)
            ));
            lx += 28.0 + (s.name.chars().count() as f64 * 6.8).max(48.0);
            if lx > w - 80.0 {
                break;
            }
        }
        plot_top + 18.0
    } else {
        plot_top
    };

    match spec.kind {
        ChartKind::HorizontalBar => {
            let left = 188.0;
            let right = w - 68.0;
            let bottom = h - 32.0;
            let plot_w = (right - left).max(100.0);
            let plot_h = (bottom - plot_top).max(80.0);
            // Vertical gridlines
            for tick in 0..=4 {
                let frac = tick as f64 / 4.0;
                let gx = left + plot_w * frac;
                svg.push_str(&format!(
                    r##"<line x1="{gx:.1}" y1="{plot_top:.1}" x2="{gx:.1}" y2="{bottom:.1}" stroke="#EEF0F4" stroke-width="1"/>"##
                ));
                let tick_val = format_value(axis_max * frac, spec.format);
                svg.push_str(&format!(
                    r##"<text x="{gx:.1}" y="{:.1}" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="10" fill="#6B7280">{}</text>"##,
                    bottom + 16.0,
                    xml_esc(&tick_val)
                ));
            }
            let n = spec.categories.len().max(1);
            let row_h = plot_h / n as f64;
            let bar_h = (row_h * 0.56).clamp(10.0, 26.0);
            let values = &spec.series[0].values;
            for (i, cat) in spec.categories.iter().enumerate() {
                let cy = plot_top + row_h * (i as f64 + 0.5);
                let val = values.get(i).copied().unwrap_or(0.0).max(0.0);
                let bw = ((val / axis_max) * plot_w).clamp(0.0, plot_w);
                svg.push_str(&format!(
                    r##"<text x="{:.1}" y="{:.1}" text-anchor="end" font-family="Helvetica Neue, Arial, sans-serif" font-size="11" fill="#1F2937">{}</text>"##,
                    left - 10.0,
                    cy + 4.0,
                    xml_esc(cat)
                ));
                svg.push_str(&format!(
                    r##"<rect x="{left:.1}" y="{:.1}" width="{bw:.1}" height="{bar_h:.1}" rx="3" fill="{}"/>"##,
                    cy - bar_h / 2.0,
                    colors[0]
                ));
                let label = format_value(val, spec.format);
                svg.push_str(&format!(
                    r##"<text x="{:.1}" y="{:.1}" font-family="Helvetica Neue, Arial, sans-serif" font-size="11" font-weight="600" fill="#111827">{}</text>"##,
                    left + bw + 6.0,
                    cy + 4.0,
                    xml_esc(&label)
                ));
            }
        }
        ChartKind::Line => {
            let left = 64.0;
            let right = w - 28.0;
            let bottom = h - 46.0;
            let plot_w = right - left;
            let plot_h = bottom - plot_top;
            for tick in 0..=4 {
                let frac = tick as f64 / 4.0;
                let gy = bottom - plot_h * frac;
                svg.push_str(&format!(
                    r##"<line x1="{left:.1}" y1="{gy:.1}" x2="{right:.1}" y2="{gy:.1}" stroke="{}" stroke-width="1"/>"##,
                    if tick == 0 { "#CBD5E1" } else { "#EEF0F4" }
                ));
                let tick_val = format_value(axis_max * frac, spec.format);
                svg.push_str(&format!(
                    r##"<text x="{:.1}" y="{:.1}" text-anchor="end" font-family="Helvetica Neue, Arial, sans-serif" font-size="10" fill="#6B7280">{}</text>"##,
                    left - 8.0,
                    gy + 3.5,
                    xml_esc(&tick_val)
                ));
            }
            let n = spec.categories.len().max(2);
            let step = plot_w / (n - 1) as f64;
            for (i, cat) in spec.categories.iter().enumerate() {
                let x = left + step * i as f64;
                svg.push_str(&format!(
                    r##"<text x="{x:.1}" y="{:.1}" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="10.5" fill="#374151">{}</text>"##,
                    bottom + 18.0,
                    xml_esc(cat)
                ));
            }
            for (si, s) in spec.series.iter().enumerate() {
                let color = &colors[si % colors.len()];
                let pts: Vec<(f64, f64, f64)> = s
                    .values
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| {
                        let x = left + step * i as f64;
                        let y = bottom - (v.max(0.0) / axis_max) * plot_h;
                        (x, y, v)
                    })
                    .collect();
                let d = pts
                    .iter()
                    .enumerate()
                    .map(|(i, (x, y, _))| {
                        format!("{}{x:.1},{y:.1}", if i == 0 { "M" } else { " L" })
                    })
                    .collect::<String>();
                svg.push_str(&format!(
                    r##"<path d="{d}" fill="none" stroke="{color}" stroke-width="2.5" stroke-linejoin="round" stroke-linecap="round"/>"##
                ));
                for (x, y, v) in pts {
                    svg.push_str(&format!(
                        r##"<circle cx="{x:.1}" cy="{y:.1}" r="4" fill="#FFFFFF" stroke="{color}" stroke-width="2"/>"##
                    ));
                    if spec.series.len() == 1 {
                        svg.push_str(&format!(
                            r##"<text x="{x:.1}" y="{:.1}" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="10.5" font-weight="600" fill="#111827">{}</text>"##,
                            y - 9.0,
                            xml_esc(&format_value(v, spec.format))
                        ));
                    }
                }
            }
        }
        ChartKind::Bar | ChartKind::GroupedBar => {
            let left = 68.0;
            let right = w - 28.0;
            let bottom = h - 46.0;
            let plot_w = right - left;
            let plot_h = bottom - plot_top;
            let zero_y = plot_top + (axis_max / axis_span) * plot_h;
            for tick in 0..=4 {
                let frac = tick as f64 / 4.0;
                let gy = bottom - plot_h * frac;
                let val_at_tick = axis_min + axis_span * frac;
                let is_zero = val_at_tick.abs() < axis_span * 1e-4;
                svg.push_str(&format!(
                    r##"<line x1="{left:.1}" y1="{gy:.1}" x2="{right:.1}" y2="{gy:.1}" stroke="{}" stroke-width="1"/>"##,
                    if is_zero { "#94A3B8" } else { "#EEF0F4" }
                ));
                let tick_val = format_value(val_at_tick, spec.format);
                svg.push_str(&format!(
                    r##"<text x="{:.1}" y="{:.1}" text-anchor="end" font-family="Helvetica Neue, Arial, sans-serif" font-size="10" fill="#6B7280">{}</text>"##,
                    left - 8.0,
                    gy + 3.5,
                    xml_esc(&tick_val)
                ));
            }
            if axis_min < 0.0 && axis_max > 0.0 {
                svg.push_str(&format!(
                    r##"<line x1="{left:.1}" y1="{zero_y:.1}" x2="{right:.1}" y2="{zero_y:.1}" stroke="#94A3B8" stroke-width="1.2"/>"##
                ));
            }
            let n = spec.categories.len().max(1);
            let s_count = spec.series.len().max(1);
            let group_w = plot_w / n as f64;
            let inner_w = (group_w * 0.68).min(s_count as f64 * 48.0);
            let gap = if s_count > 1 { 4.0 } else { 0.0 };
            let bar_w = ((inner_w - gap * (s_count - 1) as f64) / s_count as f64).clamp(10.0, 56.0);
            let total_bars_w = bar_w * s_count as f64 + gap * (s_count - 1) as f64;

            for (i, cat) in spec.categories.iter().enumerate() {
                let gx = left + group_w * (i as f64 + 0.5);
                let start_x = gx - total_bars_w / 2.0;
                let short_cat = if cat.chars().count() > 16 {
                    format!("{}…", cat.chars().take(15).collect::<String>().trim_end())
                } else {
                    cat.clone()
                };
                svg.push_str(&format!(
                    r##"<text x="{gx:.1}" y="{:.1}" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="10.5" fill="#374151">{}</text>"##,
                    bottom + 18.0,
                    xml_esc(&short_cat)
                ));
                for (si, s) in spec.series.iter().enumerate() {
                    let val = s.values.get(i).copied().unwrap_or(0.0);
                    let bh = ((val.abs() / axis_span) * plot_h).clamp(0.0, plot_h);
                    let bx = start_x + si as f64 * (bar_w + gap);
                    let by = if val >= 0.0 { zero_y - bh } else { zero_y };
                    let color = &colors[si % colors.len()];
                    svg.push_str(&format!(
                        r##"<rect x="{bx:.1}" y="{by:.1}" width="{bar_w:.1}" height="{bh:.1}" rx="3" fill="{color}"/>"##
                    ));
                    if s_count <= 2 {
                        let label = format_value(val, spec.format);
                        let label_y = if val >= 0.0 {
                            (by - 6.0).max(plot_top + 10.0)
                        } else {
                            (by + bh + 12.0).min(bottom - 2.0)
                        };
                        svg.push_str(&format!(
                            r##"<text x="{:.1}" y="{:.1}" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="10" font-weight="600" fill="#111827">{}</text>"##,
                            bx + bar_w / 2.0,
                            label_y,
                            xml_esc(&label)
                        ));
                    }
                }
            }
        }
    }

    svg.push_str("</svg>");
    svg
}

fn system_fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    static DB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    })
    .clone()
}

/// Rasterizes a chart to a crisp 2× PNG (`1440×780`) in pure Rust for embedding in Word (`.docx`).
pub fn render_png(spec: &ChartSpec, accent_hex: &str) -> Result<(Vec<u8>, [u32; 2]), String> {
    let svg = render_svg(spec, accent_hex);
    let opts = resvg::usvg::Options {
        fontdb: system_fontdb(),
        font_family: "Helvetica Neue".to_string(),
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_str(&svg, &opts)
        .map_err(|e| format!("chart SVG parse error: {e}"))?;
    let scale = 2.0_f32;
    let w = (tree.size().width() * scale).round() as u32;
    let h = (tree.size().height() * scale).round() as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)
        .ok_or_else(|| "could not allocate chart pixel buffer".to_string())?;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let png = pixmap
        .encode_png()
        .map_err(|e| format!("chart PNG encode error: {e}"))?;
    Ok((png, [w, h]))
}

/// Checks whether a Markdown fenced code block (` ```chart `) should be parsed as a `ChartSpec`.
pub fn is_chart_block(block: &Block) -> bool {
    block.kind == "chart"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_parser_handles_currency_percent_commas_and_rejects_ranges_and_formulas() {
        assert_eq!(
            parse_numeric_cell("$1,250"),
            Some(NumericCell {
                value: 1250.0,
                format: NumberFormat::Currency,
                decimals: 0
            })
        );
        assert_eq!(
            parse_numeric_cell("-$40.50"),
            Some(NumericCell {
                value: -40.5,
                format: NumberFormat::Currency,
                decimals: 2
            })
        );
        assert_eq!(
            parse_numeric_cell("12.5%"),
            Some(NumericCell {
                value: 0.125,
                format: NumberFormat::Percent,
                decimals: 1
            })
        );
        assert_eq!(
            parse_numeric_cell("4,200"),
            Some(NumericCell {
                value: 4200.0,
                format: NumberFormat::Integer,
                decimals: 0
            })
        );
        assert_eq!(parse_numeric_cell("$0–$10"), None);
        assert_eq!(parse_numeric_cell("007"), None);
        assert_eq!(parse_numeric_cell("=SUM(A1:A5)"), None);
        assert_eq!(parse_numeric_cell("+1+1"), None);
        assert_eq!(parse_numeric_cell("@cmd"), None);
    }

    #[test]
    fn table_auto_extracts_chart_skipping_total_row_and_renders_svg_and_png() {
        let md = "## Budget\n\n| Item | Cost |\n|---|---:|\n| User interviews | $90 |\n| OpenRouter credit | $20 |\n| Domain | $12 |\n| **Total** | **$122** |\n";
        let doc = crate::office_export::parse("Launch Plan", "", md).unwrap();
        let charts = charts_for_document(&doc);
        assert_eq!(charts.len(), 1);
        let spec = &charts[0].1;
        assert_eq!(spec.title, "Budget");
        assert_eq!(spec.categories.len(), 3, "Total row must be excluded");
        assert_eq!(spec.series[0].values, vec![90.0, 20.0, 12.0]);
        assert_eq!(spec.format, Some(NumberFormat::Currency));

        let svg = render_svg(spec, "1B4DFF");
        assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
        assert!(svg.contains("$90") && svg.contains("User interviews"));

        let (png, [w, h]) = render_png(spec, "1B4DFF").unwrap();
        assert!(png.starts_with(&[137, 80, 78, 71]), "valid PNG signature");
        assert_eq!((w, h), (1440, 780));
    }

    #[test]
    fn hostile_chart_labels_are_xml_escaped_and_bounds_enforced() {
        let spec = ChartSpec::from_json(
            r#"{"title":"<script>x</script>","kind":"bar","categories":["A&B","C<D"],"series":[{"name":"S1","values":[10,20]}]}"#,
        )
        .unwrap();
        let svg = render_svg(&spec, "1B4DFF");
        assert!(!svg.contains("<script>"));
        assert!(svg.contains("&lt;script&gt;") && svg.contains("A&amp;B"));
        assert!(ChartSpec::from_json(
            r#"{"title":"Bad","kind":"bar","categories":["OnlyOne"],"series":[{"name":"S","values":[1]}]}"#
        )
        .is_err());
    }
}
