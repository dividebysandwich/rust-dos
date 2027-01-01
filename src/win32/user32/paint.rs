//! Painting: the DCs USER gives windows, update regions and WM_PAINT,
//! the desktop on the VBE screen, scrolling, and the drawing functions
//! of USER (FillRect, DrawEdge, DrawFrameControl, DrawIconEx).
//!
//! A window's update region is kept in window coordinates, so that it
//! covers the frame as well as the client area: what lies outside the
//! client area needs WM_NCPAINT. Visible regions are worked out when a
//! DC draws, from the tree as it is then, so moving a window changes
//! nothing here but what it uncovers and what it shows.
//!
//! As on real Windows 98 and Windows 11, sizing a window or giving it a
//! region leaves the update region alone, even where it no longer lies
//! inside the window: grown back, the window still has it to paint.
//! Validating clips it instead (`validated_area`), and GetUpdateRect and
//! GetUpdateRgn only report the part that can show (`shown_client`).
//!
//! The desktop is on the screen once a window shows or a program draws
//! there: the display goes to the VBE mode of the screen's size at 32
//! bits a pixel, and back to text when the last window goes.

use super::message::{WM_ERASEBKGND, WM_MOVE, WM_NCPAINT, WM_PAINT};
use super::sysparams::{self, COLOR_BACKGROUND, COLOR_BTNFACE, COLOR_WINDOW};
use super::window::{
    SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOREDRAW, SWP_NOSIZE, SWP_NOZORDER, WS_CHILD,
    WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_TRANSPARENT, WS_MAXIMIZE, WS_MINIMIZE, WS_VISIBLE,
    Window, send,
};
use super::{
    DESKTOP, ERROR_INVALID_WINDOW_HANDLE, FALSE, State, TRUE, address_of, set_error, user,
};
use crate::cpu::Cpu;
use crate::win32::gdi32::dc::{
    DCX_CACHE, DCX_CLIPCHILDREN, DCX_CLIPSIBLINGS, DCX_EXCLUDERGN, DCX_INTERSECTRGN,
    DCX_PARENTCLIP, DCX_RELEASED, DCX_USESTYLE, DCX_WINDOW, WINDOW,
};
use crate::win32::gdi32::{self, Rect, Region, draw};
use crate::win32::task::{self, Next, Task};
use crate::win32::thread;

/// RedrawWindow's flags.
pub const RDW_INVALIDATE: u32 = 0x0001;
pub const RDW_INTERNALPAINT: u32 = 0x0002;
pub const RDW_ERASE: u32 = 0x0004;
pub const RDW_VALIDATE: u32 = 0x0008;
pub const RDW_NOINTERNALPAINT: u32 = 0x0010;
pub const RDW_NOERASE: u32 = 0x0020;
pub const RDW_NOCHILDREN: u32 = 0x0040;
pub const RDW_ALLCHILDREN: u32 = 0x0080;
pub const RDW_UPDATENOW: u32 = 0x0100;
pub const RDW_ERASENOW: u32 = 0x0200;
pub const RDW_FRAME: u32 = 0x0400;
pub const RDW_NOFRAME: u32 = 0x0800;
/// Not Windows': RDW_ERASENOW goes down only from windows that have
/// WS_CLIPCHILDREN, as in a window that is shown (`clips_children`).
pub const RDW_CLIPPED_CHILDREN: u32 = 0x8000_0000;

/// What a window's update needs besides WM_PAINT (`Window::paint`):
/// WM_ERASEBKGND, WM_NCPAINT, a WM_PAINT without an update region
/// (RDW_INTERNALPAINT).
pub const PAINT_ERASE: u32 = 0x01;
pub const PAINT_FRAME: u32 = 0x02;
pub const PAINT_INTERNAL: u32 = 0x04;
/// The window didn't do the last erase that USER asked it for: its
/// WM_ERASEBKGND returned 0 to BeginPaint, to a show, to RDW_ERASENOW, or to
/// GetUpdateRect or GetUpdateRgn. Every BeginPaint reports that as fErase,
/// also with nothing to paint, until such a WM_ERASEBKGND returns nonzero or
/// one is due that has nothing to erase on. Validating the window or hiding
/// it doesn't end it (but see `before_310`). No erase is sent again for it,
/// and a WM_ERASEBKGND that a program sends itself doesn't count
/// (fixtures/probe-erase-again on Windows 98 SE). Diablo's STORM.DLL relies
/// on fErase: it draws a control only when that is set, which it gets by
/// taking the class brush away for BeginPaint, and the menus' animations
/// invalidate without an erase.
pub const PAINT_DELAYED_ERASE: u32 = 0x08;
/// `PAINT_DELAYED_ERASE` in the states of older versions, from 1.9.5 on, for
/// an erase that BeginPaint sent (`after_load`).
const PAINT_OLD_DELAYED_ERASE: u32 = 0x10;
/// BeginPaint ran during the enclosing DispatchMessageA(WM_PAINT), so
/// `pending_erase` does not immediately erase damage added afterwards
/// (fixtures/probe-child-zorder, C8). `PAINT_IN_DISPATCH` scopes it so
/// `BeginPaint` outside `DispatchMessageA(WM_PAINT)` leaves neither flag
/// set.
pub const PAINT_BEGUN: u32 = 0x20;
pub const PAINT_IN_DISPATCH: u32 = 0x40;

/// ScrollWindowEx's flags.
const SW_SCROLLCHILDREN: u32 = 0x0001;
const SW_INVALIDATE: u32 = 0x0002;
const SW_ERASE: u32 = 0x0004;

/// Whether the window needs WM_PAINT.
pub fn needs_paint(w: &Window) -> bool {
    !w.update.is_empty() || w.paint & PAINT_INTERNAL != 0
}

/// The screen under a top-level window of a class with CS_SAVEBITS (a
/// menu, a dialog), kept from when the window showed. When it hides, the
/// screen gets these pixels back, and the windows under it paint only
/// the part that is `stale`. The window moving drops them (`moved`).
#[derive(Clone, Debug, Default)]
pub struct SavedBits {
    pub hwnd: u32,
    pub rect: Rect,
    /// The screen's mode they were taken in.
    pub width: u32,
    pub height: u32,
    pub bpp: u32,
    /// `screen::load_area`'s pixels of `rect`.
    pub data: Vec<u8>,
    /// The part of `rect` whose pixels aren't what is under the window,
    /// on the screen: where a window above it covered it as it showed,
    /// where a window under it had an update region then, and where a
    /// window under it moved, showed, hid, was invalidated or drew since
    /// (`stale_bits_under`, `drew_under`). Real Windows keeps the same
    /// region with a window's saved bits, and invalidates it as the
    /// window hides.
    pub stale: Region,
    /// The visible top-level windows that were under it as it showed,
    /// whose pixels the kept ones hold. One of them that goes above it
    /// still changes what is under it.
    pub under: Vec<u32>,
}

crate::state_fields!(SavedBits {
    hwnd,
    rect,
    width,
    height,
    bpp,
    data,
    stale,
    under
});

/// Whether the window's class has CS_SAVEBITS.
fn saves_bits(state: &State, hwnd: u32) -> bool {
    state.window(hwnd).is_some_and(|w| {
        state
            .classes
            .get(w.class as usize)
            .and_then(|c| c.as_ref())
            .is_some_and(|c| c.style & super::class::CS_SAVEBITS != 0)
    })
}

/// Keep the screen under the top-level window `hwnd` at `rect`, which
/// shows now (`SavedBits`).
fn save_bits(cpu: &mut Cpu, hwnd: u32, rect: Rect) {
    user(cpu).saved_bits.retain(|s| s.hwnd != hwnd);
    let Some(mode) = crate::win32::screen::gdi_mode(cpu) else {
        return;
    };
    let rect = rect.intersect(&Rect::new(0, 0, mode.width as i32, mode.height as i32));
    if rect.is_empty() {
        return;
    }
    let data = crate::win32::screen::load_area(
        cpu,
        &mode,
        rect.top as u32,
        rect.height() as u32,
        rect.left as u32,
        rect.width() as u32,
    );
    let state = user(cpu);
    let stale = covered_by_above(state, hwnd, rect).or(&updates_under(state, hwnd, rect));
    let under = state
        .top_levels()
        .into_iter()
        .skip_while(|&h| h != hwnd)
        .skip(1)
        .filter(|&h| state.window(h).is_some_and(|w| w.style & WS_VISIBLE != 0))
        .collect();
    state.saved_bits.push(SavedBits {
        hwnd,
        rect,
        width: mode.width,
        height: mode.height,
        bpp: mode.bpp,
        data,
        stale,
        under,
    });
}

/// What of `rect` the windows under the top-level window `hwnd` have yet
/// to paint: their update regions, on the screen. They paint it while
/// `hwnd` covers it, so the screen there doesn't show what they drew.
fn updates_under(state: &State, hwnd: u32, rect: Rect) -> Region {
    let mut area = Region::new();
    for top in state
        .top_levels()
        .into_iter()
        .skip_while(|&h| h != hwnd)
        .skip(1)
    {
        if !state.window(top).is_some_and(|w| w.style & WS_VISIBLE != 0) {
            continue;
        }
        for h in super::window::pre_order(state, top) {
            let Some(w) = state.window(h) else {
                continue;
            };
            if !w.update.is_empty() {
                let wr = state.screen_rect(h);
                area = area.or(&w.update.offset_by(wr.left, wr.top));
            }
        }
    }
    area.and_rect(&rect)
}

/// Give the screen back what was under `hwnd`, which hid from `old`,
/// where the windows above it don't cover it and it isn't stale, if it
/// had it kept in the screen's mode for where it was. Then the stale
/// part, which the windows under it still have to paint, is the result.
fn restore_bits(cpu: &mut Cpu, hwnd: u32, old: Rect) -> Option<Region> {
    let state = user(cpu);
    let at = state.saved_bits.iter().position(|s| s.hwnd == hwnd)?;
    let saved = state.saved_bits.remove(at);
    let mode = crate::win32::screen::gdi_mode(cpu)?;
    let same_mode = (mode.width, mode.height, mode.bpp) == (saved.width, saved.height, saved.bpp);
    let screen = Rect::new(0, 0, mode.width as i32, mode.height as i32);
    if !same_mode || saved.rect != old.intersect(&screen) {
        return None;
    }
    let state = user(cpu);
    let shown = Region::from_rect(saved.rect)
        .diff(&covered_by_above(state, hwnd, saved.rect))
        .diff(&saved.stale);
    let bytes = crate::win32::screen::gdi_pixel_bytes(mode.bpp) as usize;
    let row = saved.rect.width() as usize * bytes;
    // An older save state's 16-bit screen was kept as 32-bit pixels.
    if saved.data.len() != row * saved.rect.height() as usize {
        return None;
    }
    for r in &shown.rects {
        let cols = r.width() as usize;
        let skip = (r.left - saved.rect.left) as usize * bytes;
        let mut part = Vec::with_capacity(cols * bytes * r.height() as usize);
        for y in r.top..r.bottom {
            let start = (y - saved.rect.top) as usize * row + skip;
            part.extend_from_slice(&saved.data[start..start + cols * bytes]);
        }
        let (top, left) = (r.top as u32, r.left as u32);
        crate::win32::screen::store_area(cpu, &mode, top, left, cols as u32, &part);
    }
    Some(saved.stale)
}

/// What of `rect` the visible top-level windows above `hwnd` cover.
fn covered_by_above(state: &State, hwnd: u32, rect: Rect) -> Region {
    let mut area = Region::new();
    for h in state.top_levels().into_iter().take_while(|&h| h != hwnd) {
        if state.window(h).is_some_and(|w| w.style & WS_VISIBLE != 0) {
            area = area.or(&shape(state, h));
        }
    }
    area.and_rect(&rect)
}

/// The window `hwnd` changed `area` of the screen: it moved, showed or
/// hid there, or was invalidated there. The kept screens (`SavedBits`)
/// of the windows it is under become stale there. Their own children
/// change nothing under them, and neither does a window above them that
/// wasn't under them as they showed (a submenu over its menu): its
/// pixels are on the screen above theirs, never in them.
fn stale_bits_under(state: &mut State, hwnd: u32, area: &Region) {
    if state.saved_bits.is_empty() || area.is_empty() {
        return;
    }
    let tops = state.top_levels();
    let top = state.top_level(hwnd);
    let place = |h: u32| tops.iter().position(|&t| t == h);
    let changed = place(top);
    for s in &mut state.saved_bits {
        let above = matches!((changed, place(s.hwnd)), (Some(c), Some(p)) if c < p);
        if s.hwnd == top || (above && !s.under.contains(&top)) {
            continue;
        }
        let part = area.and_rect(&s.rect);
        if !part.is_empty() {
            s.stale = s.stale.or(&part);
        }
    }
}

/// Whether any menu or dialog that shows has kept the screen under it.
pub(crate) fn keeps_bits(cpu: &mut Cpu) -> bool {
    !user(cpu).saved_bits.is_empty()
}

/// A DC of the window `hwnd`, with GetDCEx's `flags`, draws within `at`
/// on the screen. Where a menu or a dialog with saved bits covers it, the
/// pixels don't get there, so the kept ones are stale. Windows 98 SE goes
/// by the bounds of what a DC drew, which its clip region doesn't narrow
/// (fixtures/probe-savebits-drawing).
pub(crate) fn drew_under(cpu: &mut Cpu, hwnd: u32, flags: u32, at: Rect) {
    // More rectangles than this in a stale region, as from a line drawn
    // point by point, become their bounds. Windows keeps a DC's bounds as
    // one rectangle from the start.
    const PIECES: usize = 16;
    let state = user(cpu);
    if hwnd == 0 || hwnd == DESKTOP || !state.is_visible(hwnd) {
        return;
    }
    // What a DC with DCX_PARENTCLIP draws beside its window doesn't count,
    // though it is in the parent.
    let mut at = if flags & DCX_WINDOW != 0 {
        at.intersect(&state.screen_rect(hwnd))
    } else {
        at.intersect(&state.screen_client(hwnd))
    };
    let mut h = hwnd;
    while let Some(w) = state.window(h)
        && w.style & WS_CHILD != 0
        && w.parent != 0
    {
        h = w.parent;
        at = at.intersect(&state.screen_client(h));
    }
    let before: Vec<usize> = state
        .saved_bits
        .iter()
        .map(|s| s.stale.rects.len())
        .collect();
    stale_bits_under(state, hwnd, &Region::from_rect(at));
    // Only where this drawing added a piece: a region that had more
    // already, as from a window's shape, stays as it is.
    for (s, before) in state.saved_bits.iter_mut().zip(before) {
        if s.stale.rects.len() > PIECES.max(before) {
            s.stale = Region::from_rect(s.stale.bounds());
        }
    }
}

/// The caret of the window `hwnd` came or went at `r`, in the window's
/// client coordinates: a menu or a dialog over it kept the pixels as they
/// were.
pub fn caret_changed(cpu: &mut Cpu, hwnd: u32, r: Rect) {
    let state = user(cpu);
    let client = state.screen_client(hwnd);
    let at = r.offset(client.left, client.top).intersect(&client);
    stale_bits_under(state, hwnd, &Region::from_rect(at));
}

/// The window tree changed: nothing is kept that depends on it, as
/// visible regions are worked out when a DC draws, so this only wakes
/// the threads, whose windows may need painting now.
pub fn tree_changed(cpu: &mut Cpu) {
    thread::wake(cpu);
}

// The visible regions of windows.

/// GetDCEx's flags as it fixes them for the window `hwnd`, as Windows
/// does.
fn fix_flags(state: &State, hwnd: u32, flags: u32) -> u32 {
    let Some(w) = state.window(hwnd) else {
        return flags;
    };
    let style = w.style;
    let class_style = state
        .classes
        .get(w.class as usize)
        .and_then(|c| c.as_ref())
        .map_or(0, |c| c.style);
    let mut flags = flags;
    if flags & (DCX_WINDOW | DCX_PARENTCLIP) != 0 {
        flags |= DCX_CACHE;
    }
    if flags & DCX_USESTYLE != 0 {
        flags &= !(DCX_CLIPCHILDREN | DCX_CLIPSIBLINGS | DCX_PARENTCLIP);
        if style & WS_CLIPSIBLINGS != 0 {
            flags |= DCX_CLIPSIBLINGS;
        }
        if flags & DCX_WINDOW == 0 {
            if class_style & super::class::CS_PARENTDC != 0 {
                flags |= DCX_PARENTCLIP;
            }
            if style & WS_CLIPCHILDREN != 0 && style & WS_MINIMIZE == 0 {
                flags |= DCX_CLIPCHILDREN;
            }
        }
    }
    if flags & DCX_WINDOW != 0 {
        flags &= !DCX_CLIPCHILDREN;
    }
    let parent = w.parent;
    if parent == 0 || parent == DESKTOP {
        flags = (flags & !DCX_PARENTCLIP) | DCX_CLIPSIBLINGS;
    }
    if flags & (DCX_CLIPSIBLINGS | DCX_CLIPCHILDREN) != 0 {
        flags &= !DCX_PARENTCLIP;
    }
    flags
}

/// The region that cuts the window `w` off, if it has one. A minimized
/// top-level window shows all of its caption, which stands in for a
/// taskbar button (`window::minimize`): the region was made for the whole
/// window and can miss the caption, and a click there is how the player
/// gets the window back.
pub(super) fn cut_to(w: &Window) -> Option<&Region> {
    // The style changes before the window's place does.
    let button =
        w.flags & super::window::ALL_CAPTION != 0 && !super::window::is_child_style(w.style);
    w.region.as_ref().filter(|_| !button)
}

/// The window's shape on the screen: its rectangle, or its region.
fn shape(state: &State, hwnd: u32) -> Region {
    let r = state.screen_rect(hwnd);
    match state.window(hwnd).and_then(cut_to) {
        Some(region) => region.offset_by(r.left, r.top).and_rect(&r),
        None => Region::from_rect(r),
    }
}

/// Whether the window `hwnd` is cut out of the region of a window it
/// covers: its parent's with WS_CLIPCHILDREN, a sibling's beneath it
/// with WS_CLIPSIBLINGS, a top-level window's beneath it, or the
/// desktop's. A hidden window isn't, and nor is a WS_EX_TRANSPARENT
/// one: Windows paints it after the siblings beneath it, so that they
/// show through it. On Windows 98 the clip list of Sorry!'s view, which
/// has WS_CLIPCHILDREN, is the whole view with its visible
/// WS_EX_TRANSPARENT buttons on it (#2261), and the controls of Diablo's
/// Select Hero dialog draw under the full-screen transparent popup that
/// STORM.DLL puts over it. Wine's server leaves such a window out the
/// same way.
fn clips_out(state: &State, hwnd: u32) -> bool {
    state
        .window(hwnd)
        .is_some_and(|w| w.style & WS_VISIBLE != 0 && w.ex_style & WS_EX_TRANSPARENT == 0)
}

/// What of `area` on the screen the children of the window `parent` can
/// show: what lies in its client area, and in its region if it has one
/// (fixtures/probe-window-region).
fn within_parent(state: &State, parent: u32, area: &Region) -> Region {
    let area = area.and_rect(&state.screen_client(parent));
    if state.window(parent).is_some_and(|w| w.region.is_some()) {
        area.and(&shape(state, parent))
    } else {
        area
    }
}

/// Whether the window `hwnd` and the windows it is in can each be drawn,
/// as they can once their WM_NCCREATE returned and they are in their
/// parent's list (`window::CREATING`).
fn in_tree(state: &State, hwnd: u32) -> bool {
    let mut h = hwnd;
    while h != DESKTOP && h != 0 {
        match state.window(h) {
            Some(w) if w.flags & super::window::CREATING != 0 => return false,
            Some(w) => h = w.parent,
            None => break,
        }
    }
    true
}

/// What of the screen the window `hwnd` may draw on, by GetDCEx's
/// `flags`: its client area (or whole window with DCX_WINDOW), less what
/// covers it. A window whose WM_NCCREATE hasn't returned isn't in its
/// parent's list yet, and on Windows 98 SE nothing of it or its children
/// can be drawn on, though SetWindowLong may have made it WS_VISIBLE
/// (fixtures/probe-window-creating). SetWindowPos ends that for a visible
/// child (`window::shown_while_created`).
pub fn visible_region(state: &State, hwnd: u32, flags: u32) -> Region {
    if hwnd == DESKTOP {
        let mut vis = shape(state, DESKTOP);
        if flags & DCX_CLIPCHILDREN != 0 {
            for child in state.top_levels() {
                if clips_out(state, child) {
                    vis = vis.diff(&shape(state, child));
                }
            }
        }
        return vis;
    }
    if !state.is_visible(hwnd) || !in_tree(state, hwnd) {
        return Region::new();
    }
    if flags & DCX_PARENTCLIP != 0 {
        let parent = state.parent(hwnd);
        let parent_flags = fix_flags(state, parent, DCX_USESTYLE) & !DCX_CLIPCHILDREN;
        return visible_region(state, parent, parent_flags);
    }
    let mut vis = if flags & DCX_WINDOW != 0 {
        shape(state, hwnd)
    } else {
        shape(state, hwnd).and_rect(&state.screen_client(hwnd))
    };
    if flags & DCX_CLIPCHILDREN != 0
        && let Some(w) = state.window(hwnd)
    {
        for &child in &w.children {
            if clips_out(state, child) {
                vis = vis.diff(&shape(state, child));
            }
        }
    }
    // Up the tree: what each parent lets its children show
    // (`within_parent`), and the siblings above that clip.
    let mut h = hwnd;
    let mut clip_siblings = flags & DCX_CLIPSIBLINGS != 0;
    while h != DESKTOP {
        let Some(w) = state.window(h) else {
            break;
        };
        let parent = w.parent;
        if clip_siblings || parent == DESKTOP {
            let siblings = state
                .window(parent)
                .map(|p| p.children.clone())
                .unwrap_or_default();
            for s in siblings.into_iter().take_while(|&s| s != h) {
                if clips_out(state, s) {
                    vis = vis.diff(&shape(state, s));
                }
            }
        }
        if parent == DESKTOP || parent == 0 {
            break;
        }
        vis = within_parent(state, parent, &vis);
        h = parent;
        clip_siblings = state
            .window(h)
            .is_some_and(|w| w.style & WS_CLIPSIBLINGS != 0);
    }
    vis
}

/// What of the screen a DC from GetDC(`hwnd`) may draw on: the window's
/// client area, clipped as its style and its class's ask (DCX_USESTYLE),
/// less what covers it.
pub fn get_dc_visible_region(state: &State, hwnd: u32) -> Region {
    visible_region(state, hwnd, fix_flags(state, hwnd, DCX_USESTYLE))
}

/// A window DC's device origin on the screen and the region it may draw
/// on there: for GDI.
pub fn dc_region(
    cpu: &mut Cpu,
    hwnd: u32,
    flags: u32,
    extra: Option<&Region>,
) -> ((i32, i32), Region) {
    let state = user(cpu);
    let hwnd = if hwnd == 0 { DESKTOP } else { hwnd };
    if !state.is_window(hwnd) {
        return ((0, 0), Region::new());
    }
    let origin = if flags & DCX_WINDOW != 0 {
        state.window_origin(hwnd)
    } else {
        state.client_origin(hwnd)
    };
    let mut vis = visible_region(state, hwnd, flags);
    if let Some(extra) = extra {
        if flags & DCX_INTERSECTRGN != 0 {
            vis = vis.and(extra);
        } else if flags & DCX_EXCLUDERGN != 0 {
            vis = vis.diff(extra);
        }
    }
    (origin, vis)
}

// The DCs of windows.

/// A DC for the window `hwnd`, with GetDCEx's `flags` and region
/// (screen coordinates): the window's own or class DC, or a new one of
/// the cache.
pub fn window_dc(cpu: &mut Cpu, hwnd: u32, flags: u32, extra: Option<Region>) -> u32 {
    window_dc_rgn(cpu, hwnd, flags, extra, 0)
}

/// Give the own or class DC `hdc` GetDCEx's `flags`. Without
/// DCX_INTERSECTRGN or DCX_EXCLUDERGN it keeps the region it has; with
/// one, `extra` replaces it, and the region handle it held is deleted
/// unless it is `handle` again. A class DC passing to another window
/// leaves its region behind, undeleted.
fn reuse_dc(cpu: &mut Cpu, hdc: u32, hwnd: u32, flags: u32, extra: Option<Region>, handle: u32) {
    let mut old = 0;
    gdi32::dc::with(cpu, hdc, |dc| {
        if dc.hwnd != hwnd {
            dc.hwnd = hwnd;
            dc.extra = None;
            dc.extra_rgn = 0;
            dc.flags &= !(DCX_INTERSECTRGN | DCX_EXCLUDERGN);
        }
        if flags & (DCX_INTERSECTRGN | DCX_EXCLUDERGN) == 0 {
            dc.flags = flags | dc.flags & (DCX_INTERSECTRGN | DCX_EXCLUDERGN);
            return;
        }
        if dc.extra_rgn != handle {
            old = dc.extra_rgn;
        }
        dc.flags = flags;
        dc.extra = extra;
        dc.extra_rgn = handle;
    });
    if old != 0 {
        gdi32::delete_object_now(cpu, old);
    }
}

