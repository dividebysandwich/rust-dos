//! The system's lock during a Lock: Windows 95 and 98 hold the Win16
//! mutex from a surface's Lock to its Unlock, and from GetDC to
//! ReleaseDC, so that nothing else draws or changes the mode while the
//! program writes video memory. Another thread that calls DirectDraw, or
//! a USER or GDI function that needs the mutex, waits until the surface
//! is let go.
//!
//! Ancient Evil counts on it. Its frame has the back buffer locked while
//! it is drawn, and a multimedia timer locks the front buffer to move the
//! pointer. Both put the address Lock gives into one variable, so without
//! the wait the rest of the frame went to the screen as it was drawn.
//!
//! fixtures/probe-ddraw-system-lock has what waits on Windows 98 SE, and
//! what doesn't.

use super::state;
use super::DD_OK;
use super::surface::{MEM_CARD, MEM_VIDEO};
use crate::cpu::Cpu;
use crate::win32::thread::{self, Wait};
use crate::win32::{Win32, user32};

/// DDLOCK_NOSYSLOCK: Lock doesn't take the mutex.
const DDLOCK_NOSYSLOCK: u32 = 0x800;

/// The W32 section's version that saves who holds the mutex.
pub const SYSTEM_LOCK_SAVED: u16 = 233;

/// What `Wait::section` has while a thread waits for the mutex: no
/// critical section's address, as those are multiples of 4.
pub const SECTION: u32 = u32::MAX;

/// A surface that a thread has locked or has the DC of, with the mutex
/// held for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hold {
    surface: u32,
    tid: u32,
}

crate::state_fields!(Hold { surface, tid });

/// The functions of USER32 and GDI32 that don't take the mutex, as the
/// probe measured them. An A or W at the end is left out. DefWindowProc goes
/// on with WM_NULL alone, so it isn't here.
const FREE: [&str; 20] = [
    "CallWindowProc",
    "CharNext",
    "CharUpper",
    "GetDoubleClickTime",
    "GetMessagePos",
    "GetMessageTime",
    "GetSysColor",
    "GetSysColorBrush",
    "GetSystemMetrics",
    "IntersectRect",
    "LoadString",
    "OffsetRect",
    "PtInRect",
    "SetRect",
    "TranslateMessage",
    "wsprintf",
    "GdiFlush",
    "GetDeviceCaps",
    "GetStockObject",
    "SetTextColor",
];

/// USER32's functions that weren't measured but do the same kind of work
/// as one in `FREE`: they only change the memory they are given.
const ALIKE: [&str; 20] = [
    "CharLower",
    "CharLowerBuff",
    "CharPrev",
    "CharUpperBuff",
    "CopyRect",
    "EqualRect",
    "InflateRect",
    "IsCharAlpha",
    "IsCharAlphaNumeric",
    "IsCharLower",
    "IsCharUpper",
    "IsRectEmpty",
    "SetRectEmpty",
    "SubtractRect",
    "UnionRect",
    "wvsprintf",
    "CharToOem",
    "CharToOemBuff",
    "OemToChar",
    "OemToCharBuff",
];

/// The functions of other DLLs that the probe saw wait.
const WAITING: [(&str, &str); 11] = [
    ("KERNEL32.DLL", "CreateThread"),
    ("KERNEL32.DLL", "GetProfileStringA"),
    ("WINMM.DLL", "PlaySoundA"),
    ("WINMM.DLL", "auxGetNumDevs"),
    ("WINMM.DLL", "joyGetNumDevs"),
    ("WINMM.DLL", "mciSendStringA"),
    ("WINMM.DLL", "midiOutGetNumDevs"),
    ("WINMM.DLL", "mixerGetNumDevs"),
    ("WINMM.DLL", "sndPlaySoundA"),
    ("WINMM.DLL", "waveOutGetDevCapsA"),
    ("WINMM.DLL", "waveOutGetNumDevs"),
];

