#![allow(dead_code)]

/// Lightweight, fast, tolerant XML DOM parser built for OOXML, ODF, XPS, HTML snippets, and SVG.
#[derive(Clone, Debug, Default)]
pub struct XmlNode {
    pub tag: String, // local tag name or full tag name
    pub attrs: Vec<(String, String)>,
    pub children: Vec<XmlChild>,
}

#[derive(Clone, Debug)]
pub enum XmlChild {
    Elem(XmlNode),
    Text(String),
}

impl XmlNode {
    pub fn local_name(&self) -> &str {
        match self.tag.rfind(':') {
            Some(i) => &self.tag[i + 1..],
            None => &self.tag,
        }
    }

    pub fn is(&self, local: &str) -> bool {
        self.local_name() == local
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        for (k, v) in &self.attrs {
            if k == name {
                return Some(v.as_str());
            }
        }
        // Fallback: match local attribute name
        for (k, v) in &self.attrs {
            let lk = match k.rfind(':') {
                Some(i) => &k[i + 1..],
                None => k.as_str(),
            };
            if lk == name {
                return Some(v.as_str());
            }
        }
        None
    }

    pub fn child(&self, local: &str) -> Option<&XmlNode> {
        for c in &self.children {
            if let XmlChild::Elem(n) = c {
                if n.is(local) {
                    return Some(n);
                }
            }
        }
        None
    }

