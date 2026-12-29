//! What the screen shows on top of the video card's picture: the blinking
//! text cursor and the mouse pointer (the mouse driver's, or the cursor
//! of the built-in Windows and of a Direct3D 8 or 9 device), which the
//! front ends draw over each frame (see `render_screen`).

use super::Frame;
use crate::bus::Bus;
use crate::mouse::{GraphicsCursor, TextCursor};
use crate::win32::user32::cursor::{self, CursorImage, PIXEL_KEEP, PIXEL_SET, PIXEL_XOR};

/// Draw the text mode cursor, if `cursor_visible` (the blink phase), the
/// mouse pointer while the driver shows it and the built-in Windows'
/// cursors while they show (`shown_windows_cursors`) over `frame`, which
/// is the picture of `bus`'s current video mode.
pub fn draw_cursors(frame: &mut Frame, bus: &Bus, cursor_visible: bool) {
    draw_cursors_with_pointer(frame, bus, cursor_visible, true);
}

/// A touchscreen can omit the pointer without hiding the blinking
/// text caret or changing what the guest sees.
pub fn draw_cursors_with_pointer(
    frame: &mut Frame,
    bus: &Bus,
    cursor_visible: bool,
    show_pointer: bool,
) {
    frame.cursor_pixels.clear();
    if show_pointer {
        for (image, rect) in windows_cursors(frame, bus) {
            draw_windows_cursor(frame, image, rect);
        }
        // Each cursor notes its pixels in rising order; two of them mix.
        if !frame.cursor_pixels.is_sorted() {
            frame.cursor_pixels.sort_unstable();
        }
    }
    // The 3dfx card's picture has neither of the others.
    if bus.voodoo_output() {
        return;
    }
    let width = frame.width as usize;
    // The mouse's software cursor changes the cell in text memory, which
    // the CRTC's cursor still shows over, so it goes first. Its hardware
    // cursor is the CRTC's, which then isn't the BIOS's, even where the
    // pointer is left out.
    let mouse_text = mouse_text_cell(bus);
    if show_pointer && let Some((cell, shape)) = mouse_text {
        draw_text_mouse_cursor(frame, bus, cell, shape, cursor_visible);
    }
    let crtc_taken = matches!(mouse_text, Some((_, TextCursor::Hardware { .. })));
    let bios_cursor = text_cursor(frame, bus, cursor_visible).filter(|_| !crtc_taken);
    if let Some((columns, rows)) = bios_cursor {
        for y in rows {
            for x in columns.clone() {
                let at = (y * width + x) * 4;
                frame.mark_overlay(x, y);
                frame.rgba[at..at + 3].fill(0xDD);
            }
        }
    }
    if show_pointer
        && mouse_text.is_none()
        && let Some(mouse) = mouse_cursor(frame, bus)
    {
        match mouse.shape {
            Some(shape) => draw_mouse_cursor(frame, &mouse, shape),
            None => draw_default_mouse_cursor(frame, mouse.x, mouse.y),
        }
    }
}

/// Rows that drawing the cursors may touch. Use the same clipped geometry
/// as drawing, so their old rows can be restored after a move or a blink.
pub fn cursor_rows(frame: &Frame, bus: &Bus, cursor_visible: bool) -> std::ops::Range<usize> {
    let mut rows = 0..0;
    for (_, r) in windows_cursors(frame, bus) {
        let h = frame.height as i32;
        let own = r.y.clamp(0, h) as usize..(r.y + r.h).clamp(0, h) as usize;
        rows = super::compose::union(rows, own);
    }
    if bus.voodoo_output() {
        return rows;
    }
    if let Some((_, text)) = text_cursor(frame, bus, cursor_visible) {
        rows = super::compose::union(rows, text);
    }
    if let Some((cell, _)) = mouse_text_cell(bus)
        && let Some(g) = super::text::geometry(bus)
    {
        rows = super::compose::union(rows, cell_pixels(frame, &g, cell).1);
    } else if let Some(mouse) = mouse_cursor(frame, bus) {
        let (w, h) = (frame.width as i32, frame.height as i32);
        let (x, y) = (mouse.x, mouse.y);
        let (sx, sy) = mouse.scale;
        if x < w && x + 16 * sx > 0 {
            let first = y.clamp(0, h) as usize;
            let end = (y + CURSOR_ARROW.len() as i32 * sy).clamp(0, h) as usize;
            rows = super::compose::union(rows, first..end);
        }
    }
    rows
}

