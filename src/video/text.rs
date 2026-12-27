//! Text modes on the screen: how many characters a row has and how many
//! rows, how big a character cell is and with which font, where in text
//! memory the screen starts, and drawing the characters in their colours.

use super::adapter::Adapter;
use super::{FONT_8X8, FONT_8X14, FONT_8X16, VideoMode};
use crate::bus::Bus;

/// The shape of the text screen of the current mode.
#[derive(Clone, Copy, Debug)]
pub struct TextGeometry {
    pub cols: usize,
    pub rows: usize,
    /// The glyphs, `stride` bytes each, the leftmost pixel in bit 7, and
    /// the scanlines of a character row, `font_h`: fewer than a glyph has
    /// shows its top, more add blank ones.
    pub font: &'static [u8],
    pub stride: usize,
    pub font_h: usize,
    /// On an EGA or VGA whose BIOS loaded a font into plane 2: where in
    /// the plane the fonts of the characters with attribute bit 3 clear
    /// and set are (`VgaCard::char_maps`). The glyphs come from there,
    /// 32 bytes a character, rather than from `font` and `alternate`.
    pub font_maps: Option<[usize; 2]>,
    /// How many screen pixels a font pixel takes across and down: twice as
    /// wide in the 40-column modes, twice as high on the CGA.
    pub x_scale: usize,
    pub y_scale: usize,
    /// Pixels a character cell has across: 8, or 9 in the monochrome mode,
    /// whose line-drawing characters (C0h-DFh) repeat their eighth column
    /// in the ninth and whose `alternate` glyphs replace some of the font's.
    pub dots: usize,
    pub alternate: &'static [u8],
    /// The monochrome mode's attributes (see `mda_colors`) rather than
    /// colours, with the underline on scanline `underline`.
    pub mono: bool,
    pub underline: usize,
    /// Bytes of text memory per row: a character and its attribute each.
    pub row_bytes: usize,
    /// Where the screen starts in text memory (the CRTC's Start Address, in
    /// bytes) and where text memory wraps (a mask).
    pub start: usize,
    pub wrap: usize,
}

impl TextGeometry {
    /// A character cell's width on the screen.
    pub fn cell_w(&self) -> usize {
        self.dots * self.x_scale
    }

    /// A character cell's height on the screen.
    pub fn cell_h(&self) -> usize {
        self.font_h * self.y_scale
    }

    /// Where the character of the cell at `row`, `col` is in text memory;
    /// its attribute is in the byte after it.
    pub fn offset(&self, row: usize, col: usize) -> usize {
        (self.start + row * self.row_bytes + col * 2) & self.wrap
    }

    /// The screen rows (first, past the last) that show the text memory
    /// bytes `start..end`, or None if none of them is on the screen.
    pub fn screen_rows(&self, start: usize, end: usize) -> Option<(u32, u32)> {
        if end <= start {
            return None;
        }
        let screen = self.rows * self.row_bytes;
        let first = start.wrapping_sub(self.start) & self.wrap;
        let last = (end - 1).wrapping_sub(self.start) & self.wrap;
        let cell_h = self.cell_h() as u32;
        if first > last {
            // Across the start of the screen: be generous.
            return Some((0, (self.rows as u32) * cell_h));
        }
        if first >= screen {
            return None;
        }
        let last = last.min(screen - 1);
        Some(((first / self.row_bytes) as u32 * cell_h, (last / self.row_bytes + 1) as u32 * cell_h))
    }
}

/// The text screen's lines as characters, without the spaces they end in;
/// None in a graphics mode.
pub fn screen_lines(bus: &Bus) -> Option<Vec<String>> {
    let geometry = geometry(bus)?;
    let vram = bus.display_mem();
    let lines = (0..geometry.rows)
        .map(|r| {
            let line: String = (0..geometry.cols)
                .map(|c| crate::video::CP437[vram[geometry.offset(r, c)] as usize])
                .collect();
            line.trim_end().to_string()
        })
        .collect();
    Some(lines)
}

