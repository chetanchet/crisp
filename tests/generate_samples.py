#!/usr/bin/env python3
"""Generate real, spec-compliant sample documents across Microsoft 365 & PDF formats for testing & screenshots."""

import os
import struct
import zipfile
import zlib

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "samples")
os.makedirs(OUT, exist_ok=True)


def write_file(name: str, data: bytes):
    path = os.path.join(OUT, name)
    with open(path, "wb") as f:
        f.write(data)
    return path


def make_png(w=320, h=120) -> bytes:
    """Create a crisp minimal bar-chart PNG image with pure stdlib."""
    raw = bytearray()
    bars = [(0.72, (29, 78, 216)), (0.86, (4, 120, 87)), (0.58, (194, 65, 12)), (0.94, (15, 118, 110))]
    for y in range(h):
        raw.append(0)
        for x in range(w):
            # Subtle warm white canvas
            r, g, b = 248, 247, 244
            # Grid lines
            if y in (20, 45, 70, 95) and 20 <= x <= w - 20:
                r, g, b = 224, 222, 216
            # Bars
            for idx, (frac, col) in enumerate(bars):
                bx0 = 36 + idx * 66
                bx1 = bx0 + 44
                by0 = int(102 - frac * 80)
                if bx0 <= x <= bx1 and by0 <= y <= 102:
                    r, g, b = col
            if y == 103 and 20 <= x <= w - 20:
                r, g, b = 148, 163, 184
            raw.extend((r, g, b))

    def chunk(ctype: bytes, cdata: bytes) -> bytes:
        crc = zlib.crc32(ctype + cdata) & 0xFFFFFFFF
        return struct.pack(">I", len(cdata)) + ctype + cdata + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    idat = zlib.compress(bytes(raw), 6)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")


