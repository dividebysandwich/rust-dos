//! HTML layout engine, image decoder (JPEG/GIF/PNG), and GDI painter
//! for the built-in WebBrowser control.

use super::html::{Document, Element, Node, parse_color, rgb};
use crate::cpu::Cpu;
use crate::win32::gdi32::{self, Rect, surface::Surface};
use crate::win32::nls::{self, CodePage};
use crate::win32::user32::paint;
use std::collections::HashMap;

/// A decoded image stored as top-down RGBA8888.
#[derive(Clone, Debug)]
pub struct DecodedImage {
    pub width: i32,
    pub height: i32,
    pub rgba: Vec<u8>,
}

/// Font key for layout and painting.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FontSpec {
    pub face: String,
    pub px: i32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub charset: u8,
}

crate::state_fields!(FontSpec {
    face,
    px,
    bold,
    italic,
    underline,
    charset
});

impl Default for FontSpec {
    fn default() -> Self {
        Self {
            face: "Times New Roman".to_string(),
            px: 16,
            bold: false,
            italic: false,
            underline: false,
            charset: nls::ANSI_CHARSET,
        }
    }
}

/// A painted primitive produced by layout.
#[derive(Clone, Debug)]
pub enum DrawItem {
    FillRect {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        color: u32,
    },
    TileImage {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: String,
    },
    Image {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: String,
    },
    Text {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        text: String,
        font: FontSpec,
        color: u32,
    },
}

/// A clickable link region in document coordinates.
#[derive(Clone, Debug)]
pub struct LinkBox {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub href: String,
    pub target: String,
    pub source_frame: String,
}

/// The laid-out document ready for painting and hit-testing.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
    pub items: Vec<DrawItem>,
    pub links: Vec<LinkBox>,
    pub anchors: Vec<(String, i32)>,
}

impl Layout {
    pub fn link_at(&self, x: i32, y: i32) -> Option<&LinkBox> {
        self.links
            .iter()
            .rev()
            .find(|l| x >= l.x && x < l.x + l.w && y >= l.y && y < l.y + l.h)
    }

    pub fn anchor_y(&self, name: &str) -> Option<i32> {
        self.anchors
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, y)| *y)
    }
}

