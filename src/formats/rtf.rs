use crate::formats::doc_legacy::cp1252_to_char;
use crate::model::*;

#[derive(Clone, Default)]
struct RtfState {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    size: f32,
    skip: bool,
}

/// Pure-Rust Rich Text Format (.rtf) parser.
pub fn parse_rtf(data: &[u8]) -> (RichDoc, DocMeta) {
    let mut doc = RichDoc::default();
    let mut meta = DocMeta::default();
    let mut stack: Vec<RtfState> = Vec::new();
    let mut st = RtfState { size: 11.5, ..Default::default() };

    let mut cur_runs: Vec<Run> = Vec::new();
    let mut cur_text = String::new();
    let mut cur_row: Vec<TableCell> = Vec::new();
    let mut table_rows: Vec<Vec<TableCell>> = Vec::new();

    let flush_text = |text: &mut String, runs: &mut Vec<Run>, s: &RtfState| {
        if !text.is_empty() && !s.skip {
            runs.push(Run {
                text: std::mem::take(text),
                style: RunStyle {
                    bold: s.bold,
                    italic: s.italic,
                    underline: s.underline,
                    strike: s.strike,
                    size: s.size,
                    ..Default::default()
                },
            });
        } else {
            text.clear();
        }
    };

    let flush_para = |runs: &mut Vec<Run>, doc: &mut RichDoc| {
        if !runs.is_empty() {
            let plain: String = runs.iter().map(|r| r.text.as_str()).collect();
            if !plain.trim().is_empty() {
                let first_sz = runs.first().map(|r| r.style.size).unwrap_or(11.5);
                if first_sz >= 17.0 && plain.trim().len() <= 90 {
                    let lvl = if first_sz >= 22.0 { 1 } else { 2 };
                    doc.outline.push(OutlineItem {
                        level: lvl,
                        title: plain.trim().to_string(),
                        target: doc.blocks.len(),
                    });
                    doc.blocks.push(Block::Heading {
                        level: lvl,
                        runs: std::mem::take(runs),
                        align: Align::Left,
                    });
                } else {
                    doc.blocks.push(Block::Paragraph {
                        runs: std::mem::take(runs),
                        align: Align::Left,
                        indent: 0.0,
                    });
                }
            } else {
                runs.clear();
            }
        }
    };

    let mut i = 0;
    let n = data.len();
    while i < n {
        let b = data[i];
        match b {
            b'{' => {
                flush_text(&mut cur_text, &mut cur_runs, &st);
                stack.push(st.clone());
                i += 1;
            }
            b'}' => {
                flush_text(&mut cur_text, &mut cur_runs, &st);
                st = stack.pop().unwrap_or_default();
                i += 1;
            }
            b'\\' => {
                i += 1;
                if i >= n { break; }
                let ch = data[i];
                if ch == b'\'' && i + 2 < n {
                    let hex = std::str::from_utf8(&data[i + 1..i + 3]).unwrap_or("20");
                    if let Ok(byte) = u8::from_str_radix(hex, 16) {
                        if !st.skip { cur_text.push(cp1252_to_char(byte)); }
                    }
                    i += 3;
                } else if ch == b'*' {
                    st.skip = true;
                    i += 1;
                } else if ch == b'\\' || ch == b'{' || ch == b'}' {
                    if !st.skip { cur_text.push(ch as char); }
                    i += 1;
                } else if ch == b'\r' || ch == b'\n' {
                    flush_text(&mut cur_text, &mut cur_runs, &st);
                    flush_para(&mut cur_runs, &mut doc);
                    i += 1;
                } else if ch.is_ascii_alphabetic() {
                    let ws = i;
                    while i < n && data[i].is_ascii_alphabetic() { i += 1; }
                    let word = std::str::from_utf8(&data[ws..i]).unwrap_or("");
                    let ns = i;
                    if i < n && (data[i] == b'-' || data[i].is_ascii_digit()) {
                        if data[i] == b'-' { i += 1; }
                        while i < n && data[i].is_ascii_digit() { i += 1; }
                    }
                    let param = if i > ns {
                        std::str::from_utf8(&data[ns..i]).ok().and_then(|s| s.parse::<i32>().ok())
                    } else { None };
                    if i < n && data[i] == b' ' { i += 1; }

                    match word {
                        "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" | "header" | "footer" | "themedata" | "datastore" => {
                            st.skip = true;
                        }
                        "b" => {
                            flush_text(&mut cur_text, &mut cur_runs, &st);
                            st.bold = param.unwrap_or(1) != 0;
                        }
                        "i" => {
                            flush_text(&mut cur_text, &mut cur_runs, &st);
                            st.italic = param.unwrap_or(1) != 0;
                        }
                        "ul" => {
                            flush_text(&mut cur_text, &mut cur_runs, &st);
                            st.underline = param.unwrap_or(1) != 0;
                        }
                        "ulnone" => {
                            flush_text(&mut cur_text, &mut cur_runs, &st);
                            st.underline = false;
                        }
                        "strike" => {
                            flush_text(&mut cur_text, &mut cur_runs, &st);
                            st.strike = param.unwrap_or(1) != 0;
                        }
                        "fs" => {
                            flush_text(&mut cur_text, &mut cur_runs, &st);
                            if let Some(hp) = param { st.size = (hp as f32 / 2.0).clamp(8.0, 48.0); }
                        }
                        "plain" => {
                            flush_text(&mut cur_text, &mut cur_runs, &st);
                            st.bold = false; st.italic = false; st.underline = false; st.strike = false; st.size = 11.5;
                        }
                        "par" | "line" => {
                            if !st.skip {
                                flush_text(&mut cur_text, &mut cur_runs, &st);
                                if word == "par" {
                                    flush_para(&mut cur_runs, &mut doc);
                                } else {
                                    cur_text.push('\n');
                                }
                            }
                        }
                        "page" => {
                            flush_text(&mut cur_text, &mut cur_runs, &st);
                            flush_para(&mut cur_runs, &mut doc);
                            doc.blocks.push(Block::PageBreak);
                        }
                        "tab" => if !st.skip { cur_text.push('\t'); },
                        "cell" => {
                            flush_text(&mut cur_text, &mut cur_runs, &st);
                            cur_row.push(TableCell {
                                paras: vec![TextPara { runs: std::mem::take(&mut cur_runs), ..Default::default() }],
                                bg: None, is_header: table_rows.is_empty(), colspan: 1,
                            });
                        }
                        "row" => {
                            flush_text(&mut cur_text, &mut cur_runs, &st);
                            if !cur_runs.is_empty() {
                                cur_row.push(TableCell {
                                    paras: vec![TextPara { runs: std::mem::take(&mut cur_runs), ..Default::default() }],
                                    bg: None, is_header: table_rows.is_empty(), colspan: 1,
                                });
                            }
                            if !cur_row.is_empty() {
                                table_rows.push(std::mem::take(&mut cur_row));
                            }
                        }
                        "u" => {
                            if let Some(code) = param {
                                let u = if code < 0 { (code + 65536) as u32 } else { code as u32 };
                                if let Some(c) = char::from_u32(u) {
                                    if !st.skip { cur_text.push(c); }
                                }
                                // Skip fallback char '?'
                                if i < n && data[i] != b'\\' && data[i] != b'{' && data[i] != b'}' {
                                    i += 1;
                                }
                            }
                        }
                        _ => {}
                    }
                } else {
                    i += 1;
                }
            }
            b'\r' | b'\n' => { i += 1; }
            other => {
                if !st.skip { cur_text.push(cp1252_to_char(other)); }
                i += 1;
            }
        }
    }

    flush_text(&mut cur_text, &mut cur_runs, &st);
    flush_para(&mut cur_runs, &mut doc);
    if !table_rows.is_empty() {
        doc.blocks.push(Block::Table { rows: table_rows, col_widths: Vec::new() });
    }
    if let Some(h) = doc.outline.first() {
        meta.title = Some(h.title.clone());
    }
    doc.page_count_hint = Some(((rich_word_count(&doc.blocks) + 349) / 350).max(1));
    (doc, meta)
}
