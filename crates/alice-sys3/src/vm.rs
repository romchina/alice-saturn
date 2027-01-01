//! Complete AliceSoft System 1-3 NACT bytecode virtual machine (data-driven via `ALICE.CFG`).

mod sys1;
mod sys2;

use crate::ags::Ags;
use crate::audio;
use crate::config::GameConfig;
use crate::font::{self, BitmapFont};
use crate::input::{self, InputState, KEY_CANCEL, KEY_CONFIRM, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_SKIP, KEY_UP};
use crate::save::{SaveData, SaveManager};
use crate::scenario::Scenario;
use alloc::vec;
use alloc::vec::Vec;
use yaul::fs::cdfs::{self, DirCache};
use yaul::{smpc, vdp};

const MAX_VAR: usize = 512;
const MAX_STRVAR: usize = 10;
const MAX_VERB: usize = 128;
const MAX_OBJ: usize = 256;

struct MenuItem {
    addr: usize,
    verb: usize,
    obj: usize,
}

#[inline(always)]
fn is_message(b: u8) -> bool {
    b == b' ' || (b & 0x80) != 0
}

pub struct Vm {
    dir: DirCache,
    cfg: GameConfig,
    ags: Ags,
    sco: Scenario,
    save: SaveManager,
    input: InputState,

    vars: [u16; MAX_VAR],
    tvars: [Vec<u8>; MAX_STRVAR],
    var_stack: [[u16; 20]; 30],
    tvar_stack: [[Vec<u8>; MAX_STRVAR]; 30],
    caption_verb: Vec<Vec<u8>>,
    caption_obj: Vec<Vec<u8>>,
    tvar_index: u16,

    menu_items: Vec<MenuItem>,
    verb_obj: bool,
    menu_window: usize,
    text_window: usize,
    text_wait_frames: u32,
    wait_keydown: bool,
    clear_text: bool,
    column: bool,
    show_push: bool,
    opening_done: bool,
    text_refresh: bool,
    enable_graphics: bool,
    sys1_map_page: u16,
    sys1_paint_x: i32,
    sys1_paint_y: i32,
    mouse_sense: i32,
    rng_seed: u32,
}

impl Vm {
    pub fn new(dir: DirCache, cfg: GameConfig, font: BitmapFont) -> Option<Self> {
        let mut sco = Scenario::open(&dir, &cfg.scenario_file)?;
        let mut ags = Ags::new(&dir, &cfg, font)?;
        let mut showed = sco.preload(&dir, |done, total| ags.draw_loading_bar(done, total));
        showed |= ags.preload_cg(&dir, cfg.preload_cg);
        if showed {
            ags.clear_loading_screen();
        }
        let save = SaveManager::new(&cfg.bup_prefix);
        let verb_file = if cfg.is_game("rance2_hint") && dir.find(&cfg.verb_obj_file).is_none() {
            "GG00.DAT"
        } else {
            cfg.verb_obj_file.as_str()
        };
        let (caption_verb, caption_obj) = load_verb_obj(&dir, verb_file);
        let mut tvars: [Vec<u8>; MAX_STRVAR] = core::array::from_fn(|_| Vec::new());
        if cfg.is_system1_dps() {
            const DPS_NAMES: [&[u8]; 7] = [
                &[0x83, 0x4A, 0x83, 0x58, 0x83, 0x5E, 0x83, 0x80], // カスタム
                &[0x83, 0x8A, 0x81, 0x5B, 0x83, 0x69, 0x83, 0x58], // リーナス
                &[0x82, 0xA9, 0x82, 0xC2, 0x82, 0xDD],             // かつみ
                &[0x97, 0x52, 0x94, 0xFC, 0x8E, 0x71],             // 由美子
                &[0x82, 0xA2, 0x82, 0xC2, 0x82, 0xDD],             // いつみ
                &[0x82, 0xD0, 0x82, 0xC6, 0x82, 0xDD],             // ひとみ
                &[0x90, 0x5E, 0x97, 0x9D, 0x8E, 0x71],             // 真理子
            ];
            for (i, name) in DPS_NAMES.iter().enumerate() {
                tvars[i].extend_from_slice(name);
            }
        }

        Some(Self {
            dir,
            cfg,
            ags,
            sco,
            save,
            input: InputState::new(),
            vars: [0; MAX_VAR],
            tvars,
            var_stack: [[0; 20]; 30],
            tvar_stack: core::array::from_fn(|_| core::array::from_fn(|_| Vec::new())),
            caption_verb,
            caption_obj,
            tvar_index: 1,
            menu_items: Vec::with_capacity(16),
            verb_obj: false,
            menu_window: 1,
            text_window: 1,
            text_wait_frames: 0,
            wait_keydown: true,
            clear_text: true,
            column: true,
            show_push: true,
            opening_done: false,
            text_refresh: false,
            enable_graphics: true,
            sys1_map_page: 0,
            sys1_paint_x: -1,
            sys1_paint_y: -1,
            mouse_sense: 16,
            rng_seed: 0x1357_9BDF,
        })
    }

    pub fn run_forever(&mut self) -> ! {
        loop {
            self.step();
        }
    }

