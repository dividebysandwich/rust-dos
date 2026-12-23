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
use super::surface::{MEM_CARD, MEM_VIDEO};
use crate::cpu::Cpu;
use crate::win32::thread::{self, Wait};
use crate::win32::{Win32, user32};

/// DDLOCK_NOSYSLOCK: Lock doesn't take the mutex.
const DDLOCK_NOSYSLOCK: u32 = 0x800;

/// The W32 section's version that saves who holds the mutex.
pub const SYSTEM_LOCK_SAVED: u16 = 225;

/// What `Wait::section` has while a thread waits for the mutex: no
/// critical section's address, as those are multiples of 4.
const SECTION: u32 = u32::MAX;

/// A surface that a thread has locked or has the DC of, with the mutex
/// held for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hold {
    surface: u32,
    tid: u32,
}

crate::state_fields!(Hold { surface, tid });

/// The functions of USER32 and GDI32 that don't take the mutex, as the
/// probe measured them. An A or W at the end is left out.
const FREE: [&str; 22] = [
    "CallWindowProc",
    "CharNext",
    "CharUpper",
    "DefWindowProc",
    "GetDoubleClickTime",
    "GetMessagePos",
    "GetMessageTime",
    "GetSysColor",
    "GetSysColorBrush",
    "GetSystemMetrics",
    "GetWindowThreadProcessId",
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
/// memory. One in system memory doesn't take it.
pub fn hold(cpu: &mut Cpu, id: u32, flags: u32) {
    let tid = user32::current_tid(cpu);
    let s = state(cpu);
    let video = s
        .surface(id)
        .is_some_and(|s| s.memory == MEM_VIDEO || s.memory == MEM_CARD);
    if video && flags & DDLOCK_NOSYSLOCK == 0 {
        s.system_lock.push(Hold { surface: id, tid });
    }
}

/// The surface `id` isn't locked any more, or its DC is gone.
pub fn release(cpu: &mut Cpu, id: u32) {
    let win32 = &mut cpu.bus.win32;
    if !win32.ddraw.system_lock.is_empty() {
        win32.ddraw.system_lock.retain(|h| h.surface != id);
        wake(win32);
    }
}

/// The thread `tid` ended. Windows lets go of its mutex, and its surfaces
/// stay locked.
pub fn thread_ended(win32: &mut Win32, tid: u32) {
    if !win32.ddraw.system_lock.is_empty() {
        win32.ddraw.system_lock.retain(|h| h.tid != tid);
        wake(win32);
    }
}

/// With the mutex free, the threads that wait for it make their calls
/// again.
fn wake(win32: &mut Win32) {
    if !win32.ddraw.system_lock.is_empty() {
        return;
    }
    for p in 0..win32.processes.len() {
        for t in 0..win32.processes[p].threads.len() {
            let wait = win32.processes[p].threads[t].wait.as_ref();
            if wait.is_some_and(|w| w.section == SECTION) {
                thread::end_wait(win32, (p, t), 0);
            }
        }
    }
}

/// Whether a thread other than the running one holds the mutex.
pub fn held_by_another(cpu: &Cpu) -> bool {
    let holds = &cpu.bus.win32.ddraw.system_lock;
    (holds.first()).is_some_and(|h| h.tid != user32::current_tid(cpu))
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