/// window_dc, the region coming from the region handle `handle`, which
/// the DC then owns.
fn window_dc_rgn(cpu: &mut Cpu, hwnd: u32, flags: u32, extra: Option<Region>, handle: u32) -> u32 {
    let state = user(cpu);
    let flags = fix_flags(state, hwnd, flags) & !DCX_RELEASED;
    let Some(w) = state.window(hwnd) else {
        return 0;
    };
    let class = w.class as usize;
    let class_style = state
        .classes
        .get(class)
        .and_then(|c| c.as_ref())
        .map_or(0, |c| c.style);
    if flags & DCX_CACHE == 0 && hwnd != DESKTOP {
        if class_style & super::class::CS_OWNDC != 0 {
            let mut hdc = w.dc;
            if hdc == 0 {
                hdc = gdi32::dc::new_window_dc(cpu, hwnd, flags, None, true);
                if let Some(w) = user(cpu).window_mut(hwnd) {
                    w.dc = hdc;
                    w.flags |= super::window::HAS_DC;
                }
            }
            reuse_dc(cpu, hdc, hwnd, flags, extra, handle);
            return hdc;
        }
        if class_style & super::class::CS_CLASSDC != 0 {
            let mut hdc = state.classes[class].as_ref().map_or(0, |c| c.dc);
            if hdc == 0 || gdi32::gdi(cpu).dc(hdc).is_none() {
                hdc = gdi32::dc::new_window_dc(cpu, hwnd, flags, None, true);
                if let Some(c) = user(cpu).classes[class].as_mut() {
                    c.dc = hdc;
                }
            }
            reuse_dc(cpu, hdc, hwnd, flags, extra, handle);
            return hdc;
        }
    }
    // A DC of the cache: one that ReleaseDC gave back, if there is one,
    // as Windows 9x keeps the DCs of its cache and hands them out again.
    if let Some(hdc) = gdi32::dc::parked_window_dc(cpu, hwnd) {
        gdi32::dc::take_parked(cpu, hdc, hwnd, flags, extra, handle);
        return hdc;
    }
    let hdc = gdi32::dc::new_window_dc(cpu, hwnd, flags, extra, false);
    gdi32::dc::with(cpu, hdc, |dc| dc.extra_rgn = handle);
    hdc
}

/// GetDC(hwnd): 0 is the desktop's, which draws over every window.
pub fn get_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        super::init(cpu);
        return Some(window_dc(cpu, DESKTOP, 0, None));
    }
    get_dc_ex(cpu, &[args[0], 0, DCX_USESTYLE])
}

/// GetDCEx(hwnd, region, flags).
pub fn get_dc_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, rgn, flags) = (args[0], args[1], args[2]);
    super::init(cpu);
    let hwnd = if hwnd == 0 { DESKTOP } else { hwnd };
    if !user(cpu).is_window(hwnd) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    }
    // The DC owns the region from now on. Without one, an empty region
    // stands in.
    let (extra, handle) = if flags & (DCX_INTERSECTRGN | DCX_EXCLUDERGN) == 0 {
        (None, 0)
    } else if rgn > 1
        && let Some(r) = gdi32::region_of(cpu, rgn)
    {
        (Some(r), rgn)
    } else {
        (Some(Region::new()), 0)
    };
    Some(window_dc_rgn(cpu, hwnd, flags, extra, handle))
}

/// GetWindowDC(hwnd): a DC for the whole window.
pub fn get_window_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_dc_ex(cpu, &[args[0], 0, DCX_USESTYLE | DCX_WINDOW])
}

/// ReleaseDC(hwnd, hdc): a DC of the cache goes back to the cache, its
/// handle still a DC; a window's own or class DC stays, without the
/// region BeginPaint or GetDCEx gave it. A DC already back in the cache
/// can't be released again.
pub fn release_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(release(cpu, args[1], false))
}

/// Release the window DC `hdc`: a DC of the cache goes back to the
/// cache without its region; an own or class DC keeps its region unless
/// `end_paint`.
fn release(cpu: &mut Cpu, hdc: u32, end_paint: bool) -> u32 {
    let Some(dc) = gdi32::gdi(cpu).dc(hdc) else {
        return FALSE;
    };
    if dc.kind != WINDOW || dc.flags & DCX_RELEASED != 0 {
        return FALSE;
    }
    let (own, handle) = (dc.own, dc.extra_rgn);
    if own && !end_paint {
        return TRUE;
    }
    if own {
        gdi32::dc::with(cpu, hdc, |dc| {
            dc.extra = None;
            dc.extra_rgn = 0;
            dc.flags &= !(DCX_INTERSECTRGN | DCX_EXCLUDERGN);
        });
    } else {
        gdi32::dc::park_window_dc(cpu, hdc);
    }
    if handle != 0 {
        gdi32::delete_object_now(cpu, handle);
    }
    TRUE
}

/// WindowFromDC(hdc).
pub fn window_from_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(match gdi32::gdi(cpu).dc(args[0]) {
        Some(dc) if dc.kind == WINDOW => match dc.hwnd {
            0 => DESKTOP,
            gdi32::dc::NO_WINDOW => 0,
            hwnd => hwnd,
        },
        _ => 0,
    })
}

// Update regions.

/// Change the update regions of `hwnd` and its children by RedrawWindow's
/// `flags`, over `area` (screen coordinates).
fn redraw_tree(state: &mut State, hwnd: u32, area: &Region, flags: u32) {
    with_paint_status(state, hwnd, |state| redraw_in(state, hwnd, area, flags, false, Cause::Program));
}

/// Run `change` on the update regions of `hwnd` and its children, and
/// keep the QS_PAINT change bit of each thread they belong to up to date
/// across it (`message::sync_paint`).
fn with_paint_status(state: &mut State, hwnd: u32, change: impl FnOnce(&mut State)) {
    let mut tids = Vec::new();
    for h in super::window::pre_order(state, hwnd) {
        if let Some(w) = state.window(h)
            && !tids.contains(&w.tid)
        {
            tids.push(w.tid);
        }
    }
    for &tid in &tids {
        super::message::sync_paint(state, tid);
    }
    change(state);
    for &tid in &tids {
        super::message::sync_paint(state, tid);
    }
}

/// Why a part of a window needs painting (`redraw_in`).
#[derive(Clone, Copy, PartialEq)]
enum Cause {
    /// A program asked for it.
    Program,
    /// A change on the screen uncovered it. A window only has what its
    /// shape shows.
    Uncovered,
    /// The window, or one it is in, is shown. If it `can_show`, all of its
    /// rectangle is to paint, also outside its region, and so are its
    /// children, one that the region hides too: so says GetUpdateRgn on
    /// Windows 98 SE (fixtures/probe-window-region, `rgnbegin.c`). If it
    /// can't, neither it nor its children are. It matters once the
    /// window takes another region before it paints, or as it does. The
    /// arrow of LEGO Creator: Knights' Kingdom gives itself its shape
    /// between BeginPaint and EndPaint, and only showed where that
    /// overlapped its last one.
    Shown,
}

/// Whether any of the window's shape lies on the screen, inside the client
/// areas of the windows it is in. Their regions count for a window that is
/// shown itself, and not for one that is shown with its parent
/// (`with_parent`).
fn can_show(state: &State, hwnd: u32, with_parent: bool) -> bool {
    let mut area = shape(state, hwnd);
    let mut h = state.parent(hwnd);
    while h != DESKTOP && h != 0 {
        area = area.and_rect(&state.screen_client(h));
        if !with_parent {
            area = area.and(&shape(state, h));
        }
        h = state.parent(h);
    }
    area.overlaps(&state.screen_client(DESKTOP))
}

/// redraw_tree for `hwnd`; `from_parent` when its parent's area spreads
/// to it. A CS_PARENTDC window then takes all of it, as it draws on its
/// parent's client area. `cause` is why `area` needs painting.
fn redraw_in(
    state: &mut State,
    hwnd: u32,
    area: &Region,
    flags: u32,
    from_parent: bool,
    cause: Cause,
) {
    if cause == Cause::Shown && !can_show(state, hwnd, from_parent) {
        return;
    }
    let Some(w) = state.window(hwnd) else {
        return;
    };
    // In WM_NCCREATE only a call that asks for the frame invalidates the
    // window, on Windows 98 SE RedrawWindow with RDW_FRAME. InvalidateRect
    // and a change of its place, frame or menu don't
    // (fixtures/probe-window-creating).
    if flags & RDW_INVALIDATE != 0
        && !in_tree(state, hwnd)
        && (cause != Cause::Program || flags & RDW_FRAME == 0)
    {
        return;
    }
    let style = w.style;
    let children = w.children.clone();
    let wr = state.screen_rect(hwnd);
    let client = state.screen_client(hwnd);
    // A window region doesn't limit what a program invalidates: a window
    // with a 50x50 region reports all of its 100x100 client area.
    let own = if cause == Cause::Uncovered {
        area.and(&shape(state, hwnd))
    } else {
        area.and_rect(&wr)
    };
    let mut part = own.clone();
    // A child that its parent validates loses the area over its frame
    // too. A parent's invalidation gives its children their frames, and
    // on Windows 98 SE RDW_VALIDATE | RDW_ALLCHILDREN of the parent over
    // all of a child's invalid area leaves the child no WM_NCPAINT or
    // WM_PAINT (fixtures/probe-child-invalidate, Wine's msg.c
    // "WmChildPaintNc2"). Cropped to the client area, the frame's part
    // would stay and bring both.
    let validated_by_parent =
        from_parent && flags & (RDW_INVALIDATE | RDW_VALIDATE) == RDW_VALIDATE;
    if (flags & RDW_FRAME == 0 && !validated_by_parent) || hwnd == DESKTOP {
        part = part.and_rect(&client);
    }
    // RDW_FRAME asks for a WM_NCPAINT even when the area lies inside the
    // client area, as on Windows 98 SE (fixtures/probe-child-invalidate).
    // What a change on the screen uncovers gives one only where it
    // reaches the frame.
    let frame = if cause != Cause::Program || hwnd == DESKTOP {
        !part.diff_rect(&client).is_empty()
    } else {
        flags & RDW_FRAME != 0 && !part.is_empty()
    };
    if from_parent && flags & RDW_INVALIDATE != 0 && parent_dc(state, hwnd) && !own.is_empty() {
        part = area.clone();
    }
    let local = part.offset_by(-wr.left, -wr.top);
    // With RDW_FRAME real Windows validates nothing: the region and the
    // pending WM_NCPAINT stay.
    let validates = flags & (RDW_INVALIDATE | RDW_VALIDATE | RDW_FRAME) == RDW_VALIDATE;
    let kept = validates.then(|| validated_area(state, hwnd, flags));
    // Windows ignores new damage wholly outside the desktop. Keep the
    // whole region when it does reach the screen: a no-redraw move or
    // resize leaves previously recorded damage pending.
    let damages_screen =
        flags & RDW_INVALIDATE != 0 && part.overlaps(&state.screen_client(DESKTOP));
    if damages_screen {
        stale_bits_under(state, hwnd, &part);
    }
    if let Some(w) = state.window_mut(hwnd) {
        if flags & RDW_INVALIDATE != 0 {
            if damages_screen {
                w.update = w.update.or(&local);
                if flags & RDW_ERASE != 0 {
                    w.paint |= PAINT_ERASE;
                }
                if frame {
                    w.paint |= PAINT_FRAME;
                }
            }
        } else if flags & RDW_VALIDATE != 0 {
            if flags & RDW_NOFRAME != 0 {
                w.paint &= !PAINT_FRAME;
            }
            if let Some(kept) = &kept {
                w.update = w.update.diff(&local).and(kept);
            }
            if w.update.is_empty() {
                w.paint &= !PAINT_FRAME;
            }
            if flags & RDW_NOERASE != 0 || w.update.is_empty() {
                w.paint &= !PAINT_ERASE;
            }
        }
        // RDW_INTERNALPAINT asks for a WM_PAINT even where nothing is
        // invalid, and RDW_NOINTERNALPAINT takes back one asked for so,
        // whether or not RDW_INVALIDATE or RDW_VALIDATE come with them.
        // Given both, the WM_PAINT comes, as on Windows 98 SE
        // (fixtures/probe-redraw-internal-paint).
        if flags & RDW_INTERNALPAINT != 0 {
            w.paint |= PAINT_INTERNAL;
        } else if flags & RDW_NOINTERNALPAINT != 0 {
            w.paint &= !PAINT_INTERNAL;
        }
    }
    let to_children = flags & RDW_NOCHILDREN == 0
        && (flags & RDW_ALLCHILDREN != 0 || style & WS_CLIPCHILDREN == 0);
    if !to_children {
        return;
    }
    // Of what a change on the screen uncovers, its children only have what
    // its region lets them show.
    let reach = if cause == Cause::Program { area } else { &own };
    let inside = reach.and_rect(&client);
    // A child that its parent's invalidation reaches is invalidated with
    // its frame and to be erased, whatever the parent was given: on
    // Windows 98 SE it gets WM_NCPAINT and WM_ERASEBKGND after an
    // InvalidateRect of its parent with bErase FALSE
    // (fixtures/probe-child-invalidate).
    let mut flags = flags & !RDW_NOCHILDREN;
    if flags & RDW_INVALIDATE != 0 {
        flags |= RDW_ERASE | RDW_FRAME;
    }
    for child in children {
        if state
            .window(child)
            .is_some_and(|c| c.style & WS_VISIBLE != 0)
        {
            redraw_in(state, child, &inside, flags, true, cause);
        }
    }
}

/// What of `hwnd`'s update region a validate with `flags` keeps, relative
/// to its top left corner: what lies in the window's shape and client
/// area, or with a WM_NCPAINT pending in its shape, frame included. This
/// holds whatever the validate names, even an empty rectangle, and is how
/// a window that shrank or took a smaller region loses what it had
/// outside them. Without that WM_NCPAINT, a region that now lies under
/// the frame goes too, and no WM_PAINT or WM_NCPAINT follows.
fn validated_area(state: &State, hwnd: u32, flags: u32) -> Region {
    let Some(w) = state.window(hwnd) else {
        return Region::new();
    };
    let wr = state.screen_rect(hwnd);
    let mut area = shape(state, hwnd);
    if w.paint & PAINT_FRAME == 0 || flags & RDW_NOFRAME != 0 {
        area = area.and_rect(&state.screen_client(hwnd));
    }
    area.offset_by(-wr.left, -wr.top)
}

/// Whether the child window `hwnd`'s class has CS_PARENTDC.
fn parent_dc(state: &State, hwnd: u32) -> bool {
    let Some(w) = state.window(hwnd) else {
        return false;
    };
    let class_style = state
        .classes
        .get(w.class as usize)
        .and_then(|c| c.as_ref())
        .map_or(0, |c| c.style);
    super::window::is_child_style(w.style) && class_style & super::class::CS_PARENTDC != 0
}

/// Whether `hwnd` has WS_CLIPCHILDREN. What Windows erases at once in such
/// a window it erases in the children too. Those of any other window wait
/// for their own BeginPaint, as the window's WM_PAINT may still draw over
/// them (fixtures/probe-shown-child-erase).
pub fn clips_children(state: &State, hwnd: u32) -> bool {
    state
        .window(hwnd)
        .is_some_and(|w| w.style & WS_CLIPCHILDREN != 0)
}

/// Invalidate the part `area` of the screen in `hwnd` and its children,
/// with its frame and to be erased: for what a change uncovered.
fn invalidate_screen(state: &mut State, hwnd: u32, area: &Region) {
    let flags = RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN;
    with_paint_status(state, hwnd, |state| redraw_in(state, hwnd, area, flags, false, Cause::Uncovered));
}

/// The window `hwnd` is shown: it and its children paint all of `area`,
/// frames included (`Cause::Shown`).
fn invalidate_shown(state: &mut State, hwnd: u32, area: &Region) {
    let flags = RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN;
    with_paint_status(state, hwnd, |state| {
        redraw_in(state, hwnd, area, flags, false, Cause::Shown);
    });
}

/// What a window that is hidden needs painted goes: a window shows
/// whole. That it didn't do its last erase stays, but not in the window
/// itself for `before_310`.
fn clear_updates(cpu: &mut Cpu, hwnd: u32) {
    for h in super::window::pre_order(user(cpu), hwnd) {
        let mut kept = PAINT_BEGUN | PAINT_IN_DISPATCH;
        if h != hwnd || !before_310(cpu, h) {
            kept |= PAINT_DELAYED_ERASE;
        }
        if let Some(w) = user(cpu).window_mut(h) {
            w.update = Region::new();
            w.paint &= kept;
        }
    }
}

/// Whether the window's program was made for a Windows before 3.10. That it
/// didn't do its last erase ends as the window hides, and with a BeginPaint
/// that finds the window covered, also without an erase due (`erase16.c` of
/// fixtures/probe-erase-again, marked for 3.0, 3.10 and 4.0).
fn before_310(cpu: &Cpu, hwnd: u32) -> bool {
    let state = &cpu.bus.win32.user;
    state
        .window(hwnd)
        .is_some_and(|w| crate::win16::task_expects_win30(cpu, w.tid))
}

/// After a save state loads: in an older state `PAINT_OLD_DELAYED_ERASE`
/// says that the window didn't do the erase BeginPaint sent, and
/// `PAINT_DELAYED_ERASE` went as BeginPaint reported it. Without this, the
/// animations of Diablo's menus would stop in a state saved there.
pub(in crate::win32) fn after_load(state: &mut State) {
    for w in state.windows.iter_mut().flatten() {
        if w.paint & PAINT_OLD_DELAYED_ERASE != 0 {
            w.paint = (w.paint & !PAINT_OLD_DELAYED_ERASE) | PAINT_DELAYED_ERASE;
        }
    }
}

/// Paint the desktop's background over `area` of the screen, where no
/// window covers it.
fn paint_background(cpu: &mut Cpu, area: &Region) {
    fill_background(cpu, area, DCX_CLIPCHILDREN);
}

/// Paint the desktop's background over `area` of the screen, under the
/// windows too unless `flags` has DCX_CLIPCHILDREN.
fn fill_background(cpu: &mut Cpu, area: &Region, flags: u32) {
    if !user(cpu).desktop || area.is_empty() {
        return;
    }
    let hdc = gdi32::dc::new_window_dc(
        cpu,
        DESKTOP,
        flags | DCX_INTERSECTRGN,
        Some(area.clone()),
        false,
    );
    if hdc == 0 {
        return;
    }
    let brush = sysparams::brush(cpu, COLOR_BACKGROUND);
    let (w, h) = sysparams::screen_size(cpu);
    draw::fill_device_rect(cpu, hdc, Rect::new(0, 0, w, h), brush);
    gdi32::dc::free_window_dc(cpu, hdc);
}

/// The part `area` of the screen shows what is under it now: the
/// desktop paints its part at once, and the windows there need
/// painting.
pub fn expose(cpu: &mut Cpu, area: &Region) {
    if area.is_empty() {
        return;
    }
    let state = user(cpu);
    stale_bits_under(state, DESKTOP, area);
    for top in state.top_levels() {
        if state.window(top).is_some_and(|w| w.style & WS_VISIBLE != 0) {
            invalidate_screen(state, top, area);
        }
    }
    paint_background(cpu, area);
    thread::wake(cpu);
}

/// What of a window the visible siblings above it cover, on the screen:
/// all of them (`any`), and those that cut it out (`opaque`, the ones
/// that aren't WS_EX_TRANSPARENT).
pub struct Cover {
    pub any: Region,
    pub opaque: Region,
}

impl Cover {
    pub fn is_empty(&self) -> bool {
        self.any.is_empty()
    }
}

/// What of the window `hwnd` the visible siblings above it cover.
pub fn covered(state: &State, hwnd: u32) -> Cover {
    covered_but(state, hwnd, 0)
}

/// `covered`, leaving the sibling `but` out.
pub fn covered_but(state: &State, hwnd: u32, but: u32) -> Cover {
    let Some(w) = state.window(hwnd) else {
        return Cover {
            any: Region::new(),
            opaque: Region::new(),
        };
    };
    let parent = w.parent;
    let child = !matches!(parent, DESKTOP | 0);
    // A child window without WS_CLIPSIBLINGS is not clipped by its
    // siblings, so restacking it in place uncovers nothing on Windows
    // 98 SE (fixtures/probe-child-zorder, C1/C2/C4/C6).
    if child && w.style & WS_CLIPSIBLINGS == 0 {
        return Cover {
            any: Region::new(),
            opaque: Region::new(),
        };
    }
    let siblings = state.window(parent).map_or(&[][..], |p| &p.children[..]);
    let mut any = Region::new();
    let mut opaque = Region::new();
    for &h in siblings.iter().take_while(|&&h| h != hwnd) {
        if h != but && state.window(h).is_some_and(|w| w.style & WS_VISIBLE != 0) {
            if clips_out(state, h) {
                let s = shape(state, h);
                any = any.or(&s);
                opaque = opaque.or(&s);
            } else if !child {
                any = any.or(&shape(state, h));
            }
        }
    }
    let mut own = shape(state, hwnd);
    if child {
        let mut h = parent;
        while !matches!(h, DESKTOP | 0) {
            own = within_parent(state, h, &own);
            h = state.parent(h);
        }
    }
    Cover {
        any: any.and(&own),
        opaque: opaque.and(&own),
    }
}

/// SetWindowPos brought `hwnd` above siblings that covered `before` of
/// it: what they no longer cover needs painting. Returns the root windows
/// invalidated when `hwnd` is a child window.
pub fn raised(cpu: &mut Cpu, hwnd: u32, before: &Cover) -> Vec<u32> {
    raised_but(cpu, hwnd, before, 0)
}

/// `raised`, for `before` from `covered_but` with the sibling `but` left
/// out: what `but` uncovers is left to its own move, which knows whether
/// it gives back saved bits. It paints where no sibling covers it now and
/// one did, and where a sibling that cut it out no longer does although
/// a WS_EX_TRANSPARENT one is still above it there. A transparent window
/// above it that it doesn't rise over drew over what it showed before,
/// so it doesn't repaint there for that alone; where it does repaint, the
/// transparent windows above it paint over it again.
pub fn raised_but(cpu: &mut Cpu, hwnd: u32, before: &Cover, but: u32) -> Vec<u32> {
    let state = user(cpu);
    let now = covered_but(state, hwnd, but);
    let gone = before.opaque.diff(&now.opaque);
    let shown = before.any.diff(&now.any).or(&gone);
    let mut targets = Vec::new();
    if !shown.is_empty() {
        let parent = state.parent(hwnd);
        // On Windows 98 SE, raising a WS_CLIPSIBLINGS child over an
        // opaque sibling invalidates the parent and its children when
        // the parent lacks WS_CLIPCHILDREN, and only the raised child
        // when the parent has WS_CLIPCHILDREN
        // (fixtures/probe-child-zorder, C3/C3b/C5).
        let is_child = !matches!(parent, DESKTOP | 0);
        if is_child
            && state
                .window(parent)
                .is_some_and(|p| p.style & WS_CLIPCHILDREN == 0)
        {
            invalidate_screen(state, parent, &shown);
            repaint_transparent_above(state, hwnd, &shown, None);
            targets.push(parent);
        } else {
            invalidate_screen(state, hwnd, &shown);
            let transparent = repaint_transparent_above(state, hwnd, &shown, None);
            if is_child {
                targets.extend(transparent);
                targets.push(hwnd);
            }
        }
        thread::wake(cpu);
    }
    targets
}

/// What of the screen the window `hwnd` shows, frame and children
/// included: its visible region less what the siblings above it cover,
/// all of them for a top-level window and for a child with
/// WS_CLIPSIBLINGS. SetWindowPos takes it before and after a change, and
/// what the window showed before and not after is what it uncovered.
pub fn shown_region(state: &State, hwnd: u32) -> Region {
    let flags = fix_flags(state, hwnd, DCX_WINDOW | DCX_USESTYLE);
    visible_region(state, hwnd, flags)
}

