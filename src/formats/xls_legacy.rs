use crate::formats::cfb::{parse_summary_info, Cfb};
use crate::formats::doc_legacy::cp1252_to_char;
use crate::model::*;

fn ru16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}
fn ru32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}
fn rf64(b: &[u8], off: usize) -> f64 {
    f64::from_le_bytes([
        b[off], b[off + 1], b[off + 2], b[off + 3],
        b[off + 4], b[off + 5], b[off + 6], b[off + 7],
    ])
}

/// Legacy Excel 97–2003 (.xls) BIFF8 parser inside OLE2 CFB.
pub fn parse_xls_legacy(data: &[u8]) -> Result<(Workbook, DocMeta), String> {
    let cfb = Cfb::open(data)?;
    let mut meta = DocMeta::default();
    if let Some(si) = cfb.read_by_name("\x05SummaryInformation") {
        let (t, s, a) = parse_summary_info(&si);
        meta.title = t;
        meta.subject = s;
        meta.author = a;
    }

    let book = cfb
        .read_by_name("Workbook")
        .or_else(|| cfb.read_by_name("Book"))
        .ok_or_else(|| "missing Workbook stream in .xls file".to_string())?;

    let mut sheet_defs: Vec<(String, usize)> = Vec::new();
    let mut sst: Vec<String> = Vec::new();

    // First pass: collect BoundSheet8 and SST (+ CONTINUE records)
    let mut pos = 0;
    while pos + 4 <= book.len() {
        let rec_type = ru16(&book, pos);
        let rec_len = ru16(&book, pos + 2) as usize;
        let rec_start = pos + 4;
        let rec_end = (rec_start + rec_len).min(book.len());
        let payload = &book[rec_start..rec_end];

        match rec_type {
            0x0085 if payload.len() >= 8 => {
                // BoundSheet8
                let bof_off = ru32(payload, 0) as usize;
                let name = read_short_unicode_str(payload, 6);
                sheet_defs.push((if name.is_empty() { format!("Sheet{}", sheet_defs.len() + 1) } else { name }, bof_off));
            }
            0x00FC => {
                // SST — stitch any immediately following CONTINUE (0x003C) records
                let mut chunks: Vec<&[u8]> = vec![payload];
                let mut next = rec_end;
                while next + 4 <= book.len() && ru16(&book, next) == 0x003C {
                    let clen = ru16(&book, next + 2) as usize;
                    let cend = (next + 4 + clen).min(book.len());
                    chunks.push(&book[next + 4..cend]);
                    next = cend;
                }
                sst = parse_biff8_sst(&chunks);
                pos = next;
                continue;
            }
            _ => {}
        }
        pos = rec_end;
    }

    let mut sheets = Vec::new();
    if sheet_defs.is_empty() {
        sheets.push(parse_biff8_sheet("Sheet1", &book, 0, &sst));
    } else {
        for (name, off) in sheet_defs {
            sheets.push(parse_biff8_sheet(&name, &book, off, &sst));
        }
    }

    Ok((Workbook { sheets }, meta))
}

