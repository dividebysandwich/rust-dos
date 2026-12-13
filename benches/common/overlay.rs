//! What the window draws over a 3D card's 640x480 picture, for the
//! composite benchmarks (`render/composite`) and the instruction count
//! of the band of rows it finds (`render::overlay::band`).

use rust_dos::video::Frame;

pub const WIDTH: u32 = 640;
pub const HEIGHT: u32 = 480;

/// What is drawn over the picture: its name, its first row and its
/// rows. A message's line, and the settings window.
pub const OVER: [(&str, u32, u32); 3] = [("none", 0, 0), ("message", 440, 24), ("window", 60, 360)];

/// The picture under (`base`) and the screen with `rows` rows from
/// `top` changed over it, in a box inset 40 pixels from each side.
pub fn frames(top: u32, rows: u32) -> (Frame, Frame) {
    let mut base = Frame::new(WIDTH, HEIGHT);
    for (i, px) in base.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let v = (i as u32).wrapping_mul(40503);
        *px = [v as u8, (v >> 8) as u8, (v >> 16) as u8, 0xFF];
    }
    let mut screen = base.clone();
    for y in top..top + rows {
        for x in 40..WIDTH - 40 {
            let at = ((y * WIDTH + x) * 4) as usize;
            screen.rgba[at..at + 4].copy_from_slice(&[0x20, 0x30, 0x40, 0xFF]);
        }
    }
    (screen, base)
}

/// The frames of `OVER`'s case `name`, and the room for the band's
/// pixels.
pub fn case(name: &str) -> (Frame, Frame, Vec<u8>) {
    let (_, top, rows) = OVER.into_iter().find(|c| c.0 == name).unwrap();
    let (screen, base) = frames(top, rows);
    (screen, base, Vec::new())
}

/// The band of `case`'s frames, as a card finds it for each picture,
/// among all the rows: those the display passes it while a message or
/// the settings window shows.
pub fn band(case: &mut (Frame, Frame, Vec<u8>)) -> Option<(u32, u32)> {
    let (screen, base, pixels) = case;
    rust_dos::render::overlay::band(screen, base, (WIDTH, HEIGHT), 0..HEIGHT as usize, pixels)
}