/// The windows `gone` leave the screen with the task that made them,
/// before they are unlinked. Windows destroys each window a task left
/// with DestroyWindow, from the top of the windows down, and the hide
/// that starts gives a CS_SAVEBITS window's saved bits back, as
/// `moved` does. The result is what of the screen is left to paint: the
/// visible regions of the windows, frames included, less what saved
/// bits put back. What windows that stay cover above them is left out,
/// as nothing changes there.
pub fn windows_gone(cpu: &mut Cpu, gone: &[u32]) -> Region {
    let state = user(cpu);
    // A child that goes from a parent that stays (a Win16 task's child of
    // another task's window) uncovers its part of its parent. The
    // children of the windows that go are in theirs. The saved bits of
    // the windows above the parent hold the child where they cover it,
    // and are stale there, so a window going above it doesn't put the
    // child back on the screen.
    let children: Vec<u32> = gone
        .iter()
        .copied()
        .filter(|&h| {
            let parent = state.parent(h);
            !matches!(parent, DESKTOP | 0) && !gone.contains(&parent)
        })
        .collect();
    let mut area = Region::new();
    for h in children {
        if state.is_visible(h) {
            area = area.or(&shown_region(state, h));
            let rect = Region::from_rect(state.screen_rect(h));
            stale_bits_under(state, h, &rect);
        }
    }
    let tops: Vec<u32> = state
        .top_levels()
        .into_iter()
        .filter(|h| gone.contains(h))
        .collect();
    for hwnd in tops {
        let state = user(cpu);
        if !state.is_visible(hwnd) {
            continue;
        }
        let old = state.screen_rect(hwnd);
        let shown = shown_region(state, hwnd);
        stale_bits_under(state, hwnd, &Region::from_rect(old));
        if let Some(w) = state.window_mut(hwnd) {
            w.style &= !WS_VISIBLE;
        }
        let stale = if user(cpu).desktop {
            restore_bits(cpu, hwnd, old)
        } else {
            None
        };
        area = match stale {
            // The bits went back where it showed and they weren't stale,
            // over whatever a window above it that went left to paint.
            Some(stale) => area.diff(&shown.diff(&stale)).or(&shown.and(&stale)),
            None => area.or(&shown),
        };
    }
    area
}

/// SetWindowPos took the top-level window `hwnd` down in the z-order in
/// place, with a window it moves with there (its owner, or a window it
/// owns). The windows that came above it show now where it showed
/// before (`before`, from `shown_region`), and need painting there. The
/// WS_EX_TRANSPARENT windows it went under (those above it now and not
/// in `above_before`, from `transparent_above`) paint over it again.
pub fn lowered(cpu: &mut Cpu, hwnd: u32, before: &Region, above_before: &[u32]) {
    let state = user(cpu);
    let gone = before.diff(&shown_region(state, hwnd));
    let shown = shown_region(state, hwnd);
    if gone.is_empty() {
        repaint_transparent_above(state, hwnd, &shown, Some(above_before));
        thread::wake(cpu);
        return;
    }
    stale_bits_under(state, hwnd, &gone);
    for top in state.top_levels() {
        if top != hwnd && state.window(top).is_some_and(|w| w.style & WS_VISIBLE != 0) {
            invalidate_screen(state, top, &gone);
        }
    }
    repaint_transparent_above(state, hwnd, &shown, Some(above_before));
    thread::wake(cpu);
}

/// SetWindowPos moved, sized, showed, hid or restacked `hwnd`, which
/// showed `old_shown` of the screen (`shown_region`) at `old` before:
/// what it uncovered shows what is under it, and the window needs
/// painting where it is. Returns the root windows invalidated by an
/// in-place child restack (`old == new`, visible before and after).
pub fn moved(
    cpu: &mut Cpu,
    hwnd: u32,
    old: Rect,
    old_shown: &Region,
    was_visible: bool,
    now_visible: bool,
    flags: u32,
) -> Vec<u32> {
    if now_visible && !user(cpu).desktop {
        ensure_desktop(cpu);
    }
    if !now_visible {
        clear_updates(cpu, hwnd);
    }
    let state = user(cpu);
    let new = state.screen_rect(hwnd);
    // The kept screens of the windows above are stale where it was and
    // where it is, if it moved, showed, hid or changed its place among
    // the windows; its own go when it moves. Its children's moves change
    // nothing under it.
    if was_visible != now_visible || old != new || flags & SWP_NOZORDER == 0 {
        let mut changed = Region::new();
        if was_visible {
            changed = changed.or(&Region::from_rect(old));
        }
        if now_visible {
            changed = changed.or(&Region::from_rect(new));
        }
        stale_bits_under(state, hwnd, &changed);
    }
    if old != new {
        state.saved_bits.retain(|s| s.hwnd != hwnd);
    }
    if flags & SWP_NOREDRAW != 0 && flags & SWP_HIDEWINDOW == 0 {
        return Vec::new();
    }
    // A top-level window of a class with CS_SAVEBITS that hides gives the
    // screen back what was under it: the windows there paint only what
    // changed under it since it showed.
    let top_level = matches!(state.parent(hwnd), DESKTOP | 0);
    let stale = if top_level && was_visible && !now_visible {
        restore_bits(cpu, hwnd, old)
    } else {
        None
    };
    let state = user(cpu);
    // What it showed before and doesn't now. The windows above it covered
    // the rest of where it was, before and after, so nothing changes for
    // them there; a window that went down under others uncovers them
    // where it showed over them.
    let mut gone = if was_visible {
        old_shown.diff(&shown_region(state, hwnd))
    } else {
        Region::new()
    };
    if let Some(stale) = &stale {
        gone = gone.and(stale);
    }
    let mut restack_targets = Vec::new();
    if !gone.is_empty() {
        // What is under it: its parent, or the desktop and the windows
        // there.
        let parent = state.parent(hwnd);
        if parent != DESKTOP && parent != 0 {
            let in_place = was_visible && now_visible && old == new;
            // Lowering a WS_CLIPSIBLINGS child in place inside a
            // WS_CLIPCHILDREN parent uncovers the siblings that came above
            // it, not the parent; if any such sibling lacks
            // WS_CLIPSIBLINGS, the lowered child is invalidated too
            // (fixtures/probe-child-zorder, C3b/C5b/C3bp/C12/C13).
            if in_place
                && state
                    .window(parent)
                    .is_some_and(|p| p.style & WS_CLIPCHILDREN != 0)
            {
                let siblings = state
                    .window(parent)
                    .map(|p| p.children.clone())
                    .unwrap_or_default();
                let mut lowered_under_unclipped = Region::new();
                for s in siblings {
                    if s == hwnd {
                        break;
                    }
                    if let Some(sw) = state.window(s)
                        && sw.style & WS_VISIBLE != 0
                    {
                        let part = gone.and(&shown_region(state, s));
                        if !part.is_empty() {
                            let unclipped_opaque = sw.style & WS_CLIPSIBLINGS == 0
                                && sw.ex_style & WS_EX_TRANSPARENT == 0;
                            invalidate_screen(state, s, &part);
                            restack_targets.push(s);
                            if unclipped_opaque {
                                lowered_under_unclipped = lowered_under_unclipped.or(&part);
                            }
                        }
                    }
                }
                if !lowered_under_unclipped.is_empty() {
                    invalidate_screen(state, hwnd, &lowered_under_unclipped);
                    restack_targets.push(hwnd);
                }
            } else {
                invalidate_screen(state, parent, &gone);
                if in_place {
                    restack_targets.push(parent);
                }
            }
        } else {
            uncover_tops(cpu, hwnd, &gone);
        }
    }
    if top_level && now_visible && !was_visible && saves_bits(user(cpu), hwnd) {
        save_bits(cpu, hwnd, new);
    }
    let state = user(cpu);
    if now_visible && (!was_visible || old != new || flags & super::window::SWP_FRAMECHANGED != 0) {
        let mut area = Region::from_rect(new);
        // A frame change that leaves the window and its client area where
        // they were repaints the frame only: on Windows no WM_PAINT
        // follows. DrawMenuBar is such a change, and a program that calls
        // it while it paints would otherwise paint again forever
        // (Galapagos, #2682).
        if super::window::frame_changed_in_place(flags, was_visible, old, new) {
            area = area.diff(&Region::from_rect(state.screen_client(hwnd)));
        }
        // A child shown has its parent paint where it shows, and the
        // siblings there, over and under it. Only a WS_CLIPSIBLINGS child
        // of a WS_CLIPCHILDREN parent leaves them alone
        // (fixtures/probe-shown-child-erase). What a child grows over is
        // invalidated in the same way there, but not here.
        let parent = state.parent(hwnd);
        let alone = clips_children(state, parent)
            && state
                .window(hwnd)
                .is_some_and(|w| w.style & WS_CLIPSIBLINGS != 0);
        if !was_visible && !top_level && !alone {
            let under = shown_region(state, hwnd);
            invalidate_screen(state, parent, &under);
        }
        if was_visible {
            invalidate_screen(state, hwnd, &area);
        } else {
            invalidate_shown(state, hwnd, &area);
        }
    }
    // A change of place among the siblings alone is `restacked`'s.
    if now_visible && (!was_visible || old != new || flags & super::window::SWP_FRAMECHANGED != 0) {
        let shown = shown_region(state, hwnd);
        repaint_transparent_above(state, hwnd, &shown, None);
    }
    thread::wake(cpu);
    restack_targets
}

/// The top-level window `hwnd` no longer shows `gone` of the screen: the
/// other ones paint there, and the desktop's background where there is
/// none.
fn uncover_tops(cpu: &mut Cpu, hwnd: u32, gone: &Region) {
    let state = user(cpu);
    for top in state.top_levels() {
        if top != hwnd && state.window(top).is_some_and(|w| w.style & WS_VISIBLE != 0) {
            invalidate_screen(state, top, gone);
        }
    }
    let mut background = gone.clone();
    for top in state.top_levels() {
        if clips_out(state, top) {
            background = background.diff(&shape(state, top));
        }
    }
    paint_background(cpu, &background);
}

/// SetWindowRgn gave the window `hwnd`, which showed `old_shown` of the
/// screen (`shown_region`), another region or none: what is under it
/// paints where it no longer shows, and it and its children where they
/// didn't show before (fixtures/probe-window-region). A child's parent
/// without WS_CLIPCHILDREN paints both, as it lies under the child.
pub fn region_changed(cpu: &mut Cpu, hwnd: u32, old_shown: &Region) {
    let state = user(cpu);
    let shown = shown_region(state, hwnd);
    let gone = old_shown.diff(&shown);
    let new = shown.diff(old_shown);
    let changed = gone.or(&new);
    stale_bits_under(state, hwnd, &changed);
    let parent = state.parent(hwnd);
    if !matches!(parent, DESKTOP | 0) {
        let clips = state.window(parent).is_some_and(|w| w.style & WS_CLIPCHILDREN != 0);
        let under = if clips { &gone } else { &changed };
        invalidate_screen(state, parent, under);
    } else if !gone.is_empty() {
        uncover_tops(cpu, hwnd, &gone);
    }
    let state = user(cpu);
    if !new.is_empty() {
        invalidate_screen(state, hwnd, &new);
    }
    // Its parent paints `gone`, also under the transparent windows above
    // that parent.
    repaint_transparent_above(state, hwnd, &changed, None);
    thread::wake(cpu);
}

/// SetWindowPos changed the place of `hwnd` among its siblings and left
/// it where it was on the screen: the WS_EX_TRANSPARENT siblings it went
/// under (those above it now and not in `above_before`, from
/// `transparent_above`) paint over it again. Those that were above it
/// already drew over it, and its pixels haven't changed.
pub fn restacked(cpu: &mut Cpu, hwnd: u32, above_before: &[u32]) {
    let state = user(cpu);
    // On Windows 98 SE, restacking a child window in place under a
    // WS_EX_TRANSPARENT sibling invalidates nothing
    // (fixtures/probe-child-zorder, C6/C7).
    if !matches!(state.parent(hwnd), DESKTOP | 0) {
        return;
    }
    let shown = shown_region(state, hwnd);
    repaint_transparent_above(state, hwnd, &shown, Some(above_before));
    thread::wake(cpu);
}

/// Whether `hwnd` is a visible WS_EX_TRANSPARENT window.
fn transparent(state: &State, hwnd: u32) -> bool {
    state
        .window(hwnd)
        .is_some_and(|w| w.style & WS_VISIBLE != 0 && w.ex_style & WS_EX_TRANSPARENT != 0)
}

/// The visible WS_EX_TRANSPARENT siblings above `hwnd`: SetWindowPos
/// takes them before a change of place among the siblings, for
/// `restacked` and `lowered`.
pub fn transparent_above(state: &State, hwnd: u32) -> Vec<u32> {
    state
        .window(state.parent(hwnd))
        .map(|p| {
            p.children
                .iter()
                .copied()
                .take_while(|&s| s != hwnd)
                .filter(|&s| transparent(state, s))
                .collect()
        })
        .unwrap_or_default()
}

/// The window `hwnd` draws over `area` of the screen, which a
/// WS_EX_TRANSPARENT window above it doesn't cut out (`clips_out`): that
/// window paints again there, over it, as Windows paints a transparent
/// window after the ones beneath. With `above_before` it only changed its
/// place among its siblings, and only the transparent siblings above it
/// now that weren't before paint. Without, it showed, moved, changed its
/// frame or repaints where it was raised, and all those above it paint,
/// and those above each of its parents too: Diablo's Select Hero dialog
/// has its controls under STORM.DLL's transparent popup.
fn repaint_transparent_above(
    state: &mut State,
    hwnd: u32,
    shown: &Region,
    above_before: Option<&[u32]>,
) -> Vec<u32> {
    let mut direct = Vec::new();
    if shown.is_empty() {
        return direct;
    }
    let mut h = hwnd;
    loop {
        for s in transparent_above(state, h) {
            if above_before.is_some_and(|b| b.contains(&s)) {
                continue;
            }
            let area = shown.and(&shape(state, s));
            if !area.is_empty() {
                invalidate_screen(state, s, &area);
                if h == hwnd {
                    direct.push(s);
                }
            }
        }
        let parent = state.parent(h);
        if above_before.is_some() || matches!(parent, DESKTOP | 0) {
            break;
        }
        h = parent;
    }
    direct
}

/// Put the desktop on the screen, if it isn't: the VBE mode, the
/// background and the windows that show.
pub fn ensure_desktop(cpu: &mut Cpu) {
    if user(cpu).desktop {
        return;
    }
    // A DOS program has the screen in the Windows threads' turn: the
    // desktop comes when it ends, unless it only waits for a Windows
    // program.
    if !crate::win32::dosvm::children::give_screen(cpu) {
        crate::win32::dosvm::want_desktop(&mut cpu.bus.win32);
        return;
    }
    super::init(cpu);
    user(cpu).desktop = true;
    // A mode DirectDraw set stays, with the mouse's range over it, and
    // the desktop comes back with the mode it gives back
    // (`restore_desktop`).
    if !crate::win32::ddraw::owns_display(cpu) {
        enter_desktop_mode(cpu);
        // The mouse moves over the whole desktop, from where USER has had
        // the cursor: the middle of the screen as the system started
        // (`init`), or where SetCursorPos or the last program left it.
        // GetCursorPos gives the same place before and after, and a
        // screen saver that kept it doesn't take the move its window gets
        // as it shows (`input::window_moved`) for the mouse moving. Under
        // a DirectDraw mode the host's pointer stays where it is, as it
        // does on main.
        let (w, h) = sysparams::screen_size(cpu);
        let mouse = &mut cpu.bus.mouse;
        (mouse.min_x, mouse.max_x, mouse.min_y, mouse.max_y) = (0, w - 1, 0, h - 1);
        let (x, y) = user(cpu).input.cursor;
        cpu.bus.mouse.warp(x, y);
        // Windows 98 paints the desktop as it starts, before any program
        // shows a window. Here windows may be visible already: the one
        // whose showing brings the desktop up, or those a DOS session
        // that ends gives the screen back to. `redraw_screen` paints the
        // background where no window covers it, and this paints it under
        // them: a CS_SAVEBITS window (a message box) keeps the screen
        // under it and gives it back as it hides, which would be the
        // black of the new mode instead of the background.
        let state = user(cpu);
        let mut under = Region::new();
        for top in state.top_levels() {
            if state.window(top).is_some_and(|w| w.style & WS_VISIBLE != 0) {
                under = under.or(&shape(state, top));
            }
        }
        fill_background(cpu, &under, 0);
    }
    super::input::desktop_started(cpu);
    redraw_screen(cpu);
}

/// Set the desktop's display mode (`screen::desktop`).
fn enter_desktop_mode(cpu: &mut Cpu) {
    crate::win32::screen::set_desktop_mode(cpu);
}

/// Put the desktop back on the screen after a DirectDraw mode or a
/// Win16 program's own mode: its mode again, the mouse's range over it,
/// and what `redraw_after_mode` paints.
pub fn restore_desktop(cpu: &mut Cpu) {
    if !user(cpu).desktop {
        return;
    }
    enter_desktop_mode(cpu);
    // The mouse's range may still be the mode's that was on the screen:
    // Glide's, or the VGA mode a Win16 program set through INT 10h
    // between the display switches (`win16::dos`).
    let (w, h) = sysparams::screen_size(cpu);
    let mouse = &mut cpu.bus.mouse;
    (mouse.min_x, mouse.max_x, mouse.min_y, mouse.max_y) = (0, w - 1, 0, h - 1);
    redraw_after_mode(cpu);
}

/// Take the desktop off the screen: the display goes back to text.
pub fn leave_desktop(cpu: &mut Cpu) {
    if !user(cpu).desktop {
        return;
    }
    user(cpu).desktop = false;
    super::saver::desktop_ended(cpu);
    crate::win32::screen::set_text_mode(cpu);
    // It may come back for a program without a window
    // (`win32::show_desktop_for`).
    cpu.bus.reschedule_timers();
}

/// Take the desktop off the screen (`leave_desktop`) if only its
/// background shows there: no window is visible, no DirectDraw, Glide or
/// DISPDIB mode is set, and no program but `ending` (0 for none) has a
/// surface in video memory, which the mode sets would clear. A program
/// for the GUI subsystem that runs for a while has the desktop also
/// before it makes a window (`win32::show_desktop_for`). When the
/// built-in Windows ends such a program with a message on DOS's standard
/// error (`win32::say`), the text screen has to be back first: the
/// desktop's end as the program goes sets text mode again and would clear
/// the message.
pub fn leave_bare_desktop(cpu: &mut Cpu, ending: u32) {
    use crate::win32::ddraw;
    if !user(cpu).desktop || ddraw::owns_display(cpu) || ddraw::display::holds_surfaces(cpu, ending)
    {
        return;
    }
    let state = user(cpu);
    let shown = state
        .top_levels()
        .into_iter()
        .any(|top| state.window(top).is_some_and(|w| w.style & WS_VISIBLE != 0));
    if !shown {
        leave_desktop(cpu);
    }
}

/// Paint the whole screen again: after the colors changed, or when the
/// desktop comes on it.
pub fn redraw_screen(cpu: &mut Cpu) {
    if !user(cpu).desktop {
        return;
    }
    let (w, h) = sysparams::screen_size(cpu);
    expose(cpu, &Region::from_rect(Rect::new(0, 0, w, h)));
}

/// Paint the screen again after its mode changed: `redraw_screen`, but for
/// the windows under others that cover the whole screen.
pub fn redraw_after_mode(cpu: &mut Cpu) {
    if !user(cpu).desktop {
        return;
    }
    let (w, h) = sysparams::screen_size(cpu);
    let screen = Region::from_rect(Rect::new(0, 0, w, h));
    let state = user(cpu);
    stale_bits_under(state, DESKTOP, &screen);
    invalidate_after_mode(state, &screen);
    paint_background(cpu, &screen);
    thread::wake(cpu);
}

/// The windows have the new `screen` to paint, from the top of the Z order
/// down until they cover all of it together. The ones under those get
/// nothing. While a part of the screen is left free, a window has all of
/// itself to paint, also what another covers: so it is on Windows 98 SE,
/// after DirectDraw's mode sets and ChangeDisplaySettings
/// (fixtures/probe-mode-set-paint).
fn invalidate_after_mode(state: &mut State, screen: &Region) {
    let mut free = screen.clone();
    for top in state.top_levels() {
        if state.window(top).is_none_or(|w| w.style & WS_VISIBLE == 0) {
            continue;
        }
        invalidate_screen(state, top, screen);
        if clips_out(state, top) {
            free = free.diff(&shape(state, top));
            if free.is_empty() {
                break;
            }
        }
    }
}

// RedrawWindow and the rest, and their task.

const TASK_PAINT: u16 = 10;

/// The kinds of the paint task.
const K_BEGIN: u32 = 0;
const K_REDRAW: u32 = 1;
const K_UPDATE_RECT: u32 = 2;
const K_UPDATE_RGN: u32 = 3;
const K_SCROLL: u32 = 4;
const K_SCROLLED: u32 = 5;

/// The task's variables: its kind, the window, flags, the place in the
/// list, the DC, the structure it fills, a result, the window being
/// erased, and then the list of windows.
const V_KIND: usize = 0;
const V_HWND: usize = 1;
const V_FLAGS: usize = 2;
const V_AT: usize = 3;
const V_HDC: usize = 4;
const V_OUT: usize = 5;
const V_RESULT: usize = 6;
const V_CUR: usize = 7;
const V_LIST: usize = 8;

/// The steps of erasing a window (WM_NCPAINT, WM_ERASEBKGND), which the
/// kinds share, and the step each goes on with after.
const STEP_ERASE: u16 = 100;
const STEP_ERASE_BKGND: u16 = 101;
const STEP_ERASED: u16 = 102;

/// The region a window's DC is clipped to for its update: its update
/// region within its client area, on the screen.
fn client_update(state: &State, hwnd: u32) -> Region {
    let Some(w) = state.window(hwnd) else {
        return Region::new();
    };
    let wr = state.screen_rect(hwnd);
    // A CS_PARENTDC window's may reach over its parent's client area.
    let area = if parent_dc(state, hwnd) {
        state.screen_client(w.parent)
    } else {
        state.screen_client(hwnd)
    };
    w.update.offset_by(wr.left, wr.top).and_rect(&area)
}

/// The rectangle of the screen where the client area of `hwnd` can show:
/// within its parents' client areas and the screen. GetUpdateRect and
/// GetUpdateRgn report no more than this, also of a CS_PARENTDC child,
/// though the region itself may reach further: real Windows 98 reports
/// 40 columns of a window hanging 60 past the screen's edge, and all 100
/// once it moved back.
fn shown_client(state: &State, hwnd: u32) -> Rect {
    let mut rect = state.screen_client(hwnd);
    let mut h = hwnd;
    while h != DESKTOP && h != 0 {
        h = state.parent(h);
        rect = rect.intersect(&state.screen_client(if h == 0 { DESKTOP } else { h }));
    }
    rect
}

