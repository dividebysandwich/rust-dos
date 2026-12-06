//! A sprite written into a Voodoo3's linear frame buffer through the
//! pixel pipeline, a row at a time as a string move writes it: what
//! `benches/icount.rs` counts. Streets of SimCity draws its dashboard
//! this way between its triangles.

use rust_dos::voodoo::banshee::render3d::{COL_BUFFER_ADDR, COL_BUFFER_STRIDE};
use rust_dos::voodoo::banshee::{
    LFB_MEMORY_CONFIG, VGA_INIT0, VGAINIT0_EXTENDED_SHIFT_OUT, VID_DESKTOP_OVERLAY_STRIDE,
    VID_PROC_CFG, VIDPROC_ENABLE,
};
use rust_dos::voodoo::regs::{CHROMA_KEY, CLIP_LEFT_RIGHT, CLIP_LOW_Y_HIGH_Y, FBZ_MODE, LFB_MODE};
use rust_dos::voodoo::{Board, Now, Voodoo};
use std::hint::black_box;

/// The sprite: 160 by 64 pixels, its top left corner at (240, 400).
const WIDTH: u32 = 160;
const HEIGHT: u32 = 64;
const LEFT: u32 = 240;
const TOP: u32 = 400;

/// A Voodoo3 showing a 640x480 desktop of 16-bit pixels that its 3D
/// engine draws into, its linear frame buffer taking 5-6-5 pixels
/// through the pixel pipeline, clipped to the screen and keyed on black.
/// With `recorded` the card records its drawing for an OpenGL renderer.
/// And the sprite's rows, every fifth pixel black.
pub fn sprite(recorded: bool) -> (Voodoo, Vec<Vec<u32>>) {
    let mut v = Voodoo::with_workers(Board::Voodoo3, 0);
    let now = Now::default();
    v.write(VGA_INIT0, VGAINIT0_EXTENDED_SHIFT_OUT, u32::MAX, now);
    v.write(VID_PROC_CFG, VIDPROC_ENABLE | 1 << 18, u32::MAX, now);
    v.write(VID_DESKTOP_OVERLAY_STRIDE, 1280, u32::MAX, now);
    v.write(LFB_MEMORY_CONFIG, 0x1FFF, u32::MAX, now);
    let b = v.banshee.as_mut().unwrap();
    // 80 character clocks of 8 pixels by 480 lines (CRTC 01h, 12h and
    // bit 8 of the line count in the overflow).
    b.crtc[0x01] = (640 / 8 - 1) as u8;
    b.crtc[0x12] = (479 & 0xFF) as u8;
    b.crtc[0x07] = 1 << 1;
    let reg3d = |v: &mut Voodoo, regnum: usize, data: u32| {
        v.write(0x20_0000 + 4 * regnum as u32, data, u32::MAX, now);
    };
    reg3d(&mut v, COL_BUFFER_ADDR, 0);
    reg3d(&mut v, COL_BUFFER_STRIDE, 1280);
    reg3d(&mut v, CLIP_LEFT_RIGHT, 640);
    reg3d(&mut v, CLIP_LOW_Y_HIGH_Y, 480);
    reg3d(&mut v, CHROMA_KEY, 0);
    reg3d(&mut v, FBZ_MODE, 1 | 1 << 1 | 1 << 9);
    reg3d(&mut v, LFB_MODE, 1 << 8);
    if recorded {
        v.set_mirror(true);
        v.set_software_picture(false);
    }
    let mut seed = 0x2545_F491u32;
    let mut pixel = |i: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        if i % 5 == 0 {
            0
        } else {
            (seed as u16 | 0x0821) as u32
        }
    };
    let rows = (0..HEIGHT)
        .map(|_| {
            (0..WIDTH / 2)
                .map(|i| pixel(2 * i) | pixel(2 * i + 1) << 16)
                .collect()
        })
        .collect();
    // Once before the count: the recording's layout, and the memory's
    // pages touched.
    let mut card = (v, rows);
    draw(&mut card);
    black_box(card.0.take_mirror());
    card
}

/// The sprite's rows written, each in one string move, and the recording
/// taken as the display takes it each frame.
pub fn draw(card: &mut (Voodoo, Vec<Vec<u32>>)) {
    let (v, rows) = card;
    for (y, row) in (TOP..).zip(rows.iter()) {
        v.lfb_write_run(y * 1024 + LEFT / 2, row.iter().copied());
    }
    black_box(v.take_mirror());
}
