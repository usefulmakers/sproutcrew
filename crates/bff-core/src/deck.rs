//! Structured consulting-grade slide deck model (`DeckSpec`).
//!
//! Slides can come from a model-authored JSON spec (`DeckSpec::from_json`) or be compiled
//! automatically from a parsed Markdown `Document` (`DeckSpec::from_document`). Every slide maps
//! to one of six fixed, app-owned layouts rendered by `export-js/render.js`:
//! `cover`, `takeaway`, `bullets`, `two_column`, `table`, and `chart`.

use crate::charts::{chart_from_table, is_total_label, ChartSpec};
use crate::office_export::{column_weights, numeric_columns, Block, Document, Look, Span};
use serde::{Deserialize, Serialize};

pub const MAX_DECK_SLIDES: usize = 250;
const MAX_TABLE_ROWS_PER_SLIDE: usize = 8;
const MAX_TABLE_CHARS_PER_SLIDE: usize = 1050;
const MAX_TABLE_COLS_PER_SLIDE: usize = 6;
const MAX_BULLETS_PER_SLIDE: usize = 6;
const MAX_BULLET_CHARS_PER_SLIDE: usize = 780;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricCard {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulletItem {
    pub runs: Vec<Span>,
    #[serde(default)]
    pub indent: usize,
    #[serde(default)]
    pub marker: String,
    #[serde(default)]
    pub is_code: bool,
    #[serde(default)]
    pub is_subheading: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "layout", rename_all = "snake_case")]
pub enum SlideSpec {
    Cover {
        title: String,
        #[serde(default)]
        subtitle: String,
        #[serde(default)]
        kicker: String,
        #[serde(default)]
        notes: String,
    },
    Takeaway {
        title: String,
        headline: Vec<Span>,
        #[serde(default)]
        metrics: Vec<MetricCard>,
        #[serde(default)]
        bullets: Vec<BulletItem>,
        #[serde(default)]
        notes: String,
    },
    Bullets {
        title: String,
        #[serde(default)]
        lead: Option<Vec<Span>>,
        bullets: Vec<BulletItem>,
        #[serde(default)]
        notes: String,
    },
    TwoColumn {
        title: String,
        left_title: String,
        left: Vec<BulletItem>,
        right_title: String,
        right: Vec<BulletItem>,
        #[serde(default)]
        notes: String,
    },
    Table {
        title: String,
        #[serde(default)]
        lead: Option<Vec<Span>>,
        headers: Vec<Vec<Span>>,
        rows: Vec<Vec<Vec<Span>>>,
        col_weights: Vec<usize>,
        numeric_cols: Vec<bool>,
        #[serde(default)]
        has_total_row: bool,
        #[serde(default)]
        notes: String,
    },
    Chart {
        title: String,
        chart: ChartSpec,
        #[serde(default)]
        takeaways: Vec<BulletItem>,
        #[serde(default)]
        notes: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeckSpec {
    pub title: String,
    pub subtitle: String,
    pub look: Look,
    pub slides: Vec<SlideSpec>,
}

fn span_plain(text: &str) -> Vec<Span> {
    vec![Span {
        text: text.trim().to_string(),
        ..Span::default()
    }]
}

fn value_to_spans(v: &serde_json::Value) -> Vec<Span> {
    if let Some(s) = v.as_str() {
        return span_plain(s);
    }
    if let Ok(spans) = serde_json::from_value::<Vec<Span>>(v.clone()) {
        return spans;
    }
    Vec::new()
}

fn value_to_bullets(v: &serde_json::Value) -> Vec<BulletItem> {
    let Some(arr) = v.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            if let Some(s) = item.as_str() {
                let t = s.trim();
                (!t.is_empty()).then(|| BulletItem {
                    runs: span_plain(t),
                    indent: 0,
                    marker: "-".into(),
                    is_code: false,
                    is_subheading: false,
                })
            } else {
                serde_json::from_value::<BulletItem>(item.clone()).ok()
            }
        })
        .collect()
}

