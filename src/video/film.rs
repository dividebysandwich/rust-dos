//! The ReelMagic card's film over the VGA's picture. The card takes the
//! VGA's pixels from the feature connector, as palette indices, and puts
//! the film in place of those its keys let through
//! (`rust_dos_reelmagic::keys`). Here that is done on the picture as it is
//! composed for the screen; the machine's own picture stays as it was.

use super::{Frame, VideoMode, planar_base_offset, planar_row, vbe_start};
use crate::bus::Bus;
use rust_dos_reelmagic::driver::View;
use rust_dos_reelmagic::keys::Keys;

/// A film as it shows: its picture, cut out, and where it goes.
pub struct Shown {
    serial: (u8, u64),
    source: (u32, u32, u32, u32),
    /// The cut-out's pixels, row by row.
    pixels: Vec<[u8; 3]>,
    keys: Keys,
    /// In the mode's pixels; a size of 0 is the whole screen.
    place: (u32, u32),
    size: (u32, u32),
}

/// Take over what `view` shows now.
pub(crate) fn update(shown: &mut Option<Shown>, view: Option<View>) {
    let Some(view) = view else {
        *shown = None;
        return;
    };
    let known = shown
        .take()
        .filter(|s| (s.serial, s.source) == (view.serial, view.source));
    let pixels = known.map_or_else(
        || {
            let (x, y, w, h) = view.source;
            let rows = view.picture.rgb.chunks_exact(view.picture.width);
            rows.skip(y as usize)
                .take(h as usize)
                .flat_map(|row| &row[x as usize..(x + w) as usize])
                .copied()
                .collect()
        },
        |known| known.pixels,
    );
    *shown = Some(Shown {
        serial: view.serial,
        source: view.source,
        pixels,
        keys: view.keys,
        place: view.place,
        size: view.size,
    });
}

/// The mode's width and height in pixels, and the canvas pixels each takes
/// up in a VESA mode, which doesn't fill the canvas otherwise.
fn mode_size(frame: &Frame, bus: &Bus) -> ((usize, usize), (usize, usize)) {
    let canvas = (frame.width as usize, frame.height as usize);
    match (bus.video_mode, bus.vbe.mode) {
        (VideoMode::Vesa, Some(mode)) => {
            let size = (mode.width as usize, mode.height as usize);
            let scale = bus.vbe.scale() as usize;
            (size, (size.0 * scale, size.1 * scale))
        }
        (mode, _) if mode.is_planar() || mode == VideoMode::Graphics320x200 => {
            (bus.vga.graphics_size(), canvas)
        }
        (VideoMode::Cga320x200Color | VideoMode::Cga320x200, _) => ((320, 200), canvas),
        (VideoMode::Cga640x200, _) => ((640, 200), canvas),
        _ => (canvas, canvas),
    }
}

/// The palette indices of the mode's row `y`, as the VGA gives them to its
/// DAC. False in a mode without any, or whose aren't known.
fn index_row(bus: &Bus, y: usize, line: &mut Vec<u8>) -> bool {
    let vga = &bus.vga;
    if vga.adapter.gate_array() {
        return false;
    }
    if bus.video_mode == VideoMode::Vesa {
        let Some(mode) = bus.vbe.mode.filter(|mode| mode.bpp == 8) else {
            return false;
        };
        let vram = &bus.vbe.vram;
        let start = vbe_start(bus) + y * bus.vbe.pitch as usize;
        line.clear();
        line.extend(
            (start..start + mode.width as usize)
                .map(|at| vram[(at ^ bus.vbe.scan_xor) & (vram.len() - 1)]),
        );
        return true;
    }
    let (width, _) = vga.graphics_size();
    let words = vga.offset_words();
    let split = vga.split_row();
    // Rows past the split screen's start show memory from address 0, and
    // unpanned if the Attribute Mode Control register says so.
    let below = y >= split;
    let row = if below { y - split } else { y };
    let unpanned = below && vga.attribute_regs[0x10] & 0x20 != 0;
    let pan = if unpanned { 0 } else { vga.pixel_panning() };
    let start = if below { 0 } else { planar_base_offset(bus) };
    let vram = &vga.vram_graphics;
    let (plane, mask) = (vram.len() / 4, vga.display_address_mask());
    if bus.video_mode == VideoMode::Graphics320x200 {
        if vga.adapter.is_et4000() && vga.et4000.hicolor().is_some() {
            return false;
        }
        let start = start + row * if words == 0 { 80 } else { words * 2 };
        line.clear();
        line.extend(
            (pan..pan + width).map(|x| vram[(x & 3) * plane + ((start + (x >> 2)) & mask)]),
        );
        return true;
    }
    if !bus.video_mode.is_planar() {
        return false;
    }
    let start = start + row * if words == 0 { width / 8 } else { words * 2 };
    line.resize(width + 16, 0);
    planar_row(vram, plane, mask, start, pan, width, line);
    line.truncate(width);
    let planes = vga.attribute_regs[0x12] & 0x0F;
    for index in line {
        *index = vga.dac_index(vga.attribute_regs[(*index & planes) as usize]);
    }
    true
}

