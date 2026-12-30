use crate::formats::outlook::strip_html_tags;
use crate::model::*;

pub fn parse_markdown(data: &[u8]) -> (RichDoc, DocMeta) {
    let text = String::from_utf8_lossy(data).replace("\r\n", "\n");
    let mut doc = RichDoc::default();
    let mut meta = DocMeta::default();
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_buf = String::new();
    let mut table_rows: Vec<Vec<TableCell>> = Vec::new();

    let flush_table = |rows: &mut Vec<Vec<TableCell>>, doc: &mut RichDoc| {
        if !rows.is_empty() {
            doc.blocks.push(Block::Table { rows: std::mem::take(rows), col_widths: Vec::new() });
        }
    };

    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            flush_table(&mut table_rows, &mut doc);
            if in_code {
                doc.blocks.push(Block::CodeBlock {
                    lang: std::mem::take(&mut code_lang),
                    text: std::mem::take(&mut code_buf),
                });
                in_code = false;
            } else {
                in_code = true;
                code_lang = line.trim_start().trim_start_matches('`').trim().to_string();
            }
            continue;
        }
        if in_code {
            code_buf.push_str(line);
            code_buf.push('\n');
            continue;
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            flush_table(&mut table_rows, &mut doc);
            continue;
        }

        // Table row
        if trimmed.starts_with('|') && trimmed.ends_with('|') && trimmed.len() > 2 {
            let inner = &trimmed[1..trimmed.len() - 1];
            let is_sep = inner.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '));
            if !is_sep {
                let is_header = table_rows.is_empty();
                let row: Vec<TableCell> = inner
                    .split('|')
                    .map(|c| TableCell {
                        paras: vec![TextPara { runs: parse_inline_md(c.trim()), ..Default::default() }],
                        bg: None,
                        is_header,
                        colspan: 1,
                    })
                    .collect();
                table_rows.push(row);
            }
            continue;
        }
        flush_table(&mut table_rows, &mut doc);

        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            doc.blocks.push(Block::Rule);
            continue;
        }

        // Heading
        let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
            let rest = trimmed[hashes + 1..].trim();
            let target = doc.blocks.len();
            doc.outline.push(OutlineItem { level: hashes as u8, title: rest.to_string(), target });
            if meta.title.is_none() && hashes == 1 {
                meta.title = Some(rest.to_string());
            }
            doc.blocks.push(Block::Heading {
                level: hashes as u8,
                runs: parse_inline_md(rest),
                align: Align::Left,
            });
            continue;
        }

        // Quote
        if let Some(q) = trimmed.strip_prefix("> ") {
            doc.blocks.push(Block::Quote { runs: parse_inline_md(q) });
            continue;
        }

        // Bullet list
        if let Some(item) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            let depth = (line.len() - line.trim_start().len()) as u8 / 2;
            doc.blocks.push(Block::ListItem {
                ordered: false, index: 1, depth: depth.min(5),
                runs: parse_inline_md(item),
            });
            continue;
        }

        // Numbered list
        if let Some((num_s, rest)) = trimmed.split_once(". ") {
            if !num_s.is_empty() && num_s.chars().all(|c| c.is_ascii_digit()) {
                let idx = num_s.parse::<usize>().unwrap_or(1);
                doc.blocks.push(Block::ListItem {
                    ordered: true, index: idx, depth: 0,
                    runs: parse_inline_md(rest),
                });
                continue;
            }
        }

        doc.blocks.push(Block::Paragraph {
            runs: parse_inline_md(trimmed),
            align: Align::Left,
            indent: 0.0,
        });
    }
    flush_table(&mut table_rows, &mut doc);
    if !code_buf.is_empty() {
        doc.blocks.push(Block::CodeBlock { lang: code_lang, text: code_buf });
    }
    doc.page_count_hint = Some(((rich_word_count(&doc.blocks) + 349) / 350).max(1));
    (doc, meta)
}

