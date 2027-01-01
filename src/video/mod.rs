use crate::bus::Bus;
use crate::cpu::Cpu;
use std::sync::atomic::{AtomicU64, Ordering};

pub mod adapter;
pub mod ansi;
pub mod bios;
pub mod cga;
pub mod composite;
pub mod compose;
pub mod crt;
pub mod dxt;
pub mod echo;
pub mod et4000;
pub mod film;
pub mod hercules;
pub mod modes;
pub mod mono;
pub mod overlay;
pub mod power;
pub mod palette;
pub mod pixels;
pub mod s3;
pub mod shader;
pub mod tandy;
pub mod text;
pub mod vbe;
pub mod vesa_setup;
pub mod vga;

pub const SCREEN_WIDTH: u32 = 640;
pub const SCREEN_HEIGHT: u32 = 400;

#[cfg(test)]
mod frame_tests;

/// Code page 437 → Unicode: the characters of the VGA font, for text-mode
/// screen dumps and for typing characters of other keyboard layouts.
pub const CP437: [char; 256] = [
    ' ', '☺', '☻', '♥', '♦', '♣', '♠', '•', '◘', '○', '◙', '♂', '♀', '♪', '♫', '☼',
    '►', '◄', '↕', '‼', '¶', '§', '▬', '↨', '↑', '↓', '→', '←', '∟', '↔', '▲', '▼',
    ' ', '!', '"', '#', '$', '%', '&', '\'', '(', ')', '*', '+', ',', '-', '.', '/',
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ':', ';', '<', '=', '>', '?',
    '@', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O',
    'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '[', '\\', ']', '^', '_',
    '`', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o',
    'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z', '{', '|', '}', '~', '⌂',
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å',
    'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ',
    'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»',
    '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐',
    '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧',
    '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀',
    'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩',
    '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', ' ',
];

// Memory Map Addresses
pub const ADDR_VGA_GRAPHICS: usize = 0xA0000;
pub const ADDR_VGA_TEXT: usize = 0xB8000;
pub const SIZE_GRAPHICS: usize = 0x10000; // 64KB A0000..AFFFF window (covers modes 13h, 12h, etc.)
pub const SIZE_TEXT: usize = 32 * 1024; // 32kB to cover CGA modes too
pub const BDA_CURSOR_POS: usize = 0x0450; // Base for Page 0. Page n = 0x450 + n*2
pub const BDA_CURSOR_MODE: usize = 0x0460;
pub const MAX_COLS: u8 = 80;
pub const MAX_ROWS: u8 = 25;

// The IBM EGA and VGA ROM fonts (see assets/README.md).
static FONT_8X16: &[u8] = include_bytes!("assets/IBM_VGA_8x16.bin");
static FONT_8X14: &[u8] = include_bytes!("assets/IBM_EGA_8x14.bin");
static FONT_8X8: &[u8] = include_bytes!("assets/IBM_VGA_8x8.bin");
/// The glyphs that differ in a 9-dot wide character cell: a character
/// code, then its glyph, for each; a 0 ends the table.
pub static FONT_9X14_ALTERNATE: &[u8] = include_bytes!("assets/IBM_EGA_9x14_alt.bin");
pub static FONT_9X16_ALTERNATE: &[u8] = include_bytes!("assets/IBM_VGA_9x16_alt.bin");

/// The VGA's 8x16 font: 256 CP437 glyphs of 16 bytes, one per row, the
/// leftmost pixel in bit 7.
pub fn font_8x16() -> &'static [u8] {
    FONT_8X16
}

/// The EGA's 8x14 font, laid out like `font_8x16`.
pub fn font_8x14() -> &'static [u8] {
    FONT_8X14
}

/// The VGA's 8x8 font, laid out like `font_8x16`.
pub fn font_8x8() -> &'static [u8] {
    FONT_8X8
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum VideoMode {
    Text40x25 = 0x00,
    Text40x25Color = 0x01,
    Text80x25 = 0x02,
    Text80x25Color = 0x03,
    Cga320x200Color = 0x04,
    #[allow(dead_code)]
    Cga320x200 = 0x05, // I can't be bothered and just treat it as Color too
    Cga640x200 = 0x06,
    /// The monochrome text mode of the MDA and the Hercules card: 80x25 in
    /// 9x14 cells at B0000h.
    Mono80x25 = 0x07,
    /// The Tandy 1000's and PCjr's 16 colours at 160x200 and 320x200, two
    /// pixels a byte, and 4 colours at 640x200 in pairs of bytes (see
    /// tandy.rs).
    Tandy160x200x16 = 0x08,
    Tandy320x200x16 = 0x09,
    Tandy640x200x4 = 0x0A,
    Ega320x200 = 0x0D,  // EGA planar, 16 colors
    Ega640x200 = 0x0E,  // EGA planar, 16 colors
    /// The EGA's monochrome graphics: 640x350 in planes 0 and 2, the video
    /// and the intensity.
    Ega640x350Mono = 0x0F,
    Ega640x350 = 0x10,  // EGA planar, 16 colors
    /// The VGA's 640x480 in two colors: plane 0.
    Vga640x480Mono = 0x11,
    Vga640x480 = 0x12,  // VGA planar, 16 colors
    Graphics320x200 = 0x13,
    /// The Hercules card's 720x348 graphics, which programs set with its
    /// registers; the BIOS knows nothing of it. Never written to the BIOS
    /// data area.
    HercGraphics = 0xFE,
    /// A VESA mode: which one, and its size, are in `Bus::vbe`. Never
    /// written to the BIOS data area.
    Vesa = 0xFF,
}

impl VideoMode {
    /// A text mode.
    pub fn is_text(self) -> bool {
        matches!(
            self,
            VideoMode::Text40x25 | VideoMode::Text40x25Color | VideoMode::Text80x25 | VideoMode::Text80x25Color | VideoMode::Mono80x25
        )
    }

    pub fn is_planar(self) -> bool {
        matches!(
            self,
            VideoMode::Ega320x200
                | VideoMode::Ega640x200
                | VideoMode::Ega640x350
                | VideoMode::Ega640x350Mono
                | VideoMode::Vga640x480
                | VideoMode::Vga640x480Mono
        )
    }

    /// Dimensions for each mode in pixels (width, height).
    pub fn dimensions(self) -> (usize, usize) {
        match self {
            VideoMode::Text40x25 | VideoMode::Text40x25Color => (320, 200),
            VideoMode::Text80x25 | VideoMode::Text80x25Color => (640, 400),
            VideoMode::Cga320x200Color | VideoMode::Cga320x200 => (320, 200),
            VideoMode::Cga640x200 => (640, 200),
            VideoMode::Mono80x25 => (720, 350),
            VideoMode::Tandy160x200x16 => (160, 200),
            VideoMode::Tandy320x200x16 => (320, 200),
            VideoMode::Tandy640x200x4 => (640, 200),
            VideoMode::HercGraphics => hercules::GRAPHICS_SIZE,
            VideoMode::Ega320x200 => (320, 200),
            VideoMode::Ega640x200 => (640, 200),
            VideoMode::Ega640x350 | VideoMode::Ega640x350Mono => (640, 350),
            VideoMode::Vga640x480 | VideoMode::Vga640x480Mono => (640, 480),
            VideoMode::Graphics320x200 => (320, 200),
            // The mode's size is in `Bus::vbe`; see `Bus::display_size`.
            VideoMode::Vesa => (640, 480),
        }
    }
}

/// A picture as the screen shows it: RGBA8 pixels, row by row.
#[derive(Debug)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Every pixel of the picture is one of a block of 2x2 the same, as
    /// the 256-color renderer draws 320x200: the picture is all there at
    /// half the size (which the window may show instead, `display`).
    pub doubled: bool,
    /// Coverage distinguishes same-colour overlays from untouched pixels.
    overlay: Option<Vec<u8>>,
    /// The pixels that Windows' cursor set, by their index in the
    /// picture, in rising order (`draw_cursors`, and `power::apply` where
    /// an effect moves them). A 3D card's picture that only the GPU has
    /// isn't in the frame under the cursor, so a cursor's pixel can have
    /// the colour the frame had there (`render::overlay::band`).
    pub cursor_pixels: Vec<u32>,
    /// What the rows were drawn from, where the renderer keeps it (see
    /// `DrawnFrom`).
    drawn_from: DrawnFrom,
}

/// A copy is the picture: what the rows were drawn from stays with the
/// frame the renderer draws into, as anything may be drawn over a copy.
impl Clone for Frame {
    fn clone(&self) -> Self {
        Self {
            doubled: self.doubled,
            overlay: self.overlay.clone(),
            ..Self::from_rgba(self.width, self.height, self.rgba.clone())
        }
    }

    fn clone_from(&mut self, source: &Self) {
        (self.width, self.height, self.doubled) = (source.width, source.height, source.doubled);
        self.rgba.clone_from(&source.rgba);
        if let Some(mask) = &mut self.overlay {
            // Keep the tracking buffer for the next composition, but clear
            // its coverage because these pixels are the restored base.
            mask.resize(source.width as usize * source.height as usize, 0);
            mask.fill(0);
        } else {
            self.overlay = source.overlay.clone();
        }
        self.cursor_pixels.clear();
        self.drawn_from = DrawnFrom::default();
    }
}

/// Frames are the same picture if their pixels are.
impl PartialEq for Frame {
    fn eq(&self, other: &Self) -> bool {
        (self.width, self.height) == (other.width, other.height) && self.rgba == other.rgba
    }
}

impl Eq for Frame {}

/// What the 256-color, the 16-color, the CGA's composite or the VESA
/// renderer drew a frame's rows from: the colors and the shape (`key`),
/// and each row's source as the CRTC scanned it out (the 256-color
/// renderer's color indices, the 16-color one's plane bytes, the
/// composite one's 80 bytes of video memory a line, the VESA one's
/// pixels). Rows it would draw the same again are left as they are, which
/// spares converting a picture a program keeps writing, or flips to a
/// page that looks the same, without changing what shows, as DOSBox's
/// renderer compares its lines.
/// Empty where the frame holds anything else.
#[derive(Clone, Debug, Default)]
struct DrawnFrom {
    key: Vec<u8>,
    rows: Vec<u8>,
    changed: std::ops::Range<usize>,
    line: Vec<u8>,
}

impl DrawnFrom {
    /// Make room for `len` bytes of rows drawn under `key`, forgetting the
    /// rows kept under another key. True if the rows kept are still those
    /// on the canvas.
    fn reuse(&mut self, key: &[u8], len: usize) -> bool {
        self.changed = 0..0;
        if self.key != key {
            self.key.clear();
            self.key.extend_from_slice(key);
            self.rows.clear();
        }
        let known = self.rows.len() == len;
        self.rows.resize(len, 0);
        known
    }

    fn changed(&mut self, rows: std::ops::Range<usize>) {
        if self.changed.is_empty() {
            self.changed = rows;
        } else if !rows.is_empty() {
            self.changed.start = self.changed.start.min(rows.start);
            self.changed.end = self.changed.end.max(rows.end);
        }
    }
}

impl Frame {
    pub fn new(width: u32, height: u32) -> Self {
        Self::from_rgba(width, height, [0, 0, 0, 255].repeat((width * height) as usize))
    }

    /// A frame of `width` x `height` pixels `rgb`.
    pub fn from_rgb(width: u32, height: u32, rgb: Vec<u8>) -> Self {
        assert_eq!(rgb.len(), (width * height) as usize * 3);
        let rgba = rgb
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect();
        Self::from_rgba(width, height, rgba)
    }