/// Decode a JPEG, GIF, or PNG image into RGBA8888.
pub fn decode_image(bytes: &[u8]) -> Option<DecodedImage> {
    if bytes.len() < 6 {
        return None;
    }
    // JPEG
    if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut dec = jpeg_decoder::Decoder::new(bytes);
        // The header gives the size, so a small file can't make the decoder
        // take gigabytes.
        dec.read_info().ok()?;
        let info = dec.info()?;
        let w = info.width as i32;
        let h = info.height as i32;
        let cap = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
        if w <= 0 || h <= 0 || cap > 64 * 1024 * 1024 {
            return None;
        }
        let pixels = dec.decode().ok()?;
        let mut rgba = Vec::with_capacity(cap);
        match info.pixel_format {
            jpeg_decoder::PixelFormat::RGB24 => {
                for px in pixels.as_chunks::<3>().0 {
                    rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
            jpeg_decoder::PixelFormat::L8 => {
                for &g in &pixels {
                    rgba.extend_from_slice(&[g, g, g, 255]);
                }
            }
            jpeg_decoder::PixelFormat::CMYK32 => {
                for px in pixels.as_chunks::<4>().0 {
                    let (c, m, y, k) = (px[0] as u32, px[1] as u32, px[2] as u32, px[3] as u32);
                    let r = ((c * k) / 255) as u8;
                    let g = ((m * k) / 255) as u8;
                    let b = ((y * k) / 255) as u8;
                    rgba.extend_from_slice(&[r, g, b, 255]);
                }
            }
            _ => return None,
        }
        return Some(DecodedImage {
            width: w,
            height: h,
            rgba,
        });
    }
    // GIF
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        let mut opts = gif::DecodeOptions::new();
        opts.set_color_output(gif::ColorOutput::RGBA);
        let mut dec = opts.read_info(bytes).ok()?;
        let canvas_w = dec.width() as i32;
        let canvas_h = dec.height() as i32;
        let cap = (canvas_w as usize)
            .checked_mul(canvas_h as usize)?
            .checked_mul(4)?;
        if canvas_w <= 0 || canvas_h <= 0 || cap > 64 * 1024 * 1024 {
            return None;
        }
        let frame = dec.read_next_frame().ok()??;
        let mut rgba = vec![0u8; cap];
        let fw = frame.width as i32;
        let fh = frame.height as i32;
        let fl = frame.left as i32;
        let ft = frame.top as i32;
        for row in 0..fh {
            let dy = ft + row;
            if dy < 0 || dy >= canvas_h {
                continue;
            }
            for col in 0..fw {
                let dx = fl + col;
                if dx < 0 || dx >= canvas_w {
                    continue;
                }
                let si = (row as usize)
                    .checked_mul(fw as usize)
                    .and_then(|v| v.checked_add(col as usize))
                    .and_then(|v| v.checked_mul(4));
                let di = (dy as usize)
                    .checked_mul(canvas_w as usize)
                    .and_then(|v| v.checked_add(dx as usize))
                    .and_then(|v| v.checked_mul(4));
                if let (Some(si), Some(di)) = (si, di)
                    && si + 4 <= frame.buffer.len()
                    && di + 4 <= rgba.len()
                {
                    rgba[di..di + 4].copy_from_slice(&frame.buffer[si..si + 4]);
                }
            }
        }
        return Some(DecodedImage {
            width: canvas_w,
            height: canvas_h,
            rgba,
        });
    }
    // PNG
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = dec.read_info().ok()?;
        let out_size = reader.output_buffer_size()?;
        if out_size > 64 * 1024 * 1024 {
            return None;
        }
        let mut buf = vec![0u8; out_size];
        let info = reader.next_frame(&mut buf).ok()?;
        let w = info.width as i32;
        let h = info.height as i32;
        let cap = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
        if w <= 0 || h <= 0 || cap > 64 * 1024 * 1024 {
            return None;
        }
        let raw = &buf[..info.buffer_size()];
        let mut rgba = Vec::with_capacity(cap);
        match info.color_type {
            png::ColorType::Rgba => rgba.extend_from_slice(raw),
            png::ColorType::Rgb => {
                for px in raw.as_chunks::<3>().0 {
                    rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
            png::ColorType::GrayscaleAlpha => {
                for px in raw.as_chunks::<2>().0 {
                    rgba.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
            }
            png::ColorType::Grayscale => {
                for &g in raw {
                    rgba.extend_from_slice(&[g, g, g, 255]);
                }
            }
            _ => return None,
        }
        return Some(DecodedImage {
            width: w,
            height: h,
            rgba,
        });
    }
    None
}

/// Convert an HTML `<font size="1..7">` attribute to pixel height at 96 DPI.
fn html_font_px(size_attr: &str, current_px: i32) -> i32 {
    let t = size_attr.trim();
    let idx = if let Some(rest) = t.strip_prefix('+') {
        let delta = rest.parse::<i32>().unwrap_or(0);
        (px_to_size_idx(current_px) + delta).clamp(1, 7)
    } else if let Some(rest) = t.strip_prefix('-') {
        let delta = rest.parse::<i32>().unwrap_or(0);
        (px_to_size_idx(current_px) - delta).clamp(1, 7)
    } else {
        t.parse::<i32>().unwrap_or(3).clamp(1, 7)
    };
    match idx {
        1 => 10,
        2 => 13,
        3 => 16,
        4 => 18,
        5 => 24,
        6 => 32,
        _ => 48,
    }
}

fn px_to_size_idx(px: i32) -> i32 {
    match px {
        ..=11 => 1,
        12..=14 => 2,
        15..=17 => 3,
        18..=21 => 4,
        22..=28 => 5,
        29..=40 => 6,
        _ => 7,
    }
}

fn map_face(face_list: &str) -> String {
    let first = face_list.split(',').next().unwrap_or("").trim();
    match first.to_ascii_lowercase().as_str() {
        "helvetica" | "geneva" | "swiss" | "sunsans-regular" | "sans-serif" => "Arial".to_string(),
        "verdana" => "Verdana".to_string(),
        "arial" => "Arial".to_string(),
        "times" | "serif" => "Times New Roman".to_string(),
        "courier" | "monospace" => "Courier New".to_string(),
        "" => "Times New Roman".to_string(),
        _ => first.to_string(),
    }
}

/// Create or reuse a GDI font handle for `spec`.
pub fn gdi_font(cpu: &mut Cpu, cache: &mut HashMap<FontSpec, u32>, spec: &FontSpec) -> u32 {
    if let Some(&h) = cache.get(spec) {
        return h;
    }
    let family = match spec.face.to_ascii_lowercase().as_str() {
        "courier new" | "courier" => 0x30,
        "arial" | "verdana" | "tahoma" | "ms sans serif" => 0x20,
        _ => 0x10,
    };
    let weight = if spec.bold { 700 } else { 400 };
    let mut log =
        gdi32::font::logfont(-spec.px.max(6), 0, weight, spec.charset, family, &spec.face);
    log[20] = spec.italic as u8;
    log[21] = spec.underline as u8;
    let h = gdi32::add(
        cpu,
        gdi32::Kind::Font {
            font: gdi32::Font { log },
        },
    );
    cache.insert(spec.clone(), h);
    h
}

/// Encode UTF-8 text to bytes in `code_page` for GDI ANSI text functions.
fn encode_for_code_page(s: &str, code_page: u32) -> Vec<u8> {
    let cp = CodePage::by_number(code_page).unwrap_or(CodePage::WESTERN);
    let units: Vec<u16> = s.encode_utf16().collect();
    cp.encode(&units)
}

pub fn measure_text(
    cpu: &mut Cpu,
    hdc: u32,
    cache: &mut HashMap<FontSpec, u32>,
    spec: &FontSpec,
    text: &str,
    code_page: u32,
) -> (i32, i32) {
    if text.is_empty() {
        return (0, spec.px + 3);
    }
    let bytes = encode_for_code_page(text, code_page);
    let f = gdi_font(cpu, cache, spec);
    let old = gdi32::dc::select_object(cpu, &[hdc, f]).unwrap_or(0);
    let ext =
        gdi32::font::text_extent(cpu, hdc, &bytes).unwrap_or((bytes.len() as i32 * 7, spec.px));
    if old != 0 {
        gdi32::dc::select_object(cpu, &[hdc, old]);
    }
    (ext.0.max(0), ext.1.max(spec.px + 2))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VAlign {
    Top,
    Middle,
    Bottom,
}

/// How far a list's items are from its left edge.
const LIST_INDENT: i32 = 24;

/// How far a quote is from both edges, and a definition from the left one.
const QUOTE_INDENT: i32 = 32;

/// The space between a picture or table at the side and the text beside it.
const FLOAT_GAP: i32 = 4;

/// `style` as the element `el` changes it for what it holds.
fn child_style(el: &Element, style: &Style) -> Style {
    let mut child = style.clone();
    match el.tag.as_str() {
        "p" | "div" => {
            if let Some(a) = el.attr("align") {
                child.align = parse_halign(a, child.align);
            }
        }
        "center" => child.align = HAlign::Center,
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            child.font.bold = true;
            child.font.px = match el.tag.as_str() {
                "h1" => 28,
                "h2" => 22,
                "h3" => 18,
                "h4" => 16,
                "h5" => 13,
                _ => 11,
            };
        }
        "b" | "strong" => child.font.bold = true,
        "i" | "em" => child.font.italic = true,
        "u" => child.font.underline = true,
        "font" => {
            if let Some(face) = el.attr("face") {
                child.font.face = map_face(face);
            }
            if let Some(sz) = el.attr("size") {
                child.font.px = html_font_px(sz, child.font.px);
            }
            if let Some(c) = el.attr("color").and_then(parse_color) {
                child.color = c;
            }
        }
        "a" => {
            if let Some(href) = el.attr("href") {
                let target = el.attr("target").unwrap_or("").to_string();
                child.link = Some((href.to_string(), target));
                child.color = style.link_color;
                child.font.underline |= style.link_underline;
            }
        }
        "pre" => {
            child.font.face = "Courier New".to_string();
            child.pre = true;
        }
        _ => {}
    }
    child
}

/// The style that the cell `cell` of a table in `style` starts with.
fn style_in_cell(cell: &Element, style: &Style) -> Style {
    let mut inner = style.clone();
    inner.pre = false;
    inner.align = cell
        .attr("align")
        .map_or(HAlign::Left, |a| parse_halign(a, HAlign::Left));
    inner.font.bold |= cell.tag == "th";
    inner
}

/// The side of the line that a picture stands at, text flowing beside it.
fn float_side(img: &Element) -> Option<HAlign> {
    let align = img.attr("align")?;
    match parse_halign(align, HAlign::Center) {
        HAlign::Center => None,
        side => Some(side),
    }
}

/// The widths that what a cell holds needs, as `measure_nodes` adds it up.
#[derive(Default)]
struct CellWidth {
    /// The widest piece that can't be broken.
    min: i32,
    /// The widest line, broken only where the page breaks it.
    pref: i32,
    /// The line so far, without the indent.
    line: i32,
    /// What lists and quotes take from the width.
    indent: i32,
    /// If a space comes before the next piece in the line.
    gap: bool,
    /// The column of the next character in a line of `<pre>`.
    pre_col: usize,
}

impl CellWidth {
    /// Add a piece to the line, with a space `space` wide where one is due.
    fn add(&mut self, w: i32, space: i32) {
        if self.gap && self.line > 0 {
            self.line = self.line.saturating_add(space);
        }
        self.gap = false;
        self.line = self.line.saturating_add(w);
        self.need(w, self.line);
    }

    fn need(&mut self, min: i32, pref: i32) {
        self.min = self.min.max(min.saturating_add(self.indent));
        self.pref = self.pref.max(pref.saturating_add(self.indent));
    }

    fn end_line(&mut self) {
        self.line = 0;
        self.gap = false;
        self.pre_col = 0;
    }
}

/// The text of `<pre>` with `\n` at each line's end.
fn pre_text(raw: &str) -> String {
    raw.replace("\r\n", "\n").replace('\r', "\n")
}

/// A piece of a line in `<pre>` as it is drawn: a tab takes the spaces up to
/// the next of the stops at every eighth column (HTML 4.01, 9.3.4). `col` is
/// the column where it starts, and then the one where it ends.
fn expand_tabs(line: &str, col: &mut usize) -> String {
    let mut out = String::with_capacity(line.len());
    for ch in line.chars() {
        if ch == '\t' {
            let spaces = 8 - *col % 8;
            out.extend(std::iter::repeat_n(' ', spaces));
            *col += spaces;
        } else {
            out.push(if ch == '\u{00A0}' { ' ' } else { ch });
            *col += 1;
        }
    }
    out
}

#[derive(Clone)]
struct Style {
    font: FontSpec,
    color: u32,
    align: HAlign,
    link: Option<(String, String)>,
    link_color: u32,
    link_underline: bool,
    /// In `<pre>`: spaces and line breaks count, and no line wraps.
    pre: bool,
}

#[derive(Clone)]
struct FloatBox {
    right: bool,
    width: i32,
    bottom: i32,
}

#[derive(Clone)]
enum LineAtom {
    Text {
        text: String,
        font: FontSpec,
        color: u32,
        w: i32,
        h: i32,
        link: Option<(String, String)>,
    },
    Image {
        src: String,
        w: i32,
        h: i32,
        absmiddle: bool,
        link: Option<(String, String)>,
    },
}

struct FlowBuilder<'a> {
    cpu: &'a mut Cpu,
    hdc: u32,
    fonts: &'a mut HashMap<FontSpec, u32>,
    images: &'a HashMap<String, DecodedImage>,
    code_page: u32,
    items: Vec<DrawItem>,
    links: Vec<LinkBox>,
    anchors: Vec<(String, i32)>,
    origin_x: i32,
    base_width: i32,
    y: i32,
    max_x: i32,
    floats: Vec<FloatBox>,
    line: Vec<LineAtom>,
    line_w: i32,
    line_h: i32,
    line_align: HAlign,
    pending_space: bool,
    list_stack: Vec<Option<usize>>,
    /// The column of the next character in a line of `<pre>`.
    pre_col: usize,
}

impl<'a> FlowBuilder<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        cpu: &'a mut Cpu,
        hdc: u32,
        fonts: &'a mut HashMap<FontSpec, u32>,
        images: &'a HashMap<String, DecodedImage>,
        code_page: u32,
        origin_x: i32,
        origin_y: i32,
        width: i32,
    ) -> Self {
        Self {
            cpu,
            hdc,
            fonts,
            images,
            code_page,
            items: Vec::new(),
            links: Vec::new(),
            anchors: Vec::new(),
            origin_x,
            base_width: width.max(1),
            y: origin_y,
            max_x: origin_x,
            floats: Vec::new(),
            line: Vec::new(),
            line_w: 0,
            line_h: 0,
            line_align: HAlign::Left,
            pending_space: false,
            list_stack: Vec::new(),
            pre_col: 0,
        }
    }

    fn bounds_at(&self, y: i32) -> (i32, i32) {
        let mut left = self.origin_x;
        let mut right = self.origin_x + self.base_width;
        for f in &self.floats {
            if y < f.bottom {
                if f.right {
                    right -= f.width + FLOAT_GAP;
                } else {
                    left += f.width + FLOAT_GAP;
                }
            }
        }
        (left, (right - left).max(32))
    }

    fn flush_line(&mut self, blank_height: Option<i32>) {
        self.pre_col = 0;
        if self.line.is_empty() {
            if let Some(bh) = blank_height {
                self.y += bh;
            }
            self.pending_space = false;
            return;
        }
        let (left, avail) = self.bounds_at(self.y);
        let lh = self.line_h.max(14);
        let start_x = match self.line_align {
            HAlign::Left => left,
            HAlign::Center => left + ((avail - self.line_w) / 2).max(0),
            HAlign::Right => left + (avail - self.line_w).max(0),
        };
        let mut cx = start_x;
        let atoms = std::mem::take(&mut self.line);
        for atom in atoms {
            match atom {
                LineAtom::Text {
                    text,
                    font,
                    color,
                    w,
                    h,
                    link,
                } => {
                    let ty = self.y + (lh - h).max(0);
                    self.items.push(DrawItem::Text {
                        x: cx,
                        y: ty,
                        w,
                        h,
                        text,
                        font,
                        color,
                    });
                    if let Some((href, target)) = link {
                        self.links.push(LinkBox {
                            x: cx,
                            y: ty,
                            w,
                            h,
                            href,
                            target,
                            source_frame: String::new(),
                        });
                    }
                    cx += w;
                }
                LineAtom::Image {
                    src,
                    w,
                    h,
                    absmiddle,
                    link,
                } => {
                    let iy = if absmiddle {
                        self.y + (lh - h) / 2
                    } else {
                        self.y + (lh - h).max(0)
                    };
                    self.items.push(DrawItem::Image {
                        x: cx,
                        y: iy,
                        w,
                        h,
                        src,
                    });
                    if let Some((href, target)) = link {
                        self.links.push(LinkBox {
                            x: cx,
                            y: iy,
                            w,
                            h,
                            href,
                            target,
                            source_frame: String::new(),
                        });
                    }
                    cx += w;
                }
            }
        }
        self.max_x = self.max_x.max(cx);
        self.y += lh;
        self.line_w = 0;
        self.line_h = 0;
        self.pending_space = false;
    }

    fn finish_height(&mut self) -> i32 {
        self.flush_line(None);
        let mut bottom = self.y;
        for f in &self.floats {
            bottom = bottom.max(f.bottom);
        }
        bottom
    }

    fn emit_nodes(&mut self, nodes: &[Node], style: &Style) {
        for node in nodes {
            match node {
                Node::Text(raw) => self.emit_text(raw, style),
                Node::Element(el) => self.emit_element(el, style),
            }
        }
    }

    fn emit_text(&mut self, raw: &str, style: &Style) {
        if style.pre {
            self.emit_pre_text(raw, style);
            return;
        }
        // Collapse ASCII whitespace while preserving `\u{00A0}` (nbsp) as a
        // visible space.
        let mut word = String::new();
        for ch in raw.chars() {
            if ch.is_ascii_whitespace() {
                if !word.is_empty() {
                    self.push_word(&word, style);
                    word.clear();
                }
                if !self.line.is_empty() {
                    self.pending_space = true;
                }
            } else if ch == '\u{00A0}' {
                word.push(' ');
            } else {
                word.push(ch);
            }
        }
        if !word.is_empty() {
            self.push_word(&word, style);
        }
    }

    fn push_word(&mut self, word: &str, style: &Style) {
        let font = style.font.clone();
        let color = style.color;

        let (_, avail) = self.bounds_at(self.y);
        let space_w = if self.pending_space && !self.line.is_empty() {
            measure_text(self.cpu, self.hdc, self.fonts, &font, " ", self.code_page).0
        } else {
            0
        };
        let (ww, wh) = measure_text(self.cpu, self.hdc, self.fonts, &font, word, self.code_page);

        if !self.line.is_empty() && self.line_w + space_w + ww > avail {
            self.flush_line(None);
        }
        if self.line.is_empty() {
            self.line_align = style.align;
        }
        let text = if self.pending_space && !self.line.is_empty() {
            self.pending_space = false;
            format!(" {word}")
        } else {
            self.pending_space = false;
            word.to_string()
        };
        let (tw, th) = if text.len() == word.len() {
            (ww, wh)
        } else {
            measure_text(self.cpu, self.hdc, self.fonts, &font, &text, self.code_page)
        };
        self.line.push(LineAtom::Text {
            text,
            font,
            color,
            w: tw,
            h: th,
            link: style.link.clone(),
        });
        self.line_w += tw;
        self.line_h = self.line_h.max(th);
    }

    /// Text in `<pre>`, where each space and line break counts and no line
    /// wraps.
    fn emit_pre_text(&mut self, raw: &str, style: &Style) {
        for (i, line) in pre_text(raw).split('\n').enumerate() {
            if i > 0 {
                self.flush_line(Some(style.font.px + 3));
            }
            let text = expand_tabs(line, &mut self.pre_col);
            if text.is_empty() {
                continue;
            }
            let (w, h) = measure_text(
                self.cpu,
                self.hdc,
                self.fonts,
                &style.font,
                &text,
                self.code_page,
            );
            if self.line.is_empty() {
                self.line_align = style.align;
            }
            self.line.push(LineAtom::Text {
                text,
                font: style.font.clone(),
                color: style.color,
                w,
                h,
                link: style.link.clone(),
            });
            self.line_w += w;
            self.line_h = self.line_h.max(h);
        }
    }

    fn emit_element(&mut self, el: &Element, style: &Style) {
        if let Some(id) = el.attr("id")
            && !id.is_empty()
        {
            self.anchors.push((id.to_string(), self.y));
        }
        match el.tag.as_str() {
            "br" => {
                let bh = style.font.px + 3;
                self.flush_line(Some(bh));
                if let Some(clear) = el.attr("clear") {
                    let c = clear.trim().to_ascii_lowercase();
                    for f in &self.floats {
                        let matches = match c.as_str() {
                            "left" => !f.right,
                            "right" => f.right,
                            "all" | "both" => true,
                            _ => false,
                        };
                        if matches && f.bottom > self.y {
                            self.y = f.bottom;
                        }
                    }
                }
            }
            "hr" => {
                self.flush_line(None);
                let (left, avail) = self.bounds_at(self.y);
                self.y += 4;
                self.items.push(DrawItem::FillRect {
                    x: left,
                    y: self.y,
                    w: avail,
                    h: 1,
                    color: rgb(128, 128, 128),
                });
                self.y += 5;
            }
            "p" => {
                self.flush_line(None);
                self.y += 6;
                self.emit_nodes(&el.children, &child_style(el, style));
                self.flush_line(None);
                self.y += 6;
            }
            "div" | "center" => {
                self.flush_line(None);
                self.emit_nodes(&el.children, &child_style(el, style));
                self.flush_line(None);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.flush_line(None);
                self.y += 6;
                self.emit_nodes(&el.children, &child_style(el, style));
                self.flush_line(None);
                self.y += 4;
            }
            "a" => {
                if let Some(name) = el.attr("name")
                    && !name.is_empty()
                {
                    self.anchors.push((name.to_string(), self.y));
                }
                self.emit_nodes(&el.children, &child_style(el, style));
            }
            "img" => {
                let src = el.attr("src").unwrap_or("").to_string();
                let (_, avail_now) = self.bounds_at(self.y);
                let (w, h) = self.image_size(el, parse_width(el.attr("width"), avail_now));
                if let Some(side) = float_side(el) {
                    let is_right = side == HAlign::Right;
                    let (left, avail) = self.bounds_at(self.y);
                    let ix = if is_right { left + avail - w } else { left };
                    self.items.push(DrawItem::Image {
                        x: ix,
                        y: self.y,
                        w,
                        h,
                        src,
                    });
                    if let Some((href, target)) = &style.link {
                        self.links.push(LinkBox {
                            x: ix,
                            y: self.y,
                            w,
                            h,
                            href: href.clone(),
                            target: target.clone(),
                            source_frame: String::new(),
                        });
                    }
                    self.floats.push(FloatBox {
                        right: is_right,
                        width: w,
                        bottom: self.y + h + 2,
                    });
                    return;
                }
                let (_, avail) = self.bounds_at(self.y);
                let space_w = if self.pending_space && !self.line.is_empty() {
                    measure_text(
                        self.cpu,
                        self.hdc,
                        self.fonts,
                        &style.font,
                        " ",
                        self.code_page,
                    )
                    .0
                } else {
                    0
                };
                let full = self.line_w + space_w + w > avail;
                if !self.line.is_empty() && full && !style.pre {
                    self.flush_line(None);
                }
                if self.line.is_empty() {
                    self.line_align = style.align;
                }
                if self.pending_space && !self.line.is_empty() {
                    let sw = space_w;
                    self.line.push(LineAtom::Text {
                        text: " ".to_string(),
                        font: style.font.clone(),
                        color: style.color,
                        w: sw,
                        h: style.font.px + 2,
                        link: style.link.clone(),
                    });
                    self.line_w += sw;
                }
                self.pending_space = false;
                let align_attr = el.attr("align").unwrap_or("").to_ascii_lowercase();
                let absmiddle = align_attr == "absmiddle" || align_attr == "middle";
                self.line.push(LineAtom::Image {
                    src,
                    w,
                    h,
                    absmiddle,
                    link: style.link.clone(),
                });
                self.line_w += w;
                self.line_h = self.line_h.max(h);
            }
            "pre" => {
                self.flush_line(None);
                self.y += 4;
                self.emit_nodes(&el.children, &child_style(el, style));
                self.flush_line(None);
                self.y += 4;
            }
            "blockquote" => {
                self.flush_line(None);
                self.y += 6;
                let prev_x = self.origin_x;
                let prev_w = self.base_width;
                self.origin_x += QUOTE_INDENT;
                self.base_width = (self.base_width - QUOTE_INDENT * 2).max(32);
                self.emit_nodes(&el.children, style);
                self.flush_line(None);
                self.origin_x = prev_x;
                self.base_width = prev_w;
                self.y += 6;
            }
            "dl" => {
                self.flush_line(None);
                self.y += 4;
                self.emit_nodes(&el.children, style);
                self.flush_line(None);
                self.y += 4;
            }
            "dt" => {
                self.flush_line(None);
                self.emit_nodes(&el.children, style);
                self.flush_line(None);
            }
            "dd" => {
                self.flush_line(None);
                let prev_x = self.origin_x;
                let prev_w = self.base_width;
                self.origin_x += QUOTE_INDENT;
                self.base_width = (self.base_width - QUOTE_INDENT).max(32);
                self.emit_nodes(&el.children, style);
                self.flush_line(None);
                self.origin_x = prev_x;
                self.base_width = prev_w;
            }
            "ul" | "ol" => {
                self.flush_line(None);
                self.y += 4;
                let prev_x = self.origin_x;
                let prev_w = self.base_width;
                self.origin_x += LIST_INDENT;
                self.base_width = (self.base_width - LIST_INDENT).max(32);
                self.list_stack
                    .push(if el.tag == "ol" { Some(1) } else { None });
                self.emit_nodes(&el.children, style);
                self.flush_line(None);
                self.list_stack.pop();
                self.origin_x = prev_x;
                self.base_width = prev_w;
                self.y += 4;
            }
            "li" => {
                self.flush_line(None);
                let marker = self.list_marker();
                self.push_word(&marker, style);
                self.emit_nodes(&el.children, style);
                self.flush_line(None);
            }
            "table" => self.emit_table(el, style),
            _ => self.emit_nodes(&el.children, &child_style(el, style)),
        }
    }

    /// The number or bullet of the next item of the innermost list.
    fn list_marker(&mut self) -> String {
        match self.list_stack.last_mut() {
            Some(Some(n)) => {
                let marker = format!("{n}. ");
                *n += 1;
                marker
            }
            _ => "\u{2022} ".to_string(),
        }
    }

    /// The size at which `<img>` is drawn, with its width attribute taken as
    /// `attr_w` pixels.
    fn image_size(&self, img: &Element, attr_w: Option<i32>) -> (i32, i32) {
        let src = img.attr("src").unwrap_or("").to_ascii_lowercase();
        let natural = self.images.get(&src);
        let attr_h = img.attr_i32("height").map(|v| v.clamp(1, 16_384));
        match (attr_w, attr_h, natural) {
            (Some(w), Some(h), _) => (w.max(1), h.max(1)),
            (Some(w), None, Some(nat)) if nat.width > 0 => {
                let scaled = (w as i64 * nat.height as i64) / nat.width as i64;
                (w.max(1), scaled.clamp(1, 16_384) as i32)
            }
            (None, Some(h), Some(nat)) if nat.height > 0 => {
                let scaled = (h as i64 * nat.width as i64) / nat.height as i64;
                (scaled.clamp(1, 16_384) as i32, h.max(1))
            }
            (Some(w), None, _) => (w.max(1), 16),
            (None, Some(h), _) => (16, h.max(1)),
            (None, None, Some(nat)) => (nat.width.max(1), nat.height.max(1)),
            (None, None, None) => (16, 16),
        }
    }

    fn text_width(&mut self, text: &str, font: &FontSpec) -> i32 {
        measure_text(self.cpu, self.hdc, self.fonts, font, text, self.code_page).0
    }

    /// The least and the wanted width of each column of `grid`, by what its
    /// cells hold. A cell over several columns widens them alike.
    fn measure_columns(&mut self, grid: &TableGrid, style: &Style) -> (Vec<i32>, Vec<i32>) {
        let mut min = vec![0i32; grid.num_cols];
        let mut pref = vec![0i32; grid.num_cols];
        let single = grid.cells.iter().filter(|c| c.colspan == 1);
        let spanning = grid.cells.iter().filter(|c| c.colspan > 1);
        for c in single.chain(spanning) {
            let (cell_min, cell_pref) = self.measure_cell(c.el, style);
            let around = grid.cellpadding * 2 - grid.cellspacing * (c.colspan as i32 - 1);
            let cols = c.col..c.col + c.colspan;
            spread_width(&mut min[cols.clone()], cell_min.saturating_add(around));
            spread_width(&mut pref[cols], cell_pref.saturating_add(around));
        }
        (min, pref)
    }

    /// The least and the wanted width of a table in a cell, as `emit_table`
    /// lays it out.
    fn measure_table(&mut self, table: &Element, style: &Style) -> (i32, i32) {
        let grid = TableGrid::new(table);
        if grid.num_cols == 0 {
            return (0, 0);
        }
        let (mut min, mut pref) = self.measure_columns(&grid, style);
        let mut fixed = vec![0i32; grid.num_cols];
        for c in grid.cells.iter().filter(|c| c.colspan == 1) {
            fixed[c.col] = fixed[c.col].max(fixed_width(c.el).unwrap_or(0));
        }
        let mut total = (grid.spacing_total(), grid.spacing_total());
        for ((min, pref), fixed) in min.iter_mut().zip(&mut pref).zip(fixed) {
            *min = (*min).max(fixed).max(8);
            *pref = if fixed > 0 { *min } else { (*pref).max(*min) };
            total.0 = total.0.saturating_add(*min);
            total.1 = total.1.saturating_add(*pref);
        }
        match fixed_width(table) {
            Some(w) => (w.max(total.0), w.max(total.0)),
            None => total,
        }
    }

    /// The least and the wanted width of what the cell `cell` of a table in
    /// `style` holds.
    fn measure_cell(&mut self, cell: &Element, style: &Style) -> (i32, i32) {
        // A cell starts its own lists.
        let lists = std::mem::take(&mut self.list_stack);
        let mut width = CellWidth::default();
        self.measure_nodes(&cell.children, &style_in_cell(cell, style), &mut width);
        self.list_stack = lists;
        (width.min, width.pref.max(width.min))
    }

    /// Add `nodes` to `width`, with the styles and indents that
    /// `emit_element` draws them with.
    fn measure_nodes(&mut self, nodes: &[Node], style: &Style, width: &mut CellWidth) {
        for node in nodes {
            let el = match node {
                Node::Text(raw) => {
                    self.measure_run(raw, style, width);
                    continue;
                }
                Node::Element(el) => el,
            };
            match el.tag.as_str() {
                "br" | "hr" => width.end_line(),
                "img" => {
                    let (w, _) = self.image_size(el, fixed_width(el));
                    let space = self.text_width(" ", &style.font);
                    width.add(w, space);
                    if float_side(el).is_some() {
                        width.line = width.line.saturating_add(FLOAT_GAP);
                    }
                }
                "table" => {
                    let (min, pref) = self.measure_table(el, style);
                    width.end_line();
                    width.need(min, pref);
                }
                tag => {
                    let block = matches!(
                        tag,
                        "p" | "div"
                            | "center"
                            | "h1"
                            | "h2"
                            | "h3"
                            | "h4"
                            | "h5"
                            | "h6"
                            | "ul"
                            | "ol"
                            | "li"
                            | "dl"
                            | "dt"
                            | "dd"
                            | "blockquote"
                            | "pre"
                            | "tr"
                    );
                    if block {
                        width.end_line();
                    }
                    let indent = match tag {
                        "ul" | "ol" => LIST_INDENT,
                        "dd" => QUOTE_INDENT,
                        "blockquote" => QUOTE_INDENT * 2,
                        _ => 0,
                    };
                    let list = matches!(tag, "ul" | "ol");
                    if list {
                        self.list_stack.push((tag == "ol").then_some(1));
                    } else if tag == "li" {
                        let marker = self.list_marker();
                        width.add(self.text_width(&marker, &style.font), 0);
                    }
                    width.indent += indent;
                    self.measure_nodes(&el.children, &child_style(el, style), width);
                    width.indent -= indent;
                    if list {
                        self.list_stack.pop();
                    }
                    if block {
                        width.end_line();
                    }
                }
            }
        }
    }

    /// Add a run of text to `width`, split as `emit_text` splits it.
    fn measure_run(&mut self, raw: &str, style: &Style, width: &mut CellWidth) {
        if style.pre {
            for (i, line) in pre_text(raw).split('\n').enumerate() {
                if i > 0 {
                    width.end_line();
                }
                let text = expand_tabs(line, &mut width.pre_col);
                width.add(self.text_width(&text, &style.font), 0);
                // Nothing in the line lets it break.
                width.need(width.line, width.line);
            }
            return;
        }
        let space = self.text_width(" ", &style.font);
        width.gap |= raw.starts_with(|c: char| c.is_ascii_whitespace());
        // U+00A0 doesn't end a word.
        for word in raw.split_ascii_whitespace() {
            let word = word.replace('\u{00A0}', " ");
            width.add(self.text_width(&word, &style.font), space);
            width.gap = true;
        }
        if raw.ends_with(|c: char| !c.is_ascii_whitespace()) {
            width.gap = false;
        }
    }

    fn emit_table(&mut self, table: &Element, style: &Style) {
        let align_attr = table.attr("align").unwrap_or("").to_ascii_lowercase();
        let is_float_right = align_attr == "right";
        let is_float_left = align_attr == "left";

        if !is_float_right && !is_float_left {
            self.flush_line(None);
        }

        let (left, avail) = self.bounds_at(self.y);
        let grid = TableGrid::new(table);
        if grid.num_cols == 0 {
            return;
        }
        // `border` without a number is a border too (HTML 4.01, 11.3.1).
        let border = match table.attr("border") {
            Some(_) => table.attr_i32("border").unwrap_or(1).clamp(0, 16),
            None => 0,
        };
        let table_bg = table.attr("bgcolor").and_then(parse_color);
        let table_bg_img = table.attr("background").filter(|s| !s.is_empty());
        let table_req_w = parse_width(table.attr("width"), avail);

        // The least and the wanted width of each column by its cells.
        let (col_min, col_pref) = self.measure_columns(&grid, style);
        let spacing_total = grid.spacing_total();
        let TableGrid {
            rows,
            cells,
            num_cols,
            cellpadding,
            cellspacing,
        } = grid;
        let mut col_widths = vec![0i32; num_cols];
        let mut fixed_col = vec![false; num_cols];
        for c in cells.iter().filter(|c| c.colspan == 1) {
            if let Some(cw) = parse_width(c.el.attr("width"), table_req_w.unwrap_or(avail)) {
                col_widths[c.col] = col_widths[c.col].max(cw);
                fixed_col[c.col] = true;
            }
        }
        for i in 0..num_cols {
            if fixed_col[i] {
                col_widths[i] = col_widths[i].max(col_min[i]);
            }
        }
        let unfixed = fixed_col.iter().filter(|&&f| !f).count();
        if unfixed > 0 {
            if let Some(req_w) = table_req_w {
                let fixed_sum: i32 = col_widths.iter().fold(0i32, |a, &b| a.saturating_add(b));
                let min_unfixed: i32 = (0..num_cols)
                    .filter(|&i| !fixed_col[i])
                    .fold(0i32, |a, i| a.saturating_add(col_min[i].max(8)));
                let target_unfixed = req_w
                    .saturating_sub(spacing_total)
                    .saturating_sub(fixed_sum)
                    .max(min_unfixed);
                let extra = target_unfixed.saturating_sub(min_unfixed);
                let pref_flex: i64 = (0..num_cols)
                    .filter(|&i| !fixed_col[i])
                    .map(|i| (col_pref[i].saturating_sub(col_min[i]).max(1)) as i64)
                    .sum();
                let mut used_extra = 0i32;
                let mut last_unfixed = 0usize;
                for i in 0..num_cols {
                    if !fixed_col[i] {
                        let base = col_min[i].max(8);
                        let weight = (col_pref[i].saturating_sub(col_min[i]).max(1)) as i64;
                        let share = if pref_flex > 0 {
                            ((extra as i64 * weight) / pref_flex) as i32
                        } else {
                            extra / unfixed as i32
                        };
                        col_widths[i] = base.saturating_add(share);
                        used_extra = used_extra.saturating_add(share);
                        last_unfixed = i;
                    }
                }
                if extra > used_extra {
                    col_widths[last_unfixed] =
                        col_widths[last_unfixed].saturating_add(extra - used_extra);
                }
            } else {
                // Shrink-to-fit when no explicit table width is given.
                for i in 0..num_cols {
                    if !fixed_col[i] {
                        col_widths[i] = col_pref[i].max(col_min[i]).max(8);
                    }
                }
                let natural_total = col_widths
                    .iter()
                    .fold(0i32, |a, &b| a.saturating_add(b))
                    .saturating_add(spacing_total);
                if natural_total > avail {
                    let fixed_sum: i32 = (0..num_cols)
                        .filter(|&i| fixed_col[i])
                        .fold(0i32, |a, i| a.saturating_add(col_widths[i]));
                    let min_unfixed: i32 = (0..num_cols)
                        .filter(|&i| !fixed_col[i])
                        .fold(0i32, |a, i| a.saturating_add(col_min[i].max(8)));
                    let budget = avail
                        .saturating_sub(spacing_total)
                        .saturating_sub(fixed_sum)
                        .max(min_unfixed);
                    let extra = budget.saturating_sub(min_unfixed);
                    let pref_flex: i64 = (0..num_cols)
                        .filter(|&i| !fixed_col[i])
                        .map(|i| (col_pref[i].saturating_sub(col_min[i]).max(1)) as i64)
                        .sum();
                    for i in 0..num_cols {
                        if !fixed_col[i] {
                            let base = col_min[i].max(8);
                            let weight = (col_pref[i].saturating_sub(col_min[i]).max(1)) as i64;
                            let share = if pref_flex > 0 {
                                ((extra as i64 * weight) / pref_flex) as i32
                            } else {
                                0
                            };
                            col_widths[i] = base.saturating_add(share);
                        }
                    }
                }
            }
        } else if let Some(req_w) = table_req_w {
            let fixed_sum: i32 = col_widths.iter().fold(0i32, |a, &b| a.saturating_add(b));
            if fixed_sum.saturating_add(spacing_total) < req_w {
                let extra = req_w.saturating_sub(fixed_sum.saturating_add(spacing_total));
                col_widths[num_cols - 1] = col_widths[num_cols - 1].saturating_add(extra);
            }
        }
        let total_w = col_widths
            .iter()
            .fold(0i32, |a, &b| a.saturating_add(b))
            .saturating_add(spacing_total);

        // Place table horizontally.
        let table_x = if is_float_right {
            left + (avail - total_w).max(0)
        } else if is_float_left {
            left
        } else if align_attr == "center" || style.align == HAlign::Center {
            left + ((avail - total_w) / 2).max(0)
        } else {
            left
        };
        let table_y = self.y;

        // First pass: lay out each cell at (0, 0) to get its content height.
        struct LaidCell {
            items: Vec<DrawItem>,
            links: Vec<LinkBox>,
            anchors: Vec<(String, i32)>,
            content_h: i32,
        }
        let mut laid: Vec<LaidCell> = Vec::with_capacity(cells.len());
        for c in &cells {
            let span_w: i32 = col_widths[c.col..c.col + c.colspan].iter().sum::<i32>()
                + cellspacing * (c.colspan as i32 - 1);
            let inner_w = (span_w - cellpadding * 2).max(8);
            let cell_style = style_in_cell(c.el, style);
            let mut sub = FlowBuilder::new(
                self.cpu,
                self.hdc,
                self.fonts,
                self.images,
                self.code_page,
                0,
                0,
                inner_w,
            );
            sub.emit_nodes(&c.el.children, &cell_style);
            let h = sub.finish_height();
            laid.push(LaidCell {
                items: sub.items,
                links: sub.links,
                anchors: sub.anchors,
                content_h: h,
            });
        }

        // Compute row heights.
        let mut row_heights: Vec<i32> = rows
            .iter()
            .map(|r| match r {
                TableRow::Explicit(el) => el.attr_i32("height").unwrap_or(0).clamp(0, 16_384),
                TableRow::Implied(_) => 0,
            })
            .collect();
        for (i, c) in cells.iter().enumerate() {
            let need = laid[i].content_h.saturating_add(cellpadding * 2);
            let cell_h_attr = c.el.attr_i32("height").unwrap_or(0).clamp(0, 16_384);
            let req = need.max(cell_h_attr);
            if c.rowspan == 1 {
                row_heights[c.row] = row_heights[c.row].max(req);
            }
        }
        // Account for rowspan > 1 cells.
        for (i, c) in cells.iter().enumerate() {
            if c.rowspan > 1 {
                let end_r = (c.row + c.rowspan).min(rows.len());
                let cur: i32 = row_heights[c.row..end_r].iter().sum::<i32>()
                    + cellspacing * (end_r - c.row - 1) as i32;
                let need = laid[i].content_h + cellpadding * 2;
                if need > cur {
                    row_heights[end_r - 1] += need - cur;
                }
            }
        }

        let total_h = row_heights.iter().sum::<i32>() + cellspacing * (rows.len() as i32 + 1);

        // Emit table background.
        if let Some(bg) = table_bg {
            self.items.push(DrawItem::FillRect {
                x: table_x,
                y: table_y,
                w: total_w,
                h: total_h,
                color: bg,
            });
        }
        if let Some(bg_img) = table_bg_img {
            self.items.push(DrawItem::TileImage {
                x: table_x,
                y: table_y,
                w: total_w,
                h: total_h,
                src: bg_img.to_string(),
            });
        }
        if border > 0 {
            let bcol = rgb(128, 128, 128);
            self.items.push(DrawItem::FillRect {
                x: table_x,
                y: table_y,
                w: total_w,
                h: 1,
                color: bcol,
            });
            self.items.push(DrawItem::FillRect {
                x: table_x,
                y: table_y + total_h - 1,
                w: total_w,
                h: 1,
                color: bcol,
            });
            self.items.push(DrawItem::FillRect {
                x: table_x,
                y: table_y,
                w: 1,
                h: total_h,
                color: bcol,
            });
            self.items.push(DrawItem::FillRect {
                x: table_x + total_w - 1,
                y: table_y,
                w: 1,
                h: total_h,
                color: bcol,
            });
        }

        // Precompute column X and row Y offsets.
        let mut col_x = vec![0i32; num_cols];
        let mut cx = table_x + cellspacing;
        for i in 0..num_cols {
            col_x[i] = cx;
            cx += col_widths[i] + cellspacing;
        }
        let mut row_y = vec![0i32; rows.len()];
        let mut ry = table_y + cellspacing;
        for i in 0..rows.len() {
            row_y[i] = ry;
            ry += row_heights[i] + cellspacing;
        }

        // Emit each cell shifted into place.
        for (i, c) in cells.iter().enumerate() {
            let x = col_x[c.col];
            let y = row_y[c.row];
            let end_r = (c.row + c.rowspan).min(rows.len());
            let cell_w: i32 = col_widths[c.col..c.col + c.colspan].iter().sum::<i32>()
                + cellspacing * (c.colspan as i32 - 1);
            let cell_h: i32 = row_heights[c.row..end_r].iter().sum::<i32>()
                + cellspacing * (end_r - c.row - 1) as i32;
            if let Some(bg) = c.el.attr("bgcolor").and_then(parse_color).or(c.row_bg) {
                self.items.push(DrawItem::FillRect {
                    x,
                    y,
                    w: cell_w,
                    h: cell_h,
                    color: bg,
                });
            }
            if let Some(bg_img) = c.el.attr("background").filter(|s| !s.is_empty()) {
                self.items.push(DrawItem::TileImage {
                    x,
                    y,
                    w: cell_w,
                    h: cell_h,
                    src: bg_img.to_string(),
                });
            }
            let valign = c.el.attr("valign").map_or(c.row_valign, parse_valign);
            let inner_h = (cell_h - cellpadding * 2).max(0);
            let dy = match valign {
                VAlign::Top => 0,
                VAlign::Middle => ((inner_h - laid[i].content_h) / 2).max(0),
                VAlign::Bottom => (inner_h - laid[i].content_h).max(0),
            };
            let ox = x + cellpadding;
            let oy = y + cellpadding + dy;
            for item in &laid[i].items {
                self.items.push(shift_item(item, ox, oy));
            }
            for link in &laid[i].links {
                self.links.push(LinkBox {
                    x: link.x + ox,
                    y: link.y + oy,
                    w: link.w,
                    h: link.h,
                    href: link.href.clone(),
                    target: link.target.clone(),
                    source_frame: link.source_frame.clone(),
                });
            }
            for (name, ay) in &laid[i].anchors {
                self.anchors.push((name.clone(), ay + oy));
            }
            if border > 0 && cell_w > 1 && cell_h > 1 {
                let bcol = rgb(128, 128, 128);
                self.items.push(DrawItem::FillRect {
                    x,
                    y,
                    w: cell_w,
                    h: 1,
                    color: bcol,
                });
                self.items.push(DrawItem::FillRect {
                    x,
                    y: y + cell_h - 1,
                    w: cell_w,
                    h: 1,
                    color: bcol,
                });
                self.items.push(DrawItem::FillRect {
                    x,
                    y,
                    w: 1,
                    h: cell_h,
                    color: bcol,
                });
                self.items.push(DrawItem::FillRect {
                    x: x + cell_w - 1,
                    y,
                    w: 1,
                    h: cell_h,
                    color: bcol,
                });
            }
        }

        self.max_x = self.max_x.max(table_x + total_w);
        if is_float_right || is_float_left {
            self.floats.push(FloatBox {
                right: is_float_right,
                width: total_w,
                bottom: table_y + total_h + 4,
            });
        } else {
            self.y = table_y + total_h;
        }
    }
}

