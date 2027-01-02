//! Drawing: lines and shapes with the DC's pen and brush, blits with
//! their raster operations, pixels, flood fills and paths.
//!
//! Each function maps its logical coordinates to the DC's device
//! coordinates and those to its surface's, loads the rows it draws on
//! (`Canvas`), draws the pixels its clip region lets through and stores
//! the rows back. Raster operations work on pixel values, as Windows
//! does: on a DIB of 8 bits a pixel they combine the indices.
//!
//! On a palette device (the screen of a desktop of 256 colours, and
//! GDI's 8-bit bitmaps) colors become system palette indices through
//! the DC's logical palette (`palette::DeviceMap`): PALETTEINDEX and
//! PALETTERGB take its entries, RGB colors of pens, brushes and text
//! the nearest static color, and the pixels of blits from DIBs and
//! other bitmaps the nearest color of the palette's and the static
//! ones.

use super::dc::{self, Dc, OPAQUE};
use super::surface::{Surface, Target, default_masks};
use super::{
    BS_HATCHED, BS_NULL, BS_SOLID, ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, FALSE,
    PS_ALTERNATE, PS_DASH, PS_DASHDOT, PS_DASHDOTDOT, PS_DOT, PS_INSIDEFRAME, PS_NULL,
    PS_STYLE_MASK, PS_USERSTYLE, Pattern, Rect, Region, TRUE, gdi, set_error,
};
use crate::cpu::{Cpu, CpuModel};
use crate::win32::user32::{read_words, write_words};

/// What a drawing function draws on: the rows of the surface it loaded
/// (or, from `open_columns`, some of their columns), and the rectangles
/// of the clip region within them.
pub struct Canvas {
    pub surface: Surface,
    pub rects: Vec<Rect>,
    /// The DC, as it was when the drawing started.
    pub dc: Dc,
    /// Where its device origin is on the surface.
    pub origin: (i32, i32),
    pub hdc: u32,
    /// What it drew on, in surface coordinates, for the DC's bounds.
    drawn: Rect,
}

/// What of its surface a canvas loads.
#[derive(Clone, Copy)]
enum Load {
    /// The rows it draws on, whole.
    Rows,
    /// The columns of those rows it draws on.
    Columns,
    /// Those columns, unread where reading waits (`Canvas::open_to_write`).
    Unread,
    /// The rows, or of a DIB section with a ToadForce those columns,
    /// unread in the card's memory (`Canvas::open_to_put`).
    Put,
    /// The rows, for a function that stores none (`Surface::area_to_read`).
    ReadOnly,
}

/// A function draws within `bounds`, in the DC's device coordinates, whose
/// origin is at `origin` on the screen: a menu or a dialog over a window's
/// DC hears of it.
fn drew(cpu: &mut Cpu, hdc: u32, origin: (i32, i32), bounds: Rect) {
    use crate::win32::user32::paint;

    if !paint::keeps_bits(cpu) {
        return;
    }
    let Some(dc) = gdi(cpu).dc(hdc).filter(|dc| dc.kind == dc::WINDOW) else {
        return;
    };
    let (hwnd, flags) = (dc.hwnd, dc.flags);
    paint::drew_under(cpu, hwnd, flags, bounds.offset(origin.0, origin.1));
}

impl Canvas {
    /// Load what the DC `hdc` draws on within `bounds`, a rectangle in
    /// device coordinates. None if it can't draw or nothing of `bounds`
    /// may be drawn on.
    pub fn open(cpu: &mut Cpu, hdc: u32, bounds: Rect) -> Option<Canvas> {
        Canvas::open_area(cpu, hdc, bounds, Load::Rows)
    }

    /// `open` for a function that reads and draws only the pixels the
    /// clip region lets it within `bounds`: on a surface of 8 bits a
    /// pixel or more it loads only their columns.
    pub fn open_columns(cpu: &mut Cpu, hdc: u32, bounds: Rect) -> Option<Canvas> {
        Canvas::open_area(cpu, hdc, bounds, Load::Columns)
    }

    /// `open_columns` for a function that puts the pixels it draws
    /// without reading them first: where reading them would wait for the
    /// card, they aren't read (`Surface::area_to_write`).
    pub fn open_to_write(cpu: &mut Cpu, hdc: u32, bounds: Rect) -> Option<Canvas> {
        Canvas::open_area(cpu, hdc, bounds, Load::Unread)
    }

    /// `open` for a function that puts each pixel it draws without reading
    /// it first: lines, shapes and text. Of a DIB section with a ToadForce
    /// as the display adapter it loads only the columns within `bounds`,
    /// and doesn't read them where the section is in the card's memory
    /// (`Surface::rows_to_write`).
    pub fn open_to_put(cpu: &mut Cpu, hdc: u32, bounds: Rect) -> Option<Canvas> {
        Canvas::open_area(cpu, hdc, bounds, Load::Put)
    }

    /// `open` for a function that only reads the pixels within `bounds`,
    /// or that finds out from them where it draws, which is no further
    /// than the DC shows.
    pub fn open_to_read(cpu: &mut Cpu, hdc: u32, bounds: Rect) -> Option<Canvas> {
        let place = dc::place(cpu, hdc)?;
        Canvas::open_place(cpu, hdc, bounds, Load::Rows, place)
    }

    /// `open_to_put` for SetPixel: a menu or a dialog over the pixel
    /// doesn't hear of it on Windows 98 SE
    /// (fixtures/probe-savebits-drawing).
    fn open_pixel(cpu: &mut Cpu, hdc: u32, bounds: Rect) -> Option<Canvas> {
        let place = dc::place(cpu, hdc)?;
        Canvas::open_place(cpu, hdc, bounds, Load::Put, place)
    }

    /// `open_to_read` for a function that puts no pixel at all, and
    /// doesn't `close` the canvas.
    fn open_read_only(cpu: &mut Cpu, hdc: u32, bounds: Rect) -> Option<Canvas> {
        let place = dc::place(cpu, hdc)?;
        Canvas::open_place(cpu, hdc, bounds, Load::ReadOnly, place)
    }

    fn open_area(cpu: &mut Cpu, hdc: u32, bounds: Rect, load: Load) -> Option<Canvas> {
        let place = dc::place(cpu, hdc)?;
        drew(cpu, hdc, place.origin, bounds);
        Canvas::open_place(cpu, hdc, bounds, load, place)
    }

    fn open_place(
        cpu: &mut Cpu,
        hdc: u32,
        bounds: Rect,
        load: Load,
        place: dc::Place,
    ) -> Option<Canvas> {
        let dc = gdi(cpu).dc(hdc)?.clone();
        let (ox, oy) = place.origin;
        let b = bounds.offset(ox, oy);
        let rects: Vec<Rect> = place
            .clip
            .rects
            .iter()
            .map(|r| r.intersect(&b))
            .filter(|r| !r.is_empty())
            .collect();
        let area = rects.iter().fold(Rect::default(), |a, r| a.union(r));
        if area.is_empty() {
            // Nothing to draw, but the bounds still count.
            dc::accumulate(cpu, hdc, bounds);
            return None;
        }
        let surface = match load {
            Load::Rows => Surface::load(cpu, place.target, area.top, area.bottom)?,
            Load::Columns => Surface::load_area(cpu, place.target, area)?,
            Load::Unread => Surface::area_to_write(cpu, place.target, area)?,
            Load::Put => Surface::rows_to_write(cpu, place.target, area)?,
            Load::ReadOnly => {
                let rows = Rect::new(0, area.top, i32::MAX, area.bottom);
                Surface::area_to_read(cpu, place.target, rows)?
            }
        };
        let rects = rects
            .into_iter()
            .map(|r| r.intersect(&surface.loaded()))
            .filter(|r| !r.is_empty())
            .collect();
        Some(Canvas {
            surface,
            rects,
            dc,
            origin: place.origin,
            hdc,
            drawn: Rect::default(),
        })
    }

    /// Store what was drawn.
    pub fn close(self, cpu: &mut Cpu) {
        self.surface.store(cpu);
        let d = self.drawn.offset(-self.origin.0, -self.origin.1);
        dc::accumulate(cpu, self.hdc, d);
    }

    /// Whether the surface pixel (`x`, `y`) may be drawn.
    #[inline]
    pub fn visible(&self, x: i32, y: i32) -> bool {
        self.rects.iter().any(|r| r.contains(x, y))
    }

    /// The device point (`x`, `y`) on the surface.
    #[inline]
    pub fn at(&self, x: i32, y: i32) -> (i32, i32) {
        (x + self.origin.0, y + self.origin.1)
    }

    /// Draw the surface pixel (`x`, `y`) with `value` through the binary
    /// raster operation `rop2`, if it may be drawn.
    #[inline]
    pub fn plot(&mut self, x: i32, y: i32, value: u32, rop2: u32) {
        if !self.visible(x, y) {
            return;
        }
        self.plot_unclipped(x, y, value, rop2);
    }

    #[inline]
    fn plot_unclipped(&mut self, x: i32, y: i32, value: u32, rop2: u32) {
        let mask = self.surface.value_mask();
        let new = if rop2 == dc::R2_COPYPEN {
            value
        } else {
            let d = self.surface.get(x, y);
            apply_rop2(rop2, value, d, mask, &self.surface)
        };
        self.surface.put(x, y, new & mask);
        self.mark(x, y);
    }

    /// Count the surface rectangle `r` as drawn on, for a function that
    /// puts the surface's pixels itself.
    pub fn drew(&mut self, r: Rect) {
        if !r.is_empty() {
            self.drawn = self.drawn.union(&r);
        }
    }

    #[inline]
    fn mark(&mut self, x: i32, y: i32) {
        if self.drawn.is_empty() {
            self.drawn = Rect::new(x, y, x + 1, y + 1);
        } else {
            let d = &mut self.drawn;
            d.left = d.left.min(x);
            d.top = d.top.min(y);
            d.right = d.right.max(x + 1);
            d.bottom = d.bottom.max(y + 1);
        }
    }

    /// Fill the surface rectangle `r` with `fill` through `rop2`.
    pub fn fill(&mut self, r: Rect, fill: &Fill, rop2: u32) {
        if matches!(fill, Fill::None) {
            return;
        }
        let rects: Vec<Rect> = self
            .rects
            .iter()
            .map(|c| c.intersect(&r))
            .filter(|c| !c.is_empty())
            .collect();
        for c in rects {
            for y in c.top..c.bottom {
                for x in c.left..c.right {
                    if let Some(v) = fill.value_at(x, y) {
                        self.plot_unclipped(x, y, v, rop2);
                    }
                }
            }
        }
    }

    /// Fill the horizontal run of surface pixels from `x0` to `x1`
    /// (excluded) on row `y`.
    pub fn span(&mut self, x0: i32, x1: i32, y: i32, fill: &Fill, rop2: u32) {
        self.fill(Rect::new(x0, y, x1, y + 1), fill, rop2);
    }
}

/// The colors black and white, which BLACKNESS and R2_WHITE draw, as a
/// surface's values. On a palette device they are the first and the last
/// entry, though a palette has white or black at another one too
/// (fixtures/probe-mono-mask-palette).
fn black_white(s: &Surface) -> (u32, u32) {
    if s.mono {
        (0, 1)
    } else if s.device {
        (0, 255)
    } else {
        (s.value_of(0), s.value_of(0xFFFFFF))
    }
}

/// A binary raster operation (R2_*) of the pen's value `p` and the
/// pixel's `d`.
pub fn apply_rop2(rop2: u32, p: u32, d: u32, mask: u32, s: &Surface) -> u32 {
    match rop2 {
        1 => black_white(s).0,
        16 => black_white(s).1,
        13 => p,
        11 => d,
        _ => {
            let code = rop2.wrapping_sub(1) & 15;
            let mut r = 0;
            if code & 8 != 0 {
                r |= p & d;
            }
            if code & 4 != 0 {
                r |= p & !d;
            }
            if code & 2 != 0 {
                r |= !p & d;
            }
            if code & 1 != 0 {
                r |= !p & !d;
            }
            r & mask
        }
    }
}

/// A ternary raster operation's result for the pattern `p`, source `s`
/// and destination `d`.
#[inline]
pub fn apply_rop3(rop: u8, p: u32, s: u32, d: u32) -> u32 {
    match rop {
        0xCC => s,
        0xF0 => p,
        0xAA => d,
        0x66 => s ^ d,
        0x88 => s & d,
        0xEE => s | d,
        0x55 => !d,
        0x5A => p ^ d,
        0x33 => !s,
        0xBB => !s | d,
        0x22 => !s & d,
        _ => {
            let mut r = 0;
            for i in 0..8 {
                if rop >> i & 1 != 0 {
                    let a = if i & 4 != 0 { p } else { !p };
                    let b = if i & 2 != 0 { s } else { !s };
                    let c = if i & 1 != 0 { d } else { !d };
                    r |= a & b & c;
                }
            }
            r
        }
    }
}

/// Whether a raster operation uses the pattern, and the source.
pub fn uses_pattern(rop: u8) -> bool {
    ((rop >> 4) ^ rop) & 0x0F != 0
}

pub fn uses_source(rop: u8) -> bool {
    ((rop >> 2) ^ rop) & 0x33 != 0
}

/// Whether a raster operation's result depends on the destination.
pub fn uses_destination(rop: u8) -> bool {
    ((rop >> 1) ^ rop) & 0x55 != 0
}

/// How a brush fills, as a surface's values.
pub enum Fill {
    None,
    Solid(u32),
    /// A pattern, its origin on the surface, and its values; None draws
    /// nothing (a hatch's gaps on a transparent background).
    Pattern {
        width: i32,
        height: i32,
        org: (i32, i32),
        values: Vec<Option<u32>>,
    },
}

impl Fill {
    #[inline]
    pub fn value_at(&self, x: i32, y: i32) -> Option<u32> {
        match self {
            Fill::None => None,
            Fill::Solid(v) => Some(*v),
            Fill::Pattern {
                width,
                height,
                org,
                values,
            } => {
                let px = (x - org.0).rem_euclid(*width);
                let py = (y - org.1).rem_euclid(*height);
                values[(py * width + px) as usize]
            }
        }
    }
}

/// The value of `color` (a COLORREF of the DC) on the surface: a
/// monochrome bitmap's 1 for the DC's background color and 0 for the
/// rest, as Windows draws colors on it.
pub fn value_for(cpu: &mut Cpu, canvas_dc: &Dc, s: &Surface, color: u32) -> u32 {
    value_through(cpu, canvas_dc, s, color, None)
}

/// `value_for` of a pen's, brush's or text's color: on the screen of a palette
/// device a PALETTEINDEX or PALETTERGB color whose entry shows another
/// color draws the nearest color shown (`DeviceMap::index_drawn`), where
/// SetPixel's takes the entry (EMF16.EXE, "pens and SetPixel of
/// PALETTEINDEX draw").
pub fn value_drawn(cpu: &mut Cpu, canvas_dc: &Dc, s: &Surface, color: u32) -> u32 {
    if !s.device {
        return value_for(cpu, canvas_dc, s, color);
    }
    let map = drawing_map(cpu, canvas_dc);
    value_through(cpu, canvas_dc, s, color, Some(&map))
}

/// `value_for`, through `map` on a palette device if the caller has the
/// DC's map already.
pub fn value_through(
    cpu: &mut Cpu,
    canvas_dc: &Dc,
    s: &Surface,
    color: u32,
    map: Option<&super::palette::DeviceMap>,
) -> u32 {
    if color >> 16 == 0x10FF {
        // DIBINDEX: the index itself on a surface with a color table,
        // black on others.
        return match s.bpp {
            1 | 4 | 8 if !s.mono => (color & 0xFFFF) & ((1 << s.bpp) - 1),
            _ => s.value_of(0),
        };
    }
    if s.device {
        return match map {
            Some(map) => device_value(map, color),
            None => device_value(
                &super::palette::DeviceMap::new(cpu, canvas_dc.attrs.palette),
                color,
            ),
        };
    }
    if s.bpp <= 8
        && !s.mono
        && let Some(index) = dc::explicit_index(cpu, canvas_dc, color)
    {
        return index & ((1 << s.bpp) - 1);
    }
    let color = dc::resolve_color(cpu, canvas_dc, color);
    if s.mono {
        let sum = (color & 0xFF) + ((color >> 8) & 0xFF) + ((color >> 16) & 0xFF);
        return (sum >= 384) as u32;
    }
    s.value_of(color)
}

/// The palette device map of a pen's or brush's color in `dc`: on the
/// screen, through the colors it shows (`DeviceMap::on_screen`).
pub fn drawing_map(cpu: &mut Cpu, dc: &Dc) -> super::palette::DeviceMap {
    let map = super::palette::DeviceMap::new(cpu, dc.attrs.palette);
    if dc.kind == super::dc::MEMORY {
        map
    } else {
        map.on_screen(cpu)
    }
}

/// The value of the COLORREF `color` on a palette device.
pub fn device_value(map: &super::palette::DeviceMap, color: u32) -> u32 {
    match color >> 24 {
        1 => map.index_drawn((color & 0xFFFF) as usize),
        2 => map.palette_rgb(color & 0xFF_FFFF),
        _ => map.solid(color & 0xFF_FFFF),
    }
}

/// How the brush `handle` fills on the canvas.
pub fn brush_fill(cpu: &mut Cpu, c: &Canvas, handle: u32) -> Fill {
    brush_fill_through(cpu, c, handle, None)
}

/// `brush_fill`, through `map` on a palette device if the caller has the
/// DC's map already: otherwise it builds the map once for all the
/// brush's colors.
fn brush_fill_through(
    cpu: &mut Cpu,
    c: &Canvas,
    handle: u32,
    map: Option<&super::palette::DeviceMap>,
) -> Fill {
    let Some(brush) = gdi(cpu).brush(handle).cloned() else {
        return Fill::None;
    };
    if brush.style == BS_NULL {
        return Fill::None;
    }
    let dc = &c.dc;
    let built;
    let map = match map {
        None if c.surface.device => {
            built = super::palette::DeviceMap::new(cpu, dc.attrs.palette);
            Some(&built)
        }
        _ => map,
    };
    // The brush's own color as drawn: on the screen a PALETTEINDEX or
    // PALETTERGB one whose entry shows another color takes the nearest
    // color shown (`value_drawn`). The text and background colors of a
    // hatched or monochrome pattern weren't probed.
    let shown = match map {
        Some(map) if dc.kind != super::dc::MEMORY => Some(map.clone().on_screen(cpu)),
        _ => None,
    };
    let color = value_through(cpu, dc, &c.surface, brush.color, shown.as_ref().or(map));
    let org = (
        c.origin.0 + dc.attrs.brush_org.0,
        c.origin.1 + dc.attrs.brush_org.1,
    );
    match brush.style {
        BS_SOLID => {
            // On a palette device an RGB color that isn't a static one
            // is dithered (`DeviceMap::dither`); PALETTEINDEX and
            // PALETTERGB colors aren't, nor pens, text and SetPixel.
            let dither = map
                .filter(|_| brush.color >> 24 == 0)
                .and_then(|map| map.dither(brush.color));
            match dither {
                Some(values) => Fill::Pattern {
                    width: 8,
                    height: 8,
                    org,
                    values: values.into_iter().map(Some).collect(),
                },
                None => Fill::Solid(color),
            }
        }
        _ => {
            let Some(pattern) = brush.pattern else {
                return Fill::Solid(color);
            };
            let fg = value_through(cpu, dc, &c.surface, dc.attrs.text_color, map);
            let bg = value_through(cpu, dc, &c.surface, dc.attrs.bk_color, map);
            let line = color;
            let opaque = dc.attrs.bk_mode == OPAQUE;
            let values = pattern
                .pixels
                .iter()
                .map(|&p| {
                    if brush.style == BS_HATCHED {
                        if p != 0 {
                            Some(line)
                        } else if opaque {
                            Some(bg)
                        } else {
                            None
                        }
                    } else if pattern.mono {
                        Some(if p != 0 { bg } else { fg })
                    } else if c.surface.mono {
                        // A color pattern on a monochrome bitmap: its
                        // pixels' brightness.
                        let sum = (p & 0xFF) + ((p >> 8) & 0xFF) + ((p >> 16) & 0xFF);
                        Some((sum >= 384) as u32)
                    } else if let Some(map) = map {
                        Some(map.blit_color(p & 0xFF_FFFF, None))
                    } else {
                        Some(c.surface.value_of_marked(p))
                    }
                })
                .collect();
            Fill::Pattern {
                width: pattern.width,
                height: pattern.height,
                org,
                values,
            }
        }
    }
}

/// The 8x8 pattern of a hatch style: 1 where the hatch's lines are.
pub fn hatch_pattern(hatch: u32) -> Pattern {
    let mut pixels = vec![0u32; 64];
    for y in 0..8 {
        for x in 0..8 {
            let on = match hatch {
                0 => y == 7,
                1 => x == 7,
                2 => x == y,
                3 => x + y == 7,
                4 => x == 7 || y == 7,
                _ => x == y || x + y == 7,
            };
            pixels[y * 8 + x] = on as u32;
        }
    }
    Pattern {
        width: 8,
        height: 8,
        pixels,
        mono: true,
    }
}

/// A pen as the canvas draws it.
pub struct Stroke {
    pub value: u32,
    /// Its width in device units; 0 for no line.
    pub width: i32,
    /// The lengths of its dashes and gaps, for a styled line; empty for
    /// a solid one.
    pub dashes: Vec<i32>,
    /// What the gaps are drawn with, on an opaque background.
    pub gap: Option<u32>,
    pub inside: bool,
}

/// How the DC's pen draws on the canvas.
pub fn pen_stroke(cpu: &mut Cpu, c: &Canvas) -> Stroke {
    let dc = &c.dc;
    let pen = gdi(cpu).pen(dc.attrs.pen).cloned().unwrap_or_default();
    let style = pen.style & PS_STYLE_MASK;
    if style == PS_NULL {
        return Stroke {
            value: 0,
            width: 0,
            dashes: Vec::new(),
            gap: None,
            inside: false,
        };
    }
    let width = dc.width_to_device(pen.width).max(1);
    let value = value_drawn(cpu, dc, &c.surface, pen.color);
    let dashes: Vec<i32> = if width > 1 {
        Vec::new()
    } else {
        match style {
            PS_DASH => vec![18, 6],
            PS_DOT => vec![3, 3],
            PS_DASHDOT => vec![9, 6, 3, 6],
            PS_DASHDOTDOT => vec![9, 3, 3, 3, 3, 3],
            PS_ALTERNATE => vec![1, 1],
            PS_USERSTYLE => pen.dashes.iter().map(|&d| (d as i32).max(1)).collect(),
            _ => Vec::new(),
        }
    };
    let gap = (dc.attrs.bk_mode == OPAQUE && !dashes.is_empty())
        .then(|| value_for(cpu, dc, &c.surface, dc.attrs.bk_color));
    Stroke {
        value,
        width,
        dashes,
        gap,
        inside: style == PS_INSIDEFRAME,
    }
}

/// The points of the line from (`x0`, `y0`) to (`x1`, `y1`), without the
/// last, as Windows 98 SE draws it (fixtures/probe-polygon-fill): of two
/// pixels as near, the one a line drawn from the top down reaches first,
/// so a line covers the same pixels drawn either way. They come one at a
/// time: a line with far coordinates has billions.
pub fn line_points(x0: i32, y0: i32, x1: i32, y1: i32) -> impl Iterator<Item = (i32, i32)> {
    let dx = (i64::from(x1) - i64::from(x0)).abs();
    let dy = (i64::from(y1) - i64::from(y0)).abs();
    let sign = |from: i32, to: i32| if from < to { 1 } else { -1 };
    // A step along the longer way, and one across.
    let (along, across) = if dx >= dy {
        ((sign(x0, x1), 0), (0, sign(y0, y1)))
    } else {
        ((0, sign(y0, y1)), (sign(x0, x1), 0))
    };
    let (n, m) = (dx.max(dy), dx.min(dy));
    // Over 0 where the line is past the half to the next pixel across, or
    // at it, for a line drawn from the bottom up.
    let mut err = i64::from(y1 < y0) - n;
    let (mut x, mut y) = (x0, y0);
    (0..n).map(move |_| {
        let point = (x, y);
        err += 2 * m;
        if err > 0 {
            err -= 2 * n;
            x += across.0;
            y += across.1;
        }
        x += along.0;
        y += along.1;
        point
    })
}

impl Canvas {
    /// Draw the line between the surface points `a` and `b`, without the
    /// last point, with the stroke; `phase` carries a styled line's
    /// place in its dashes from one segment to the next.
    pub fn line(&mut self, a: (i32, i32), b: (i32, i32), s: &Stroke, rop2: u32, phase: &mut i32) {
        if s.width == 0 {
            return;
        }
        let points = line_points(a.0, a.1, b.0, b.1);
        let period: i32 = s.dashes.iter().sum();
        for (x, y) in points {
            let mut on = true;
            if period > 0 {
                let mut at = phase.rem_euclid(period);
                on = false;
                for (i, &d) in s.dashes.iter().enumerate() {
                    if at < d {
                        on = i % 2 == 0;
                        break;
                    }
                    at -= d;
                }
                *phase += 1;
            }
            let value = if on { Some(s.value) } else { s.gap };
            if let Some(v) = value {
                self.dot(x, y, s.width, v, rop2);
            }
        }
    }

    /// A pen's dot of width `w` centered on (`x`, `y`).
    fn dot(&mut self, x: i32, y: i32, w: i32, value: u32, rop2: u32) {
        if w <= 1 {
            self.plot(x, y, value, rop2);
            return;
        }
        let r = w / 2;
        let r2 = (w * w) / 4;
        for dy in -r..w - r {
            for dx in -r..w - r {
                if dx * dx + dy * dy <= r2 {
                    self.plot(x + dx, y + dy, value, rop2);
                }
            }
        }
    }

    /// Fill the polygons `figures` (surface points) with `fill`: by the
    /// alternate rule, or winding with `winding`.
    pub fn fill_polygons(
        &mut self,
        figures: &[Vec<(i32, i32)>],
        winding: bool,
        fill: &Fill,
        rop2: u32,
    ) {
        for (y, x0, x1) in polygon_spans(figures, winding) {
            self.span(x0, x1, y, fill, rop2);
        }
    }
}

/// Where the polygon's edge from (`x`, `y`) down by `dx` and `dy` (over 0)
/// is on the row `y` + `k`, as Windows 98 SE has it
/// (fixtures/probe-polygon-fill): at its upper end on its first row; the
/// pixel nearest to it for one that goes down at least as much as across;
/// and for a flatter one, the last of the pixels that a line down it has
/// on the row.
fn edge_x(x: i32, dx: i64, dy: i64, k: i64) -> i64 {
    // 32-bit points can need more than 64 bits here.
    let floor = |n: i128| match i64::try_from(n) {
        Ok(n) => n.div_euclid(2 * dy),
        Err(_) => n.div_euclid(2 * i128::from(dy)) as i64,
    };
    let to = |half: i64| i128::from(2 * k + half) * i128::from(dx);
    let across = if k == 0 {
        0
    } else if dx.abs() <= dy {
        floor(to(0) + i128::from(dy))
    } else if dx > 0 {
        floor(to(1) - 1)
    } else {
        floor(to(1)) + 1
    };
    i64::from(x) + across
}