    /// A frame of `width` x `height` pixels `rgba`.
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        assert_eq!(rgba.len(), (width * height) as usize * 4);
        Self {
            width,
            height,
            rgba,
            doubled: false,
            overlay: None,
            cursor_pixels: Vec::new(),
            drawn_from: DrawnFrom::default(),
        }
    }

    /// Paint the whole picture an opaque colour.
    pub fn clear(&mut self, [r, g, b]: [u8; 3]) {
        self.fill([r, g, b, 255]);
        if let Some(mask) = &mut self.overlay {
            mask.fill(0);
        }
    }

    /// Paint every pixel `pixel`, its alpha too. The renderers that keep
    /// what they drew rows from (`DrawnFrom`) draw every row again after
    /// it, as the rows they kept are gone.
    pub fn fill(&mut self, pixel: [u8; 4]) {
        self.rgba.as_chunks_mut::<4>().0.fill(pixel);
        self.drawn_from = DrawnFrom::default();
    }

    /// Make the frame `width` x `height`. True if that changed its size;
    /// it is black then.
    pub fn resize(&mut self, width: u32, height: u32) -> bool {
        if (width, height) == (self.width, self.height) {
            return false;
        }
        let track_overlays = self.overlay.is_some();
        *self = Self::new(width, height);
        self.track_overlays(track_overlays);
        true
    }

    /// Track pixels drawn over this frame even when their colour is unchanged.
    pub fn track_overlays(&mut self, enabled: bool) {
        if enabled {
            self.overlay
                .get_or_insert_with(|| vec![0; self.width as usize * self.height as usize]);
        } else {
            self.overlay = None;
        }
    }

    /// Mark one pixel as an overlay, even if it keeps its current colour.
    pub fn mark_overlay(&mut self, x: usize, y: usize) {
        if let Some(mask) = &mut self.overlay
            && x < self.width as usize
            && y < self.height as usize
        {
            mask[y * self.width as usize + x] = 1;
        }
    }

    /// Mark a rectangle as overlay coverage, clipped to this frame.
    pub fn mark_overlay_rect(
        &mut self,
        x: usize,
        y: usize,
        width: usize,
        height: usize,
    ) {
        for row in y..y.saturating_add(height).min(self.height as usize) {
            let start = row * self.width as usize + x.min(self.width as usize);
            let end = row * self.width as usize + x.saturating_add(width).min(self.width as usize);
            if let Some(mask) = &mut self.overlay {
                mask[start..end].fill(1);
            }
        }
    }

    /// Coverage bytes in row-major order when overlay tracking is enabled.
    pub fn overlay_mask(&self) -> Option<&[u8]> {
        self.overlay.as_deref()
    }

    /// Copy a band from a complete picture. A geometry change copies the
    /// whole picture instead. The returned band is what was copied.
    pub fn copy_rows_from(
        &mut self,
        source: &Self,
        rows: std::ops::Range<usize>,
    ) -> std::ops::Range<usize> {
        assert!(rows.start <= rows.end && rows.end <= source.height as usize);
        if (self.width, self.height) != (source.width, source.height) {
            self.clone_from(source);
            return 0..source.height as usize;
        }
        let bytes = source.width as usize * 4;
        let band = rows.start * bytes..rows.end * bytes;
        self.rgba[band.clone()].copy_from_slice(&source.rgba[band]);
        if let Some(mask) = &mut self.overlay {
            mask[rows.start * source.width as usize..rows.end * source.width as usize].fill(0);
        }
        self.doubled = source.doubled;
        self.drawn_from = DrawnFrom::default();
        rows
    }
}

/// The rows (of `row_bytes` each) from the first to the last that differ
/// between two pictures of the same size, if any do.
pub fn changed_rows(old: &[u8], new: &[u8], row_bytes: usize) -> Option<std::ops::Range<usize>> {
    let pairs = || old.chunks_exact(row_bytes).zip(new.chunks_exact(row_bytes));
    let first = pairs().position(|(a, b)| a != b)?;
    let last = pairs().rposition(|(a, b)| a != b)?;
    Some(first..last + 1)
}

/// Compare only a band known to contain every possible change since
/// `old`. The caller must include changes from any frames it skipped.
pub fn changed_rows_in(
    old: &[u8],
    new: &[u8],
    row_bytes: usize,
    rows: std::ops::Range<usize>,
) -> Option<std::ops::Range<usize>> {
    if rows.is_empty() || row_bytes == 0 {
        return None;
    }
    let band = rows.start * row_bytes..rows.end * row_bytes;
    changed_rows(&old[band.clone()], &new[band], row_bytes)
        .map(|changed| changed.start + rows.start..changed.end + rows.start)
}

/// The size of the picture of the current video mode: 640x400 for the
/// text and CGA modes, and for the others their size, doubled in each
/// direction where it is small (mode 13h's 320x200 is 640x400, mode 12h
/// 640x480, a 320x240 "mode X" 640x480).
pub fn frame_size(bus: &Bus) -> (u32, u32) {
    // A 3dfx card showing its picture instead of the VGA's.
    if let Some(v) = &bus.voodoo
        && v.output()
    {
        return v.picture_size();
    }
    match bus.video_mode {
        VideoMode::Graphics320x200
        | VideoMode::Ega320x200
        | VideoMode::Ega640x200
        | VideoMode::Ega640x350
        | VideoMode::Ega640x350Mono
        | VideoMode::Vga640x480
        | VideoMode::Vga640x480Mono => {
            let (width, rows) = bus.vga.graphics_size();
            let width = if width < 400 { width * 2 } else { width };
            let rows = if rows < 300 { rows * 2 } else { rows };
            (width as u32, rows as u32)
        }
        VideoMode::Vesa => bus.vbe.frame_size().unwrap_or((SCREEN_WIDTH, SCREEN_HEIGHT)),
        VideoMode::HercGraphics => {
            let (width, height, ..) = bus.vga.herc_graphics_shape();
            (width as u32, height as u32)
        }
        // Text: its characters across, and the scanlines the CRTC shows
        // (the EGA's 350, the VGA's 400; the CGA's 200 scanned twice).
        _ => match text::geometry(bus) {
            Some(g) if !bus.vga.adapter.cga_like() => {
                let lines = bus.vga.peek_timing().display.clamp(200, 600);
                ((g.cols * g.cell_w()) as u32, lines)
            }
            _ => (SCREEN_WIDTH, SCREEN_HEIGHT),
        },
    }
}

/// Draw the rows the VGA marked dirty into `frame`, which must be
/// `frame_size` big.
pub fn render_screen(frame: &mut Frame, bus: &Bus) {
    render_screen_rows(frame, bus);
}

/// Draw the dirty picture and return the band its decoder may have
/// changed. Rows outside the band retain their previous pixels. Cached
/// decoders report only the rows they actually repaint, including scaled
/// copies. Other renderers conservatively include everything they touch.
pub fn render_screen_rows(frame: &mut Frame, bus: &Bus) -> std::ops::Range<usize> {
    if let Some(v) = &bus.voodoo
        && v.output()
    {
        // Unless the OpenGL renderer draws it.
        if v.picture_wanted() {
            frame.drawn_from = DrawnFrom::default();
            frame.doubled = false;
            v.render(&mut frame.rgba, frame.width as usize);
            return 0..frame.height as usize;
        }
        return 0..0;
    }
    // Re-render only the rows the VGA has marked dirty since the last call.
    // For the common case of a shell prompt blinking or one line of output,
    // this is one or two character rows out of 25 — orders of magnitude less
    // work than re-rendering the whole screen.
    let width = frame.width as usize;
    let y_min = bus.vga.dirty_y_min.min(frame.height) as usize;
    let y_max = bus.vga.dirty_y_max.min(frame.height) as usize;
    if y_min >= y_max {
        return 0..0;
    }
    // The VGA's Screen Off bit: a black picture. Turning the screen back
    // on marks it all dirty, and the decoders' caches go, so it is drawn
    // whole again.
    if bus.vga.screen_off() {
        frame.drawn_from = DrawnFrom::default();
        frame.doubled = false;
        frame.rgba.as_chunks_mut::<4>().0.fill([0, 0, 0, 255]);
        return 0..frame.height as usize;
    }

    // The 256-color renderer covers every pixel, and leaves the rows it
    // would draw the same as they are.
    if bus.video_mode == VideoMode::Graphics320x200
        && let Some(bpp) = bus.vga.et4000.hicolor().filter(|_| bus.vga.adapter.is_et4000())
    {
        frame.drawn_from = DrawnFrom::default();
        frame.doubled = false;
        render_hicolor(&mut frame.rgba, width, &bus.vga.vram_graphics, bus, bpp);
        return 0..frame.height as usize;
    }
    if bus.video_mode == VideoMode::Graphics320x200 && !bus.vga.adapter.gate_array() {
        let (w, rows) = bus.vga.graphics_size();
        let candidates = if bus.mode13_scanout_is_linear() {
            y_min..y_max
        } else {
            0..frame.height as usize
        };
        render_graphics_mode(
            &mut frame.rgba,
            width,
            (w, rows),
            bus,
            candidates,
            &mut frame.drawn_from,
        );
        frame.doubled = (frame.width as usize, frame.height as usize) == (2 * w, 2 * rows);
        return frame.drawn_from.changed.clone();
    }
    // So does the 16-color one.
    if bus.video_mode.is_planar() && !bus.vga.adapter.gate_array() {
        let (w, rows) = bus.vga.graphics_size();
        render_planar(&mut frame.rgba, width, &bus.vga.vram_graphics, bus, &mut frame.drawn_from);
        frame.doubled = (frame.width as usize, frame.height as usize) == (2 * w, 2 * rows);
        return frame.drawn_from.changed.clone();
    }
    // And the CGA's graphics on a composite monitor, at 640x400.
    if matches!(bus.video_mode, VideoMode::Cga320x200Color | VideoMode::Cga320x200 | VideoMode::Cga640x200)
        && !bus.vga.adapter.gate_array()
        && bus.vga.composite_decoder().is_some()
        && cga_start(bus).is_some()
        && (frame.width, frame.height) == (SCREEN_WIDTH, SCREEN_HEIGHT)
    {
        frame.doubled = false;
        let vram = &bus.vga.vram_text;
        if bus.video_mode == VideoMode::Cga640x200 {
            render_cga_mode6(&mut frame.rgba, vram, bus, &mut frame.drawn_from);
        } else {
            render_cga_mode4(&mut frame.rgba, vram, bus, &mut frame.drawn_from);
        }
        return frame.drawn_from.changed.clone();
    }
    // And a VESA mode with nothing drawn over its pixels.
    if bus.video_mode == VideoMode::Vesa && bus.vbe.mode.is_some() && !vbe_overlaid(bus) {
        frame.doubled = false;
        render_vbe_rows(
            &mut frame.rgba,
            width,
            y_min..y_max,
            bus,
            &mut frame.drawn_from,
        );
        return frame.drawn_from.changed.clone();
    }
    frame.drawn_from = DrawnFrom::default();
    frame.doubled = false;

    // Black-fill just the dirty band. Renderers either fully cover this band
    // or leave a sub-row gap that we want to appear black.
    let row_bytes = width * 4;
    frame.rgba[y_min * row_bytes..y_max * row_bytes]
        .as_chunks_mut::<4>().0.fill([0, 0, 0, 255]);
    let canvas = &mut frame.rgba[..];

    // The Tandy's and PCjr's video shows system memory.
    if bus.vga.adapter.gate_array() {
        match text::geometry(bus) {
            Some(geometry) => text::render(canvas, width, bus, &geometry, y_min, y_max, bus.display_mem()),
            None => tandy::render_graphics(canvas, bus),
        }
        return if text::geometry(bus).is_some() {
            y_min..y_max
        } else {
            0..frame.height as usize
        };
    }

    match bus.video_mode {
        // Drawn above.
        VideoMode::Graphics320x200 => {}
        VideoMode::Cga320x200Color | VideoMode::Cga320x200 => {
            render_cga_mode4(canvas, &bus.vga.vram_text, bus, &mut DrawnFrom::default())
        }
        VideoMode::Cga640x200 => render_cga_mode6(canvas, &bus.vga.vram_text, bus, &mut DrawnFrom::default()),
        // Text renderers honour the dirty row band so a single-line shell
        // update only repaints those 16 scanlines instead of the full 80x25.
        VideoMode::Text80x25
        | VideoMode::Text80x25Color
        | VideoMode::Text40x25
        | VideoMode::Text40x25Color
        | VideoMode::Mono80x25 => {
            if let Some(geometry) = text::geometry(bus) {
                text::render(canvas, width, bus, &geometry, y_min, y_max, &bus.vga.vram_text);
            }
        }
        VideoMode::HercGraphics => hercules::render_graphics(canvas, width, &bus.vga),
        // Drawn above.
        VideoMode::Ega320x200
        | VideoMode::Ega640x200
        | VideoMode::Ega640x350
        | VideoMode::Ega640x350Mono
        | VideoMode::Vga640x480
        | VideoMode::Vga640x480Mono => {}
        VideoMode::Vesa => render_vbe(canvas, width, y_min, y_max, bus),
        // Only the gate array has them, which is drawn above.
        VideoMode::Tandy160x200x16 | VideoMode::Tandy320x200x16 | VideoMode::Tandy640x200x4 => {}
    }
    if bus.video_mode.is_text() || bus.video_mode == VideoMode::Vesa {
        y_min..y_max
    } else {
        0..frame.height as usize
    }
}

