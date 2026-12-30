use crate::formats::cfb::{parse_summary_info, Cfb};
use crate::formats::doc_legacy::cp1252_to_char;
use crate::model::*;

fn ru16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}
fn ru32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

const RT_SLIDE: u16 = 0x03EE;
const RT_SLIDE_LIST_WITH_TEXT: u16 = 0x0FF0;
const RT_SLIDE_PERSIST_ATOM: u16 = 0x03F3;
const RT_TEXT_CHARS_ATOM: u16 = 0x0FA0;
const RT_TEXT_BYTES_ATOM: u16 = 0x0FA8;

/// Legacy PowerPoint 97–2003 (.ppt) binary record walker via OLE2 CFB.
pub fn parse_ppt_legacy(data: &[u8]) -> Result<(Deck, DocMeta), String> {
    let cfb = Cfb::open(data)?;
    let mut meta = DocMeta::default();
    if let Some(si) = cfb.read_by_name("\x05SummaryInformation") {
        let (t, s, a) = parse_summary_info(&si);
        meta.title = t;
        meta.subject = s;
        meta.author = a;
    }

    let stream = cfb
        .read_by_name("PowerPoint Document")
        .ok_or_else(|| "missing PowerPoint Document stream in .ppt file".to_string())?;

    let mut slides_texts: Vec<Vec<String>> = Vec::new();
    let mut current_slide_texts: Vec<String> = Vec::new();
    walk_ppt_records(&stream, 0, stream.len(), &mut slides_texts, &mut current_slide_texts, false, 0);
    if !current_slide_texts.is_empty() {
        slides_texts.push(current_slide_texts);
    }

    let mut deck = Deck { width: 960.0, height: 540.0, slides: Vec::new() };
    for (i, texts) in slides_texts.into_iter().enumerate() {
        let cleaned: Vec<String> = texts
            .into_iter()
            .flat_map(|t| t.replace('\r', "\n").split('\n').map(|s| s.trim().to_string()).collect::<Vec<_>>())
            .filter(|s| !s.is_empty())
            .collect();
        if cleaned.is_empty() { continue; }
        let title = cleaned[0].clone();
        let mut shapes = Vec::new();
        shapes.push(SlideShape {
            x: 64.0, y: 56.0, w: 832.0, h: 76.0,
            kind: ShapeKind::TextBox,
            fill: None, stroke: None, stroke_w: 0.0,
            paras: vec![TextPara {
                runs: vec![Run::styled(&title, RunStyle { bold: true, size: 30.0, ..Default::default() })],
                ..Default::default()
            }],
            table: None, image: None,
        });
        if cleaned.len() > 1 {
            let paras: Vec<TextPara> = cleaned[1..]
                .iter()
                .map(|line| TextPara {
                    bullet: Some("•".to_string()),
                    runs: vec![Run::styled(line, RunStyle { size: 18.0, ..Default::default() })],
                    ..Default::default()
                })
                .collect();
            shapes.push(SlideShape {
                x: 64.0, y: 156.0, w: 832.0, h: 320.0,
                kind: ShapeKind::TextBox,
                fill: None, stroke: None, stroke_w: 0.0,
                paras, table: None, image: None,
            });
        }
        deck.slides.push(Slide {
            title: if title.len() <= 80 { title } else { format!("Slide {}", i + 1) },
            bg: Some(Color::rgb(255, 255, 255)),
            shapes,
            notes: String::new(),
        });
    }

    if deck.slides.is_empty() {
        deck.slides.push(Slide {
            title: "Slide 1".to_string(),
            bg: Some(Color::rgb(255, 255, 255)),
            shapes: vec![SlideShape {
                x: 64.0, y: 200.0, w: 832.0, h: 120.0,
                kind: ShapeKind::TextBox,
                fill: None, stroke: None, stroke_w: 0.0,
                paras: vec![TextPara {
                    align: Align::Center,
                    runs: vec![Run::styled("Legacy PowerPoint presentation (no text atoms found)", RunStyle { size: 20.0, color: Some(Color::hex(0x64748B)), ..Default::default() })],
                    ..Default::default()
                }],
                table: None, image: None,
            }],
            notes: String::new(),
        });
    }

    Ok((deck, meta))
}

fn walk_ppt_records(
    buf: &[u8],
    start: usize,
    end: usize,
    slides: &mut Vec<Vec<String>>,
    cur: &mut Vec<String>,
    in_slwt: bool,
    depth: usize,
) {
    if depth > 16 { return; }
    let mut pos = start;
    while pos + 8 <= end {
        let ver_inst = ru16(buf, pos);
        let rec_ver = ver_inst & 0x000F;
        let rec_type = ru16(buf, pos + 2);
        let rec_len = ru32(buf, pos + 4) as usize;
        let payload_start = pos + 8;
        let payload_end = payload_start.saturating_add(rec_len).min(end);

        if rec_type == RT_SLIDE_PERSIST_ATOM && in_slwt {
            if !cur.is_empty() {
                slides.push(std::mem::take(cur));
            }
        } else if rec_ver == 0x0F {
            // Container record
            if rec_type == RT_SLIDE && !cur.is_empty() && !in_slwt {
                slides.push(std::mem::take(cur));
            }
            walk_ppt_records(
                buf,
                payload_start,
                payload_end,
                slides,
                cur,
                in_slwt || rec_type == RT_SLIDE_LIST_WITH_TEXT,
                depth + 1,
            );
        } else if rec_type == RT_TEXT_CHARS_ATOM {
            let p = &buf[payload_start..payload_end];
            let u16s: Vec<u16> = p.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            let s = String::from_utf16_lossy(&u16s);
            if !s.trim().is_empty() {
                cur.push(s);
            }
        } else if rec_type == RT_TEXT_BYTES_ATOM {
            let p = &buf[payload_start..payload_end];
            let s: String = p.iter().map(|&b| cp1252_to_char(b)).collect();
            if !s.trim().is_empty() {
                cur.push(s);
            }
        }

        if payload_end <= pos { break; }
        pos = payload_end;
    }
}
