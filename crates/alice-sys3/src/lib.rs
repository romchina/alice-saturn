#![no_std]
//! General-purpose AliceSoft System 1-3 engine for Sega Saturn (640x448i / 640x480i 8bpp RGB888).

extern crate alloc;

pub mod ags;
pub mod audio;
pub mod cg;
pub mod config;
pub mod dri;
pub mod font;
pub mod input;
pub mod save;
pub mod scenario;
pub mod vm;

use crate::config::GameConfig;
use crate::vm::Vm;
use yaul::fs::cdfs::{self, DirCache};
use yaul::vdp2::{self, Resolution};
use yaul::{cd, scsp};

fn fatal_screen(r: u8, g: u8, b: u8) -> ! {
    vdp2::cram_write_rgb888(0, r, g, b);
    vdp2::clear_hires_8bpp(0);
    loop {
        yaul::vdp::sync(None);
    }
}

/// Boots the Saturn hardware in 640x448i Hi-Res 8bpp mode, loads `ALICE.CFG`,
/// `FONT16.BIN`, the scenario archive, and runs the AliceSoft VM loop forever.
pub fn run() -> ! {
    yaul::init(Resolution::Res640x448i);
    let _ = yaul::mm::extram::init();
    scsp::init();
    scsp::set_cdda_volume(7, 7, 0x0F, 0x1F);

    if cd::init().is_err() {
        fatal_screen(220, 40, 0);
    }

    let dir = match DirCache::load_root() {
        Ok(d) => d,
        Err(_) => fatal_screen(220, 100, 0),
    };

    let cfg = match dir.find("ALICE.CFG").and_then(|e| cdfs::read_entry(&e).ok()) {
        Some(bytes) => GameConfig::parse(&bytes),
        None => GameConfig::default_config(),
    };

    audio::init(&cfg);

    let font_entry = match dir.find("FONT16.BIN") {
        Some(e) => e,
        None => fatal_screen(0, 80, 220),
    };
    let font = match font::BitmapFont::load_from_cd(&font_entry) {
        Some(f) => f,
        None => fatal_screen(0, 160, 220),
    };

    let mut vm = match Vm::new(dir, cfg, font) {
        Some(v) => v,
        None => fatal_screen(180, 0, 180),
    };

    vm.run_forever();
}