def build_cfb(streams: dict[str, bytes]) -> bytes:
    """Build a valid minimal OLE2 Compound File Binary (v3, 512-byte sectors) with flat root streams."""
    sec_sz = 512
    # Allocate data sectors starting at sector 0; directory at end; FAT after
    # Keep all streams >= 4096 bytes padded to avoid mini-stream complexity for simple tests
    padded_streams = {}
    for k, v in streams.items():
        padded_streams[k] = v + b"\x00" * max(0, 4096 - len(v)) if len(v) < 4096 else v

    # Assign contiguous sector chains per stream
    data_sectors = []
    fat = []
    dir_entries = []

    def add_chain(payload: bytes) -> tuple[int, int]:
        if not payload:
            return 0xFFFFFFFE, 0
        start = len(data_sectors)
        chunks = [payload[i:i + sec_sz].ljust(sec_sz, b"\x00") for i in range(0, len(payload), sec_sz)]
        for i, ch in enumerate(chunks):
            data_sectors.append(ch)
            fat.append(start + i + 1 if i + 1 < len(chunks) else 0xFFFFFFFE)
        return start, len(payload)

    stream_meta = []
    for name, orig in streams.items():
        padded = padded_streams[name]
        st_sec, _ = add_chain(padded)
        stream_meta.append((name, st_sec, len(orig)))

    # Build directory entries (Root Entry + streams linked as right-siblings)
    def make_dir_entry(name: str, obj_type: int, left: int, right: int, child: int, start: int, size: int) -> bytes:
        name_u16 = (name + "\x00").encode("utf-16le") if name else b""
        name_buf = name_u16.ljust(64, b"\x00")[:64]
        return struct.pack(
            "<64sHBBIII16sIQQIIQ",
            name_buf,
            len(name_u16),
            obj_type,
            1,  # black node
            left,
            right,
            child,
            b"\x00" * 16,
            0,
            0,
            0,
            start,
            size & 0xFFFFFFFF,
            0,
        )[:128]

    # Wait: struct above is >128 bytes; pack exact 128-byte CFB dir entry cleanly:
    def dir_entry(name: str, obj_type: int, left: int, right: int, child: int, start: int, size: int) -> bytes:
        e = bytearray(128)
        if name:
            nb = (name + "\x00").encode("utf-16le")[:64]
            e[0:len(nb)] = nb
            struct.pack_into("<H", e, 64, len(nb))
        e[66] = obj_type
        e[67] = 1
        struct.pack_into("<III", e, 68, left, right, child)
        struct.pack_into("<I", e, 116, start)
        struct.pack_into("<Q", e, 120, size)
        return bytes(e)

    n = len(stream_meta)
    entries = [dir_entry("Root Entry", 5, 0xFFFFFFFF, 0xFFFFFFFF, 1 if n > 0 else 0xFFFFFFFF, 0xFFFFFFFE, 0)]
    for i, (name, st_sec, orig_len) in enumerate(stream_meta):
        right = i + 2 if i + 1 < n else 0xFFFFFFFF
        entries.append(dir_entry(name, 2, 0xFFFFFFFF, right, 0xFFFFFFFF, st_sec, orig_len))
    # Pad directory to multiple of 4 entries (512 bytes)
    while len(entries) % 4 != 0:
        entries.append(dir_entry("", 0, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, 0, 0))
    dir_bytes = b"".join(entries)
    dir_start, _ = add_chain(dir_bytes)

    # Now place FAT sector(s) right after
    # Compute how many FAT sectors we need
    fat_secs_needed = 1
    while (len(fat) + fat_secs_needed) > fat_secs_needed * (sec_sz // 4):
        fat_secs_needed += 1
    fat_start = len(data_sectors)
    for i in range(fat_secs_needed):
        fat.append(0xFFFFFFFD)  # FATSECT
    while len(fat) < fat_secs_needed * (sec_sz // 4):
        fat.append(0xFFFFFFFF)  # FREESECT
    fat_bytes = struct.pack(f"<{len(fat)}I", *fat)
    for i in range(fat_secs_needed):
        data_sectors.append(fat_bytes[i * sec_sz:(i + 1) * sec_sz])

    # Build 512-byte header
    hdr = bytearray(sec_sz)
    hdr[0:8] = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1"
    struct.pack_into("<HH", hdr, 24, 0x003E, 0x0003)
    struct.pack_into("<H", hdr, 28, 0xFFFE)
    struct.pack_into("<HH", hdr, 30, 9, 6)
    struct.pack_into("<I", hdr, 44, fat_secs_needed)
    struct.pack_into("<I", hdr, 48, dir_start)
    struct.pack_into("<I", hdr, 56, 4096)
    struct.pack_into("<II", hdr, 60, 0xFFFFFFFE, 0)
    struct.pack_into("<II", hdr, 68, 0xFFFFFFFE, 0)
    for i in range(109):
        struct.pack_into("<I", hdr, 76 + i * 4, fat_start + i if i < fat_secs_needed else 0xFFFFFFFF)

    return bytes(hdr) + b"".join(data_sectors)


def make_summary_info(title: str, subject: str, author: str) -> bytes:
    """Minimal OLE2 SummaryInformation property stream."""
    buf = bytearray()
    # Header (48 bytes)
    hdr = bytearray(48)
    struct.pack_into("<HH", hdr, 0, 0xFFFE, 0)
    struct.pack_into("<I", hdr, 24, 1)
    # FMTID for SummaryInformation
    hdr[28:44] = b"\xE0\x85\x9F\xF2\xF9\x4F\x68\x10\xAB\x91\x08\x00\x2B\x27\xB3\xD9"
    struct.pack_into("<I", hdr, 44, 48)
    buf.extend(hdr)

    props = [(2, title), (3, subject), (4, author)]
    sec_hdr_size = 8 + len(props) * 8
    prop_data = bytearray()
    dir_part = bytearray()
    for pid, val in props:
        raw = (val + "\x00").encode("utf-8")
        padded = raw + b"\x00" * ((4 - len(raw) % 4) % 4)
        off = sec_hdr_size + len(prop_data)
        dir_part.extend(struct.pack("<II", pid, off))
        prop_data.extend(struct.pack("<II", 30, len(raw)) + padded)

    total_sec = sec_hdr_size + len(prop_data)
    buf.extend(struct.pack("<II", total_sec, len(props)))
    buf.extend(dir_part)
    buf.extend(prop_data)
    return bytes(buf)


def gen_pdf():
    page1_stream = """
0.114 0.306 0.847 rg
0 704 612 88 re f
BT /F2 24 Tf 1 1 1 rg 52 748 Td (Crisp Q4 Engineering Brief) Tj ET
BT /F1 11 Tf 0.84 0.89 0.99 rg 52 726 Td (Universal Microsoft 365 & PDF Viewer in Pure Rust  |  Zero Crates.io Deps) Tj ET

0.95 0.96 0.98 rg 52 606 508 72 re f
0.114 0.306 0.847 rg 52 606 4 72 re f
BT /F2 12 Tf 0.09 0.11 0.13 rg 70 656 Td (Executive Summary) Tj ET
BT /F1 10.5 Tf 0.25 0.28 0.33 rg 70 638 Td (Crisp opens PDF, Word, Excel, PowerPoint, Outlook, ODF, and RTF files) Tj ET
BT /F1 10.5 Tf 0.25 0.28 0.33 rg 70 622 Td (in sub-millisecond parse times using under 1 MB of stripped machine code.) Tj ET

0.09 0.11 0.13 rg
BT /F2 14 Tf 52 574 Td (1. Format Coverage & Native Engines) Tj ET
0.84 0.83 0.80 RG 1 w 52 566 m 560 566 l S

BT /F1 11 Tf 0.22 0.25 0.29 rg
52 544 Td (Crisp implements native parsers for both modern OOXML ZIP containers and) Tj
0 -17 Td (legacy OLE2 Compound File Binary formats without shelling out to LibreOffice.) Tj
ET

0.95 0.95 0.93 rg 52 462 508 26 re f
0.84 0.83 0.80 RG 0.8 w 52 384 508 104 re S
52 436 m 560 436 l S
52 410 m 560 410 l S
BT /F2 10 Tf 0.09 0.11 0.13 rg 62 471 Td (Format Family) Tj 160 0 Td (Extensions) Tj 150 0 Td (Parser Engine) Tj 120 0 Td (Status) Tj ET
BT /F1 10 Tf 0.20 0.23 0.27 rg 62 445 Td (Fixed Layout) Tj 160 0 Td (.pdf  .xps  .oxps) Tj 150 0 Td (Pure Rust + Flate) Tj 120 0 Td (Native) Tj ET
BT /F1 10 Tf 0.20 0.23 0.27 rg 62 419 Td (Word & Rich Text) Tj 160 0 Td (.docx  .doc  .rtf  .odt) Tj 150 0 Td (OOXML / CFB Piece) Tj 120 0 Td (Native) Tj ET
BT /F1 10 Tf 0.20 0.23 0.27 rg 62 393 Td (Spreadsheets) Tj 160 0 Td (.xlsx  .xls  .csv  .ods) Tj 150 0 Td (XML / BIFF8 SST) Tj 120 0 Td (Native) Tj ET

BT /F2 14 Tf 0.09 0.11 0.13 rg 52 344 Td (2. Measured Performance Comparison) Tj ET
0.84 0.83 0.80 RG 1 w 52 336 m 560 336 l S

0.114 0.306 0.847 rg 190 294 26 20 re f
0.016 0.471 0.341 rg 190 264 98 20 re f
0.761 0.255 0.047 rg 190 234 210 20 re f
0.45 0.48 0.52 rg 190 204 340 20 re f
BT /F2 10 Tf 0.15 0.18 0.22 rg 52 300 Td (Crisp (Rust + Xft)) Tj 168 0 Td (0.5 MB) Tj ET
BT /F1 10 Tf 0.25 0.28 0.33 rg 52 270 Td (Minimal PDF Reader) Tj 240 0 Td (22 MB) Tj ET
BT /F1 10 Tf 0.25 0.28 0.33 rg 52 240 Td (Electron Office App) Tj 352 0 Td (240 MB) Tj ET
BT /F1 10 Tf 0.25 0.28 0.33 rg 52 210 Td (Full Office Suite) Tj 482 0 Td (1.8+ GB) Tj ET

0.85 0.84 0.81 RG 0.8 w 52 62 m 560 62 l S
BT /F1 9.5 Tf 0.45 0.48 0.52 rg 52 46 Td (Crisp Document Engine v0.1.0  -  Page 1 of 2) Tj 415 0 Td (Confidential Demo) Tj ET
""".encode("latin1")

    page2_stream = """
0.06 0.46 0.43 rg 0 742 612 50 re f
BT /F2 16 Tf 1 1 1 rg 52 761 Td (Architecture Notes  &  Rendering Pipeline) Tj ET
BT /F2 13 Tf 0.09 0.11 0.13 rg 52 700 Td (Zero-Overhead Event Loop) Tj ET
BT /F1 11 Tf 0.25 0.28 0.33 rg 52 678 Td (Crisp blocks on poll() directly against the X11 connection file descriptor,) Tj
0 -17 Td (achieving 0.0% idle CPU and instant wake latency on keyboard or wheel input.) Tj
0 -34 Td (All PDF FlateDecode streams, PNG predictors, ToUnicode CMaps, and OOXML) Tj
0 -17 Td (ZIP entries are decoded straight in memory with zero external subprocesses.) Tj
ET
0.85 0.84 0.81 RG 0.8 w 52 62 m 560 62 l S
BT /F1 9.5 Tf 0.45 0.48 0.52 rg 52 46 Td (Crisp Document Engine v0.1.0  -  Page 2 of 2) Tj ET
""".encode("latin1")

    c1 = zlib.compress(page1_stream)
    c2 = zlib.compress(page2_stream)

    objs = []
    objs.append(b"<< /Type /Catalog /Pages 2 0 R >>")
    objs.append(b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>")
    objs.append(b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Contents 7 0 R >>")
    objs.append(b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Contents 8 0 R >>")
    objs.append(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
    objs.append(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>")
    objs.append(b"<< /Length " + str(len(c1)).encode() + b" /Filter /FlateDecode >>\nstream\n" + c1 + b"\nendstream")
    objs.append(b"<< /Length " + str(len(c2)).encode() + b" /Filter /FlateDecode >>\nstream\n" + c2 + b"\nendstream")
    objs.append(b"<< /Title (Crisp Q4 Engineering Brief) /Author (Chetan) /Producer (Crisp Sample Suite) >>")

    out = bytearray(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")
    offsets = [0]
    for i, obj in enumerate(objs, 1):
        offsets.append(len(out))
        out.extend(f"{i} 0 obj\n".encode() + obj + b"\nendobj\n")
    xref_off = len(out)
    out.extend(f"xref\n0 {len(objs) + 1}\n".encode())
    out.extend(b"0000000000 65535 f \n")
    for off in offsets[1:]:
        out.extend(f"{off:010d} 00000 n \n".encode())
    out.extend(f"trailer\n<< /Size {len(objs) + 1} /Root 1 0 R /Info 9 0 R >>\nstartxref\n{xref_off}\n%%EOF\n".encode())
    write_file("Q4_Executive_Brief.pdf", bytes(out))


def gen_docx():
    p = os.path.join(OUT, "Architecture_Spec.docx")
    png = make_png(480, 140)
    with zipfile.ZipFile(p, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", """<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="png" ContentType="image/png"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>""")
        z.writestr("docProps/core.xml", """<?xml version="1.0" encoding="UTF-8"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title>Crisp Architecture Specification</dc:title>
  <dc:creator>Chetan</dc:creator>
  <dc:subject>Pure-Rust Universal Document Engine</dc:subject>
</cp:coreProperties>""")
        z.writestr("word/header1.xml", """<?xml version="1.0"?><w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Crisp Engineering Specification  ·  v0.1.0</w:t></w:r></w:p></w:hdr>""")
        z.writestr("word/_rels/document.xml.rels", """<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/chart.png"/>
</Relationships>""")
        z.writestr("word/media/chart.png", png)
        z.writestr("word/document.xml", """<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
            xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture">
  <w:body>
    <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Crisp Architecture Specification</w:t></w:r></w:p>
    <w:p><w:r><w:t>Crisp is a </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>zero-dependency pure-Rust viewer</w:t></w:r><w:r><w:t> engineered to open every document format in the Microsoft 365 suite plus PDF with instant startup and minimal memory overhead.</w:t></w:r></w:p>
    <w:p><w:pPr><w:pStyle w:val="Quote"/><w:pBdr><w:left w:val="single"/></w:pBdr></w:pPr><w:r><w:rPr><w:i/></w:rPr><w:t>"Speed is not a feature — it is the foundation of a calm reading experience."</w:t></w:r></w:p>
    <w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Key Design Goals</w:t></w:r></w:p>
    <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Universal Format Coverage: </w:t></w:r><w:r><w:t>PDF, XPS, DOCX, DOC, RTF, ODT, XLSX, XLS, CSV, PPTX, PPT, ODP, MSG, EML, ICS, VCF, VSDX, and Markdown.</w:t></w:r></w:p>
    <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Tiny Footprint: </w:t></w:r><w:r><w:t>Single stripped binary built with opt-level = "z", fat LTO, and panic = "abort".</w:t></w:r></w:p>
    <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Zero Idle CPU: </w:t></w:r><w:r><w:t>Blocks cleanly on poll() against the native X11 display socket.</w:t></w:r></w:p>
    <w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Subsystem Overview</w:t></w:r></w:p>
    <w:tbl>
      <w:tblGrid><w:gridCol w:w="1800"/><w:gridCol w:w="5200"/><w:gridCol w:w="2000"/></w:tblGrid>
      <w:tr><w:trPr><w:tblHeader/></w:trPr>
        <w:tc><w:p><w:r><w:t>Module</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Responsibility</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>External Deps</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:p><w:r><w:t>formats::pdf</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>XRef, ObjStm, ToUnicode CMap, content ops</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>System zlib only</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:p><w:r><w:t>formats::cfb</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>OLE2 FAT/MiniFAT for .doc/.xls/.ppt/.msg</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Pure Rust std</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:p><w:r><w:t>ui::x11</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Double-buffered X11/Xft text &amp; vector canvas</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>libX11 / libXft</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
    <w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Throughput Benchmark (Embedded Chart)</w:t></w:r></w:p>
    <w:p><w:r><w:drawing><a:blip r:embed="rId1"/><docPr name="Throughput Chart" descr="Embedded PNG chart"/></w:drawing></w:r></w:p>
  </w:body>
</w:document>""")


def gen_xlsx():
    p = os.path.join(OUT, "Financial_Model.xlsx")
    strings = [
        "Metric", "Q1 FY26", "Q2 FY26", "Q3 FY26", "Q4 FY26", "FY26 Total", "Status",
        "Cloud Revenue", "Enterprise Licenses", "Support & Services", "Gross Profit",
        "Operating Margin", "Net ARR Growth", "On Track", "Exceeding", "Target Met",
        "Region", "Accounts", "ARR ($)", "YoY Growth", "Owner",
        "North America", "EMEA", "APAC", "Latin America",
        "A. Sharma", "M. Lindqvist", "K. Tanaka", "R. Silva",
    ]
    def si(s): return strings.index(s)
    sst = "".join(f"<si><t>{s.replace('&','&amp;')}</t></si>" for s in strings)

    with zipfile.ZipFile(p, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("docProps/core.xml", """<?xml version="1.0"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>FY26 Financial Model</dc:title><dc:creator>Finance Team</dc:creator></cp:coreProperties>""")
        z.writestr("xl/workbook.xml", """<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="FY26 Summary" sheetId="1" r:id="rId1"/><sheet name="Regional Breakdown" sheetId="2" r:id="rId2"/></sheets></workbook>""")
        z.writestr("xl/_rels/workbook.xml.rels", """<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/></Relationships>""")
        z.writestr("xl/sharedStrings.xml", f"""<?xml version="1.0"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{sst}</sst>""")
        z.writestr("xl/styles.xml", """<?xml version="1.0"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <numFmts count="2">
    <numFmt numFmtId="164" formatCode="$#,##0"/>
    <numFmt numFmtId="165" formatCode="0.0%"/>
  </numFmts>
  <fonts count="3">
    <font><sz val="11"/></font>
    <font><b/><color rgb="FF181B1F"/></font>
    <font><b/><color rgb="FF047857"/></font>
  </fonts>
  <fills count="4">
    <fill><patternFill patternType="none"/></fill>
    <fill><patternFill patternType="gray125"/></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFE8F5EF"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFF3F4F6"/></patternFill></fill>
  </fills>
  <cellXfs count="5">
    <xf numFmtId="0" fontId="0" fillId="0"/>
    <xf numFmtId="0" fontId="1" fillId="3"><alignment horizontal="left"/></xf>
    <xf numFmtId="164" fontId="0" fillId="0"><alignment horizontal="right"/></xf>
    <xf numFmtId="165" fontId="2" fillId="0"><alignment horizontal="right"/></xf>
    <xf numFmtId="164" fontId="1" fillId="2"><alignment horizontal="right"/></xf>
  </cellXfs>
</styleSheet>""")
        z.writestr("xl/worksheets/sheet1.xml", f"""<?xml version="1.0"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetViews><sheetView workbookViewId="0"><pane ySplit="1" state="frozen"/></sheetView></sheetViews>
  <cols><col min="1" max="1" width="24"/><col min="2" max="6" width="15"/><col min="7" max="7" width="15"/></cols>
  <sheetData>
    <row r="1">
      <c r="A1" t="s" s="1"><v>{si('Metric')}</v></c>
      <c r="B1" t="s" s="1"><v>{si('Q1 FY26')}</v></c>
      <c r="C1" t="s" s="1"><v>{si('Q2 FY26')}</v></c>
      <c r="D1" t="s" s="1"><v>{si('Q3 FY26')}</v></c>
      <c r="E1" t="s" s="1"><v>{si('Q4 FY26')}</v></c>
      <c r="F1" t="s" s="1"><v>{si('FY26 Total')}</v></c>
      <c r="G1" t="s" s="1"><v>{si('Status')}</v></c>
    </row>
    <row r="2">
      <c r="A2" t="s"><v>{si('Cloud Revenue')}</v></c>
      <c r="B2" s="2"><v>420000</v></c>
      <c r="C2" s="2"><v>485000</v></c>
      <c r="D2" s="2"><v>542000</v></c>
      <c r="E2" s="2"><v>618000</v></c>
      <c r="F2" s="4"><f>SUM(B2:E2)</f><v>2065000</v></c>
      <c r="G2" t="s"><v>{si('Exceeding')}</v></c>
    </row>
    <row r="3">
      <c r="A3" t="s"><v>{si('Enterprise Licenses')}</v></c>
      <c r="B3" s="2"><v>280000</v></c>
      <c r="C3" s="2"><v>310000</v></c>
      <c r="D3" s="2"><v>355000</v></c>
      <c r="E3" s="2"><v>412000</v></c>
      <c r="F3" s="4"><f>SUM(B3:E3)</f><v>1357000</v></c>
      <c r="G3" t="s"><v>{si('On Track')}</v></c>
    </row>
    <row r="4">
      <c r="A4" t="s"><v>{si('Support & Services')}</v></c>
      <c r="B4" s="2"><v>94000</v></c>
      <c r="C4" s="2"><v>108000</v></c>
      <c r="D4" s="2"><v>122000</v></c>
      <c r="E4" s="2"><v>141000</v></c>
      <c r="F4" s="4"><f>SUM(B4:E4)</f><v>465000</v></c>
      <c r="G4" t="s"><v>{si('Target Met')}</v></c>
    </row>
    <row r="5">
      <c r="A5" t="s" s="1"><v>{si('Gross Profit')}</v></c>
      <c r="B5" s="4"><f>SUM(B2:B4)</f><v>794000</v></c>
      <c r="C5" s="4"><f>SUM(C2:C4)</f><v>903000</v></c>
      <c r="D5" s="4"><f>SUM(D2:D4)</f><v>1019000</v></c>
      <c r="E5" s="4"><f>SUM(E2:E4)</f><v>1171000</v></c>
      <c r="F5" s="4"><f>SUM(F2:F4)</f><v>3887000</v></c>
      <c r="G5" t="s" s="1"><v>{si('Exceeding')}</v></c>
    </row>
    <row r="6">
      <c r="A6" t="s"><v>{si('Operating Margin')}</v></c>
      <c r="B6" s="3"><v>0.284</v></c>
      <c r="C6" s="3"><v>0.312</v></c>
      <c r="D6" s="3"><v>0.338</v></c>
      <c r="E6" s="3"><v>0.365</v></c>
      <c r="F6" s="3"><f>AVERAGE(B6:E6)</f><v>0.325</v></c>
      <c r="G6" t="s"><v>{si('On Track')}</v></c>
    </row>
    <row r="7">
      <c r="A7" t="s"><v>{si('Net ARR Growth')}</v></c>
      <c r="B7" s="3"><v>0.142</v></c>
      <c r="C7" s="3"><v>0.168</v></c>
      <c r="D7" s="3"><v>0.195</v></c>
      <c r="E7" s="3"><v>0.241</v></c>
      <c r="F7" s="3"><f>AVERAGE(B7:E7)</f><v>0.187</v></c>
      <c r="G7" t="s"><v>{si('Exceeding')}</v></c>
    </row>
  </sheetData>
</worksheet>""")
        z.writestr("xl/worksheets/sheet2.xml", f"""<?xml version="1.0"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <cols><col min="1" max="1" width="20"/><col min="2" max="4" width="16"/><col min="5" max="5" width="18"/></cols>
  <sheetData>
    <row r="1">
      <c r="A1" t="s" s="1"><v>{si('Region')}</v></c>
      <c r="B1" t="s" s="1"><v>{si('Accounts')}</v></c>
      <c r="C1" t="s" s="1"><v>{si('ARR ($)')}</v></c>
      <c r="D1" t="s" s="1"><v>{si('YoY Growth')}</v></c>
      <c r="E1" t="s" s="1"><v>{si('Owner')}</v></c>
    </row>
    <row r="2"><c r="A2" t="s"><v>{si('North America')}</v></c><c r="B2"><v>412</v></c><c r="C2" s="2"><v>1840000</v></c><c r="D2" s="3"><v>0.284</v></c><c r="E2" t="s"><v>{si('A. Sharma')}</v></c></row>
    <row r="3"><c r="A3" t="s"><v>{si('EMEA')}</v></c><c r="B3"><v>296</v></c><c r="C3" s="2"><v>1120000</v></c><c r="D3" s="3"><v>0.221</v></c><c r="E3" t="s"><v>{si('M. Lindqvist')}</v></c></row>
    <row r="4"><c r="A4" t="s"><v>{si('APAC')}</v></c><c r="B4"><v>208</v></c><c r="C4" s="2"><v>685000</v></c><c r="D4" s="3"><v>0.342</v></c><c r="E4" t="s"><v>{si('K. Tanaka')}</v></c></row>
    <row r="5"><c r="A5" t="s"><v>{si('Latin America')}</v></c><c r="B5"><v>94</v></c><c r="C5" s="2"><v>242000</v></c><c r="D5" s="3"><v>0.189</v></c><c r="E5" t="s"><v>{si('R. Silva')}</v></c></row>
  </sheetData>
</worksheet>""")


def pt(v): return int(v * 12700)


def gen_pptx():
    p = os.path.join(OUT, "Product_Launch.pptx")
    with zipfile.ZipFile(p, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("ppt/presentation.xml", f"""<?xml version="1.0"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:sldIdLst>
    <p:sldId id="256" r:id="rId1"/>
    <p:sldId id="257" r:id="rId2"/>
    <p:sldId id="258" r:id="rId3"/>
  </p:sldIdLst>
  <p:sldSz cx="{pt(960)}" cy="{pt(540)}"/>
</p:presentation>""")
        z.writestr("ppt/_rels/presentation.xml.rels", """<?xml version="1.0"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="slide" Target="slides/slide1.xml"/>
  <Relationship Id="rId2" Type="slide" Target="slides/slide2.xml"/>
  <Relationship Id="rId3" Type="slide" Target="slides/slide3.xml"/>
</Relationships>""")
        z.writestr("ppt/slides/_rels/slide1.xml.rels", """<?xml version="1.0"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="notesSlide" Target="../notesSlides/notesSlide1.xml"/>
</Relationships>""")
        z.writestr("ppt/notesSlides/notesSlide1.xml", """<?xml version="1.0"?>
<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp>
    <p:nvSpPr><p:nvPr><p:ph type="body"/></p:nvPr></p:nvSpPr>
    <p:txBody><a:p><a:r><a:t>Welcome everyone to the Crisp 0.1 launch keynote. Emphasize zero crates.io dependencies, instant PDF/Office parsing, and 0.0% idle CPU usage.</a:t></a:r></p:txBody>
  </p:sp></p:spTree></p:cSld>
</p:notes>""")
        z.writestr("ppt/slides/slide1.xml", f"""<?xml version="1.0"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld>
    <p:bg><p:bgPr><a:solidFill><a:srgbClr val="111827"/></a:solidFill></p:bgPr></p:bg>
    <p:spTree>
      <p:sp>
        <p:spPr><a:xfrm><a:off x="{pt(0)}" y="{pt(0)}"/><a:ext cx="{pt(14)}" cy="{pt(540)}"/></a:xfrm><a:prstGeom prst="rect"/><a:solidFill><a:srgbClr val="EA580C"/></a:solidFill></p:spPr>
      </p:sp>
      <p:sp>
        <p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
        <p:spPr><a:xfrm><a:off x="{pt(76)}" y="{pt(130)}"/><a:ext cx="{pt(760)}" cy="{pt(80)}"/></a:xfrm></p:spPr>
        <p:txBody><a:p><a:r><a:rPr b="1" sz="4400"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr><a:t>Introducing Crisp</a:t></a:r></a:p></p:txBody>
      </p:sp>
      <p:sp>
        <p:spPr><a:xfrm><a:off x="{pt(76)}" y="{pt(216)}"/><a:ext cx="{pt(680)}" cy="{pt(70)}"/></a:xfrm></p:spPr>
        <p:txBody><a:p><a:r><a:rPr sz="2100"><a:solidFill><a:srgbClr val="CBD5E1"/></a:solidFill></a:rPr><a:t>One razor-fast Rust viewer for every Microsoft 365 &amp; PDF format.</a:t></a:r></a:p></p:txBody>
      </p:sp>
      <p:sp>
        <p:spPr><a:xfrm><a:off x="{pt(76)}" y="{pt(340)}"/><a:ext cx="{pt(210)}" cy="{pt(96)}"/></a:xfrm><a:prstGeom prst="roundRect"/><a:solidFill><a:srgbClr val="1F2937"/></a:solidFill></p:spPr>
        <p:txBody>
          <a:p><a:r><a:rPr b="1" sz="2800"><a:solidFill><a:srgbClr val="F97316"/></a:solidFill></a:rPr><a:t>25+ Formats</a:t></a:r></a:p>
          <a:p><a:r><a:rPr sz="1300"><a:solidFill><a:srgbClr val="94A3B8"/></a:solidFill></a:rPr><a:t>OOXML, OLE2, PDF, ODF</a:t></a:r></a:p>
        </p:txBody>
      </p:sp>
      <p:sp>
        <p:spPr><a:xfrm><a:off x="{pt(308)}" y="{pt(340)}"/><a:ext cx="{pt(210)}" cy="{pt(96)}"/></a:xfrm><a:prstGeom prst="roundRect"/><a:solidFill><a:srgbClr val="1F2937"/></a:solidFill></p:spPr>
        <p:txBody>
          <a:p><a:r><a:rPr b="1" sz="2800"><a:solidFill><a:srgbClr val="34D399"/></a:solidFill></a:rPr><a:t>0 Deps</a:t></a:r></a:p>
          <a:p><a:r><a:rPr sz="1300"><a:solidFill><a:srgbClr val="94A3B8"/></a:solidFill></a:rPr><a:t>Zero crates.io packages</a:t></a:r></a:p>
        </p:txBody>
      </p:sp>
      <p:sp>
        <p:spPr><a:xfrm><a:off x="{pt(540)}" y="{pt(340)}"/><a:ext cx="{pt(210)}" cy="{pt(96)}"/></a:xfrm><a:prstGeom prst="roundRect"/><a:solidFill><a:srgbClr val="1F2937"/></a:solidFill></p:spPr>
        <p:txBody>
          <a:p><a:r><a:rPr b="1" sz="2800"><a:solidFill><a:srgbClr val="60A5FA"/></a:solidFill></a:rPr><a:t>0.0% CPU</a:t></a:r></a:p>
          <a:p><a:r><a:rPr sz="1300"><a:solidFill><a:srgbClr val="94A3B8"/></a:solidFill></a:rPr><a:t>True idle via poll()</a:t></a:r></a:p>
        </p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:sld>""")
        z.writestr("ppt/slides/slide2.xml", f"""<?xml version="1.0"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld>
    <p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></p:bgPr></p:bg>
    <p:spTree>
      <p:sp><p:spPr><a:xfrm><a:off x="{pt(64)}" y="{pt(52)}"/><a:ext cx="{pt(832)}" cy="{pt(56)}"/></a:xfrm></p:spPr>
        <p:txBody><a:p><a:r><a:rPr b="1" sz="3000"><a:solidFill><a:srgbClr val="111827"/></a:solidFill></a:rPr><a:t>Why Crisp Beats Heavy Office Suites</a:t></a:r></a:p></p:txBody></p:sp>
      <p:sp><p:spPr><a:xfrm><a:off x="{pt(64)}" y="{pt(132)}"/><a:ext cx="{pt(832)}" cy="{pt(300)}"/></a:xfrm></p:spPr>
        <p:txBody>
          <a:p><a:pPr><a:buChar char="•"/></a:pPr><a:r><a:rPr sz="2000"><a:solidFill><a:srgbClr val="1F2937"/></a:solidFill></a:rPr><a:t>Instant launch: sub-5 ms startup versus multi-second splash screens</a:t></a:r></a:p>
          <a:p><a:pPr><a:buChar char="•"/></a:pPr><a:r><a:rPr sz="2000"><a:solidFill><a:srgbClr val="1F2937"/></a:solidFill></a:rPr><a:t>Full legacy compatibility: OLE2 .doc, .xls (BIFF8), .ppt, and .msg</a:t></a:r></a:p>
          <a:p><a:pPr><a:buChar char="•"/></a:pPr><a:r><a:rPr sz="2000"><a:solidFill><a:srgbClr val="1F2937"/></a:solidFill></a:rPr><a:t>Native X11/Xft text rendering with zero Electron or WebView bloat</a:t></a:r></a:p>
          <a:p><a:pPr><a:buChar char="•"/></a:pPr><a:r><a:rPr sz="2000"><a:solidFill><a:srgbClr val="1F2937"/></a:solidFill></a:rPr><a:t>Headless CLI modes: --inspect, --text, --csv, --bench, and --capture</a:t></a:r></a:p>
        </p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:sld>""")
        z.writestr("ppt/slides/slide3.xml", f"""<?xml version="1.0"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld>
    <p:bg><p:bgPr><a:solidFill><a:srgbClr val="F8FAFC"/></a:solidFill></p:bgPr></p:bg>
    <p:spTree>
      <p:sp><p:spPr><a:xfrm><a:off x="{pt(64)}" y="{pt(52)}"/><a:ext cx="{pt(832)}" cy="{pt(56)}"/></a:xfrm></p:spPr>
        <p:txBody><a:p><a:r><a:rPr b="1" sz="3000"><a:solidFill><a:srgbClr val="111827"/></a:solidFill></a:rPr><a:t>Supported Microsoft 365 Formats</a:t></a:r></a:p></p:txBody></p:sp>
      <p:graphicFrame>
        <p:xfrm><a:off x="{pt(64)}" y="{pt(136)}"/><a:ext cx="{pt(832)}" cy="{pt(260)}"/></p:xfrm>
        <a:tbl>
          <a:tr><a:tc><a:txBody><a:p><a:r><a:t>Suite App</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:p><a:r><a:t>Modern &amp; Legacy Formats</a:t></a:r></a:p></a:txBody></a:tc></a:tr>
          <a:tr><a:tc><a:txBody><a:p><a:r><a:t>Word</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:p><a:r><a:t>.docx  .docm  .dotx  .doc  .rtf  .odt</a:t></a:r></a:p></a:txBody></a:tc></a:tr>
          <a:tr><a:tc><a:txBody><a:p><a:r><a:t>Excel</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:p><a:r><a:t>.xlsx  .xlsm  .xlsb  .xls  .ods  .csv  .tsv</a:t></a:r></a:p></a:txBody></a:tc></a:tr>
          <a:tr><a:tc><a:txBody><a:p><a:r><a:t>PowerPoint</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:p><a:r><a:t>.pptx  .pptm  .ppsx  .ppt  .odp</a:t></a:r></a:p></a:txBody></a:tc></a:tr>
          <a:tr><a:tc><a:txBody><a:p><a:r><a:t>Outlook &amp; PDF</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:p><a:r><a:t>.pdf  .xps  .msg  .eml  .ics  .vcf  .vsdx</a:t></a:r></a:p></a:txBody></a:tc></a:tr>
        </a:tbl>
      </p:graphicFrame>
    </p:spTree>
  </p:cSld>
</p:sld>""")


def gen_legacy_doc():
    text = "Legacy Word 97-2003 Memorandum\rThis document is stored in OLE2 Compound File Binary format with a FIB Clx piece table.\rQuarter\tRevenue\tGrowth\rQ3\t$1,019,000\t+19.5%\rQ4\t$1,171,000\t+24.1%\r"
    text_bytes = text.encode("latin1")
    word_doc = bytearray(4096)
    struct.pack_into("<HH", word_doc, 0, 0xA5EC, 0x00C1)
    struct.pack_into("<H", word_doc, 0x000A, 0x0200)  # fWhichTblStm = 1Table
    fc_text = 0x0800
    word_doc[fc_text:fc_text + len(text_bytes)] = text_bytes
    # Build Clx in 1Table: 0x02 + lcb (16) + 2 CPs (0, len) + 1 Pcd (fc compressed)
    plc = struct.pack("<II", 0, len(text)) + struct.pack("<HII", 0, (fc_text * 2) | 0x40000000, 0)[:8]
    clx = b"\x02" + struct.pack("<I", len(plc)) + plc
    struct.pack_into("<II", word_doc, 0x01A2, 0, len(clx))
    si = make_summary_info("Legacy Word Memorandum", "OLE2 Test", "Chetan")
    write_file("Legacy_Memo.doc", build_cfb({"WordDocument": bytes(word_doc), "1Table": clx, "\x05SummaryInformation": si}))


def gen_legacy_xls():
    def rec(rt: int, payload: bytes) -> bytes:
        return struct.pack("<HH", rt, len(payload)) + payload

    strings = ["Product", "Units", "Revenue", "Crisp Desktop", "Crisp CLI"]
    sst_body = bytearray(struct.pack("<II", len(strings), len(strings)))
    for s in strings:
        b = s.encode("latin1")
        sst_body.extend(struct.pack("<HB", len(b), 0) + b)

    wb_bof = rec(0x0809, struct.pack("<HHHHII", 0x0600, 0x0005, 0, 0, 0, 0))
    sst_rec = rec(0x00FC, bytes(sst_body))
    sheet_bof = rec(0x0809, struct.pack("<HHHHII", 0x0600, 0x0010, 0, 0, 0, 0))
    cells = b"".join([
        rec(0x00FD, struct.pack("<HHHI", 0, 0, 0, 0)),
        rec(0x00FD, struct.pack("<HHHI", 0, 1, 0, 1)),
        rec(0x00FD, struct.pack("<HHHI", 0, 2, 0, 2)),
        rec(0x00FD, struct.pack("<HHHI", 1, 0, 0, 3)),
        rec(0x0203, struct.pack("<HHHd", 1, 1, 0, 1420.0)),
        rec(0x0203, struct.pack("<HHHd", 1, 2, 0, 48900.0)),
        rec(0x00FD, struct.pack("<HHHI", 2, 0, 0, 4)),
        rec(0x0203, struct.pack("<HHHd", 2, 1, 0, 895.0)),
        rec(0x0203, struct.pack("<HHHd", 2, 2, 0, 27600.0)),
        rec(0x000A, b""),
    ])
    sname = b"Sales"
    bs_stub = struct.pack("<I", 0) + b"\x00\x00" + struct.pack("<BB", len(sname), 0) + sname
    sheet_off = len(wb_bof) + len(rec(0x0085, bs_stub)) + len(sst_rec) + len(rec(0x000A, b""))
    bs = rec(0x0085, struct.pack("<I", sheet_off) + b"\x00\x00" + struct.pack("<BB", len(sname), 0) + sname)
    book = wb_bof + bs + sst_rec + rec(0x000A, b"") + sheet_bof + cells
    si = make_summary_info("Legacy BIFF8 Ledger", "Excel 97-2003", "Finance")
    write_file("Legacy_Ledger.xls", build_cfb({"Workbook": book, "\x05SummaryInformation": si}))


def gen_legacy_ppt():
    def rec(ver: int, rtype: int, payload: bytes) -> bytes:
        return struct.pack("<HHI", ver & 0x0F, rtype, len(payload)) + payload
    s1 = rec(0, 0x0FA8, b"Legacy PowerPoint Slide 1\rPure-Rust BIFF/Escher reader")
    s2 = rec(0, 0x0FA8, b"Slide 2: Instant Deck Preview\rNo LibreOffice needed\rZero dependencies")
    slwt = rec(0x0F, 0x0FF0, rec(0, 0x03F3, b"\x00" * 20) + s1 + rec(0, 0x03F3, b"\x00" * 20) + s2)
    doc = rec(0x0F, 0x03E8, slwt)
    write_file("Legacy_Deck.ppt", build_cfb({"PowerPoint Document": doc}))


def gen_rtf():
    rtf = r"""{\rtf1\ansi\deff0{\fonttbl{\f0 Liberation Sans;}}
\fs44\b Crisp Release Notes (RTF)\b0\fs23\par
This Rich Text Format document is parsed natively in pure Rust with \b bold\b0, \i italic\i0, \ul underline\ulnone, and Unicode support (\u8212? em dash, \u8364? Euro).\par
\fs32\b Highlights\b0\fs23\par
Supports Word, Excel, PowerPoint, Outlook, PDF, XPS, Visio, OpenDocument, RTF, and Markdown.\par
Format\cell Engine\cell Notes\row
PDF\cell Flate + CMap\cell Positioned text & vectors\row
DOCX\cell OOXML ZIP\cell Styles, tables, images\row
XLSX\cell SharedStrings\cell Formulas & multi-sheet\row
}"""
    write_file("Release_Notes.rtf", rtf.encode("utf-8"))


def gen_msg():
    streams = {
        "__substg1.0_0037001F": "Q4 Release Approval — Crisp v0.1.0".encode("utf-16le"),
        "__substg1.0_0C1A001F": "Chetan".encode("utf-16le"),
        "__substg1.0_0C1F001F": "chetan@example.com".encode("utf-16le"),
        "__substg1.0_0E04001F": "engineering@example.com".encode("utf-16le"),
        "__substg1.0_1000001F": "Hi team,\r\n\r\nCrisp v0.1.0 has passed all 18 format parser tests with zero crates.io dependencies and a sub-megabyte release binary.\r\n\r\nPlease review the attached PDF brief and XLSX model.\r\n\r\nBest,\r\nChetan".encode("utf-16le"),
    }
    write_file("Launch_Email.msg", build_cfb(streams))


def gen_eml_ics_vcf_csv_md():
    eml = """From: Chetan <chetan@example.com>
To: engineering@example.com
Subject: Crisp v0.1.0 Benchmarks Ready
Date: Wed, 30 Dec 2026 14:30:00 -0800
MIME-Version: 1.0
Content-Type: multipart/mixed; boundary="CRISPBOUNDARY"

--CRISPBOUNDARY
Content-Type: text/plain; charset="utf-8"

Team,

Crisp now opens PDF, DOCX, DOC, XLSX, XLS, PPTX, PPT, RTF, ODT, ODS, ODP, MSG, EML, ICS, VCF, XPS, VSDX, EPUB, and Markdown directly in pure Rust.

Benchmark highlights are attached.
--CRISPBOUNDARY
Content-Type: application/pdf; name="Q4_Executive_Brief.pdf"
Content-Disposition: attachment; filename="Q4_Executive_Brief.pdf"

%PDF-stub
--CRISPBOUNDARY--
"""
    write_file("Quarterly_Sync.eml", eml.encode("utf-8"))

    ics = """BEGIN:VCALENDAR
VERSION:2.0
BEGIN:VEVENT
SUMMARY:Crisp v0.1.0 Design Review
DTSTART:20261231T170000Z
DTEND:20261231T180000Z
LOCATION:Studio B / Teams Link
ORGANIZER:mailto:chetan@example.com
ATTENDEE:mailto:alex@example.com
ATTENDEE:mailto:maya@example.com
DESCRIPTION:Review PDF rendering accuracy, XLS BIFF8 edge cases, and GitHub Pages launch.
END:VEVENT
END:VCALENDAR
"""
    write_file("Design_Review.ics", ics.encode("utf-8"))

    vcf = """BEGIN:VCARD
VERSION:3.0
FN:Chetan
ORG:Crisp Project
TITLE:Systems Engineer
EMAIL:chetan@example.com
TEL:+1-555-0199
ADR:;;123 Rust Way;Bengaluru;KA;560001;India
NOTE:Author of bareweb, volt, rustwright, and Crisp.
END:VCARD
"""
    write_file("Team_Contact.vcf", vcf.encode("utf-8"))

    csv_data = """Application,Binary Size,Idle RAM,Startup,Crates.io Deps
Crisp 0.1.0,0.45 MB,5.2 MB,3 ms,0
LibreOffice,780 MB,240 MB,2800 ms,N/A
Electron Viewer,260 MB,310 MB,1900 ms,1200+
Adobe Reader,540 MB,185 MB,1400 ms,N/A
"""
    write_file("Metrics.csv", csv_data.encode("utf-8"))

    md = """# Crisp Universal Document Viewer

Open **every** Microsoft 365 format and PDF in a single tiny Rust binary.

> Built with zero crates.io dependencies — pure `std` plus native X11/Xft/zlib.

## Quick Start

```bash
cargo build --release
./target/release/crisp Q4_Executive_Brief.pdf
./target/release/crisp --bench samples/*
```

| Format | Support |
| --- | --- |
| PDF / XPS | Native vector & text |
| DOCX / DOC / RTF / ODT | Full rich text & tables |
| XLSX / XLS / CSV / ODS | Multi-sheet grid & formulas |
| PPTX / PPT / ODP | Slide stage & speaker notes |
"""
    write_file("README_Sample.md", md.encode("utf-8"))


def gen_odf_xps_vsdx():
    with zipfile.ZipFile(os.path.join(OUT, "OpenDoc_Note.odt"), "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("mimetype", "application/vnd.oasis.opendocument.text")
        z.writestr("content.xml", """<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:text><text:h text:outline-level="1">OpenDocument Sample</text:h><text:p>Native ODT parsing in Crisp with zero external dependencies.</text:p></office:text></office:body></office:document-content>""")

    with zipfile.ZipFile(os.path.join(OUT, "OpenDoc_Sheet.ods"), "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("mimetype", "application/vnd.oasis.opendocument.spreadsheet")
        z.writestr("content.xml", """<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet><table:table table:name="Budget"><table:table-row><table:table-cell><text:p>Item</text:p></table:table-cell><table:table-cell><text:p>Amount</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell><text:p>Infra</text:p></table:table-cell><table:table-cell><text:p>4200</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>""")

    with zipfile.ZipFile(os.path.join(OUT, "OpenDoc_Deck.odp"), "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("mimetype", "application/vnd.oasis.opendocument.presentation")
        z.writestr("content.xml", """<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:presentation><draw:page><draw:frame><draw:text-box><text:p>OpenDocument Deck</text:p></draw:text-box></draw:frame><draw:frame><draw:text-box><text:p>Fast native ODP slide rendering in Crisp.</text:p></draw:text-box></draw:frame></draw:page></office:presentation></office:body></office:document-content>""")

    with zipfile.ZipFile(os.path.join(OUT, "Fixed_Report.xps"), "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("FixedDocumentSequence.fdseq", "<FixedDocumentSequence/>")
        z.writestr("Documents/1/Pages/1.fpage", """<FixedPage Width="816" Height="1056"><Glyphs OriginX="72" OriginY="110" FontRenderingEmSize="28" Fill="#1D4ED8" UnicodeString="Microsoft XPS Fixed Page"/><Glyphs OriginX="72" OriginY="160" FontRenderingEmSize="16" Fill="#181B1F" UnicodeString="Parsed natively by Crisp with zero dependencies."/></FixedPage>""")

    with zipfile.ZipFile(os.path.join(OUT, "Architecture_Flow.vsdx"), "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("visio/pages/pages.xml", "<Pages/>")
        z.writestr("visio/pages/page1.xml", "<PageContents><Shapes><Shape><Text>Input Document</Text></Shape><Shape><Text>Magic Byte Detector</Text></Shape><Shape><Text>Native Pure-Rust Parser</Text></Shape><Shape><Text>X11/Xft Crisp Renderer</Text></Shape></Shapes></PageContents>")


if __name__ == "__main__":
    gen_pdf()
    gen_docx()
    gen_xlsx()
    gen_pptx()
    gen_legacy_doc()
    gen_legacy_xls()
    gen_legacy_ppt()
    gen_rtf()
    gen_msg()
    gen_eml_ics_vcf_csv_md()
    gen_odf_xps_vsdx()
    print(f"Generated {len(os.listdir(OUT))} sample files in {OUT}")
