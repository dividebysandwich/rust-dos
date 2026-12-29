//! Plain-text HGLOBALs on the Win16 clipboard.

use super::{current_task, global, linear, peek, poke};
use crate::cpu::Cpu;
use crate::win32::user32::{self, input};

pub(crate) const CF_TEXT: u32 = 1;

pub(crate) fn owned_text_handle(cpu: &Cpu, handle: u32) -> Option<u16> {
    let handle = u16::try_from(handle).ok()?;
    global::clipboard_owned(cpu, handle).then_some(handle)
}

pub(crate) fn owned_text_bytes(cpu: &Cpu, handle: u32) -> Option<Vec<u8>> {
    let handle = owned_text_handle(cpu, handle)?;
    let address = linear(cpu, u32::from(global::handle_to_sel(handle)) << 16);
    peek(cpu, address, global::size(cpu, handle) as usize)
}

pub(crate) fn free_owned_text(cpu: &mut Cpu, handle: u32) {
    if let Some(handle) = owned_text_handle(cpu, handle) {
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
    if input::set_clipboard_data(cpu, args) == Some(handle) {
        global::give(cpu, handle as u16, 0);
        Some(handle)
    } else {
        Some(0)
    }
}

/// USER.GetClipboardData returns a Win16 handle. Win32 text needs
/// a copy in the caller's Win16 global heap.
pub(super) fn get_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] != CF_TEXT {
        return Some(0);
    }
    let Some(handle) = input::clipboard_handle(cpu, CF_TEXT) else {
        return Some(0);
    };
    if let Some(handle) = owned_text_handle(cpu, handle) {
        return Some(u32::from(handle));
    }
    let Some(bytes) = input::clipboard_bytes(cpu, CF_TEXT) else {
        return Some(0);
    };
    let owner = current_task(cpu).map_or(0, |t| cpu.bus.win32.win16.tasks[t].handle);
    let handle = global::alloc(cpu, global::GMEM_MOVEABLE, bytes.len() as u32, owner, false);
    if handle == 0 {
        return Some(0);
    }
    let address = linear(cpu, u32::from(global::handle_to_sel(handle)) << 16);
    if !poke(cpu, address, &bytes) {
        global::free(cpu, handle);
        return Some(0);
    }
    Some(u32::from(handle))
}