/// Start erasing the window in V_CUR: its frame, then its background.
/// `keep` keeps the DC it erased with (BeginPaint's), which is in V_HDC.
fn erase_step(cpu: &mut Cpu, t: &mut Task, value: u32, keep: bool) -> Option<Next> {
    let hwnd = t.var(V_CUR);
    loop {
        match t.step {
            STEP_ERASE => {
                let state = user(cpu);
                let wr = state.screen_rect(hwnd);
                let client = match state.window(hwnd)? {
                    w if parent_dc(state, hwnd) => state.screen_client(w.parent),
                    _ => state.screen_client(hwnd),
                };
                let client = client.offset(-wr.left, -wr.top);
                let w = state.window_mut(hwnd)?;
                if w.paint & PAINT_FRAME != 0 && hwnd != DESKTOP {
                    // The frame is painted: what is left to update is in
                    // the client area (`client_update`'s), or a window
                    // that validates its client area would get one more
                    // WM_PAINT for the frame.
                    w.paint &= !PAINT_FRAME;
                    w.update = w.update.and_rect(&client);
                    return Some(send(cpu, hwnd, WM_NCPAINT, 1, 0, STEP_ERASE_BKGND));
                }
                t.step = STEP_ERASE_BKGND;
            }
            STEP_ERASE_BKGND => {
                let state = user(cpu);
                let w = state.window(hwnd)?;
                // A window gets WM_ERASEBKGND, from BeginPaint,
                // RedrawWindow or GetUpdateRect, only where its update
                // region reaches its own client area, even when it paints
                // with its parent's DC (CS_PARENTDC; the DC's visible
                // region is checked below). On Windows 98 SE a window
                // invalidated only over its border, or whose client area
                // is empty (an etched static line, a child or popup as
                // small as its border, a minimized window), gets none,
                // whatever RDW_ERASE asked for
                // (fixtures/probe-child-invalidate, parts 3 to 5). One
                // with no client area has nothing to erase, ever.
                let iconic = w.style & WS_MINIMIZE != 0;
                let empty = state.screen_client(hwnd).is_empty();
                let due = w.paint & PAINT_ERASE != 0;
                let erase = due && !empty;
                if empty && due && let Some(w) = state.window_mut(hwnd) {
                    w.paint &= !(PAINT_ERASE | PAINT_DELAYED_ERASE);
                }
                if !erase && !keep {
                    return None;
                }
                let region = client_update(state, hwnd);
                if let Some(w) = state.window_mut(hwnd) {
                    w.paint &= !PAINT_ERASE;
                }
                let mut hdc = t.var(V_HDC);
                if hdc == 0 {
                    let flags =
                        DCX_INTERSECTRGN | DCX_USESTYLE | if iconic { DCX_WINDOW } else { 0 };
                    hdc = window_dc(cpu, hwnd, flags, Some(region.clone()));
                    t.set(V_HDC, hdc);
                }
                let (vis, origin) = {
                    let dc = gdi32::gdi(cpu).dc(hdc).cloned();
                    match dc {
                        Some(dc) => gdi32::dc::visible(cpu, &dc),
                        None => (Region::new(), (0, 0)),
                    }
                };
                // The window's own client area, in the DC's coordinates.
                let own = user(cpu).screen_client(hwnd).offset(-origin.0, -origin.1);
                // A window that only its own children cover there gets the
                // message too, with nothing to draw on
                // (fixtures/probe-shown-child-erase).
                let state = user(cpu);
                let under = |state: &State| {
                    let flags = fix_flags(state, hwnd, DCX_USESTYLE) & !DCX_CLIPCHILDREN;
                    visible_region(state, hwnd, flags).and(&region)
                };
                let reaches = !vis.and_rect(&own).is_empty()
                    || clips_children(state, hwnd) && !iconic && !under(state).is_empty();
                if erase && reaches {
                    t.step = STEP_ERASED;
                    return Some(send(cpu, hwnd, WM_ERASEBKGND, hdc, 0, STEP_ERASED));
                }
                // Nothing to erase on: for BeginPaint a due erase is done, as
                // if the window had done it. In a window that is covered or
                // minimized fErase is 0 then, also after an undone erase.
                // Other calls leave an undone one as it is: in a covered
                // window Windows 98 SE sends the message for RDW_ERASENOW and
                // GetUpdateRect, which isn't done here
                // (fixtures/probe-erase-again).
                t.step = STEP_ERASED;
                let done = keep
                    && (due
                        || before_310(cpu, hwnd) && {
                            let state = user(cpu);
                            let flags = fix_flags(state, hwnd, DCX_USESTYLE);
                            visible_region(state, hwnd, flags).is_empty()
                        });
                return erase_done(cpu, t, 1, keep, !done);
            }
            STEP_ERASED => return erase_done(cpu, t, value, keep, false),
            _ => return None,
        }
    }
}

/// The window erased, its WM_ERASEBKGND returning `value`, or `skipped`
/// when no erase was due (`PAINT_DELAYED_ERASE`). None: the erasing is over.
fn erase_done(cpu: &mut Cpu, t: &mut Task, value: u32, keep: bool, skipped: bool) -> Option<Next> {
    let hwnd = t.var(V_CUR);
    if !skipped && let Some(w) = user(cpu).window_mut(hwnd) {
        if value == 0 {
            w.paint |= PAINT_DELAYED_ERASE;
        } else {
            w.paint &= !PAINT_DELAYED_ERASE;
        }
    }
    if !keep {
        let hdc = t.var(V_HDC);
        if hdc != 0 {
            release(cpu, hdc, true);
            t.set(V_HDC, 0);
        }
    }
    None
}

/// BeginPaint(hwnd, ps): the window's DC clipped to its update region,
/// after WM_NCPAINT and WM_ERASEBKGND; the update region is validated.
pub fn begin_paint(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, ps) = (args[0], args[1]);
    if ps == 0 {
        return Some(0);
    }
    if !user(cpu).is_window(hwnd) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    }
    super::input::hide_caret(cpu, &[hwnd]);
    // The DC clipped to the update region as it is now, which is then
    // validated, frame and all.
    let state = user(cpu);
    let region = client_update(state, hwnd);
    let iconic = state
        .window(hwnd)
        .is_some_and(|w| w.style & WS_MINIMIZE != 0);
    let flags = DCX_INTERSECTRGN | DCX_USESTYLE | if iconic { DCX_WINDOW } else { 0 };
    let hdc = window_dc(cpu, hwnd, flags, Some(region));
    let state = user(cpu);
    validate_parents(state, hwnd);
    if let Some(w) = state.window_mut(hwnd) {
        w.update = Region::new();
        w.paint &= !PAINT_INTERNAL;
        if w.paint & PAINT_IN_DISPATCH != 0 {
            w.paint |= PAINT_BEGUN;
        }
    }
    let vars = vec![K_BEGIN, hwnd, 0, 0, hdc, ps, 0, hwnd];
    task::start(cpu, TASK_PAINT, vars, 0)
}

/// A child that paints takes what it paints out of the update regions of
/// its ancestors that don't have WS_CLIPCHILDREN, whose WM_PAINT would
/// otherwise draw over it afterwards: a parent shown with a child that
/// UpdateWindow paints at once keeps the child's picture. Wine's server
/// does the same as it hands a window its update region for painting
/// (`validate_parents`), and Wine's `test_paint_messages` checks it on
/// real Windows: RDW_UPDATENOW of a child validates the parent's area
/// under it, with WS_CLIPCHILDREN it doesn't, and RDW_VALIDATE of the
/// child never does. Shadow of the Horned Rat creates the panel with the
/// Defend button over a map shown a moment before, paints it, and then
/// gets the map's WM_PAINT, which covered it.
fn validate_parents(state: &mut State, hwnd: u32) {
    let Some(w) = state.window(hwnd) else {
        return;
    };
    if w.update.is_empty() {
        return;
    }
    // Only what lies on the child itself: a CS_PARENTDC child's region
    // may reach over the parent's client area (see `redraw_in`), which
    // the child needn't paint. Wine's regions never leave the window.
    let wr = state.screen_rect(hwnd);
    // Where its own region cuts it off, the windows it is in show, and
    // still have to paint. The region of one of those doesn't count
    // (Windows 98 SE, RGNPAINT.EXE of fixtures/probe-window-region).
    let mut painted = w.update.offset_by(wr.left, wr.top).and_rect(&wr);
    if w.region.is_some() {
        painted = painted.and(&shape(state, hwnd));
    }
    let mut h = hwnd;
    while state.is_child_window(h) {
        h = state.parent(h);
        let pr = state.screen_rect(h);
        if let Some(p) = state.window_mut(h)
            && p.style & WS_CLIPCHILDREN == 0
            && !p.update.is_empty()
        {
            p.update = p.update.diff(&painted.offset_by(-pr.left, -pr.top));
        }
    }
}

/// Fill the PAINTSTRUCT at `ps`: the DC, whether the window did its last
/// erase (`PAINT_DELAYED_ERASE`), and the box of what it paints.
fn write_paint_struct(cpu: &mut Cpu, hwnd: u32, hdc: u32, ps: u32) {
    let erase = user(cpu)
        .window(hwnd)
        .is_some_and(|w| w.paint & PAINT_DELAYED_ERASE != 0);
    let mut bytes = vec![0u8; 64];
    bytes[0..4].copy_from_slice(&hdc.to_le_bytes());
    bytes[4..8].copy_from_slice(&(erase as u32).to_le_bytes());
    cpu.bus.guest_write_bytes(ps, &bytes);
    gdi32::dc::get_clip_box(cpu, &[hdc, ps + 8]);
    // What to paint is within the client area, whatever the DC reaches.
    let client = user(cpu).screen_client(hwnd);
    let size = Rect::new(0, 0, client.width(), client.height());
    let paint = Rect::read(cpu, ps + 8).intersect(&size);
    let paint = if paint.is_empty() {
        Rect::default()
    } else {
        paint
    };
    paint.write(cpu, ps + 8);
}

/// EndPaint(hwnd, ps).
pub fn end_paint(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, ps) = (args[0], args[1]);
    if ps == 0 {
        return Some(FALSE);
    }
    let hdc = cpu.bus.guest_read_32(ps);
    release(cpu, hdc, true);
    super::input::show_caret(cpu, &[hwnd]);
    Some(TRUE)
}

/// RedrawWindow(hwnd, rect, region, flags): the rectangle and region are
/// in client coordinates.
pub fn redraw_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, rect, rgn, flags) = (args[0], args[1], args[2], args[3]);
    super::init(cpu);
    let hwnd = if hwnd == 0 { DESKTOP } else { hwnd };
    if !user(cpu).is_window(hwnd) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    }
    let state = user(cpu);
    let client = state.screen_client(hwnd);
    let area = if rgn != 0 {
        match gdi32::region_of(cpu, rgn) {
            Some(r) => r.offset_by(client.left, client.top),
            None => return Some(FALSE),
        }
    } else if rect != 0 {
        let r = Rect::read(cpu, rect);
        if r.is_empty() {
            Region::new()
        } else {
            Region::from_rect(r.offset(client.left, client.top))
        }
    } else if flags & RDW_FRAME != 0 {
        Region::from_rect(user(cpu).screen_rect(hwnd))
    } else {
        Region::from_rect(client)
    };
    redraw(cpu, hwnd, &area, flags)
}

/// RedrawWindow's work, over `area` of the screen.
fn redraw(cpu: &mut Cpu, hwnd: u32, area: &Region, flags: u32) -> Option<u32> {
    let state = user(cpu);
    if !state.is_visible(hwnd) {
        return Some(TRUE);
    }
    if flags & (RDW_INVALIDATE | RDW_VALIDATE | RDW_INTERNALPAINT | RDW_NOINTERNALPAINT) != 0 {
        if hwnd == DESKTOP && flags & RDW_INVALIDATE != 0 {
            // The desktop paints itself at once.
            stale_bits_under(state, DESKTOP, area);
            let mut background = area.clone();
            for top in state.top_levels() {
                if clips_out(state, top) {
                    background = background.diff(&shape(state, top));
                }
            }
            if flags & RDW_ALLCHILDREN != 0 {
                for top in state.top_levels() {
                    if state.window(top).is_some_and(|w| w.style & WS_VISIBLE != 0) {
                        redraw_tree(state, top, area, flags);
                    }
                }
            }
            paint_background(cpu, &background);
        } else {
            redraw_tree(state, hwnd, area, flags);
        }
        thread::wake(cpu);
    }
    if flags & (RDW_UPDATENOW | RDW_ERASENOW) == 0 {
        return Some(TRUE);
    }
    let state = user(cpu);
    let list = if flags & RDW_NOCHILDREN != 0 {
        vec![hwnd]
    } else {
        let mut list = super::window::pre_order(state, hwnd);
        if flags & RDW_CLIPPED_CHILDREN != 0 {
            let clipped = |&h: &u32| {
                let mut at = h;
                while at != hwnd {
                    at = state.parent(at);
                    if !clips_children(state, at) {
                        return false;
                    }
                }
                true
            };
            list.retain(clipped);
        }
        list
    };
    let mut vars = vec![K_REDRAW, hwnd, flags, 0, 0, 0, 0, 0];
    vars.extend(list);
    task::start(cpu, TASK_PAINT, vars, 0)
}

/// UpdateWindow(hwnd): WM_PAINT now, to it and its children that need
/// it.
pub fn update_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 || !user(cpu).is_window(args[0]) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    }
    redraw_window(cpu, &[args[0], 0, 0, RDW_UPDATENOW | RDW_ALLCHILDREN])
}

/// InvalidateRect(hwnd, rect, erase): 0 for the window repaints all.
pub fn invalidate_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, rect, erase) = (args[0], args[1], args[2]);
    if hwnd == 0 {
        let flags = RDW_ALLCHILDREN | RDW_INVALIDATE | RDW_FRAME | RDW_ERASE | RDW_ERASENOW;
        return redraw_window(cpu, &[0, 0, 0, flags]);
    }
    let flags = RDW_INVALIDATE | if erase != 0 { RDW_ERASE } else { 0 };
    redraw_window(cpu, &[hwnd, rect, 0, flags])
}

/// InvalidateRect(hwnd, `rect`, FALSE), for a rectangle that isn't in the
/// program's memory.
pub(crate) fn invalidate_area(cpu: &mut Cpu, hwnd: u32, rect: Rect) {
    let state = user(cpu);
    if !rect.is_empty() && state.is_window(hwnd) {
        let client = state.screen_client(hwnd);
        let area = Region::from_rect(rect.offset(client.left, client.top));
        redraw(cpu, hwnd, &area, RDW_INVALIDATE);
    }
}

/// InvalidateRect(hwnd, `rect`, TRUE), for a rectangle that isn't in the
/// program's memory.
pub(crate) fn erase_area(cpu: &mut Cpu, hwnd: u32, rect: Rect) {
    let state = user(cpu);
    if !rect.is_empty() && state.is_window(hwnd) {
        let client = state.screen_client(hwnd);
        let area = Region::from_rect(rect.offset(client.left, client.top));
        redraw(cpu, hwnd, &area, RDW_INVALIDATE | RDW_ERASE);
    }
}

/// InvalidateRgn(hwnd, region, erase).
pub fn invalidate_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, rgn, erase) = (args[0], args[1], args[2]);
    if hwnd == 0 {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    }
    let flags = RDW_INVALIDATE | if erase != 0 { RDW_ERASE } else { 0 };
    redraw_window(cpu, &[hwnd, 0, rgn, flags])
}

/// ValidateRect(hwnd, rect): 0 for the window repaints all, as
/// InvalidateRect does.
pub fn validate_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return invalidate_rect(cpu, &[0, 0, 1]);
    }
    redraw_window(cpu, &[args[0], args[1], 0, RDW_VALIDATE])
}

/// ValidateRgn(hwnd, region).
pub fn validate_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    }
    redraw_window(cpu, &[args[0], 0, args[1], RDW_VALIDATE])
}

/// GetUpdateRect(hwnd, rect, erase): whether the window needs painting,
/// with the box of its update region in client coordinates.
pub fn get_update_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, rect, erase) = (args[0], args[1], args[2]);
    if !user(cpu).is_window(hwnd) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    }
    if erase != 0 {
        let vars = vec![K_UPDATE_RECT, hwnd, 0, 0, 0, rect, 0, hwnd];
        return task::start(cpu, TASK_PAINT, vars, 0);
    }
    Some(update_rect_result(cpu, hwnd, rect))
}

fn update_rect_result(cpu: &mut Cpu, hwnd: u32, rect: u32) -> u32 {
    let state = user(cpu);
    let client = state.screen_client(hwnd);
    let wr = state.screen_rect(hwnd);
    // The box of the whole region, clipped: only a frame left to paint
    // gives the whole client area here, and an empty GetUpdateRgn.
    let update = state.window(hwnd).map_or(Rect::default(), |w| w.update.bounds());
    let any = !update.is_empty();
    if rect != 0 {
        let b = update
            .offset(wr.left, wr.top)
            .intersect(&shown_client(state, hwnd));
        let b = if b.is_empty() {
            Rect::default()
        } else {
            b.offset(-client.left, -client.top)
        };
        b.write(cpu, rect);
    }
    any as u32
}

/// GetUpdateRgn(hwnd, region, erase): the update region in client
/// coordinates, and its kind.
pub fn get_update_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, rgn, erase) = (args[0], args[1], args[2]);
    if !user(cpu).is_window(hwnd) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    }
    if erase != 0 {
        let vars = vec![K_UPDATE_RGN, hwnd, 0, 0, 0, rgn, 0, hwnd];
        return task::start(cpu, TASK_PAINT, vars, 0);
    }
    Some(update_rgn_result(cpu, hwnd, rgn))
}

fn update_rgn_result(cpu: &mut Cpu, hwnd: u32, rgn: u32) -> u32 {
    let state = user(cpu);
    let client = state.screen_client(hwnd);
    let wr = state.screen_rect(hwnd);
    let region = state.window(hwnd).map_or(Region::new(), |w| {
        w.update
            .offset_by(wr.left, wr.top)
            .and_rect(&shown_client(state, hwnd))
            .offset_by(-client.left, -client.top)
    });
    let kind = region.kind();
    if !gdi32::set_region(cpu, rgn, region) {
        return 0;
    }
    kind
}

/// ExcludeUpdateRgn(hdc, hwnd): the DC no longer draws where the window
/// needs painting.
pub fn exclude_update_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, hwnd) = (args[0], args[1]);
    let Some(dc) = gdi32::gdi(cpu).dc(hdc).cloned() else {
        return Some(0);
    };
    if !user(cpu).is_window(hwnd) {
        return Some(0);
    }
    let update = client_update(user(cpu), hwnd);
    let (vis, origin) = gdi32::dc::visible(cpu, &dc);
    let update = update.offset_by(-origin.0, -origin.1);
    let (w, h) = gdi32::dc::device_size(cpu, &dc);
    let clip = dc
        .attrs
        .clip
        .clone()
        .unwrap_or_else(|| Region::from_rect(Rect::new(0, 0, w, h)))
        .diff(&update);
    let kind = clip.and(&vis).kind();
    gdi32::dc::with(cpu, hdc, |d| d.attrs.clip = Some(clip));
    Some(kind)
}

/// The paint task's steps.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(V_KIND) {
        K_BEGIN => begin_step(cpu, t, value),
        K_REDRAW => redraw_step(cpu, t, value),
        K_UPDATE_RECT | K_UPDATE_RGN => {
            if t.step == 0 {
                t.step = STEP_ERASE;
            }
            if let Some(next) = erase_step(cpu, t, value, false) {
                return next;
            }
            let (hwnd, out) = (t.var(V_HWND), t.var(V_OUT));
            Next::Done(if t.var(V_KIND) == K_UPDATE_RECT {
                update_rect_result(cpu, hwnd, out)
            } else {
                update_rgn_result(cpu, hwnd, out)
            })
        }
        K_SCROLL => scroll_step(cpu, t),
        K_SCROLLED => scrolled_step(cpu, t),
        _ => Next::Done(0),
    }
}

fn begin_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.step == 0 {
        t.step = STEP_ERASE;
    }
    if let Some(next) = erase_step(cpu, t, value, true) {
        return next;
    }
    let (hwnd, hdc, ps) = (t.var(V_HWND), t.var(V_HDC), t.var(V_OUT));
    write_paint_struct(cpu, hwnd, hdc, ps);
    Next::Done(hdc)
}

/// Windows 98 SE defers a synchronous transparent window paint (child
/// or top-level) behind a sibling of the same thread that has a paint
/// of its own. Either sibling may be transparent. Pending paints of a
/// sibling's children don't defer this paint.
fn synchronous_paint_blocked(state: &State, hwnd: u32, window: &Window) -> bool {
    window.ex_style & WS_EX_TRANSPARENT != 0
        && super::window::siblings_below(state, hwnd)
            .iter()
            .any(|&h| {
                state
                    .window(h)
                    .is_some_and(|sibling| sibling.tid == window.tid && needs_paint(sibling))
            })
}

/// RedrawWindow's RDW_ERASENOW and RDW_UPDATENOW: the windows in the
/// list erased, or sent WM_PAINT, each once.
fn redraw_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let root = t.var(V_HWND);
    let flags = t.var(V_FLAGS);
    loop {
        if t.step >= STEP_ERASE {
            if let Some(next) = erase_step(cpu, t, value, false) {
                return next;
            }
            t.step = 0;
            continue;
        }
        if t.step == 1 {
            // WM_PAINT returned.
            t.step = 0;
        }
        let at = t.var(V_AT) as usize;
        let Some(&hwnd) = t.vars.get(V_LIST + at) else {
            return Next::Done(TRUE);
        };
        let state = user(cpu);
        let Some(w) = state.window(hwnd) else {
            t.set(V_AT, at as u32 + 1);
            continue;
        };
        if !state.is_visible(hwnd) {
            t.set(V_AT, at as u32 + 1);
            continue;
        }
        let paint = w.paint;
        let needs = needs_paint(w);
        if flags & RDW_UPDATENOW != 0 && hwnd != DESKTOP {
            // Windows 98 leaves a transparent window and its
            // descendants pending when a sibling underneath it still
            // needs painting, both when the transparent window itself
            // is dirty and when it is the root of UpdateWindow or
            // RedrawWindow(RDW_UPDATENOW). The walk continues with the
            // remaining windows without revisiting the skipped subtree,
            // even if it then paints the sibling. When a parent walk
            // visits a clean transparent child, it still descends into
            // that child's descendants.
            if (needs || hwnd == root) && synchronous_paint_blocked(state, hwnd, w) {
                let mut next = at + 1;
                while let Some(&desc) = t.vars.get(V_LIST + next)
                    && state.is_descendant(hwnd, desc)
                {
                    next += 1;
                }
                t.set(V_AT, next as u32);
                continue;
            }
            t.set(V_AT, at as u32 + 1);
            if needs {
                // UpdateWindow sends an internal paint's WM_PAINT once
                // too, as GetMessage gives it (`take_message`).
                if let Some(w) = user(cpu).window_mut(hwnd)
                    && w.update.is_empty()
                {
                    w.paint &= !PAINT_INTERNAL;
                }
                t.step = 1;
                return send(cpu, hwnd, WM_PAINT, 0, 0, 1);
            }
            continue;
        }
        if paint & (PAINT_ERASE | PAINT_FRAME) != 0 && t.step == 0 {
            // Erase this one, then come back to the next.
            t.set(V_AT, at as u32 + 1);
            t.set(V_CUR, hwnd);
            t.set(V_HDC, 0);
            t.step = STEP_ERASE;
            continue;
        }
        t.set(V_AT, at as u32 + 1);
    }
}

/// After DispatchMessageA of WM_PAINT: a window that painted without
/// BeginPaint still gets the WM_NCPAINT and WM_ERASEBKGND it needs. The
/// call goes on at `step`.
pub fn pending_erase(cpu: &mut Cpu, hwnd: u32, step: u16) -> Option<Next> {
    let w = user(cpu).window(hwnd)?;
    if w.paint & (PAINT_ERASE | PAINT_FRAME) == 0 {
        return None;
    }
    let flags = RDW_NOINTERNALPAINT | RDW_ERASENOW | RDW_NOCHILDREN;
    Some(Next::call(
        address_of(cpu, "RedrawWindow"),
        &[hwnd, 0, 0, flags],
        step,
    ))
}

// Scrolling.

/// Copy `rect` (or the DC's clip box) of the DC by (`dx`, `dy`) units
/// within `clip`, and return the part it uncovered. The rectangles and the
/// answer are in device coordinates. A pixel whose place before was covered
/// or out of the window has no picture to copy: it keeps what it shows and
/// is uncovered too, or what covered it would show twice. So is one in
/// `waiting`, what is still to be painted, or one that comes from there
/// (fixtures/probe-scroll-covered on Windows 98 SE).
fn scroll_bits(
    cpu: &mut Cpu,
    hdc: u32,
    dx: i32,
    dy: i32,
    rect: Option<Rect>,
    clip: Option<Rect>,
    waiting: &Region,
) -> Region {
    let Some(dc) = gdi32::gdi(cpu).dc(hdc).cloned() else {
        return Region::new();
    };
    let (mut vis, origin) = gdi32::dc::effective_clip(cpu, &dc);
    if matches!(dc.kind, gdi32::dc::DISPLAY | WINDOW) {
        let screen = user(cpu).screen_client(DESKTOP);
        vis = vis.and_rect(&screen.offset(-origin.0, -origin.1));
    }
    let b = vis.bounds();
    let whole = scroll_box(&dc, &b);
    let clip = clip.map_or(whole, |c| c.intersect(&whole));
    let rect = rect.unwrap_or(whole);
    let by = scroll_pixels(&dc, dx, dy);
    let src = rect.intersect(&clip);
    // Where the rectangle gets to, also from places the clip leaves out.
    let reached = rect.offset(by.0, by.1).intersect(&clip);
    let dst = src.offset(by.0, by.1).intersect(&clip);
    // All of the place it goes to but what had no picture to give.
    let shown = vis.diff(waiting);
    // A scale can round the source to a pixel past the window.
    let missing = Region::from_rect(src.intersect(&b)).diff(&shown);
    let copied = shown
        .and_rect(&dst)
        .diff(&missing.offset_by(by.0, by.1));
    if !copied.is_empty() {
        // The copy itself is in units, which a scale can round to another
        // number of pixels.
        let (left, top) = dc.to_logical(dst.left, dst.top);
        let (right, bottom) = dc.to_logical(dst.right, dst.bottom);
        let args = [
            hdc,
            left as u32,
            top as u32,
            right.wrapping_sub(left) as u32,
            bottom.wrapping_sub(top) as u32,
            hdc,
            left.wrapping_sub(dx) as u32,
            top.wrapping_sub(dy) as u32,
            0x00CC_0020,
        ];
        let kept = dc.attrs.clip.clone();
        gdi32::dc::with(cpu, hdc, |d| d.attrs.clip = Some(copied.clone()));
        draw::bit_blt(cpu, &args);
        gdi32::dc::with(cpu, hdc, |d| d.attrs.clip = kept);
    }
    vis.and_rect(&src)
        .or(&vis.and_rect(&reached))
        .diff(&copied)
}

