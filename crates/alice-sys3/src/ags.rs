//! AliceSoft Graphics System (AGS) for Sega Saturn 640x448i / 640x480i 8bpp RGB888.
//!
//! Front and back 640x480 indexed framebuffers live in LWRAM and flush dirty regions
//! into VDP2's 1024x512 8bpp bitmap VRAM via CPU-DMAC Ch1 inside VBlank.

use crate::audio;
use crate::cg::{gl3, pms, vsp, vsp2l, CgRect};
use crate::config::GameConfig;
use crate::dri::DriArchive;
use crate::font::{self, BitmapFont};
use alloc::boxed::Box;
use alloc::vec::Vec;
use yaul::fs::cdfs::{self, DirCache};
use yaul::mm::lwram::LwramBuf;
use yaul::vdp2::{self, ColorOffsetReg, Plane, Resolution};
use yaul::vdp;

pub const SCREEN_W: usize = 640;
pub const MAX_SCREEN_H: usize = 480;

#[derive(Copy, Clone, Debug)]
pub struct TextStyle {
    pub pos_x: i32,
    pub pos_y: i32,
    pub origin_x: i32,
    pub font_size: i32,
    pub font_color: u8,
    pub frame_color: u8,
    pub back_color: u8,
    pub line_space: i32,
}

impl TextStyle {
    pub const fn new_text() -> Self {
        Self {
            pos_x: 8,
            pos_y: 311,
            origin_x: 8,
            font_size: 16,
            font_color: 15,
            frame_color: 15,
            back_color: 0,
            line_space: 2,
        }
    }

    pub const fn new_menu() -> Self {
        Self {
            pos_x: 2,
            pos_y: 2,
            origin_x: 2,
            font_size: 16,
            font_color: 15,
            frame_color: 15,
            back_color: 0,
            line_space: 4,
        }
    }

    pub fn reset_pos(&mut self, x: i32, y: i32) {
        self.origin_x = x;
        self.pos_x = x;
        self.pos_y = y;
    }

    pub fn newline(&mut self) {
        self.pos_x = self.origin_x;
        self.pos_y += self.font_size + self.line_space;
    }
}

struct SavedRect {
    x: i32,
    y: i32,
    w: usize,
    h: usize,
    pixels: PixelStore,
}

enum PixelStore {
    Lwram(LwramBuf),
    Hwram(Vec<u8>),
}

impl PixelStore {
    fn alloc_zeroed(len: usize) -> Option<Self> {
        if let Some(lw) = LwramBuf::new_zeroed(len) {
            Some(Self::Lwram(lw))
        } else {
            let mut v = Vec::new();
            if v.try_reserve_exact(len).is_err() {
                return None;
            }
            v.resize(len, 0);
            Some(Self::Hwram(v))
        }
    }

    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Lwram(b) => b.as_slice(),
            Self::Hwram(v) => v.as_slice(),
        }
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        match self {
            Self::Lwram(b) => b.as_mut_slice(),
            Self::Hwram(v) => v.as_mut_slice(),
        }
    }
}

pub struct Window {
    pub sx: i32,
    pub sy: i32,
    pub ex: i32,
    pub ey: i32,
    pub frame: bool,
    pub save: bool,
    screen_save: Option<SavedRect>,
    window_save: Option<SavedRect>,
}

impl Window {
    const fn empty() -> Self {
        Self {
            sx: 0,
            sy: 0,
            ex: 0,
            ey: 0,
            frame: false,
            save: false,
            screen_save: None,
            window_save: None,
        }
    }