/// Where the built-in Windows' cursor goes on `frame`: its top left
/// corner, its height and how many frame pixels across and down a pixel
/// of it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CursorRect {
    x: i32,
    y: i32,
    h: i32,
    scale: (i32, i32),
}

/// The cursors of the built-in Windows that the screen shows, in the
/// order they are drawn: a full-screen Direct3D 8 or 9 device's own
/// (`d3d8::cursor`), which Direct3D draws into the picture, and Windows'
/// over it. Each is its picture (an animated cursor's step at the
/// emulated time) and where its hot spot is, in the screen's pixels.
/// Windows draws its cursor on the desktop and over DirectDraw's modes,
/// which a Voodoo3 or Banshee shows in its extended modes; Glide's
/// picture on a 3dfx card has none, and neither has DISPDIB's VGA mode,
/// as the display driver that draws the cursor is off while DISPDIB has
/// the VGA.
fn shown_windows_cursors(bus: &Bus) -> impl Iterator<Item = (&CursorImage, (i32, i32))> {
    let glide = bus.banshee().is_none() || bus.win32.glide_open();
    let none = (bus.voodoo_output() && glide) || bus.win32.raw_vga_shown();
    let device = (!none).then(|| cursor::device_shown(&bus.win32));
    let windows = (!none).then(|| cursor::shown(&bus.win32, bus.clock.now_micros()));
    device.flatten().into_iter().chain(windows.flatten())
}

