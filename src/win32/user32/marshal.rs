//! The data of system messages sent to a window of another process.
//!
//! Each process has its own address space, so the lParam of a message
//! that points to data in the sender's memory points to nothing, or to
//! something else, in the receiver's. Windows carries that data across
//! for the system messages that point to it: the receiver's window
//! procedure reads it at an address of its own process, and what it
//! writes there comes back to the sender, as a probe on Windows 98 SE
//! shows for WM_WINDOWPOSCHANGING, WM_GETMINMAXINFO, WM_NCCALCSIZE and
//! WM_GETTEXT (fixtures/probe-cross-process-messages). Microsoft's
//! SendMessage reference (Remarks) says the system does this for the
//! messages below WM_USER.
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
/// The most bytes of text, or of WM_COPYDATA's data, carried.
const MAX_DATA: u32 = 0x10_0000;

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
            let mut bytes = read(cpu, lp, NCCALC_SIZE);
            let pos = cpu.bus.guest_read_32(lp + NCCALC_POS);
            bytes.extend(read(cpu, pos, WINDOWPOS_SIZE));
            bytes
        }
        WM_NCCALCSIZE => read(cpu, lp, RECT_SIZE),
        WM_STYLECHANGING | WM_STYLECHANGED => read(cpu, lp, STYLESTRUCT_SIZE),
        // The receiver writes the text: the buffer's size is enough.
        WM_GETTEXT if wp != 0 => vec![0; wp.min(MAX_DATA) as usize],
        WM_SETTEXT => {
            let mut text = super::bytes_at(cpu, lp)?;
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
        let at = p.system_alloc(bus, data.len().max(1) as u32)?;
        p.memory.write(bus, at, data)?;
        Some(at)
    })?;
    match msg {
        WM_NCCALCSIZE if wp != 0 => {
            cpu.bus.guest_write_32(at + NCCALC_POS, at + NCCALC_SIZE as u32);
        }
        WM_COPYDATA => {
            let copied = data.len() > COPYDATA_SIZE;
            let to = if copied { at + COPYDATA_SIZE as u32 } else { 0 };
            cpu.bus.guest_write_32(at + 8, to);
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
        (result as usize + 1).min(len)
    } else {
        len
    };
    read(cpu, at, len)
}

/// In the receiver's process: the copy at `at` that `place` made is no
/// longer needed.
pub fn free(cpu: &mut Cpu, at: u32) {
    crate::win32::with_process(cpu, |p, bus| p.system_free(bus, at));
}

/// In the sender's process: write `data`, what `take` brought back for
/// `msg`, over the data `lp` points to.
pub fn unpack(cpu: &mut Cpu, msg: u32, wp: u32, lp: u32, data: &[u8]) {
    if msg == WM_NCCALCSIZE && wp != 0 && data.len() >= NCCALC_SIZE {
        cpu.bus.guest_write_bytes(lp, &data[..NCCALC_POS as usize]);
        let pos = cpu.bus.guest_read_32(lp + NCCALC_POS);
        cpu.bus.guest_write_bytes(pos, &data[NCCALC_SIZE..]);
        return;
    }
    cpu.bus.guest_write_bytes(lp, data);
}