/// VESA modes: rows of pixels in linear video memory from the display
/// start on, 8-bit through the DAC, or direct color.
fn render_vbe(canvas: &mut [u8], canvas_w: usize, y_min: usize, y_max: usize, bus: &Bus) {
    let vbe = &bus.vbe;
    let Some(mode) = vbe.mode else {
        return;
    };
    let colors = vbe_colors(bus);
    let ramp = vbe_ramp(bus);
    let vram = &vbe.vram;
    let wrap = vram.len() - 1;
    // A Vérité's pixels are in its RISC's byte order.
    let swizzle = vbe.scan_xor;
    let pixel = |off: usize| -> (u8, u8, u8) {
        let off = off ^ swizzle;
        let byte = |i: usize| vram[(off + i) & wrap];
        let word = || byte(0) as u16 | (byte(1) as u16) << 8;
        let five = |v: u16| ((v << 3) | (v >> 2)) as u8;
        match mode.bpp {
            8 => colors[byte(0) as usize],
            15 => {
                let v = word();
                (five(v >> 10 & 31), five(v >> 5 & 31), five(v & 31))
            }
            16 => {
                let v = word();
                let g = v >> 5 & 63;
                (five(v >> 11), ((g << 2) | (g >> 4)) as u8, five(v & 31))
            }
            _ => (byte(2), byte(1), byte(0)),
        }
    };
    let scale = vbe.scale() as usize;
    let bytes = mode.bytes_per_pixel();
    let row_bytes = canvas_w * 4;
    let virge = bus.vga.adapter.is_virge();
    let streams = &bus.virge.streams;
    let start = vbe_start(bus);
    let overlay = virge
        .then(|| streams.overlay(bus.vga.adapter == adapter::Adapter::S3VirgeVx))
        .flatten()
        .filter(|o| o.y < mode.height as u32);
    let overlay_rows = overlay.map(|o| o.rows()).unwrap_or_default();
    // A mach64's video overlay, keyed against the graphics' raw pixels.
    let ati_overlay = bus
        .mach64
        .native
        .then(|| crate::mach64::overlay::Overlay::of(&bus.mach64))
        .flatten();
    let mut line = Vec::new();
    let mut swizzled = Vec::new();
    for fy in y_min..y_max.min(mode.height as usize * scale) {
        let dst = fy * row_bytes;
        // Doubled rows copy the one above.
        if fy % scale != 0 && fy > y_min {
            canvas.copy_within(dst - row_bytes..dst, dst);
            continue;
        }
        let row = start + fy / scale * vbe.pitch as usize;
        let my = (fy / scale) as u32;
        let over = overlay.filter(|o| my >= o.y && my < o.end_y);
        if let Some(o) = over {
            // The mode's row with the overlay over it, then scaled.
            line.clear();
            line.extend((0..mode.width as usize).flat_map(|x| {
                let (r, g, b) = pixel(row + x * bytes);
                [r, g, b]
            }));
            let six_bit = mode.bpp == 8 && !bus.vga.dac_8bit;
            o.draw_row(overlay_rows[(my - o.y) as usize], vram, &mut line, mode.width as u32, six_bit);
        }
        let ati_over = ati_overlay.filter(|o| over.is_none() && o.covers(my));
        if let Some(o) = ati_over {
            line.clear();
            line.extend((0..mode.width as usize).flat_map(|x| {
                let (r, g, b) = pixel(row + x * bytes);
                [r, g, b]
            }));
            let raw = |x: u32| {
                let at = row + x as usize * bytes;
                (0..bytes).map(|i| (vram[(at + i) & wrap] as u32) << (8 * i)).sum()
            };
            o.draw_row(vram, my, &mut line, mode.width as u32, raw);
        }
        let overlaid = over.is_some() || ati_over.is_some();
        let src_len = mode.width as usize * bytes;
        let out_len = mode.width as usize * scale * 4;
        if !overlaid
            && row + src_len <= wrap + 1
            && wrap < vram.len()
            && dst + out_len <= canvas.len()
        {
            // A row that doesn't wrap around the memory, its pixels
            // converted a depth at a time; a Vérité's in its RISC's byte
            // order put in the host's first.
            let mut src = &vram[row..row + src_len];
            if swizzle != 0 {
                swizzled.clear();
                swizzled.extend((row..row + src_len).map(|i| vram[(i ^ swizzle) & wrap]));
                src = &swizzled;
            }
            vbe_convert(
                src,
                &mut canvas[dst..dst + out_len],
                mode.bpp,
                scale,
                &colors,
            );
        } else {
            for x in 0..mode.width as usize {
                let rgb = if overlaid {
                    (line[x * 3], line[x * 3 + 1], line[x * 3 + 2])
                } else {
                    pixel(row + x * bytes)
                };
                for dx in 0..scale {
                    let i = dst + (x * scale + dx) * 4;
                    canvas[i] = rgb.0;
                    canvas[i + 1] = rgb.1;
                    canvas[i + 2] = rgb.2;
                }
            }
        }
        if let Some([r, g, b]) = &ramp {
            let end = (dst + mode.width as usize * scale * 4).min(canvas.len());
            for pixel in canvas[dst..end].as_chunks_mut::<4>().0 {
                pixel[0] = r[pixel[0] as usize];
                pixel[1] = g[pixel[1] as usize];
                pixel[2] = b[pixel[2] as usize];
            }
        }
        // A Vérité's RAMDAC's cursor over the row.
        if bus.verite.native
            && scale == 1
            && let (Some((ox, oy)), Some(size)) = (bus.verite.dac.cursor_origin(), bus.verite.dac.cursor_size())
            && (oy..oy + size as i32).contains(&(fy as i32))
        {
            let dac = &bus.verite.dac;
            let cy = (fy as i32 - oy) as u32;
            for cx in 0..size {
                let Ok(x) = usize::try_from(ox + cx as i32) else {
                    continue;
                };
                if x >= mode.width as usize || x >= canvas_w {
                    break;
                }
                let i = dst + x * 4;
                let rgb = match dac.cursor_pixel(cx, cy) {
                    crate::verite::ramdac::CursorPixel::Transparent => continue,
                    crate::verite::ramdac::CursorPixel::Colour(n) => dac.cursor_colour(n),
                    crate::verite::ramdac::CursorPixel::Invert => (!canvas[i], !canvas[i + 1], !canvas[i + 2]),
                };
                canvas[i..i + 3].copy_from_slice(&[rgb.0, rgb.1, rgb.2]);
            }
        }
        // A mach64's hardware cursor over the row.
        if let Some(cursor) = bus.mach64.cursor().filter(|_| bus.mach64.native && scale == 1) {
            let cy = fy as i32 - cursor.y;
            if (0..cursor.rows as i32).contains(&cy) {
                let palette = |i: u8| colors[i as usize];
                let palette: Option<&dyn Fn(u8) -> (u8, u8, u8)> =
                    (mode.bpp == 8).then_some(&palette);
                let colour = [
                    bus.mach64.cursor_colour(0, palette),
                    bus.mach64.cursor_colour(1, palette),
                ];
                for cx in cursor.skip..64 {
                    let Ok(x) = usize::try_from(cursor.x + (cx - cursor.skip) as i32) else {
                        continue;
                    };
                    if x >= mode.width as usize || x >= canvas_w {
                        break;
                    }
                    let i = dst + x * 4;
                    let rgb = match cursor.pixel(vram, cx, cy as u32) {
                        crate::mach64::CursorPixel::Transparent => continue,
                        crate::mach64::CursorPixel::Colour(n) => colour[n as usize],
                        crate::mach64::CursorPixel::Invert => {
                            (!canvas[i], !canvas[i + 1], !canvas[i + 2])
                        }
                    };
                    canvas[i..i + 3].copy_from_slice(&[rgb.0, rgb.1, rgb.2]);
                }
            }
        }
        // An S3's hardware cursor over the row.
        if let Some(cursor) = bus.vga.s3.cursor().filter(|_| bus.vga.adapter.is_s3() && scale == 1) {
            let y = fy as u32;
            if y < cursor.y || y >= cursor.y + 64 - cursor.skip_y {
                continue;
            }
            let cy = y - cursor.y + cursor.skip_y;
            let s3 = &bus.vga.s3;
            let color = |stack: &[u8; 4]| -> (u8, u8, u8) {
                match mode.bpp {
                    8 => colors[stack[0] as usize],
                    15 | 16 => {
                        let v = u16::from_le_bytes([stack[0], stack[1]]);
                        let five = |v: u16| ((v << 3) | (v >> 2)) as u8;
                        if mode.bpp == 15 {
                            (five(v >> 10 & 31), five(v >> 5 & 31), five(v & 31))
                        } else {
                            let g = v >> 5 & 63;
                            (five(v >> 11), ((g << 2) | (g >> 4)) as u8, five(v & 31))
                        }
                    }
                    _ => (stack[2], stack[1], stack[0]),
                }
            };
            let (fg, bg) = (color(&s3.cursor_fg), color(&s3.cursor_bg));
            for cx in cursor.skip_x..64 {
                let x = (cursor.x + cx - cursor.skip_x) as usize;
                if x >= mode.width as usize || x >= canvas_w {
                    break;
                }
                let i = dst + x * 4;
                let rgb = match cursor.pixel(vram, cx, cy) {
                    s3::CursorPixel::Transparent => continue,
                    s3::CursorPixel::Foreground => fg,
                    s3::CursorPixel::Background => bg,
                    s3::CursorPixel::Invert if mode.bpp == 8 => colors[!vram[(row + x) & wrap] as usize],
                    s3::CursorPixel::Invert => (!canvas[i], !canvas[i + 1], !canvas[i + 2]),
                };
                canvas[i] = rgb.0;
                canvas[i + 1] = rgb.1;
                canvas[i + 2] = rgb.2;
            }
        }
    }
}

/// The colours of a VESA mode's 8-bit pixels: a ToadForce's own mode
/// has the card's palette, the others the VGA's DAC.
fn vbe_colors(bus: &Bus) -> [(u8, u8, u8); 256] {
    match bus.toadforce_palette() {
        Some(palette) => palette.map(|c| ((c >> 16) as u8, (c >> 8) as u8, c as u8)),
        None => std::array::from_fn(|i| bus.vga.get_rgb(i as u8 & bus.vga.dac_mask)),
    }
}

/// A ToadForce's gamma ramp and the screen's own gamma
/// (`toadforce_gamma`), which its modes of direct colour go through: a
/// table for red, green and blue.
fn vbe_ramp(bus: &Bus) -> Option<[[u8; 256]; 3]> {
    bus.toadforce_gamma().map(|ramp| {
        let [mut r, mut g, mut b] = [[0u8; 256]; 3];
        for (i, &c) in ramp.iter().enumerate() {
            [r[i], g[i], b[i]] = [(c >> 16) as u8, (c >> 8) as u8, c as u8];
        }
        [r, g, b]
    })
}

/// Where a VESA mode's picture starts in video memory. A ViRGE's
/// streams processor in full streams mode shows the primary stream from
/// its own frame buffer address (S3D Toolkit programs flip pages with
/// it), and the secondary stream goes over it.
fn vbe_start(bus: &Bus) -> usize {
    if bus.virge_full_streams() {
        bus.virge.streams.primary_address() as usize
    } else {
        bus.vbe.latched_start as usize
    }
}

/// Whether anything is drawn over a VESA mode's pixels on their way to
/// the picture: a ViRGE's or a mach64's video overlay, or a Vérité's,
/// a mach64's or an S3's hardware cursor (`render_vbe`).
fn vbe_overlaid(bus: &Bus) -> bool {
    let virge_overlay = bus.vga.adapter.is_virge()
        && bus
            .virge
            .streams
            .overlay(bus.vga.adapter == adapter::Adapter::S3VirgeVx)
            .is_some();
    let ati = bus.mach64.native
        && (crate::mach64::overlay::Overlay::of(&bus.mach64).is_some()
            || bus.mach64.cursor().is_some());
    let verite_cursor = bus.verite.native && bus.verite.dac.cursor_size().is_some();
    let s3_cursor = bus.vga.adapter.is_s3() && bus.vga.s3.cursor().is_some();
    virge_overlay || ati || verite_cursor || s3_cursor
}

/// The VESA rows `render_vbe_rows` converted since the program started.
/// `/api/status` gives them as `video.vesa_rows.converted`.
pub static VESA_ROWS_CONVERTED: AtomicU64 = AtomicU64::new(0);
/// The VESA rows `render_vbe_rows` kept since the program started, as
/// their pixels were the ones they were drawn from. `/api/status` gives
/// them as `video.vesa_rows.kept`.
pub static VESA_ROWS_KEPT: AtomicU64 = AtomicU64::new(0);

