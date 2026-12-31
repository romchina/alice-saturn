//! PMS8 (256-color RLE) decoder streaming directly into an 8bpp destination surface.

use super::{le16, CgRect};
use alloc::vec;

#[allow(clippy::too_many_arguments)]
pub fn decode_pms(
    data: &[u8],
    dst: &mut [u8],
    dst_stride: usize,
    dst_h: usize,
    cg_dest: Option<(i32, i32)>,
    extract_cg: bool,
    transparent: i32,
    program_palette: &mut [[u8; 3]; 256],
    screen_palette: &mut [[u8; 3]; 256],
    get_palette: bool,
    set_palette: bool,
    preserve_banks: u8,
) -> Option<CgRect> {
    if data.len() < 0x320 {
        return None;
    }
    let sx = le16(data, 0) as i32;
    let sy = le16(data, 2) as i32;
    let ex = le16(data, 4) as i32;
    let ey = le16(data, 6) as i32;
    let width = (ex - sx + 1).max(0) as usize;
    let height = (ey - sy + 1).max(0) as usize;
    let mask = le16(data, 0x0A);

    let (bank_start, bank_end) = match preserve_banks {
        1 => (1usize, 15usize),
        2 if transparent >= 0 => (2usize, 14usize),
        _ => (0usize, 16usize),
    };

    if get_palette {
        let mut p = 0x20usize;
        for bank in 0..16usize {
            let apply = (bank_start..bank_end).contains(&bank) && (mask & (1u16 << bank)) == 0;
            for j in 0..16usize {
                let r = data[p];
                let g = data[p + 1];
                let b = data[p + 2];
                p += 3;
                if apply {
                    program_palette[bank * 16 + j] = [r, g, b];
                }
            }
        }
    }

    if set_palette {
        for bank in bank_start..bank_end {
            if (mask & (1u16 << bank)) == 0 {
                let start = bank * 16;
                screen_palette[start..start + 16].copy_from_slice(&program_palette[start..start + 16]);
            }
        }
    }

    if !extract_cg || width == 0 || height == 0 {
        return Some(CgRect {
            x: cg_dest.map(|d| d.0).unwrap_or(sx),
            y: cg_dest.map(|d| d.1).unwrap_or(sy),
            w: width as i32,
            h: height as i32,
        });
    }

    let (dx, dy) = cg_dest.unwrap_or((sx, sy));
    let mut row0 = vec![0u8; width];
    let mut row1 = vec![0u8; width];
    let mut row2 = vec![0u8; width];
    let mut p = 0x320usize;
    let len = data.len();

    for y in 0..height {
        let mut x = 0usize;
        while x < width {
            if p >= len {
                break;
            }
            let d1 = data[p];
            p += 1;
            match d1 {
                0xFF => {
                    if p >= len {
                        break;
                    }
                    let count = (data[p] as usize) + 3;
                    p += 1;
                    let take = count.min(width - x);
                    row0[x..x + take].copy_from_slice(&row1[x..x + take]);
                    x += take;
                }
                0xFE => {
                    if p >= len {
                        break;
                    }
                    let count = (data[p] as usize) + 3;
                    p += 1;
                    let take = count.min(width - x);
                    row0[x..x + take].copy_from_slice(&row2[x..x + take]);
                    x += take;
                }
                0xFD => {
                    if p + 1 >= len {
                        break;
                    }
                    let count = (data[p] as usize) + 4;
                    let val = data[p + 1];
                    p += 2;
                    let take = count.min(width - x);
                    row0[x..x + take].fill(val);
                    x += take;
                }
                0xFC => {
                    if p + 2 >= len {
                        break;
                    }
                    let count = (data[p] as usize) + 3;
                    let d2 = data[p + 1];
                    let d3 = data[p + 2];
                    p += 3;
                    for _ in 0..count {
                        if x >= width {
                            break;
                        }
                        row0[x] = d2;
                        x += 1;
                        if x >= width {
                            break;
                        }
                        row0[x] = d3;
                        x += 1;
                    }
                }
                0xF8..=0xFB => {
                    if p >= len {
                        break;
                    }
                    row0[x] = data[p];
                    p += 1;
                    x += 1;
                }
                _ => {
                    row0[x] = d1;
                    x += 1;
                }
            }
        }

        let out_y = dy + y as i32;
        if out_y >= 0 && (out_y as usize) < dst_h {
            let row_base = (out_y as usize) * dst_stride;
            if transparent < 0 && dx >= 0 && (dx as usize) + width <= dst_stride {
                let d0 = row_base + dx as usize;
                dst[d0..d0 + width].copy_from_slice(&row0);
            } else {
                for ix in 0..width {
                    let px = dx + ix as i32;
                    if px >= 0 && (px as usize) < dst_stride {
                        let c = row0[ix];
                        if transparent < 0 || (c as i32) != transparent {
                            dst[row_base + px as usize] = c;
                        }
                    }
                }
            }
        }

        core::mem::swap(&mut row2, &mut row1);
        core::mem::swap(&mut row1, &mut row0);
    }

    Some(CgRect {
        x: dx,
        y: dy,
        w: width as i32,
        h: height as i32,
    })
}
