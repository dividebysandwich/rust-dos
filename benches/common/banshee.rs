//! The Voodoo 3's desktop drawn into the picture the display shows: what
//! `benches/video.rs` times and `benches/icount.rs` counts.

use rust_dos::voodoo::banshee::{
    Banshee, Kind, MEMORY, VGA_INIT0, VGAINIT0_EXTENDED_SHIFT_OUT, VID_DESKTOP_OVERLAY_STRIDE,
    VID_DESKTOP_START_ADDR, VID_PROC_CFG, VIDPROC_ENABLE,
};
use rust_dos::voodoo::mem::Vram;

/// The desktop's size: Age of Empires II's 800x600.
pub const WIDTH: usize = 800;
pub const HEIGHT: usize = 600;

/// A card showing an 800x600 desktop of `bytes` bytes a pixel (1, 2 or
/// 4) through its colour lookup table, its memory filled with noise (no
/// two rows alike), and the RGBA8 picture to draw it into.
pub fn desktop(bytes: u32) -> (Banshee, Vram, Vec<u8>) {
    let mut b = Banshee::new(Kind::Voodoo3);
    // 100 character clocks of 8 pixels by 600 lines (CRTC 01h, 12h and
    // the overflow's bit 9).
    b.crtc[0x01] = (WIDTH / 8 - 1) as u8;
    b.crtc[0x12] = ((HEIGHT - 1) & 0xFF) as u8;
    b.crtc[0x07] = (((HEIGHT - 1) >> 8 & 1) << 1 | ((HEIGHT - 1) >> 9 & 1) << 6) as u8;
    b.ext_write(VGA_INIT0, VGAINIT0_EXTENDED_SHIFT_OUT);
    let format = match bytes {
        1 => 0,
        2 => 1,
        _ => 3,
    };
    b.ext_write(VID_PROC_CFG, VIDPROC_ENABLE | format << 18);
    b.ext_write(VID_DESKTOP_START_ADDR, 0);
    b.ext_write(VID_DESKTOP_OVERLAY_STRIDE, WIDTH as u32 * bytes);
    let mut seed = 0x2545_F491u32;
    for (i, entry) in b.clut.iter_mut().enumerate() {
        *entry = (i as u32).wrapping_mul(0x9E37_79B9) & 0xFF_FFFF;
    }
    let ram = Vram::new(MEMORY);
    for i in 0..WIDTH * HEIGHT * bytes as usize {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        ram.set_byte(i, seed as u8);
    }
    (b, ram, vec![0; WIDTH * HEIGHT * 4])
}

/// One frame of the display: the whole desktop drawn into the picture.
pub fn render(card: &mut (Banshee, Vram, Vec<u8>)) {
    let (b, ram, out) = card;
    b.render(ram, out, WIDTH);
}