/// The cursors of the built-in Windows that show, and where they go on
/// `frame`.
fn windows_cursors<'a>(
    frame: &Frame,
    bus: &'a Bus,
) -> impl Iterator<Item = (&'a CursorImage, CursorRect)> + use<'a> {
    let size = (frame.width as i32, frame.height as i32);
    shown_windows_cursors(bus).map(move |(image, at)| (image, cursor_rect(size, bus, image, at)))
}

/// Where the cursor `image`, with its hot spot at `at`, goes on a frame
/// of `frame_w` x `frame_h`. Its place and its pixels are in the pixels of
/// Windows' screen (the desktop's or DirectDraw's mode), which the frame
/// may show larger: a 320x200 mode twice as high, or twice as wide too.
fn cursor_rect(
    (frame_w, frame_h): (i32, i32),
    bus: &Bus,
    image: &CursorImage,
    (x, y): (i32, i32),
) -> CursorRect {
    let (screen_w, screen_h) = cursor::screen_size(&bus.win32);
    let (screen_w, screen_h) = (screen_w.max(1), screen_h.max(1));
    let scale = ((frame_w / screen_w).max(1), (frame_h / screen_h).max(1));
    let x = (x as i64 * frame_w as i64 / screen_w as i64) as i32;
    let y = (y as i64 * frame_h as i64 / screen_h as i64) as i32;
    CursorRect {
        x: x - image.hotspot.0 * scale.0,
        y: y - image.hotspot.1 * scale.1,
        h: image.height * scale.1,
        scale,
    }
}

/// Draw the built-in Windows' cursor `image` at `rect`: a pixel of it
/// sets the frame's or XORs it with its color. Both are marked as drawn
/// over the picture, and those it sets are noted in the frame
/// (`Frame::cursor_pixels`).
fn draw_windows_cursor(frame: &mut Frame, image: &CursorImage, rect: CursorRect) {
    let (w, h) = (frame.width as i32, frame.height as i32);
    let (sx, sy) = rect.scale;
    for y in 0..rect.h {
        let fy = rect.y + y;
        if !(0..h).contains(&fy) {
            continue;
        }
        for x in 0..image.width * sx {
            let fx = rect.x + x;
            if !(0..w).contains(&fx) {
                continue;
            }
            let p = image.pixel(x / sx, y / sy);
            if p & 0xFF00_0000 == PIXEL_KEEP {
                continue;
            }
            frame.mark_overlay(fx as usize, fy as usize);
            let rgb = [p as u8, (p >> 8) as u8, (p >> 16) as u8];
            let index = (fy * w + fx) as usize;
            let to = &mut frame.rgba[index * 4..index * 4 + 3];
            match p & 0xFF00_0000 {
                PIXEL_SET => {
                    to.copy_from_slice(&rgb);
                    frame.cursor_pixels.push(index as u32);
                }
                PIXEL_XOR => to.iter_mut().zip(rgb).for_each(|(t, c)| *t ^= c),
                _ => {}
            }
        }
    }
}

/// In a text mode, while the driver shows its cursor: the cell it is on
/// (row, column) and the cursor the program chose (INT 33h AX=000Ah).
fn mouse_text_cell(bus: &Bus) -> Option<((usize, usize), TextCursor)> {
    if !bus.mouse.installed || bus.mouse.hide_counter > 0 {
        return None;
    }
    let g = super::text::geometry(bus)?;
    let (virt_w, virt_h) = bus.mouse.virtual_screen(bus);
    let col = (bus.mouse.x.max(0) as usize * g.cols / virt_w.max(1) as usize).min(g.cols - 1);
    let row = (bus.mouse.y.max(0) as usize * g.rows / virt_h.max(1) as usize).min(g.rows - 1);
    Some(((row, col), bus.mouse.text_cursor))
}

/// The pixels of the cell at (`row`, `col`) on the frame: columns, rows.
fn cell_pixels(
    frame: &Frame,
    g: &super::text::TextGeometry,
    (row, col): (usize, usize),
) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
    let (w, h) = (frame.width as usize, frame.height as usize);
    let (x, y) = (col * g.cell_w(), row * g.cell_h());
    (x.min(w)..(x + g.cell_w()).min(w), y.min(h)..(y + g.cell_h()).min(h))
}

/// Draw the mouse driver's text cursor on the cell at `cell`: the cell's
/// character and attribute ANDed and XORed with the software cursor's
/// masks, or the hardware cursor's scan lines, blinking as the BIOS's
/// cursor does (`cursor_visible`).
fn draw_text_mouse_cursor(
    frame: &mut Frame,
    bus: &Bus,
    cell: (usize, usize),
    shape: TextCursor,
    cursor_visible: bool,
) {
    let Some(g) = super::text::geometry(bus) else {
        return;
    };
    let (columns, rows) = cell_pixels(frame, &g, cell);
    let width = frame.width as usize;
    match shape {
        TextCursor::Software { screen, cursor } => {
            let vram = match bus.vga.adapter.gate_array() {
                true => bus.display_mem(),
                false => &bus.vga.vram_text,
            };
            let at = g.offset(cell.0, cell.1);
            let (Some(&ch), Some(&attr)) = (vram.get(at), vram.get(at + 1)) else {
                return;
            };
            let shown = (u16::from(attr) << 8 | u16::from(ch)) & screen ^ cursor;
            let (ch, attr) = (shown as u8, (shown >> 8) as u8);
            super::text::render_cell(&mut frame.rgba, width, bus, &g, cell, ch, attr);
        }
        TextCursor::Hardware { first, last } => {
            // As the CRTC's Cursor Start and End take them: five bits of
            // scan line each, and Cursor Start's bit 5 turns it off.
            if !cursor_visible || first & 0x20 != 0 {
                return;
            }
            let max_scan = g.font_h.saturating_sub(1);
            let first = ((first & 0x1F) as usize).min(max_scan);
            let last = ((last & 0x1F) as usize).min(max_scan);
            for y in rows.clone() {
                let line = (y - rows.start) / g.y_scale;
                if line < first || line > last {
                    continue;
                }
                for x in columns.clone() {
                    let at = (y * width + x) * 4;
                    frame.rgba[at..at + 3].fill(0xDD);
                }
            }
        }
    }
    for y in rows {
        for x in columns.clone() {
            frame.mark_overlay(x, y);
        }
    }
}

