//! AliceSoft System 2 (`NACT_Sys2` and `NACT_Rance4`) command handlers.

use super::{count_sjis_chars, is_message, map_font_size, Vm, MAX_STRVAR, MAX_VAR};
use alloc::vec::Vec;

impl Vm {
    pub(super) fn step_sys2(&mut self, cmd: u8) {
        let rance4 = self.cfg.is_rance4_sys2();
        match cmd {
            b'{' => self.sys2_cmd_branch(),
            b'B' => self.sys2_cmd_b(),
            b'D' => {
                let n = if rance4 { 3 } else { 8 };
                for _ in 0..n {
                    let _ = self.cali_sys2();
                }
            }
            b'E' => {
                let n = if rance4 { 6 } else { 3 };
                for _ in 0..n {
                    let _ = self.cali_sys2();
                }
            }
            b'G' => self.sys2_cmd_g(),
            b'H' => self.cmd_h(),
            b'I' => {
                let _ = self.cali_sys2();
                let _ = self.cali_sys2();
                if self.cfg.is_game("rance3") {
                    let _ = self.sco.getd();
                } else if !rance4 {
                    let _ = self.cali_sys2();
                }
            }
            b'J' => {
                let _ = self.cali_sys2();
                let _ = self.cali_sys2();
            }
            b'K' => self.cmd_r(),
            b'L' => {
                let idx = self.sco.getd();
                if (1..=26).contains(&idx) && self.load_save_slot(idx) {
                    self.vars[0] = 0;
                }
            }
            b'M' => self.sys2_cmd_m(),
            b'N' => {
                let _ = self.cali_sys2();
                let _ = self.cali_sys2();
            }
            b'O' => {
                let _ = self.cali_sys2();
                let _ = self.cali_sys2();
                let _ = self.cali_sys2();
            }
            b'P' => {
                let param = self.sco.getd();
                if !self.cfg.is_game("yakata2")
                    && !self.cfg.is_game("dalk_hint")
                    && !self.cfg.is_game("rance3_hint")
                {
                    self.ags.text.font_color = (param & 0x07) + 16;
                }
            }
            b'Q' => {
                let idx = self.sco.getd();
                if (1..=26).contains(&idx) {
                    let _ = self.save_to_slot(idx);
                    self.vars[0] = 1;
                }
            }
            b'T' => {
                let _ = self.cali_sys2();
                let _ = self.cali_sys2();
                let _ = self.cali_sys2();
            }
            b'U' => {
                let page = self.cali_sys2();
                let transp = self.cali_sys2() as i32;
                self.ags.load_cg(&self.dir, page, transp);
                if self.ags.dest_screen == 0 {
                    self.ags.present();
                }
            }
            b'V' => {
                let _ = self.sco.getd();
                let n = if rance4 { 1 } else { 29 };
                for _ in 0..n {
                    let _ = self.cali_sys2();
                }
            }
            b'W' => {
                if rance4 {
                    let _ = self.cali_sys2();
                    let _ = self.cali_sys2();
                    let _ = self.cali_sys2();
                } else {
                    let sx = self.cali_sys2() as i32;
                    let sy = self.cali_sys2() as i32;
                    let ex = self.cali_sys2() as i32;
                    let ey = self.cali_sys2() as i32;
                    self.ags.draw_mesh(sx, sy, ex - sx, ey - sy);
                    self.ags.present();
                }
            }
            b'Y' => self.sys2_cmd_y(),
            b'Z' => {
                let _ = self.cali_sys2();
                let _ = self.cali_sys2();
                if rance4 {
                    let _ = self.cali_sys2();
                }
            }
            _ => {}
        }
    }