/// A VESA mode with nothing drawn over its pixels (`vbe_overlaid`): the
/// rows of the picture that show the canvas rows `candidates`, each
/// converted only where its pixels differ from those it was drawn from
/// last (`DrawnFrom`), as the 256-colour renderer does. A program that
/// flips between pages that differ in a few rows, or marks the whole
/// screen for a small change, has those rows converted, not the whole
/// picture. Canvas rows below the picture are black.
fn render_vbe_rows(
    canvas: &mut [u8],
    canvas_w: usize,
    candidates: std::ops::Range<usize>,
    bus: &Bus,
    drawn_from: &mut DrawnFrom,
) {
    let vbe = &bus.vbe;
    let Some(mode) = vbe.mode else {
        drawn_from.changed = 0..0;
        return;
    };
    let colors = vbe_colors(bus);
    let ramp = vbe_ramp(bus);
    let (width, height) = (mode.width as usize, mode.height as usize);
    let scale = vbe.scale() as usize;
    let bytes = mode.bytes_per_pixel();
    let src_len = width * bytes;
    let row_bytes = canvas_w * 4;
    let canvas_h = canvas.len().checked_div(row_bytes).unwrap_or(0);
    let out_len = (width * scale * 4).min(row_bytes);

    // The rows drawn before are still there if the format, the shape, the
    // colours of 8-bit pixels and the gamma ramp are the same.
    let mut key = Vec::with_capacity(32 + 2 * 768);
    for value in [
        mode.bpp as usize,
        bytes,
        width,
        height,
        scale,
        canvas_w,
        canvas_h,
    ] {
        key.extend_from_slice(&(value as u32).to_le_bytes());
    }
    if mode.bpp == 8 {
        key.extend(colors.iter().flat_map(|&(r, g, b)| [r, g, b]));
    }
    if let Some(ramp) = &ramp {
        key.push(1);
        key.extend(ramp.iter().flatten());
    }
    let known = drawn_from.reuse(&key, height * src_len);

    // Canvas rows below the picture, black.
    let shown = (height * scale).min(canvas_h);
    let below = if known {
        candidates.start.max(shown)..candidates.end.min(canvas_h)
    } else {
        shown..canvas_h
    };
    let mut changed_rows = 0..0;
    if !below.is_empty() {
        canvas[below.start * row_bytes..below.end * row_bytes]
            .as_chunks_mut::<4>()
            .0
            .fill([0, 0, 0, 255]);
        changed_rows = below;
    }

    let source_rows = if known {
        candidates.start / scale..candidates.end.div_ceil(scale).min(height)
    } else {
        0..height
    };
    let vram = &vbe.vram;
    let wrap = vram.len() - 1;
    // A Vérité's pixels are in its RISC's byte order.
    let swizzle = vbe.scan_xor;
    let start = vbe_start(bus);
    let DrawnFrom {
        rows: cached_rows,
        line,
        changed,
        ..
    } = drawn_from;
    let (mut converted, mut kept) = (0, 0);
    for my in source_rows {
        // The canvas rows showing row my.
        let (first, end) = (my * scale, ((my + 1) * scale).min(canvas_h));
        if first >= end {
            break;
        }
        let row = start + my * vbe.pitch as usize;
        // The row's bytes as `render_vbe` reads them: a row that doesn't
        // wrap around the memory with each byte's address swizzled, one
        // that does with each pixel's.
        let src: &[u8] = if row + src_len <= wrap + 1 {
            if swizzle == 0 {
                &vram[row..row + src_len]
            } else {
                line.clear();
                line.extend((row..row + src_len).map(|i| vram[(i ^ swizzle) & wrap]));
                &line[..]
            }
        } else {
            line.clear();
            for x in 0..width {
                let off = (row + x * bytes) ^ swizzle;
                line.extend((0..bytes).map(|i| vram[(off + i) & wrap]));
            }
            &line[..]
        };
        let drawn = &mut cached_rows[my * src_len..(my + 1) * src_len];
        if known && *drawn == *src {
            kept += 1;
            continue;
        }
        converted += 1;
        drawn.copy_from_slice(src);
        let dst = first * row_bytes;
        vbe_convert(
            src,
            &mut canvas[dst..dst + out_len],
            mode.bpp,
            scale,
            &colors,
        );
        canvas[dst + out_len..dst + row_bytes]
            .as_chunks_mut::<4>()
            .0
            .fill([0, 0, 0, 255]);
        if let Some([r, g, b]) = &ramp {
            for pixel in canvas[dst..dst + out_len].as_chunks_mut::<4>().0 {
                pixel[0] = r[pixel[0] as usize];
                pixel[1] = g[pixel[1] as usize];
                pixel[2] = b[pixel[2] as usize];
            }
        }
        for ty in first + 1..end {
            canvas.copy_within(dst..dst + row_bytes, ty * row_bytes);
        }
        if changed_rows.is_empty() {
            changed_rows = first..end;
        } else {
            changed_rows.start = changed_rows.start.min(first);
            changed_rows.end = changed_rows.end.max(end);
        }
    }
    *changed = changed_rows;
    VESA_ROWS_CONVERTED.fetch_add(converted, Ordering::Relaxed);
    VESA_ROWS_KEPT.fetch_add(kept, Ordering::Relaxed);
}

/// A row of VESA pixels of `bpp` bits in `src` as RGBA into `out`, each
/// `scale` times; 8-bit ones through `colors`.
fn vbe_convert(src: &[u8], out: &mut [u8], bpp: u8, scale: usize, colors: &[(u8, u8, u8); 256]) {
    let five = |v: u16| ((v << 3) | (v >> 2)) as u8;
    match bpp {
        8 => vbe_row::<1>(src, out, scale, |p| colors[p[0] as usize]),
        15 => vbe_row::<2>(src, out, scale, |p| {
            let v = u16::from_le_bytes([p[0], p[1]]);
            (five(v >> 10 & 31), five(v >> 5 & 31), five(v & 31))
        }),
        16 => vbe_row::<2>(src, out, scale, |p| {
            let v = u16::from_le_bytes([p[0], p[1]]);
            let g = v >> 5 & 63;
            (five(v >> 11), ((g << 2) | (g >> 4)) as u8, five(v & 31))
        }),
        _ if bpp.div_ceil(8) == 4 => vbe_row::<4>(src, out, scale, |p| (p[2], p[1], p[0])),
        _ => vbe_row::<3>(src, out, scale, |p| (p[2], p[1], p[0])),
    }
}

/// A row of `B`-byte VBE pixels in `src` as RGB into `out`, each `scale`
/// times, by `rgb`.
#[inline(always)]
fn vbe_row<const B: usize>(src: &[u8], out: &mut [u8], scale: usize, rgb: impl Fn(&[u8; B]) -> (u8, u8, u8)) {
    let pixels = src.as_chunks::<B>().0;
    if scale == 1 {
        for (o, p) in out.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
            let (r, g, b) = rgb(p);
            *o = [r, g, b, 255];
        }
    } else {
        for (o, p) in out.chunks_exact_mut(4 * scale).zip(pixels) {
            let (r, g, b) = rgb(p);
            for px in o.as_chunks_mut::<4>().0 {
                *px = [r, g, b, 255];
            }
        }
    }
}

/// Renderer for the planar 16-color VGA/EGA modes (0Dh, 0Eh, 10h, 12h and
/// variants programs make of them, such as 640x240 with doubled scanlines).
///
/// Reads pixels out of the 4-plane memory layout and runs each 4-bit pixel
/// through the Attribute Controller palette, then the DAC, scaling the
/// picture to the canvas. Covers every pixel of the canvas, and leaves the
/// rows whose plane bytes are those it drew them from last time as they
/// are: a program drawing a sprite marks the whole screen dirty, and only
/// the sprite's rows are converted again.
fn render_planar(canvas: &mut [u8], canvas_w: usize, vram: &[u8], bus: &Bus, drawn_from: &mut DrawnFrom) {
    let (width, rows) = bus.vga.graphics_size();
    // The planes the Color Plane Enable register lets through, and the
    // colour of each pixel value.
    let planes = bus.vga.attribute_regs[0x12] & 0x0F;
    let colors: [(u8, u8, u8); 16] = std::array::from_fn(|pixel| bus.vga.attribute_rgb(pixel as u8 & planes));
    // CRTC Offset (index 0x13) holds bytes-per-scanline / 2 (i.e. words
    // per row). Fall back to width/8 if the game never touched it.
    let offset_reg = bus.vga.offset_words();
    let bytes_per_row = if offset_reg != 0 { offset_reg * 2 } else { width / 8 };
    let base = planar_base_offset(bus);
    let split = bus.vga.split_row();

    let pan = bus.vga.pixel_panning();
    let split_pan = if bus.vga.attribute_regs[0x10] & 0x20 != 0 { 0 } else { pan };

    let canvas_h = canvas.len() / (canvas_w * 4);
    let row_bytes = canvas_w * 4;
    let plane_size = vram.len() / 4;
    // The source pixel of each canvas column, and a row's pixels as
    // values.
    let columns: Vec<usize> = (0..canvas_w).map(|tx| tx * width / canvas_w).collect();
    let mut line = vec![0u8; width + 16];

    // The rows drawn before are still there if the colors, the shape, the
    // panning and the split screen's first row are the same. Each row is
    // kept as the plane bytes it was drawn from: `spans` bytes of each
    // plane. (The split row is in the key because a row that moves across
    // it changes its panning, and its bytes may be the same on both sides.)
    let spans = |pan: usize| (pan % 8 + width).div_ceil(8);
    let span = spans(pan).max(spans(split_pan));
    let mut key = [0u8; 1 + 16 * 3 + 7 * 4];
    key[0] = b'P';
    key[1..49].copy_from_slice(colors.map(|(r, g, b)| [r, g, b]).as_flattened());
    for (value, out) in [
        width,
        rows,
        canvas_w,
        canvas_h,
        pan,
        split_pan,
        split.min(rows),
    ]
    .into_iter()
    .zip(key[49..].as_chunks_mut::<4>().0)
    {
        *out = (value as u32).to_le_bytes();
    }
    let known = drawn_from.reuse(&key, 4 * span * rows);
    let mask = bus.vga.display_address_mask();
    let mut source = vec![0u8; 4 * span];

    // A known cache only needs the VGA's dirty rows checked. Other planar
    // layouts mark the full screen when their writes cannot be mapped safely.
    let rows_to_check = if known {
        bus.vga.dirty_y_min as usize..(bus.vga.dirty_y_max as usize).min(canvas_h)
    } else {
        0..canvas_h
    };
    let mut last_y = usize::MAX;
    let mut last_drawn = false;
    for ty in rows_to_check {
        let y = ty * rows / canvas_h;
        let dst = ty * row_bytes;
        if y == last_y {
            if last_drawn {
                canvas.copy_within(dst - row_bytes..dst, dst);
                drawn_from.changed(ty..ty + 1);
            }
            continue;
        }
        last_y = y;
        // Rows past the split screen's start show VRAM from address 0.
        let (row_base, row, pan) = if y >= split { (0, y - split, split_pan) } else { (base, y, pan) };
        let start = row_base.wrapping_add(row.wrapping_mul(bytes_per_row));
        let first = start.wrapping_add(pan / 8);
        let at = first & mask;
        let in_one_piece = first.wrapping_add(span - 1) & mask == at + span - 1;
        let drawn = &mut drawn_from.rows[y * 4 * span..(y + 1) * 4 * span];
        let mut same = known;
        for ((plane, kept), wrapped) in vram
            .chunks_exact(plane_size)
            .zip(drawn.chunks_exact_mut(span))
            .zip(source.chunks_exact_mut(span))
        {
            // The row's bytes in this plane, gathered where they wrap
            // around the end of the memory the display can reach, at the
            // addresses `planar_row` draws them from.
            let bytes: &[u8] = if in_one_piece {
                &plane[at..at + span]
            } else {
                for (k, byte) in wrapped.iter_mut().enumerate() {
                    *byte = plane[first.wrapping_add(k) & mask];
                }
                wrapped
            };
            if !same || kept != bytes {
                same = false;
                kept.copy_from_slice(bytes);
            }
        }
        last_drawn = !same;
        if same {
            continue;
        }
        drawn_from.changed(ty..ty + 1);
        planar_row(vram, plane_size, mask, start, pan, width, &mut line);
        let out = &mut canvas[dst..dst + row_bytes];
        if canvas_w == 2 * width {
            for (px, &v) in out.as_chunks_mut::<8>().0.iter_mut().zip(&line[..width]) {
                let (r, g, b) = colors[v as usize];
                *px = [r, g, b, 255, r, g, b, 255];
            }
        } else {
            for (px, &x) in out.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
                let (r, g, b) = colors[line[x] as usize];
                *px = [r, g, b, 255];
            }
        }
    }
}

/// Each byte's 8 bits as 8 bytes of 0 or 1, the leftmost pixel (bit 7)
/// first.
const PLANAR_EXPAND: [u64; 256] = {
    let mut table = [0u64; 256];
    let mut b = 0;
    while b < 256 {
        let mut j = 0;
        while j < 8 {
            table[b] |= (((b >> (7 - j)) & 1) as u64) << (8 * j);
            j += 1;
        }
        b += 1;
    }
    table
};

/// The 4-bit values of pixels `pan..pan + width` of the row whose bytes
/// start at `start` in each plane (`planar_pixel`'s), into `line`, which
/// has room for 16 more: 8 pixels from each byte of the four planes.
/// `mask` keeps the address bits the display uses: plane space wraps at the
/// plane's size (64 KiB on a VGA), and earlier when the CRTC takes bits
/// away. Games with smaller back buffers rely on that so page flips near
/// the top of VRAM don't walk into garbage.
fn planar_row(
    vram: &[u8],
    plane_size: usize,
    mask: usize,
    start: usize,
    pan: usize,
    width: usize,
    line: &mut [u8],
) {
    let (first, skip) = (pan / 8, pan % 8);
    let bytes = (skip + width).div_ceil(8);
    // The bytes' pixels one after the other, then moved back by the
    // pixels of the first byte the panning skips: pixel 8k + j of the
    // decoded span is pixel 8k + j - skip of the row.
    for (k, eight) in line[..8 * bytes].as_chunks_mut::<8>().0.iter_mut().enumerate() {
        let at = start.wrapping_add(first + k) & mask;
        let p = |plane: usize| PLANAR_EXPAND[vram[plane * plane_size + at] as usize];
        *eight = (p(0) | p(1) << 1 | p(2) << 2 | p(3) << 3).to_le_bytes();
    }
    if skip != 0 {
        line.copy_within(skip..skip + width, 0);
    }
}