fn parse_biff8_sheet(name: &str, book: &[u8], start_off: usize, sst: &[String]) -> Sheet {
    let mut sheet = Sheet { name: name.to_string(), ..Default::default() };
    let mut pos = start_off;
    let mut seen_bof = false;
    let mut max_cols = 0usize;

    while pos + 4 <= book.len() {
        let rec_type = ru16(book, pos);
        let rec_len = ru16(book, pos + 2) as usize;
        let rs = pos + 4;
        let re = (rs + rec_len).min(book.len());
        let p = &book[rs..re];

        match rec_type {
            0x0809 => {
                if seen_bof { break; }
                seen_bof = true;
            }
            0x000A => break, // EOF
            0x00FD if p.len() >= 10 => {
                // LABELSST
                let r = ru16(p, 0) as usize;
                let c = ru16(p, 2) as usize;
                let idx = ru32(p, 6) as usize;
                let s = sst.get(idx).cloned().unwrap_or_default();
                set_cell(&mut sheet, r, c, Cell { display: s, kind: CellKind::Text, ..Default::default() });
                max_cols = max_cols.max(c + 1);
            }
            0x0204 if p.len() >= 8 => {
                // LABEL
                let r = ru16(p, 0) as usize;
                let c = ru16(p, 2) as usize;
                let s = read_unicode_str16(p, 6);
                set_cell(&mut sheet, r, c, Cell { display: s, kind: CellKind::Text, ..Default::default() });
                max_cols = max_cols.max(c + 1);
            }
            0x0203 if p.len() >= 14 => {
                // NUMBER
                let r = ru16(p, 0) as usize;
                let c = ru16(p, 2) as usize;
                let val = rf64(p, 6);
                set_cell(&mut sheet, r, c, num_cell(val));
                max_cols = max_cols.max(c + 1);
            }
            0x027E if p.len() >= 10 => {
                // RK
                let r = ru16(p, 0) as usize;
                let c = ru16(p, 2) as usize;
                let val = decode_rk(ru32(p, 6));
                set_cell(&mut sheet, r, c, num_cell(val));
                max_cols = max_cols.max(c + 1);
            }
            0x00BD if p.len() >= 10 => {
                // MULRK
                let r = ru16(p, 0) as usize;
                let c_first = ru16(p, 2) as usize;
                let count = (p.len().saturating_sub(6)) / 6;
                for i in 0..count {
                    let rk = ru32(p, 4 + i * 6 + 2);
                    set_cell(&mut sheet, r, c_first + i, num_cell(decode_rk(rk)));
                    max_cols = max_cols.max(c_first + i + 1);
                }
            }
            0x0205 if p.len() >= 8 => {
                // BOOLERR
                let r = ru16(p, 0) as usize;
                let c = ru16(p, 2) as usize;
                let val = p[6];
                let is_err = p[7] != 0;
                let (display, kind) = if is_err {
                    ("#ERR".to_string(), CellKind::Error)
                } else {
                    (if val != 0 { "TRUE" } else { "FALSE" }.to_string(), CellKind::Bool)
                };
                set_cell(&mut sheet, r, c, Cell { display, kind, ..Default::default() });
                max_cols = max_cols.max(c + 1);
            }
            0x0006 if p.len() >= 14 => {
                // FORMULA (cached value)
                let r = ru16(p, 0) as usize;
                let c = ru16(p, 2) as usize;
                if p[12] == 0xFF && p[13] == 0xFF {
                    if p[6] == 1 {
                        set_cell(&mut sheet, r, c, Cell {
                            display: if p[8] != 0 { "TRUE" } else { "FALSE" }.to_string(),
                            kind: CellKind::Bool,
                            ..Default::default()
                        });
                    }
                } else {
                    set_cell(&mut sheet, r, c, num_cell(rf64(p, 6)));
                }
                max_cols = max_cols.max(c + 1);
            }
            _ => {}
        }
        pos = re;
    }

    sheet.max_cols = max_cols;
    sheet.col_widths = vec![108.0; max_cols.max(1)];
    sheet
}

fn num_cell(v: f64) -> Cell {
    let display = if v.fract() == 0.0 && v.abs() < 1e14 {
        format!("{}", v as i64)
    } else {
        format!("{:.4}", v).trim_end_matches('0').trim_end_matches('.').to_string()
    };
    Cell {
        display,
        kind: CellKind::Number,
        style: CellStyle { align: Align::Right, ..Default::default() },
        formula: None,
    }
}

fn decode_rk(rk: u32) -> f64 {
    let div100 = (rk & 0x01) != 0;
    let is_int = (rk & 0x02) != 0;
    let mut v = if is_int {
        ((rk as i32) >> 2) as f64
    } else {
        let bits = ((rk & 0xFFFFFFFC) as u64) << 32;
        f64::from_bits(bits)
    };
    if div100 { v /= 100.0; }
    v
}

fn set_cell(sheet: &mut Sheet, r: usize, c: usize, cell: Cell) {
    if r > 200_000 || c > 512 { return; }
    if sheet.rows.len() <= r {
        sheet.rows.resize_with(r + 1, Vec::new);
    }
    let row = &mut sheet.rows[r];
    if row.len() <= c {
        row.resize_with(c + 1, Cell::default);
    }
    row[c] = cell;
}

