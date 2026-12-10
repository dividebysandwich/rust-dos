//! The data of system messages sent to a window of another process.
//!
//! Each process has its own address space, so the lParam of a message
//! that points to data in the sender's memory points to nothing, or to
//! something else, in the receiver's. Windows carries that data across
//! for the system messages that point to it: the receiver's window
//! procedure reads it at an address of its own process, and what it
//! writes there comes back to the sender. A probe on Windows 98 SE
//! (fixtures/probe-cross-process-messages) finds the data of
//! WM_WINDOWPOSCHANGING, WM_WINDOWPOSCHANGED, WM_GETMINMAXINFO,
//! WM_NCCALCSIZE and WM_GETTEXT readable in the receiver, and the cx it
//! writes in WM_WINDOWPOSCHANGING's WINDOWPOS and the text it writes for
//! WM_GETTEXT back in the sender. Microsoft's SendMessage reference
//! (Remarks) says the system does this for the messages below WM_USER.
//! The other messages here follow that reference.
//!
//! The sender copies the data into the message as it sends it (`pack`).
//! The receiver puts it in its own process's memory before it handles
//! the message (`place`), and takes it back as it replies (`take`). The
//! sender then writes what came back over its own data (`unpack`).

use super::message::{
    WM_GETMINMAXINFO, WM_GETTEXT, WM_NCCALCSIZE, WM_SETTEXT, WM_STYLECHANGED, WM_STYLECHANGING,
    WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING,
};
use crate::cpu::Cpu;
use crate::win32::memory::{MEM_PRIVATE, PAGE, PAGE_READWRITE, SHARED, SYSTEM};

/// The W32 version whose states have the marshalled data of messages
/// (`Sent::data` and `Queue::reply_data`).
pub const MARSHAL_SAVED: u16 = 165;

const WM_COPYDATA: u32 = 0x004A;

const WINDOWPOS_SIZE: usize = 28;
const MINMAXINFO_SIZE: usize = 40;
const RECT_SIZE: usize = 16;
const STYLESTRUCT_SIZE: usize = 8;
/// COPYDATASTRUCT: dwData, cbData and lpData.
const COPYDATA_SIZE: usize = 12;
/// NCCALCSIZE_PARAMS: three rectangles, then the pointer to the
/// WINDOWPOS, which the copy has after it.
const NCCALC_SIZE: usize = 52;
const NCCALC_POS: u32 = 48;
/// The most bytes of text, or of WM_COPYDATA's data, carried: a bound
/// for a size that is garbage, far above what a program sends.
const MAX_DATA: u32 = 0x100_0000;
/// A copy this long or longer gets a range of the shared arena of its
/// own. The system heap, where the shorter ones go, has 1 MB, which the
/// objects of the process's critical sections share.
const OWN_RANGE: usize = 0x1_0000;

/// Whether what the receiver writes in the data of `msg` comes back to
/// the sender.
pub fn returns(msg: u32) -> bool {
    matches!(
        msg,
        WM_WINDOWPOSCHANGING | WM_GETMINMAXINFO | WM_NCCALCSIZE | WM_STYLECHANGING | WM_GETTEXT
    )
}

fn read(cpu: &mut Cpu, at: u32, len: usize) -> Vec<u8> {
    let mut bytes = vec![0; len];
    cpu.bus.guest_read_bytes(at, &mut bytes);
    bytes
}

/// In the sender's process: a copy of the data `lp` points to for the
/// message `msg`, or None when it carries none to copy. The caller runs
/// again when a read found a page missing (`guest_faulted`).
pub fn pack(cpu: &mut Cpu, msg: u32, wp: u32, lp: u32) -> Option<Vec<u8>> {
    if lp == 0 {
        return None;
    }
    let data = match msg {
        WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED => read(cpu, lp, WINDOWPOS_SIZE),
        WM_GETMINMAXINFO => read(cpu, lp, MINMAXINFO_SIZE),
        WM_NCCALCSIZE if wp != 0 => {
            // Without a WINDOWPOS the copy ends with the pointer, which
            // the receiver gets as 0.
            let mut bytes = read(cpu, lp, NCCALC_SIZE);
            let pos = cpu.bus.guest_read_32(lp + NCCALC_POS);
            if pos != 0 {
                bytes.extend(read(cpu, pos, WINDOWPOS_SIZE));
            }
            bytes
        }
        WM_NCCALCSIZE => read(cpu, lp, RECT_SIZE),
        WM_STYLECHANGING | WM_STYLECHANGED => read(cpu, lp, STYLESTRUCT_SIZE),
        // The receiver writes the text: the buffer's size is enough.
        WM_GETTEXT if wp != 0 => vec![0; wp.min(MAX_DATA) as usize],
        WM_SETTEXT => {
            let mut text = cpu.bus.guest_read_asciiz(lp, MAX_DATA as usize);
            text.push(0);
            text
        }
        WM_COPYDATA => {
            let mut bytes = read(cpu, lp, COPYDATA_SIZE);
            let (len, at) = (cpu.bus.guest_read_32(lp + 4), cpu.bus.guest_read_32(lp + 8));
            if at != 0 && len != 0 {
                bytes.extend(read(cpu, at, len.min(MAX_DATA) as usize));
            }
            bytes
        }
        _ => return None,
    };
    Some(data)
}