    pub fn children_named<'a>(&'a self, local: &'a str) -> impl Iterator<Item = &'a XmlNode> + 'a {
        self.children.iter().filter_map(move |c| match c {
            XmlChild::Elem(n) if n.is(local) => Some(n),
            _ => None,
        })
    }

    pub fn elem_children(&self) -> impl Iterator<Item = &XmlNode> {
        self.children.iter().filter_map(|c| match c {
            XmlChild::Elem(n) => Some(n),
            _ => None,
        })
    }

    pub fn find_descendant(&self, local: &str) -> Option<&XmlNode> {
        for c in &self.children {
            if let XmlChild::Elem(n) = c {
                if n.is(local) {
                    return Some(n);
                }
                if let Some(found) = n.find_descendant(local) {
                    return Some(found);
                }
            }
        }
        None
    }

    pub fn text_content(&self) -> String {
        let mut s = String::new();
        self.collect_text(&mut s);
        s
    }

    fn collect_text(&self, out: &mut String) {
        for c in &self.children {
            match c {
                XmlChild::Text(t) => out.push_str(t),
                XmlChild::Elem(n) => n.collect_text(out),
            }
        }
    }
}

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(rel) = s[i..].find(';').filter(|&r| r <= 12) {
                let ent = &s[i + 1..i + rel];
                let decoded = match ent {
                    "amp" => Some("&".to_string()),
                    "lt" => Some("<".to_string()),
                    "gt" => Some(">".to_string()),
                    "quot" => Some("\"".to_string()),
                    "apos" => Some("'".to_string()),
                    "nbsp" => Some("\u{00A0}".to_string()),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                        u32::from_str_radix(&ent[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string())
                    }
                    _ if ent.starts_with('#') => {
                        ent[1..].parse::<u32>()
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string())
                    }
                    _ => None,
                };
                if let Some(d) = decoded {
                    out.push_str(&d);
                    i += rel + 1;
                    continue;
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub fn parse_xml(input: &str) -> Option<XmlNode> {
    let mut root = XmlNode { tag: "__root__".to_string(), ..Default::default() };
    let mut stack: Vec<XmlNode> = vec![root];
    let bytes = input.as_bytes();
    let n = bytes.len();
    let mut i = 0;

    // Skip UTF-8 BOM
    if input.starts_with('\u{FEFF}') {
        i = 3;
    }

    while i < n {
        if bytes[i] == b'<' {
            // Comment
            if i + 4 <= n && &bytes[i..i + 4] == b"<!--" {
                if let Some(end) = input[i + 4..].find("-->") {
                    i += 4 + end + 3;
                    continue;
                } else {
                    break;
                }
            }
            // CDATA
            if i + 9 <= n && &bytes[i..i + 9] == b"<![CDATA[" {
                if let Some(end) = input[i + 9..].find("]]>") {
                    let txt = &input[i + 9..i + 9 + end];
                    if let Some(top) = stack.last_mut() {
                        top.children.push(XmlChild::Text(txt.to_string()));
                    }
                    i += 9 + end + 3;
                    continue;
                } else {
                    break;
                }
            }
            // Processing instruction / XML decl / DOCTYPE
            if i + 2 <= n && (bytes[i + 1] == b'?' || bytes[i + 1] == b'!') {
                let closer = if bytes[i + 1] == b'?' { "?>" } else { ">" };
                if let Some(end) = input[i + 2..].find(closer) {
                    i += 2 + end + closer.len();
                    continue;
                } else {
                    break;
                }
            }
            // Closing tag
            if i + 2 <= n && bytes[i + 1] == b'/' {
                let start = i + 2;
                let end = match input[start..].find('>') {
                    Some(e) => start + e,
                    None => break,
                };
                let close_name = input[start..end].trim();
                if stack.len() > 1 {
                    // Pop matching tag (tolerant to minor mismatches)
                    let mut match_idx = None;
                    for j in (1..stack.len()).rev() {
                        if stack[j].tag == close_name
                            || stack[j].local_name() == close_name.rsplit(':').next().unwrap_or(close_name)
                        {
                            match_idx = Some(j);
                            break;
                        }
                    }
                    if let Some(idx) = match_idx {
                        while stack.len() > idx {
                            let node = stack.pop().unwrap();
                            if let Some(parent) = stack.last_mut() {
                                parent.children.push(XmlChild::Elem(node));
                            }
                        }
                    }
                }
                i = end + 1;
                continue;
            }
            // Opening / self-closing tag
            i += 1;
            while i < n && bytes[i].is_ascii_whitespace() { i += 1; }
            let name_start = i;
            while i < n && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/' {
                i += 1;
            }
            let tag = input[name_start..i].to_string();
            let mut attrs = Vec::new();
            let mut self_close = false;

            while i < n {
                while i < n && bytes[i].is_ascii_whitespace() { i += 1; }
                if i >= n { break; }
                if bytes[i] == b'>' {
                    i += 1;
                    break;
                }
                if bytes[i] == b'/' {
                    self_close = true;
                    if let Some(end) = input[i..].find('>') {
                        i += end + 1;
                    } else {
                        i = n;
                    }
                    break;
                }
                let a_start = i;
                while i < n && bytes[i] != b'=' && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/' {
                    i += 1;
                }
                let aname = input[a_start..i].to_string();
                while i < n && bytes[i].is_ascii_whitespace() { i += 1; }
                let mut aval = String::new();
                if i < n && bytes[i] == b'=' {
                    i += 1;
                    while i < n && bytes[i].is_ascii_whitespace() { i += 1; }
                    if i < n && (bytes[i] == b'"' || bytes[i] == b'\'') {
                        let q = bytes[i];
                        i += 1;
                        let v_start = i;
                        while i < n && bytes[i] != q { i += 1; }
                        aval = decode_entities(&input[v_start..i]);
                        if i < n { i += 1; }
                    } else {
                        let v_start = i;
                        while i < n && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                            i += 1;
                        }
                        aval = decode_entities(&input[v_start..i]);
                    }
                }
                if !aname.is_empty() {
                    attrs.push((aname, aval));
                }
            }

            if !tag.is_empty() {
                let node = XmlNode { tag, attrs, children: Vec::new() };
                if self_close {
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(XmlChild::Elem(node));
                    }
                } else {
                    stack.push(node);
                }
            }
        } else {
            let start = i;
            while i < n && bytes[i] != b'<' { i += 1; }
            let raw = &input[start..i];
            if !raw.is_empty() {
                let decoded = decode_entities(raw);
                if let Some(top) = stack.last_mut() {
                    top.children.push(XmlChild::Text(decoded));
                }
            }
        }
    }

    // Close any remaining unclosed tags
    while stack.len() > 1 {
        let node = stack.pop().unwrap();
        if let Some(parent) = stack.last_mut() {
            parent.children.push(XmlChild::Elem(node));
        }
    }
    root = stack.pop()?;
    if root.children.len() == 1 {
        if let XmlChild::Elem(e) = root.children.remove(0) {
            return Some(e);
        }
    }
    for c in root.children {
        if let XmlChild::Elem(e) = c {
            return Some(e);
        }
    }
    None
}