    pub fn reset(&mut self, sx: i32, sy: i32, ex: i32, ey: i32, frame: bool, save: bool) {
        self.sx = sx;
        self.sy = sy;
        self.ex = ex;
        self.ey = ey;
        self.frame = frame;
        self.save = save;
        self.screen_save = None;
        self.window_save = None;
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CgMode {
    Auto,
    Gl3,
    Vsp,
    Vsp2l,
    Pms,
}

#[derive(Copy, Clone, Debug, Default)]
pub struct BoxDef {
    pub color: u8,
    pub sx: i32,
    pub sy: i32,
    pub ex: i32,
    pub ey: i32,
}

pub struct Ags {
    front: LwramBuf,
    back: LwramBuf,
    menu_buf: Vec<u8>,
    menu_buf_w: usize,
    menu_buf_h: usize,
    pub font: BitmapFont,

    pub cg_archive: DriArchive,
    cg_scratch: Vec<u8>,

    pub screen_height: usize,
    pub fb_height: usize,
    pub active_res: Resolution,
    pub allow_480i: bool,
    pub y_offset: usize,
    pub scroll: i32,
    last_scroll: i32,
    gaiji: Option<Box<[[u8; 32]; 188]>>,

    pub program_palette: [[u8; 3]; 256],
    pub screen_palette: [[u8; 3]; 256],
    palette_dirty: bool,
    dirty: Option<(usize, usize, usize, usize)>,

    pub src_screen: u8,
    pub dest_screen: u8,
    pub cg_dest: Option<(i32, i32)>,
    pub palette_bank: i32,
    pub get_palette: bool,
    pub extract_palette: bool,
    pub extract_cg: bool,
    pub draw_menu: bool,
    pub menu_fix: bool,
    pub draw_hankaku: bool,
    pub cursor_color: u8,
    pub cursor_index: u16,
    ignore_palette: [u16; 16],
    ignore_palette_len: usize,

    pub text: TextStyle,
    pub menu: TextStyle,
    pub text_w: [Window; 10],
    pub menu_w: [Window; 10],
    pub boxes: [BoxDef; 20],

    pub sys_ver: u8,
    pub cg_mode: CgMode,
    pub pms_preserve_banks: u8,
    pub is_ningyo: bool,
    ignore_vsp_palette_bank: bool,
    is_gakuen_senki: bool,
    is_funnybee_fd: bool,
    is_funnybee_cd: bool,
    fade_level: i16,
    fade_white: bool,
}

impl Ags {
    pub fn new(dir: &DirCache, cfg: &GameConfig, font: BitmapFont) -> Option<Self> {
        let fb_height = if cfg.allow_480i { MAX_SCREEN_H } else { 400 };
        let fb_size = SCREEN_W * fb_height;
        let front = LwramBuf::new_zeroed(fb_size)?;
        let back = LwramBuf::new_zeroed(fb_size)?;
        let cg_archive = DriArchive::open(dir, &cfg.default_cg_file).unwrap_or_else(DriArchive::empty);
        let gaiji = load_gaiji(dir);

        let cg_mode = match cfg.cg_format {
            1 => CgMode::Gl3,
            2 => CgMode::Vsp,
            3 => CgMode::Vsp2l,
            4 => CgMode::Pms,
            _ => match cfg.sys_ver {
                1 => {
                    if cfg.is_game("bunkasai") || cfg.is_gakuen_senki() || cfg.is_game("intruder") {
                        CgMode::Vsp
                    } else if cfg.is_little_vampire() {
                        CgMode::Vsp2l
                    } else {
                        CgMode::Gl3
                    }
                }
                2 => {
                    if cfg.is_game("ayumi_proto") {
                        CgMode::Gl3
                    } else if cfg.is_game("ayumi_fd") || cfg.is_game("ayumi_hint") {
                        CgMode::Vsp
                    } else if cfg.is_sdps() {
                        CgMode::Pms
                    } else {
                        CgMode::Auto
                    }
                }
                _ => CgMode::Auto,
            },
        };

        let mut pal = [[0u8; 3]; 256];
        init_default_palette(&mut pal, cfg.sys_ver);

        let mut ags = Self {
            front,
            back,
            menu_buf: Vec::new(),
            menu_buf_w: 0,
            menu_buf_h: 0,
            font,
            cg_archive,
            cg_scratch: Vec::new(),
            screen_height: 400,
            fb_height,
            active_res: Resolution::Res640x448i,
            allow_480i: cfg.allow_480i,
            y_offset: 24,
            scroll: 0,
            last_scroll: 0,
            gaiji,
            program_palette: pal,
            screen_palette: pal,
            palette_dirty: true,
            dirty: Some((0, 0, SCREEN_W, 400)),
            src_screen: 0,
            dest_screen: 0,
            cg_dest: None,
            palette_bank: -1,
            get_palette: true,
            extract_palette: true,
            extract_cg: true,
            draw_menu: false,
            menu_fix: false,
            draw_hankaku: false,
            cursor_color: 15,
            cursor_index: 0,
            ignore_palette: [0; 16],
            ignore_palette_len: 0,
            text: TextStyle::new_text(),
            menu: TextStyle::new_menu(),
            text_w: core::array::from_fn(|_| Window::empty()),
            menu_w: core::array::from_fn(|_| Window::empty()),
            boxes: [BoxDef::default(); 20],
            sys_ver: cfg.sys_ver,
            cg_mode,
            pms_preserve_banks: cfg.pms_preserve_banks,
            is_ningyo: cfg.is_ningyo,
            ignore_vsp_palette_bank: cfg.is_ambivalenz(),
            is_gakuen_senki: cfg.is_gakuen_senki(),
            is_funnybee_fd: cfg.is_funnybee_fd(),
            is_funnybee_cd: cfg.is_funnybee_cd(),
            fade_level: 0,
            fade_white: false,
        };

        if cfg.sys_ver == 1 {
            ags.text.font_color = 31;
            ags.text.frame_color = 31;
            ags.text.back_color = 16;
            ags.menu.font_color = 31;
            ags.menu.frame_color = 31;
            ags.menu.back_color = 16;
        }
        init_windows(&mut ags, cfg);
        ags.text.reset_pos(ags.text_w[0].sx, ags.text_w[0].sy + 2);

        if cfg.is_game("sdps_tono") || cfg.is_game("sdps_kaizoku") {
            ags.set_box(1, 0, 40, 8, 598, 271);
        } else if cfg.is_game("prog_fd") {
            ags.set_box(1, 0, 64, 13, 407, 289);
            ags.set_box(2, 0, 24, 298, 111, 390);
            ags.set_box(3, 0, 0, 0, 639, 307);
            ags.set_box(4, 0, 0, 0, 319, 399);
            ags.set_box(5, 0, 16 * 8, 310, 77 * 8 - 1, 390);
            ags.set_box(6, 0, 4 * 8, 310, 76 * 8 - 1, 390);
            ags.set_box(7, 0, 2 * 8, 317, 56 * 8 - 1, 389);
            ags.set_box(8, 15, 64, 13, 407, 289);
            ags.set_box(9, 0, 0, 0, 319, 399);
            ags.set_box(10, 0, 320, 0, 639, 40);
        }

        ags.present();
        Some(ags)
    }

    pub fn set_cg_file(&mut self, dir: &DirCache, file_name: &str) {
        if let Some(arc) = DriArchive::open(dir, file_name) {
            self.cg_archive = arc;
        }
    }

    pub fn ignore_palette_add(&mut self, page: u16) {
        if self.ignore_palette_len < self.ignore_palette.len() {
            self.ignore_palette[self.ignore_palette_len] = page;
            self.ignore_palette_len += 1;
        }
    }

    fn is_palette_ignored(&self, page: u16) -> bool {
        for i in 0..self.ignore_palette_len {
            if self.ignore_palette[i] == page {
                return true;
            }
        }
        false
    }

    pub fn invalidate(&mut self, x: i32, y: i32, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).clamp(0, SCREEN_W as i32) as usize;
        let y1 = (y + h).clamp(0, self.screen_height as i32) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.dirty = match self.dirty {
            Some((ox0, oy0, ox1, oy1)) => Some((ox0.min(x0), oy0.min(y0), ox1.max(x1), oy1.max(y1))),
            None => Some((x0, y0, x1, y1)),
        };
    }

    pub fn set_screen_height(&mut self, height: usize) {
        let target_h = if height >= 440 { 480 } else { 400 };
        if self.screen_height == target_h {
            return;
        }
        self.screen_height = target_h;

        vdp::sync(None);
        if target_h == 480 && self.allow_480i {
            self.active_res = Resolution::Res640x480i;
            self.y_offset = 0;
            vdp2::set_resolution(self.active_res);
        } else {
            self.active_res = Resolution::Res640x448i;
            self.y_offset = if target_h == 400 { 24 } else { 0 };
            vdp2::set_resolution(self.active_res);
            vdp2::clear_hires_8bpp(0);
        }
        self.dirty = Some((0, 0, SCREEN_W, self.screen_height.min(self.active_res.height())));
        self.present();
    }

    pub fn set_palette(&mut self, index: usize, r: u8, g: u8, b: u8) {
        if index >= 256 {
            return;
        }
        let rgb = if index < 16 {
            [(r & 0x0F) * 0x11, (g & 0x0F) * 0x11, (b & 0x0F) * 0x11]
        } else {
            [r, g, b]
        };
        self.program_palette[index] = rgb;
        self.screen_palette[index] = rgb;
        self.palette_dirty = true;
    }

    pub fn apply_palette(&mut self, first: usize, count: usize) {
        let end = (first + count).min(256);
        if first < end {
            self.screen_palette[first..end].copy_from_slice(&self.program_palette[first..end]);
            self.palette_dirty = true;
        }
    }

    pub fn set_all_palette(&mut self, pal: [[u8; 3]; 256]) {
        self.program_palette = pal;
        self.screen_palette = pal;
        self.palette_dirty = true;
    }

    pub fn fade_out(&mut self, duration_ms: u32, white: bool) {
        if self.fade_level != 0 {
            return;
        }
        self.fade_white = white;
        let frames = (duration_ms / 16).clamp(1, 60) as i16;
        vdp2::enable_color_offset(Plane::Nbg0, ColorOffsetReg::A);
        for step in 1..=frames {
            let level = (255 * (step as i32) / (frames as i32)) as i16;
            self.fade_level = level;
            let v = if white { level } else { -level };
            vdp::sync(None);
            vdp2::set_color_offset_rgb(ColorOffsetReg::A, v, v, v);
        }
    }

    pub fn fade_in(&mut self, duration_ms: u32) {
        if self.fade_level == 0 {
            return;
        }
        let frames = (duration_ms / 16).clamp(1, 60) as i16;
        let white = self.fade_white;
        vdp2::enable_color_offset(Plane::Nbg0, ColorOffsetReg::A);
        for step in 1..=frames {
            let level = (255 * ((frames - step) as i32) / (frames as i32)) as i16;
            self.fade_level = level;
            let v = if white { level } else { -level };
            vdp::sync(None);
            vdp2::set_color_offset_rgb(ColorOffsetReg::A, v, v, v);
        }
        vdp2::set_color_offset_rgb(ColorOffsetReg::A, 0, 0, 0);
        vdp2::disable_color_offset(Plane::Nbg0);
        self.fade_level = 0;
    }

    pub fn load_cg(&mut self, dir: &DirCache, page: u16, transparent: i32) {
        if !self.cg_archive.load_into(dir, page as usize, &mut self.cg_scratch) {
            return;
        }
        if self.cg_scratch.len() < 12 {
            return;
        }

        let page_ignored = self.is_palette_ignored(page);
        let set_pal = self.extract_palette && !page_ignored;
        let get_pal = self.get_palette;
        let dest = self.cg_dest.take();
        let target_buf = if self.dest_screen == 0 {
            self.front.as_mut_slice()
        } else {
            self.back.as_mut_slice()
        };

        let mut pal_applied = set_pal;
        let rect: Option<CgRect> = match self.cg_mode {
            CgMode::Gl3 => gl3::decode_gl3(
                &self.cg_scratch,
                target_buf,
                SCREEN_W,
                self.fb_height,
                dest,
                self.extract_cg,
                transparent,
                self.palette_bank,
                &mut self.program_palette,
                &mut self.screen_palette,
                get_pal,
                set_pal,
            ),
            CgMode::Vsp => vsp::decode_vsp(
                &self.cg_scratch,
                target_buf,
                SCREEN_W,
                self.fb_height,
                dest,
                self.extract_cg,
                transparent,
                self.palette_bank,
                &mut self.program_palette,
                &mut self.screen_palette,
                get_pal,
                set_pal,
                self.ignore_vsp_palette_bank,
                self.is_gakuen_senki,
            ),
            CgMode::Vsp2l => {
                pal_applied = true;
                vsp2l::decode_vsp2l(
                    &self.cg_scratch,
                    target_buf,
                    SCREEN_W,
                    self.fb_height,
                    dest,
                    self.extract_cg,
                    transparent,
                    self.palette_bank,
                    &mut self.program_palette,
                    &mut self.screen_palette,
                )
            }
            CgMode::Pms => pms::decode_pms(
                &self.cg_scratch,
                target_buf,
                SCREEN_W,
                self.fb_height,
                dest,
                self.extract_cg,
                transparent,
                &mut self.program_palette,
                &mut self.screen_palette,
                get_pal,
                set_pal,
                self.pms_preserve_banks,
            ),
            CgMode::Auto => {
                if self.cg_scratch[0x08] == 0 {
                    let sp = if self.is_funnybee_fd || self.is_funnybee_cd {
                        !page_ignored
                    } else {
                        set_pal
                    };
                    pal_applied = sp;
                    vsp::decode_vsp(
                        &self.cg_scratch,
                        target_buf,
                        SCREEN_W,
                        self.fb_height,
                        dest,
                        self.extract_cg,
                        transparent,
                        self.palette_bank,
                        &mut self.program_palette,
                        &mut self.screen_palette,
                        get_pal,
                        sp,
                        self.ignore_vsp_palette_bank,
                        self.is_gakuen_senki,
                    )
                } else {
                    let sp = set_pal || self.is_funnybee_cd;
                    pal_applied = sp;
                    pms::decode_pms(
                        &self.cg_scratch,
                        target_buf,
                        SCREEN_W,
                        self.fb_height,
                        dest,
                        self.extract_cg,
                        transparent,
                        &mut self.program_palette,
                        &mut self.screen_palette,
                        get_pal,
                        sp,
                        self.pms_preserve_banks,
                    )
                }
            }
        };

        if pal_applied {
            self.palette_dirty = true;
        }
        if self.dest_screen == 0 && self.extract_cg {
            if let Some(r) = rect {
                self.invalidate(r.x, r.y, r.w, r.h);
            }
        }
    }

    pub fn set_pixel(&mut self, screen: u8, x: i32, y: i32, color: u8) {
        if x < 0 || x >= SCREEN_W as i32 || y < 0 || y >= self.fb_height as i32 {
            return;
        }
        let buf = if screen == 0 {
            self.front.as_mut_slice()
        } else {
            self.back.as_mut_slice()
        };
        buf[(y as usize) * SCREEN_W + (x as usize)] = color;
        if screen == 0 {
            self.invalidate(x, y, 1, 1);
        }
    }

    pub fn get_pixel(&self, screen: u8, x: i32, y: i32) -> u8 {
        if x < 0 || x >= SCREEN_W as i32 || y < 0 || y >= self.fb_height as i32 {
            return 0;
        }
        let buf = if screen == 0 {
            self.front.as_slice()
        } else {
            self.back.as_slice()
        };
        buf[(y as usize) * SCREEN_W + (x as usize)]
    }

    pub fn copy_rect(&mut self, sx: i32, sy: i32, ex: i32, ey: i32, dx: i32, dy: i32) {
        let w = ex - sx + 1;
        let h = ey - sy + 1;
        if w <= 0 || h <= 0 {
            return;
        }
        let src_is_front = self.src_screen == 0;
        let dst_is_front = self.dest_screen == 0;
        let fb_h = self.fb_height as i32;

        let sx0 = sx.max(0);
        let dx0 = dx.max(0);
        let skip = (sx0 - sx).max(dx0 - dx);
        let sx_a = sx + skip;
        let dx_a = dx + skip;
        if sx_a >= SCREEN_W as i32 || dx_a >= SCREEN_W as i32 {
            return;
        }
        let take = (w - skip)
            .min(SCREEN_W as i32 - sx_a)
            .min(SCREEN_W as i32 - dx_a);
        if take <= 0 {
            return;
        }
        let sx_au = sx_a as usize;
        let dx_au = dx_a as usize;
        let take_u = take as usize;

        if src_is_front == dst_is_front {
            let buf = if dst_is_front {
                self.front.as_mut_slice()
            } else {
                self.back.as_mut_slice()
            };
            if dy <= sy {
                for row in 0..h {
                    let sy_i = sy + row;
                    let dy_i = dy + row;
                    if sy_i < 0 || sy_i >= fb_h || dy_i < 0 || dy_i >= fb_h {
                        continue;
                    }
                    let s_off = (sy_i as usize) * SCREEN_W + sx_au;
                    let d_off = (dy_i as usize) * SCREEN_W + dx_au;
                    buf.copy_within(s_off..s_off + take_u, d_off);
                }
            } else {
                for row in (0..h).rev() {
                    let sy_i = sy + row;
                    let dy_i = dy + row;
                    if sy_i < 0 || sy_i >= fb_h || dy_i < 0 || dy_i >= fb_h {
                        continue;
                    }
                    let s_off = (sy_i as usize) * SCREEN_W + sx_au;
                    let d_off = (dy_i as usize) * SCREEN_W + dx_au;
                    buf.copy_within(s_off..s_off + take_u, d_off);
                }
            }
        } else {
            let (src_s, dst_s) = if src_is_front {
                (self.front.as_slice(), self.back.as_mut_slice())
            } else {
                (self.back.as_slice(), self.front.as_mut_slice())
            };
            for row in 0..h {
                let sy_i = sy + row;
                let dy_i = dy + row;
                if sy_i < 0 || sy_i >= fb_h || dy_i < 0 || dy_i >= fb_h {
                    continue;
                }
                let s_off = (sy_i as usize) * SCREEN_W + sx_au;
                let d_off = (dy_i as usize) * SCREEN_W + dx_au;
                dst_s[d_off..d_off + take_u].copy_from_slice(&src_s[s_off..s_off + take_u]);
            }
        }
        if dst_is_front {
            self.invalidate(dx, dy, w, h);
        }
    }

    pub fn box_fill(&mut self, dest: u8, sx: i32, sy: i32, ex: i32, ey: i32, color: u8) {
        let x0 = sx.max(0) as usize;
        let y0 = sy.max(0) as usize;
        let x1 = (ex + 1).clamp(0, SCREEN_W as i32) as usize;
        let y1 = (ey + 1).clamp(0, self.fb_height as i32) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let buf = if dest == 0 {
            self.front.as_mut_slice()
        } else {
            self.back.as_mut_slice()
        };
        for y in y0..y1 {
            let row = y * SCREEN_W;
            buf[row + x0..row + x1].fill(color);
        }
        if dest == 0 {
            self.invalidate(x0 as i32, y0 as i32, (x1 - x0) as i32, (y1 - y0) as i32);
        }
    }

    pub fn box_line(&mut self, dest: u8, sx: i32, sy: i32, ex: i32, ey: i32, color: u8) {
        if ex < sx || ey < sy {
            return;
        }
        self.box_fill(dest, sx, sy, ex, sy, color);
        self.box_fill(dest, sx, ey, ex, ey, color);
        self.box_fill(dest, sx, sy, sx, ey, color);
        self.box_fill(dest, ex, sy, ex, ey, color);
    }

    pub fn draw_window(
        &mut self,
        sx: i32,
        sy: i32,
        ex: i32,
        ey: i32,
        frame: bool,
        frame_color: u8,
        back_color: u8,
    ) {
        self.box_fill(0, sx, sy, ex, ey, back_color);
        if frame && ex - sx >= 8 && ey - sy >= 8 {
            self.box_fill(0, sx + 1, sy + 1, ex - 1, sy + 2, frame_color);
            self.box_fill(0, sx + 1, ey - 2, ex - 1, ey - 1, frame_color);
            self.box_fill(0, sx + 1, sy + 1, sx + 2, ey - 1, frame_color);
            self.box_fill(0, ex - 2, sy + 1, ex - 1, ey - 1, frame_color);
            self.box_line(0, sx + 4, sy + 4, ex - 4, ey - 4, frame_color);
        }
    }

    pub fn set_box(&mut self, index: u16, color: u8, sx: i32, sy: i32, ex: i32, ey: i32) {
        if (1..=20).contains(&index) {
            self.boxes[(index - 1) as usize] = BoxDef { color, sx, sy, ex, ey };
        }
    }

    pub fn draw_box(&mut self, index: u16) {
        if index == 0 {
            self.box_fill(self.dest_screen, 0, 0, 639, 479, 0);
            return;
        }
        if !(1..=20).contains(&index) {
            return;
        }
        let b = self.boxes[(index - 1) as usize];
        if index <= 10 {
            self.box_fill(self.dest_screen, b.sx, b.sy, b.ex, b.ey, b.color);
        } else {
            self.box_line(self.dest_screen, b.sx, b.sy, b.ex, b.ey, b.color);
        }
    }

    /// N88-BASIC block copy (`gsw`: 0=0->0, 1=1->1, 2=0->1, 3=1->0).
    pub fn gcopy(&mut self, gsc: i32, gde: i32, glx: i32, gly: i32, gsw: i32) {
        if glx <= 0 || gly <= 0 || gsc < 0 || gde < 0 {
            return;
        }
        let old_src = self.src_screen;
        let old_dst = self.dest_screen;
        self.src_screen = if gsw == 0 || gsw == 2 { 0 } else { 1 };
        self.dest_screen = if gsw == 0 || gsw == 3 { 0 } else { 1 };
        let sx = (gsc % 80) * 8;
        let sy = gsc / 80;
        let dx = (gde % 80) * 8;
        let dy = gde / 80;
        self.copy_rect(sx, sy, sx + glx * 8 - 1, sy + gly - 1, dx, dy);
        self.src_screen = old_src;
        self.dest_screen = old_dst;
    }

    /// Checkerboard mesh fill using palette index 255 (Super D.P.S. `W` command).
    pub fn draw_mesh(&mut self, sx: i32, sy: i32, width: i32, height: i32) {
        if width <= 0 || height <= 0 {
            return;
        }
        let x0 = sx.max(0);
        let y0 = sy.max(0);
        let x1 = (sx + width).min(SCREEN_W as i32);
        let y1 = (sy + height).min(self.fb_height as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let front = self.front.as_mut_slice();
        for y in y0..y1 {
            let phase = (y - sy) & 1;
            let row = (y as usize) * SCREEN_W;
            let mut x = sx + phase;
            while x < x0 {
                x += 2;
            }
            while x < x1 {
                front[row + x as usize] = 255;
                x += 2;
            }
        }
        self.invalidate(x0, y0, x1 - x0, y1 - y0);
    }

    pub fn calculate_menu_max(&self, window: usize, cfg: &GameConfig) -> usize {
        if cfg.is_game("intruder") {
            return 6;
        }
        if cfg.is_gakuen_senki() {
            let wi = window.saturating_sub(1).min(9);
            let w = &self.menu_w[wi];
            let row_h = (self.menu.font_size + 4).max(1);
            return ((w.ey - w.sy) / row_h).max(2) as usize;
        }
        11
    }

    pub fn paint(&mut self, x: i32, y: i32, color: u8) {
        if x < 0 || x >= SCREEN_W as i32 || y < 0 || y >= self.screen_height as i32 {
            return;
        }
        let old = self.get_pixel(0, x, y);
        if old == color {
            return;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push((x, y));
        let mut min_x = x;
        let mut max_x = x;
        let mut min_y = y;
        let mut max_y = y;
        let h_lim = self.screen_height as i32;
        let front = self.front.as_mut_slice();

        while let Some((mut px, py)) = stack.pop() {
            if py < 0 || py >= h_lim {
                continue;
            }
            let row = (py as usize) * SCREEN_W;
            while px >= 0 && front[row + px as usize] == old {
                px -= 1;
            }
            px += 1;
            if px < min_x {
                min_x = px;
            }
            let mut above = false;
            let mut below = false;
            while px < SCREEN_W as i32 && front[row + px as usize] == old {
                front[row + px as usize] = color;
                if py > 0 {
                    let a = front[row - SCREEN_W + px as usize] == old;
                    if a && !above && stack.len() < 1024 {
                        stack.push((px, py - 1));
                    }
                    above = a;
                }
                if py + 1 < h_lim {
                    let b = front[row + SCREEN_W + px as usize] == old;
                    if b && !below && stack.len() < 1024 {
                        stack.push((px, py + 1));
                    }
                    below = b;
                }
                px += 1;
            }
            if px - 1 > max_x {
                max_x = px - 1;
            }
            if py < min_y {
                min_y = py;
            }
            if py > max_y {
                max_y = py;
            }
        }
        self.invalidate(min_x, min_y, max_x - min_x + 1, max_y - min_y + 1);
    }

    pub fn draw_text(&mut self, bytes: &[u8]) {
        if self.draw_menu {
            self.draw_text_to_menu(bytes);
        } else {
            self.draw_text_to_front(bytes);
        }
    }

    fn draw_text_to_front(&mut self, bytes: &[u8]) {
        let mut i = 0usize;
        let size = self.text.font_size.max(16);
        let color = self.text.font_color;
        let start_x = self.text.pos_x;
        let start_y = self.text.pos_y;
        let mut cur_x = start_x;
        let cur_y = start_y;

        while i < bytes.len() {
            let b0 = bytes[i];
            if i + 1 < bytes.len() && font::is_sjis_lead(b0) && font::is_sjis_trail(bytes[i + 1]) {
                let b1 = bytes[i + 1];
                i += 2;
                if let Some(gi) = font::gaiji_index(b0, b1) {
                    if let Some(ref table) = self.gaiji {
                        let bmp = &table[gi];
                        if bmp.iter().any(|&v| v != 0) {
                            blit_glyph_16(
                                self.front.as_mut_slice(),
                                SCREEN_W,
                                self.fb_height,
                                cur_x,
                                cur_y,
                                bmp,
                                size,
                                color,
                            );
                            cur_x += size;
                            continue;
                        }
                    }
                }
                if self.draw_hankaku {
                    if let Some(ascii) = font::sjis_to_hankaku_ascii(b0, b1) {
                        let glyph = self.font.glyph_half(ascii);
                        blit_glyph_8(
                            self.front.as_mut_slice(),
                            SCREEN_W,
                            self.fb_height,
                            cur_x,
                            cur_y,
                            glyph,
                            size,
                            color,
                        );
                        cur_x += (size / 2).max(1);
                        continue;
                    }
                }
                if let Some(glyph) = self.font.glyph_sjis(b0, b1) {
                    blit_glyph_16(
                        self.front.as_mut_slice(),
                        SCREEN_W,
                        self.fb_height,
                        cur_x,
                        cur_y,
                        glyph,
                        size,
                        color,
                    );
                }
                cur_x += size;
            } else {
                i += 1;
                if !self.draw_hankaku {
                    if let Some(glyph) = self.font.glyph_ank_zenkaku(b0) {
                        blit_glyph_16(
                            self.front.as_mut_slice(),
                            SCREEN_W,
                            self.fb_height,
                            cur_x,
                            cur_y,
                            glyph,
                            size,
                            color,
                        );
                        cur_x += size;
                        continue;
                    }
                }
                let glyph = self.font.glyph_half(b0);
                blit_glyph_8(
                    self.front.as_mut_slice(),
                    SCREEN_W,
                    self.fb_height,
                    cur_x,
                    cur_y,
                    glyph,
                    size,
                    color,
                );
                cur_x += (size / 2).max(1);
            }
        }
        self.text.pos_x = cur_x;
        if cur_x > start_x {
            self.invalidate(start_x, start_y, cur_x - start_x, size);
        }
    }

    fn draw_text_to_menu(&mut self, bytes: &[u8]) {
        let size = self.menu.font_size.max(16);
        let color = self.menu.font_color;
        let mut i = 0usize;
        let mut cur_x = self.menu.pos_x;
        let cur_y = self.menu.pos_y;
        let bw = self.menu_buf_w;
        let bh = self.menu_buf_h;
        if bw == 0 || bh == 0 {
            return;
        }

        while i < bytes.len() {
            let b0 = bytes[i];
            if i + 1 < bytes.len() && font::is_sjis_lead(b0) && font::is_sjis_trail(bytes[i + 1]) {
                let b1 = bytes[i + 1];
                i += 2;
                if let Some(gi) = font::gaiji_index(b0, b1) {
                    if let Some(ref table) = self.gaiji {
                        let bmp = &table[gi];
                        if bmp.iter().any(|&v| v != 0) {
                            blit_glyph_16(&mut self.menu_buf, bw, bh, cur_x, cur_y, bmp, size, color);
                            cur_x += size;
                            continue;
                        }
                    }
                }
                if self.draw_hankaku {
                    if let Some(ascii) = font::sjis_to_hankaku_ascii(b0, b1) {
                        let glyph = self.font.glyph_half(ascii);
                        blit_glyph_8(&mut self.menu_buf, bw, bh, cur_x, cur_y, glyph, size, color);
                        cur_x += (size / 2).max(1);
                        continue;
                    }
                }
                if let Some(glyph) = self.font.glyph_sjis(b0, b1) {
                    blit_glyph_16(&mut self.menu_buf, bw, bh, cur_x, cur_y, glyph, size, color);
                }
                cur_x += size;
            } else {
                i += 1;
                if !self.draw_hankaku {
                    if let Some(glyph) = self.font.glyph_ank_zenkaku(b0) {
                        blit_glyph_16(&mut self.menu_buf, bw, bh, cur_x, cur_y, glyph, size, color);
                        cur_x += size;
                        continue;
                    }
                }
                let glyph = self.font.glyph_half(b0);
                blit_glyph_8(&mut self.menu_buf, bw, bh, cur_x, cur_y, glyph, size, color);
                cur_x += (size / 2).max(1);
            }
        }
        self.menu.pos_x = cur_x;
    }

    pub fn draw_push(&mut self, index: usize) {
        static PUSH_BITMAP: [u8; 32] = [
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xE0, 0x00,
            0x90, 0x00, 0x99, 0x74, 0xE9, 0x44, 0x89, 0x77,
            0x89, 0x15, 0x87, 0x75, 0x00, 0x00, 0xFF, 0xFF,
        ];
        let wi = index.saturating_sub(1).min(9);
        let x = self.text_w[wi].ex - 16;
        let y = self.text_w[wi].ey - 16;
        let c = self.text.font_color;
        blit_glyph_16(self.front.as_mut_slice(), SCREEN_W, self.fb_height, x, y, &PUSH_BITMAP, 16, c);
        self.invalidate(x, y, 16, 16);
    }

    pub fn clear_text_window(&mut self, index: usize, erase: bool) {
        let wi = index.saturating_sub(1).min(9);
        let (sx, sy, ex, ey, frame) = {
            let w = &self.text_w[wi];
            (w.sx, w.sy, w.ex, w.ey, w.frame)
        };
        if erase {
            if frame && self.fade_level > 0 {
                self.draw_window(sx - 8, sy - 8, ex + 8, ey + 8, true, self.text.frame_color, self.text.back_color);
            } else {
                self.box_fill(0, sx, sy, ex, ey, self.text.back_color);
            }
        }
        self.text.reset_pos(sx, sy + 2);
    }

    pub fn return_text_line(&mut self, index: usize) -> bool {
        let wi = index.saturating_sub(1).min(9);
        self.text.newline();
        self.text.pos_y + self.text.font_size > self.text_w[wi].ey
    }

    pub fn open_text_window(&mut self, index: usize, erase: bool) {
        let wi = index.saturating_sub(1).min(9);
        let (sx, sy, ex, ey, frame, save) = {
            let w = &self.text_w[wi];
            (w.sx, w.sy, w.ex, w.ey, w.frame, w.save)
        };
        let wsx = sx - if frame { 8 } else { 0 };
        let wsy = sy - if frame { 8 } else { 0 };
        let wex = ex + if frame { 8 } else { 0 };
        let wey = ey + if frame { 8 } else { 0 };

        if save {
            self.text_w[wi].screen_save = self.capture_rect(wsx, wsy, wex - wsx + 1, wey - wsy + 1);
        }
        if erase {
            self.draw_window(wsx, wsy, wex, wey, frame, self.text.frame_color, self.text.back_color);
        } else if save {
            if let Some(saved) = self.text_w[wi].window_save.take() {
                self.restore_rect(&saved);
                self.text_w[wi].window_save = Some(saved);
            }
        }
        self.text.reset_pos(sx, sy + self.text.line_space);
    }

    pub fn close_text_window(&mut self, index: usize, update: bool) {
        let wi = index.saturating_sub(1).min(9);
        let (sx, sy, ex, ey, frame, save) = {
            let w = &self.text_w[wi];
            (w.sx, w.sy, w.ex, w.ey, w.frame, w.save)
        };
        let wsx = sx - if frame { 8 } else { 0 };
        let wsy = sy - if frame { 8 } else { 0 };
        let wex = ex + if frame { 8 } else { 0 };
        let wey = ey + if frame { 8 } else { 0 };

        if save {
            self.text_w[wi].window_save = self.capture_rect(wsx, wsy, wex - wsx + 1, wey - wsy + 1);
            if let Some(saved) = self.text_w[wi].screen_save.take() {
                self.restore_rect(&saved);
                self.text_w[wi].screen_save = Some(saved);
            }
        }
        if update {
            self.text.reset_pos(sx, sy + self.text.line_space);
        }
    }

    pub fn clear_menu_window(&mut self, menu_window: usize) {
        let wi = menu_window.saturating_sub(1).min(9);
        let w = (self.menu_w[wi].ex - self.menu_w[wi].sx + 1).max(320) as usize;
        let h = (self.menu_w[wi].ey - self.menu_w[wi].sy + 1).max(260) as usize;
        let target_w = w.min(SCREEN_W);
        let target_h = h.min(self.fb_height);
        let needed = target_w * target_h;
        if self.menu_buf.len() != needed {
            self.menu_buf.resize(needed, self.menu.back_color);
        }
        self.menu_buf_w = target_w;
        self.menu_buf_h = target_h;
        self.menu_buf.fill(self.menu.back_color);
        self.menu.reset_pos(2, 2);
    }

    pub fn open_menu_window(&mut self, index: usize) {
        let wi = index.saturating_sub(1).min(9);
        let (sx, sy, ex, ey_raw, frame, save) = {
            let w = &self.menu_w[wi];
            (w.sx, w.sy, w.ex, w.ey, w.frame, w.save)
        };
        let ey = if self.menu_fix {
            ey_raw
        } else {
            sy + self.menu.pos_y - 3
        };
        let wsx = sx - if frame { 8 } else { 0 };
        let wsy = sy - if frame { 8 } else { 0 };
        let wex = ex + if frame { 8 } else { 0 };
        let wey = ey + if frame { 8 } else { 0 };

        if save {
            self.menu_w[wi].screen_save = self.capture_rect(wsx, wsy, wex - wsx + 1, wey - wsy + 1);
        }
        self.draw_window(wsx, wsy, wex, wey, frame, self.menu.frame_color, self.menu.back_color);
        self.blit_menu_to_front(sx, sy, ex, ey);
        self.box_line(0, sx, sy, ex, sy + self.menu.font_size + 3, self.menu.frame_color);
    }

    pub fn redraw_menu_window(&mut self, index: usize, selected: i32) {
        let wi = index.saturating_sub(1).min(9);
        let (sx, sy, ex, ey_raw) = {
            let w = &self.menu_w[wi];
            (w.sx, w.sy, w.ex, w.ey)
        };
        let ey = if self.menu_fix {
            ey_raw
        } else {
            sy + self.menu.pos_y - 3
        };
        self.blit_menu_to_front(sx, sy, ex, ey);
        let row_h = self.menu.font_size + 4;
        self.box_line(
            0,
            sx,
            sy + row_h * selected,
            ex,
            sy + row_h * (selected + 1) - 1,
            self.menu.frame_color,
        );
    }

    pub fn close_menu_window(&mut self, index: usize) {
        let wi = index.saturating_sub(1).min(9);
        if let Some(saved) = self.menu_w[wi].screen_save.take() {
            self.restore_rect(&saved);
        }
    }

    pub fn get_menu_window_rect(&self, index: usize) -> (i32, i32, i32, i32) {
        let wi = index.saturating_sub(1).min(9);
        let w = &self.menu_w[wi];
        (w.sx, w.sy, w.ex, w.ey)
    }

    fn blit_menu_to_front(&mut self, sx: i32, sy: i32, ex: i32, ey: i32) {
        let w = (ex - sx + 1).max(0) as usize;
        let h = (ey - sy + 1).max(0) as usize;
        if w == 0 || h == 0 || self.menu_buf_w == 0 || self.menu_buf_h == 0 {
            return;
        }
        let copy_w = w.min(self.menu_buf_w);
        let copy_h = h.min(self.menu_buf_h);
        let front = self.front.as_mut_slice();
        for row in 0..copy_h {
            let dy = sy + row as i32;
            if dy < 0 || dy >= self.fb_height as i32 {
                continue;
            }
            let src_off = row * self.menu_buf_w;
            let dst_x0 = sx.max(0) as usize;
            let skip = (dst_x0 as i32 - sx) as usize;
            let take = copy_w
                .saturating_sub(skip)
                .min(SCREEN_W.saturating_sub(dst_x0));
            if take > 0 {
                let d_off = (dy as usize) * SCREEN_W + dst_x0;
                front[d_off..d_off + take].copy_from_slice(&self.menu_buf[src_off + skip..src_off + skip + take]);
            }
        }
        self.invalidate(sx, sy, copy_w as i32, copy_h as i32);
    }

    fn capture_rect(&self, x: i32, y: i32, w: i32, h: i32) -> Option<SavedRect> {
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).clamp(0, SCREEN_W as i32) as usize;
        let y1 = (y + h).clamp(0, self.fb_height as i32) as usize;
        if x0 >= x1 || y0 >= y1 {
            return None;
        }
        let cw = x1 - x0;
        let ch = y1 - y0;
        let mut pixels = PixelStore::alloc_zeroed(cw * ch)?;
        let src = self.front.as_slice();
        let dst = pixels.as_mut_slice();
        for row in 0..ch {
            let s_off = (y0 + row) * SCREEN_W + x0;
            let d_off = row * cw;
            dst[d_off..d_off + cw].copy_from_slice(&src[s_off..s_off + cw]);
        }
        Some(SavedRect {
            x: x0 as i32,
            y: y0 as i32,
            w: cw,
            h: ch,
            pixels,
        })
    }

    fn restore_rect(&mut self, saved: &SavedRect) {
        let src = saved.pixels.as_slice();
        let dst = self.front.as_mut_slice();
        let x0 = saved.x as usize;
        let y0 = saved.y as usize;
        for row in 0..saved.h {
            let s_off = row * saved.w;
            let d_off = (y0 + row) * SCREEN_W + x0;
            dst[d_off..d_off + saved.w].copy_from_slice(&src[s_off..s_off + saved.w]);
        }
        self.invalidate(saved.x, saved.y, saved.w as i32, saved.h as i32);
    }

    /// Preloads dense CG archive disks into an Extended RAM Cartridge while showing progress.
    pub fn preload_cg(&mut self, dir: &DirCache, mode: u8) -> bool {
        let mut arc = core::mem::replace(&mut self.cg_archive, DriArchive::empty());
        let showed = arc.preload_cg_disks(dir, mode, |done, total| self.draw_loading_bar(done, total));
        self.cg_archive = arc;
        showed
    }

    pub fn draw_loading_bar(&mut self, done: usize, total: usize) {
        if total == 0 {
            return;
        }
        if done == 0 {
            self.front.as_mut_slice().fill(0);
            self.invalidate(0, 0, SCREEN_W as i32, self.screen_height as i32);
        }
        let label = b"NOW LOADING...";
        let start_x = ((SCREEN_W - label.len() * 8) / 2) as i32;
        for (i, &ch) in label.iter().enumerate() {
            let glyph = self.font.glyph_half(ch);
            blit_glyph_8(
                self.front.as_mut_slice(),
                SCREEN_W,
                self.fb_height,
                start_x + (i as i32) * 8,
                170,
                glyph,
                16,
                15,
            );
        }
        self.box_line(0, 160, 196, 479, 209, 15);
        let fill_max = 316usize;
        let fill_w = ((done as u64).saturating_mul(fill_max as u64) / (total as u64))
            .min(fill_max as u64) as i32;
        if fill_w > 0 {
            self.box_fill(0, 162, 198, 162 + fill_w - 1, 207, 15);
        }
        self.invalidate(start_x, 170, 480, 44);
        let _ = self.present();
    }

    pub fn clear_loading_screen(&mut self) {
        self.front.as_mut_slice().fill(0);
        self.dirty = Some((0, 0, SCREEN_W, self.screen_height));
        let _ = self.present();
    }

    /// Flushes dirty screen regions and palette updates to VDP2 at VBlank.
    /// Returns `true` if a VBlank sync occurred.
    pub fn present(&mut self) -> bool {
        if self.dirty.is_none() && !self.palette_dirty && self.scroll == self.last_scroll {
            return false;
        }
        vdp::sync(None);

        if self.scroll != self.last_scroll {
            vdp2::set_nbg0_scroll(0, self.scroll.rem_euclid(512) as u16);
            self.last_scroll = self.scroll;
        }

        if self.palette_dirty {
            vdp2::cram_write_palette_rgb888(0, &self.screen_palette);
            self.palette_dirty = false;
        }

        if let Some((x0, y0, x1, y1)) = self.dirty.take() {
            let ax0 = x0 & !3;
            let ax1 = (x1 + 3).min(SCREEN_W) & !3;
            let w = ax1.saturating_sub(ax0);
            let h = y1.saturating_sub(y0);
            if w > 0 && h > 0 {
                let src_off = y0 * SCREEN_W + ax0;
                let src_slice = &self.front.as_slice()[src_off..];
                vdp2::blit_8bpp_rect_1024(ax0, self.y_offset + y0, w, h, src_slice, SCREEN_W);
            }
        }
        true
    }
}

fn load_gaiji(dir: &DirCache) -> Option<Box<[[u8; 32]; 188]>> {
    let entry = dir.find("GAIJI.DAT")?;
    let size = entry.size as usize;
    if size < 34 || size > 64 * 1024 {
        return None;
    }
    let mut raw = Vec::new();
    if raw.try_reserve_exact(size).is_err() {
        return None;
    }
    raw.resize(size, 0);
    audio::before_cd_data_read();
    let got = cdfs::read_range(&entry, 0, &mut raw).ok();
    audio::after_cd_data_read();
    if got != Some(size) {
        return None;
    }
    let mut vec_table = Vec::new();
    if vec_table.try_reserve_exact(188).is_err() {
        return None;
    }
    vec_table.resize(188, [0u8; 32]);
    let mut p = 0usize;
    while p + 34 <= size {
        let cell = raw[p];
        let row = raw[p + 1];
        if (0x76..=0x77).contains(&row) && (0x21..=0x7E).contains(&cell) {
            let idx = ((row - 0x76) as usize) * 94 + ((cell - 0x21) as usize);
            vec_table[idx].copy_from_slice(&raw[p + 2..p + 34]);
        }
        p += 34;
    }
    vec_table.into_boxed_slice().try_into().ok()
}

fn init_default_palette(pal: &mut [[u8; 3]; 256], sys_ver: u8) {
    let base16: [[u8; 3]; 16] = [
        [0x00, 0x00, 0x00],
        [0x00, 0x00, 0xAA],
        [0xAA, 0x00, 0x00],
        [0xAA, 0x00, 0xAA],
        [0x00, 0xAA, 0x00],
        [0x00, 0xAA, 0xAA],
        [0xAA, 0xAA, 0x00],
        [0xDD, 0xDD, 0xDD],
        [0x77, 0x77, 0x77],
        [0x00, 0x00, 0xFF],
        [0xFF, 0x00, 0x00],
        [0xFF, 0x00, 0xFF],
        [0x00, 0xFF, 0x00],
        [0x00, 0xFF, 0xFF],
        [0xFF, 0xFF, 0x00],
        [0xFF, 0xFF, 0xFF],
    ];
    pal[..16].copy_from_slice(&base16);
    if sys_ver == 1 || sys_ver == 2 {
        let sys1_hi: [[u8; 3]; 15] = [
            [0x00, 0x00, 0x00],
            [0x00, 0x00, 0xFF],
            [0xFF, 0x00, 0x00],
            [0xFF, 0x00, 0xFF],
            [0x00, 0xFF, 0x00],
            [0x00, 0xFF, 0xFF],
            [0xFF, 0xFF, 0x00],
            [0xFF, 0xFF, 0xFF],
            [0x00, 0x00, 0x00],
            [0x00, 0x00, 0xFF],
            [0xFF, 0x00, 0x00],
            [0xFF, 0x00, 0xFF],
            [0x00, 0xFF, 0x00],
            [0x00, 0xFF, 0xFF],
            [0xFF, 0xFF, 0x00],
        ];
        pal[0x10..0x1F].copy_from_slice(&sys1_hi);
    }
    for bank in 1..=15usize {
        pal[bank * 16 + 0x0F] = [0xFF, 0xFF, 0xFF];
    }
}

fn init_windows(ags: &mut Ags, cfg: &GameConfig) {
    for i in 0..10usize {
        if cfg.is_game("bunkasai") {
            ags.text_w[i].reset(24, 304, 616, 384, false, false);
            ags.menu_w[i].reset(440, 18, 620, 178, true, true);
        } else if cfg.is_game("crescent") {
            ags.text_w[i].reset(24, 288, 616, 378, false, false);
            ags.menu_w[i].reset(464, 50, 623, 240, true, true);
        } else if cfg.is_rance2() {
            ags.text_w[i].reset(8, 285, 502, 396, false, false);
            ags.menu_w[i].reset(431, 19, 624, 181, false, true);
        } else if cfg.is_system1_dps() {
            ags.text_w[i].reset(48, 288, 594, 393, false, false);
            ags.menu_w[i].reset(48, 288, 594, 393, false, true);
        } else if cfg.is_game("fukei") {
            ags.text_w[i].reset(44, 282, 593, 396, false, false);
            ags.menu_w[i].reset(460, 14, 635, 214, false, true);
        } else if cfg.is_game("intruder") {
            ags.text_w[i].reset(8, 280, 629, 393, false, false);
            ags.menu_w[i].reset(448, 136, 623, 340, true, true);
        } else if cfg.is_game("tengu") {
            ags.text_w[i].reset(44, 282, 593, 396, false, false);
            ags.menu_w[i].reset(452, 14, 627, 214, false, true);
        } else if cfg.is_game("toushin_hint") {
            ags.text_w[i].reset(8, 311, 623, 391, false, false);
            ags.menu_w[i].reset(452, 14, 627, 214, true, true);
        } else if cfg.is_little_vampire() {
            ags.text_w[i].reset(8, 255, 615, 383, false, false);
            let mey = if cfg.english { 234 } else { 224 };
            ags.menu_w[i].reset(448, 11, 615, mey, false, true);
        } else if cfg.is_game("yakata") {
            ags.text_w[i].reset(48, 288, 594, 393, false, false);
            ags.menu_w[i].reset(452, 14, 627, 214, false, true);
        } else if cfg.is_game("dalk_hint") {
            ags.text_w[i].reset(24, 308, 376, 386, false, false);
            ags.menu_w[i].reset(404, 28, 604, 244, true, true);
        } else if cfg.is_game("rance3_hint") {
            ags.text_w[i].reset(104, 304, 615, 383, false, false);
            ags.menu_w[i].reset(464, 24, 623, 200, true, true);
        } else if cfg.is_game("yakata2") {
            ags.text_w[i].reset(104, 304, 620, 382, false, false);
            ags.menu_w[i].reset(420, 28, 620, 244, true, true);
        } else if cfg.is_gakuen_senki() {
            ags.text_w[i].reset(8, 260, 505, 384, false, false);
            if i == 1 {
                ags.menu_w[i].reset(128, 32, 337, 178, true, true);
            } else {
                ags.menu_w[i].reset(288, 30, 433, 210, true, true);
            }
        } else if cfg.is_game("gakuen_king") {
            match i {
                1 => ags.text_w[i].reset(48, 310, 591, 391, false, false),
                2 => ags.text_w[i].reset(0, 0, 639, 391, false, false),
                3 => ags.text_w[i].reset(24, 310, 183, 391, false, false),
                4 => ags.text_w[i].reset(464, 310, 623, 391, false, false),
                _ => ags.text_w[i].reset(112, 310, 623, 391, false, false),
            }
            match i {
                1 => ags.menu_w[i].reset(32, 16, 191, 216, true, true),
                2 => ags.menu_w[i].reset(448, 16, 607, 216, true, true),
                3 => ags.menu_w[i].reset(32, 223, 191, 383, true, true),
                4 => ags.menu_w[i].reset(448, 223, 607, 383, true, true),
                _ => ags.menu_w[i].reset(416, 24, 591, 248, true, true),
            }
        } else {
            ags.text_w[i].reset(8, 311, 623, 391, true, false);
            ags.menu_w[i].reset(464, 80, 623, 240, true, true);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_glyph_16(
    dst: &mut [u8],
    dst_w: usize,
    dst_h: usize,
    x: i32,
    y: i32,
    glyph: &[u8],
    size: i32,
    color: u8,
) {
    let out_s = size.max(1) as usize;
    if out_s == 16 {
        for row in 0..16usize {
            let py = y + row as i32;
            if py < 0 || py >= dst_h as i32 {
                continue;
            }
            let bits = ((glyph[row * 2] as u16) << 8) | (glyph[row * 2 + 1] as u16);
            if bits == 0 {
                continue;
            }
            let r_off = (py as usize) * dst_w;
            for col in 0..16usize {
                if (bits & (0x8000 >> col)) != 0 {
                    let px = x + col as i32;
                    if px >= 0 && px < dst_w as i32 {
                        dst[r_off + px as usize] = color;
                    }
                }
            }
        }
        return;
    }

    // Nearest-neighbor scaling for 24/32/48/64pt matching PC ags_text.cpp::draw_pc98_glyph.
    for dy in 0..out_s {
        let py = y + dy as i32;
        if py < 0 || py >= dst_h as i32 {
            continue;
        }
        let sy = (dy * 16) / out_s;
        let bits = ((glyph[sy * 2] as u16) << 8) | (glyph[sy * 2 + 1] as u16);
        if bits == 0 {
            continue;
        }
        let r_off = (py as usize) * dst_w;
        for dx in 0..out_s {
            let sx = (dx * 16) / out_s;
            if (bits & (0x8000 >> sx)) != 0 {
                let px = x + dx as i32;
                if px >= 0 && px < dst_w as i32 {
                    dst[r_off + px as usize] = color;
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_glyph_8(
    dst: &mut [u8],
    dst_w: usize,
    dst_h: usize,
    x: i32,
    y: i32,
    glyph: &[u8],
    size: i32,
    color: u8,
) {
    let out_h = size.max(1) as usize;
    let out_w = (out_h / 2).max(1);
    if out_h == 16 && out_w == 8 {
        for row in 0..16usize {
            let py = y + row as i32;
            if py < 0 || py >= dst_h as i32 {
                continue;
            }
            let bits = glyph[row];
            if bits == 0 {
                continue;
            }
            let r_off = (py as usize) * dst_w;
            for col in 0..8usize {
                if (bits & (0x80 >> col)) != 0 {
                    let px = x + col as i32;
                    if px >= 0 && px < dst_w as i32 {
                        dst[r_off + px as usize] = color;
                    }
                }
            }
        }
        return;
    }

    for dy in 0..out_h {
        let py = y + dy as i32;
        if py < 0 || py >= dst_h as i32 {
            continue;
        }
        let sy = (dy * 16) / out_h;
        let bits = glyph[sy];
        if bits == 0 {
            continue;
        }
        let r_off = (py as usize) * dst_w;
        for dx in 0..out_w {
            let sx = (dx * 8) / out_w;
            if (bits & (0x80 >> sx)) != 0 {
                let px = x + dx as i32;
                if px >= 0 && px < dst_w as i32 {
                    dst[r_off + px as usize] = color;
                }
            }
        }
    }
}
