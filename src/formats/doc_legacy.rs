use crate::formats::cfb::{parse_summary_info, Cfb};
use crate::model::*;

fn ru16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}
fn ru32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

/// Parse legacy Microsoft Word 97–2003 (.doc) binary format via OLE2 CFB + FIB + Piece Table.
pub fn parse_doc_legacy(data: &[u8]) -> Result<(RichDoc, DocMeta), String> {
    let cfb = Cfb::open(data)?;
    let mut meta = DocMeta::default();
    if let Some(si) = cfb.read_by_name("\x05SummaryInformation") {
        let (t, s, a) = parse_summary_info(&si);
        meta.title = t;
        meta.subject = s;
        meta.author = a;
    }

    let word_doc = cfb
        .read_by_name("WordDocument")
        .ok_or_else(|| "missing WordDocument stream in .doc file".to_string())?;
    if word_doc.len() < 512 {
        return Err("WordDocument stream truncated".to_string());
    }

    let flags = ru16(&word_doc, 0x000A);
    let table_name = if (flags & 0x0200) != 0 { "1Table" } else { "0Table" };
    let table_stream = cfb.read_by_name(table_name).or_else(|| cfb.read_by_name("1Table")).or_else(|| cfb.read_by_name("0Table"));

    let mut full_text = String::new();

    // Try FIB Clx piece table (MS-DOC 2.8.35)
    if let Some(tbl) = &table_stream {
        if word_doc.len() > 0x01AA {
            let fc_clx = ru32(&word_doc, 0x01A2) as usize;
            let lcb_clx = ru32(&word_doc, 0x01A6) as usize;
            if lcb_clx > 0 && fc_clx + lcb_clx <= tbl.len() {
                full_text = extract_from_clx(&word_doc, &tbl[fc_clx..fc_clx + lcb_clx]);
            }
        }
    }

    // Fallback: simple UTF-16LE / CP1252 text extraction starting at ccpText / 0x0400
    if full_text.trim().is_empty() {
        let start = if word_doc.len() > 0x0800 { 0x0800 } else { 0 };
        full_text = extract_fallback_text(&word_doc[start..]);
    }

    let doc = text_to_rich_doc(&full_text, &mut meta);
    Ok((doc, meta))
}

fn extract_from_clx(word_doc: &[u8], clx: &[u8]) -> String {
    let mut pos = 0;
    // Skip any Prc (clxt == 0x01) records
    while pos < clx.len() && clx[pos] == 0x01 {
        if pos + 3 > clx.len() { return String::new(); }
        let cb = ru16(clx, pos + 1) as usize;
        pos += 3 + cb;
    }
    if pos + 5 > clx.len() || clx[pos] != 0x02 {
        return String::new();
    }
    let lcb = ru32(clx, pos + 1) as usize;
    let plc = &clx[pos + 5..(pos + 5 + lcb).min(clx.len())];
    if plc.len() < 16 {
        return String::new();
    }
    // PlcPcd: (n+1) * 4-byte CPs + n * 8-byte Pcds => lcb = 12*n + 4
    let n = (plc.len() - 4) / 12;
    let cps_end = (n + 1) * 4;
    let mut out = String::new();

    for i in 0..n {
        let cp_start = ru32(plc, i * 4);
        let cp_end = ru32(plc, (i + 1) * 4);
        if cp_end <= cp_start { continue; }
        let char_count = (cp_end - cp_start) as usize;
        let pcd_off = cps_end + i * 8;
        if pcd_off + 8 > plc.len() { break; }
        let fc_raw = ru32(plc, pcd_off + 2);
        let is_compressed = (fc_raw & 0x40000000) != 0;
        let fc_val = fc_raw & 0x3FFFFFFF;

        if is_compressed {
            let start = (fc_val / 2) as usize;
            let end = (start + char_count).min(word_doc.len());
            if start < word_doc.len() {
                for &b in &word_doc[start..end] {
                    out.push(cp1252_to_char(b));
                }
            }
        } else {
            let start = fc_val as usize;
            let end = (start + char_count * 2).min(word_doc.len());
            if start < word_doc.len() {
                let u16s: Vec<u16> = word_doc[start..end]
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                out.push_str(&String::from_utf16_lossy(&u16s));
            }
        }
    }
    out
}

fn extract_fallback_text(bytes: &[u8]) -> String {
    let mut best = String::new();
    let mut cur = String::new();
    for &b in bytes {
        if b == b'\r' || b == b'\n' || b == b'\t' || (0x20..=0x7E).contains(&b) {
            cur.push(if b == b'\r' { '\n' } else { b as char });
        } else {
            if cur.trim().len() >= 12 {
                best.push_str(cur.trim());
                best.push('\n');
            }
            cur.clear();
        }
    }
    if cur.trim().len() >= 12 {
        best.push_str(cur.trim());
    }
    best
}

pub fn cp1252_to_char(b: u8) -> char {
    match b {
        0x80 => '\u{20AC}', 0x82 => '\u{201A}', 0x83 => '\u{0192}', 0x84 => '\u{201E}',
        0x85 => '\u{2026}', 0x86 => '\u{2020}', 0x87 => '\u{2021}', 0x88 => '\u{02C6}',
        0x89 => '\u{2030}', 0x8A => '\u{0160}', 0x8B => '\u{2039}', 0x8C => '\u{0152}',
        0x8E => '\u{017D}', 0x91 => '\u{2018}', 0x92 => '\u{2019}', 0x93 => '\u{201C}',
        0x94 => '\u{201D}', 0x95 => '\u{2022}', 0x96 => '\u{2013}', 0x97 => '\u{2014}',
        0x98 => '\u{02DC}', 0x99 => '\u{2122}', 0x9A => '\u{0161}', 0x9B => '\u{203A}',
        0x9C => '\u{0153}', 0x9E => '\u{017E}', 0x9F => '\u{0178}',
        _ => b as char,
    }
}

fn text_to_rich_doc(raw: &str, meta: &mut DocMeta) -> RichDoc {
    let mut doc = RichDoc::default();
    let cleaned = raw
        .replace('\r', "\n")
        .replace('\x07', "\t") // Word table cell terminator
        .replace('\x0C', "\n\x0C\n");

    let mut first = true;
    for line in cleaned.split('\n') {
        if line == "\x0C" {
            doc.blocks.push(Block::PageBreak);
            continue;
        }
        let filtered: String = line.chars().filter(|&c| c == '\t' || !c.is_control()).collect();
        let t = filtered.trim();
        if t.is_empty() {
            continue;
        }
        if first && t.len() <= 90 {
            doc.outline.push(OutlineItem { level: 1, title: t.to_string(), target: doc.blocks.len() });
            doc.blocks.push(Block::Heading {
                level: 1,
                runs: vec![Run::plain(t)],
                align: Align::Left,
            });
            if meta.title.is_none() {
                meta.title = Some(t.to_string());
            }
        } else if t.contains('\t') {
            let cells: Vec<TableCell> = t
                .split('\t')
                .map(|c| TableCell {
                    paras: vec![TextPara { runs: vec![Run::plain(c.trim())], ..Default::default() }],
                    bg: None,
                    is_header: false,
                    colspan: 1,
                })
                .collect();
            doc.blocks.push(Block::Table { rows: vec![cells], col_widths: Vec::new() });
        } else {
            doc.blocks.push(Block::Paragraph {
                runs: vec![Run::plain(t)],
                align: Align::Left,
                indent: 0.0,
            });
        }
        first = false;
    }
    doc.page_count_hint = Some((rich_word_count(&doc.blocks) + 349) / 350).map(|v| v.max(1));
    doc
}