    fn step(&mut self) {
        if self.cfg.sys_ver == 1
            && !self.opening_done
            && self.sco.page() == 0
            && self.sco.current_addr() == 2
        {
            self.sys1_opening();
        }

        let Some(cmd) = self.sco.fetch_command() else {
            self.ags.present();
            vdp::sync(None);
            return;
        };

        if self.verb_obj && cmd != b'[' && cmd != b':' {
            self.sco.ungetd();
            if self.cfg.sys_ver == 1 {
                self.sys1_cmd_open_verb();
            } else {
                self.cmd_open_verb();
            }
            return;
        }

        match cmd {
            b'!' => self.cmd_calc(),
            b'}' => {}
            b'@' => {
                let next = self.sco.getw() as usize;
                self.sco.jump_to(next);
            }
            b'\\' => {
                let next = self.sco.getw() as usize;
                self.sco.label_call(next);
            }
            b'&' => {
                let page = self.cali() as usize;
                self.sco.page_jump(&self.dir, page, 2);
            }
            b'%' => {
                let page = self.cali() as usize;
                self.sco.page_call(&self.dir, page);
            }
            b'$' => self.cmd_set_menu(),
            b'[' => self.cmd_set_verbobj(),
            b':' => self.cmd_set_verbobj2(),
            b']' => self.cmd_open_menu(),
            b'A' => self.cmd_a(),
            b'F' => self.sco.jump_to(2),
            b'R' => self.cmd_r(),
            b'S' => self.cmd_s(),
            b'X' => self.cmd_x(),
            b'\'' | b'"' => self.cmd_message(cmd),
            _ if is_message(cmd) => self.cmd_message(cmd),
            _ => match self.cfg.sys_ver {
                1 => self.step_sys1(cmd),
                2 => self.step_sys2(cmd),
                _ => match cmd {
                    b'{' => self.cmd_branch(),
                    b'B' => self.cmd_b(),
                    b'D' => {}
                    b'E' => self.cmd_e(),
                    b'G' => self.cmd_g(),
                    b'H' => self.cmd_h(),
                    b'I' => self.cmd_i(),
                    b'J' => self.cmd_j(),
                    b'K' => self.cmd_k(),
                    b'L' => self.cmd_l(),
                    b'M' => self.cmd_m(),
                    b'N' => {
                        let _ = self.sco.getd();
                        let _ = self.cali();
                        let _ = self.cali();
                    }
                    b'O' => self.cmd_o(),
                    b'P' => self.cmd_p(),
                    b'Q' => self.cmd_q(),
                    b'T' => self.cmd_t(),
                    b'U' => self.cmd_u(),
                    b'V' => self.cmd_v(),
                    b'W' => self.cmd_w(),
                    b'Y' => self.cmd_y(),
                    b'Z' => self.cmd_z(),
                    _ => {}
                },
            },
        }
    }

    fn cmd_calc(&mut self) {
        let mut index = self.sco.getd() as usize;
        if (0x80..=0xBF).contains(&index) {
            index &= 0x3F;
        } else {
            index = ((index & 0x3F) << 8) | (self.sco.getd() as usize);
        }
        let val = self.cali();
        if index < MAX_VAR {
            self.vars[index] = val;
        }
    }

    fn cmd_branch(&mut self) {
        let cond = self.cali();
        let t_addr = self.sco.current_addr() + 2;
        let f_addr = self.sco.getw() as usize;
        self.sco.jump_to(if cond != 0 { t_addr } else { f_addr });
    }

    fn cmd_set_menu(&mut self) {
        if self.ags.draw_menu {
            self.ags.menu.newline();
            self.ags.draw_menu = false;
        } else {
            if self.menu_items.is_empty() {
                self.ags.clear_menu_window(self.menu_window);
            }
            let addr = self.sco.getw() as usize;
            self.menu_items.push(MenuItem { addr, verb: 0, obj: 0 });
            self.ags.draw_menu = true;
            if self.cfg.is_gakuen_senki() {
                self.menu_window = 2;
            }
        }
    }

    fn cmd_open_menu(&mut self) {
        if self.menu_items.is_empty() {
            let d = self.sco.default_addr();
            self.sco.jump_to(d);
            return;
        }
        if self.cfg.is_system1_dps() && !self.text_refresh {
            self.cmd_a();
        }
        let count = self.menu_items.len();
        let sel = self.menu_select(count);
        if let Some(idx) = sel {
            if idx < self.menu_items.len() {
                let target = self.menu_items[idx].addr;
                self.sco.jump_to(target);
            }
        }
        self.menu_items.clear();
    }

    fn cmd_set_verbobj(&mut self) {
        let verb = self.sco.getd() as usize;
        let obj = self.sco.getd() as usize;
        let addr = self.sco.getw() as usize;
        self.menu_items.push(MenuItem { addr, verb, obj });
        self.verb_obj = true;
    }

    fn cmd_set_verbobj2(&mut self) {
        let cond = self.cali();
        let verb = self.sco.getd() as usize;
        let obj = self.sco.getd() as usize;
        let addr = self.sco.getw() as usize;
        if cond != 0 {
            self.menu_items.push(MenuItem { addr, verb, obj });
        }
        self.verb_obj = true;
    }

    fn cmd_open_verb(&mut self) {
        self.verb_obj = false;
        if self.menu_items.is_empty() {
            let d = self.sco.default_addr();
            self.sco.jump_to(d);
            return;
        }
        let mut chk = vec![false; MAX_VERB];
        for item in &self.menu_items {
            if item.verb < MAX_VERB {
                chk[item.verb] = true;
            }
        }
        let mut ids = Vec::with_capacity(32);
        let mut count = 0usize;
        self.ags.clear_menu_window(self.menu_window);
        self.ags.draw_menu = true;
        for v in 0..MAX_VERB {
            if chk[v] && count < MAX_VERB {
                let cap = self.caption_verb.get(v).map(|s| s.as_slice()).unwrap_or(&[]);
                self.ags.draw_text(cap);
                self.ags.menu.newline();
                ids.push(v);
                count += 1;
            }
        }
        self.ags.draw_menu = false;
        if count == 0 {
            let d = self.sco.default_addr();
            self.sco.jump_to(d);
            self.menu_items.clear();
            return;
        }
        match self.menu_select(count) {
            Some(sel) => self.cmd_open_obj(ids[sel]),
            None => {
                let d = self.sco.default_addr();
                self.sco.jump_to(d);
            }
        }
        self.menu_items.clear();
    }

