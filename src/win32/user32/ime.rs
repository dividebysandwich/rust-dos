//! USER32's functions of East Asian Windows for the input method of a
//! window: WINNLSEnableIME, WINNLSGetEnableStatus and
//! WINNLSGetIMEHotkey. The built-in Windows has no input method, so
//! only the flag they set and read is kept. A game turns it off as it
//! starts, for the keyboard to be its own (Brandish 4).
//!
//! What they give follows fixtures/probe-winnls on the Japanese and the
//! English Windows 98 SE.

use super::input::get_focus;
use super::{DESKTOP, State, current_tid, not_implemented, user};
use crate::cpu::Cpu;
use crate::win32::nls;

/// The W32 section's version that saves `State::ime_disabled`.
pub const IME_SAVED: u16 = 227;

/// Whether the flag of the thread `tid` is on: it is until the thread
/// turns it off, and never for a thread without a window.
fn enabled(state: &State, tid: u32) -> bool {
    let has_window = state.windows.iter().flatten().any(|w| w.tid == tid);
    has_window && !state.ime_disabled.contains(&tid)
}

/// WINNLSEnableIME(hwnd, enable): turns the running thread's flag on or
/// off, whatever window it names but the desktop, and gives whether it
/// was on. Before the thread has a window it does nothing. A Windows whose
/// code page has no two-byte characters fails.
pub fn enable_ime(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if nls::ansi(cpu).dbcs().is_none() {
        return not_implemented(cpu, args);
    }
    let tid = current_tid(cpu);
    let state = user(cpu);
    let was = args[0] != DESKTOP && enabled(state, tid);
    if was && args[1] == 0 {
        state.ime_disabled.push(tid);
    } else if args[1] != 0 && args[0] != DESKTOP {
        state.ime_disabled.retain(|&t| t != tid);
    }
    Some(was as u32)
}

/// WINNLSGetEnableStatus(hwnd): whether the flag of the window's thread
/// is on. NULL and a handle that is no window's stand for the window
/// with the running thread's focus, and give 0 while it has none. (On
/// Windows 98 SE they also give 1 without a focus once the thread has
/// turned the flag off and on again.)
pub fn get_enable_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if nls::ansi(cpu).dbcs().is_none() {
        return not_implemented(cpu, args);
    }
    let named = user(cpu).is_window(args[0]);
    let hwnd = if named { args[0] } else { get_focus(cpu, &[])? };
    let state = user(cpu);
    let tid = state.window(hwnd).map(|w| w.tid);
    Some(tid.is_some_and(|tid| hwnd != DESKTOP && enabled(state, tid)) as u32)
}

/// WINNLSGetIMEHotkey(hwnd): the key that shows the input method, 0 as
/// there is none.
pub fn get_ime_hotkey(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}