/// Whether `function` of the built-in DLL `dll` takes the mutex, and so
/// waits while another thread holds it. Direct3D's methods, which are in
/// DDRAW.DLL here, weren't measured and don't.
pub fn takes(dll: &str, function: &str) -> bool {
    match dll {
        "DDRAW.DLL" => !function.starts_with("IDirect3D") && !function.starts_with("Dll"),
        "USER32.DLL" | "GDI32.DLL" => {
            let name = function.strip_suffix(['A', 'W']).unwrap_or(function);
            ![name, function]
                .iter()
                .any(|n| FREE.contains(n) || ALIKE.contains(n))
        }
        _ => WAITING.contains(&(dll, function)),
    }
}

/// The running thread locked the surface `id` with Lock's `flags`, or got
/// its DC: it holds the mutex until `release`, if the surface is in video
/// memory. One in system memory doesn't take it, and the primary surface
/// does with DDLOCK_NOSYSLOCK too.
pub fn hold(cpu: &mut Cpu, id: u32, flags: u32) {
    let tid = user32::current_tid(cpu);
    let s = state(cpu);
    let Some(surface) = s.surface(id) else {
        return;
    };
    let video = surface.memory == MEM_VIDEO || surface.memory == MEM_CARD;
    if video && (flags & DDLOCK_NOSYSLOCK == 0 || surface.is_primary()) {
        s.system_lock.push(Hold { surface: id, tid });
    }
}

/// The surface `id` isn't locked any more, or its DC is gone: whether the
/// mutex changed hands.
pub fn release(cpu: &mut Cpu, id: u32) -> bool {
    let_go(&mut cpu.bus.win32, |h| h.surface == id)
}

/// The end of a call that let go of the mutex if `freed`, with the result
/// DD_OK: a waiting thread of a higher priority runs at once, or a program
/// that locks again right away would keep it out.
pub fn done(cpu: &mut Cpu, freed: bool) -> Option<u32> {
    if freed {
        cpu.set_eax(DD_OK);
        if thread::give_way_to_higher(cpu) {
            return None;
        }
    }
    Some(DD_OK)
}

/// The thread `tid` ended. Windows lets go of its mutex, and its surfaces
/// stay locked.
pub fn thread_ended(win32: &mut Win32, tid: u32) {
    let_go(win32, |h| h.tid == tid);
}

/// The thread that has the mutex: that of the first hold. A second one can
/// have a hold too, by a call that doesn't take the mutex here, such as
/// Direct3D 9's GetDC.
pub fn holder(win32: &Win32) -> Option<u32> {
    win32.ddraw.system_lock.first().map(|h| h.tid)
}

/// End the holds that `which` picks. With the mutex free, or another
/// thread's, the threads that wait for it make their calls again.
fn let_go(win32: &mut Win32, which: impl Fn(&Hold) -> bool) -> bool {
    let before = holder(win32);
    win32.ddraw.system_lock.retain(|h| !which(h));
    if holder(win32) == before {
        return false;
    }
    for p in 0..win32.processes.len() {
        for t in 0..win32.processes[p].threads.len() {
            let wait = win32.processes[p].threads[t].wait.as_ref();
            if wait.is_some_and(|w| w.section == SECTION) {
                thread::end_wait(win32, (p, t), 0);
            }
        }
    }
    true
}

/// Whether a thread other than the running one holds the mutex.
pub fn held_by_another(cpu: &Cpu) -> bool {
    holder(&cpu.bus.win32).is_some_and(|tid| tid != user32::current_tid(cpu))
}

/// The running thread is at the trap of a function that takes the mutex,
/// which another holds: it waits, and calls the function again when the
/// mutex is free.
pub fn wait(cpu: &mut Cpu) {
    let wait = Wait {
        section: SECTION,
        ..Wait::default()
    };
    thread::block(cpu, wait);
}
