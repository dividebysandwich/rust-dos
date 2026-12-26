//! The BIOS's pixels in the standard graphics modes: reading and writing
//! one (INT 10h AH=0Ch and 0Dh), drawing characters from the graphics font
//! (INT 43h, and INT 1Fh for 80h-FFh in the CGA's modes) for AH=09h, 0Ah
//! and 0Eh, and scrolling character rows (AH=06h and 07h). They work on
//! video memory directly, as the BIOS programs the card for itself
//! whatever state a program left it in.

use super::VideoMode;
use crate::bus::Bus;

/// How a graphics mode keeps its pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    /// CGA modes 4 and 5: two bits a pixel, even rows at B8000h and odd
    /// rows at BA000h.
    Cga4,
    /// CGA mode 6: a bit a pixel, interleaved the same way.
    Cga2,
    /// The EGA and VGA 16-colour modes: a bit a pixel in each of 4 planes.
    Planar,
    /// Mode 13h: a byte a pixel, spread over the planes four at a time.
    Linear,
    /// The Tandy's and PCjr's 16 colours: a nibble a pixel, the left one
    /// high, in 2 (160x200) or 4 (320x200) banks of 8 KB by scanline.
    Tandy16,
    /// Their 640x200 in 4 colours: for 8 pixels a byte of their low bits
    /// and one of their high bits, in 4 banks.
    Tandy4High,
}

/// The layout and size in pixels of the current mode, if it is a standard
/// graphics mode.
fn layout(bus: &Bus) -> Option<(Layout, usize, usize)> {
    let mode = bus.video_mode;
    let (width, height) = mode.dimensions();
    let layout = match mode {
        VideoMode::Cga320x200Color | VideoMode::Cga320x200 => Layout::Cga4,
        VideoMode::Cga640x200 => Layout::Cga2,
        VideoMode::Ega320x200
        | VideoMode::Ega640x200
        | VideoMode::Ega640x350
        | VideoMode::Ega640x350Mono
        | VideoMode::Vga640x480
        | VideoMode::Vga640x480Mono => Layout::Planar,
        VideoMode::Graphics320x200 => Layout::Linear,
        VideoMode::Tandy160x200x16 | VideoMode::Tandy320x200x16 => Layout::Tandy16,
        VideoMode::Tandy640x200x4 => Layout::Tandy4High,
        _ => return None,
    };
    // An ET4000's modes at the size its registers give them; its HiColor
    // ones have no BIOS pixels.
    if bus.vga.adapter.is_et4000() && matches!(layout, Layout::Planar | Layout::Linear) {
        if bus.vga.et4000.hicolor().is_some() {
            return None;
        }
        let (width, height) = bus.vga.graphics_size();
        return Some((layout, width, height));
    }
    Some((layout, width, height))
}

/// Whether the current mode is one the BIOS draws pixels in.
pub fn graphics_mode(bus: &Bus) -> bool {
    layout(bus).is_some()
}

/// The characters across and the rows of character cells down the screen
/// (cells are 8 pixels wide and BDA 0485h high).
pub fn cells(bus: &Bus) -> (usize, usize) {
    match layout(bus) {
        Some((_, width, height)) => (width / 8, height / char_height(bus)),
        None => (80, 25),
    }
}

fn char_height(bus: &Bus) -> usize {
    match bus.read_16(0x0485) {
        0 => 8,
        h => h as usize,
    }
}

/// Where the byte with pixel (`x`, `y`) of a CGA mode is, `per_byte`
/// pixels a byte.
fn cga_offset(x: usize, y: usize, per_byte: usize) -> usize {
    (y & 1) * 0x2000 + (y >> 1) * 80 + x / per_byte
}

/// Where the byte with pixel (`x`, `y`) of a Tandy or PCjr mode is in
/// system memory: from the page the processor sees on, and in the 32 KB
/// modes the one after it too, as their BIOS draws, which on a PCjr sees
/// only 16 KB through the window at B8000h.
fn gate_array_addr(bus: &Bus, layout: Layout, x: usize, y: usize, width: usize) -> usize {
    let (base, _) = bus.vga.cpu_range();
    let offset = match (layout, bus.video_mode) {
        (Layout::Tandy4High, _) => (y >> 2) * 160 + ((x >> 2) & !1) + (y & 3) * 0x2000,
        (_, VideoMode::Tandy320x200x16) => (y >> 2) * (width / 2) + x / 2 + (y & 3) * 0x2000,
        _ => (y >> 1) * (width / 2) + x / 2 + (y & 1) * 0x2000,
    };
    base + offset
}