/// The text screen of the current mode, or None in a graphics mode.
pub fn geometry(bus: &Bus) -> Option<TextGeometry> {
    if bus.vga.adapter.cga_like() {
        return cga_geometry(bus);
    }
    let (_, _, wrap) = bus.vga.text_window();
    // The CRTC counts the Start Address in characters: two bytes each.
    let start = (bus.vga.latched_start_addr * 2) & wrap;
    let rows = match crtc_shape(bus) {
        Some((rows, _)) => rows,
        None => bus.text_rows(),
    };
    // A VGA's 200-line text modes scan each line twice (Maximum Scan Line
    // bit 7), for the 400 lines of the picture. The EGA has no such bit.
    let font_maps =
        (bus.vga.font_loaded && bus.vga.adapter.ega_bios()).then(|| bus.vga.char_maps());
    let y_scale = if bus.vga.adapter.vga_bios() && bus.vga.crtc_regs[0x09] & 0x80 != 0 {
        2
    } else {
        1
    };
    match bus.video_mode {
        VideoMode::Text80x25 | VideoMode::Text80x25Color => {
            let (font, stride) = font_of_height(bus);
            let cols = bus.text_cols();
            Some(TextGeometry {
                cols,
                rows,
                font,
                stride,
                font_h: cell_height(bus, stride),
                font_maps,
                x_scale: 1,
                y_scale,
                dots: 8,
                alternate: &[],
                mono: false,
                underline: 0,
                row_bytes: cols * 2,
                start,
                wrap,
            })
        }
        // The monochrome mode 7: 9-dot cells, the 14-line font on an MDA,
        // Hercules card or EGA and the 16-line one on a VGA, with the
        // alternate glyphs of 9-dot cells.
        VideoMode::Mono80x25 => {
            let (font, font_h) = match *bus.vga.adapter {
                Adapter::Hercules => (FONT_8X14, 14),
                _ => font_of_height(bus),
            };
            let (alternate, underline) = match (*bus.vga.adapter, font_h) {
                (Adapter::Hercules, _) => (super::FONT_9X14_ALTERNATE, 13),
                (_, 16) => (super::FONT_9X16_ALTERNATE, (bus.vga.crtc_regs[0x14] & 0x1F) as usize),
                _ => (super::FONT_9X14_ALTERNATE, (bus.vga.crtc_regs[0x14] & 0x1F) as usize),
            };
            Some(TextGeometry {
                cols: 80,
                rows,
                font,
                stride: font_h,
                font_h,
                font_maps,
                x_scale: 1,
                y_scale: 1,
                dots: 9,
                alternate,
                mono: true,
                underline,
                row_bytes: 160,
                start,
                wrap,
            })
        }
        // The font of the 80-column modes, drawn twice as wide.
        VideoMode::Text40x25 | VideoMode::Text40x25Color => {
            let (font, font_h) = font_of_height(bus);
            Some(TextGeometry {
                cols: 40,
                rows,
                font,
                stride: font_h,
                font_h,
                font_maps,
                x_scale: 2,
                y_scale,
                dots: 8,
                alternate: &[],
                mono: false,
                underline: 0,
                row_bytes: 80,
                start,
                wrap,
            })
        }
        _ => None,
    }
}

/// The ROM font of the character height in BDA 0485h: programs like Norton
/// Commander switch to 80x50 by loading the 8x8 font (INT 10h AH=11h
/// AL=12h), and the EGA's text is in its 8x14.
fn font_of_height(bus: &Bus) -> (&'static [u8], usize) {
    let height = match crtc_shape(bus) {
        Some((_, height)) => height as u16,
        None => bus.read_16(0x0485),
    };
    match height {
        1..=10 => (FONT_8X8, 8),
        11..=14 => (FONT_8X14, 14),
        _ => (FONT_8X16, 16),
    }
}

/// The scanlines of a character row with a font of `stride`: the font's,
/// or on an ET4000 the character height (BDA 0485h) that Tseng's 8x13 and
/// 8x15 modes have, of the next larger font.
fn cell_height(bus: &Bus, stride: usize) -> usize {
    if !bus.vga.adapter.is_et4000() {
        return stride;
    }
    let height = match crtc_shape(bus) {
        Some((_, height)) => height,
        None => bus.read_16(0x0485) as usize,
    };
    if (8..=stride).contains(&height) { height } else { stride }
}

/// The rows and the character height of an EGA's or VGA's text screen as
/// the CRTC has them, on a booted machine: its BIOS data area may not be
/// the one of the machine on the screen (a DOS box's under Windows). The
/// cells are Maximum Scan Line (09h) + 1 lines high, in the lines the
/// Vertical Display End (12h and the Overflow's bits) shows.
fn crtc_shape(bus: &Bus) -> Option<(usize, usize)> {
    if bus.boot.is_none() || !bus.vga.adapter.ega_bios() {
        return None;
    }
    let height = (bus.vga.crtc_regs[0x09] & 0x1F) as usize + 1;
    let lines = bus.vga.text_scanlines() as usize;
    Some(((lines / height).clamp(1, 60), height))
}