fn parse_inline_md(s: &str) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    let bytes = s.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'`' {
            if let Some(end) = s[i + 1..].find('`') {
                if !cur.is_empty() { runs.push(Run::plain(std::mem::take(&mut cur))); }
                runs.push(Run::styled(&s[i + 1..i + 1 + end], RunStyle { mono: true, ..Default::default() }));
                i += end + 2;
                continue;
            }
        }
        if s[i..].starts_with("**") {
            if let Some(end) = s[i + 2..].find("**") {
                if !cur.is_empty() { runs.push(Run::plain(std::mem::take(&mut cur))); }
                runs.push(Run::styled(&s[i + 2..i + 2 + end], RunStyle { bold: true, ..Default::default() }));
                i += end + 4;
                continue;
            }
        }
        if bytes[i] == b'*' {
            if let Some(end) = s[i + 1..].find('*').filter(|&e| e > 0) {
                if !cur.is_empty() { runs.push(Run::plain(std::mem::take(&mut cur))); }
                runs.push(Run::styled(&s[i + 1..i + 1 + end], RunStyle { italic: true, ..Default::default() }));
                i += end + 2;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        cur.push(ch);
        i += ch.len_utf8();
    }
    if !cur.is_empty() { runs.push(Run::plain(cur)); }
    if runs.is_empty() { runs.push(Run::plain("")); }
    runs
}

pub fn parse_html(data: &[u8]) -> (RichDoc, DocMeta) {
    let raw = String::from_utf8_lossy(data);
    let text = strip_html_tags(&raw);
    let mut doc = RichDoc::default();
    for line in text.lines() {
        let t = line.trim();
        if !t.is_empty() {
            doc.blocks.push(Block::Paragraph { runs: vec![Run::plain(t)], align: Align::Left, indent: 0.0 });
        }
    }
    doc.page_count_hint = Some(((rich_word_count(&doc.blocks) + 349) / 350).max(1));
    (doc, DocMeta::default())
}

pub fn parse_plain_text(data: &[u8], is_code: bool, ext: &str) -> (RichDoc, DocMeta) {
    let text = String::from_utf8_lossy(data).replace("\r\n", "\n");
    let mut doc = RichDoc::default();
    if is_code {
        doc.blocks.push(Block::CodeBlock { lang: ext.to_string(), text });
    } else {
        for para in text.split('\n') {
            if para.trim().is_empty() {
                continue;
            }
            doc.blocks.push(Block::Paragraph { runs: vec![Run::plain(para)], align: Align::Left, indent: 0.0 });
        }
    }
    doc.page_count_hint = Some(((rich_word_count(&doc.blocks) + 349) / 350).max(1));
    (doc, DocMeta::default())
}

pub fn parse_hex(data: &[u8], description: &str) -> HexView {
    let limit = data.len().min(4096);
    let mut hex_lines = Vec::new();
    for (i, chunk) in data[..limit].chunks(16).enumerate() {
        let mut line = format!("{:08X}  ", i * 16);
        for (j, b) in chunk.iter().enumerate() {
            line.push_str(&format!("{:02X} ", b));
            if j == 7 { line.push(' '); }
        }
        for j in chunk.len()..16 {
            line.push_str("   ");
            if j == 7 { line.push(' '); }
        }
        line.push(' ');
        for &b in chunk {
            line.push(if (0x20..=0x7E).contains(&b) { b as char } else { '.' });
        }
        hex_lines.push(line);
    }

    // Extract printable strings (useful for OneNote .one and binary docs)
    let mut strings = Vec::new();
    let mut cur = String::new();
    for &b in data.iter().take(256 * 1024) {
        if (0x20..=0x7E).contains(&b) {
            cur.push(b as char);
        } else {
            if cur.len() >= 6 && strings.len() < 120 {
                strings.push(cur.clone());
            }
            cur.clear();
        }
    }
    if cur.len() >= 6 && strings.len() < 120 { strings.push(cur); }

    HexView {
        description: description.to_string(),
        size: data.len(),
        hex_lines,
        strings,
    }
}