/// Where the active page starts in each plane (BDA 044Eh).
fn active_page_base(bus: &Bus) -> usize {
    bus.read_16(0x044E) as usize
}

/// Where page `page` starts in each plane: `page` times the page size
/// (BDA 044Ch) in 16 bits, for a page the mode doesn't have too, so that
/// page 7 of mode 12h starts at 6000h. The probe in
/// `fixtures/probe-vga-int10-registers/` shows it on five vendors'
/// BIOSes.
fn named_page_base(bus: &Bus, page: u8) -> usize {
    (page as u16).wrapping_mul(bus.read_16(0x044C)) as usize
}

/// The colour of pixel (`x`, `y`) of page `page`, or 0 off the screen, as
/// INT 10h AH=0Dh reads it. Only the planar modes have pages.
pub fn get_pixel(bus: &mut Bus, page: u8, x: usize, y: usize) -> u8 {
    if planar(bus) {
        // IBM's BIOS ends on plane 3.
        gc_write(bus, 0x04, 0x03);
    }
    pixel(bus, named_page_base(bus, page), x, y)
}

/// The colour of pixel (`x`, `y`) on the page starting at byte `base`,
/// or 0 off the screen.
fn pixel(bus: &Bus, base: usize, x: usize, y: usize) -> u8 {
    let Some((layout, width, height)) = layout(bus) else { return 0 };
    if x >= width || y >= height {
        return 0;
    }
    let vga = &bus.vga;
    match layout {
        Layout::Cga4 => bus.text_mem()[cga_offset(x, y, 4)] >> (6 - (x % 4) * 2) & 3,
        Layout::Cga2 => bus.text_mem()[cga_offset(x, y, 8)] >> (7 - x % 8) & 1,
        Layout::Tandy16 => {
            let byte = bus.ram()[gate_array_addr(bus, layout, x, y, width)];
            if x & 1 == 0 { byte >> 4 } else { byte & 0x0F }
        }
        Layout::Tandy4High => {
            let at = gate_array_addr(bus, layout, x, y, width);
            let bit = 7 - x % 8;
            (bus.ram()[at] >> bit & 1) | (bus.ram()[at + 1] >> bit & 1) << 1
        }
        Layout::Planar => {
            let offset = planar_offset(bus, base, x, y, width);
            (0..4).map(|p| (vga.vram_graphics[p * vga.plane_size() + offset] >> (7 - x % 8) & 1) << p).sum()
        }
        Layout::Linear => {
            let offset = y * width + x;
            vga.vram_graphics[(offset & 3) * vga.plane_size() + (offset >> 2)]
        }
    }
}

fn planar_offset(bus: &Bus, base: usize, x: usize, y: usize, width: usize) -> usize {
    let offset = y * width / 8 + x / 8;
    // A page past the first wraps at 64 KB, as the probe shows. The
    // modes of an ET4000 that take more than 64 KB have only the first.
    if base != 0 {
        return (base + offset) & 0xFFFF;
    }
    offset & (bus.vga.plane_size() - 1)
}

/// Whether `color` with bit 7 set is XORed onto the screen: in all but
/// the 256-colour mode, where bit 7 is part of the colour.
fn xors(bus: &Bus, color: u8) -> bool {
    color & 0x80 != 0 && !matches!(layout(bus), Some((Layout::Linear, ..)))
}

/// Bit 7 where it asks for XOR, for scrolling, which never does.
fn xor_bit(bus: &Bus) -> u8 {
    if xors(bus, 0x80) { 0x80 } else { 0 }
}

/// Set pixel (`x`, `y`) of page `page` to `color`, or with bit 7 set XOR
/// it with the colour it has, as INT 10h AH=0Ch does. Only the planar
/// modes have pages.
pub fn put_pixel(bus: &mut Bus, page: u8, x: usize, y: usize, color: u8) {
    if planar(bus) {
        // IBM's BIOS writes FFh to the Map Mask here. The card keeps the
        // low four bits, as a Tseng's does.
        select_all_planes(bus);
        gc_write(bus, 0x03, 0x00);
        gc_write(bus, 0x08, 0xFF);
    }
    let base = named_page_base(bus, page);
    put_pixel_page(bus, base, x, y, color);
}