fn shift_item(item: &DrawItem, ox: i32, oy: i32) -> DrawItem {
    match item {
        DrawItem::FillRect { x, y, w, h, color } => DrawItem::FillRect {
            x: x + ox,
            y: y + oy,
            w: *w,
            h: *h,
            color: *color,
        },
        DrawItem::TileImage { x, y, w, h, src } => DrawItem::TileImage {
            x: x + ox,
            y: y + oy,
            w: *w,
            h: *h,
            src: src.clone(),
        },
        DrawItem::Image { x, y, w, h, src } => DrawItem::Image {
            x: x + ox,
            y: y + oy,
            w: *w,
            h: *h,
            src: src.clone(),
        },
        DrawItem::Text {
            x,
            y,
            w,
            h,
            text,
            font,
            color,
        } => DrawItem::Text {
            x: x + ox,
            y: y + oy,
            w: *w,
            h: *h,
            text: text.clone(),
            font: font.clone(),
            color: *color,
        },
    }
}

enum TableRow<'a> {
    Explicit(&'a Element),
    Implied(Vec<&'a Element>),
}

impl<'a> TableRow<'a> {
    /// The row's cells, those inside a `<form>` or `<font>` in it included.
    fn cells(&self) -> Vec<&'a Element> {
        match self {
            TableRow::Explicit(row) => {
                let mut cells = Vec::new();
                collect_cells(&row.children, &mut cells);
                cells
            }
            TableRow::Implied(cells) => cells.clone(),
        }
    }
}

