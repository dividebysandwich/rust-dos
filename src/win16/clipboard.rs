//! Plain-text HGLOBALs on the Win16 clipboard.

use super::{global, linear, peek, poke};
use crate::cpu::Cpu;
use crate::win32::user32::{self, input};

pub(crate) const CF_TEXT: u32 = 1;

pub(crate) fn free_owned_text(cpu: &mut Cpu, handle: u16) {
    if global::clipboard_owned(cpu, handle) {
        global::free(cpu, handle);
    }
}

/// USER.SetClipboardData takes ownership of the supplied Win16
/// text block and returns its original handle, as on Windows 98 SE.
pub(super) fn set_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [format, handle] = args[..] else {
        unreachable!()
    };
    if format != CF_TEXT
        || user32::user(cpu).clipboard.open_hwnd == 0
        || global::size(cpu, handle as u16) == 0
    {
        return Some(0);
    }
    let at = linear(cpu, u32::from(global::handle_to_sel(handle as u16)) << 16);
    let Some(bytes) = peek(cpu, at, global::size(cpu, handle as u16) as usize) else {
        return Some(0);
    };
    if input::set_win16_clipboard_text(cpu, handle as u16, bytes) == handle {
        global::give(cpu, handle as u16, 0);
        Some(handle)
    } else {
        Some(0)
    }
}

/// USER.GetClipboardData returns a system-owned Win16 handle.
pub(super) fn get_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] != CF_TEXT {
        return Some(0);
    }
    Some(input::get_win16_clipboard_text(cpu).map_or(0, u32::from))
}

pub(crate) fn copy_owned_text(cpu: &mut Cpu, bytes: &[u8]) -> Option<u16> {
    let handle = global::alloc(cpu, global::GMEM_MOVEABLE, bytes.len() as u32, 0, false);
    if handle == 0 {
        return None;
    }
    let address = linear(cpu, u32::from(global::handle_to_sel(handle)) << 16);
    if !poke(cpu, address, bytes) {
        global::free(cpu, handle);
        return None;
    }
    global::give(cpu, handle, 0);
    Some(handle)
}
