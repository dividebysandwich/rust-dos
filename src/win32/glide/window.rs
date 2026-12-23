//! What Windows and a program's window are told of the mode that Glide
//! sets on a Banshee or Voodoo3.
//!
//! 3dfx's Glide 2 sets the mode through a DirectDraw object of its own, on
//! the window that grSstWinOpen is given, or the foreground window without
//! one. On Windows 98 SE (fixtures/probe-glide-screen) that window has been
//! made as large as the mode, and then every top-level window has got
//! WM_DISPLAYCHANGE, before grSstWinOpen returns. grSstWinClose gives the
//! desktop's mode back in the same order. The window gets back a size that
//! is larger than Glide's mode; after a mode larger than its own size it
//! keeps the mode's.
//!
//! A Voodoo Graphics or Voodoo2 shows its picture beside the display
//! adapter's, so Windows' mode and its windows stay as they are.

use super::{hw, state};
use crate::cpu::Cpu;
use crate::win32::task::{self, Next, Task};
use crate::win32::user32::{self, sysparams};

/// The save-state version from which Glide keeps the window it resized.
pub const WINDOW_SAVED: u16 = 231;

/// A window that Glide made as large as its mode, or 0, and its place
/// before: left, top, width and height.
pub type Resized = (u32, (i32, i32, i32, i32));

/// Run `open`, which sets Glide's mode on `hwnd` (0 for the foreground
/// window) and returns what grSstWinOpen does, 0 if it failed. Then tell
/// the windows.
pub fn opening(cpu: &mut Cpu, hwnd: u32, open: impl FnOnce(&mut Cpu) -> u32) -> Option<u32> {
    if !hw::banshee(cpu) {
        return Some(open(cpu));
    }
    let user = &cpu.bus.win32.user;
    let window = match hwnd {
        0 => user.foreground_window(),
        hwnd => user.top_level(hwnd),
    };
    let place = place_of(cpu, window);
    let before = sysparams::display_mode(cpu);
    let (value, notice) = sysparams::holding_notice(cpu, open);
    if value == 0 {
        // A display that was open has been closed, so the mode may be
        // the desktop's again.
        let notice = notice.filter(|_| sysparams::display_mode(cpu) != before);
        return tell(cpu, value, None, notice);
    }
    let (w, h) = sysparams::screen_size(cpu);
    let resize = place.map(|place| {
        let kept = &mut *state(cpu).window;
        // A second grSstWinOpen without a close keeps the first place.
        if kept.0 != window {
            *kept = (window, place);
        }
        (window, (0, 0, w, h))
    });
    let resize = resize.filter(|_| place != Some((0, 0, w, h)));
    let notice = notice.filter(|_| sysparams::display_mode(cpu) != before);
    tell(cpu, value, resize, notice)
}

/// Run `close`, which gives Glide's display back, then tell the windows
/// and return `value`.
pub fn closing(cpu: &mut Cpu, value: u32, close: impl FnOnce(&mut Cpu)) -> Option<u32> {
    if !hw::banshee(cpu) {
        close(cpu);
        return Some(value);
    }
    let glide = sysparams::screen_size(cpu);
    let ((), notice) = sysparams::holding_notice(cpu, close);
    let (window, place) = std::mem::take(&mut *state(cpu).window);
    let larger = place.2 > glide.0 || place.3 > glide.1;
    let resize = (larger && place_of(cpu, window).is_some()).then_some((window, place));
    tell(cpu, value, resize, notice)
}

/// Run `change`, which gives the display back or takes it again while
/// Glide stays open (grSstControl), then tell the windows and return
/// what it does.
pub fn changing(cpu: &mut Cpu, change: impl FnOnce(&mut Cpu) -> u32) -> Option<u32> {
    let (value, notice) = sysparams::holding_notice(cpu, change);
    tell(cpu, value, None, notice)
}

/// The place of the window `hwnd`, if there is one.
fn place_of(cpu: &Cpu, hwnd: u32) -> Option<(i32, i32, i32, i32)> {
    let r = cpu.bus.win32.user.window(hwnd)?.rect;
    Some((r.left, r.top, r.width(), r.height()))
}

/// Move the window of `resize` to its new place, send WM_DISPLAYCHANGE
/// with `notice`'s wParam and lParam to every top-level window, and return
/// `value` to the program.
fn tell(
    cpu: &mut Cpu,
    value: u32,
    resize: Option<(u32, (i32, i32, i32, i32))>,
    notice: Option<(u32, u32)>,
) -> Option<u32> {
    if resize.is_none() && notice.is_none() {
        return Some(value);
    }
    let (hwnd, (x, y, w, h)) = resize.unwrap_or_default();
    let (wparam, lparam) = notice.unwrap_or_default();
    let vars = vec![
        value, hwnd, x as u32, y as u32, w as u32, h as u32, wparam, lparam,
    ];
    task::start(cpu, task::GLIDE_MODE, vars, 0)
}

/// The task of `tell`.
pub fn step(cpu: &mut Cpu, t: &mut Task, _: u32) -> Next {
    use user32::window::{SWP_NOACTIVATE, SWP_NOZORDER};
    const RESIZED: u16 = 1;
    const TOLD: u16 = 2;
    if t.step == 0 && t.var(1) != 0 {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        let args = [t.var(1), 0, t.var(2), t.var(3), t.var(4), t.var(5), flags];
        return Next::call(user32::address_of(cpu, "SetWindowPos"), &args, RESIZED);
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
    Next::Done(t.var(0))
}
