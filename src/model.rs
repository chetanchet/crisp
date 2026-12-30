#![allow(dead_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    pub const fn hex(v: u32) -> Self {
        Self {
            r: ((v >> 16) & 0xFF) as u8,
            g: ((v >> 8) & 0xFF) as u8,
            b: (v & 0xFF) as u8,
            a: 255,
        }
    }
    pub fn from_hex_str(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        if s.len() == 6 {
            let v = u32::from_str_radix(s, 16).ok()?;
            Some(Self::hex(v))
        } else if s.len() == 3 {
            let mut b = s.bytes();
            let r = hex_nibble(b.next()?)? * 17;
            let g = hex_nibble(b.next()?)? * 17;
            let bl = hex_nibble(b.next()?)? * 17;
            Some(Self::rgb(r, g, bl))
        } else if s.len() == 8 {
            let v = u32::from_str_radix(s, 16).ok()?;
            Some(Self {
                a: ((v >> 24) & 0xFF) as u8,
                r: ((v >> 16) & 0xFF) as u8,
                g: ((v >> 8) & 0xFF) as u8,
                b: (v & 0xFF) as u8,
            })
        } else {
            None
        }
    }
    pub fn luminance(self) -> f32 {
        (0.2126 * self.r as f32 + 0.7152 * self.g as f32 + 0.0722 * self.b as f32) / 255.0
    }
    pub fn to_x11(self) -> u64 {
        ((self.r as u64) << 16) | ((self.g as u64) << 8) | (self.b as u64)
    }
    pub fn blend_over(self, bg: Color) -> Color {
        if self.a == 255 {
            return self;
        }
        let alpha = self.a as f32 / 255.0;
        let inv = 1.0 - alpha;
        Color::rgb(
            (self.r as f32 * alpha + bg.r as f32 * inv).round() as u8,
            (self.g as f32 * alpha + bg.g as f32 * inv).round() as u8,
            (self.b as f32 * alpha + bg.b as f32 * inv).round() as u8,
        )
    }
}

fn hex_nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocFormat {
    Pdf,
    Docx,
    Doc,
    Rtf,
    Odt,
    Xlsx,
    Xls,
    Xlsb,
    Ods,
    Csv,
    Tsv,
    Pptx,
    Ppt,
    Odp,
    Msg,
    Eml,
    Ics,
    Vcf,
    Xps,
    Vsdx,
    Epub,
    Markdown,
    Html,
    Code,
    Text,
    Image,
    OneNote,
    Binary,
}

