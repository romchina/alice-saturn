//! Streaming AliceSoft DRI `.DAT` archive reader with multi-tier RAM preload and LRU cache.

use crate::audio;
use crate::config::to_upper_ascii;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use yaul::fs::cdfs::{self, DirCache, FileEntry};
use yaul::mm::extram::{self, ExtramBuf};
use yaul::mm::lwram::{self, LwramBuf};
use yaul::mm;

const PRELOAD_CHUNK: usize = 64 * 1024;
const AUTO_PRELOAD_MAX_DISK: usize = 3 * 1024 * 1024;
const LRU_RESERVE_FOR_UNCACHED: usize = 512 * 1024;
const EXTRAM_SAFETY_MARGIN: usize = 64 * 1024;
const LWRAM_SAFETY_MARGIN: usize = 48 * 1024;
const HWRAM_SAFETY_MARGIN: usize = 360 * 1024;
const MAX_LRU_ENTRY_BYTES: usize = 384 * 1024;

#[inline(always)]
fn le16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

enum RamBuf {
    Extram(ExtramBuf),
    Lwram(LwramBuf),
    Hwram(Vec<u8>),
}

impl RamBuf {
    #[inline(always)]
    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Extram(b) => b.as_slice(),
            Self::Lwram(b) => b.as_slice(),
            Self::Hwram(v) => v.as_slice(),
        }
    }

    #[inline(always)]
    fn as_mut_slice(&mut self) -> &mut [u8] {
        match self {
            Self::Extram(b) => b.as_mut_slice(),
            Self::Lwram(b) => b.as_mut_slice(),
            Self::Hwram(v) => v.as_mut_slice(),
        }
    }

    #[inline(always)]
    fn len(&self) -> usize {
        match self {
            Self::Extram(b) => b.len(),
            Self::Lwram(b) => b.len(),
            Self::Hwram(v) => v.len(),
        }
    }
}

fn alloc_extram(len: usize) -> Option<RamBuf> {
    ExtramBuf::new_zeroed(len).map(RamBuf::Extram)
}

fn alloc_lwram_with_reserve(len: usize, min_free: usize) -> Option<RamBuf> {
    if lwram::stats().free < len.saturating_add(min_free) {
        return None;
    }
    LwramBuf::new_zeroed(len).map(RamBuf::Lwram)
}

fn alloc_hwram_with_reserve(len: usize, min_free: usize) -> Option<RamBuf> {
    if mm::stats().free < len.saturating_add(min_free) {
        return None;
    }
    let mut v = Vec::new();
    if v.try_reserve_exact(len).is_err() {
        return None;
    }
    v.resize(len, 0);
    Some(RamBuf::Hwram(v))
}

struct DiskHeader {
    entry: FileEntry,
    ptrs: Vec<u16>,
    cached_data: Option<RamBuf>,
}

struct LruEntry {
    d_slot: u8,
    link_idx: u16,
    tick: u32,
    data: RamBuf,
}

pub struct DriArchive {
    suffix: String,
    link_table: Vec<u8>,
    disks: [Option<DiskHeader>; 26],
    lru: Vec<LruEntry>,
    lru_bytes: usize,
    lru_budget: usize,
    lru_tick: u32,
}

impl DriArchive {
    pub fn empty() -> Self {
        Self {
            suffix: String::new(),
            link_table: Vec::new(),
            disks: core::array::from_fn(|_| None),
            lru: Vec::new(),
            lru_bytes: 0,
            lru_budget: 0,
            lru_tick: 0,
        }
    }

    pub fn open(dir: &DirCache, file_name: &str) -> Option<Self> {
        let upper = to_upper_ascii(file_name);
        if upper.len() < 2 {
            return None;
        }
        let suffix = String::from(&upper[1..]);
        let disk_entry = dir.find(&upper)?;

        audio::before_cd_data_read();
        let res = Self::open_with_entry(disk_entry, suffix, &upper);
        audio::after_cd_data_read();
        res
    }

    fn open_with_entry(entry: FileEntry, suffix: String, upper: &str) -> Option<Self> {
        let first_disk_hdr = read_disk_header(&entry)?;
        if first_disk_hdr.ptrs.len() < 2 {
            return None;
        }
        let map_off = (first_disk_hdr.ptrs[0].checked_sub(1)? as u32) * 256;
        let map_end = (first_disk_hdr.ptrs[1].checked_sub(1)? as u32) * 256;
        if map_end <= map_off || map_end > entry.size {
            return None;
        }
        let map_len = (map_end - map_off) as usize;
        let mut link_table = vec![0u8; map_len];
        let got = cdfs::read_range(&entry, map_off, &mut link_table).ok()?;
        if got != map_len {
            return None;
        }

        let mut disks: [Option<DiskHeader>; 26] = core::array::from_fn(|_| None);
        let first_byte = upper.as_bytes()[0];
        let first_idx = if first_byte.is_ascii_uppercase() {
            (first_byte - b'A') as usize
        } else {
            0
        };
        disks[first_idx] = Some(first_disk_hdr);

        let mut arc = Self {
            suffix,
            link_table,
            disks,
            lru: Vec::new(),
            lru_bytes: 0,
            lru_budget: 0,
            lru_tick: 0,
        };
        arc.refresh_lru_budget();
        Some(arc)
    }

