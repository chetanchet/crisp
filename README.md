<p align="center">
  <img src="./docs/banner.svg" alt="Crisp — Ultra-light universal Microsoft 365 & PDF document viewer in Rust" width="100%" />
</p>

<p align="center">
  <a href="https://chetanchet.github.io/crisp/"><img src="https://img.shields.io/badge/Landing_Page-chetanchet.github.io%2Fcrisp-1D4ED8?style=for-the-badge" alt="Landing Page" /></a>
  <img src="https://img.shields.io/badge/binary-687_KB-047857?style=for-the-badge" alt="687 KB binary" />
  <img src="https://img.shields.io/badge/idle_PSS-3.86_MB-2563EB?style=for-the-badge" alt="3.86 MB idle PSS" />
  <img src="https://img.shields.io/badge/crates.io_deps-0-D97706?style=for-the-badge" alt="0 crates.io deps" />
  <img src="https://img.shields.io/badge/license-MIT-4338CA?style=for-the-badge" alt="MIT License" />
</p>

<p align="center">
  <strong>Crisp</strong> is a blazingly fast, zero-bloat universal document viewer written in pure Rust — opening every major format in the <strong>Microsoft 365 tool suite</strong> plus <strong>PDF</strong> in milliseconds.<br/>
  No Electron. No WebView. No LibreOffice subprocess. No telemetry. One <strong>687 KB</strong> native binary.
</p>

<p align="center">
  <a href="https://chetanchet.github.io/crisp/"><strong>Live Website</strong></a> ·
  <a href="#screenshots"><strong>Screenshots</strong></a> ·
  <a href="#supported-formats"><strong>Formats</strong></a> ·
  <a href="#benchmarks"><strong>Benchmarks</strong></a> ·
  <a href="#build--usage"><strong>Build &amp; Usage</strong></a>
</p>

---

## Screenshots

<table>
  <tr>
    <td align="center" width="50%"><strong>PDF — Light Mode (default)</strong></td>
    <td align="center" width="50%"><strong>PDF — Dark Mode (1-click / Ctrl+D)</strong></td>
  </tr>
  <tr>
    <td><img src="./docs/crisp-pdf-light.png" alt="Crisp PDF Light Mode" width="100%" /></td>
    <td><img src="./docs/crisp-pdf-dark.png" alt="Crisp PDF Dark Mode" width="100%" /></td>
  </tr>
  <tr>
    <td align="center"><strong>Excel (.xlsx / .xls / .ods / .csv)</strong></td>
    <td align="center"><strong>PowerPoint (.pptx / .ppt / .odp)</strong></td>
  </tr>
  <tr>
    <td><img src="./docs/crisp-xlsx.png" alt="Crisp Excel Spreadsheet Viewer" width="100%" /></td>
    <td><img src="./docs/crisp-pptx.png" alt="Crisp PowerPoint Deck Viewer" width="100%" /></td>
  </tr>
  <tr>
    <td align="center"><strong>Word (.docx / .doc / .rtf / .odt)</strong></td>
    <td align="center"><strong>Welcome Screen</strong></td>
  </tr>
  <tr>
    <td><img src="./docs/crisp-docx.png" alt="Crisp Word Document Viewer" width="100%" /></td>
    <td><img src="./docs/crisp-welcome.png" alt="Crisp Welcome Screen" width="100%" /></td>
  </tr>
</table>

---

## Benchmarks

<p align="center">
  <img src="./docs/benchmarks.svg" alt="Size and memory comparison vs heavy document suites" width="100%" />
</p>

Measured directly on Linux x86_64 (`cargo build --release` with `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`, memory from `/proc/<pid>/smaps_rollup`):

| Metric | Measured Value |
| --- | ---: |
| **Stripped release binary** | **687 KB (0.67 MB)** |
| **GUI idle memory (2-page PDF open)** | **3.86 MB PSS** *(4.86 MB RSS)* |
| **Headless batch RSS (all 19 formats)** | **2.31 MB RSS** |
| **Total parse time (19 sample files)** | **9.13 ms** |
| **Idle CPU usage** | **0.0%** (`poll()` on X11 fd) |
| **crates.io dependencies** | **0** *(pure `std` + system `libX11`, `libXft`, `libfontconfig`, `libz`)* |
| **External CLI subprocesses** | **0** |

### Per-Format Parse Times (`crisp --bench samples/*`)