    fn sys2_cmd_branch(&mut self) {
        let cond = self.cali_sys2();
        if cond != 0 {
            return;
        }
        let rance4 = self.cfg.is_rance4_sys2();
        let rance3 = self.cfg.is_game("rance3");
        let mut nest = 0usize;
        let mut set_menu = false;

        while let Some(c) = self.sco.fetch_command() {
            match c {
                b'!' => {
                    let idx = self.sco.getd();
                    if !(0x80..=0xBF).contains(&idx) {
                        let _ = self.sco.getd();
                    }
                    let _ = self.cali_sys2();
                }
                b'{' => {
                    let _ = self.cali_sys2();
                    nest += 1;
                }
                b'}' => {
                    if nest > 0 {
                        nest -= 1;
                    } else {
                        break;
                    }
                }
                b'@' | b'\\' => {
                    let _ = self.sco.getw();
                }
                b'&' | b'%' | b'G' => {
                    let _ = self.cali_sys2();
                }
                b'$' => {
                    if !set_menu {
                        let _ = self.sco.getw();
                        set_menu = true;
                    } else {
                        set_menu = false;
                    }
                }
                b'[' => {
                    let _ = self.sco.getd();
                    let _ = self.sco.getd();
                    let _ = self.sco.getw();
                }
                b':' => {
                    let _ = self.cali_sys2();
                    let _ = self.sco.getd();
                    let _ = self.sco.getd();
                    let _ = self.sco.getw();
                }
                b']' | b'A' | b'F' | b'K' | b'R' => {}
                b'B' => {
                    if rance4 {
                        let _ = self.sco.getd();
                        let _ = self.cali_sys2();
                    } else {
                        for _ in 0..7 {
                            let _ = self.cali_sys2();
                        }
                    }
                }
                b'D' => {
                    let n = if rance4 { 3 } else { 8 };
                    for _ in 0..n {
                        let _ = self.cali_sys2();
                    }
                }
                b'E' => {
                    let n = if rance4 { 6 } else { 3 };
                    for _ in 0..n {
                        let _ = self.cali_sys2();
                    }
                }
                b'H' => {
                    let _ = self.sco.getd();
                    let _ = self.cali_sys2();
                }
                b'I' => {
                    let _ = self.cali_sys2();
                    let _ = self.cali_sys2();
                    if rance3 {
                        let _ = self.sco.getd();
                    } else if !rance4 {
                        let _ = self.cali_sys2();
                    }
                }
                b'J' | b'N' | b'U' | b'Y' => {
                    let _ = self.cali_sys2();
                    let _ = self.cali_sys2();
                }
                b'L' | b'P' | b'Q' | b'S' | b'X' => {
                    let _ = self.sco.getd();
                }
                b'M' => {
                    let mut val = self.sco.getd();
                    if val == b'\'' || val == b'"' {
                        self.sco.skip_syseng_string(val);
                    } else {
                        while val != b':' && !self.sco.eof() {
                            val = self.sco.getd();
                        }
                    }
                }
                b'O' | b'T' => {
                    for _ in 0..3 {
                        let _ = self.cali_sys2();
                    }
                }
                b'V' => {
                    let _ = self.sco.getd();
                    let n = if rance4 { 1 } else { 29 };
                    for _ in 0..n {
                        let _ = self.cali_sys2();
                    }
                }
                b'W' => {
                    let n = if rance4 { 3 } else { 4 };
                    for _ in 0..n {
                        let _ = self.cali_sys2();
                    }
                }
                b'Z' => {
                    let _ = self.cali_sys2();
                    let _ = self.cali_sys2();
                    if rance4 {
                        let _ = self.cali_sys2();
                    }
                }
                b'\'' | b'"' => {
                    self.sco.skip_syseng_string(c);
                }
                _ if is_message(c) => {
                    if crate::font::is_sjis_lead(c) && !self.sco.eof() {
                        let _ = self.sco.getd();
                    }
                }
                _ => {}
            }
        }
    }

    fn sys2_cmd_b(&mut self) {
        if self.cfg.is_rance4_sys2() {
            let _ = self.sco.getd();
            let _ = self.cali_sys2();
            return;
        }
        let cmd = self.cali_sys2();
        let index = (self.cali_sys2() as usize).clamp(1, 10);
        let mut p1 = self.cali_sys2() as i32;
        let p2 = self.cali_sys2() as i32;
        let p3 = self.cali_sys2() as i32;
        let p4 = self.cali_sys2() as i32;
        let mut p5 = self.cali_sys2() as i32;

        let ayumi_fd = self.cfg.is_game("ayumi_fd") || self.cfg.is_game("ayumi_hint");
        let drstop = self.cfg.is_game("drstop");

        match cmd {
            1 => {
                if ayumi_fd || drstop {
                    p5 = 1;
                }
                self.ags.menu_w[index - 1].reset(
                    p1 * 8,
                    p2,
                    p3 * 8 - 1,
                    p4,
                    self.ags.menu_w[index - 1].frame,
                    p5 != 0,
                );
            }
            2 => {
                if ayumi_fd || drstop {
                    p1 = 1;
                }
                self.ags.menu_w[index - 1].frame = p1 != 0;
                self.menu_window = index;
            }
            3 => {
                self.ags.text_w[index - 1].reset(
                    p1 * 8,
                    p2,
                    p3 * 8 - 1,
                    p4,
                    self.ags.text_w[index - 1].frame,
                    p5 != 0,
                );
            }
            4 => {
                if ayumi_fd {
                    p1 = 1;
                    p5 = 0;
                } else if drstop {
                    p1 = 1;
                }
                if p5 == 0 {
                    self.ags.text_w[index - 1].frame = p1 != 0;
                    self.ags.open_text_window(index, p4 == 0);
                    self.text_window = index;
                } else {
                    self.ags.close_text_window(index, self.text_window == index);
                }
                self.ags.present();
            }
            _ => {}
        }
    }

    fn sys2_cmd_g(&mut self) {
        let mut page = self.cali_sys2();
        if (self.cfg.is_game("sdps_tono") || self.cfg.is_game("sdps_kaizoku"))
            && (20..=100).contains(&page)
        {
            page -= 1;
        }
        self.ags.load_cg(&self.dir, page, -1);
        if self.ags.dest_screen == 0 {
            self.ags.present();
        }
        if self.cfg.is_game("dalk_hint") && page == 3 {
            self.wait_ms(2000);
        } else if self.cfg.is_game("rance3_hint") && page == 25 {
            self.wait_ms(2000);
        }
    }

