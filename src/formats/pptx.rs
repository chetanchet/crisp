use crate::formats::docx::{parse_core_props, parse_rels};
use crate::formats::image::decode_image;
use crate::formats::xml::{parse_xml, XmlNode};
use crate::formats::zip::ZipArchive;
use crate::model::*;
use std::collections::HashMap;

const EMU_PER_PT: f32 = 12700.0;

pub fn parse_pptx(data: &[u8]) -> Result<(Deck, DocMeta), String> {
    let zip = ZipArchive::open(data)?;
    let meta = parse_core_props(&zip);
    let theme = parse_theme_colors(&zip);
    let pres_rels = parse_rels(&zip, "ppt/_rels/presentation.xml.rels");

    let mut deck = Deck::default();

    let mut slide_paths: Vec<String> = Vec::new();
    if let Some(pres_xml) = zip.read_text("ppt/presentation.xml") {
        if let Some(root) = parse_xml(&pres_xml) {
            if let Some(sz) = root.child("sldSz") {
                if let Some(cx) = sz.attr("cx").and_then(|v| v.parse::<f32>().ok()) {
                    deck.width = (cx / EMU_PER_PT).max(200.0);
                }
                if let Some(cy) = sz.attr("cy").and_then(|v| v.parse::<f32>().ok()) {
                    deck.height = (cy / EMU_PER_PT).max(150.0);
                }
            }
            if let Some(list) = root.child("sldIdLst") {
                for sid in list.children_named("sldId") {
                    if let Some(rid) = sid.attr("id").and_then(|k| {
                        // Prefer r:id attribute
                        sid.attrs.iter().find(|(ak, _)| ak.ends_with(":id") || ak == "id" && !k.chars().all(|c| c.is_ascii_digit())).map(|(_, v)| v.as_str())
                    }).or_else(|| {
                        sid.attrs.iter().find(|(ak, _)| ak.ends_with(":id")).map(|(_, v)| v.as_str())
                    }) {
                        if let Some(target) = pres_rels.get(rid) {
                            let path = if target.starts_with('/') {
                                target.trim_start_matches('/').to_string()
                            } else if target.starts_with("ppt/") {
                                target.clone()
                            } else {
                                format!("ppt/{}", target.trim_start_matches("./"))
                            };
                            slide_paths.push(path);
                        }
                    }
                }
            }
        }
    }

    if slide_paths.is_empty() {
        let mut raw: Vec<String> = zip
            .names_with_prefix("ppt/slides/slide")
            .into_iter()
            .filter(|n| n.ends_with(".xml"))
            .map(|s| s.to_string())
            .collect();
        raw.sort_by_key(|s| extract_trailing_num(s));
        slide_paths = raw;
    }

    for (idx, spath) in slide_paths.iter().enumerate() {
        let Some(xml) = zip.read_text(spath) else { continue };
        let Some(root) = parse_xml(&xml) else { continue };
        let file_name = spath.rsplit('/').next().unwrap_or("");
        let rels_path = format!("ppt/slides/_rels/{}.rels", file_name);
        let srels = parse_rels(&zip, &rels_path);

        let mut slide = parse_slide(&root, &theme, &srels, &zip, idx + 1);

        // Speaker notes
        for target in srels.values() {
            if target.contains("notesSlide") {
                let np = normalize_ppt_target(target);
                if let Some(nxml) = zip.read_text(&np) {
                    if let Some(nroot) = parse_xml(&nxml) {
                        let notes = extract_notes_text(&nroot);
                        if !notes.is_empty() {
                            slide.notes = notes;
                        }
                    }
                }
            }
        }

        deck.slides.push(slide);
    }

    Ok((deck, meta))
}

fn extract_trailing_num(s: &str) -> usize {
    let base = s.strip_suffix(".xml").unwrap_or(s);
    let digits: String = base.chars().rev().take_while(|c| c.is_ascii_digit()).collect();
    digits.chars().rev().collect::<String>().parse::<usize>().unwrap_or(0)
}

fn normalize_ppt_target(target: &str) -> String {
    if target.starts_with('/') {
        target.trim_start_matches('/').to_string()
    } else if let Some(rest) = target.strip_prefix("../") {
        format!("ppt/{}", rest)
    } else if target.starts_with("ppt/") {
        target.to_string()
    } else {
        format!("ppt/slides/{}", target.trim_start_matches("./"))
    }
}