fn collect_cells<'a>(nodes: &'a [Node], out: &mut Vec<&'a Element>) {
    for n in nodes {
        let Node::Element(el) = n else {
            continue;
        };
        match el.tag.as_str() {
            "td" | "th" => out.push(el),
            "table" => {}
            _ => collect_cells(&el.children, out),
        }
    }
}

/// A cell of a table, and the rows and columns that it takes.
struct CellEntry<'a> {
    el: &'a Element,
    row: usize,
    col: usize,
    rowspan: usize,
    colspan: usize,
    row_valign: VAlign,
    row_bg: Option<u32>,
}

/// The rows and cells of a `<table>`, each cell at its place by `rowspan`
/// and `colspan`.
struct TableGrid<'a> {
    rows: Vec<TableRow<'a>>,
    cells: Vec<CellEntry<'a>>,
    num_cols: usize,
    cellpadding: i32,
    cellspacing: i32,
}

impl<'a> TableGrid<'a> {
    fn new(table: &'a Element) -> Self {
        // Collect rows (`<tr>`, descending through wrapper elements like
        // `<tbody>`, `<form>`, `<font>`, and grouping bare `<td>`/`<th>` into
        // an implied row).
        let mut rows: Vec<TableRow> = Vec::new();
        let mut implied: Vec<&Element> = Vec::new();
        collect_rows(&table.children, &mut rows, &mut implied);
        if !implied.is_empty() {
            rows.push(TableRow::Implied(implied));
        }

        // Build occupancy grid to handle `rowspan` and `colspan`.
        let mut taken: Vec<Vec<bool>> = vec![Vec::new(); rows.len()];
        let mut cells: Vec<CellEntry> = Vec::new();
        let mut num_cols = 0usize;
        for (r_idx, row) in rows.iter().enumerate() {
            let (row_valign, row_bg) = match row {
                TableRow::Explicit(el) => (
                    el.attr("valign").map_or(VAlign::Middle, parse_valign),
                    el.attr("bgcolor").and_then(parse_color),
                ),
                TableRow::Implied(_) => (VAlign::Middle, None),
            };
            let mut col = 0usize;
            for el in row.cells() {
                while taken[r_idx].get(col).is_some_and(|&t| t) {
                    col += 1;
                }
                let colspan = el.attr_i32("colspan").unwrap_or(1).clamp(1, 32) as usize;
                let rowspan = el.attr_i32("rowspan").unwrap_or(1).clamp(1, 64) as usize;
                cells.push(CellEntry {
                    el,
                    row: r_idx,
                    col,
                    rowspan,
                    colspan,
                    row_valign,
                    row_bg,
                });
                let end_row = (r_idx + rowspan).min(rows.len());
                for taken_row in &mut taken[r_idx..end_row] {
                    if taken_row.len() < col + colspan {
                        taken_row.resize(col + colspan, false);
                    }
                    taken_row[col..col + colspan].fill(true);
                }
                col += colspan;
                num_cols = num_cols.max(col);
            }
        }
        Self {
            rows,
            cells,
            num_cols,
            cellpadding: table.attr_i32("cellpadding").unwrap_or(1).clamp(0, 256),
            cellspacing: table.attr_i32("cellspacing").unwrap_or(2).clamp(0, 256),
        }
    }