/// The mouse driver's cursor as `draw_cursors` draws it on a frame.
struct MouseCursor<'a> {
    /// The bitmap's top-left corner: the cursor's position less the hot
    /// spot.
    x: i32,
    y: i32,
    /// The shape the program defined (INT 33h AX=0009h), or `None` for
    /// the arrow.
    shape: Option<&'a GraphicsCursor>,
    /// How many frame pixels across and down a pixel of the bitmap takes.
    scale: (i32, i32),
}

/// Where the mouse driver's cursor goes on `frame`, while it shows.
///
/// The driver draws the shape a program defined only in graphics modes,
/// a bit of its masks to a pixel of the mode, with its hot spot at the
/// cursor's position. The frame doubles the pixels of a 320x200 mode
/// each way, and those of a 640x200 mode down (`frame_size`), so a bit
/// takes 2x2 frame pixels in the first and 1x2 in the second. Text
/// modes have the driver's text cursor (AX=000Ah, `mouse_text_cell`)
/// instead, which `draw_cursors` draws before it asks for this.
fn mouse_cursor<'a>(frame: &Frame, bus: &'a Bus) -> Option<MouseCursor<'a>> {
    if !bus.mouse.installed || bus.mouse.hide_counter > 0 {
        return None;
    }
    let (virt_w, virt_h) = bus.mouse.virtual_screen(bus);
    let x = (bus.mouse.x as i64 * frame.width as i64 / virt_w as i64) as i32;
    let y = (bus.mouse.y as i64 * frame.height as i64 / virt_h as i64) as i32;
    let text_mode = super::text::geometry(bus).is_some();
    let Some(shape) = bus.mouse.graphics_cursor.as_ref().filter(|_| !text_mode) else {
        return Some(MouseCursor { x, y, shape: None, scale: (1, 1) });
    };
    let (mode_w, mode_h) = bus.adapter_display_size();
    let scale = |frame_px: u32, mode_px: usize| (frame_px as usize / mode_px.max(1)).max(1) as i32;
    let (sx, sy) = (scale(frame.width, mode_w), scale(frame.height, mode_h));
    Some(MouseCursor {
        x: x - shape.hot_x as i32 * sx,
        y: y - shape.hot_y as i32 * sy,
        shape: Some(shape),
        scale: (sx, sy),
    })
}

// The CRTC's shape is in font scanlines. The BIOS data area keeps the
// requested CGA shape where the card has no EGA/VGA cursor registers.
fn text_cursor(
    frame: &Frame,
    bus: &Bus,
    visible: bool,
) -> Option<(std::ops::Range<usize>, std::ops::Range<usize>)> {
    if !visible {
        return None;
    }
    let geometry = super::text::geometry(bus)?;
    let (col, row, shape) = if bus.boot.is_some() && bus.vga.adapter.ega_bios() {
        crtc_cursor(bus, geometry.cols)
    } else {
        let page = bus.read_8(0x0462).min(7) as usize;
        let shape = if bus.vga.adapter.ega_bios() {
            crtc_shape(bus)
        } else {
            bus.read_16(0x0460)
        };
        (
            bus.read_8(0x0450 + page * 2) as usize,
            bus.read_8(0x0451 + page * 2) as usize,
            shape,
        )
    };
    let start = (shape >> 8) as u8;
    if start & 0x20 != 0 || col >= geometry.cols || row >= geometry.rows {
        return None;
    }
    let max_scan = geometry.font_h.saturating_sub(1) as u8;
    let first = (start & 0x1F).min(max_scan) as usize;
    let end = (shape as u8).min(max_scan) as usize;
    let x = col * geometry.cell_w();
    let y = row * geometry.cell_h();
    let columns = x.min(frame.width as usize)..(x + geometry.cell_w()).min(frame.width as usize);
    let rows = (y + first * geometry.y_scale).min(frame.height as usize)
        ..(y + (end + 1) * geometry.y_scale).min(frame.height as usize);
    (!columns.is_empty() && !rows.is_empty()).then_some((columns, rows))
}

