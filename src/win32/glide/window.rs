//! What Windows and a program's window are told of the mode that Glide
//! sets on a Banshee or Voodoo3.
//!
//! 3dfx's Glide 2 and 3 set the mode through a DirectDraw object of their
//! own, on the window that grSstWinOpen is given, or the foreground window
//! without one. What Windows 98 SE does then (fixtures/probe-glide-screen):
//!
//! - The window becomes a topmost one that covers the desktop, shows and
//!   comes to the front. A maximized one is restored to its own size
//!   instead. Then the mode is set, the window gets its size, and every
//!   top-level window gets WM_DISPLAYCHANGE if the mode is another one, all
//!   before grSstWinOpen returns.
//! - grSstWinOpen fails for a child window and for a handle that is no
//!   window.
//! - grSstWinClose and grGlideShutdown give the desktop's mode back. The
//!   window covers the desktop then, unless it is minimized, or in front
//!   after a larger mode, and is no longer topmost. A maximized one is
//!   restored to the size from before; here it stays maximized (#5360).
//!   WM_DISPLAYCHANGE comes also when Glide's mode was the desktop's.
//!
//! A Voodoo Graphics or Voodoo2 shows its picture beside the display
//! adapter's, so Windows' mode and its windows stay as they are.

use super::{hw, state};
use crate::cpu::Cpu;
use crate::win32::ddraw::display;
use crate::win32::gdi32::Rect;
use crate::win32::loader;
use crate::win32::task::{self, Next, Task};
use crate::win32::user32::{self, sysparams};

/// The save-state version from which Glide keeps the window it resized.
pub const WINDOW_SAVED: u16 = 245;

/// A window, or 0, and a width and height: in `State::window` the one that
/// Glide made as large as its mode with the mode's size, for `tell` the one
/// to cover the screen with the screen's.
pub type Resized = (u32, i32, i32);

/// Which Glide's grSstWinOpen the task goes on with (`open`).
pub const GLIDE2: u32 = 2;
pub const GLIDE3: u32 = 3;

/// grSstWinOpen of Glide `version` with its arguments `args`, a window
/// first: the window covers the screen, then the display opens (`open`).
pub fn opening(cpu: &mut Cpu, version: u32, args: &[u32]) -> Option<u32> {
    if !hw::banshee(cpu) {
        return Some(open(cpu, version, args));
    }
    let window = match args[0] {
        0 => own(cpu, cpu.bus.win32.user.foreground_window()),
        hwnd => {
            let user = &cpu.bus.win32.user;
            if !user.is_window(hwnd) || user.top_level(hwnd) != hwnd {
                return Some(0);
            }
            own(cpu, hwnd)
        }
    };
    // Glide's window covers its mode already.
    let covers = display::glide_picture(cpu) && (*state(cpu).window).0 == window;
    if window == 0 || covers || !has_user32(cpu) {
        let vars = opened(cpu, version, args, window);
        return tell(cpu, vars);
    }
    let mut vars = vec![COVER, version, window];
    vars.extend_from_slice(args);
    task::start(cpu, task::GLIDE_MODE, vars, 0)
}

/// Open the display of Glide `version` with grSstWinOpen's arguments.
fn open(cpu: &mut Cpu, version: u32, args: &[u32]) -> u32 {
    if version == GLIDE3 {
        super::glide3::open(cpu, args)
    } else {
        super::exports::open(cpu, args)
    }
}

/// Set Glide's mode on `window`, or on none for 0, and tell the windows.
/// grSstWinOpen returns 0 if it failed. The result is the variables of
/// `tell_step`.
fn opened(cpu: &mut Cpu, version: u32, args: &[u32], window: u32) -> Vec<u32> {
    let before = sysparams::display_mode(cpu);
    let (value, notice) = sysparams::holding_notice(cpu, |cpu| open(cpu, version, args));
    let notice = notice.filter(|_| sysparams::display_mode(cpu) != before);
    if value == 0 {
        // The process's own display, if it was open, has been closed.
        // Another process's stays open, with its window.
        let closed = state(cpu).owner == 0;
        let resize = if closed { released(cpu) } else { None };
        return telling(cpu, value, resize, notice);
    }
    // The cursor is free, also when the mode was the desktop's.
    user32::input::screen_changed(cpu);
    let (w, h) = sysparams::screen_size(cpu);
    *state(cpu).window = (window, w, h);
    let resize = covering(cpu, window);
    telling(cpu, value, resize, notice)
}