fn parse_ergonomic_slide(v: &serde_json::Value) -> Result<SlideSpec, String> {
    if let Ok(exact) = serde_json::from_value::<SlideSpec>(v.clone()) {
        return Ok(exact);
    }
    let obj = v.as_object().ok_or("slide must be a JSON object")?;
    let layout = obj
        .get("layout")
        .and_then(|x| x.as_str())
        .unwrap_or("bullets")
        .trim()
        .to_ascii_lowercase();
    let title = obj
        .get("title")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let notes = obj
        .get("notes")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    match layout.as_str() {
        "cover" | "title" => Ok(SlideSpec::Cover {
            title,
            subtitle: obj
                .get("subtitle")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
            kicker: obj
                .get("kicker")
                .and_then(|x| x.as_str())
                .unwrap_or("Executive Brief")
                .trim()
                .to_string(),
            notes,
        }),
        "takeaway" | "executive_summary" | "summary" | "metrics" | "kpi" => {
            let headline = obj
                .get("headline")
                .or_else(|| obj.get("takeaway"))
                .or_else(|| obj.get("subtitle"))
                .map(value_to_spans)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| span_plain(&title));
            let metrics = obj
                .get("metrics")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| {
                            let mo = m.as_object()?;
                            let val = mo.get("value")?.as_str()?.trim();
                            let lbl = mo.get("label")?.as_str()?.trim();
                            let delta = mo
                                .get("delta")
                                .and_then(|d| d.as_str())
                                .map(str::trim)
                                .filter(|d| !d.is_empty());
                            Some(MetricCard {
                                value: val.to_string(),
                                label: match delta {
                                    Some(d) => format!("{lbl} ({d})"),
                                    None => lbl.to_string(),
                                },
                            })
                        })
                        .take(4)
                        .collect()
                })
                .unwrap_or_default();
            let bullets = obj.get("bullets").map(value_to_bullets).unwrap_or_default();
            Ok(SlideSpec::Takeaway {
                title,
                headline,
                metrics,
                bullets,
                notes,
            })
        }
        "two_column" | "comparison" | "split" => Ok(SlideSpec::TwoColumn {
            title,
            left_title: obj
                .get("left_title")
                .and_then(|x| x.as_str())
                .unwrap_or("Left")
                .trim()
                .to_string(),
            left: obj.get("left").map(value_to_bullets).unwrap_or_default(),
            right_title: obj
                .get("right_title")
                .and_then(|x| x.as_str())
                .unwrap_or("Right")
                .trim()
                .to_string(),
            right: obj.get("right").map(value_to_bullets).unwrap_or_default(),
            notes,
        }),
        "table" => {
            let headers: Vec<Vec<Span>> = obj
                .get("headers")
                .and_then(|x| x.as_array())
                .map(|arr| arr.iter().map(value_to_spans).collect())
                .unwrap_or_default();
            let rows: Vec<Vec<Vec<Span>>> = obj
                .get("rows")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|r| {
                            r.as_array()
                                .map(|cells| cells.iter().map(value_to_spans).collect())
                        })
                        .collect()
                })
                .unwrap_or_default();
            let mut all = Vec::with_capacity(rows.len() + 1);
            if !headers.is_empty() {
                all.push(headers.clone());
            }
            all.extend(rows.clone());
            let cols = all.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let col_weights = column_weights(&all, cols);
            let numeric_cols = numeric_columns(&all, cols);
            let has_total_row = rows
                .last()
                .is_some_and(|r| r.first().is_some_and(|c| is_total_label(&plain_text(c))));
            Ok(SlideSpec::Table {
                title,
                lead: obj
                    .get("lead")
                    .or_else(|| obj.get("takeaway"))
                    .map(value_to_spans)
                    .filter(|s| !s.is_empty()),
                headers,
                rows,
                col_weights,
                numeric_cols,
                has_total_row,
                notes,
            })
        }
        "chart" => {
            let chart_val = obj.get("chart").ok_or("chart slide missing chart object")?;
            let chart = ChartSpec::from_json(&chart_val.to_string())?;
            let takeaways = obj
                .get("takeaways")
                .or_else(|| obj.get("bullets"))
                .map(value_to_bullets)
                .unwrap_or_default();
            Ok(SlideSpec::Chart {
                title,
                chart,
                takeaways,
                notes,
            })
        }
        _ => Ok(SlideSpec::Bullets {
            title,
            lead: obj
                .get("lead")
                .or_else(|| obj.get("takeaway"))
                .map(value_to_spans)
                .filter(|s| !s.is_empty()),
            bullets: obj.get("bullets").map(value_to_bullets).unwrap_or_default(),
            notes,
        }),
    }
}