/// The runs of pixels the polygons `figures` cover, as (row, first,
/// after last): on each row from their first to the one before their last,
/// from an edge's pixel (`edge_x`) to the one before the next edge's.
pub fn polygon_spans(figures: &[Vec<(i32, i32)>], winding: bool) -> Vec<(i32, i32, i32)> {
    let mut edges: Vec<((i32, i32), (i32, i32))> = Vec::new();
    for f in figures {
        if f.len() < 2 {
            continue;
        }
        for i in 0..f.len() {
            let a = f[i];
            let b = f[(i + 1) % f.len()];
            if a.1 != b.1 {
                edges.push((a, b));
            }
        }
    }
    if edges.is_empty() {
        return Vec::new();
    }
    let top = edges.iter().map(|e| e.0.1.min(e.1.1)).min().unwrap();
    let bottom = edges.iter().map(|e| e.0.1.max(e.1.1)).max().unwrap();
    // An edge is on the rows from its upper end's to the one before its
    // lower end's. A row looks at those that cross it alone, in the order
    // they were made: a figure of a rectangle a row, such as a widened
    // path's, made every row look at every edge.
    let upper = |i: usize| edges[i].0.1.min(edges[i].1.1);
    let mut order: Vec<usize> = (0..edges.len()).collect();
    order.sort_by_key(|&i| upper(i));
    let (mut next, mut active, mut merged) = (0, Vec::new(), Vec::new());
    let mut out = Vec::new();
    let mut xs: Vec<(i64, i32)> = Vec::new();
    for y in top..bottom {
        // Those that start on this row, in the order they were made (a
        // stable sort keeps it among those of one row), merged into the
        // others: inserting each moved every one after it, many times
        // over for a wide figure of many edges.
        let from = next;
        while order.get(next).is_some_and(|&i| upper(i) <= y) {
            next += 1;
        }
        if next > from {
            let new = &order[from..next];
            let (mut a, mut b) = (0, 0);
            merged.clear();
            while a < active.len() && b < new.len() {
                if active[a] < new[b] {
                    merged.push(active[a]);
                    a += 1;
                } else {
                    merged.push(new[b]);
                    b += 1;
                }
            }
            merged.extend_from_slice(&active[a..]);
            merged.extend_from_slice(&new[b..]);
            std::mem::swap(&mut active, &mut merged);
        }
        active.retain(|&i| edges[i].0.1.max(edges[i].1.1) > y);
        xs.clear();
        for &(a, b) in active.iter().map(|&i| &edges[i]) {
            let (lo, hi, dir) = if a.1 < b.1 { (a, b, 1) } else { (b, a, -1) };
            let [dx, dy, k] = [(hi.0, lo.0), (hi.1, lo.1), (y, lo.1)]
                .map(|(to, from)| i64::from(to) - i64::from(from));
            xs.push((edge_x(lo.0, dx, dy, k), dir));
        }
        xs.sort_by_key(|x| x.0);
        if winding {
            let mut count = 0;
            for i in 0..xs.len() {
                let before = count;
                count += xs[i].1;
                if before == 0 && count != 0 {
                    // Starts here; ends where the count is 0 again.
                    let start = xs[i].0;
                    let mut j = i + 1;
                    let mut c = count;
                    while j < xs.len() {
                        c += xs[j].1;
                        if c == 0 {
                            break;
                        }
                        j += 1;
                    }
                    let end = xs.get(j).map_or(start, |e| e.0);
                    let (x0, x1) = (start as i32, end as i32);
                    if x1 > x0 {
                        out.push((y, x0, x1));
                    }
                }
            }
        } else {
            for pair in xs.chunks(2) {
                if let [a, b] = pair {
                    let (x0, x1) = (a.0 as i32, b.0 as i32);
                    if x1 > x0 {
                        out.push((y, x0, x1));
                    }
                }
            }
        }
    }
    out
}

/// The region the polygons cover, as polygon_spans makes it.
pub fn polygon_region(figures: &[Vec<(i32, i32)>], winding: bool) -> Region {
    let mut spans = polygon_spans(figures, winding);
    spans.sort_unstable();
    Region::from_spans(&spans)
}

/// The DC `hdc`, or None with the error set.
fn dc_of(cpu: &mut Cpu, hdc: u32) -> Option<Dc> {
    match gdi(cpu).dc(hdc) {
        Some(d) => Some(d.clone()),
        None => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            None
        }
    }
}

/// The points at `at` of the program's memory.
fn read_points(cpu: &mut Cpu, at: u32, count: u32) -> Vec<(i32, i32)> {
    let w = read_words(cpu, at, 2 * count as usize);
    w.chunks(2).map(|p| (p[0] as i32, p[1] as i32)).collect()
}

/// The path states.
const PATH_OPEN: u32 = 1;
const PATH_CLOSED: u32 = 2;
const PT_CLOSEFIGURE: u8 = 1;
const PT_LINETO: u8 = 2;
const PT_BEZIERTO: u8 = 4;
const PT_MOVETO: u8 = 6;

/// Whether the DC is making a path: then what it draws goes there.
pub(super) fn in_path(dc: &Dc) -> bool {
    dc.path_state == PATH_OPEN
}

/// Add device points to the DC's path.
fn path_add(cpu: &mut Cpu, hdc: u32, points: &[(i32, i32)], kind: u8) {
    dc::with(cpu, hdc, |d| {
        for &(x, y) in points {
            d.path.push((x, y, kind));
        }
    });
}

/// Add closed figures (device points) to the DC's path.
fn path_figures(cpu: &mut Cpu, hdc: u32, figures: &[Vec<(i32, i32)>]) {
    for f in figures {
        if f.is_empty() {
            continue;
        }
        path_add(cpu, hdc, &f[..1], PT_MOVETO);
        path_add(cpu, hdc, &f[1..], PT_LINETO);
        dc::with(cpu, hdc, |d| {
            if let Some(last) = d.path.last_mut() {
                last.2 |= PT_CLOSEFIGURE;
            }
        });
    }
}

/// The bounds of device points, a pen's width around them.
fn bounds_of(points: &[(i32, i32)], extra: i32) -> Rect {
    let mut r = Rect::default();
    for &(x, y) in points {
        r = r.union(&Rect::new(x, y, x + 1, y + 1));
    }
    r.inflate(extra, extra)
}

/// Which `Canvas::open` a function takes that draws with `rop2`: one that
/// puts the pen's or brush's color itself (R2_COPYPEN) reads no pixel.
fn open_with(rop2: u32) -> fn(&mut Cpu, u32, Rect) -> Option<Canvas> {
    if rop2 == dc::R2_COPYPEN {
        Canvas::open_to_put
    } else {
        Canvas::open
    }
}

/// Draw outlines and fills: `figures` are device points; closed figures
/// are filled with the brush, if `fill` says so, and all are stroked
/// with the pen.
fn draw_figures(
    cpu: &mut Cpu,
    hdc: u32,
    figures: &[Vec<(i32, i32)>],
    closed: bool,
    fill: bool,
) -> bool {
    let Some(dc) = dc_of(cpu, hdc) else {
        return false;
    };
    let all: Vec<(i32, i32)> = figures.iter().flatten().copied().collect();
    let pen_width = gdi(cpu)
        .pen(dc.attrs.pen)
        .map_or(1, |p| dc.width_to_device(p.width));
    // Only a wide pen draws beside the points (`paint::drew_under`).
    let bounds = bounds_of(&all, if pen_width > 1 { pen_width } else { 0 });
    let Some(mut c) = open_with(dc.attrs.rop2)(cpu, hdc, bounds) else {
        return true;
    };
    let (ox, oy) = c.origin;
    let surface_figures: Vec<Vec<(i32, i32)>> = figures
        .iter()
        .map(|f| f.iter().map(|&(x, y)| (x + ox, y + oy)).collect())
        .collect();
    let rop2 = dc.attrs.rop2;
    if fill && closed {
        let f = brush_fill(cpu, &c, dc.attrs.brush);
        let winding = dc.attrs.poly_fill == dc::WINDING;
        c.fill_polygons(&surface_figures, winding, &f, rop2);
    }
    let stroke = pen_stroke(cpu, &c);
    for f in &surface_figures {
        let mut phase = 0;
        for w in f.windows(2) {
            c.line(w[0], w[1], &stroke, rop2, &mut phase);
        }
        if closed && f.len() > 1 {
            c.line(f[f.len() - 1], f[0], &stroke, rop2, &mut phase);
        } else if !closed && f.len() > 1 && stroke.width > 1 {
            // A wide line's end is drawn too.
            let last = f[f.len() - 1];
            c.line(last, (last.0 + 1, last.1), &stroke, rop2, &mut phase);
        }
    }
    c.close(cpu);
    true
}

/// MoveToEx(hdc, x, y, old).
pub fn move_to_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, x, y, old) = (args[0], args[1] as i32, args[2] as i32, args[3]);
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    if old != 0 {
        write_words(cpu, old, &[dc.attrs.pos.0 as u32, dc.attrs.pos.1 as u32]);
    }
    dc::with(cpu, hdc, |d| d.attrs.pos = (x, y));
    if in_path(&dc) {
        path_add(cpu, hdc, &[dc.to_device(x, y)], PT_MOVETO);
    }
    Some(TRUE)
}

/// LineTo(hdc, x, y): from the current position, which moves there.
pub fn line_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, x, y) = (args[0], args[1] as i32, args[2] as i32);
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    let from = dc.to_device(dc.attrs.pos.0, dc.attrs.pos.1);
    let to = dc.to_device(x, y);
    dc::with(cpu, hdc, |d| d.attrs.pos = (x, y));
    if in_path(&dc) {
        path_line(cpu, hdc, from, &[to]);
        return Some(TRUE);
    }
    draw_figures(cpu, hdc, &[vec![from, to]], false, false);
    Some(TRUE)
}

/// Lines in a path go from where it is, a move to `from` first if the
/// figure has just started.
fn path_line(cpu: &mut Cpu, hdc: u32, from: (i32, i32), to: &[(i32, i32)]) {
    let starts = gdi(cpu)
        .dc(hdc)
        .is_some_and(|d| d.path.last().is_none_or(|p| p.2 & PT_CLOSEFIGURE != 0));
    if starts {
        path_add(cpu, hdc, &[from], PT_MOVETO);
    }
    path_add(cpu, hdc, to, PT_LINETO);
}

/// Polyline(hdc, points, count).
pub fn polyline(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, at, count) = (args[0], args[1], args[2]);
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    if count < 2 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let points: Vec<(i32, i32)> = read_points(cpu, at, count)
        .into_iter()
        .map(|(x, y)| dc.to_device(x, y))
        .collect();
    if in_path(&dc) {
        path_add(cpu, hdc, &points[..1], PT_MOVETO);
        path_add(cpu, hdc, &points[1..], PT_LINETO);
        return Some(TRUE);
    }
    draw_figures(cpu, hdc, &[points], false, false);
    Some(TRUE)
}

/// PolylineTo(hdc, points, count): from the current position, which moves
/// to the last point.
pub fn polyline_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, at, count) = (args[0], args[1], args[2]);
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    if count == 0 {
        return Some(TRUE);
    }
    let logical = read_points(cpu, at, count);
    let last = *logical.last().unwrap();
    let mut points = vec![dc.to_device(dc.attrs.pos.0, dc.attrs.pos.1)];
    points.extend(logical.iter().map(|&(x, y)| dc.to_device(x, y)));
    dc::with(cpu, hdc, |d| d.attrs.pos = last);
    if in_path(&dc) {
        path_line(cpu, hdc, points[0], &points[1..]);
        return Some(TRUE);
    }
    draw_figures(cpu, hdc, &[points], false, false);
    Some(TRUE)
}

/// PolyPolyline(hdc, points, counts, polylines).
pub fn poly_polyline(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, at, counts, n) = (args[0], args[1], args[2], args[3]);
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    let counts = read_words(cpu, counts, n as usize);
    let total: u32 = counts.iter().sum();
    let all = read_points(cpu, at, total);
    let mut figures = Vec::new();
    let mut i = 0;
    for &c in &counts {
        let f: Vec<(i32, i32)> = all[i..i + c as usize]
            .iter()
            .map(|&(x, y)| dc.to_device(x, y))
            .collect();
        i += c as usize;
        figures.push(f);
    }
    if in_path(&dc) {
        for f in &figures {
            if !f.is_empty() {
                path_add(cpu, hdc, &f[..1], PT_MOVETO);
                path_add(cpu, hdc, &f[1..], PT_LINETO);
            }
        }
        return Some(TRUE);
    }
    draw_figures(cpu, hdc, &figures, false, false);
    Some(TRUE)
}

/// Polygon(hdc, points, count).
pub fn polygon(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, at, count) = (args[0], args[1], args[2]);
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    if count < 2 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let points: Vec<(i32, i32)> = read_points(cpu, at, count)
        .into_iter()
        .map(|(x, y)| dc.to_device(x, y))
        .collect();
    if in_path(&dc) {
        path_figures(cpu, hdc, &[points]);
        return Some(TRUE);
    }
    draw_figures(cpu, hdc, &[points], true, true);
    Some(TRUE)
}

/// PolyPolygon(hdc, points, counts, polygons).
pub fn poly_polygon(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, at, counts, n) = (args[0], args[1], args[2], args[3]);
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    let counts = read_words(cpu, counts, n as usize);
    let total: u32 = counts.iter().sum();
    let all = read_points(cpu, at, total);
    let mut figures = Vec::new();
    let mut i = 0;
    for &c in &counts {
        figures.push(
            all[i..i + c as usize]
                .iter()
                .map(|&(x, y)| dc.to_device(x, y))
                .collect::<Vec<_>>(),
        );
        i += c as usize;
    }
    if in_path(&dc) {
        path_figures(cpu, hdc, &figures);
        return Some(TRUE);
    }
    draw_figures(cpu, hdc, &figures, true, true);
    Some(TRUE)
}

/// The device rectangle a shape function's logical one is: its right and
/// bottom edges are outside it.
fn shape_rect(dc: &Dc, args: &[u32]) -> Rect {
    let r = Rect::new(
        args[1] as i32,
        args[2] as i32,
        args[3] as i32,
        args[4] as i32,
    );
    dc.rect_to_device(&r)
}

/// Rectangle(hdc, left, top, right, bottom): the pen's outline inside
/// the rectangle, the brush within it.
pub fn rectangle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    let r = shape_rect(&dc, args);
    rectangle_in(cpu, hdc, &dc, r)
}

/// Rectangle of the device rectangle `r`, on the DC `hdc`, which is
/// `dc`.
pub(super) fn rectangle_in(cpu: &mut Cpu, hdc: u32, dc: &Dc, r: Rect) -> Option<u32> {
    if in_path(dc) {
        let f = vec![
            (r.left, r.top),
            (r.right - 1, r.top),
            (r.right - 1, r.bottom - 1),
            (r.left, r.bottom - 1),
        ];
        path_figures(cpu, hdc, &[f]);
        return Some(TRUE);
    }
    if r.width() < 1 || r.height() < 1 {
        return Some(TRUE);
    }
    // Only a wide pen draws outside the rectangle. The canvas's bounds
    // also say what is stale under a menu (`paint::drew_under`).
    let pen_width = gdi(cpu)
        .pen(dc.attrs.pen)
        .map_or(1, |p| dc.width_to_device(p.width));
    let extra = if pen_width > 1 { pen_width.min(16) } else { 0 };
    let Some(mut c) = open_with(dc.attrs.rop2)(cpu, hdc, r.inflate(extra, extra)) else {
        return Some(TRUE);
    };
    let rop2 = dc.attrs.rop2;
    let stroke = pen_stroke(cpu, &c);
    let s = r.offset(c.origin.0, c.origin.1);
    let f = brush_fill(cpu, &c, dc.attrs.brush);
    if stroke.width == 0 {
        // Without a pen the brush fills one pixel less on the right and
        // at the bottom.
        c.fill(
            Rect::new(s.left, s.top, s.right - 1, s.bottom - 1),
            &f,
            rop2,
        );
    } else {
        let w = stroke.width;
        let (inner, outline) = if stroke.inside || w == 1 {
            let o = Rect::new(
                s.left + w / 2,
                s.top + w / 2,
                s.right - 1 - (w - 1) / 2,
                s.bottom - 1 - (w - 1) / 2,
            );
            (s.inflate(-w, -w), o)
        } else {
            let o = Rect::new(s.left, s.top, s.right - 1, s.bottom - 1);
            (s.inflate(-((w + 1) / 2), -((w + 1) / 2)), o)
        };
        c.fill(inner, &f, rop2);
        let corners = [
            (outline.left, outline.top),
            (outline.right, outline.top),
            (outline.right, outline.bottom),
            (outline.left, outline.bottom),
        ];
        let mut phase = 0;
        for i in 0..4 {
            c.line(corners[i], corners[(i + 1) % 4], &stroke, rop2, &mut phase);
        }
    }
    c.close(cpu);
    Some(TRUE)
}

/// The pixels of a quarter of an ellipse whose radii are `a` across and
/// `b` down, from (0, `b`) to (`a`, 0), as Windows 98 SE has them
/// (fixtures/probe-polygon-fill): the nearest to the curve in each column
/// from the top, and in each row from the side, as far as the curve is
/// flatter or steeper than a diagonal, and a line between the two.
fn ellipse_quarter(a: i64, b: i64) -> Vec<(i64, i64)> {
    // In each column of an ellipse `a` by `b`, the pixel nearest to it.
    let half = |a: i64, b: i64| {
        let (aa, bb) = (a * a, b * b);
        let mut out = vec![(0, b)];
        let mut y = b;
        for x in 1..=a {
            while y > 0 && 4 * bb * x * x + aa * (2 * y - 1).pow(2) > 4 * aa * bb {
                y -= 1;
            }
            if 2 * bb * x >= aa * (2 * y - 1) {
                break;
            }
            out.push((x, y));
        }
        out
    };
    let mut out = if a == 0 { vec![(0, b)] } else { half(a, b) };
    let side = if b == 0 { vec![(0, a)] } else { half(b, a) };
    let (from, to) = (out[out.len() - 1], side[side.len() - 1]);
    let (dx, dy) = (to.1 - from.0, from.1 - to.0);
    let n = dx.max(dy);
    for i in 1..n {
        out.push(if dx >= dy {
            (from.0 + i, from.1 - (2 * i * dy + n - 1) / (2 * n))
        } else {
            (from.0 + (2 * i * dx + n) / (2 * n), from.1 - i)
        });
    }
    out.extend(side.iter().rev().map(|&(y, x)| (x, y)));
    out.dedup();
    out
}

/// The outline of the device rectangle `r`, its corners rounded to
/// quarters of an ellipse `ew` by `eh`: each of its pixels in order,
/// clockwise from the top right quarter, but for the straight sides', which
/// have their ends. None where the ellipse is too large to list.
pub(super) fn oval_points(r: &Rect, ew: i32, eh: i32) -> Option<Vec<(i32, i32)>> {
    const MOST: i32 = 0x4000;
    if !(1..=MOST).contains(&ew) || !(1..=MOST).contains(&eh) {
        return None;
    }
    let (a, b) = ((ew - 1) / 2, (eh - 1) / 2);
    let quarter: Vec<(i32, i32)> = ellipse_quarter(a.into(), b.into())
        .iter()
        .map(|&(x, y)| (x as i32, y as i32))
        .collect();
    let (left, top) = (r.left + a, r.top + b);
    let (right, bottom) = (r.right - 1 - a, r.bottom - 1 - b);
    let mut out = Vec::with_capacity(4 * quarter.len());
    out.extend(quarter.iter().map(|&(x, y)| (right + x, top - y)));
    out.extend(quarter.iter().rev().map(|&(x, y)| (right + x, bottom + y)));
    out.extend(quarter.iter().map(|&(x, y)| (left - x, bottom + y)));
    out.extend(quarter.iter().rev().map(|&(x, y)| (left - x, top - y)));
    out.dedup();
    if out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    Some(out)
}

/// The outline of the device rectangle `r` whose corners are quarters of
/// an ellipse `ew` by `eh`, as Windows 98 SE rounds them: one wider and
/// higher than asked for. A size of 0 leaves the corners square, and a
/// rounded rectangle a pixel wide or high has no points. None where the
/// ellipse is too large to list.
pub(super) fn round_rect_points(r: &Rect, ew: i32, eh: i32) -> Option<Vec<(i32, i32)>> {
    if r.width() < 1 || r.height() < 1 {
        return Some(Vec::new());
    }
    if ew == 0 || eh == 0 {
        let (right, bottom) = (r.right - 1, r.bottom - 1);
        let top = [(right, r.top), (r.left, r.top)];
        return Some([top, [(r.left, bottom), (right, bottom)]].concat());
    }
    if r.width() < 2 || r.height() < 2 {
        return Some(Vec::new());
    }
    let corner = |size: i32, side: i32| size.saturating_abs().saturating_add(1).min(side);
    oval_points(r, corner(ew, r.width()), corner(eh, r.height()))
}

/// The points of the arc of the ellipse in `r`, from its pixel in the
/// direction of the first of `ends` from the center to the one in that of
/// the second, counterclockwise: Windows 98 SE keeps SetArcDirection's
/// direction and draws no arc by it. Two ends in the same direction give
/// the whole ellipse, and one at the center none of it
/// (fixtures/probe-polygon-fill). An end is within two pixels of Windows
/// 98 SE's, on either side of it, but for an ellipse 2 pixels wide or high,
/// whose pixels are all in line with the center.
fn arc_pixels(r: &Rect, ends: [(i32, i32); 2]) -> Option<Vec<(i32, i32)>> {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let mut oval = oval_points(r, r.width(), r.height())?;
    let center = pie_center(r);
    if r.width() < 2 || r.height() < 2 || ends.contains(&center) {
        return Some(Vec::new());
    }
    oval.reverse();
    let off = |v: i32, c: i32| f64::from(v) - f64::from(c);
    let angle = |(x, y): (i32, i32)| off(y, center.1).atan2(off(x, center.0));
    let nearest = |end: (i32, i32)| {
        let to = angle(end);
        let off = |i: &usize| {
            let turn = (angle(oval[*i]) - to).rem_euclid(TAU);
            turn.min(TAU - turn)
        };
        (0..oval.len()).min_by(|i, j| off(i).total_cmp(&off(j)))
    };
    let (from, to) = (nearest(ends[0])?, nearest(ends[1])?);
    let n = oval.len();
    // The rounding to pixels can take the ends of a thin or a nearly whole
    // arc past each other, so the angle between them says which it is.
    let turn = (angle(ends[0]) - angle(ends[1])).rem_euclid(TAU);
    let [(ax, ay), (bx, by)] = ends.map(|(x, y)| {
        let off = |v: i32, c: i32| i128::from(v) - i128::from(c);
        (off(x, center.0), off(y, center.1))
    });
    let same = ax * by == ay * bx && ax * bx + ay * by > 0;
    let steps = match (to + n - from) % n {
        _ if same => n,
        steps if turn < FRAC_PI_2 && 2 * steps > n => 0,
        steps if turn > TAU - FRAC_PI_2 && 2 * steps < n => n,
        steps => steps,
    };
    Some((0..=steps).map(|i| oval[(from + i) % n]).collect())
}

/// The pixel in the middle of the ellipse in `r`, where a pie's sides meet.
fn pie_center(r: &Rect) -> (i32, i32) {
    let middle = |from: i32, to: i32| ((i64::from(from) + i64::from(to) - 1).div_euclid(2)) as i32;
    (middle(r.left, r.right), middle(r.top, r.bottom))
}

/// The points of the ellipse in the device rectangle `r`, as a polygon.
fn ellipse_points(r: &Rect) -> Vec<(i32, i32)> {
    let cx = (r.left + r.right - 1) as f64 / 2.0;
    let cy = (r.top + r.bottom - 1) as f64 / 2.0;
    let rx = (r.width() - 1).max(0) as f64 / 2.0;
    let ry = (r.height() - 1).max(0) as f64 / 2.0;
    let n = ((rx + ry) * 2.0).clamp(8.0, 720.0) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let a = i as f64 * std::f64::consts::TAU / n as f64;
        let p = (
            (cx + rx * a.cos()).round() as i32,
            (cy - ry * a.sin()).round() as i32,
        );
        if out.last() != Some(&p) {
            out.push(p);
        }
    }
    out
}

/// The angle of the point (`x`, `y`) seen from the center of `r`,
/// counterclockwise from the right, in radians, as the ellipse scales it.
fn angle_of(r: &Rect, x: i32, y: i32) -> f64 {
    let cx = (r.left + r.right) as f64 / 2.0;
    let cy = (r.top + r.bottom) as f64 / 2.0;
    let rx = (r.width() as f64 / 2.0).max(1.0);
    let ry = (r.height() as f64 / 2.0).max(1.0);
    (-(y as f64 - cy) / ry).atan2((x as f64 - cx) / rx)
}

/// The points of the arc of the ellipse in `r` from the angle `a0` to
/// `a1`, counterclockwise.
fn arc_points(r: &Rect, a0: f64, a1: f64) -> Vec<(i32, i32)> {
    let tau = std::f64::consts::TAU;
    let cx = (r.left + r.right - 1) as f64 / 2.0;
    let cy = (r.top + r.bottom - 1) as f64 / 2.0;
    let rx = (r.width() - 1).max(0) as f64 / 2.0;
    let ry = (r.height() - 1).max(0) as f64 / 2.0;
    let mut sweep = a1 - a0;
    sweep = sweep.rem_euclid(tau);
    if sweep == 0.0 {
        sweep = tau;
    }
    let n = (((rx + ry) * sweep).clamp(4.0, 720.0)) as usize;
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = sweep * i as f64 / n as f64;
        let a = a0 + t;
        let p = (
            (cx + rx * a.cos()).round() as i32,
            (cy - ry * a.sin()).round() as i32,
        );
        if out.last() != Some(&p) {
            out.push(p);
        }
    }
    out
}

/// Ellipse(hdc, left, top, right, bottom).
pub fn ellipse(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    let r = shape_rect(&dc, args);
    ellipse_in(cpu, hdc, &dc, r)
}

/// Ellipse of the device rectangle `r`.
pub(super) fn ellipse_in(cpu: &mut Cpu, hdc: u32, dc: &Dc, r: Rect) -> Option<u32> {
    if in_path(dc) {
        path_figures(cpu, hdc, &[ellipse_points(&r)]);
        return Some(TRUE);
    }
    if r.width() < 2 || r.height() < 2 {
        return Some(TRUE);
    }
    let points = oval_points(&r, r.width(), r.height()).unwrap_or_else(|| ellipse_points(&r));
    draw_figures(cpu, hdc, &[points], true, true);
    Some(TRUE)
}

/// The kinds of arcs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ArcKind {
    Arc,
    Pie,
    Chord,
}

fn arc_like(cpu: &mut Cpu, args: &[u32], kind: ArcKind) -> Option<u32> {
    let hdc = args[0];
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    let r = shape_rect(&dc, args);
    let start = dc.to_device(args[5] as i32, args[6] as i32);
    let end = dc.to_device(args[7] as i32, args[8] as i32);
    arc_in(cpu, hdc, &dc, r, [start, end], kind)
}

/// Arc, Pie or Chord of the device rectangle `r`, from the first of the
/// device points `ends` to the second.
pub(super) fn arc_in(
    cpu: &mut Cpu,
    hdc: u32,
    dc: &Dc,
    r: Rect,
    ends: [(i32, i32); 2],
    kind: ArcKind,
) -> Option<u32> {
    let [(x0, y0), (x1, y1)] = ends;
    let pixels = (!in_path(dc)).then(|| arc_pixels(&r, ends));
    let mut points = pixels.flatten().unwrap_or_else(|| {
        let (a0, a1) = (angle_of(&r, x0, y0), angle_of(&r, x1, y1));
        arc_points(&r, a0, a1)
    });
    if points.is_empty() {
        return Some(TRUE);
    }
    let closed = kind != ArcKind::Arc;
    if kind == ArcKind::Pie {
        points.push(pie_center(&r));
    }
    if in_path(dc) {
        if closed {
            path_figures(cpu, hdc, &[points]);
        } else {
            path_add(cpu, hdc, &points[..1], PT_MOVETO);
            path_add(cpu, hdc, &points[1..], PT_LINETO);
        }
        return Some(TRUE);
    }
    draw_figures(cpu, hdc, &[points], closed, closed);
    Some(TRUE)
}