/// The furthest a scroll goes and a rectangle for it reaches, in units:
/// beyond any window, and small enough to add a DC's origins to.
const SCROLL_REACH: i32 = 1 << 28;

/// The pixels that `dx` and `dy` units are in the DC: between the point
/// 0, 0 and the one at `dx`, `dy`. A half rounds away from the DC's origin
/// on Windows 98 SE (fixtures/probe-scroll-covered), so with the origin at
/// 0, 0 they are as many to the left as to the right and up as down.
fn scroll_pixels(dc: &gdi32::dc::Dc, dx: i32, dy: i32) -> (i32, i32) {
    let a = &dc.attrs;
    let on = |d: i32, org: i32, window: i32, viewport: i32| {
        if window == viewport {
            return d;
        }
        let at = |v: i32| {
            let v = (v as f64 - org as f64) * viewport as f64 / window as f64;
            v.round() as i32
        };
        at(d).saturating_sub(at(0))
    };
    (
        on(dx, a.window_org.0, a.window_ext.0, a.viewport_ext.0),
        on(dy, a.window_org.1, a.window_ext.1, a.viewport_ext.1),
    )
}

/// The box `r` as a scroll takes it that is given no rectangle: put in the
/// DC's units, and back in pixels. At 3 pixels to 2 units 160 pixels are
/// 107 units, which are 161 (fixtures/probe-scroll-covered on Windows
/// 98 SE).
fn scroll_box(dc: &gdi32::dc::Dc, r: &Rect) -> Rect {
    let (left, top) = dc.to_logical(r.left, r.top);
    let (right, bottom) = dc.to_logical(r.right, r.bottom);
    dc.rect_to_device(&Rect::new(left, top, right, bottom))
}

/// A program's rectangle in the DC's units, for `scroll_bits`. One with its
/// right side left of its left one on the screen, or its bottom above its
/// top, is empty: where the y axis points up its top is the greater number
/// (fixtures/probe-scroll-covered on Windows 98 SE).
fn scroll_rect(dc: &gdi32::dc::Dc, r: &Rect) -> Rect {
    let near = |v: i32| v.clamp(-SCROLL_REACH, SCROLL_REACH);
    let (left, top) = dc.to_device(near(r.left), near(r.top));
    let (right, bottom) = dc.to_device(near(r.right), near(r.bottom));
    if left < right && top < bottom {
        Rect::new(left, top, right, bottom)
    } else {
        Rect::default()
    }
}

/// ScrollDC(hdc, dx, dy, scroll, clip, update region, update rect): the
/// region is in the client area's pixels, and the rectangle in the DC's
/// units, its top the greater number where the y axis points up
/// (fixtures/probe-scroll-covered on Windows 98 SE).
pub fn scroll_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hdc, dx, dy, scroll, clip, rgn, prc] = args else {
        unreachable!()
    };
    let Some(dc) = gdi32::gdi(cpu).dc(hdc).cloned() else {
        return Some(FALSE);
    };
    let rect = (scroll != 0).then(|| scroll_rect(&dc, &Rect::read(cpu, scroll)));
    let clip = (clip != 0).then(|| scroll_rect(&dc, &Rect::read(cpu, clip)));
    let none = Region::new();
    let uncovered = scroll_bits(cpu, hdc, dx as i32, dy as i32, rect, clip, &none);
    if rgn != 0 {
        gdi32::set_region(cpu, rgn, uncovered.clone());
    }
    if prc != 0 {
        let b = uncovered.bounds();
        let units = match gdi32::gdi(cpu).dc(hdc) {
            Some(dc) if !b.is_empty() => {
                let (left, top) = dc.to_logical(b.left, b.top);
                let (right, bottom) = dc.to_logical(b.right, b.bottom);
                Rect::new(left, top, right, bottom)
            }
            _ => b,
        };
        units.write(cpu, prc);
    }
    Some(TRUE)
}

/// ScrollWindow(hwnd, dx, dy, rect, clip): its children move with it when
/// it scrolls all its client area. It answers as ScrollWindowEx does.
pub fn scroll_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let flags = SW_INVALIDATE | SW_ERASE | if args[3] == 0 { SW_SCROLLCHILDREN } else { 0 };
    let a = [args[0], args[1], args[2], args[3], args[4], 0, 0, flags];
    scroll(cpu, &a, true)
}

/// ScrollWindowEx(hwnd, dx, dy, rect, clip, update region, update rect,
/// flags): the kind of the region it uncovered.
pub fn scroll_window_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    scroll(cpu, args, false)
}

/// The DC that the window or its class has for good, and GetDCEx's flags
/// that it has if this window had it last: (0, 0) if it isn't made yet.
/// None for a window that gets one of the cache.
fn held_dc(cpu: &mut Cpu, hwnd: u32) -> Option<(u32, u32)> {
    let state = user(cpu);
    let w = state.window(hwnd)?;
    let class = state.classes.get(w.class as usize)?.as_ref()?;
    let hdc = if class.style & super::class::CS_OWNDC != 0 {
        w.dc
    } else if class.style & super::class::CS_CLASSDC != 0 {
        class.dc
    } else {
        return None;
    };
    match gdi32::gdi(cpu).dc(hdc) {
        Some(dc) if dc.hwnd == hwnd => Some((hdc, dc.flags)),
        _ => Some((0, 0)),
    }
}

/// The children of a window that is hidden, or whose clip or client area
/// is empty, move too, though there is nothing to copy or to paint
/// (fixtures/probe-scroll-covered on Windows 98 SE).
///
/// ScrollWindow (`plain`) of a window with a DC of its own or its class's
/// scrolls in that DC: its units, origin and clip region count, and the
/// children move by the pixels that makes. ScrollWindowEx doesn't use it.
/// The caret is out of the picture that is copied.
fn scroll(cpu: &mut Cpu, args: &[u32], plain: bool) -> Option<u32> {
    let &[hwnd, dx, dy, rect, clip, rgn, prc, flags] = args else {
        unreachable!()
    };
    let (dx, dy) = (dx as i32, dy as i32);
    let state = user(cpu);
    if state.window(hwnd).is_none() {
        return Some(0);
    }
    let visible = state.is_visible(hwnd);
    let client = state.screen_client(hwnd);
    let whole = Rect::new(0, 0, client.width(), client.height());
    // The rectangles and the distance in pixels.
    let mut rc = whole;
    let mut cliprc = whole;
    let mut by = (dx, dy);
    let mut uncovered = Region::new();
    let mut simple = false;
    let mut moves = Vec::new();
    let scrolls = dx != 0 || dy != 0;
    let caret = user(cpu).caret.hwnd;
    let caret = scrolls && caret != 0 && {
        let state = user(cpu);
        caret == hwnd || state.is_descendant(hwnd, caret)
    };
    if caret {
        super::input::hide_caret(cpu, &[0]);
    }
    if scrolls {
        // ScrollWindow of a program for a Windows before 3.10 copies what
        // waits to be painted, and what was to paint moves with it.
        let copies_waiting = plain && before_310(cpu, hwnd);
        let state = user(cpu);
        let style = state.window(hwnd).map_or(0, |w| w.style);
        let waiting = client_update(state, hwnd).offset_by(-client.left, -client.top);
        // Children that move take their pictures along, also with
        // WS_CLIPCHILDREN.
        let mut dcx = if flags & SW_SCROLLCHILDREN == 0 {
            DCX_USESTYLE
        } else if style & WS_CLIPSIBLINGS != 0 {
            DCX_CLIPSIBLINGS
        } else {
            0
        };
        let held = if plain { held_dc(cpu, hwnd) } else { None };
        if held.is_none() {
            dcx |= DCX_CACHE;
        }
        let hdc = window_dc(cpu, hwnd, dcx, None);
        if let Some(dc) = gdi32::gdi(cpu).dc(hdc).cloned() {
            rc = scroll_box(&dc, &whole);
            cliprc = rc;
            if clip != 0 {
                let given = scroll_rect(&dc, &Rect::read(cpu, clip));
                cliprc = cliprc.intersect(&given);
            }
            if rect != 0 {
                rc = scroll_rect(&dc, &Rect::read(cpu, rect));
            }
            by = scroll_pixels(&dc, dx, dy);
            simple = gdi32::dc::effective_clip(cpu, &dc).0.kind() == gdi32::region::SIMPLEREGION;
        }
        let none = Region::new();
        let excluded = if copies_waiting { &none } else { &waiting };
        if visible && !cliprc.is_empty() {
            uncovered = scroll_bits(cpu, hdc, dx, dy, Some(rc), Some(cliprc), excluded);
        }
        release_dc(cpu, &[hwnd, hdc]);
        if let Some((own, flags)) = held.filter(|h| h.0 != 0) {
            // The program goes on with it as it was.
            gdi32::dc::with(cpu, own, |d| d.flags = flags);
        }
        if copies_waiting && visible {
            // It reaches the children too, where they are before they
            // move, and moves also where the clip lets nothing be copied.
            let along = waiting.and_rect(&rc).offset_by(by.0, by.1);
            let area = along.offset_by(client.left, client.top);
            let rdw = RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN;
            redraw_tree(user(cpu), hwnd, &area, rdw);
        }
        // What it scrolled under a window above it doesn't show there.
        let cliprc = cliprc.intersect(&whole);
        if visible && !cliprc.is_empty() {
            let scrolled = cliprc.offset(client.left, client.top);
            stale_bits_under(user(cpu), hwnd, &Region::from_rect(scrolled));
        }
    }
    if scrolls {
        // The pictures of the children have moved with the rest: only
        // their places are left to change. They hear of it when all the
        // client area scrolls.
        let state = user(cpu);
        let under = super::input::under_cursor(state);
        let mut changed = Vec::new();
        if flags & SW_SCROLLCHILDREN != 0 {
            let children = state
                .window(hwnd)
                .map(|w| w.children.clone())
                .unwrap_or_default();
            for child in children {
                let Some(c) = state.window_mut(child) else {
                    continue;
                };
                if rect == 0 || !c.rect.intersect(&rc).is_empty() {
                    c.rect = c.rect.offset(by.0, by.1);
                    c.client = c.client.offset(by.0, by.1);
                    if c.style & (WS_MINIMIZE | WS_MAXIMIZE) == 0 {
                        c.normal = c.rect;
                    }
                    changed.push(child);
                }
            }
        }
        if rect == 0 {
            moves.clone_from(&changed);
        }
        if caret {
            // It goes along where the children do.
            let c = &mut user(cpu).caret;
            let at = Rect::new(c.pos.0, c.pos.1, c.pos.0 + c.width, c.pos.1 + c.height);
            let touched = rect == 0 || !at.intersect(&rc).is_empty();
            if c.hwnd == hwnd && flags & SW_SCROLLCHILDREN != 0 && touched {
                c.pos = (c.pos.0 + by.0, c.pos.1 + by.1);
            }
            super::input::show_caret(cpu, &[0]);
        }
        // The window that is under the cursor now hears of the mouse.
        let state = user(cpu);
        let now = super::input::under_cursor(state);
        let over = changed
            .iter()
            .find(|&&c| c == now || state.is_descendant(c, now));
        if let Some(&child) = over.or(changed.first()) {
            super::input::window_moved(cpu, child, under, true);
        }
    }
    if flags & SW_INVALIDATE != 0 && !uncovered.is_empty() {
        let mut rdw = RDW_INVALIDATE;
        if flags & SW_ERASE != 0 {
            rdw |= RDW_ERASE;
        }
        if flags & SW_SCROLLCHILDREN != 0 {
            rdw |= RDW_ALLCHILDREN;
        }
        let area = uncovered.offset_by(client.left, client.top);
        let state = user(cpu);
        redraw_tree(state, hwnd, &area, rdw);
        thread::wake(cpu);
    }
    let mut kind = uncovered.kind();
    if simple && rgn == 0 && prc == 0 && flags & SW_INVALIDATE == 0 {
        // Nobody wants the region, and Windows doesn't work out its shape.
        kind = kind.min(gdi32::region::SIMPLEREGION);
    }
    if rgn != 0 {
        gdi32::set_region(cpu, rgn, uncovered.clone());
    }
    if prc != 0 {
        uncovered.bounds().write(cpu, prc);
    }
    if moves.is_empty() {
        return Some(kind);
    }
    let mut vars = vec![K_SCROLLED, hwnd, flags, 0, 0, 0, kind, 0];
    vars.extend(moves);
    task::start(cpu, TASK_PAINT, vars, 0)
}

/// After ScrollWindow and ScrollWindowEx: WM_MOVE to each child that they
/// moved, and nothing else but what the mouse sends if one is under it now
/// (fixtures/probe-scroll-covered). SW_ERASE sends nothing: the erase it
/// asks for waits for BeginPaint (fixtures/probe-erase-again on Windows 98
/// SE).
fn scrolled_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let at = t.var(V_AT) as usize;
    let Some(&child) = t.vars.get(V_LIST + at) else {
        return Next::Done(t.var(V_RESULT));
    };
    t.set(V_AT, at as u32 + 1);
    let client = user(cpu)
        .window(child)
        .map(|w| w.client)
        .unwrap_or_default();
    let place = super::make_long(client.left, client.top);
    Next::call(
        address_of(cpu, "SendMessageA"),
        &[child, WM_MOVE, 0, place],
        1,
    )
}

/// The step of a scroll in a state of an older version, which moved the
/// children with SetWindowPos.
fn scroll_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let at = t.var(V_AT) as usize;
    if let Some(m) = t
        .vars
        .get(V_LIST + 3 * at..V_LIST + 3 * at + 3)
        .map(<[u32]>::to_vec)
    {
        t.set(V_AT, at as u32 + 1);
        let flags = SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE;
        return Next::call(
            address_of(cpu, "SetWindowPos"),
            &[m[0], 0, m[1], m[2], 0, 0, flags],
            1,
        );
    }
    Next::Done(t.var(V_RESULT))
}

// Drawing.

/// A brush FillRect takes: a COLOR_ index + 1 is the color's brush, and
/// 0 the DC's own.
fn brush_of(cpu: &mut Cpu, hdc: u32, brush: u32) -> u32 {
    if brush == 0 {
        return gdi32::gdi(cpu).dc(hdc).map_or(0, |d| d.attrs.brush);
    }
    if brush <= 25 {
        return sysparams::brush(cpu, brush - 1);
    }
    brush
}

/// The brush that FillRect and FrameRect were given for a metafile DC, or
/// for a system color's number plus one that color's.
fn metafile_brush(cpu: &mut Cpu, brush: u32) -> u32 {
    match brush {
        1..=25 => sysparams::brush(cpu, brush - 1),
        _ => brush,
    }
}

/// The device rectangle of the logical rectangle `r` on `hdc`.
fn device_rect(cpu: &mut Cpu, hdc: u32, r: Rect) -> Option<Rect> {
    let dc = gdi32::gdi(cpu).dc(hdc)?;
    Some(dc.rect_to_device(&r).ordered())
}

/// Fill the logical rectangle `r` of `hdc` with `brush`.
pub fn fill(cpu: &mut Cpu, hdc: u32, r: Rect, brush: u32) -> bool {
    if gdi32::record::recording(cpu, hdc) {
        let brush = metafile_brush(cpu, brush);
        let r = [r.left, r.top, r.width(), r.height()];
        return gdi32::record::fill(cpu, hdc, &[r], Some(brush));
    }
    let brush = brush_of(cpu, hdc, brush);
    let Some(d) = device_rect(cpu, hdc, r) else {
        return false;
    };
    if d.is_empty() {
        return true;
    }
    draw::fill_device_rect(cpu, hdc, d, brush)
}

/// Fill the logical rectangle `r` of `hdc` with a system color.
pub fn fill_color(cpu: &mut Cpu, hdc: u32, r: Rect, color: u32) {
    let brush = sysparams::brush(cpu, color);
    fill(cpu, hdc, r, brush);
}

/// FillRect(hdc, rect, brush).
pub fn fill_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = Rect::read(cpu, args[1]);
    Some(fill(cpu, args[0], r, args[2]) as u32)
}

/// FrameRect(hdc, rect, brush): a line a unit wide inside it.
pub fn frame_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, brush) = (args[0], args[2]);
    let r = Rect::read(cpu, args[1]).ordered();
    if r.is_empty() {
        return Some(TRUE);
    }
    if gdi32::record::recording(cpu, hdc) {
        let brush = metafile_brush(cpu, brush);
        let (w, h) = (r.width(), r.height());
        let sides = [
            [r.left, r.top, w, 1],
            [r.left, r.bottom - 1, w, 1],
            [r.left, r.top + 1, 1, h - 2],
            [r.right - 1, r.top + 1, 1, h - 2],
        ];
        let done = gdi32::record::fill(cpu, hdc, &sides, Some(brush));
        return Some(done as u32);
    }
    let brush = brush_of(cpu, hdc, brush);
    let Some(d) = device_rect(cpu, hdc, r) else {
        return Some(FALSE);
    };
    for side in [
        Rect::new(d.left, d.top, d.right, d.top + 1),
        Rect::new(d.left, d.bottom - 1, d.right, d.bottom),
        Rect::new(d.left, d.top, d.left + 1, d.bottom),
        Rect::new(d.right - 1, d.top, d.right, d.bottom),
    ] {
        draw::fill_device_rect(cpu, hdc, side, brush);
    }
    Some(TRUE)
}

/// InvertRect(hdc, rect).
pub fn invert_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = Rect::read(cpu, args[1]);
    if gdi32::record::recording(cpu, args[0]) {
        let r = [r.left, r.top, r.width(), r.height()];
        return Some(gdi32::record::fill(cpu, args[0], &[r], None) as u32);
    }
    let Some(d) = device_rect(cpu, args[0], r) else {
        return Some(FALSE);
    };
    draw::invert_device_rect(cpu, args[0], d);
    Some(TRUE)
}

/// DrawFocusRect(hdc, rect).
pub fn draw_focus_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = Rect::read(cpu, args[1]);
    let Some(d) = device_rect(cpu, args[0], r) else {
        return Some(FALSE);
    };
    draw::focus_device_rect(cpu, args[0], d);
    Some(TRUE)
}

/// Draw the logical line from `a` to `b` (without its end) in a system
/// color.
fn line(cpu: &mut Cpu, hdc: u32, a: (i32, i32), b: (i32, i32), color: u32) {
    let Some(dc) = gdi32::gdi(cpu).dc(hdc).cloned() else {
        return;
    };
    let rgb = user(cpu).color(color);
    draw::device_line(
        cpu,
        hdc,
        dc.to_device(a.0, a.1),
        dc.to_device(b.0, b.1),
        rgb,
    );
}

const BDR_RAISEDOUTER: u32 = 0x0001;
const BDR_SUNKENOUTER: u32 = 0x0002;
const BDR_RAISEDINNER: u32 = 0x0004;
const BDR_SUNKENINNER: u32 = 0x0008;
const BDR_OUTER: u32 = 0x0003;
const BDR_INNER: u32 = 0x000C;
pub const EDGE_RAISED: u32 = BDR_RAISEDOUTER | BDR_RAISEDINNER;
pub const EDGE_SUNKEN: u32 = BDR_SUNKENOUTER | BDR_SUNKENINNER;
pub const EDGE_ETCHED: u32 = BDR_SUNKENOUTER | BDR_RAISEDINNER;

pub const BF_LEFT: u32 = 0x0001;
pub const BF_TOP: u32 = 0x0002;
pub const BF_RIGHT: u32 = 0x0004;
pub const BF_BOTTOM: u32 = 0x0008;
pub const BF_RECT: u32 = 0x000F;
const BF_DIAGONAL: u32 = 0x0010;
pub const BF_MIDDLE: u32 = 0x0800;
pub const BF_SOFT: u32 = 0x1000;
pub const BF_ADJUST: u32 = 0x2000;
pub const BF_FLAT: u32 = 0x4000;
pub const BF_MONO: u32 = 0x8000;

/// DrawEdge's colors, by the edge's bits: Wine's tables (uitools.c, under
/// the LGPL 2.1 or later: Copyright 1997 Dimitrie O. Paun, Copyright 1997
/// Bertho A. Stultiens).
const N: i8 = -1;
const LT_INNER_NORMAL: [i8; 16] = [N, N, N, N, N, 20, 20, N, N, 21, 21, N, N, N, N, N];
const LT_OUTER_NORMAL: [i8; 16] = [N, 22, 16, N, 20, 22, 16, N, 21, 22, 16, N, N, 22, 16, N];
const RB_INNER_NORMAL: [i8; 16] = [N, N, N, N, N, 16, 16, N, N, 22, 22, N, N, N, N, N];
const RB_OUTER_NORMAL: [i8; 16] = [N, 21, 20, N, 16, 21, 20, N, 22, 21, 20, N, N, 21, 20, N];
const LT_INNER_SOFT: [i8; 16] = [N, N, N, N, N, 22, 22, N, N, 16, 16, N, N, N, N, N];
const LT_OUTER_SOFT: [i8; 16] = [N, 20, 21, N, 22, 20, 21, N, 16, 20, 21, N, N, 20, 21, N];
const LTRB_OUTER_MONO: [i8; 16] = [N, 6, 6, 6, 5, 6, 6, 6, 5, 6, 6, 6, 5, 6, 6, 6];
const LTRB_INNER_MONO: [i8; 16] = [N, N, N, N, N, 5, 5, 5, N, 5, 5, 5, N, 5, 5, 5];
const LTRB_OUTER_FLAT: [i8; 16] = [
    N, 16, 16, 16, 15, 16, 16, 16, 15, 16, 16, 16, 15, 16, 16, 16,
];
const LTRB_INNER_FLAT: [i8; 16] = [N, N, N, N, N, 15, 15, 15, N, 15, 15, 15, N, 15, 15, 15];

/// Draw an edge of the logical rectangle `r`: what DrawEdge does, with
/// the rectangle as BF_ADJUST leaves it.
pub fn edge(cpu: &mut Cpu, hdc: u32, r: Rect, kind: u32, flags: u32) -> (bool, Rect) {
    let i = (kind & (BDR_INNER | BDR_OUTER)) as usize;
    let ok = !((kind & BDR_INNER == BDR_INNER || kind & BDR_OUTER == BDR_OUTER)
        && flags & (BF_FLAT | BF_MONO) == 0);
    let (lt_in, lt_out, rb_in, rb_out) = if flags & BF_MONO != 0 {
        (
            LTRB_INNER_MONO[i],
            LTRB_OUTER_MONO[i],
            LTRB_INNER_MONO[i],
            LTRB_OUTER_MONO[i],
        )
    } else if flags & BF_FLAT != 0 {
        let inner = if LTRB_INNER_FLAT[i] != N {
            COLOR_BTNFACE as i8
        } else {
            N
        };
        (inner, LTRB_OUTER_FLAT[i], inner, LTRB_OUTER_FLAT[i])
    } else if flags & BF_SOFT != 0 {
        (
            LT_INNER_SOFT[i],
            LT_OUTER_SOFT[i],
            RB_INNER_NORMAL[i],
            RB_OUTER_NORMAL[i],
        )
    } else {
        (
            LT_INNER_NORMAL[i],
            LT_OUTER_NORMAL[i],
            RB_INNER_NORMAL[i],
            RB_OUTER_NORMAL[i],
        )
    };
    let all = |f: u32| (flags & f == f) as i32;
    let lb = all(BF_LEFT | BF_BOTTOM);
    let rt = all(BF_TOP | BF_RIGHT);
    let rb = all(BF_RIGHT | BF_BOTTOM);
    let lt = all(BF_LEFT | BF_TOP);
    let draw = |cpu: &mut Cpu, color: i8, a: (i32, i32), b: (i32, i32)| {
        if color != N {
            line(cpu, hdc, a, b, color as u32);
        }
    };
    if flags & BF_TOP != 0 {
        draw(cpu, lt_out, (r.left, r.top), (r.right, r.top));
    }
    if flags & BF_LEFT != 0 {
        draw(cpu, lt_out, (r.left, r.top), (r.left, r.bottom));
    }
    if flags & BF_BOTTOM != 0 {
        draw(
            cpu,
            rb_out,
            (r.left, r.bottom - 1),
            (r.right - 1, r.bottom - 1),
        );
    }
    if flags & BF_RIGHT != 0 {
        draw(cpu, rb_out, (r.right - 1, r.top), (r.right - 1, r.bottom));
    }
    if flags & BF_TOP != 0 {
        draw(
            cpu,
            lt_in,
            (r.left + lt, r.top + 1),
            (r.right - rt, r.top + 1),
        );
    }
    if flags & BF_LEFT != 0 {
        draw(
            cpu,
            lt_in,
            (r.left + 1, r.top + lt),
            (r.left + 1, r.bottom - lb),
        );
    }
    if flags & BF_BOTTOM != 0 {
        draw(
            cpu,
            rb_in,
            (r.left + lb, r.bottom - 2),
            (r.right - 1 - rb, r.bottom - 2),
        );
    }
    if flags & BF_RIGHT != 0 {
        draw(
            cpu,
            rb_in,
            (r.right - 2, r.top + 2 - rb),
            (r.right - 2, r.bottom - 2 + rt),
        );
    }
    let mut inner = r;
    if (flags & BF_MIDDLE != 0 && ok) || flags & BF_ADJUST != 0 {
        let add = (LTRB_INNER_MONO[i] != N) as i32 + (LTRB_OUTER_MONO[i] != N) as i32;
        if flags & BF_LEFT != 0 {
            inner.left += add;
        }
        if flags & BF_RIGHT != 0 {
            inner.right -= add;
        }
        if flags & BF_TOP != 0 {
            inner.top += add;
        }
        if flags & BF_BOTTOM != 0 {
            inner.bottom -= add;
        }
        if flags & BF_MIDDLE != 0 && ok {
            let color = if flags & BF_MONO != 0 {
                COLOR_WINDOW
            } else {
                COLOR_BTNFACE
            };
            fill_color(cpu, hdc, inner, color);
        }
    }
    let out = if flags & BF_ADJUST != 0 { inner } else { r };
    (ok, out)
}