/// An ET4000's HiColor modes: 15 or 16 bits (`bpp`) a pixel through the
/// Sierra DAC, two bytes of the chained planes each, the picture's size
/// from the registers, scaled to the canvas.
fn render_hicolor(canvas: &mut [u8], canvas_w: usize, vram: &[u8], bus: &Bus, bpp: u8) {
    let (width, rows) = bus.vga.graphics_size();
    let plane_size = vram.len() / 4;
    let mask = bus.vga.display_address_mask();
    // Byte `at` of the chip's linear memory.
    let byte = |at: usize| vram[(at & 3) * plane_size + ((at >> 2) & mask)] as u16;
    let start = bus.vga.latched_start_addr * 4;
    let pitch = bus.vga.offset_words() * 8;
    let five = |v: u16| ((v << 3) | (v >> 2)) as u8;
    let canvas_h = canvas.len() / (canvas_w * 4);
    let row_bytes = canvas_w * 4;
    let mut line = vec![[0u8; 3]; width];
    for y in 0..rows {
        let (first, end) = ((y * canvas_h).div_ceil(rows), ((y + 1) * canvas_h).div_ceil(rows).min(canvas_h));
        if first >= end {
            continue;
        }
        let row = start + y * pitch;
        for (x, rgb) in line.iter_mut().enumerate() {
            let v = byte(row + x * 2) | byte(row + x * 2 + 1) << 8;
            *rgb = if bpp == 16 {
                let g = v >> 5 & 63;
                [five(v >> 11), ((g << 2) | (g >> 4)) as u8, five(v & 31)]
            } else {
                [five(v >> 10 & 31), five(v >> 5 & 31), five(v & 31)]
            };
        }
        let dst = &mut canvas[first * row_bytes..(first + 1) * row_bytes];
        for (tx, pixel) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let [r, g, b] = line[tx * width / canvas_w];
            *pixel = [r, g, b, 255];
        }
        for ty in first + 1..end {
            canvas.copy_within(first * row_bytes..(first + 1) * row_bytes, ty * row_bytes);
        }
    }
}

/// Byte offset into each plane where the display controller begins scanning.
/// We read the value the CRTC latched at the last vertical retrace rather
/// than the raw register — games that page-flip mid-frame expect the
/// display to ignore pending writes and only update at vretrace.
fn planar_base_offset(bus: &Bus) -> usize {
    bus.vga.latched_start_addr
}

/// The 4-bit value of pixel (`x`, `y`): a bit from each plane.
#[cfg(test)]
fn planar_pixel(vram: &[u8], bytes_per_row: usize, x: usize, y: usize, base: usize) -> u8 {
    // Plane space wraps at the plane's size (64 KiB on a VGA); games with
    // smaller back buffers rely on that so page flips near the top of VRAM
    // don't walk into garbage.
    let plane_size = vram.len() / 4;
    let byte_offset = (base + y * bytes_per_row + (x / 8)) & (plane_size - 1);
    let bit_pos = 7 - (x % 8) as u8;
    let mut pixel: u8 = 0;
    for plane in 0..4 {
        let bit = (vram[plane * plane_size + byte_offset] >> bit_pos) & 1;
        pixel |= bit << plane;
    }
    pixel
}

/// 256-color modes: mode 13h and the unchained "mode X" family (320x240,
/// 360x480, ...), whatever size the CRTC registers give them, scaled to
/// the canvas, `canvas_w` pixels wide.
fn render_graphics_mode(
    canvas: &mut [u8],
    canvas_w: usize,
    (width, rows): (usize, usize),
    bus: &Bus,
    candidates: std::ops::Range<usize>,
    drawn_from: &mut DrawnFrom,
) {
    // The CRTC scans the 4 planes in parallel: pixel x of a row is in plane
    // x % 4 at Start Address + row * stride + x / 4. With Chain 4 (plain
    // mode 13h) that is where CPU address y * 320 + x lands. Unchained
    // "mode X" games draw into several pages and flip between them with
    // the Start Address.
    let vram = &bus.vga.vram_graphics;
    let start = bus.vga.latched_start_addr;
    let stride = match bus.vga.offset_words() {
        0 => 80,
        words => words * 2,
    };
    // Rows past the split screen's start show VRAM from address 0, and
    // unpanned when the Attribute Mode Control register says so.
    let split = bus.vga.split_row();
    let pan = bus.vga.pixel_panning();
    let split_pan = if bus.vga.attribute_regs[0x10] & 0x20 != 0 { 0 } else { pan };
    // VGA hardware ANDs each pixel with the PEL mask before the DAC lookup.
    let colors: [[u8; 3]; 256] = std::array::from_fn(|i| {
        let (r, g, b) = bus.vga.get_rgb(i as u8 & bus.vga.dac_mask);
        [r, g, b]
    });
    let canvas_h = canvas.len() / (canvas_w * 4);
    let row_bytes = canvas_w * 4;

    // The rows drawn before are still there if the colors and the shape
    // are the same.
    let mut key = [0u8; 256 * 3 + 4 * 4];
    key[..768].copy_from_slice(colors.as_flattened());
    for (value, out) in [width, rows, canvas_w, canvas_h]
        .into_iter()
        .zip(key[768..].as_chunks_mut::<4>().0)
    {
        *out = (value as u32).to_le_bytes();
    }
    let known = drawn_from.reuse(&key, width * rows);
    let first_row = candidates.start * rows / canvas_h;
    let end_row = (candidates.end * rows).div_ceil(canvas_h).min(rows);
    let source_rows = if known { first_row..end_row } else { 0..rows };

    // Keep the scanline for the next frame. This renderer's canvas is
    // either the source width or twice it, so a column map isn't needed.
    let plane_size = vram.len() / 4;
    let mask = bus.vga.display_address_mask();
    drawn_from.line.resize(width, 0);
    let DrawnFrom { rows: cached_rows, line, changed, .. } = drawn_from;
    let mut changed_rows = 0..0;
    for y in source_rows {
        // The canvas rows showing row y.
        let (first, end) = ((y * canvas_h).div_ceil(rows), ((y + 1) * canvas_h).div_ceil(rows).min(canvas_h));
        if first >= end {
            continue;
        }
        let (row, pan) = if y >= split { ((y - split) * stride, split_pan) } else { (start + y * stride, pan) };
        for (x, index) in line.iter_mut().enumerate() {
            let px = x + pan;
            *index = vram[(px & 3) * plane_size + ((row + (px >> 2)) & mask)];
        }
        let drawn = &mut cached_rows[y * width..(y + 1) * width];
        if known && *drawn == line[..] {
            continue;
        }
        drawn.copy_from_slice(line);
        // Source rows advance in order, even across a split screen.
        // Only the first changed row sets the top of the band.
        if changed_rows.is_empty() {
            changed_rows.start = first;
        }
        changed_rows.end = end;
        let dst = &mut canvas[first * row_bytes..(first + 1) * row_bytes];
        if canvas_w == 2 * width {
            // Each pixel twice: its color looked up once.
            for (pair, &index) in dst.as_chunks_mut::<8>().0.iter_mut().zip(line.iter()) {
                let [r, g, b] = colors[index as usize];
                *pair = [r, g, b, 255, r, g, b, 255];
            }
        } else {
            for (pixel, &index) in dst.as_chunks_mut::<4>().0.iter_mut().zip(line.iter()) {
                let [r, g, b] = colors[index as usize];
                *pixel = [r, g, b, 255];
            }
        }
        for ty in first + 1..end {
            canvas.copy_within(first * row_bytes..(first + 1) * row_bytes, ty * row_bytes);
        }
    }
    *changed = changed_rows;
}

/// Where CGA graphics start in memory, and whether they show at all: a
/// CGA's 6845 starts at its Start Address (counted in words) and Mode
/// Control bit 3 turns the picture off; a VGA starts at 0.
fn cga_start(bus: &Bus) -> Option<usize> {
    match *bus.vga.adapter {
        adapter::Adapter::Cga if !bus.vga.cga_video_enabled() => None,
        adapter::Adapter::Cga => Some(bus.vga.latched_start_addr * 2),
        _ => Some(0),
    }
}

/// CGA mode 4/5 (320x200, 4 colors): two bits a pixel, even rows at 0000h
/// and odd rows at 2000h. A VGA takes the four colors from palette
/// registers 0-3, which INT 10h AH=0Bh sets for the background and the
/// palette; a CGA from its Color Select register.
fn render_cga_mode4(canvas: &mut [u8], vram: &[u8], bus: &Bus, drawn_from: &mut DrawnFrom) {
    let Some(start) = cga_start(bus) else { return };
    if let Some(decoder) = bus.vga.composite_decoder() {
        // On a composite monitor: each pixel is two of the card's 640
        // samples a line, and the background is the border too.
        let indices = bus.vga.cga_indices_4();
        let border = bus.vga.cga_color & 0x0F;
        let colors = [4, indices[0], indices[1], indices[2], indices[3]];
        render_cga_composite(canvas, vram, start, decoder, border, &colors, drawn_from, |byte, samples| {
            for p in 0..4 {
                let color = indices[((byte >> (6 - p * 2)) & 3) as usize];
                samples[p * 2] = color;
                samples[p * 2 + 1] = color;
            }
        });
        return;
    }
    let colors: [(u8, u8, u8); 4] = match *bus.vga.adapter {
        adapter::Adapter::Cga => bus.vga.cga_colors_4(),
        _ => std::array::from_fn(|pixel| bus.vga.attribute_rgb(pixel as u8)),
    };

    // Each line's 320 pixels doubled to 640, on two rows.
    let mut line = [0u8; SCREEN_WIDTH as usize * 4];
    for y in 0..200 {
        // Determine memory offset based on interleave
        let bank_offset = if y % 2 == 0 { 0 } else { 0x2000 };
        let line_offset = bank_offset + ((y / 2) * 80);

        for (byte_idx, out) in line.as_chunks_mut::<32>().0.iter_mut().enumerate().take(80) {
            let byte = vram[bank_offset + ((line_offset - bank_offset + start + byte_idx) & 0x1FFF)];
            // 4 pixels per byte (2 bits each), the high bits leftmost.
            for (p, px) in out.as_chunks_mut::<8>().0.iter_mut().enumerate() {
                let (r, g, b) = colors[((byte >> (6 - p * 2)) & 0x03) as usize];
                *px = [r, g, b, 255, r, g, b, 255];
            }
        }
        cga_rows(canvas, &line, y);
    }
}

/// Line `y` of a CGA graphics mode, 640 pixels, on its two rows of the
/// canvas, those of it that fit.
fn cga_rows(canvas: &mut [u8], line: &[u8], y: usize) {
    let row_bytes = SCREEN_WIDTH as usize * 4;
    for target_y in [y * 2, y * 2 + 1] {
        if let Some(row) = canvas.get_mut(target_y * row_bytes..(target_y + 1) * row_bytes) {
            row.copy_from_slice(line);
        }
    }
}

/// CGA mode 6 (640x200, 2 colors): a bit a pixel, interleaved like mode
/// 4, in palette registers 0 and 1 (on a CGA black and the Color Select
/// register's color).
fn render_cga_mode6(canvas: &mut [u8], vram: &[u8], bus: &Bus, drawn_from: &mut DrawnFrom) {
    let Some(start) = cga_start(bus) else { return };
    if let Some(decoder) = bus.vga.composite_decoder() {
        // On a composite monitor: a sample a pixel, in the Color Select
        // register's colour on black; the artifact colours come from the
        // patterns.
        let fg = bus.vga.cga_color & 0x0F;
        render_cga_composite(canvas, vram, start, decoder, 0, &[6, fg], drawn_from, |byte, samples| {
            for (p, sample) in samples.iter_mut().enumerate() {
                *sample = if (byte >> (7 - p)) & 1 != 0 { fg } else { 0 };
            }
        });
        return;
    }
    let [bg, fg] = match *bus.vga.adapter {
        adapter::Adapter::Cga => bus.vga.cga_colors_2(),
        _ => [bus.vga.attribute_rgb(0), bus.vga.attribute_rgb(1)],
    };

    let mut line = [0u8; SCREEN_WIDTH as usize * 4];
    for y in 0..200 {
        let bank_offset = if y % 2 == 0 { 0 } else { 0x2000 };
        let line_offset = bank_offset + ((y / 2) * 80);

        for (byte_idx, out) in line.as_chunks_mut::<32>().0.iter_mut().enumerate().take(80) {
            let byte = vram[bank_offset + ((line_offset - bank_offset + start + byte_idx) & 0x1FFF)];
            // 8 pixels per byte (1 bit each), on two rows (640x400).
            for (p, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (r, g, b) = if (byte >> (7 - p)) & 0x01 == 1 { fg } else { bg };
                *px = [r, g, b, 255];
            }
        }
        cga_rows(canvas, &line, y);
    }
}