/// Arc(hdc, left, top, right, bottom, xstart, ystart, xend, yend).
pub fn arc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    arc_like(cpu, args, ArcKind::Arc)
}

pub fn pie(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    arc_like(cpu, args, ArcKind::Pie)
}

pub fn chord(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    arc_like(cpu, args, ArcKind::Chord)
}

/// RoundRect(hdc, left, top, right, bottom, width, height): corners the
/// quarters of an ellipse `width` by `height`.
pub fn round_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    let r = shape_rect(&dc, args);
    round_rect_in(cpu, hdc, &dc, r, (args[5] as i32, args[6] as i32))
}

/// RoundRect of the device rectangle `r`, its corners' ellipse `corner`
/// wide and high in logical units.
pub(super) fn round_rect_in(
    cpu: &mut Cpu,
    hdc: u32,
    dc: &Dc,
    r: Rect,
    corner: (i32, i32),
) -> Option<u32> {
    let ew = dc.width_to_device(corner.0);
    let eh = {
        let (_, y0) = dc.to_device(0, 0);
        let (_, y1) = dc.to_device(0, corner.1);
        (y1 - y0).abs()
    };
    let pixels = (!in_path(dc)).then(|| round_rect_points(&r, ew, eh));
    if let Some(points) = pixels.flatten() {
        if !points.is_empty() {
            draw_figures(cpu, hdc, &[points], true, true);
        }
        return Some(TRUE);
    }
    let (ew, eh) = (ew.min(r.width()).max(1), eh.min(r.height()).max(1));
    let quarter = |cx: Rect, from: f64| arc_points(&cx, from, from + std::f64::consts::FRAC_PI_2);
    let mut points = Vec::new();
    points.extend(quarter(
        Rect::new(r.right - ew, r.top, r.right, r.top + eh),
        0.0,
    ));
    points.extend(quarter(
        Rect::new(r.left, r.top, r.left + ew, r.top + eh),
        std::f64::consts::FRAC_PI_2,
    ));
    points.extend(quarter(
        Rect::new(r.left, r.bottom - eh, r.left + ew, r.bottom),
        std::f64::consts::PI,
    ));
    points.extend(quarter(
        Rect::new(r.right - ew, r.bottom - eh, r.right, r.bottom),
        3.0 * std::f64::consts::FRAC_PI_2,
    ));
    if in_path(dc) {
        path_figures(cpu, hdc, &[points]);
        return Some(TRUE);
    }
    draw_figures(cpu, hdc, &[points], true, true);
    Some(TRUE)
}

/// The points of the Bézier curves from `start` through `points`, three
/// a curve.
fn bezier_points(start: (i32, i32), points: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut out = vec![start];
    let mut p0 = start;
    for c in points.chunks(3) {
        if c.len() < 3 {
            break;
        }
        let (p1, p2, p3) = (c[0], c[1], c[2]);
        let steps = 16;
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let u = 1.0 - t;
            let f = |a: i32, b: i32, c: i32, d: i32| {
                (u * u * u * a as f64
                    + 3.0 * u * u * t * b as f64
                    + 3.0 * u * t * t * c as f64
                    + t * t * t * d as f64)
                    .round() as i32
            };
            out.push((f(p0.0, p1.0, p2.0, p3.0), f(p0.1, p1.1, p2.1, p3.1)));
        }
        p0 = p3;
    }
    out
}

/// PolyBezier(hdc, points, count).
pub fn poly_bezier(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, at, count) = (args[0], args[1], args[2]);
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    if count < 4 || (count - 1) % 3 != 0 {
        return Some(FALSE);
    }
    let points: Vec<(i32, i32)> = read_points(cpu, at, count)
        .into_iter()
        .map(|(x, y)| dc.to_device(x, y))
        .collect();
    let line = bezier_points(points[0], &points[1..]);
    if in_path(&dc) {
        path_add(cpu, hdc, &points[..1], PT_MOVETO);
        path_add(cpu, hdc, &points[1..], PT_BEZIERTO);
        return Some(TRUE);
    }
    draw_figures(cpu, hdc, &[line], false, false);
    Some(TRUE)
}

/// PolyBezierTo(hdc, points, count): from the current position.
pub fn poly_bezier_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, at, count) = (args[0], args[1], args[2]);
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    if count == 0 || count % 3 != 0 {
        return Some(FALSE);
    }
    let logical = read_points(cpu, at, count);
    let last = *logical.last().unwrap();
    let points: Vec<(i32, i32)> = logical.iter().map(|&(x, y)| dc.to_device(x, y)).collect();
    let start = dc.to_device(dc.attrs.pos.0, dc.attrs.pos.1);
    dc::with(cpu, hdc, |d| d.attrs.pos = last);
    if in_path(&dc) {
        let starts = dc.path.last().is_none_or(|p| p.2 & PT_CLOSEFIGURE != 0);
        if starts {
            path_add(cpu, hdc, &[start], PT_MOVETO);
        }
        path_add(cpu, hdc, &points, PT_BEZIERTO);
        return Some(TRUE);
    }
    let line = bezier_points(start, &points);
    draw_figures(cpu, hdc, &[line], false, false);
    Some(TRUE)
}

/// PatBlt(hdc, x, y, width, height, rop): the brush, the destination
/// or both.
pub fn pat_blt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let rop = args[5];
    let r = (args[0], [args[1], args[2], args[3], args[4]]);
    if uses_source((rop >> 16) as u8) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    Some(blit(cpu, r.0, r.1.map(|v| v as i32), None, rop) as u32)
}

/// GDI32's PatBlt: `pat_blt` with 16 bits of each coordinate and size
/// (`coord`), as Windows 98 SE keeps them ("more PatBlt at 65534: 1 row
/// 0011111111111111", "at 65538: 1 row 1100001111111111", "width 65539:
/// 1 row 0001111111111111" in results-more-win98se-86box.txt).
pub fn pat_blt_api(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut args = args.to_vec();
    for v in &mut args[1..5] {
        *v = coord(*v);
    }
    pat_blt(cpu, &args)
}

/// A coordinate or size a program gives BitBlt or StretchBlt: Windows 98
/// SE keeps its low 16 bits ("edge wrap BitBlt at 65534: 1 err 0 row
/// 0011111111111111", "at -2147483647: 1 err 0 row 1000011111111111",
/// "edge wrap BitBlt from source x at 65534: 1 err 0 row
/// 1111001111111111" in results-edge-win98se-86box.txt; "wrap2 BitBlt
/// width 65539: 1 err 0 row 0001111111111111", "StretchBlt source height
/// 65538: 1 err 0 column 0000000011111111" in
/// results-wrap2-win98se-86box.txt).
fn coord(v: u32) -> u32 {
    v as u16 as i16 as u32
}

/// GDI32's BitBlt: `bit_blt` with 16 bits of each coordinate (`coord`).
/// The emulator's own callers use `bit_blt`, whose values aren't a
/// program's.
pub fn bit_blt_api(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut args = args.to_vec();
    for v in &mut args[1..5] {
        *v = coord(*v);
    }
    for v in &mut args[6..8] {
        *v = coord(*v);
    }
    bit_blt(cpu, &args)
}

/// GDI32's StretchBlt: `stretch_blt` with 16 bits of each coordinate
/// and size (`coord`). OLE's `IPicture::Render` passes HIMETRIC source
/// values past 16 bits to `stretch_blt` itself.
pub fn stretch_blt_api(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut args = args.to_vec();
    for v in &mut args[1..5] {
        *v = coord(*v);
    }
    for v in &mut args[6..10] {
        *v = coord(*v);
    }
    stretch_blt(cpu, &args)
}

/// BitBlt(dst, x, y, width, height, src, xsrc, ysrc, rop).
pub fn bit_blt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let rop = args[8];
    let dst = [args[1], args[2], args[3], args[4]].map(|v| v as i32);
    let src = if uses_source((rop >> 16) as u8) {
        Some((args[5], [args[6] as i32, args[7] as i32, dst[2], dst[3]]))
    } else {
        None
    };
    if src.is_some() && args[5] == 0 {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    }
    if src.is_none() {
        let from = [args[6] as i32, args[7] as i32, dst[2], dst[3]];
        return Some(fill(cpu, args[0], dst, (args[5], from), rop));
    }
    Some(blit_answer(cpu, args[0], dst, src, rop))
}

/// StretchBlt(dst, x, y, width, height, src, xsrc, ysrc, wsrc, hsrc,
/// rop).
pub fn stretch_blt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let rop = args[10];
    let dst = [args[1], args[2], args[3], args[4]].map(|v| v as i32);
    let from = [args[6], args[7], args[8], args[9]].map(|v| v as i32);
    // It needs a source DC for an operation that has no source, too, and
    // leaves no error without one ("StretchBlt with no source DC" in
    // fixtures/probe-patblt-negative).
    let sourced = uses_source((rop >> 16) as u8);
    if args[5] == 0 {
        if sourced {
            set_error(cpu, ERROR_INVALID_HANDLE);
        }
        return Some(FALSE);
    }
    if !sourced {
        return Some(fill(cpu, args[0], dst, (args[5], from), rop));
    }
    Some(blit_answer(cpu, args[0], dst, Some((args[5], from)), rop))
}

/// BitBlt's and StretchBlt's answer for an operation that has no source,
/// with the source DC (0 for none) and the source's rectangle that they
/// were given. With a source that isn't a DC it draws nothing and fails.
fn fill(cpu: &mut Cpu, hdst: u32, dst: [i32; 4], (hsrc, from): (u32, [i32; 4]), rop: u32) -> u32 {
    if hsrc == 0 {
        return blit_answer(cpu, hdst, dst, None, rop);
    }
    let Some(sdc) = gdi(cpu).dc(hsrc).cloned() else {
        return 0;
    };
    let unread = Unread {
        rect: device_rect(cpu, hsrc, from),
        origin: dc::place(cpu, hsrc).map_or((0, 0), |p| p.origin),
        size: own_size(cpu, &sdc),
        section: section_dc(cpu, hsrc),
    };
    fill_beside(cpu, hdst, dst, unread, rop)
}

/// The source that a blit with an operation that has none was given.
pub struct Unread {
    /// Its x, y, width and height in device pixels.
    pub rect: [i32; 4],
    /// Where its DC's device origin lies in its bitmap.
    pub origin: (i32, i32),
    /// The bitmap's width and height, if it is one of GDI's.
    pub size: Option<(i32, i32)>,
    /// Whether the bitmap is a DIB section.
    pub section: bool,
}

/// A blit with an operation that has no source, given one. Windows 98 SE
/// reads none of it, but goes by it (fixtures/probe-patblt-negative). At
/// the source's size in device pixels, from a bitmap of the target's kind
/// (both DIB sections, or neither) or with a target of positive size, it
/// fills as PatBlt does: a size that runs backwards covers the pixels
/// before its start (`blit`).
///
/// The others are stretches or mirrored copies to Windows. From a source
/// of no size such a blit draws nothing and succeeds. Where the source
/// reaches past a bitmap of GDI's it fails, whichever way it runs ("1 by
/// 1: StretchBlt from twice the size 3,2 -2x-1"). Else a size that runs
/// backwards covers its start pixel and those before it (`span`).
pub fn fill_beside(cpu: &mut Cpu, hdst: u32, dst: [i32; 4], from: Unread, rop: u32) -> u32 {
    let [x, y, w, h] = device_rect(cpu, hdst, dst);
    let [sx, sy, sw, sh] = from.rect;
    let backwards = w < 0 || h < 0;
    let stretched = (sw, sh) != (w, h);
    if !stretched && !(backwards && from.section != section_dc(cpu, hdst)) {
        return blit_answer(cpu, hdst, dst, None, rop);
    }
    if sw == 0 || sh == 0 {
        return 1;
    }
    if let Some(size) = from.size {
        let ends = (sx, sy, sx.wrapping_add(sw), sy.wrapping_add(sh));
        if source_inside(from.origin, size, ends) != (true, true) {
            return 0;
        }
    }
    if !backwards || super::print::is_info(cpu, hdst) {
        return blit_answer(cpu, hdst, dst, None, rop);
    }
    let to = (x, y, x.wrapping_add(w), y.wrapping_add(h));
    u32::from(blit_with(cpu, hdst, to, None, rop, Stretch::Gdi))
}

/// What BitBlt and StretchBlt give back when they draw. On Windows 98 SE,
/// the same on the S3 ViRGE and the S3 Trio64, at every desktop depth
/// (results-new-win98se-86box.txt, results-new-trio64-win98se-86box.txt):
/// - from a DIB section into a bitmap of the screen's format, a window or
///   the screen, not mirrored, the display driver's rows: a stretch's
///   source rows, a copy at its size its rows into a bitmap and the
///   section's height into a window or the screen ("rule32 24-bit
///   section to screen-format: 4x3 5 ... 4x-3 1 -4x3 1 8x9 5; from back
///   across 1 ...; BitBlt all 9, at 2,3 5, from 0,7 2 rows 2, past 6",
///   "rule32 8-bit section to a window: ... BitBlt all 9, at 2,3 9",
///   "rule30 8 bits 24-bit section to a window: BitBlt 6, StretchBlt 3");
/// - between two bitmaps of GDI's (a window, the screen or a display DC
///   as one: "srcrows a window to mono: 4x6 4 4x4 5", "the screen to
///   screen-format: 4x6 4", "a display DC to a window: 4x6 4", against
///   "a window to 8-bit section: 4x6 1" in results-srcrows-win98se-86box.txt),
///   or two DIB sections,
///   not mirrored, a stretch within one pixel of its source both ways:
///   the source's width one row taller, 1 one taller and wider, else its
///   rows ("rule34 mono to mono from 4x5: 4x6 4 4x4 5 5x5 5 3x5 5 5x6 1
///   3x4 5 5x4 5 3x6 4 4x7 1 6x5 1", "from 6x5: 6x6 6", "8-bit section to
///   8-bit section from 4x5 past the edge: 4x6 4", "rule32 screen-format
///   to a window: ... 4x4 5", against "8-bit section to mono from 4x5: 4x6
///   1", "screen-format to 8-bit section from 4x5: 4x6 1", "target
///   mirrored across", "source mirrored down");
/// - into the printer, as the Canon Bubble-Jet BJC-4000's: from a
///   section its rows on a page, 1 before StartPage or outside a job;
///   from a bitmap of GDI's the same as between two, but 0 at its size
///   and one pixel larger both ways; from a window, the screen or a
///   display DC 0 (below). The emulator's printer has 24 bits, so it
///   follows the colour printer's answers (results-prncol-win98se-86box.txt
///   and results-prncol-trio64-win98se-86box.txt, the same on both
///   cards). The HP LaserJet Series II, a 1-bit printer, gives back the
///   same values, and differs only in the error a mirrored DIB section
///   leaves (`PRINTER_DIB_ERROR`);
/// - else 1 ("rule30 16 bits mono to 1-bit section: BitBlt 1, StretchBlt
///   grow 1, shrink 1").
///
/// Sizes negative the same way in the target and the source count as
/// their sizes, but from a section (below).
///
/// The printer's blits follow two printers. The emulator's printer is a
/// 24-bit colour device, so blits into it follow the colour Canon
/// BJC-4000's answers (above). Blits from its DCs (`blit_marked`) follow
/// the 1-bit HP LaserJet Series II: 1-bit zeros into a bitmap, white
/// paper into its own DC and black into its others. Only the LaserJet's
/// logs settle what those blits draw. The probe doesn't decode the
/// Canon's raster, whose pages show it draws neither paper nor black
/// there, and the Canon's blit stretched into a bitmap counts as a first
/// stretch where the LaserJet's doesn't (fixtures/probe-enh-metafile/
/// README.md, "From a printer's DC"). What a colour printer's DC gives a
/// blit is open (#4792).
fn blit_answer(
    cpu: &mut Cpu,
    hdst: u32,
    dst: [i32; 4],
    src: Option<(u32, [i32; 4])>,
    rop: u32,
) -> u32 {
    // Into a printer, not its information context: whether it has a
    // page started.
    let printer = (super::print::is_printer_dc(cpu, hdst) && !super::print::is_info(cpu, hdst))
        .then(|| super::print::on_page(cpu, hdst));
    // The error the blit leaves (below).
    let mut error = None;
    // What follows goes by the sizes in device units, each DC's mapping
    // applied: a mapping that flips one way mirrors the blit, and one
    // that scales stretches it, into memory DCs and the printer alike
    // ("more mapped mono to mono target y flipped: 4x6 from 4x5 1/0",
    // "8-bit section to screen-format target scaled 2: 4x6 from 4x5 5/0
    // ...; BitBlt 4x5 5/0", "8-bit section to the printer source y
    // flipped: 4x6 from 4x5 1/87", "more printer y-up page from 8-bit
    // section: ... 4x-6 from 4x5 5/0" in results-more-win98se-86box.txt).
    let logical = (dst, src);
    let dst = device_rect(cpu, hdst, dst);
    let src = src.map(|(hsrc, s)| (hsrc, device_rect(cpu, hsrc, s)));
    let answer = src.and_then(|(hsrc, s)| {
        // A blit of no size draws nothing and gives back 1 ("rule11
        // 8-bit section on white 0,16 from 0,0,8,0: 1", "rule35"), but
        // from a window, the screen or a display DC into the printer's
        // page it leaves error 87 where the target has none ("prnwin from a
        // window: ... 0x6 from 4x5 1/87 4x6 from 0x5 1/0" in
        // results-prnwin-win98se-86box.txt).
        if dst[2] == 0 || dst[3] == 0 || s[2] == 0 || s[3] == 0 {
            if printer == Some(true) && s[2] != 0 && s[3] != 0 && screen_dc(cpu, hsrc) {
                error = Some(ERROR_INVALID_PARAMETER);
            }
            return None;
        }
        // Mirrored, it gives back 1. Sizes negative the same way in the
        // target and the source don't mirror: those are taken as their
        // sizes, but from a DIB section into a bitmap of GDI's, a
        // window, the screen or the printer, which gives back 1 for them
        // ("mirr mono to mono: -4x6 from -4x5 4/0 4x-6 from 4x-5 4/0
        // -4x-6 from -4x-5 4/0 -4x5 from -4x5 1/0 -4x4 from -4x5 5/0",
        // "mirr a window to mono: -4x6 from -4x5 4/0", "mirr mono to the
        // printer: -4x6 from -4x5 4/0 ... -4x5 from -4x5 0/0", "mirr
        // 8-bit section to 8-bit section: -4x6 from -4x5 4/0", against
        // "mirr 8-bit section to screen-format: -4x6 from -4x5 1/0 ... 4x6
        // from 4x5 5/0", in results-mirr-win98se-86box.txt).
        // Into the printer from a window, the screen or a display DC it
        // gives back 0, with error 87 on a page ("prnwin from a window:
        // ... -4x6 from 4x5 0/87"), and from a DIB section 1, with the
        // Canon's error 2306 on a page and off one (`PRINTER_DIB_ERROR`).
        if (dst[2] < 0) != (s[2] < 0) || (dst[3] < 0) != (s[3] < 0) {
            let screen = screen_dc(cpu, hsrc);
            if printer.is_some() && section_dc(cpu, hsrc) {
                error = Some(PRINTER_DIB_ERROR);
            } else if printer == Some(true) && screen {
                error = Some(ERROR_INVALID_PARAMETER);
            }
            return (printer.is_some() && screen).then_some(0);
        }
        let negative = dst[2] < 0 || dst[3] < 0;
        let (dst, s) = (dst.map(i32::abs), s.map(i32::abs));
        let g = gdi(cpu);
        // A memory DC's bitmap: a DIB section or not, its bits, height.
        let kind = |h: u32| {
            let d = g.dc(h)?;
            match d.kind {
                dc::DISPLAY | dc::WINDOW => Some(None),
                dc::MEMORY => g
                    .bitmap(d.attrs.bitmap)
                    .map(|b| Some((b.dib.is_some(), b.bpp, b.height))),
                _ => None,
            }
        };
        // A window, the screen or a display DC as the source counts as a
        // bitmap of GDI's, but into the printer.
        let screen = kind(hsrc)?;
        let (from_section, height) = match screen {
            Some((section, _, height)) => (section, height),
            None => (false, 0),
        };
        let stretched = (s[2], s[3]) != (dst[2], dst[3]);
        let (dw, dh) = (dst[2] - s[2], dst[3] - s[3]);
        let near = dw.abs() <= 1 && dh.abs() <= 1;
        if let Some(on_page) = printer {
            // On a page, a window, the screen or a display DC leave error
            // 87 ("prnwin from a window: 4x6 from 4x5 0/87" in
            // results-prnwin-win98se-86box.txt); off a page, with no
            // document, before StartPage, after Escape(STARTDOC), between
            // pages or after EndDoc, they leave none, here or above ("more
            // printer before StartPage from a window: 4x6 from 4x5 0/0" in
            // results-more-win98se-86box.txt). A DIB section with sizes
            // negative leaves the Canon's error 2306 on a page and off one
            // (`PRINTER_DIB_ERROR`).
            if from_section && negative {
                error = Some(PRINTER_DIB_ERROR);
            } else if on_page && screen.is_none() {
                error = Some(ERROR_INVALID_PARAMETER);
            }
            // Into the printer's page a DIB section gives back rows
            // as into a bitmap, once StartPage started it; a bitmap of
            // GDI's the same as between two such bitmaps, but 0 at its
            // size, by BitBlt too, and one pixel larger both ways, and a
            // window, the screen or a display DC 0, though they draw
            // ("prnrows mono BitBlt 4x5: 0, bytes 99 sum 5918782B" as
            // "8-bit section BitBlt 4x5: 5", in
            // results-prnrows-win98se-86box.txt; "srcrows 8-bit section
            // to the printer: 4x6 1" outside a job in
            // results-srcrows-win98se-86box.txt; "edge printer from
            // 8-bit section before StartPage rop CC0020: 4x6 1/0", "from
            // a window rop CC0020: 4x6 0/87 4x4 0/87", "from 24-bit
            // section rop CC0020: 4x6 5/0", "from mono rop 330008: 4x6
            // 4/0" in results-edge-win98se-86box.txt; "wrap2 page from a
            // window: 0 err 87, file 47655 bytes" against "from nothing:
            // -1 err 0, file 47 bytes" in
            // results-wrap2-win98se-86box.txt).
            return if from_section {
                (on_page && !negative).then_some(if stretched { s[3] } else { dst[3] })
            } else if screen.is_none() || !stretched || (dw, dh) == (1, 1) {
                Some(0)
            } else if near {
                Some(if dh == 1 { s[2] } else { s[3] })
            } else {
                None
            };
        }
        let to = kind(hdst)?;
        if from_section && to.is_none_or(|(section, bpp, _)| !section && bpp > 1) {
            if negative {
                return None;
            }
            return Some(match (stretched, to) {
                (true, _) => s[3],
                (false, None) => height.abs(),
                (false, Some(_)) => dst[3],
            });
        }
        let to_section = to.is_some_and(|(section, _, _)| section);
        if from_section != to_section || !stretched || !near {
            return None;
        }
        match (dw, dh) {
            (1, 1) => None,
            (_, 1) => Some(s[2]),
            _ => Some(s[3]),
        }
    });
    let done = blit_marked(cpu, hdst, logical.0, logical.1, rop);
    // Its first in a new printer DC too ("wrap2 page from a window: 0 err
    // 87" in results-wrap2-win98se-86box.txt).
    if let Some(e) = error {
        set_error(cpu, e);
    }
    if done {
        answer.map_or(1, |v| v as u32)
    } else {
        0
    }
}

/// The logical rectangle `r` (x, y, width, height) of `hdc` in device
/// units: its corner and its size, negative where the mapping turns it
/// round. A handle that isn't a DC's keeps `r`.
fn device_rect(cpu: &mut Cpu, hdc: u32, r: [i32; 4]) -> [i32; 4] {
    let Some(d) = gdi(cpu).dc(hdc) else {
        return r;
    };
    let (x0, y0) = d.to_device(r[0], r[1]);
    let (x1, y1) = d.to_device(r[0].wrapping_add(r[2]), r[1].wrapping_add(r[3]));
    [x0, y0, x1.wrapping_sub(x0), y1.wrapping_sub(y0)]
}

/// The error a blit from a DIB section into the Canon Bubble-Jet
/// BJC-4000 leaves when the section is mirrored or both its sizes and
/// the target's are negative, on a page and off one, with no document,
/// before StartPage, after EndDoc and after Escape(STARTDOC) ("prncol
/// no document from 8-bit section: ... -4x6 from 4x5 1/2306 4x-6 from
/// 4x5 1/2306 -4x6 from -4x5 1/2306", "prncol on a page from 8-bit
/// section: ... -4x6 from 4x5 1/2306" in
/// results-prncol-win98se-86box.txt). The HP LaserJet Series II leaves
/// error 87 on a page and none off one ("prnwin from 8-bit section: ...
/// -4x6 from 4x5 1/87" in results-prnwin-win98se-86box.txt, "more
/// printer before StartPage from 8-bit section: ... -4x6 from 4x5 1/0"
/// in results-more-win98se-86box.txt). The emulator's printer, of 24
/// bits, follows the colour one.
const PRINTER_DIB_ERROR: u32 = 2306;

/// Whether `hdc` is a memory DC holding a DIB section.
fn section_dc(cpu: &mut Cpu, hdc: u32) -> bool {
    let g = gdi(cpu);
    g.dc(hdc)
        .filter(|d| d.kind == dc::MEMORY)
        .and_then(|d| g.bitmap(d.attrs.bitmap))
        .is_some_and(|b| b.dib.is_some())
}

/// Whether `hdc` is a window's DC, the screen's or a display DC.
fn screen_dc(cpu: &mut Cpu, hdc: u32) -> bool {
    gdi(cpu)
        .dc(hdc)
        .is_some_and(|d| matches!(d.kind, dc::DISPLAY | dc::WINDOW))
}

