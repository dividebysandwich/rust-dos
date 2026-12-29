//! What a scripted run waits on in the guest: the picture's hash, its
//! text, and its video mode. The debug server's input waits
//! (`wait_frame`, `wait_text`, `wait_mode`), its `/api/frame/hash`, the
//! game suite's shots and a game profile's `(WAITMODECHANGE)` read them
//! here, so that a value one of them shows is the value another waits on.

use crate::bus::Bus;
use crate::video::{self, Frame, VideoMode};
use sha2::{Digest, Sha256};

/// The video mode and the picture's size: a change of either is a mode
/// change.
pub type Mode = (VideoMode, (u32, u32));

pub fn mode(bus: &Bus) -> Mode {
    (bus.video_mode, video::frame_size(bus))
}

/// The picture's hash: SHA-256 over its width and height (little-endian
/// u32) and the red, green and blue of each pixel, row by row, of which
/// the first 12 bytes in lower-case hex. The picture is the one
/// `/api/screenshot` gives (but see `frame` for a 3dfx card under
/// OpenGL), at the mode's own size (640x400 for text modes and mode
/// 13h), before the window scales it or a shader filters it, so the hash
/// is the same on every host.
pub fn hash_frame(frame: &Frame) -> String {
    let mut h = Sha256::new();
    h.update(frame.width.to_le_bytes());
    h.update(frame.height.to_le_bytes());
    for pixel in frame.rgba.as_chunks::<4>().0 {
        h.update(&pixel[..3]);
    }
    h.finalize()[..12]
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect()
}

/// The picture the machine shows now, drawn whole, with blinking
/// characters in their visible phase: the window sets the blink's phase
/// at its own frames, which would make a text screen's hash depend on
/// when the host drew. The text and mouse cursors aren't in it; they are
/// drawn over the picture by the window. A 3dfx card's picture is the
/// one it shows from its memory, as the window's screenshot's is, also
/// when the OpenGL renderer draws it (`Voodoo::render_shown`):
/// `/api/screenshot` then gives what OpenGL drew, read back, which can
/// differ from it.
pub fn frame(bus: &mut Bus) -> Frame {
    let (width, height) = video::frame_size(bus);
    let mut frame = Frame::new(width, height);
    if let Some(v) = &mut bus.voodoo
        && v.output()
    {
        v.render_shown(&mut frame.rgba, width as usize);
        return frame;
    }
    // What a ToadForce's host renderer drew of the picture, back in the
    // card memory it is drawn from.
    bus.toadforce_show();
    let blink = bus.vga.blink_on();
    // A redraw for the hash is no frame of the program's.
    let drawn = bus.vga.drawn;
    bus.vga.set_blink(true);
    bus.vga.mark_dirty_full();
    video::render_screen(&mut frame, bus);
    if bus.sync_film().is_some() {
        video::film::draw(&mut frame, bus);
    }
    bus.vga.set_blink(blink);
    bus.vga.mark_dirty_full();
    bus.vga.drawn = drawn;
    frame
}

/// The hash of `frame(bus)`, with the picture's size.
pub fn frame_hash(bus: &mut Bus) -> (String, (u32, u32)) {
    let frame = frame(bus);
    (hash_frame(&frame), (frame.width, frame.height))
}

/// Whether the text screen shows `text`: in row `row` (from 0) if one is
/// given, else in any row. Rows are compared without their trailing
/// spaces, in Unicode as code page 437 shows them. False in graphics
/// modes.
pub fn screen_has_text(bus: &Bus, text: &str, row: Option<usize>) -> bool {
    let Some(lines) = video::text::screen_lines(bus) else {
        return false;
    };
    match row {
        Some(row) => lines.get(row).is_some_and(|line| line.contains(text)),
        None => lines.iter().any(|line| line.contains(text)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::Cpu;

    #[test]
    fn a_text_screen_hashes_the_same_whatever_the_blink_phase() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.load_shell();
        // A blinking character: attribute bit 7 with blinking on.
        let at = 0xB8000;
        cpu.bus.write_8(at, b'X');
        cpu.bus.write_8(at + 1, 0x87);
        cpu.bus.vga.set_blink(false);
        let off = frame_hash(&mut cpu.bus);
        cpu.bus.vga.set_blink(true);
        let on = frame_hash(&mut cpu.bus);
        assert_eq!(off, on);
        cpu.bus.vga.set_blink(false);
        frame_hash(&mut cpu.bus);
        assert!(!cpu.bus.vga.blink_on(), "the window's phase is kept");
        assert_eq!(on.1, (640, 400));
        assert_eq!(on.0.len(), 24);
    }
}