/// Set pixel (`x`, `y`) of the page starting at byte `base`, or with
/// bit 7 of `color` set XOR it with the colour it has.
fn put_pixel_page(bus: &mut Bus, base: usize, x: usize, y: usize, color: u8) {
    let Some((layout, width, height)) = layout(bus) else { return };
    if x >= width || y >= height {
        return;
    }
    let xor = xors(bus, color);
    let merge = |old: u8, mask: u8, bits: u8| if xor { old ^ (bits & mask) } else { (old & !mask) | (bits & mask) };
    match layout {
        Layout::Cga4 | Layout::Cga2 => {
            let (per_byte, depth) = if layout == Layout::Cga4 { (4, 2) } else { (8, 1) };
            let offset = cga_offset(x, y, per_byte);
            let shift = (per_byte - 1 - x % per_byte) * depth;
            let mask = ((1u8 << depth) - 1) << shift;
            let byte = &mut bus.text_mem_mut()[offset];
            *byte = merge(*byte, mask, color << shift);
        }
        Layout::Tandy16 => {
            let at = gate_array_addr(bus, layout, x, y, width);
            let (mask, bits) = if x & 1 == 0 { (0xF0, color << 4) } else { (0x0F, color & 0x0F) };
            let old = bus.read_8(at);
            bus.write_8(at, merge(old, mask, bits));
        }
        Layout::Tandy4High => {
            let at = gate_array_addr(bus, layout, x, y, width);
            let mask = 0x80u8 >> (x % 8);
            for plane in 0..2 {
                let bits = if color >> plane & 1 != 0 { 0xFF } else { 0 };
                let old = bus.read_8(at + plane);
                bus.write_8(at + plane, merge(old, mask, bits));
            }
        }
        Layout::Planar => {
            let offset = planar_offset(bus, base, x, y, width);
            let mask = 0x80u8 >> (x % 8);
            for plane in 0..4 {
                let bits = if color >> plane & 1 != 0 { 0xFF } else { 0 };
                let at = plane * bus.vga.plane_size() + offset;
                let byte = &mut bus.vga.vram_graphics[at];
                *byte = merge(*byte, mask, bits);
            }
        }
        Layout::Linear => {
            let offset = y * width + x;
            let at = (offset & 3) * bus.vga.plane_size() + (offset >> 2);
            bus.vga.vram_graphics[at] = color;
        }
    }
    bus.vga.mark_dirty_full();
}

/// The physical address an interrupt vector points to.
fn vector_address(bus: &Bus, vector: usize) -> usize {
    bus.read_16(vector * 4) as usize + ((bus.read_16(vector * 4 + 2) as usize) << 4)
}

/// Where the glyph of `ch` starts, a byte for each of its rows. A CGA's
/// BIOS has the first 128 glyphs of its 8x8 font at F000:FA6E, and INT 1Fh
/// points to the rest. The EGA, MCGA and VGA BIOSes take the glyphs from
/// the graphics font INT 43h points to, `char_height` bytes a glyph, but
/// keep INT 1Fh for characters 80h-FFh in the CGA's modes 4, 5 and 6.
/// INT 1Fh's table has 8 bytes a glyph, so where a program has put a
/// graphics font of another height in those modes (AH=11h AL=21h, 22h or
/// 24h), all 256 come from INT 43h: a taller cell's rows past the eighth
/// would be the next glyph's in INT 1Fh's table. No probe has shown what
/// a real BIOS does there.
fn glyph_address(bus: &Bus, ch: u8) -> usize {
    let ch = ch as usize;
    if !bus.vga.adapter.ega_bios() {
        return match ch {
            0..=0x7F => super::bios::PC_FONT_8X8 + ch * 8,
            _ => vector_address(bus, 0x1F) + (ch - 0x80) * 8,
        };
    }
    let height = char_height(bus);
    let cga_mode = matches!(layout(bus), Some((Layout::Cga4 | Layout::Cga2, ..)));
    if ch >= 0x80 && cga_mode && height == 8 {
        return vector_address(bus, 0x1F) + (ch - 0x80) * 8;
    }
    vector_address(bus, 0x43) + ch * height
}

/// Whether the current mode is one of the EGA's and VGA's 16-colour ones.
fn planar(bus: &Bus) -> bool {
    matches!(layout(bus), Some((Layout::Planar, ..)))
}

/// Set the sequencer's Map Mask to all four planes, as the BIOS's
/// character output and scroll leave it in the planar modes. Programs
/// rely on it: 1st Person Pinball's own copy after a character writes
/// all planes without setting the mask.
///
/// The registers that this, the pixel functions, `draw_char`,
/// `read_char` and `scroll` leave are IBM's VGA BIOS's, from the probe in
/// `fixtures/probe-vga-int10-registers/`. Any they don't write, IBM's
/// leaves as the program set them. The EGA's BIOS wasn't probed, and
/// gets the same. The writes go through the ports, so they take the time
/// of a program's own.
fn select_all_planes(bus: &mut Bus) {
    bus.io_write(0x3C4, 0x02);
    bus.io_write(0x3C5, 0x0F);
}