    /// The space between and around all columns.
    fn spacing_total(&self) -> i32 {
        self.cellspacing.saturating_mul(self.num_cols as i32 + 1)
    }
}

/// Widen `cols` by the same amount each, until they take `need` together.
fn spread_width(cols: &mut [i32], need: i32) {
    let have = cols.iter().fold(0i32, |a, &b| a.saturating_add(b));
    if need > have {
        let count = cols.len().max(1) as i32;
        let add = (need - have).saturating_add(count - 1) / count;
        for col in cols {
            *col = col.saturating_add(add);
        }
    }
}

/// The width in pixels that `el` asks for. One in percent depends on the
/// space around it and gives none.
fn fixed_width(el: &Element) -> Option<i32> {
    let raw = el.attr("width").filter(|w| !w.trim().ends_with('%'));
    parse_width(raw, 0)
}

fn collect_rows<'a>(
    nodes: &'a [Node],
    out: &mut Vec<TableRow<'a>>,
    implied: &mut Vec<&'a Element>,
) {
    for n in nodes {
        let Node::Element(el) = n else {
            continue;
        };
        match el.tag.as_str() {
            "tr" => {
                if !implied.is_empty() {
                    out.push(TableRow::Implied(std::mem::take(implied)));
                }
                out.push(TableRow::Explicit(el));
            }
            "td" | "th" => implied.push(el),
            "table" => {}
            _ => collect_rows(&el.children, out, implied),
        }
    }
}