/// Whether `draw_cursors` may draw anything (a text cursor, the mouse's,
/// Windows').
pub fn draws_cursors(bus: &Bus) -> bool {
    let dos = super::text::geometry(bus).is_some()
        || (bus.mouse.installed && bus.mouse.hide_counter <= 0);
    (!bus.voodoo_output() && dos) || draws_windows_cursor(bus)
}

/// Whether `draw_cursors` draws a cursor of the built-in Windows, which
/// then stands for the host's pointer over the picture.
pub fn draws_windows_cursor(bus: &Bus) -> bool {
    shown_windows_cursors(bus).next().is_some()
}

/// Whether the host's pointer is to be hidden over the picture: where
/// the built-in Windows draws its cursor, which stands for it, and where
/// a program has hidden Windows' cursor, as a real PC then shows no
/// pointer but the one the program may draw itself.
pub fn hides_host_pointer(bus: &Bus) -> bool {
    draws_windows_cursor(bus) || cursor::hidden(&bus.win32)
}

/// What `draw_cursors` draws from, as one number: where it would draw the
/// same, the number is the same.
pub fn cursors_key(bus: &Bus, cursor_visible: bool) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bus.voodoo_output().hash(&mut h);
    if let Some(g) = super::text::geometry(bus) {
        (g.cols, g.rows, g.font_h, g.x_scale, g.y_scale, g.cell_w(), g.cell_h()).hash(&mut h);
        if bus.boot.is_some() && bus.vga.adapter.ega_bios() {
            crtc_cursor(bus, g.cols).hash(&mut h);
        } else {
            let page = bus.read_8(0x0462).min(7) as usize;
            let shape = if bus.vga.adapter.ega_bios() { crtc_shape(bus) } else { bus.read_16(0x0460) };
            (bus.read_8(0x0450 + page * 2), bus.read_8(0x0451 + page * 2), shape).hash(&mut h);
        }
        cursor_visible.hash(&mut h);
    }
    if bus.mouse.installed && bus.mouse.hide_counter <= 0 {
        (bus.mouse.virtual_screen(bus), bus.mouse.x, bus.mouse.y).hash(&mut h);
        (bus.mouse.graphics_cursor, bus.mouse.text_cursor).hash(&mut h);
        if bus.mouse.graphics_cursor.is_some() {
            // The mode's pixels set the shape's scale (`mouse_cursor`).
            bus.adapter_display_size().hash(&mut h);
        }
    }
    for (image, at) in shown_windows_cursors(bus) {
        (cursor::screen_size(&bus.win32), at, image).hash(&mut h);
    }
    h.finish()
}

/// The cursor as the CRTC has it on a booted machine, whose BIOS data area
/// may not be the one the machine on the screen has (a DOS box's under
/// Windows): its column and row from the Cursor Location registers (0Eh,
/// 0Fh) less the Start Address (0Ch, 0Dh), and its shape (0Ah, 0Bh) as BDA
/// 0460h keeps it.
fn crtc_cursor(bus: &Bus, cols: usize) -> (usize, usize, u16) {
    let crtc = &bus.vga.crtc_regs;
    let location = (crtc[0x0E] as usize) << 8 | crtc[0x0F] as usize;
    let start = (crtc[0x0C] as usize) << 8 | crtc[0x0D] as usize;
    let offset = location.wrapping_sub(start) & 0x3FFF;
    let cols = cols.max(1);
    (offset % cols, offset / cols, crtc_shape(bus))
}