/// Run `close`, which gives Glide's display back, then tell the windows
/// and return `value`.
pub fn closing(cpu: &mut Cpu, value: u32, close: impl FnOnce(&mut Cpu)) -> Option<u32> {
    if !hw::banshee(cpu) {
        close(cpu);
        return Some(value);
    }
    let shown = display::glide_picture(cpu);
    let ((), notice) = sysparams::holding_notice(cpu, close);
    // Windows sends it also when the mode stays the same.
    let (w, h, bpp) = sysparams::display_mode(cpu);
    let same = shown.then(|| (bpp, user32::make_long(w as i32, h as i32)));
    let resize = released(cpu);
    let vars = telling(cpu, value, resize, notice.or(same));
    tell(cpu, vars)
}

/// Run `change`, which gives the display back or takes it again while
/// Glide stays open (grSstControl), then tell the windows and return
/// what it does. Glide's window follows the display, as when Glide is
/// closed and opened: at Glide's size on a larger screen, it would miss
/// the mouse's clicks past its edges. 3dfx's own grSstControl leaves the
/// display as it is (`display::give_back`).
pub fn changing(cpu: &mut Cpu, change: impl FnOnce(&mut Cpu) -> u32) -> Option<u32> {
    let had = display::glide_picture(cpu);
    let (value, notice) = sysparams::holding_notice(cpu, change);
    let kept = *state(cpu).window;
    let resize = match (had, display::glide_picture(cpu)) {
        (true, false) => outgrown(cpu, kept),
        (false, true) => {
            let (w, h) = sysparams::screen_size(cpu);
            Some((kept.0, w, h))
        }
        _ => None,
    };
    let vars = telling(cpu, value, resize, notice);
    tell(cpu, vars)
}

/// `window`, or 0 for one of another process, such as the launcher of a
/// program that has made no window: the launcher may be waiting for the
/// program's end, and SetWindowPos would wait for the launcher.
fn own(cpu: &Cpu, window: u32) -> u32 {
    let pid = user32::current_pid(cpu);
    let window_pid = cpu.bus.win32.user.window(window).map(|w| w.pid);
    if window_pid == Some(pid) { window } else { 0 }
}

/// Whether the task can call USER32, which a console program that imports
/// only Glide's and KERNEL32's functions hasn't loaded.
fn has_user32(cpu: &mut Cpu) -> bool {
    loader::map_builtin_named(cpu, "USER32.DLL").is_some()
}

/// Glide's display has closed: `outgrown` for the window it made as large
/// as its mode, which it no longer keeps.
fn released(cpu: &mut Cpu) -> Option<Resized> {
    let kept = std::mem::take(&mut *state(cpu).window);
    outgrown(cpu, kept)
}

/// The size that the window which Glide made as large as its mode has
/// without Glide's picture: the screen's if that is larger than the mode or
/// the window isn't in front (hidden or behind another one, cases 13 and 18
/// of fixtures/probe-glide-screen/glmin.c), else its own, given as 0.
/// Glide's mode is the one it opened with, as grSstControl may have given
/// the display back before.
fn outgrown(cpu: &Cpu, (window, w, h): Resized) -> Option<Resized> {
    if window == 0 {
        return None;
    }
    let (sw, sh) = sysparams::screen_size(cpu);
    let in_front = cpu.bus.win32.user.foreground_window() == window;
    let keeps = sw <= w && sh <= h && in_front;
    let (w, h) = if keeps { (0, 0) } else { (sw, sh) };
    Some((window, w, h))
}

/// `hwnd` with the screen's size, unless it covers the screen already or
/// there is no such window.
fn covering(cpu: &Cpu, hwnd: u32) -> Option<Resized> {
    let (w, h) = sysparams::screen_size(cpu);
    let rect = cpu.bus.win32.user.window(hwnd)?.rect;
    (rect != Rect::new(0, 0, w, h)).then_some((hwnd, w, h))
}

/// The variables of `tell_step`: `resize`'s window gets its size, among the
/// topmost ones while Glide's picture shows, or a DirectDraw object has
/// exclusive mode again, and out of them else, every top-level window gets
/// WM_DISPLAYCHANGE with `notice`'s wParam and lParam, and the program gets
/// `value`.
fn telling(cpu: &Cpu, value: u32, resize: Option<Resized>, notice: Option<(u32, u32)>) -> Vec<u32> {
    // A window may be gone since Glide opened on it.
    let resize = resize.filter(|r| cpu.bus.win32.user.is_window(r.0));
    let (hwnd, w, h) = resize.unwrap_or_default();
    let (wparam, lparam) = notice.unwrap_or_default();
    let exclusive = cpu.bus.win32.ddraw.display.exclusive != 0;
    let topmost = (display::glide_picture(cpu) || exclusive) as u32;
    vec![
        TELL, value, hwnd, w as u32, h as u32, topmost, wparam, lparam,
    ]
}