fn blit_marked(
    cpu: &mut Cpu,
    hdst: u32,
    dst: [i32; 4],
    src: Option<(u32, [i32; 4])>,
    rop: u32,
) -> bool {
    // The printer's information context has no page: a blit into it
    // fails, with no error ("edge printer from mono into the IC rop
    // CC0020: 4x6 0/0", "from 8-bit section into the IC rop CC0020: 4x6
    // 0/0" in results-edge-win98se-86box.txt).
    if super::print::is_info(cpu, hdst) {
        return false;
    }
    let (target, into) = gdi(cpu)
        .dc(hdst)
        .map_or((0, None), |d| (d.attrs.bitmap, Some(d.kind)));
    let (section, mono) = gdi(cpu).bitmap(target).map_or((false, false), |b| {
        (b.dib.is_some(), b.dib.is_none() && b.bpp == 1)
    });
    // What counts, and what Windows does with it (`Blit`): draws it,
    // fails it, or draws a printer's pixels as 1-bit zeros, as white
    // paper or as black.
    let mut how = BlitAction::Draw;
    let counts = match src {
        Some((hsrc, s)) => {
            let stretched = (s[2], s[3]) != (dst[2], dst[3]);
            let mirrored = (s[2] < 0) != (dst[2] < 0) || (s[3] < 0) != (dst[3] < 0);
            match gdi(cpu).dc(hsrc).map(|d| d.kind) {
                // A memory DC that was deleted counts, at any size; a
                // deleted printer or display DC, or a handle that never
                // was a DC, doesn't. `blit` fails them all, with no error
                // ("first blit from a deleted DC", "from a deleted
                // printer DC", "a deleted display DC", "from a window
                // handle", "a bitmap handle", "the value 1234").
                None => was_dc(cpu, hsrc),
                // A printer's into a memory DC fails but for a
                // StretchBlt at another size, not mirrored, into a bitmap,
                // as from the LaserJet, whose pixels read as 1-bit zeros
                // ("first StretchBlt from a printer at another size into
                // a bitmap (its DC 1): 1", and "pixels after StretchBlt
                // from a printer at another size, NOTSRCCOPY", "SRCCOPY,
                // text red", in results-printer-win98se-86box.txt; in some
                // runs as ones on some targets, for no reason the logs
                // settle, README.md). Into a window's or a display DC it
                // fails ("from a printer into a window: 0", "into a display
                // DC: 0"); into a printer's it returns 1 ("into its own DC:
                // 1", "into another DC of it: 1"). Into its own DC the
                // printer reads as white paper: "printer Probe printer page
                // 0 with it copied with BitBlt" is the page without the
                // copy, "white paper copied onto the second with BitBlt"
                // erases the second square, "with StretchBlt mirrored" all
                // but its first column, and "with BitBlt NOTSRCCOPY" and
                // "SRCAND" leave it. Not every time: in the third pass of
                // three logs one copy read what was drawn ("a square at
                // 0,200 copied to 100,200", "with BitBlt NOTSRCCOPY"), and
                // in results-printer-run6-win98se-86box.txt every copy
                // printed something else; here always paper. From another
                // DC of it the printer reads as black, drawn or not, but
                // for a few stray bits that change from run to run ("a
                // square, another DC of the printer copied onto blank paper
                // with BitBlt", "stretched onto blank paper", "another DC
                // that drew a square copied onto blank paper", "with
                // NOTSRCCOPY", "with SRCPAINT", "mirrored", whose pages'
                // bytes, "page 0.13 bytes", print a black square): here all
                // black. These are the LaserJet's pages; the Canon's own DC
                // isn't paper nor its other DC black ("page C0.4 bytes",
                // "page C0.13 bytes"), and the emulator's printer follows
                // the LaserJet.
                Some(dc::PRINTER) => {
                    how = match into {
                        Some(dc::MEMORY) if stretched && !mirrored && !section => BlitAction::Zeros,
                        Some(dc::PRINTER) if hsrc == hdst => BlitAction::Paper,
                        Some(dc::PRINTER) => BlitAction::Ink,
                        _ => BlitAction::Fail,
                    };
                    into == Some(dc::MEMORY) && (mirrored || section)
                }
                _ if mirrored => true,
                _ if hsrc == hdst => stretched && !mono,
                // From another memory DC a stretch counts where the source
                // or the target is a DIB section; at its size, or between
                // two bitmaps of GDI's, it counts only once the source DC
                // is deleted (`dc::delete`): "rule21 first StretchBlt from
                // a monochrome bitmap across only into a bottom-up
                // section: 1, then StretchDIBits err 87", "into a bitmap:
                // 1, then StretchDIBits err 0", "from a 24-bit section
                // across only into a bitmap: 4, then StretchDIBits err 87",
                // "at its size into a bottom-up section: 1, then
                // StretchDIBits err 0", in results-new-win98se-86box.txt
                // and results-new-trio64-win98se-86box.txt.
                Some(dc::MEMORY) => {
                    let g = gdi(cpu);
                    let from_section = g
                        .dc(hsrc)
                        .and_then(|d| g.bitmap(d.attrs.bitmap))
                        .is_some_and(|b| b.dib.is_some());
                    stretched && (section || from_section)
                }
                _ => stretched && (section || !mono && dc::device_depth(cpu) == 24),
            }
        }
        None => false,
    };
    let done = match how {
        BlitAction::Draw => blit(cpu, hdst, dst, src, rop),
        BlitAction::Fail => false,
        BlitAction::Zeros | BlitAction::Paper | BlitAction::Ink => {
            let size = src.map_or((1, 1), |(_, s)| (s[2], s[3]));
            let color = match how {
                BlitAction::Paper => Some(0xFF_FFFF),
                BlitAction::Ink => Some(0),
                _ => None,
            };
            blit_blank(cpu, hdst, dst, size, rop, color)
        }
    };
    let deleted = src.is_some_and(|(hsrc, _)| was_dc(cpu, hsrc));
    if counts && (done || how == BlitAction::Fail || deleted) {
        dc::mark_stretched(cpu, hdst);
    }
    // The target remembers a memory DC it was drawn from, for DeleteDC.
    if let Some((hsrc, _)) = src
        && hsrc != hdst
        && into == Some(dc::MEMORY)
        && gdi(cpu).dc(hsrc).is_some_and(|d| d.kind == dc::MEMORY)
        && let Some(d) = gdi(cpu).dc_mut(hdst)
        && !d.sources.contains(&hsrc)
    {
        d.sources.push(hsrc);
        if let Some(s) = gdi(cpu).dc_mut(hsrc) {
            *s.a_source = true;
        }
    }
    done
}

/// Whether `handle` is a memory DC's that DeleteDC deleted. Windows' and
/// GDI's handles share numbers here, so one a live window holds is taken
/// as the window's, whose blit doesn't count ("first blit from a window
/// handle"). Whether Windows 98 SE counts a blit from a deleted DC's
/// number that a live window also holds wasn't probed (#4673).
fn was_dc(cpu: &mut Cpu, handle: u32) -> bool {
    gdi(cpu).deleted_dcs.contains(&handle) && !cpu.bus.win32.user.is_window(handle)
}

/// What `blit_marked` does with a blit.
#[derive(Clone, Copy, PartialEq)]
enum BlitAction {
    Draw,
    Fail,
    /// Draws from a source of 1-bit zeros of the source's size, which
    /// a color target takes as its DC's text color (`blit_blank`).
    Zeros,
    /// Draws from a source of white of the source's size (`blit_blank`).
    Paper,
    /// Draws from a source of black of the source's size (`blit_blank`).
    Ink,
}

/// A blit into `hdst` at `dst` from a source of `size` whose pixels are
/// all `color`, or with none a monochrome one whose pixels are all 0,
/// through the raster operation `rop`.
fn blit_blank(
    cpu: &mut Cpu,
    hdst: u32,
    dst: [i32; 4],
    size: (i32, i32),
    rop: u32,
    color: Option<u32>,
) -> bool {
    let Some(ddc) = dc_of(cpu, hdst) else {
        return false;
    };
    let (x0, y0) = ddc.to_device(dst[0], dst[1]);
    let (x1, y1) = ddc.to_device(dst[0].wrapping_add(dst[2]), dst[1].wrapping_add(dst[3]));
    // Every pixel of the source is the same, so it draws the same at any
    // size: at most the destination's size on the device, and no larger
    // than the device. The program's size is in its own logical units,
    // which can be large (a printer's page in MM_HIMETRIC) or garbage.
    let (dw, dh) = super::dc::device_size(cpu, &ddc);
    let fit = |logical: i32, device: i32, most: i32| {
        let n = logical.unsigned_abs().min(device.unsigned_abs());
        n.min(most.max(1) as u32).max(1) as i32
    };
    let w = fit(size.0, x1.wrapping_sub(x0), dw);
    let h = fit(size.1, y1.wrapping_sub(y0), dh);
    let mut surface = match color {
        Some(color) => {
            let mut s = Surface::memory(w, h, 24, Vec::new(), default_masks(24));
            for y in 0..h {
                for x in 0..w {
                    s.put(x, y, color);
                }
            }
            s
        }
        None => Surface::memory(w, h, 1, vec![0, 0xFF_FFFF], [0; 3]),
    };
    surface.mono = color.is_none();
    let source = Source {
        surface,
        bk_color: 0xFF_FFFF,
        bk_through: None,
        origin: (0, 0),
        drawn: None,
    };
    let from = Some((source, (0, 0, w, h)));
    blit_with(cpu, hdst, (x0, y0, x1, y1), from, rop, Stretch::Gdi)
}

/// A source of pixels for a blit: a surface and how its values become
/// the destination's.
pub struct Source {
    pub surface: Surface,
    /// The source DC's background color, for a blit from color to
    /// monochrome.
    pub bk_color: u32,
    /// On a palette device, that color as the program set it, and the
    /// source DC's palette: they give the pixels that match
    /// (`bk_value`).
    pub bk_through: Option<(u32, u32)>,
    /// Where its device origin is.
    pub origin: (i32, i32),
    /// For an RLE DIB, which of the surface's pixels its codes set, a row
    /// of its width at a time (`bitmap::read_dib_drawn`): the blit leaves
    /// the destination as it is where they skipped one. The DIB of an
    /// enhanced metafile's BITBLT or STRETCHBLT record has them all set.
    /// Windows stretches both as pixels of the target's own kind
    /// (`shrinks_unmerged`).
    pub drawn: Option<Vec<bool>>,
}

impl Source {
    /// Whether the blit leaves the destination where it reads the
    /// surface's pixel (`x`, `y`), which is loaded: the RLE codes
    /// skipped it.
    #[inline]
    fn skips(&self, x: i32, y: i32) -> bool {
        self.drawn.as_ref().is_some_and(|d| {
            let w = self.surface.width as usize;
            !d.get(y as usize * w + x as usize).copied().unwrap_or(false)
        })
    }
}

/// The blit's work: `dst` is x, y, width and height in the destination
/// DC's logical units; `src` the source DC and its x, y, width and
/// height. Whether it did it.
pub fn blit(
    cpu: &mut Cpu,
    hdst: u32,
    dst: [i32; 4],
    src: Option<(u32, [i32; 4])>,
    rop: u32,
) -> bool {
    let Some(ddc) = dc_of(cpu, hdst) else {
        return false;
    };
    let (mut x0, mut y0) = ddc.to_device(dst[0], dst[1]);
    let (mut x1, mut y1) = ddc.to_device(dst[0].wrapping_add(dst[2]), dst[1].wrapping_add(dst[3]));
    let source = match src {
        Some((hsrc, s)) => {
            // A source that isn't a DC, deleted or never one, fails the
            // blit and leaves no error ("first blit from a deleted DC",
            // "from a window handle", "the value 1234" in
            // results-depth-win98se-86box.txt).
            let Some(sdc) = gdi(cpu).dc(hsrc).cloned() else {
                return false;
            };
            let (mut sx0, mut sy0) = sdc.to_device(s[0], s[1]);
            let (mut sx1, mut sy1) =
                sdc.to_device(s[0].wrapping_add(s[2]), s[1].wrapping_add(s[3]));
            let Some(place) = dc::place(cpu, hsrc) else {
                return false;
            };
            let into = (ddc.kind == dc::MEMORY).then_some(ddc.attrs.bitmap);
            // Sizes compared unwrapped, so a copy whose ends wrapped
            // past i32 isn't taken for one mirrored both ways. BitBlt and
            // StretchBlt keep 16 bits of a program's coordinate (`coord`),
            // but the emulator's own callers and a mapping mode's scale
            // can take one that far.
            let size = |a: i32, b: i32| i64::from(b) - i64::from(a);
            // A source of no width or height into a target of some draws
            // nothing and succeeds, from a DIB section or a bitmap of
            // GDI's ("rule11 8-bit
            // section on white 0,16 from 0,0,8,0: 1
            // 11111111111111111111111111111111", "mono on white 0,16 from
            // 0,0,8,0: 1", in results-kept-win98se-86box.txt and
            // results-kept-trio64-win98se-86box.txt).
            if (size(sx0, sx1) == 0 || size(sy0, sy1) == 0)
                && size(x0, x1) != 0
                && size(y0, y1) != 0
            {
                return true;
            }
            if size(sx0, sx1) == size(x0, x1)
                && size(sy0, sy1) == size(y0, y1)
                && turns_round(cpu, place.target, into)
            {
                if x1 < x0 {
                    (x0, x1, sx0, sx1) = (x1, x0, sx1, sx0);
                }
                if y1 < y0 {
                    (y0, y1, sy0, sy1) = (y1, y0, sy1, sy0);
                }
            }
            if (size(sx0, sx1) != size(x0, x1) || size(sy0, sy1) != size(y0, y1))
                && !source_fits(cpu, &sdc, place.origin, (sx0, sy0, sx1, sy1))
            {
                return false;
            }
            // Within one 1-bit bitmap, monochrome of GDI's or a DIB
            // section, a copy at its size not mirrored (after it turns
            // round) onto pixels of its own after it (lower, or to the
            // right in the same rows) leaves the bitmap as it was, and
            // succeeds ("rule within mono StretchBlt 2,5 from 0,5:
            // 1,1011000000000000", "BitBlt 2,5 from 0,5", "rule2 within
            // mono 0,1,5,2 from 0,0,5,2" and "1,1,5,2 from 0,0,5,2",
            // "rule within 1-bit section StretchBlt 2,5 from 0,5:
            // 1,1011000000000000" unchanged; up or left it copies,
            // "0,0,5,2 from 0,1,5,2", "1,0,5,2 from 0,1,5,2", "0,0,5,1
            // from 2,0,5,1", "rule within 1-bit section StretchBlt 0,5
            // from 2,5: 1,1100000000000000", and so do stretches,
            // "1,0,3,1 from 0,0,5,1", a copy that turned round from
            // pixel -1 cut clear of its source, "rule within mono
            // StretchBlt 8,-5 from 4,-5: 1,1011101100000000", and
            // bitmaps of more bits, "rule within screen-format
            // StretchBlt 2,5 from 0,5: 1,1010110000000000", "rule within
            // 24-bit section StretchBlt 2,5 from 0,5"; in
            // results-kept-win98se-86box.txt and
            // results-kept-trio64-win98se-86box.txt).
            let one_bit = gdi(cpu)
                .bitmap(sdc.attrs.bitmap)
                .filter(|b| b.bpp == 1)
                .map(|b| (b.width, b.height));
            if let Some((bw, bh)) = one_bit
                && size(sx0, sx1) == size(x0, x1)
                && size(sy0, sy1) == size(y0, y1)
                && x1 > x0
                && y1 > y0
                && into == Some(sdc.attrs.bitmap)
                && sdc.kind == dc::MEMORY
            {
                // Cut to the source's pixels first, the target with it.
                let (ox, oy) = place.origin;
                let cut = |s0: i32, s1: i32, d0: i32, o: i32, w: i32| {
                    let lead = (-(i64::from(s0) + i64::from(o))).max(0);
                    let s0 = i64::from(s0) + lead;
                    let s1 = i64::from(s1).min(i64::from(w) - i64::from(o));
                    (
                        s0,
                        s1,
                        i64::from(d0) + lead,
                        i64::from(d0) + lead + (s1 - s0),
                    )
                };
                let (a0, a1, b0, b1) = cut(sx0, sx1, x0, ox, bw);
                let (c0, c1, d0, d1) = cut(sy0, sy1, y0, oy, bh);
                if a0 < a1
                    && c0 < c1
                    && b0 < a1
                    && a0 < b1
                    && d0 < c1
                    && c0 < d1
                    && (d0 > c0 || d0 == c0 && b0 > a0)
                {
                    return true;
                }
            }
            let (ox, oy) = place.origin;
            // The pixels it reads: a rectangle that runs backwards covers
            // its start pixel and those before it, and one of no width
            // reads its start column all the same.
            let (top, bottom) = span(sy0, sy1);
            let (left, right) = span(sx0, sx1);
            let (left, right) = (left.min(sx0), right.max(sx0 + 1));
            let area = Rect::new(left + ox, top + oy, right + ox, bottom + oy);
            let Some(surface) = Surface::area_to_read(cpu, place.target, area) else {
                return false;
            };
            let (bk_color, bk_through) = source_background(cpu, &sdc, &surface);
            Some((
                Source {
                    surface,
                    bk_color,
                    bk_through,
                    origin: (ox, oy),
                    drawn: None,
                },
                (sx0, sy0, sx1, sy1),
            ))
        }
        None => {
            // Without a source, a size that runs backwards covers the
            // pixels before its start, and not the start: PatBlt at 3
            // with height -2 draws rows 1 and 2, in a window and in
            // every kind of bitmap (fixtures/probe-patblt-negative).
            // The Big One's toolbar draws the line along its last row
            // so, at its height with height -1.
            if x1 < x0 {
                (x0, x1) = (x1, x0);
            }
            if y1 < y0 {
                (y0, y1) = (y1, y0);
            }
            None
        }
    };
    blit_with(cpu, hdst, (x0, y0, x1, y1), source, rop, Stretch::Gdi)
}

/// From a bitmap of GDI's (not a DIB section), a stretch or a copy mirrored
/// one way whose source reaches past the bitmap's pixels fails and draws
/// nothing; a copy at its size, mirrored both ways or not, is cut to them
/// ("rule5 past mono 0,0,16,1 from 0,0,8,1: 0 0000000000000000", "7,0,-8,1
/// from 0,0,8,1: 0", "0,0,8,1 from -2,0,8,1: 1 0011110000000000", the same
/// from a bitmap of the screen's format, "rule8 mono StretchBlt 7,-8 from
/// 5,-8: 1 11101011111111111111111111111111", "rule4 stock from it 0,0,8,1
/// from 0,0,4,1: 0 00000000" from a memory DC's own 1 by 1 bitmap, against
/// "rule6 past 8-bit section filled 00: 8 to 16 1 1111111100000000"; in
/// results-kept-win98se-86box.txt and
/// results-kept-trio64-win98se-86box.txt).
///
/// Only where the source runs forward: mirrored there it draws its whole
/// target, black past the bitmap ("rule13 mono to mono SRCCOPY across 0,8
/// from 7,-8: 1 00000101111111111111111111111111", "0,16 from 7,-8",
/// "mono to screen-format SRCCOPY across 0,8 from 7,-8", in
/// results-new-win98se-86box.txt and results-new-trio64-win98se-86box.txt;
/// down past the bottom it shows leftovers there, as past a DIB section's
/// edges, #4748).
///
/// So this says whether a stretch from the DC `sdc`, whose device origin
/// is `origin` in its bitmap, can take the source from (x0, y0) to
/// (x1, y1).
fn source_fits(
    cpu: &mut Cpu,
    sdc: &dc::Dc,
    origin: (i32, i32),
    (x0, y0, x1, y1): (i32, i32, i32, i32),
) -> bool {
    let Some(size) = own_size(cpu, sdc) else {
        return true;
    };
    let (across, down) = source_inside(origin, size, (x0, y0, x1, y1));
    (across || x1 < x0) && (down || y1 < y0)
}

/// The size of the bitmap in the memory DC `sdc` if it is one of GDI's,
/// not a DIB section.
fn own_size(cpu: &mut Cpu, sdc: &dc::Dc) -> Option<(i32, i32)> {
    (sdc.kind == dc::MEMORY)
        .then(|| gdi(cpu).bitmap(sdc.attrs.bitmap))
        .flatten()
        .filter(|b| b.dib.is_none())
        .map(|b| (b.width, b.height))
}

/// Whether the columns and the rows from (x0, y0) to (x1, y1), as `span`
/// gives them, lie in a bitmap `bw` by `bh` whose device origin is at
/// (ox, oy).
fn source_inside(
    (ox, oy): (i32, i32),
    (bw, bh): (i32, i32),
    (x0, y0, x1, y1): (i32, i32, i32, i32),
) -> (bool, bool) {
    let inside = |a: i32, b: i32, o: i32, w: i32| {
        let (a, b) = (i64::from(a) + i64::from(o), i64::from(b) + i64::from(o));
        let (first, end) = if b >= a { (a, b) } else { (b + 1, a + 1) };
        first >= 0 && end <= i64::from(w)
    };
    (inside(x0, x1, ox, bw), inside(y0, y1, oy, bh))
}

/// The pixels from `a` to `b`, first and after last: a range that runs
/// backwards covers its start pixel and those before it.
fn span(a: i32, b: i32) -> (i32, i32) {
    if b >= a {
        (a, b)
    } else {
        (b.wrapping_add(1), a.wrapping_add(1))
    }
}

/// The source coordinate a stretched blit reads for the destination's
/// `p`, of a destination from `d0` to `d1` and a source from `s0` to
/// `s1`: the pixel's steps from the destination's start, scaled down,
/// and backwards where a range runs backwards.
fn scale(p: i32, d0: i32, d1: i32, s0: i32, s1: i32) -> i32 {
    let (d, s) = (d1 as i64 - d0 as i64, s1 as i64 - s0 as i64);
    if d == 0 {
        return s0;
    }
    let f = (p as i64 - d0 as i64) * d.signum();
    (s0 as i128 + f as i128 * s.abs() as i128 / d.abs() as i128 * s.signum() as i128) as i32
}

/// Which way GDI's stretches on Windows 98 SE pick their pixels, by what
/// they go from and to (the probe's sweeps, fixtures/probe-enh-metafile
/// `sweep_tests` and `sweep_targets`). Those into or from the screen or a
/// bitmap of its format are the display driver's, an S3 ViRGE's in the
/// probe (`Surface::drivers`). A monochrome bitmap goes as a DIB into a
/// DIB section ("mono 1001 to 2"), and between two of them `plain`; a
/// bitmap of another depth and a printer's page go as DIBs, GDI's own
/// pixels, unprobed.
#[derive(Clone, Copy)]
struct Picking {
    /// Pixels of the target's own kind go into a monochrome bitmap, those
    /// of a BITBLT or STRETCHBLT record. They pick `plain`, but a shrink by
    /// one pixel one way leaves out the last only where `ends` holds:
    /// "record STRETCHBLT of 8 to mono" shows 0145 2367 for 4x2 to 2x1 and
    /// 0 1 2 3 for 5x1 to 4x1 (reach-win98se-86box.txt in
    /// fixtures/probe-stretch-sections). Other sizes weren't probed.
    record: bool,
    /// A stretch by one pixel repeats or leaves out the last: from a DIB
    /// to a DIB, or from a bitmap of the screen's format to another, if
    /// it stretches neither way by more than one pixel. Another way
    /// stretched more makes this way's pick as any other's ("pick more
    /// section to section COLORONCOLOR 4x2 to 2x1: 5 7", "2x2 to 4x1: 2
    /// 2 3 3", "2x4 to 3x2: 2 2 3 6 6 7", against "4x2 to 4x1: 0 1 2 3"
    /// and "2x2 to 3x1: 0 1 1", in results-printer-win98se-86box.txt).
    /// A DIB given to StretchDIBits picks into a section as into a window
    /// where its shrinks go unmerged (`shrinks_unmerged`), without the
    /// exception ("more StretchDIBits 8 to 8" shows 0 2 3 4 for 5x1 to
    /// 4x1 and 0 1 1 2 3 for 4x1 to 5x1, "more StretchDIBits 16 555 to 8"
    /// and "more 8 to 8" 0 1 2 3 and 0 1 2 3 3, in
    /// fixtures/probe-stretch-sections), but with both sides mirrored it
    /// has it ("call of 8 to 8" in reach-win98se-86box.txt there). An RLE
    /// DIB, and one of a BITBLT or STRETCHBLT record, has it into every
    /// target probed, and so into any.
    ends: bool,
    /// Shrinks in BLACKONWHITE or WHITEONBLACK mode merge pixels: all but
    /// some from a DIB or a DIB section (`shrinks_unmerged` has which),
    /// and those between a bitmap of the screen's format and another or
    /// the screen, a display DC or a window, where the BLACKONWHITE lines
    /// are their COLORONCOLOR lines, on the 8- and 16-bit desktops and the
    /// S3 Trio64's 32-bit one ("pick more bitmap to bitmap BLACKONWHITE
    /// 4x2 to 2x1: 5 7", "merge more 32 bits bitmap to window BLACKONWHITE
    /// 4x2 to 2x1: 5 7" in results-depth-trio64-win98se-86box.txt). On the
    /// S3 ViRGE's 24-bit desktop they merge there too ("4x2 to 2x1: 0145
    /// 2367" in results-depth-win98se-86box.txt). Between the screen,
    /// display DCs and windows they merge on every desktop ("merge more
    /// 32 bits window to window BLACKONWHITE 4x2 to 2x1: 0145 2367" in
    /// results-depth-trio64-win98se-86box.txt, "merge more 24 bits
    /// display to display" in results-depth-win98se-86box.txt).
    /// Only a plain copy goes unmerged: through another ROP, but from 8
    /// bits to 8 bits ("mirror sweep 8 bits bitmap BLACKONWHITE SRCAND 4x2
    /// to 2x1 target +x+y source +x+y: 808000 808080" in
    /// results-depth-win98se-86box.txt), or mirrored one way (the target
    /// or the source, across or down, but not both), all of these merge
    /// ("merge more 32 bits bitmap to bitmap BLACKONWHITE 4x2 to 2x1
    /// NOTSRCCOPY: 2367 0145", "4x2 to 2x1 SRCINVERT: 2367 0145", "4x1
    /// to 2x1 mirrored: - 23 01", "1x4 to 1x2 mirrored down: - 23 01",
    /// "bitmap to window BLACKONWHITE 4x1 to 2x1 mirrored: - 23 01",
    /// against "4x1 to 2x1 both mirrored: - 1 3", in
    /// results-depth-trio64-win98se-86box.txt).
    merge: bool,
    /// Between monochrome bitmaps a stretch not mirrored one way picks
    /// its own way, across otherwise than down (`picks`): "mono
    /// COLORONCOLOR 1011 to 2 down" and the BLACKONWHITE lines before it
    /// in results-win98se-86box.txt, "mono mirror" and "mono more" in
    /// results-depth-win98se-86box.txt. Mirrored one way on either axis,
    /// it picks on both as other bitmaps do ("mono mirror COLORONCOLOR 5
    /// to 4 target back", "mono more COLORONCOLOR 9 to 7 down target
    /// back", "mono two").
    plain: bool,
}

/// The pixel of `s` that the stretch shows in pixel `i` of `d` (`s` and
/// `d` above 0), across or `down`: the source pixel at (i * s + a) / d,
/// with an `a` of its own for growing and shrinking that differs by one
/// between the two ways. It fits every line of the sweeps and of the
/// probe's `merge_more` and `mirror_sweep` but those of a few shrinks
/// across between bitmaps of the screen's format, or between such a
/// bitmap and the screen, a display DC or a window, and on the 16-bit
/// desktop of stretches across there mirrored both ways, growing too,
/// where the display driver picks its own way (#4681).
fn picked(i: i64, s: i64, d: i64, down: bool, ends: bool) -> i64 {
    let a = if d == s || (ends && d + 1 == s) {
        0
    } else if ends && d == s + 1 {
        s - 1
    } else if d > s {
        s / 2 - i64::from(!down)
    } else {
        s - d / 2 - i64::from(down)
    };
    // Sizes past 32 bits multiply past 64.
    ((i as i128 * s as i128 + a as i128).div_euclid(d as i128)).clamp(0, s as i128 - 1) as i64
}

/// The columns `nudge` shows black in, and leaves as they are.
const BLACK: (i32, i32) = (i32::MAX, i32::MIN);
const SKIP: (i32, i32) = (i32::MIN, i32::MIN);

/// A copy `nudge` shifts: the offset, the target's first device pixel
/// and the source's, the target's width and the width past which it
/// shows black.
#[derive(Clone, Copy)]
struct Nudge {
    o: i32,
    at: i32,
    from: i32,
    width: i32,
    limit: i32,
}