fn parse_theme_colors(zip: &ZipArchive) -> HashMap<String, Color> {
    let mut map = HashMap::new();
    // Sensible Office defaults
    map.insert("dk1".into(), Color::hex(0x111827));
    map.insert("lt1".into(), Color::hex(0xFFFFFF));
    map.insert("dk2".into(), Color::hex(0x1F2937));
    map.insert("lt2".into(), Color::hex(0xF3F4F6));
    map.insert("tx1".into(), Color::hex(0x111827));
    map.insert("bg1".into(), Color::hex(0xFFFFFF));
    map.insert("accent1".into(), Color::hex(0x1D4ED8));
    map.insert("accent2".into(), Color::hex(0xC2410C));
    map.insert("accent3".into(), Color::hex(0x047857));
    map.insert("accent4".into(), Color::hex(0xB45309));
    map.insert("accent5".into(), Color::hex(0x0369A1));
    map.insert("accent6".into(), Color::hex(0x4338CA));

    if let Some(xml) = zip.read_text("ppt/theme/theme1.xml") {
        if let Some(root) = parse_xml(&xml) {
            if let Some(scheme) = root.find_descendant("clrScheme") {
                for ch in scheme.elem_children() {
                    let key = ch.local_name().to_string();
                    if let Some(c) = ch.child("srgbClr").and_then(|n| n.attr("val")).and_then(Color::from_hex_str) {
                        map.insert(key, c);
                    } else if let Some(c) = ch.child("sysClr").and_then(|n| n.attr("lastClr")).and_then(Color::from_hex_str) {
                        map.insert(key, c);
                    }
                }
            }
        }
    }
    map
}

fn resolve_color(parent: &XmlNode, theme: &HashMap<String, Color>) -> Option<Color> {
    if let Some(srgb) = parent.child("srgbClr") {
        return srgb.attr("val").and_then(Color::from_hex_str);
    }
    if let Some(scheme) = parent.child("schemeClr") {
        if let Some(val) = scheme.attr("val") {
            let mapped = match val {
                "tx1" => "dk1",
                "bg1" => "lt1",
                "tx2" => "dk2",
                "bg2" => "lt2",
                other => other,
            };
            return theme.get(mapped).copied().or_else(|| theme.get(val).copied());
        }
    }
    None
}

fn parse_slide(
    root: &XmlNode,
    theme: &HashMap<String, Color>,
    rels: &HashMap<String, String>,
    zip: &ZipArchive,
    num: usize,
) -> Slide {
    let mut slide = Slide {
        title: format!("Slide {}", num),
        bg: Some(Color::rgb(255, 255, 255)),
        shapes: Vec::new(),
        notes: String::new(),
    };

    if let Some(csld) = root.child("cSld") {
        if let Some(bg) = csld.child("bg").and_then(|b| b.child("bgPr")).and_then(|bp| bp.child("solidFill")) {
            slide.bg = resolve_color(bg, theme);
        }
        if let Some(sptree) = csld.child("spTree") {
            collect_shapes(sptree, theme, rels, zip, &mut slide, 0.0, 0.0);
        }
    }

    // Use first non-empty shape text as slide title
    for sh in &slide.shapes {
        for p in &sh.paras {
            let t = p.plain_text().trim().to_string();
            if !t.is_empty() && t.len() <= 80 {
                slide.title = t;
                return slide;
            }
        }
    }

    slide
}

fn collect_shapes(
    tree: &XmlNode,
    theme: &HashMap<String, Color>,
    rels: &HashMap<String, String>,
    zip: &ZipArchive,
    slide: &mut Slide,
    ox: f32,
    oy: f32,
) {
    for node in tree.elem_children() {
        match node.local_name() {
            "sp" => {
                if let Some(sh) = parse_sp(node, theme, ox, oy) {
                    slide.shapes.push(sh);
                }
            }
            "grpSp" => {
                let (gx, gy) = node
                    .child("grpSpPr")
                    .and_then(|g| g.child("xfrm"))
                    .and_then(|x| x.child("off"))
                    .map(|o| (
                        o.attr("x").and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / EMU_PER_PT,
                        o.attr("y").and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / EMU_PER_PT,
                    ))
                    .unwrap_or((0.0, 0.0));
                collect_shapes(node, theme, rels, zip, slide, ox + gx, oy + gy);
            }
            "pic" => {
                if let Some(sh) = parse_pic(node, rels, zip, ox, oy) {
                    slide.shapes.push(sh);
                }
            }
            "graphicFrame" => {
                if let Some(sh) = parse_graphic_frame(node, theme, ox, oy) {
                    slide.shapes.push(sh);
                }
            }
            _ => {}
        }
    }
}

