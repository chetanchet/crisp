use crate::formats::outlook::strip_html_tags;
use crate::formats::xml::parse_xml;
use crate::formats::zip::ZipArchive;
use crate::model::*;

/// Microsoft XPS / OXPS fixed-layout page parser.
pub fn parse_xps(data: &[u8]) -> Result<(PdfDoc, DocMeta), String> {
    let zip = ZipArchive::open(data)?;
    let mut page_names: Vec<String> = zip
        .entries
        .iter()
        .filter(|e| {
            let l = e.name.to_ascii_lowercase();
            l.ends_with(".fpage") && l.contains("documents/")
        })
        .map(|e| e.name.clone())
        .collect();
    page_names.sort();

    let mut pages = Vec::new();
    for pname in page_names.into_iter().take(200) {
        let Some(xml) = zip.read_text(&pname) else { continue };
        let Some(root) = parse_xml(&xml) else { continue };
        // XPS uses 96 DPI units; scale to 72 pt/in
        let scale = 0.75f32;
        let w = root.attr("Width").and_then(|s| s.parse::<f32>().ok()).unwrap_or(816.0) * scale;
        let h = root.attr("Height").and_then(|s| s.parse::<f32>().ok()).unwrap_or(1056.0) * scale;
        let mut ops = Vec::new();
        let mut plain = String::new();
        collect_xps_ops(&root, scale, &mut ops, &mut plain);
        pages.push(PdfPage { width: w, height: h, ops, plain_text: plain });
    }
    Ok((PdfDoc { pages, version: "XPS".to_string(), encrypted: false }, DocMeta::default()))
}

fn collect_xps_ops(node: &crate::formats::xml::XmlNode, scale: f32, ops: &mut Vec<DrawOp>, plain: &mut String) {
    for ch in node.elem_children() {
        match ch.local_name() {
            "Glyphs" => {
                let x = ch.attr("OriginX").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0) * scale;
                let y = ch.attr("OriginY").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0) * scale;
                let sz = ch.attr("FontRenderingEmSize").and_then(|s| s.parse::<f32>().ok()).unwrap_or(12.0) * scale;
                let text = ch.attr("UnicodeString").unwrap_or("").to_string();
                let color = ch.attr("Fill").and_then(Color::from_hex_str).unwrap_or(Color::rgb(20, 22, 26));
                if !text.is_empty() {
                    if !plain.is_empty() { plain.push('\n'); }
                    plain.push_str(&text);
                    ops.push(DrawOp::Text { x, y, size: sz, text, color, bold: false, italic: false });
                }
            }
            "Canvas" | "FixedPage" => collect_xps_ops(ch, scale, ops, plain),
            _ => {}
        }
    }
}

/// Microsoft Visio .vsdx diagram text & page extractor.
pub fn parse_vsdx(data: &[u8]) -> Result<(RichDoc, DocMeta), String> {
    let zip = ZipArchive::open(data)?;
    let mut page_names: Vec<String> = zip
        .names_with_prefix("visio/pages/page")
        .into_iter()
        .filter(|n| n.ends_with(".xml") && !n.ends_with("pages.xml"))
        .map(|s| s.to_string())
        .collect();
    page_names.sort();

    let mut doc = RichDoc::default();
    for (i, pname) in page_names.into_iter().enumerate() {
        let Some(xml) = zip.read_text(&pname) else { continue };
        let Some(root) = parse_xml(&xml) else { continue };
        let title = format!("Diagram Page {}", i + 1);
        doc.outline.push(OutlineItem { level: 1, title: title.clone(), target: doc.blocks.len() });
        doc.blocks.push(Block::Heading { level: 1, runs: vec![Run::plain(title)], align: Align::Left });
        collect_vsdx_texts(&root, &mut doc.blocks);
    }
    Ok((doc, DocMeta::default()))
}

