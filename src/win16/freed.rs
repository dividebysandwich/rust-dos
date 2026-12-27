//! What a library leaves behind when KERNEL frees it: windows of its
//! classes, and windows of others with a procedure in its code. As on
//! Windows 98 SE (fixtures/probe-freed-library-windows), its own windows
//! are destroyed without a call of their procedure, a window whose
//! procedure is in its code gets DefWindowProc, and a dialog whose dialog
//! procedure is there has none from then on. Macromedia's MACROMIX.DLL
//! never destroys its hidden window: a Director film ended in a fault in
//! the freed code (American Civil War's introduction).

use super::module;
use super::thunk::{self, KIND_WNDPROC};
use crate::cpu::Cpu;
use crate::dpmi::Context;
use crate::win32::user32;

/// USER's ordinal of DefWindowProc.
const DEF_WINDOW_PROC: u16 = 107;

/// FreeLibrary of the module `handle`. The windows of the libraries it
/// takes away go first, through DestroyWindow: a child of another class
/// gets its messages.
pub(super) fn free_library(cpu: &mut Cpu, handle: u16) -> Option<u32> {
    let mut left = Vec::new();
    for library in module::going(cpu, handle) {
        if let Some(index) = super::module_index(cpu, library) {
            detach(cpu, index);
            let instances = module::class_instances(cpu, index);
            let pid = cpu.bus.win32.win16.pid;
            left.extend(user32::class_windows(cpu, pid, &instances));
        }
    }
    let ctx = Context::of(cpu);
    destroy_next(cpu, handle, &left, ctx)
}

/// Destroy the first of the windows `left` that is still there, then the
/// others (`post`), then let go of the module `handle`. Another task's
/// window goes with the module (`module::release`).
fn destroy_next(cpu: &mut Cpu, handle: u16, left: &[u32], ctx: Context) -> Option<u32> {
    let me = user32::current_tid(cpu);
    let mine = |hwnd: u32| {
        cpu.bus
            .win32
            .user
            .window(hwnd)
            .is_some_and(|w| w.tid == me)
    };
    let Some(i) = left.iter().position(|&hwnd| mine(hwnd)) else {
        module::release(cpu, handle);
        return Some(1);
    };
    let mut data = vec![handle as u32];
    data.extend_from_slice(&left[i + 1..]);
    let destroy = user32::address_of(cpu, "DestroyWindow");
    thunk::enter32(cpu, ctx, destroy, &[left[i]], thunk::POST_FREED, data);
    None
}

/// DestroyWindow returned: the next window.
pub fn post(cpu: &mut Cpu, _: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    let (&handle, left) = data.split_first()?;
    destroy_next(cpu, handle as u16, left, *ctx)
}

/// Take the code of the module at `index` out of the windows: their
/// procedures there become USER's DefWindowProc, and dialog procedures
/// 0. A class keeps its procedure, as on Windows 98 SE.
pub(super) fn detach(cpu: &mut Cpu, index: usize) {
    let win16 = &cpu.bus.win32.win16;
    let code: Vec<u16> = module::code_selectors(&win16.modules[index]);
    let inside = |cpu: &Cpu, proc: u32| {
        thunk::thunk32_of(cpu, proc).filter(|t| code.contains(&((t.target >> 16) as u16 | 3)))
    };
    let mut procs = Vec::new();
    let mut dialogs = Vec::new();
    for hwnd in user32::all_windows(cpu) {
        let user = &cpu.bus.win32.user;
        let Some(w) = user.window(hwnd) else {
            continue;
        };
        let dialog = user32::dialog::procedure(user, hwnd);
        if let Some(t) = inside(cpu, w.proc)
            && t.kind == KIND_WNDPROC
        {
            procs.push((hwnd, t.extra));
        }
        if inside(cpu, dialog).is_some() {
            dialogs.push(hwnd);
        }
    }
    if procs.is_empty() && dialogs.is_empty() {
        return;
    }
    let modules = &cpu.bus.win32.win16.modules;
    let user = modules.iter().find(|m| m.name == "USER");
    let entry = user
        .map(|m| m.handle)
        .map_or(0, |user| module::entry_point(cpu, user, DEF_WINDOW_PROC));
    for (hwnd, instance) in procs {
        let proc = thunk::proc32(cpu, entry, KIND_WNDPROC, instance);
        if let Some(w) = user32::user(cpu).window_mut(hwnd) {
            w.proc = proc;
        }
    }
    for hwnd in dialogs {
        user32::dialog::set_procedure(user32::user(cpu), hwnd, 0);
    }
}
