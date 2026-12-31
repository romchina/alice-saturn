//! Saturn Backup RAM (`BUP`) save/load manager for AliceSoft System 3.
//!
//! Stores `ASLEEP.DAT` (`U01..U20` + `M1..M10`) and numbered save slots `1..=26`
//! using compact big-endian binary payloads prefixed by `config.bup_prefix`.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use yaul::bup::{self, BackupRam, Device, DirEntry, Language, Status, WriteMode};
use yaul::smpc::rtc::RtcTime;

const SAVE_MAGIC_V3: &[u8; 4] = b"ASV3";
const SAVE_MAGIC: &[u8; 4] = b"ASV4";
const GLOBAL_MAGIC: &[u8; 4] = b"AGL3";

pub struct SaveData {
    pub page: u16,
    pub addr: u16,
    pub music: u16,
    pub vars: [u16; 512],
    pub tvars: [Vec<u8>; 10],
    pub var_stack: [[u16; 20]; 30],
    pub tvar_stack: [[Vec<u8>; 10]; 30],
    pub palette: [[u8; 3]; 256],
    pub screen_height: u16,
    pub text_window: u8,
    pub menu_window: u8,
    pub text_font_color: u8,
    pub text_frame_color: u8,
    pub text_back_color: u8,
    pub menu_font_color: u8,
    pub menu_frame_color: u8,
    pub menu_back_color: u8,
    pub text_font_size: u16,
    pub menu_font_size: u16,
    pub palette_bank: i16,
    pub text_w: [(i16, i16, i16, i16, u8); 10],
    pub menu_w: [(i16, i16, i16, i16, u8); 10],
}

pub struct SaveManager {
    bup: BackupRam,
    device: Device,
    prefix: String,
}

impl SaveManager {
    pub fn new(prefix: &str) -> Self {
        let mut bup = BackupRam::init();
        // Prefer external backup cartridge if connected and has more space, else internal SRAM.
        let device = if bup.is_connected(Device::External) {
            let _ = bup.select_partition(Device::External, 0);
            Device::External
        } else {
            let _ = bup.select_partition(Device::Internal, 0);
            Device::Internal
        };
        let mut p = String::new();
        for b in prefix.bytes().take(7) {
            p.push(b.to_ascii_uppercase() as char);
        }
        if p.is_empty() {
            p.push_str("ALICE");
        }
        Self { bup, device, prefix: p }
    }

    fn slot_name(&self, slot: u8) -> String {
        let mut s = self.prefix.clone();
        s.push('_');
        let ch = if slot == 0 {
            '0'
        } else {
            (b'A' + (slot - 1).min(25)) as char
        };
        s.push(ch);
        s
    }

    pub fn save_global(&mut self, u_vars: &[u16; 20], tvars: &[Vec<u8>; 10], rtc: RtcTime) -> bool {
        let mut buf = Vec::with_capacity(4 + 40 + 230);
        buf.extend_from_slice(GLOBAL_MAGIC);
        for &v in u_vars {
            buf.extend_from_slice(&v.to_be_bytes());
        }
        for tv in tvars {
            let len = tv.len().min(22);
            buf.push(len as u8);
            buf.extend_from_slice(&tv[..len]);
        }
        self.write_raw(0, "SYS3 GLB", &buf, rtc)
    }

    pub fn load_global(&self, u_vars: &mut [u16; 20], tvars: &mut [Vec<u8>; 10]) -> bool {
        let Some(buf) = self.read_raw(0, 512) else {
            return false;
        };
        if buf.len() < 4 + 40 || &buf[0..4] != GLOBAL_MAGIC {
            return false;
        }
        let mut pos = 4usize;
        for slot in u_vars.iter_mut() {
            *slot = u16::from_be_bytes([buf[pos], buf[pos + 1]]);
            pos += 2;
        }
        for tv in tvars.iter_mut() {
            if pos >= buf.len() {
                break;
            }
            let len = buf[pos] as usize;
            pos += 1;
            if pos + len > buf.len() {
                break;
            }
            tv.clear();
            tv.extend_from_slice(&buf[pos..pos + len]);
            pos += len;
        }
        true
    }