/// The CGA's graphics through the composite decoder: each of the 200 lines
/// (interleaved like modes 4 to 6) as the 640 samples `samples` makes of
/// each of its 80 bytes (8 a byte), decoded to 640 pixels and drawn twice
/// for 400 lines. `colors` is all `samples` depends on besides the byte:
/// the mode and its colours. Lines whose 80 bytes, colours, border
/// and decoder are those they were drawn from last time (kept in
/// `drawn_from`) are left as they are.
#[allow(clippy::too_many_arguments)]
fn render_cga_composite(
    canvas: &mut [u8],
    vram: &[u8],
    start: usize,
    decoder: &composite::Decoder,
    border: u8,
    colors: &[u8],
    drawn_from: &mut DrawnFrom,
    samples: impl Fn(u8, &mut [u8]),
) {
    let width = SCREEN_WIDTH as usize;
    // The two CGA callers supply at most five mode/colour bytes.
    debug_assert!(colors.len() <= 5);
    let mut key = [0u8; 4 + 5 + 4];
    let id = decoder.id();
    key[..4].copy_from_slice(&[b'C', border, id[0], id[1]]);
    key[4..4 + colors.len()].copy_from_slice(colors);
    let end = 4 + colors.len();
    key[end..end + 4].copy_from_slice(&(canvas.len() as u32).to_le_bytes());
    let known = drawn_from.reuse(&key[..end + 4], 200 * 80);
    let mut bytes = [0u8; 80];
    let mut line = [0u8; 640];
    let mut rgb = [0u8; 640 * 4];
    for y in 0..200 {
        let bank_offset = if y % 2 == 0 { 0 } else { 0x2000 };
        for (byte_idx, byte) in bytes.iter_mut().enumerate() {
            *byte = vram[bank_offset + ((y / 2 * 80 + start + byte_idx) & 0x1FFF)];
        }
        let drawn = &mut drawn_from.rows[y * 80..(y + 1) * 80];
        if known && *drawn == bytes {
            continue;
        }
        drawn.copy_from_slice(&bytes);
        for (byte, out) in bytes.iter().zip(line.as_chunks_mut::<8>().0) {
            samples(*byte, out);
        }
        decoder.decode_line(&line, border, &mut rgb);
        for dy in 0..2 {
            let row = (y * 2 + dy) * width * 4;
            if row + rgb.len() <= canvas.len() {
                canvas[row..row + rgb.len()].copy_from_slice(&rgb);
                drawn_from.changed(y * 2 + dy..y * 2 + dy + 1);
            }
        }
    }
}

/// Print a character at the BIOS's cursor (`Bus::console_cursor`) and
/// move the cursor on, scrolling at the bottom.
pub fn print_char(bus: &mut Bus, ascii: u8) {
    let (mut col, mut row) = bus.console_cursor();
    match ascii {
        0x0D => {
            // Carriage Return (\r)
            col = 0;
        }
        0x0A => {
            // Line Feed (\n)
            row += 1;
        }
        0x08 => {
            // Backspace
            if col > 0 {
                col -= 1;
                // Visually clear the character
                let offset = (row * 80 + col) * 2;
                bus.text_mem_mut()[offset] = 0x20; // Space
                bus.mark_text_dirty(offset, offset + 2);
            }
        }
        _ => {
            // Print standard character
            let offset = (row * 80 + col) * 2;
            let text = bus.text_mem_mut();
            text[offset] = ascii;
            text[offset + 1] = 0x07; // Light Gray Attribute
            col += 1;
            bus.mark_text_dirty(offset, offset + 2);
        }
    }

    // Handle Line Wrap
    if col >= 80 {
        col = 0;
        row += 1;
    }

    // Handle Scrolling, using the row count from BDA so 80x43 / 80x50 modes
    // get proper scroll behaviour rather than being clamped to 25.
    let rows = bus.text_rows();
    if row >= rows {
        bus.scroll_up();
        row = rows - 1;
    }
    bus.set_console_cursor(col, row);
}

/// The box above the first DOS prompt: the emulator and its version, then
/// `notes`, (label, value) with the value standing out, then the way to
/// the settings and the key of the list of the hotkeys; and `update`
/// under it, in yellow.
pub fn print_banner(cpu: &mut Cpu, notes: &[(String, String)], update: Option<&str>) {
    // Bright cyan, white and yellow on blue, as the rust-dos program has it.
    const FRAME: u8 = 0x1B;
    const TEXT: u8 = 0x1F;
    const HIGHLIGHT: u8 = 0x1E;
    // The widest text inside the frame: a line of 80 would wrap.
    const MAX_WIDTH: usize = 74;

    let title = format!("Rust-DOS v{}", env!("CARGO_PKG_VERSION"));
    let description = format!(" - {}", env!("CARGO_PKG_DESCRIPTION"));
    let mut lines: Vec<Vec<(String, u8)>> = vec![vec![(title, HIGHLIGHT), (description, TEXT)], vec![]];
    lines.extend(notes.iter().map(|(label, value)| {
        let room = MAX_WIDTH.saturating_sub(label.chars().count());
        let value = shorten_note(value, room);
        vec![(label.chars().take(MAX_WIDTH).collect(), TEXT), (value, HIGHLIGHT)]
    }));
    // The settings window's key, as `[hotkeys]` has it.
    lines.push(match cpu.startup.settings_key.clone() {
        Some(key) => vec![
            ("Press ".to_string(), TEXT),
            (key, HIGHLIGHT),
            (" or type ".to_string(), TEXT),
            ("DOSCONFIG".to_string(), HIGHLIGHT),
            (" to open the settings.".to_string(), TEXT),
        ],
        None => vec![
            ("Type ".to_string(), TEXT),
            ("DOSCONFIG".to_string(), HIGHLIGHT),
            (" to open the settings.".to_string(), TEXT),
        ],
    });
    // The list of the hotkeys' key, where the front end has the list.
    if let Some(key) = cpu.startup.help_key.clone() {
        lines.push(vec![
            ("Press ".to_string(), TEXT),
            (key, HIGHLIGHT),
            (" to see the hotkeys.".to_string(), TEXT),
        ]);
    }
    lines.push(vec![
        ("Type ".to_string(), TEXT),
        ("RC".to_string(), HIGHLIGHT),
        (" to run Rat-Commander.".to_string(), TEXT),
    ]);
    let len = |line: &[(String, u8)]| line.iter().map(|(text, _)| text.chars().count()).sum::<usize>();
    let width = lines.iter().map(|line| len(line)).max().unwrap_or(0);

    fn put(cpu: &mut Cpu, text: &str, attr: u8) {
        let cells: Vec<u8> = text.chars().map(|c| crate::keylayout::cp437(c).unwrap_or(b'?')).collect();
        print_cp437(cpu, &cells, attr);
    }
    put(cpu, &format!("╔{}╗", "═".repeat(width + 2)), FRAME);
    print_string(cpu, "\r\n");
    for line in &lines {
        put(cpu, "║ ", FRAME);
        for (text, attr) in line {
            put(cpu, text, *attr);
        }
        put(cpu, &" ".repeat(width - len(line)), TEXT);
        put(cpu, " ║", FRAME);
        print_string(cpu, "\r\n");
    }
    put(cpu, &format!("╚{}╝", "═".repeat(width + 2)), FRAME);
    print_string(cpu, "\r\n");
    if let Some(update) = update {
        put(cpu, update, 0x0E);
        print_string(cpu, "\r\n");
    }
    print_string(cpu, "\r\n");
}

/// `value` in at most `room` characters, for a line of the box above the
/// first prompt: a longer one keeps its end after "...", and a path its
/// root before it too, cut at a separator where one is near
/// ("E:\...\drives\c").
fn shorten_note(value: &str, room: usize) -> String {
    const CUT: &str = "...";
    let chars: Vec<char> = value.chars().collect();
    if chars.len() <= room {
        return value.to_string();
    }
    let is_sep = |c: char| c == '\\' || c == '/';
    // A drive's root ("E:\"), the host's ("/"), or the home folder ("~/").
    let head = match chars.as_slice() {
        [d, ':', s, ..] if d.is_ascii_alphabetic() && is_sep(*s) => 3,
        ['~', s, ..] if is_sep(*s) => 2,
        [s, ..] if is_sep(*s) && chars.get(1).is_none_or(|c| !is_sep(*c)) => 1,
        _ => 0,
    };
    let head = if head + CUT.len() < room { head } else { 0 };
    let budget = room.saturating_sub(head + CUT.len());
    let tail = &chars[chars.len() - budget..];
    // The tail from a separator, where that leaves a folder's name whole
    // and keeps more than the separator.
    let tail = match tail.iter().position(|&c| is_sep(c)) {
        Some(at) if at + 1 < tail.len() => &tail[at..],
        _ => tail,
    };
    let mut shortened: String = chars[..head].iter().collect();
    shortened.push_str(CUT);
    shortened.extend(tail);
    shortened
}

#[cfg(test)]
mod shorten_tests {
    use super::shorten_note;

    #[test]
    fn a_long_path_keeps_its_root_and_its_last_folders() {
        let path = r"E:\Games\eXoDOS\eXo\eXoDOS\Bilingual Adventure (1979)\drives\c";
        assert_eq!(shorten_note(path, 200), path);
        assert_eq!(shorten_note(path, 20), r"E:\...\drives\c");
        assert!(shorten_note(path, 20).chars().count() <= 20);
        assert_eq!(shorten_note("/home/user/games/some/deep/folder", 16), "/.../deep/folder");
        // No separator to cut at: the end, after the dots.
        assert_eq!(shorten_note("abcdefghij", 6), "...hij");
    }
}

/// Print the shell's output, `s` a code page 437 string as `dosstr` has
/// them, as `print_console` does.
pub fn print_string(cpu: &mut Cpu, s: &str) {
    let text: Vec<u8> = s.chars().map(|c| c as u8).collect();
    print_console(cpu, &text);
}

/// Print code page 437 text as COMMAND.COM and programs write it to
/// standard output: through DOS's console, which takes ANSI.SYS's
/// sequences (`console_write`), or into the file a built-in command's
/// output, or its shell's, is redirected to.
pub fn print_console(cpu: &mut Cpu, text: &[u8]) {
    if let Some(captured) = cpu.stdout_capture.as_mut() {
        captured.extend_from_slice(text);
        return;
    }
    if !print_to_shells_file(cpu, 1, text) {
        console_write(cpu, text);
    }
}

/// Run `print` with the shell's standard output on the console, as for a
/// built-in command whose output goes to CON.
pub fn on_console<T>(cpu: &mut Cpu, print: impl FnOnce(&mut Cpu) -> T) -> T {
    let output = cpu.shell_files[1].take();
    let result = print(cpu);
    cpu.shell_files[1] = output;
    result
}

/// Print `s` as COMMAND.COM writes to its standard error, which a `>` on
/// the command line leaves alone.
pub fn print_error(cpu: &mut Cpu, s: &str) {
    let text: Vec<u8> = s.chars().map(|c| c as u8).collect();
    if !print_to_shells_file(cpu, 2, &text) {
        console_write(cpu, &text);
    }
}

/// Write `text` to the running secondary COMMAND.COM's standard output (1)
/// or error (2): false if that is the console (`Cpu::shell_files`).
fn print_to_shells_file(cpu: &mut Cpu, handle: u16, text: &[u8]) -> bool {
    let Some(sft) = cpu.shell_files[handle as usize] else {
        return false;
    };
    if !text.is_empty() {
        let _ = crate::interrupts::int21::write_open_file(cpu, handle, sft, text);
    }
    true
}

/// Print code page 437 characters in the colors of `attr`, as
/// `print_string` prints in light gray.
pub fn print_cp437(cpu: &mut Cpu, text: &[u8], attr: u8) {
    print_cells(cpu, text.iter().copied(), attr);
}

/// Print text of the host, such as a host path, as the code page 437
/// glyphs that show it: `D:\Über` with the Ü as 9Ah, and '?' for a
/// character code page 437 lacks. (`dosstr::encode_cp437` gives a Latin-1
/// letter it lacks its Latin-1 byte instead, for MOUNT to read back;
/// shown, that byte would be another glyph, ø as °.)
pub fn print_host_text(cpu: &mut Cpu, text: &str) {
    let glyphs: Vec<u8> = text
        .chars()
        .map(|c| {
            if c.is_ascii() {
                c as u8
            } else {
                crate::keylayout::cp437(c).unwrap_or(b'?')
            }
        })
        .collect();
    print_cp437(cpu, &glyphs, 0x07);
}

/// Whether console output goes through the video BIOS: in a virtual
/// machine of Windows' 386 enhanced mode (a service in virtual-8086 mode
/// with paging on), whose screen is the machine's own, which the monitor
/// may keep in memory of its own for a window.
fn through_video_bios(cpu: &Cpu) -> bool {
    cpu.v86() && cpu.bus.guest_paging.is_some()
}

