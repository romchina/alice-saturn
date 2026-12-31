//! GL3 (16-color 4-plane row-RLE) decoder for AliceSoft System 1/2 games.

use super::{le16, CgRect};
use alloc::vec;

#[allow(clippy::too_many_arguments)]
pub fn decode_gl3(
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
    get_palette: bool,
    set_palette: bool,
) -> Option<CgRect> {
    if data.len() < 0x36 {
        return None;
    }
    let tmp = le16(data, 0x30).wrapping_sub(0x8000);
    let sx = (tmp % 80) as i32;
    let sy = (tmp / 80) as i32;
    let width_cols = le16(data, 0x32) as usize;
    let height = le16(data, 0x34) as usize;
    let base = if palette_bank != -1 {
        ((palette_bank & 0x0F) as u8) << 4
    } else {
        0
    };
    let b_idx = base as usize;

    if get_palette {
        let mut p = 0usize;
        for i in 0..16usize {
            let b = (data[p] & 0x0F) * 0x11;
            let r = (data[p + 1] & 0x0F) * 0x11;
            let g = (data[p + 2] & 0x0F) * 0x11;
            p += 3;
            program_palette[b_idx + i] = [r, g, b];
        }
    }
    if set_palette {
        screen_palette[b_idx..b_idx + 16].copy_from_slice(&program_palette[b_idx..b_idx + 16]);
    }

    let (dx, dy) = cg_dest.unwrap_or((sx * 8, sy));
    let width_px = width_cols * 8;
    if !extract_cg || width_cols == 0 || width_cols > 80 || height == 0 {
        return Some(CgRect {
            x: dx,
            y: dy,
            w: width_px as i32,
            h: height as i32,
        });
    }

    let w_pad = width_cols + 2;
    let mut cur = [vec![0u8; w_pad], vec![0u8; w_pad], vec![0u8; w_pad], vec![0u8; w_pad]];
    let mut prev1 = [vec![0u8; w_pad], vec![0u8; w_pad], vec![0u8; w_pad], vec![0u8; w_pad]];
    let mut prev2 = [vec![0u8; w_pad], vec![0u8; w_pad], vec![0u8; w_pad], vec![0u8; w_pad]];
    let mut p = 0x36usize;
    let len = data.len();
    let transp_key = if transparent >= 0 {
        (transparent as u8) | base
    } else {
        0
    };

    for y in 0..height {
        for pl in 0..4usize {
            let mut x = 0usize;
            while x < width_cols {
                if p >= len {
                    break;
                }
                let d1 = data[p];
                p += 1;
                match d1 {
                    0x00 => {
                        if p >= len {
                            break;
                        }
                        let d2 = data[p];
                        p += 1;
                        if d2 < 0x80 {
                            if p >= len {
                                break;
                            }
                            let d3 = data[p];
                            p += 1;
                            let take = (d2 as usize).min(width_cols - x);
                            cur[pl][x..x + take].fill(d3);
                            x += take;
                        } else {
                            let take = ((d2 - 0x80) as usize).min(width_cols - x);
                            for _ in 0..take {
                                let v = prev2[pl][x + 1];
                                cur[pl][x] = v;
                                x += 1;
                            }
                        }
                    }
                    0x01 => {
                        if p >= len {
                            break;
                        }
                        cur[pl][x] = data[p];
                        p += 1;
                        x += 1;
                    }
                    0x02..=0x07 => {
                        if p >= len {
                            break;
                        }
                        let d2 = data[p];
                        p += 1;
                        let take = (d1 as usize).min(width_cols - x);
                        cur[pl][x..x + take].fill(d2);
                        x += take;
                    }
                    0x08..=0x0D => {
                        let take = ((d1 - 6) as usize).min(width_cols - x);
                        for _ in 0..take {
                            let v = prev2[pl][x + 1];
                            cur[pl][x] = v;
                            x += 1;
                        }
                    }
                    0x0E => {
                        if p >= len {
                            break;
                        }
                        let take = (data[p] as usize).min(width_cols - x);
                        p += 1;
                        for _ in 0..take {
                            cur[pl][x] = cur[2][x];
                            x += 1;
                        }
                    }
                    0x0F => {
                        if p >= len {
                            break;
                        }
                        let d2 = data[p];
                        p += 1;
                        if d2 < 0x80 {
                            let take = (d2 as usize).min(width_cols - x);
                            for _ in 0..take {
                                cur[pl][x] = cur[0][x];
                                x += 1;
                            }
                        } else {
                            let take = ((d2 - 0x80) as usize).min(width_cols - x);
                            for _ in 0..take {
                                cur[pl][x] = cur[1][x];
                                x += 1;
                            }
                        }
                    }
                    _ => {
                        cur[pl][x] = d1;
                        x += 1;
                    }
                }
            }
        }

        let out_y = dy + y as i32;
        for x in 0..width_cols {
            let b0 = cur[0][x];
            let b1 = cur[1][x];
            let b2 = cur[2][x];
            let b3 = cur[3][x];
            for pl in 0..4usize {
                prev2[pl][x] = prev1[pl][x];
                prev1[pl][x] = cur[pl][x];
            }
            if out_y < 0 || (out_y as usize) >= dst_h {
                continue;
            }
            let row_base = (out_y as usize) * dst_stride;
            let px_base = dx + (x as i32) * 8;
            for bit in 0..8usize {
                let px = px_base + bit as i32;
                if px >= 0 && (px as usize) < dst_stride {
                    let s = 7 - bit;
                    let c = (((b0 >> s) & 1)
                        | (((b1 >> s) & 1) << 1)
                        | (((b2 >> s) & 1) << 2)
                        | (((b3 >> s) & 1) << 3))
                        | base;
                    if transparent < 0 || c != transp_key {
                        dst[row_base + px as usize] = c;
                    }
                }
            }
        }
    }

    Some(CgRect {
        x: dx,
        y: dy,
        w: width_px as i32,
        h: height as i32,
    })
}
