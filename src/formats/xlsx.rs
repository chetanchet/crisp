use crate::formats::docx::{parse_core_props, parse_rels};
use crate::formats::xml::parse_xml;
use crate::formats::zip::ZipArchive;
use crate::model::*;
use std::collections::HashMap;

pub fn parse_xlsx(data: &[u8]) -> Result<(Workbook, DocMeta), String> {
    let zip = ZipArchive::open(data)?;
    let meta = parse_core_props(&zip);

    let shared_strings = parse_shared_strings(&zip);
    let styles = parse_styles(&zip);
    let rels = parse_rels(&zip, "xl/_rels/workbook.xml.rels");

    let wb_xml = zip
        .read_text("xl/workbook.xml")
        .ok_or_else(|| "missing xl/workbook.xml".to_string())?;
    let wb_root = parse_xml(&wb_xml).ok_or_else(|| "invalid xl/workbook.xml".to_string())?;

    let mut sheets = Vec::new();
    if let Some(sheets_node) = wb_root.find_descendant("sheets") {
        for (idx, sh) in sheets_node.children_named("sheet").enumerate() {
            let name = sh.attr("name").unwrap_or("Sheet").to_string();
            let rid = sh.attr("id").unwrap_or("");
            let target = rels
                .get(rid)
                .cloned()
                .unwrap_or_else(|| format!("worksheets/sheet{}.xml", idx + 1));
            let path = if target.starts_with('/') {
                target.trim_start_matches('/').to_string()
            } else if target.starts_with("xl/") {
                target
            } else {
                format!("xl/{}", target.trim_start_matches("./"))
            };
            if let Some(sxml) = zip.read_text(&path) {
                if let Some(sroot) = parse_xml(&sxml) {
                    sheets.push(parse_worksheet(&name, &sroot, &shared_strings, &styles));
                }
            }
        }
    }

    if sheets.is_empty() {
        // Fallback: load any xl/worksheets/sheet*.xml
        let mut names = zip.names_with_prefix("xl/worksheets/sheet");
        names.sort();
        for (i, p) in names.into_iter().enumerate() {
            if let Some(sxml) = zip.read_text(p) {
                if let Some(sroot) = parse_xml(&sxml) {
                    sheets.push(parse_worksheet(&format!("Sheet{}", i + 1), &sroot, &shared_strings, &styles));
                }
            }
        }
    }

    Ok((Workbook { sheets }, meta))
}

fn parse_shared_strings(zip: &ZipArchive) -> Vec<String> {
    let mut out = Vec::new();
    let Some(xml) = zip.read_text("xl/sharedStrings.xml") else { return out };
    let Some(root) = parse_xml(&xml) else { return out };
    for si in root.children_named("si") {
        let mut text = String::new();
        for c in si.elem_children() {
            if c.is("t") {
                text.push_str(&c.text_content());
            } else if c.is("r") {
                if let Some(t) = c.child("t") {
                    text.push_str(&t.text_content());
                }
            }
        }
        out.push(text);
    }
    out
}

#[derive(Default)]
struct XlsxStyles {
    num_fmts: HashMap<u32, String>,
    fonts: Vec<(bool, bool, Option<Color>)>,
    fills: Vec<Option<Color>>,
    xfs: Vec<(u32, usize, usize, Align)>, // (numFmtId, fontId, fillId, align)
}

fn parse_styles(zip: &ZipArchive) -> XlsxStyles {
    let mut st = XlsxStyles::default();
    let Some(xml) = zip.read_text("xl/styles.xml") else { return st };
    let Some(root) = parse_xml(&xml) else { return st };

    if let Some(nf) = root.child("numFmts") {
        for n in nf.children_named("numFmt") {
            if let (Some(id), Some(code)) = (n.attr("numFmtId").and_then(|s| s.parse::<u32>().ok()), n.attr("formatCode")) {
                st.num_fmts.insert(id, code.to_string());
            }
        }
    }

    if let Some(fonts) = root.child("fonts") {
        for f in fonts.children_named("font") {
            let bold = f.child("b").is_some();
            let italic = f.child("i").is_some();
            let color = f.child("color").and_then(|c| c.attr("rgb")).and_then(parse_argb);
            st.fonts.push((bold, italic, color));
        }
    }

    if let Some(fills) = root.child("fills") {
        for fl in fills.children_named("fill") {
            let bg = fl
                .child("patternFill")
                .filter(|pf| pf.attr("patternType").map(|p| p != "none").unwrap_or(false))
                .and_then(|pf| pf.child("fgColor"))
                .and_then(|c| c.attr("rgb"))
                .and_then(parse_argb);
            st.fills.push(bg);
        }
    }

    if let Some(xfs) = root.child("cellXfs") {
        for xf in xfs.children_named("xf") {
            let num_fmt_id = xf.attr("numFmtId").and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            let font_id = xf.attr("fontId").and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
            let fill_id = xf.attr("fillId").and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
            let align = match xf.child("alignment").and_then(|a| a.attr("horizontal")) {
                Some("center") => Align::Center,
                Some("right") => Align::Right,
                _ => Align::Left,
            };
            st.xfs.push((num_fmt_id, font_id, fill_id, align));
        }
    }
    st
}

