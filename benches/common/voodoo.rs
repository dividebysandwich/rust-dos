//! A Voodoo2 set up as Glide sets it up, for the benchmarks of its
//! drawing: what `benches/video.rs` times and `benches/icount.rs` counts.
//!
//! `lfb_frame` is a frame of Streets of SimCity's kind (#2932): pixels
//! written through the linear frame buffer with the pixel pipeline on,
//! between the triangles, as the game draws its sprites over the 3D
//! scene. Each of the 64 triangles is followed by a run of 64 dwords (128
//! pixels) across it, and the frame ends with the wait for all of it.

use rust_dos::voodoo::regs::*;
use rust_dos::voodoo::{Board, Now, Voodoo};

/// The raster threads beside the caller's, as many as a 4-core host has.
pub const WORKERS: usize = 3;

/// Register `reg` written with `data`.
pub fn write(v: &mut Voodoo, reg: usize, data: u32) {
    v.write((reg * 4) as u32, data, u32::MAX, Now::default());
}

/// A 640x480 card with double buffering, as initialized by Glide, with
/// `workers` raster threads and with the OpenGL renderer's recording if
/// `mirror`.
pub fn card(workers: usize, mirror: bool) -> Voodoo {
    let mut v = Voodoo::with_workers(Board::Max, workers);
    v.config_write(0x40, 1);
    write(&mut v, FBI_INIT1, 10 << 4);
    write(&mut v, FBI_INIT2, 150 << 11);
    write(&mut v, FBI_INIT3, 0);
    // The size only takes with the sync registers set.
    write(&mut v, BACK_PORCH, 2 << 16 | 40);
    write(&mut v, H_SYNC, ((800 - 96 - 2) << 16) | (96 - 1));
    write(&mut v, V_SYNC, (525 - 2) << 16 | 2);
    write(&mut v, VIDEO_DIMENSIONS, 479 << 16 | 639);
    v.config_write(0xC0, 0);
    write(&mut v, FBI_INIT0, 1);
    v.config_write(0x40, 0);
    write(&mut v, CLIP_LEFT_RIGHT, 640);
    write(&mut v, CLIP_LOW_Y_HIGH_Y, 480);
    write(&mut v, FBZ_MODE, 1 << 9 | 1);
    write(&mut v, FBZ_COLOR_PATH, 0);
    write(&mut v, START_R, 180 << 12);
    write(&mut v, START_G, 90 << 12);
    write(&mut v, START_B, 40 << 12);
    write(&mut v, START_A, 255 << 12);
    v.set_mirror(mirror);
    v.set_software_picture(false);
    v.take_mirror();
    v
}

/// Triangle `i` of 64 in an 8 by 8 grid, each in a box of 72 by 52
/// pixels, drawn with the colour the card has.
pub fn triangle(v: &mut Voodoo, i: u32) {
    let (x, y) = ((i % 8) * 72, (i / 8) * 52);
    for (reg, value) in [
        (VERTEX_AX, x),
        (VERTEX_AY, y),
        (VERTEX_BX, x + 64),
        (VERTEX_BY, y),
        (VERTEX_CX, x),
        (VERTEX_CY, y + 48),
    ] {
        write(v, reg, value * 16);
    }
    write(v, TRIANGLE_CMD, 0);
}

/// `card` with frame buffer writes going through the pixel pipeline, as
/// 16-bit colours (lfbMode format 0) into the front buffer, which the
/// triangles draw into too.
pub fn lfb_card(workers: usize) -> Voodoo {
    let mut v = card(workers, false);
    write(&mut v, LFB_MODE, 1 << 8);
    v
}

/// A frame of `lfb_frame`'s kind: cleared, then each triangle and a run
/// of frame buffer writes across it, 8 rows down from its top, and the
/// wait for it all.
pub fn lfb_frame(v: &mut Voodoo, colour: u32) {
    write(v, COLOR1, 0);
    write(v, FASTFILL_CMD, 0);
    for i in 0..64 {
        triangle(v, i);
        let (x, y) = ((i % 8) * 72, (i / 8) * 52 + 8);
        // A Voodoo2's rows are 1024 pixels apart, two to a dword.
        let first = y << 9 | x >> 1;
        v.lfb_write_run(first, (0..64).map(|k| colour ^ k));
    }
    v.flush();
}