/// From 24-bit pixels into a 1-bit surface, a copy whose sizes are within
/// one pixel of each other both ways (where Windows takes its exception
/// for such sizes, `Picking::ends`) and whose target pixels all lie in
/// one byte of a row past its first bit: target pixel i shows source
/// pixel p(i) + o, p(i) the one it would show and o the first target
/// pixel's bit in its byte, and black where p(i) + o reaches the smaller
/// of the two widths. A copy at its size is first cut to the source's
/// pixels. That is what Windows 98 SE does on the S3 ViRGE and S3 Trio64
/// ("rule2 24 to 1 width 5 at 3: - - - 30 40", "width 3 at 9: - 90 A0",
/// against "width 8 at 1: 10 20 30 40 50 60 70 80" and "width 4 at 5: 50
/// 60 70 80"; "rule3 24 to 1 5 to 4 at 2: - - 20 30 -", "rule2 24 to 1 5
/// to 6 at 1: - 10 20 30 40", "rule4 24 to 1 5x2 to 5x4 at 1"). Into a
/// 1-bit DIB section (`section`) it does so not mirrored on x, or
/// mirrored both ways there at another size ("rule4 24 to 1 5 to 4 both
/// back at 5: - - 20 30 -"); at its size, mirrored both ways, the copy
/// first turns round (`turns_round`) and then shifts as one not mirrored
/// ("sections 24 to 1 bits 5 to 5 both back: - 10 20 30 -", from pixel
/// -1 cut to 0); from a DIB by StretchDIBits, which doesn't turn round,
/// it shifts as it is ("rule17 StretchDIBits 24-bit to 1-bit section
/// 5,-5 from 4,-5: - 10 20 30 40", against "24-bit to 24-bit section
/// 5,-5 from 4,-5: 10 20 30 40 50", results-new-win98se-86box.txt and
/// results-new-trio64-win98se-86box.txt). Into a monochrome
/// bitmap of GDI's it does so only not mirrored, at its size ("gaps
/// 24-bit section to mono 5 to 5 at 1", against "rule9 24-bit section to
/// mono 5 to 4 at 1: 10 - 20 30 40", "rule6 24-bit section to mono 5 to 4
/// both back at 5: 20 - 30 40 50" and "pair 24-bit section to mono 5 to 5
/// both back: 10 20 30 40 50"). Mirrored one way there is no such shift
/// ("sections 24 to 1 bits 5 to 5 target back: 50 40 30 20 10"), nor
/// from 32, 16, 8 and 4 bits ("rule 32-bit to 1-bit section source 5 copy
/// 5 at 1"), nor mirrored down one way, the target or the source, into a
/// section or a monochrome bitmap ("rule15 24 to 1 5x2 to 5x2 at 1 target
/// down: 11 21 31 41 51 10 20 30 40 50", "source down", "24 to mono 5x2
/// to 5x2 at 1 target down"), where mirrored down both ways it shifts
/// ("both down: - 10 20 30 40 - - - - -"). All in
/// results-kept-win98se-86box.txt and
/// results-kept-trio64-win98se-86box.txt.
fn nudge(
    src: &Source,
    dst: &Surface,
    section: bool,
    ox: i32,
    visible: (i32, i32),
    (x0, y0, x1, y1): (i32, i32, i32, i32),
    (sx0, sy0, sx1, sy1): (i32, i32, i32, i32),
) -> Option<Nudge> {
    let size = |a: i32, b: i32| i64::from(b) - i64::from(a);
    let (tw, th, sw, sh) = (size(x0, x1), size(y0, y1), size(sx0, sx1), size(sy0, sy1));
    let near = |d: i64, s: i64| (d.abs() - s.abs()).abs() <= 1;
    if src.surface.bpp != 24
        || dst.bpp != 1
        || tw == 0
        || (tw > 0) != (sw > 0)
        || (th < 0) != (sh < 0)
        || tw < 0 && (!section || tw == sw && src.surface.target != Target::Memory)
        || tw != sw && !section
        || !near(tw, sw)
        || !near(th, sh)
    {
        return None;
    }
    let first = |a: i32, b: i32| {
        if b >= a {
            i64::from(a)
        } else {
            i64::from(b) + 1
        }
    };
    let (mut at, mut from) = (first(x0, x1), first(sx0, sx1));
    let (mut tw, mut sw) = (tw.abs(), sw.abs());
    if tw == sw {
        let left = i64::from(src.origin.0) + from;
        let lead = (-left).max(0);
        let tail = (left + sw - i64::from(src.surface.width)).max(0);
        at += lead;
        from += lead;
        tw -= lead + tail;
        sw = tw;
    }
    // Then to the target's pixels it can draw, inside its clip and its
    // surface: the shift and the black past the smaller width go by what
    // is left ("rule21 24 to 1 5 to 5 at 1 clipped: - 10 - - -", "at 2
    // clipped: - - - - -", "5 to 4 at 1 clipped", "5 to 5 at 13: - - - -
    // -", "5 to 5 at -2: - - 00 10 20", in results-new-win98se-86box.txt
    // and results-new-trio64-win98se-86box.txt).
    let start = at + i64::from(ox);
    let lead = (i64::from(visible.0) - start).max(0);
    let tail = (start + tw - i64::from(visible.1)).max(0);
    if lead + tail > 0 {
        let same = tw == sw;
        at += lead;
        tw = (tw - lead - tail).max(0);
        if same {
            from += lead;
            sw = tw;
        }
    }
    let o = (at + i64::from(ox)).rem_euclid(8);
    (tw > 0 && o != 0 && o + tw <= 8).then(|| Nudge {
        o: o as i32,
        at: at as i32,
        from: from as i32,
        width: tw as i32,
        limit: tw.min(sw) as i32,
    })
}

/// Whether a copy from `source` into the bitmap `target` (None for the
/// screen or a window) at its size both ways, mirrored both ways on an
/// axis, turns round into a plain copy of the pixels at the rectangles'
/// other ends, from (x1, sx1) up to (x0, sx0), as Windows 98 SE does on
/// the S3 ViRGE and S3 Trio64 at every depth each has, between two
/// bitmaps of GDI's (monochrome, of the screen's format or of the 1-bit
/// LaserJet's) and between two DIB sections of any depths, in memory DCs
/// compatible with the screen or a printer, but not from one kind to
/// the other. Where the pixel past the source's other end is
/// outside it, that reads as leaving the pixel the copy starts from as
/// it was ("mono gen pair mono to screen-format 5 to 5 both back: 10 20
/// 30 40 -", "sections 4 to 32 bits 5 to 5 both back: 10 20 30 40 -",
/// "printer printer-format to mono 5 to 5 both back: 10 20 30 40 -",
/// against "pair mono to 24-bit section 5 to 5 both back: 10 20 30 40
/// 50", "wide 32 screen-format to 24-bit section 5x3 both back both
/// ways"); where a source pixel is there, it shows ("BitBlt 3 mirrored
/// by the mapping at twice the size: - 90 A0 B0 C0 D0 E0 -", device
/// pixels 15 to 10 of the target and 7 to 2 of the source of 8; "kept
/// within wide 16 mono 5 both back: 06 17 28 39 4", within one bitmap;
/// each in results-kept-win98se-86box.txt or
/// results-kept-trio64-win98se-86box.txt or both). Copies to or from the
/// screen, a window or a printer's page weren't probed and go mirrored,
/// as the rest.
fn turns_round(cpu: &Cpu, source: Target, target: Option<u32>) -> bool {
    let kind = |handle: u32| {
        cpu.bus
            .win32
            .gdi
            .bitmap(handle)
            .filter(|b| !super::print::is_printer_dc(cpu, b.dc))
            .map(|b| b.dib.is_none())
    };
    let Target::Bitmap(from) = source else {
        return false;
    };
    matches!((kind(from), target.and_then(kind)), (Some(a), Some(b)) if a == b)
}

/// Whether a stretch picks `surface`'s pixels as the display driver's
/// (`Surface::drivers`, the desktop `depth` bits a pixel). A printer's
/// page never is: it is a 32-bit bitmap of GDI's, which on a desktop of
/// 32 bits would pass for one of the screen's format, and goes as a DIB
/// on any desktop (`Picking`).
fn drivers(cpu: &Cpu, surface: &Surface, depth: u32) -> bool {
    let page = match surface.target {
        Target::Bitmap(handle) => cpu
            .bus
            .win32
            .gdi
            .bitmap(handle)
            .is_some_and(|b| super::print::is_printer_dc(cpu, b.dc)),
        Target::Screen | Target::Memory => false,
    };
    surface.drivers(depth) && !page
}

/// Whether a plain shrink from `src` to `dst` merges no pixels in
/// BLACKONWHITE and WHITEONBLACK (`Picking::merge`), each with whether it
/// is the display driver's (`drivers`), on a desktop `depth` bits a pixel.
/// Mostly a shrink merges where its pixels change format on the way, and at
/// 24 bits ("16 555 to 16 555: 5 7 | 5 7" against "16 565 to 16 555: 5 7 |
/// 0145 2367" and "24 to 24" in fixtures/probe-stretch-sections). The
/// driver draws DIBs of the screen's format, sections and the ones given to
/// a function, as its own pixels ("8 to window", "StretchDIBits 8 to
/// window"), and 8-bit ones on a 16-bit desktop too. GDI does so into a
/// 16-bit section, but not from another section ("StretchDIBits 8 to 16
/// 555" against "8 to 16 555"). The driver's own go into a section with
/// pixels merged, its format or not ("bitmap to 8"). With both sides
/// `mirrored`, DIBs go unmerged only into a section of their own format
/// ("both back" of "more 8 to window" against "more 8 to 8"); the driver's
/// own go as they do not mirrored ("more bitmap to window").
/// An RLE DIB goes as pixels of the target's own kind, mirrored or not:
/// unmerged into every section probed and, but on the 24-bit desktop, into
/// the driver's ("more StretchDIBits RLE8 to 32", "RLE8 to window"). So
/// does any DIB of an enhanced metafile's BITBLT or STRETCHBLT record
/// ("record STRETCHBLT of 24 to 8" in reach-win98se-86box.txt). Sections of
/// 1, 4 and 24 bits weren't probed.
fn shrinks_unmerged(
    src: (&Source, bool),
    dst: (&Surface, bool),
    mirrored: bool,
    depth: u32,
) -> bool {
    let ((source, from_driver), (dst, to_driver)) = (src, dst);
    if source.drawn.is_some() {
        return if to_driver {
            depth != 24
        } else {
            dst.is_dib_section() && matches!(dst.bpp, 8 | 16 | 32)
        };
    }
    let src = &source.surface;
    let given = src.target == Target::Memory;
    let same = src.bpp == dst.bpp && (src.bpp == 8 || src.masks == dst.masks);
    let same = same && matches!(src.bpp, 8 | 16 | 32);
    let grows = src.bpp == 8 && dst.bpp == 16 && !mirrored;
    match (from_driver, to_driver) {
        (true, true) => {
            depth != 24 && !(src.target == Target::Screen && dst.target == Target::Screen)
        }
        (true, false) => false,
        (false, true) => {
            (given || src.is_dib_section()) && depth != 24 && !mirrored && (same || grows)
        }
        (false, false) => {
            dst.is_dib_section() && (same && (given || src.is_dib_section()) || given && grows)
        }
    }
}

/// The source pixels, first and last, that a GDI stretch shows in the
/// destination's `p` (see `scale` for the rest). One pixel, but where
/// the stretch shrinks and merges (`Picking`, in BLACKONWHITE and
/// WHITEONBLACK), those from the one after the last pixel's to its own:
/// the BLACKONWHITE cases of the sweeps. A stretch by one pixel that
/// leaves out the last merges none.
fn picks(
    p: i32,
    (d0, d1): (i32, i32),
    (s0, s1): (i32, i32),
    down: bool,
    how: Picking,
) -> (i32, i32) {
    let (d, s) = (d1 as i64 - d0 as i64, s1 as i64 - s0 as i64);
    if d == 0 || s == 0 {
        return (s0, s0);
    }
    let i = (p as i64 - d0 as i64) * d.signum();
    let (n, m) = (s.abs(), d.abs());
    let at = |k: i64| (s0 as i64 + k * s.signum()) as i32;
    let (dm, sm) = (d < 0, s < 0);
    let one = dm != sm;
    let l = if dm { m - 1 - i } else { i };
    let low = |k: i64| if sm { at(n - 1 - k) } else { at(k) };
    // Growing by one pixel, monochrome bitmaps pick as others ("rule24
    // mono to mono COLORONCOLOR 4 to 5: 10000 01000 00100 00011", "7 to 8",
    // "4 to 5 down" in results-new-win98se-86box.txt and
    // results-new-trio64-win98se-86box.txt).
    if how.plain && m != n && !one && m != n + 1 {
        // Between monochrome bitmaps, not mirrored one way, a shrink puts
        // source pixel k in target pixel (k * d + e) / s, with e the
        // source's size modulo the target's across and (d - 1) / 2 down,
        // shows the first of those and merges them all; by one pixel it
        // shows pixel i and leaves the last out. A stretch growing shows
        // source pixel (i * s + e) / d, with e the target's size modulo
        // the source's across and (s - 1) / 2 down ("mono more COLORONCOLOR
        // 5 to 21: 111100000000000000000 000011111000000000000 ...";
        // "mono more" and "mono mirror" in
        // results-depth-win98se-86box.txt and
        // results-depth-trio64-win98se-86box.txt: "mono more COLORONCOLOR
        // 9 to 7: 1000000 0100000 0000000 0010000 ...", "9 to 7 down:
        // 1000000 0100000 0000000 0010000 0001000 0000100 0000010 0000000
        // 0000001").
        let (first, last) = if m > n {
            let e = if down { (n - 1) / 2 } else { m % n };
            // Sizes past 32 bits multiply past 64, as in `picked`.
            let k = ((l as i128 * n as i128 + e as i128) / m as i128) as i64;
            (k, k)
        } else if m + 1 == n && (how.ends || !how.record) {
            (l, l)
        } else {
            let e = if down { (m - 1) / 2 } else { n % m };
            // The first source pixel whose (k * d + e) / s reaches j.
            let start = |j: i64| {
                let at = j as i128 * n as i128 - e as i128 + m as i128 - 1;
                at.div_euclid(m as i128).clamp(0, n as i128) as i64
            };
            let first = start(l).min(n - 1);
            let last = if how.merge {
                (start(l + 1) - 1).clamp(first, n - 1)
            } else {
                first
            };
            (first, last)
        };
        return (low(first), low(last));
    }
    // Mirrored one way, the target or the source running back but not
    // both, Windows picks without the exception for a size within one
    // pixel of the other (`ends`): across from the source turned round,
    // so the target's left pixel shows the source's far end as a
    // stretch not mirrored shows its near end, and down as a stretch not
    // mirrored, the target turned round after. Mirrored both ways it
    // picks as not mirrored ("mirror sweep 24 bits section COLORONCOLOR
    // SRCCOPY 5x1 to 4x1 target -x+y source +x+y", "target +x+y source
    // -x+y", "1x5 to 1x4 target +x-y source +x+y", "target +x+y source
    // +x-y", "target -x+y source -x+y", "target +x-y source +x-y", in
    // results-depth-win98se-86box.txt). Counted from the low side `l`
    // of each rectangle; one running back from x covers x down to
    // x - size + 1.
    let ends = how.ends && !one;
    let q = if one && down { m - 1 - l } else { l };
    let last = picked(q, n, m, down, ends);
    let first = match q {
        _ if !how.merge || m >= n || (ends && m + 1 == n) => last,
        0 => 0,
        _ => picked(q - 1, n, m, down, ends) + 1,
    };
    let (a, b) = if one && !down {
        (n - 1 - last, n - 1 - first)
    } else {
        (first, last)
    };
    (low(a), low(b))
}

/// How a stretched blit picks its source pixels.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Stretch {
    /// As GDI's StretchBlt and StretchDIBits do on Windows 98 SE, in the
    /// destination DC's stretch mode (`picks`).
    Gdi,
    /// Plain scaling (`scale`): for the players that stretch with code
    /// of their own.
    Plain,
    /// As DrawDibDraw does on Windows 98 SE, whatever the DC's stretch
    /// mode (`draw_dib_pick`).
    DrawDib,
}

/// The source pixel DrawDibDraw on Windows 98 SE shows at the
/// destination's `p`, of `d` (first, end) from `s`: pixel i from the
/// near end takes the source's ceil(i * S / D) in a shrink and
/// floor(i * S / D) else, counted from the left across and from the
/// bottom down (fixtures/probe-enh-metafile, "DrawDibDraw sweep", in
/// COLORONCOLOR and BLACKONWHITE alike, from a bottom-up DIB; Windows
/// 98 SE draws a top-down one wrongly, the emulator as this, #4635).
/// DrawDibDraw doesn't mirror (msvfw32's `draw_dib_draw` takes a size
/// under 0 as the DIB's or the source's), so a mirrored rectangle comes
/// from no caller; it is scaled plainly (`scale`).
pub(super) fn draw_dib_pick(p: i32, d: (i32, i32), s: (i32, i32), down: bool) -> i32 {
    let (dn, sn) = (d.1 as i64 - d.0 as i64, s.1 as i64 - s.0 as i64);
    if dn <= 0 || sn <= 0 {
        return scale(p, d.0, d.1, s.0, s.1);
    }
    let i = if down {
        d.1 as i64 - 1 - p as i64
    } else {
        p as i64 - d.0 as i64
    };
    let f = if sn < dn {
        i * sn / dn
    } else {
        (i * sn + dn - 1) / dn
    };
    (if down {
        s.1 as i64 - 1 - f
    } else {
        s.0 as i64 + f
    }) as i32
}

/// A raster operation's work on one pixel.
struct Rop {
    rop3: u8,
    fill: Fill,
    mask: u32,
    /// BLACKNESS's and WHITENESS's values.
    black: u32,
    white: u32,
}

impl Rop {
    /// The destination pixel (`x`, `y`)'s new value from the source's
    /// `s` and its own `d`: None where the pattern leaves it.
    #[inline]
    fn apply(&self, x: i32, y: i32, s: u32, d: u32) -> Option<u32> {
        let p = match self.fill.value_at(x, y) {
            Some(p) => p,
            None if uses_pattern(self.rop3) => return None,
            None => 0,
        };
        Some(match self.rop3 {
            0x00 => self.black,
            0xFF => self.white,
            _ => apply_rop3(self.rop3, p, s, d) & self.mask,
        })
    }
}

/// How long a blit took on one period PC, in ns, at the speed of the
/// probe's game-like loop `rate` (in instructions a ms, as
/// `upload::Costs::rate`). `win32` is what a Win32 program's call took
/// more than a Win16 one's.
struct BlitCosts {
    rate: u64,
    /// A blit from a memory DC to a window: a call, ps a byte the
    /// screen's depth gives the pixels, and ps a line.
    screen: (u64, u64, u64),
    /// A blit from one memory DC to another: a call, ps a byte and a
    /// line.
    memory: (u64, u64, u64),
    /// A blit from the screen to a memory DC, which reads the bytes back
    /// over the bus: a call, ps a byte and a line.
    read: (u64, u64, u64),
    /// A blit from a memory DC to a window whose raster operation reads
    /// the window too (SRCINVERT): a call and ps a byte. None where it
    /// wasn't measured: a copy's time.
    mixed: Option<(u64, u64)>,
    /// A blit from a monochrome bitmap to a window: a call and ps a
    /// pixel, or None.
    mono: Option<(u64, u64)>,
    /// What a blit to a window that stretches its source takes more, ps
    /// a byte of the window's, at 8 and at 16 bits a pixel. At 32 it took
    /// no longer than a copy.
    stretch: [u64; 2],
    /// A fill of the window with a pattern, and a copy within it: the
    /// card's blitter's work, the call's time only.
    fill: u64,
    copy: u64,
    /// A fill of a memory DC with a pattern: a call and ps a byte.
    fill_memory: (u64, u64),
    /// A blit that draws nothing (`Nothing`), to a window and to a
    /// memory DC.
    nothing: [(u64, u64); 3],
    win32: u64,
}

/// A Pentium II 350 with a Voodoo3 under Windows 95, in 86Box, at
/// 640x480 and 16 bits a pixel. Blits of a memory DC to a window: 1x1
/// 79720 a second, 64x64 5660, 344x209 339, 640x480 90; that is about
/// 12.5 us a call and 18 ns a byte written, 55 MB a second over the
/// bus. Blits of a memory DC to another: 1x1 93287 a second, 344x209
/// 3065, 640x480 744; about 10.7 us a call and 2.2 ns a byte. Programs
/// that count their blits for a while to size their work (Chaos
/// Overlords' start) count about what that PC did. The probe timed only
/// Win32's calls, and the card's work and a blit that draws nothing as
/// a 1x1 blit's call.
const PENTIUM_II: BlitCosts = BlitCosts {
    rate: PERIOD_CYCLES,
    screen: (12_500, 18_000, 0),
    memory: (10_700, 2_200, 0),
    read: (10_700, 2_200, 0),
    mixed: None,
    mono: None,
    stretch: [0, 0],
    fill: 12_500,
    copy: 12_500,
    fill_memory: (10_700, 2_200),
    nothing: [(12_500, 10_700); 3],
    win32: 0,
};

/// A 486DX2-66 with an S3 Trio64 under Windows 98 SE, in 86Box, at 640x480
/// and 8 bits a pixel (fixtures/probe-gdi-blit), less the probe's own loop.
/// Its driver keeps a bitmap in memory, so a blit of one to a window is the
/// CPU's copy over the PCI bus: 49.8 us a call, 42.6 ns a byte (23 MB a
/// second in 86Box's model of the card) and 0.25 us a line. Within memory,
/// 43.3 us, 11.5 ns a byte and 0.32 us a line. From the window to a bitmap,
/// 49.2 us, 321 ns a byte of the window's (3 MB a second) and 0.23 us a
/// line. SRCINVERT to the window, which reads it as well, 84.5 us and 416
/// ns a byte. From a monochrome bitmap, 60.6 us and 34.7 ns a pixel, the
/// card's engine expanding it, which 86Box doesn't time (#4712).
/// StretchBlt at 1:1 takes as long as BitBlt, and to twice the size 27.2
/// ns a byte more at 8 bits a pixel, 32 at 16 and no more at 32. At 16 and
/// 32 bits the costs a byte are about the same, and a line's 0.3 to 0.9
/// us; the 8-bit costs, apart from the stretch's, stand for them (#4712). A fill of the window and a
/// copy within it are the card's too, so their 17.6 and 31 us are the
/// calls' own time. A fill of a bitmap takes 28.6 us and 16 ns a byte. A
/// blit that the clip hides takes 20.9 us, a PatBlt 9.2 us, and an empty
/// blit 10.3 us. A Win32 program's call took about 6.4 us more than a
/// Win16 one's in most cases, the monochrome copy's from 300 us less to
/// 23 us more (#4712). The rate is #4248's for the 486
/// (fixtures/probe-gdi-upload), whose loop ran as fast on this machine.
const I486: BlitCosts = BlitCosts {
    rate: 13_569,
    screen: (49_800, 42_570, 245_000),
    memory: (43_300, 11_540, 318_000),
    read: (49_200, 321_150, 227_000),
    mixed: Some((84_500, 415_600)),
    mono: Some((60_600, 34_660)),
    stretch: [27_200, 32_000],
    fill: 17_600,
    copy: 31_000,
    fill_memory: (28_600, 16_010),
    nothing: [(20_900, 20_900), (9_200, 9_200), (10_300, 10_300)],
    win32: 6_400,
};

/// The costs measured on the emulated CPU's family, where they were.
fn family_costs(cpu: &Cpu) -> Option<&'static BlitCosts> {
    match cpu.model {
        // Measured on a 486 with a Trio64 only: the 386, the other 486
        // speeds and the other cards take these too (#4712).
        CpuModel::I386 | CpuModel::I486 => Some(&I486),
        // Not measured yet (#4699): these take the Pentium II's.
        _ => None,
    }
}

/// The `cycles` (instructions a millisecond) at which the emulated CPU
/// runs a game's code as fast as that Pentium II 350. A probe of a
/// game-like inner loop (fixed-point vertices turned with a sine table,
/// a perspective divide, a store, a float multiply every 8) ran 6770
/// passes a second on the 86Box machine and 4784 in rust-dos at
/// `cycles=100000`, 9565 at 200000 and 19128 at 400000: 141,500.
/// Integer work alone gave 453,000, memory work 222,000 and FPU work
/// 100,000.
pub const PERIOD_CYCLES: u64 = 141_500;

/// Let `ns` of a period PC's blit time pass. Above `PERIOD_CYCLES` the
/// emulated CPU is faster than that PC, and its blits are as much
/// faster, so a blit takes as many instructions' time as it did there:
/// a game that draws a frame through GDI then spends the same share of
/// its time on its blits as it did on that PC, instead of having a
/// faster CPU wait as long as a slow one for them. At or below it the
/// blit takes the period PC's time.
///
/// The bytes of a copy to the screen went over the bus, whose speed
/// rose with later PCs (AGP, write combining) but not in step with the
/// CPU's. Scaling them with the CPU too is a simplification, kept until
/// a faster period machine is measured (#832).
///
/// DirectDraw's blits (`ddraw::blt`) take their time through this too.
pub fn stall_period(cpu: &mut Cpu, ns: u64) {
    let ns = at_speed(cpu, ns, PERIOD_CYCLES);
    // The host does the blit in its own code meanwhile: its time is the
    // host's work, as an instruction's is.
    cpu.bus.clock.stall_offloaded(ns);
}

/// `ns` of a PC whose CPU ran `rate` instructions a ms, at the emulated
/// speed: as many instructions' time above `rate`, `ns` at or below.
fn at_speed(cpu: &Cpu, ns: u64, rate: u64) -> u64 {
    let cycles = cpu.bus.clock.cycles_per_ms() as u64;
    if cycles > rate {
        ns * rate / cycles
    } else {
        ns
    }
}

/// Let a GDI blit's time pass: `ns` of the costs of the Pentium II
/// (`stall_period`), or of the emulated CPU's family where it was
/// measured. A family's time holds at its own speed and below, and
/// above it shrinks as the Pentium II's does above its own; but no less
/// than the Pentium II's at that speed, whose bytes over the bus are
/// what a fast CPU waits for (#832), and which was the time of every
/// family before the others were measured. Where the family took less
/// than that at its own speed (a 486's PatBlt that the clip hides), it
/// takes no less than its own time instead.
fn take_family_time(cpu: &mut Cpu, ns: impl Fn(&BlitCosts) -> u64) {
    let win16 = crate::win16::in_win16(cpu);
    let of = |c: &BlitCosts| ns(c) + if win16 { 0 } else { c.win32 };
    let mut charged = at_speed(cpu, of(&PENTIUM_II), PENTIUM_II.rate);
    if let Some(family) = family_costs(cpu) {
        let own = of(family);
        charged = at_speed(cpu, own, family.rate).max(charged.min(own));
    }
    cpu.bus.clock.stall_offloaded(charged);
}

/// What a blit does, for its time (`take_blit_time`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// A copy from a bitmap: the CPU's work.
    Copy,
    /// A fill with a pattern or a color: the card's on the screen.
    Fill,
    /// A copy from the screen: the card's within it, a read back over
    /// the bus into a bitmap.
    Within,
}

/// A blit, for its time (`take_blit_time`).
#[derive(Clone, Copy, Debug)]
pub struct Blit {
    pub work: Work,
    /// The pixels it draws, and the lines they are on.
    pub pixels: u64,
    pub lines: u64,
    /// Its raster operation reads the destination (SRCINVERT, SRCAND).
    pub mixed: bool,
    /// Its source is a monochrome bitmap.
    pub mono: bool,
    /// Its source is stretched or shrunk.
    pub stretched: bool,
}

impl Blit {
    /// A copy of `pixels` on `lines` lines from a bitmap.
    pub fn copy(pixels: u64, lines: u64) -> Blit {
        Blit {
            work: Work::Copy,
            pixels,
            lines,
            mixed: false,
            mono: false,
            stretched: false,
        }
    }
}

