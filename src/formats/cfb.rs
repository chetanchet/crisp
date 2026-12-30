#![allow(dead_code)]

/// OLE2 Compound File Binary (CFB) reader for legacy Microsoft Office files:
/// Word 97-2003 (.doc), Excel 97-2003 (.xls), PowerPoint 97-2003 (.ppt), Outlook (.msg).

pub const CFB_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const ENDOFCHAIN: u32 = 0xFFFFFFFE;
const FREESECT: u32 = 0xFFFFFFFF;
const FATSECT: u32 = 0xFFFFFFFD;
const DIFSECT: u32 = 0xFFFFFFFC;

#[derive(Clone, Debug)]
pub struct CfbEntry {
    pub name: String,
    pub obj_type: u8, // 1=storage, 2=stream, 5=root
    pub start_sector: u32,
    pub size: u64,
    pub parent_path: String,
}

impl CfbEntry {
    pub fn full_path(&self) -> String {
        if self.parent_path.is_empty() {
            self.name.clone()
        } else {
            format!("{}/{}", self.parent_path, self.name)
        }
    }
}

pub struct Cfb<'a> {
    data: &'a [u8],
    sector_size: usize,
    mini_sector_size: usize,
    mini_cutoff: u64,
    fat: Vec<u32>,
    mini_fat: Vec<u32>,
    mini_stream: Vec<u8>,
    pub entries: Vec<CfbEntry>,
}

fn ru16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}
fn ru32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}
fn ru64(b: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        b[off], b[off + 1], b[off + 2], b[off + 3],
        b[off + 4], b[off + 5], b[off + 6], b[off + 7],
    ])
}

pub fn is_cfb(data: &[u8]) -> bool {
    data.len() >= 512 && data[..8] == CFB_MAGIC
}

