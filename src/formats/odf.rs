use crate::formats::xml::{parse_xml, XmlNode};
use crate::formats::zip::ZipArchive;
use crate::model::*;

/// OpenDocument Text (.odt) parser.
pub fn parse_odt(data: &[u8]) -> Result<(RichDoc, DocMeta), String> {
    let zip = ZipArchive::open(data)?;
    let meta = parse_odf_meta(&zip);
    let xml = zip.read_text("content.xml").ok_or_else(|| "missing content.xml".to_string())?;
    let root = parse_xml(&xml).ok_or_else(|| "invalid content.xml".to_string())?;
    let mut doc = RichDoc::default();
    if let Some(text_node) = root.find_descendant("text") {
        collect_odt_blocks(text_node, &mut doc, 0);
    }
    doc.page_count_hint = Some(((rich_word_count(&doc.blocks) + 349) / 350).max(1));
    Ok((doc, meta))
}

fn collect_odt_blocks(parent: &XmlNode, doc: &mut RichDoc, list_depth: u8) {
    for node in parent.elem_children() {
        match node.local_name() {
            "h" => {
                let lvl = node.attr("outline-level").and_then(|s| s.parse::<u8>().ok()).unwrap_or(1).clamp(1, 6);
                let txt = node.text_content();
                let t = txt.trim();
                if !t.is_empty() {
                    doc.outline.push(OutlineItem { level: lvl, title: t.to_string(), target: doc.blocks.len() });
                    doc.blocks.push(Block::Heading { level: lvl, runs: vec![Run::plain(t)], align: Align::Left });
                }
            }
            "p" => {
                let txt = node.text_content();
                if !txt.trim().is_empty() {
                    doc.blocks.push(Block::Paragraph { runs: vec![Run::plain(txt.trim())], align: Align::Left, indent: 0.0 });
                }
            }
            "list" => {
                let mut idx = 1usize;
                for li in node.children_named("list-item") {
                    for ch in li.elem_children() {
                        if ch.is("p") {
                            let t = ch.text_content();
                            if !t.trim().is_empty() {
                                doc.blocks.push(Block::ListItem {
                                    ordered: false, index: idx, depth: list_depth,
                                    runs: vec![Run::plain(t.trim())],
                                });
                                idx += 1;
                            }
                        } else if ch.is("list") {
                            collect_odt_blocks(ch, doc, (list_depth + 1).min(5));
                        }
                    }
                }
            }
            "table" => {
                let mut rows = Vec::new();
                for (ri, tr) in node.children_named("table-row").enumerate() {
                    let mut row = Vec::new();
                    for tc in tr.children_named("table-cell") {
                        let t = tc.text_content();
                        row.push(TableCell {
                            paras: vec![TextPara { runs: vec![Run::plain(t.trim())], ..Default::default() }],
                            bg: None, is_header: ri == 0, colspan: 1,
                        });
                    }
                    if !row.is_empty() { rows.push(row); }
                }
                if !rows.is_empty() {
                    doc.blocks.push(Block::Table { rows, col_widths: Vec::new() });
                }
            }
            _ => {}
        }
    }
}