/// Let the emulated time pass that `blit` to `surface` takes. The
/// built-in GDI's blits run outside the emulated CPU, so without this
/// they take no time at all, and a loop that blits until a second has
/// passed runs as many as the host can do. On the screen a fill and a
/// copy within it are the card's blitter's work (`Work::Fill`,
/// `Work::Within`), which takes the call's time only. Into a bitmap,
/// a mixed or monochrome copy takes a plain copy's time, and a
/// stretched one no more: only blits to the window were measured so.
pub fn take_blit_time(cpu: &mut Cpu, surface: &Surface, blit: Blit) {
    let target = surface.target;
    // The screen's surface is 32 bits a pixel in a mode of 24: the bytes
    // moved are the mode's.
    // A copy from the window reads the screen's bytes, the model's
    // choice where the bitmap's depth differs (#4712).
    let bpp = match (target, blit.work) {
        (Target::Screen, _) | (_, Work::Within) => super::surface::screen_mode(cpu).bpp,
        (Target::Bitmap(_) | Target::Memory, _) => surface.bpp,
    };
    let bytes = (blit.pixels * bpp as u64).div_ceil(8);
    let lines = blit.lines;
    let of = |(call, byte, line): (u64, u64, u64)| call + bytes * byte / 1000 + lines * line / 1000;
    take_family_time(cpu, |c| match (target, blit.work) {
        (Target::Screen, Work::Fill) => c.fill,
        (Target::Screen, Work::Within) => c.copy,
        (Target::Screen, Work::Copy) => {
            let copy = match (c.mixed, c.mono) {
                (Some((call, byte)), _) if blit.mixed => call + bytes * byte / 1000,
                (_, Some((call, pixel))) if blit.mono => call + blit.pixels * pixel / 1000,
                _ => of(c.screen),
            };
            let stretch = match bpp {
                _ if !blit.stretched => 0,
                0..=8 => c.stretch[0],
                9..=16 => c.stretch[1],
                _ => 0,
            };
            copy + bytes * stretch / 1000
        }
        (Target::Bitmap(_) | Target::Memory, Work::Fill) => {
            c.fill_memory.0 + bytes * c.fill_memory.1 / 1000
        }
        (Target::Bitmap(_) | Target::Memory, Work::Within) => of(c.read),
        (Target::Bitmap(_) | Target::Memory, Work::Copy) => of(c.memory),
    });
}

/// Why a blit draws nothing, for its time (`take_call_time`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nothing {
    /// The clip region hides all of a blit with a source (a window not
    /// shown yet, or covered).
    Hidden,
    /// The clip region hides all of a blit without one (PatBlt).
    HiddenFill,
    /// Its rectangle is empty.
    Empty,
}

/// Let the emulated time pass that a blit to `dc` takes when it draws
/// nothing. Windows goes through its checks and thunks before it finds
/// nothing to draw, so a loop of such blits doesn't run as many as the
/// host can do either.
pub fn take_call_time(cpu: &mut Cpu, dc: &Dc, why: Nothing) {
    let memory = dc.kind == dc::MEMORY;
    let i = match why {
        Nothing::Hidden => 0,
        Nothing::HiddenFill => 1,
        Nothing::Empty => 2,
    };
    take_family_time(cpu, |c| {
        let (window, bitmap) = c.nothing[i];
        if memory { bitmap } else { window }
    });
}

/// A blit to the device rectangle from (`x0`, `y0`) to (`x1`, `y1`) of
/// `hdst` (mirrored where they run backwards) from `source`, whose
/// rectangle is in its device coordinates.
pub fn blit_from(
    cpu: &mut Cpu,
    hdst: u32,
    dst: (i32, i32, i32, i32),
    source: Option<(Source, (i32, i32, i32, i32))>,
    rop: u32,
) -> bool {
    blit_with(cpu, hdst, dst, source, rop, Stretch::Plain)
}

/// `blit_from` with GDI's stretching (`Stretch`).
pub fn blit_with(
    cpu: &mut Cpu,
    hdst: u32,
    (x0, y0, x1, y1): (i32, i32, i32, i32),
    source: Option<(Source, (i32, i32, i32, i32))>,
    rop: u32,
    how: Stretch,
) -> bool {
    let Some(ddc) = dc_of(cpu, hdst) else {
        return false;
    };
    let rop3 = (rop >> 16) as u8;
    let ((left, right), (top, bottom)) = (span(x0, x1), span(y0, y1));
    let r = Rect::new(left, top, right, bottom);
    if r.is_empty() {
        take_call_time(cpu, &ddc, Nothing::Empty);
        return true;
    }
    // A raster operation that leaves out the destination (SRCCOPY,
    // NOTSRCCOPY, PATCOPY, BLACKNESS, WHITENESS) doesn't need it, and
    // where reading it would wait for the card's 3D drawing, the blit
    // doesn't read it (`Canvas::open_to_write`).
    let open = if uses_destination(rop3) {
        Canvas::open_columns
    } else {
        Canvas::open_to_write
    };
    let Some(mut c) = open(cpu, hdst, r) else {
        let why = if source.is_some() {
            Nothing::Hidden
        } else {
            Nothing::HiddenFill
        };
        take_call_time(cpu, &ddc, why);
        return true;
    };
    let map = c
        .surface
        .device
        .then(|| super::palette::DeviceMap::new(cpu, ddc.attrs.palette));
    let fill = if uses_pattern(rop3) {
        brush_fill_through(cpu, &c, ddc.attrs.brush, map.as_ref())
    } else {
        Fill::Solid(0)
    };
    // A monochrome bitmap stretched into a DIB section is black and
    // white on Windows 98 SE, whatever the DC's text and background
    // colors, which a blit at its size takes (fixtures/probe-enh-metafile,
    // "mono 1001 to 2 in COLORONCOLOR", "mono 1001 to 8" and "mono 1001
    // BitBlt"). Into other targets that wasn't probed.
    let stretched = source.as_ref().is_some_and(|(_, (sx0, sy0, sx1, sy1))| {
        sx1.wrapping_sub(*sx0) != x1.wrapping_sub(x0)
            || sy1.wrapping_sub(*sy0) != y1.wrapping_sub(y0)
    });
    let black_and_white = how == Stretch::Gdi
        && stretched
        && c.surface.is_dib_section()
        && source.as_ref().is_some_and(|(src, _)| src.surface.mono);
    let (text_color, bk_color) = if black_and_white {
        (0, 0xFF_FFFF)
    } else {
        (ddc.attrs.text_color, ddc.attrs.bk_color)
    };
    let text = value_through(cpu, &ddc, &c.surface, text_color, map.as_ref());
    let bk = value_through(cpu, &ddc, &c.surface, bk_color, map.as_ref());
    // The source's colors on the screen (`DeviceMap::on_screen`).
    let map = match map {
        Some(map) if ddc.kind != super::dc::MEMORY => Some(map.on_screen(cpu)),
        map => map,
    };
    let mask = c.surface.value_mask();
    let (black, white) = match rop3 {
        0x00 | 0xFF => black_white(&c.surface),
        _ => (0, 0),
    };
    let op = Rop {
        rop3,
        fill,
        mask,
        black,
        // WHITENESS sets every bit of a pixel without a color table, as
        // the other operations do: a 32-bit pixel's top byte too.
        white: if c.surface.bpp > 8 { mask } else { white },
    };
    let mut xlat = source
        .as_ref()
        .map(|(src, _)| {
            let src_bk = bk_value(cpu, &src.surface, &c.surface, src.bk_color, src.bk_through);
            Translate::kept(cpu, &src.surface, &c.surface, map, src_bk, text, bk)
        });
    let (ox, oy) = c.origin;
    let rects = std::mem::take(&mut c.rects);
    let dst_rect = r.offset(ox, oy);
    // The pixels it draws, for the time it takes: those of a source's
    // band (SetDIBitsToDevice's scan lines) only.
    let mut pixels = 0;
    let mut lines = 0;
    // A blit whose source and destination have the same size and run
    // the same way (one mirrored on both sides included) reads the
    // source pixel at the destination's place moved by this.
    // A program's coordinates can be anything: they wrap, as the sums
    // that made them did. A shift of i32::MIN, which can't be turned
    // round, goes the stretch's way, which reads only loaded pixels.
    let nudge = match (&source, how) {
        (Some((src, from)), Stretch::Gdi) => {
            let section = match c.surface.target {
                Target::Bitmap(h) => gdi(cpu).bitmap(h).is_some_and(|b| b.dib.is_some()),
                _ => false,
            };
            // The target's pixels across that its clip shows.
            let shown = rects
                .iter()
                .fold(Rect::default(), |a, r| a.union(r))
                .intersect(&Rect::new(0, 0, c.surface.width, c.surface.height));
            let visible = (shown.left, shown.right);
            nudge(
                src,
                &c.surface,
                section,
                ox,
                visible,
                (x0, y0, x1, y1),
                *from,
            )
        }
        _ => None,
    };
    let shift = source.as_ref().and_then(|(src, (sx0, sy0, sx1, sy1))| {
        if nudge.is_some() {
            return None;
        }
        let by = |s: i32, o: i32, d: i32, od: i32| {
            let v = s.wrapping_add(o).wrapping_sub(d).wrapping_sub(od);
            (v != i32::MIN).then_some(v)
        };
        if sx1.wrapping_sub(*sx0) != x1.wrapping_sub(x0)
            || sy1.wrapping_sub(*sy0) != y1.wrapping_sub(y0)
        {
            return None;
        }
        // From a DIB section, a copy at its size mirrored both ways goes
        // as a stretch, which draws past the section's edges (`pad`):
        // "rule8 8-bit section StretchBlt 7,-8 from 7,-8: 1
        // 10100000111111111111111111111111", against "rule8 8-bit section
        // StretchBlt 0,8 from 0,8: 1 10101111111111111111111111111111" in
        // results-kept-win98se-86box.txt and
        // results-kept-trio64-win98se-86box.txt.
        if matches!(how, Stretch::Gdi) && src.surface.is_dib_section() && (x1 < x0 || y1 < y0) {
            return None;
        }
        Some((
            by(*sx0, src.origin.0, x0, ox)?,
            by(*sy0, src.origin.1, y0, oy)?,
        ))
    });
    let mut values = Vec::new();
    // A shrink in BLACKONWHITE or WHITEONBLACK mode ANDs or ORs the
    // pixels it leaves out into those it keeps, as the source's values:
    // a palette's indices and a monochrome bitmap's bits are merged
    // before they become colors (fixtures/probe-enh-metafile, the sweeps,
    // "8-bit 1 2 1 2 to 1" and "mono 1001 to 2").
    let mode = ddc.attrs.stretch;
    let combine = matches!(mode, super::dc::BLACKONWHITE | super::dc::WHITEONBLACK);
    // The source pixels each column of a clip rectangle shows.
    let mut columns: Vec<((i32, i32), bool)> = Vec::new();
    let mut dst_values = Vec::new();
    // The part of a source's row that a stretched copy shows.
    let mut line = Vec::new();
    for clip in &rects {
        let area = clip.intersect(&dst_rect);
        if let (Some((src, _)), Some((dx, dy)), Some(t)) = (&source, shift, &mut xlat) {
            // A pixel whose source pixel isn't there stays as it is.
            let area = area.intersect(&src.surface.loaded().offset(-dx, -dy));
            if area.is_empty() {
                continue;
            }
            pixels += area.pixels();
            lines += (area.bottom - area.top) as u64;
            values.resize((area.right - area.left) as usize, 0);
            for y in area.top..area.bottom {
                src.surface.get_row(area.left + dx, y + dy, &mut values);
                if t.is_rare() {
                    for (v, x) in values.iter_mut().zip(area.left + dx..) {
                        *v = t.get_rare(&src.surface, *v, x, &c.surface);
                    }
                } else {
                    t.row(&src.surface, &mut values, &c.surface);
                }
                if src.drawn.is_some() {
                    for (x, &s) in (area.left..area.right).zip(&values) {
                        if src.skips(x + dx, y + dy) {
                            continue;
                        }
                        if let Some(v) = op.apply(x, y, s, c.surface.get(x, y)) {
                            c.surface.put(x, y, v);
                        }
                    }
                    continue;
                }
                if rop3 == 0xCC {
                    // SRCCOPY: the source's values, a row at a time.
                    for v in values.iter_mut() {
                        *v &= mask;
                    }
                    c.surface.put_row(area.left, y, &values);
                    continue;
                }
                if matches!(rop3, 0x88 | 0xEE | 0x66) {
                    // SRCAND, SRCPAINT and SRCINVERT, as sprites are
                    // drawn over a mask: no pattern, so each pixel
                    // takes its new value, a row at a time.
                    dst_values.resize(values.len(), 0);
                    c.surface.get_row(area.left, y, &mut dst_values);
                    let pairs = dst_values.iter_mut().zip(&values);
                    match rop3 {
                        0x88 => pairs.for_each(|(d, &s)| *d = s & *d & mask),
                        0xEE => pairs.for_each(|(d, &s)| *d = (s | *d) & mask),
                        _ => pairs.for_each(|(d, &s)| *d = (s ^ *d) & mask),
                    }
                    c.surface.put_row(area.left, y, &dst_values);
                    continue;
                }
                for (x, &s) in (area.left..area.right).zip(&values) {
                    if let Some(v) = op.apply(x, y, s, c.surface.get(x, y)) {
                        c.surface.put(x, y, v);
                    }
                }
            }
            continue;
        }
        pixels += area.pixels();
        if !area.is_empty() {
            lines += (area.bottom - area.top) as u64;
        }
        let Some((src, (sx0, sy0, sx1, sy1))) = &source else {
            for y in area.top..area.bottom {
                for x in area.left..area.right {
                    if let Some(v) = op.apply(x, y, 0, c.surface.get(x, y)) {
                        c.surface.put(x, y, v);
                    }
                }
            }
            continue;
        };
        // The source pixels, first and last, that the destination's `p`
        // shows, cut to those loaded: a source rectangle far larger than
        // the surface reads only the pixels there.
        let loaded = src.surface.loaded();
        let depth = super::dc::device_depth(cpu);
        let (from, to) = (
            !drivers(cpu, &src.surface, depth),
            !drivers(cpu, &c.surface, depth),
        );
        // Within one pixel of the source's size both ways.
        let near = |d: i32, s: i32| (i64::from(d).abs() - i64::from(s).abs()).abs() <= 1;
        // For `ends`, a monochrome bitmap of GDI's goes with the display
        // driver's, not with DIB sections: a 5 to 4 shrink leaves out the
        // last pixel from one into a bitmap of the screen's format and
        // back, and the second into or from a DIB section of any depth
        // ("rule9 mono to screen-format 5 to 4 at 1: 10 20 30 40 -",
        // "rule9 mono to 24-bit section 5 to 4 at 1: 10 - 20 30 40",
        // "rule9 1-bit section to mono 5 to 4 at 1: 10 - 20 30 40",
        // against "rule9 1-bit section to 1-bit section 5 to 4 at 1: 10 20
        // 30 40 -", in results-kept-win98se-86box.txt and
        // results-kept-trio64-win98se-86box.txt).
        let gdi_mono = |surface: &Surface| match surface.target {
            Target::Bitmap(h) => cpu
                .bus
                .win32
                .gdi
                .bitmap(h)
                .is_some_and(|b| b.bpp == 1 && b.dib.is_none()),
            _ => false,
        };
        // A monochrome bitmap of GDI's and a bitmap of the screen's
        // format.
        let pair = |a: &Surface, b: &Surface| {
            gdi_mono(a) && matches!(b.target, Target::Bitmap(_)) && drivers(cpu, b, depth)
        };
        // Pixels of the target's own kind (`shrinks_unmerged`).
        let own = src.drawn.is_some();
        let mirrored = x1 < x0 && sx1 < sx0 || y1 < y0 && sy1 < sy0;
        // Whether a shrink merges, in the modes that merge.
        let merges = !shrinks_unmerged((src, !from), (&c.surface, !to), mirrored, depth)
            || rop3 != 0xCC && !((own || src.surface.bpp == 8) && c.surface.bpp == 8)
            || (x1 < x0) != (sx1 < sx0)
            || (y1 < y0) != (sy1 < sy0);
        let given = src.surface.target == Target::Memory;
        let alike = (from && !gdi_mono(&src.surface)) == (to && !gdi_mono(&c.surface));
        let picking = Picking {
            record: own && gdi_mono(&c.surface),
            ends: (own || alike && (merges || !given || mirrored))
                && near(x1.wrapping_sub(x0), sx1.wrapping_sub(*sx0))
                && near(y1.wrapping_sub(y0), sy1.wrapping_sub(*sy0)),
            merge: combine && merges,
            // Mirrored one way on either axis, monochrome bitmaps pick
            // as others on both ("mono two COLORONCOLOR 9x5 to 7x3 target
            // back across" in results-depth-win98se-86box.txt: rows 1, 2
            // and 4 of 5, where "9x5 to 7x3" shows rows 0, 2 and 3). A
            // monochrome bitmap and one of the screen's format pick so
            // too, from one to the other either way ("rule24 screen-format
            // to mono COLORONCOLOR 9 to 7: 1000000 0100000 0000000 0010000
            // 0001000 0000100 0000000 0000010 0000001", "mono to
            // screen-format COLORONCOLOR 9 to 7", as "mono more
            // COLORONCOLOR 9 to 7"; in results-new-win98se-86box.txt and
            // results-new-trio64-win98se-86box.txt). Growing by one pixel
            // any of them keeps the rule for sizes within one pixel
            // (`picks`), but across from one of the screen's format into a
            // monochrome bitmap, where the display driver leaves the last
            // pixel, and in narrow copies others, black on some sizes and
            // places ("rule28", "rule29", #4681).
            // So does what goes as the target's own kind into one
            // (`record`).
            plain: (src.surface.mono && c.surface.mono
                || own && gdi_mono(&c.surface)
                || pair(&src.surface, &c.surface)
                || pair(&c.surface, &src.surface))
                && (x1 < x0) == (sx1 < sx0)
                && (y1 < y0) == (sy1 < sy0),
        };
        // A stretch from a DIB section draws its whole target. Here the
        // pixels past the section's edges are black, as Windows shows
        // them at 8 bits in the middle of a run ("rule7 8-bit width 4
        // pattern 5 on white 0,16 from 0,8: 1
        // 11001100000000001111111111111111", "0,16 from -2,8: 1
        // 00001100110000001111111111111111" in
        // results-kept-win98se-86box.txt and
        // results-kept-trio64-win98se-86box.txt). Windows shows there
        // what earlier calls left behind, which changes with the calls
        // before it, the depth and the card (#4748). The pick is cut to
        // the pixels there, and marked if it reached past them.
        // So does one from a bitmap of GDI's whose source runs back
        // (`blit`'s own failure, "rule13 mono to mono SRCCOPY across 0,8
        // from 7,-8").
        let pad = matches!(how, Stretch::Gdi)
            && (src.surface.is_dib_section()
                || matches!(src.surface.target, Target::Bitmap(_)) && (*sx1 < *sx0 || *sy1 < *sy0));
        let pick = |p: i32, d: (i32, i32), s: (i32, i32), down: bool, (lo, hi): (i32, i32)| {
            let (a, b) = match how {
                Stretch::Gdi => picks(p, d, s, down, picking),
                Stretch::Plain => {
                    let v = scale(p, d.0, d.1, s.0, s.1);
                    (v, v)
                }
                Stretch::DrawDib => {
                    let v = draw_dib_pick(p, d, s, down);
                    (v, v)
                }
            };
            let (a, b) = (a.min(b), a.max(b));
            ((a.max(lo), b.min(hi - 1)), pad && (a < lo || b >= hi))
        };
        let across = (loaded.left - src.origin.0, loaded.right - src.origin.0);
        columns.clear();
        columns.extend((area.left..area.right).map(|x| {
            let ((left, right), past) = pick(x - ox, (x0, x1), (*sx0, *sx1), false, across);
            match nudge {
                Some(n) if !(n.at..n.at + n.width).contains(&(x - ox)) => (SKIP, false),
                Some(n) if left - n.from + n.o >= n.limit => (BLACK, false),
                Some(n) => ((left + n.o, right + n.o), past),
                None => ((left, right), past),
            }
        }));
        let down = (loaded.top - src.origin.1, loaded.bottom - src.origin.1);
        let rare = xlat.as_ref().is_some_and(Translate::is_rare);
        // A stretched copy whose columns each show one pixel of the source,
        // such as a film's picture, goes a row at a time: the source's row
        // is translated once, for all the rows that show it.
        let by_rows = rop3 == 0xCC
            && !rare
            && src.drawn.is_none()
            && !columns.is_empty()
            && columns
                .iter()
                .all(|&((l, r), past)| l == r && l != SKIP.0 && !past);
        let shown = columns
            .iter()
            .fold((i32::MAX, i32::MIN), |(lo, hi), &((l, _), _)| {
                (lo.min(l), hi.max(l))
            });
        let mut row_of = None;
        for y in area.top..area.bottom {
            let ((top, bottom), past_y) = pick(y - oy, (y0, y1), (*sy0, *sy1), true, down);
            let (top, bottom) = (top + src.origin.1, bottom + src.origin.1);
            if by_rows
                && top == bottom
                && !past_y
                && let Some(t) = &mut xlat
            {
                if row_of != Some(top) {
                    row_of = Some(top);
                    let count = (shown.1 - shown.0 + 1) as usize;
                    values.clear();
                    if count <= columns.len() {
                        line.resize(count, 0);
                        src.surface.get_row(shown.0 + src.origin.0, top, &mut line);
                        t.row(&src.surface, &mut line, &c.surface);
                        let of = |&((l, _), _): &((i32, i32), bool)| line[(l - shown.0) as usize];
                        values.extend(columns.iter().map(of));
                    } else {
                        // Of a row that shrinks, only the pixels shown are
                        // read.
                        let of = |&((l, _), _): &((i32, i32), bool)| {
                            src.surface.get(l + src.origin.0, top)
                        };
                        values.extend(columns.iter().map(of));
                        t.row(&src.surface, &mut values, &c.surface);
                    }
                    values.iter_mut().for_each(|v| *v &= mask);
                }
                c.surface.put_row(area.left, y, &values);
                continue;
            }
            for (x, &((left, right), past_x)) in (area.left..area.right).zip(&columns) {
                if (left, right) == SKIP {
                    continue;
                }
                let black = (left, right) == BLACK;
                let (left, right) = if black {
                    (1, 0)
                } else {
                    (left + src.origin.0, right + src.origin.0)
                };
                // The source values merged, and the column of the first:
                // a translation that `is_rare` goes by the column, which
                // for a shrink that merges is the first pixel's.
                let mut got = (black || past_x || past_y).then_some(0);
                let mut at = left;
                for sy in top..=bottom {
                    for sx in left..=right {
                        if src.skips(sx, sy) {
                            continue;
                        }
                        let v = src.surface.get(sx, sy);
                        got = Some(match got {
                            None => {
                                at = sx;
                                v
                            }
                            Some(g) if mode == super::dc::WHITEONBLACK => g | v,
                            Some(g) => g & v,
                        });
                    }
                }
                let Some(s) = got else {
                    continue;
                };
                let s = match &mut xlat {
                    Some(t) if rare => t.get_rare(&src.surface, s, at, &c.surface),
                    Some(t) => t.get(&src.surface, s, &c.surface),
                    None => 0,
                };
                if let Some(v) = op.apply(x, y, s, c.surface.get(x, y)) {
                    c.surface.put(x, y, v);
                }
            }
        }
    }
    if let Some(t) = xlat {
        t.keep(cpu);
    }
    // On the screen, a fill and a copy within it are the card's
    // blitter's work.
    let work = match &source {
        None => Work::Fill,
        Some((src, _)) if src.surface.target == Target::Screen => Work::Within,
        Some(_) => Work::Copy,
    };
    let blit = Blit {
        work,
        pixels,
        lines,
        mixed: uses_destination(rop3),
        mono: source.as_ref().is_some_and(|(src, _)| src.surface.bpp == 1),
        // A mirrored copy of the same size takes a copy's time, the
        // model's choice (#4712). Sizes unwrapped, as ends past i32 can
        // come here.
        stretched: source.as_ref().is_some_and(|(_, (sx0, sy0, sx1, sy1))| {
            let size = |a: i32, b: i32| (i64::from(b) - i64::from(a)).abs();
            size(*sx0, *sx1) != size(x0, x1) || size(*sy0, *sy1) != size(y0, y1)
        }),
    };
    take_blit_time(cpu, &c.surface, blit);
    c.drawn = dst_rect;
    c.close(cpu);
    true
}

/// How a blit's source values become the destination's: for a source of
/// 8 bits a pixel or fewer a table filled in as values come up, for a
/// deeper one the conversion of each value (remembered on a palette
/// device, where it is a search).
pub struct Translate {
    table: Vec<Option<u32>>,
    cache: Option<std::collections::HashMap<u32, u32>>,
    /// How a deeper source's colors go into a destination with a color
    /// table, without a palette device (`Rare`), the only translation
    /// whose result can depend on the pixel's column. Decided when the
    /// translation is made, so the blits choose their loop once.
    rare: Option<Rare>,
    map: Option<super::palette::DeviceMap>,
    /// The source DC's background color as the source's value
    /// (`bk_value`).
    src_bk: u32,
    text: u32,
    bk: u32,
    /// What `table` is of, when it can be kept for the next blit.
    key: Option<TableKey>,
}

impl Translate {
    /// The translation from `src` into `dst`, `map` the destination DC's
    /// if the destination is a palette device: `src_bk` the source DC's
    /// background color as the source's value (`bk_value`), `text` and `bk`
    /// the destination DC's colors as its values.
    pub fn new(
        src: &Surface,
        dst: &Surface,
        map: Option<super::palette::DeviceMap>,
        src_bk: u32,
        text: u32,
        bk: u32,
    ) -> Translate {
        Translate::with_table(src, dst, map, src_bk, text, bk, None)
    }

    /// `new`, with `table` as the translation table when one is given.
    fn with_table(
        src: &Surface,
        dst: &Surface,
        map: Option<super::palette::DeviceMap>,
        src_bk: u32,
        text: u32,
        bk: u32,
        table: Option<Vec<Option<u32>>>,
    ) -> Translate {
        let table = table.unwrap_or_else(|| {
            if src.bpp <= 8 {
                vec![None; 1 << src.bpp]
            } else {
                Vec::new()
            }
        });
        let cache = (src.bpp > 8 && map.is_some()).then(std::collections::HashMap::new);
        // As `convert` would take a deeper color into a color table. A
        // source of the display's format goes by its masks too: 5:6:5 at 16
        // bits on every card (`surface::ddb_masks`), as the Trio64's driver
        // made its bitmaps, which went into a 1-bit section as 5:6:5 bits
        // do (gaps-pii350-trio64-w32-16.txt). The ViRGE's went as 5:5:5
        // bits do, and at 24 bits 3 of 127 values went otherwise than
        // here, so rust-dos departs from it there (#4610).
        let rare = (map.is_none() && src.bpp > 8 && !dst.mono && dst.bpp <= 8).then(|| {
            if dst.bpp == 1 {
                let rule = super::bitmap::MonoRule::of_bits(src.bpp, src.masks);
                Rare::Bits(rule, super::bitmap::white_entry(&dst.colors))
            } else {
                Rare::Cells(vec![u16::MAX; 1 << 15])
            }
        });
        Translate {
            table,
            cache,
            rare,
            map,
            src_bk,
            text,
            bk,
            key: None,
        }
    }

    /// `new`, with the table the last blit kept if it was of the same
    /// translation: on a palette device each of a table's colors takes a
    /// search of the palette, and a program blits from the same colors
    /// many times.
    pub fn kept(
        cpu: &mut Cpu,
        src: &Surface,
        dst: &Surface,
        map: Option<super::palette::DeviceMap>,
        src_bk: u32,
        text: u32,
        bk: u32,
    ) -> Translate {
        let keyed = map.as_ref().filter(|_| !src.mono && src.bpp <= 8);
        let kept = keyed.and_then(|m| gdi(cpu).kept_table.take_if(|k| k.key.is_of(src, m)));
        let (key, table) = match kept {
            // The kept key is equal to this blit's: no copy of the colors
            // and the map, and no new table.
            Some(k) => (Some(k.key), Some(k.table)),
            None => (keyed.and_then(|m| table_key(src, Some(m))), None),
        };
        let mut t = Translate::with_table(src, dst, map, src_bk, text, bk, table);
        t.key = key;
        t
    }

