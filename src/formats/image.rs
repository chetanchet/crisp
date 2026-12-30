#![allow(dead_code)]

use crate::formats::zip::inflate_zlib;
use crate::model::RgbaImage;

pub fn decode_image(data: &[u8]) -> Option<RgbaImage> {
    if data.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return decode_png(data);
    }
    if data.len() >= 54 && &data[0..2] == b"BM" {
        return decode_bmp(data);
    }
    if data.len() >= 10 && (data.starts_with(b"P6") || data.starts_with(b"P5")) {
        return decode_ppm(data);
    }
    None
}

fn rbe32(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn rle16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn rle32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

pub fn decode_png(data: &[u8]) -> Option<RgbaImage> {
    if data.len() < 33 || &data[0..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut pos = 8;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut idat = Vec::new();
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();

    while pos + 12 <= data.len() {
        let len = rbe32(data, pos) as usize;
        let ctype = &data[pos + 4..pos + 8];
        let cdata_start = pos + 8;
        let cdata_end = cdata_start.checked_add(len)?;
        if cdata_end + 4 > data.len() {
            break;
        }
        let cdata = &data[cdata_start..cdata_end];
        match ctype {
            b"IHDR" if len >= 13 => {
                width = rbe32(cdata, 0);
                height = rbe32(cdata, 4);
                bit_depth = cdata[8];
                color_type = cdata[9];
                interlace = cdata[12];
            }
            b"PLTE" => {
                for ch in cdata.chunks_exact(3) {
                    palette.push([ch[0], ch[1], ch[2]]);
                }
            }
            b"tRNS" => {
                trns = cdata.to_vec();
            }
            b"IDAT" => idat.extend_from_slice(cdata),
            b"IEND" => break,
            _ => {}
        }
        pos = cdata_end + 4;
    }

    if width == 0 || height == 0 || width > 8192 || height > 8192 || interlace != 0 {
        return None;
    }
    if bit_depth != 8 && !(color_type == 3 && (bit_depth == 1 || bit_depth == 2 || bit_depth == 4)) && !(color_type == 0 && bit_depth == 1) {
        if bit_depth != 16 { return None; }
    }

    let bpp_bits: usize = match color_type {
        0 => bit_depth as usize,
        2 => 3 * bit_depth as usize,
        3 => bit_depth as usize,
        4 => 2 * bit_depth as usize,
        6 => 4 * bit_depth as usize,
        _ => return None,
    };
    let stride = (width as usize * bpp_bits + 7) / 8;
    let bpp = (bpp_bits + 7) / 8;
    let expected = (stride + 1) * height as usize;
    let raw = inflate_zlib(&idat, expected).ok()?;
    if raw.len() < expected {
        return None;
    }

    let mut recon = vec![0u8; stride * height as usize];
    for y in 0..height as usize {
        let filter = raw[y * (stride + 1)];
        let src = &raw[y * (stride + 1) + 1..y * (stride + 1) + 1 + stride];
        let dst_off = y * stride;
        let prev_off = dst_off.saturating_sub(stride);
        for x in 0..stride {
            let a = if x >= bpp { recon[dst_off + x - bpp] } else { 0 };
            let b = if y > 0 { recon[prev_off + x] } else { 0 };
            let c = if y > 0 && x >= bpp { recon[prev_off + x - bpp] } else { 0 };
            let v = match filter {
                0 => src[x],
                1 => src[x].wrapping_add(a),
                2 => src[x].wrapping_add(b),
                3 => src[x].wrapping_add((((a as u16) + (b as u16)) / 2) as u8),
                4 => src[x].wrapping_add(paeth(a, b, c)),
                _ => src[x],
            };
            recon[dst_off + x] = v;
        }
    }

    let mut pixels = vec![255u8; (width as usize) * (height as usize) * 4];
    for y in 0..height as usize {
        let row = &recon[y * stride..(y + 1) * stride];
        for x in 0..width as usize {
            let di = (y * width as usize + x) * 4;
            match (color_type, bit_depth) {
                (6, 8) => {
                    pixels[di..di + 4].copy_from_slice(&row[x * 4..x * 4 + 4]);
                }
                (2, 8) => {
                    pixels[di] = row[x * 3];
                    pixels[di + 1] = row[x * 3 + 1];
                    pixels[di + 2] = row[x * 3 + 2];
                }
                (0, 8) => {
                    let g = row[x];
                    pixels[di] = g; pixels[di + 1] = g; pixels[di + 2] = g;
                }
                (4, 8) => {
                    let g = row[x * 2];
                    pixels[di] = g; pixels[di + 1] = g; pixels[di + 2] = g; pixels[di + 3] = row[x * 2 + 1];
                }
                (3, 8) => {
                    let idx = row[x] as usize;
                    if let Some(&[r, g, b]) = palette.get(idx) {
                        pixels[di] = r; pixels[di + 1] = g; pixels[di + 2] = b;
                    }
                    if let Some(&a) = trns.get(idx) {
                        pixels[di + 3] = a;
                    }
                }
                (6, 16) => {
                    pixels[di] = row[x * 8];
                    pixels[di + 1] = row[x * 8 + 2];
                    pixels[di + 2] = row[x * 8 + 4];
                    pixels[di + 3] = row[x * 8 + 6];
                }
                (2, 16) => {
                    pixels[di] = row[x * 6];
                    pixels[di + 1] = row[x * 6 + 2];
                    pixels[di + 2] = row[x * 6 + 4];
                }
                (0, 1) => {
                    let bit = (row[x / 8] >> (7 - (x % 8))) & 1;
                    let v = if bit == 1 { 255 } else { 0 };
                    pixels[di] = v; pixels[di + 1] = v; pixels[di + 2] = v;
                }
                (3, 4) => {
                    let idx = ((row[x / 2] >> (4 * (1 - (x % 2)))) & 0x0F) as usize;
                    if let Some(&[r, g, b]) = palette.get(idx) {
                        pixels[di] = r; pixels[di + 1] = g; pixels[di + 2] = b;
                    }
                    if let Some(&a) = trns.get(idx) { pixels[di + 3] = a; }
                }
                (3, 2) => {
                    let idx = ((row[x / 4] >> (2 * (3 - (x % 4)))) & 0x03) as usize;
                    if let Some(&[r, g, b]) = palette.get(idx) {
                        pixels[di] = r; pixels[di + 1] = g; pixels[di + 2] = b;
                    }
                }
                (3, 1) => {
                    let idx = ((row[x / 8] >> (7 - (x % 8))) & 1) as usize;
                    if let Some(&[r, g, b]) = palette.get(idx) {
                        pixels[di] = r; pixels[di + 1] = g; pixels[di + 2] = b;
                    }
                }
                _ => {}
            }
        }
    }

    Some(RgbaImage { width, height, pixels })
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i32 + b as i32 - c as i32;
    let pa = (p - a as i32).abs();
    let pb = (p - b as i32).abs();
    let pc = (p - c as i32).abs();
    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
}

pub fn decode_bmp(data: &[u8]) -> Option<RgbaImage> {
    if data.len() < 54 || &data[0..2] != b"BM" {
        return None;
    }
    let off = rle32(data, 10) as usize;
    let width = rle32(data, 18) as i32;
    let height_raw = rle32(data, 22) as i32;
    let bpp = rle16(data, 28);
    if width <= 0 || height_raw == 0 || (bpp != 24 && bpp != 32) {
        return None;
    }
    let top_down = height_raw < 0;
    let height = height_raw.unsigned_abs();
    let w = width as usize;
    let h = height as usize;
    if w > 8192 || h > 8192 { return None; }
    let bytes_pp = (bpp / 8) as usize;
    let row_stride = ((w * bytes_pp) + 3) & !3;
    let mut pixels = vec![255u8; w * h * 4];
    for y in 0..h {
        let src_y = if top_down { y } else { h - 1 - y };
        let rstart = off + src_y * row_stride;
        if rstart + w * bytes_pp > data.len() { break; }
        for x in 0..w {
            let si = rstart + x * bytes_pp;
            let di = (y * w + x) * 4;
            pixels[di] = data[si + 2];
            pixels[di + 1] = data[si + 1];
            pixels[di + 2] = data[si];
            pixels[di + 3] = if bytes_pp == 4 { data[si + 3] } else { 255 };
        }
    }
    Some(RgbaImage { width: width as u32, height, pixels })
}

pub fn decode_ppm(data: &[u8]) -> Option<RgbaImage> {
    let binary_rgb = data.starts_with(b"P6");
    let mut i = 2;
    let mut nums = Vec::new();
    while nums.len() < 3 && i < data.len() {
        while i < data.len() && data[i].is_ascii_whitespace() { i += 1; }
        if i < data.len() && data[i] == b'#' {
            while i < data.len() && data[i] != b'\n' { i += 1; }
            continue;
        }
        let s = i;
        while i < data.len() && data[i].is_ascii_digit() { i += 1; }
        if s < i {
            nums.push(std::str::from_utf8(&data[s..i]).ok()?.parse::<usize>().ok()?);
        } else {
            return None;
        }
    }
    if i < data.len() && data[i].is_ascii_whitespace() { i += 1; }
    let (w, h, _maxv) = (nums[0], nums[1], nums[2]);
    if w == 0 || h == 0 || w > 8192 || h > 8192 { return None; }
    let mut pixels = vec![255u8; w * h * 4];
    if binary_rgb {
        if i + w * h * 3 > data.len() { return None; }
        for idx in 0..w * h {
            pixels[idx * 4] = data[i + idx * 3];
            pixels[idx * 4 + 1] = data[i + idx * 3 + 1];
            pixels[idx * 4 + 2] = data[i + idx * 3 + 2];
        }
    } else {
        if i + w * h > data.len() { return None; }
        for idx in 0..w * h {
            let g = data[i + idx];
            pixels[idx * 4] = g; pixels[idx * 4 + 1] = g; pixels[idx * 4 + 2] = g;
        }
    }
    Some(RgbaImage { width: w as u32, height: h as u32, pixels })
}
