use crate::model::*;

pub fn parse_csv(data: &[u8], name: &str, force_tsv: bool) -> (Workbook, DocMeta) {
    let text = String::from_utf8_lossy(data);
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
    let delim = if force_tsv { '\t' } else { detect_delimiter(text) };

    let mut rows: Vec<Vec<Cell>> = Vec::new();
    let mut cur_row: Vec<Cell> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    let mut max_cols = 0usize;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else if ch == '"' && field.is_empty() {
            in_quotes = true;
        } else if ch == delim {
            cur_row.push(make_cell(&field, rows.is_empty()));
            field.clear();
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            cur_row.push(make_cell(&field, rows.is_empty()));
            field.clear();
            max_cols = max_cols.max(cur_row.len());
            if !(cur_row.len() == 1 && cur_row[0].display.is_empty()) {
                rows.push(cur_row);
            }
            cur_row = Vec::new();
        } else {
            field.push(ch);
        }
    }
    if !field.is_empty() || !cur_row.is_empty() {
        cur_row.push(make_cell(&field, rows.is_empty()));
        max_cols = max_cols.max(cur_row.len());
        rows.push(cur_row);
    }

    let mut col_widths = vec![84.0f32; max_cols.max(1)];
    for r in rows.iter().take(80) {
        for (c, cell) in r.iter().enumerate() {
            let w = (cell.display.chars().count().min(38) as f32 * 7.6 + 22.0).clamp(64.0, 260.0);
            if c < col_widths.len() && w > col_widths[c] {
                col_widths[c] = w;
            }
        }
    }

    let sheet_name = name.rsplit('.').nth(1).unwrap_or(name).to_string();
    let sheet = Sheet {
        name: sheet_name,
        rows,
        col_widths,
        max_cols,
        frozen_rows: 1,
        merged: Vec::new(),
    };
    (Workbook { sheets: vec![sheet] }, DocMeta::default())
}

fn detect_delimiter(text: &str) -> char {
    let first_lines: String = text.lines().take(5).collect::<Vec<_>>().join("\n");
    let counts = [
        (',', first_lines.matches(',').count()),
        ('\t', first_lines.matches('\t').count()),
        (';', first_lines.matches(';').count()),
        ('|', first_lines.matches('|').count()),
    ];
    counts.into_iter().max_by_key(|&(_, c)| c).map(|(d, c)| if c > 0 { d } else { ',' }).unwrap_or(',')
}

fn make_cell(raw: &str, is_header: bool) -> Cell {
    let trimmed = raw.trim();
    let is_num = !is_header
        && !trimmed.is_empty()
        && trimmed.trim_start_matches('$').replace(',', "").parse::<f64>().is_ok();
    let kind = if trimmed.is_empty() {
        CellKind::Empty
    } else if is_num {
        CellKind::Number
    } else if trimmed.eq_ignore_ascii_case("true") || trimmed.eq_ignore_ascii_case("false") {
        CellKind::Bool
    } else {
        CellKind::Text
    };
    Cell {
        display: raw.to_string(),
        formula: None,
        kind,
        style: CellStyle {
            bold: is_header,
            align: if is_num { Align::Right } else { Align::Left },
            ..Default::default()
        },
    }
}
