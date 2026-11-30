// App-owned PowerPoint layout renderer. Receives a bounded Rust DeckSpec JSON; no model code executes.
async function renderDeck(input) {
  const pptx = new PptxGenJS();
  pptx.layout = 'LAYOUT_WIDE'; // 13.333 x 7.5 in
  pptx.author = 'SproutCrew';
  pptx.subject = input.subtitle || '';
  pptx.title = input.title || '';
  pptx.company = 'SproutCrew';
  pptx.lang = 'en-US';

  const LOOK = input.look || {};
  const FONT = LOOK.font || 'Helvetica Neue';
  const HEAD = LOOK.heading_font || FONT;
  const ACCENT = (LOOK.accent || '1B4DFF').replace(/^#/, '');
  const BG = 'FFFFFF';
  const SURFACE = 'F8FAFC';
  const HEADER_BG = 'F1F5F9';
  const INK = '111827';
  const MUTED = '526079';
  const LINE = 'E2E8F0';
  const CHART_COLORS = [ACCENT, '0F766E', 'D97706', '6366F1', '64748B', 'BE123C'];

  pptx.theme = { headFontFace: HEAD, bodyFontFace: FONT, lang: 'en-US' };

  const contentMasterObjs = [
    // Subtle top accent bar
    { rect: { x: 0, y: 0, w: 13.333, h: 0.06, fill: { color: ACCENT } } },
    // Semantic title placeholder (required for slide accessibility and OOXML verification)
    {
      placeholder: {
        options: {
          name: 'slideTitle',
          type: 'title',
          x: 0.7,
          y: 0.36,
          w: 11.4,
          h: 0.72,
          fontFace: HEAD,
          fontSize: 24,
          bold: true,
          color: INK,
          align: 'left',
          margin: 0,
          valign: 'middle',
          fit: 'shrink',
        },
      },
    },
    // Clean divider rule under title
    { line: { x: 0.7, y: 1.15, w: 11.93, h: 0, line: { color: LINE, width: 0.75 } } },
  ];

  const coverMasterObjs = [
    { rect: { x: 0, y: 0, w: 0.16, h: 7.5, fill: { color: ACCENT } } },
    {
      placeholder: {
        options: {
          name: 'slideTitle',
          type: 'title',
          x: 0.9,
          y: 2.25,
          w: 11.4,
          h: 1.5,
          fontFace: HEAD,
          fontSize: 38,
          bold: true,
          color: INK,
          align: 'left',
          margin: 0,
          valign: 'bottom',
          fit: 'shrink',
        },
      },
    },
  ];

  if (LOOK.logo && LOOK.logo_px && LOOK.logo_px[1] > 0) {
    const h = 0.38;
    const w = Math.min(2.2, (h * LOOK.logo_px[0]) / LOOK.logo_px[1]);
    const logoObj = { image: { data: 'image/png;base64,' + LOOK.logo, x: 12.63 - w, y: 0.24, w, h } };
    contentMasterObjs.push(logoObj);
    coverMasterObjs.push(logoObj);
  }

  pptx.defineSlideMaster({ title: 'SPROUT_COVER', background: { color: BG }, objects: coverMasterObjs });
  pptx.defineSlideMaster({ title: 'SPROUT_CONTENT', background: { color: BG }, objects: contentMasterObjs });

  function addFooter(slide, slideNum, total) {
    slide.addText(input.title || '', {
      x: 0.7, y: 7.05, w: 8.5, h: 0.25, fontFace: FONT, fontSize: 9.5, color: MUTED, margin: 0,
    });
    slide.addText(`${slideNum} / ${total}`, {
      x: 11.2, y: 7.05, w: 1.43, h: 0.25, fontFace: FONT, fontSize: 9.5, color: MUTED, align: 'right', margin: 0, objectName: 'Page number',
    });
  }

  function mapRuns(runs, extra = {}) {
    if (!runs || !runs.length) return [{ text: '', options: { fontFace: FONT, color: INK, ...extra } }];
    return runs.map((r) => ({
      text: r.text || '',
      options: {
        bold: !!r.bold || !!extra.bold,
        italic: !!r.italic,
        strike: !!r.strike,
        fontFace: r.code ? 'Menlo' : (extra.fontFace || FONT),
        color: r.link ? ACCENT : (extra.color || INK),
        ...(r.link ? { hyperlink: { url: r.link }, underline: true } : {}),
        ...(extra.fontSize ? { fontSize: extra.fontSize } : {}),
      },
    }));
  }

  // Builds ONE grouped editable text frame from an array of BulletItem objects (never one shape per line).
  function bulletRuns(items, baseSize = 15.5) {
    const out = [];
    for (let i = 0; i < items.length; i++) {
      const it = items[i];
      const isLast = i === items.length - 1;
      const runs = it.runs && it.runs.length ? it.runs : [{ text: '' }];
      const indentLevel = Math.min(it.indent || 0, 3);
      const isBullet = !it.is_subheading && !it.is_code && (!!it.marker || indentLevel > 0 || items.length > 1);
      for (let j = 0; j < runs.length; j++) {
        const r = runs[j];
        const firstInPara = j === 0;
        const lastInPara = j === runs.length - 1;
        out.push({
          text: r.text || '',
          options: {
            fontFace: it.is_code || r.code ? 'Menlo' : (it.is_subheading ? HEAD : FONT),
            fontSize: it.is_code ? 12.5 : (it.is_subheading ? baseSize + 2 : baseSize),
            bold: !!r.bold || !!it.is_subheading,
            italic: !!r.italic,
            strike: !!r.strike,
            color: r.link ? ACCENT : (it.is_subheading ? ACCENT : INK),
            ...(r.link ? { hyperlink: { url: r.link }, underline: true } : {}),
            ...(firstInPara && isBullet ? { bullet: { indent: 14 }, indentLevel: Math.max(0, indentLevel - 1) } : {}),
            ...(firstInPara ? { paraSpaceAfter: it.is_subheading ? 4 : 9, lineSpacingMultiple: 1.22 } : {}),
            ...(lastInPara && !isLast ? { breakLine: true } : {}),
          },
        });
      }
    }
    return out;
  }

  const slides = input.slides || [];
  if (slides.length > 250) throw new Error('Deck exceeds 250 slides');
  const total = slides.length;

  for (let idx = 0; idx < slides.length; idx++) {
    const spec = slides[idx];
    const isCover = spec.layout === 'cover';
    const slide = pptx.addSlide({ masterName: isCover ? 'SPROUT_COVER' : 'SPROUT_CONTENT' });
    const slideTitle = spec.title || input.title || '';
    slide.addText(slideTitle, { placeholder: 'slideTitle', align: 'left', objectName: 'Slide title' });

    if (spec.notes) {
      slide.addNotes(spec.notes);
    }

    if (isCover) {
      if (spec.kicker) {
        slide.addText(spec.kicker.toUpperCase(), {
          x: 0.9, y: 1.75, w: 9, h: 0.35, fontFace: FONT, fontSize: 11, bold: true, color: ACCENT, charSpacing: 2, margin: 0,
        });
      }
      const sub = (spec.subtitle || '').trim();
      if (sub && sub.toLowerCase() !== slideTitle.trim().toLowerCase()) {
        slide.addText(sub, {
          x: 0.9, y: 3.95, w: 10.8, h: 1.1, fontFace: FONT, fontSize: 18, color: MUTED, margin: 0, valign: 'top', fit: 'shrink',
        });
      }
      // Subtle rule at bottom of cover
      slide.addShape(pptx.ShapeType.rect, { x: 0.9, y: 6.4, w: 2.2, h: 0.04, fill: { color: ACCENT } });
      continue;
    }

    addFooter(slide, idx + 1, total);

    if (spec.layout === 'takeaway') {
      // Top executive takeaway callout box
      slide.addShape(pptx.ShapeType.rect, {
        x: 0.7, y: 1.38, w: 11.93, h: 1.35, fill: { color: SURFACE }, line: { color: LINE, width: 0.75 },
      });
      slide.addShape(pptx.ShapeType.rect, {
        x: 0.7, y: 1.38, w: 0.08, h: 1.35, fill: { color: ACCENT },
      });
      slide.addText(mapRuns(spec.headline, { fontSize: 17, bold: false, color: INK }), {
        x: 0.98, y: 1.48, w: 11.45, h: 1.15, valign: 'middle', margin: 0, fit: 'shrink', lineSpacingMultiple: 1.25,
      });

      let bodyY = 2.95;
      const metrics = (spec.metrics || []).slice(0, 4);
      if (metrics.length > 0) {
        const gap = 0.22;
        const cardW = (11.93 - gap * (metrics.length - 1)) / metrics.length;
        for (let m = 0; m < metrics.length; m++) {
          const mx = 0.7 + m * (cardW + gap);
          slide.addShape(pptx.ShapeType.rect, {
            x: mx, y: bodyY, w: cardW, h: 1.15, fill: { color: HEADER_BG }, line: { color: LINE, width: 0.75 },
          });
          slide.addText(metrics[m].value || '', {
            x: mx + 0.16, y: bodyY + 0.12, w: cardW - 0.32, h: 0.52, fontFace: HEAD, fontSize: 24, bold: true, color: ACCENT, margin: 0, fit: 'shrink',
          });
          slide.addText(metrics[m].label || '', {
            x: mx + 0.16, y: bodyY + 0.66, w: cardW - 0.32, h: 0.4, fontFace: FONT, fontSize: 11, color: MUTED, margin: 0, fit: 'shrink',
          });
        }
        bodyY += 1.38;
      }

      if (spec.bullets && spec.bullets.length > 0) {
        slide.addText(bulletRuns(spec.bullets, 15), {
          x: 0.7, y: bodyY, w: 11.93, h: 6.85 - bodyY, valign: 'top', margin: 0, fit: 'shrink',
        });
      }
      continue;
    }

    if (spec.layout === 'bullets') {
      let y = 1.4;
      if (spec.lead && spec.lead.length > 0) {
        slide.addText(mapRuns(spec.lead, { fontSize: 16.5, color: MUTED }), {
          x: 0.7, y, w: 11.93, h: 0.9, valign: 'top', margin: 0, fit: 'shrink', lineSpacingMultiple: 1.25,
        });
        y += 0.98;
      }
      if (spec.bullets && spec.bullets.length > 0) {
        slide.addText(bulletRuns(spec.bullets, 15.5), {
          x: 0.7, y, w: 11.93, h: 6.85 - y, valign: 'top', margin: 0, fit: 'shrink',
        });
      }
      continue;
    }

    if (spec.layout === 'two_column') {
      const colW = 5.75;
      const cols = [
        { x: 0.7, title: spec.left_title, items: spec.left || [] },
        { x: 6.88, title: spec.right_title, items: spec.right || [] },
      ];
      for (const c of cols) {
        slide.addShape(pptx.ShapeType.rect, {
          x: c.x, y: 1.42, w: colW, h: 5.32, fill: { color: SURFACE }, line: { color: LINE, width: 0.75 },
        });
        slide.addText(c.title || '', {
          x: c.x + 0.24, y: 1.6, w: colW - 0.48, h: 0.42, fontFace: HEAD, fontSize: 16, bold: true, color: ACCENT, margin: 0, fit: 'shrink',
        });
        slide.addShape(pptx.ShapeType.line, {
          x: c.x + 0.24, y: 2.08, w: colW - 0.48, h: 0, line: { color: LINE, width: 0.75 },
        });
        if (c.items.length > 0) {
          slide.addText(bulletRuns(c.items, 14), {
            x: c.x + 0.24, y: 2.22, w: colW - 0.48, h: 4.35, valign: 'top', margin: 0, fit: 'shrink',
          });
        }
      }
      continue;
    }

    if (spec.layout === 'table') {
      let y = 1.38;
      if (spec.lead && spec.lead.length > 0) {
        slide.addText(mapRuns(spec.lead, { fontSize: 14.5, color: MUTED }), {
          x: 0.7, y, w: 11.93, h: 0.58, valign: 'top', margin: 0, fit: 'shrink',
        });
        y += 0.64;
      }
      const headers = spec.headers || [];
      const bodyRows = spec.rows || [];
      const colCount = headers.length || 1;
      const weights = (spec.col_weights && spec.col_weights.length === colCount)
        ? spec.col_weights
        : Array(colCount).fill(1);
      const totalWeight = weights.reduce((a, b) => a + b, 0) || 1;
      const tableW = 11.93;
      const colW = weights.map((w) => Math.max(0.9, (tableW * w) / totalWeight));
      const normScale = tableW / colW.reduce((a, b) => a + b, 0);
      const scaledColW = colW.map((w) => w * normScale);
      const numCols = spec.numeric_cols || [];

      const tblRows = [];
      tblRows.push(
        headers.map((cell, ci) => ({
          text: mapRuns(cell, { bold: true, fontSize: 12.5, color: INK }),
          options: {
            fill: { color: HEADER_BG },
            bold: true,
            align: numCols[ci] ? 'right' : 'left',
            valign: 'middle',
            margin: [6, 8, 6, 8],
          },
        }))
      );
      for (let ri = 0; ri < bodyRows.length; ri++) {
        const isTotal = !!spec.has_total_row && ri === bodyRows.length - 1;
        const fill = isTotal ? HEADER_BG : (ri % 2 === 1 ? SURFACE : BG);
        tblRows.push(
          bodyRows[ri].map((cell, ci) => ({
            text: mapRuns(cell, { bold: isTotal, fontSize: 12, color: INK }),
            options: {
              fill: { color: fill },
              bold: isTotal,
              align: numCols[ci] ? 'right' : 'left',
              valign: 'middle',
              margin: [5, 8, 5, 8],
            },
          }))
        );
      }

      slide.addTable(tblRows, {
        x: 0.7,
        y,
        w: tableW,
        colW: scaledColW,
        fontFace: FONT,
        fontSize: 12,
        border: { type: 'solid', color: LINE, pt: 0.6 },
        autoPage: false,
      });
      continue;
    }

    if (spec.layout === 'chart' && spec.chart) {
      const ch = spec.chart;
      const hasTakeaways = spec.takeaways && spec.takeaways.length > 0;
      const chartW = hasTakeaways ? 7.7 : 11.93;
      const chartType = ch.kind === 'line' ? pptx.ChartType.line : pptx.ChartType.bar;
      const barDir = ch.kind === 'horizontal_bar' ? 'bar' : 'col';
      const data = (ch.series || []).map((s) => ({
        name: s.name || 'Value',
        labels: ch.categories || [],
        values: s.values || [],
      }));
      const numFmt = ch.format === 'currency' ? '$#,##0'
        : ch.format === 'percent' ? '0.0%'
        : '#,##0';

      slide.addChart(chartType, data, {
        x: 0.7,
        y: 1.42,
        w: chartW,
        h: 5.3,
        barDir,
        barGrouping: ch.kind === 'grouped_bar' ? 'clustered' : 'standard',
        chartColors: CHART_COLORS.slice(0, Math.max(1, data.length)),
        showLegend: data.length > 1,
        legendPos: 't',
        showTitle: false,
        showValue: data.length <= 2,
        dataLabelFormatCode: numFmt,
        valAxisLabelFormatCode: numFmt,
        catAxisLabelFontFace: FONT,
        catAxisLabelFontSize: 11,
        catAxisLabelColor: MUTED,
        valAxisLabelFontFace: FONT,
        valAxisLabelFontSize: 10.5,
        valAxisLabelColor: MUTED,
        valGridLine: { color: LINE, style: 'solid', size: 0.5 },
        catGridLine: { style: 'none' },
      });

      if (hasTakeaways) {
        slide.addShape(pptx.ShapeType.rect, {
          x: 8.65, y: 1.42, w: 3.98, h: 5.3, fill: { color: SURFACE }, line: { color: LINE, width: 0.75 },
        });
        slide.addText('Key takeaways', {
          x: 8.88, y: 1.62, w: 3.52, h: 0.36, fontFace: HEAD, fontSize: 14, bold: true, color: ACCENT, margin: 0,
        });
        slide.addText(bulletRuns(spec.takeaways, 13.5), {
          x: 8.88, y: 2.08, w: 3.52, h: 4.45, valign: 'top', margin: 0, fit: 'shrink',
        });
      }
      continue;
    }
  }

  // Mark every generated table's first row as semantic header (`firstRow="1"`).
  const zip = await JSZip.loadAsync(await pptx.write({ outputType: 'uint8array', compression: true }));
  for (const name of Object.keys(zip.files).filter((n) => /^ppt\/slides\/slide\d+\.xml$/u.test(n))) {
    const xml = await zip.file(name).async('string');
    if (xml.includes('<a:tbl>')) {
      zip.file(name, xml.replaceAll('<a:tblPr/>', '<a:tblPr firstRow="1"/>'));
    }
  }
  return zip.generateAsync({ type: 'base64', compression: 'DEFLATE' });
}