/// DrawEdge(hdc, rect, edge, flags).
pub fn draw_edge(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, at, kind, flags) = (args[0], args[1], args[2], args[3]);
    let r = Rect::read(cpu, at);
    if flags & BF_DIAGONAL != 0 {
        // The diagonal edges: a line across, in the outer color.
        let color = if kind & (BDR_SUNKENOUTER | BDR_SUNKENINNER) != 0 {
            16
        } else {
            20
        };
        line(
            cpu,
            hdc,
            (r.left, r.bottom - 1),
            (r.right - 1, r.top),
            color,
        );
        return Some(TRUE);
    }
    let (ok, out) = edge(cpu, hdc, r, kind, flags);
    if flags & BF_ADJUST != 0 {
        out.write(cpu, at);
    }
    Some(ok as u32)
}

pub const DFC_CAPTION: u32 = 1;
pub const DFC_MENU: u32 = 2;
pub const DFC_SCROLL: u32 = 3;
pub const DFC_BUTTON: u32 = 4;

pub const DFCS_BUTTONCHECK: u32 = 0x0000;
pub const DFCS_BUTTONRADIOIMAGE: u32 = 0x0001;
pub const DFCS_BUTTONRADIOMASK: u32 = 0x0002;
pub const DFCS_BUTTONRADIO: u32 = 0x0004;
pub const DFCS_BUTTON3STATE: u32 = 0x0008;
pub const DFCS_BUTTONPUSH: u32 = 0x0010;
pub const DFCS_CAPTIONCLOSE: u32 = 0x0000;
pub const DFCS_CAPTIONMIN: u32 = 0x0001;
pub const DFCS_CAPTIONMAX: u32 = 0x0002;
pub const DFCS_CAPTIONRESTORE: u32 = 0x0003;
pub const DFCS_SCROLLUP: u32 = 0x0000;
pub const DFCS_SCROLLDOWN: u32 = 0x0001;
pub const DFCS_SCROLLLEFT: u32 = 0x0002;
pub const DFCS_SCROLLRIGHT: u32 = 0x0003;
pub const DFCS_SCROLLCOMBOBOX: u32 = 0x0005;
pub const DFCS_SCROLLSIZEGRIP: u32 = 0x0008;
pub const DFCS_MENUARROW: u32 = 0x0000;
pub const DFCS_MENUCHECK: u32 = 0x0001;
pub const DFCS_MENUBULLET: u32 = 0x0002;
pub const DFCS_INACTIVE: u32 = 0x0100;
pub const DFCS_PUSHED: u32 = 0x0200;
pub const DFCS_CHECKED: u32 = 0x0400;
pub const DFCS_ADJUSTRECT: u32 = 0x2000;
pub const DFCS_FLAT: u32 = 0x4000;
pub const DFCS_MONO: u32 = 0x8000;

/// The largest square in `r`, centered.
fn square_in(r: Rect) -> Rect {
    let size = r.width().min(r.height());
    let x = r.left + (r.width() - size) / 2;
    let y = r.top + (r.height() - size) / 2;
    Rect::sized(x, y, size, size)
}

/// The rows of the glyph of the caption button `glyph` (DFCS_CAPTION*)
/// drawn on the button `r`, as `spans` takes them. They are Windows
/// 98's Marlett glyphs: on the usual 16 by 14 button a 9-pixel square
/// two in from the left and the top holds the maximize box, the restore
/// boxes and the minimize bar, and the close cross is 8 by 7, centered.
fn caption_glyph(r: Rect, glyph: u32) -> Vec<(i32, i32, i32)> {
    let g = (r.height() - 5).max(3);
    let (x0, y0) = (r.left + (r.width() - g) / 2 - 1, r.top + (r.height() - g) / 2);
    // A box with a top two pixels thick.
    let boxed = |rows: &mut Vec<(i32, i32, i32)>, x: i32, y: i32, size: i32| {
        rows.push((y, x, x + size));
        rows.push((y + 1, x, x + size));
        for row in y + 2..y + size - 1 {
            rows.push((row, x, x + 1));
            rows.push((row, x + size - 1, x + size));
        }
        rows.push((y + size - 1, x, x + size));
    };
    let mut rows = Vec::new();
    match glyph {
        DFCS_CAPTIONCLOSE => {
            let n = g - 2;
            for i in 0..n {
                let y = y0 + 1 + i;
                rows.push((y, x0 + 2 + i, x0 + 4 + i));
                rows.push((y, x0 + 1 + n - i, x0 + 3 + n - i));
            }
        }
        DFCS_CAPTIONMIN => {
            for y in [y0 + g - 2, y0 + g - 1] {
                rows.push((y, x0 + 2, x0 + g - 1));
            }
        }
        DFCS_CAPTIONMAX => boxed(&mut rows, x0, y0, g),
        _ => {
            // Restore: a box behind and to the right of another.
            let s = g - 3;
            boxed(&mut rows, x0 + 3, y0, s);
            let (fx, fy) = (x0 + 1, y0 + 3);
            // The front box hides what of the back one it covers.
            rows = rows
                .into_iter()
                .flat_map(|(y, a, b)| {
                    if y < fy || y >= fy + s {
                        vec![(y, a, b)]
                    } else {
                        vec![(y, a, b.min(fx)), (y, a.max(fx + s), b)]
                    }
                })
                .filter(|&(_, a, b)| b > a)
                .collect();
            boxed(&mut rows, fx, fy, s);
        }
    }
    rows
}

/// Fill the rows of a shape: for each row `y` of `rows`, the columns
/// `x0..x1` it gives, in a system color.
fn spans(cpu: &mut Cpu, hdc: u32, rows: &[(i32, i32, i32)], color: u32) {
    let brush = sysparams::brush(cpu, color);
    for &(y, x0, x1) in rows {
        if x1 > x0 {
            fill(cpu, hdc, Rect::new(x0, y, x1, y + 1), brush);
        }
    }
}

/// A triangle pointing `dir` (0 up, 1 down, 2 left, 3 right) in `r`.
pub fn arrow(cpu: &mut Cpu, hdc: u32, r: Rect, dir: u32, color: u32) {
    let s = square_in(r);
    let size = (s.width() / 3).max(2);
    let (cx, cy) = (s.left + s.width() / 2, s.top + s.height() / 2);
    let mut rows = Vec::new();
    for i in 0..size {
        let half = size - 1 - i;
        match dir {
            0 => rows.push((
                cy - size / 2 + i,
                cx - (size - half) + 1,
                cx + (size - half),
            )),
            1 => rows.push((cy - size / 2 + i, cx - half, cx + half + 1)),
            2 => {
                for y in cy - i..=cy + i {
                    rows.push((y, cx - size / 2 + i, cx - size / 2 + i + 1));
                }
            }
            _ => {
                for y in cy - half..=cy + half {
                    rows.push((y, cx - size / 2 + i, cx - size / 2 + i + 1));
                }
            }
        }
    }
    spans(cpu, hdc, &rows, color);
}

/// A check mark in `r`.
pub fn check_mark(cpu: &mut Cpu, hdc: u32, r: Rect, color: u32) {
    let s = square_in(r);
    let x = s.left + (s.width() - 7) / 2;
    let y = s.top + (s.height() - 7) / 2;
    // The mark of Windows' check box: 7 columns, 3 pixels high each.
    let tops = [2, 3, 4, 3, 2, 1, 0];
    let rows: Vec<(i32, i32, i32)> = tops
        .iter()
        .enumerate()
        .flat_map(|(i, &t)| (0..3).map(move |k| (y + t + k, x + i as i32, x + i as i32 + 1)))
        .collect();
    spans(cpu, hdc, &rows, color);
}

/// A disc of radius `rad` at (`cx`, `cy`).
pub fn disc(cpu: &mut Cpu, hdc: u32, (cx, cy): (i32, i32), rad: i32, color: u32) {
    let mut rows = Vec::new();
    for dy in -rad..rad {
        let y = dy as f64 + 0.5;
        let half = ((rad * rad) as f64 - y * y).max(0.0).sqrt().round() as i32;
        rows.push((cy + dy, cx - half, cx + half));
    }
    spans(cpu, hdc, &rows, color);
}

/// Draw a push button's frame in `r`: raised, or sunk when pushed.
fn push_frame(cpu: &mut Cpu, hdc: u32, r: Rect, state: u32) -> Rect {
    let kind = if state & (DFCS_PUSHED | DFCS_CHECKED) != 0 {
        EDGE_SUNKEN
    } else {
        EDGE_RAISED
    };
    let flags = (state & DFCS_FLAT) | BF_RECT | BF_SOFT | BF_MIDDLE | BF_ADJUST;
    let flags = if state & DFCS_MONO != 0 {
        flags | BF_MONO
    } else {
        flags
    };
    edge(cpu, hdc, r, kind, flags).1
}

/// DrawFrameControl(hdc, rect, type, state).
pub fn draw_frame_control(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, at, kind, state) = (args[0], args[1], args[2], args[3]);
    let r = Rect::read(cpu, at);
    let (ok, adjusted) = frame_control(cpu, hdc, r, kind, state);
    if let Some(inner) = adjusted {
        inner.write(cpu, at);
    }
    Some(ok as u32)
}

/// Draw a frame control in the logical rectangle `r`: what
/// DrawFrameControl does, with the rectangle DFCS_ADJUSTRECT makes, if
/// it makes one.
pub fn frame_control(
    cpu: &mut Cpu,
    hdc: u32,
    r: Rect,
    kind: u32,
    state: u32,
) -> (bool, Option<Rect>) {
    let mut adjusted = None;
    let text = if state & DFCS_INACTIVE != 0 { 16 } else { 18 };
    let ok = match kind {
        DFC_BUTTON => {
            let style = state & 0xFF;
            if style & DFCS_BUTTONPUSH != 0 {
                let inner = push_frame(cpu, hdc, r, state);
                if state & DFCS_ADJUSTRECT != 0 {
                    adjusted = Some(inner);
                }
            } else if style & (DFCS_BUTTONRADIO | DFCS_BUTTONRADIOIMAGE | DFCS_BUTTONRADIOMASK) != 0
            {
                let s = square_in(r);
                let rad = s.width() / 2;
                let c = (s.left + rad, s.top + rad);
                if style & DFCS_BUTTONRADIOMASK != 0 {
                    disc(cpu, hdc, c, rad, 8);
                } else {
                    disc(cpu, hdc, c, rad, 16);
                    disc(cpu, hdc, (c.0 + 1, c.1 + 1), rad - 1, 20);
                    disc(cpu, hdc, c, rad - 1, 21);
                    disc(cpu, hdc, (c.0 + 1, c.1 + 1), rad - 2, 22);
                    let face = if state & (DFCS_PUSHED | DFCS_INACTIVE) != 0 {
                        COLOR_BTNFACE
                    } else {
                        COLOR_WINDOW
                    };
                    disc(cpu, hdc, (c.0, c.1), rad - 2, face);
                    if state & DFCS_CHECKED != 0 {
                        disc(cpu, hdc, c, (rad / 3).max(1), text);
                    }
                }
            } else {
                let s = square_in(r);
                let inner = edge(
                    cpu,
                    hdc,
                    s,
                    EDGE_SUNKEN,
                    BF_RECT | BF_ADJUST | (state & (DFCS_FLAT | DFCS_MONO)),
                )
                .1;
                let face = if state & (DFCS_PUSHED | DFCS_INACTIVE) != 0
                    || style & DFCS_BUTTON3STATE != 0 && state & DFCS_CHECKED != 0
                {
                    COLOR_BTNFACE
                } else {
                    COLOR_WINDOW
                };
                fill_color(cpu, hdc, inner, face);
                if state & DFCS_CHECKED != 0 {
                    check_mark(cpu, hdc, inner, text);
                }
            }
            true
        }
        DFC_CAPTION => {
            push_frame(cpu, hdc, r, state);
            let shift = (state & DFCS_PUSHED != 0) as i32;
            let rows = caption_glyph(r.offset(shift, shift), state & 0xFF);
            spans(cpu, hdc, &rows, text);
            true
        }
        DFC_SCROLL => {
            match state & 0xFF {
                DFCS_SCROLLSIZEGRIP => {
                    fill_color(cpu, hdc, r, COLOR_BTNFACE);
                    for k in 0..3 {
                        let o = 4 * k + 2;
                        line(
                            cpu,
                            hdc,
                            (r.right - o, r.bottom),
                            (r.right, r.bottom - o),
                            20,
                        );
                        line(
                            cpu,
                            hdc,
                            (r.right - o - 1, r.bottom),
                            (r.right, r.bottom - o - 1),
                            16,
                        );
                    }
                }
                dir => {
                    let inner = push_frame(cpu, hdc, r, state);
                    let dir = if dir == DFCS_SCROLLCOMBOBOX {
                        1
                    } else {
                        dir & 3
                    };
                    let shift = (state & DFCS_PUSHED != 0) as i32;
                    arrow(cpu, hdc, inner.offset(shift, shift), dir, text);
                }
            }
            true
        }
        DFC_MENU => {
            match state & 0xFF {
                DFCS_MENUARROW => arrow(cpu, hdc, r, 3, 7),
                DFCS_MENUCHECK => check_mark(cpu, hdc, r, 7),
                _ => {
                    let s = square_in(r);
                    disc(
                        cpu,
                        hdc,
                        (s.left + s.width() / 2, s.top + s.height() / 2),
                        (s.width() / 6).max(1),
                        7,
                    );
                }
            }
            true
        }
        _ => false,
    };
    (ok, adjusted)
}

/// DrawIconEx's flags.
pub const DI_MASK: u32 = 0x0001;
pub const DI_IMAGE: u32 = 0x0002;
pub const DI_NORMAL: u32 = 0x0003;
pub const DI_DEFAULTSIZE: u32 = 0x0008;

const SRCCOPY: u32 = 0x00CC_0020;
const SRCAND: u32 = 0x0088_00C6;
const SRCINVERT: u32 = 0x0066_0046;

/// Draw the icon or cursor `icon` at (`x`, `y`) of `hdc`, `cx` by `cy`
/// (0: its own size): its mask by AND, then its image by XOR. An
/// animated cursor draws its first step.
pub fn draw_icon_at(
    cpu: &mut Cpu,
    hdc: u32,
    at: (i32, i32),
    icon: u32,
    size: (i32, i32),
    flags: u32,
) -> bool {
    draw_icon_step(cpu, hdc, at, icon, None, size, flags)
}

/// A 32px colour icon supplied explicitly at 16px. The two Win98 SE
/// drivers in fixtures/probe-caption-icon agree on the mask but pick
/// different columns on a compatible target. Both take odd columns
/// into a 24-bit DIB section.
fn small_icon_column(cpu: &mut Cpu, hdc: u32, color: u32) -> Option<i32> {
    use crate::video::adapter::Adapter;
    use gdi32::dc;

    if !crate::win32::version::is_98(cpu)
        || super::current_pid(cpu) == cpu.bus.win32.win16.pid
        || dc::device_depth(cpu) != 16
    {
        return None;
    }
    let column = match *cpu.bus.vga.adapter {
        Adapter::Voodoo3 => 0,
        Adapter::S3Virge => 1,
        _ => return None,
    };
    let gdi = gdi32::gdi(cpu);
    let dst = gdi.dc(hdc)?;
    let compatible = |h| {
        gdi.bitmap(h)
            .is_some_and(|b| b.dib.is_none() && b.bpp == 16)
    };
    // MM_TEXT alone does not exclude a metafile playback transform.
    // The mask maps both corners. Require a translation only, so the
    // colour pass covers the same 16 by 16 device rectangle.
    if dst.attrs.map_mode != dc::MM_TEXT
        || dst.attrs.playback.is_some()
        || dst.attrs.window_ext != dst.attrs.viewport_ext
        || !compatible(color)
    {
        return None;
    }
    match dst.kind {
        dc::WINDOW => Some(column),
        dc::MEMORY if compatible(dst.attrs.bitmap) => Some(column),
        dc::MEMORY => {
            let b = gdi.bitmap(dst.attrs.bitmap)?;
            (b.dib.is_some() && b.bpp == 24).then_some(1)
        }
        _ => None,
    }
}

/// The Voodoo3 colour pass on a compatible target. Load exactly the
/// icon, as a StretchBlt with a source rectangle outside a bitmap of
/// GDI's would fail. At 2:1, COLORONCOLOR picks 1,3,...,31. Moving the
/// loaded surface's origin left by one gives 0,2,...,30, all inside
/// its rows. The blitter clips the destination and checks the loaded
/// source bounds as usual.
fn small_icon_color(cpu: &mut Cpu, hdc: u32, at: (i32, i32), color: u32) {
    use gdi32::surface::{Surface, Target};

    let Some(surface) = Surface::load_all(cpu, Target::Bitmap(color)) else {
        return;
    };
    let Some(dst) = gdi32::gdi(cpu).dc(hdc) else {
        return;
    };
    let (x, y) = dst.to_device(at.0, at.1);
    let source = draw::Source {
        surface,
        bk_color: 0,
        bk_through: None,
        origin: (-1, 0),
        drawn: None,
    };
    draw::blit_with(
        cpu,
        hdc,
        (x, y, x.wrapping_add(16), y.wrapping_add(16)),
        Some((source, (0, 0, 32, 32))),
        SRCINVERT,
        draw::Stretch::Gdi,
    );
}

/// The colours of the 16 by 16 icon that Windows 95 and 98 SE make of the
/// icon `ic` with only a 32 by 32 image, for the caption of a window that
/// has no small one. Each pixel is the average of a 2 by 2 block of the
/// image's own colours. On a 256-colour desktop it is also rounded down to
/// multiples of 51 and matched to the static colours. 98 SE draws two
/// things differently: the first row averages the block's second row alone,
/// and with 256 colours the rows are one pixel too far to the right, with
/// the next row's last pixel in the first column (fixtures/probe-class-icon).
fn small_copy(cpu: &mut Cpu, ic: &super::resource::Icon) -> Option<gdi32::surface::Surface> {
    use gdi32::surface::{Surface, Target, default_masks, nearest};

    let is_98 = crate::win32::version::is_98(cpu);
    let depth = gdi32::dc::device_depth(cpu);
    // The bits that each channel of a pixel of the desktop lacks to 8.
    let lacks: [u32; 3] = if depth == 16 { [3, 2, 3] } else { [0; 3] };
    // An icon that no resource has (CreateIcon) is left with its bitmap,
    // where the bits that a channel lacks repeat its lowest one.
    let (big, repeated) = match super::resource::original_colors(cpu, ic) {
        Some(original) => (original, [0; 3]),
        None => (Surface::load_all(cpu, Target::Bitmap(ic.color))?, lacks),
    };
    // CreateIconIndirect takes a colour bitmap of another size than the mask.
    if big.width < 32 || big.height < 32 {
        return None;
    }
    let average = |x: i32, y: i32| -> [u32; 3] {
        let rows = if y == 0 && is_98 { [1, 1] } else { [2 * y, 2 * y + 1] };
        let mut sum = [0; 3];
        for row in rows {
            for column in [2 * x, 2 * x + 1] {
                let c = big.color_of(big.get(column, row));
                for (i, sum) in sum.iter_mut().enumerate() {
                    *sum += (c >> (8 * i) & 0xFF) >> repeated[i] << repeated[i];
                }
            }
        }
        sum.map(|s| s / 4)
    };
    let shift = i32::from(depth == 8 && is_98);
    // With 256 colours the copy keeps the static colours' own indices: the
    // blit would match a deeper copy to the 16 VGA colours alone.
    let table = gdi32::static_colors();
    let mut small = if depth == 8 {
        Surface::memory(16, 16, 8, table.to_vec(), default_masks(8))
    } else {
        Surface::memory(16, 16, 32, Vec::new(), default_masks(32))
    };
    for y in 0..16 {
        for x in 0..16 {
            let c = match (x - shift, y) {
                (-1, 15) => [0; 3],
                (-1, y) => average(15, y + 1),
                (x, y) => average(x, y),
            };
            let value = if depth == 8 {
                let rgb = c.map(|v| v / 51 * 51);
                nearest(table, rgb[0] | rgb[1] << 8 | rgb[2] << 16)
            } else {
                small.value_of(c[0] | c[1] << 8 | c[2] << 16)
            };
            small.put(x, y, value);
        }
    }
    Some(small)
}

/// Draw the 32 by 32 icon `ic` at 16 by 16 as the caption of a window
/// without a small icon shows it (`small_copy`). The mask, and the image
/// of a two-colour icon, take the AND of each block's four bits. False,
/// with nothing drawn, for a DC whose mapping scales or that plays or
/// records a metafile, and for an icon that `small_copy` can't take.
fn draw_small_copy(cpu: &mut Cpu, hdc: u32, at: (i32, i32), ic: &super::resource::Icon) -> bool {
    use gdi32::dc;

    let to = gdi32::gdi(cpu).dc(hdc).and_then(|d| {
        let plain = matches!(d.kind, dc::DISPLAY | dc::WINDOW | dc::MEMORY)
            && d.attrs.map_mode == dc::MM_TEXT
            && d.attrs.playback.is_none()
            && d.attrs.window_ext == d.attrs.viewport_ext;
        plain.then(|| d.to_device(at.0, at.1))
    });
    let Some((x, y)) = to else {
        return false;
    };
    let copy = match ic.color {
        0 => None,
        _ => match small_copy(cpu, ic) {
            Some(copy) => Some(copy),
            None => return false,
        },
    };
    let Some(mem) = dc::create_compatible_dc(cpu, &[hdc]).filter(|&m| m != 0) else {
        return false;
    };
    let mode = dc::set_stretch_blt_mode(cpu, &[hdc, dc::BLACKONWHITE]);
    let colors = icon_colors(cpu, hdc, (0, WHITE));
    let old = dc::select_object(cpu, &[mem, ic.mask]).unwrap_or(0);
    let blt = |cpu: &mut Cpu, sy: u32, rop: u32| {
        let (x, y) = (at.0 as u32, at.1 as u32);
        draw::stretch_blt(cpu, &[hdc, x, y, 16, 16, mem, 0, sy, 32, 32, rop]);
    };
    blt(cpu, 0, SRCAND);
    if let Some(surface) = copy {
        let source = draw::Source {
            surface,
            bk_color: 0,
            bk_through: None,
            origin: (0, 0),
            drawn: None,
        };
        let from = Some((source, (0, 0, 16, 16)));
        let to = (x, y, x.wrapping_add(16), y.wrapping_add(16));
        draw::blit_from(cpu, hdc, to, from, SRCINVERT);
    } else {
        blt(cpu, 32, SRCINVERT);
    }
    if old != 0 {
        dc::select_object(cpu, &[mem, old]);
    }
    icon_colors(cpu, hdc, colors);
    if let Some(mode) = mode.filter(|&m| m != 0) {
        dc::set_stretch_blt_mode(cpu, &[hdc, mode]);
    }
    dc::delete_dc(cpu, &[mem]);
    true
}