fn parse_argb(s: &str) -> Option<Color> {
    if s.len() == 8 {
        Color::from_hex_str(&s[2..])
    } else {
        Color::from_hex_str(s)
    }
}

fn parse_worksheet(name: &str, root: &crate::formats::xml::XmlNode, sst: &[String], styles: &XlsxStyles) -> Sheet {
    let mut sheet = Sheet { name: name.to_string(), ..Default::default() };

    // Frozen rows from sheetViews/pane
    if let Some(pane) = root.find_descendant("pane") {
        if let Some(ys) = pane.attr("ySplit").and_then(|s| s.parse::<usize>().ok()) {
            sheet.frozen_rows = ys;
        }
    }

    // Column widths
    if let Some(cols) = root.child("cols") {
        for col in cols.children_named("col") {
            let min = col.attr("min").and_then(|s| s.parse::<usize>().ok()).unwrap_or(1);
            let max = col.attr("max").and_then(|s| s.parse::<usize>().ok()).unwrap_or(min);
            let width_chars = col.attr("width").and_then(|s| s.parse::<f32>().ok()).unwrap_or(12.0);
            let px = (width_chars * 7.5 + 14.0).clamp(48.0, 380.0);
            let cap_max = max.min(256);
            if sheet.col_widths.len() < cap_max {
                sheet.col_widths.resize(cap_max, 110.0);
            }
            for c in (min.saturating_sub(1))..cap_max {
                sheet.col_widths[c] = px;
            }
        }
    }

    // Merged cells
    if let Some(mc) = root.child("mergeCells") {
        for m in mc.children_named("mergeCell") {
            if let Some(rf) = m.attr("ref") {
                if let Some((a, b)) = rf.split_once(':') {
                    let (r1, c1) = parse_cell_ref(a);
                    let (r2, c2) = parse_cell_ref(b);
                    sheet.merged.push((r1, c1, r2, c2));
                }
            }
        }
    }

    let mut max_cols = 0usize;
    let Some(sdata) = root.child("sheetData") else { return sheet };

    for (ri_fallback, row_node) in sdata.children_named("row").enumerate() {
        let r_idx = row_node
            .attr("r")
            .and_then(|s| s.parse::<usize>().ok())
            .map(|v| v.saturating_sub(1))
            .unwrap_or(ri_fallback);
        if r_idx > 200_000 { break; }
        while sheet.rows.len() < r_idx {
            sheet.rows.push(Vec::new());
        }
        let mut row: Vec<Cell> = Vec::new();
        for (ci_fallback, cnode) in row_node.children_named("c").enumerate() {
            let col_idx = cnode
                .attr("r")
                .map(|r| parse_cell_ref(r).1)
                .unwrap_or(ci_fallback);
            if col_idx > 512 { continue; }
            while row.len() < col_idx {
                row.push(Cell::default());
            }

            let t = cnode.attr("t").unwrap_or("");
            let style_idx = cnode.attr("s").and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
            let formula = cnode.child("f").map(|f| format!("={}", f.text_content()));
            let raw_v = cnode.child("v").map(|v| v.text_content()).unwrap_or_default();

            let mut cstyle = CellStyle::default();
            let mut num_fmt_id = 0u32;
            let mut num_fmt_code: Option<&str> = None;
            if let Some(&(nf, fi, fli, al)) = styles.xfs.get(style_idx) {
                num_fmt_id = nf;
                num_fmt_code = styles.num_fmts.get(&nf).map(|s| s.as_str());
                cstyle.align = al;
                if let Some(&(b, it, fg)) = styles.fonts.get(fi) {
                    cstyle.bold = b;
                    cstyle.italic = it;
                    cstyle.fg = fg;
                }
                if let Some(&bg) = styles.fills.get(fli) {
                    cstyle.bg = bg;
                }
            }

            let (display, kind) = match t {
                "s" => {
                    let idx = raw_v.trim().parse::<usize>().unwrap_or(usize::MAX);
                    (sst.get(idx).cloned().unwrap_or_default(), CellKind::Text)
                }
                "inlineStr" => {
                    let s = cnode.child("is").map(|n| n.text_content()).unwrap_or_default();
                    (s, CellKind::Text)
                }
                "str" => (raw_v, CellKind::Text),
                "b" => (if raw_v.trim() == "1" { "TRUE" } else { "FALSE" }.to_string(), CellKind::Bool),
                "e" => (raw_v, CellKind::Error),
                _ => {
                    if raw_v.is_empty() {
                        (String::new(), CellKind::Empty)
                    } else if let Ok(num) = raw_v.trim().parse::<f64>() {
                        if cstyle.align == Align::Left {
                            cstyle.align = Align::Right;
                        }
                        if is_date_format(num_fmt_id, num_fmt_code) {
                            (format_excel_date(num), CellKind::Date)
                        } else {
                            (format_number(num, num_fmt_id, num_fmt_code), CellKind::Number)
                        }
                    } else {
                        (raw_v, CellKind::Text)
                    }
                }
            };

            row.push(Cell { display, formula, kind, style: cstyle });
        }
        max_cols = max_cols.max(row.len());
        sheet.rows.push(row);
    }

    sheet.max_cols = max_cols;
    // Auto-size columns that lack explicit width
    if sheet.col_widths.len() < max_cols {
        sheet.col_widths.resize(max_cols, 92.0);
    }
    let sample_rows = sheet.rows.len().min(60);
    for c in 0..max_cols.min(64) {
        let mut max_len = 4usize;
        for r in 0..sample_rows {
            if let Some(cell) = sheet.rows[r].get(c) {
                let l = cell.display.chars().count().min(36);
                if l > max_len { max_len = l; }
            }
        }
        let est = (max_len as f32 * 7.6 + 22.0).clamp(64.0, 260.0);
        if est > sheet.col_widths[c] {
            sheet.col_widths[c] = est;
        }
    }

    sheet
}

