use crate::formats::image::decode_image;
use crate::formats::xml::{parse_xml, XmlNode};
use crate::formats::zip::ZipArchive;
use crate::model::*;
use std::collections::HashMap;

pub fn parse_docx(data: &[u8]) -> Result<(RichDoc, DocMeta), String> {
    let zip = ZipArchive::open(data)?;
    let mut meta = parse_core_props(&zip);

    let mut doc = RichDoc::default();
    let rels = parse_rels(&zip, "word/_rels/document.xml.rels");
    let styles = parse_style_headings(&zip);

    // Optional header / footer
    for cand in ["word/header1.xml", "word/header2.xml"] {
        if let Some(xml) = zip.read_text(cand) {
            if let Some(root) = parse_xml(&xml) {
                let txt = root.text_content();
                let t = txt.trim();
                if !t.is_empty() {
                    doc.header = Some(t.to_string());
                    break;
                }
            }
        }
    }
    for cand in ["word/footer1.xml", "word/footer2.xml"] {
        if let Some(xml) = zip.read_text(cand) {
            if let Some(root) = parse_xml(&xml) {
                let txt = root.text_content();
                let t = txt.trim();
                if !t.is_empty() {
                    doc.footer = Some(t.to_string());
                    break;
                }
            }
        }
    }

    let doc_xml = zip
        .read_text("word/document.xml")
        .ok_or_else(|| "missing word/document.xml".to_string())?;
    let root = parse_xml(&doc_xml).ok_or_else(|| "invalid word/document.xml".to_string())?;

    let body = root.child("body").unwrap_or(&root);
    let mut list_counters: HashMap<String, usize> = HashMap::new();

    for node in body.elem_children() {
        match node.local_name() {
            "p" => {
                // Check for page break inside paragraph
                let has_break = has_page_break(node);
                let p = parse_paragraph(node, &styles, &rels, &zip);
                if let Some((block, outline)) = p {
                    let target = doc.blocks.len();
                    if let Some((lvl, title)) = outline {
                        doc.outline.push(OutlineItem { level: lvl, title, target });
                    }
                    // Handle list numbering counters
                    if let Block::ListItem { ordered: true, depth, runs, .. } = block {
                        let key = format!("d{}", depth);
                        let entry = list_counters.entry(key).or_insert(0);
                        *entry += 1;
                        doc.blocks.push(Block::ListItem {
                            ordered: true,
                            index: *entry,
                            depth,
                            runs,
                        });
                    } else {
                        if !matches!(block, Block::ListItem { .. }) {
                            list_counters.clear();
                        }
                        doc.blocks.push(block);
                    }
                }
                if has_break {
                    doc.blocks.push(Block::PageBreak);
                }
            }
            "tbl" => {
                list_counters.clear();
                if let Some(tbl) = parse_table(node, &styles, &rels, &zip) {
                    doc.blocks.push(tbl);
                }
            }
            "sdt" => {
                if let Some(content) = node.find_descendant("sdtContent") {
                    for sub in content.elem_children() {
                        if sub.is("p") {
                            if let Some((block, outline)) = parse_paragraph(sub, &styles, &rels, &zip) {
                                let target = doc.blocks.len();
                                if let Some((lvl, title)) = outline {
                                    doc.outline.push(OutlineItem { level: lvl, title, target });
                                }
                                doc.blocks.push(block);
                            }
                        } else if sub.is("tbl") {
                            if let Some(tbl) = parse_table(sub, &styles, &rels, &zip) {
                                doc.blocks.push(tbl);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    if let Some(first_h) = doc.outline.first() {
        if meta.title.is_none() {
            meta.title = Some(first_h.title.clone());
        }
    }

    // Estimate page count from page breaks or word count
    let breaks = doc.blocks.iter().filter(|b| matches!(b, Block::PageBreak)).count();
    let words = rich_word_count(&doc.blocks);
    doc.page_count_hint = Some((breaks + 1).max((words + 349) / 350));

    Ok((doc, meta))
}

pub fn parse_core_props(zip: &ZipArchive) -> DocMeta {
    let mut meta = DocMeta::default();
    if let Some(xml) = zip.read_text("docProps/core.xml") {
        if let Some(root) = parse_xml(&xml) {
            if let Some(n) = root.find_descendant("title") {
                let s = n.text_content().trim().to_string();
                if !s.is_empty() { meta.title = Some(s); }
            }
            if let Some(n) = root.find_descendant("creator") {
                let s = n.text_content().trim().to_string();
                if !s.is_empty() { meta.author = Some(s); }
            }
            if let Some(n) = root.find_descendant("subject") {
                let s = n.text_content().trim().to_string();
                if !s.is_empty() { meta.subject = Some(s); }
            }
            if let Some(n) = root.find_descendant("created") {
                let s = n.text_content().trim().to_string();
                if !s.is_empty() { meta.created = Some(s); }
            }
            if let Some(n) = root.find_descendant("modified") {
                let s = n.text_content().trim().to_string();
                if !s.is_empty() { meta.modified = Some(s); }
            }
        }
    }
    if let Some(xml) = zip.read_text("docProps/app.xml") {
        if let Some(root) = parse_xml(&xml) {
            if let Some(n) = root.find_descendant("Application") {
                let s = n.text_content().trim().to_string();
                if !s.is_empty() { meta.producer = Some(s); }
            }
        }
    }
    meta
}

pub fn parse_rels(zip: &ZipArchive, path: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some(xml) = zip.read_text(path) {
        if let Some(root) = parse_xml(&xml) {
            for rel in root.children_named("Relationship") {
                if let (Some(id), Some(target)) = (rel.attr("Id"), rel.attr("Target")) {
                    map.insert(id.to_string(), target.to_string());
                }
            }
        }
    }
    map
}

fn parse_style_headings(zip: &ZipArchive) -> HashMap<String, u8> {
    let mut map = HashMap::new();
    for i in 1..=6 {
        map.insert(format!("Heading{}", i), i as u8);
        map.insert(format!("heading {}", i), i as u8);
        map.insert(format!("Title"), 1);
        map.insert(format!("Subtitle"), 2);
    }
    if let Some(xml) = zip.read_text("word/styles.xml") {
        if let Some(root) = parse_xml(&xml) {
            for st in root.children_named("style") {
                let Some(id) = st.attr("styleId") else { continue };
                if let Some(name) = st.child("name").and_then(|n| n.attr("val")) {
                    let nl = name.to_ascii_lowercase();
                    if nl == "title" {
                        map.insert(id.to_string(), 1);
                    } else if nl == "subtitle" {
                        map.insert(id.to_string(), 2);
                    } else if let Some(rest) = nl.strip_prefix("heading ") {
                        if let Ok(lvl) = rest.trim().parse::<u8>() {
                            map.insert(id.to_string(), lvl.clamp(1, 6));
                        }
                    }
                }
                if let Some(ol) = st.child("pPr").and_then(|p| p.child("outlineLvl")).and_then(|o| o.attr("val")) {
                    if let Ok(lvl) = ol.parse::<u8>() {
                        if lvl < 6 {
                            map.entry(id.to_string()).or_insert(lvl + 1);
                        }
                    }
                }
            }
        }
    }
    map
}

fn has_page_break(p: &XmlNode) -> bool {
    for c in p.elem_children() {
        if c.is("r") {
            for sub in c.elem_children() {
                if sub.is("br") && sub.attr("type") == Some("page") {
                    return true;
                }
            }
        }
    }
    false
}

fn parse_align(ppr: &XmlNode) -> Align {
    match ppr.child("jc").and_then(|j| j.attr("val")) {
        Some("center") => Align::Center,
        Some("right") | Some("end") => Align::Right,
        Some("both") | Some("distribute") => Align::Justify,
        _ => Align::Left,
    }
}

fn parse_paragraph(
    p: &XmlNode,
    styles: &HashMap<String, u8>,
    rels: &HashMap<String, String>,
    zip: &ZipArchive,
) -> Option<(Block, Option<(u8, String)>)> {
    let mut heading_level: Option<u8> = None;
    let mut align = Align::Left;
    let mut indent = 0.0f32;
    let mut is_list = false;
    let mut list_depth = 0u8;
    let mut has_bottom_border = false;
    let mut has_left_border = false;

    if let Some(ppr) = p.child("pPr") {
        align = parse_align(ppr);
        if let Some(sid) = ppr.child("pStyle").and_then(|s| s.attr("val")) {
            if let Some(&lvl) = styles.get(sid) {
                heading_level = Some(lvl);
            } else {
                let sl = sid.to_ascii_lowercase();
                if sl.starts_with("heading") {
                    if let Ok(lvl) = sl[7..].trim().parse::<u8>() {
                        heading_level = Some(lvl.clamp(1, 6));
                    }
                } else if sl == "title" {
                    heading_level = Some(1);
                } else if sl == "quote" || sl == "intensequote" {
                    has_left_border = true;
                } else if sl.contains("list") {
                    is_list = true;
                }
            }
        }
        if let Some(ol) = ppr.child("outlineLvl").and_then(|o| o.attr("val")) {
            if let Ok(lvl) = ol.parse::<u8>() {
                if lvl < 6 {
                    heading_level = heading_level.or(Some(lvl + 1));
                }
            }
        }
        if let Some(num) = ppr.child("numPr") {
            is_list = true;
            if let Some(ilvl) = num.child("ilvl").and_then(|i| i.attr("val")) {
                list_depth = ilvl.parse::<u8>().unwrap_or(0).min(6);
            }
        }
        if let Some(ind) = ppr.child("ind") {
            if let Some(left) = ind.attr("left").or_else(|| ind.attr("start")) {
                indent = left.parse::<f32>().unwrap_or(0.0) / 20.0; // twips -> pt
            }
        }
        if let Some(bdr) = ppr.child("pBdr") {
            if bdr.child("bottom").is_some() {
                has_bottom_border = true;
            }
            if bdr.child("left").is_some() {
                has_left_border = true;
            }
        }
    }

    let mut runs = Vec::new();
    let mut embedded_image: Option<Block> = None;

    for child in p.elem_children() {
        match child.local_name() {
            "r" => {
                if let Some(img_blk) = extract_drawing_image(child, rels, zip) {
                    embedded_image = Some(img_blk);
                }
                if let Some(run) = parse_run(child, None) {
                    runs.push(run);
                }
            }
            "hyperlink" => {
                let link = child
                    .attr("id")
                    .and_then(|id| rels.get(id))
                    .cloned();
                for r in child.children_named("r") {
                    if let Some(run) = parse_run(r, link.clone()) {
                        runs.push(run);
                    }
                }
            }
            "ins" | "smartTag" => {
                for r in child.children_named("r") {
                    if let Some(run) = parse_run(r, None) {
                        runs.push(run);
                    }
                }
            }
            _ => {}
        }
    }

    let plain: String = runs.iter().map(|r| r.text.as_str()).collect();
    if plain.trim().is_empty() {
        if let Some(img) = embedded_image {
            return Some((img, None));
        }
        if has_bottom_border {
            return Some((Block::Rule, None));
        }
        return None;
    }

    if let Some(lvl) = heading_level {
        let title = plain.trim().to_string();
        return Some((
            Block::Heading { level: lvl, runs, align },
            Some((lvl, title)),
        ));
    }

    if is_list {
        return Some((
            Block::ListItem { ordered: false, index: 1, depth: list_depth, runs },
            None,
        ));
    }

    if has_left_border || indent >= 24.0 && plain.len() > 20 {
        return Some((Block::Quote { runs }, None));
    }

    Some((Block::Paragraph { runs, align, indent }, None))
}

fn parse_run(r: &XmlNode, link: Option<String>) -> Option<Run> {
    let mut style = RunStyle { link, ..Default::default() };
    if let Some(rpr) = r.child("rPr") {
        style.bold = rpr_bool(rpr, "b");
        style.italic = rpr_bool(rpr, "i");
        style.strike = rpr_bool(rpr, "strike") || rpr_bool(rpr, "dstrike");
        if let Some(u) = rpr.child("u") {
            style.underline = u.attr("val").map(|v| v != "none").unwrap_or(true);
        }
        if let Some(sz) = rpr.child("sz").and_then(|s| s.attr("val")) {
            if let Ok(half_pts) = sz.parse::<f32>() {
                style.size = half_pts / 2.0;
            }
        }
        if let Some(c) = rpr.child("color").and_then(|c| c.attr("val")) {
            if c != "auto" {
                style.color = Color::from_hex_str(c);
            }
        }
        if let Some(shd) = rpr.child("shd").and_then(|s| s.attr("fill")) {
            if shd != "auto" && shd != "FFFFFF" {
                style.bg = Color::from_hex_str(shd);
            }
        }
        if let Some(hl) = rpr.child("highlight").and_then(|h| h.attr("val")) {
            style.bg = style.bg.or_else(|| highlight_color(hl));
        }
        if let Some(rf) = rpr.child("rFonts") {
            let f = rf.attr("ascii").or_else(|| rf.attr("hAnsi")).unwrap_or("");
            let fl = f.to_ascii_lowercase();
            if fl.contains("mono") || fl.contains("consolas") || fl.contains("courier") || fl.contains("menlo") {
                style.mono = true;
            }
        }
    }
    if style.link.is_some() {
        style.underline = true;
        style.color = style.color.or(Some(Color::hex(0x1D4ED8)));
    }

    let mut text = String::new();
    for c in r.elem_children() {
        match c.local_name() {
            "t" => text.push_str(&c.text_content()),
            "tab" => text.push('\t'),
            "br" | "cr" => {
                if c.attr("type") != Some("page") {
                    text.push('\n');
                }
            }
            _ => {}
        }
    }
    if text.is_empty() {
        None
    } else {
        Some(Run { text, style })
    }
}

fn rpr_bool(rpr: &XmlNode, tag: &str) -> bool {
    match rpr.child(tag) {
        None => false,
        Some(n) => match n.attr("val") {
            Some("0") | Some("false") | Some("none") => false,
            _ => true,
        },
    }
}

fn highlight_color(name: &str) -> Option<Color> {
    match name {
        "yellow" => Some(Color::hex(0xFEF08A)),
        "green" => Some(Color::hex(0xBBF7D0)),
        "cyan" => Some(Color::hex(0xA5F3FC)),
        "magenta" => Some(Color::hex(0xFBCFE8)),
        "lightGray" => Some(Color::hex(0xE5E7EB)),
        "red" => Some(Color::hex(0xFECACA)),
        _ => None,
    }
}

fn extract_drawing_image(r: &XmlNode, rels: &HashMap<String, String>, zip: &ZipArchive) -> Option<Block> {
    let drawing = r.child("drawing")?;
    let blip = drawing.find_descendant("blip")?;
    let rid = blip.attr("embed").or_else(|| blip.attr("link"))?;
    let target = rels.get(rid)?;
    let path = if target.starts_with('/') {
        target.trim_start_matches('/').to_string()
    } else {
        format!("word/{}", target.trim_start_matches("./"))
    };
    let bytes = zip.read_by_name(&path)?;
    let decoded = decode_image(&bytes);
    let (w, h) = decoded
        .as_ref()
        .map(|im| (im.width, im.height))
        .unwrap_or((320, 180));
    let alt = drawing
        .find_descendant("docPr")
        .and_then(|d| d.attr("descr").or_else(|| d.attr("name")))
        .unwrap_or("Embedded image")
        .to_string();
    Some(Block::Image { width: w, height: h, alt, data: decoded })
}

fn parse_table(
    tbl: &XmlNode,
    styles: &HashMap<String, u8>,
    rels: &HashMap<String, String>,
    zip: &ZipArchive,
) -> Option<Block> {
    let mut col_widths = Vec::new();
    if let Some(grid) = tbl.child("tblGrid") {
        for gc in grid.children_named("gridCol") {
            let w = gc.attr("w").and_then(|s| s.parse::<f32>().ok()).unwrap_or(1440.0) / 20.0;
            col_widths.push(w);
        }
    }

    let mut rows = Vec::new();
    for (ri, tr) in tbl.children_named("tr").enumerate() {
        let mut is_header_row = ri == 0;
        if let Some(trpr) = tr.child("trPr") {
            if trpr.child("tblHeader").is_some() {
                is_header_row = true;
            }
        }
        let mut row = Vec::new();
        for tc in tr.children_named("tc") {
            let mut bg = None;
            let mut colspan = 1usize;
            if let Some(tcpr) = tc.child("tcPr") {
                if let Some(fill) = tcpr.child("shd").and_then(|s| s.attr("fill")) {
                    if fill != "auto" {
                        bg = Color::from_hex_str(fill);
                    }
                }
                if let Some(gs) = tcpr.child("gridSpan").and_then(|g| g.attr("val")) {
                    colspan = gs.parse::<usize>().unwrap_or(1).max(1);
                }
            }
            let mut paras = Vec::new();
            for p in tc.children_named("p") {
                if let Some((blk, _)) = parse_paragraph(p, styles, rels, zip) {
                    let runs = match blk {
                        Block::Heading { runs, .. }
                        | Block::Paragraph { runs, .. }
                        | Block::ListItem { runs, .. }
                        | Block::Quote { runs } => runs,
                        _ => Vec::new(),
                    };
                    if !runs.is_empty() {
                        paras.push(TextPara { runs, ..Default::default() });
                    }
                }
            }
            row.push(TableCell {
                paras,
                bg,
                is_header: is_header_row,
                colspan,
            });
        }
        if !row.is_empty() {
            rows.push(row);
        }
    }
    if rows.is_empty() {
        None
    } else {
        Some(Block::Table { rows, col_widths })
    }
}
