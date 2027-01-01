//! AliceSoft CG format decoders (PMS8, VSP, GL3, GM3).

pub mod gl3;
pub mod pms;
pub mod vsp;
pub mod vsp2l;

#[inline(always)]
pub(crate) fn le16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

/// Decoded image bounds returned by CG loaders so AGS can track dirty rectangles.
#[derive(Copy, Clone, Debug, Default)]
pub struct CgRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
