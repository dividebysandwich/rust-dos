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

/// The base offset within a plane where the page a BIOS text write goes
/// to begins: the byte offset the BIOS data area gives the active page
/// (BDA 044Eh) for `None`, and `page` times the page stride (BDA 044Ch)
/// for `Some`, as INT 10h AH=09h and 0Ah take it in BH. A real BIOS
/// draws on the page BH names even when another is on the screen; the
/// probe in `fixtures/probe-vga-int10-registers/` showed that on five
/// vendors' BIOSes.
fn page_base(bus: &Bus, page: Option<u8>) -> usize {
    match page {
        None => bus.read_16(0x044E) as usize,
        // The BIOS data area's page starts are 16-bit, so a page that
        // doesn't fit in 64 KB wraps there; do the same on a card with
        // bigger planes, where the multiplication alone would not.
        Some(page) => (page as usize * bus.read_16(0x044C) as usize) & 0xFFFF,
    }
}

/// The colour of pixel (`x`, `y`) of the active page, or 0 off the screen.
pub fn get_pixel(bus: &Bus, x: usize, y: usize) -> u8 {
    let base = page_base(bus, None);
    pixel(bus, base, x, y)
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
    // The page's byte offset within the plane, as `page_base` names it.
    (base + y * width / 8 + x / 8) & (bus.vga.plane_size() - 1)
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

/// Set pixel (`x`, `y`) of the active page to `color`, or with bit 7 set
/// XOR it with the colour it has, as INT 10h AH=0Ch does.
pub fn put_pixel(bus: &mut Bus, x: usize, y: usize, color: u8) {
    let base = page_base(bus, None);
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

/// The VGA BIOS draws its characters and scrolls through all four
/// display planes and leaves the sequencer's Map Mask there: the probe
/// in `fixtures/probe-vga-int10-registers/` showed every one of five
/// vendors' BIOSes leaving Map Mask 0Fh after INT 10h AH=06h, 07h,
/// 09h, 0Ah and 0Eh. EGA itself is unprobed; rust-dos models EGA's
/// CPU write planes with the same Map Mask, so the planar modes all
/// get it. Programs of the time rely on the leftover: one that
/// follows such a call with its own planar copy expects to fill every
/// plane (1st Person Pinball's name box, and the "Ultima 1 colour
/// bug" comment in DOSBox's `WriteChar`, which copies the same side
/// effect). Write it through the ports, which leaves the sequencer
/// index at 2 as IBM's BIOS leaves it.
fn select_all_planes(bus: &mut Bus) {
    bus.io_write(0x3C4, 0x02);
    bus.io_write(0x3C5, 0x0F);
}

/// Write a graphics controller register through the 3CEh/3CFh ports,
/// leaving the graphics index on the register written.
fn gc_write(bus: &mut Bus, index: u8, value: u8) {
    bus.io_write(0x3CE, index);
    bus.io_write(0x3CF, value);
}

/// Draw `ch` in the character cell at (`col`, `row`) of `page`, or of the
/// active page for `None`: the glyph's pixels in `color` and the rest in
/// colour 0, or with bit 7 of `color` set the glyph's pixels XORed and
/// the rest left alone. Like the real BIOS, and unlike the page on the
/// screen, `Some(page)` draws on the page BH of AH=09h and 0Ah names.
pub fn draw_char(bus: &mut Bus, page: Option<u8>, col: usize, row: usize, ch: u8, color: u8) {
    // The same probe: after AH=09h, 0Ah and 0Eh the BIOSes leave the
    // graphics controller's Data Rotate (index 3) at 00h and its Bit
    // Mask, Read Map Select and Mode as the program set them. Set/Reset
    // and Enable Set/Reset differ by vendor - Cirrus and Trident clear
    // them, IBM, Tseng and Paradise leave them - and we follow IBM,
    // which also leaves the graphics index at 3. The BIOS programs
    // this once per call; rust-dos draws character by character, so
    // with CX above 1 the guest clock moves a few port stalls more,
    // and the register end state is the same.
    if let Some((Layout::Planar, ..)) = layout(bus) {
        select_all_planes(bus);
        gc_write(bus, 0x03, 0x00);
    }
    let base = page_base(bus, page);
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
pub fn read_char(bus: &Bus, col: usize, row: usize) -> u8 {
    let height = char_height(bus);
    let (x0, y0) = (col * 8, row * height);
    let rows: Vec<u8> = (0..height)
        .map(|y| (0..8).fold(0u8, |bits, x| bits << 1 | (get_pixel(bus, x0 + x, y0 + y) != 0) as u8))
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
/// `fill`; `lines` 0 clears the window. Like the character draw, in the
/// planar modes the BIOS scrolls through all four planes and leaves the
/// Map Mask at 0Fh and the graphics controller's Mode (write mode) at
/// 00h, as the probe in `fixtures/probe-vga-int10-registers/` showed.
#[allow(clippy::too_many_arguments)]
pub fn scroll(bus: &mut Bus, up: bool, lines: usize, fill: u8, top: usize, left: usize, bottom: usize, right: usize) {
    if let Some((Layout::Planar, ..)) = layout(bus) {
        select_all_planes(bus);
        gc_write(bus, 0x05, 0x00);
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
    if up {
        for y in y0..y1 {
            for x in x0..x1 {
                let color = if y + shift < y1 { get_pixel(bus, x, y + shift) } else { fill };
                put_pixel(bus, x, y, color & !xor_bit(bus));
            }
        }
    } else {
        for y in (y0..y1).rev() {
            for x in x0..x1 {
                let color = if y >= y0 + shift { get_pixel(bus, x, y - shift) } else { fill };
                put_pixel(bus, x, y, color & !xor_bit(bus));
            }
        }
    }
}
