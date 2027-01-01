//! AliceSoft System 1 (`NACT_Sys1` and game-specific overrides) command handlers.

use super::{is_message, Vm, MAX_OBJ, MAX_VAR, MAX_VERB};
use crate::audio;
use crate::font;
use alloc::vec;

const SJIS_NEXT_PAGE: &[u8] = &[0x8E, 0x9F, 0x82, 0xCC, 0x83, 0x79, 0x81, 0x5B, 0x83, 0x57]; // 次のページ
const SJIS_BACK: &[u8] = &[0x96, 0xDF, 0x82, 0xE9]; // 戻る
const INTRUDER_ARROWS: [&[u8]; 4] = [
    &[0x81, 0x83], // ＜
    &[0x81, 0xC8], // ∧
    &[0x81, 0x84], // ＞
    &[0x81, 0xC9], // ∨
];

impl Vm {
    pub(super) fn sys1_opening(&mut self) {
        self.opening_done = true;
        if self.cfg.is_little_vampire() {
            audio::play_music(4);
            self.ags.load_cg(&self.dir, 3, -1);
            self.ags.present();
            self.wait_ms(2000);
            self.ags.load_cg(&self.dir, 38, -1);
            self.ags.present();
            self.cmd_a();
            self.ags.draw_box(0);
            self.ags.present();
        } else if self.cfg.is_game("intruder") {
            self.ags.load_cg(&self.dir, 77, -1);
            self.ags.present();
            self.wait_ms(1667);
            self.ags.load_cg(&self.dir, 74, -1);
            self.ags.present();
        } else if self.cfg.is_game("crescent") {
            audio::play_music(2);
            self.ags.load_cg(&self.dir, 1, -1);
            self.ags.present();
            self.wait_ms(3000);
            self.ags.load_cg(&self.dir, 81, -1);
            self.ags.present();
        } else if self.cfg.is_gakuen_senki() {
            audio::set_cd_track(1, 1);
            self.ags.load_cg(&self.dir, 302, -1);
            self.ags.present();
            self.wait_ms(3000);
            self.ags.load_cg(&self.dir, 303, -1);
            self.ags.present();
            self.wait_ms(3000);
            audio::play_music(1);
            self.ags.load_cg(&self.dir, 304, -1);
            self.ags.present();
            self.wait_ms(4000);
        }
    }

    pub(super) fn step_sys1(&mut self, cmd: u8) {
        match cmd {
            b'{' => self.sys1_cmd_branch(),
            b'G' => self.sys1_cmd_g(),
            b'L' => {
                let idx = self.sco.getd();
                if (1..=26).contains(&idx) {
                    let _ = self.load_save_slot(idx);
                }
            }
            b'P' => {
                let param = self.sco.getd();
                self.ags.text.font_color = (param & 0x07) + 16;
            }
            b'Q' => {
                let idx = self.sco.getd();
                if (1..=26).contains(&idx) {
                    let _ = self.save_to_slot(idx);
                }
            }
            b'U' => self.sys1_cmd_u(),
            b'Y' => self.sys1_cmd_y(),
            b'Z' => self.sys1_cmd_z(),
            _ => {}
        }
    }