impl<'a> Cfb<'a> {
    pub fn open(data: &'a [u8]) -> Result<Self, String> {
        if !is_cfb(data) {
            return Err("not an OLE2 Compound File Binary".to_string());
        }
        let major_ver = ru16(data, 26);
        let sector_shift = ru16(data, 30) as u32;
        let mini_shift = ru16(data, 32) as u32;
        let sector_size = 1usize.checked_shl(sector_shift).unwrap_or(512).max(512);
        let mini_sector_size = 1usize.checked_shl(mini_shift).unwrap_or(64).max(64);
        let num_fat_sectors = ru32(data, 44) as usize;
        let first_dir_sector = ru32(data, 48);
        let mini_cutoff = ru32(data, 56) as u64;
        let first_minifat_sector = ru32(data, 60);
        let num_minifat_sectors = ru32(data, 64) as usize;
        let mut first_difat_sector = ru32(data, 68);
        let num_difat_sectors = ru32(data, 72) as usize;

        // Collect FAT sector indices from DIFAT
        let mut fat_sectors = Vec::with_capacity(num_fat_sectors.min(4096));
        for i in 0..109 {
            let s = ru32(data, 76 + i * 4);
            if s < 0xFFFFFFFC {
                fat_sectors.push(s);
            }
        }
        let mut difat_guard = 0;
        while first_difat_sector < 0xFFFFFFFC && difat_guard < num_difat_sectors.max(256) {
            difat_guard += 1;
            let off = Self::sector_offset_raw(sector_size, first_difat_sector);
            if off + sector_size > data.len() { break; }
            let entries_per = sector_size / 4;
            for i in 0..entries_per - 1 {
                let s = ru32(data, off + i * 4);
                if s < 0xFFFFFFFC {
                    fat_sectors.push(s);
                }
            }
            first_difat_sector = ru32(data, off + (entries_per - 1) * 4);
        }

        // Build FAT table
        let mut fat = Vec::with_capacity(fat_sectors.len() * (sector_size / 4));
        for &fs in &fat_sectors {
            let off = Self::sector_offset_raw(sector_size, fs);
            if off + sector_size > data.len() { break; }
            for i in 0..(sector_size / 4) {
                fat.push(ru32(data, off + i * 4));
            }
        }

        let mut cfb = Self {
            data,
            sector_size,
            mini_sector_size,
            mini_cutoff,
            fat,
            mini_fat: Vec::new(),
            mini_stream: Vec::new(),
            entries: Vec::new(),
        };

        // Read directory stream
        let dir_bytes = cfb.read_chain(first_dir_sector, None);
        let entry_count = dir_bytes.len() / 128;
        let mut raw_entries: Vec<(String, u8, u32, u32, u32, u32, u64)> = Vec::with_capacity(entry_count);
        for i in 0..entry_count {
            let base = i * 128;
            let name_bytes_len = (ru16(&dir_bytes, base + 64) as usize).min(64);
            let name = if name_bytes_len >= 2 {
                let u16s: Vec<u16> = (0..(name_bytes_len - 2) / 2)
                    .map(|j| ru16(&dir_bytes, base + j * 2))
                    .collect();
                String::from_utf16_lossy(&u16s)
            } else {
                String::new()
            };
            let obj_type = dir_bytes[base + 66];
            let left = ru32(&dir_bytes, base + 68);
            let right = ru32(&dir_bytes, base + 72);
            let child = ru32(&dir_bytes, base + 76);
            let start = ru32(&dir_bytes, base + 116);
            let size = if major_ver == 3 {
                ru32(&dir_bytes, base + 120) as u64
            } else {
                ru64(&dir_bytes, base + 120)
            };
            raw_entries.push((name, obj_type, left, right, child, start, size));
        }

        // Read MiniFAT
        if first_minifat_sector < 0xFFFFFFFC && num_minifat_sectors > 0 {
            let mf_bytes = cfb.read_chain(first_minifat_sector, Some((num_minifat_sectors * sector_size) as u64));
            for i in 0..(mf_bytes.len() / 4) {
                cfb.mini_fat.push(ru32(&mf_bytes, i * 4));
            }
        }

        // Read root entry mini-stream
        if let Some(root) = raw_entries.first() {
            if root.1 == 5 && root.5 < 0xFFFFFFFC && root.6 > 0 {
                cfb.mini_stream = cfb.read_chain(root.5, Some(root.6));
            }
        }

        // Traverse directory tree (iterative DFS)
        if !raw_entries.is_empty() {
            let root_child = raw_entries[0].4;
            if root_child != FREESECT && (root_child as usize) < raw_entries.len() {
                let mut stack = vec![(root_child as usize, String::new())];
                let mut visited = vec![false; raw_entries.len()];
                while let Some((idx, parent)) = stack.pop() {
                    if idx >= raw_entries.len() || visited[idx] { continue; }
                    visited[idx] = true;
                    let (ref name, obj_type, left, right, child, start, size) = raw_entries[idx];
                    if left != FREESECT && (left as usize) < raw_entries.len() {
                        stack.push((left as usize, parent.clone()));
                    }
                    if right != FREESECT && (right as usize) < raw_entries.len() {
                        stack.push((right as usize, parent.clone()));
                    }
                    if obj_type == 1 || obj_type == 2 {
                        let next_parent = if parent.is_empty() { name.clone() } else { format!("{}/{}", parent, name) };
                        cfb.entries.push(CfbEntry {
                            name: name.clone(),
                            obj_type,
                            start_sector: start,
                            size,
                            parent_path: parent,
                        });
                        if obj_type == 1 && child != FREESECT && (child as usize) < raw_entries.len() {
                            stack.push((child as usize, next_parent));
                        }
                    }
                }
            }
        }

        let _ = (FATSECT, DIFSECT, ENDOFCHAIN);
        Ok(cfb)
    }

    fn sector_offset_raw(sector_size: usize, sector: u32) -> usize {
        ((sector as usize).saturating_add(1)).saturating_mul(sector_size)
    }