/// Write a graphics controller register through its ports.
fn gc_write(bus: &mut Bus, index: u8, value: u8) {
    bus.io_write(0x3CE, index);
    bus.io_write(0x3CF, value);
}

/// Draw `ch` in the character cell at (`col`, `row`) of page `page`: the
/// glyph's pixels in `color` and the rest in colour 0, or with bit 7 of
/// `color` set the glyph's pixels XORed and the rest left alone. Only the
/// planar modes have pages.
pub fn draw_char(bus: &mut Bus, page: u8, col: usize, row: usize, ch: u8, color: u8) {
    if planar(bus) {
        // The BIOS resets Data Rotate after it.
        select_all_planes(bus);
        gc_write(bus, 0x03, 0x00);
    }
    let base = named_page_base(bus, page);
    let height = char_height(bus);
    let (x0, y0) = (col * 8, row * height);
    let xor = xors(bus, color);
    let glyph = glyph_address(bus, ch);
    for y in 0..height {
        let bits = bus.read_8(glyph + y);
        for x in 0..8 {
            if bits & (0x80 >> x) != 0 {
                put_pixel_page(bus, base, x0 + x, y0 + y, color);
            } else if !xor {
                put_pixel_page(bus, base, x0 + x, y0 + y, 0);
            }
        }
    }
}

/// The character in the cell at (`col`, `row`), found by matching its
/// pixels against the font (INT 10h AH=08h in graphics modes), or 0.
pub fn read_char(bus: &mut Bus, page: u8, col: usize, row: usize) -> u8 {
    if planar(bus) {
        // The BIOS leaves the Mode register at 00h.
        gc_write(bus, 0x05, 0x00);
    }
    let base = named_page_base(bus, page);
    let height = char_height(bus);
    let (x0, y0) = (col * 8, row * height);
    let rows: Vec<u8> = (0..height)
        .map(|y| {
            (0..8).fold(0u8, |bits, x| {
                bits << 1 | (pixel(bus, base, x0 + x, y0 + y) != 0) as u8
            })
        })
        .collect();
    (0..=255u8)
        .find(|&ch| {
            let glyph = glyph_address(bus, ch);
            rows.iter().enumerate().all(|(y, &bits)| bus.read_8(glyph + y) == bits)
        })
        .unwrap_or(0)
}

/// Scroll the character cells from (`left`, `top`) to (`right`, `bottom`)
/// up (or down) by `lines` rows, filling the rows that come in with
/// `fill`; `lines` 0 clears the window.
#[allow(clippy::too_many_arguments)]
pub fn scroll(bus: &mut Bus, up: bool, lines: usize, fill: u8, top: usize, left: usize, bottom: usize, right: usize) {
    if planar(bus) {
        select_all_planes(bus);
        // The BIOS moves rows in write mode 1 and leaves the Mode
        // register at 00h. IBM's BIOS only fills when the count is 0 or
        // the window's height, and then leaves the Mode register alone. A
        // window that ends before it starts sets the registers too.
        if lines != 0 && lines + top != bottom + 1 {
            gc_write(bus, 0x05, 0x00);
        }
    }
    let (cols, rows) = cells(bus);
    let height = char_height(bus);
    if top > bottom || left > right || top >= rows || left >= cols {
        return;
    }
    let (bottom, right) = (bottom.min(rows - 1), right.min(cols - 1));
    let window = bottom - top + 1;
    let lines = if lines == 0 || lines > window { window } else { lines };
    let (x0, x1) = (left * 8, (right + 1) * 8);
    let (y0, y1) = (top * height, (bottom + 1) * height);
    let shift = lines * height;
    let base = active_page_base(bus);
    if up {
        for y in y0..y1 {
            for x in x0..x1 {
                let color = if y + shift < y1 { pixel(bus, base, x, y + shift) } else { fill };
                put_pixel_page(bus, base, x, y, color & !xor_bit(bus));
            }
        }
    } else {
        for y in (y0..y1).rev() {
            for x in x0..x1 {
                let color = if y >= y0 + shift { pixel(bus, base, x, y - shift) } else { fill };
                put_pixel_page(bus, base, x, y, color & !xor_bit(bus));
            }
        }
    }
}