/// Do what `telling` says, in a task if there is something to do.
fn tell(cpu: &mut Cpu, vars: Vec<u32>) -> Option<u32> {
    let (value, hwnd, wparam) = (vars[1], vars[2], vars[6]);
    if hwnd == 0 && wparam == 0 || !has_user32(cpu) {
        return Some(value);
    }
    task::start(cpu, task::GLIDE_MODE, vars, 0)
}

/// What the task does: `opening`'s first half or `telling`'s work.
const COVER: u32 = 0;
const TELL: u32 = 1;

/// The task of `opening` and `tell`.
pub fn step(cpu: &mut Cpu, t: &mut Task, _: u32) -> Next {
    if t.var(0) == COVER {
        cover_step(cpu, t)
    } else {
        tell_step(cpu, t)
    }
}

/// The window covers the screen as a topmost one, shows, and comes to the
/// front. A maximized or minimized window is restored to its own size
/// instead. Then the display opens, which goes on with a task of its own.
fn cover_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    use user32::window::*;
    const RESTORED: u16 = 1;
    const COVERS: u16 = 2;
    const SHOWN: u16 = 3;
    const FRONT: u16 = 4;
    let (version, hwnd) = (t.var(1), t.var(2));
    let style = cpu.bus.win32.user.window(hwnd).map(|w| w.style);
    let call = |cpu: &mut Cpu, name: &str, args: &[u32], step: u16| {
        Next::call(user32::address_of(cpu, name), args, step)
    };
    if let Some(style) = style {
        if t.step == 0 && style & (WS_MAXIMIZE | WS_MINIMIZE) != 0 {
            return call(cpu, "ShowWindow", &[hwnd, SW_RESTORE], RESTORED);
        }
        if t.step < COVERS {
            let (w, h) = sysparams::screen_size(cpu);
            let keep = if t.step == RESTORED {
                SWP_NOSIZE | SWP_NOMOVE
            } else {
                0
            };
            let flags = SWP_NOACTIVATE | keep;
            let args = [hwnd, HWND_TOPMOST, 0, 0, w as u32, h as u32, flags];
            return call(cpu, "SetWindowPos", &args, COVERS);
        }
        if t.step == COVERS && style & WS_VISIBLE == 0 {
            return call(cpu, "ShowWindow", &[hwnd, SW_SHOWNA], SHOWN);
        }
        if t.step < FRONT {
            return call(cpu, "SetForegroundWindow", &[hwnd], FRONT);
        }
    }
    let args: Vec<u32> = (3..10).map(|i| t.var(i)).collect();
    // A window that its own procedure has destroyed is none.
    let window = if style.is_some() { hwnd } else { 0 };
    t.vars = opened(cpu, version, &args, window);
    t.step = 0;
    tell_step(cpu, t)
}

/// `tell`'s calls. A minimized window keeps the place and the size that it
/// has minimized, and is restored to those from before
/// (fixtures/probe-glide-screen/glmin.c).
fn tell_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    use user32::window::*;
    const RESIZED: u16 = 1;
    const TOLD: u16 = 2;
    if t.step == 0 && t.var(2) != 0 {
        let after = [HWND_NOTOPMOST, HWND_TOPMOST][(t.var(5) != 0) as usize];
        let (w, h) = (t.var(3), t.var(4));
        let style = cpu.bus.win32.user.window(t.var(2)).map_or(0, |w| w.style);
        let keep = if w == 0 || style & WS_MINIMIZE != 0 {
            SWP_NOSIZE | SWP_NOMOVE
        } else {
            0
        };
        let args = [t.var(2), after, 0, 0, w, h, SWP_NOACTIVATE | keep];
        let resize = user32::address_of(cpu, "SetWindowPos");
        return Next::call(resize, &args, RESIZED);
    }
    if t.step != TOLD && t.var(6) != 0 {
        let message = [
            user32::message::HWND_BROADCAST,
            sysparams::WM_DISPLAYCHANGE,
            t.var(6),
            t.var(7),
        ];
        let notify = user32::address_of(cpu, "SendNotifyMessageA");
        return Next::call(notify, &message, TOLD);
    }
    Next::Done(t.var(1))
}
