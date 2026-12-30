use crate::formats::zip::inflate_zlib;
use crate::model::*;
use std::collections::HashMap;

/// Pure-Rust PDF 1.0–2.0 parser & content-stream renderer.
/// Supports xref tables, xref streams (PDF 1.5+), ObjStm, FlateDecode + PNG predictors,
/// ASCIIHexDecode, ASCII85Decode, WinAnsi/MacRoman/ToUnicode CMap, vector rects/lines/paths,
/// and positioned text rendering.

#[allow(dead_code)]
#[derive(Clone, Debug)]
enum Obj {
    Null,
    Bool(bool),
    Int(i64),
    Num(f64),
    Name(String),
    Str(Vec<u8>),
    Array(Vec<Obj>),
    Dict(Vec<(String, Obj)>),
    Stream { dict: Vec<(String, Obj)>, data: Vec<u8> },
    Ref(u32, u16),
}

impl Obj {
    fn as_i64(&self) -> Option<i64> {
        match self { Obj::Int(v) => Some(*v), Obj::Num(v) => Some(*v as i64), _ => None }
    }
    fn as_f64(&self) -> Option<f64> {
        match self { Obj::Num(v) => Some(*v), Obj::Int(v) => Some(*v as f64), _ => None }
    }
    fn as_name(&self) -> Option<&str> {
        match self { Obj::Name(s) => Some(s.as_str()), _ => None }
    }
    fn as_array(&self) -> Option<&[Obj]> {
        match self { Obj::Array(a) => Some(a.as_slice()), _ => None }
    }
    fn dict(&self) -> Option<&[(String, Obj)]> {
        match self {
            Obj::Dict(d) => Some(d.as_slice()),
            Obj::Stream { dict, .. } => Some(dict.as_slice()),
            _ => None,
        }
    }
    fn get(&self, key: &str) -> Option<&Obj> {
        self.dict()?.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

struct PdfReader<'a> {
    data: &'a [u8],
    offsets: HashMap<u32, usize>,
    obj_stms: HashMap<u32, (u32, usize)>, // obj_num -> (stream_obj_num, index)
    cache: HashMap<u32, Obj>,
    trailer: Vec<(String, Obj)>,
}

pub fn parse_pdf(data: &[u8]) -> Result<(PdfDoc, DocMeta), String> {
    let header_end = data.len().min(1024);
    let header_str = String::from_utf8_lossy(&data[..header_end]);
    let version = if let Some(idx) = header_str.find("%PDF-") {
        header_str[idx + 5..].lines().next().unwrap_or("1.7").chars().take(4).collect()
    } else {
        return Err("missing %PDF- header".to_string());
    };

    let mut reader = PdfReader {
        data,
        offsets: HashMap::new(),
        obj_stms: HashMap::new(),
        cache: HashMap::new(),
        trailer: Vec::new(),
    };

    reader.load_xref();
    // If xref missed objects (or damaged PDF), do a quick linear scan for `N G obj`
    if reader.offsets.is_empty() && reader.obj_stms.is_empty() {
        reader.scan_objects_fallback();
    }

    let encrypted = reader.trailer_get("Encrypt").is_some();
    let mut meta = DocMeta::default();

    // Parse Info dictionary
    if let Some(info_ref) = reader.trailer_get("Info").cloned() {
        let info = reader.resolve(&info_ref);
        if let Some(Obj::Str(b)) = info.get("Title") { meta.title = Some(decode_pdf_str_utf(b)); }
        if let Some(Obj::Str(b)) = info.get("Author") { meta.author = Some(decode_pdf_str_utf(b)); }
        if let Some(Obj::Str(b)) = info.get("Subject") { meta.subject = Some(decode_pdf_str_utf(b)); }
        if let Some(Obj::Str(b)) = info.get("Producer").or_else(|| info.get("Creator")) {
            meta.producer = Some(decode_pdf_str_utf(b));
        }
    }

    // Collect page object references via /Root -> /Pages
    let mut page_refs = Vec::new();
    let root_obj = reader
        .trailer_get("Root")
        .cloned()
        .map(|o| reader.resolve(&o))
        .unwrap_or(Obj::Null);

    if let Some(pages_ref) = root_obj.get("Pages").cloned() {
        let mut visited = std::collections::HashSet::new();
        reader.collect_pages(&pages_ref, &mut page_refs, &mut visited, [0.0, 0.0, 612.0, 792.0], None, 0);
    }

    let mut pages = Vec::new();
    let max_pages = page_refs.len().min(300);
    for (pobj, inherit_box, inherit_res) in page_refs.into_iter().take(max_pages) {
        let page = reader.render_page(&pobj, inherit_box, inherit_res.as_ref());
        pages.push(page);
    }

    if pages.is_empty() {
        // Create an informational fallback page
        let msg = if encrypted {
            "This PDF is encrypted and requires a password."
        } else {
            "No readable pages were found in this PDF document."
        };
        pages.push(PdfPage {
            width: 612.0,
            height: 792.0,
            ops: vec![DrawOp::Text {
                x: 64.0, y: 120.0, size: 14.0,
                text: msg.to_string(),
                color: Color::hex(0x374151), bold: false, italic: false,
            }],
            plain_text: msg.to_string(),
        });
    }

    Ok((PdfDoc { pages, version, encrypted }, meta))
}

impl<'a> PdfReader<'a> {
    fn trailer_get(&self, key: &str) -> Option<&Obj> {
        self.trailer.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn load_xref(&mut self) {
        let tail_start = self.data.len().saturating_sub(2048);
        let tail = &self.data[tail_start..];
        let mut startxref = None;
        if let Some(pos) = find_subslice_rev(tail, b"startxref") {
            let after = &tail[pos + 9..];
            let s = String::from_utf8_lossy(after);
            for tok in s.split_whitespace() {
                if let Ok(off) = tok.parse::<usize>() {
                    startxref = Some(off);
                    break;
                }
            }
        }
        let mut cur = startxref;
        let mut seen = std::collections::HashSet::new();
        while let Some(off) = cur {
            if off >= self.data.len() || !seen.insert(off) || seen.len() > 32 {
                break;
            }
            cur = self.parse_xref_at(off);
        }
    }

    fn parse_xref_at(&mut self, off: usize) -> Option<usize> {
        let mut pos = skip_ws(self.data, off);
        if self.data[pos..].starts_with(b"xref") {
            pos += 4;
            loop {
                pos = skip_ws(self.data, pos);
                if pos >= self.data.len() || self.data[pos..].starts_with(b"trailer") {
                    break;
                }
                let (first, p1) = read_int(self.data, pos)?;
                let (count, p2) = read_int(self.data, skip_ws(self.data, p1))?;
                pos = skip_ws(self.data, p2);
                for i in 0..count.max(0) as u32 {
                    if pos + 18 > self.data.len() { break; }
                    let entry_slice = &self.data[pos..pos + 20.min(self.data.len() - pos)];
                    let s = String::from_utf8_lossy(entry_slice);
                    let mut parts = s.split_whitespace();
                    if let (Some(off_s), Some(_gen_s), Some(flag)) = (parts.next(), parts.next(), parts.next()) {
                        if flag == "n" {
                            if let Ok(obj_off) = off_s.parse::<usize>() {
                                self.offsets.entry(first as u32 + i).or_insert(obj_off);
                            }
                        }
                    }
                    // Advance past line ending
                    if let Some(nl) = self.data[pos..].iter().position(|&b| b == b'\n') {
                        pos += nl + 1;
                    } else {
                        pos += 20;
                    }
                }
            }
            if self.data[pos..].starts_with(b"trailer") {
                let (dict_obj, _) = parse_obj(self.data, skip_ws(self.data, pos + 7));
                if let Obj::Dict(d) = dict_obj {
                    let prev = d.iter().find(|(k, _)| k == "Prev").and_then(|(_, v)| v.as_i64()).map(|v| v as usize);
                    if self.trailer.is_empty() {
                        self.trailer = d;
                    } else {
                        for (k, v) in d {
                            if !self.trailer.iter().any(|(ek, _)| ek == &k) {
                                self.trailer.push((k, v));
                            }
                        }
                    }
                    return prev;
                }
            }
            None
        } else {
            // PDF 1.5+ cross-reference stream
            let (_, p1) = read_int(self.data, pos)?;
            let (_, p2) = read_int(self.data, skip_ws(self.data, p1))?;
            let p3 = skip_ws(self.data, p2);
            if !self.data[p3..].starts_with(b"obj") { return None; }
            let (obj, _) = parse_obj(self.data, skip_ws(self.data, p3 + 3));
            let Obj::Stream { dict, data } = obj else { return None };
            let decoded = decode_stream(&dict, &data).unwrap_or(data);
            let w_arr: Vec<usize> = dict
                .iter()
                .find(|(k, _)| k == "W")
                .and_then(|(_, v)| v.as_array())
                .map(|a| a.iter().map(|o| o.as_i64().unwrap_or(0).max(0) as usize).collect())
                .unwrap_or_default();
            if w_arr.len() == 3 {
                let (w0, w1, w2) = (w_arr[0], w_arr[1], w_arr[2]);
                let entry_sz = w0 + w1 + w2;
                let size = dict.iter().find(|(k, _)| k == "Size").and_then(|(_, v)| v.as_i64()).unwrap_or(0) as usize;
                let ranges: Vec<(u32, usize)> = dict
                    .iter()
                    .find(|(k, _)| k == "Index")
                    .and_then(|(_, v)| v.as_array())
                    .map(|a| {
                        a.chunks_exact(2)
                            .map(|c| (c[0].as_i64().unwrap_or(0) as u32, c[1].as_i64().unwrap_or(0) as usize))
                            .collect()
                    })
                    .unwrap_or_else(|| vec![(0, size)]);

                let mut p = 0usize;
                for (start_num, count) in ranges {
                    for i in 0..count {
                        if entry_sz == 0 || p + entry_sz > decoded.len() { break; }
                        let ftype = if w0 == 0 { 1 } else { read_be_int(&decoded[p..p + w0]) };
                        let f1 = read_be_int(&decoded[p + w0..p + w0 + w1]);
                        let f2 = read_be_int(&decoded[p + w0 + w1..p + entry_sz]);
                        let onum = start_num + i as u32;
                        match ftype {
                            1 => { self.offsets.entry(onum).or_insert(f1 as usize); }
                            2 => { self.obj_stms.entry(onum).or_insert((f1 as u32, f2 as usize)); }
                            _ => {}
                        }
                        p += entry_sz;
                    }
                }
            }
            let prev = dict.iter().find(|(k, _)| k == "Prev").and_then(|(_, v)| v.as_i64()).map(|v| v as usize);
            if self.trailer.is_empty() {
                self.trailer = dict;
            }
            prev
        }
    }

    fn scan_objects_fallback(&mut self) {
        let mut i = 0;
        let d = self.data;
        while i + 8 < d.len() {
            if (i == 0 || d[i - 1] == b'\n' || d[i - 1] == b'\r') && d[i].is_ascii_digit() {
                if let Some((num, p1)) = read_int(d, i) {
                    let p1w = skip_ws(d, p1);
                    if let Some((_, p2)) = read_int(d, p1w) {
                        let p2w = skip_ws(d, p2);
                        if d[p2w..].starts_with(b"obj") {
                            self.offsets.insert(num as u32, i);
                            i = p2w + 3;
                            continue;
                        }
                    }
                }
            }
            i += 1;
        }
    }

    fn load_obj_num(&mut self, num: u32) -> Obj {
        if let Some(o) = self.cache.get(&num) {
            return o.clone();
        }
        if let Some(&off) = self.offsets.get(&num) {
            let mut p = skip_ws(self.data, off);
            if let Some((_, p1)) = read_int(self.data, p) {
                if let Some((_, p2)) = read_int(self.data, skip_ws(self.data, p1)) {
                    let p3 = skip_ws(self.data, p2);
                    if self.data[p3..].starts_with(b"obj") {
                        p = skip_ws(self.data, p3 + 3);
                        let (obj, _) = parse_obj(self.data, p);
                        self.cache.insert(num, obj.clone());
                        return obj;
                    }
                }
            }
        }
        if let Some(&(stm_num, _idx)) = self.obj_stms.get(&num) {
            self.load_obj_stm(stm_num);
            if let Some(o) = self.cache.get(&num) {
                return o.clone();
            }
        }
        Obj::Null
    }

    fn load_obj_stm(&mut self, stm_num: u32) {
        let stm_obj = self.load_obj_num(stm_num);
        let Obj::Stream { dict, data } = stm_obj else { return };
        let Some(decoded) = decode_stream(&dict, &data) else { return };
        let n = dict.iter().find(|(k, _)| k == "N").and_then(|(_, v)| v.as_i64()).unwrap_or(0) as usize;
        let first = dict.iter().find(|(k, _)| k == "First").and_then(|(_, v)| v.as_i64()).unwrap_or(0) as usize;
        if first > decoded.len() { return; }
        let mut p = 0;
        let mut pairs = Vec::with_capacity(n);
        for _ in 0..n {
            let Some((onum, p1)) = read_int(&decoded, skip_ws(&decoded, p)) else { break };
            let Some((rel, p2)) = read_int(&decoded, skip_ws(&decoded, p1)) else { break };
            pairs.push((onum as u32, first + rel as usize));
            p = p2;
        }
        for (onum, off) in pairs {
            if off < decoded.len() {
                let (obj, _) = parse_obj(&decoded, skip_ws(&decoded, off));
                self.cache.insert(onum, obj);
            }
        }
    }

    fn resolve(&mut self, obj: &Obj) -> Obj {
        match obj {
            Obj::Ref(n, _) => self.load_obj_num(*n),
            other => other.clone(),
        }
    }

    fn collect_pages(
        &mut self,
        node_ref: &Obj,
        out: &mut Vec<(Obj, [f32; 4], Option<Obj>)>,
        visited: &mut std::collections::HashSet<u32>,
        inherit_box: [f32; 4],
        inherit_res: Option<Obj>,
        depth: usize,
    ) {
        if depth > 24 || out.len() >= 300 { return; }
        if let Obj::Ref(n, _) = node_ref {
            if !visited.insert(*n) { return; }
        }
        let node = self.resolve(node_ref);
        let my_box = node
            .get("CropBox")
            .or_else(|| node.get("MediaBox"))
            .map(|o| self.resolve(o))
            .and_then(|o| parse_rect(&o))
            .unwrap_or(inherit_box);
        let my_res = node
            .get("Resources")
            .cloned()
            .map(|r| self.resolve(&r))
            .or(inherit_res);

        let ntype = node.get("Type").and_then(|t| t.as_name()).unwrap_or("");
        if ntype == "Page" || (ntype.is_empty() && node.get("Kids").is_none()) {
            out.push((node, my_box, my_res));
            return;
        }
        if let Some(kids) = node.get("Kids").cloned() {
            let kids_resolved = self.resolve(&kids);
            if let Some(arr) = kids_resolved.as_array() {
                for kid in arr {
                    self.collect_pages(kid, out, visited, my_box, my_res.clone(), depth + 1);
                }
            }
        }
    }

    fn build_font_maps(&mut self, resources: Option<&Obj>) -> HashMap<String, PdfFont> {
        let mut fonts = HashMap::new();
        let Some(res) = resources else { return fonts };
        let Some(fdict_obj) = res.get("Font").cloned() else { return fonts };
        let fdict = self.resolve(&fdict_obj);
        let Some(entries) = fdict.dict() else { return fonts };

        for (fname, fref) in entries {
            let fobj = self.resolve(fref);
            let mut font = PdfFont::default();
            if let Some(base) = fobj.get("BaseFont").and_then(|b| b.as_name()) {
                let bl = base.to_ascii_lowercase();
                font.bold = bl.contains("bold") || bl.contains("black") || bl.contains("heavy");
                font.italic = bl.contains("italic") || bl.contains("oblique");
            }
            if let Some(enc) = fobj.get("Encoding").cloned() {
                let enc_r = self.resolve(&enc);
                if let Some(name) = enc_r.as_name() {
                    if name == "MacRomanEncoding" {
                        font.mac_roman = true;
                    }
                } else if let Some(diffs) = enc_r.get("Differences").and_then(|d| d.as_array()) {
                    let mut code = 0u32;
                    for item in diffs {
                        if let Some(n) = item.as_i64() {
                            code = n as u32;
                        } else if let Some(gn) = item.as_name() {
                            if let Some(ch) = glyph_name_to_char(gn) {
                                font.diff.insert(code as u8, ch);
                            }
                            code += 1;
                        }
                    }
                }
            }
            if let Some(tu_ref) = fobj.get("ToUnicode").cloned() {
                let tu = self.resolve(&tu_ref);
                if let Obj::Stream { dict, data } = tu {
                    if let Some(cmap) = decode_stream(&dict, &data) {
                        font.to_unicode = parse_tounicode_cmap(&cmap);
                    }
                }
            }
            fonts.insert(fname.clone(), font);
        }
        fonts
    }

    fn render_page(&mut self, page: &Obj, inherit_box: [f32; 4], inherit_res: Option<&Obj>) -> PdfPage {
        let mbox = page
            .get("CropBox")
            .or_else(|| page.get("MediaBox"))
            .map(|o| self.resolve(o))
            .and_then(|o| parse_rect(&o))
            .unwrap_or(inherit_box);
        let width = (mbox[2] - mbox[0]).abs().max(72.0);
        let height = (mbox[3] - mbox[1]).abs().max(72.0);
        let res = page
            .get("Resources")
            .cloned()
            .map(|r| self.resolve(&r))
            .or_else(|| inherit_res.cloned());
        let fonts = self.build_font_maps(res.as_ref());

        // Gather content streams
        let mut content = Vec::new();
        if let Some(cref) = page.get("Contents").cloned() {
            let cobj = self.resolve(&cref);
            match cobj {
                Obj::Stream { dict, data } => {
                    if let Some(d) = decode_stream(&dict, &data) {
                        content.extend_from_slice(&d);
                        content.push(b'\n');
                    }
                }
                Obj::Array(arr) => {
                    for item in arr {
                        if let Obj::Stream { dict, data } = self.resolve(&item) {
                            if let Some(d) = decode_stream(&dict, &data) {
                                content.extend_from_slice(&d);
                                content.push(b'\n');
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        let mut ops = Vec::new();
        let mut plain_text = String::new();
        interpret_content(&content, width, height, mbox[0], mbox[1], &fonts, &mut ops, &mut plain_text);

        PdfPage { width, height, ops, plain_text }
    }
}

#[derive(Clone, Default)]
struct PdfFont {
    bold: bool,
    italic: bool,
    mac_roman: bool,
    diff: HashMap<u8, char>,
    to_unicode: HashMap<Vec<u8>, String>,
}

impl PdfFont {
    fn decode(&self, raw: &[u8]) -> String {
        if !self.to_unicode.is_empty() {
            let mut out = String::new();
            let mut i = 0;
            while i < raw.len() {
                if i + 2 <= raw.len() {
                    if let Some(s) = self.to_unicode.get(&raw[i..i + 2]) {
                        out.push_str(s);
                        i += 2;
                        continue;
                    }
                }
                if let Some(s) = self.to_unicode.get(&raw[i..i + 1]) {
                    out.push_str(s);
                    i += 1;
                    continue;
                }
                out.push(win_ansi_char(raw[i]));
                i += 1;
            }
            return out;
        }
        let mut out = String::with_capacity(raw.len());
        for &b in raw {
            if let Some(&ch) = self.diff.get(&b) {
                out.push(ch);
            } else if self.mac_roman {
                out.push(b as char);
            } else {
                out.push(win_ansi_char(b));
            }
        }
        out
    }
}

fn parse_tounicode_cmap(data: &[u8]) -> HashMap<Vec<u8>, String> {
    let mut map = HashMap::new();
    let s = String::from_utf8_lossy(data);
    let mut in_bfchar = false;
    let mut in_bfrange = false;
    for line in s.lines() {
        let t = line.trim();
        if t.ends_with("beginbfchar") { in_bfchar = true; continue; }
        if t.ends_with("endbfchar") { in_bfchar = false; continue; }
        if t.ends_with("beginbfrange") { in_bfrange = true; continue; }
        if t.ends_with("endbfrange") { in_bfrange = false; continue; }
        if in_bfchar {
            let hexes = extract_angle_hexes(t);
            if hexes.len() >= 2 {
                map.insert(hexes[0].clone(), utf16be_to_string(&hexes[1]));
            }
        } else if in_bfrange {
            let hexes = extract_angle_hexes(t);
            if hexes.len() >= 3 && hexes[0].len() == hexes[1].len() {
                let start = read_be_int(&hexes[0]);
                let end = read_be_int(&hexes[1]);
                let dst_start = read_be_int(&hexes[2]);
                let width = hexes[0].len();
                let count = end.saturating_sub(start).min(512);
                for d in 0..=count {
                    let code = start + d;
                    let mut key = vec![0u8; width];
                    for k in 0..width {
                        key[width - 1 - k] = ((code >> (k * 8)) & 0xFF) as u8;
                    }
                    if let Some(ch) = char::from_u32((dst_start + d) as u32) {
                        map.insert(key, ch.to_string());
                    }
                }
            }
        }
    }
    map
}

fn extract_angle_hexes(line: &str) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if let Some(rel) = line[i + 1..].find('>') {
                out.push(parse_hex_bytes(&line[i + 1..i + 1 + rel]));
                i += rel + 2;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn utf16be_to_string(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes.len() % 2 == 0 {
        let u16s: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn decode_pdf_str_utf(raw: &[u8]) -> String {
    if raw.starts_with(&[0xFE, 0xFF]) {
        return utf16be_to_string(&raw[2..]);
    }
    raw.iter().map(|&b| win_ansi_char(b)).collect()
}

fn win_ansi_char(b: u8) -> char {
    crate::formats::doc_legacy::cp1252_to_char(b)
}

fn glyph_name_to_char(name: &str) -> Option<char> {
    match name {
        "space" => Some(' '),
        "bullet" => Some('•'),
        "endash" => Some('–'),
        "emdash" => Some('—'),
        "quoteleft" => Some('‘'),
        "quoteright" => Some('’'),
        "quotedblleft" => Some('“'),
        "quotedblright" => Some('”'),
        "ellipsis" => Some('…'),
        "Euro" => Some('€'),
        "fi" => Some('f'),
        "fl" => Some('f'),
        _ if name.len() == 1 => name.chars().next(),
        _ if name.starts_with("uni") && name.len() == 7 => {
            u32::from_str_radix(&name[3..], 16).ok().and_then(char::from_u32)
        }
        _ => None,
    }
}

#[derive(Clone)]
struct GState {
    ctm: [f32; 6], // [a, b, c, d, e, f]
    fill: Color,
    stroke: Color,
    line_w: f32,
    font_name: String,
    font_size: f32,
    leading: f32,
}

impl Default for GState {
    fn default() -> Self {
        Self {
            ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            fill: Color::rgb(20, 22, 26),
            stroke: Color::rgb(20, 22, 26),
            line_w: 1.0,
            font_name: String::new(),
            font_size: 12.0,
            leading: 14.0,
        }
    }
}

fn mat_mul(m1: [f32; 6], m2: [f32; 6]) -> [f32; 6] {
    [
        m1[0] * m2[0] + m1[1] * m2[2],
        m1[0] * m2[1] + m1[1] * m2[3],
        m1[2] * m2[0] + m1[3] * m2[2],
        m1[2] * m2[1] + m1[3] * m2[3],
        m1[4] * m2[0] + m1[5] * m2[2] + m2[4],
        m1[4] * m2[1] + m1[5] * m2[3] + m2[5],
    ]
}

fn apply_pt(m: [f32; 6], x: f32, y: f32, ox: f32, oy: f32, page_h: f32) -> (f32, f32) {
    let px = m[0] * x + m[2] * y + m[4] - ox;
    let py = m[1] * x + m[3] * y + m[5] - oy;
    (px, page_h - py)
}

fn interpret_content(
    data: &[u8],
    _page_w: f32,
    page_h: f32,
    ox: f32,
    oy: f32,
    fonts: &HashMap<String, PdfFont>,
    ops: &mut Vec<DrawOp>,
    plain_text: &mut String,
) {
    let mut stack: Vec<GState> = Vec::new();
    let mut gs = GState::default();
    let mut tm = [1.0f32, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut tlm = tm;
    let mut path_pts: Vec<(f32, f32)> = Vec::new();
    let mut path_rect: Option<(f32, f32, f32, f32)> = None;
    let mut path_closed = false;
    let mut last_y = -9999.0f32;
    let mut operands: Vec<Obj> = Vec::new();

    let mut pos = 0;
    while pos < data.len() {
        pos = skip_ws(data, pos);
        if pos >= data.len() { break; }
        let b = data[pos];
        if b == b'%' {
            while pos < data.len() && data[pos] != b'\n' && data[pos] != b'\r' { pos += 1; }
            continue;
        }
        // Check if operand or operator
        if matches!(b, b'(' | b'<' | b'/' | b'[' | b'-' | b'+' | b'.' | b'0'..=b'9')
            && !(b == b'<' && pos + 1 < data.len() && data[pos + 1] == b'<')
        {
            let (obj, np) = parse_obj(data, pos);
            if np > pos {
                operands.push(obj);
                pos = np;
                continue;
            }
        }
        if b == b'<' && pos + 1 < data.len() && data[pos + 1] == b'<' {
            let (_, np) = parse_obj(data, pos);
            pos = np.max(pos + 2);
            continue;
        }

        // Operator token
        let start = pos;
        while pos < data.len() && !is_ws(data[pos]) && !matches!(data[pos], b'/' | b'(' | b'[' | b'<' | b'%') {
            pos += 1;
        }
        if pos == start { pos += 1; continue; }
        let op = &data[start..pos];

        let farg = |i: usize| -> f32 {
            operands.get(i).and_then(|o| o.as_f64()).unwrap_or(0.0) as f32
        };

        match op {
            b"q" => stack.push(gs.clone()),
            b"Q" => if let Some(prev) = stack.pop() { gs = prev; },
            b"cm" if operands.len() >= 6 => {
                let m = [farg(0), farg(1), farg(2), farg(3), farg(4), farg(5)];
                gs.ctm = mat_mul(m, gs.ctm);
            }
            b"w" if !operands.is_empty() => {
                gs.line_w = farg(0).max(0.5);
            }
            b"rg" if operands.len() >= 3 => {
                gs.fill = rgb_f(farg(0), farg(1), farg(2));
            }
            b"RG" if operands.len() >= 3 => {
                gs.stroke = rgb_f(farg(0), farg(1), farg(2));
            }
            b"g" if !operands.is_empty() => {
                let g = farg(0);
                gs.fill = rgb_f(g, g, g);
            }
            b"G" if !operands.is_empty() => {
                let g = farg(0);
                gs.stroke = rgb_f(g, g, g);
            }
            b"k" if operands.len() >= 4 => {
                gs.fill = cmyk_f(farg(0), farg(1), farg(2), farg(3));
            }
            b"K" if operands.len() >= 4 => {
                gs.stroke = cmyk_f(farg(0), farg(1), farg(2), farg(3));
            }
            b"m" | b"l" if operands.len() >= 2 => {
                let pt = apply_pt(gs.ctm, farg(0), farg(1), ox, oy, page_h);
                path_pts.push(pt);
            }
            b"c" if operands.len() >= 6 => {
                let pt = apply_pt(gs.ctm, farg(4), farg(5), ox, oy, page_h);
                path_pts.push(pt);
            }
            b"h" => { path_closed = true; }
            b"re" if operands.len() >= 4 => {
                let (x0, y0) = apply_pt(gs.ctm, farg(0), farg(1), ox, oy, page_h);
                let (x1, y1) = apply_pt(gs.ctm, farg(0) + farg(2), farg(1) + farg(3), ox, oy, page_h);
                let rx = x0.min(x1);
                let ry = y0.min(y1);
                let rw = (x1 - x0).abs();
                let rh = (y1 - y0).abs();
                path_rect = Some((rx, ry, rw, rh));
            }
            b"f" | b"F" | b"f*" | b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*" => {
                let do_fill = matches!(op, b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*");
                let do_stroke = matches!(op, b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*");
                let closed = path_closed || matches!(op, b"s" | b"b" | b"b*");
                if let Some((x, y, w, h)) = path_rect.take() {
                    if do_fill {
                        ops.push(DrawOp::FillRect { x, y, w, h, color: gs.fill });
                    }
                    if do_stroke {
                        ops.push(DrawOp::StrokeRect { x, y, w, h, color: gs.stroke, width: gs.line_w });
                    }
                } else if path_pts.len() >= 2 {
                    if path_pts.len() == 2 && do_stroke && !do_fill {
                        ops.push(DrawOp::Line {
                            x1: path_pts[0].0, y1: path_pts[0].1,
                            x2: path_pts[1].0, y2: path_pts[1].1,
                            color: gs.stroke, width: gs.line_w,
                        });
                    } else {
                        ops.push(DrawOp::PolyLine {
                            pts: std::mem::take(&mut path_pts),
                            color: if do_stroke { gs.stroke } else { gs.fill },
                            width: if do_stroke { gs.line_w } else { 0.0 },
                            closed,
                            fill: if do_fill { Some(gs.fill) } else { None },
                        });
                    }
                }
                path_pts.clear();
                path_closed = false;
            }
            b"n" => {
                path_pts.clear();
                path_rect = None;
                path_closed = false;
            }
            b"BT" => {
                tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                tlm = tm;
            }
            b"Tf" if operands.len() >= 2 => {
                if let Some(name) = operands[0].as_name() {
                    gs.font_name = name.to_string();
                }
                gs.font_size = farg(1).abs().clamp(4.0, 120.0);
            }
            b"TL" if !operands.is_empty() => {
                gs.leading = farg(0);
            }
            b"Tm" if operands.len() >= 6 => {
                tm = [farg(0), farg(1), farg(2), farg(3), farg(4), farg(5)];
                tlm = tm;
            }
            b"Td" if operands.len() >= 2 => {
                let m = [1.0, 0.0, 0.0, 1.0, farg(0), farg(1)];
                tlm = mat_mul(m, tlm);
                tm = tlm;
            }
            b"TD" if operands.len() >= 2 => {
                let ty = farg(1);
                gs.leading = -ty;
                let m = [1.0, 0.0, 0.0, 1.0, farg(0), ty];
                tlm = mat_mul(m, tlm);
                tm = tlm;
            }
            b"T*" => {
                let m = [1.0, 0.0, 0.0, 1.0, 0.0, -gs.leading];
                tlm = mat_mul(m, tlm);
                tm = tlm;
            }
            b"Tj" | b"'" | b"\"" | b"TJ" => {
                if op == b"'" || op == b"\"" {
                    let m = [1.0, 0.0, 0.0, 1.0, 0.0, -gs.leading];
                    tlm = mat_mul(m, tlm);
                    tm = tlm;
                }
                let font = fonts.get(&gs.font_name);
                let text = if op == b"TJ" {
                    let mut s = String::new();
                    if let Some(arr) = operands.last().and_then(|o| o.as_array()) {
                        for item in arr {
                            match item {
                                Obj::Str(raw) => {
                                    if let Some(f) = font { s.push_str(&f.decode(raw)); }
                                    else { s.push_str(&raw.iter().map(|&c| win_ansi_char(c)).collect::<String>()); }
                                }
                                Obj::Int(n) if *n < -180 => s.push(' '),
                                Obj::Num(n) if *n < -180.0 => s.push(' '),
                                _ => {}
                            }
                        }
                    }
                    s
                } else if let Some(Obj::Str(raw)) = operands.last() {
                    if let Some(f) = font { f.decode(raw) }
                    else { raw.iter().map(|&c| win_ansi_char(c)).collect() }
                } else {
                    String::new()
                };

                if !text.is_empty() {
                    let combined = mat_mul(tm, gs.ctm);
                    let (px, py) = apply_pt(combined, 0.0, 0.0, ox, oy, page_h);
                    let eff_sz = (gs.font_size * (combined[0].hypot(combined[1])).max(0.5)).clamp(5.0, 96.0);
                    ops.push(DrawOp::Text {
                        x: px,
                        y: py,
                        size: eff_sz,
                        text: text.clone(),
                        color: gs.fill,
                        bold: font.map(|f| f.bold).unwrap_or(false),
                        italic: font.map(|f| f.italic).unwrap_or(false),
                    });
                    if (py - last_y).abs() > eff_sz * 0.5 && !plain_text.is_empty() {
                        plain_text.push('\n');
                    } else if !plain_text.is_empty() && !plain_text.ends_with(' ') && !plain_text.ends_with('\n') && !text.starts_with(' ') {
                        plain_text.push(' ');
                    }
                    plain_text.push_str(&text);
                    last_y = py;
                    // Advance text matrix heuristically for chained Tj ops
                    let adv = text.chars().count() as f32 * gs.font_size * 0.52;
                    tm[4] += adv * tm[0];
                }
            }
            _ => {}
        }

        operands.clear();
    }
}

fn rgb_f(r: f32, g: f32, b: f32) -> Color {
    Color::rgb(
        (r.clamp(0.0, 1.0) * 255.0) as u8,
        (g.clamp(0.0, 1.0) * 255.0) as u8,
        (b.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn cmyk_f(c: f32, m: f32, y: f32, k: f32) -> Color {
    let r = (1.0 - c.clamp(0.0, 1.0)) * (1.0 - k.clamp(0.0, 1.0));
    let g = (1.0 - m.clamp(0.0, 1.0)) * (1.0 - k.clamp(0.0, 1.0));
    let b = (1.0 - y.clamp(0.0, 1.0)) * (1.0 - k.clamp(0.0, 1.0));
    rgb_f(r, g, b)
}

fn decode_stream(dict: &[(String, Obj)], raw: &[u8]) -> Option<Vec<u8>> {
    let filter_obj = dict.iter().find(|(k, _)| k == "Filter").map(|(_, v)| v);
    let filters: Vec<&str> = match filter_obj {
        Some(Obj::Name(n)) => vec![n.as_str()],
        Some(Obj::Array(a)) => a.iter().filter_map(|o| o.as_name()).collect(),
        _ => return Some(raw.to_vec()),
    };

    let mut cur = raw.to_vec();
    for f in filters {
        cur = match f {
            "FlateDecode" | "Fl" => inflate_zlib(&cur, cur.len() * 4).ok()?,
            "ASCIIHexDecode" | "AHx" => decode_ascii_hex(&cur),
            "ASCII85Decode" | "A85" => decode_ascii85(&cur),
            _ => return None,
        };
    }

    // Apply PNG predictor if present in DecodeParms
    if let Some(parms) = dict.iter().find(|(k, _)| k == "DecodeParms").map(|(_, v)| v) {
        let pdict = match parms {
            Obj::Dict(d) => Some(d.as_slice()),
            Obj::Array(a) => a.first().and_then(|o| o.dict()),
            _ => None,
        };
        if let Some(pd) = pdict {
            let predictor = pd.iter().find(|(k, _)| k == "Predictor").and_then(|(_, v)| v.as_i64()).unwrap_or(1);
            let cols = pd.iter().find(|(k, _)| k == "Columns").and_then(|(_, v)| v.as_i64()).unwrap_or(1).max(1) as usize;
            if predictor >= 10 && cur.len() >= cols + 1 {
                let row_len = cols + 1;
                let rows = cur.len() / row_len;
                let mut out = vec![0u8; rows * cols];
                for r in 0..rows {
                    let ft = cur[r * row_len];
                    let src = &cur[r * row_len + 1..r * row_len + 1 + cols];
                    let dst = r * cols;
                    for c in 0..cols {
                        let a = if c > 0 { out[dst + c - 1] } else { 0 };
                        let b = if r > 0 { out[dst - cols + c] } else { 0 };
                        let pv = match ft {
                            0 => src[c],
                            1 => src[c].wrapping_add(a),
                            2 => src[c].wrapping_add(b),
                            3 => src[c].wrapping_add((((a as u16) + (b as u16)) / 2) as u8),
                            4 => {
                                let cc = if r > 0 && c > 0 { out[dst - cols + c - 1] } else { 0 };
                                let p = a as i32 + b as i32 - cc as i32;
                                let pa = (p - a as i32).abs();
                                let pb = (p - b as i32).abs();
                                let pc = (p - cc as i32).abs();
                                let pr = if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { cc };
                                src[c].wrapping_add(pr)
                            }
                            _ => src[c],
                        };
                        out[dst + c] = pv;
                    }
                }
                return Some(out);
            }
        }
    }

    Some(cur)
}

fn decode_ascii_hex(data: &[u8]) -> Vec<u8> {
    let s = String::from_utf8_lossy(data);
    let trimmed = s.split('>').next().unwrap_or(&s);
    parse_hex_bytes(trimmed)
}

fn decode_ascii85(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut group = [0u32; 5];
    let mut count = 0usize;
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        i += 1;
        if is_ws(b) { continue; }
        if b == b'~' { break; }
        if b == b'z' && count == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        if (b'!'..=b'u').contains(&b) {
            group[count] = (b - b'!') as u32;
            count += 1;
            if count == 5 {
                let val = group.iter().fold(0u64, |acc, &d| acc * 85 + d as u64);
                out.extend_from_slice(&(val as u32).to_be_bytes());
                count = 0;
            }
        }
    }
    if count > 1 {
        for g in &mut group[count..] { *g = 84; }
        let val = group.iter().fold(0u64, |acc, &d| acc * 85 + d as u64);
        let bytes = (val as u32).to_be_bytes();
        out.extend_from_slice(&bytes[..count - 1]);
    }
    out
}

fn parse_rect(obj: &Obj) -> Option<[f32; 4]> {
    let a = obj.as_array()?;
    if a.len() < 4 { return None; }
    Some([
        a[0].as_f64()? as f32,
        a[1].as_f64()? as f32,
        a[2].as_f64()? as f32,
        a[3].as_f64()? as f32,
    ])
}

fn parse_obj(data: &[u8], start: usize) -> (Obj, usize) {
    let i = skip_ws(data, start);
    if i >= data.len() { return (Obj::Null, i); }
    match data[i] {
        b'/' => {
            let mut j = i + 1;
            while j < data.len() && !is_ws(data[j]) && !matches!(data[j], b'/' | b'[' | b']' | b'(' | b')' | b'<' | b'>' | b'{' | b'}' | b'%') {
                j += 1;
            }
            (Obj::Name(String::from_utf8_lossy(&data[i + 1..j]).into_owned()), j)
        }
        b'(' => {
            let mut j = i + 1;
            let mut depth = 1usize;
            let mut out = Vec::new();
            while j < data.len() && depth > 0 {
                let b = data[j];
                if b == b'\\' && j + 1 < data.len() {
                    j += 1;
                    match data[j] {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'(' => out.push(b'('),
                        b')' => out.push(b')'),
                        b'\\' => out.push(b'\\'),
                        b'\r' => { if j + 1 < data.len() && data[j + 1] == b'\n' { j += 1; } }
                        b'\n' => {}
                        c @ b'0'..=b'7' => {
                            let mut val = (c - b'0') as u8;
                            for _ in 0..2 {
                                if j + 1 < data.len() && (b'0'..=b'7').contains(&data[j + 1]) {
                                    j += 1;
                                    val = val.wrapping_mul(8).wrapping_add(data[j] - b'0');
                                } else { break; }
                            }
                            out.push(val);
                        }
                        other => out.push(other),
                    }
                    j += 1;
                } else if b == b'(' {
                    depth += 1; out.push(b); j += 1;
                } else if b == b')' {
                    depth -= 1;
                    if depth > 0 { out.push(b); }
                    j += 1;
                } else {
                    out.push(b); j += 1;
                }
            }
            (Obj::Str(out), j)
        }
        b'<' if i + 1 < data.len() && data[i + 1] == b'<' => {
            let mut j = i + 2;
            let mut dict = Vec::new();
            loop {
                j = skip_ws(data, j);
                if j + 1 >= data.len() { break; }
                if data[j] == b'>' && data[j + 1] == b'>' {
                    j += 2;
                    break;
                }
                let (kobj, nj) = parse_obj(data, j);
                let (vobj, nj2) = parse_obj(data, nj);
                if let Obj::Name(k) = kobj {
                    dict.push((k, vobj));
                }
                j = nj2.max(j + 1);
            }
            // Check for stream immediately following dict
            let after = skip_ws(data, j);
            if data[after..].starts_with(b"stream") {
                let mut s = after + 6;
                if s < data.len() && data[s] == b'\r' { s += 1; }
                if s < data.len() && data[s] == b'\n' { s += 1; }
                let len_hint = dict.iter().find(|(k, _)| k == "Length").and_then(|(_, v)| v.as_i64()).map(|v| v as usize);
                let end = if let Some(lh) = len_hint.filter(|&l| s + l <= data.len()) {
                    s + lh
                } else if let Some(rel) = find_subslice(&data[s..], b"endstream") {
                    let mut e = s + rel;
                    while e > s && (data[e - 1] == b'\n' || data[e - 1] == b'\r') { e -= 1; }
                    e
                } else {
                    data.len()
                };
                let sdata = data[s..end].to_vec();
                let next_pos = find_subslice(&data[end..], b"endstream").map(|r| end + r + 9).unwrap_or(end);
                return (Obj::Stream { dict, data: sdata }, next_pos);
            }
            (Obj::Dict(dict), j)
        }
        b'<' => {
            let mut j = i + 1;
            while j < data.len() && data[j] != b'>' { j += 1; }
            let hex = String::from_utf8_lossy(&data[i + 1..j]);
            (Obj::Str(parse_hex_bytes(&hex)), (j + 1).min(data.len()))
        }
        b'[' => {
            let mut j = i + 1;
            let mut arr = Vec::new();
            loop {
                j = skip_ws(data, j);
                if j >= data.len() { break; }
                if data[j] == b']' { j += 1; break; }
                let (item, nj) = parse_obj(data, j);
                arr.push(item);
                j = nj.max(j + 1);
            }
            (Obj::Array(arr), j)
        }
        b't' if data[i..].starts_with(b"true") => (Obj::Bool(true), i + 4),
        b'f' if data[i..].starts_with(b"false") => (Obj::Bool(false), i + 5),
        b'n' if data[i..].starts_with(b"null") => (Obj::Null, i + 4),
        b'-' | b'+' | b'.' | b'0'..=b'9' => {
            let mut j = i;
            let mut is_float = false;
            if data[j] == b'-' || data[j] == b'+' { j += 1; }
            while j < data.len() && (data[j].is_ascii_digit() || data[j] == b'.') {
                if data[j] == b'.' { is_float = true; }
                j += 1;
            }
            let s = std::str::from_utf8(&data[i..j]).unwrap_or("0");
            if !is_float {
                if let Ok(n) = s.parse::<i64>() {
                    // Check for indirect reference: N G R
                    let w1 = skip_ws(data, j);
                    if let Some((gen, p2)) = read_int(data, w1) {
                        let w2 = skip_ws(data, p2);
                        if w2 < data.len() && data[w2] == b'R' && (w2 + 1 >= data.len() || is_ws(data[w2 + 1]) || matches!(data[w2 + 1], b'/' | b']' | b'>')) {
                            return (Obj::Ref(n as u32, gen as u16), w2 + 1);
                        }
                    }
                    return (Obj::Int(n), j);
                }
            }
            (Obj::Num(s.parse::<f64>().unwrap_or(0.0)), j)
        }
        _ => (Obj::Null, i + 1),
    }
}

fn parse_hex_bytes(s: &str) -> Vec<u8> {
    let clean: Vec<u8> = s.bytes().filter(|b| b.is_ascii_hexdigit()).collect();
    let mut out = Vec::with_capacity((clean.len() + 1) / 2);
    for ch in clean.chunks(2) {
        let hi = hex_v(ch[0]);
        let lo = if ch.len() > 1 { hex_v(ch[1]) } else { 0 };
        out.push((hi << 4) | lo);
    }
    out
}

fn hex_v(b: u8) -> u8 {
    match b { b'0'..=b'9' => b - b'0', b'a'..=b'f' => b - b'a' + 10, b'A'..=b'F' => b - b'A' + 10, _ => 0 }
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'\x0C' | 0)
}

fn skip_ws(data: &[u8], mut i: usize) -> usize {
    while i < data.len() {
        if is_ws(data[i]) {
            i += 1;
        } else if data[i] == b'%' {
            while i < data.len() && data[i] != b'\n' && data[i] != b'\r' { i += 1; }
        } else {
            break;
        }
    }
    i
}

fn read_int(data: &[u8], i: usize) -> Option<(i64, usize)> {
    let mut j = i;
    if j >= data.len() { return None; }
    let neg = if data[j] == b'-' { j += 1; true } else if data[j] == b'+' { j += 1; false } else { false };
    let start = j;
    while j < data.len() && data[j].is_ascii_digit() { j += 1; }
    if j == start { return None; }
    let v = std::str::from_utf8(&data[start..j]).ok()?.parse::<i64>().ok()?;
    Some((if neg { -v } else { v }, j))
}

fn read_be_int(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0u64, |acc, &b| (acc << 8) | b as u64)
}

fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn find_subslice_rev(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}