/// In the receiver's process: put `data`, the data of `msg` that `pack`
/// copied, in the process's memory, with its pointers to its own parts:
/// the lParam the window procedure gets. None when there is no room.
pub fn place(cpu: &mut Cpu, msg: u32, wp: u32, data: &[u8]) -> Option<u32> {
    let at = crate::win32::with_process(cpu, |p, bus| {
        let len = data.len().max(1) as u32;
        let at = if data.len() >= OWN_RANGE {
            let memory = &mut p.memory;
            let at =
                memory.reserve_region(None, len, SHARED, SYSTEM, PAGE_READWRITE, MEM_PRIVATE)?;
            let pages = len.next_multiple_of(PAGE);
            if memory
                .commit_paged(bus, at, pages, PAGE_READWRITE)
                .is_none()
            {
                memory.unreserve(at);
                return None;
            }
            at
        } else {
            p.system_alloc(bus, len)?
        };
        if p.memory.write(bus, at, data).is_none() {
            release(p, bus, at, data.len());
            return None;
        }
        Some(at)
    })?;
    match msg {
        WM_NCCALCSIZE if wp != 0 => {
            let pos = if data.len() > NCCALC_SIZE {
                at + NCCALC_SIZE as u32
            } else {
                0
            };
            cpu.bus.guest_write_32(at + NCCALC_POS, pos);
        }
        WM_COPYDATA => {
            // cbData says how much of the data came, which MAX_DATA can
            // make less than the sender gave.
            let copied = (data.len() - COPYDATA_SIZE) as u32;
            if copied != 0 {
                cpu.bus.guest_write_32(at + 4, copied);
                cpu.bus.guest_write_32(at + 8, at + COPYDATA_SIZE as u32);
            } else {
                cpu.bus.guest_write_32(at + 8, 0);
            }
        }
        _ => {}
    }
    Some(at)
}

/// In the receiver's process: what the window procedure left in the copy
/// at `at` of `len` bytes, which `place` made, as it returned `result`;
/// for WM_GETTEXT the text it gave and its 0.
pub fn take(cpu: &mut Cpu, msg: u32, at: u32, len: usize, result: u32) -> Vec<u8> {
    let len = if msg == WM_GETTEXT {
        (result as usize).saturating_add(1).min(len)
    } else {
        len
    };
    read(cpu, at, len)
}

/// The copy of `len` bytes at `at` that `place` made goes back.
fn release(p: &mut crate::win32::Process, bus: &mut crate::bus::Bus, at: u32, len: usize) {
    if len >= OWN_RANGE {
        p.memory.release_region(bus, at);
    } else {
        p.system_free(bus, at);
    }
}

/// In the receiver's process: the copy of `len` bytes at `at` that
/// `place` made is no longer needed.
pub fn free(cpu: &mut Cpu, at: u32, len: usize) {
    crate::win32::with_process(cpu, |p, bus| release(p, bus, at, len));
}

/// In the sender's process: write `data`, what `take` brought back for
/// `msg`, over the data `lp` points to.
pub fn unpack(cpu: &mut Cpu, msg: u32, wp: u32, lp: u32, data: &[u8]) {
    if msg == WM_NCCALCSIZE && wp != 0 && data.len() >= NCCALC_SIZE {
        cpu.bus.guest_write_bytes(lp, &data[..NCCALC_POS as usize]);
        let pos = cpu.bus.guest_read_32(lp + NCCALC_POS);
        if pos != 0 && data.len() > NCCALC_SIZE {
            cpu.bus.guest_write_bytes(pos, &data[NCCALC_SIZE..]);
        }
        return;
    }
    cpu.bus.guest_write_bytes(lp, data);
}
