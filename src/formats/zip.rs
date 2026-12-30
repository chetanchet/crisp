#![allow(dead_code)]

use std::ffi::{c_char, c_int, c_long, c_uchar, c_uint, c_ulong, c_void};
use std::ptr;

#[repr(C)]
struct ZStream {
    next_in: *const c_uchar,
    avail_in: c_uint,
    total_in: c_ulong,
    next_out: *mut c_uchar,
    avail_out: c_uint,
    total_out: c_ulong,
    msg: *const c_char,
    state: *mut c_void,
    zalloc: *mut c_void,
    zfree: *mut c_void,
    opaque: *mut c_void,
    data_type: c_int,
    adler: c_ulong,
    reserved: c_ulong,
}

const Z_OK: c_int = 0;
const Z_STREAM_END: c_int = 1;
const Z_NO_FLUSH: c_int = 0;
const Z_BUF_ERROR: c_int = -5;
const ZLIB_VERSION: &[u8] = b"1.2.13\0";

extern "C" {
    fn inflateInit2_(
        strm: *mut ZStream,
        window_bits: c_int,
        version: *const c_char,
        stream_size: c_int,
    ) -> c_int;
    fn inflate(strm: *mut ZStream, flush: c_int) -> c_int;
    fn inflateEnd(strm: *mut ZStream) -> c_int;
    fn uncompress(
        dest: *mut c_uchar,
        dest_len: *mut c_ulong,
        source: *const c_uchar,
        source_len: c_ulong,
    ) -> c_int;
}

/// Decompress raw DEFLATE (window_bits = -15), zlib (15), or auto zlib/gzip (47).
pub fn inflate_with_bits(input: &[u8], window_bits: i32, size_hint: usize) -> Result<Vec<u8>, String> {
    if input.is_empty() {
        return Ok(Vec::new());
    }
    let cap = size_hint.max(input.len().saturating_mul(3)).max(256).min(128 * 1024 * 1024);
    let mut out = vec![0u8; cap];
    let mut strm = ZStream {
        next_in: input.as_ptr(),
        avail_in: input.len().min(u32::MAX as usize) as c_uint,
        total_in: 0,
        next_out: out.as_mut_ptr(),
        avail_out: out.len().min(u32::MAX as usize) as c_uint,
        total_out: 0,
        msg: ptr::null(),
        state: ptr::null_mut(),
        zalloc: ptr::null_mut(),
        zfree: ptr::null_mut(),
        opaque: ptr::null_mut(),
        data_type: 0,
        adler: 0,
        reserved: 0,
    };

    let rc = unsafe {
        inflateInit2_(
            &mut strm,
            window_bits as c_int,
            ZLIB_VERSION.as_ptr() as *const c_char,
            std::mem::size_of::<ZStream>() as c_int,
        )
    };
    if rc != Z_OK {
        return Err(format!("zlib inflateInit2_ failed: {}", rc));
    }

    let mut status;
    loop {
        status = unsafe { inflate(&mut strm, Z_NO_FLUSH) };
        if status == Z_STREAM_END {
            break;
        }
        if status == Z_OK || status == Z_BUF_ERROR {
            if strm.avail_out == 0 {
                let used = strm.total_out as usize;
                let new_len = out.len().saturating_mul(2).min(256 * 1024 * 1024);
                if new_len <= out.len() {
                    unsafe { inflateEnd(&mut strm) };
                    return Err("decompressed data exceeds 256 MB safety cap".to_string());
                }
                out.resize(new_len, 0);
                strm.next_out = unsafe { out.as_mut_ptr().add(used) };
                strm.avail_out = (out.len() - used).min(u32::MAX as usize) as c_uint;
                continue;
            }
            if strm.avail_in == 0 {
                // Truncated stream: return what we got rather than failing hard on PDF quirks.
                break;
            }
        } else {
            unsafe { inflateEnd(&mut strm) };
            return Err(format!("zlib inflate error: {}", status));
        }
    }

    let total = strm.total_out as usize;
    unsafe { inflateEnd(&mut strm) };
    out.truncate(total);
    let _ = c_long::MAX;
    Ok(out)
}

pub fn inflate_raw(input: &[u8], size_hint: usize) -> Result<Vec<u8>, String> {
    inflate_with_bits(input, -15, size_hint)
}

pub fn inflate_zlib(input: &[u8], size_hint: usize) -> Result<Vec<u8>, String> {
    inflate_with_bits(input, 15, size_hint)
        .or_else(|_| inflate_with_bits(input, -15, size_hint))
}

#[derive(Clone, Debug)]
pub struct ZipEntry {
    pub name: String,
    pub method: u16,
    pub compressed_size: usize,
    pub uncompressed_size: usize,
    pub local_offset: usize,
}

pub struct ZipArchive<'a> {
    data: &'a [u8],
    pub entries: Vec<ZipEntry>,
}

fn read_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}
fn read_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}
fn read_u64(b: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        b[off], b[off + 1], b[off + 2], b[off + 3],
        b[off + 4], b[off + 5], b[off + 6], b[off + 7],
    ])
}