| File | Format | Size | Parse Time | Summary |
| --- | --- | ---: | ---: | --- |
| `Legacy_Ledger.xls` | XLS (BIFF8) | 9.5 KB | **0.06 ms** | 1 sheet · 3 rows |
| `Metrics.csv` | CSV | 211 B | **0.06 ms** | 1 sheet · 5 rows |
| `OpenDoc_Deck.odp` | ODP | 473 B | **0.06 ms** | 1 slide |
| `OpenDoc_Note.odt` | ODT | 455 B | **0.06 ms** | 2 blocks · 11 words |
| `Quarterly_Sync.eml` | EML | 636 B | **0.06 ms** | 1 attachment |
| `Design_Review.ics` | ICS | 372 B | **0.07 ms** | Calendar event |
| `Release_Notes.rtf` | RTF | 633 B | **0.08 ms** | 6 blocks · 65 words |
| `Launch_Email.msg` | MSG (OLE2) | 22.0 KB | **0.09 ms** | MAPI headers + body |
| `Legacy_Memo.doc` | DOC (OLE2) | 13.5 KB | **0.17 ms** | FIB piece table · 5 blocks |
| `Fixed_Report.xps` | XPS | 500 B | **0.17 ms** | 1 fixed page |
| `Architecture_Flow.vsdx` | VSDX | 393 B | **0.21 ms** | 5 blocks · 14 words |
| `Legacy_Deck.ppt` | PPT (OLE2) | 5.5 KB | **0.27 ms** | 2 slides |
| `Q4_Executive_Brief.pdf` | PDF 1.7 | 2.5 KB | **0.36 ms** | 2 pages · 207 words |
| `Financial_Model.xlsx` | XLSX | 3.0 KB | **0.59 ms** | 2 sheets · 12 rows |
| `Product_Launch.pptx` | PPTX | 3.4 KB | **0.62 ms** | 3 slides · speaker notes |
| `Architecture_Spec.docx` | DOCX | 3.0 KB | **3.89 ms** | 11 blocks · embedded PNG |

---

## Supported Formats

| Family | Extensions | Native Pure-Rust Engine |
| --- | --- | --- |
| **Fixed Layout** | `.pdf`, `.xps`, `.oxps` | XRef tables & PDF 1.5+ xref streams, `ObjStm`, `FlateDecode` + PNG predictors, `ASCIIHex`/`ASCII85`, `ToUnicode` CMap, WinAnsi/MacRoman, vector paths & positioned text |
| **Word & Rich Text** | `.docx`, `.docm`, `.dotx`, `.dotm`, `.doc`, `.dot`, `.rtf`, `.odt`, `.epub` | OOXML WordprocessingML (styles, bold/italic/underline/strike/color/highlight, proportional tables, lists, links, headers/footers, embedded PNG/BMP), OLE2 Word 97–2003 FIB + `Clx`/`PlcPcd` piece table, RTF tokenizer, ODT, EPUB |
| **Excel & Tabular** | `.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.xls`, `.xlt`, `.xlsb`, `.ods`, `.csv`, `.tsv` | OOXML SpreadsheetML (multi-sheet, shared strings, styles, Excel serial dates, currency/percent, formulas bar, frozen pane, merged cells), OLE2 BIFF8 (`BoundSheet8`, `SST`+`CONTINUE`, `NUMBER`, `RK`, `MULRK`, `LABELSST`, `FORMULA`), XLSB strings, ODS, RFC 4180 CSV/TSV |
| **PowerPoint** | `.pptx`, `.pptm`, `.potx`, `.potm`, `.ppsx`, `.ppt`, `.pps`, `.odp` | OOXML PresentationML (16:9 canvas, theme colors, rounded rects, ellipses, lines, tables, embedded images, thumbnail sidebar, speaker notes drawer), OLE2 binary record walker (`TextCharsAtom`/`TextBytesAtom`), ODP |
| **Outlook & PIM** | `.msg`, `.eml`, `.ics`, `.vcf` | OLE2 MAPI `__substg1.0_*` properties + attachments, RFC 5322 MIME multipart (base64 & quoted-printable), iCalendar `VEVENT`, vCard contacts |
| **Diagrams & Notes** | `.vsdx`, `.vsdm`, `.one`, `.onetoc2` | Visio XML page/text extractor; OneNote signature detection + readable fragment & hex inspector |
| **Markup & Code** | `.md`, `.html`, `.htm`, `.json`, `.xml`, `.yaml`, `.toml`, `.txt`, `.log`, source code | Styled Markdown (headings, bold/italic/code, tables, quotes, fenced blocks), clean HTML reader, monospace code view |
| **Images** | `.png`, `.bmp`, `.ppm`, `.pgm` | Pure-Rust PNG (via system zlib + all 5 scanline filters), 24/32-bit BMP, Netpbm decoder |