impl DocFormat {
    pub fn label(self) -> &'static str {
        match self {
            DocFormat::Pdf => "PDF",
            DocFormat::Docx => "DOCX",
            DocFormat::Doc => "DOC",
            DocFormat::Rtf => "RTF",
            DocFormat::Odt => "ODT",
            DocFormat::Xlsx => "XLSX",
            DocFormat::Xls => "XLS",
            DocFormat::Xlsb => "XLSB",
            DocFormat::Ods => "ODS",
            DocFormat::Csv => "CSV",
            DocFormat::Tsv => "TSV",
            DocFormat::Pptx => "PPTX",
            DocFormat::Ppt => "PPT",
            DocFormat::Odp => "ODP",
            DocFormat::Msg => "MSG",
            DocFormat::Eml => "EML",
            DocFormat::Ics => "ICS",
            DocFormat::Vcf => "VCF",
            DocFormat::Xps => "XPS",
            DocFormat::Vsdx => "VSDX",
            DocFormat::Epub => "EPUB",
            DocFormat::Markdown => "MD",
            DocFormat::Html => "HTML",
            DocFormat::Code => "CODE",
            DocFormat::Text => "TXT",
            DocFormat::Image => "IMG",
            DocFormat::OneNote => "ONE",
            DocFormat::Binary => "BIN",
        }
    }

    pub fn family(self) -> &'static str {
        match self {
            DocFormat::Pdf | DocFormat::Xps => "Fixed Layout",
            DocFormat::Docx | DocFormat::Doc | DocFormat::Rtf | DocFormat::Odt | DocFormat::Epub => "Word Document",
            DocFormat::Xlsx | DocFormat::Xls | DocFormat::Xlsb | DocFormat::Ods | DocFormat::Csv | DocFormat::Tsv => "Spreadsheet",
            DocFormat::Pptx | DocFormat::Ppt | DocFormat::Odp => "Presentation",
            DocFormat::Msg | DocFormat::Eml | DocFormat::Ics | DocFormat::Vcf => "Outlook / PIM",
            DocFormat::Vsdx => "Visio Diagram",
            DocFormat::OneNote => "OneNote",
            DocFormat::Markdown | DocFormat::Html | DocFormat::Code | DocFormat::Text => "Text / Markup",
            DocFormat::Image => "Image",
            DocFormat::Binary => "Binary",
        }
    }

    pub fn accent(self) -> Color {
        match self {
            DocFormat::Pdf | DocFormat::Xps => Color::hex(0xB91C1C),
            DocFormat::Docx | DocFormat::Doc | DocFormat::Rtf | DocFormat::Odt | DocFormat::Epub => Color::hex(0x1D4ED8),
            DocFormat::Xlsx | DocFormat::Xls | DocFormat::Xlsb | DocFormat::Ods | DocFormat::Csv | DocFormat::Tsv => Color::hex(0x047857),
            DocFormat::Pptx | DocFormat::Ppt | DocFormat::Odp => Color::hex(0xC2410C),
            DocFormat::Msg | DocFormat::Eml | DocFormat::Ics | DocFormat::Vcf => Color::hex(0x0F766E),
            DocFormat::Vsdx => Color::hex(0x4338CA),
            DocFormat::OneNote => Color::hex(0x6D28D9),
            DocFormat::Markdown | DocFormat::Html | DocFormat::Code | DocFormat::Text => Color::hex(0x374151),
            DocFormat::Image => Color::hex(0x0369A1),
            DocFormat::Binary => Color::hex(0x4B5563),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Debug, Default)]
pub struct RunStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub mono: bool,
    pub size: f32, // pt, 0.0 = inherit
    pub color: Option<Color>,
    pub bg: Option<Color>,
    pub link: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Run {
    pub text: String,
    pub style: RunStyle,
}

impl Run {
    pub fn plain(text: impl Into<String>) -> Self {
        Self { text: text.into(), style: RunStyle::default() }
    }
    pub fn styled(text: impl Into<String>, style: RunStyle) -> Self {
        Self { text: text.into(), style }
    }
}

#[derive(Clone, Debug, Default)]
pub struct TextPara {
    pub align: Align,
    pub indent: f32,
    pub bullet: Option<String>,
    pub runs: Vec<Run>,
    pub space_before: f32,
    pub space_after: f32,
}

impl TextPara {
    pub fn plain_text(&self) -> String {
        let mut s = String::new();
        for r in &self.runs {
            s.push_str(&r.text);
        }
        s
    }
}

#[derive(Clone, Debug)]
pub struct TableCell {
    pub paras: Vec<TextPara>,
    pub bg: Option<Color>,
    pub is_header: bool,
    pub colspan: usize,
}

impl TableCell {
    pub fn text(&self) -> String {
        self.paras.iter().map(|p| p.plain_text()).collect::<Vec<_>>().join(" ")
    }
}

#[derive(Clone, Debug)]
pub enum Block {
    Heading { level: u8, runs: Vec<Run>, align: Align },
    Paragraph { runs: Vec<Run>, align: Align, indent: f32 },
    ListItem { ordered: bool, index: usize, depth: u8, runs: Vec<Run> },
    Quote { runs: Vec<Run> },
    CodeBlock { lang: String, text: String },
    Table { rows: Vec<Vec<TableCell>>, col_widths: Vec<f32> },
    Rule,
    PageBreak,
    Image { width: u32, height: u32, alt: String, data: Option<RgbaImage> },
}

#[derive(Clone, Debug)]
pub struct OutlineItem {
    pub level: u8,
    pub title: String,
    pub target: usize, // block index, page index, or slide index
}