/// Draw the film that `Bus::sync_film` brought up to date over `frame`, the
/// picture of the machine `bus`.
pub fn draw(frame: &mut Frame, bus: &Bus) {
    let Some(shown) = bus.reelmagic.as_ref().and_then(|card| card.shown.as_ref()) else {
        return;
    };
    // An add-on 3dfx card's picture is there in place of the VGA's.
    let card = bus.voodoo.as_ref().filter(|_| bus.banshee().is_none());
    if card.is_some_and(|card| card.output()) {
        return;
    }
    let (_, _, w, h) = shown.source;
    let (w, h) = (w as usize, h as usize);
    let ((mode_w, mode_h), (area_w, area_h)) = mode_size(frame, bus);
    if w * h == 0 || shown.pixels.len() < w * h || mode_w * mode_h == 0 {
        return;
    }
    let span = |at: u32, size: u32, mode: usize, area: usize| {
        let whole = if size == 0 { mode } else { size as usize };
        let from = at as usize * area / mode;
        (from, (whole * area / mode).max(1))
    };
    let (left, width) = span(shown.place.0, shown.size.0, mode_w, area_w);
    let (top, height) = span(shown.place.1, shown.size.1, mode_h, area_h);
    let canvas_w = frame.width as usize;
    let right = (left + width).min(area_w).min(canvas_w);
    let bottom = (top + height).min(area_h).min(frame.height as usize);
    if left >= right {
        return;
    }
    let mut line = Vec::new();
    let mut have = None;
    for y in top..bottom {
        let row = y * mode_h / area_h;
        let indexed = match have {
            Some((last, indexed)) if last == row => indexed,
            _ => index_row(bus, row, &mut line),
        };
        have = Some((row, indexed));
        let film = &shown.pixels[(y - top) * h / height * w..][..w];
        let canvas = &mut frame.rgba[y * canvas_w * 4..][..canvas_w * 4];
        let pixels = canvas.as_chunks_mut::<4>().0;
        for (x, pixel) in pixels.iter_mut().enumerate().take(right).skip(left) {
            let index = indexed.then(|| line[x * mode_w / area_w]);
            if shown.keys.show(index, [pixel[0], pixel[1], pixel[2]]) {
                let [r, g, b] = film[(x - left) * w / width];
                *pixel = [r, g, b, 255];
            }
        }
    }
    frame.doubled = false;
    frame.mark_overlay_rect(left, top, right - left, bottom.saturating_sub(top));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::Cpu;
    use crate::video;
    use rust_dos_reelmagic::keys::BY_INDEX;

    /// A machine in BIOS mode `mode` whose card shows a film of 2 by 2
    /// pixels, each another red, by `keys` and at `place`.
    fn machine(mode: u16, place: ((u32, u32), (u32, u32))) -> Box<Cpu> {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.configure_reelmagic(true);
        cpu.set_ax(mode);
        if mode >= 0x100 {
            cpu.set_ax(0x4F02);
            cpu.set_bx(mode);
        }
        crate::interrupts::int10::handle(&mut cpu);
        cpu.bus.reelmagic.as_mut().unwrap().shown = Some(Shown {
            serial: (1, 1),
            source: (0, 0, 2, 2),
            pixels: vec![[10, 0, 0], [20, 0, 0], [30, 0, 0], [40, 0, 0]],
            keys: Keys {
                order: BY_INDEX,
                high: 0,
                low: 0,
                ignored: 0,
                index: 0,
            },
            place: place.0,
            size: place.1,
        });
        cpu
    }

    /// The red of the canvas pixel at the middle of the mode's pixel `x`,
    /// `y`, with the film drawn.
    fn red(cpu: &mut Cpu, at: &[(usize, usize)]) -> Vec<u8> {
        cpu.bus.vga.mark_dirty_full();
        cpu.bus.sync_display();
        let (w, h) = video::frame_size(&cpu.bus);
        let mut frame = Frame::new(w, h);
        video::render_screen(&mut frame, &cpu.bus);
        draw(&mut frame, &cpu.bus);
        let ((mode_w, mode_h), (area_w, area_h)) = mode_size(&frame, &cpu.bus);
        at.iter()
            .map(|&(x, y)| {
                let cx = (2 * x + 1) * area_w / (2 * mode_w);
                let cy = (2 * y + 1) * area_h / (2 * mode_h);
                frame.rgba[(cy * w as usize + cx) * 4]
            })
            .collect()
    }

    const WHOLE: ((u32, u32), (u32, u32)) = ((0, 0), (0, 0));

    /// Return to Zork: the film fills mode 13h's screen behind what is
    /// drawn, also behind black of another index than the key's.
    #[test]
    fn a_film_shows_through_the_key_index() {
        let mut cpu = machine(0x13, WHOLE);
        let corners = [(5, 5), (315, 5), (5, 195), (315, 195)];
        assert_eq!(red(&mut cpu, &corners), [10, 20, 30, 40]);
        // Index 16 is black, 15 white (252, as six bits give it).
        cpu.bus.write_8(0xA0000 + 5 * 320 + 5, 16);
        cpu.bus.write_8(0xA0000 + 5 * 320 + 315, 15);
        assert_eq!(red(&mut cpu, &corners), [0, 252, 30, 40]);
    }

    /// Dragon's Lair: a window given in the pixels of mode 12h.
    #[test]
    fn a_window_is_in_the_modes_pixels() {
        let mut cpu = machine(0x12, ((320, 240), (320, 240)));
        let at = [(319, 300), (320, 240), (639, 240), (320, 479), (100, 100)];
        assert_eq!(red(&mut cpu, &at), [0, 10, 20, 30, 0]);
        // A dot of colour 15 in the window: all four planes.
        cpu.bus.write_8(0xA0000 + 300 * 80 + 400 / 8, 0x80);
        assert_eq!(red(&mut cpu, &[(400, 300), (401, 300)]), [252, 10]);
    }

    /// Entity: a VESA mode of 256 colours.
    #[test]
    fn a_vesa_modes_indices_are_known() {
        let mut cpu = machine(0x101, WHOLE);
        cpu.bus.write_8(0xA0000 + 10 * 640 + 7, 15);
        assert_eq!(
            red(&mut cpu, &[(6, 10), (7, 10), (630, 470)]),
            [10, 252, 40]
        );
    }

    #[test]
    fn a_film_in_text_or_direct_colour_keeps_to_its_key() {
        for mode in [0x03, 0x111] {
            let mut cpu = machine(mode, WHOLE);
            assert_eq!(red(&mut cpu, &[(5, 5)]), [0], "mode {mode:X}: no indices");
            let card = cpu.bus.reelmagic.as_mut().unwrap();
            card.shown.as_mut().unwrap().keys.order = rust_dos_reelmagic::keys::ON_TOP;
            assert_eq!(red(&mut cpu, &[(5, 5)]), [10], "mode {mode:X}");
        }
    }
}