/// Whether console output is drawn by the video BIOS's character services
/// rather than into the text cells `draw_cells` writes: in a Windows
/// virtual machine, and in every mode but the 80-column text ones. DOS's
/// console driver writes through INT 10h AH=0Eh, which in a graphics mode
/// draws the font's pixels at the BIOS's cursor and in a 40-column mode
/// lays out 40 cells a row; the cells would land in the picture's memory
/// as stray dots, or in the wrong places. The Hercules card's graphics
/// mode takes the cells: its BIOS knows only mode 7, which the BIOS data
/// area keeps, so the teletype writes 80-column cells into the memory the
/// picture shows.
fn console_by_bios(cpu: &Cpu) -> bool {
    through_video_bios(cpu)
        || !matches!(
            cpu.bus.video_mode,
            VideoMode::Text80x25
                | VideoMode::Text80x25Color
                | VideoMode::Mono80x25
                | VideoMode::HercGraphics
        )
}

/// Clear the screen as CLS does on the console. With ANSI.SYS
/// (`ansi_sys`), MS-DOS's COMMAND.COM writes ESC[2J, which ANSI.SYS
/// carries out (`console_command`): blank in its colours, the cursor home.
/// Without it, COMMAND.COM clears through the video BIOS
/// (`interrupts::clear_screen`).
pub fn console_clear(cpu: &mut Cpu) {
    if !cpu.bus.ansi_sys {
        crate::interrupts::clear_screen(cpu);
        return;
    }
    let bios = console_by_bios(cpu);
    let mut ansi = std::mem::take(&mut cpu.ansi);
    console_command(cpu, bios, &mut ansi, ansi::Command::EraseScreen);
    cpu.ansi = ansi;
}

/// Whether console output in a Windows virtual machine can be written
/// (`int10::output_ready`); always elsewhere.
pub fn console_ready(cpu: &mut Cpu) -> bool {
    !through_video_bios(cpu) || crate::interrupts::int10::output_ready(cpu)
}

/// Write DOS's console output at the cursor, or through the video BIOS
/// where it draws the console (`console_by_bios`). The console takes
/// ANSI.SYS's escape sequences, as DOSBox's does (`ansi`): the text in the
/// colours they set and the cursor where they put it.
pub fn console_write(cpu: &mut Cpu, text: &[u8]) {
    if !through_video_bios(cpu)
        && let Some(console) = cpu.host_console.as_mut()
    {
        console.write(text);
    }
    let bios = console_by_bios(cpu);
    if !cpu.bus.ansi_sys {
        // No ANSI.SYS (`ansi_sys`): ESC is a character like the others.
        return console_text(cpu, bios, text, 0x07);
    }
    let mut ansi = std::mem::take(&mut cpu.ansi);
    let mut run = Vec::new();
    let mut run_attr = ansi.attr;
    for &b in text {
        match ansi.feed(b) {
            ansi::Feed::Text(c) => {
                if run_attr != ansi.attr {
                    console_text(cpu, bios, &std::mem::take(&mut run), run_attr);
                    run_attr = ansi.attr;
                }
                run.push(c);
            }
            ansi::Feed::Held => {}
            ansi::Feed::Command(command) => {
                console_text(cpu, bios, &std::mem::take(&mut run), run_attr);
                run_attr = ansi.attr;
                console_command(cpu, bios, &mut ansi, command);
            }
        }
    }
    console_text(cpu, bios, &run, run_attr);
    cpu.ansi = ansi;
}

/// Console output's characters in `attr`, as `console_write` writes them.
fn console_text(cpu: &mut Cpu, bios: bool, text: &[u8], attr: u8) {
    if text.is_empty() {
        return;
    }
    if !bios {
        draw_cells(cpu, text.iter().copied(), attr);
    } else if through_video_bios(cpu) {
        bios_text(cpu, text, attr);
    } else {
        // The caller has written the text to the host's terminal
        // (`HostConsole`) already, and the teletype writes what it draws
        // there too.
        cpu.screen_only(|cpu| bios_text(cpu, text, attr));
    }
}

/// Console output's characters in `attr`, drawn by the video BIOS at its
/// cursor of the active page.
fn bios_text(cpu: &mut Cpu, text: &[u8], attr: u8) {
    if crate::interrupts::int10::char_graphics(cpu) {
        // In a graphics mode the teletype draws the character in BL's
        // colour, over what an AH=09h before it would draw, so `attr` goes
        // in BL, as DOSBox's console writes it.
        let page = cpu.bus.guest_read_8(0x0462) as u16;
        for &c in text {
            crate::interrupts::video_service(cpu, 0x0E00 | c as u16, page << 8 | attr as u16, 0, 0);
        }
    } else if attr == 0x07 {
        // The BIOS's teletype keeps the attribute the cell has.
        crate::interrupts::teletype(cpu, text);
    } else {
        // Each character with its attribute first (AH=09h), as ANSI.SYS
        // writes it, then on with the teletype.
        for &c in text {
            if !matches!(c, b'\r' | b'\n' | 0x07 | 0x08) {
                let page = cpu.bus.guest_read_8(0x0462) as u16;
                crate::interrupts::video_service(
                    cpu,
                    0x0900 | c as u16,
                    page << 8 | attr as u16,
                    1,
                    0,
                );
            }
            crate::interrupts::teletype(cpu, &[c]);
        }
    }
}

/// Carry out an ANSI.SYS sequence that moves the cursor or erases, on the
/// screen console output goes to.
fn console_command(cpu: &mut Cpu, bios: bool, ansi: &mut ansi::Ansi, command: ansi::Command) {
    use ansi::Command::*;
    let page = cpu.bus.guest_read_8(0x0462);
    let (col, row, cols, rows) = if bios {
        let at = cpu.bus.guest_read_16(0x0450 + 2 * page as u32);
        let cols = cpu.bus.guest_read_16(0x044A).max(1);
        let rows = cpu.bus.guest_read_8(0x0484).max(24) as u16 + 1;
        (at & 0xFF, at >> 8, cols, rows)
    } else {
        let (col, row) = cpu.bus.console_cursor();
        (col as u16, row as u16, 80, cpu.bus.text_rows() as u16)
    };
    let to = match command {
        Position(r, c) => Some((r.min(rows) - 1, c.min(cols) - 1)),
        Up(n) => Some((row.saturating_sub(n), col)),
        Down(n) => Some(((row + n).min(rows - 1), col)),
        Forward(n) => Some((row, (col + n).min(cols - 1))),
        Back(n) => Some((row, col.saturating_sub(n))),
        Save => {
            ansi.saved = (row as u8, col as u8);
            None
        }
        Restore => Some((ansi.saved.0 as u16, ansi.saved.1 as u16)),
        EraseScreen => {
            if bios {
                // MS-DOS 4.0's ANSI.SYS blanks a graphics mode in colour 0
                // (its source), a text mode in its attribute.
                let graphics = crate::interrupts::int10::char_graphics(cpu);
                let bh = (if graphics { 0 } else { ansi.attr } as u16) << 8;
                crate::interrupts::video_service(cpu, 0x0600, bh, 0, (rows - 1) << 8 | (cols - 1));
            } else {
                fill_cells(cpu, 0, rows as usize * 80, ansi.attr);
            }
            Some((0, 0))
        }
        EraseLine => {
            if bios {
                let count = cols - col;
                crate::interrupts::video_service(
                    cpu,
                    0x0920,
                    (page as u16) << 8 | ansi.attr as u16,
                    count,
                    0,
                );
            } else {
                let at = row as usize * 80 + col as usize;
                fill_cells(cpu, at, 80 - col as usize, ansi.attr);
            }
            None
        }
    };
    if let Some((row, col)) = to {
        if bios {
            crate::interrupts::video_service(cpu, 0x0200, (page as u16) << 8, 0, row << 8 | col);
        } else {
            cpu.bus.set_console_cursor(col as usize, row as usize);
        }
    }
}

/// `count` cells of the text screen from cell `at` blanked in `attr`, as
/// `draw_cells` writes them.
fn fill_cells(cpu: &mut Cpu, at: usize, count: usize, attr: u8) {
    let text = cpu.bus.text_mem_mut();
    let end = ((at + count) * 2).min(text.len());
    let start = (at * 2).min(end);
    for (i, byte) in text[start..end].iter_mut().enumerate() {
        *byte = if i % 2 == 0 { 0x20 } else { attr };
    }
    cpu.bus.mark_text_dirty(start, end);
}

/// The column console output goes on at and the width of a line, as
/// `console_write` and `print_cp437` place it: the BIOS's cursor of the
/// active page where the BIOS draws it (`console_by_bios`), `print_char`'s
/// 80 columns from page 0's elsewhere.
pub fn console_column(cpu: &mut Cpu) -> (u16, u16) {
    if console_by_bios(cpu) {
        let page = cpu.bus.guest_read_8(0x0462) as u32;
        let col = cpu.bus.guest_read_8(0x0450 + 2 * page) as u16;
        (col, cpu.bus.guest_read_16(0x044A).max(1))
    } else {
        (cpu.bus.console_cursor().0 as u16, 80)
    }
}

fn print_cells(cpu: &mut Cpu, text: impl Iterator<Item = u8>, attr: u8) {
    // A built-in command's output redirected to a file.
    if let Some(captured) = cpu.stdout_capture.as_mut() {
        captured.extend(text);
        return;
    }
    if cpu.shell_files[1].is_some() {
        let text: Vec<u8> = text.collect();
        print_to_shells_file(cpu, 1, &text);
        return;
    }
    if through_video_bios(cpu) {
        let text: Vec<u8> = text.collect();
        crate::interrupts::teletype(cpu, &text);
        return;
    }
    let text: Vec<u8> = text.collect();
    if let Some(console) = cpu.host_console.as_mut() {
        console.write(&text);
    }
    if console_by_bios(cpu) {
        console_text(cpu, true, &text, attr);
    } else {
        draw_cells(cpu, text.into_iter(), attr);
    }
}

/// Write `text` in `attr` at `print_char`'s cursor, which it moves on,
/// scrolling the screen at its end.
fn draw_cells(cpu: &mut Cpu, text: impl Iterator<Item = u8>, attr: u8) {
    let (mut col, mut row) = cpu.bus.console_cursor();
    let max_cols = 80;
    let max_rows = cpu.bus.text_rows();
    // Text VRAM range written directly below, for the dirty-rect renderer
    let mut touched: Option<(usize, usize)> = None;
    let mut scrolled = false;
    let mut touch = |offset: usize| {
        touched = Some(match touched {
            Some((lo, hi)) => (lo.min(offset), hi.max(offset + 2)),
            None => (offset, offset + 2),
        });
    };

    for c in text {
        match c {
            b'\r' => {
                col = 0;
            }
            b'\n' => {
                row += 1;
            }
            0x08 => {
                // Backspace
                if col > 0 {
                    col -= 1;
                    // Visual Erase (Space + Light Gray)
                    let offset = (row * max_cols + col) * 2;
                    let text = cpu.bus.text_mem_mut();
                    if offset + 1 < text.len() {
                        text[offset] = 0x20;
                        text[offset + 1] = 0x07;
                        touch(offset);
                    }
                }
            }
            _ => {
                // Printable Character
                let offset = (row * max_cols + col) * 2;
                let text = cpu.bus.text_mem_mut();
                if offset + 1 < text.len() {
                    text[offset] = c;
                    text[offset + 1] = attr;
                    touch(offset);
                }
                col += 1;
            }
        }

        // Handle Wrapping
        if col >= max_cols {
            col = 0;
            row += 1;
        }

        // Handle Scrolling
        if row >= max_rows {
            // Scroll Up Logic (Direct Memory Move)
            let row_size = max_cols * 2;
            let screen_size = max_rows * row_size;

            // Shift everything up by one row
            let text = cpu.bus.text_mem_mut();
            text.copy_within(row_size..screen_size, 0);

            // Clear bottom row: spaces in light grey.
            for (i, byte) in text[screen_size - row_size..screen_size].iter_mut().enumerate() {
                *byte = if i % 2 == 0 { 0x20 } else { 0x07 };
            }

            row = max_rows - 1;
            scrolled = true;
        }
    }

    // The BIOS's cursor, where the next output and the prompt go on.
    cpu.bus.set_console_cursor(col, row);

    if scrolled {
        cpu.bus.vga.mark_dirty_full();
    } else if let Some((start, end)) = touched {
        cpu.bus.mark_text_dirty(start, end);
    }
}

/// Saved as its number.
impl crate::savestate::State for VideoMode {
    fn save(&self, w: &mut crate::savestate::Writer) {
        (*self as u8).save(w);
    }
    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        use VideoMode::*;
        const ALL: &[VideoMode] = &[
            Text40x25, Text40x25Color, Text80x25, Text80x25Color, Cga320x200Color, Cga320x200, Cga640x200,
            Mono80x25, Tandy160x200x16, Tandy320x200x16, Tandy640x200x4, Ega320x200, Ega640x200, Ega640x350Mono,
            Ega640x350, Vga640x480Mono, Vga640x480, Graphics320x200, HercGraphics, Vesa,
        ];
        let mut number = 0u8;
        number.load(r)?;
        *self = ALL
            .iter()
            .copied()
            .find(|&m| m as u8 == number)
            .ok_or_else(|| crate::savestate::StateError::Invalid(format!("video mode {:X}h", number)))?;
        Ok(())
    }
}

