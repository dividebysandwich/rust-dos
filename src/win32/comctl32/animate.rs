//! The animation control (SysAnimate32): it plays the frames of a silent
//! AVI clip, from a resource of type "AVI" or a file, uncompressed or
//! RLE8 as Windows' COMCTL32 takes them, at the rate the clip's header
//! gives. Setups show their file copy with one.
//!
//! ACS_CENTER draws the frames in the middle of the window, which keeps
//! its size; without it, opening a clip sizes the window to the frames.
//! ACS_TRANSPARENT draws the pixels of the colour of the first drawn
//! frame's top left pixel in the brush the parent gives for
//! WM_CTLCOLORSTATIC, and ACS_AUTOPLAY plays the clip over and over as
//! soon as it is opened. The window paints nothing over its background
//! until a frame is drawn, and erases with the parent's brush whatever
//! its style. The parent hears of a start and a stop through WM_COMMAND
//! with ACN_START and ACN_STOP. Clicks go through the control to the
//! window under it (HTTRANSPARENT). Windows plays the clip on a thread
//! of its own unless ACS_TIMER is set; here a timer always does, which
//! draws the same frames. With `window_timers=win98` it comes at the ticks
//! of window timers if ACS_TIMER is set, and at the clip's own pace
//! otherwise, as the thread doesn't wait for the ticks. On Windows 98 SE
//! the thread's frames took 14 to 23 ms more than the clip asks for, on
//! average, which may be the drawing (fixtures/probe-window-timers).
//!
//! Ported from Wine's animate.c:
//!
//! Copyright 1998, 1999 Eric Kohl
//! Copyright 1999 Eric Pouech
//!
//! This library is free software; you can redistribute it and/or modify
//! it under the terms of the GNU Lesser General Public License as
//! published by the Free Software Foundation; either version 2.1 of the
//! License, or (at your option) any later version.

use super::script::{Arg, Ctx, Op, Script};
use super::{ANIMATE, DRAW, invalidate, paint_script, state};
use crate::cpu::Cpu;
use crate::win32::gdi32::draw::{self, Source};
use crate::win32::gdi32::surface::{Surface, dib_stride};
use crate::win32::gdi32::{self, Rect};
use crate::win32::kernel32;
use crate::win32::user32::input::HTTRANSPARENT;
use crate::win32::user32::message::{
    WM_COMMAND, WM_CREATE, WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND, WM_NCHITTEST, WM_PAINT,
    WM_SIZE, WM_TIMER,
};
use crate::win32::user32::window::{SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER};
use crate::win32::user32::{self, defwnd};
use crate::win32::vfw::avi;

const WM_PRINTCLIENT: u32 = 0x0318;

const ACM_OPENA: u32 = 0x0464;
const ACM_PLAY: u32 = 0x0465;
const ACM_STOP: u32 = 0x0466;
const ACM_OPENW: u32 = 0x0467;
const ACM_ISPLAYING: u32 = 0x0468;

const ACS_CENTER: u32 = 0x01;
const ACS_TRANSPARENT: u32 = 0x02;
const ACS_AUTOPLAY: u32 = 0x04;
const ACS_TIMER: u32 = 0x08;

const ACN_START: u32 = 1;
const ACN_STOP: u32 = 2;

const BI_RGB: u32 = 0;
const BI_RLE8: u32 = 1;
const SRCCOPY: u32 = 0x00CC_0020;

/// The timer that plays the clip.
const ID_TIMER: u32 = 1;
/// The longest clip read, which keeps a damaged size from asking for
/// gigabytes. Windows' own clips are a few kilobytes.
const MAX_FILE: usize = 16 << 20;
/// The largest frame, in pixels.
const MAX_PIXELS: u64 = 4096 * 4096;

/// The continuations: painting and erasing with the parent's brush.
const T_PAINT: u16 = 1;
const T_ERASE: u16 = 2;

