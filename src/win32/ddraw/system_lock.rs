//! The system's lock during a Lock: Windows 95 and 98 hold the Win16
//! mutex from a surface's Lock to its Unlock, and from GetDC to
//! ReleaseDC, so that nothing else draws or changes the mode while the
//! program writes video memory. Another thread that calls DirectDraw, or
//! a USER or GDI function that needs the mutex, waits until the surface
//! is let go. The calls that wait for the display, WaitForVerticalBlank,
//! Flip, Lock and GetDC, hold it while they do.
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
pub const SYSTEM_LOCK_SAVED: u16 = 238;

/// What `Wait::section` has while a thread waits for the mutex: no
/// critical section's address, as those are multiples of 4.
pub const SECTION: u32 = u32::MAX;

/// `Hold::surface` of a thread that waits for the display in a call that
/// ends with the wait, of one in a call that runs again after it, and of
/// one that waited for the mutex and gets it for its next call. No surface
/// has these ids.
const IN_WAIT: u32 = u32::MAX;
const IN_CALL: u32 = u32::MAX - 1;
const HANDED: u32 = u32::MAX - 2;

/// What a thread holds the mutex for: a surface that it has locked or has
/// the DC of, or a wait for the display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hold {
    surface: u32,
    tid: u32,
}

crate::state_fields!(Hold { surface, tid });

/// The functions of USER32 and GDI32 that don't take the mutex, as the
/// probe measured them. An A or W at the end is left out. DefWindowProc
/// and TranslateMessage go on with WM_NULL alone, and SetTextColor with the
/// color that the DC has, so they aren't here.
const FREE: [&str; 18] = [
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
    "wsprintf",
    "GdiFlush",
    "GetDeviceCaps",
    "GetStockObject",
];

/// USER32's functions that do the same kind of work as one in `FREE`: they
/// only change the memory they are given. CharLower, IsCharAlpha, OemToChar
/// and CopyRect were measured too (`more-win98se-86box.txt`), the others
/// weren't.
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
const WAITING: [(&str, &str); 27] = [
    ("KERNEL32.DLL", "CreateThread"),
    ("KERNEL32.DLL", "GetPrivateProfileStringA"),
    ("KERNEL32.DLL", "GetProfileStringA"),
    // PlaySoundA by another name.
    ("WINMM.DLL", "PlaySound"),
    ("WINMM.DLL", "PlaySoundA"),
    ("WINMM.DLL", "auxGetDevCapsA"),
    ("WINMM.DLL", "auxGetNumDevs"),
    ("WINMM.DLL", "auxGetVolume"),
    ("WINMM.DLL", "joyGetDevCapsA"),
    ("WINMM.DLL", "joyGetNumDevs"),
    ("WINMM.DLL", "mciExecute"),
    ("WINMM.DLL", "mciGetErrorStringA"),
    ("WINMM.DLL", "mciSendCommandA"),
    ("WINMM.DLL", "mciSendStringA"),
    ("WINMM.DLL", "midiInGetDevCapsA"),
    ("WINMM.DLL", "midiInGetNumDevs"),
    ("WINMM.DLL", "midiOutGetDevCapsA"),
    ("WINMM.DLL", "midiOutGetNumDevs"),
    ("WINMM.DLL", "midiOutReset"),
    ("WINMM.DLL", "mixerGetDevCapsA"),
    ("WINMM.DLL", "mixerGetNumDevs"),
    ("WINMM.DLL", "sndPlaySoundA"),
    ("WINMM.DLL", "waveInGetDevCapsA"),
    ("WINMM.DLL", "waveInGetNumDevs"),
    ("WINMM.DLL", "waveOutGetDevCapsA"),
    ("WINMM.DLL", "waveOutGetNumDevs"),
    ("WINMM.DLL", "waveOutGetVolume"),
];

/// Direct3D's methods that the probe saw wait, of a device and a viewport.
/// Setting and getting a render state and DrawPrimitive go on. The others
/// weren't measured.
const DIRECT3D: [&str; 5] = ["BeginScene", "Clear", "Clear2", "EndScene", "GetCaps"];