    fn refresh_lru_budget(&mut self) {
        let ext = if extram::is_available() {
            extram::stats().free.saturating_sub(EXTRAM_SAFETY_MARGIN)
        } else {
            0
        };
        let lw = lwram::stats().free.saturating_sub(LWRAM_SAFETY_MARGIN);
        let hw = if ext == 0 {
            mm::stats().free.saturating_sub(HWRAM_SAFETY_MARGIN).min(192 * 1024)
        } else {
            0
        };
        self.lru_budget = self.lru_bytes.saturating_add(ext).saturating_add(lw).saturating_add(hw);
    }

    /// Preloads all archive disks sharing this suffix (e.g. `ADISK.DAT`, `BDISK.DAT`)
    /// into RAM while their cumulative size fits within `max_bytes`.
    pub fn preload_whole_file(
        &mut self,
        dir: &DirCache,
        max_bytes: usize,
        mut on_progress: impl FnMut(usize, usize),
    ) -> bool {
        if self.suffix.is_empty() {
            return false;
        }
        let mut selected: Vec<(usize, usize)> = Vec::new();
        let mut total_bytes = 0usize;

        audio::before_cd_data_read();
        for d_slot in 0..26usize {
            if self.disks[d_slot].is_none() {
                let mut fname = String::with_capacity(1 + self.suffix.len());
                fname.push((b'A' + (d_slot as u8)) as char);
                fname.push_str(&self.suffix);
                if let Some(entry) = dir.find(&fname) {
                    if let Some(hdr) = read_disk_header(&entry) {
                        self.disks[d_slot] = Some(hdr);
                    }
                }
            }
            if let Some(ref hdr) = self.disks[d_slot] {
                if hdr.cached_data.is_some() {
                    continue;
                }
                let size = hdr.entry.size as usize;
                if size > 0 && total_bytes.saturating_add(size) <= max_bytes {
                    selected.push((d_slot, size));
                    total_bytes += size;
                }
            }
        }
        audio::after_cd_data_read();

        if selected.is_empty() {
            self.refresh_lru_budget();
            return false;
        }

        let show_bar = total_bytes >= 256 * 1024;
        if show_bar {
            on_progress(0, total_bytes);
        }

        let mut done = 0usize;
        audio::before_cd_data_read();
        for (d_slot, size) in selected {
            let Some(entry) = self.disks[d_slot].as_ref().map(|h| h.entry) else {
                continue;
            };
            let Some(mut buf) = alloc_hwram_with_reserve(size, HWRAM_SAFETY_MARGIN)
                .or_else(|| alloc_extram(size))
                .or_else(|| alloc_lwram_with_reserve(size, LWRAM_SAFETY_MARGIN))
            else {
                continue;
            };
            let ok = stream_into_rambuf(&entry, &mut buf, done, total_bytes, show_bar, &mut on_progress);
            if ok {
                done += size;
                if let Some(ref mut hdr) = self.disks[d_slot] {
                    hdr.cached_data = Some(buf);
                }
            }
        }
        audio::after_cd_data_read();

        self.refresh_lru_budget();
        done > 0 && show_bar
    }