/// What an animation control keeps.
#[derive(Clone, Debug, Default)]
pub struct Animate {
    /// The clip's bytes, empty while none is open.
    pub data: Vec<u8>,
    /// Where each frame's chunk is in `data`, and its size.
    pub frames: Vec<(u32, u32)>,
    pub width: i32,
    pub height: i32,
    pub bpp: u32,
    /// BI_RGB or BI_RLE8.
    pub compression: u32,
    /// The colour table, as COLORREFs.
    pub colors: Vec<u32>,
    /// dwMicroSecPerFrame.
    pub frame_us: u32,
    /// The picture, as a bottom-up DIB's bits: each frame is drawn over
    /// the one before, as an RLE8 frame only changes some pixels.
    pub picture: Vec<u8>,
    /// The next frame to draw, and the frames and repeats played.
    pub current: u32,
    pub from: u32,
    pub to: u32,
    /// Repeats left: -1 for ever.
    pub repeat: i32,
    pub playing: bool,
    /// The colour ACS_TRANSPARENT leaves out, taken from the first frame
    /// drawn into the picture: None until then, when nothing is painted.
    pub transparent: Option<u32>,
}

crate::state_fields!(Animate {
    data,
    frames,
    width,
    height,
    bpp,
    compression,
    colors,
    frame_us,
    picture,
    current,
    from,
    to,
    repeat,
    playing,
    transparent
});

fn get(cpu: &mut Cpu, hwnd: u32) -> Option<&mut Animate> {
    state(cpu).animate.get_mut(&hwnd)
}

/// Whether the timer `id` of the window `hwnd` plays a clip that Windows
/// plays on a thread, and so doesn't wait for the ticks of window timers.
pub(crate) fn plays_on_a_thread(cpu: &mut Cpu, hwnd: u32, id: u32) -> bool {
    id == ID_TIMER
        && get(cpu, hwnd).is_some_and(|a| a.playing)
        && super::style(cpu, hwnd) & ACS_TIMER == 0
}

/// The clip's frames, size and format, from its bytes: None if it isn't
/// an AVI file with a video stream that this control plays.
fn load(data: Vec<u8>) -> Option<Animate> {
    let len = u32::try_from(data.len()).ok()?;
    let mut read = |at: u32, count: u32| {
        let start = (at as usize).min(data.len());
        let end = (start + count as usize).min(data.len());
        Some(data[start..end].to_vec())
    };
    let file = avi::parse(len, &mut read).ok()?;
    let video = u32::from_le_bytes(*b"vids");
    let stream = file.streams.iter().find(|s| s.kind() == video)?;
    let info = &stream.format;
    let word = |at: usize| Some(u32::from_le_bytes(info.get(at..at + 4)?.try_into().ok()?));
    let width = word(4)? as i32;
    let height = word(8)? as i32;
    let bpp = u16::from_le_bytes(info.get(14..16)?.try_into().ok()?) as u32;
    let compression = word(16)?;
    let fits = width > 0 && height > 0 && (width as u64) * (height as u64) <= MAX_PIXELS;
    let format = matches!(
        (compression, bpp),
        (BI_RLE8, 8) | (BI_RGB, 1 | 4 | 8 | 16 | 24 | 32)
    );
    if !fits || !format {
        return None;
    }
    let colors = if bpp <= 8 {
        let header = word(0)?.clamp(40, 0x1000) as usize;
        let used = word(32)? as usize;
        let count = if used == 0 { 1 << bpp } else { used.min(256) };
        info.get(header..)
            .unwrap_or_default()
            .as_chunks::<4>()
            .0
            .iter()
            .take(count)
            .map(|&[b, g, r, _]| r as u32 | (g as u32) << 8 | (b as u32) << 16)
            .collect()
    } else {
        Vec::new()
    };
    let frames = stream.chunks.iter().map(|c| (c.offset, c.size)).collect();
    let frame_us = file
        .main
        .get(..4)
        .map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
    let picture = vec![0; dib_stride(width, bpp) * height as usize];
    Some(Animate {
        data,
        frames,
        width,
        height,
        bpp,
        compression,
        colors,
        frame_us,
        picture,
        ..Animate::default()
    })
}