    fn sys1_cmd_branch(&mut self) {
        let cond = self.cali_sys1();
        if cond != 0 {
            return;
        }
        let mut nest = 0usize;
        let mut set_menu = false;
        while let Some(c) = self.sco.fetch_command() {
            match c {
                b'!' => {
                    let idx = self.sco.getd();
                    if !(0x80..=0xBF).contains(&idx) {
                        let _ = self.sco.getd();
                    }
                    let _ = self.cali_sys1();
                }
                b'{' => {
                    let _ = self.cali_sys1();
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
                b'&' | b'%' => {
                    let _ = self.cali_sys1();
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
                    let _ = self.cali_sys1();
                    let _ = self.sco.getd();
                    let _ = self.sco.getd();
                    let _ = self.sco.getw();
                }
                b']' | b'A' | b'F' | b'R' => {}
                b'G' | b'L' | b'P' | b'Q' | b'S' | b'X' => {
                    let _ = self.sco.getd();
                }
                b'U' => {
                    let _ = self.sco.getd();
                    let _ = self.sco.getd();
                }
                b'Y' | b'Z' => {
                    let _ = self.cali_sys1();
                    let _ = self.cali_sys1();
                }
                b'\'' | b'"' => {
                    self.sco.skip_syseng_string(c);
                }
                _ if is_message(c) => {
                    if font::is_sjis_lead(c) && !self.sco.eof() {
                        let _ = self.sco.getd();
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn sys1_cmd_open_verb(&mut self) {
        self.verb_obj = false;
        if self.menu_items.is_empty() {
            let d = self.sco.default_addr();
            self.sco.jump_to(d);
            return;
        }

        if self.cfg.is_gakuen_senki() {
            self.menu_window = 1;
        }
        let menu_max = self.ags.calculate_menu_max(self.menu_window, &self.cfg).max(3);

        let mut chk = vec![false; MAX_VERB];
        for item in &self.menu_items {
            if item.verb < MAX_VERB {
                chk[item.verb] = true;
            }
        }
        let cnt = chk.iter().filter(|&&b| b).count();
        if cnt == 0 {
            let d = self.sco.default_addr();
            self.sco.jump_to(d);
            self.menu_items.clear();
            return;
        }

        let mut page = 0usize;
        loop {
            let mut ids = [0isize; 32];
            let mut count = 0usize;

            self.ags.clear_menu_window(self.menu_window);
            self.ags.draw_menu = true;

            if cnt <= menu_max {
                for v in 0..MAX_VERB {
                    if chk[v] && count < 32 {
                        let cap = self.caption_verb.get(v).map(|s| s.as_slice()).unwrap_or(&[]);
                        self.ags.draw_text(cap);
                        self.ags.menu.newline();
                        ids[count] = v as isize;
                        count += 1;
                    }
                }
            } else {
                for _ in 0..2 {
                    for v in page..MAX_VERB {
                        if chk[v] && count < 31 {
                            let cap = self.caption_verb.get(v).map(|s| s.as_slice()).unwrap_or(&[]);
                            self.ags.draw_text(cap);
                            self.ags.menu.newline();
                            ids[count] = v as isize;
                            count += 1;
                        }
                        page = v + 1;
                        if count == menu_max - 1 {
                            break;
                        }
                    }
                    if count > 0 {
                        break;
                    }
                    page = 0;
                }
                if self.cfg.english {
                    self.ags.draw_text(b"Next Page");
                } else {
                    self.ags.draw_text(SJIS_NEXT_PAGE);
                }
                self.ags.menu.newline();
                ids[count] = -1;
                count += 1;
            }
            self.ags.draw_menu = false;

            match self.menu_select(count) {
                None => {
                    let d = self.sco.default_addr();
                    self.sco.jump_to(d);
                    break;
                }
                Some(sel) if ids[sel] == -1 => continue,
                Some(sel) => {
                    self.sys1_cmd_open_obj(ids[sel] as usize);
                    break;
                }
            }
        }
        self.menu_items.clear();
    }

    fn sys1_cmd_open_obj(&mut self, verb: usize) {
        self.verb_obj = false;
        let menu_max = self.ags.calculate_menu_max(self.menu_window, &self.cfg).max(3);

        let mut chk = vec![false; MAX_OBJ];
        let mut addr = vec![0usize; MAX_OBJ];
        for item in &self.menu_items {
            if item.verb == verb && item.obj < MAX_OBJ {
                chk[item.obj] = true;
                addr[item.obj] = item.addr;
            }
        }
        let cnt = chk.iter().filter(|&&b| b).count();
        if chk[0] && cnt == 1 {
            self.sco.jump_to(addr[0]);
            return;
        }
        chk[0] = false;
        addr[0] = self.sco.default_addr();
        let display_cnt = (1..MAX_OBJ).filter(|&o| chk[o]).count();

        let mut page = 1usize;
        loop {
            let mut ids = [0isize; 32];
            let mut count = 0usize;

            self.ags.clear_menu_window(self.menu_window);
            self.ags.draw_menu = true;

            if display_cnt <= menu_max - 1 {
                for o in 1..MAX_OBJ {
                    if chk[o] && count < 31 {
                        let cap = self.caption_obj.get(o).map(|s| s.as_slice()).unwrap_or(&[]);
                        self.ags.draw_text(cap);
                        self.ags.menu.newline();
                        ids[count] = o as isize;
                        count += 1;
                    }
                }
                self.ags.draw_text(if self.cfg.english { b"Back" } else { SJIS_BACK });
                self.ags.menu.newline();
                ids[count] = 0;
                count += 1;
            } else {
                for _ in 0..2 {
                    for o in page..MAX_OBJ {
                        if chk[o] && count < 30 {
                            let cap = self.caption_obj.get(o).map(|s| s.as_slice()).unwrap_or(&[]);
                            self.ags.draw_text(cap);
                            self.ags.menu.newline();
                            ids[count] = o as isize;
                            count += 1;
                        }
                        page = o + 1;
                        if count == menu_max - 2 {
                            break;
                        }
                    }
                    if count > 0 {
                        break;
                    }
                    page = 1;
                }
                self.ags.draw_text(if self.cfg.english { b"Back" } else { SJIS_BACK });
                self.ags.menu.newline();
                ids[count] = 0;
                count += 1;

                if self.cfg.english {
                    self.ags.draw_text(b"Next Page");
                } else {
                    self.ags.draw_text(SJIS_NEXT_PAGE);
                }
                self.ags.menu.newline();
                ids[count] = -1;
                count += 1;
            }
            self.ags.draw_menu = false;

            match self.menu_select(count) {
                None => {
                    let d = self.sco.default_addr();
                    self.sco.jump_to(d);
                    break;
                }
                Some(sel) if ids[sel] == -1 => continue,
                Some(sel) => {
                    self.sco.jump_to(addr[ids[sel] as usize]);
                    break;
                }
            }
        }
    }

    fn sys1_cmd_g(&mut self) {
        let mut page = self.sco.getd() as u16;
        if self.cfg.is_gakuen_senki() {
            if page == 3 {
                page = 94;
            }
            if !self.enable_graphics {
                return;
            }
            self.ags.load_cg(&self.dir, page, -1);
            if self.ags.dest_screen == 0 {
                self.ags.present();
            }
            return;
        }
        if self.cfg.is_game("intruder") {
            page = match page {
                97 => 96,
                98 => 97,
                _ => page,
            };
            self.ags.load_cg(&self.dir, page, -1);
            if self.ags.dest_screen == 0 {
                self.ags.present();
            }
            if page == 94 {
                self.wait_ms(400);
            }
            if page == 81 || page == 82 {
                self.sys1_map_page = page;
            }
            return;
        }
        self.ags.load_cg(&self.dir, page, -1);
        if self.ags.dest_screen == 0 {
            self.ags.present();
        }
        if self.cfg.is_rance2() {
            self.sys1_paint_x = -1;
            self.sys1_paint_y = -1;
        }
    }

    fn sys1_cmd_u(&mut self) {
        let page = self.sco.getd() as u16;
        let mut transp = self.sco.getd() as i32;
        if self.cfg.is_game("intruder") {
            transp = 11;
            self.ags.load_cg(&self.dir, page, transp);
            if self.ags.dest_screen == 0 {
                self.ags.present();
            }
            if page == 5 {
                self.wait_ms(400);
            }
            return;
        }
        self.ags.load_cg(&self.dir, page, transp);
        if self.ags.dest_screen == 0 {
            self.ags.present();
        }
    }

    fn sys1_cmd_y(&mut self) {
        let cmd = self.cali_sys1();
        let param = self.cali_sys1();

        if self.cfg.is_gakuen_senki() {
            match cmd {
                1 => self.vars[0] = if param <= 1 { 0 } else { self.random(param) },
                2 => {
                    let end = (param as usize).min(MAX_VAR - 1);
                    self.vars[0..=end].fill(0);
                }
                3 => {
                    self.draw_uint_decimal(param);
                    self.ags.present();
                }
                4 => {
                    if param == 0 {
                        audio::play_music(1);
                    } else {
                        audio::stop_music();
                    }
                }
                5 => self.enable_graphics = param == 0,
                _ => {}
            }
            return;
        }

        if self.cfg.is_game("intruder") {
            match cmd {
                0 => {
                    self.ags.clear_text_window(self.text_window, true);
                    self.ags.present();
                }
                1 => {
                    if self.show_push {
                        self.ags.draw_push(self.text_window);
                    }
                    self.ags.present();
                    self.wait_any_key_release();
                    self.ags.clear_text_window(self.text_window, true);
                    self.ags.present();
                }
                2 => {
                    if param == 0 {
                        self.soft_reset();
                    } else {
                        self.wait_ms(100);
                    }
                }
                3 => self.wait_ms((param as u32).saturating_mul(1000)),
                255 => self.soft_reset(),
                _ => {}
            }
            return;
        }

        if self.cfg.is_game("crescent") {
            if cmd == 2 {
                self.vars[39..=48].fill(0);
            }
            self.sys1_exec_y(cmd, param);
            return;
        }

        if self.cfg.is_game("tengu") && cmd == 130 {
            self.wait_ms(2000);
            self.ags.load_cg(&self.dir, 180, -1);
            self.ags.present();

            self.wait_ms(2000);
            self.ags.draw_box(0);
            let old_dst = self.ags.dest_screen;
            self.ags.dest_screen = 1;
            self.ags.load_cg(&self.dir, 173, -1);
            self.ags.dest_screen = old_dst;
            self.ags.gcopy(0x1ECD, 0x3A2A, 8, 60, 3);
            self.ags.present();
            self.wait_ms(667);
            self.ags.gcopy(0x1B65, 0x262E, 8, 60, 3);
            self.ags.gcopy(0x2E25, 0x38EE, 7, 9, 3);
            self.ags.present();
            self.wait_ms(667);
            self.ags.gcopy(0x1914, 0x1914, 8, 63, 3);
            self.ags.present();
            self.wait_ms(667);
            self.ags.gcopy(0x182C, 0x182C, 7, 50, 3);
            self.ags.present();
            self.wait_ms(667);
            self.ags.gcopy(0x0000, 0x1ECD, 32, 60, 1);
            self.ags.present();
            self.wait_ms(667);
            for i in 12..=57 {
                self.ags.gcopy(i + 0x2306, i + 0x2306, 1, 165, 3);
            }
            self.ags.present();
            self.wait_keyquit_ms(6000);
            self.ags.draw_box(param);
            self.ags.present();
            return;
        }

        if self.cfg.is_system1_dps() {
            match cmd {
                2 => self.vars[0..=20].fill(0),
                7 => {
                    if param == 1 {
                        self.ags.box_fill(0, 40, 8, 598, 270, 0);
                        self.ags.present();
                    }
                }
                255 => self.soft_reset(),
                _ => self.sys1_exec_y(cmd, param),
            }
            return;
        }

        if self.cfg.is_rance2() {
            match cmd {
                7 => {
                    if param == 6 {
                        self.ags.box_fill(0, 0, 0, 424, 276, 0);
                        self.ags.present();
                    } else if param == 7 {
                        self.ags.box_fill(0, 0, 0, 640, 276, 0);
                        self.ags.present();
                    }
                }
                12 | 13 => {}
                20 => {
                    self.ags.load_cg(&self.dir, param, -1);
                    if self.ags.dest_screen == 0 {
                        self.ags.present();
                    }
                }
                _ => self.sys1_exec_y(cmd, param),
            }
            return;
        }

        self.sys1_exec_y(cmd, param);
    }

    fn sys1_exec_y(&mut self, cmd: u16, param: u16) {
        match cmd {
            0 => {
                self.ags.clear_text_window(self.text_window, true);
                self.ags.present();
            }
            1 => {
                self.draw_uint_decimal(param);
                self.ags.present();
            }
            2 => self.vars[0..=16].fill(0),
            3 => self.wait_frames(param as u32),
            4 => self.vars[0] = if param <= 1 { 0 } else { self.random(param) },
            240 => self.ags.draw_hankaku = param == 1,
            253 => self.soft_reset(),
            254 => self.vars[0] = 0,
            255 => self.soft_reset(),
            _ => {}
        }
    }

    fn sys1_cmd_z(&mut self) {
        if self.cfg.is_game("crescent") {
            self.sys1_cmd_y();
            return;
        }

        let cmd = self.cali_sys1();
        let param = self.cali_sys1();

        if self.cfg.is_gakuen_senki() {
            if param != 30 && !(34..=46).contains(&param) {
                if self.enable_graphics {
                    self.ags.load_cg(&self.dir, param.saturating_add(250), -1);
                    if self.ags.dest_screen == 0 {
                        self.ags.present();
                    }
                }
            } else if param == 46 {
                // Intentionally skipped in system3-sdl2; status bar is loaded on demand.
            } else {
                let old_src = self.ags.src_screen;
                let old_dst = self.ags.dest_screen;
                self.ags.dest_screen = 1;
                self.ags.load_cg(&self.dir, 296, -1);
                self.ags.dest_screen = 0;
                self.ags.src_screen = 1;
                if param == 30 {
                    self.ags.copy_rect(10, 182, 48, 224, 7, 210);
                } else if (34..=39).contains(&param) {
                    let x = (39 - param as i32) * 37 + 45;
                    self.ags.copy_rect(269, 182, 307, 224, x, 210);
                } else {
                    let x = (45 - param as i32) * 37 + 45;
                    self.ags.copy_rect(x + 2, 182, x + 38, 224, x, 210);
                }
                self.ags.src_screen = old_src;
                self.ags.dest_screen = old_dst;
                self.ags.present();
            }
            return;
        }

        if self.cfg.is_game("intruder") {
            if cmd == 1 && (1..=4).contains(&param) {
                if self.sys1_map_page != 0 {
                    self.ags.load_cg(&self.dir, self.sys1_map_page, -1);
                    if self.sys1_paint_x != 0 {
                        self.ags.paint(self.sys1_paint_x, self.sys1_paint_y * 2, 2 + 16);
                    }
                }
                let orig_x = self.ags.text.pos_x;
                let orig_y = self.ags.text.pos_y;
                let orig_color = self.ags.text.font_color;
                let orig_size = self.ags.text.font_size;
                self.ags.text.font_size = 24;
                self.ags.text.font_color = 16;
                self.ags.text.pos_x = 456;
                self.ags.text.pos_y = 103;
                self.ags.draw_text(INTRUDER_ARROWS[(param - 1) as usize]);
                self.ags.text.pos_x = orig_x;
                self.ags.text.pos_y = orig_y;
                self.ags.text.font_size = orig_size;
                self.ags.text.font_color = orig_color;
                self.ags.present();
            } else if cmd == 2 {
                if param == 0 {
                    self.ags.box_fill(0, 0, 0, 640, 400, 0);
                } else {
                    self.ags.load_cg(&self.dir, 74, 8);
                    self.ags.load_cg(&self.dir, 81, -1);
                    self.sys1_map_page = 81;
                }
                self.ags.present();
            } else if cmd == 3 {
                self.vars[0] = if param <= 1 { 0 } else { self.random(param) };
            } else if (460..=625).contains(&cmd) && (20..=55).contains(&param) {
                if self.sys1_paint_x != 0 {
                    self.ags.paint(self.sys1_paint_x, self.sys1_paint_y * 2, 5 + 16);
                }
                self.ags.paint(cmd as i32, (param as i32) * 2, 2 + 16);
                self.sys1_paint_x = cmd as i32;
                self.sys1_paint_y = param as i32;
                self.ags.present();
            } else {
                self.sys1_paint_x = 0;
            }
            return;
        }

        if self.cfg.is_game("tengu") {
            if cmd == 20 {
                if param == 20 {
                    self.ags.gcopy(8, 8, 46, 144, 2);
                    self.ags.present();
                } else if param == 21 {
                    self.ags.gcopy(8, 8, 46, 144, 3);
                    self.ags.present();
                }
            }
            return;
        }

        if self.cfg.is_rance2() {
            if self.sys1_paint_x != -1 {
                self.ags.paint(self.sys1_paint_x, self.sys1_paint_y, 0);
            }
            self.ags.paint(cmd as i32, param as i32, 3);
            self.sys1_paint_x = cmd as i32;
            self.sys1_paint_y = param as i32;
            self.ags.present();
        }
    }

    pub(super) fn cali_sys1(&mut self) -> u16 {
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
                0x40..=0x77 => {
                    if p < 64 {
                        stack[p] = (dat & 0x3F) as u32;
                        p += 1;
                    }
                }
                0x78 if p >= 3 => {
                    stack[p - 2] = (stack[p - 2] * stack[p - 1]).min(65535);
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