fn read_short_unicode_str(b: &[u8], off: usize) -> String {
    if off + 2 > b.len() { return String::new(); }
    let cch = b[off] as usize;
    let flags = b[off + 1];
    let high = (flags & 0x01) != 0;
    let s = off + 2;
    if high {
        let end = (s + cch * 2).min(b.len());
        let u16s: Vec<u16> = b[s..end].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u16s)
    } else {
        let end = (s + cch).min(b.len());
        b[s..end].iter().map(|&ch| cp1252_to_char(ch)).collect()
    }
}

fn read_unicode_str16(b: &[u8], off: usize) -> String {
    if off + 3 > b.len() { return String::new(); }
    let cch = ru16(b, off) as usize;
    let high = (b[off + 2] & 0x01) != 0;
    let s = off + 3;
    if high {
        let end = (s + cch * 2).min(b.len());
        let u16s: Vec<u16> = b[s..end].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u16s)
    } else {
        let end = (s + cch).min(b.len());
        b[s..end].iter().map(|&ch| cp1252_to_char(ch)).collect()
    }
}

fn parse_biff8_sst(chunks: &[&[u8]]) -> Vec<String> {
    let mut out = Vec::new();
    let Some(first) = chunks.first() else { return out };
    if first.len() < 8 { return out; }
    let cst_unique = ru32(first, 4) as usize;
    let mut ci = 0usize;
    let mut pos = 8usize;

    let read_byte = |ci: &mut usize, pos: &mut usize| -> Option<u8> {
        while *ci < chunks.len() && *pos >= chunks[*ci].len() {
            *ci += 1;
            *pos = 0;
        }
        if *ci >= chunks.len() { return None; }
        let b = chunks[*ci][*pos];
        *pos += 1;
        Some(b)
    };

    for _ in 0..cst_unique.min(100_000) {
        let (Some(lo), Some(hi)) = (read_byte(&mut ci, &mut pos), read_byte(&mut ci, &mut pos)) else { break };
        let mut cch = u16::from_le_bytes([lo, hi]) as usize;
        let Some(flags) = read_byte(&mut ci, &mut pos) else { break };
        let mut high = (flags & 0x01) != 0;
        let has_ext = (flags & 0x04) != 0;
        let has_rich = (flags & 0x08) != 0;
        let rich_runs = if has_rich {
            match (read_byte(&mut ci, &mut pos), read_byte(&mut ci, &mut pos)) {
                (Some(a), Some(b)) => u16::from_le_bytes([a, b]) as usize,
                _ => 0,
            }
        } else { 0 };
        let ext_size = if has_ext {
            let mut b = [0u8; 4];
            for item in &mut b { *item = read_byte(&mut ci, &mut pos).unwrap_or(0); }
            u32::from_le_bytes(b) as usize
        } else { 0 };

        let mut s = String::new();
        while cch > 0 {
            if ci >= chunks.len() { break; }
            if pos >= chunks[ci].len() {
                ci += 1;
                pos = 0;
                if ci >= chunks.len() { break; }
                // CONTINUE record starts with a 1-byte compression flag
                high = (chunks[ci][0] & 0x01) != 0;
                pos = 1;
                continue;
            }
            if high {
                if pos + 2 <= chunks[ci].len() {
                    let u = u16::from_le_bytes([chunks[ci][pos], chunks[ci][pos + 1]]);
                    if let Some(ch) = char::from_u32(u as u32) { s.push(ch); }
                    pos += 2;
                    cch -= 1;
                } else {
                    pos = chunks[ci].len();
                }
            } else {
                s.push(cp1252_to_char(chunks[ci][pos]));
                pos += 1;
                cch -= 1;
            }
        }
        let skip = rich_runs * 4 + ext_size;
        for _ in 0..skip {
            if read_byte(&mut ci, &mut pos).is_none() { break; }
        }
        out.push(s);
    }
    out
}
