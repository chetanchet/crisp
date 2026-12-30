mod formats;
mod model;
mod ui;

use formats::load_document;
use std::env;
use std::time::Instant;

fn print_usage() {
    println!(
        "Crisp v{} — Ultra-lightweight pure-Rust Microsoft 365 & PDF document viewer\n\n\
         USAGE:\n  \
           crisp [OPTIONS] [FILES...]\n\n\
         OPTIONS:\n  \
           --inspect            Print metadata, format details, and parse timing (headless)\n  \
           --text               Extract plain text to stdout (headless)\n  \
           --csv                Export first spreadsheet sheet to CSV (headless)\n  \
           --bench              Benchmark parse time and memory across provided files\n  \
           --dark               Start GUI in dark mode\n  \
           --unit <N>           Open directly on 1-based page/slide/sheet N\n  \
           --size <WxH>         Initial window dimensions (default 1280x800)\n  \
           --capture <out.png>  Render first frame to PNG and exit\n  \
           --formats            List all supported document formats\n  \
           -v, --version        Print version\n  \
           -h, --help           Show this help message",
        env!("CARGO_PKG_VERSION")
    );
}

fn print_formats() {
    println!("Crisp supported formats (zero crates.io dependencies):\n");
    println!("  Fixed Layout : .pdf, .xps, .oxps");
    println!("  Word         : .docx, .docm, .dotx, .dotm, .doc, .dot, .rtf, .odt, .epub");
    println!("  Excel        : .xlsx, .xlsm, .xltx, .xltm, .xls, .xlt, .xlsb, .ods, .csv, .tsv");
    println!("  PowerPoint   : .pptx, .pptm, .potx, .potm, .ppsx, .ppt, .pps, .odp");
    println!("  Outlook / PIM: .msg, .eml, .ics, .vcf");
    println!("  Diagrams     : .vsdx, .vsdm");
    println!("  Notes / Bin  : .one, .onetoc2 (metadata + strings + hex inspector)");
    println!("  Text / Code  : .md, .txt, .html, .htm, .json, .xml, .yaml, .toml, .log, source code");
    println!("  Images       : .png, .bmp, .ppm, .pgm");
}

fn read_rss_kb() -> u64 {
    if let Ok(s) = std::fs::read_to_string("/proc/self/status") {
        for line in s.lines() {
            if let Some(rest) = line.strip_prefix("VmRSS:") {
                if let Some(tok) = rest.split_whitespace().next() {
                    return tok.parse::<u64>().unwrap_or(0);
                }
            }
        }
    }
    0
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut mode_inspect = false;
    let mut mode_text = false;
    let mut mode_csv = false;
    let mut mode_bench = false;
    let mut dark = false;
    let mut initial_unit = 0usize;
    let mut width = 1280i32;
    let mut height = 800i32;
    let mut capture_out: Option<String> = None;
    let mut files: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => { print_usage(); return; }
            "-v" | "--version" => { println!("crisp {}", env!("CARGO_PKG_VERSION")); return; }
            "--formats" => { print_formats(); return; }
            "--inspect" => mode_inspect = true,
            "--text" => mode_text = true,
            "--csv" => mode_csv = true,
            "--bench" => mode_bench = true,
            "--dark" => dark = true,
            "--unit" if i + 1 < args.len() => {
                i += 1;
                initial_unit = args[i].parse::<usize>().unwrap_or(1).saturating_sub(1);
            }
            "--size" if i + 1 < args.len() => {
                i += 1;
                if let Some((w, h)) = args[i].split_once('x') {
                    width = w.parse::<i32>().unwrap_or(1280).clamp(480, 3840);
                    height = h.parse::<i32>().unwrap_or(800).clamp(320, 2160);
                }
            }
            "--capture" if i + 1 < args.len() => {
                i += 1;
                capture_out = Some(args[i].clone());
            }
            a if a.starts_with('-') => {
                eprintln!("crisp: unknown option '{}'", a);
                std::process::exit(2);
            }
            p => files.push(p.to_string()),
        }
        i += 1;
    }

    if mode_inspect {
        for f in &files {
            match load_document(f) {
                Ok(doc) => {
                    println!("File    : {}", doc.path);
                    println!("Format  : {} ({})", doc.format.label(), doc.format.family());
                    println!("Title   : {}", doc.display_title());
                    if let Some(a) = &doc.meta.author { println!("Author  : {}", a); }
                    if let Some(s) = &doc.meta.subject { println!("Subject : {}", s); }
                    println!("Size    : {} bytes", doc.meta.file_size);
                    println!("Summary : {}", doc.summary_stats());
                    println!("Parsed  : {:.3} ms ({} µs)", doc.meta.parse_us as f64 / 1000.0, doc.meta.parse_us);
                    if files.len() > 1 { println!("---"); }
                }
                Err(e) => {
                    eprintln!("crisp: {}: {}", f, e);
                    std::process::exit(1);
                }
            }
        }
        return;
    }

    if mode_text {
        for f in &files {
            match load_document(f) {
                Ok(doc) => print!("{}", doc.to_plain_text()),
                Err(e) => {
                    eprintln!("crisp: {}: {}", f, e);
                    std::process::exit(1);
                }
            }
        }
        return;
    }

    if mode_csv {
        for f in &files {
            match load_document(f) {
                Ok(doc) => match doc.to_csv() {
                    Some(csv) => print!("{}", csv),
                    None => {
                        eprintln!("crisp: '{}' is not a spreadsheet", f);
                        std::process::exit(1);
                    }
                },
                Err(e) => {
                    eprintln!("crisp: {}: {}", f, e);
                    std::process::exit(1);
                }
            }
        }
        return;
    }

    if mode_bench {
        println!("{:<28} {:<8} {:>10} {:>10}  {}", "FILE", "FORMAT", "SIZE", "PARSE", "SUMMARY");
        println!("{}", "-".repeat(86));
        let t_all = Instant::now();
        for f in &files {
            match load_document(f) {
                Ok(doc) => {
                    println!(
                        "{:<28} {:<8} {:>10} {:>8.2}ms  {}",
                        doc.name,
                        doc.format.label(),
                        ui::render::fmt_bytes(doc.meta.file_size),
                        doc.meta.parse_us as f64 / 1000.0,
                        doc.summary_stats(),
                    );
                }
                Err(e) => println!("{:<28} ERR: {}", f, e),
            }
        }
        println!("{}", "-".repeat(86));
        println!(
            "Total: {} files in {:.2} ms · Process RSS: {:.2} MB",
            files.len(),
            t_all.elapsed().as_secs_f64() * 1000.0,
            read_rss_kb() as f64 / 1024.0
        );
        return;
    }

    if let Err(e) = ui::run_gui(&files, dark, width, height, initial_unit, capture_out.as_deref()) {
        eprintln!("crisp: {}", e);
        std::process::exit(1);
    }
}