    pub fn save_slot(&mut self, slot: u8, data: &SaveData, rtc: RtcTime) -> bool {
        if !(1..=26).contains(&slot) {
            return false;
        }
        // Compact RLE-free serialization (~1.8 KiB vs 9.5 KiB raw, easily fits in 32 KiB internal SRAM)
        let mut buf = Vec::with_capacity(2048);
        buf.extend_from_slice(SAVE_MAGIC);
        buf.extend_from_slice(&data.page.to_be_bytes());
        buf.extend_from_slice(&data.addr.to_be_bytes());
        buf.extend_from_slice(&data.music.to_be_bytes());
        buf.extend_from_slice(&data.screen_height.to_be_bytes());
        buf.push(data.text_window);
        buf.push(data.menu_window);
        buf.push(data.text_font_color);
        buf.push(data.text_frame_color);
        buf.push(data.text_back_color);
        buf.push(data.menu_font_color);
        buf.push(data.menu_frame_color);
        buf.push(data.menu_back_color);

        // Sparse-encode var[512] as (count: u16, (index: u16, val: u16)*) to save BUP blocks
        let nz_count = data.vars.iter().filter(|&&v| v != 0).count() as u16;
        buf.extend_from_slice(&nz_count.to_be_bytes());
        for (i, &v) in data.vars.iter().enumerate() {
            if v != 0 {
                buf.extend_from_slice(&(i as u16).to_be_bytes());
                buf.extend_from_slice(&v.to_be_bytes());
            }
        }
        for tv in &data.tvars {
            let len = tv.len().min(22);
            buf.push(len as u8);
            buf.extend_from_slice(&tv[..len]);
        }
        for c in &data.palette {
            buf.extend_from_slice(c);
        }

        buf.extend_from_slice(&data.text_font_size.to_be_bytes());
        buf.extend_from_slice(&data.menu_font_size.to_be_bytes());
        buf.extend_from_slice(&data.palette_bank.to_be_bytes());
        for w in &data.text_w {
            buf.extend_from_slice(&w.0.to_be_bytes());
            buf.extend_from_slice(&w.1.to_be_bytes());
            buf.extend_from_slice(&w.2.to_be_bytes());
            buf.extend_from_slice(&w.3.to_be_bytes());
            buf.push(w.4);
        }
        for w in &data.menu_w {
            buf.extend_from_slice(&w.0.to_be_bytes());
            buf.extend_from_slice(&w.1.to_be_bytes());
            buf.extend_from_slice(&w.2.to_be_bytes());
            buf.extend_from_slice(&w.3.to_be_bytes());
            buf.push(w.4);
        }

        let mut vs_nz: u16 = 0;
        for slot_arr in &data.var_stack {
            for &v in slot_arr {
                if v != 0 {
                    vs_nz += 1;
                }
            }
        }
        buf.extend_from_slice(&vs_nz.to_be_bytes());
        for (si, slot_arr) in data.var_stack.iter().enumerate() {
            for (vi, &v) in slot_arr.iter().enumerate() {
                if v != 0 {
                    buf.push(si as u8);
                    buf.push(vi as u8);
                    buf.extend_from_slice(&v.to_be_bytes());
                }
            }
        }

        let mut tvs_ne: u16 = 0;
        for slot_arr in &data.tvar_stack {
            for tv in slot_arr {
                if !tv.is_empty() {
                    tvs_ne += 1;
                }
            }
        }
        buf.extend_from_slice(&tvs_ne.to_be_bytes());
        for (si, slot_arr) in data.tvar_stack.iter().enumerate() {
            for (ti, tv) in slot_arr.iter().enumerate() {
                if !tv.is_empty() {
                    let len = tv.len().min(22);
                    buf.push(si as u8);
                    buf.push(ti as u8);
                    buf.push(len as u8);
                    buf.extend_from_slice(&tv[..len]);
                }
            }
        }

        self.write_raw(slot, "SYS3 SAVE", &buf, rtc)
    }