    /// Greedily preloads the smallest-entry CG archive disks into an Extended RAM Cartridge.
    pub fn preload_cg_disks(
        &mut self,
        dir: &DirCache,
        mode: u8,
        mut on_progress: impl FnMut(usize, usize),
    ) -> bool {
        if mode == 0 || !extram::is_available() || self.suffix.is_empty() {
            self.refresh_lru_budget();
            return false;
        }

        // Open headers for all existing A..Z disks sharing this archive suffix.
        let mut candidates: Vec<(usize, usize, usize)> = Vec::new();
        audio::before_cd_data_read();
        for d_slot in 0..26usize {
            if self.disks[d_slot].is_none() {
                let mut fname = String::with_capacity(1 + self.suffix.len());
                fname.push((b'A' + (d_slot as u8)) as char);
                fname.push_str(&self.suffix);
                if let Some(entry) = dir.find(&fname) {
                    if let Some(hdr) = read_disk_header(&entry) {
                        self.disks[d_slot] = Some(hdr);
                    }
                }
            }
            if let Some(ref hdr) = self.disks[d_slot] {
                if hdr.cached_data.is_some() {
                    continue;
                }
                let size = hdr.entry.size as usize;
                if size == 0 || (mode == 1 && size > AUTO_PRELOAD_MAX_DISK) {
                    continue;
                }
                let entry_count = hdr.ptrs.len().saturating_sub(2).max(1);
                let avg_entry = size / entry_count;
                candidates.push((d_slot, size, avg_entry));
            }
        }
        audio::after_cd_data_read();

        if candidates.is_empty() {
            self.refresh_lru_budget();
            return false;
        }

        // Prefer denser disks (smaller average CG size) so the most frequently used assets stay resident.
        candidates.sort_unstable_by_key(|c| (c.2, c.1));

        let avail = extram::stats().free.saturating_sub(EXTRAM_SAFETY_MARGIN);
        let mut selected: Vec<(usize, usize)> = Vec::new();
        let mut used = 0usize;
        for (idx, &(d_slot, size, _)) in candidates.iter().enumerate() {
            let remaining_after = candidates.len() - idx - 1;
            let reserve = if remaining_after > 0 {
                LRU_RESERVE_FOR_UNCACHED
            } else {
                0
            };
            if used.saturating_add(size).saturating_add(reserve) <= avail {
                selected.push((d_slot, size));
                used += size;
            }
        }

        if selected.is_empty() {
            self.refresh_lru_budget();
            return false;
        }

        let total_bytes = used;
        let show_bar = total_bytes >= 256 * 1024;
        if show_bar {
            on_progress(0, total_bytes);
        }

        let mut done = 0usize;
        audio::before_cd_data_read();
        for (d_slot, size) in selected {
            let Some(entry) = self.disks[d_slot].as_ref().map(|h| h.entry) else {
                continue;
            };
            let Some(mut buf) = alloc_extram(size) else {
                break;
            };
            let ok = stream_into_rambuf(&entry, &mut buf, done, total_bytes, show_bar, &mut on_progress);
            if ok {
                done += size;
                if let Some(ref mut hdr) = self.disks[d_slot] {
                    hdr.cached_data = Some(buf);
                }
            }
        }
        audio::after_cd_data_read();

        self.refresh_lru_budget();
        show_bar && done > 0
    }

    /// Loads 1-based `page` into `out` (reusing `out`'s allocation) and returns `true` on success.
    pub fn load_into(&mut self, dir: &DirCache, page: usize, out: &mut Vec<u8>) -> bool {
        out.clear();
        if page == 0 || self.link_table.is_empty() {
            return false;
        }
        let map_pos = (page - 1) * 2;
        if map_pos + 1 >= self.link_table.len() {
            return false;
        }
        let disk_num = self.link_table[map_pos] as usize;
        let link_idx = self.link_table[map_pos + 1] as usize;
        if disk_num == 0 || disk_num == 0x1A || disk_num > 26 || link_idx == 0 {
            return false;
        }
        let d_slot = disk_num - 1;

        // Fast path 1: entire disk is resident in RAM (zero CD-ROM access, zero CD-DA interruption).
        if let Some(ref hdr) = self.disks[d_slot] {
            if let Some(ref buf) = hdr.cached_data {
                if link_idx + 1 >= hdr.ptrs.len() {
                    return false;
                }
                let s_sec = hdr.ptrs[link_idx];
                let e_sec = hdr.ptrs[link_idx + 1];
                if s_sec == 0 || e_sec <= s_sec {
                    return false;
                }
                let offset = ((s_sec - 1) as usize) * 256;
                let len = ((e_sec - s_sec) as usize) * 256;
                let data = buf.as_slice();
                if offset.saturating_add(len) > data.len() {
                    return false;
                }
                out.extend_from_slice(&data[offset..offset + len]);
                return true;
            }
        }

        // Fast path 2: hit in page-level LRU cache.
        if let Some(pos) = self
            .lru
            .iter()
            .position(|e| e.d_slot == d_slot as u8 && e.link_idx == link_idx as u16)
        {
            self.lru_tick = self.lru_tick.wrapping_add(1);
            let tick = self.lru_tick;
            let entry = &mut self.lru[pos];
            entry.tick = tick;
            out.extend_from_slice(entry.data.as_slice());
            return true;
        }

        // Slow path: read from CD-ROM, wrapping playback pause/resume around the read.
        audio::before_cd_data_read();
        let ok = self.load_locked(dir, d_slot, link_idx, out);
        audio::after_cd_data_read();

        if ok {
            self.put_lru(d_slot as u8, link_idx as u16, out.as_slice());
        }
        ok
    }