    fn sys2_cmd_m(&mut self) {
        let mut d = self.sco.getd();
        let s = if d == b'\'' || d == b'"' {
            self.sco.get_syseng_string(d)
        } else {
            let mut raw = Vec::new();
            while d != b':' {
                raw.push(d);
                if self.sco.eof() {
                    break;
                }
                d = self.sco.getd();
            }
            raw
        };
        let ti = self.tvar_index as usize;
        if (1..=MAX_STRVAR).contains(&ti) {
            self.tvars[ti - 1] = s;
        }
    }

    fn sys2_cmd_y(&mut self) {
        let cmd = self.cali_sys2();
        let param = self.cali_sys2();

        match cmd {
            1 => {
                self.ags.clear_text_window(self.text_window, param == 0);
                self.ags.present();
            }
            2 => match param {
                0 => self.vars[1..=20].fill(0),
                1 => self.vars[21..=40].fill(0),
                2 => self.vars[41..=56].fill(0),
                _ => {}
            },
            3 => self.wait_frames(param as u32),
            4 => self.vars[0] = if param <= 1 { 0 } else { self.random(param) },
            7 => {
                if !self.cfg.is_game("sdps_maria") {
                    self.ags.draw_box(param);
                    self.ags.present();
                }
            }
            8 => self.tvar_index = param,
            10 => self.ags.ignore_palette_add(param),
            14 => self.vars[0] = 1,
            25 => self.ags.menu.font_size = map_font_size(param),
            26 => self.ags.text.font_size = map_font_size(param),
            27 => {
                // No modal text input dialog on console; preserve current string variable.
            }
            40 | 42 => {
                self.ags.present();
                self.ags.fade_in((param as u32) * 16 * 1000 / 60);
            }
            41 | 43 => {
                self.ags.present();
                self.ags.fade_out((param as u32) * 16 * 1000 / 60, cmd == 43);
            }
            221..=229 => {
                let pi = param as usize;
                if (1..=MAX_STRVAR).contains(&pi) {
                    let s = self.tvars[pi - 1].clone();
                    let char_len = count_sjis_chars(&s);
                    self.ags.draw_text(&s);
                    let target = (cmd - 220) as usize;
                    if target > char_len {
                        let pad = (target - char_len).min(9);
                        self.ags.draw_text(&[b' '; 9][..pad]);
                    }
                }
            }
            240 => self.ags.draw_hankaku = param == 1,
            252 => self.vars[0] = 8,
            253 => self.wait_any_key_release(),
            254 => self.vars[0] = 0,
            255 => self.soft_reset(),
            _ => {}
        }
    }

    pub(super) fn cali_sys2(&mut self) -> u16 {
        let mut stack = [0u32; 64];
        let mut p = 1usize;

        while p > 0 {
            let dat = self.sco.getd();
            match dat {
                0x80..=0xBF => {
                    if p < 64 {
                        stack[p] = self.vars[(dat & 0x3F) as usize] as u32;
                        p += 1;
                    }
                }
                0xC0..=0xFF => {
                    let lo = self.sco.getd() as usize;
                    let idx = (((dat & 0x3F) as usize) << 8) | lo;
                    if p < 64 {
                        stack[p] = if idx < MAX_VAR { self.vars[idx] as u32 } else { 0 };
                        p += 1;
                    }
                }
                0x00..=0x3F => {
                    let lo = self.sco.getd() as u32;
                    if p < 64 {
                        stack[p] = (((dat & 0x3F) as u32) << 8) | lo;
                        p += 1;
                    }
                }
                0x40..=0x76 => {
                    if p < 64 {
                        stack[p] = (dat & 0x3F) as u32;
                        p += 1;
                    }
                }
                0x77 if p >= 3 => {
                    stack[p - 2] = (stack[p - 2] * stack[p - 1]).min(65535);
                    p -= 1;
                }
                0x78 if p >= 3 => {
                    stack[p - 2] = if stack[p - 1] != 0 {
                        stack[p - 2] / stack[p - 1]
                    } else {
                        0
                    };
                    p -= 1;
                }
                0x79 if p >= 3 => {
                    stack[p - 2] = (stack[p - 2] + stack[p - 1]).min(65535);
                    p -= 1;
                }
                0x7A if p >= 3 => {
                    stack[p - 2] = stack[p - 2].saturating_sub(stack[p - 1]);
                    p -= 1;
                }
                0x7B if p >= 3 => {
                    stack[p - 2] = if stack[p - 2] == stack[p - 1] { 1 } else { 0 };
                    p -= 1;
                }
                0x7C if p >= 3 => {
                    stack[p - 2] = if stack[p - 2] < stack[p - 1] { 1 } else { 0 };
                    p -= 1;
                }
                0x7D if p >= 3 => {
                    stack[p - 2] = if stack[p - 2] > stack[p - 1] { 1 } else { 0 };
                    p -= 1;
                }
                0x7E if p >= 3 => {
                    stack[p - 2] = if stack[p - 2] != stack[p - 1] { 1 } else { 0 };
                    p -= 1;
                }
                0x7F => break,
                _ => break,
            }
        }
        (stack[1] & 0xFFFF) as u16
    }
}