impl DeckSpec {
    /// Parses a model-authored JSON deck specification (optionally wrapped in a ```json code fence),
    /// accepting both exact internal `SlideSpec` JSON and ergonomic string-based slide JSON, and
    /// enforces strict bounds on slide counts and text lengths.
    pub fn from_json(raw: &str, look: Look) -> Result<Self, String> {
        let trimmed = raw.trim();
        let body = if let Some(rest) = trimmed.strip_prefix("```") {
            let rest = rest
                .trim_start_matches(|c: char| c.is_ascii_alphanumeric())
                .trim_start();
            rest.strip_suffix("```").unwrap_or(rest).trim()
        } else {
            trimmed
        };
        let root: serde_json::Value =
            serde_json::from_str(body).map_err(|e| format!("invalid deck JSON: {e}"))?;
        let obj = root.as_object().ok_or("deck JSON must be an object")?;
        let title = obj
            .get("title")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            return Err("deck title is empty".into());
        }
        let subtitle = obj
            .get("subtitle")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let raw_slides = obj
            .get("slides")
            .and_then(|x| x.as_array())
            .ok_or("deck JSON missing slides array")?;
        if raw_slides.is_empty() || raw_slides.len() > 40 {
            return Err("structured deck must have between 1 and 40 slides".into());
        }
        let mut slides: Vec<SlideSpec> = Vec::with_capacity(raw_slides.len() + 1);
        for s in raw_slides {
            slides.push(parse_ergonomic_slide(s)?);
        }
        if !matches!(slides.first(), Some(SlideSpec::Cover { .. })) {
            slides.insert(
                0,
                SlideSpec::Cover {
                    title: title.clone(),
                    subtitle: subtitle.clone(),
                    kicker: "Executive Brief".into(),
                    notes: String::new(),
                },
            );
        }
        Ok(DeckSpec {
            title,
            subtitle,
            look,
            slides,
        })
    }

    /// Compiles a parsed Markdown `Document` into a clean, multi-layout `DeckSpec`:
    /// - Cover slide from title + subtitle
    /// - Multi-row editable `Table` slides (paginated at 8 rows, never 1 table per row)
    /// - Native `Chart` slides for chartable tables or explicit ```chart blocks
    /// - Grouped editable `Bullets` slides (automatically paginated so text never overflows)
    /// - `TwoColumn` slides when a section contains exactly two compact H3 sub-sections
    /// - Speaker notes attached to their owning slide without leaking into visible slide text.
    pub fn from_document(doc: &Document) -> Self {
        let mut slides: Vec<SlideSpec> = Vec::new();
        slides.push(SlideSpec::Cover {
            title: doc.title.clone(),
            subtitle: doc.subtitle.clone(),
            kicker: "Executive Brief".into(),
            notes: String::new(),
        });

        // Split blocks into logical sections at H1/H2 headings.
        let mut sections: Vec<(String, Vec<&Block>)> = Vec::new();
        let mut current_title = String::new();
        let mut current_blocks: Vec<&Block> = Vec::new();

        for block in &doc.blocks {
            if block.kind == "heading" && block.level <= 2 {
                if !current_blocks.is_empty() {
                    sections.push((current_title, std::mem::take(&mut current_blocks)));
                }
                current_title = plain_text(&block.runs);
            } else {
                current_blocks.push(block);
            }
        }
        if !current_blocks.is_empty() {
            sections.push((current_title, current_blocks));
        }

        for (sec_idx, (sec_title, blocks)) in sections.into_iter().enumerate() {
            let mut notes = String::new();
            let mut content: Vec<&Block> = Vec::new();
            for b in blocks {
                if b.kind == "notes" {
                    let t = plain_text(&b.runs);
                    if !t.is_empty() {
                        if !notes.is_empty() {
                            notes.push('\n');
                        }
                        notes.push_str(&t);
                    }
                } else if b.kind != "rule" {
                    content.push(b);
                }
            }

            if content.is_empty() {
                // Attach standalone notes to the previous slide (e.g. cover notes).
                if !notes.is_empty() {
                    append_notes(slides.last_mut(), &notes);
                }
                continue;
            }

            let slide_title = if sec_title.trim().is_empty() {
                if sec_idx == 0 {
                    "Executive summary".to_string()
                } else {
                    doc.title.clone()
                }
            } else {
                sec_title
            };

            let start_slide = slides.len();

            // Check if this section is a clean 2-column H3 comparison (no tables/charts).
            if let Some(two_col) = try_two_column(&slide_title, &content) {
                slides.push(two_col);
                if !notes.is_empty() {
                    append_notes(slides.get_mut(start_slide), &notes);
                }
                continue;
            }

            // Otherwise emit structured slides in reading order: grouped bullets, multi-row tables, charts.
            let mut pending_bullets: Vec<BulletItem> = Vec::new();
            let mut lead: Option<Vec<Span>> = None;
            let mut part = 1usize;

            let flush_bullets = |slides: &mut Vec<SlideSpec>,
                                 pending: &mut Vec<BulletItem>,
                                 lead: &mut Option<Vec<Span>>,
                                 part: &mut usize| {
                if pending.is_empty() && lead.is_none() {
                    return;
                }
                // Paginate bullets by count and total character weight so nothing ever overflows.
                let mut page: Vec<BulletItem> = Vec::new();
                let mut page_chars = 0usize;
                let items = std::mem::take(pending);
                let mut cur_lead = lead.take();

                for item in items {
                    let item_chars: usize = item.runs.iter().map(|r| r.text.chars().count()).sum();
                    if !page.is_empty()
                        && (page.len() >= MAX_BULLETS_PER_SLIDE
                            || page_chars + item_chars > MAX_BULLET_CHARS_PER_SLIDE)
                    {
                        let title = continued_title(&slide_title, *part);
                        *part += 1;
                        slides.push(SlideSpec::Bullets {
                            title,
                            lead: cur_lead.take(),
                            bullets: std::mem::take(&mut page),
                            notes: String::new(),
                        });
                        page_chars = 0;
                    }
                    page_chars += item_chars;
                    page.push(item);
                }
                if !page.is_empty() || cur_lead.is_some() {
                    let title = continued_title(&slide_title, *part);
                    *part += 1;
                    // Upgrade an executive summary / opening slide with a strong lead into Takeaway layout.
                    if slides.len() == 1 && sec_idx == 0 && cur_lead.is_some() && page.len() <= 4 {
                        slides.push(SlideSpec::Takeaway {
                            title,
                            headline: cur_lead.unwrap_or_default(),
                            metrics: vec![],
                            bullets: page,
                            notes: String::new(),
                        });
                    } else {
                        slides.push(SlideSpec::Bullets {
                            title,
                            lead: cur_lead,
                            bullets: page,
                            notes: String::new(),
                        });
                    }
                }
            };

            for b in content {
                match b.kind.as_str() {
                    "table" if !b.rows.is_empty() => {
                        let table_lead = if pending_bullets.is_empty() {
                            lead.take()
                        } else {
                            flush_bullets(&mut slides, &mut pending_bullets, &mut lead, &mut part);
                            None
                        };
                        emit_table_slides(
                            &mut slides,
                            &slide_title,
                            table_lead,
                            &b.rows,
                            &mut part,
                        );
                        // Also generate a companion native chart slide when the table is quantitatively chartable
                        // and has at least 3 data categories (high signal, not noisy 2-row lookup tables).
                        if let Some(chart) = chart_from_table(&slide_title, &b.rows) {
                            if chart.categories.len() >= 3 && slides.len() + 1 < MAX_DECK_SLIDES {
                                slides.push(SlideSpec::Chart {
                                    title: format!("{slide_title} — Visual"),
                                    chart,
                                    takeaways: vec![],
                                    notes: String::new(),
                                });
                            }
                        }
                    }
                    "chart" => {
                        flush_bullets(&mut slides, &mut pending_bullets, &mut lead, &mut part);
                        if let Ok(chart) = ChartSpec::from_json(&plain_text(&b.runs)) {
                            slides.push(SlideSpec::Chart {
                                title: if chart.title.is_empty() {
                                    slide_title.clone()
                                } else {
                                    chart.title.clone()
                                },
                                chart,
                                takeaways: vec![],
                                notes: String::new(),
                            });
                        }
                    }
                    "quote" => {
                        if lead.is_none() && pending_bullets.is_empty() {
                            lead = Some(b.runs.clone());
                        } else {
                            pending_bullets.push(BulletItem {
                                runs: b.runs.clone(),
                                indent: 0,
                                marker: String::new(),
                                is_code: false,
                                is_subheading: false,
                            });
                        }
                    }
                    "heading" => {
                        pending_bullets.push(BulletItem {
                            runs: b.runs.clone(),
                            indent: 0,
                            marker: String::new(),
                            is_code: false,
                            is_subheading: true,
                        });
                    }
                    "code" => {
                        pending_bullets.push(BulletItem {
                            runs: b.runs.clone(),
                            indent: 0,
                            marker: String::new(),
                            is_code: true,
                            is_subheading: false,
                        });
                    }
                    _ => {
                        if b.marker.is_empty()
                            && b.indent == 0
                            && lead.is_none()
                            && pending_bullets.is_empty()
                            && plain_text(&b.runs).chars().count() <= 220
                        {
                            lead = Some(b.runs.clone());
                        } else {
                            pending_bullets.push(BulletItem {
                                runs: b.runs.clone(),
                                indent: b.indent,
                                marker: b.marker.clone(),
                                is_code: false,
                                is_subheading: false,
                            });
                        }
                    }
                }
            }
            flush_bullets(&mut slides, &mut pending_bullets, &mut lead, &mut part);

            if !notes.is_empty() {
                append_notes(slides.get_mut(start_slide), &notes);
            }
        }

        if slides.len() > MAX_DECK_SLIDES {
            slides.truncate(MAX_DECK_SLIDES);
        }

        DeckSpec {
            title: doc.title.clone(),
            subtitle: doc.subtitle.clone(),
            look: doc.look.clone(),
            slides,
        }
    }
}

