use crate::formats::cfb::Cfb;
use crate::model::*;

/// Parse Outlook .msg (OLE2 CFB MAPI properties).
pub fn parse_msg(data: &[u8]) -> Result<(MailDoc, DocMeta), String> {
    let cfb = Cfb::open(data)?;
    let read_prop = |tag_prefix: &str| -> Option<String> {
        let u16_name = format!("__substg1.0_{}001F", tag_prefix);
        if let Some(b) = cfb.read_by_name(&u16_name) {
            let u16s: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
            let s = String::from_utf16_lossy(&u16s).trim().to_string();
            if !s.is_empty() { return Some(s); }
        }
        let ansi_name = format!("__substg1.0_{}001E", tag_prefix);
        if let Some(b) = cfb.read_by_name(&ansi_name) {
            let nul = b.iter().position(|&c| c == 0).unwrap_or(b.len());
            let s = String::from_utf8_lossy(&b[..nul]).trim().to_string();
            if !s.is_empty() { return Some(s); }
        }
        None
    };

    let subject = read_prop("0037").unwrap_or_else(|| "(No Subject)".to_string());
    let mut headers = Vec::new();
    let sender_name = read_prop("0C1A");
    let sender_email = read_prop("0C1F").or_else(|| read_prop("0065"));
    match (sender_name, sender_email) {
        (Some(n), Some(e)) if n != e => headers.push(("From".to_string(), format!("{} <{}>", n, e))),
        (Some(n), _) => headers.push(("From".to_string(), n)),
        (None, Some(e)) => headers.push(("From".to_string(), e)),
        _ => {}
    }
    if let Some(to) = read_prop("0E04") { headers.push(("To".to_string(), to)); }
    if let Some(cc) = read_prop("0E03") { headers.push(("Cc".to_string(), cc)); }

    let body_text = read_prop("1000").unwrap_or_default();
    let body = body_text
        .replace('\r', "")
        .split("\n\n")
        .filter(|s| !s.trim().is_empty())
        .map(|p| Block::Paragraph {
            runs: vec![Run::plain(p.trim())],
            align: Align::Left,
            indent: 0.0,
        })
        .collect();

    // Attachments
    let mut attachments = Vec::new();
    for entry in &cfb.entries {
        if entry.obj_type == 1 && entry.name.starts_with("__attach_version1.0_") {
            let prefix = format!("{}/", entry.full_path());
            let mut aname = None;
            let mut asize = 0usize;
            for sub in &cfb.entries {
                if sub.obj_type == 2 && sub.full_path().starts_with(&prefix) {
                    if sub.name.eq_ignore_ascii_case("__substg1.0_3707001F")
                        || sub.name.eq_ignore_ascii_case("__substg1.0_3704001F")
                    {
                        let b = cfb.read_stream(sub);
                        let u16s: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
                        aname = Some(String::from_utf16_lossy(&u16s));
                    } else if sub.name.eq_ignore_ascii_case("__substg1.0_37010102") {
                        asize = sub.size as usize;
                    }
                }
            }
            if let Some(n) = aname {
                attachments.push(AttachmentInfo { name: n, size: asize, content_type: "application/octet-stream".to_string() });
            }
        }
    }

    let meta = DocMeta { title: Some(subject.clone()), ..Default::default() };
    Ok((MailDoc { kind: MailKind::Email, subject, headers, body, attachments }, meta))
}