impl<'a> ZipArchive<'a> {
    pub fn open(data: &'a [u8]) -> Result<Self, String> {
        if data.len() < 22 {
            return Err("file too small for ZIP archive".to_string());
        }
        // Locate End of Central Directory (EOCD) signature PK\x05\x06
        let search_start = data.len().saturating_sub(65557);
        let mut eocd = None;
        for i in (search_start..=data.len() - 22).rev() {
            if data[i] == 0x50 && data[i + 1] == 0x4b && data[i + 2] == 0x05 && data[i + 3] == 0x06 {
                eocd = Some(i);
                break;
            }
        }
        let eocd = eocd.ok_or_else(|| "ZIP end-of-central-directory not found".to_string())?;
        let mut cd_count = read_u16(data, eocd + 10) as usize;
        let mut cd_size = read_u32(data, eocd + 12) as usize;
        let mut cd_offset = read_u32(data, eocd + 16) as usize;

        // ZIP64 fallback
        if (cd_offset == u32::MAX as usize || cd_size == u32::MAX as usize || cd_count == u16::MAX as usize) && eocd >= 20 {
            let loc = eocd - 20;
            if data[loc..loc + 4] == [0x50, 0x4b, 0x06, 0x07] {
                let z64_off = read_u64(data, loc + 8) as usize;
                if z64_off + 56 <= data.len() && data[z64_off..z64_off + 4] == [0x50, 0x4b, 0x06, 0x06] {
                    cd_count = read_u64(data, z64_off + 32) as usize;
                    cd_size = read_u64(data, z64_off + 40) as usize;
                    cd_offset = read_u64(data, z64_off + 48) as usize;
                }
            }
        }

        if cd_offset > data.len() {
            return Err("ZIP central directory offset out of bounds".to_string());
        }
        let cd_end = cd_offset.saturating_add(cd_size).min(data.len());
        let mut entries = Vec::with_capacity(cd_count.min(4096));
        let mut pos = cd_offset;

        while pos + 46 <= cd_end {
            if data[pos..pos + 4] != [0x50, 0x4b, 0x01, 0x02] {
                break;
            }
            let method = read_u16(data, pos + 10);
            let mut comp_size = read_u32(data, pos + 20) as usize;
            let mut uncomp_size = read_u32(data, pos + 24) as usize;
            let name_len = read_u16(data, pos + 28) as usize;
            let extra_len = read_u16(data, pos + 30) as usize;
            let comment_len = read_u16(data, pos + 32) as usize;
            let mut local_off = read_u32(data, pos + 42) as usize;
            if pos + 46 + name_len > data.len() {
                break;
            }
            let raw_name = &data[pos + 46..pos + 46 + name_len];
            let name = String::from_utf8_lossy(raw_name).replace('\\', "/");

            // Handle ZIP64 extra field
            if comp_size == u32::MAX as usize || uncomp_size == u32::MAX as usize || local_off == u32::MAX as usize {
                let mut ex = pos + 46 + name_len;
                let ex_end = (ex + extra_len).min(data.len());
                while ex + 4 <= ex_end {
                    let id = read_u16(data, ex);
                    let sz = read_u16(data, ex + 2) as usize;
                    let mut p = ex + 4;
                    if id == 0x0001 && p + sz <= ex_end {
                        if uncomp_size == u32::MAX as usize && p + 8 <= ex + 4 + sz {
                            uncomp_size = read_u64(data, p) as usize;
                            p += 8;
                        }
                        if comp_size == u32::MAX as usize && p + 8 <= ex + 4 + sz {
                            comp_size = read_u64(data, p) as usize;
                            p += 8;
                        }
                        if local_off == u32::MAX as usize && p + 8 <= ex + 4 + sz {
                            local_off = read_u64(data, p) as usize;
                        }
                    }
                    ex += 4 + sz;
                }
            }

            entries.push(ZipEntry {
                name,
                method,
                compressed_size: comp_size,
                uncompressed_size: uncomp_size,
                local_offset: local_off,
            });
            pos += 46 + name_len + extra_len + comment_len;
        }

        Ok(Self { data, entries })
    }

    pub fn has(&self, path: &str) -> bool {
        let p = path.trim_start_matches('/');
        self.entries.iter().any(|e| e.name.trim_start_matches('/').eq_ignore_ascii_case(p))
    }

    pub fn names_with_prefix(&self, prefix: &str) -> Vec<&str> {
        let pf = prefix.to_ascii_lowercase();
        self.entries
            .iter()
            .filter(|e| e.name.to_ascii_lowercase().starts_with(&pf))
            .map(|e| e.name.as_str())
            .collect()
    }

    pub fn read_entry(&self, entry: &ZipEntry) -> Result<Vec<u8>, String> {
        let lo = entry.local_offset;
        if lo + 30 > self.data.len() || self.data[lo..lo + 4] != [0x50, 0x4b, 0x03, 0x04] {
            return Err(format!("invalid local header for {}", entry.name));
        }
        let name_len = read_u16(self.data, lo + 26) as usize;
        let extra_len = read_u16(self.data, lo + 28) as usize;
        let data_start = lo + 30 + name_len + extra_len;
        let data_end = data_start.saturating_add(entry.compressed_size);
        if data_end > self.data.len() {
            return Err(format!("truncated entry {}", entry.name));
        }
        let slice = &self.data[data_start..data_end];
        match entry.method {
            0 => Ok(slice.to_vec()),
            8 => inflate_raw(slice, entry.uncompressed_size),
            m => Err(format!("unsupported ZIP compression method {} for {}", m, entry.name)),
        }
    }

    pub fn read_by_name(&self, name: &str) -> Option<Vec<u8>> {
        let target = name.trim_start_matches('/');
        let entry = self
            .entries
            .iter()
            .find(|e| e.name.trim_start_matches('/').eq_ignore_ascii_case(target))?;
        self.read_entry(entry).ok()
    }

    pub fn read_text(&self, name: &str) -> Option<String> {
        let bytes = self.read_by_name(name)?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }
}