    /// Keep the table for the next blit, as `kept` takes it.
    pub fn keep(self, cpu: &mut Cpu) {
        if let Some(key) = self.key {
            gdi(cpu).kept_table = Some(Box::new(KeptTable {
                key,
                table: self.table,
            }));
        }
    }

    fn one(&self, src: &Surface, v: u32, dst: &Surface) -> u32 {
        if let Some(map) = &self.map
            && !src.mono
        {
            if let Some(indices) = &src.pal_indices {
                return indices.get(v as usize).map_or(0, |&i| map.index(i as usize));
            }
            if src.device {
                // A bitmap's values go through a palette in the background
                // on the screen (`DeviceMap::bitmap_value`). The screen's
                // own are the entries it shows, which a copy within it
                // keeps.
                return match src.target {
                    Target::Bitmap(_) => map.bitmap_value(v),
                    _ => v,
                };
            }
            // Deeper pixels go through Windows' inverse color table
            // (`DeviceMap::deep_color`), those of a color table to the
            // nearest color.
            if src.bpp > 8 {
                return map.deep_color(src.color_of(v));
            }
            return map.blit_color(src.color_of(v), Some(v));
        }
        convert(src, v, dst, self.src_bk, self.text, self.bk)
    }

    /// The destination's value of the source's value `v`, for a
    /// translation that isn't `is_rare`; those take `get_rare`.
    #[inline(always)]
    pub fn get(&mut self, src: &Surface, v: u32, dst: &Surface) -> u32 {
        debug_assert!(self.rare.is_none());
        if let Some(&slot) = self.table.get(v as usize) {
            if let Some(t) = slot {
                return t;
            }
            let t = self.one(src, v, dst);
            self.table[v as usize] = Some(t);
            return t;
        }
        if self.cache.is_some() {
            if let Some(&t) = self.cache.as_ref().and_then(|c| c.get(&v)) {
                return t;
            }
            let t = self.one(src, v, dst);
            if let Some(c) = &mut self.cache {
                c.insert(v, t);
            }
            return t;
        }
        self.one(src, v, dst)
    }

    /// `values`, a row of the source's, as the destination's, for a
    /// translation that isn't `is_rare`. The values already in the
    /// table are looked up through a slice held for the run, which the
    /// loop doesn't write and no call sees, so it stays in registers
    /// although `self` goes to `get_rare` elsewhere; a value not yet
    /// there goes through `miss`.
    #[inline(always)]
    pub fn row(&mut self, src: &Surface, values: &mut [u32], dst: &Surface) {
        if self.table.is_empty() {
            // Nothing to remember either: each value is converted
            // through a shared borrow, which leaves the loop's pointers in
            // registers.
            if self.cache.is_none() {
                let this: &Translate = self;
                for v in values.iter_mut() {
                    *v = this.one(src, *v, dst);
                }
                return;
            }
            for v in values.iter_mut() {
                *v = self.get(src, *v, dst);
            }
            return;
        }
        let mut i = 0;
        while i < values.len() {
            let table: &[Option<u32>] = &self.table;
            while let Some(v) = values.get_mut(i) {
                let Some(&Some(t)) = table.get(*v as usize) else {
                    break;
                };
                *v = t;
                i += 1;
            }
            if let Some(v) = values.get_mut(i) {
                *v = self.miss(src, *v, dst);
                i += 1;
            }
        }
    }

    /// `get` for a value `row` didn't find in the table.
    #[cold]
    #[inline(never)]
    fn miss(&mut self, src: &Surface, v: u32, dst: &Surface) -> u32 {
        self.get(src, v, dst)
    }

    /// Whether this is a deeper source's translation into a color table
    /// without a palette device (`Rare`), whose values `get_rare` gives.
    pub fn is_rare(&self) -> bool {
        self.rare.is_some()
    }

    /// The destination's value of the source's value `v` in column `x` of
    /// the source, for a translation that `is_rare`. Out of line, so that
    /// `get` stays as small in the blits' loops as for any other.
    #[inline(never)]
    pub fn get_rare(&mut self, src: &Surface, v: u32, x: i32, dst: &Surface) -> u32 {
        let Some(rare) = &mut self.rare else {
            return self.get(src, v, dst);
        };
        let color = src.color_of(v);
        match rare {
            // Into a 1-bit DIB section deeper colors go as into a
            // monochrome bitmap by SetDIBits, white to the entry nearer
            // white (`bitmap::white_entry`): Windows 98 SE did so by
            // BitBlt, StretchBlt, StretchDIBits and SetDIBitsToDevice
            // from 16, 24 and 32 bits, and those of 5:6:5 masks by their
            // column in the source (inv-*.txt, gaps-*.txt, gapst-*.txt).
            Rare::Bits(rule, white) => {
                if rule.white(color, v, x) {
                    *white
                } else {
                    1 - *white
                }
            }
            // Deeper colors go into a color table through Windows'
            // inverse table: the color counts as its 5-bit cell, which
            // takes the entry nearest its middle, 8 c + 4 a channel, the
            // first of those equally near. Windows 98 SE did so for every
            // cell into 8- and 4-bit DIB sections of six tables, from
            // 16-, 24- and 32-bit bits, by SetDIBits, BitBlt and
            // StretchDIBits, but for 2 of a random table's 32768 cells,
            // which took an entry a little farther
            // (fixtures/probe-gdi-upload, inv-*.txt). As
            // `DeviceMap::deep_color` on a palette device.
            Rare::Cells(cells) => {
                let cell = |shift: u32| (color >> shift) & 0x1F;
                let k = cell(3) << 10 | cell(11) << 5 | cell(19);
                if cells[k as usize] == u16::MAX {
                    cells[k as usize] = dst.value_of((color & 0xF8_F8F8) + 0x04_0404) as u16;
                }
                u32::from(cells[k as usize])
            }
        }
    }
}

/// How a `Translate` takes a deeper source's colors into a destination
/// with a color table when there is no palette device, where Windows
/// doesn't take the nearest color.
enum Rare {
    /// Into 1 bit, by the source's rule for monochrome (`MonoRule`), and
    /// the entry white goes to.
    Bits(super::bitmap::MonoRule, u32),
    /// Into 4 or 8 bits, by each color's 5-bit cell: the entry each
    /// cell takes, `u16::MAX` until it comes up.
    Cells(Vec<u16>),
}

/// What a table of translations from `src` through `map` is of when it
/// can be kept: a source of 8 bits a pixel or fewer onto a palette
/// device, where a value's translation depends on these and nothing
/// else (`Translate::one`).
fn table_key(src: &Surface, map: Option<&super::palette::DeviceMap>) -> Option<TableKey> {
    let map = map?;
    (!src.mono && src.bpp <= 8).then(|| TableKey {
        bpp: src.bpp,
        colors: src.colors.clone(),
        pal_indices: src.pal_indices.clone(),
        device: src.device,
        screen: src.target == Target::Screen,
        map: map.clone(),
    })
}

/// What a kept translation table is of (`table_key`).
#[derive(Debug, PartialEq)]
pub struct TableKey {
    bpp: u32,
    colors: Vec<u32>,
    pal_indices: Option<Vec<u16>>,
    device: bool,
    /// The screen's values, which a bitmap's of the same colors aren't
    /// translated as.
    screen: bool,
    map: super::palette::DeviceMap,
}

impl TableKey {
    /// Whether it is the key `table_key` gives for `src` and `map`,
    /// compared without copying them.
    fn is_of(&self, src: &Surface, map: &super::palette::DeviceMap) -> bool {
        self.bpp == src.bpp
            && self.device == src.device
            && self.screen == (src.target == Target::Screen)
            && self.colors == src.colors
            && self.pal_indices == src.pal_indices
            && self.map == *map
    }
}

/// The table of the last blit from a color table onto a palette device.
#[derive(Debug)]
pub struct KeptTable {
    key: TableKey,
    table: Vec<Option<u32>>,
}

/// The source DC's background color `color` as a value of `src`, which a
/// blit to a monochrome bitmap `dst` compares the pixels with: Windows
/// turns the color into the source's format first, as a pixel drawn in it
/// would be stored (fixtures/probe-dib-to-16bit, `bitmap to 1 bit`). On a
/// 5:6:5 bitmap RGB(255, 252, 255) is 0xFFDF, what the white of 5:5:5
/// bits becomes there (Chaos Overlords' transparent blits). With a color
/// table it is the index of the nearest color, and other entries of the
/// same color don't match. On a palette device it is the entry that
/// the DC's palette gives the color the program set, both in `through`,
/// though another entry may show the same color (Hell Cab's masks). A
/// monochrome source or a color destination doesn't use it.
pub fn bk_value(
    cpu: &mut Cpu,
    src: &Surface,
    dst: &Surface,
    color: u32,
    through: Option<(u32, u32)>,
) -> u32 {
    if src.mono || !dst.mono {
        return 0;
    }
    match through {
        Some((set, _)) if set >> 16 == 0x10FF && !src.device => set & 0xFFFF,
        Some((set, palette)) => {
            // Only PALETTEINDEX and PALETTERGB need the palette's entries.
            let palette = if matches!(set >> 24, 1 | 2) { palette } else { 0 };
            device_value(&super::palette::DeviceMap::new(cpu, palette), set)
        }
        None => src.value_of(color),
    }
}

/// The `bk_color` and `bk_through` of a blit from `surface` through
/// `sdc`. With a color table, a DIBINDEX or an explicit entry's
/// PALETTEINDEX is the value that drawing it stores
/// (fixtures/probe-dib-explicit-palette), given as a DIBINDEX.
pub fn source_background(
    cpu: &mut Cpu,
    sdc: &Dc,
    surface: &Surface,
) -> (u32, Option<(u32, u32)>) {
    let set = sdc.attrs.bk_color;
    let through = if surface.device {
        Some((set, sdc.attrs.palette))
    } else if surface.bpp <= 8
        && !surface.mono
        && (set >> 16 == 0x10FF || dc::explicit_index(cpu, sdc, set).is_some())
    {
        Some((0x10FF_0000 | value_for(cpu, sdc, surface, set), 0))
    } else {
        None
    };
    (dc::resolve_color(cpu, sdc, set), through)
}

/// A source pixel's value `v` as the destination's: a monochrome
/// bitmap's 0 and 1 are the destination DC's text and background
/// colors; a color becomes 1 on a monochrome bitmap when its value is
/// `src_bk`, the source DC's background color (`bk_value`). A deeper
/// color into a color table goes as `Translate::get_rare` has it.
#[inline(always)]
pub fn convert(src: &Surface, v: u32, dst: &Surface, src_bk: u32, text: u32, bk: u32) -> u32 {
    if src.mono && dst.mono {
        return v;
    }
    if src.mono {
        return if v != 0 { bk } else { text };
    }
    if dst.mono {
        // Bits outside the masks (a 32-bit pixel's top byte) aren't
        // part of the color.
        let v = if src.bpp > 8 {
            v & (src.masks[0] | src.masks[1] | src.masks[2])
        } else {
            v
        };
        return (v == src_bk) as u32;
    }
    if src.bpp == dst.bpp && src.bpp > 8 && src.masks == dst.masks {
        return v;
    }
    if src.bpp == dst.bpp && src.bpp <= 8 && src.colors == dst.colors {
        return v;
    }
    dst.value_from(src, v)
}

/// SetPixel(hdc, x, y, color): the color it set.
pub fn set_pixel(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(super::CLR_INVALID);
    };
    let (x, y) = dc.to_device(args[1] as i32, args[2] as i32);
    let Some(mut c) = Canvas::open_pixel(cpu, hdc, Rect::new(x, y, x + 1, y + 1)) else {
        return Some(super::CLR_INVALID);
    };
    let v = value_for(cpu, &dc, &c.surface, args[3]);
    let (sx, sy) = c.at(x, y);
    c.plot(sx, sy, v, dc::R2_COPYPEN);
    let color = if c.surface.mono {
        if v != 0 { 0xFFFFFF } else { 0 }
    } else {
        c.surface.color_ref_of(v)
    };
    c.close(cpu);
    Some(color)
}

/// SetPixelV(hdc, x, y, color).
pub fn set_pixel_v(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = set_pixel(cpu, args)?;
    Some((r != super::CLR_INVALID) as u32)
}

/// GetPixel(hdc, x, y): CLR_INVALID outside the region it may draw on.
pub fn get_pixel(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(super::CLR_INVALID);
    };
    let (x, y) = dc.to_device(args[1] as i32, args[2] as i32);
    let Some(c) = Canvas::open_read_only(cpu, hdc, Rect::new(x, y, x + 1, y + 1)) else {
        return Some(super::CLR_INVALID);
    };
    let (sx, sy) = c.at(x, y);
    if !c.visible(sx, sy) {
        return Some(super::CLR_INVALID);
    }
    let v = c.surface.get(sx, sy);
    Some(if c.surface.mono {
        if v != 0 { 0xFFFFFF } else { 0 }
    } else {
        c.surface.color_ref_of(v)
    })
}

/// FloodFill(hdc, x, y, color): fill out to the border of `color`.
pub fn flood_fill(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    ext_flood_fill(cpu, &[args[0], args[1], args[2], args[3], 0])
}

/// ExtFloodFill(hdc, x, y, color, type): FLOODFILLBORDER (0) fills out to
/// pixels of `color`; FLOODFILLSURFACE (1) fills the pixels of `color`.
pub fn ext_flood_fill(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    let (x, y) = dc.to_device(args[1] as i32, args[2] as i32);
    let (w, h) = dc::device_size(cpu, &dc);
    // It draws in what the fill finds, which `drew` tells the saved bits.
    let Some(mut c) = Canvas::open_to_read(cpu, hdc, Rect::new(-w, -h, 2 * w, 2 * h)) else {
        return Some(FALSE);
    };
    let (sx, sy) = c.at(x, y);
    if !c.visible(sx, sy) {
        return Some(FALSE);
    }
    let target = value_for(cpu, &dc, &c.surface, args[3]);
    let surface_kind = args[4] == 1;
    let fill = brush_fill(cpu, &c, dc.attrs.brush);
    let inside = |c: &Canvas, x: i32, y: i32| {
        let v = c.surface.get(x, y);
        if surface_kind {
            v == target
        } else {
            v != target
        }
    };
    if !inside(&c, sx, sy) {
        return Some(FALSE);
    }
    let mut seen = std::collections::HashSet::new();
    let mut stack = vec![(sx, sy)];
    let mut spots = Vec::new();
    while let Some((px, py)) = stack.pop() {
        if !c.visible(px, py) || !seen.insert((px, py)) || !inside(&c, px, py) {
            continue;
        }
        spots.push((px, py));
        stack.extend([(px + 1, py), (px - 1, py), (px, py + 1), (px, py - 1)]);
    }
    let mut filled = Rect::new(sx, sy, sx + 1, sy + 1);
    for (px, py) in spots {
        filled = filled.union(&Rect::new(px, py, px + 1, py + 1));
        if let Some(v) = fill.value_at(px, py) {
            c.plot(px, py, v, dc::R2_COPYPEN);
        }
    }
    let (ox, oy) = c.origin;
    c.close(cpu);
    drew(cpu, hdc, (ox, oy), filled.offset(-ox, -oy));
    Some(TRUE)
}

/// Fill the region `region` (device coordinates of `hdc`) with the brush
/// `brush` through `rop2`.
fn fill_region(cpu: &mut Cpu, hdc: u32, region: &Region, brush: u32, rop2: u32) -> bool {
    let Some(mut c) = open_with(rop2)(cpu, hdc, region.bounds()) else {
        return gdi(cpu).dc(hdc).is_some();
    };
    let f = brush_fill(cpu, &c, brush);
    let (ox, oy) = c.origin;
    for r in &region.rects {
        c.fill(r.offset(ox, oy), &f, rop2);
    }
    c.close(cpu);
    true
}

/// A region object in the DC's device coordinates: regions are in
/// logical units for these functions.
fn device_region(cpu: &mut Cpu, dc: &Dc, hrgn: u32) -> Option<Region> {
    let region = gdi(cpu).region(hrgn)?.clone();
    let mut out = Region::new();
    for r in &region.rects {
        out = out.or_rect(&dc.rect_to_device(r));
    }
    Some(out)
}

/// FillRgn(hdc, region, brush).
pub fn fill_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = dc_of(cpu, args[0]) else {
        return Some(FALSE);
    };
    let Some(region) = device_region(cpu, &dc, args[1]) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    if gdi(cpu).brush(args[2]).is_none() {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    }
    Some(fill_region(cpu, args[0], &region, args[2], dc::R2_COPYPEN) as u32)
}

/// PaintRgn(hdc, region): with the DC's brush.
pub fn paint_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = dc_of(cpu, args[0]) else {
        return Some(FALSE);
    };
    let Some(region) = device_region(cpu, &dc, args[1]) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    Some(fill_region(cpu, args[0], &region, dc.attrs.brush, dc.attrs.rop2) as u32)
}

/// InvertRgn(hdc, region).
pub fn invert_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = dc_of(cpu, args[0]) else {
        return Some(FALSE);
    };
    let Some(region) = device_region(cpu, &dc, args[1]) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    let black = super::handle(super::BLACK_BRUSH as usize);
    // R2_NOT.
    Some(fill_region(cpu, args[0], &region, black, 6) as u32)
}

/// FrameRgn(hdc, region, brush, width, height): the brush along the
/// region's edges, inside it.
pub fn frame_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(dc) = dc_of(cpu, args[0]) else {
        return Some(FALSE);
    };
    let Some(region) = device_region(cpu, &dc, args[1]) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    let (w, h) = (args[3] as i32, args[4] as i32);
    // The frame: the region less the region moved in by the width and
    // height every way.
    let mut inner = region.clone();
    for (dx, dy) in [(w, 0), (-w, 0), (0, h), (0, -h)] {
        inner = inner.and(&region.offset_by(dx, dy));
    }
    let frame = region.diff(&inner);
    Some(fill_region(cpu, args[0], &frame, args[2], dc::R2_COPYPEN) as u32)
}

/// BeginPath(hdc).
pub fn begin_path(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(
        dc::with(cpu, args[0], |d| {
            d.path.clear();
            d.path_state = PATH_OPEN;
            TRUE
        })
        .unwrap_or(FALSE),
    )
}

/// EndPath(hdc).
pub fn end_path(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(
        dc::with(cpu, args[0], |d| {
            if d.path_state != PATH_OPEN {
                return FALSE;
            }
            d.path_state = PATH_CLOSED;
            TRUE
        })
        .unwrap_or(FALSE),
    )
}

/// AbortPath(hdc).
pub fn abort_path(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(
        dc::with(cpu, args[0], |d| {
            d.path.clear();
            d.path_state = 0;
            TRUE
        })
        .unwrap_or(FALSE),
    )
}

/// CloseFigure(hdc).
pub fn close_figure(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(
        dc::with(cpu, args[0], |d| {
            if d.path_state != PATH_OPEN {
                return FALSE;
            }
            if let Some(last) = d.path.last_mut() {
                last.2 |= PT_CLOSEFIGURE;
            }
            TRUE
        })
        .unwrap_or(FALSE),
    )
}

/// The path's figures as polygons (Bézier curves flattened), and
/// whether each is closed.
fn path_polygons(path: &[(i32, i32, u8)]) -> Vec<(Vec<(i32, i32)>, bool)> {
    let mut out: Vec<(Vec<(i32, i32)>, bool)> = Vec::new();
    let mut i = 0;
    while i < path.len() {
        let (x, y, kind) = path[i];
        if kind & !PT_CLOSEFIGURE == PT_MOVETO || out.is_empty() || out.last().unwrap().1 {
            out.push((vec![(x, y)], false));
            if kind & !PT_CLOSEFIGURE != PT_MOVETO {
                // A figure that went on after it was closed.
                i += 1;
                continue;
            }
        } else if kind & !PT_CLOSEFIGURE == PT_BEZIERTO {
            let start = *out.last().unwrap().0.last().unwrap();
            let ctrl: Vec<(i32, i32)> = path[i..(i + 3).min(path.len())]
                .iter()
                .map(|p| (p.0, p.1))
                .collect();
            let pts = bezier_points(start, &ctrl);
            let f = out.last_mut().unwrap();
            f.0.extend(&pts[1..]);
            let closed = path[(i + 2).min(path.len() - 1)].2 & PT_CLOSEFIGURE != 0;
            f.1 = closed;
            i += 3;
            continue;
        } else {
            out.last_mut().unwrap().0.push((x, y));
        }
        if kind & PT_CLOSEFIGURE != 0 {
            out.last_mut().unwrap().1 = true;
        }
        i += 1;
    }
    out
}

/// Take the DC's finished path; None (with the DC's path left) if it
/// has none.
fn take_path(cpu: &mut Cpu, hdc: u32) -> Option<Vec<(i32, i32, u8)>> {
    dc::with(cpu, hdc, |d| {
        if d.path_state != PATH_CLOSED {
            return None;
        }
        d.path_state = 0;
        Some(std::mem::take(&mut d.path))
    })
    .flatten()
}

fn draw_path(cpu: &mut Cpu, hdc: u32, stroke: bool, fill: bool) -> Option<u32> {
    let Some(path) = take_path(cpu, hdc) else {
        return Some(FALSE);
    };
    let polys = path_polygons(&path);
    if fill {
        // Every figure is closed for the fill.
        let figures: Vec<Vec<(i32, i32)>> = polys.iter().map(|p| p.0.clone()).collect();
        fill_figures(cpu, hdc, &figures);
    }
    if stroke {
        for (f, closed) in &polys {
            draw_figures(cpu, hdc, std::slice::from_ref(f), *closed, false);
        }
    }
    Some(TRUE)
}

/// Fill the device polygons with the DC's brush, without outlines.
fn fill_figures(cpu: &mut Cpu, hdc: u32, figures: &[Vec<(i32, i32)>]) {
    let Some(dc) = gdi(cpu).dc(hdc).cloned() else {
        return;
    };
    let all: Vec<(i32, i32)> = figures.iter().flatten().copied().collect();
    let Some(mut c) = open_with(dc.attrs.rop2)(cpu, hdc, bounds_of(&all, 0)) else {
        return;
    };
    let (ox, oy) = c.origin;
    let figures: Vec<Vec<(i32, i32)>> = figures
        .iter()
        .map(|f| f.iter().map(|&(x, y)| (x + ox, y + oy)).collect())
        .collect();
    let f = brush_fill(cpu, &c, dc.attrs.brush);
    c.fill_polygons(
        &figures,
        dc.attrs.poly_fill == dc::WINDING,
        &f,
        dc.attrs.rop2,
    );
    c.close(cpu);
}

pub fn fill_path(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    draw_path(cpu, args[0], false, true)
}

pub fn stroke_path(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    draw_path(cpu, args[0], true, false)
}

pub fn stroke_and_fill_path(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    draw_path(cpu, args[0], true, true)
}

/// FlattenPath(hdc): its curves become lines.
pub fn flatten_path(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    if dc.path_state != PATH_CLOSED {
        return Some(FALSE);
    }
    let polys = path_polygons(&dc.path);
    let mut path = Vec::new();
    for (f, closed) in polys {
        for (i, &(x, y)) in f.iter().enumerate() {
            let mut kind = if i == 0 { PT_MOVETO } else { PT_LINETO };
            if closed && i == f.len() - 1 {
                kind |= PT_CLOSEFIGURE;
            }
            path.push((x, y, kind));
        }
    }
    dc::with(cpu, hdc, |d| d.path = path);
    Some(TRUE)
}