> Automatic **magic-byte + container sniffing** detects misnamed files (e.g., a `.docx` or `.pdf` without an extension) reliably.

---

## Build & Usage

### Prerequisites (Linux)

```bash
# Debian / Ubuntu
sudo apt-get install build-essential libx11-dev libxft-dev libfontconfig1-dev zlib1g-dev
```

### Build

```bash
git clone https://github.com/chetanchet/crisp.git
cd crisp
cargo build --release
```

The stripped binary is placed at `./target/release/crisp` (**687 KB**).

### GUI Mode

```bash
# Launch welcome screen
./target/release/crisp

# Open one or more files in tabs
./target/release/crisp Q4_Executive_Brief.pdf Financial_Model.xlsx Product_Launch.pptx

# Start in dark mode or jump directly to page/slide/sheet N
./target/release/crisp --dark --unit 2 Product_Launch.pptx
```

### Headless CLI Mode

```bash
./target/release/crisp --inspect report.pdf         # Format, metadata, summary, parse time
./target/release/crisp --text memo.doc              # Extract plain text to stdout
./target/release/crisp --csv model.xlsx > out.csv   # Export first sheet to CSV
./target/release/crisp --bench samples/*            # Benchmark parse speed & RSS
./target/release/crisp --capture out.png doc.docx   # Render first frame to PNG & exit
./target/release/crisp --formats                    # List all supported formats
```

### Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl + O` | Open file prompt |
| `Ctrl + F` | Focus search bar (highlights matches) |
| `Ctrl + D` | Toggle Light / Dark theme |
| `Ctrl + B` | Toggle left sidebar (Pages / Slides / Outline / Sheets) |
| `Ctrl + W` | Close active tab |
| `Ctrl + +` / `−` / `0` | Zoom in / out / reset |
| `↑` `↓` `←` `→` / `PgUp` `PgDn` | Scroll or step slides |
| `Home` / `End` | Jump to top / bottom |
| `Ctrl + Q` | Quit |

---

## Architecture

```
src/
├── main.rs               # CLI flags (--inspect, --text, --csv, --bench, --capture) & GUI launcher
├── model.rs              # Unified Document IR (Rich, Spreadsheet, Presentation, Pdf, Mail, Image, Hex)
├── formats/
│   ├── mod.rs            # Magic-byte + extension + container sniffer & dispatcher
│   ├── zip.rs            # Pure-Rust ZIP / ZIP64 reader + zlib inflate FFI
│   ├── xml.rs            # Tolerant XML DOM parser & entity decoder
│   ├── cfb.rs            # OLE2 Compound File Binary reader (FAT, MiniFAT, directory tree)
│   ├── pdf.rs            # PDF 1.0–2.0 parser, ObjStm, ToUnicode CMap & content-stream interpreter
│   ├── docx.rs           # OOXML WordprocessingML (.docx/.docm/.dotx)
│   ├── doc_legacy.rs     # Legacy Word 97–2003 (.doc) FIB + piece table
│   ├── xlsx.rs           # OOXML SpreadsheetML (.xlsx/.xlsm/.xltx)
│   ├── xls_legacy.rs     # Legacy Excel 97–2003 (.xls) BIFF8 reader
│   ├── pptx.rs           # OOXML PresentationML (.pptx/.pptm/.ppsx) + themes + notes
│   ├── ppt_legacy.rs     # Legacy PowerPoint 97–2003 (.ppt) record walker
│   ├── rtf.rs            # Rich Text Format parser
│   ├── odf.rs            # OpenDocument (.odt, .ods, .odp)
│   ├── outlook.rs        # Outlook .msg (MAPI), .eml (MIME), .ics, .vcf
│   ├── xps.rs            # Microsoft XPS/OXPS, Visio .vsdx, EPUB, XLSB
│   ├── csv.rs            # RFC 4180 CSV/TSV parser
│   ├── image.rs          # Pure-Rust PNG, BMP, PPM/PGM decoder
│   └── text.rs           # Markdown, HTML, code/text, OneNote & binary hex inspector
└── ui/
    ├── mod.rs            # Multi-tab state, shortcuts & 0.0%-CPU poll() event loop
    ├── theme.rs          # Warm paper-desk Light & charcoal Dark themes
    ├── x11.rs            # Double-buffered X11/Xft canvas, font cache & PNG capture
    └── render.rs         # Document renderers, thumbnails, formula bar & speaker notes
```

### Generate Sample Suite & Run Benchmarks

```bash
python3 tests/generate_samples.py
./target/release/crisp --bench samples/*
```

---

## License

MIT © [Chetan](https://github.com/chetanchet)
