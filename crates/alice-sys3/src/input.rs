//! Sega Saturn controller + Shuttle Mouse mapped to AliceSoft System 3 input codes.
//!
//! System 3 bitmask:
//! - `0x01`: UP
//! - `0x02`: DOWN
//! - `0x04`: LEFT
//! - `0x08`: RIGHT
//! - `0x10`: CONFIRM (A / C / Start / Mouse Left)
//! - `0x20`: CANCEL  (B / Mouse Right)
//! - `0x40`: TAB     (X / Y / L)
//! - `0x80`: SKIP    (Z / R)

use yaul::smpc::pad::PadButtons;
use yaul::smpc::peripheral::Peripheral;
use yaul::{smpc, vdp};

pub const KEY_UP: u8 = 0x01;
pub const KEY_DOWN: u8 = 0x02;
pub const KEY_LEFT: u8 = 0x04;
pub const KEY_RIGHT: u8 = 0x08;
pub const KEY_CONFIRM: u8 = 0x10;
pub const KEY_CANCEL: u8 = 0x20;
pub const KEY_TAB: u8 = 0x40;
pub const KEY_SKIP: u8 = 0x80;

pub struct InputState {
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub has_mouse: bool,
    pub mouse_moved: bool,
    pub mouse_buttons: u8,
    pub last_keys: u8,
}

impl InputState {
    pub const fn new() -> Self {
        Self {
            cursor_x: 320,
            cursor_y: 200,
            has_mouse: false,
            mouse_moved: false,
            mouse_buttons: 0,
            last_keys: 0,
        }
    }

    /// Reads current SMPC pad/mouse state and updates cursor + key bitmask.
    pub fn poll(&mut self, max_h: i32) -> u8 {
        let mut keys = 0u8;
        self.mouse_moved = false;
        self.has_mouse = false;
        self.mouse_buttons = 0;

        let pad = smpc::pad(0);
        if pad.connected {
            let h = pad.held;
            if h.contains(PadButtons::UP) {
                keys |= KEY_UP;
            }
            if h.contains(PadButtons::DOWN) {
                keys |= KEY_DOWN;
            }
            if h.contains(PadButtons::LEFT) {
                keys |= KEY_LEFT;
            }
            if h.contains(PadButtons::RIGHT) {
                keys |= KEY_RIGHT;
            }
            if h.contains(PadButtons::A) || h.contains(PadButtons::C) || h.contains(PadButtons::START) {
                keys |= KEY_CONFIRM;
            }
            if h.contains(PadButtons::B) {
                keys |= KEY_CANCEL;
            }
            if h.contains(PadButtons::X) || h.contains(PadButtons::Y) || h.contains(PadButtons::L) {
                keys |= KEY_TAB;
            }
            if h.contains(PadButtons::Z) || h.contains(PadButtons::R) {
                keys |= KEY_SKIP;
            }
        }

        // Check both ports for Saturn Shuttle Mouse.
        for port in 0..2 {
            let info = smpc::port(port);
            for i in 0..info.count {
                if let Peripheral::Mouse(m) = info.devices[i] {
                    self.has_mouse = true;
                    self.mouse_buttons = m.buttons;
                    if m.dx != 0 || m.dy != 0 {
                        self.cursor_x = (self.cursor_x + (m.dx as i32) * 2).clamp(0, 639);
                        self.cursor_y = (self.cursor_y - (m.dy as i32) * 2).clamp(0, max_h - 1);
                        self.mouse_moved = true;
                    }
                    if m.left() {
                        keys |= KEY_CONFIRM;
                    }
                    if m.right() {
                        keys |= KEY_CANCEL;
                    }
                }
            }
        }

        self.last_keys = keys;
        keys
    }

    pub fn set_cursor(&mut self, x: i32, y: i32, max_h: i32) {
        self.cursor_x = x.clamp(0, 639);
        self.cursor_y = y.clamp(0, max_h - 1);
    }

    /// Waits for `frames` VBlank frames (used for delays/animations).
    pub fn sleep_frames(&mut self, frames: u32) {
        for _ in 0..frames {
            vdp::sync(None);
        }
    }

    /// Waits until all keys in `mask` are released, pumping VBlank each frame.
    pub fn wait_key_release(&mut self, mask: u8, max_h: i32) {
        loop {
            vdp::sync(None);
            let k = self.poll(max_h);
            if (k & mask) == 0 {
                break;
            }
        }
    }
}
