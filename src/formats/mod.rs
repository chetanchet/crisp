pub mod cfb;
pub mod csv;
pub mod doc_legacy;
pub mod docx;
pub mod image;
pub mod odf;
pub mod outlook;
pub mod pdf;
pub mod ppt_legacy;
pub mod pptx;
pub mod rtf;
pub mod text;
pub mod xls_legacy;
pub mod xlsx;
pub mod xml;
pub mod xps;
pub mod zip;

use crate::model::*;
use std::fs;
use std::path::Path;
use std::time::Instant;

pub fn detect_format(path: &Path, data: &[u8]) -> DocFormat {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    // Magic-byte sniffing first for reliability
    if data.starts_with(b"%PDF-") {
        return DocFormat::Pdf;
    }
    if data.starts_with(b"{\\rtf") {
        return DocFormat::Rtf;
    }
    if data.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])
        || (data.len() >= 54 && data.starts_with(b"BM"))
        || data.starts_with(b"P6\n")
        || data.starts_with(b"P5\n")
    {
        return DocFormat::Image;
    }
    // OneNote section signature (E4 52 5C 7B ...)
    if data.len() >= 16 && data[..4] == [0xE4, 0x52, 0x5C, 0x7B] {
        return DocFormat::OneNote;
    }

    // Extension match
    match ext.as_str() {
        "pdf" => DocFormat::Pdf,
        "docx" | "docm" | "dotx" | "dotm" => DocFormat::Docx,
        "doc" | "dot" => DocFormat::Doc,
        "rtf" => DocFormat::Rtf,
        "odt" | "ott" => DocFormat::Odt,
        "xlsx" | "xlsm" | "xltx" | "xltm" => DocFormat::Xlsx,
        "xls" | "xlt" => DocFormat::Xls,
        "xlsb" => DocFormat::Xlsb,
        "ods" | "ots" => DocFormat::Ods,
        "csv" => DocFormat::Csv,
        "tsv" => DocFormat::Tsv,
        "pptx" | "pptm" | "potx" | "potm" | "ppsx" | "ppsm" => DocFormat::Pptx,
        "ppt" | "pps" | "pot" => DocFormat::Ppt,
        "odp" | "otp" => DocFormat::Odp,
        "msg" => DocFormat::Msg,
        "eml" => DocFormat::Eml,
        "ics" | "ical" => DocFormat::Ics,
        "vcf" | "vcard" => DocFormat::Vcf,
        "xps" | "oxps" => DocFormat::Xps,
        "vsdx" | "vsdm" => DocFormat::Vsdx,
        "epub" => DocFormat::Epub,
        "one" | "onetoc2" => DocFormat::OneNote,
        "md" | "markdown" | "mkd" => DocFormat::Markdown,
        "html" | "htm" | "xhtml" => DocFormat::Html,
        "png" | "bmp" | "ppm" | "pgm" => DocFormat::Image,
        "json" | "xml" | "yaml" | "yml" | "toml" | "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "go" | "java" | "sh" | "sql" | "css" | "ini" | "cfg" => DocFormat::Code,
        "txt" | "log" | "readme" => DocFormat::Text,
        _ => {
            // Sniff ZIP containers (OOXML / ODF / XPS / EPUB)
            if data.starts_with(&[0x50, 0x4B, 0x03, 0x04]) {
                if let Ok(z) = zip::ZipArchive::open(data) {
                    if z.has("word/document.xml") { return DocFormat::Docx; }
                    if z.has("xl/workbook.xml") { return DocFormat::Xlsx; }
                    if z.has("xl/workbook.bin") { return DocFormat::Xlsb; }
                    if z.has("ppt/presentation.xml") { return DocFormat::Pptx; }
                    if z.has("visio/pages/pages.xml") { return DocFormat::Vsdx; }
                    if z.has("FixedDocumentSequence.fdseq") { return DocFormat::Xps; }
                    if let Some(m) = z.read_text("mimetype") {
                        if m.contains("opendocument.text") { return DocFormat::Odt; }
                        if m.contains("opendocument.spreadsheet") { return DocFormat::Ods; }
                        if m.contains("opendocument.presentation") { return DocFormat::Odp; }
                        if m.contains("epub") { return DocFormat::Epub; }
                    }
                }
            }
            // Sniff OLE2 CFB containers
            if cfb::is_cfb(data) {
                if let Ok(c) = cfb::Cfb::open(data) {
                    if c.entries.iter().any(|e| e.name.eq_ignore_ascii_case("WordDocument")) { return DocFormat::Doc; }
                    if c.entries.iter().any(|e| e.name.eq_ignore_ascii_case("Workbook") || e.name.eq_ignore_ascii_case("Book")) { return DocFormat::Xls; }
                    if c.entries.iter().any(|e| e.name.eq_ignore_ascii_case("PowerPoint Document")) { return DocFormat::Ppt; }
                    if c.entries.iter().any(|e| e.name.starts_with("__substg1.0_")) { return DocFormat::Msg; }
                }
            }
            // UTF-8 text heuristic
            let sample = &data[..data.len().min(2048)];
            let nul_count = sample.iter().filter(|&&b| b == 0).count();
            if nul_count == 0 && std::str::from_utf8(sample).is_ok() {
                DocFormat::Text
            } else {
                DocFormat::Binary
            }
        }
    }
}