/// Find the first top-level `<frameset>` element in a document, if any.
pub fn find_frameset(nodes: &[Node]) -> Option<&Element> {
    for n in nodes {
        if let Node::Element(el) = n {
            if el.tag == "frameset" {
                return Some(el);
            }
            if let Some(found) = find_frameset(&el.children) {
                return Some(found);
            }
        }
    }
    None
}

/// Parse a `<frameset cols="..." rows="...">` track list into pixel sizes
/// that fill `total`. Lengths that ask for more than there is, or for less
/// with no `*` to take the rest, are scaled in proportion (HTML 4.01,
/// 16.2.1.1). Every track gets a pixel.
pub fn parse_frame_sizes(spec: &str, total: i32) -> Vec<i32> {
    let total = i64::from(total.max(1));
    let mut fixed: Vec<i64> = Vec::new();
    let mut stars: Vec<i64> = Vec::new();
    for track in spec.split(',').map(str::trim) {
        let (px, star) = if let Some(weight) = track.strip_suffix('*') {
            let weight = weight.trim().parse::<i64>().unwrap_or(1);
            (0, weight.clamp(1, 16_384))
        } else if let Some(pct) = track.strip_suffix('%') {
            let pct = pct.trim().parse::<i64>().unwrap_or(0).clamp(0, 100);
            ((total * pct / 100).max(1), 0)
        } else if let Ok(px) = track.parse::<i64>() {
            (px.clamp(1, 16_384), 0)
        } else {
            (0, 1)
        };
        fixed.push(px);
        stars.push(star);
    }
    let used: i64 = fixed.iter().sum();
    let sizes: Vec<i64> = if used < total && stars.iter().any(|&star| star > 0) {
        let shares = split_by_weight(&stars, total - used);
        fixed.iter().zip(&shares).map(|(a, b)| a + b).collect()
    } else {
        split_by_weight(&fixed, total)
    };
    sizes
        .into_iter()
        .map(|px| px.clamp(1, 16_384) as i32)
        .collect()
}