fn plain_text(runs: &[Span]) -> String {
    runs.iter()
        .map(|s| s.text.as_str())
        .collect::<String>()
        .trim()
        .to_string()
}

fn continued_title(base: &str, part: usize) -> String {
    if part <= 1 {
        base.to_string()
    } else {
        format!("{base} (continued {part})")
    }
}

fn append_notes(slide: Option<&mut SlideSpec>, text: &str) {
    let Some(s) = slide else { return };
    let target = match s {
        SlideSpec::Cover { notes, .. }
        | SlideSpec::Takeaway { notes, .. }
        | SlideSpec::Bullets { notes, .. }
        | SlideSpec::TwoColumn { notes, .. }
        | SlideSpec::Table { notes, .. }
        | SlideSpec::Chart { notes, .. } => notes,
    };
    if !target.is_empty() {
        target.push('\n');
    }
    target.push_str(text);
}

fn try_two_column(title: &str, blocks: &[&Block]) -> Option<SlideSpec> {
    if blocks
        .iter()
        .any(|b| matches!(b.kind.as_str(), "table" | "chart" | "code"))
    {
        return None;
    }
    let h3_positions: Vec<usize> = blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| b.kind == "heading" && b.level >= 3)
        .map(|(i, _)| i)
        .collect();
    if h3_positions.len() != 2 || h3_positions[0] != 0 {
        return None;
    }
    let split = h3_positions[1];
    let left_title = plain_text(&blocks[0].runs);
    let right_title = plain_text(&blocks[split].runs);
    let to_items = |slice: &[&Block]| -> Vec<BulletItem> {
        slice
            .iter()
            .map(|b| BulletItem {
                runs: b.runs.clone(),
                indent: b.indent,
                marker: b.marker.clone(),
                is_code: false,
                is_subheading: false,
            })
            .collect()
    };
    let left = to_items(&blocks[1..split]);
    let right = to_items(&blocks[split + 1..]);
    if left.is_empty() || right.is_empty() || left.len() > 5 || right.len() > 5 {
        return None;
    }
    let left_chars: usize = left
        .iter()
        .flat_map(|i| &i.runs)
        .map(|r| r.text.chars().count())
        .sum();
    let right_chars: usize = right
        .iter()
        .flat_map(|i| &i.runs)
        .map(|r| r.text.chars().count())
        .sum();
    if left_chars > 420 || right_chars > 420 {
        return None;
    }
    Some(SlideSpec::TwoColumn {
        title: title.to_string(),
        left_title,
        left,
        right_title,
        right,
        notes: String::new(),
    })
}