    fn cmd_open_obj(&mut self, verb: usize) {
        let mut chk = vec![false; MAX_OBJ];
        let mut addr = vec![0usize; MAX_OBJ];
        for item in &self.menu_items {
            if item.verb == verb && item.obj < MAX_OBJ {
                chk[item.obj] = true;
                addr[item.obj] = item.addr;
            }
        }
        if chk[0] {
            self.sco.jump_to(addr[0]);
            return;
        }
        chk[0] = false;
        addr[0] = self.sco.default_addr();

        let mut ids = Vec::with_capacity(32);
        let mut count = 0usize;
        self.ags.clear_menu_window(self.menu_window);
        self.ags.draw_menu = true;
        for o in 0..MAX_OBJ {
            if chk[o] && count < MAX_OBJ {
                let cap = self.caption_obj.get(o).map(|s| s.as_slice()).unwrap_or(&[]);
                self.ags.draw_text(cap);
                self.ags.menu.newline();
                ids.push(o);
                count += 1;
            }
        }
        if self.cfg.english {
            self.ags.draw_text(b"Back");
        } else {
            // Shift-JIS for "戻る" (0x96 0xDF 0x82 0xE9)
            self.ags.draw_text(&[0x96, 0xDF, 0x82, 0xE9]);
        }
        self.ags.menu.newline();
        ids.push(0);
        count += 1;
        self.ags.draw_menu = false;

        match self.menu_select(count) {
            Some(sel) => self.sco.jump_to(addr[ids[sel]]),
            None => {
                let d = self.sco.default_addr();
                self.sco.jump_to(d);
            }
        }
    }

    fn menu_select(&mut self, num_items: usize) -> Option<usize> {
        self.ags.open_menu_window(self.menu_window);
        self.ags.present();

        let (sx, sy, ex, _) = self.ags.get_menu_window_rect(self.menu_window);
        let row_h = self.ags.menu.font_size + 4;
        let max_h = self.ags.screen_height as i32;
        self.input.set_cursor(ex - 16, sy + 10, max_h);
        self.input.sleep_frames(8);
        self.input.wait_key_release(KEY_CONFIRM | KEY_CANCEL, max_h);

        let mut selected: usize = 0;
        let mut selectable = true;

        let result = loop {
            vdp::sync(None);
            let k = self.input.poll(max_h);

            if self.input.mouse_moved {
                let mx = self.input.cursor_x;
                let my = self.input.cursor_y;
                if sx <= mx && mx <= ex && my >= sy {
                    let idx = ((my - sy) / row_h) as usize;
                    if idx < num_items {
                        selected = idx;
                        self.ags.redraw_menu_window(self.menu_window, selected as i32);
                        self.ags.present();
                        selectable = true;
                    } else {
                        selectable = false;
                    }
                } else {
                    selectable = false;
                }
            }

            if (k & KEY_UP) != 0 {
                selected = if selected == 0 { num_items - 1 } else { selected - 1 };
                self.ags.redraw_menu_window(self.menu_window, selected as i32);
                self.ags.present();
                selectable = true;
                self.input.wait_key_release(KEY_UP, max_h);
            } else if (k & KEY_DOWN) != 0 {
                selected = if selected + 1 < num_items { selected + 1 } else { 0 };
                self.ags.redraw_menu_window(self.menu_window, selected as i32);
                self.ags.present();
                selectable = true;
                self.input.wait_key_release(KEY_DOWN, max_h);
            } else if (k & KEY_LEFT) != 0 {
                selected = 0;
                self.ags.redraw_menu_window(self.menu_window, selected as i32);
                self.ags.present();
                selectable = true;
                self.input.wait_key_release(KEY_LEFT, max_h);
            } else if (k & KEY_RIGHT) != 0 {
                selected = num_items - 1;
                self.ags.redraw_menu_window(self.menu_window, selected as i32);
                self.ags.present();
                selectable = true;
                self.input.wait_key_release(KEY_RIGHT, max_h);
            } else if (k & KEY_CONFIRM) != 0 && selectable {
                self.input.wait_key_release(KEY_CONFIRM, max_h);
                break Some(selected);
            } else if (k & KEY_CANCEL) != 0 {
                self.input.wait_key_release(KEY_CANCEL, max_h);
                break None;
            }
        };

        self.ags.close_menu_window(self.menu_window);
        if self.clear_text {
            self.ags.clear_text_window(self.text_window, true);
        }
        self.ags.present();
        result
    }

    fn cmd_a(&mut self) {
        if self.show_push {
            self.ags.draw_push(self.text_window);
        }
        self.ags.present();
        let max_h = self.ags.screen_height as i32;
        loop {
            vdp::sync(None);
            let k = self.input.poll(max_h);
            if (k & KEY_SKIP) != 0 {
                break;
            }
            if (k & (KEY_CONFIRM | KEY_CANCEL | KEY_UP | KEY_DOWN | KEY_LEFT | KEY_RIGHT)) != 0 {
                self.input.wait_key_release(0x3F, max_h);
                break;
            }
        }
        self.ags.clear_text_window(self.text_window, true);
        if self.cfg.is_system1_dps() {
            self.text_refresh = true;
        }
        self.ags.present();
    }