/// Draw the RLE8 codes `codes` over `picture`, the bits of a bottom-up
/// DIB `width` by `height`: pixels they skip keep what they had.
fn rle8(picture: &mut [u8], width: i32, height: i32, codes: &[u8]) {
    let stride = dib_stride(width, 8);
    let (w, h) = (width as usize, height as usize);
    let (mut x, mut y) = (0usize, 0usize);
    let mut put = |x: usize, y: usize, c: u8| {
        if x < w && y < h {
            picture[y * stride + x] = c;
        }
    };
    let mut i = 0;
    while i + 1 < codes.len() {
        let (n, c) = (codes[i] as usize, codes[i + 1]);
        i += 2;
        if n > 0 {
            for _ in 0..n {
                put(x, y, c);
                x += 1;
            }
            continue;
        }
        match c {
            0 => {
                x = 0;
                y += 1;
            }
            1 => break,
            2 => {
                let (Some(&dx), Some(&dy)) = (codes.get(i), codes.get(i + 1)) else {
                    break;
                };
                i += 2;
                x += dx as usize;
                y += dy as usize;
            }
            run => {
                let run = run as usize;
                for &c in codes.iter().skip(i).take(run) {
                    put(x, y, c);
                    x += 1;
                }
                i += run + (run & 1);
            }
        }
    }
}

/// Draw frame `n` into the picture.
fn decode(a: &mut Animate, n: u32) {
    let Some(&(offset, size)) = a.frames.get(n as usize) else {
        return;
    };
    let start = (offset as usize).min(a.data.len());
    let end = (start + size as usize).min(a.data.len());
    let codes = &a.data[start..end];
    if a.compression == BI_RLE8 {
        rle8(&mut a.picture, a.width, a.height, codes);
    } else if codes.len() >= a.picture.len() {
        // An empty chunk repeats the frame before.
        let len = a.picture.len();
        a.picture.copy_from_slice(&codes[..len]);
    }
}

/// The picture as a surface, its top row first.
fn surface(a: &Animate) -> Surface {
    let masks = gdi32::surface::default_masks(a.bpp);
    let mut s = Surface::memory(a.width, a.height, a.bpp, a.colors.clone(), masks);
    let stride = s.stride;
    for (row, bits) in a.picture.chunks_exact(stride).rev().enumerate() {
        s.data[row * stride..(row + 1) * stride].copy_from_slice(bits);
    }
    s
}

/// The colour of a pixel of a surface `surface` made: a COLORREF for 8
/// bits and fewer, else its bits.
fn pixel(s: &Surface, x: usize, y: usize) -> u32 {
    let row = &s.data[y * s.stride..];
    let index = match s.bpp {
        1 => (row[x / 8] >> (7 - x % 8)) & 1,
        4 => (row[x / 2] >> if x.is_multiple_of(2) { 4 } else { 0 }) & 15,
        8 => row[x],
        bpp => {
            let size = bpp as usize / 8;
            let mut b = [0u8; 4];
            b[..size].copy_from_slice(&row[x * size..x * size + size]);
            return u32::from_le_bytes(b);
        }
    };
    s.colors.get(index as usize).copied().unwrap_or(0)
}

/// Where frames `width` by `height` go in the window: its middle with
/// ACS_CENTER.
fn place(cpu: &mut Cpu, hwnd: u32, width: i32, height: i32) -> (i32, i32) {
    if super::style(cpu, hwnd) & ACS_CENTER == 0 {
        return (0, 0);
    }
    let c = super::client(cpu, hwnd);
    ((c.width() - width) / 2, (c.height() - height) / 2)
}