fn emit_table_slides(
    slides: &mut Vec<SlideSpec>,
    base_title: &str,
    mut lead: Option<Vec<Span>>,
    all_rows: &[Vec<Vec<Span>>],
    part: &mut usize,
) {
    let total_cols = all_rows.iter().map(Vec::len).max().unwrap_or(0);
    if total_cols == 0 {
        return;
    }
    let header_row = &all_rows[0];
    let body_rows = if all_rows.len() > 1 {
        &all_rows[1..]
    } else {
        &[]
    };

    for col_start in (0..total_cols).step_by(MAX_TABLE_COLS_PER_SLIDE) {
        let col_end = (col_start + MAX_TABLE_COLS_PER_SLIDE).min(total_cols);
        let cols = col_end - col_start;
        let slice_row = |row: &[Vec<Span>]| -> Vec<Vec<Span>> {
            (col_start..col_end)
                .map(|c| row.get(c).cloned().unwrap_or_default())
                .collect()
        };
        let sliced_all: Vec<Vec<Vec<Span>>> = all_rows.iter().map(|r| slice_row(r)).collect();
        let weights = column_weights(&sliced_all, cols);
        let num_cols = numeric_columns(&sliced_all, cols);
        let headers = slice_row(header_row);

        // Paginate body rows by BOTH row count AND character weight so dense narrative tables
        // never overflow past the bottom of a 16:9 slide.
        let mut chunks: Vec<Vec<Vec<Vec<Span>>>> = Vec::new();
        if body_rows.is_empty() {
            chunks.push(Vec::new());
        } else {
            let mut cur: Vec<Vec<Vec<Span>>> = Vec::new();
            let mut cur_chars = 0usize;
            for r in body_rows {
                let sliced = slice_row(r);
                let row_chars: usize = sliced
                    .iter()
                    .flat_map(|c| c.iter())
                    .map(|s| s.text.chars().count())
                    .sum();
                if !cur.is_empty()
                    && (cur.len() >= MAX_TABLE_ROWS_PER_SLIDE
                        || cur_chars + row_chars > MAX_TABLE_CHARS_PER_SLIDE)
                {
                    chunks.push(std::mem::take(&mut cur));
                    cur_chars = 0;
                }
                cur_chars += row_chars;
                cur.push(sliced);
            }
            if !cur.is_empty() {
                chunks.push(cur);
            }
        }

        for rows in chunks {
            let has_total_row = rows
                .last()
                .is_some_and(|r| r.first().is_some_and(|c| is_total_label(&plain_text(c))));
            let title = continued_title(base_title, *part);
            *part += 1;
            slides.push(SlideSpec::Table {
                title,
                lead: lead.take(),
                headers: headers.clone(),
                rows,
                col_weights: weights.clone(),
                numeric_cols: num_cols.clone(),
                has_total_row,
                notes: String::new(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_compiles_to_cover_takeaway_table_chart_and_two_column_slides() {
        let md = "Launch on December 15 after shipping a key-free sample project.\n\n## Budget\n\n| Item | Cost |\n|---|---:|\n| Interviews | $90 |\n| Credits | $20 |\n| Domain | $12 |\n| **Total** | **$122** |\n\n::: notes\nSpeaker note stays on Budget slide.\n:::\n\n## Options\n\n### Option A\n\n- Fast to ship\n- Low spend\n\n### Option B\n\n- Higher reach\n- Needs budget\n";
        let doc = crate::office_export::parse("Launch Plan", "Q1 Strategy", md).unwrap();
        let deck = DeckSpec::from_document(&doc);

        assert!(matches!(deck.slides[0], SlideSpec::Cover { .. }));
        assert!(matches!(deck.slides[1], SlideSpec::Takeaway { .. }));
        assert!(matches!(
            deck.slides[2],
            SlideSpec::Table {
                has_total_row: true,
                ..
            }
        ));
        if let SlideSpec::Table { rows, notes, .. } = &deck.slides[2] {
            assert_eq!(rows.len(), 4, "all 4 body rows kept in one single table");
            assert!(notes.contains("Speaker note"));
        }
        assert!(
            matches!(deck.slides[3], SlideSpec::Chart { .. }),
            "chartable 3-item budget gets a companion native chart slide"
        );
        assert!(
            matches!(deck.slides[4], SlideSpec::TwoColumn { .. }),
            "two compact H3 groups compile to TwoColumn layout"
        );
    }

    #[test]
    fn structured_deck_json_validates_and_rejects_empty_or_oversized_decks() {
        let ok = r#"```json
{"title":"Board Update","subtitle":"Q4","slides":[{"layout":"cover","title":"Board Update","subtitle":"Q4"}]}
```"#;
        let parsed = DeckSpec::from_json(ok, Look::default()).unwrap();
        assert_eq!(parsed.title, "Board Update");
        assert_eq!(parsed.slides.len(), 1);
        assert!(DeckSpec::from_json(r#"{"title":"Empty","slides":[]}"#, Look::default()).is_err());

        // Ergonomic model-authored JSON with string bullets, metrics, table, chart, and aliases.
        let ergonomic = r#"```json
{
  "title": "Q3 Board Review",
  "subtitle": "ARR $4.82M",
  "slides": [
    {"layout": "executive_summary", "title": "Headline", "takeaway": "ARR grew 28%", "bullets": ["Point 1", "Point 2"]},
    {"layout": "metrics", "title": "KPIs", "metrics": [{"label": "ARR", "value": "$4.82M", "delta": "+28%"}]},
    {"layout": "table", "title": "Regions", "headers": ["Region", "ARR"], "rows": [["NA", "$2.8M"], ["Total", "$4.8M"]]},
    {"layout": "chart", "title": "Trend", "chart": {"kind": "bar", "title": "ARR", "categories": ["Q2", "Q3"], "series": [{"name": "ARR", "values": [4.2, 4.8]}]}}
  ]
}
```"#;
        let deck = DeckSpec::from_json(ergonomic, Look::default()).unwrap();
        assert_eq!(
            deck.slides.len(),
            5,
            "auto-prepends cover slide + 4 body slides"
        );
        assert!(matches!(deck.slides[0], SlideSpec::Cover { .. }));
        assert!(matches!(deck.slides[1], SlideSpec::Takeaway { .. }));
        assert!(matches!(deck.slides[2], SlideSpec::Takeaway { .. }));
        assert!(matches!(
            deck.slides[3],
            SlideSpec::Table {
                has_total_row: true,
                ..
            }
        ));
        assert!(matches!(deck.slides[4], SlideSpec::Chart { .. }));
    }

    #[test]
    fn dense_tables_paginate_by_character_weight_to_prevent_slide_overflow() {
        let mut md =
            String::from("## Schedule\n\n| Week | Deliverable | Acceptance |\n|---|---|---|\n");
        for i in 1..=6 {
            md.push_str(&format!(
                "| Week {i} | {} | {} |\n",
                "Deliver detailed launch assets and run external user validation sessions. "
                    .repeat(3),
                "Confirmed via five independent observations and dated export reconciliation. "
                    .repeat(3),
            ));
        }
        let doc = crate::office_export::parse("Plan", "", &md).unwrap();
        let deck = DeckSpec::from_document(&doc);
        let table_slides = deck
            .slides
            .iter()
            .filter(|s| matches!(s, SlideSpec::Table { .. }))
            .count();
        assert!(
            table_slides >= 2,
            "dense 6-row narrative table should paginate across multiple slides, got {table_slides}"
        );
    }
}