#[derive(Clone, Debug, Default)]
pub struct RichDoc {
    pub blocks: Vec<Block>,
    pub outline: Vec<OutlineItem>,
    pub header: Option<String>,
    pub footer: Option<String>,
    pub page_count_hint: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CellKind {
    #[default]
    Empty,
    Text,
    Number,
    Bool,
    Error,
    Date,
}

#[derive(Clone, Debug, Default)]
pub struct CellStyle {
    pub bold: bool,
    pub italic: bool,
    pub fg: Option<Color>,
    pub bg: Option<Color>,
    pub align: Align,
    pub num_fmt: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub display: String,
    pub formula: Option<String>,
    pub kind: CellKind,
    pub style: CellStyle,
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<Cell>>,
    pub col_widths: Vec<f32>,
    pub max_cols: usize,
    pub frozen_rows: usize,
    pub merged: Vec<(usize, usize, usize, usize)>, // (r1, c1, r2, c2)
}

#[derive(Clone, Debug, Default)]
pub struct Workbook {
    pub sheets: Vec<Sheet>,
}

#[derive(Clone, Debug)]
pub enum ShapeKind {
    Rect,
    RoundRect,
    Ellipse,
    Line,
    TextBox,
    Table,
    Image,
}

#[derive(Clone, Debug)]
pub struct SlideShape {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub kind: ShapeKind,
    pub fill: Option<Color>,
    pub stroke: Option<Color>,
    pub stroke_w: f32,
    pub paras: Vec<TextPara>,
    pub table: Option<Vec<Vec<TableCell>>>,
    pub image: Option<RgbaImage>,
}

#[derive(Clone, Debug, Default)]
pub struct Slide {
    pub title: String,
    pub bg: Option<Color>,
    pub shapes: Vec<SlideShape>,
    pub notes: String,
}

#[derive(Clone, Debug)]
pub struct Deck {
    pub width: f32,
    pub height: f32,
    pub slides: Vec<Slide>,
}

impl Default for Deck {
    fn default() -> Self {
        Self { width: 960.0, height: 540.0, slides: Vec::new() }
    }
}

#[derive(Clone, Debug)]
pub enum DrawOp {
    FillRect { x: f32, y: f32, w: f32, h: f32, color: Color },
    StrokeRect { x: f32, y: f32, w: f32, h: f32, color: Color, width: f32 },
    Line { x1: f32, y1: f32, x2: f32, y2: f32, color: Color, width: f32 },
    PolyLine { pts: Vec<(f32, f32)>, color: Color, width: f32, closed: bool, fill: Option<Color> },
    Text { x: f32, y: f32, size: f32, text: String, color: Color, bold: bool, italic: bool },
    ImageBox { x: f32, y: f32, w: f32, h: f32, label: String, data: Option<RgbaImage> },
}

#[derive(Clone, Debug)]
pub struct PdfPage {
    pub width: f32,
    pub height: f32,
    pub ops: Vec<DrawOp>,
    pub plain_text: String,
}

#[derive(Clone, Debug, Default)]
pub struct PdfDoc {
    pub pages: Vec<PdfPage>,
    pub version: String,
    pub encrypted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MailKind {
    Email,
    Event,
    Contact,
}

#[derive(Clone, Debug)]
pub struct AttachmentInfo {
    pub name: String,
    pub size: usize,
    pub content_type: String,
}

#[derive(Clone, Debug)]
pub struct MailDoc {
    pub kind: MailKind,
    pub subject: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<Block>,
    pub attachments: Vec<AttachmentInfo>,
}

#[derive(Clone, Debug)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>, // RGBA8 row-major
}

#[derive(Clone, Debug)]
pub struct HexView {
    pub description: String,
    pub size: usize,
    pub hex_lines: Vec<String>,
    pub strings: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum DocumentContent {
    Rich(RichDoc),
    Spreadsheet(Workbook),
    Presentation(Deck),
    Pdf(PdfDoc),
    Mail(MailDoc),
    Image(RgbaImage),
    Hex(HexView),
}

#[derive(Clone, Debug, Default)]
pub struct DocMeta {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub created: Option<String>,
    pub modified: Option<String>,
    pub producer: Option<String>,
    pub file_size: u64,
    pub parse_us: u64,
    pub extra: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct Document {
    pub path: String,
    pub name: String,
    pub format: DocFormat,
    pub meta: DocMeta,
    pub content: DocumentContent,
}

impl Document {
    pub fn display_title(&self) -> &str {
        self.meta.title.as_deref().filter(|s| !s.is_empty()).unwrap_or(&self.name)
    }

