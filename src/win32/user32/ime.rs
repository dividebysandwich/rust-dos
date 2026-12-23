//! USER32's functions of East Asian Windows for the input method of a
//! window: WINNLSEnableIME, WINNLSGetEnableStatus and
//! WINNLSGetIMEHotkey. The built-in Windows has no input method, so
//! only the flag they set and read is kept. A game turns it off as it
//! starts, for the keyboard to be its own (Brandish 4).
//!
//! What they give follows fixtures/probe-winnls on the Japanese and the
//! English Windows 98 SE.

use super::{DESKTOP, State, current_tid, not_implemented, user};
use crate::cpu::Cpu;
use crate::win32::nls;

/// The W32 section's version that saves `State::ime_disabled`.
pub const IME_SAVED: u16 = 228;

/// Whether the flag is on for the running thread and the window `hwnd`:
/// it is until the thread turns it off, and never for a thread without a
/// window or for the desktop. Any other handle, NULL or one that is no
/// window's, stands for the thread's.
fn enabled(state: &State, tid: u32, hwnd: u32) -> bool {
    let has_window = state.windows.iter().flatten().any(|w| w.tid == tid);
    has_window && hwnd != DESKTOP && !state.ime_disabled.contains(&tid)
}

/// WINNLSEnableIME(hwnd, enable): turns the flag on or off, and gives
/// whether it was on. A Windows whose code page has no two-byte
/// characters fails.
pub fn enable_ime(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if nls::ansi(cpu).dbcs().is_none() {
        return not_implemented(cpu, args);
    }
    let tid = current_tid(cpu);
    let state = user(cpu);
    let was = enabled(state, tid, args[0]);
    if was && args[1] == 0 {
        state.ime_disabled.push(tid);
    } else if args[1] != 0 && args[0] != DESKTOP {
        state.ime_disabled.retain(|&t| t != tid);
    }
    Some(was as u32)
}

/// WINNLSGetEnableStatus(hwnd): whether the flag is on.
pub fn get_enable_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if nls::ansi(cpu).dbcs().is_none() {
        return not_implemented(cpu, args);
    }
    let tid = current_tid(cpu);
    Some(enabled(user(cpu), tid, args[0]) as u32)
}

/// WINNLSGetIMEHotkey(hwnd): the key that shows the input method, 0 as
/// there is none.
pub fn get_ime_hotkey(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}