    pub fn load_slot(&self, slot: u8) -> Option<SaveData> {
        if !(1..=26).contains(&slot) {
            return None;
        }
        let buf = self.read_raw(slot, 8192)?;
        if buf.len() < 22 {
            return None;
        }
        let magic = &buf[0..4];
        let is_v4 = magic == SAVE_MAGIC;
        if !is_v4 && magic != SAVE_MAGIC_V3 {
            return None;
        }
        let page = u16::from_be_bytes([buf[4], buf[5]]);
        let addr = u16::from_be_bytes([buf[6], buf[7]]);
        let music = u16::from_be_bytes([buf[8], buf[9]]);
        let screen_height = u16::from_be_bytes([buf[10], buf[11]]);
        let text_window = buf[12];
        let menu_window = buf[13];
        let text_font_color = buf[14];
        let text_frame_color = buf[15];
        let text_back_color = buf[16];
        let menu_font_color = buf[17];
        let menu_frame_color = buf[18];
        let menu_back_color = buf[19];

        let mut pos = 20usize;
        let nz_count = u16::from_be_bytes([buf[pos], buf[pos + 1]]) as usize;
        pos += 2;
        let mut vars = [0u16; 512];
        for _ in 0..nz_count {
            if pos + 4 > buf.len() {
                return None;
            }
            let idx = u16::from_be_bytes([buf[pos], buf[pos + 1]]) as usize;
            let val = u16::from_be_bytes([buf[pos + 2], buf[pos + 3]]);
            pos += 4;
            if idx < 512 {
                vars[idx] = val;
            }
        }
        let mut tvars: [Vec<u8>; 10] = core::array::from_fn(|_| Vec::new());
        for tv in &mut tvars {
            if pos >= buf.len() {
                return None;
            }
            let len = buf[pos] as usize;
            pos += 1;
            if pos + len > buf.len() {
                return None;
            }
            tv.extend_from_slice(&buf[pos..pos + len]);
            pos += len;
        }
        let mut palette = [[0u8; 3]; 256];
        if pos + 768 <= buf.len() {
            for c in &mut palette {
                c[0] = buf[pos];
                c[1] = buf[pos + 1];
                c[2] = buf[pos + 2];
                pos += 3;
            }
        }

        let mut var_stack = [[0u16; 20]; 30];
        let mut tvar_stack: [[Vec<u8>; 10]; 30] =
            core::array::from_fn(|_| core::array::from_fn(|_| Vec::new()));
        let mut text_font_size = 0u16;
        let mut menu_font_size = 0u16;
        let mut palette_bank = -1i16;
        let mut text_w = [(0i16, 0i16, 0i16, 0i16, 0u8); 10];
        let mut menu_w = [(0i16, 0i16, 0i16, 0i16, 0u8); 10];

        if is_v4 && pos + 6 + 180 + 4 <= buf.len() {
            text_font_size = u16::from_be_bytes([buf[pos], buf[pos + 1]]);
            menu_font_size = u16::from_be_bytes([buf[pos + 2], buf[pos + 3]]);
            palette_bank = i16::from_be_bytes([buf[pos + 4], buf[pos + 5]]);
            pos += 6;
            for w in &mut text_w {
                w.0 = i16::from_be_bytes([buf[pos], buf[pos + 1]]);
                w.1 = i16::from_be_bytes([buf[pos + 2], buf[pos + 3]]);
                w.2 = i16::from_be_bytes([buf[pos + 4], buf[pos + 5]]);
                w.3 = i16::from_be_bytes([buf[pos + 6], buf[pos + 7]]);
                w.4 = buf[pos + 8];
                pos += 9;
            }
            for w in &mut menu_w {
                w.0 = i16::from_be_bytes([buf[pos], buf[pos + 1]]);
                w.1 = i16::from_be_bytes([buf[pos + 2], buf[pos + 3]]);
                w.2 = i16::from_be_bytes([buf[pos + 4], buf[pos + 5]]);
                w.3 = i16::from_be_bytes([buf[pos + 6], buf[pos + 7]]);
                w.4 = buf[pos + 8];
                pos += 9;
            }
            if pos + 2 <= buf.len() {
                let vs_nz = u16::from_be_bytes([buf[pos], buf[pos + 1]]) as usize;
                pos += 2;
                for _ in 0..vs_nz {
                    if pos + 4 > buf.len() {
                        break;
                    }
                    let si = buf[pos] as usize;
                    let vi = buf[pos + 1] as usize;
                    let val = u16::from_be_bytes([buf[pos + 2], buf[pos + 3]]);
                    pos += 4;
                    if si < 30 && vi < 20 {
                        var_stack[si][vi] = val;
                    }
                }
            }
            if pos + 2 <= buf.len() {
                let tvs_ne = u16::from_be_bytes([buf[pos], buf[pos + 1]]) as usize;
                pos += 2;
                for _ in 0..tvs_ne {
                    if pos + 3 > buf.len() {
                        break;
                    }
                    let si = buf[pos] as usize;
                    let ti = buf[pos + 1] as usize;
                    let len = buf[pos + 2] as usize;
                    pos += 3;
                    if pos + len > buf.len() {
                        break;
                    }
                    if si < 30 && ti < 10 {
                        tvar_stack[si][ti].extend_from_slice(&buf[pos..pos + len]);
                    }
                    pos += len;
                }
            }
        }

        Some(SaveData {
            page,
            addr,
            music,
            vars,
            tvars,
            var_stack,
            tvar_stack,
            palette,
            screen_height,
            text_window,
            menu_window,
            text_font_color,
            text_frame_color,
            text_back_color,
            menu_font_color,
            menu_frame_color,
            menu_back_color,
            text_font_size,
            menu_font_size,
            palette_bank,
            text_w,
            menu_w,
        })
    }