/// The CGA's text screen, as its 6845 has it: R1 characters a row, R6
/// rows of R9 + 1 scanlines, each drawn twice for the 400 lines of the
/// picture. Programs make other shapes of it, such as 80x100 rows of two
/// scanlines for 16 colours at 160x100.
fn cga_geometry(bus: &Bus) -> Option<TextGeometry> {
    if !matches!(
        bus.video_mode,
        VideoMode::Text80x25 | VideoMode::Text80x25Color | VideoMode::Text40x25 | VideoMode::Text40x25Color
    ) {
        return None;
    }
    let regs = &bus.vga.crtc_regs;
    let cols = (regs[1] as usize).clamp(1, 80);
    let rows = ((regs[6] & 0x7F) as usize).clamp(1, 100);
    let (_, _, wrap) = bus.vga.text_window();
    Some(TextGeometry {
        cols,
        rows,
        font: FONT_8X8,
        stride: 8,
        font_h: (regs[9] & 0x1F) as usize + 1,
        font_maps: None,
        x_scale: if cols > 40 { 1 } else { 2 },
        y_scale: 2,
        dots: 8,
        alternate: &[],
        mono: false,
        underline: 0,
        row_bytes: cols * 2,
        start: (bus.vga.latched_start_addr * 2) & wrap,
        wrap,
    })
}

/// The colours of a monochrome attribute, as IBM's Monochrome Display
/// Adapter shows them: foreground and background, and whether it is
/// underlined. Background 7 with foreground 0 is reverse video, foreground
/// 0 otherwise nothing at all, 1 underlined; bit 3 brightens the
/// foreground, and without blinking bit 7 the background.
pub fn mda_colors(attr: u8, blinks: bool) -> ((u8, u8, u8), (u8, u8, u8), bool) {
    use super::hercules::{BLACK, BRIGHT, NORMAL};
    let (fg_bits, bg_bits) = (attr & 0x07, (attr >> 4) & 0x07);
    let fg = if attr & 0x08 != 0 { BRIGHT } else { NORMAL };
    let reverse_bg = if !blinks && attr & 0x80 != 0 { BRIGHT } else { NORMAL };
    match (bg_bits, fg_bits) {
        (7, 0) => (BLACK, reverse_bg, false),
        (_, 0) => (BLACK, BLACK, false),
        (_, 1) => (fg, BLACK, true),
        _ => (fg, BLACK, false),
    }
}