/// `space` split in proportion to `weights`, the parts adding up to it.
fn split_by_weight(weights: &[i64], space: i64) -> Vec<i64> {
    let sum = weights.iter().sum::<i64>().max(1);
    let mut seen = 0i64;
    let mut given = 0i64;
    weights
        .iter()
        .map(|weight| {
            seen += weight;
            let end = space * seen / sum;
            let part = end - given;
            given = end;
            part
        })
        .collect()
}

/// Shift all items, links, and anchors of `layout` by `(ox, oy)`, tagging
/// links with `frame_key` if non-empty.
pub fn shift_layout(layout: &Layout, ox: i32, oy: i32, frame_key: &str) -> Layout {
    Layout {
        width: layout.width,
        height: layout.height,
        items: layout.items.iter().map(|i| shift_item(i, ox, oy)).collect(),
        links: layout
            .links
            .iter()
            .map(|l| LinkBox {
                x: l.x + ox,
                y: l.y + oy,
                w: l.w,
                h: l.h,
                href: l.href.clone(),
                target: l.target.clone(),
                source_frame: if !l.source_frame.is_empty() {
                    l.source_frame.clone()
                } else {
                    frame_key.to_string()
                },
            })
            .collect(),
        anchors: layout
            .anchors
            .iter()
            .map(|(n, y)| (n.clone(), y + oy))
            .collect(),
    }
}

fn parse_width(attr: Option<&str>, avail: i32) -> Option<i32> {
    let raw = attr?.trim();
    if let Some(pct) = raw.strip_suffix('%') {
        let p = pct.trim().parse::<i64>().ok()?.clamp(1, 100);
        return Some(((avail as i64 * p / 100) as i32).clamp(8, 16_384));
    }
    let digits: String = raw.chars().take_while(|c| c.is_ascii_digit()).collect();
    let px = digits.parse::<i32>().ok()?;
    Some(px.clamp(1, 16_384))
}

fn parse_halign(s: &str, default: HAlign) -> HAlign {
    match s.trim().to_ascii_lowercase().as_str() {
        "left" => HAlign::Left,
        "center" => HAlign::Center,
        "right" => HAlign::Right,
        _ => default,
    }
}

fn parse_valign(s: &str) -> VAlign {
    match s.trim().to_ascii_lowercase().as_str() {
        "top" => VAlign::Top,
        "bottom" => VAlign::Bottom,
        _ => VAlign::Middle,
    }
}

/// Lay out `doc` for a viewport `viewport_w` pixels wide.
pub fn layout_document(
    cpu: &mut Cpu,
    hdc: u32,
    doc: &Document,
    images: &HashMap<String, DecodedImage>,
    fonts: &mut HashMap<FontSpec, u32>,
    viewport_w: i32,
) -> Layout {
    let content_w = (viewport_w - doc.left_margin * 2).max(64);
    let style = Style {
        font: FontSpec {
            charset: doc.charset,
            ..FontSpec::default()
        },
        color: doc.text_color,
        align: HAlign::Left,
        link: None,
        link_color: doc.link_color,
        link_underline: doc.link_underline,
        pre: false,
    };
    let mut fb = FlowBuilder::new(
        cpu,
        hdc,
        fonts,
        images,
        doc.code_page,
        doc.left_margin,
        doc.top_margin,
        content_w,
    );
    fb.emit_nodes(&doc.nodes, &style);
    let height = fb.finish_height() + doc.top_margin;
    let width = fb.max_x + doc.left_margin;
    let mut links = fb.links;
    if !doc.base_target.is_empty() {
        for link in links.iter_mut().filter(|l| l.target.trim().is_empty()) {
            link.target = doc.base_target.clone();
        }
    }
    Layout {
        width: width.max(viewport_w),
        height,
        items: fb.items,
        links,
        anchors: fb.anchors,
    }
}

/// Viewport size and scroll position for painting.
#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    pub width: i32,
    pub height: i32,
    pub scroll_x: i32,
    pub scroll_y: i32,
}

