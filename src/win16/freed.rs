//! What KERNEL's FreeLibrary does with a library whose last use it is, as
//! on Windows 98 SE (fixtures/probe-win16-freed-library). The library's
//! WEP runs first. Then its windows are destroyed without a call of their
//! procedure, a window of the program's whose procedure is in its code gets
//! DefWindowProc, one of Windows' own classes gets its class's procedure
//! back, and a dialog whose dialog procedure is there has none from then
//! on. A library that it imports from goes before it, in the same way.
//!
//! Macromedia's MACROMIX.DLL has no WEP and never destroys its hidden
//! window: a Director film ended in a fault in the freed code (American
//! Civil War's introduction).

use super::thunk::{self, KIND_WNDPROC};
use super::{Frame, icm, module};
use crate::cpu::Cpu;
use crate::dpmi::Context;
use crate::win32::user32;
use rust_dos_ne as ne;

/// USER's ordinal of DefWindowProc.
const DEF_WINDOW_PROC: u16 = 107;

/// What the calls on the way leave for the next step: the modules that are
/// still to go, the first one on its way, and its windows still to be
/// destroyed.
fn data(going: &[u16], windows: &[u32]) -> Vec<u32> {
    let mut data = vec![going.len() as u32];
    data.extend(going.iter().map(|&handle| handle as u32));
    data.extend_from_slice(windows);
    data
}

fn parts(data: &[u32]) -> Option<(Vec<u16>, &[u32])> {
    let (&count, rest) = data.split_first()?;
    let (going, windows) = rest.split_at_checked(count as usize)?;
    Some((going.iter().map(|&handle| handle as u16).collect(), windows))
}

/// FreeLibrary of the module `handle`. One that is on its way out already
/// is let be: its WEP or a message of its windows asked again.
pub(super) fn free_library(cpu: &mut Cpu, handle: u16) -> Option<u32> {
    if on_its_way(cpu, handle) {
        return Some(1);
    }
    let going = module::let_go(cpu, handle);
    let ctx = Context::of(cpu);
    next_module(cpu, &going, ctx)
}

fn on_its_way(cpu: &Cpu, handle: u16) -> bool {
    let tasks = &cpu.bus.win32.win16.tasks;
    tasks.iter().flat_map(|t| &t.frames).any(|f| {
        let data = match f {
            Frame::To16 {
                then: thunk::THEN_WEP,
                data,
                ..
            } => data,
            Frame::To32 {
                post: thunk::POST_FREED,
                data,
                ..
            } => data,
            _ => return false,
        };
        parts(data).is_some_and(|(going, _)| going.contains(&handle))
    })
}

/// The first of the modules `going` goes, then the others. MSVIDEO closes
/// the codecs that are still open, and a library's WEP runs, with 0
/// (WEP_FREE_DLL), before anything of it is gone.
pub(super) fn next_module(cpu: &mut Cpu, going: &[u16], ctx: Context) -> Option<u32> {
    let Some(&handle) = going.first() else {
        return Some(1);
    };
    if icm::closes_with(cpu, handle)
        && let None = icm::close_next(cpu, going, ctx)
    {
        return None;
    }
    let Some((wep, ds)) = exit_routine(cpu, handle) else {
        return windows_go(cpu, going, ctx);
    };
    cpu.bus.log_string(&format!(
        "[W16] Calling a WEP at {:04X}:{:04X}",
        wep >> 16,
        wep & 0xFFFF
    ));
    thunk::call16(cpu, wep, &[0], ds, ctx, thunk::THEN_WEP, data(going, &[]));
    None
}

/// The 16:16 address of the library's WEP, if it exports one, and its data
/// segment's selector.
fn exit_routine(cpu: &Cpu, handle: u16) -> Option<(u32, u16)> {
    let m = &cpu.bus.win32.win16.modules[super::module_index(cpu, handle)?];
    if m.builtin.is_some() || m.unbooted || m.flags & ne::LIBMODULE == 0 {
        return None;
    }
    let ordinal = module::ordinal_of(cpu, handle, "WEP")?;
    let wep = module::entry_point(cpu, handle, ordinal);
    (wep != 0).then(|| (wep, super::global::handle_to_sel(m.dgroup)))
}

/// The WEP returned: the library's windows go.
pub fn then_wep(cpu: &mut Cpu, _: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    let (going, _) = parts(data)?;
    windows_go(cpu, &going, *ctx)
}

