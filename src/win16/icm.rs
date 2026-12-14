//! Win16 MSVIDEO codecs registered at run time. The callback sequence
//! and the layouts come from fixtures/probe-win16-icinstall on 98 SE.

use super::{linear, poke, thunk, write_32};
use crate::cpu::Cpu;
use crate::dpmi::Context;
use crate::win32::vfw::msvfw32;

pub const SAVED: u16 = 180;

#[derive(Clone, Debug, Default)]
pub struct Manager {
    /// Type, handler and 16:16 procedure. Shared by the Win16 tasks.
    functions: Vec<Entry>,
    /// Handle, procedure and the driver's instance from DRV_OPEN.
    open: Vec<[u32; 3]>,
}

#[derive(Clone, Debug, Default)]
struct Entry {
    kind: u32,
    handler: u32,
    proc: u32,
    file: Vec<u8>,
}

crate::state_fields!(Entry {
    kind,
    handler,
    proc,
    file
});
crate::state_fields!(Manager { functions, open });

const ICM_GETINFO: u32 = 0x5002;
const INFO_SIZE: u32 = 296;
const OPEN_SIZE: u32 = 36;
// The driver's token is shared even between two concurrent opens.
// Each caller gets its own codec handle instead.
const DRIVER: u16 = 0xFFFE;
const DRV_OPEN: u32 = 3;
const DRV_CLOSE: u32 = 4;

/// The table belongs to MSVIDEO. The next LoadLibrary starts empty.
pub fn unload(cpu: &mut Cpu) {
    let manager = std::mem::take(&mut *cpu.bus.win32.win16.icm);
    for [handle, _, _] in manager.open {
        msvfw32::ic_close_handle(cpu, handle);
    }
}

fn upper(code: u32) -> u32 {
    u32::from_le_bytes(code.to_le_bytes().map(|b| b.to_ascii_uppercase()))
}

pub fn install(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [kind, handler, param, _, flags] = args[..] else {
        unreachable!()
    };
    let (proc, file) = match flags {
        1 => (param, Vec::new()),
        2 => (0, super::string_bytes(cpu, linear(cpu, param), 127)),
        _ => return Some(0),
    };
    remove(cpu, args);
    cpu.bus.win32.win16.icm.functions.insert(
        0,
        Entry {
            kind,
            handler,
            proc,
            file,
        },
    );
    Some(1)
}

pub fn remove(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let pair = [upper(args[0]), upper(args[1])];
    cpu.bus
        .win32
        .win16
        .icm
        .functions
        .retain(|entry| [upper(entry.kind), upper(entry.handler)] != pair);
    Some(1)
}

fn function(cpu: &Cpu, kind: u32, handler: u32) -> Option<&Entry> {
    cpu.bus
        .win32
        .win16
        .icm
        .functions
        .iter()
        .find(|entry| upper(entry.kind) == upper(kind) && upper(entry.handler) == upper(handler))
}

pub fn count(cpu: &Cpu, kind: u32) -> u32 {
    cpu.bus
        .win32
        .win16
        .icm
        .functions
        .iter()
        .filter(|e| kind == 0 || upper(e.kind) == upper(kind))
        .count() as u32
}

/// Steps to resume after a Win16 driver procedure returns.
const INFO: u32 = 1;
const BEFORE_OPEN: u32 = 2;
const OPEN: u32 = 3;
const CLOSE: u32 = 4;
const SEND: u32 = 5;
const GET_INFO: u32 = 6;

struct Call {
    proc: u32,
    id: u32,
    message: u32,
    first: u32,
    second: u32,
}

impl Call {
    fn start(self, cpu: &mut Cpu, ctx: Context, data: Vec<u32>, stack: (u16, u16)) -> Option<u32> {
        let Self {
            proc,
            id,
            message,
            first,
            second,
        } = self;
        let words = [
            (id >> 16) as u16,
            id as u16,
            DRIVER,
            message as u16,
            (first >> 16) as u16,
            first as u16,
            (second >> 16) as u16,
            second as u16,
        ];
        thunk::call16_at(cpu, proc, &words, 0, ctx, thunk::THEN_ICM, data, stack);
        None
    }
}

/// Keep each driver's parameter block on the calling task's stack for
/// the duration of its callback, even when it calls MSVIDEO again.
fn scratch(cpu: &mut Cpu, ctx: &Context, len: u32) -> (u32, (u16, u16)) {
    let (ss, sp) = thunk::stack16_for(cpu, ctx);
    let at = sp.wrapping_sub(len as u16);
    let ptr = (ss as u32) << 16 | at as u32;
    let addr = linear(cpu, ptr);
    poke(cpu, addr, &vec![0; len as usize]);
    write_32(cpu, addr, len);
    (ptr, (ss, at))
}

pub fn info(cpu: &mut Cpu, kind: u32, handler: u32, at: u32) -> Option<Option<u32>> {
    let entry = if handler < 256 {
        cpu.bus
            .win32
            .win16
            .icm
            .functions
            .iter()
            .filter(|e| kind == 0 || upper(e.kind) == upper(kind))
            .nth(handler as usize)?
    } else {
        function(cpu, kind, handler)?
    };
    let proc = entry.proc;
    if proc == 0 {
        let mut bytes = vec![0; INFO_SIZE as usize];
        bytes[..4].copy_from_slice(&INFO_SIZE.to_le_bytes());
        bytes[4..8].copy_from_slice(&entry.kind.to_le_bytes());
        bytes[8..12].copy_from_slice(&entry.handler.to_le_bytes());
        bytes[20..24].copy_from_slice(&0x104u32.to_le_bytes());
        let n = entry.file.len().min(127);
        bytes[168..168 + n].copy_from_slice(&entry.file[..n]);
        poke(cpu, at, &bytes);
        return Some(Some(1));
    }
    let ctx = Context::of(cpu);
    let (first, stack) = scratch(cpu, &ctx, INFO_SIZE);
    Some(
        Call {
            proc,
            id: 0,
            message: ICM_GETINFO,
            first,
            second: INFO_SIZE,
        }
        .start(cpu, ctx, vec![INFO, first, at], stack),
    )
}