const WHITE: u32 = 0xFF_FFFF;

/// Give the DC these text and background colours, and return the ones it
/// had. An icon's mask is a two-colour bitmap, whose bits a blit turns
/// into the DC's colours. Windows 98 SE's DrawIcon, DrawIconEx,
/// DrawCaption and static controls draw an icon as if they were black on
/// white (fixtures/probe-icon-colors).
fn icon_colors(cpu: &mut Cpu, hdc: u32, (text, back): (u32, u32)) -> (u32, u32) {
    let text = gdi32::dc::set_text_color(cpu, &[hdc, text]).unwrap_or(0);
    let back = gdi32::dc::set_bk_color(cpu, &[hdc, back]).unwrap_or(WHITE);
    (text, back)
}

/// A step passed to DrawIconEx, or the first step for an explicit small
/// caption icon. Other USER draws take the ordinary path with no step.
fn draw_icon_step(
    cpu: &mut Cpu,
    hdc: u32,
    (x, y): (i32, i32),
    icon: u32,
    step: Option<u32>,
    (cx, cy): (i32, i32),
    flags: u32,
) -> bool {
    let Some(ic) = super::resource::icon(cpu, icon).and_then(|ic| ic.step(step.unwrap_or(0)))
    else {
        return false;
    };
    let (w, h) = (ic.width, ic.height);
    let cx = if cx != 0 {
        cx
    } else if flags & DI_DEFAULTSIZE != 0 {
        sysparams::metric(11)
    } else {
        w
    };
    let cy = if cy != 0 {
        cy
    } else if flags & DI_DEFAULTSIZE != 0 {
        sysparams::metric(12)
    } else {
        h
    };
    let Some(mem) = gdi32::dc::create_compatible_dc(cpu, &[hdc]).filter(|&m| m != 0) else {
        return false;
    };
    // DrawIconEx normally drops rows and columns (probe-enh-metafile,
    // "DrawIconEx 32 to 16"). Here the compatible DC instead combines
    // all four mask bits with AND and drops samples only for the XOR.
    let small =
        if step.is_some() && !ic.cursor && flags == DI_NORMAL && (w, h, cx, cy) == (32, 32, 16, 16)
        {
            small_icon_column(cpu, hdc, ic.color)
        } else {
            None
        };
    let stretch = if small.is_some() {
        gdi32::dc::BLACKONWHITE
    } else {
        gdi32::dc::COLORONCOLOR
    };
    let mode = gdi32::dc::set_stretch_blt_mode(cpu, &[hdc, stretch]);
    let colors = icon_colors(cpu, hdc, (0, WHITE));
    let blt = |cpu: &mut Cpu, bitmap: u32, sy: i32, rop: u32| {
        let old = gdi32::dc::select_object(cpu, &[mem, bitmap]).unwrap_or(0);
        let args = [
            hdc, x as u32, y as u32, cx as u32, cy as u32, mem, 0, sy as u32, w as u32,
            h as u32, rop,
        ];
        draw::stretch_blt(cpu, &args);
        if old != 0 {
            gdi32::dc::select_object(cpu, &[mem, old]);
        }
    };
    let both = flags & DI_NORMAL == DI_NORMAL;
    if flags & DI_MASK != 0 {
        blt(cpu, ic.mask, 0, if both { SRCAND } else { SRCCOPY });
    }
    if flags & DI_IMAGE != 0 {
        if small.is_some() {
            gdi32::dc::set_stretch_blt_mode(cpu, &[hdc, gdi32::dc::COLORONCOLOR]);
        }
        let rop = if both { SRCINVERT } else { SRCCOPY };
        if small == Some(0) {
            small_icon_color(cpu, hdc, (x, y), ic.color);
        } else if ic.color != 0 {
            blt(cpu, ic.color, 0, rop);
        } else {
            blt(cpu, ic.mask, h, rop);
        }
    }
    icon_colors(cpu, hdc, colors);
    if let Some(mode) = mode.filter(|&m| m != 0) {
        gdi32::dc::set_stretch_blt_mode(cpu, &[hdc, mode]);
    }
    gdi32::dc::delete_dc(cpu, &[mem]);
    true
}

/// DrawIcon(hdc, x, y, icon).
pub fn draw_icon(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let flags = DI_NORMAL | DI_DEFAULTSIZE;
    let ok = draw_icon_at(
        cpu,
        args[0],
        (args[1] as i32, args[2] as i32),
        args[3],
        (0, 0),
        flags,
    );
    if !ok {
        set_error(cpu, super::ERROR_INVALID_ICON_HANDLE);
    }
    Some(ok as u32)
}

/// DrawIconEx(hdc, x, y, icon, cx, cy, step, brush, flags): with a brush,
/// the rectangle is filled with it first. `step` picks an animated
/// cursor's step.
pub fn draw_icon_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hdc, x, y, icon, cx, cy, step, brush, flags] = args else {
        unreachable!()
    };
    let (x, y, cx, cy) = (x as i32, y as i32, cx as i32, cy as i32);
    if brush != 0 && super::resource::icon(cpu, icon).is_some() {
        let ic = super::resource::icon(cpu, icon).unwrap();
        let w = if cx != 0 { cx } else { ic.width };
        let h = if cy != 0 { cy } else { ic.height };
        fill(cpu, hdc, Rect::sized(x, y, w, h), brush);
    }
    let flags = if flags & DI_NORMAL == 0 {
        flags | DI_NORMAL
    } else {
        flags
    };
    let ok = draw_icon_step(cpu, hdc, (x, y), icon, Some(step), (cx, cy), flags);
    Some(ok as u32)
}

/// DrawCaption's flags.
pub const DC_ACTIVE: u32 = 0x0001;
pub const DC_SMALLCAP: u32 = 0x0002;
pub const DC_ICON: u32 = 0x0004;
pub const DC_TEXT: u32 = 0x0008;

/// Draw the caption of `hwnd` in the logical rectangle `r` of `hdc`: its
/// bar in the active or inactive color, its small icon, and its text.
pub fn caption(cpu: &mut Cpu, hwnd: u32, hdc: u32, r: Rect, flags: u32) {
    let active = flags & DC_ACTIVE != 0;
    let (bar, text_color) = if active {
        (sysparams::COLOR_ACTIVECAPTION, sysparams::COLOR_CAPTIONTEXT)
    } else {
        (
            sysparams::COLOR_INACTIVECAPTION,
            sysparams::COLOR_INACTIVECAPTIONTEXT,
        )
    };
    fill_color(cpu, hdc, r, bar);
    let mut left = r.left + 2;
    if flags & DC_ICON != 0 {
        let state = user(cpu);
        let icon = state.window(hwnd).map_or(0, |w| {
            if w.icons[1] != 0 {
                w.icons[1]
            } else if w.icons[0] != 0 {
                w.icons[0]
            } else {
                state
                    .classes
                    .get(w.class as usize)
                    .and_then(|c| c.as_ref())
                    .map_or(0, |c| {
                        if c.icon_small != 0 {
                            c.icon_small
                        } else {
                            c.icon
                        }
                    })
            }
        });
        if icon != 0 {
            let size = sysparams::metric(49);
            let y = r.top + (r.height() - size) / 2;
            let given = state.window(hwnd).is_some_and(|w| w.icons[1] != 0);
            let class_gives = super::class::of(state, hwnd).is_some_and(|c| c.icon_small == icon);
            let copied = super::resource::icon(cpu, icon)
                .filter(|ic| !ic.cursor && (ic.width, ic.height, size) == (32, 32, 16))
                .filter(|_| !given && !class_gives);
            let own = copied
                .as_ref()
                .and_then(|ic| super::resource::small_of(cpu, ic));
            if let Some(small) = own {
                draw_icon_at(cpu, hdc, (left, y), small, (size, size), DI_NORMAL);
            } else if !copied.is_some_and(|ic| draw_small_copy(cpu, hdc, (left, y), &ic)) {
                let step = given.then_some(0);
                draw_icon_step(cpu, hdc, (left, y), icon, step, (size, size), DI_NORMAL);
            }
            left += size + 2;
        }
    }
    if flags & DC_TEXT != 0 {
        let text = user(cpu)
            .window(hwnd)
            .map(|w| w.text.clone())
            .unwrap_or_default();
        if !text.is_empty() {
            // The caption font SPI_GETNONCLIENTMETRICS gives: 8-point MS
            // Sans Serif, bold.
            let log = sysparams::sans_serif(cpu, true);
            let font = gdi32::add(cpu, gdi32::Kind::Font { font: gdi32::Font { log } });
            let rgb = user(cpu).color(text_color);
            let saved = gdi32::dc::with(cpu, hdc, |d| {
                let old = (d.attrs.font, d.attrs.text_color, d.attrs.bk_mode);
                d.attrs.font = font;
                d.attrs.text_color = rgb;
                d.attrs.bk_mode = gdi32::dc::TRANSPARENT;
                old
            });
            let mut tr = Rect::new(left, r.top, r.right - 2, r.bottom);
            let fl = super::text::DT_SINGLELINE
                | super::text::DT_VCENTER
                | super::text::DT_NOPREFIX
                | super::text::DT_END_ELLIPSIS;
            super::text::draw_text_bytes(cpu, hdc, &text, &mut tr, fl);
            if let Some(old) = saved {
                gdi32::dc::with(cpu, hdc, |d| {
                    d.attrs.font = old.0;
                    d.attrs.text_color = old.1;
                    d.attrs.bk_mode = old.2;
                });
            }
            gdi32::delete_object(cpu, &[font]);
        }
    }
}

/// DrawCaption(hwnd, hdc, rect, flags).
pub fn draw_caption(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, hdc, flags) = (args[0], args[1], args[3]);
    let r = Rect::read(cpu, args[2]);
    caption(cpu, hwnd, hdc, r, flags);
    Some(TRUE)
}