/// The windows of the first of the modules `going` go, through
/// DestroyWindow: a child of another class gets its messages. The module
/// counts a user meanwhile, and stays when a message ends the task or
/// leaves through Throw.
fn windows_go(cpu: &mut Cpu, going: &[u16], ctx: Context) -> Option<u32> {
    let handle = *going.first()?;
    if let Some(index) = super::module_index(cpu, handle) {
        cpu.bus.win32.win16.modules[index].refs = 1;
        detach(cpu, index);
    }
    let left = class_windows(cpu, handle);
    destroy_next(cpu, going, &left, ctx)
}

/// The windows of the classes that the module `handle` registered.
fn class_windows(cpu: &mut Cpu, handle: u16) -> Vec<u32> {
    let Some(index) = super::module_index(cpu, handle) else {
        return Vec::new();
    };
    let pid = cpu.bus.win32.win16.pid;
    let instances = module::class_instances(cpu, index);
    user32::class_windows(cpu, pid, &instances)
}

/// Destroy the first of the windows `left` that is still there, then the
/// others (`post`), then take the module away, and go on with the next.
/// Another task's window goes with the module (`module::unload`).
fn destroy_next(cpu: &mut Cpu, going: &[u16], left: &[u32], ctx: Context) -> Option<u32> {
    let (&handle, others) = going.split_first()?;
    let me = user32::current_tid(cpu);
    // A message of the last DestroyWindow can have made a window, which
    // can have the handle of one of `left` that went with its parent or
    // owner. It isn't the library's, and stays.
    let theirs = class_windows(cpu, handle);
    let mine = |hwnd: u32| {
        theirs.contains(&hwnd) && cpu.bus.win32.user.window(hwnd).is_some_and(|w| w.tid == me)
    };
    let Some(i) = left.iter().position(|&hwnd| mine(hwnd)) else {
        // A load of the library by one of the messages doesn't keep it.
        if let Some(index) = super::module_index(cpu, handle) {
            module::unload(cpu, index);
        }
        return next_module(cpu, others, ctx);
    };
    let destroy = user32::address_of(cpu, "DestroyWindow");
    let data = data(going, &left[i + 1..]);
    thunk::enter32(cpu, ctx, destroy, &[left[i]], thunk::POST_FREED, data);
    None
}

/// DestroyWindow returned: the next window.
pub fn post(cpu: &mut Cpu, _: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    let (going, left) = parts(data)?;
    destroy_next(cpu, &going, left, *ctx)
}

/// The windows that have the module at `index` as their instance have its
/// 16-bit handle from now on, which they give when the module is gone.
pub(super) fn keep_instances(cpu: &mut Cpu, index: usize) {
    let win16 = &cpu.bus.win32.win16;
    let (image, pid) = (win16.modules[index].resources32, win16.pid);
    if image == 0 {
        return;
    }
    let instance = super::handles::instance16(cpu, image) as u32;
    for hwnd in user32::all_windows(cpu) {
        if let Some(w) = user32::user(cpu).window_mut(hwnd)
            && w.pid == pid
            && w.instance == image
        {
            w.instance = instance;
        }
    }
}

/// Take the code of the module at `index` out of the windows. A window
/// whose procedure is there gets the procedure of its class when that is
/// one of Windows' own, but for EDIT, else USER's DefWindowProc. Such a
/// dialog, and one whose dialog procedure is there, has no dialog
/// procedure any more. A class keeps its procedure, as on Windows 98 SE.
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
        let subclassed = inside(cpu, w.proc).filter(|t| t.kind == KIND_WNDPROC);
        if let Some(t) = &subclassed {
            let class = user.classes.get(w.class as usize).and_then(|c| c.as_ref());
            let own = class
                .filter(|c| c.system && !c.name.eq_ignore_ascii_case("EDIT"))
                .map(|c| c.proc);
            procs.push((hwnd, t.extra, own));
        }
        if inside(cpu, dialog).is_some() || subclassed.is_some() && dialog != 0 {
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
    for (hwnd, instance, own) in procs {
        let proc = own.unwrap_or_else(|| thunk::proc32(cpu, entry, KIND_WNDPROC, instance));
        if let Some(w) = user32::user(cpu).window_mut(hwnd) {
            w.proc = proc;
        }
    }
    for hwnd in dialogs {
        user32::dialog::set_procedure(user32::user(cpu), hwnd, 0);
    }
}