    fn cmd_b(&mut self) {
        let cmd = self.sco.getd();
        let index = (self.cali() as usize).clamp(1, 10);
        let p1 = self.cali() as i32;
        let p2 = self.cali() as i32;
        let p3 = self.cali() as i32;
        let p4 = self.cali() as i32;
        let mut p5 = self.cali() as i32;

        match cmd {
            1 => {
                if self.cfg.ayumi_menu_fix {
                    p5 = 1;
                }
                let sx = if self.column { p1 * 8 } else { p1 & !7 };
                let ex = if self.column { p3 * 8 - 1 } else { (p3 & !7) - 1 };
                self.ags.menu_w[index - 1].reset(sx, p2, ex, p4, self.ags.menu_w[index - 1].frame, p5 != 0);
            }
            2 => {
                self.ags.menu_w[index - 1].frame = p1 != 0;
                self.menu_window = index;
            }
            3 => {
                let sx = if self.column { p1 * 8 } else { p1 & !7 };
                let ex = if self.column { p3 * 8 - 1 } else { (p3 & !7) - 1 };
                self.ags.text_w[index - 1].reset(sx, p2, ex, p4, self.ags.text_w[index - 1].frame, p5 != 0);
            }
            4 => {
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

    fn cmd_e(&mut self) {
        let index = self.cali();
        let color = self.cali() as u8;
        let mut sx = self.cali() as i32;
        let sy = self.cali() as i32;
        let mut ex = self.cali() as i32;
        let ey = self.cali() as i32;
        if self.column {
            sx *= 8;
            ex = ex * 8 - 1;
        }
        self.ags.set_box(index, color, sx, sy, ex, ey);
    }

    fn cmd_g(&mut self) {
        let page = self.cali();
        self.ags.load_cg(&self.dir, page, -1);
        if self.ags.dest_screen == 0 {
            self.ags.present();
        }
    }

    fn cmd_h(&mut self) {
        let length = self.sco.getd() as usize;
        let mut val = self.cali() as u32;
        if length >= 9 {
            return;
        }
        let mut tmp = [b'0'; 8];
        let mut ref_div = 10_000u32;
        for slot in &mut tmp[3..8] {
            *slot = b'0' + (val / ref_div) as u8;
            val %= ref_div;
            ref_div /= 10;
        }
        for slot in &mut tmp[..7] {
            if *slot != b'0' {
                break;
            }
            *slot = b' ';
        }
        let mut out = [0u8; 8];
        let mut len = 0usize;
        if length == 0 {
            for &b in &tmp {
                if b != b' ' {
                    out[len] = b;
                    len += 1;
                }
            }
        } else {
            for &b in &tmp[8 - length..8] {
                out[len] = b;
                len += 1;
            }
        }
        self.ags.draw_text(&out[..len]);
    }

    fn cmd_i(&mut self) {
        let mut sx = self.cali() as i32;
        let sy = self.cali() as i32;
        let mut ex = self.cali() as i32;
        let ey = self.cali() as i32;
        let mut dx = self.cali() as i32;
        let dy = self.cali() as i32;
        if self.column {
            sx *= 8;
            ex = ex * 8 - 1;
            dx *= 8;
        } else {
            sx &= !7;
            ex = if self.ags.is_ningyo { (ex & !7) + 7 } else { (ex & !7) - 1 };
            dx &= !7;
        }
        self.ags.copy_rect(sx, sy, ex, ey, dx, dy);
    }

    fn cmd_j(&mut self) {
        let x = self.cali() as i32;
        let y = self.cali() as i32;
        self.ags.cg_dest = Some((if self.column { x * 8 } else { x & !7 }, y));
    }

    fn cmd_k(&mut self) {
        let cmd = self.sco.getd();
        let max_h = self.ags.screen_height as i32;
        self.ags.present();

        if cmd == 6 {
            vdp::sync(None);
            self.vars[0] = self.input.poll(max_h) as u16;
            return;
        }

        let start_mx = self.input.cursor_x;
        let start_my = self.input.cursor_y;
        let val = loop {
            vdp::sync(None);
            let k = self.input.poll(max_h);
            if k != 0 {
                break k;
            }
            if (1..=3).contains(&cmd) && self.input.mouse_moved {
                let dx = (self.input.cursor_x - start_mx).abs();
                let dy = (self.input.cursor_y - start_my).abs();
                if dy > dx && start_my - self.input.cursor_y >= self.mouse_sense {
                    self.vars[0] = KEY_UP as u16;
                    return;
                }
                if dy > dx && self.input.cursor_y - start_my >= self.mouse_sense {
                    self.vars[0] = KEY_DOWN as u16;
                    return;
                }
                if dx > dy && start_mx - self.input.cursor_x >= self.mouse_sense {
                    self.vars[0] = KEY_LEFT as u16;
                    return;
                }
                if dx > dy && self.input.cursor_x - start_mx >= self.mouse_sense {
                    self.vars[0] = KEY_RIGHT as u16;
                    return;
                }
            }
        };

        if cmd != 0 && cmd != 4 {
            self.vars[0] = val as u16;
        }
        if cmd != 1 {
            self.input.sleep_frames(4);
            self.input.wait_key_release(0xFF, max_h);
        }
        if cmd == 0 {
            self.cmd_r();
        }
    }

    fn load_save_slot(&mut self, slot: u8) -> bool {
        let Some(sd) = self.save.load_slot(slot) else {
            return false;
        };
        self.vars = sd.vars;
        self.tvars = sd.tvars;
        self.var_stack = sd.var_stack;
        self.tvar_stack = sd.tvar_stack;
        self.ags.set_all_palette(sd.palette);
        self.ags.set_screen_height(sd.screen_height as usize);
        self.text_window = (sd.text_window as usize).clamp(1, 10);
        self.menu_window = (sd.menu_window as usize).clamp(1, 10);
        self.ags.text.font_color = sd.text_font_color;
        self.ags.text.frame_color = sd.text_frame_color;
        self.ags.text.back_color = sd.text_back_color;
        self.ags.menu.font_color = sd.menu_font_color;
        self.ags.menu.frame_color = sd.menu_frame_color;
        self.ags.menu.back_color = sd.menu_back_color;
        if sd.text_font_size != 0 {
            self.ags.text.font_size = (sd.text_font_size as i32).max(16);
            self.ags.menu.font_size = (sd.menu_font_size as i32).max(16);
            self.ags.palette_bank = sd.palette_bank as i32;
            for i in 0..10 {
                let tw = sd.text_w[i];
                self.ags.text_w[i].reset(
                    tw.0 as i32,
                    tw.1 as i32,
                    tw.2 as i32,
                    tw.3 as i32,
                    (tw.4 & 1) != 0,
                    (tw.4 & 2) != 0,
                );
                let mw = sd.menu_w[i];
                self.ags.menu_w[i].reset(
                    mw.0 as i32,
                    mw.1 as i32,
                    mw.2 as i32,
                    mw.3 as i32,
                    (mw.4 & 1) != 0,
                    (mw.4 & 2) != 0,
                );
            }
        }
        self.sco.clear_call_stack();
        let _ = self.sco.page_jump(&self.dir, sd.page as usize, sd.addr as usize);
        audio::play_music(sd.music);
        true
    }

    fn save_to_slot(&mut self, slot: u8) -> bool {
        let rtc = smpc::rtc();
        let text_w = core::array::from_fn(|i| {
            let w = &self.ags.text_w[i];
            (w.sx as i16, w.sy as i16, w.ex as i16, w.ey as i16, (w.frame as u8) | ((w.save as u8) << 1))
        });
        let menu_w = core::array::from_fn(|i| {
            let w = &self.ags.menu_w[i];
            (w.sx as i16, w.sy as i16, w.ex as i16, w.ey as i16, (w.frame as u8) | ((w.save as u8) << 1))
        });
        let sd = SaveData {
            page: self.sco.page() as u16,
            addr: self.sco.current_addr() as u16,
            music: audio::current_music(),
            vars: self.vars,
            tvars: self.tvars.clone(),
            var_stack: self.var_stack,
            tvar_stack: self.tvar_stack.clone(),
            palette: self.ags.screen_palette,
            screen_height: self.ags.screen_height as u16,
            text_window: self.text_window as u8,
            menu_window: self.menu_window as u8,
            text_font_color: self.ags.text.font_color,
            text_frame_color: self.ags.text.frame_color,
            text_back_color: self.ags.text.back_color,
            menu_font_color: self.ags.menu.font_color,
            menu_frame_color: self.ags.menu.frame_color,
            menu_back_color: self.ags.menu.back_color,
            text_font_size: self.ags.text.font_size.max(16) as u16,
            menu_font_size: self.ags.menu.font_size.max(16) as u16,
            palette_bank: self.ags.palette_bank as i16,
            text_w,
            menu_w,
        };
        self.save.save_slot(slot, &sd, rtc)
    }

    fn cmd_l(&mut self) {
        let index = self.cali();
        if index == 0 {
            let mut u_vars = [0u16; 20];
            u_vars.copy_from_slice(&self.vars[21..41]);
            if self.save.load_global(&mut u_vars, &mut self.tvars) {
                self.vars[21..41].copy_from_slice(&u_vars);
            }
        } else if (1..=26).contains(&index) {
            if self.load_save_slot(index as u8) {
                self.vars[0] = 0;
            }
        } else if (101..=126).contains(&index) {
            self.vars[0] = self.save.slot_rnd((index - 100) as u8).unwrap_or(255);
        }
    }

    fn cmd_m(&mut self) {
        let mut d = self.sco.getd();
        let s = if d == b'\'' || d == b'"' {
            self.sco.get_syseng_string(d)
        } else {
            let mut raw = Vec::new();
            loop {
                if d == b':' {
                    break;
                }
                raw.push(d);
                if self.sco.eof() {
                    break;
                }
                d = self.sco.getd();
            }
            raw
        };
        let ti = self.tvar_index as usize;
        if (1..=10).contains(&ti) {
            self.tvars[ti - 1] = s;
        } else if ti == 31 {
            if let Ok(name) = core::str::from_utf8(&s) {
                self.sco.reopen(&self.dir, name);
            }
        } else if ti == 32 {
            if let Ok(name) = core::str::from_utf8(&s) {
                self.ags.set_cg_file(&self.dir, name);
            }
        }
    }

    fn cmd_o(&mut self) {
        let cmd = self.cali();
        if cmd == 0 {
            let val = self.cali();
            for i in 0..16 {
                self.vars[41 + i] = if (val & (1u16 << i)) != 0 { 1 } else { 0 };
            }
        } else {
            let mut val = 0u16;
            for i in 0..16 {
                if self.vars[41 + i] != 0 {
                    val |= 1u16 << i;
                }
            }
            let idx = self.cali2();
            if idx < MAX_VAR {
                self.vars[idx] = val;
            }
        }
    }

    fn cmd_p(&mut self) {
        let index = self.cali() as usize;
        let r = self.cali() as u8;
        let g = self.cali() as u8;
        let b = self.cali() as u8;
        self.ags.set_palette(index, r, g, b);
    }

    fn cmd_q(&mut self) {
        let index = self.cali();
        if index == 0 {
            let rtc = smpc::rtc();
            let mut u_vars = [0u16; 20];
            u_vars.copy_from_slice(&self.vars[21..41]);
            let _ = self.save.save_global(&u_vars, &self.tvars, rtc);
        } else if (1..=26).contains(&index) {
            let ok = self.save_to_slot(index as u8);
            self.vars[0] = if ok { 1 } else { 0 };
        }
    }

    fn cmd_r(&mut self) {
        if self.ags.return_text_line(self.text_window) {
            self.cmd_a();
        }
    }

    fn cmd_s(&mut self) {
        let page = self.sco.getd() as u16;
        if page != 0 {
            audio::play_music(page);
        } else {
            audio::stop_music();
        }
    }

    fn cmd_t(&mut self) {
        let x = self.cali() as i32;
        let y = self.cali() as i32;
        self.ags.text.pos_x = if self.column { x * 8 } else { x & !7 };
        self.ags.text.pos_y = y;
    }

    fn cmd_u(&mut self) {
        let page = self.cali();
        let mut transparent = self.cali() as i32;
        if self.cfg.u_transp_28_to_12 && transparent == 28 {
            transparent = 12;
        }
        self.ags.load_cg(&self.dir, page, transparent);
        if self.ags.dest_screen == 0 {
            self.ags.present();
        }
    }

    fn cmd_v(&mut self) {
        let cmd = self.cali();
        let index = self.cali() as usize;
        if !(1..=30).contains(&index) {
            return;
        }
        if cmd == 0 {
            self.vars[21..41].copy_from_slice(&self.var_stack[index - 1]);
            for i in 0..MAX_STRVAR {
                self.tvars[i] = self.tvar_stack[index - 1][i].clone();
            }
        } else {
            self.var_stack[index - 1].copy_from_slice(&self.vars[21..41]);
            for i in 0..MAX_STRVAR {
                self.tvar_stack[index - 1][i] = self.tvars[i].clone();
            }
        }
    }

    fn cmd_w(&mut self) {
        let x = self.cali() as i32;
        let y = self.cali() as i32;
        let color = self.cali() as u8;
        self.ags.paint(x, y, color);
        self.ags.present();
    }

    fn cmd_x(&mut self) {
        let index = self.sco.getd() as usize;
        if (1..=MAX_STRVAR).contains(&index) {
            let text = self.tvars[index - 1].clone();
            self.ags.draw_text(&text);
        }
    }

    fn cmd_y(&mut self) {
        let cmd = self.cali();
        let param = self.cali();
        let max_h = self.ags.screen_height as i32;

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
            3 => {
                if param == 10000 {
                    self.wait_keydown = false;
                } else if param == 10001 {
                    self.wait_keydown = true;
                } else {
                    let synced = self.ags.present();
                    let frames = param as u32;
                    let mut latched = 0u8;
                    if synced && frames > 0 {
                        let k = self.input.poll(max_h);
                        self.vars[0] = k as u16;
                        if k != 0 {
                            latched = k;
                        }
                        if !(k != 0 && self.wait_keydown) {
                            for _ in 0..(frames - 1) {
                                vdp::sync(None);
                                let k = self.input.poll(max_h);
                                self.vars[0] = k as u16;
                                if k != 0 {
                                    latched = k;
                                    if self.wait_keydown {
                                        break;
                                    }
                                }
                            }
                        }
                    } else {
                        for _ in 0..frames {
                            vdp::sync(None);
                            let k = self.input.poll(max_h);
                            self.vars[0] = k as u16;
                            if k != 0 {
                                latched = k;
                                if self.wait_keydown {
                                    break;
                                }
                            }
                        }
                    }
                    if self.vars[0] == 0 && param <= 2 {
                        self.vars[0] = latched as u16;
                    }
                }
            }
            4 => {
                self.vars[0] = if param == 0 { 0 } else { self.random(param) };
            }
            7 => {
                self.ags.draw_box(param);
                self.ags.present();
            }
            8 => self.tvar_index = param,
            10 => self.ags.ignore_palette_add(param),
            13 => self.text_wait_frames = if param <= 1 { 0 } else { (param - 1) as u32 },
            14 => {
                self.vars[0] = if param == 2 {
                    if audio::is_cd_available() { 1 } else { 0 }
                } else {
                    1
                };
            }
            16 => audio::stop_music(),
            17 => {
                self.vars[0] = if param == 0 && audio::is_playing() { 1 } else { 0 };
            }
            18 => {
                let (m, l) = audio::get_mark();
                self.vars[1] = m;
                self.vars[2] = l;
            }
            19 => audio::set_next_loop(param != 0),
            25 => self.ags.menu.font_size = map_font_size(param),
            26 => self.ags.text.font_size = map_font_size(param),
            28 => self.ags.text.line_space = if param == 0 { 2 } else { 0 },
            30 => self.ags.src_screen = if param != 0 { 1 } else { 0 },
            31 => self.ags.dest_screen = if param != 0 { 1 } else { 0 },
            32 => self.vars[0] = param.min(480),
            40 | 42 => {
                self.ags.present();
                self.ags.fade_in((param as u32) * 16 * 1000 / 60);
            }
            41 | 43 => {
                self.ags.present();
                self.ags.fade_out((param as u32) * 16 * 1000 / 60, cmd == 43);
            }
            45 => self.ags.extract_palette = param != 0,
            46 => {
                self.ags.get_palette = (param & 4) != 0;
                self.ags.extract_palette = (param & 2) != 0;
                self.ags.extract_cg = (param & 1) != 0;
            }
            60 => self.ags.scroll = param as i32 - 400,
            61 => {
                if param != 0 {
                    self.ags.set_pixel(self.vars[3] as u8, self.vars[1] as i32, self.vars[2] as i32, self.vars[0] as u8);
                } else {
                    self.vars[0] = self.ags.get_pixel(self.vars[3] as u8, self.vars[1] as i32, self.vars[2] as i32) as u16;
                }
            }
            70 => {
                if param == 2 {
                    self.ags.present();
                    vdp::sync(None);
                    let k = self.input.poll(max_h);
                    self.vars[57] = self.input.cursor_x.clamp(0, 639) as u16;
                    self.vars[58] = self.input.cursor_y.clamp(0, 479) as u16;
                    self.vars[0] = k as u16;
                    if k != 0 {
                        self.input.wait_key_release(0xFF, max_h);
                    }
                } else if param == 3 {
                    self.input.set_cursor(self.vars[57] as i32, self.vars[58] as i32, max_h);
                }
            }
            71 => self.mouse_sense = param as i32,
            73 => self.ags.cursor_index = param,
            80 => {
                self.vars[0] = if param == 0 {
                    self.sco.label_stack_size()
                } else if param == 1 {
                    self.sco.page_stack_size()
                } else {
                    0
                };
            }
            81 => {
                if param == 0 {
                    self.sco.label_stack_pop();
                } else if param == 1 {
                    self.sco.page_stack_pop();
                }
            }
            82 => {
                if param == 0 {
                    self.sco.label_stack_clear();
                } else if param == 1 {
                    self.sco.page_stack_clear();
                }
            }
            100 => self.vars[0] = param,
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
            230 => self.clear_text = param != 0,
            231 => {
                self.vars[1] = 640;
                self.vars[2] = if param == 1 { self.ags.screen_height as u16 } else { 480 };
                self.vars[3] = if self.cfg.is_yakata3_fd { 16 } else { 256 };
            }
            232 => {
                self.ags.set_screen_height(if param != 0 { 480 } else { 400 });
            }
            234 => self.ags.menu_fix = param != 0,
            236 => self.vars[0] = 1024,
            238 => {
                let rtc = smpc::rtc();
                self.vars[1] = rtc.year;
                self.vars[2] = rtc.month as u16;
                self.vars[3] = rtc.day as u16;
                self.vars[4] = rtc.hour as u16;
                self.vars[5] = rtc.minute as u16;
                self.vars[6] = rtc.second as u16;
                self.vars[7] = (rtc.weekday as u16) + 1;
            }
            239 => {
                if (1..=26).contains(&param) {
                    if let Some(d) = self.save.slot_exists(param as u8) {
                        self.vars[1] = 1980 + d.year as u16;
                        self.vars[2] = d.month as u16;
                        self.vars[3] = d.day as u16;
                        self.vars[4] = d.hour as u16;
                        self.vars[5] = d.minute as u16;
                        self.vars[6] = 0;
                    } else {
                        for i in 1..=6 {
                            self.vars[i] = 0;
                        }
                    }
                }
            }
            240 => self.ags.draw_hankaku = param == 1,
            250 => self.vars[0] = 1,
            251 => self.column = param == 0,
            252 => self.vars[0] = if self.cfg.is_yakata3_fd { 4 } else { 8 },
            253 => self.show_push = param == 0,
            254 => self.vars[0] = self.cfg.y254_platform,
            255 => self.soft_reset(),
            _ => {}
        }
    }

    fn wait_frames(&mut self, frames: u32) {
        let synced = self.ags.present();
        let rem = if synced { frames.saturating_sub(1) } else { frames };
        for _ in 0..rem {
            vdp::sync(None);
        }
    }

    fn wait_ms(&mut self, ms: u32) {
        let frames = (ms.saturating_mul(60) + 999) / 1000;
        self.wait_frames(frames);
    }

    fn wait_keyquit_ms(&mut self, ms: u32) {
        let max_h = self.ags.screen_height as i32;
        let frames = (ms.saturating_mul(60) + 999) / 1000;
        for _ in 0..frames {
            vdp::sync(None);
            if self.input.poll(max_h) != 0 {
                self.input.wait_key_release(0xFF, max_h);
                break;
            }
        }
    }

    fn wait_any_key_release(&mut self) {
        let max_h = self.ags.screen_height as i32;
        loop {
            vdp::sync(None);
            if self.input.poll(max_h) != 0 {
                break;
            }
        }
        self.input.sleep_frames(6);
        self.input.wait_key_release(0xFF, max_h);
    }

    fn soft_reset(&mut self) {
        audio::stop_music();
        self.opening_done = false;
        self.ags.set_screen_height(400);
        let _ = self.sco.page_jump(&self.dir, 0, 2);
    }

    fn draw_uint_decimal(&mut self, mut val: u16) {
        let mut buf = [b'0'; 5];
        for i in (0..5).rev() {
            buf[i] = b'0' + (val % 10) as u8;
            val /= 10;
        }
        let mut p = 0usize;
        while p < 4 && buf[p] == b'0' {
            p += 1;
        }
        self.ags.draw_text(&buf[p..]);
    }

    fn cmd_z(&mut self) {
        let cmd = self.cali();
        let param = self.cali();
        match cmd {
            0 => self.ags.palette_bank = (param & 0xFF) as i32,
            1 => self.ags.text.font_color = (param & 0xFF) as u8,
            2 => self.ags.menu.font_color = (param & 0xFF) as u8,
            3 => self.ags.menu.frame_color = (param & 0xFF) as u8,
            4 => self.ags.menu.back_color = (param & 0xFF) as u8,
            5 => self.ags.text.frame_color = (param & 0xFF) as u8,
            6 => self.ags.text.back_color = (param & 0xFF) as u8,
            7 => self.ags.cursor_color = (param & 0xFF) as u8,
            101..=199 => audio::set_cd_track((cmd - 100) as usize, (param & 0xFF) as u8),
            _ => {}
        }
    }

    fn cmd_message(&mut self, first: u8) {
        let buf = if first == b'\'' || first == b'"' {
            self.sco.get_syseng_string(first)
        } else {
            let mut raw = Vec::with_capacity(64);
            let mut c = first;
            while is_message(c) {
                if font::is_sjis_lead(c) && !self.sco.eof() {
                    let trail = self.sco.getd();
                    if font::is_sjis_trail(trail) {
                        raw.push(c);
                        raw.push(trail);
                    } else {
                        self.sco.ungetd();
                        raw.push(c);
                    }
                } else {
                    raw.push(c);
                }
                if self.sco.eof() {
                    break;
                }
                let next = self.sco.getd();
                if !is_message(next) {
                    self.sco.ungetd();
                    break;
                }
                c = next;
            }
            raw
        };
        self.ags.draw_text(&buf);
        if !self.ags.draw_menu {
            if self.cfg.is_system1_dps() {
                self.text_refresh = false;
            }
            self.ags.present();
            if self.text_wait_frames > 0 {
                self.input.sleep_frames(self.text_wait_frames.min(4));
            }
        }
    }

    fn cali(&mut self) -> u16 {
        match self.cfg.sys_ver {
            1 => self.cali_sys1(),
            2 => self.cali_sys2(),
            _ => self.cali_sys3(),
        }
    }

    fn cali_sys3(&mut self) -> u16 {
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
                    stack[p - 2] = if stack[p - 1] != 0 { stack[p - 2] / stack[p - 1] } else { 65535 };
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

    fn cali2(&mut self) -> usize {
        let dat = self.sco.getd() as usize;
        let idx = if (0x80..=0xBF).contains(&dat) {
            dat & 0x3F
        } else if (0xC0..=0xFF).contains(&dat) {
            ((dat & 0x3F) << 8) | (self.sco.getd() as usize)
        } else {
            0
        };
        let _ = self.sco.getd(); // 0x7F terminator
        idx
    }

    fn random(&mut self, range: u16) -> u16 {
        let mut s = self.rng_seed;
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 15;
        self.rng_seed = s;
        ((((range as u32) * (s & 0xFFFF)) >> 16) as u16) + 1
    }
}

fn load_verb_obj(dir: &DirCache, file_name: &str) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    let mut verbs: Vec<Vec<u8>> = Vec::new();
    let mut objs: Vec<Vec<u8>> = Vec::new();
    let Some(entry) = dir.find(file_name) else {
        return (verbs, objs);
    };
    let size = entry.size as usize;
    if size == 0 || size > 64 * 1024 {
        return (verbs, objs);
    }
    let mut raw = Vec::new();
    if raw.try_reserve_exact(size).is_err() {
        return (verbs, objs);
    }
    raw.resize(size, 0);
    audio::before_cd_data_read();
    let got = cdfs::read_range(&entry, 0, &mut raw).ok();
    audio::after_cd_data_read();
    if got != Some(size) {
        return (verbs, objs);
    }
    let data = if raw.len() >= 3 && raw[0] == 0xEF && raw[1] == 0xBB && raw[2] == 0xBF {
        &raw[3..]
    } else {
        &raw[..]
    };
    let mut lines = data
        .split(|&b| b == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l));
    let Some(header) = lines.next() else {
        return (verbs, objs);
    };
    let mut nums = [0usize; 4];
    let mut count = 0usize;
    for part in header.split(|&b| b == b',') {
        if count >= 4 {
            break;
        }
        let mut v = 0usize;
        let mut has_digit = false;
        for &b in part {
            if b.is_ascii_digit() {
                v = v.saturating_mul(10).saturating_add((b - b'0') as usize);
                has_digit = true;
            } else if b == b' ' || b == b'\t' {
                if has_digit {
                    break;
                }
            } else {
                has_digit = false;
                break;
            }
        }
        if !has_digit {
            return (verbs, objs);
        }
        nums[count] = v;
        count += 1;
    }
    if count != 4 {
        return (verbs, objs);
    }
    let d1 = nums[1].min(MAX_VERB);
    let d2 = nums[2].min(MAX_OBJ);
    verbs.reserve(d1);
    objs.reserve(d2);
    for _ in 0..d1 {
        let Some(line) = lines.next() else {
            break;
        };
        verbs.push(line.to_vec());
    }
    for _ in 0..d2 {
        let Some(line) = lines.next() else {
            break;
        };
        objs.push(line.to_vec());
    }
    (verbs, objs)
}

fn map_font_size(param: u16) -> i32 {
    match param {
        1 => 16,
        2 => 24,
        3 => 32,
        4 => 48,
        5 => 64,
        _ => 16,
    }
}

fn count_sjis_chars(bytes: &[u8]) -> usize {
    let mut i = 0usize;
    let mut n = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && font::is_sjis_lead(bytes[i]) && font::is_sjis_trail(bytes[i + 1]) {
            i += 2;
        } else {
            i += 1;
        }
        n += 1;
    }
    n
}

// Keep unused key import quiet for readability
const _: u8 = input::KEY_TAB;