/// PaintDesktop(hdc): the desktop's background where the DC draws.
pub fn paint_desktop(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    let Some(dc) = gdi32::gdi(cpu).dc(hdc).cloned() else {
        return Some(FALSE);
    };
    let (w, h) = gdi32::dc::device_size(cpu, &dc);
    let brush = sysparams::brush(cpu, COLOR_BACKGROUND);
    draw::fill_device_rect(
        cpu,
        hdc,
        Rect::new(-0x4000, -0x4000, w + 0x4000, h + 0x4000),
        brush,
    );
    Some(TRUE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window only takes what uncovering a part of the screen shows of
    /// it: a window with a region gets no WM_PAINT or WM_NCPAINT for what
    /// lies outside that region, though a program may invalidate it.
    #[test]
    fn what_a_window_region_cuts_off_is_not_uncovered() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let rect = Rect::new(0, 0, 100, 100);
        let w = Window {
            style: WS_VISIBLE,
            rect,
            client: rect,
            region: Some(Region::from_rect(Rect::new(0, 0, 50, 50))),
            ..Window::default()
        };
        let state = user(&mut cpu);
        let hwnd = state.new_window(w).expect("a window");
        let update = |state: &State| state.window(hwnd).unwrap().update.bounds();
        invalidate_screen(state, hwnd, &Region::from_rect(Rect::new(60, 60, 90, 90)));
        assert!(update(state).is_empty());
        invalidate_screen(state, hwnd, &Region::from_rect(rect));
        assert_eq!(update(state), Rect::new(0, 0, 50, 50));
        redraw_tree(state, hwnd, &Region::from_rect(rect), RDW_INVALIDATE);
        assert_eq!(update(state), rect);
    }

    /// A window that WM_NCCREATE has made WS_VISIBLE can't be drawn on yet,
    /// nor can its children, and only RedrawWindow with RDW_FRAME
    /// invalidates it (Windows 98 SE, fixtures/probe-window-creating).
    /// Chessmaster 4000 Turbo's frame window sets its menu then, and drew
    /// its frame with a bitmap it didn't have yet.
    #[test]
    fn a_window_being_created_is_not_drawn() {
        use super::super::window::{CREATING, WS_CHILD};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let state = user(&mut cpu);
        let rect = Rect::new(100, 100, 200, 200);
        let window = |style: u32, parent: u32, flags: u32| Window {
            style: style | WS_VISIBLE,
            parent,
            rect,
            client: rect,
            flags,
            ..Window::default()
        };
        let hwnd = state.new_window(window(0, DESKTOP, CREATING)).expect("a window");
        let child = state.new_window(window(WS_CHILD, hwnd, 0)).expect("a child");
        let area = Region::from_rect(rect);
        let update = |state: &State| state.window(hwnd).unwrap().update.bounds();
        for h in [hwnd, child] {
            assert!(visible_region(state, h, DCX_WINDOW).is_empty());
        }
        invalidate_screen(state, hwnd, &area);
        redraw_tree(state, hwnd, &area, RDW_INVALIDATE | RDW_ERASE);
        assert!(update(state).is_empty());
        redraw_tree(state, hwnd, &area, RDW_INVALIDATE | RDW_FRAME);
        assert!(!update(state).is_empty());

        state.window_mut(hwnd).unwrap().flags = 0;
        assert_eq!(visible_region(state, hwnd, DCX_WINDOW).bounds(), rect);
    }

    /// A window with a region that is shown has all of itself to paint, and
    /// so have its children, one outside that region too (Windows 98 SE,
    /// fixtures/probe-window-region). One whose region lies off the screen
    /// has nothing to paint, nor have its children, and nor has a child
    /// whose region lies outside its parent, or one that is shown by itself
    /// where its parent's region hides it.
    #[test]
    fn a_window_with_a_region_is_all_to_paint_once_shown() {
        use super::super::window::WS_CHILD;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let state = user(&mut cpu);
        // A class without CS_PARENTDC.
        let class = super::super::class::find_system(state, "MDIClient").expect("a class");
        let window = |rect: Rect, style: u32, parent: u32| Window {
            class,
            style: style | WS_VISIBLE,
            parent,
            rect,
            client: rect,
            ..Window::default()
        };
        let update = |state: &State, h: u32| state.window(h).unwrap().update.bounds();
        for (left, shows) in [(100, true), (-50, false)] {
            let all = Rect::new(left, 100, left + 100, 200);
            let hwnd = state.new_window(window(all, 0, DESKTOP)).expect("a window");
            let half = Some(Region::from_rect(Rect::new(0, 0, 50, 100)));
            let children = [(30, 60), (60, 30), (-50, 60)].map(|(x, width)| {
                let at = Rect::new(x, 30, x + width, 90);
                state.new_window(window(at, WS_CHILD, hwnd)).expect("a window")
            });
            state.window_mut(children[2]).unwrap().region = half.clone();
            let w = state.window_mut(hwnd).unwrap();
            w.region = half;
            w.children.extend(children);
            invalidate_shown(state, hwnd, &Region::from_rect(all));
            if shows {
                assert_eq!(update(state, hwnd), Rect::new(0, 0, 100, 100));
                assert_eq!(update(state, children[0]), Rect::new(0, 0, 60, 60));
                assert_eq!(update(state, children[1]), Rect::new(0, 0, 30, 60));
                assert!(update(state, children[2]).is_empty());
                // The second child shown by itself.
                state.window_mut(children[1]).unwrap().update = Region::new();
                invalidate_shown(state, children[1], &Region::from_rect(all));
                assert!(update(state, children[1]).is_empty());
            } else {
                for h in [hwnd, children[0], children[1], children[2]] {
                    assert!(update(state, h).is_empty());
                }
            }
        }
    }

    /// A child draws, and is there for the mouse, only within the region
    /// of the window it is in. Taking the region away paints what it cut
    /// off (Windows 98 SE, fixtures/probe-window-region). The dialogs of
    /// Flight Simulator 2000 had a line of their pictures' magenta beside
    /// them, where a page reaches past the dialog's region.
    #[test]
    fn a_window_region_holds_its_children() {
        use super::super::window::{ALL_CAPTION, WS_CHILD, child_window_from_point};
        use super::super::window::{set_window_rgn, window_at};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let state = user(&mut cpu);
        let all = Rect::new(100, 100, 200, 200);
        let parent = state
            .new_window(Window {
                style: WS_VISIBLE,
                rect: all,
                client: all,
                region: Some(Region::from_rect(Rect::new(20, 30, 70, 80))),
                ..Window::default()
            })
            .expect("a window");
        // Class 0 has CS_PARENTDC, whose windows draw within the parent's
        // region by drawing with its DC.
        let class = super::super::class::find_system(state, "MDIClient").expect("a class");
        let at = Rect::new(10, 10, 90, 90);
        let child = state
            .new_window(Window {
                class,
                style: WS_VISIBLE | WS_CHILD,
                parent,
                rect: at,
                client: at,
                ..Window::default()
            })
            .expect("a window");
        for (h, below) in [(parent, child), (DESKTOP, parent)] {
            state.window_mut(h).expect("a window").children = vec![below];
        }
        let within = Rect::new(120, 130, 170, 180);
        assert_eq!(get_dc_visible_region(state, child).bounds(), within);
        assert_eq!(window_at(state, 150, 150), child);
        assert_eq!(window_at(state, 115, 150), DESKTOP);
        assert_eq!(child_window_from_point(&mut cpu, &[parent, 50, 50]), Some(child));
        assert_eq!(child_window_from_point(&mut cpu, &[parent, 15, 50]), Some(0));
        let state = user(&mut cpu);
        // Minimized, the caption shows and takes clicks past the region
        // too, until SetWindowPos gives the window another place.
        let w = state.window_mut(parent).expect("a window");
        w.style |= WS_MINIMIZE;
        w.flags |= ALL_CAPTION;
        assert_eq!(window_at(state, 115, 150), parent);
        assert_eq!(shown_region(state, parent).bounds(), all);
        let w = state.window_mut(parent).expect("a window");
        w.style &= !WS_MINIMIZE;
        w.flags &= !ALL_CAPTION;
        assert_eq!(set_window_rgn(&mut cpu, &[parent, 0, 1]), Some(TRUE));
        let state = user(&mut cpu);
        let update = &state.window(child).unwrap().update;
        assert_eq!(update.bounds(), Rect::new(0, 0, 80, 80));
        assert!(update.contains(5, 40), "the region cut it off");
        assert!(!update.contains(50, 50), "it showed there before");
        assert_eq!(window_at(state, 115, 150), child);
    }

    /// What a child's region cuts off is its parent's to paint. The
    /// child's own child no longer shows there and gets nothing to paint.
    /// A child with a region that paints first leaves the area to the
    /// parent, or the old picture would stay on the screen (Windows 98 SE,
    /// fixtures/probe-window-region).
    #[test]
    fn what_a_childs_region_cuts_off_is_left_to_its_parent() {
        use super::super::window::{WS_CHILD, set_window_rgn};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let region = Region::from_rect(Rect::new(0, 0, 40, 80));
        let rgn = gdi32::add(&mut cpu, gdi32::Kind::Region { region });
        let state = user(&mut cpu);
        let class = super::super::class::find_system(state, "MDIClient").expect("a class");
        let all = Rect::new(100, 100, 200, 200);
        let mut add = |parent: u32, style: u32, rect: Rect| {
            let hwnd = state
                .new_window(Window {
                    class,
                    style: WS_VISIBLE | style,
                    parent,
                    rect,
                    client: rect,
                    ..Window::default()
                })
                .expect("a window");
            state.window_mut(parent).expect("a window").children = vec![hwnd];
            hwnd
        };
        let top = add(DESKTOP, 0, all);
        let child = add(top, WS_CHILD, Rect::new(10, 10, 90, 90));
        let inner = add(child, WS_CHILD, Rect::new(0, 0, 80, 80));
        assert_eq!(set_window_rgn(&mut cpu, &[child, rgn, 1]), Some(TRUE));
        let state = user(&mut cpu);
        let update = |state: &State, h: u32| state.window(h).unwrap().update.clone();
        let cut = Region::from_rect(Rect::new(50, 10, 90, 90));
        assert_eq!(update(state, top), cut);
        assert!(update(state, child).is_empty());
        assert!(update(state, inner).is_empty());
        redraw_tree(state, child, &Region::from_rect(all), RDW_INVALIDATE);
        assert!(!update(state, child).is_empty());
        validate_parents(state, child);
        assert_eq!(update(state, top), cut);
        // The region taken away, only the child and its own child paint
        // under a parent that keeps to the areas between its children.
        let top_window = state.window_mut(top).expect("a window");
        top_window.update = Region::new();
        top_window.style |= WS_CLIPCHILDREN;
        assert_eq!(set_window_rgn(&mut cpu, &[child, 0, 1]), Some(TRUE));
        let state = user(&mut cpu);
        assert!(update(state, top).is_empty());
        assert!(!update(state, child).is_empty());
    }

    /// A WS_EX_TRANSPARENT window stays in the region of the windows
    /// beneath it: its parent with WS_CLIPCHILDREN loses only its other
    /// children's area, and a sibling with WS_CLIPSIBLINGS loses nothing
    /// to it. Windows 98 gives the clipper of Sorry!'s view the whole
    /// screen with its transparent buttons on it (#2261), and Windows
    /// paints a transparent window after the siblings beneath it so that
    /// they show through it.
    #[test]
    fn a_transparent_window_is_not_cut_out_of_the_ones_beneath() {
        use super::super::window::WS_CHILD;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let state = user(&mut cpu);
        let all = Rect::new(0, 0, 200, 200);
        let parent = state
            .new_window(Window {
                style: WS_VISIBLE | WS_CLIPCHILDREN,
                rect: all,
                client: all,
                ..Window::default()
            })
            .expect("a window");
        let child = |state: &mut State, at: Rect, style: u32, ex_style: u32| {
            state
                .new_window(Window {
                    style: WS_VISIBLE | WS_CHILD | style,
                    ex_style,
                    parent,
                    rect: at,
                    client: at,
                    ..Window::default()
                })
                .expect("a window")
        };
        let glass_at = Rect::new(20, 20, 80, 60);
        let solid_at = Rect::new(100, 20, 160, 60);
        let below_at = Rect::new(40, 40, 120, 100);
        let glass = child(state, glass_at, 0, WS_EX_TRANSPARENT);
        let solid = child(state, solid_at, 0, 0);
        let below = child(state, below_at, WS_CLIPSIBLINGS, 0);
        if let Some(w) = state.window_mut(parent) {
            w.children = vec![glass, solid, below];
        }
        let vis = get_dc_visible_region(state, parent);
        assert!(!vis.and_rect(&glass_at).is_empty());
        assert!(vis.and_rect(&solid_at).is_empty());
        assert!(vis.and_rect(&below_at).is_empty());
        let vis = get_dc_visible_region(state, below);
        assert_eq!(vis.bounds(), below_at);
        assert!(vis.and_rect(&solid_at).is_empty());
        assert!(!vis.and_rect(&glass_at).is_empty());
    }

    /// A WS_EX_TRANSPARENT top-level window over another, as Diablo's
    /// STORM.DLL puts a full-screen one over its Select Hero dialog,
    /// leaves the window beneath, its children and the desktop their
    /// regions there. A window that isn't transparent still cuts them.
    #[test]
    fn a_transparent_top_level_window_is_not_cut_out_of_the_ones_beneath() {
        use super::super::window::WS_CHILD;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let state = user(&mut cpu);
        let top = |state: &mut State, at: Rect, ex_style: u32| {
            state
                .new_window(Window {
                    style: WS_VISIBLE,
                    ex_style,
                    parent: DESKTOP,
                    rect: at,
                    client: at,
                    ..Window::default()
                })
                .expect("a window")
        };
        let dialog_at = Rect::new(0, 0, 300, 200);
        let glass_at = Rect::new(0, 0, 400, 200);
        let solid_at = Rect::new(250, 150, 350, 250);
        let dialog = top(state, dialog_at, 0);
        let glass = top(state, glass_at, WS_EX_TRANSPARENT);
        let solid = top(state, solid_at, 0);
        let portrait_at = Rect::new(20, 20, 120, 120);
        let portrait = state
            .new_window(Window {
                style: WS_VISIBLE | WS_CHILD,
                parent: dialog,
                rect: portrait_at,
                client: portrait_at,
                ..Window::default()
            })
            .expect("a window");
        if let Some(w) = state.window_mut(dialog) {
            w.children = vec![portrait];
        }
        if let Some(w) = state.window_mut(DESKTOP) {
            w.children = vec![solid, glass, dialog];
        }
        // Its own region, by flags: the class these windows get has
        // CS_PARENTDC, which would give GetDC the dialog's.
        let vis = visible_region(state, portrait, DCX_CLIPSIBLINGS);
        assert_eq!(vis.bounds(), portrait_at);
        let vis = get_dc_visible_region(state, dialog);
        assert!(!vis.and_rect(&portrait_at).is_empty());
        assert!(vis.and_rect(&solid_at).is_empty());
        let desktop = visible_region(state, DESKTOP, DCX_CLIPCHILDREN);
        assert!(desktop.and_rect(&dialog_at).is_empty());
        assert!(desktop.and_rect(&solid_at).is_empty());
        let beyond = Rect::new(300, 0, 400, 100);
        assert!(!desktop.and_rect(&beyond).is_empty());
    }

    /// A child's BeginPaint takes its area out of the update region of a
    /// parent without WS_CLIPCHILDREN, so the parent's WM_PAINT after it
    /// doesn't draw over it. A parent with WS_CLIPCHILDREN can't draw
    /// there and keeps its region.
    #[test]
    fn a_child_that_paints_validates_its_parent_under_it() {
        for clip in [0, WS_CLIPCHILDREN] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            super::super::init(&mut cpu);
            let state = user(&mut cpu);
            let all = Rect::new(0, 0, 200, 200);
            let parent = state
                .new_window(Window {
                    style: WS_VISIBLE | clip,
                    rect: all,
                    client: all,
                    update: Region::from_rect(all),
                    ..Window::default()
                })
                .expect("a window");
            let at = Rect::new(20, 30, 80, 70);
            let size = Rect::new(0, 0, 60, 40);
            let child = state
                .new_window(Window {
                    style: WS_VISIBLE | super::super::window::WS_CHILD,
                    parent,
                    rect: at,
                    client: size,
                    update: Region::from_rect(size),
                    ..Window::default()
                })
                .expect("a window");
            begin_paint(&mut cpu, &[child, 0x1000]);
            let state = user(&mut cpu);
            assert!(state.window(child).unwrap().update.is_empty());
            let left = &state.window(parent).unwrap().update;
            assert_eq!(left.bounds(), all);
            assert_eq!(left.and_rect(&at).is_empty(), clip == 0, "clip {clip:#x}");
        }
    }

    /// A CS_PARENTDC child given all of its parent's invalid area (its
    /// region reaches past it) validates only what lies on it.
    #[test]
    fn a_parent_dc_child_that_paints_validates_only_its_own_area() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let state = user(&mut cpu);
        let class = state
            .classes
            .iter()
            .position(|c| {
                c.as_ref()
                    .is_some_and(|c| c.style & super::super::class::CS_PARENTDC != 0)
            })
            .expect("a CS_PARENTDC class") as u32;
        let all = Rect::new(0, 0, 200, 200);
        let parent = state
            .new_window(Window {
                style: WS_VISIBLE,
                rect: all,
                client: all,
                ..Window::default()
            })
            .expect("a window");
        let at = Rect::new(20, 30, 80, 70);
        let size = Rect::new(0, 0, 60, 40);
        let child = state
            .new_window(Window {
                style: WS_VISIBLE | super::super::window::WS_CHILD,
                parent,
                class,
                rect: at,
                client: size,
                ..Window::default()
            })
            .expect("a window");
        state.window_mut(parent).unwrap().children.push(child);
        redraw_tree(state, parent, &Region::from_rect(all), RDW_INVALIDATE);
        let reach = state.window(child).unwrap().update.bounds();
        assert!(reach.width() > size.width(), "child's region {reach:?}");
        // The parent's invalidation gives the child its frame and an
        // erase, though the parent was given neither, as on Windows 98
        // SE (fixtures/probe-child-invalidate). This test has no process
        // to send them to, so they go before BeginPaint.
        let w = state.window_mut(child).unwrap();
        assert_eq!(w.paint & (PAINT_FRAME | PAINT_ERASE), PAINT_FRAME | PAINT_ERASE);
        w.paint &= !(PAINT_FRAME | PAINT_ERASE);
        begin_paint(&mut cpu, &[child, 0x1000]);
        let state = user(&mut cpu);
        let left = &state.window(parent).unwrap().update;
        assert!(left.and_rect(&at).is_empty());
        assert_eq!(left.or(&Region::from_rect(at)), Region::from_rect(all));
    }

    /// A task's child of another task's window goes with it, under the
    /// task's CS_SAVEBITS window: the saved bits hold the child, so they
    /// are stale where it was, and its parent paints there when the bits
    /// go back.
    #[test]
    fn a_gone_child_makes_the_saved_bits_over_it_stale() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::window::create_desktop(&mut cpu);
        let state = user(&mut cpu);
        let top_level = |r: Rect| Window {
            style: WS_VISIBLE,
            parent: DESKTOP,
            rect: r,
            client: r,
            ..Window::default()
        };
        let all = Rect::new(0, 0, 200, 200);
        let parent = state.new_window(top_level(all)).expect("a window");
        super::super::window::link(state, parent, super::super::window::HWND_TOP);
        let at = Rect::new(20, 20, 60, 60);
        let child = state
            .new_window(Window {
                style: WS_VISIBLE | super::super::window::WS_CHILD,
                parent,
                rect: at,
                client: Rect::new(0, 0, 40, 40),
                ..Window::default()
            })
            .expect("a child");
        super::super::window::link(state, child, super::super::window::HWND_TOP);
        let over = Rect::new(0, 0, 100, 100);
        let popup = state.new_window(top_level(over)).expect("a popup");
        super::super::window::link(state, popup, super::super::window::HWND_TOP);
        state.saved_bits.push(SavedBits {
            hwnd: popup,
            rect: over,
            under: vec![parent],
            ..SavedBits::default()
        });
        let area = windows_gone(&mut cpu, &[child, popup]);
        let state = user(&mut cpu);
        let bits = state.saved_bits.iter().find(|s| s.hwnd == popup);
        assert_eq!(bits.expect("the popup's bits").stale.bounds(), at);
        assert_eq!(area.bounds(), over);
    }

    /// What a window draws where a CS_SAVEBITS window covers it is stale
    /// in the kept screen, so that the window paints it when the other one
    /// hides: buttons enabled under a dialog stayed gray (#678). The
    /// rectangles are Windows 98 SE's (fixtures/probe-savebits-drawing).
    #[test]
    fn drawing_under_saved_bits_makes_them_stale() {
        use super::super::window::{HWND_TOP, link};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::window::create_desktop(&mut cpu);
        // The first drawing would bring it up and paint the whole screen.
        ensure_desktop(&mut cpu);
        let mut window = |style: u32, parent: u32, r: Rect| {
            let state = user(&mut cpu);
            let w = Window {
                style: WS_VISIBLE | style,
                parent,
                rect: r,
                client: r,
                ..Window::default()
            };
            let h = state.new_window(w).expect("a window");
            link(state, h, HWND_TOP);
            h
        };
        let frame = window(0, DESKTOP, Rect::new(0, 0, 200, 200));
        let button = window(WS_CHILD, frame, Rect::new(60, 72, 140, 98));
        let over = Rect::new(50, 50, 150, 130);
        let popup = window(0, DESKTOP, over);
        let mut stale = |hwnd: u32, clip: Option<Rect>, at: Rect, read: bool| {
            user(&mut cpu).saved_bits = vec![SavedBits {
                hwnd: popup,
                rect: over,
                under: vec![frame],
                ..SavedBits::default()
            }];
            let hdc = window_dc(&mut cpu, hwnd, DCX_CACHE, None);
            gdi32::dc::with(&mut cpu, hdc, |dc| dc.attrs.clip = clip.map(Region::from_rect));
            let (x, y) = (at.left as u32, at.top as u32);
            if read {
                gdi32::draw::get_pixel(&mut cpu, &[hdc, x, y]);
            } else {
                let (w, h) = (at.width() as u32, at.height() as u32);
                gdi32::draw::pat_blt(&mut cpu, &[hdc, x, y, w, h, 0x42]);
            }
            release(&mut cpu, hdc, false);
            user(&mut cpu).saved_bits[0].stale.bounds()
        };
        let small = Rect::new(60, 60, 70, 70);
        let all = Rect::new(0, 0, 200, 200);
        assert_eq!(stale(frame, None, small, false), small);
        let partly = Rect::new(20, 60, 70, 70);
        assert_eq!(stale(frame, None, partly, false), Rect::new(50, 60, 70, 70));
        let beside = Rect::new(10, 10, 30, 30);
        assert!(stale(frame, None, beside, false).is_empty());
        assert_eq!(stale(frame, Some(small), all, false), over);
        assert_eq!(stale(button, None, all, false), Rect::new(60, 72, 140, 98));
        assert!(stale(frame, None, small, true).is_empty());
        assert!(stale(popup, None, all, false).is_empty());
        // Nor does SetPixel count, which fails where the popup covers.
        user(&mut cpu).saved_bits[0].stale = Region::new();
        let hdc = window_dc(&mut cpu, frame, DCX_CACHE, None);
        let set = gdi32::draw::set_pixel(&mut cpu, &[hdc, 65, 65, 0]);
        assert_eq!(set, Some(u32::MAX));
        release(&mut cpu, hdc, false);
        assert!(user(&mut cpu).saved_bits[0].stale.is_empty());
        // A DC with DCX_PARENTCLIP draws beside its window too, which
        // doesn't count.
        drew_under(&mut cpu, button, DCX_CACHE | DCX_PARENTCLIP, all);
        assert_eq!(
            user(&mut cpu).saved_bits[0].stale.bounds(),
            Rect::new(60, 72, 140, 98)
        );
        // Drawing beside the popup leaves a stale region of many pieces.
        let spot = |i: i32| Rect::new(52 + 4 * i, 52, 54 + 4 * i, 54);
        let spots = (0..17).fold(Region::new(), |r, i| r.or_rect(&spot(i)));
        user(&mut cpu).saved_bits[0].stale = spots;
        drew_under(&mut cpu, frame, DCX_CACHE, beside);
        assert_eq!(user(&mut cpu).saved_bits[0].stale.rects.len(), 17);
    }

    /// The glyph `glyph` on a 16 by 14 caption button, a line a row.
    fn grid(glyph: u32) -> Vec<String> {
        let mut g = vec![vec![b'.'; 16]; 14];
        for (y, a, b) in caption_glyph(Rect::new(0, 0, 16, 14), glyph) {
            for x in a..b {
                g[y as usize][x as usize] = b'#';
            }
        }
        g.into_iter().map(|r| String::from_utf8(r).unwrap()).collect()
    }

    // Windows 98 SE's caption buttons, from screenshots of Shadowgate.
    #[test]
    fn caption_glyphs_are_windows_98_s() {
        let close = [
            "................",
            "................",
            "................",
            "....##....##....",
            ".....##..##.....",
            "......####......",
            ".......##.......",
            "......####......",
            ".....##..##.....",
            "....##....##....",
            "................",
            "................",
            "................",
            "................",
        ];
        assert_eq!(grid(DFCS_CAPTIONCLOSE), close);
        let min = [
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "....######......",
            "....######......",
            "................",
            "................",
            "................",
        ];
        assert_eq!(grid(DFCS_CAPTIONMIN), min);
        let max = [
            "................",
            "................",
            "..#########.....",
            "..#########.....",
            "..#.......#.....",
            "..#.......#.....",
            "..#.......#.....",
            "..#.......#.....",
            "..#.......#.....",
            "..#.......#.....",
            "..#########.....",
            "................",
            "................",
            "................",
        ];
        assert_eq!(grid(DFCS_CAPTIONMAX), max);
        let restore = [
            "................",
            "................",
            ".....######.....",
            ".....######.....",
            ".....#....#.....",
            "...######.#.....",
            "...######.#.....",
            "...#....###.....",
            "...#....#.......",
            "...#....#.......",
            "...######.......",
            "................",
            "................",
            "................",
        ];
        assert_eq!(grid(DFCS_CAPTIONRESTORE), restore);
    }

    /// QS_PAINT's change bit belongs to the queue. It comes when the
    /// thread goes from no window to paint to some, so a second window
    /// to paint isn't new once the first was read (Windows 98 SE:
    /// probe-input-state/details.c, "new dirty window"). Painting or
    /// validating the first window without reading the queue leaves the
    /// second one new: a message loop that waits with
    /// MsgWaitForMultipleObjects wakes for it. A per-window mark took
    /// the second window as read, and the loop slept with it unpainted.
    #[test]
    fn validating_the_first_window_to_paint_leaves_the_others_new() {
        use super::super::message::{QS_PAINT, get_queue_status, msg_wait_for_multiple_objects_ex};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::message::tests::process_with_threads(&mut cpu, &[1]);
        let state = user(&mut cpu);
        let desktop = Window {
            style: WS_VISIBLE,
            ..Window::default()
        };
        assert_eq!(state.new_window(desktop), Some(DESKTOP));
        let top = Window {
            style: WS_VISIBLE,
            tid: 1,
            parent: DESKTOP,
            ..Window::default()
        };
        let a = state.new_window(top.clone()).expect("a window");
        let b = state.new_window(top).expect("a window");
        state.window_mut(DESKTOP).unwrap().children = vec![a, b];
        state.queue_mut(1);
        let internal = |cpu: &mut Cpu, hwnd, flags| {
            redraw_tree(user(cpu), hwnd, &Region::new(), flags);
        };
        let wait = |cpu: &mut Cpu| msg_wait_for_multiple_objects_ex(cpu, &[0, 0, 0, QS_PAINT, 0]);
        let status = |cpu: &mut Cpu| get_queue_status(cpu, &[QS_PAINT]);

        internal(&mut cpu, a, RDW_INTERNALPAINT);
        internal(&mut cpu, b, RDW_INTERNALPAINT);
        internal(&mut cpu, a, RDW_NOINTERNALPAINT);
        assert_eq!(wait(&mut cpu), Some(0), "b is new after a is validated");
        assert_eq!(status(&mut cpu), Some(QS_PAINT << 16 | QS_PAINT));
        assert_eq!(wait(&mut cpu), Some(thread::WAIT_TIMEOUT), "read");

        // The probe's order: the first window is new, the second isn't.
        internal(&mut cpu, b, RDW_NOINTERNALPAINT);
        assert_eq!(status(&mut cpu), Some(0));
        internal(&mut cpu, a, RDW_INTERNALPAINT);
        assert_eq!(status(&mut cpu), Some(QS_PAINT << 16 | QS_PAINT));
        internal(&mut cpu, b, RDW_INTERNALPAINT);
        assert_eq!(status(&mut cpu), Some(QS_PAINT << 16));
    }

    #[test]
    fn covered_but_clips_children_to_ancestor_client_rect() {
        use super::super::window::WS_CHILD;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let state = user(&mut cpu);
        let parent = state
            .new_window(Window {
                style: WS_VISIBLE,
                rect: Rect::new(0, 0, 200, 200),
                client: Rect::new(10, 20, 190, 190),
                ..Window::default()
            })
            .expect("a window");
        let make_child = |state: &mut State, at: Rect| {
            state
                .new_window(Window {
                    style: WS_VISIBLE | WS_CHILD | WS_CLIPSIBLINGS,
                    parent,
                    rect: at,
                    client: at,
                    ..Window::default()
                })
                .expect("a window")
        };
        // Both children extend into the parent's top non-client area (y = -15..0 in
        // client coordinates, i.e. screen y = 5..20) and overlap there and at x = 0..40.
        let top_sib = make_child(state, Rect::new(0, -15, 40, 25));
        let low_sib = make_child(state, Rect::new(0, -15, 40, 25));
        if let Some(p) = state.window_mut(parent) {
            p.children = vec![top_sib, low_sib];
        }
        let cov = covered_but(state, low_sib, 0);
        // Overlap is clipped to parent's screen_client (top >= 20), never reaching frame.
        assert_eq!(cov.any.bounds(), Rect::new(10, 20, 50, 45));
        assert_eq!(cov.opaque.bounds(), Rect::new(10, 20, 50, 45));
    }

    #[test]
    fn begin_paint_outside_dispatch_leaves_dispatch_flags_clear() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let state = user(&mut cpu);
        let hwnd = state
            .new_window(Window {
                style: WS_VISIBLE,
                rect: Rect::new(0, 0, 100, 100),
                client: Rect::new(0, 0, 100, 100),
                ..Window::default()
            })
            .expect("a window");
        begin_paint(&mut cpu, &[hwnd, 0x1000]);
        let paint = user(&mut cpu).window(hwnd).expect("window").paint;
        assert_eq!(paint & (PAINT_BEGUN | PAINT_IN_DISPATCH), 0);
    }

    /// A window that didn't do its last erase keeps that flag when it
    /// hides, and so do its children, while what they had to paint goes.
    /// Without it, a window shown again with SWP_NOREDRAW would report
    /// fErase 0, as one of a program made for Windows 3.0 does.
    #[test]
    fn a_hidden_window_still_has_not_done_its_erase() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let state = user(&mut cpu);
        let all = Rect::new(0, 0, 100, 100);
        let paint = PAINT_ERASE | PAINT_FRAME | PAINT_INTERNAL | PAINT_DELAYED_ERASE;
        let window = |style: u32, parent: u32| Window {
            style,
            parent,
            rect: all,
            client: all,
            update: Region::from_rect(all),
            paint,
            ..Window::default()
        };
        let top = state
            .new_window(window(WS_VISIBLE, DESKTOP))
            .expect("a window");
        let child = state
            .new_window(window(WS_VISIBLE | super::super::window::WS_CHILD, top))
            .expect("a window");
        state.window_mut(top).unwrap().children.push(child);
        let undone = PAINT_DELAYED_ERASE;
        for (expected_version, kept) in [(0x0400, undone), (0x030A, undone), (0x0300, 0)] {
            let win16 = &mut cpu.bus.win32.win16;
            win16.modules = vec![crate::win16::Module16 {
                handle: 5,
                expected_version,
                ..Default::default()
            }];
            win16.tasks = vec![crate::win16::Task16 {
                tid: 7,
                module: 5,
                ..Default::default()
            }];
            for h in [top, child] {
                let w = user(&mut cpu).window_mut(h).unwrap();
                (w.tid, w.paint, w.update) = (7, paint, Region::from_rect(all));
            }
            clear_updates(&mut cpu, top);
            for h in [top, child] {
                let w = user(&mut cpu).window(h).unwrap();
                assert!(w.update.is_empty());
                assert_eq!(w.paint, if h == top { kept } else { PAINT_DELAYED_ERASE });
            }
        }
    }

    /// ScrollWindow by 20 across, with the rectangle 20 20 130 100 and the
    /// clip rectangle 30 10 140 90, of a window that has 60 50 120 100 to
    /// paint. In a program for a Windows before 3.10 all of that is to
    /// paint 20 further too, past the clip rectangle's bottom and in a
    /// child that stays where it is; in others only what the clip rectangle
    /// lets through (fixtures/probe-scroll-covered on Windows 98 SE).
    #[test]
    fn what_waits_scrolls_past_the_clip_only_before_windows_310() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        // Not one of the system's: a button draws in its parent's place.
        let class = u16::MAX.into();
        let all = Rect::new(0, 0, 160, 120);
        let hwnd = user(&mut cpu)
            .new_window(Window {
                class,
                style: WS_VISIBLE,
                parent: DESKTOP,
                rect: all,
                client: all,
                tid: 7,
                ..Window::default()
            })
            .expect("a window");
        let place = Rect::new(50, 40, 90, 80);
        let child = user(&mut cpu)
            .new_window(Window {
                class,
                style: WS_CHILD | WS_VISIBLE,
                parent: hwnd,
                rect: place,
                client: place,
                tid: 7,
                ..Window::default()
            })
            .expect("a child");
        let state = user(&mut cpu);
        state.window_mut(DESKTOP).unwrap().children.push(hwnd);
        let window = state.window_mut(hwnd).unwrap();
        window.style |= WS_CLIPCHILDREN;
        window.children.push(child);
        let (rect, clip) = (0x1000, 0x1010);
        Rect::new(20, 20, 130, 100).write(&mut cpu, rect);
        Rect::new(30, 10, 140, 90).write(&mut cpu, clip);
        // The desktop comes on the screen, which paints every window anew.
        ensure_desktop(&mut cpu);
        for (expected_version, moved) in [(0x0300, true), (0x030A, false), (0x0400, false)] {
            let win16 = &mut cpu.bus.win32.win16;
            win16.modules = vec![crate::win16::Module16 {
                handle: 5,
                expected_version,
                ..Default::default()
            }];
            win16.tasks = vec![crate::win16::Task16 {
                tid: 7,
                module: 5,
                ..Default::default()
            }];
            let waiting = Region::from_rect(Rect::new(60, 50, 120, 100));
            user(&mut cpu).window_mut(hwnd).unwrap().update = waiting;
            user(&mut cpu).window_mut(child).unwrap().update = Region::new();
            scroll_window(&mut cpu, &[hwnd, 20, 0, rect, clip]);
            let update = &user(&mut cpu).window(hwnd).unwrap().update;
            let to_paint = |x, y| !update.and_rect(&Rect::sized(x, y, 1, 1)).is_empty();
            assert!(to_paint(135, 60), "{expected_version:#x}");
            assert_eq!(to_paint(135, 95), moved, "{expected_version:#x}");
            assert!(to_paint(100, 95), "{expected_version:#x}");
            assert!(to_paint(45, 60), "{expected_version:#x}");
            assert!(!to_paint(55, 60), "{expected_version:#x}");
            let update = user(&mut cpu).window(child).unwrap().update.bounds();
            let strip = Rect::new(30, 10, 40, 40);
            let expected = if moved { strip } else { Rect::default() };
            assert_eq!(update, expected, "{expected_version:#x}");
            // An empty clip rectangle keeps nothing from moving either.
            let waiting = Region::from_rect(Rect::new(60, 50, 120, 100));
            user(&mut cpu).window_mut(hwnd).unwrap().update = waiting;
            scroll_window(&mut cpu, &[hwnd, 20, 0, rect, 0x1020]);
            let right = user(&mut cpu).window(hwnd).unwrap().update.bounds().right;
            assert_eq!(right, if moved { 140 } else { 120 }, "{expected_version:#x}");
        }
    }

    /// A state of an older version has 0x10 for a window that didn't do
    /// the erase BeginPaint sent. Ignored, that window's next BeginPaint
    /// would report fErase 0, and Diablo's menus would draw no more after
    /// the load.
    #[test]
    fn an_older_state_keeps_an_erase_the_window_did_not_do() {
        let mut state = State::default();
        for paint in [0x10, 0x10 | PAINT_INTERNAL, PAINT_FRAME] {
            state.windows.push(Some(Window {
                paint,
                ..Window::default()
            }));
        }
        state.windows.push(None);
        after_load(&mut state);
        let paint: Vec<u32> = state.windows.iter().flatten().map(|w| w.paint).collect();
        let internal = PAINT_DELAYED_ERASE | PAINT_INTERNAL;
        assert_eq!(paint, [PAINT_DELAYED_ERASE, internal, PAINT_FRAME]);
    }

    /// An icon looks the same whatever text and background colours the DC
    /// has, and the DC keeps them. A program's dialog that sets its static
    /// controls' colours showed the icon in them on a black square, as the
    /// Atari 2600 Action Pack's settings did (#5255).
    #[test]
    fn an_icon_takes_no_text_colors() {
        use gdi32::{bitmap, dc, draw};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let icon = super::super::resource::load_icon(&mut cpu, &[0, 32514]).unwrap();
        let hdc = dc::create_compatible_dc(&mut cpu, &[0]).unwrap();
        let paper = bitmap::create_bitmap(&mut cpu, &[32, 32, 1, 32, 0]).unwrap();
        dc::select_object(&mut cpu, &[hdc, paper]);
        let mut drawn = |text: u32, back: u32, flags: u32| -> Vec<u32> {
            dc::set_text_color(&mut cpu, &[hdc, 0]);
            draw::pat_blt(&mut cpu, &[hdc, 0, 0, 32, 32, 0x00FF_0062]);
            dc::set_text_color(&mut cpu, &[hdc, text]);
            dc::set_bk_color(&mut cpu, &[hdc, back]);
            assert_eq!(
                draw_icon_ex(&mut cpu, &[hdc, 0, 0, icon, 32, 32, 0, 0, flags]),
                Some(1)
            );
            assert_eq!(dc::get_text_color(&mut cpu, &[hdc]), Some(text));
            assert_eq!(dc::get_bk_color(&mut cpu, &[hdc]), Some(back));
            (0..32 * 32)
                .map(|i| draw::get_pixel(&mut cpu, &[hdc, i % 32, i / 32]).unwrap())
                .collect()
        };
        for flags in [DI_NORMAL, DI_MASK, DI_IMAGE] {
            let plain = drawn(0, WHITE, flags);
            assert!(plain.iter().any(|&c| c != plain[0]), "flags {flags}");
            assert!(drawn(WHITE, 0, flags) == plain, "flags {flags}");
            assert!(drawn(0xFF_0000, 0x80_8080, flags) == plain, "flags {flags}");
        }
    }
}
