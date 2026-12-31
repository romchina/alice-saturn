//! Universal Shift-JIS 8x16 / 16x16 bitmap font loader (`FONT16.BIN`) backed by LWRAM.

use crate::audio;
use yaul::fs::cdfs::{self, FileEntry};
use yaul::mm::lwram::LwramBuf;

#[inline(always)]
fn be16(buf: &[u8], off: usize) -> u16 {
    u16::from_be_bytes([buf[off], buf[off + 1]])
}

#[inline(always)]
fn be32(buf: &[u8], off: usize) -> u32 {
    u32::from_be_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

pub struct BitmapFont {
    data: LwramBuf,
    half_count: usize,
    full_count: usize,
    ku_table_off: usize,
    half_off: usize,
    full_off: usize,
}

impl BitmapFont {
    pub fn load_from_cd(entry: &FileEntry) -> Option<Self> {
        let size = entry.size as usize;
        if size < 20 {
            return None;
        }
        let mut buf = LwramBuf::new_zeroed(size)?;
        audio::before_cd_data_read();
        let got = cdfs::read_range(entry, 0, buf.as_mut_slice()).ok();
        audio::after_cd_data_read();
        if got != Some(size) {
            return None;
        }

        let s = buf.as_slice();
        if &s[0..4] != b"AF16" {
            return None;
        }
        let half_count = be16(s, 4) as usize;
        let full_count = be16(s, 6) as usize;
        let ku_table_off = be32(s, 8) as usize;
        let half_off = be32(s, 12) as usize;
        let full_off = be32(s, 16) as usize;

        if half_off + half_count * 16 > size
            || ku_table_off + 94 * 94 * 2 > size
            || full_off + full_count * 32 > size
        {
            return None;
        }

        Some(Self {
            data: buf,
            half_count,
            full_count,
            ku_table_off,
            half_off,
            full_off,
        })
    }

    #[inline]
    pub fn glyph_half(&self, code: u8) -> &[u8] {
        let idx = (code as usize).min(self.half_count - 1);
        let off = self.half_off + idx * 16;
        &self.data.as_slice()[off..off + 16]
    }

    /// Looks up a 16x16 glyph by 1-based JIS `(ku, ten)` coordinates.
    #[inline]
    pub fn glyph_kuten(&self, ku: usize, ten: usize) -> Option<&[u8]> {
        if !(1..=94).contains(&ku) || !(1..=94).contains(&ten) {
            return None;
        }
        let s = self.data.as_slice();
        let entry_off = self.ku_table_off + ((ku - 1) * 94 + (ten - 1)) * 2;
        let idx = be16(s, entry_off) as usize;
        if idx == 0xFFFF || idx >= self.full_count {
            return None;
        }
        let off = self.full_off + idx * 32;
        Some(&s[off..off + 32])
    }

    /// Converts a Shift-JIS lead/trail pair into 1-based `(ku, ten)` and returns its 16x16 bitmap.
    pub fn glyph_sjis(&self, s1: u8, s2: u8) -> Option<&[u8]> {
        let (ku, ten) = sjis_to_kuten(s1, s2)?;
        self.glyph_kuten(ku, ten)
    }

    /// Maps single-byte AliceSoft ANK/half-width kana codes to their full-width 16x16 glyph,
    /// matching `ags_text.cpp::ank_to_zenkaku_jis` when `draw_hankaku == false`.
    pub fn glyph_ank_zenkaku(&self, b: u8) -> Option<&[u8]> {
        let (ku, ten) = ank_to_zenkaku_kuten(b)?;
        self.glyph_kuten(ku, ten)
    }
}

const ASCII_ZENKAKU_KUTEN: [(u8, u8); 95] = [
    (1, 1), (1, 10), (1, 41), (1, 84), (1, 80), (1, 83), (1, 85), (1, 39),
    (1, 42), (1, 43), (1, 86), (1, 60), (1, 4), (1, 61), (1, 5), (1, 31),
    (3, 16), (3, 17), (3, 18), (3, 19), (3, 20), (3, 21), (3, 22), (3, 23),
    (3, 24), (3, 25), (1, 7), (1, 8), (1, 67), (1, 65), (1, 68), (1, 9),
    (1, 87), (3, 33), (3, 34), (3, 35), (3, 36), (3, 37), (3, 38), (3, 39),
    (3, 40), (3, 41), (3, 42), (3, 43), (3, 44), (3, 45), (3, 46), (3, 47),
    (3, 48), (3, 49), (3, 50), (3, 51), (3, 52), (3, 53), (3, 54), (3, 55),
    (3, 56), (3, 57), (3, 58), (1, 46), (1, 79), (1, 47), (1, 16), (1, 18),
    (1, 38), (3, 65), (3, 66), (3, 67), (3, 68), (3, 69), (3, 70), (3, 71),
    (3, 72), (3, 73), (3, 74), (3, 75), (3, 76), (3, 77), (3, 78), (3, 79),
    (3, 80), (3, 81), (3, 82), (3, 83), (3, 84), (3, 85), (3, 86), (3, 87),
    (3, 88), (3, 89), (3, 90), (1, 48), (1, 35), (1, 49), (1, 33),
];

const PUNCT_ZENKAKU_KUTEN: [(u8, u8); 5] = [
    (1, 3),  // 。
    (1, 54), // 「
    (1, 55), // 」
    (1, 2),  // 、
    (1, 6),  // ・
];

const KANA_ZENKAKU_JIS: [u16; 58] = [
    0x2472, 0x2421, 0x2423, 0x2425, 0x2427, 0x2429, 0x2463, 0x2465,
    0x2467, 0x2443, 0x213C, 0x2422, 0x2424, 0x2426, 0x2428, 0x242A,
    0x242B, 0x242D, 0x242F, 0x2431, 0x2433, 0x2435, 0x2437, 0x2439,
    0x243B, 0x243D, 0x243F, 0x2441, 0x2444, 0x2446, 0x2448, 0x244A,
    0x244B, 0x244C, 0x244D, 0x244E, 0x244F, 0x2452, 0x2455, 0x2458,
    0x245B, 0x245E, 0x245F, 0x2460, 0x2461, 0x2462, 0x2464, 0x2466,
    0x2468, 0x2469, 0x246A, 0x246B, 0x246C, 0x246D, 0x246F, 0x2473,
    0x212B, 0x212C,
];

#[inline]
pub fn ank_to_zenkaku_kuten(b: u8) -> Option<(usize, usize)> {
    if (0x20..=0x7E).contains(&b) {
        let (ku, ten) = ASCII_ZENKAKU_KUTEN[(b - 0x20) as usize];
        Some((ku as usize, ten as usize))
    } else if (0xA1..=0xA5).contains(&b) {
        let (ku, ten) = PUNCT_ZENKAKU_KUTEN[(b - 0xA1) as usize];
        Some((ku as usize, ten as usize))
    } else if (0xA6..=0xDF).contains(&b) {
        let jis = KANA_ZENKAKU_JIS[(b - 0xA6) as usize];
        Some((((jis >> 8) - 0x20) as usize, ((jis & 0xFF) - 0x20) as usize))
    } else {
        None
    }
}

#[inline]
pub fn gaiji_index(s1: u8, s2: u8) -> Option<usize> {
    let sjis = ((s1 as u16) << 8) | (s2 as u16);
    if (0xEB9F..=0xEBFC).contains(&sjis) {
        Some((sjis - 0xEB9F) as usize)
    } else if (0xEC40..=0xEC9E).contains(&sjis) {
        Some((sjis - 0xEC40 + 94) as usize)
    } else {
        None
    }
}

/// Maps full-width Shift-JIS ASCII characters back to half-width `0x20..=0x7E`,
/// matching `ASCII_ZENKAKU_KUTEN` (and `ags_text.cpp::convert_to_hankaku`).
pub fn sjis_to_hankaku_ascii(s1: u8, s2: u8) -> Option<u8> {
    let (ku, ten) = sjis_to_kuten(s1, s2)?;
    let target = (ku as u8, ten as u8);
    ASCII_ZENKAKU_KUTEN
        .iter()
        .position(|&entry| entry == target)
        .map(|idx| 0x20 + idx as u8)
}

#[inline]
pub fn is_sjis_lead(b: u8) -> bool {
    (0x81..=0x9F).contains(&b) || (0xE0..=0xFC).contains(&b)
}

#[inline]
pub fn is_sjis_trail(b: u8) -> bool {
    (0x40..=0x7E).contains(&b) || (0x80..=0xFC).contains(&b)
}

pub fn sjis_to_kuten(s1: u8, s2: u8) -> Option<(usize, usize)> {
    if !is_sjis_lead(s1) || !is_sjis_trail(s2) {
        return None;
    }
    let adjusted_s1 = if s1 <= 0x9F { s1 - 0x81 } else { s1 - 0xC1 };
    let mut row = (adjusted_s1 as usize) * 2 + 1;
    let cell = if s2 >= 0x9F {
        row += 1;
        (s2 - 0x9E) as usize
    } else if s2 >= 0x80 {
        (s2 - 0x40) as usize
    } else {
        (s2 - 0x3F) as usize
    };
    Some((row, cell))
}