/// The cursor's shape in the CRTC's Cursor Start and End (0Ah, 0Bh), as BDA
/// 0460h keeps one.
fn crtc_shape(bus: &Bus) -> u16 {
    let crtc = &bus.vga.crtc_regs;
    (crtc[0x0A] as u16) << 8 | (crtc[0x0B] & 0x1F) as u16
}

/// Convert mouse coordinates in the picture's pixels (`frame`'s, as the
/// front end's window or canvas shows it) into the driver's virtual
/// coordinate system (see `MouseState::virtual_extent`).
pub fn frame_to_mouse(bus: &Bus, frame: &Frame, (x, y): (i32, i32)) -> (i32, i32) {
    let (w, h) = (frame.width as i32, frame.height as i32);
    let px = x.clamp(0, w - 1);
    let py = y.clamp(0, h - 1);

    let (virt_w, virt_h) = bus.mouse.virtual_screen(bus);

    let vx = (px as i64 * virt_w as i64 / w as i64) as i32;
    let vy = (py as i64 * virt_h as i64 / h as i64) as i32;
    (vx.clamp(0, virt_w - 1), vy.clamp(0, virt_h - 1))
}

/// Convert a position in screenshot pixels (`frame_size`, as
/// `/api/input/mouse` takes it) into the driver's virtual coordinates
/// (see `position_to_mouse`).
pub fn screen_to_mouse(bus: &Bus, at: (i32, i32)) -> (i32, i32) {
    position_to_mouse(bus, super::frame_size(bus), at)
}

/// Convert a position on a picture of `w` x `h` pixels into the driver's
/// virtual coordinates, for input that names the place the pointer goes
/// to: `/api/input/mouse`'s, or a finger on a touchscreen. A range of
/// 2048 and up, which `virtual_screen` leaves out for programs that steer
/// by motion, is spanned to its last pixel: a position has to reach the
/// whole range, such as Allegro's eight virtual pixels to a screen pixel.
/// The rows of the driver's whole-mode range that the CRTC doesn't show
/// are left out, as `frame_to_mouse` leaves them
/// (`MouseState::leaves_out_rows`).
pub fn position_to_mouse(bus: &Bus, (w, h): (u32, u32), (x, y): (i32, i32)) -> (i32, i32) {
    let (w, h) = (w as i32, h as i32);
    let px = x.clamp(0, w - 1);
    let py = y.clamp(0, h - 1);
    let (virt_w, virt_h) = bus.mouse.virtual_screen(bus);
    let max_y = if bus.mouse.leaves_out_rows(bus) {
        virt_h - 1
    } else {
        bus.mouse.max_y
    };
    let axis = |pixel: i32, size: i32, extent: i32, max: i32| {
        if max >= extent {
            (pixel as i64 * max as i64 / (size - 1).max(1) as i64) as i32
        } else {
            (pixel as i64 * extent as i64 / size as i64) as i32
        }
    };
    (axis(px, w, virt_w, bus.mouse.max_x), axis(py, h, virt_h, max_y))
}

/// Where the driver's virtual pixel (`x`, `y`) is on the picture, in
/// frame pixels: the middle of it (see `frame_to_mouse`).
pub fn mouse_to_frame(bus: &Bus, frame: &Frame, (x, y): (i32, i32)) -> (f64, f64) {
    let (virt_w, virt_h) = bus.mouse.virtual_screen(bus);
    let fx = (x as f64 + 0.5) * frame.width as f64 / virt_w.max(1) as f64;
    let fy = (y as f64 + 0.5) * frame.height as f64 / virt_h.max(1) as f64;
    (fx.clamp(0.0, frame.width as f64 - 0.5), fy.clamp(0.0, frame.height as f64 - 0.5))
}

/// A motion of (`dx`, `dy`) frame pixels in the mouse driver's virtual
/// pixels (see `frame_to_mouse`).
pub fn frame_motion_to_mouse(bus: &Bus, frame: &Frame, (dx, dy): (f64, f64)) -> (f64, f64) {
    let (virt_w, virt_h) = bus.mouse.virtual_screen(bus);
    (dx * virt_w as f64 / frame.width.max(1) as f64, dy * virt_h as f64 / frame.height.max(1) as f64)
}