    pub fn unit_count(&self) -> usize {
        match &self.content {
            DocumentContent::Pdf(p) => p.pages.len().max(1),
            DocumentContent::Presentation(d) => d.slides.len().max(1),
            DocumentContent::Spreadsheet(w) => w.sheets.len().max(1),
            DocumentContent::Rich(r) => r.page_count_hint.unwrap_or(1).max(1),
            _ => 1,
        }
    }

    pub fn unit_label(&self) -> &'static str {
        match &self.content {
            DocumentContent::Pdf(_) => "page",
            DocumentContent::Presentation(_) => "slide",
            DocumentContent::Spreadsheet(_) => "sheet",
            _ => "section",
        }
    }

    pub fn summary_stats(&self) -> String {
        match &self.content {
            DocumentContent::Pdf(p) => {
                let words: usize = p.pages.iter().map(|pg| pg.plain_text.split_whitespace().count()).sum();
                format!("{} pages · {} words", p.pages.len(), words)
            }
            DocumentContent::Presentation(d) => {
                let notes = d.slides.iter().filter(|s| !s.notes.trim().is_empty()).count();
                if notes > 0 {
                    format!("{} slides · {} with notes", d.slides.len(), notes)
                } else {
                    format!("{} slides", d.slides.len())
                }
            }
            DocumentContent::Spreadsheet(w) => {
                let rows: usize = w.sheets.iter().map(|s| s.rows.len()).sum();
                format!("{} sheets · {} rows", w.sheets.len(), rows)
            }
            DocumentContent::Rich(r) => {
                let words = rich_word_count(&r.blocks);
                format!("{} blocks · {} words", r.blocks.len(), words)
            }
            DocumentContent::Mail(m) => {
                if !m.attachments.is_empty() {
                    format!("{} attachments", m.attachments.len())
                } else {
                    match m.kind {
                        MailKind::Email => "Message".to_string(),
                        MailKind::Event => "Calendar event".to_string(),
                        MailKind::Contact => "Contact card".to_string(),
                    }
                }
            }
            DocumentContent::Image(img) => format!("{} × {} px", img.width, img.height),
            DocumentContent::Hex(h) => format!("{} bytes", h.size),
        }
    }