/// OpenDocument Spreadsheet (.ods) parser.
pub fn parse_ods(data: &[u8]) -> Result<(Workbook, DocMeta), String> {
    let zip = ZipArchive::open(data)?;
    let meta = parse_odf_meta(&zip);
    let xml = zip.read_text("content.xml").ok_or_else(|| "missing content.xml".to_string())?;
    let root = parse_xml(&xml).ok_or_else(|| "invalid content.xml".to_string())?;
    let mut sheets = Vec::new();

    if let Some(ss) = root.find_descendant("spreadsheet") {
        for (i, tbl) in ss.children_named("table").enumerate() {
            let name = tbl.attr("name").map(|s| s.to_string()).unwrap_or_else(|| format!("Sheet{}", i + 1));
            let mut rows = Vec::new();
            let mut max_cols = 0usize;
            for tr in tbl.children_named("table-row") {
                let mut row = Vec::new();
                for tc in tr.children_named("table-cell") {
                    let repeat = tc.attr("number-columns-repeated").and_then(|s| s.parse::<usize>().ok()).unwrap_or(1).min(64);
                    let txt = tc.text_content();
                    let trimmed = txt.trim();
                    let is_num = !trimmed.is_empty() && trimmed.parse::<f64>().is_ok();
                    let cell = Cell {
                        display: trimmed.to_string(),
                        formula: tc.attr("formula").map(|s| s.to_string()),
                        kind: if trimmed.is_empty() { CellKind::Empty } else if is_num { CellKind::Number } else { CellKind::Text },
                        style: CellStyle {
                            bold: rows.is_empty(),
                            align: if is_num { Align::Right } else { Align::Left },
                            ..Default::default()
                        },
                    };
                    if trimmed.is_empty() && repeat > 8 {
                        break;
                    }
                    for _ in 0..repeat {
                        row.push(cell.clone());
                    }
                }
                while row.last().map(|c| c.display.is_empty()).unwrap_or(false) {
                    row.pop();
                }
                max_cols = max_cols.max(row.len());
                if !row.is_empty() { rows.push(row); }
            }
            let col_widths = vec![104.0; max_cols.max(1)];
            sheets.push(Sheet { name, rows, col_widths, max_cols, frozen_rows: 1, merged: Vec::new() });
        }
    }
    Ok((Workbook { sheets }, meta))
}

/// OpenDocument Presentation (.odp) parser.
pub fn parse_odp(data: &[u8]) -> Result<(Deck, DocMeta), String> {
    let zip = ZipArchive::open(data)?;
    let meta = parse_odf_meta(&zip);
    let xml = zip.read_text("content.xml").ok_or_else(|| "missing content.xml".to_string())?;
    let root = parse_xml(&xml).ok_or_else(|| "invalid content.xml".to_string())?;
    let mut deck = Deck::default();
    if let Some(pres) = root.find_descendant("presentation") {
        for (i, page) in pres.children_named("page").enumerate() {
            let mut shapes = Vec::new();
            let mut title = format!("Slide {}", i + 1);
            let mut y = 60.0f32;
            for (fi, frame) in page.children_named("frame").enumerate() {
                if let Some(tb) = frame.child("text-box") {
                    let mut paras = Vec::new();
                    for p in tb.elem_children() {
                        let t = p.text_content();
                        if !t.trim().is_empty() {
                            if fi == 0 && paras.is_empty() { title = t.trim().to_string(); }
                            paras.push(TextPara {
                                runs: vec![Run::styled(t.trim(), RunStyle {
                                    bold: fi == 0,
                                    size: if fi == 0 { 28.0 } else { 18.0 },
                                    ..Default::default()
                                })],
                                ..Default::default()
                            });
                        }
                    }
                    if !paras.is_empty() {
                        let h = (paras.len() as f32 * 34.0 + 30.0).min(360.0);
                        shapes.push(SlideShape {
                            x: 64.0, y, w: 832.0, h,
                            kind: ShapeKind::TextBox,
                            fill: None, stroke: None, stroke_w: 0.0,
                            paras, table: None, image: None,
                        });
                        y += h + 18.0;
                    }
                }
            }
            deck.slides.push(Slide { title, bg: Some(Color::rgb(255, 255, 255)), shapes, notes: String::new() });
        }
    }
    Ok((deck, meta))
}

fn parse_odf_meta(zip: &ZipArchive) -> DocMeta {
    let mut meta = DocMeta::default();
    if let Some(xml) = zip.read_text("meta.xml") {
        if let Some(root) = parse_xml(&xml) {
            if let Some(n) = root.find_descendant("title") {
                let s = n.text_content().trim().to_string();
                if !s.is_empty() { meta.title = Some(s); }
            }
            if let Some(n) = root.find_descendant("creator") {
                let s = n.text_content().trim().to_string();
                if !s.is_empty() { meta.author = Some(s); }
            }
        }
    }
    meta
}