/// Whether `function` of the built-in DLL `dll` takes the mutex, and so
/// waits while another thread holds it.
pub fn takes(dll: &str, function: &str) -> bool {
    match dll {
        "DDRAW.DLL" => match function.split_once('_') {
            Some((object, method)) if object.starts_with("IDirect3D") => DIRECT3D.contains(&method),
            _ => !function.starts_with("Dll"),
        },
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

/// The running thread is about to wait for the display in a call that ends
/// with the wait (WaitForVerticalBlank): it holds the mutex until then
/// (`wait_ended`).
pub fn hold_in_wait(cpu: &mut Cpu) {
    hold_for(cpu, IN_WAIT);
}

/// The running thread waits for a flip in Flip, Lock or GetDC, which runs
/// again then: it holds the mutex until that returns (`call_ended`).
pub fn hold_in_call(cpu: &mut Cpu) {
    hold_for(cpu, IN_CALL);
}

fn hold_for(cpu: &mut Cpu, surface: u32) {
    let tid = user32::current_tid(cpu);
    let hold = Hold { surface, tid };
    let holds = &mut state(cpu).system_lock;
    if !holds.contains(&hold) {
        holds.push(hold);
    }
}

/// The wait of the thread `tid` ended, and with it a call that held the
/// mutex while it waited. A thread that waited for the mutex gets it, if
/// its priority isn't lower: `tid` goes on, and waits at its next call that
/// takes the mutex. A program that waits for the display in a loop would
/// keep the other out for good otherwise. That is our choice: the probe has
/// such a loop only after Unlock (`done`).
pub fn wait_ended(win32: &mut Win32, tid: u32) {
    if win32.ddraw.system_lock.is_empty() {
        return;
    }
    let woken = let_go(win32, |h| h.surface == IN_WAIT && h.tid == tid);
    if let Some(woken) = woken
        && priority(win32, woken) >= priority(win32, tid)
    {
        let hold = Hold { surface: HANDED, tid: woken };
        win32.ddraw.system_lock.push(hold);
    }
}

/// The thread `tid` is at the trap of a function that takes the mutex, which
/// no other holds, or it can't make that call now, as it is suspended or
/// moved elsewhere: if the mutex was handed to it, that ends. The others
/// that wait try again, and find it held if this call took it.
pub fn turn_ended(win32: &mut Win32, tid: u32) {
    let_go(win32, |h| h.surface == HANDED && h.tid == tid);
}

/// Flip, Lock or GetDC gave `result`, or None if it waits and runs again:
/// once it returns, the mutex that it held in its wait is free, unless the
/// thread has a surface now.
pub fn call_ended(cpu: &mut Cpu, result: Option<u32>) -> Option<u32> {
    let result = result?;
    let tid = user32::current_tid(cpu);
    let woken = let_go(&mut cpu.bus.win32, |h| h.surface == IN_CALL && h.tid == tid);
    if result == DD_OK {
        done(cpu, woken)
    } else {
        Some(result)
    }
}

/// A call that waited for a flip waits for the frame rate cap now, which no
/// real machine has: it doesn't hold the mutex for that.
pub fn let_go_in_call(cpu: &mut Cpu) {
    let tid = user32::current_tid(cpu);
    let_go(&mut cpu.bus.win32, |h| h.surface == IN_CALL && h.tid == tid);
}

fn priority(win32: &Win32, tid: u32) -> Option<i32> {
    let mut threads = win32.processes.iter().flat_map(|p| &p.threads);
    threads.find(|t| t.id == tid).map(|t| t.priority)
}

/// The thread `tid` was moved to another place: it doesn't wait for the
/// mutex any more, and has no turn.
pub fn moved(win32: &mut Win32, tid: u32) {
    let mut threads = win32.processes.iter_mut().flat_map(|p| &mut p.threads);
    if let Some(thread) = threads.find(|t| t.id == tid)
        && thread.wait.as_ref().is_some_and(|w| w.section == SECTION)
    {
        thread.wait = None;
    }
    turn_ended(win32, tid);
}

/// The thread that waited for the mutex and can go on, if there is one: of
/// several the first of the highest priority.
pub type Woken = Option<u32>;

/// The surface `id` isn't locked any more, or its DC is gone.
pub fn release(cpu: &mut Cpu, id: u32) -> Woken {
    let_go(&mut cpu.bus.win32, |h| h.surface == id)
}

/// The end of a call that let the thread `woken` go on, with the result
/// DD_OK: that thread runs at once if its priority isn't lower, or a program
/// that locks again right away would keep it out for good.
///
/// On Windows 98 SE a thread of the same priority came in between 35 of 40
/// holds of one that sleeps with the mutex, and 16 of one that doesn't
/// (`holder.c`).
pub fn done(cpu: &mut Cpu, woken: Woken) -> Option<u32> {
    let mine = user32::current_tid(cpu);
    let win32 = &cpu.bus.win32;
    if let Some(tid) = woken
        && priority(win32, tid) >= priority(win32, mine)
    {
        cpu.set_eax(DD_OK);
        if thread::give_way_to(cpu, tid) {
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
fn let_go(win32: &mut Win32, which: impl Fn(&Hold) -> bool) -> Woken {
    let before = holder(win32);
    win32.ddraw.system_lock.retain(|h| !which(h));
    if holder(win32) == before {
        return None;
    }
    let mut woken: Option<(i32, u32)> = None;
    for p in 0..win32.processes.len() {
        for t in 0..win32.processes[p].threads.len() {
            let wait = win32.processes[p].threads[t].wait.as_ref();
            if wait.is_some_and(|w| w.section == SECTION) {
                thread::end_wait(win32, (p, t), 0);
                let thread = &win32.processes[p].threads[t];
                // A suspended one can't take a turn.
                if thread.ready() && woken.is_none_or(|(priority, _)| thread.priority > priority) {
                    woken = Some((thread.priority, thread.id));
                }
            }
        }
    }
    woken.map(|(_, tid)| tid)
}

/// Whether a thread holds the mutex, or it was handed to one.
pub fn held(cpu: &Cpu) -> bool {
    !cpu.bus.win32.ddraw.system_lock.is_empty()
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