/// WidenPath(hdc): the path becomes the outline of what the DC's pen
/// draws along it, with the pen's ends and joins. The outline is that of
/// the pixels the pen covers (`Region::outlines`), so that a fill of it
/// fills them and a stroke goes round them. Windows 98 SE makes a
/// polygon of its own points: its round ends fill fewer pixels
/// (fixtures/probe-enh-metafile, "WIDENPATH of a line, filled": 764
/// where these make 823), and its flat and square ends on a slanted
/// line keep to whole points ("WidenPath slanted, ExtCreatePen flat":
/// 600 where these make 690). #4509 leaves the difference to
/// #4622.
pub fn widen_path(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(FALSE);
    };
    if dc.path_state != PATH_CLOSED {
        return Some(FALSE);
    }
    let pen = gdi(cpu).pen(dc.attrs.pen).cloned().unwrap_or_default();
    // On Windows 98 SE a CreatePen pen 1 wide widens too; one 0 wide and
    // an ExtCreatePen cosmetic pen fail without an error
    // (fixtures/probe-enh-metafile, "WidenPath, CreatePen pen 1 wide"
    // and the three lines after it).
    let wide = if pen.ext {
        pen.style & super::PS_TYPE_MASK == super::PS_GEOMETRIC
    } else {
        dc.width_to_device(pen.width) >= 1
    };
    if !wide {
        return Some(FALSE);
    }
    let width = dc.width_to_device(pen.width).max(1);
    let r = width as f64 / 2.0;
    // A round end or join is Windows 98 SE's nib, widest on its point's
    // row: from x - w/2 to x + w/2, both rounded down, so a pixel
    // narrower than the pen for an odd width, and from y - w/2 rounded
    // down to y + w/2 rounded up ("WidenPath across, CreatePen 9 wide":
    // 16,16 to 83,24 for a line from 20,20 to 80,20, its round end's
    // points from 4 above to 5 below).
    let (rx, up, down) = (
        (width / 2) as f64,
        (width / 2) as f64,
        (width - width / 2) as f64,
    );
    // A CreatePen pen has round ends and joins; an ExtCreatePen one its
    // style's (PS_ENDCAP_*, PS_JOIN_*).
    let style = if pen.ext { pen.style } else { 0 };
    let (end, join) = (style & 0x0F00, style & 0xF000);
    let (square, flat) = (end == 0x0100, end == 0x0200);
    let (bevel, mitre) = (join == 0x1000, join == 0x2000);
    // The pen covers the pixels whose centers are inside the shapes of
    // its lines, ends and joins: a band of `r` each side of each line,
    // which a square end makes `r` longer; the nib at a round end or
    // join; and at a bevelled or mitred join the triangle or the
    // four-sided piece up to the meeting point of the lines' edges, a
    // bevel where that is more than 10 half-widths out (the default
    // miter limit). Both sides of a join get one: the inner one is
    // inside the bands. Windows 98 SE's flat and square ends end where
    // these do ("WidenPath across, ExtCreatePen flat, mitred 10 wide"
    // and "square, bevelled"); its round ones and its joins put their
    // points elsewhere (#4622).
    enum Shape {
        /// The nib's ellipse, by its center.
        Disc((f64, f64)),
        Polygon(Vec<(f64, f64)>),
    }
    let mut shapes: Vec<Shape> = Vec::new();
    for (f, closed) in path_polygons(&dc.path) {
        let mut points: Vec<(f64, f64)> = f.iter().map(|&(x, y)| (x as f64, y as f64)).collect();
        points.dedup();
        if closed && points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        let n = points.len();
        if n == 0 {
            continue;
        }
        if n == 1 {
            // A lone point: a round pen's dot, a square one's square.
            let (x, y) = points[0];
            if square {
                shapes.push(Shape::Polygon(vec![
                    (x - r, y - r),
                    (x + r, y - r),
                    (x + r, y + r),
                    (x - r, y + r),
                ]));
            } else if !flat {
                shapes.push(Shape::Disc((x, y)));
            }
            continue;
        }
        let count = if closed { n } else { n - 1 };
        // Each line's unit direction and its normal on one side.
        let unit = |i: usize| {
            let (a, b) = (points[i % n], points[(i + 1) % n]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l = dx.hypot(dy);
            (dx / l, dy / l)
        };
        for i in 0..count {
            let (mut a, mut b) = (points[i], points[(i + 1) % n]);
            let (ux, uy) = unit(i);
            if square && !closed {
                if i == 0 {
                    a = (a.0 - ux * r, a.1 - uy * r);
                }
                if i == count - 1 {
                    b = (b.0 + ux * r, b.1 + uy * r);
                }
            }
            let (nx, ny) = (-uy * r, ux * r);
            shapes.push(Shape::Polygon(vec![
                (a.0 + nx, a.1 + ny),
                (b.0 + nx, b.1 + ny),
                (b.0 - nx, b.1 - ny),
                (a.0 - nx, a.1 - ny),
            ]));
        }
        // The ends of an open figure, and its joins.
        if !closed && !square && !flat {
            for (x, y) in [points[0], points[n - 1]] {
                shapes.push(Shape::Disc((x, y)));
            }
        }
        let joins = if closed { 0..n } else { 1..n - 1 };
        for v in joins {
            let p = points[v];
            if !bevel && !mitre {
                shapes.push(Shape::Disc(p));
                continue;
            }
            let ((ax, ay), (bx, by)) = (unit((v + n - 1) % n), unit(v));
            let (n1, n2) = ((-ay, ax), (-by, bx));
            let dot = n1.0 * n2.0 + n1.1 * n2.1;
            for side in [1.0, -1.0] {
                let e1 = (p.0 + side * r * n1.0, p.1 + side * r * n1.1);
                let e2 = (p.0 + side * r * n2.0, p.1 + side * r * n2.1);
                let mut piece = vec![p, e1];
                // The edges meet `r / cos(half the turn)` out.
                if mitre && dot > -1.0 && (2.0 / (1.0 + dot)).sqrt() <= 10.0 {
                    let k = side * r / (1.0 + dot);
                    piece.push((p.0 + k * (n1.0 + n2.0), p.1 + k * (n1.1 + n2.1)));
                }
                piece.push(e2);
                shapes.push(Shape::Polygon(piece));
            }
        }
    }
    // A shape's part of the row at `cy`: from the leftmost to the
    // rightmost of its edges there, the shapes being convex.
    let run = |shape: &Shape, cy: f64| -> Option<(f64, f64)> {
        match shape {
            Shape::Disc((x, y)) => {
                let t = (cy - y) / if cy < *y { up } else { down };
                let h = 1.0 - t * t;
                (h >= 0.0 && rx > 0.0).then(|| (x - rx * h.sqrt(), x + rx * h.sqrt()))
            }
            Shape::Polygon(p) => {
                let mut out: Option<(f64, f64)> = None;
                for i in 0..p.len() {
                    let (a, b) = (p[i], p[(i + 1) % p.len()]);
                    if cy < a.1.min(b.1) || cy > a.1.max(b.1) {
                        continue;
                    }
                    let xs = if a.1 == b.1 {
                        [a.0, b.0]
                    } else {
                        let x = a.0 + (cy - a.1) * (b.0 - a.0) / (b.1 - a.1);
                        [x, x]
                    };
                    for x in xs {
                        out = Some(out.map_or((x, x), |(l, h)| (l.min(x), h.max(x))));
                    }
                }
                out
            }
        }
    };
    let extent = |shape: &Shape| match shape {
        Shape::Disc((_, y)) => (y - up, y + down),
        Shape::Polygon(p) => p
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(_, y)| {
                (lo.min(y), hi.max(y))
            }),
    };
    // Each shape's runs, on the rows it reaches alone. Rows past 16
    // bits' ends, which no device has, are left out.
    let row = |v: f64| v.clamp(-65536.0, 65536.0) as i32;
    let mut runs: Vec<(i32, i32, i32)> = Vec::new();
    // A pixel is at its whole coordinates, and a shape covers it from
    // its top or left edge up to and not including its bottom or right
    // one: a pen 1 wide covers one row, as on Windows 98 SE ("WidenPath
    // across, CreatePen 1 wide": 60 pixels), and one 9 wide four rows
    // above the line and four below ("CreatePen 9 wide": 16 to 24).
    for shape in &shapes {
        let (top, bottom) = extent(shape);
        for y in row(top.ceil())..row(bottom.ceil()) {
            let Some((lo, hi)) = run(shape, y as f64) else {
                continue;
            };
            let (x0, x1) = (row(lo.ceil()), row(hi.ceil()));
            if x0 < x1 {
                runs.push((y, x0, x1));
            }
        }
    }
    runs.sort_unstable();
    let mut spans: Vec<(i32, i32, i32)> = Vec::new();
    for (y, x0, x1) in runs {
        match spans.last_mut() {
            Some((sy, _, end)) if *sy == y && x0 <= *end => *end = (*end).max(x1),
            _ => spans.push((y, x0, x1)),
        }
    }
    let mut path = Vec::new();
    for figure in Region::from_spans(&spans).outlines() {
        let last = figure.len() - 1;
        path.extend(figure.iter().enumerate().map(|(i, &(x, y))| match i {
            0 => (x, y, PT_MOVETO),
            _ if i == last => (x, y, PT_LINETO | PT_CLOSEFIGURE),
            _ => (x, y, PT_LINETO),
        }));
    }
    dc::with(cpu, hdc, |d| d.path = path);
    Some(TRUE)
}

/// The region of the DC's path, in device coordinates.
fn path_region(cpu: &mut Cpu, hdc: u32) -> Option<Region> {
    let dc = gdi(cpu).dc(hdc)?.clone();
    let path = take_path(cpu, hdc)?;
    let figures: Vec<Vec<(i32, i32)>> = path_polygons(&path).into_iter().map(|p| p.0).collect();
    Some(polygon_region(&figures, dc.attrs.poly_fill == dc::WINDING))
}

/// PathToRegion(hdc): a new region of the path.
pub fn path_to_region(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(region) = path_region(cpu, args[0]) else {
        return Some(0);
    };
    Some(super::add(cpu, super::Kind::Region { region }))
}

/// SelectClipPath(hdc, mode).
pub fn select_clip_path(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(region) = path_region(cpu, args[0]) else {
        return Some(FALSE);
    };
    let r = dc::select_clip(cpu, args[0], Some(region), args[1]);
    Some((r != 0) as u32)
}

/// GetPath(hdc, points, kinds, size): the path's points in logical
/// units; with a size of 0, how many there are.
pub fn get_path(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, points, kinds, size) = (args[0], args[1], args[2], args[3] as i32);
    let Some(dc) = dc_of(cpu, hdc) else {
        return Some(-1i32 as u32);
    };
    // Without a closed path, error 87 on Windows 98 SE, the path open
    // or not there (fixtures/probe-enh-metafile, "GetPath with").
    if dc.path_state != PATH_CLOSED {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(-1i32 as u32);
    }
    let n = dc.path.len() as i32;
    if size == 0 {
        return Some(n as u32);
    }
    if size < n {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(-1i32 as u32);
    }
    for (i, &(x, y, kind)) in dc.path.iter().enumerate() {
        let (lx, ly) = dc.to_logical(x, y);
        write_words(cpu, points + 8 * i as u32, &[lx as u32, ly as u32]);
        cpu.bus.guest_write_8(kinds + i as u32, kind);
    }
    Some(n as u32)
}

/// Draw on the DC `hdc` without its mapping: fill the device rectangle
/// `r` with the brush `brush`, for USER's painting.
pub fn fill_device_rect(cpu: &mut Cpu, hdc: u32, r: Rect, brush: u32) -> bool {
    fill_region(cpu, hdc, &Region::from_rect(r), brush, dc::R2_COPYPEN)
}

/// Invert the device rectangle `r` of `hdc`.
pub fn invert_device_rect(cpu: &mut Cpu, hdc: u32, r: Rect) {
    let black = super::handle(super::BLACK_BRUSH as usize);
    fill_region(cpu, hdc, &Region::from_rect(r), black, 6);
}

/// Invert every second pixel of the device rectangle `r`, as a grey caret
/// does, by their place in the DC: the white ones of the 50% pattern a
/// scroll bar's shaft has (fixtures/probe-scrollbar-caret).
pub fn grey_device_rect(cpu: &mut Cpu, hdc: u32, r: Rect) {
    let Some(mut c) = Canvas::open(cpu, hdc, r) else {
        return;
    };
    let mask = c.surface.value_mask();
    for y in r.top..r.bottom {
        for x in r.left..r.right {
            if (x + y) & 1 != 0 {
                c.plot(x + c.origin.0, y + c.origin.1, mask, 7);
            }
        }
    }
    c.close(cpu);
}

/// Draw the device rectangle `r`'s dotted outline by XOR, as
/// DrawFocusRect does.
pub fn focus_device_rect(cpu: &mut Cpu, hdc: u32, r: Rect) {
    let Some(mut c) = Canvas::open(cpu, hdc, r) else {
        return;
    };
    let s = r.offset(c.origin.0, c.origin.1);
    let mask = c.surface.value_mask();
    let on = |i: i32| i % 2 == 0;
    for x in s.left..s.right {
        if on(x - s.left) {
            c.plot(x, s.top, mask, 7);
            if s.bottom - 1 > s.top {
                c.plot(x, s.bottom - 1, mask, 7);
            }
        }
    }
    for y in s.top + 1..s.bottom - 1 {
        if on(y - s.top) {
            c.plot(s.left, y, mask, 7);
            if s.right - 1 > s.left {
                c.plot(s.right - 1, y, mask, 7);
            }
        }
    }
    c.close(cpu);
}

/// Draw the device line from `a` to `b` (without its last point) in
/// `color` (a COLORREF) on `hdc`, for USER's frames.
pub fn device_line(cpu: &mut Cpu, hdc: u32, a: (i32, i32), b: (i32, i32), color: u32) {
    let bounds = Rect::new(
        a.0.min(b.0),
        a.1.min(b.1),
        a.0.max(b.0) + 1,
        a.1.max(b.1) + 1,
    );
    let Some(mut c) = Canvas::open_to_put(cpu, hdc, bounds) else {
        return;
    };
    let dc = c.dc.clone();
    let v = value_drawn(cpu, &dc, &c.surface, color);
    let (ox, oy) = c.origin;
    for (x, y) in line_points(a.0, a.1, b.0, b.1) {
        c.plot(x + ox, y + oy, v, dc::R2_COPYPEN);
    }
    c.close(cpu);
}

/// NFL Football's sprites as it draws a play: 200 sprites of 32x20,
/// each a mask blitted with SRCAND and then the sprite with SRCPAINT,
/// from bitmaps compatible with a screen of 256 colors into one of
/// 640x320. For the instruction-count benchmark of the blits
/// (`benches/icount.rs`).
#[doc(hidden)]
pub struct SpriteBlitBench {
    cpu: Box<Cpu>,
    field: u32,
    mask: u32,
    sprite: u32,
}

/// A `SpriteBlitBench` on a desktop of 256 colors on a Voodoo3, its
/// machine's folder `root`: the field white, the mask black in its
/// left half and white in its right, the sprite gray in its left half
/// and black in its right.
#[doc(hidden)]
pub fn sprite_blit_bench(root: std::path::PathBuf) -> SpriteBlitBench {
    use crate::win32::user32::paint;
    let mut cpu = Cpu::new(root);
    cpu.bus.win32.processes.push(Default::default());
    cpu.bus.win32.desktop_depth = crate::config::DesktopDepth::Palette;
    cpu.bus
        .configure_voodoo(Some(crate::voodoo::Board::Voodoo3));
    paint::ensure_desktop(&mut cpu);
    let screen = paint::get_dc(&mut cpu, &[0]).expect("the screen's DC");
    let mut dc_of = |w: u32, h: u32| {
        let bitmap = super::bitmap::create_compatible_bitmap(&mut cpu, &[screen, w, h]);
        let dc = dc::create_compatible_dc(&mut cpu, &[screen]).expect("a memory DC");
        dc::select_object(&mut cpu, &[dc, bitmap.expect("a bitmap")]);
        dc
    };
    let (field, mask, sprite) = (dc_of(640, 320), dc_of(32, 20), dc_of(32, 20));
    const BLACKNESS: u32 = 0x0000_0042;
    const WHITENESS: u32 = 0x00FF_0062;
    const PATCOPY: u32 = 0x00F0_0021;
    pat_blt(&mut cpu, &[field, 0, 0, 640, 320, WHITENESS]);
    pat_blt(&mut cpu, &[mask, 0, 0, 16, 20, BLACKNESS]);
    pat_blt(&mut cpu, &[mask, 16, 0, 16, 20, WHITENESS]);
    let gray = super::get_stock_object(&mut cpu, &[2]).expect("GRAY_BRUSH");
    dc::select_object(&mut cpu, &[sprite, gray]);
    pat_blt(&mut cpu, &[sprite, 0, 0, 16, 20, PATCOPY]);
    pat_blt(&mut cpu, &[sprite, 16, 0, 16, 20, BLACKNESS]);
    SpriteBlitBench {
        cpu,
        field,
        mask,
        sprite,
    }
}

/// Draw the 200 sprites, each pair of blits at its own place on the
/// field. Gives how many blits succeeded.
#[doc(hidden)]
pub fn sprite_blit_bench_run(b: &mut SpriteBlitBench) -> u32 {
    const SRCAND: u32 = 0x0088_00C6;
    const SRCPAINT: u32 = 0x00EE_0086;
    let mut done = 0;
    for i in 0..200u32 {
        let (x, y) = (i * 37 % 608, i * 53 % 300);
        for (src, rop) in [(b.mask, SRCAND), (b.sprite, SRCPAINT)] {
            let args = [b.field, x, y, 32, 20, src, 0, 0, rop];
            done += (bit_blt(&mut b.cpu, &args) == Some(1)) as u32;
        }
    }
    done
}

/// A film's picture and the desktop it is drawn on, for the benchmark of a
/// film shown full screen.
#[doc(hidden)]
pub struct FilmBlitBench {
    cpu: Box<Cpu>,
    screen: u32,
    picture: Vec<u8>,
}

/// A `FilmBlitBench` with a picture of 320 by 240 pixels of 24 bits, on a
/// desktop of 640 by 480 with 16 bits, its machine's folder `root`.
#[doc(hidden)]
pub fn film_blit_bench(root: std::path::PathBuf) -> FilmBlitBench {
    use crate::win32::user32::paint;
    let mut cpu = Cpu::new(root);
    cpu.bus.win32.processes.push(Default::default());
    cpu.bus.win32.desktop_depth = crate::config::DesktopDepth::HighColor;
    cpu.bus
        .configure_voodoo(Some(crate::voodoo::Board::Voodoo3));
    paint::ensure_desktop(&mut cpu);
    let screen = paint::get_dc(&mut cpu, &[0]).expect("the screen's DC");
    FilmBlitBench {
        cpu,
        screen,
        picture: (0..320 * 240 * 3u32).map(|i| ((i * 7) >> 3) as u8).collect(),
    }
}

/// Draw the picture over the whole desktop, as the MCI drivers draw a
/// film's. Gives whether it was drawn.
#[doc(hidden)]
pub fn film_blit_bench_run(b: &mut FilmBlitBench) -> bool {
    let mut surface = Surface::memory(320, 240, 24, Vec::new(), default_masks(24));
    surface.data = b.picture.clone();
    let source = Source {
        surface,
        bk_color: 0xFF_FFFF,
        bk_through: None,
        origin: (0, 0),
        drawn: None,
    };
    let from = Some((source, (0, 0, 320, 240)));
    let to = (0, 0, 640, 480);
    const SRCCOPY: u32 = 0x00CC_0020;
    blit_from(&mut b.cpu, b.screen, to, from, SRCCOPY)
}

#[cfg(test)]
mod sprite_blit_tests {
    use super::*;

    /// The sprites of the benchmark come out as SRCAND then SRCPAINT
    /// make them: where the mask is black the sprite's gray, where it is
    /// white the field's white, which the sprite's black leaves.
    #[test]
    fn sprites_are_the_mask_and_then_the_sprite() {
        let mut b = sprite_blit_bench(std::path::PathBuf::from("."));
        assert_eq!(sprite_blit_bench_run(&mut b), 400);
        // The first sprite is at (0, 0), the second at (37, 53); no
        // later one covers these points of theirs.
        for (x, y, want) in [
            (0, 0, 0x80_8080),
            (15, 19, 0x80_8080),
            (16, 0, 0xFF_FFFF),
            (31, 0, 0xFF_FFFF),
            (37 + 3, 53 + 19, 0x80_8080),
            (37 + 20, 53 + 19, 0xFF_FFFF),
            // No sprite covers this one.
            (100, 300, 0xFF_FFFF),
        ] {
            let got = get_pixel(&mut b.cpu, &[b.field, x, y]);
            assert_eq!(got, Some(want), "({x}, {y})");
        }
    }
}

#[cfg(test)]
mod line_and_polygon_tests {
    use super::*;
    use crate::win32::gdi32::rgn;

    type Points = Vec<(i32, i32)>;

    /// The rows of 32 pixels a line of the log gives, the leftmost pixel
    /// the highest bit, or `before` where it says they are the same.
    fn rows(words: &[&str], before: &[u32]) -> Vec<u32> {
        if words == ["same"] {
            return before.to_vec();
        }
        let mut rows = Vec::new();
        for w in words {
            let (bits, n) = w.split_once('x').unwrap_or((w, "1"));
            let row = u32::from_str_radix(bits, 16).unwrap();
            rows.extend(std::iter::repeat_n(row, n.parse().unwrap()));
        }
        assert_eq!(rows.len(), 32);
        rows
    }

    fn plot(bits: &mut [u32], (x, y): (i32, i32)) {
        if (0..32).contains(&x) && (0..32).contains(&y) {
            bits[y as usize] |= 1 << (31 - x);
        }
    }

    /// Every fill, region and line of Windows 98 SE's log. Fills lay half
    /// a pixel up and left of their outlines, which left a gap in a
    /// filled arrow (Space Empires II's spin buttons), and a line's ties
    /// went the other way.
    #[test]
    fn lines_and_polygons_take_windows_98s_pixels() {
        let log = include_str!("../../../fixtures/probe-polygon-fill/results-win98se.txt");
        let (mut figures, mut before): (Vec<Points>, _) = (Vec::new(), vec![0; 32]);
        let mut seen = [0; 3];
        for line in log.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words[0] {
                "points" | "two" => {
                    let points: Points = words[1..]
                        .iter()
                        .map(|p| {
                            let (x, y) = p.split_once(',').unwrap();
                            (x.parse().unwrap(), y.parse().unwrap())
                        })
                        .collect();
                    let size = if words[0] == "two" { 3 } else { points.len() };
                    figures = points.chunks(size).map(<[_]>::to_vec).collect();
                    before = vec![0; 32];
                }
                "fill" | "region" => {
                    let want = rows(&words[2..], &before);
                    let mut got = vec![0; 32];
                    for (y, x0, x1) in polygon_spans(&figures, words[1] == "2") {
                        (x0.max(0)..x1.min(32)).for_each(|x| plot(&mut got, (x, y)));
                    }
                    assert_eq!(got, want, "{} {} of {figures:?}", words[0], words[1]);
                    before = want;
                    seen[0] += 1;
                }
                "outline" | "LineTo" | "LineDDA" => {
                    let want = rows(&words[1..], &before);
                    let mut got = vec![0; 32];
                    let f = &figures[0];
                    for (i, a) in f.iter().enumerate() {
                        let b = f[(i + 1) % f.len()];
                        line_points(a.0, a.1, b.0, b.1).for_each(|p| plot(&mut got, p));
                    }
                    assert_eq!(got, want, "{} of {figures:?}", words[0]);
                    before = want;
                    seen[1] += 1;
                }
                "done" => seen[2] += 1,
                _ => panic!("{line}"),
            }
        }
        assert_eq!(seen, [82 * 4 + 6 * 2, 82 * 3, 1]);
    }

    /// The curves of the second log: ellipses and rounded rectangles have
    /// Windows' pixels, but for one a quarter in two of them, and arcs,
    /// pies and chords are off by a pixel or two at their ends.
    #[test]
    fn curves_take_windows_98s_pixels() {
        let log = include_str!("../../../fixtures/probe-polygon-fill/results-curves-win98se.txt");
        let (mut shape, mut n) = ("", Vec::new());
        let (mut points, mut before): (Points, _) = (Vec::new(), vec![0; 32]);
        let mut seen = 0;
        let mut wrong_ends = 0;
        for line in log.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            if let "ellipse" | "roundrect" | "pie" | "chord" | "arc" = words[0] {
                shape = words[0];
                n = words[1..]
                    .iter()
                    .map(|v| v.parse::<i32>().unwrap())
                    .collect();
                let r = Rect::new(1, 1, 1 + n[0], 1 + n[1]);
                let ends = || [(n[2], n[3]), (n[4], n[5])];
                points = match shape {
                    "ellipse" if n[0] == 1 || n[1] == 1 => Vec::new(),
                    "ellipse" => oval_points(&r, n[0], n[1]).unwrap(),
                    "roundrect" => round_rect_points(&r, n[2], n[3]).unwrap(),
                    _ => arc_pixels(&r, ends()).unwrap(),
                };
                if shape == "pie" && !points.is_empty() {
                    points.push(pie_center(&r));
                }
                before = vec![0; 32];
                continue;
            }
            if words[0] == "done" {
                continue;
            }
            let want = rows(&words[1..], &before);
            let mut got = vec![0; 32];
            if words[0] == "region" {
                let r = Rect::new(1, 1, 1 + n[0], 1 + n[1]);
                let region = match shape {
                    "ellipse" => rgn::elliptic_region(r),
                    _ => rgn::round_rect_region(r, n[2], n[3]),
                };
                let region = region.unwrap();
                for (x, y) in (0..32 * 32).map(|i| (i % 32, i / 32)) {
                    if region.contains(x, y) {
                        plot(&mut got, (x, y));
                    }
                }
            } else if words[0] == "outline" {
                let closed = if shape == "arc" { None } else { points.first() };
                let ends = points.iter().skip(1).chain(closed);
                for (a, b) in points.iter().zip(ends) {
                    line_points(a.0, a.1, b.0, b.1).for_each(|p| plot(&mut got, p));
                }
            } else {
                for (y, x0, x1) in polygon_spans(std::slice::from_ref(&points), false) {
                    (x0..x1).for_each(|x| plot(&mut got, (x, y)));
                }
            }
            let wrong: u32 = got
                .iter()
                .zip(&want)
                .map(|(a, b)| (a ^ b).count_ones())
                .sum();
            match (shape, &n[..]) {
                ("ellipse", [11, 16] | [16, 11]) => assert!(wrong <= 12, "{n:?}: {wrong}"),
                ("ellipse" | "roundrect", _) => {
                    assert_eq!(got, want, "{shape} {n:?}, {}", words[0]);
                }
                _ => wrong_ends += wrong,
            }
            before = want;
            seen += 1;
        }
        assert_eq!(seen, 180 * 2 + 169 + 40 * 3 + 24 * 5);
        assert!(wrong_ends <= 420, "{wrong_ends}");
    }

    /// Thin and nearly whole arcs of ellipses up to 200 pixels wide, whose
    /// ends can fall on one pixel: a thin one was drawn as the whole
    /// ellipse. Then rounded rectangles and their regions, with corners of
    /// 0 and sides of 1.
    #[test]
    fn slices_and_corners_take_windows_98s_pixels() {
        use std::collections::HashSet;
        let log = include_str!("../../../fixtures/probe-polygon-fill/results-slices-win98se.txt");
        let outline = |points: &[(i32, i32)], closed: bool| -> HashSet<(i32, i32)> {
            let first = points.first().filter(|_| closed);
            let lines = points.iter().zip(points.iter().skip(1).chain(first));
            let pixels = lines.flat_map(|(a, b)| line_points(a.0, a.1, b.0, b.1));
            pixels.collect()
        };
        let inside = |points: Points| -> HashSet<(i32, i32)> {
            let spans = polygon_spans(&[points], false).into_iter();
            let pixels = spans.flat_map(|(y, x0, x1)| (x0..x1).map(move |x| (x, y)));
            pixels.collect()
        };
        let pixels = |words: &[&str]| -> HashSet<(i32, i32)> {
            let pairs = words.iter().filter_map(|p| p.split_once(','));
            let points = pairs.map(|(x, y)| (x.parse().unwrap(), y.parse().unwrap()));
            points.collect()
        };
        let (mut shape, mut n, mut arcs, mut corners) = ("", Vec::new(), 0, 0);
        let mut slices = 0;
        for line in log.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            if let "roundrect" | "pie" | "chord" | "arc" = words[0] {
                shape = words[0];
                let numbers = words[1..].iter().map(|v| v.parse::<i32>().unwrap());
                n = numbers.collect();
                continue;
            }
            // Arcs drawn "clockwise" follow, which are as the others.
            if let "clockwise" | "Polyline" | "done" = words[0] {
                continue;
            }
            let r = || Rect::new(1, 1, 1 + n[0], 1 + n[1]);
            match (shape, words[0]) {
                // One of a 2 by 20 ellipse draws nothing on Windows.
                ("arc", "outline") if n[0] != 2 => {
                    let points = arc_pixels(&r(), [(n[2], n[3]), (n[4], n[5])]).unwrap();
                    let mut want = pixels(&words[2..]);
                    if words.get(2) == Some(&"without") {
                        let whole = outline(&oval_points(&r(), n[0], n[1]).unwrap(), true);
                        want = &whole - &want;
                    }
                    assert_eq!(Ok(want.len()), words[1].parse(), "{n:?}");
                    let wrong = (&outline(&points, false) ^ &want).len();
                    assert!(wrong <= 2, "{n:?}: {wrong}");
                    arcs += 1;
                }
                // A side moves with its end, so a pixel there is more in
                // the shape.
                ("pie" | "chord", _) if n[0] != 2 => {
                    let ends = [(n[2], n[3]), (n[4], n[5])];
                    let mut points = arc_pixels(&r(), ends).unwrap();
                    if shape == "pie" && !points.is_empty() {
                        points.push(pie_center(&r()));
                    }
                    let got = match words[0] {
                        "outline" => outline(&points, true).len(),
                        _ => inside(points).len(),
                    };
                    let most = if shape == "pie" { 60 } else { 15 };
                    let wrong = got.abs_diff(words[1].parse().unwrap());
                    assert!(wrong <= most, "{shape} {n:?} {}: {wrong}", words[0]);
                    slices += 1;
                }
                // A negative corner's region is a shape of its own.
                ("roundrect", _) if words[0] != "region" && words[0] != "no" || n[2] >= 0 => {
                    let points = round_rect_points(&r(), n[2], n[3]).unwrap();
                    let region = rgn::round_rect_region(r(), n[2], n[3]);
                    let got = match words[0] {
                        "outline" => outline(&points, true),
                        "fill" => inside(points),
                        _ => (0..32 * 32)
                            .map(|i| (i % 32, i / 32))
                            .filter(|&(x, y)| region.as_ref().is_some_and(|r| r.contains(x, y)))
                            .collect(),
                    };
                    let rounded = n[2] != 0 && n[3] != 0;
                    assert_eq!(region.is_none(), rounded && n[..2].contains(&1));
                    if words[0] == "no" {
                        assert!(region.is_none(), "{n:?}");
                        continue;
                    }
                    let want: usize = words[1].parse().unwrap();
                    assert_eq!(got.len(), want, "{n:?} {}", words[0]);
                    for at in pixels(&words[2..]) {
                        assert_eq!(got.contains(&at), words[2] != "without", "{n:?} {at:?}");
                    }
                    corners += 1;
                }
                _ => {}
            }
        }
        assert_eq!((arcs, slices), (42 + 12, 2 * 2 * 42));
        assert!(corners > 60, "{corners}");
    }

    /// Far points don't overflow: from one end of 32 bits to the other,
    /// the middle rows of a triangle are where they should be.
    #[test]
    fn edges_of_32_bit_points_dont_overflow() {
        let (lo, hi) = (i64::from(i32::MIN), i64::from(i32::MAX));
        let half = (hi - lo) / 2;
        assert_eq!(edge_x(i32::MIN, hi - lo, hi - lo, half), lo + half);
        assert_eq!(edge_x(i32::MAX, lo - hi, hi - lo, half), hi - half);
    }
}