    pub fn slot_rnd(&self, slot: u8) -> Option<u16> {
        self.load_slot(slot).map(|sd| sd.vars[0])
    }

    pub fn slot_exists(&self, slot: u8) -> Option<bup::Date> {
        let name = self.slot_name(slot);
        let mut entries = [DirEntry::default(); 1];
        let count = self.bup.dir(self.device, &name, &mut entries);
        if count > 0 {
            Some(self.bup.date_get(entries[0].date))
        } else {
            None
        }
    }

    fn write_raw(&mut self, slot: u8, comment: &str, data: &[u8], rtc: RtcTime) -> bool {
        let name = self.slot_name(slot);
        let (st, _) = self.bup.stat(self.device, data.len() as u32);
        if st == Status::Unformat {
            if self.bup.format(self.device) != Status::Ok {
                return false;
            }
        }
        let mut entry = DirEntry::new(&name, comment, Language::Japanese, data.len() as u32);
        let date = bup::Date {
            year: (rtc.year.saturating_sub(1980)).min(127) as u8,
            month: rtc.month.clamp(1, 12),
            day: rtc.day.clamp(1, 31),
            hour: rtc.hour.min(23),
            minute: rtc.minute.min(59),
            week: rtc.weekday.min(6),
        };
        entry.date = self.bup.date_set(&date);
        self.bup.write(self.device, &mut entry, data, WriteMode::Overwrite) == Status::Ok
    }

    fn read_raw(&self, slot: u8, max_len: usize) -> Option<Vec<u8>> {
        let name = self.slot_name(slot);
        let mut entries = [DirEntry::default(); 1];
        if self.bup.dir(self.device, &name, &mut entries) <= 0 {
            return None;
        }
        let sz = (entries[0].data_size as usize).min(max_len);
        if sz == 0 {
            return None;
        }
        let mut buf = vec![0u8; sz];
        if self.bup.read(self.device, &name, &mut buf) != Status::Ok {
            return None;
        }
        Some(buf)
    }
}