/// Paint the picture on `hdc`, the transparent colour's pixels in
/// `brush` (0: the DC's own) with ACS_TRANSPARENT. Before the first
/// frame is drawn into it there is nothing to paint, as in Wine's
/// ANIMATE_Paint, which leaves the window to DefWindowProc until then.
pub fn draw(cpu: &mut Cpu, hwnd: u32, hdc: u32, brush: u32) {
    let Some(a) = state(cpu).animate.get(&hwnd) else {
        return;
    };
    let Some(key) = a.transparent else {
        return;
    };
    let s = surface(a);
    let (width, height) = (a.width, a.height);
    let (x, y) = place(cpu, hwnd, width, height);
    let Some(dc) = gdi32::gdi(cpu).dc(hdc).cloned() else {
        return;
    };
    let drawn = if super::style(cpu, hwnd) & ACS_TRANSPARENT != 0 {
        let brush = if brush != 0 { brush } else { dc.attrs.brush };
        let frame = Rect::new(x, y, x + width, y + height);
        super::gfx::fill(cpu, hdc, frame, brush);
        let (w, h) = (width as usize, height as usize);
        let mask = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| pixel(&s, x, y) != key)
            .collect();
        Some(mask)
    } else {
        None
    };
    let (x0, y0) = dc.to_device(x, y);
    let (w, h) = (width, height);
    let source = Source {
        surface: s,
        bk_color: 0xFF_FFFF,
        bk_through: None,
        origin: (0, 0),
        drawn,
    };
    draw::blit_from(
        cpu,
        hdc,
        (x0, y0, x0 + w, y0 + h),
        Some((source, (0, 0, w, h))),
        SRCCOPY,
    );
}

/// The parent, which the control tells of its starts and stops and asks
/// for its brush.
fn notify_window(cpu: &mut Cpu, hwnd: u32) -> u32 {
    super::parent(cpu, hwnd)
}

/// Add to `s` the request for the parent's brush, if `ask`, and the
/// continuation `then` with `hdc`.
fn with_brush(cpu: &mut Cpu, s: &mut Script, hwnd: u32, hdc: u32, then: u16, ask: bool) {
    let parent = notify_window(cpu, hwnd);
    if ask && parent != 0 {
        s.send(cpu, parent, WM_CTLCOLORSTATIC, Arg::V(hdc), Arg::V(hwnd))
            .then(then, &[hdc, 1]);
    } else {
        s.then(then, &[hdc, 0]);
    }
}