#[cfg(test)]
mod planar_tests {
    use super::*;
    use crate::bus::Device;

    #[test]
    fn mode_12_redraws_only_rows_changed_by_planar_writes() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.video_mode = VideoMode::Vga640x480;
        bus.vga.set_video_mode(bus.video_mode);
        let mut frame = Frame::new(640, 480);
        render_screen_rows(&mut frame, &bus);
        bus.vga.clear_dirty();
        let previous = frame.rgba.clone();

        bus.vga.io_write(0x3C4, 0x02);
        bus.vga.io_write(0x3C5, 0x01);
        bus.vga.write_graphics(80 * 100, 0xFF);
        assert_eq!(render_screen_rows(&mut frame, &bus), 100..101);
        assert_eq!(&frame.rgba[..100 * 640 * 4], &previous[..100 * 640 * 4]);
        assert_ne!(
            &frame.rgba[100 * 640 * 4..101 * 640 * 4],
            &previous[100 * 640 * 4..101 * 640 * 4]
        );
        assert_eq!(&frame.rgba[101 * 640 * 4..], &previous[101 * 640 * 4..]);
    }

    /// Mode 0Dh with CRTC 17h's bits 0 and 1 as `mode_control` has them:
    /// byte 0 of plane 0 set, all else clear, and the display starting
    /// `start` bytes on. Returns the rows of the picture with a lit pixel
    /// at its left edge.
    fn lit_rows(mode_control: u8, start: u16) -> Vec<usize> {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.video_mode = VideoMode::Ega320x200;
        bus.vga.set_video_mode(bus.video_mode);
        bus.vga.io_write(0x3C4, 0x02);
        bus.vga.io_write(0x3C5, 0x01);
        bus.vga.write_graphics(0, 0xFF);
        bus.vga.io_write(0x3D4, 0x17);
        bus.vga.io_write(0x3D5, mode_control);
        bus.vga.io_write(0x3D4, 0x0C);
        bus.vga.io_write(0x3D5, (start >> 8) as u8);
        bus.vga.io_write(0x3D4, 0x0D);
        bus.vga.io_write(0x3D5, start as u8);
        bus.vga.latch_start_address();
        let mut frame = Frame::new(320, 200);
        render_screen_rows(&mut frame, &bus);
        (0..200)
            .filter(|y| frame.rgba[y * 320 * 4..y * 320 * 4 + 3] != [0, 0, 0])
            .collect()
    }

    #[test]
    fn map13_clear_wraps_the_display_at_8k() {
        // Row 100 of the picture is address 0x2000, which shows byte 0 only
        // if the display wraps there. Prehistorik 2's mode screen scrolls
        // through 8 KB this way.
        let start = 0x2000 - 40 * 100;
        assert_eq!(lit_rows(0xE2, start), [100]);
        assert_eq!(lit_rows(0xE3, start), [0usize; 0]);
    }

    #[test]
    fn map14_clear_wraps_the_display_at_16k() {
        let start = 0x4000 - 40 * 100;
        assert_eq!(lit_rows(0xE1, start), [100]);
        assert_eq!(lit_rows(0xE3, start), [0usize; 0]);
    }

    #[test]
    fn a_row_across_the_map13_wrap_goes_on_from_address_0() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.video_mode = VideoMode::Ega320x200;
        bus.vga.set_video_mode(bus.video_mode);
        bus.vga.io_write(0x3C4, 0x02);
        bus.vga.io_write(0x3C5, 0x01);
        bus.vga.write_graphics(0, 0xFF);
        bus.vga.io_write(0x3D4, 0x17);
        bus.vga.io_write(0x3D5, 0xE2);
        // 4 bytes of the first row lie before the wrap.
        let start = 0x2000 - 4;
        bus.vga.io_write(0x3D4, 0x0C);
        bus.vga.io_write(0x3D5, (start >> 8) as u8);
        bus.vga.io_write(0x3D4, 0x0D);
        bus.vga.io_write(0x3D5, start as u8);
        bus.vga.latch_start_address();
        let mut frame = Frame::new(320, 200);
        render_screen_rows(&mut frame, &bus);
        let lit = |x: usize| frame.rgba[x * 4..x * 4 + 3] != [0, 0, 0];
        assert!(!lit(31));
        assert!((32..40).all(lit));
        assert!(!lit(40));
    }

    #[test]
    fn a_row_carrying_past_the_map13_bit_notices_a_write_above_it() {
        // The address counter goes on from 3FFFh to 4000h, which bit 13
        // doesn't touch: the row's fifth byte is at 4000h, and a frame that
        // compared it at 0000h would keep the old picture.
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.video_mode = VideoMode::Ega320x200;
        bus.vga.set_video_mode(bus.video_mode);
        bus.vga.io_write(0x3C4, 0x02);
        bus.vga.io_write(0x3C5, 0x01);
        bus.vga.io_write(0x3D4, 0x17);
        bus.vga.io_write(0x3D5, 0xE2);
        let start = 0x4000u16 - 4;
        bus.vga.io_write(0x3D4, 0x0C);
        bus.vga.io_write(0x3D5, (start >> 8) as u8);
        bus.vga.io_write(0x3D4, 0x0D);
        bus.vga.io_write(0x3D5, start as u8);
        bus.vga.latch_start_address();
        let mut frame = Frame::new(320, 200);
        render_screen_rows(&mut frame, &bus);
        bus.vga.clear_dirty();

        bus.vga.write_graphics(0x4000, 0xFF);
        render_screen_rows(&mut frame, &bus);
        let lit = |x: usize| frame.rgba[x * 4..x * 4 + 3] != [0, 0, 0];
        assert!(!lit(31));
        assert!((32..40).all(lit));
        assert!(!lit(40));
    }

    #[test]
    fn mode_12_marks_every_row_a_write_shows_in_once_the_display_wraps() {
        // Offset 30h is row 0, and also row 103, at 2030h, once bit 13 is
        // gone. The row of the write alone wouldn't mark that one.
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.video_mode = VideoMode::Vga640x480;
        bus.vga.set_video_mode(bus.video_mode);
        bus.vga.io_write(0x3C4, 0x02);
        bus.vga.io_write(0x3C5, 0x01);
        bus.vga.io_write(0x3D4, 0x17);
        bus.vga.io_write(0x3D5, 0xE2);
        let mut frame = Frame::new(640, 480);
        render_screen_rows(&mut frame, &bus);
        bus.vga.clear_dirty();

        bus.vga.write_graphics(0x30, 0xFF);
        render_screen_rows(&mut frame, &bus);
        assert_ne!(frame.rgba[103 * 640 * 4..103 * 640 * 4 + 3], [0, 0, 0]);
    }

    /// Mode 13h with CRTC 17h as `mode_control` has it, byte 0 of the plane
    /// holding pixel 0 set, and the display starting `start` bytes on in
    /// the planes. Returns the rows with a lit pixel at the left edge.
    fn lit_rows_256(mode_control: u8, start: u16) -> Vec<usize> {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.video_mode = VideoMode::Graphics320x200;
        bus.vga.set_video_mode(bus.video_mode);
        bus.vga.write_graphics(0, 1);
        bus.vga.io_write(0x3D4, 0x17);
        bus.vga.io_write(0x3D5, mode_control);
        bus.vga.io_write(0x3D4, 0x0C);
        bus.vga.io_write(0x3D5, (start >> 8) as u8);
        bus.vga.io_write(0x3D4, 0x0D);
        bus.vga.io_write(0x3D5, start as u8);
        bus.vga.latch_start_address();
        let mut frame = Frame::new(320, 200);
        render_screen_rows(&mut frame, &bus);
        (0..200)
            .filter(|y| frame.rgba[y * 320 * 4..y * 320 * 4 + 3] != [0, 0, 0])
            .collect()
    }

    #[test]
    fn map13_and_map14_wrap_the_256_colour_display() {
        assert_eq!(lit_rows_256(0xA2, 0x2000 - 80 * 100), [100]);
        assert_eq!(lit_rows_256(0xA1, 0x4000 - 80 * 100), [100]);
        assert_eq!(lit_rows_256(0xA3, 0x2000 - 80 * 100), [0usize; 0]);
    }

    #[test]
    fn mode_13_is_not_linear_once_the_display_wraps() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.video_mode = VideoMode::Graphics320x200;
        bus.vga.set_video_mode(bus.video_mode);
        assert!(bus.mode13_scanout_is_linear());
        bus.vga.io_write(0x3D4, 0x17);
        bus.vga.io_write(0x3D5, 0xA2);
        assert!(!bus.mode13_scanout_is_linear());
    }

    /// Modes 4 and 6 drawn as they were, pixel by pixel.
    fn cga_reference(canvas: &mut [u8], vram: &[u8], start: usize, colors: &[(u8, u8, u8)], bits: usize) {
        let per_byte = 8 / bits;
        for y in 0..200 {
            let bank_offset = if y % 2 == 0 { 0 } else { 0x2000 };
            let line_offset = bank_offset + ((y / 2) * 80);
            for byte_idx in 0..80 {
                let byte = vram[bank_offset + ((line_offset - bank_offset + start + byte_idx) & 0x1FFF)];
                for p in 0..per_byte {
                    let shift = 8 - bits * (p + 1);
                    let rgb = colors[((byte >> shift) as usize) & ((1 << bits) - 1)];
                    let x = byte_idx * per_byte + p;
                    for dy in 0..2 {
                        // Mode 4's pixels are two wide.
                        for dx in 0..bits {
                            let idx = ((y * 2 + dy) * SCREEN_WIDTH as usize + x * bits + dx) * 3;
                            if idx + 2 < canvas.len() {
                                canvas[idx..idx + 3].copy_from_slice(&[rgb.0, rgb.1, rgb.2]);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn cga_lines_are_drawn_as_pixel_by_pixel() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        let mut seed = 0x9E37_79B9u32;
        for b in bus.vga.vram_text.iter_mut() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            *b = seed as u8;
        }
        // The default VGA displays CGA memory from byte zero.
        assert_eq!(cga_start(&bus), Some(0));
        for (mode, bits) in [(4u8, 2usize), (6, 1)] {
            for rows in [400usize, 350] {
                let mut new = vec![0u8; 640 * rows * 4];
                let mut old = vec![0u8; 640 * rows * 3];
                let vram = bus.vga.vram_text.clone();
                let colors: Vec<(u8, u8, u8)> = if mode == 4 {
                    std::array::from_fn::<_, 4, _>(|pixel| bus.vga.attribute_rgb(pixel as u8)).to_vec()
                } else {
                    vec![bus.vga.attribute_rgb(0), bus.vga.attribute_rgb(1)]
                };
                if mode == 4 {
                    render_cga_mode4(&mut new, &vram, &bus, &mut DrawnFrom::default());
                } else {
                    render_cga_mode6(&mut new, &vram, &bus, &mut DrawnFrom::default());
                }
                cga_reference(&mut old, &vram, 0, &colors, bits);
                assert!(
                    new.as_chunks::<4>().0.iter().all(|p| p[3] == 255),
                    "mode {mode}, rows {rows}"
                );
                let new: Vec<_> = new.as_chunks::<4>().0.iter()
                    .flat_map(|&[r, g, b, _]| [r, g, b]).collect();
                let first = new.iter().zip(&old).position(|(a, b)| a != b);
                assert!(new == old, "mode {} rows {} first {:?} adapter {:?} composite {}", mode, rows, first, bus.vga.adapter, bus.vga.composite_decoder().is_some());
            }
        }
    }

    #[test]
    fn planar_rows_decode_as_pixel_by_pixel() {
        // Pseudo-random planes, rows at any start, pan and width.
        let plane_size = 0x1_0000;
        let mut seed = 0x1234_5678u32;
        let vram: Vec<u8> = (0..4 * plane_size)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as u8
            })
            .collect();
        for &(width, bpr) in &[(320usize, 40usize), (640, 80), (640, 82), (360, 46)] {
            for pan in 0..16 {
                for &base in &[0usize, 7, 0xFFF0, 0x8001] {
                    for row in [0usize, 1, 199, 479] {
                        let mut line = vec![0u8; width + 16];
                        let start = base + row * bpr;
                        planar_row(&vram, plane_size, plane_size - 1, start, pan, width, &mut line);
                        for (x, &pixel) in line.iter().enumerate().take(width) {
                            assert_eq!(
                                pixel,
                                planar_pixel(&vram, bpr, x + pan, row, base),
                                "w {} pan {} base {:X} row {} x {}",
                                width,
                                pan,
                                base,
                                row,
                                x
                            );
                        }
                    }
                }
            }
        }
    }
}