pub fn load_document(path_str: &str) -> Result<Document, String> {
    let t0 = Instant::now();
    let path = Path::new(path_str);
    let data = fs::read(path).map_err(|e| format!("cannot read '{}': {}", path_str, e))?;
    let file_size = data.len() as u64;
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path_str.to_string());
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let format = detect_format(path, &data);
    let (content, mut meta) = match format {
        DocFormat::Pdf => {
            let (p, m) = pdf::parse_pdf(&data)?;
            (DocumentContent::Pdf(p), m)
        }
        DocFormat::Docx => {
            let (d, m) = docx::parse_docx(&data)?;
            (DocumentContent::Rich(d), m)
        }
        DocFormat::Doc => {
            let (d, m) = doc_legacy::parse_doc_legacy(&data)?;
            (DocumentContent::Rich(d), m)
        }
        DocFormat::Rtf => {
            let (d, m) = rtf::parse_rtf(&data);
            (DocumentContent::Rich(d), m)
        }
        DocFormat::Odt => {
            let (d, m) = odf::parse_odt(&data)?;
            (DocumentContent::Rich(d), m)
        }
        DocFormat::Xlsx => {
            let (w, m) = xlsx::parse_xlsx(&data)?;
            (DocumentContent::Spreadsheet(w), m)
        }
        DocFormat::Xls => {
            let (w, m) = xls_legacy::parse_xls_legacy(&data)?;
            (DocumentContent::Spreadsheet(w), m)
        }
        DocFormat::Xlsb => {
            let (w, m) = xps::parse_xlsb(&data)?;
            (DocumentContent::Spreadsheet(w), m)
        }
        DocFormat::Ods => {
            let (w, m) = odf::parse_ods(&data)?;
            (DocumentContent::Spreadsheet(w), m)
        }
        DocFormat::Csv => {
            let (w, m) = csv::parse_csv(&data, &name, false);
            (DocumentContent::Spreadsheet(w), m)
        }
        DocFormat::Tsv => {
            let (w, m) = csv::parse_csv(&data, &name, true);
            (DocumentContent::Spreadsheet(w), m)
        }
        DocFormat::Pptx => {
            let (d, m) = pptx::parse_pptx(&data)?;
            (DocumentContent::Presentation(d), m)
        }
        DocFormat::Ppt => {
            let (d, m) = ppt_legacy::parse_ppt_legacy(&data)?;
            (DocumentContent::Presentation(d), m)
        }
        DocFormat::Odp => {
            let (d, m) = odf::parse_odp(&data)?;
            (DocumentContent::Presentation(d), m)
        }
        DocFormat::Msg => {
            let (mail, m) = outlook::parse_msg(&data)?;
            (DocumentContent::Mail(mail), m)
        }
        DocFormat::Eml => {
            let (mail, m) = outlook::parse_eml(&data);
            (DocumentContent::Mail(mail), m)
        }
        DocFormat::Ics => {
            let (mail, m) = outlook::parse_ics(&data);
            (DocumentContent::Mail(mail), m)
        }
        DocFormat::Vcf => {
            let (mail, m) = outlook::parse_vcf(&data);
            (DocumentContent::Mail(mail), m)
        }
        DocFormat::Xps => {
            let (p, m) = xps::parse_xps(&data)?;
            (DocumentContent::Pdf(p), m)
        }
        DocFormat::Vsdx => {
            let (d, m) = xps::parse_vsdx(&data)?;
            (DocumentContent::Rich(d), m)
        }
        DocFormat::Epub => {
            let (d, m) = xps::parse_epub(&data)?;
            (DocumentContent::Rich(d), m)
        }
        DocFormat::Markdown => {
            let (d, m) = text::parse_markdown(&data);
            (DocumentContent::Rich(d), m)
        }
        DocFormat::Html => {
            let (d, m) = text::parse_html(&data);
            (DocumentContent::Rich(d), m)
        }
        DocFormat::Code => {
            let (d, m) = text::parse_plain_text(&data, true, &ext);
            (DocumentContent::Rich(d), m)
        }
        DocFormat::Text => {
            let (d, m) = text::parse_plain_text(&data, false, &ext);
            (DocumentContent::Rich(d), m)
        }
        DocFormat::Image => {
            if let Some(img) = image::decode_image(&data) {
                (DocumentContent::Image(img), DocMeta::default())
            } else {
                (DocumentContent::Hex(text::parse_hex(&data, "Image (unsupported encoding)")), DocMeta::default())
            }
        }
        DocFormat::OneNote => {
            let h = text::parse_hex(&data, "Microsoft OneNote (.one) — extracted readable fragments & binary structure");
            (DocumentContent::Hex(h), DocMeta::default())
        }
        DocFormat::Binary => {
            let h = text::parse_hex(&data, "Binary file — hexadecimal & printable strings view");
            (DocumentContent::Hex(h), DocMeta::default())
        }
    };

    meta.file_size = file_size;
    meta.parse_us = t0.elapsed().as_micros() as u64;

    Ok(Document {
        path: path_str.to_string(),
        name,
        format,
        meta,
        content,
    })
}