fn parse_xfrm(xfrm: Option<&XmlNode>, ox: f32, oy: f32) -> (f32, f32, f32, f32) {
    let Some(x) = xfrm else { return (ox, oy, 200.0, 60.0) };
    let px = x.child("off").and_then(|o| o.attr("x")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / EMU_PER_PT;
    let py = x.child("off").and_then(|o| o.attr("y")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / EMU_PER_PT;
    let pw = x.child("ext").and_then(|o| o.attr("cx")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / EMU_PER_PT;
    let ph = x.child("ext").and_then(|o| o.attr("cy")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / EMU_PER_PT;
    (ox + px, oy + py, pw, ph)
}

fn parse_sp(sp: &XmlNode, theme: &HashMap<String, Color>, ox: f32, oy: f32) -> Option<SlideShape> {
    let sppr = sp.child("spPr");
    let (x, y, w, h) = parse_xfrm(sppr.and_then(|p| p.child("xfrm")), ox, oy);
    let mut fill = sppr.and_then(|p| p.child("solidFill")).and_then(|f| resolve_color(f, theme));
    let mut stroke = None;
    let mut stroke_w = 1.0f32;
    if let Some(ln) = sppr.and_then(|p| p.child("ln")) {
        if ln.child("noFill").is_none() {
            stroke = ln.child("solidFill").and_then(|f| resolve_color(f, theme));
        }
        if let Some(lw) = ln.attr("w").and_then(|v| v.parse::<f32>().ok()) {
            stroke_w = (lw / EMU_PER_PT).max(0.75);
        }
    }
    if fill.is_none() && sppr.and_then(|p| p.child("gradFill")).is_some() {
        // Use first gradient stop color as crisp solid fill
        fill = sppr
            .and_then(|p| p.find_descendant("gs"))
            .and_then(|gs| resolve_color(gs, theme));
    }

    let kind = match sppr
        .and_then(|p| p.child("prstGeom"))
        .and_then(|g| g.attr("prst"))
    {
        Some("roundRect") => ShapeKind::RoundRect,
        Some("ellipse") | Some("oval") => ShapeKind::Ellipse,
        Some("line") => ShapeKind::Line,
        Some("rect") if fill.is_some() || stroke.is_some() => ShapeKind::Rect,
        _ if fill.is_some() || stroke.is_some() => ShapeKind::Rect,
        _ => ShapeKind::TextBox,
    };

    let mut paras = Vec::new();
    let is_title = sp
        .child("nvSpPr")
        .and_then(|nv| nv.find_descendant("ph"))
        .and_then(|ph| ph.attr("type"))
        .map(|t| t == "title" || t == "ctrTitle")
        .unwrap_or(false);

    if let Some(txbody) = sp.child("txBody") {
        for p in txbody.children_named("p") {
            let mut tp = parse_tx_para(p, theme, is_title);
            if !tp.runs.is_empty() {
                if tp.bullet.is_none() && !is_title {
                    if let Some(ppr) = p.child("pPr") {
                        if ppr.child("buChar").is_some() {
                            tp.bullet = Some("•".to_string());
                        }
                    }
                }
                paras.push(tp);
            }
        }
    }

    if paras.is_empty() && fill.is_none() && stroke.is_none() {
        return None;
    }

    Some(SlideShape {
        x, y, w, h, kind, fill, stroke, stroke_w, paras,
        table: None,
        image: None,
    })
}

fn parse_tx_para(p: &XmlNode, theme: &HashMap<String, Color>, is_title: bool) -> TextPara {
    let mut tp = TextPara::default();
    if let Some(ppr) = p.child("pPr") {
        tp.align = match ppr.attr("algn") {
            Some("ctr") => Align::Center,
            Some("r") => Align::Right,
            _ => Align::Left,
        };
        if let Some(lvl) = ppr.attr("lvl").and_then(|s| s.parse::<f32>().ok()) {
            tp.indent = lvl * 18.0;
        }
        if let Some(bc) = ppr.child("buChar").and_then(|b| b.attr("char")) {
            tp.bullet = Some(bc.to_string());
        }
    }

    for ch in p.elem_children() {
        match ch.local_name() {
            "r" => {
                let mut style = RunStyle {
                    bold: is_title,
                    size: if is_title { 30.0 } else { 18.0 },
                    ..Default::default()
                };
                if let Some(rpr) = ch.child("rPr") {
                    if let Some(b) = rpr.attr("b") {
                        style.bold = b == "1" || b == "true";
                    }
                    if let Some(i) = rpr.attr("i") {
                        style.italic = i == "1" || i == "true";
                    }
                    if let Some(u) = rpr.attr("u") {
                        style.underline = u != "none";
                    }
                    if let Some(sz) = rpr.attr("sz").and_then(|v| v.parse::<f32>().ok()) {
                        style.size = sz / 100.0;
                    }
                    if let Some(sf) = rpr.child("solidFill") {
                        style.color = resolve_color(sf, theme);
                    }
                }
                if let Some(t) = ch.child("t") {
                    let txt = t.text_content();
                    if !txt.is_empty() {
                        tp.runs.push(Run { text: txt, style });
                    }
                }
            }
            "br" => {
                tp.runs.push(Run::plain("\n"));
            }
            "fld" => {
                if let Some(t) = ch.child("t") {
                    let txt = t.text_content();
                    if !txt.is_empty() {
                        tp.runs.push(Run::plain(txt));
                    }
                }
            }
            _ => {}
        }
    }
    tp
}

fn parse_pic(pic: &XmlNode, rels: &HashMap<String, String>, zip: &ZipArchive, ox: f32, oy: f32) -> Option<SlideShape> {
    let (x, y, w, h) = parse_xfrm(pic.child("spPr").and_then(|s| s.child("xfrm")), ox, oy);
    let rid = pic.child("blipFill").and_then(|b| b.child("blip")).and_then(|bl| bl.attr("embed"))?;
    let target = rels.get(rid)?;
    let path = normalize_ppt_target(target);
    let img = zip.read_by_name(&path).and_then(|b| decode_image(&b));
    Some(SlideShape {
        x, y, w, h,
        kind: ShapeKind::Image,
        fill: None,
        stroke: Some(Color::hex(0xD1D5DB)),
        stroke_w: 1.0,
        paras: Vec::new(),
        table: None,
        image: img,
    })
}

fn parse_graphic_frame(gf: &XmlNode, theme: &HashMap<String, Color>, ox: f32, oy: f32) -> Option<SlideShape> {
    let (x, y, w, h) = parse_xfrm(gf.child("xfrm"), ox, oy);
    let tbl = gf.find_descendant("tbl")?;
    let mut rows = Vec::new();
    for (ri, tr) in tbl.children_named("tr").enumerate() {
        let mut row = Vec::new();
        for tc in tr.children_named("tc") {
            let mut paras = Vec::new();
            if let Some(tx) = tc.child("txBody") {
                for p in tx.children_named("p") {
                    let tp = parse_tx_para(p, theme, false);
                    if !tp.runs.is_empty() {
                        paras.push(tp);
                    }
                }
            }
            let bg = tc.child("tcPr").and_then(|pr| pr.child("solidFill")).and_then(|f| resolve_color(f, theme));
            row.push(TableCell { paras, bg, is_header: ri == 0, colspan: 1 });
        }
        if !row.is_empty() { rows.push(row); }
    }
    Some(SlideShape {
        x, y, w, h,
        kind: ShapeKind::Table,
        fill: None,
        stroke: Some(Color::hex(0xCBD5E1)),
        stroke_w: 0.75,
        paras: Vec::new(),
        table: Some(rows),
        image: None,
    })
}

fn extract_notes_text(root: &XmlNode) -> String {
    let mut lines = Vec::new();
    if let Some(sp_tree) = root.find_descendant("spTree") {
        for sp in sp_tree.children_named("sp") {
            let is_body = sp
                .child("nvSpPr")
                .and_then(|nv| nv.find_descendant("ph"))
                .and_then(|ph| ph.attr("type"))
                .map(|t| t == "body")
                .unwrap_or(false);
            if !is_body { continue; }
            if let Some(tx) = sp.child("txBody") {
                for p in tx.children_named("p") {
                    let t = p.text_content();
                    let trimmed = t.trim();
                    if !trimmed.is_empty() {
                        lines.push(trimmed.to_string());
                    }
                }
            }
        }
    }
    lines.join("\n")
}