/// The continuations: painting, with the parent's brush.
pub fn then(cpu: &mut Cpu, id: u16, c: &mut Ctx) -> Vec<Op> {
    let hwnd = c.hwnd;
    match id {
        DRAW if c.last != 0 => {
            let mut s = Script::new(hwnd);
            let ask = super::style(cpu, hwnd) & ACS_TRANSPARENT != 0;
            with_brush(cpu, &mut s, hwnd, c.last, T_PAINT, ask);
            s.ops
        }
        T_PAINT | T_ERASE => {
            let (hdc, asked) = (c.word(0), c.word(1) != 0);
            let brush = if asked { c.last } else { 0 };
            if id == T_PAINT {
                draw(cpu, hwnd, hdc, brush);
            } else {
                erase(cpu, hwnd, hdc, brush);
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// Fill the window with `brush`, or the DC's own.
fn erase(cpu: &mut Cpu, hwnd: u32, hdc: u32, brush: u32) {
    let brush = if brush != 0 {
        brush
    } else {
        gdi32::gdi(cpu).dc(hdc).map_or(0, |d| d.attrs.brush)
    };
    let r = super::client(cpu, hwnd);
    super::gfx::fill(cpu, hdc, r, brush);
}

/// Tell the parent of a start or a stop.
fn notify(cpu: &mut Cpu, hwnd: u32, code: u32) {
    let parent = notify_window(cpu, hwnd);
    if parent == 0 {
        return;
    }
    let id = super::id_of(cpu, hwnd) & 0xFFFF;
    let wp = id | code << 16;
    user32::message::post_message(cpu, &[parent, WM_COMMAND, wp, hwnd]);
}

/// Stop playing, telling the parent if it was.
fn stop(cpu: &mut Cpu, hwnd: u32) {
    let Some(a) = get(cpu, hwnd) else {
        return;
    };
    if !std::mem::replace(&mut a.playing, false) {
        return;
    }
    user32::message::kill_timer(cpu, &[hwnd, ID_TIMER]);
    notify(cpu, hwnd, ACN_STOP);
}

/// Draw the next frame (ANIMATE_DrawFrame): into the picture, then on
/// the screen through WM_PAINT. After the last, the clip starts over,
/// or stops when its repeats are done.
fn next_frame(cpu: &mut Cpu, s: &mut Script, hwnd: u32) {
    let Some(a) = get(cpu, hwnd) else {
        return;
    };
    let n = a.current;
    decode(a, n);
    // The colour is taken even without ACS_TRANSPARENT, as the style may
    // change later.
    if a.transparent.is_none() {
        a.transparent = Some(pixel(&surface(a), 0, 0));
    }
    let mut done = false;
    if a.current >= a.to {
        a.current = a.from;
        if a.repeat != -1 {
            a.repeat -= 1;
            done = a.repeat == 0;
        }
    } else {
        a.current += 1;
    }
    invalidate(cpu, hwnd, false);
    s.user(cpu, "UpdateWindow", &[hwnd]);
    if done {
        stop(cpu, hwnd);
    }
}

/// ACM_PLAY: frames `from` to `to` (0xFFFF: the last), `repeat` times
/// (-1: for ever). From and to the same frame only shows it.
fn play(cpu: &mut Cpu, s: &mut Script, hwnd: u32, repeat: i32, from: u32, to: u32) -> bool {
    let Some(a) = get(cpu, hwnd) else {
        return false;
    };
    if a.data.is_empty() {
        return false;
    }
    if a.playing {
        return true;
    }
    let total = a.frames.len() as u32;
    let to = if to == 0xFFFF {
        total.saturating_sub(1)
    } else {
        to
    };
    // Wine's ANIMATE_Play refuses a range that runs backwards, which
    // would otherwise play frame `from` over and over.
    if from > to || to >= total {
        return false;
    }
    (a.from, a.to, a.repeat, a.current) = (from, to, repeat, from);
    if from == to {
        next_frame(cpu, s, hwnd);
        return true;
    }
    a.playing = true;
    let ms = a.frame_us / 1000;
    user32::message::set_timer(cpu, &[hwnd, ID_TIMER, ms, 0]);
    notify(cpu, hwnd, ACN_START);
    next_frame(cpu, s, hwnd);
    true
}

/// The clip ACM_OPEN names: a resource of type "AVI" of `module` (0:
/// the program that made the control), else for a string a file.
fn read_clip(cpu: &mut Cpu, hwnd: u32, module: u32, name: u32, wide: bool) -> Option<Vec<u8>> {
    let module = if module != 0 {
        module
    } else {
        user32::user(cpu).window(hwnd).map_or(0, |w| w.instance)
    };
    let found = if wide {
        kernel32::named_resource_data_w(cpu, module, "AVI", name)
    } else {
        kernel32::named_resource_data(cpu, module, "AVI", name)
    };
    if let Some(Ok((at, size))) = found {
        let mut data = vec![0; (size as usize).min(MAX_FILE)];
        cpu.bus.guest_read_bytes(at, &mut data);
        return (!cpu.bus.guest_faulted()).then_some(data);
    }
    if name < 0x1_0000 {
        return None;
    }
    let bytes = if wide {
        super::tooltips::read_wide(cpu, name, 260)
    } else {
        cpu.bus.guest_read_asciiz(name, 260)
    };
    let path = crate::dosstr::from_bytes(&bytes);
    let data = kernel32::files::read_whole(cpu, &path).ok()?;
    (data.len() <= MAX_FILE).then_some(data)
}

/// ACM_OPEN: close the clip open, then open `name`, if it isn't 0.
fn open(cpu: &mut Cpu, hwnd: u32, module: u32, name: u32, wide: bool) -> Option<u32> {
    stop(cpu, hwnd);
    if let Some(a) = get(cpu, hwnd) {
        *a = Animate::default();
    }
    invalidate(cpu, hwnd, true);
    if name == 0 {
        return Some(0);
    }
    let Some(clip) = read_clip(cpu, hwnd, module, name, wide).and_then(load) else {
        return Some(0);
    };
    let (width, height) = (clip.width as u32, clip.height as u32);
    state(cpu).animate.insert(hwnd, clip);
    let style = super::style(cpu, hwnd);
    let mut s = Script::new(hwnd);
    if style & ACS_CENTER == 0 {
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        s.user(cpu, "SetWindowPos", &[hwnd, 0, 0, 0, width, height, flags]);
    }
    if style & ACS_AUTOPLAY != 0 {
        play(cpu, &mut s, hwnd, -1, 0, 0xFFFF);
    }
    s.ret(1);
    super::script::run(cpu, ANIMATE, s)
}

/// The animation control's window procedure.
pub fn proc_(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        unreachable!()
    };
    if msg == WM_CREATE {
        state(cpu).animate.insert(hwnd, Animate::default());
        return Some(0);
    }
    if !state(cpu).animate.contains_key(&hwnd) {
        return defwnd::def_window_proc(cpu, args);
    }
    match msg {
        WM_DESTROY => {
            if state(cpu).animate.remove(&hwnd).is_some_and(|a| a.playing) {
                user32::message::kill_timer(cpu, &[hwnd, ID_TIMER]);
            }
            defwnd::def_window_proc(cpu, args)
        }
        WM_NCHITTEST => Some(HTTRANSPARENT),
        WM_ERASEBKGND => {
            // The parent's brush whatever the style, as in Wine's
            // ANIMATE_EraseBackground, so a dialog's colour surrounds a
            // centred clip.
            let mut s = Script::new(hwnd);
            with_brush(cpu, &mut s, hwnd, wp, T_ERASE, true);
            s.ret(1);
            super::script::run(cpu, ANIMATE, s)
        }
        WM_PAINT | WM_PRINTCLIENT => {
            if wp == 0 {
                return super::script::run(cpu, ANIMATE, paint_script(cpu, hwnd));
            }
            let mut s = Script::new(hwnd);
            let ask = super::style(cpu, hwnd) & ACS_TRANSPARENT != 0;
            with_brush(cpu, &mut s, hwnd, wp, T_PAINT, ask);
            s.ret(0);
            super::script::run(cpu, ANIMATE, s)
        }
        WM_TIMER => {
            if wp != ID_TIMER || !get(cpu, hwnd).is_some_and(|a| a.playing) {
                return Some(0);
            }
            let mut s = Script::new(hwnd);
            next_frame(cpu, &mut s, hwnd);
            s.ret(0);
            super::script::run(cpu, ANIMATE, s)
        }
        WM_SIZE => {
            if super::style(cpu, hwnd) & ACS_CENTER != 0 {
                invalidate(cpu, hwnd, true);
            }
            defwnd::def_window_proc(cpu, args)
        }
        ACM_OPENA | ACM_OPENW => open(cpu, hwnd, wp, lp, msg == ACM_OPENW),
        ACM_PLAY => {
            let mut s = Script::new(hwnd);
            let (from, to) = (lp & 0xFFFF, lp >> 16);
            let played = play(cpu, &mut s, hwnd, wp as i32, from, to);
            s.ret(played as u32);
            super::script::run(cpu, ANIMATE, s)
        }
        ACM_STOP => {
            if get(cpu, hwnd).is_none_or(|a| a.data.is_empty()) {
                return Some(0);
            }
            stop(cpu, hwnd);
            Some(1)
        }
        ACM_ISPLAYING => Some(get(cpu, hwnd).is_some_and(|a| a.playing) as u32),
        _ => defwnd::def_window_proc(cpu, args),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rle8_draws_runs_and_literals_and_skips_with_deltas() {
        // 4 by 2: a run of one 5 and the literal 7 8 6 (with its pad) on
        // the bottom row, the end of the row, a delta of one pixel right,
        // and one 9. A literal has at least 3 bytes: 0 2 is the delta.
        let mut picture = vec![1; 8];
        let codes = [1, 5, 0, 3, 7, 8, 6, 0, 0, 0, 0, 2, 1, 0, 1, 9, 0, 1];
        rle8(&mut picture, 4, 2, &codes);
        assert_eq!(picture, [5, 7, 8, 6, 1, 9, 1, 1]);
    }

    #[test]
    fn rle8_skips_the_pad_of_an_odd_literal() {
        // 3 by 2: the literal 1 2 3 and its pad byte, then a run of two 4s
        // that the end of the row moves up.
        let mut picture = vec![0; 8];
        let codes = [0, 3, 1, 2, 3, 0xEE, 0, 0, 2, 4, 0, 1];
        rle8(&mut picture, 3, 2, &codes);
        assert_eq!(picture, [1, 2, 3, 0, 4, 4, 0, 0]);
    }
}