/// Parse RFC 5322 .eml email file.
pub fn parse_eml(data: &[u8]) -> (MailDoc, DocMeta) {
    let text = String::from_utf8_lossy(data).replace("\r\n", "\n");
    let (head, raw_body) = text.split_once("\n\n").unwrap_or((&text, ""));

    // Unfold header lines
    let mut header_lines: Vec<String> = Vec::new();
    for line in head.lines() {
        if (line.starts_with(' ') || line.starts_with('\t')) && !header_lines.is_empty() {
            let last = header_lines.last_mut().unwrap();
            last.push(' ');
            last.push_str(line.trim());
        } else {
            header_lines.push(line.to_string());
        }
    }

    let mut subject = "(No Subject)".to_string();
    let mut headers = Vec::new();
    let mut content_type = String::new();
    let mut cte = String::new();
    for line in &header_lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            match key.to_ascii_lowercase().as_str() {
                "subject" => subject = val.to_string(),
                "from" | "to" | "cc" | "date" | "reply-to" => {
                    headers.push((key.to_string(), val.to_string()));
                }
                "content-type" => content_type = val.to_string(),
                "content-transfer-encoding" => cte = val.to_ascii_lowercase(),
                _ => {}
            }
        }
    }

    let mut attachments = Vec::new();
    let mut body_text = String::new();

    if let Some(boundary) = extract_param(&content_type, "boundary") {
        let sep = format!("--{}", boundary);
        for part in raw_body.split(&sep).skip(1) {
            if part.starts_with("--") { break; }
            let part = part.trim_start_matches('\n');
            let (phead, pbody) = part.split_once("\n\n").unwrap_or(("", part));
            let phead_l = phead.to_ascii_lowercase();
            if phead_l.contains("attachment") {
                let fname = extract_param(phead, "filename").or_else(|| extract_param(phead, "name")).unwrap_or_else(|| "attachment".to_string());
                attachments.push(AttachmentInfo { name: fname, size: pbody.len(), content_type: "attachment".to_string() });
            } else if phead_l.contains("text/plain") || (body_text.is_empty() && phead_l.contains("text/html")) {
                let decoded = if phead_l.contains("quoted-printable") {
                    decode_qp(pbody)
                } else if phead_l.contains("base64") {
                    String::from_utf8_lossy(&decode_base64(pbody)).into_owned()
                } else {
                    pbody.to_string()
                };
                if phead_l.contains("text/plain") {
                    body_text = decoded;
                } else if body_text.is_empty() {
                    body_text = strip_html_tags(&decoded);
                }
            }
        }
    } else {
        body_text = if cte.contains("quoted-printable") {
            decode_qp(raw_body)
        } else if cte.contains("base64") {
            String::from_utf8_lossy(&decode_base64(raw_body)).into_owned()
        } else if content_type.to_ascii_lowercase().contains("text/html") {
            strip_html_tags(raw_body)
        } else {
            raw_body.to_string()
        };
    }

    let body = body_text
        .split("\n\n")
        .filter(|s| !s.trim().is_empty())
        .map(|p| Block::Paragraph { runs: vec![Run::plain(p.trim())], align: Align::Left, indent: 0.0 })
        .collect();

    let meta = DocMeta { title: Some(subject.clone()), ..Default::default() };
    (MailDoc { kind: MailKind::Email, subject, headers, body, attachments }, meta)
}

/// Parse iCalendar .ics calendar invites.
pub fn parse_ics(data: &[u8]) -> (MailDoc, DocMeta) {
    let text = String::from_utf8_lossy(data).replace("\r\n", "\n");
    let mut subject = "Calendar Event".to_string();
    let mut headers = Vec::new();
    let mut body = Vec::new();
    let mut attendees = Vec::new();

    for raw in text.lines() {
        let line = raw.trim();
        if let Some(v) = line.strip_prefix("SUMMARY:") { subject = unescape_ics(v); }
        else if let Some(v) = line.strip_prefix("DTSTART") {
            if let Some((_, val)) = v.split_once(':') { headers.push(("Start".to_string(), format_ics_date(val))); }
        } else if let Some(v) = line.strip_prefix("DTEND") {
            if let Some((_, val)) = v.split_once(':') { headers.push(("End".to_string(), format_ics_date(val))); }
        } else if let Some(v) = line.strip_prefix("LOCATION:") { headers.push(("Location".to_string(), unescape_ics(v))); }
        else if let Some(v) = line.strip_prefix("ORGANIZER") {
            if let Some((_, val)) = v.split_once(':') { headers.push(("Organizer".to_string(), val.trim_start_matches("MAILTO:").trim_start_matches("mailto:").to_string())); }
        } else if let Some(v) = line.strip_prefix("ATTENDEE") {
            if let Some((_, val)) = v.split_once(':') { attendees.push(val.trim_start_matches("MAILTO:").trim_start_matches("mailto:").to_string()); }
        } else if let Some(v) = line.strip_prefix("DESCRIPTION:") {
            for p in unescape_ics(v).split("\n\n") {
                if !p.trim().is_empty() {
                    body.push(Block::Paragraph { runs: vec![Run::plain(p.trim())], align: Align::Left, indent: 0.0 });
                }
            }
        }
    }
    if !attendees.is_empty() {
        headers.push(("Attendees".to_string(), attendees.join(", ")));
    }
    let meta = DocMeta { title: Some(subject.clone()), ..Default::default() };
    (MailDoc { kind: MailKind::Event, subject, headers, body, attachments: Vec::new() }, meta)
}

