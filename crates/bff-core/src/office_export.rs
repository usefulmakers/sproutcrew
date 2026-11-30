//! Local Office generation. Model content is parsed as data, never evaluated as JavaScript/HTML.
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const MAX_INPUT_BYTES: usize = 1_000_000;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Span {
    pub text: String,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub code: bool,
    #[serde(default)]
    pub strike: bool,
    #[serde(default)]
    pub link: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Block {
    pub kind: String,
    pub level: usize,
    pub indent: usize,
    pub marker: String,
    pub runs: Vec<Span>,
    pub rows: Vec<Vec<Vec<Span>>>,
}

#[derive(Debug, Serialize)]
pub struct Document {
    pub title: String,
    pub subtitle: String,
    pub blocks: Vec<Block>,
    pub warnings: Vec<String>,
    /// The font and colour the files use. The default is SproutCrew's own.
    pub look: Look,
}

/// The look of the client files. `font` is for text and, unless `heading_font` is set, headings; `accent`, six
/// hex digits, is for headings, links and rules. The other fields are `None` for SproutCrew's own choice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub font: String,
    pub accent: String,
    #[serde(default)]
    pub heading_font: Option<String>,
    /// Body text size in points.
    #[serde(default)]
    pub body_pt: Option<f32>,
    /// Page margins in millimetres: top, right, bottom, left.
    #[serde(default)]
    pub margins_mm: Option<[u32; 4]>,
    /// Page width and height in millimetres.
    #[serde(default)]
    pub page_mm: Option<[u32; 2]>,
    /// A PNG logo, as base64, with its pixel width and height. Filled in only while files are being made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo_px: Option<[u32; 2]>,
}

impl Default for Look {
    fn default() -> Look {
        Look {
            font: FONT.into(),
            accent: BLUE.into(),
            heading_font: None,
            body_pt: None,
            margins_mm: None,
            page_mm: None,
            logo: None,
            logo_px: None,
        }
    }
}

impl Look {
    fn heading(&self) -> &str {
        self.heading_font.as_deref().unwrap_or(&self.font)
    }
    fn half_points(&self) -> usize {
        self.body_pt.map_or(22, |p| (p * 2.0).round() as usize)
    }
    fn logo_png(&self) -> Option<(Vec<u8>, [u32; 2])> {
        use base64::Engine;
        let b = base64::engine::general_purpose::STANDARD
            .decode(self.logo.as_deref()?)
            .ok()?;
        Some((b, self.logo_px?))
    }
}

/// Millimetres in twentieths of a point, the unit Word's page settings use.
fn twips(mm: u32) -> u32 {
    (mm as f64 * 56.692).round() as u32
}

/// XML 1.0 cannot carry control characters even when escaped.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| {
            if matches!(c, '\t' | '\n' | '\r') || (c >= ' ' && c != '\u{fffe}' && c != '\u{ffff}') {
                c
            } else {
                '\u{fffd}'
            }
        })
        .collect()
}