/// Classic Microsoft-style arrow cursor as a 16x16 bitmap. 1 = white pixel,
/// 2 = black outline, 0 = transparent. Hotspot is (0,0).
const CURSOR_ARROW: [[u8; 16]; 16] = [
    [2,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0],
    [2,2,0,0,0,0,0,0,0,0,0,0,0,0,0,0],
    [2,1,2,0,0,0,0,0,0,0,0,0,0,0,0,0],
    [2,1,1,2,0,0,0,0,0,0,0,0,0,0,0,0],
    [2,1,1,1,2,0,0,0,0,0,0,0,0,0,0,0],
    [2,1,1,1,1,2,0,0,0,0,0,0,0,0,0,0],
    [2,1,1,1,1,1,2,0,0,0,0,0,0,0,0,0],
    [2,1,1,1,1,1,1,2,0,0,0,0,0,0,0,0],
    [2,1,1,1,1,1,1,1,2,0,0,0,0,0,0,0],
    [2,1,1,1,1,1,2,2,2,2,0,0,0,0,0,0],
    [2,1,1,2,1,1,2,0,0,0,0,0,0,0,0,0],
    [2,1,2,0,2,1,1,2,0,0,0,0,0,0,0,0],
    [2,2,0,0,2,1,1,2,0,0,0,0,0,0,0,0],
    [0,0,0,0,0,2,1,1,2,0,0,0,0,0,0,0],
    [0,0,0,0,0,2,1,1,2,0,0,0,0,0,0,0],
    [0,0,0,0,0,0,2,2,2,0,0,0,0,0,0,0],
];

/// Draw `shape`, a cursor the program defined (INT 33h AX=0009h), where
/// `mouse` says: where the screen mask's bit is 0 the pixels are cleared
/// to black, and where the cursor mask's is 1 they are XORed with white,
/// so pixels both masks leave set are inverted.
fn draw_mouse_cursor(frame: &mut Frame, mouse: &MouseCursor, shape: &GraphicsCursor) {
    let (w, h) = (frame.width as i32, frame.height as i32);
    let (sx, sy) = mouse.scale;
    for (row, (&screen, &cursor)) in shape.screen.iter().zip(&shape.cursor).enumerate() {
        for col in 0..16 {
            let bit = 0x8000u16 >> col;
            let (and, xor) = (screen & bit != 0, cursor & bit != 0);
            if and && !xor {
                continue;
            }
            let (left, top) = (mouse.x + col * sx, mouse.y + row as i32 * sy);
            for y in (top..top + sy).filter(|y| (0..h).contains(y)) {
                for x in (left..left + sx).filter(|x| (0..w).contains(x)) {
                    let at = (y * w + x) as usize * 4;
                    frame.mark_overlay(x as usize, y as usize);
                    for c in &mut frame.rgba[at..at + 3] {
                        *c = if and { *c } else { 0 } ^ if xor { 0xFF } else { 0 };
                    }
                }
            }
        }
    }
}

fn draw_default_mouse_cursor(frame: &mut Frame, origin_x: i32, origin_y: i32) {
    let (w, h) = (frame.width as i32, frame.height as i32);
    for (row_idx, row) in CURSOR_ARROW.iter().enumerate() {
        for (col_idx, &cell) in row.iter().enumerate() {
            if cell == 0 {
                continue;
            }
            let x = origin_x + col_idx as i32;
            let y = origin_y + row_idx as i32;
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            let idx = (y * w + x) as usize * 4;
            frame.mark_overlay(x as usize, y as usize);
            let (r, g, b) = if cell == 1 {
                (0xFF, 0xFF, 0xFF)
            } else {
                (0x00, 0x00, 0x00)
            };
            frame.rgba[idx] = r;
            frame.rgba[idx + 1] = g;
            frame.rgba[idx + 2] = b;
        }
    }
}