pub fn parse_cell_ref(s: &str) -> (usize, usize) {
    let mut col = 0usize;
    let mut row = 0usize;
    for b in s.bytes() {
        if b.is_ascii_alphabetic() {
            col = col * 26 + ((b.to_ascii_uppercase() - b'A') as usize + 1);
        } else if b.is_ascii_digit() {
            row = row * 10 + (b - b'0') as usize;
        }
    }
    (row.saturating_sub(1), col.saturating_sub(1))
}

fn is_date_format(id: u32, code: Option<&str>) -> bool {
    if matches!(id, 14..=22 | 45..=47) {
        return true;
    }
    if let Some(c) = code {
        let cl = c.to_ascii_lowercase();
        let has_d = cl.contains("yy") || cl.contains("dd") || cl.contains("mm");
        let no_num = !cl.contains('#') && !cl.contains('0');
        return has_d && no_num;
    }
    false
}

pub fn format_excel_date(serial: f64) -> String {
    let mut days = serial.floor() as i64;
    if days >= 60 { days -= 1; } // Excel 1900 leap year bug
    // Days since 1900-01-01 -> Howard Hinnant civil_from_days (1970-01-01 = day 25568)
    let z = days - 25568 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

fn format_number(n: f64, id: u32, code: Option<&str>) -> String {
    if matches!(id, 9 | 10) || code.map(|c| c.contains('%')).unwrap_or(false) {
        return format!("{:.1}%", n * 100.0);
    }
    let currency = code.map(|c| c.contains('$')).unwrap_or(false) || matches!(id, 5..=8 | 37..=40);
    if n.fract() == 0.0 && n.abs() < 1e14 {
        let s = format_int_commas(n as i64, id == 3 || id == 4 || currency || code.map(|c| c.contains(',')).unwrap_or(false));
        if currency { format!("${}", s) } else { s }
    } else if currency {
        format!("${:.2}", n)
    } else {
        let s = format!("{:.4}", n);
        let s = s.trim_end_matches('0').trim_end_matches('.');
        s.to_string()
    }
}

fn format_int_commas(n: i64, commas: bool) -> String {
    if !commas { return n.to_string(); }
    let neg = n < 0;
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 { out.push(','); }
        out.push(ch);
    }
    if neg { out.push('-'); }
    out.chars().rev().collect()
}