fn collect_vsdx_texts(node: &crate::formats::xml::XmlNode, blocks: &mut Vec<Block>) {
    for ch in node.elem_children() {
        if ch.is("Text") {
            let t = ch.text_content();
            if !t.trim().is_empty() {
                blocks.push(Block::ListItem {
                    ordered: false, index: 1, depth: 0,
                    runs: vec![Run::plain(t.trim())],
                });
            }
        } else {
            collect_vsdx_texts(ch, blocks);
        }
    }
}

/// EPUB e-book reader (ZIP + XHTML chapters).
pub fn parse_epub(data: &[u8]) -> Result<(RichDoc, DocMeta), String> {
    let zip = ZipArchive::open(data)?;
    let mut htmls: Vec<String> = zip
        .entries
        .iter()
        .filter(|e| {
            let l = e.name.to_ascii_lowercase();
            l.ends_with(".xhtml") || l.ends_with(".html") || l.ends_with(".htm")
        })
        .map(|e| e.name.clone())
        .collect();
    htmls.sort();

    let mut doc = RichDoc::default();
    for (i, p) in htmls.into_iter().take(40).enumerate() {
        if let Some(html) = zip.read_text(&p) {
            if i > 0 { doc.blocks.push(Block::PageBreak); }
            let txt = strip_html_tags(&html);
            for para in txt.split('\n') {
                let t = para.trim();
                if !t.is_empty() {
                    doc.blocks.push(Block::Paragraph {
                        runs: vec![Run::plain(t)],
                        align: Align::Left,
                        indent: 0.0,
                    });
                }
            }
        }
    }
    doc.page_count_hint = Some(((rich_word_count(&doc.blocks) + 349) / 350).max(1));
    Ok((doc, DocMeta::default()))
}

/// Basic Excel Binary Workbook (.xlsb) reader: extracts sheet names & shared strings.
pub fn parse_xlsb(data: &[u8]) -> Result<(Workbook, DocMeta), String> {
    let zip = ZipArchive::open(data)?;
    let mut rows = Vec::new();
    if let Some(sst) = zip.read_by_name("xl/sharedStrings.bin") {
        let mut cur = Vec::new();
        let mut pos = 0;
        while pos + 4 <= sst.len() {
            let b0 = sst[pos];
            let rec_id = if (b0 & 0x80) == 0 {
                pos += 1;
                b0 as u32
            } else if pos + 1 < sst.len() {
                let id = ((b0 & 0x7F) as u32) | ((sst[pos + 1] as u32) << 7);
                pos += 2;
                id
            } else { break };
            let mut len = 0usize;
            let mut shift = 0;
            while pos < sst.len() {
                let b = sst[pos]; pos += 1;
                len |= ((b & 0x7F) as usize) << shift;
                if (b & 0x80) == 0 { break; }
                shift += 7;
            }
            if pos + len > sst.len() { break; }
            if rec_id == 0x13 && len >= 5 {
                // BrtSSTItem
                let cch = u32::from_le_bytes([sst[pos + 1], sst[pos + 2], sst[pos + 3], sst[pos + 4]]) as usize;
                let str_end = (pos + 5 + cch * 2).min(pos + len);
                let u16s: Vec<u16> = sst[pos + 5..str_end].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                let s = String::from_utf16_lossy(&u16s);
                if !s.is_empty() {
                    cur.push(Cell { display: s, kind: CellKind::Text, ..Default::default() });
                    if cur.len() >= 4 {
                        rows.push(std::mem::take(&mut cur));
                    }
                }
            }
            pos += len;
        }
        if !cur.is_empty() { rows.push(cur); }
    }
    let sheet = Sheet {
        name: "XLSB Strings".to_string(),
        rows,
        col_widths: vec![160.0; 4],
        max_cols: 4,
        frozen_rows: 0,
        merged: Vec::new(),
    };
    Ok((Workbook { sheets: vec![sheet] }, DocMeta::default()))
}
