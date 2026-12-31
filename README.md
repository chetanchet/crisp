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
  <a href="#installation--build"><strong>Install &amp; Usage</strong></a>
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

## Installation & Build

Crisp uses a native **X11/Xft** GUI and zero `crates.io` dependencies — only standard system libraries (`libX11`, `libXft`, `libfontconfig`, and `zlib`) are required.

| Platform | Architecture | Method | Status |
| --- | --- | --- | --- |
| **Linux** | `x86_64` · `aarch64` (ARM64) | Native binary (`cargo build --release`) | Supported |
| **macOS** | `x86_64` (Intel) · `arm64` (Apple Silicon) | Native binary + XQuartz (`brew install --cask xquartz`) | Supported |
| **Windows** | `x86_64` · `ARM64` | WSL2 + Ubuntu (WSLg displays native GUI windows) | Supported |

---

### Linux (`x86_64` & `ARM64 / aarch64`)

#### 1. Install build tools & system libraries

```bash
# Debian / Ubuntu (x86_64 & arm64)
sudo apt-get update
sudo apt-get install -y build-essential curl git libx11-dev libxft-dev libfontconfig1-dev zlib1g-dev

# Fedora / RHEL (x86_64 & aarch64)
sudo dnf groupinstall -y "Development Tools"
sudo dnf install -y git libX11-devel libXft-devel fontconfig-devel zlib-devel

# Arch Linux (x86_64 & aarch64)
sudo pacman -S --needed base-devel git libx11 libxft fontconfig zlib

# Alpine Linux (x86_64 & aarch64)
sudo apk add build-base git libx11-dev libxft-dev fontconfig-dev zlib-dev
```

#### 2. Install Rust (if not already installed)

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
```

#### 3. Clone, build & install Crisp

```bash
git clone https://github.com/chetanchet/crisp.git
cd crisp

# Native build (auto-targets x86_64 or aarch64)
cargo build --release

# Install onto your PATH
sudo install -m 755 target/release/crisp /usr/local/bin/crisp
# (or without sudo: install -Dm755 target/release/crisp ~/.local/bin/crisp)

crisp --version
```

<details>
<summary><strong>Explicit target / cross-compilation flags (Linux x86_64 ↔ ARM64)</strong></summary>

```bash
# Linux x86_64
rustup target add x86_64-unknown-linux-gnu
cargo build --release --target x86_64-unknown-linux-gnu
# Output: target/x86_64-unknown-linux-gnu/release/crisp

# Linux ARM64 (Apple Silicon VM, Raspberry Pi OS 64-bit, AWS Graviton, etc.)
rustup target add aarch64-unknown-linux-gnu
cargo build --release --target aarch64-unknown-linux-gnu
# Output: target/aarch64-unknown-linux-gnu/release/crisp
```

> When cross-compiling from x86_64 to ARM64 (or vice versa), install the matching cross-linker (e.g., `gcc-aarch64-linux-gnu`) and multiarch `-dev` packages (`libx11-dev:arm64`, `libxft-dev:arm64`, `libfontconfig1-dev:arm64`, `zlib1g-dev:arm64`), and set `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc`.
</details>

---

### macOS (`x86_64` Intel & `ARM64` Apple Silicon)

Crisp links directly against XQuartz (`/opt/X11/lib`) and Homebrew libraries (`/opt/homebrew/lib` on Apple Silicon, `/usr/local/lib` on Intel). `build.rs` selects the correct Homebrew prefix automatically.

#### 1. Install Xcode tools, XQuartz & dependencies

```bash
# Xcode Command Line Tools
xcode-select --install

# Install XQuartz (provides libX11, libXft & the X11 server on macOS) and font libraries
brew install --cask xquartz
brew install fontconfig freetype

# Log out and log back in once so XQuartz sets $DISPLAY automatically
```

#### 2. Install Rust (if not already installed)

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
```

#### 3. Clone, build & install Crisp

```bash
git clone https://github.com/chetanchet/crisp.git
cd crisp

# Apple Silicon (M1 / M2 / M3 / M4 — arm64)
rustup target add aarch64-apple-darwin
cargo build --release --target aarch64-apple-darwin
sudo install -m 755 target/aarch64-apple-darwin/release/crisp /usr/local/bin/crisp

# Intel Mac (x86_64)
rustup target add x86_64-apple-darwin
cargo build --release --target x86_64-apple-darwin
sudo install -m 755 target/x86_64-apple-darwin/release/crisp /usr/local/bin/crisp
```

> **Launching on macOS:** Start XQuartz once (`open -a XQuartz`), then run `crisp report.pdf` from your terminal. If `$DISPLAY` is unset, run `export DISPLAY=:0` first.

---

### Windows (`x86_64` & `ARM64`)

Because Crisp's native GUI renders via X11/Xft and Unix `poll()`, the recommended way to run Crisp on Windows **x64** and **Windows on ARM64** is inside **WSL2 with Ubuntu**. **WSLg** (built into Windows 11 and modern Windows 10) renders Crisp's X11 window natively on your Windows desktop with no extra X server needed.

#### 1. Install WSL2 + Ubuntu (PowerShell as Administrator)

```powershell
# Works on both Windows x64 and Windows on ARM64
wsl --install -d Ubuntu
# Restart Windows if prompted, then open "Ubuntu" from the Start menu
```

#### 2. Inside Ubuntu (WSL2) — install deps, Rust & build Crisp

```bash
sudo apt-get update
sudo apt-get install -y build-essential curl git libx11-dev libxft-dev libfontconfig1-dev zlib1g-dev

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"

git clone https://github.com/chetanchet/crisp.git
cd crisp

# Automatically builds for x86_64 on Intel/AMD PCs, or aarch64 on Snapdragon/ARM PCs
cargo build --release
sudo install -m 755 target/release/crisp /usr/local/bin/crisp
```

#### 3. Open files directly from Windows PowerShell (optional)

Add this helper function to your PowerShell `$PROFILE` so you can run `crisp C:\path\to\file.pdf` from anywhere on Windows:

```powershell
function crisp {
  $mapped = $args | ForEach-Object {
    if (Test-Path $_) {
      $full = (Resolve-Path $_).Path
      wsl wslpath -u "$full"
    } else { $_ }
  }
  wsl crisp @mapped
}
```

> **Windows tip:** If you don't see a window inside WSL2, run `wsl --update` in PowerShell to ensure WSLg is enabled and up to date.

---

## Usage

The stripped binary is placed at `./target/release/crisp` (**687 KB** on Linux x86_64).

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
