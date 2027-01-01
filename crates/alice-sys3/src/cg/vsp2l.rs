//! VSP2L (8-color 3-plane line-doubled column-RLE) decoder for AliceSoft System 1 (*Little Vampire*).

use super::{le16, CgRect};
use alloc::vec;

const PC98_BASE8: [[u8; 3]; 8] = [
    [0x00, 0x00, 0x00],
    [0x00, 0x00, 0xFF],
    [0xFF, 0x00, 0x00],
    [0xFF, 0x00, 0xFF],
    [0x00, 0xFF, 0x00],
    [0x00, 0xFF, 0xFF],
    [0xFF, 0xFF, 0x00],
    [0xFF, 0xFF, 0xFF],
];

#[allow(clippy::too_many_arguments)]
pub fn decode_vsp2l(
    data: &[u8],
    dst: &mut [u8],
    dst_stride: usize,
    dst_h: usize,
    cg_dest: Option<(i32, i32)>,
    extract_cg: bool,
    transparent: i32,
    palette_bank: i32,
    program_palette: &mut [[u8; 3]; 256],
    screen_palette: &mut [[u8; 3]; 256],
) -> Option<CgRect> {
    if data.len() < 0x1A {
        return None;
    }
    let sx = le16(data, 0) as i32;
    let sy = le16(data, 2) as i32;
    let ex = le16(data, 4) as i32;
    let ey = le16(data, 6) as i32;
    let width_cols = (ex - sx).max(0) as usize;
    let height = (ey - sy).max(0) as usize;
    let base = if palette_bank != -1 {
        ((palette_bank & 0x0F) as u8) << 4
    } else {
        0
    };
    let b_idx = base as usize;
    program_palette[b_idx..b_idx + 8].copy_from_slice(&PC98_BASE8);
    screen_palette[b_idx..b_idx + 8].copy_from_slice(&PC98_BASE8);

    let (dx, dy) = cg_dest.unwrap_or((sx * 8, sy * 2));
    let width_px = width_cols * 8;
    let out_h = height * 2;
    if !extract_cg || width_cols == 0 || height == 0 || height > 240 {
        return Some(CgRect {
            x: dx,
            y: dy,
            w: width_px as i32,
            h: out_h as i32,
        });
    }

    let mut cur = [vec![0u8; height], vec![0u8; height], vec![0u8; height]];
    let mut prev = [vec![0u8; height], vec![0u8; height], vec![0u8; height]];
    let mut mask = 0u8;
    let mut p = 0x1Ausize;
    let len = data.len();
    let transp_key = if transparent >= 0 {
        (transparent as u8) | base
    } else {
        0
    };

    for x in 0..width_cols {
        for pl in 0..3usize {
            let mut y = 0usize;
            while y < height {
                if p >= len {
                    break;
                }
                let d1 = data[p];
                p += 1;
                match d1 {
                    0 => {
                        if p >= len {
                            break;
                        }
                        let count = (data[p] as usize) + 1;
                        p += 1;
                        let take = count.min(height - y);
                        cur[pl][y..y + take].copy_from_slice(&prev[pl][y..y + take]);
                        y += take;
                    }
                    1 => {
                        if p + 1 >= len {
                            break;
                        }
                        let count = (data[p] as usize) + 1;
                        let d2 = data[p + 1];
                        p += 2;
                        let take = count.min(height - y);
                        cur[pl][y..y + take].fill(d2);
                        y += take;
                    }
                    2 => {
                        if p + 2 >= len {
                            break;
                        }
                        let count = (data[p] as usize) + 1;
                        let d2 = data[p + 1];
                        let d3 = data[p + 2];
                        p += 3;
                        for _ in 0..count {
                            if y >= height {
                                break;
                            }
                            cur[pl][y] = d2;
                            y += 1;
                            if y >= height {
                                break;
                            }
                            cur[pl][y] = d3;
                            y += 1;
                        }
                    }
                    3 | 4 | 5 => {
                        if p >= len {
                            break;
                        }
                        let count = (data[p] as usize) + 1;
                        p += 1;
                        let ref_pl = (d1 - 3) as usize;
                        let m = mask;
                        mask = 0;
                        let take = count.min(height - y);
                        for i in 0..take {
                            cur[pl][y + i] = cur[ref_pl][y + i] ^ m;
                        }
                        y += take;
                    }
                    6 => {
                        mask = 0xFF;
                    }
                    7 => {
                        if p >= len {
                            break;
                        }
                        cur[pl][y] = data[p];
                        p += 1;
                        y += 1;
                    }
                    _ => {
                        cur[pl][y] = d1;
                        y += 1;
                    }
                }
            }
        }

        let px_base = dx + (x as i32) * 8;
        for y in 0..height {
            let b0 = cur[0][y];
            let b1 = cur[1][y];
            let b2 = cur[2][y];
            prev[0][y] = b0;
            prev[1][y] = b1;
            prev[2][y] = b2;

            let out_y0 = dy + (y * 2) as i32;
            let out_y1 = out_y0 + 1;
            let draw0 = out_y0 >= 0 && (out_y0 as usize) < dst_h;
            let draw1 = out_y1 >= 0 && (out_y1 as usize) < dst_h;
            if !draw0 && !draw1 {
                continue;
            }
            let row0 = (out_y0.max(0) as usize) * dst_stride;
            let row1 = (out_y1.max(0) as usize) * dst_stride;
            for bit in 0..8usize {
                let px = px_base + bit as i32;
                if px >= 0 && (px as usize) < dst_stride {
                    let s = 7 - bit;
                    let c = (((b0 >> s) & 1)
                        | (((b1 >> s) & 1) << 1)
                        | (((b2 >> s) & 1) << 2))
                        | base;
                    if transparent < 0 || c != transp_key {
                        let px_u = px as usize;
                        if draw0 {
                            dst[row0 + px_u] = c;
                        }
                        if draw1 {
                            dst[row1 + px_u] = c;
                        }
                    }
                }
            }
        }
    }

    Some(CgRect {
        x: dx,
        y: dy,
        w: width_px as i32,
        h: out_h as i32,
    })
}