/// Parse vCard .vcf contact cards.
pub fn parse_vcf(data: &[u8]) -> (MailDoc, DocMeta) {
    let text = String::from_utf8_lossy(data).replace("\r\n", "\n");
    let mut subject = "Contact Card".to_string();
    let mut headers = Vec::new();
    let mut body = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(v) = line.strip_prefix("FN:") { subject = v.to_string(); }
        else if let Some(v) = line.strip_prefix("ORG:") { headers.push(("Organization".to_string(), v.replace(';', " · "))); }
        else if let Some(v) = line.strip_prefix("TITLE:") { headers.push(("Title".to_string(), v.to_string())); }
        else if line.starts_with("EMAIL") {
            if let Some((_, v)) = line.split_once(':') { headers.push(("Email".to_string(), v.to_string())); }
        } else if line.starts_with("TEL") {
            if let Some((_, v)) = line.split_once(':') { headers.push(("Phone".to_string(), v.to_string())); }
        } else if line.starts_with("ADR") {
            if let Some((_, v)) = line.split_once(':') {
                let parts: Vec<&str> = v.split(';').filter(|s| !s.is_empty()).collect();
                if !parts.is_empty() { headers.push(("Address".to_string(), parts.join(", "))); }
            }
        } else if let Some(v) = line.strip_prefix("NOTE:") {
            body.push(Block::Paragraph { runs: vec![Run::plain(unescape_ics(v))], align: Align::Left, indent: 0.0 });
        }
    }
    let meta = DocMeta { title: Some(subject.clone()), ..Default::default() };
    (MailDoc { kind: MailKind::Contact, subject, headers, body, attachments: Vec::new() }, meta)
}

fn format_ics_date(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 15 && s.as_bytes()[8] == b'T' {
        format!("{}-{}-{} {}:{} {}", &s[0..4], &s[4..6], &s[6..8], &s[9..11], &s[11..13], if s.ends_with('Z') { "UTC" } else { "" }).trim().to_string()
    } else if s.len() >= 8 {
        format!("{}-{}-{}", &s[0..4], &s[4..6], &s[6..8])
    } else {
        s.to_string()
    }
}

fn unescape_ics(s: &str) -> String {
    s.replace("\\n", "\n").replace("\\,", ",").replace("\\;", ";").replace("\\\\", "\\")
}

fn extract_param(header: &str, name: &str) -> Option<String> {
    let lower = header.to_ascii_lowercase();
    let needle = format!("{}=", name.to_ascii_lowercase());
    let idx = lower.find(&needle)?;
    let rest = &header[idx + needle.len()..];
    if let Some(stripped) = rest.strip_prefix('"') {
        let end = stripped.find('"')?;
        Some(stripped[..end].to_string())
    } else {
        let end = rest.find(|c: char| c == ';' || c.is_whitespace()).unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }
}

fn decode_qp(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'=' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'\n' { i += 2; continue; }
            if i + 2 < bytes.len() {
                if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn decode_base64(s: &str) -> Vec<u8> {
    let tbl = |c: u8| -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let clean: Vec<u8> = s.bytes().filter_map(tbl).collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for ch in clean.chunks(4) {
        if ch.len() >= 2 {
            out.push((ch[0] << 2) | (ch[1] >> 4));
        }
        if ch.len() >= 3 {
            out.push((ch[1] << 4) | (ch[2] >> 2));
        }
        if ch.len() >= 4 {
            out.push((ch[2] << 6) | ch[3]);
        }
    }
    out
}

pub fn strip_html_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut in_script = false;
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !in_tag && lower[i..].starts_with("<script") { in_script = true; }
        if !in_tag && lower[i..].starts_with("</script") { in_script = false; }
        if !in_tag && lower[i..].starts_with("<style") { in_script = true; }
        if !in_tag && lower[i..].starts_with("</style") { in_script = false; }

        if bytes[i] == b'<' {
            in_tag = true;
            if lower[i..].starts_with("<br") || lower[i..].starts_with("</p") || lower[i..].starts_with("</div") || lower[i..].starts_with("</li") {
                out.push('\n');
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'>' {
            in_tag = false;
            i += 1;
            continue;
        }
        if !in_tag && !in_script {
            let ch = html[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        } else {
            i += 1;
        }
    }
    crate::formats::xml::decode_entities(&out)
}