    fn read_chain(&self, start: u32, limit: Option<u64>) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cur = start;
        let mut steps = 0;
        let max_steps = self.fat.len().max(1) + 4;
        while cur < 0xFFFFFFFC && steps < max_steps {
            steps += 1;
            let off = Self::sector_offset_raw(self.sector_size, cur);
            if off >= self.data.len() { break; }
            let end = (off + self.sector_size).min(self.data.len());
            out.extend_from_slice(&self.data[off..end]);
            if let Some(lim) = limit {
                if out.len() as u64 >= lim {
                    out.truncate(lim as usize);
                    break;
                }
            }
            cur = match self.fat.get(cur as usize) {
                Some(&n) => n,
                None => break,
            };
        }
        out
    }

    fn read_mini_chain(&self, start: u32, size: u64) -> Vec<u8> {
        let mut out = Vec::with_capacity(size as usize);
        let mut cur = start;
        let mut steps = 0;
        let max_steps = self.mini_fat.len().max(1) + 4;
        while cur < 0xFFFFFFFC && steps < max_steps && (out.len() as u64) < size {
            steps += 1;
            let off = (cur as usize).saturating_mul(self.mini_sector_size);
            if off >= self.mini_stream.len() { break; }
            let end = (off + self.mini_sector_size).min(self.mini_stream.len());
            out.extend_from_slice(&self.mini_stream[off..end]);
            cur = match self.mini_fat.get(cur as usize) {
                Some(&n) => n,
                None => break,
            };
        }
        out.truncate(size as usize);
        out
    }

    pub fn read_stream(&self, entry: &CfbEntry) -> Vec<u8> {
        if entry.obj_type != 2 || entry.size == 0 || entry.start_sector >= 0xFFFFFFFC {
            return Vec::new();
        }
        if entry.size < self.mini_cutoff && !self.mini_stream.is_empty() {
            self.read_mini_chain(entry.start_sector, entry.size)
        } else {
            self.read_chain(entry.start_sector, Some(entry.size))
        }
    }

    pub fn read_by_name(&self, name: &str) -> Option<Vec<u8>> {
        let e = self.entries.iter().find(|e| e.obj_type == 2 && e.name.eq_ignore_ascii_case(name))?;
        Some(self.read_stream(e))
    }

    pub fn read_by_path(&self, path: &str) -> Option<Vec<u8>> {
        let e = self.entries.iter().find(|e| e.obj_type == 2 && e.full_path().eq_ignore_ascii_case(path))?;
        Some(self.read_stream(e))
    }

    pub fn stream_names(&self) -> Vec<String> {
        self.entries.iter().filter(|e| e.obj_type == 2).map(|e| e.full_path()).collect()
    }
}

/// Extract OLE2 SummaryInformation strings (Title, Author, Subject, Application).
pub fn parse_summary_info(bytes: &[u8]) -> (Option<String>, Option<String>, Option<String>) {
    if bytes.len() < 48 {
        return (None, None, None);
    }
    let sec_offset = ru32(bytes, 44) as usize;
    if sec_offset + 8 > bytes.len() {
        return (None, None, None);
    }
    let num_props = ru32(bytes, sec_offset + 4) as usize;
    let mut title = None;
    let mut subject = None;
    let mut author = None;

    for i in 0..num_props.min(64) {
        let p = sec_offset + 8 + i * 8;
        if p + 8 > bytes.len() { break; }
        let pid = ru32(bytes, p);
        let prop_off = sec_offset + ru32(bytes, p + 4) as usize;
        if prop_off + 8 > bytes.len() { continue; }
        let vt = ru32(bytes, prop_off);
        if vt == 30 || vt == 31 {
            let count = ru32(bytes, prop_off + 4) as usize;
            let start = prop_off + 8;
            let val = if vt == 30 {
                let end = (start + count).min(bytes.len());
                let slice = &bytes[start..end];
                let nul = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
                String::from_utf8_lossy(&slice[..nul]).trim().to_string()
            } else {
                let byte_len = count.saturating_mul(2);
                let end = (start + byte_len).min(bytes.len());
                let u16s: Vec<u16> = bytes[start..end]
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .take_while(|&c| c != 0)
                    .collect();
                String::from_utf16_lossy(&u16s).trim().to_string()
            };
            if !val.is_empty() {
                match pid {
                    2 => title = Some(val),
                    3 => subject = Some(val),
                    4 => author = Some(val),
                    _ => {}
                }
            }
        }
    }
    (title, subject, author)
}