/// The glyph `alternate` has for `ch`, if it has one: a table of character
/// codes, each followed by its glyph of `height` bytes, ending with a 0.
fn alternate_glyph(alternate: &'static [u8], ch: u8, height: usize) -> Option<&'static [u8]> {
    alternate
        .chunks(height + 1)
        .take_while(|entry| entry[0] != 0 && entry.len() == height + 1)
        .find(|entry| entry[0] == ch)
        .map(|entry| &entry[1..])
}

/// Draw the text rows that fall in the screen rows `y_min..y_max` of
/// `canvas`, `canvas_w` pixels wide. The colours go through the attribute
/// controller's palette registers and the DAC, as a VGA's do. With blinking
/// on, attribute bit 7 blinks the character and the background has only
/// the eight dark colours.
pub fn render(
    canvas: &mut [u8],
    canvas_w: usize,
    bus: &Bus,
    g: &TextGeometry,
    y_min: usize,
    y_max: usize,
    vram: &[u8],
) {
    let Some(look) = Look::of(bus) else { return };
    let cell_h = g.cell_h();
    let row_lo = (y_min / cell_h).min(g.rows);
    let row_hi = y_max.div_ceil(cell_h).min(g.rows);

    for row in row_lo..row_hi {
        for col in 0..g.cols {
            let offset = g.offset(row, col);
            draw_cell(canvas, canvas_w, bus, g, &look, (row, col), vram[offset], vram[offset + 1]);
        }
    }
}

/// Draw the cell at (`row`, `col`) as holding `char_code` in `attr`, as
/// `render` draws the cells of text memory: the mouse driver's text
/// cursor shows a cell that way (`overlay`).
#[allow(clippy::too_many_arguments)]
pub fn render_cell(
    canvas: &mut [u8],
    canvas_w: usize,
    bus: &Bus,
    g: &TextGeometry,
    (row, col): (usize, usize),
    char_code: u8,
    attr: u8,
) {
    if let Some(look) = Look::of(bus) {
        draw_cell(canvas, canvas_w, bus, g, &look, (row, col), char_code, attr);
    }
}

/// How the attributes look: the 16 colours, and whether bit 7 blinks
/// and is in its shown phase.
struct Look {
    colors: [(u8, u8, u8); 16],
    blinks: bool,
    blink_on: bool,
}

impl Look {
    /// None while the card shows no picture.
    fn of(bus: &Bus) -> Option<Look> {
        let vga = &bus.vga;
        let colors = text_colors(bus)?;
        Some(Look { colors, blinks: vga.blinks(), blink_on: vga.blink_on() })
    }
}

/// The 16 colours of the text attributes, or None while the card shows
/// no picture.
fn text_colors(bus: &Bus) -> Option<[(u8, u8, u8); 16]> {
    let vga = &bus.vga;
    Some(match *vga.adapter {
        // Mode Control bit 3 turns the CGA's picture off.
        Adapter::Cga if !vga.cga_video_enabled() => return None,
        Adapter::Hercules if !vga.herc_video_enabled() => return None,
        Adapter::Cga => vga.cga_text_colors(),
        // The Tandy's and PCjr's through their palette registers.
        Adapter::Tandy | Adapter::Pcjr if !vga.gate_array_enabled() => return None,
        Adapter::Tandy | Adapter::Pcjr => vga.gate_array_colors(),
        _ => std::array::from_fn(|attr| vga.attribute_rgb(attr as u8)),
    })
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn draw_cell(
    canvas: &mut [u8],
    canvas_w: usize,
    bus: &Bus,
    g: &TextGeometry,
    look: &Look,
    (row, col): (usize, usize),
    char_code: u8,
    attr: u8,
) {
    let vga = &bus.vga;
    let (colors, blinks, blink_on) = (&look.colors, look.blinks, look.blink_on);
    let (cell_w, cell_h) = (g.cell_w(), g.cell_h());
    let canvas_h = canvas.len() / (canvas_w * 4);
    let hidden = blinks && attr & 0x80 != 0 && !blink_on;
    let (fg, bg, underline) = if g.mono {
        mda_colors(attr, blinks)
    } else if blinks {
        (colors[(attr & 0x0F) as usize], colors[((attr >> 4) & 0x07) as usize], false)
    } else {
        (colors[(attr & 0x0F) as usize], colors[(attr >> 4) as usize], false)
    };
    let font_map = g.font_maps.map(|maps| maps[(attr >> 3 & 1) as usize]);
    let glyph = match font_map {
        Some(_) => None,
        None => alternate_glyph(g.alternate, char_code, g.font_h),
    };
    // The line-drawing characters reach into a 9-dot cell's ninth
    // column; the others leave it blank.
    let line_drawing = (0xC0..=0xDF).contains(&char_code);

    for y in 0..g.font_h {
        let bits = match (font_map, glyph) {
            (Some(map), _) if y < 32 => vga.font_row(map, char_code, y),
            (Some(_), _) => 0,
            (None, Some(glyph)) => glyph[y],
            (None, None) if y < g.stride => g.font[char_code as usize * g.stride + y],
            (None, None) => 0,
        };
        let underlined = underline && y == g.underline;
        for x in 0..g.dots {
            let lit = match x {
                8 => line_drawing && bits & 1 != 0,
                _ => (bits >> (7 - x)) & 1 == 1,
            };
            let on = !hidden && (lit || underlined);
            let (r, gr, b) = if on { fg } else { bg };
            for dy in 0..g.y_scale {
                let py = row * cell_h + y * g.y_scale + dy;
                if py >= canvas_h {
                    continue;
                }
                for dx in 0..g.x_scale {
                    let px = col * cell_w + x * g.x_scale + dx;
                    if px >= canvas_w {
                        continue;
                    }
                    let i = (py * canvas_w + px) * 4;
                    canvas[i] = r;
                    canvas[i + 1] = gr;
                    canvas[i + 2] = b;
                }
            }
        }
    }
}
