//! DISPDIB's Win16 entry points for programs that draw straight to VGA.

use super::builtin::{Def, rust};
use crate::{cpu::Cpu, win32};

pub static MODULE: Def = Def {
    name: "DISPDIB",
    file: "DISPDIB.DLL",
    apis: &[
        rust("DISPLAYDIB", 1, "llw", display_dib),
        rust("DISPLAYDIBEX", 2, "lsslw", display_dib_ex),
        rust("WEP", 3, "w", wep),
    ],
    library: true,
};

const BEGIN: u32 = 0x8000;
const END: u32 = 0x4000;
const MODE: u32 = 0x000F;
const NOPALETTE: u32 = 0x0010;
const NOWAIT: u32 = 0x0040;
const DONTLOCKTASK: u32 = 0x0200;
const RAW_BEGIN: u32 = BEGIN | MODE | NOPALETTE | NOWAIT | DONTLOCKTASK;
const NOT_SUPPORTED: u32 = 1;
const INVALID_TASK: u32 = 4;
const NOT_ACTIVE: u32 = 6;

fn display_dib(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    display(cpu, args[0], args[1], args[2])
}

fn display_dib_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // With no bitmap to place, the position does not change mode entry.
    display(cpu, args[0], args[3], args[4])
}

fn wep(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    unload(cpu);
    Some(1)
}

/// This library can be freed while its caller still has the display.
pub(super) fn unload(cpu: &mut Cpu) {
    if let Some(tid) = win32::win16_dispdib_owner(cpu) {
        win32::end_win16_vga(cpu, tid);
    }
}

fn display(cpu: &mut Cpu, info: u32, bits: u32, flags: u32) -> Option<u32> {
    let Some(task) = super::current_task(cpu) else {
        return Some(INVALID_TASK);
    };
    let tid = cpu.bus.win32.win16.tasks[task].tid;
    // The end accepts NOWAIT and ignores the image arguments.
    if flags & !NOWAIT == END {
        win32::end_win16_dispdib(cpu, tid);
        return Some(0);
    }
    if info != 0
        || bits != 0
        || flags & (BEGIN | DONTLOCKTASK) != (BEGIN | DONTLOCKTASK)
        || flags & !RAW_BEGIN != 0
    {
        return Some(NOT_SUPPORTED);
    }
    match win32::win16_dispdib_owner(cpu) {
        Some(owner) if owner != tid => return Some(INVALID_TASK),
        None if flags & (NOWAIT | NOPALETTE) == (NOWAIT | NOPALETTE) => {
            return Some(NOT_ACTIVE);
        }
        None if flags & NOWAIT == 0 && !owns_active_window(cpu, tid) => {
            return Some(INVALID_TASK);
        }
        _ => {}
    }
    let height = match flags & MODE {
        1 => 200,
        2 => 400,
        5 => 240,
        _ => return Some(NOT_SUPPORTED),
    };
    win32::begin_win16_dispdib(cpu, height, tid);
    Some(0)
}

/// A Win32 caller's window belongs to its process's Win16 client task.
/// The surrogate thread runs the thunk on the caller's behalf.
fn owns_active_window(cpu: &Cpu, tid: u32) -> bool {
    use crate::win32::user32::input;
    let user = &cpu.bus.win32.user;
    if let Some(index) = super::flat::client_of(cpu, tid) {
        let client = &cpu.bus.win32.win16.clients[index];
        return client.current.as_ref().is_some_and(|request| {
            let active = input::active_in(cpu, client.pid, request.tid);
            user.window(active)
                .is_some_and(|window| window.pid == client.pid)
        });
    }
    user.window(input::active(cpu))
        .is_some_and(|window| window.tid == tid)
}