fn safe_link(url: &str) -> bool {
    !url.chars().any(char::is_control)
        && (url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:"))
}

fn push_text(block: &mut Block, style: &Span, text: &str) {
    let span = Span {
        text: clean(text),
        ..style.clone()
    };
    if let Some(last) = block.runs.last_mut() {
        if (Span {
            text: String::new(),
            ..last.clone()
        }) == (Span {
            text: String::new(),
            ..span.clone()
        }) {
            last.text.push_str(&span.text);
            return;
        }
    }
    block.runs.push(span);
}

/// Mask explicit speaker-note containers while preserving byte offsets for Markdown parsing.
/// An unclosed container remains visible text, so malformed input cannot silently swallow content.
fn speaker_notes(markdown: &str) -> (String, Vec<(usize, String)>) {
    let lines: Vec<_> = markdown.split_inclusive('\n').collect();
    let mut bytes = markdown.as_bytes().to_vec();
    let mut notes = Vec::new();
    let (mut offset, mut index, mut fence) = (0, 0, None::<char>);
    while index < lines.len() {
        let line = lines[index].trim();
        let opens = ['`', '~']
            .into_iter()
            .find(|c| line.starts_with(&c.to_string().repeat(3)));
        if let Some(c) = opens {
            if fence == Some(c) {
                fence = None;
            } else if fence.is_none() {
                fence = Some(c);
            }
        }
        if fence.is_none() && line == "::: notes" {
            if let Some(end) = (index + 1..lines.len()).find(|&i| lines[i].trim() == ":::") {
                let content = lines[index + 1..end].concat();
                let size: usize = lines[index..=end].iter().map(|l| l.len()).sum();
                notes.push((offset, clean(content.trim())));
                for b in &mut bytes[offset..offset + size] {
                    if *b != b'\n' && *b != b'\r' {
                        *b = b' ';
                    }
                }
                offset += size;
                index = end + 1;
                continue;
            }
        }
        offset += lines[index].len();
        index += 1;
    }
    (
        String::from_utf8(bytes).expect("masked ASCII keeps valid UTF-8"),
        notes,
    )
}

pub fn parse(title: &str, subtitle: &str, markdown: &str) -> Result<Document, String> {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
    if title.len() + subtitle.len() + markdown.len() > MAX_INPUT_BYTES {
        return Err("Office export exceeds the 1 MB text limit; split the document first".into());
    }
    let mut document = Document {
        title: clean(title),
        subtitle: clean(subtitle),
        blocks: Vec::new(),
        warnings: Vec::new(),
        look: Look::default(),
    };
    let mut block = Block::default();
    let mut style = Span::default();
    let mut styles = Vec::new();
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut marker = String::new();
    let mut quote = 0usize;
    let mut table: Option<Block> = None;
    let mut row = Vec::new();
    let mut image_depth = 0usize;
    let (markdown, note_blocks) = speaker_notes(markdown);
    let mut note_blocks = note_blocks.into_iter().peekable();
    let flush = |block: &mut Block, document: &mut Document| {
        if !block.runs.is_empty() {
            document.blocks.push(std::mem::take(block));
        }
    };
    for (event, range) in Parser::new_ext(
        &markdown,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    )
    .into_offset_iter()
    {
        while note_blocks.peek().is_some_and(|(at, _)| *at <= range.start) {
            flush(&mut block, &mut document);
            let (_, text) = note_blocks.next().expect("peeked note");
            document.blocks.push(Block {
                kind: "notes".into(),
                runs: vec![Span {
                    text,
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
        match event {
            Event::Start(Tag::Paragraph | Tag::HtmlBlock) => {
                flush(&mut block, &mut document);
                block.kind = if quote > 0 && lists.is_empty() {
                    "quote".into()
                } else {
                    "paragraph".into()
                };
                block.indent = lists.len() + quote;
                if block.marker.is_empty() {
                    block.marker = std::mem::take(&mut marker);
                }
            }
            Event::End(
                TagEnd::Paragraph | TagEnd::HtmlBlock | TagEnd::Heading(_) | TagEnd::CodeBlock,
            ) => flush(&mut block, &mut document),
            Event::Start(Tag::Heading { level, .. }) => {
                flush(&mut block, &mut document);
                block.kind = "heading".into();
                block.level = level as usize;
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                flush(&mut block, &mut document);
                block.kind = match kind {
                    pulldown_cmark::CodeBlockKind::Fenced(lang)
                        if lang.trim().eq_ignore_ascii_case("chart") =>
                    {
                        "chart".into()
                    }
                    _ => "code".into(),
                };
            }
            Event::Start(Tag::BlockQuote(_)) => {
                flush(&mut block, &mut document);
                quote += 1;
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                flush(&mut block, &mut document);
                quote = quote.saturating_sub(1);
            }
            Event::Start(Tag::List(start)) => lists.push(start),
            Event::End(TagEnd::List(_)) => {
                flush(&mut block, &mut document);
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                flush(&mut block, &mut document);
                marker = match lists.last_mut() {
                    Some(Some(n)) => {
                        let text = format!("{n}.");
                        *n += 1;
                        text
                    }
                    _ => "•".into(),
                };
                block.kind = "paragraph".into();
                block.indent = lists.len() + quote;
                block.marker = std::mem::take(&mut marker);
            }
            Event::End(TagEnd::Item) => flush(&mut block, &mut document),
            Event::Start(Tag::Strong | Tag::Emphasis | Tag::Strikethrough | Tag::Link { .. }) => {
                styles.push(style.clone());
                match event {
                    Event::Start(Tag::Strong) => style.bold = true,
                    Event::Start(Tag::Emphasis) => style.italic = true,
                    Event::Start(Tag::Strikethrough) => style.strike = true,
                    Event::Start(Tag::Link { dest_url, .. }) => {
                        if safe_link(&dest_url) {
                            style.link = Some(dest_url.to_string());
                        } else {
                            document
                                .warnings
                                .push("An unsafe or relative link was left as plain text".into());
                        }
                    }
                    _ => {}
                }
            }
            Event::End(
                TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link,
            ) => style = styles.pop().unwrap_or_default(),
            Event::Start(Tag::Image { dest_url, .. }) => {
                image_depth += 1;
                push_text(&mut block, &style, &format!("[Image: {dest_url} — "));
                document.warnings.push("Images remain text references; Office export does not read files or fetch media".into());
            }
            Event::End(TagEnd::Image) => {
                image_depth = image_depth.saturating_sub(1);
                push_text(&mut block, &style, "]");
            }
            Event::Start(Tag::Table(_)) => {
                flush(&mut block, &mut document);
                table = Some(Block {
                    kind: "table".into(),
                    ..Default::default()
                });
            }
            Event::Start(Tag::TableHead | Tag::TableRow) => row.clear(),
            Event::Start(Tag::TableCell) => block = Block::default(),
            Event::End(TagEnd::TableCell) => {
                row.push(std::mem::take(&mut block.runs));
            }
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                if row.len() > 32 {
                    return Err("Office tables support at most 32 columns".into());
                }
                if let Some(t) = table.as_mut() {
                    t.rows.push(std::mem::take(&mut row));
                    if t.rows.len() > 2000 {
                        return Err("Office table has too many rows".into());
                    }
                }
            }
            Event::End(TagEnd::Table) => {
                if let Some(t) = table.take() {
                    document.blocks.push(t);
                }
                block = Block::default();
            }
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                if block.kind.is_empty() {
                    block.kind = "paragraph".into();
                }
                let mut s = style.clone();
                s.code |= block.kind == "code";
                push_text(&mut block, &s, &text);
            }
            Event::Code(text) => {
                let s = Span {
                    code: true,
                    ..style.clone()
                };
                push_text(&mut block, &s, &text);
            }
            Event::SoftBreak => push_text(&mut block, &style, " "),
            Event::HardBreak => push_text(&mut block, &style, "\n"),
            Event::TaskListMarker(done) => {
                push_text(&mut block, &style, if done { "[x] " } else { "[ ] " })
            }
            Event::Rule => {
                flush(&mut block, &mut document);
                document.blocks.push(Block {
                    kind: "rule".into(),
                    ..Default::default()
                });
            }
            _ => {}
        }
        if document.blocks.len() > 2000 || lists.len() + quote > 16 {
            return Err("Office document is too complex; split it into smaller documents".into());
        }
    }
    flush(&mut block, &mut document);
    for (_, text) in note_blocks {
        document.blocks.push(Block {
            kind: "notes".into(),
            runs: vec![Span {
                text,
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    if document.blocks.len() > 2000 {
        return Err("Office document has too many blocks".into());
    }
    document.warnings.sort();
    document.warnings.dedup();
    Ok(document)
}

const FONT: &str = "Helvetica Neue";
const BLUE: &str = "1B4DFF";

fn cell_plain(runs: &[Span]) -> String {
    runs.iter()
        .map(|s| s.text.as_str())
        .collect::<String>()
        .trim()
        .to_string()
}

/// Proportional column weights based on observed header, longest unbroken token, and cell lengths,
/// bounded so narrow numeric columns never break mid-number and wide narrative columns get breathing room.
pub(crate) fn column_weights(rows: &[Vec<Vec<Span>>], columns: usize) -> Vec<usize> {
    let num_cols = numeric_columns(rows, columns);
    let mut weights = vec![8usize; columns];
    for (col, weight) in weights.iter_mut().enumerate() {
        let mut lens: Vec<usize> = Vec::with_capacity(rows.len());
        let mut longest_word = 0usize;
        let mut max_len = 0usize;
        for r in rows {
            let text = r.get(col).map(|c| cell_plain(c)).unwrap_or_default();
            let char_len = text.chars().count();
            max_len = max_len.max(char_len);
            for word in text.split_whitespace() {
                longest_word = longest_word.max(word.chars().count());
            }
            lens.push(char_len);
        }
        lens.sort_unstable();
        let p85 = lens
            .get((lens.len().saturating_sub(1) * 85) / 100)
            .copied()
            .unwrap_or(8);
        let head = rows
            .first()
            .and_then(|r| r.get(col))
            .map(|c| cell_plain(c).chars().count())
            .unwrap_or(8);
        let min_token = (longest_word + 2).min(20);
        let base = if num_cols.get(col).copied().unwrap_or(false) {
            // Numeric columns need room for their widest value (e.g. "-$145,500") without wrapping.
            max_len.saturating_add(2).max(head).max(min_token)
        } else {
            head.max(p85).max(min_token)
        };
        *weight = base.clamp(8, 44);
    }
    weights
}

/// Identifies columns whose body cells are predominantly numeric (for right alignment in Word and PDF).
pub(crate) fn numeric_columns(rows: &[Vec<Vec<Span>>], columns: usize) -> Vec<bool> {
    let body = if rows.len() > 1 { &rows[1..] } else { &[] };
    (0..columns)
        .map(|col| {
            if body.is_empty() {
                return false;
            }
            let mut non_empty = 0usize;
            let mut numeric = 0usize;
            for r in body {
                let text = r.get(col).map(|c| cell_plain(c)).unwrap_or_default();
                if !text.is_empty() {
                    non_empty += 1;
                    if crate::charts::parse_numeric_cell(&text).is_some() {
                        numeric += 1;
                    }
                }
            }
            non_empty > 0 && numeric * 4 >= non_empty * 3
        })
        .collect()
}

/// Only fixed template expressions carry Typst authority; every content string is quoted data.
pub fn typst_body(document: &Document) -> String {
    typst_body_with_charts(document, &[])
}

/// Renders Typst body markup, optionally embedding pre-written SVG chart files keyed by block index.
pub fn typst_body_with_charts(document: &Document, chart_files: &[(usize, String)]) -> String {
    fn quoted(text: &str) -> String {
        serde_json::to_string(text).expect("text serialization")
    }
    fn inline(runs: &[Span]) -> String {
        runs.iter()
            .map(|span| {
                let mut text = if span.code {
                    format!("#raw({})", quoted(&span.text))
                } else {
                    format!("#text({})", quoted(&span.text))
                };
                if span.bold {
                    text = format!("#strong[{text}]");
                }
                if span.italic {
                    text = format!("#emph[{text}]");
                }
                if span.strike {
                    text = format!("#strike[{text}]");
                }
                if let Some(url) = &span.link {
                    text = format!("#link({})[{text}]", quoted(url));
                }
                text
            })
            .collect()
    }
    let accent = &document.look.accent;
    let mut source = String::new();
    for (idx, block) in document.blocks.iter().enumerate() {
        let text = inline(&block.runs);
        match block.kind.as_str() {
            "heading" => source.push_str(&format!(
                "#heading(level: {})[#text(fill: rgb(\"#{accent}\"))[{text}]]\n\n",
                block.level
            )),
            "code" => source.push_str(&format!(
                "#block(width: 100%, inset: 9pt, radius: 4pt, fill: rgb(\"#f8fafc\"), stroke: 0.5pt + rgb(\"#e2e8f0\"))[#raw({}, block: true)]\n\n",
                quoted(
                    &block
                        .runs
                        .iter()
                        .map(|r| r.text.as_str())
                        .collect::<String>()
                )
            )),
            "chart" => {
                // Rendered via SVG chart file below when valid; otherwise skip raw JSON noise.
            }
            "quote" => source.push_str(&format!(
                "#block(width: 100%, inset: (left: 12pt, right: 10pt, top: 8pt, bottom: 8pt), fill: rgb(\"#f8fafc\"), stroke: (left: 2.5pt + rgb(\"#{accent}\")))[{text}]\n\n"
            )),
            "rule" => source.push_str("#line(length: 100%, stroke: 0.6pt + rgb(\"#cbd5e1\"))\n\n"),
            "table" => {
                let columns = block.rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
                let weights = column_weights(&block.rows, columns);
                let num_cols = numeric_columns(&block.rows, columns);
                let col_spec: String = weights.iter().map(|w| format!("{w}fr,")).collect();
                let align_spec: String = num_cols
                    .iter()
                    .map(|&n| if n { "right," } else { "left," })
                    .collect();
                let (inset_x, inset_y) = if columns >= 6 { (5, 5) } else { (7, 6) };
                let table_prefix = if columns >= 6 {
                    source.push_str("#{\nset text(size: 8.5pt)\n");
                    "table"
                } else {
                    "#table"
                };
                source.push_str(&format!(
                    "{table_prefix}(columns: ({col_spec}), align: ({align_spec}), inset: (x: {inset_x}pt, y: {inset_y}pt), fill: (x, y) => if y == 0 {{ rgb(\"#f1f5f9\") }} else if calc.even(y) {{ rgb(\"#f8fafc\") }} else {{ white }}, stroke: (x, y) => (bottom: if y == 0 {{ 1pt + rgb(\"#94a3b8\") }} else {{ 0.5pt + rgb(\"#e2e8f0\") }}),\n"
                ));
                for (i, row) in block.rows.iter().enumerate() {
                    let is_total = i > 0
                        && row
                            .first()
                            .is_some_and(|c| crate::charts::is_total_label(&cell_plain(c)));
                    if i == 0 {
                        source.push_str("table.header(");
                    }
                    for col in 0..columns {
                        let raw_spans = row.get(col).map(Vec::as_slice).unwrap_or(&[]);
                        let cell = inline(raw_spans);
                        let is_num_body = i > 0
                            && num_cols.get(col).copied().unwrap_or(false)
                            && cell_plain(raw_spans).chars().count() <= 20;
                        let rendered = if i == 0 || is_total {
                            if is_num_body {
                                format!("[#box[#strong[{cell}]]],")
                            } else {
                                format!("[#strong[{cell}]],")
                            }
                        } else if is_num_body {
                            format!("[#box[{cell}]],")
                        } else {
                            format!("[{cell}],")
                        };
                        source.push_str(&rendered);
                    }
                    if i == 0 {
                        source.push_str("),");
                    }
                    source.push('\n');
                }
                source.push_str(")\n");
                if columns >= 6 {
                    source.push_str("}\n");
                }
                source.push('\n');
            }
            "notes" => source.push_str(&format!(
                "#block(inset: 8pt, radius: 4pt, fill: rgb(\"#f8fafc\"), stroke: 0.5pt + rgb(\"#e2e8f0\"))[#strong[Notes: ]{text}]\n\n"
            )),
            _ => {
                let marker = if block.marker.is_empty() {
                    String::new()
                } else {
                    format!("#text({})", quoted(&format!("{}  ", block.marker)))
                };
                source.push_str(&format!(
                    "#block(inset: (left: {}pt))[{marker}{text}]\n\n",
                    block.indent * 12
                ));
            }
        }
        if let Some((_, file)) = chart_files.iter().find(|(bi, _)| *bi == idx) {
            source.push_str(&format!(
                "#v(0.4em)\n#image({}, width: 100%)\n#v(0.6em)\n\n",
                quoted(file)
            ));
        }
    }
    source
}

fn paragraph(runs: &[Span], size: usize, look: &Look) -> docx_rs::Paragraph {
    use docx_rs::*;
    let mut paragraph = Paragraph::new().line_spacing(LineSpacing::new().line(290).after(120));
    for span in runs {
        let mut run = Run::new().size(size).fonts(
            RunFonts::new()
                .ascii(if span.code { "Menlo" } else { &look.font })
                .hi_ansi(if span.code { "Menlo" } else { &look.font }),
        );
        if span.bold {
            run = run.bold();
        }
        if span.italic {
            run = run.italic();
        }
        if span.strike {
            run = run.strike();
        }
        let lines: Vec<_> = span.text.split('\n').collect();
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                run = run.add_break(BreakType::TextWrapping);
            }
            run = run.add_text(*line);
        }
        paragraph = if let Some(url) = &span.link {
            paragraph.add_hyperlink(
                Hyperlink::new(url, HyperlinkType::External)
                    .add_run(run.color(&look.accent).underline("single")),
            )
        } else {
            paragraph.add_run(run)
        };
    }
    paragraph
}

fn literal(text: &str, size: usize, look: &Look) -> docx_rs::Paragraph {
    paragraph(
        &[Span {
            text: text.into(),
            ..Default::default()
        }],
        size,
        look,
    )
}

/// Render completely in memory, then create a new owner-only file; never replace an existing artifact.
fn save(bytes: &[u8], out: &Path) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("Office output exceeds 32 MB".into());
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(out)
        .map_err(|_| "Cannot create Office file; the destination may already exist".to_string())?;
    if file.write_all(bytes).and_then(|_| file.sync_all()).is_err() {
        let _ = std::fs::remove_file(out);
        return Err("Could not finish writing Office file".into());
    }
    Ok(())
}

pub fn word(document: &Document, out: &Path) -> Result<(), String> {
    use docx_rs::*;
    let look = &document.look;
    // Headings and the title in the heading font; everything else in the body font.
    let head = Look {
        font: look.heading().to_string(),
        ..look.clone()
    };

    let [pw, ph] = look
        .page_mm
        .map_or([11906, 16838], |[w, h]| [twips(w), twips(h)]);
    let [mt, mr, mb, ml] = look
        .margins_mm
        .map_or([1134; 4], |m| m.map(|x| twips(x) as i32).map(|x| x as u32))
        .map(|x| x as i32);
    let mut doc = Docx::new()
        .page_size(pw, ph)
        .page_margin(PageMargin::new().top(mt).bottom(mb).left(ml).right(mr))
        .default_fonts(RunFonts::new().ascii(&look.font).hi_ansi(&look.font))
        .default_size(look.half_points())
        .add_paragraph(literal(&document.title, 44, &head).style("Title"))
        .add_paragraph(
            literal(&document.subtitle, 24, look)
                .color("666666")
                .line_spacing(LineSpacing::new().after(240)),
        )
        .add_style(
            Style::new("Title", StyleType::Paragraph)
                .name("Title")
                .size(44)
                .bold()
                .color("14161C"),
        );
    if let Some((png, [px_w, px_h])) = look.logo_png() {
        // A logo about a centimetre high at the top of every page.
        let h_emu: u32 = 360_000;
        let w_emu = (h_emu as f64 * px_w as f64 / px_h.max(1) as f64).round() as u32;
        let pic = Pic::new_with_dimensions(png, px_w, px_h).size(w_emu, h_emu);
        doc = doc.header(
            Header::new().add_paragraph(
                Paragraph::new()
                    .align(AlignmentType::Right)
                    .add_run(Run::new().add_image(pic)),
            ),
        );
    }
    for level in 1..=6 {
        doc = doc.add_style(
            Style::new(format!("Heading{level}"), StyleType::Paragraph)
                .name(format!("heading {level}"))
                .fonts(
                    RunFonts::new()
                        .ascii(look.heading())
                        .hi_ansi(look.heading()),
                )
                .size(36usize.saturating_sub(level * 2))
                .color(&look.accent)
                .bold()
                .outline_lvl(level - 1),
        );
    }
    let doc_charts = crate::charts::charts_for_document(document);
    doc = doc.footer(
        Footer::new().add_paragraph(
            Paragraph::new()
                .align(AlignmentType::Right)
                .add_run(
                    Run::new()
                        .size(18)
                        .color("64748B")
                        .fonts(RunFonts::new().ascii(&look.font).hi_ansi(&look.font))
                        .add_text(&document.title),
                )
                .add_run(
                    Run::new()
                        .size(18)
                        .color("64748B")
                        .fonts(RunFonts::new().ascii(&look.font).hi_ansi(&look.font))
                        .add_text("  ·  Page "),
                )
                .add_run(
                    Run::new()
                        .size(18)
                        .color("64748B")
                        .fonts(RunFonts::new().ascii(&look.font).hi_ansi(&look.font))
                        .add_field_char(FieldCharType::Begin, false)
                        .add_instr_text(InstrText::PAGE(InstrPAGE {}))
                        .add_field_char(FieldCharType::Separate, false)
                        .add_field_char(FieldCharType::End, false),
                ),
        ),
    );
    for (idx, block) in document.blocks.iter().enumerate() {
        if block.kind == "table" {
            let columns = block
                .rows
                .iter()
                .map(|row| row.len())
                .max()
                .unwrap_or(1)
                .max(1);
            let weights = column_weights(&block.rows, columns);
            let total_w: usize = weights.iter().sum::<usize>().max(1);
            let col_widths: Vec<usize> = weights
                .iter()
                .map(|&w| ((w * 9500) / total_w).max(800))
                .collect();
            let num_cols = numeric_columns(&block.rows, columns);
            let rows = block
                .rows
                .iter()
                .enumerate()
                .map(|(i, cells)| {
                    let is_header = i == 0;
                    let is_total = !is_header
                        && cells
                            .first()
                            .is_some_and(|c| crate::charts::is_total_label(&cell_plain(c)));
                    let row_cells: Vec<TableCell> = (0..columns)
                        .map(|col| {
                            let mut runs = cells.get(col).cloned().unwrap_or_default();
                            if is_header || is_total {
                                for r in &mut runs {
                                    r.bold = true;
                                }
                            }
                            let mut p =
                                paragraph(&runs, look.half_points().saturating_sub(2), look)
                                    .indent(Some(80), None, Some(80), None)
                                    .line_spacing(LineSpacing::new().line(240).after(40));
                            if num_cols.get(col).copied().unwrap_or(false) {
                                p = p.align(AlignmentType::Right);
                            }
                            let mut cell = TableCell::new()
                                .width(col_widths[col], WidthType::Dxa)
                                .vertical_align(VAlignType::Center)
                                .add_paragraph(p);
                            if is_header {
                                cell = cell
                                    .shading(
                                        Shading::new()
                                            .shd_type(ShdType::Clear)
                                            .fill("F1F5F9")
                                            .color("auto"),
                                    )
                                    .set_borders(
                                        TableCellBorders::new()
                                            .set(
                                                TableCellBorder::new(TableCellBorderPosition::Top)
                                                    .border_type(BorderType::Single)
                                                    .size(6)
                                                    .color("CBD5E1"),
                                            )
                                            .set(
                                                TableCellBorder::new(
                                                    TableCellBorderPosition::Bottom,
                                                )
                                                .border_type(BorderType::Single)
                                                .size(10)
                                                .color("94A3B8"),
                                            )
                                            .set(
                                                TableCellBorder::new(TableCellBorderPosition::Left)
                                                    .border_type(BorderType::None),
                                            )
                                            .set(
                                                TableCellBorder::new(
                                                    TableCellBorderPosition::Right,
                                                )
                                                .border_type(BorderType::None),
                                            ),
                                    );
                            } else if is_total {
                                cell = cell
                                    .shading(
                                        Shading::new()
                                            .shd_type(ShdType::Clear)
                                            .fill("F1F5F9")
                                            .color("auto"),
                                    )
                                    .set_borders(
                                        TableCellBorders::new()
                                            .set(
                                                TableCellBorder::new(TableCellBorderPosition::Top)
                                                    .border_type(BorderType::Single)
                                                    .size(8)
                                                    .color("94A3B8"),
                                            )
                                            .set(
                                                TableCellBorder::new(
                                                    TableCellBorderPosition::Bottom,
                                                )
                                                .border_type(BorderType::Double)
                                                .size(6)
                                                .color("64748B"),
                                            )
                                            .set(
                                                TableCellBorder::new(TableCellBorderPosition::Left)
                                                    .border_type(BorderType::None),
                                            )
                                            .set(
                                                TableCellBorder::new(
                                                    TableCellBorderPosition::Right,
                                                )
                                                .border_type(BorderType::None),
                                            ),
                                    );
                            } else {
                                if i % 2 == 0 {
                                    cell = cell.shading(
                                        Shading::new()
                                            .shd_type(ShdType::Clear)
                                            .fill("F8FAFC")
                                            .color("auto"),
                                    );
                                }
                                cell = cell.set_borders(
                                    TableCellBorders::new()
                                        .set(
                                            TableCellBorder::new(TableCellBorderPosition::Bottom)
                                                .border_type(BorderType::Single)
                                                .size(4)
                                                .color("E2E8F0"),
                                        )
                                        .set(
                                            TableCellBorder::new(TableCellBorderPosition::Top)
                                                .border_type(BorderType::None),
                                        )
                                        .set(
                                            TableCellBorder::new(TableCellBorderPosition::Left)
                                                .border_type(BorderType::None),
                                        )
                                        .set(
                                            TableCellBorder::new(TableCellBorderPosition::Right)
                                                .border_type(BorderType::None),
                                        ),
                                );
                            }
                            cell
                        })
                        .collect();
                    TableRow::new(row_cells).cant_split()
                })
                .collect();
            let table_w: usize = col_widths.iter().sum();
            doc = doc.add_table(
                Table::new(rows)
                    .width(table_w, WidthType::Dxa)
                    .layout(TableLayoutType::Fixed)
                    .set_grid(col_widths)
                    .clear_all_border()
                    .margins(TableCellMargins::new().margin(100, 120, 100, 120)),
            );
            doc = doc.add_paragraph(Paragraph::new().line_spacing(LineSpacing::new().after(80)));
        } else if block.kind == "quote" {
            // Editorial callout box: soft fill with a crisp left accent bar.
            let cell = TableCell::new()
                .width(9500, WidthType::Dxa)
                .shading(
                    Shading::new()
                        .shd_type(ShdType::Clear)
                        .fill("F8FAFC")
                        .color("auto"),
                )
                .set_borders(
                    TableCellBorders::new()
                        .set(
                            TableCellBorder::new(TableCellBorderPosition::Left)
                                .border_type(BorderType::Single)
                                .size(20)
                                .color(&look.accent),
                        )
                        .set(
                            TableCellBorder::new(TableCellBorderPosition::Top)
                                .border_type(BorderType::None),
                        )
                        .set(
                            TableCellBorder::new(TableCellBorderPosition::Right)
                                .border_type(BorderType::None),
                        )
                        .set(
                            TableCellBorder::new(TableCellBorderPosition::Bottom)
                                .border_type(BorderType::None),
                        ),
                )
                .add_paragraph(
                    paragraph(&block.runs, look.half_points(), look)
                        .line_spacing(LineSpacing::new().line(280).after(40)),
                );
            doc = doc.add_table(
                Table::new(vec![TableRow::new(vec![cell])])
                    .width(9500, WidthType::Dxa)
                    .set_grid(vec![9500])
                    .clear_all_border()
                    .margins(TableCellMargins::new().margin(120, 180, 120, 200)),
            );
            doc = doc.add_paragraph(Paragraph::new().line_spacing(LineSpacing::new().after(80)));
        } else if block.kind == "rule" {
            // Thin bottom-bordered hairline divider rather than literal Unicode dashes.
            let rule_cell = TableCell::new()
                .width(9500, WidthType::Dxa)
                .set_borders(
                    TableCellBorders::new()
                        .set(
                            TableCellBorder::new(TableCellBorderPosition::Bottom)
                                .border_type(BorderType::Single)
                                .size(6)
                                .color("CBD5E1"),
                        )
                        .set(
                            TableCellBorder::new(TableCellBorderPosition::Top)
                                .border_type(BorderType::None),
                        )
                        .set(
                            TableCellBorder::new(TableCellBorderPosition::Left)
                                .border_type(BorderType::None),
                        )
                        .set(
                            TableCellBorder::new(TableCellBorderPosition::Right)
                                .border_type(BorderType::None),
                        ),
                )
                .add_paragraph(Paragraph::new().line_spacing(LineSpacing::new().after(40)));
            doc = doc.add_table(
                Table::new(vec![TableRow::new(vec![rule_cell])])
                    .width(9500, WidthType::Dxa)
                    .set_grid(vec![9500])
                    .clear_all_border()
                    .margins(TableCellMargins::new().margin(20, 0, 20, 0)),
            );
        } else if block.kind == "chart" {
            // Rendered as an embedded PNG chart below.
        } else {
            let mut p = paragraph(
                &block.runs,
                if block.kind == "code" {
                    18
                } else if block.kind == "heading" {
                    36usize.saturating_sub(block.level * 2)
                } else {
                    look.half_points()
                },
                if block.kind == "heading" { &head } else { look },
            );
            if !block.marker.is_empty() {
                let mut runs = vec![Span {
                    text: format!("{}  ", block.marker),
                    ..Default::default()
                }];
                runs.extend(block.runs.clone());
                p = paragraph(&runs, look.half_points(), look);
            }
            if block.indent > 0 {
                p = p.indent(Some((block.indent * 360) as i32), None, None, None);
            }
            if block.kind == "heading" {
                p = p
                    .style(&format!("Heading{}", block.level))
                    .keep_next(true)
                    .line_spacing(LineSpacing::new().before(240).after(120));
            }
            doc = doc.add_paragraph(p);
        }

        if let Some((_, spec)) = doc_charts.iter().find(|(bi, _)| *bi == idx) {
            if let Ok((png, [px_w, px_h])) = crate::charts::render_png(spec, &look.accent) {
                let w_emu: u32 = 5_760_000; // 6.3 inches
                let h_emu = (w_emu as f64 * px_h as f64 / px_w.max(1) as f64).round() as u32;
                let pic = Pic::new_with_dimensions(png, px_w, px_h).size(w_emu, h_emu);
                doc = doc.add_paragraph(
                    Paragraph::new()
                        .align(AlignmentType::Center)
                        .line_spacing(LineSpacing::new().before(80).after(160))
                        .add_run(Run::new().add_image(pic)),
                );
            }
        }
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    doc.pack(&mut bytes)
        .map_err(|_| "Word document generation failed".to_string())?;
    save(bytes.get_ref(), out)
}

const RUNTIME_SETUP: &str = "globalThis.window=globalThis; globalThis.console={log(){},warn(){},error(){}}; globalThis.setImmediate=(fn,...args)=>Promise.resolve().then(()=>fn(...args)); globalThis.setTimeout=(fn,delay,...args)=>setImmediate(fn,...args); globalThis.clearTimeout=()=>{};";

fn bounded_runtime(timeout: std::time::Duration) -> Result<rquickjs::Runtime, String> {
    let runtime = rquickjs::Runtime::new().map_err(|_| "Cannot start PowerPoint renderer")?;
    runtime.set_memory_limit(128 * 1024 * 1024);
    runtime.set_max_stack_size(2 * 1024 * 1024);
    let deadline = std::time::Instant::now() + timeout;
    runtime.set_interrupt_handler(Some(Box::new(move || std::time::Instant::now() > deadline)));
    Ok(runtime)
}

pub fn deck(document: &Document, out: &Path) -> Result<(), String> {
    let spec = crate::deck::DeckSpec::from_document(document);
    deck_from_spec(&spec, out)
}

pub fn deck_from_spec(spec: &crate::deck::DeckSpec, out: &Path) -> Result<(), String> {
    use base64::Engine;
    use rquickjs::Context;
    let runtime = bounded_runtime(std::time::Duration::from_secs(30))?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let context = Context::full(&runtime).map_err(|_| "Cannot create PowerPoint context")?;
    let data = serde_json::to_string(spec).map_err(|_| "Cannot prepare PowerPoint content")?;
    let result: Result<String, String> = context.with(|ctx| {
        let fail = |_| "PowerPoint rendering failed or exceeded its resource limit".to_string();
        ctx.eval::<(), _>(RUNTIME_SETUP).map_err(fail)?;
        ctx.eval::<(), _>(include_str!("../export-js/vendor/pptxgen.bundle.js")).map_err(fail)?;
        ctx.eval::<(), _>(include_str!("../export-js/render.js")).map_err(fail)?;
        // Set a data property, never interpolate model text into executable source.
        ctx.globals().set("inputJson", data).map_err(fail)?;
        ctx.eval::<(), _>("renderDeck(JSON.parse(inputJson)).then(x=>globalThis.outputBase64=x,e=>{globalThis.renderErr=String(e);globalThis.renderFailed=true;});").map_err(fail)?;
        for _ in 0..200_000 {
            if std::time::Instant::now() > deadline { return Err("PowerPoint rendering exceeded 30 seconds".into()); }
            if ctx.globals().get::<_, Option<bool>>("renderFailed").map_err(fail)?.unwrap_or(false) {
                let why = ctx.globals().get::<_, Option<String>>("renderErr").ok().flatten().unwrap_or_default();
                return Err(if why.is_empty() { "PowerPoint layout or generation failed".into() } else { format!("PowerPoint layout failed: {why}") });
            }
            if let Some(value) = ctx.globals().get::<_, Option<String>>("outputBase64").map_err(fail)? { return Ok(value); }
            if !ctx.execute_pending_job() { break; }
        }
        Err("PowerPoint renderer did not finish".into())
    });
    let encoded = result?;
    if encoded.len() > 44 * 1024 * 1024 {
        return Err("PowerPoint output exceeds its limit".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| "Invalid PowerPoint output")?;
    if !bytes.starts_with(b"PK") {
        return Err("PowerPoint output is not an Office archive".into());
    }
    save(&bytes, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("sprout-office-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn embedded_runtime_has_no_host_io_and_enforces_memory_and_cpu_limits() {
        let runtime = bounded_runtime(std::time::Duration::from_millis(100)).unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        context.with(|ctx| {
            assert!(ctx.eval::<bool, _>("typeof process === 'undefined' && typeof require === 'undefined' && typeof fetch === 'undefined' && typeof XMLHttpRequest === 'undefined'").unwrap());
            assert!(ctx.eval::<(), _>("new Uint8Array(256 * 1024 * 1024)").is_err());
            let _ = ctx.catch();
            assert!(ctx.eval::<(), _>("while (true) {}").is_err());
            let _ = ctx.catch();
        });
    }

    #[test]
    fn document_pdf_uses_structured_tables_and_literal_text_without_typst_authority() {
        let d = parse("T", "", "| Metric | Value |\n|---|---|\n| Revenue | 42 |\n\n3. Third item\n\n[Source](https://example.com)\n\n#read(\"/etc/passwd\")\n").unwrap();
        let source = typst_body(&d);
        assert!(source.contains("#table(") && source.contains("3.  ") && source.contains("#link("));
        assert!(source.contains("#text(\"#read(\\\"/etc/passwd\\\")\")"));
        if let Some((tool, _)) = crate::typst::detect_in(&crate::typst::candidate_paths("")) {
            let p = dir("pdf-structured");
            crate::typst::render(&tool, &source, &p.join("work"), &p.join("document.pdf")).unwrap();
            let pdf = lopdf::Document::load(p.join("document.pdf")).unwrap();
            let text = pdf
                .extract_text(&pdf.get_pages().keys().copied().collect::<Vec<_>>())
                .unwrap();
            assert!(
                text.contains("Revenue") && text.contains("Third item") && text.contains("#read")
            );
            assert!(!text.contains("|---") && !text.contains("root:x:"));
        }
    }

    #[test]
    fn markdown_preserves_structure_formatting_unicode_and_safe_links() {
        let d = parse("Research — 日本語", "Board brief", "## Findings\n\nA **bold** and *italic* [source](https://example.com).\n\n1. First\n2. Second\n   - Nested\n\n| Metric | Value |\n|---|---|\n| Δ | 42 |\n\n```rust\nlet x = 1;\n```\n").unwrap();
        assert!(d.blocks.iter().any(|b| b.kind == "heading" && b.level == 2));
        assert!(d
            .blocks
            .iter()
            .any(|b| b.kind == "table" && b.rows.len() == 2));
        assert!(d.blocks.iter().any(|b| b.marker == "2."));
        assert!(d.blocks.iter().any(|b| b.indent == 2));
        let runs: Vec<_> = d.blocks.iter().flat_map(|b| &b.runs).collect();
        assert!(runs.iter().any(|r| r.bold && r.text == "bold"));
        assert!(runs.iter().any(|r| r.italic && r.text == "italic"));
        assert!(runs
            .iter()
            .any(|r| r.link.as_deref() == Some("https://example.com")));
        assert!(runs.iter().any(|r| r.code && r.text.contains("let x")));
        let wrapped = parse("T", "", "A wrapped\nparagraph.  \nA deliberate break.\n").unwrap();
        assert_eq!(
            wrapped.blocks[0].runs[0].text,
            "A wrapped paragraph.\nA deliberate break."
        );
    }

    #[test]
    fn hostile_markup_is_data_and_external_media_is_not_loaded() {
        let d = parse("Title", "", "<script>globalThis.result='owned'</script>\n\n[bad](javascript:alert%281%29) ![host file](file:///etc/passwd)\n\n```js\nrequire('fs').readFileSync('/etc/passwd')\n```\n").unwrap();
        assert!(d
            .blocks
            .iter()
            .flat_map(|b| &b.runs)
            .all(|r| r.link.is_none()));
        assert!(!d.warnings.is_empty());
        let p = dir("hostile");
        word(&d, &p.join("document.docx")).unwrap();
        deck(&d, &p.join("deck.pptx")).unwrap();
        for (kind, file) in [("docx", "document.docx"), ("pptx", "deck.pptx")] {
            let parsed = crate::office::read(kind, &std::fs::read(p.join(file)).unwrap()).unwrap();
            let text = parsed.pages.join("\n");
            assert!(text.contains("globalThis.result") && text.contains("readFileSync"));
            assert!(!text.contains("root:x:"));
        }
    }

    #[test]
    fn actual_office_files_roundtrip_without_pandoc_and_never_overwrite() {
        let d = parse("Research — 日本語", "Prepared for the board", "## Findings\n\n- **Revenue** grew 12%.\n- Check [the source](https://example.com).\n\n| Region | Value |\n|---|---|\n| West | 42 |\n\n## Decision\n\nApprove the pilot.\n").unwrap();
        let p = dir("roundtrip");
        for (kind, file) in [("docx", "document.docx"), ("pptx", "deck.pptx")] {
            let out = p.join(file);
            if kind == "docx" {
                word(&d, &out).unwrap();
            } else {
                deck(&d, &out).unwrap();
            }
            let bytes = std::fs::read(&out).unwrap();
            let parsed = crate::office::read(kind, &bytes).unwrap();
            let text = parsed.pages.join("\n");
            assert!(
                text.contains("日本語")
                    && text.contains("Revenue")
                    && text.contains("42")
                    && text.contains("Approve"),
                "{text}"
            );
            if kind == "docx" {
                assert!(word(&d, &out).is_err());
            } else {
                assert!(deck(&d, &out).is_err());
            }
            assert_eq!(std::fs::read(&out).unwrap(), bytes);
        }
    }

    #[test]
    fn input_limits_fail_before_output_and_long_decks_continue_without_dropping_text() {
        assert!(parse("T", "", &"x".repeat(MAX_INPUT_BYTES + 1)).is_err());
        let body = (0..100)
            .map(|i| format!("- Item {i}: {}\n", "evidence ".repeat(20)))
            .collect::<String>();
        let d = parse("Long", "", &format!("## Evidence\n\n{body}")).unwrap();
        let p = dir("long");
        deck(&d, &p.join("long.pptx")).unwrap();
        let slides =
            crate::office::read("pptx", &std::fs::read(p.join("long.pptx")).unwrap()).unwrap();
        assert!(slides.pages.len() > 3);
        let text = slides.pages.join("\n");
        for i in 0..100 {
            assert!(text.contains(&format!("Item {i}:")), "missing item {i}");
        }
    }

    #[test]
    fn speaker_notes_stay_out_of_visible_slides_and_tables_remain_editable_tables() {
        let d = parse("T", "", "## Evidence\n\n| Metric | Value |\n|---|---|\n| Revenue | 42 |\n\n::: notes\nPrivate speaker cue.\n:::\n\n## Next\n\nPublic text.\n").unwrap();
        assert!(d.blocks.iter().any(|b| b.kind == "notes"));
        let p = dir("notes");
        deck(&d, &p.join("deck.pptx")).unwrap();
        let bytes = std::fs::read(p.join("deck.pptx")).unwrap();
        let extracted = crate::office::read("pptx", &bytes).unwrap();
        assert!(!extracted.pages.join("\n").contains("Private speaker cue"));
        let xml = std::process::Command::new("/usr/bin/unzip")
            .args(["-p"])
            .arg(p.join("deck.pptx"))
            .arg("ppt/slides/slide2.xml")
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&xml.stdout).contains("<a:tbl>"));
        assert!(String::from_utf8_lossy(&xml.stdout).contains("firstRow=\"1\""));
        assert!(String::from_utf8_lossy(&xml.stdout).contains("type=\"title\""));
        let notes = std::process::Command::new("/usr/bin/unzip")
            .args(["-p"])
            .arg(p.join("deck.pptx"))
            .arg("ppt/notesSlides/notesSlide2.xml")
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&notes.stdout).contains("Private speaker cue"));
    }

    #[test]
    fn upgraded_exports_produce_styled_word_with_charts_and_multi_row_pptx_with_native_charts() {
        let md = "Launch on December 15 after shipping a key-free sample.\n\n> Focus week 1 on deliverable quality before cold outreach.\n\n## Budget\n\n| Line item and description | Cost |\n|---|---:|\n| User interview thank-you gift cards | $90 |\n| OpenRouter testing credits | $20 |\n| Domain registration | $12 |\n| **Total** | **$122** |\n";
        let d = parse("Launch Plan", "Q1 Execution", md).unwrap();
        let p = dir("upgraded");
        let docx_path = p.join("plan.docx");
        let pptx_path = p.join("plan.pptx");
        word(&d, &docx_path).unwrap();
        deck(&d, &pptx_path).unwrap();

        let unzip = |file: &Path, part: &str| {
            String::from_utf8_lossy(
                &std::process::Command::new("/usr/bin/unzip")
                    .args(["-p"])
                    .arg(file)
                    .arg(part)
                    .output()
                    .unwrap()
                    .stdout,
            )
            .into_owned()
        };
        let list_zip = |file: &Path| {
            String::from_utf8_lossy(
                &std::process::Command::new("/usr/bin/unzip")
                    .args(["-Z1"])
                    .arg(file)
                    .output()
                    .unwrap()
                    .stdout,
            )
            .into_owned()
        };

        // Word checks: header shading, proportional grid, footer, embedded chart PNG, no literal dashes.
        let word_xml = unzip(&docx_path, "word/document.xml");
        let word_files = list_zip(&docx_path);
        assert!(word_xml.contains("F1F5F9"), "header/total shading present");
        assert!(word_xml.contains("F8FAFC"), "callout/zebra shading present");
        assert!(
            !word_xml.contains("────────"),
            "no literal Unicode dash rules"
        );
        assert!(
            word_files.contains("word/media/"),
            "embedded chart PNG must exist in word/media/: {word_files}"
        );

        // PowerPoint checks: crisp white canvas (no v2 cream), single multi-row table, native chart XML.
        let pptx_files = list_zip(&pptx_path);
        let slide3 = unzip(&pptx_path, "ppt/slides/slide3.xml");
        assert!(
            !slide3.contains("F7F3EC"),
            "v2 cream background must be gone"
        );
        assert_eq!(
            slide3.matches("<a:tbl>").count(),
            1,
            "all table rows must be inside ONE editable PowerPoint table"
        );
        assert!(
            slide3.matches("<a:tr ").count() >= 5,
            "header + 4 body rows in the single table"
        );
        assert!(slide3.contains("firstRow=\"1\""));
        assert!(
            pptx_files.contains("ppt/charts/chart1.xml"),
            "companion native PowerPoint chart must exist: {pptx_files}"
        );
    }
}
