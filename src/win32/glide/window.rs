//! What Windows and a program's window are told of the mode that Glide
//! sets on a Banshee or Voodoo3.
//!
//! 3dfx's Glide 2 sets the mode through a DirectDraw object of its own, on
//! the window that grSstWinOpen is given, or the foreground window without
//! one. On Windows 98 SE (fixtures/probe-glide-screen) that window has been
//! made as large as the mode, and then every top-level window has got
//! WM_DISPLAYCHANGE, before grSstWinOpen returns. grSstWinClose gives the
//! desktop's mode back in the same order, and sends WM_DISPLAYCHANGE also
//! when Glide's mode was the desktop's.
//!
//! After a mode smaller than the desktop's, the window covers the desktop,
//! whatever size it had before Glide: DirectDraw's exclusive mode makes it
//! cover the desktop before Glide's mode is set (in the probe a 1024x768
//! window got 800x600, then 640x480, then 800x600 again and kept that).
//! After a larger mode it keeps the mode's size.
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
pub const WINDOW_SAVED: u16 = 244;

/// A window, or 0, and a width and height: in `State::window` the one that
/// Glide made as large as its mode with the mode's size, for `tell` the one
/// to cover the screen with the screen's.
pub type Resized = (u32, i32, i32);

/// Run `open`, which sets Glide's mode on `hwnd` (0 for the foreground
/// window) and returns what grSstWinOpen does, 0 if it failed. Then tell
/// the windows.
pub fn opening(cpu: &mut Cpu, hwnd: u32, open: impl FnOnce(&mut Cpu) -> u32) -> Option<u32> {
    if !hw::banshee(cpu) {
        return Some(open(cpu));
    }
    let window = window_of(cpu, hwnd);
    let before = sysparams::display_mode(cpu);
    let (value, notice) = sysparams::holding_notice(cpu, open);
    let notice = notice.filter(|_| sysparams::display_mode(cpu) != before);
    if value == 0 {
        // The process's own display, if it was open, has been closed.
        // Another process's stays open, with its window.
        let closed = state(cpu).owner == 0;
        let resize = if closed { released(cpu) } else { None };
        return tell(cpu, value, resize, notice);
    }
    let (w, h) = sysparams::screen_size(cpu);
    *state(cpu).window = (window, w, h);
    let resize = covering(cpu, window);
    tell(cpu, value, resize, notice)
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
    tell(cpu, value, resize, notice.or(same))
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
        (false, true) => covering(cpu, kept.0),
        _ => None,
    };
    tell(cpu, value, resize, notice)
}

/// The top-level window that Glide sets its mode on: `hwnd`'s, or the
/// foreground window for 0. 0 for a window of another process, such as the
/// launcher of a program that has made no window: the launcher may be
/// waiting for the program's end, and SetWindowPos would wait for the
/// launcher.
fn window_of(cpu: &Cpu, hwnd: u32) -> u32 {
    let user = &cpu.bus.win32.user;
    let window = match hwnd {
        0 => user.foreground_window(),
        hwnd => user.top_level(hwnd),
    };
    let pid = user32::current_pid(cpu);
    let own = user.window(window).is_some_and(|w| w.pid == pid);
    if own { window } else { 0 }
}

/// Glide's display has closed: `outgrown` for the window it made as large
/// as its mode, which it no longer keeps.
fn released(cpu: &mut Cpu) -> Option<Resized> {
    let kept = std::mem::take(&mut *state(cpu).window);
    outgrown(cpu, kept)
}

/// The window that Glide made as large as its mode is to cover the screen
/// if that is larger than the mode now. Glide's mode is the one it opened
/// with, as grSstControl may have given the display back before.
fn outgrown(cpu: &Cpu, (window, w, h): Resized) -> Option<Resized> {
    let (sw, sh) = sysparams::screen_size(cpu);
    if sw <= w && sh <= h {
        return None;
    }
    covering(cpu, window)
}

/// `hwnd` with the screen's size, unless it covers the screen already or
/// there is no such window.
fn covering(cpu: &Cpu, hwnd: u32) -> Option<Resized> {
    let (w, h) = sysparams::screen_size(cpu);
    let rect = cpu.bus.win32.user.window(hwnd)?.rect;
    (rect != Rect::new(0, 0, w, h)).then_some((hwnd, w, h))
}

/// Make the window of `resize` cover the screen, send WM_DISPLAYCHANGE
/// with `notice`'s wParam and lParam to every top-level window, and return
/// `value` to the program.
fn tell(
    cpu: &mut Cpu,
    value: u32,
    resize: Option<Resized>,
    notice: Option<(u32, u32)>,
) -> Option<u32> {
    if resize.is_none() && notice.is_none() {
        return Some(value);
    }
    // The task calls USER32, which a console program that imports only
    // Glide's and KERNEL32's functions hasn't loaded.
    if loader::map_builtin_named(cpu, "USER32.DLL").is_none() {
        return Some(value);
    }
    let (hwnd, w, h) = resize.unwrap_or_default();
    let (wparam, lparam) = notice.unwrap_or_default();
    let vars = vec![value, hwnd, w as u32, h as u32, wparam, lparam];
    task::start(cpu, task::GLIDE_MODE, vars, 0)
}

/// The task of `tell`.
pub fn step(cpu: &mut Cpu, t: &mut Task, _: u32) -> Next {
    use user32::window::{SWP_NOACTIVATE, SWP_NOZORDER};
    const RESIZED: u16 = 1;
    const TOLD: u16 = 2;
    if t.step == 0 && t.var(1) != 0 {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        let args = [t.var(1), 0, 0, 0, t.var(2), t.var(3), flags];
        let resize = user32::address_of(cpu, "SetWindowPos");
        return Next::call(resize, &args, RESIZED);
    }
    if t.step != TOLD && t.var(4) != 0 {
        let message = [
            user32::message::HWND_BROADCAST,
            sysparams::WM_DISPLAYCHANGE,
            t.var(4),
            t.var(5),
        ];
        let notify = user32::address_of(cpu, "SendNotifyMessageA");
        return Next::call(notify, &message, TOLD);
    }
    Next::Done(t.var(0))
}