    fn evict_oldest(&mut self) -> bool {
        if self.lru.is_empty() {
            return false;
        }
        let mut oldest_idx = 0usize;
        let mut oldest_tick = self.lru[0].tick;
        for (i, e) in self.lru.iter().enumerate().skip(1) {
            if e.tick < oldest_tick {
                oldest_tick = e.tick;
                oldest_idx = i;
            }
        }
        let removed = self.lru.swap_remove(oldest_idx);
        self.lru_bytes = self.lru_bytes.saturating_sub(removed.data.len());
        true
    }

    fn put_lru(&mut self, d_slot: u8, link_idx: u16, payload: &[u8]) {
        let len = payload.len();
        if len == 0 || len > MAX_LRU_ENTRY_BYTES || len > self.lru_budget {
            return;
        }
        while self.lru_bytes.saturating_add(len) > self.lru_budget {
            if !self.evict_oldest() {
                return;
            }
        }
        loop {
            let buf_opt = alloc_extram(len)
                .or_else(|| alloc_lwram_with_reserve(len, LWRAM_SAFETY_MARGIN))
                .or_else(|| alloc_hwram_with_reserve(len, HWRAM_SAFETY_MARGIN));
            if let Some(mut buf) = buf_opt {
                buf.as_mut_slice().copy_from_slice(payload);
                self.lru_tick = self.lru_tick.wrapping_add(1);
                self.lru.push(LruEntry {
                    d_slot,
                    link_idx,
                    tick: self.lru_tick,
                    data: buf,
                });
                self.lru_bytes += len;
                return;
            }
            if !self.evict_oldest() {
                return;
            }
        }
    }

    fn load_locked(
        &mut self,
        dir: &DirCache,
        d_slot: usize,
        link_idx: usize,
        out: &mut Vec<u8>,
    ) -> bool {
        if self.disks[d_slot].is_none() {
            let mut fname = String::with_capacity(1 + self.suffix.len());
            fname.push((b'A' + (d_slot as u8)) as char);
            fname.push_str(&self.suffix);
            let Some(entry) = dir.find(&fname) else {
                return false;
            };
            let Some(hdr) = read_disk_header(&entry) else {
                return false;
            };
            self.disks[d_slot] = Some(hdr);
        }

        let Some(ref hdr) = self.disks[d_slot] else {
            return false;
        };
        if link_idx + 1 >= hdr.ptrs.len() {
            return false;
        }
        let s_sec = hdr.ptrs[link_idx];
        let e_sec = hdr.ptrs[link_idx + 1];
        if s_sec == 0 || e_sec <= s_sec {
            return false;
        }
        let offset = ((s_sec - 1) as u32) * 256;
        let len = ((e_sec - s_sec) as usize) * 256;
        if offset as usize + len > hdr.entry.size as usize {
            return false;
        }

        out.resize(len, 0);
        match cdfs::read_range(&hdr.entry, offset, out.as_mut_slice()) {
            Ok(got) if got == len => true,
            _ => {
                out.clear();
                false
            }
        }
    }
}

fn stream_into_rambuf(
    entry: &FileEntry,
    buf: &mut RamBuf,
    base_done: usize,
    total_bytes: usize,
    show_bar: bool,
    on_progress: &mut impl FnMut(usize, usize),
) -> bool {
    let len = buf.len();
    let dst = buf.as_mut_slice();
    let mut off = 0usize;
    while off < len {
        let take = (len - off).min(PRELOAD_CHUNK);
        match cdfs::read_range(entry, off as u32, &mut dst[off..off + take]) {
            Ok(got) if got == take => {
                off += take;
                if show_bar {
                    on_progress(base_done + off, total_bytes);
                }
            }
            _ => return false,
        }
    }
    true
}

fn read_disk_header(entry: &FileEntry) -> Option<DiskHeader> {
    if entry.size < 512 {
        return None;
    }
    let mut first = [0u8; 256];
    if cdfs::read_range(entry, 0, &mut first).ok()? != 256 {
        return None;
    }
    let first_ptr = le16(&first, 0);
    if first_ptr < 2 || first_ptr > 16 {
        return None;
    }
    let hdr_bytes = ((first_ptr - 1) as usize) * 256;
    let raw = if hdr_bytes <= 256 {
        first[..hdr_bytes].to_vec()
    } else {
        let mut buf = vec![0u8; hdr_bytes];
        buf[..256].copy_from_slice(&first);
        let rest = cdfs::read_range(entry, 256, &mut buf[256..]).ok()?;
        if rest != hdr_bytes - 256 {
            return None;
        }
        buf
    };

    let mut ptrs = Vec::with_capacity(hdr_bytes / 2);
    let mut i = 0usize;
    while i + 1 < raw.len() {
        let v = le16(&raw, i);
        if v == 0 {
            break;
        }
        ptrs.push(v);
        i += 2;
    }
    if ptrs.len() < 2 {
        return None;
    }
    Some(DiskHeader {
        entry: *entry,
        ptrs,
        cached_data: None,
    })
}