    pub fn to_plain_text(&self) -> String {
        let mut out = String::new();
        match &self.content {
            DocumentContent::Rich(r) => {
                for b in &r.blocks {
                    match b {
                        Block::Heading { level, runs, .. } => {
                            for _ in 0..*level { out.push('#'); }
                            out.push(' ');
                            push_runs(&mut out, runs);
                            out.push_str("\n\n");
                        }
                        Block::Paragraph { runs, .. } => {
                            push_runs(&mut out, runs);
                            out.push_str("\n\n");
                        }
                        Block::ListItem { ordered, index, depth, runs } => {
                            for _ in 0..*depth { out.push_str("  "); }
                            if *ordered { out.push_str(&format!("{}. ", index)); }
                            else { out.push_str("• "); }
                            push_runs(&mut out, runs);
                            out.push('\n');
                        }
                        Block::Quote { runs } => {
                            out.push_str("> ");
                            push_runs(&mut out, runs);
                            out.push_str("\n\n");
                        }
                        Block::CodeBlock { text, .. } => {
                            out.push_str(text);
                            out.push_str("\n\n");
                        }
                        Block::Table { rows, .. } => {
                            for row in rows {
                                let line: Vec<String> = row.iter().map(|c| c.text()).collect();
                                out.push_str(&line.join("\t"));
                                out.push('\n');
                            }
                            out.push('\n');
                        }
                        Block::Rule => out.push_str("---\n\n"),
                        Block::PageBreak => out.push_str("\n\x0c\n"),
                        Block::Image { alt, width, height, .. } => {
                            out.push_str(&format!("[Image: {} ({}x{})]\n", alt, width, height));
                        }
                    }
                }
            }
            DocumentContent::Spreadsheet(w) => {
                for (si, sheet) in w.sheets.iter().enumerate() {
                    if si > 0 { out.push('\n'); }
                    out.push_str(&format!("=== Sheet: {} ===\n", sheet.name));
                    for row in &sheet.rows {
                        let vals: Vec<&str> = row.iter().map(|c| c.display.as_str()).collect();
                        out.push_str(&vals.join("\t"));
                        out.push('\n');
                    }
                }
            }
            DocumentContent::Presentation(d) => {
                for (i, slide) in d.slides.iter().enumerate() {
                    out.push_str(&format!("=== Slide {} ===\n", i + 1));
                    for sh in &slide.shapes {
                        for p in &sh.paras {
                            let t = p.plain_text();
                            if !t.trim().is_empty() {
                                out.push_str(&t);
                                out.push('\n');
                            }
                        }
                        if let Some(tbl) = &sh.table {
                            for row in tbl {
                                let vals: Vec<String> = row.iter().map(|c| c.text()).collect();
                                out.push_str(&vals.join("\t"));
                                out.push('\n');
                            }
                        }
                    }
                    if !slide.notes.trim().is_empty() {
                        out.push_str(&format!("[Notes: {}]\n", slide.notes.trim()));
                    }
                    out.push('\n');
                }
            }
            DocumentContent::Pdf(p) => {
                for (i, pg) in p.pages.iter().enumerate() {
                    if i > 0 { out.push_str("\n\x0c\n"); }
                    out.push_str(&pg.plain_text);
                    if !pg.plain_text.ends_with('\n') { out.push('\n'); }
                }
            }
            DocumentContent::Mail(m) => {
                out.push_str(&format!("Subject: {}\n", m.subject));
                for (k, v) in &m.headers {
                    out.push_str(&format!("{}: {}\n", k, v));
                }
                out.push('\n');
                let sub = RichDoc { blocks: m.body.clone(), ..Default::default() };
                let tmp = Document {
                    path: String::new(), name: String::new(),
                    format: self.format, meta: DocMeta::default(),
                    content: DocumentContent::Rich(sub),
                };
                out.push_str(&tmp.to_plain_text());
            }
            DocumentContent::Image(img) => {
                out.push_str(&format!("Image {}x{} RGBA ({} bytes)\n", img.width, img.height, img.pixels.len()));
            }
            DocumentContent::Hex(h) => {
                out.push_str(&h.description);
                out.push('\n');
                for s in &h.strings {
                    out.push_str(s);
                    out.push('\n');
                }
            }
        }
        out
    }

    pub fn to_csv(&self) -> Option<String> {
        let DocumentContent::Spreadsheet(w) = &self.content else { return None };
        let sheet = w.sheets.first()?;
        Some(sheet_to_csv(sheet))
    }
}

pub fn sheet_to_csv(sheet: &Sheet) -> String {
    let mut out = String::new();
    for row in &sheet.rows {
        for (i, cell) in row.iter().enumerate() {
            if i > 0 { out.push(','); }
            let s = &cell.display;
            if s.contains(',') || s.contains('"') || s.contains('\n') {
                out.push('"');
                for ch in s.chars() {
                    if ch == '"' { out.push('"'); }
                    out.push(ch);
                }
                out.push('"');
            } else {
                out.push_str(s);
            }
        }
        out.push('\n');
    }
    out
}

pub fn push_runs(out: &mut String, runs: &[Run]) {
    for r in runs {
        out.push_str(&r.text);
    }
}

pub fn rich_word_count(blocks: &[Block]) -> usize {
    let mut count = 0;
    for b in blocks {
        match b {
            Block::Heading { runs, .. } | Block::Paragraph { runs, .. }
            | Block::ListItem { runs, .. } | Block::Quote { runs } => {
                count += runs.iter().map(|r| r.text.split_whitespace().count()).sum::<usize>();
            }
            Block::CodeBlock { text, .. } => count += text.split_whitespace().count(),
            Block::Table { rows, .. } => {
                for row in rows {
                    for cell in row {
                        for p in &cell.paras {
                            count += p.runs.iter().map(|r| r.text.split_whitespace().count()).sum::<usize>();
                        }
                    }
                }
            }
            _ => {}
        }
    }
    count
}