pub fn open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [kind, handler, mode] = args[..] else {
        unreachable!()
    };
    let Some(proc) = function(cpu, kind, handler)
        .map(|e| e.proc)
        .filter(|&p| p != 0)
    else {
        return msvfw32::ic_open(cpu, args);
    };
    let ctx = Context::of(cpu);
    let (first, stack) = scratch(cpu, &ctx, INFO_SIZE);
    Call {
        proc,
        id: 0,
        message: ICM_GETINFO,
        first,
        second: INFO_SIZE,
    }
    .start(
        cpu,
        ctx,
        vec![BEFORE_OPEN, proc, kind, handler, mode],
        stack,
    )
}

pub fn close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0];
    let entries = &mut cpu.bus.win32.win16.icm.open;
    let Some(index) = entries.iter().position(|entry| entry[0] == handle) else {
        return Some(msvfw32::ic_close_handle(cpu, handle) & 0xFFFF);
    };
    let [_, proc, id] = entries.remove(index);
    let ctx = Context::of(cpu);
    let stack = thunk::stack16_for(cpu, &ctx);
    Call {
        proc,
        id,
        message: DRV_CLOSE,
        first: 0,
        second: 0,
    }
    .start(cpu, ctx, vec![CLOSE, handle], stack)
}

/// _ICDecompress sends ICDECOMPRESS with the caller's original far
/// pointers, unlike the built-in decoder's flat copy.
pub fn decompress(cpu: &mut Cpu, handle: u32, fields: [u32; 5]) -> Option<Option<u32>> {
    let &[_, proc, id] = cpu
        .bus
        .win32
        .win16
        .icm
        .open
        .iter()
        .find(|e| e[0] == handle)?;
    let ctx = Context::of(cpu);
    let (ptr, stack) = scratch(cpu, &ctx, 24);
    let at = linear(cpu, ptr);
    for (n, field) in fields.into_iter().enumerate() {
        write_32(cpu, at + n as u32 * 4, field);
    }
    Some(
        Call {
            proc,
            id,
            message: 0x400D,
            first: ptr,
            second: 24,
        }
        .start(cpu, ctx, vec![SEND], stack),
    )
}

/// ICGetInfo gives the procedure a fresh ICINFO and forwards the
/// caller's requested capacity even when it is below the structure size.
pub fn get_info(cpu: &mut Cpu, handle: u32, at: u32, size: u32) -> Option<Option<u32>> {
    let &[_, proc, id] = cpu
        .bus
        .win32
        .win16
        .icm
        .open
        .iter()
        .find(|e| e[0] == handle)?;
    let ctx = Context::of(cpu);
    let (ptr, stack) = scratch(cpu, &ctx, INFO_SIZE);
    Some(
        Call {
            proc,
            id,
            message: ICM_GETINFO,
            first: ptr,
            second: size,
        }
        .start(cpu, ctx, vec![GET_INFO, ptr, at, size], stack),
    )
}

pub fn send(
    cpu: &mut Cpu,
    handle: u32,
    message: u32,
    first: u32,
    second: u32,
) -> Option<Option<u32>> {
    let &[_, proc, id] = cpu
        .bus
        .win32
        .win16
        .icm
        .open
        .iter()
        .find(|e| e[0] == handle)?;
    let ctx = Context::of(cpu);
    let stack = thunk::stack16_for(cpu, &ctx);
    Some(
        Call {
            proc,
            id,
            message,
            first,
            second,
        }
        .start(cpu, ctx, vec![SEND], stack),
    )
}

pub fn then(cpu: &mut Cpu, value: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    let result = match *data {
        [GET_INFO, ptr, at, size] => {
            if let Some(bytes) = super::peek(cpu, linear(cpu, ptr), size.min(INFO_SIZE) as usize) {
                poke(cpu, at, &bytes);
            }
            value
        }
        [INFO, ptr, at] => {
            let bytes = super::peek(cpu, linear(cpu, ptr), INFO_SIZE as usize);
            if let Some(bytes) = bytes {
                poke(cpu, at, &bytes);
                if value == 0 {
                    write_32(cpu, at + 20, 0x104);
                }
            }
            1
        }
        [BEFORE_OPEN, proc, kind, handler, mode] => {
            let (second, stack) = scratch(cpu, ctx, OPEN_SIZE);
            let at = linear(cpu, second);
            write_32(cpu, at + 4, kind);
            write_32(cpu, at + 8, handler);
            write_32(cpu, at + 16, mode);
            // Reserve a slot from the same pool as built-in codecs.
            let handle = msvfw32::open(cpu, 0);
            return Call {
                proc,
                id: 0,
                message: DRV_OPEN,
                first: 0,
                second,
            }
            .start(cpu, *ctx, vec![OPEN, proc, handle], stack);
        }
        [OPEN, proc, handle] if value != 0 => {
            cpu.bus.win32.win16.icm.open.push([handle, proc, value]);
            handle
        }
        [OPEN, _, handle] | [CLOSE, handle] => {
            msvfw32::ic_close_handle(cpu, handle);
            0
        }
        [SEND] => value,
        _ => 0,
    };
    ctx.gpr[thunk::EDX] = (ctx.gpr[thunk::EDX] & 0xFFFF_0000) | (result >> 16);
    Some(result & 0xFFFF)
}