/// Paint `layout` onto `hdc` for `view`.
pub fn paint_layout(
    cpu: &mut Cpu,
    hdc: u32,
    doc: &Document,
    layout: &Layout,
    images: &HashMap<String, DecodedImage>,
    fonts: &mut HashMap<FontSpec, u32>,
    view: Viewport,
) {
    let (vw, vh) = (view.width, view.height);
    let (sx, sy) = (view.scroll_x, view.scroll_y);
    // Fill body background color.
    fill_solid(cpu, hdc, 0, 0, vw, vh, doc.body_bgcolor);
    // Tile body background image if present.
    if let Some(bg) = &doc.body_background
        && let Some(img) = images.get(&bg.to_ascii_lowercase())
    {
        blit_tiled(cpu, hdc, Rect::sized(0, 0, vw, vh), img, (sx, sy));
    }

    gdi32::dc::set_bk_mode(cpu, &[hdc, gdi32::dc::TRANSPARENT]);
    let mut cur_font: Option<u32> = None;
    let mut saved_font: u32 = 0;

    for item in &layout.items {
        match item {
            DrawItem::FillRect { x, y, w, h, color } => {
                let dx = x - sx;
                let dy = y - sy;
                if dy + h < 0 || dy >= vh || dx + w < 0 || dx >= vw {
                    continue;
                }
                fill_solid(cpu, hdc, dx, dy, *w, *h, *color);
            }
            DrawItem::TileImage { x, y, w, h, src } => {
                let dx = x - sx;
                let dy = y - sy;
                if dy + h < 0 || dy >= vh || dx + w < 0 || dx >= vw {
                    continue;
                }
                if let Some(img) = images.get(&src.to_ascii_lowercase()) {
                    blit_tiled(cpu, hdc, Rect::sized(dx, dy, *w, *h), img, (0, 0));
                }
            }
            DrawItem::Image { x, y, w, h, src } => {
                let dx = x - sx;
                let dy = y - sy;
                if dy + h < 0 || dy >= vh || dx + w < 0 || dx >= vw {
                    continue;
                }
                if let Some(img) = images.get(&src.to_ascii_lowercase()) {
                    blit_image(cpu, hdc, dx, dy, *w, *h, img);
                }
            }
            DrawItem::Text {
                x,
                y,
                h,
                text,
                font,
                color,
                ..
            } => {
                let dx = x - sx;
                let dy = y - sy;
                if dy + h < 0 || dy >= vh || dx >= vw {
                    continue;
                }
                let fh = gdi_font(cpu, fonts, font);
                if cur_font != Some(fh) {
                    let prev = gdi32::dc::select_object(cpu, &[hdc, fh]).unwrap_or(0);
                    if saved_font == 0 {
                        saved_font = prev;
                    }
                    cur_font = Some(fh);
                }
                gdi32::dc::set_text_color(cpu, &[hdc, *color]);
                // GDI reads the bytes in the code page of the font's
                // character set, which a frame's page has of its own.
                let code_page = nls::charset(font.charset).map_or(doc.code_page, |c| c.code_page);
                let bytes = encode_for_code_page(text, code_page);
                gdi32::font::draw_text(cpu, hdc, (dx, dy), 0, None, &bytes, None);
            }
        }
    }

    if saved_font != 0 {
        gdi32::dc::select_object(cpu, &[hdc, saved_font]);
    }
}

fn fill_solid(cpu: &mut Cpu, hdc: u32, x: i32, y: i32, w: i32, h: i32, color: u32) {
    if w <= 0 || h <= 0 {
        return;
    }
    let Some(brush) = gdi32::create_solid_brush(cpu, &[color]) else {
        return;
    };
    paint::fill(cpu, hdc, Rect::sized(x, y, w, h), brush);
    gdi32::delete_object(cpu, &[brush]);
}

/// Blit an RGBA image scaled to `(w, h)` at logical `(x, y)` on `hdc`,
/// respecting the DC's origin and clip region and skipping transparent pixels.
fn blit_image(cpu: &mut Cpu, hdc: u32, x: i32, y: i32, w: i32, h: i32, img: &DecodedImage) {
    if w <= 0 || h <= 0 || img.width <= 0 || img.height <= 0 {
        return;
    }
    let Some(place) = gdi32::dc::place(cpu, hdc) else {
        return;
    };
    let dx0 = place.origin.0 + x;
    let dy0 = place.origin.1 + y;
    let dst_rect = Rect::sized(dx0, dy0, w, h);
    let bounds = dst_rect.intersect(&place.clip.bounds());
    if bounds.is_empty() {
        return;
    }
    let Some(mut surface) = Surface::load_area(cpu, place.target, bounds) else {
        return;
    };
    let bounds = bounds.intersect(&surface.loaded());
    if bounds.is_empty() {
        return;
    }
    let mut color_cache = [(u32::MAX, 0u32); 512];
    for py in bounds.top..bounds.bottom {
        let sy = (((py - dy0) as i64 * img.height as i64) / h as i64)
            .clamp(0, img.height as i64 - 1) as i32;
        for px in bounds.left..bounds.right {
            if !place.clip.contains(px, py) {
                continue;
            }
            let sx = (((px - dx0) as i64 * img.width as i64) / w as i64)
                .clamp(0, img.width as i64 - 1) as i32;
            let idx = ((sy * img.width + sx) * 4) as usize;
            if idx + 4 <= img.rgba.len() && img.rgba[idx + 3] >= 128 {
                let c = rgb(img.rgba[idx], img.rgba[idx + 1], img.rgba[idx + 2]);
                let val = lookup_surface_color(&surface, &mut color_cache, c);
                surface.put(px, py, val);
            }
        }
    }
    surface.store(cpu);
}

/// Fast per-blit direct-mapped cache for `Surface::value_of_deep`, which a
/// picture's 24-bit pixels go by, avoiding repeated O(256) palette scans on
/// 8bpp desktops.
#[inline]
fn lookup_surface_color(surface: &Surface, cache: &mut [(u32, u32); 512], color: u32) -> u32 {
    let slot = ((color.wrapping_mul(2654435761)) >> 23) as usize & 511;
    let entry = &mut cache[slot];
    if entry.0 == color {
        return entry.1;
    }
    let val = surface.value_of_deep(color);
    *entry = (color, val);
    val
}

/// Tile `img` across `area` with scroll offset `phase`.
fn blit_tiled(cpu: &mut Cpu, hdc: u32, area: Rect, img: &DecodedImage, phase: (i32, i32)) {
    let (x, y, w, h) = (area.left, area.top, area.width(), area.height());
    let (phase_x, phase_y) = phase;
    if w <= 0 || h <= 0 || img.width <= 0 || img.height <= 0 {
        return;
    }
    let Some(place) = gdi32::dc::place(cpu, hdc) else {
        return;
    };
    let dx0 = place.origin.0 + x;
    let dy0 = place.origin.1 + y;
    let dst_rect = Rect::sized(dx0, dy0, w, h);
    let bounds = dst_rect.intersect(&place.clip.bounds());
    if bounds.is_empty() {
        return;
    }
    let Some(mut surface) = Surface::load_area(cpu, place.target, bounds) else {
        return;
    };
    let bounds = bounds.intersect(&surface.loaded());
    if bounds.is_empty() {
        return;
    }
    let mut color_cache = [(u32::MAX, 0u32); 512];
    for py in bounds.top..bounds.bottom {
        let sy = (py - dy0 + phase_y).rem_euclid(img.height);
        for px in bounds.left..bounds.right {
            if !place.clip.contains(px, py) {
                continue;
            }
            let sx = (px - dx0 + phase_x).rem_euclid(img.width);
            let idx = ((sy * img.width + sx) * 4) as usize;
            if idx + 4 <= img.rgba.len() && img.rgba[idx + 3] >= 128 {
                let c = rgb(img.rgba[idx], img.rgba[idx + 1], img.rgba[idx + 2]);
                let val = lookup_surface_color(&surface, &mut color_cache, c);
                surface.put(px, py, val);
            }
        }
    }
    surface.store(cpu);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32::shdocvw::html;

    #[test]
    fn a_row_has_the_cells_inside_its_form() {
        let source = "<table border><tr><form><td>A<td>B</form></tr>\
                      <tr><td colspan=2><table><tr><td>C</table></table>";
        let doc = html::parse(source, |_| None);
        let Some(Node::Element(table)) = doc.nodes.first() else {
            panic!("no table in {:?}", doc.nodes);
        };
        let grid = TableGrid::new(table);
        let places: Vec<_> = grid
            .cells
            .iter()
            .map(|c| (c.row, c.col, c.colspan))
            .collect();
        assert_eq!(places, [(0, 0, 1), (0, 1, 1), (1, 0, 2)]);
        assert_eq!(grid.num_cols, 2);
    }

    #[test]
    fn tabs_in_pre_go_to_the_next_eighth_column() {
        let mut col = 0;
        assert_eq!(expand_tabs("a\tbc", &mut col), "a       bc");
        // The next text of the line, such as one in `<b>`, goes on there.
        assert_eq!(expand_tabs("\t\u{A0}", &mut col), "       ");
        assert_eq!(col, 17);
    }
}
