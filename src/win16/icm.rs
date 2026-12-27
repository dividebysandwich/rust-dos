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
    is_function: bool,
}

crate::state_fields!(Entry {
    kind,
    handler,
    proc,
    file,
    is_function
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

fn lower(code: u32) -> u32 {
    u32::from_le_bytes(code.to_le_bytes().map(|b| b.to_ascii_lowercase()))
}

fn upper(code: u32) -> u32 {
    u32::from_le_bytes(code.to_le_bytes().map(|b| b.to_ascii_uppercase()))
}

pub fn install(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [kind, handler, param, _, flags] = args[..] else {
        unreachable!()
    };
    let (proc, file) = match flags & 3 {
        1 => (param, Vec::new()),
        2 => (0, super::string_bytes(cpu, linear(cpu, param), 127)),
        3 if function(cpu, kind, handler).is_some() => return Some(1),
        // With both bits set, an installed callback still wins.
        // On its own the entry is visible but calls no function.
        3 => (0, Vec::new()),
        _ => return Some(0),
    };
    let new = Entry {
        kind,
        handler,
        proc,
        file,
        is_function: flags & 3 == 1,
    };
    let entries = &mut cpu.bus.win32.win16.icm.functions;
    if let Some(old) = entries
        .iter_mut()
        .find(|e| upper(e.kind) == upper(kind) && upper(e.handler) == upper(handler))
    {
        *old = new;
    } else {
        entries.push(new);
    }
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

/// Steps to resume after a Win16 driver procedure returns.
const INFO: u32 = 1;
const BEFORE_OPEN: u32 = 2;
const OPEN: u32 = 3;
const CLOSE: u32 = 4;
const SEND: u32 = 5;
const ENUMERATE: u32 = 6;
/// A state saved while an older build closed the codecs has this one.
const UNLOAD: u32 = 7;
const QUERY: u32 = 8;
const FREED: u32 = 9;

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

/// MSVIDEO initializes the header and terminates the three strings
/// even for ICGetInfo with capacity zero. It passes the caller's
/// pointer, so partial changes survive even when the procedure fails.
fn prepare(cpu: &mut Cpu, ptr: u32) {
    let at = linear(cpu, ptr);
    poke(cpu, at, &[0; 24]);
    write_32(cpu, at, INFO_SIZE);
    write_32(cpu, at + 20, 0x104);
    for offset in [24, 40, 168] {
        poke(cpu, at + offset, &[0]);
    }
}

pub fn info(cpu: &mut Cpu, kind: u32, handler: u32, ptr: u32) -> Option<u32> {
    let ctx = Context::of(cpu);
    if kind == 0 || handler < 256 {
        enumerate(cpu, ctx, [kind, handler, ptr], 0, Vec::new(), &[])
    } else if let Some(entry) = function(cpu, kind, handler).cloned() {
        describe(cpu, ctx, entry, ptr, vec![INFO], false)
    } else {
        super::vfw::builtin_info(cpu, kind, handler, linear(cpu, ptr))
    }
}

fn describe(
    cpu: &mut Cpu,
    ctx: Context,
    entry: Entry,
    ptr: u32,
    data: Vec<u32>,
    on_stack: bool,
) -> Option<u32> {
    let at = linear(cpu, ptr);
    poke(cpu, at, &[0; INFO_SIZE as usize]);
    prepare(cpu, ptr);
    if entry.proc == 0 {
        if entry.is_function {
            crate::win32::fatal(cpu, "MSVIDEO called a null codec function", None);
            return None;
        }
        write_32(cpu, at + 4, entry.kind);
        write_32(cpu, at + 8, entry.handler);
        poke(cpu, at + 168, &entry.file);
        return Some(1);
    }
    // The ICINFO used while locating a codec lives on this stack.
    let mut stack = thunk::stack16_for(cpu, &ctx);
    if on_stack {
        stack.1 = ptr as u16;
    }
    Call {
        proc: entry.proc,
        id: 0,
        message: ICM_GETINFO,
        first: ptr,
        second: INFO_SIZE,
    }
    .start(cpu, ctx, data, stack)
}

// Index lookups ask the functions in registration order. A function
// reporting the same handler as a previous one gets called too, but
// does not take a second position in the list.
fn enumerate(
    cpu: &mut Cpu,
    ctx: Context,
    [kind, index, ptr]: [u32; 3],
    mut cursor: usize,
    mut seen: Vec<u32>,
    search: &[u32],
) -> Option<u32> {
    let at = linear(cpu, ptr);
    while let Some(entry) = cpu.bus.win32.win16.icm.functions.get(cursor).cloned() {
        cursor += 1;
        if kind != 0 && upper(kind) != upper(entry.kind) {
            continue;
        }
        let mut data = vec![
            ENUMERATE,
            kind,
            index,
            ptr,
            cursor as u32,
            search.len() as u32,
        ];
        data.extend_from_slice(search);
        data.extend_from_slice(&seen);
        describe(cpu, ctx, entry, ptr, data, !search.is_empty())?;
        if count_info(cpu, at, &mut seen, index) {
            return Some(1);
        }
    }
    if seen.is_empty() {
        poke(cpu, at, &[0; INFO_SIZE as usize]);
        prepare(cpu, ptr);
        write_32(cpu, at + 4, u32::from_le_bytes(*b"vidc"));
    }
    super::vfw::builtin_index(cpu, kind, index - seen.len() as u32, at)
}

fn count_info(cpu: &Cpu, at: u32, seen: &mut Vec<u32>, index: u32) -> bool {
    // The returned keys are compared byte for byte, even though
    // opening a codec by its registration key ignores case.
    let handler = super::read_32(cpu, at + 8);
    if !seen.contains(&handler) {
        seen.push(handler);
    }
    seen.len() as u32 > index
}

pub fn open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [kind, handler, mode] = args[..] else {
        unreachable!()
    };
    let Some(entry) = function(cpu, kind, handler) else {
        return msvfw32::ic_open(cpu, args);
    };
    if entry.proc == 0 {
        return Some(0);
    }
    begin_open(cpu, Context::of(cpu), entry.proc, kind, handler, mode, &[])
}

fn begin_open(
    cpu: &mut Cpu,
    ctx: Context,
    proc: u32,
    kind: u32,
    handler: u32,
    mode: u32,
    search: &[u32],
) -> Option<u32> {
    let (first, stack) = scratch(cpu, &ctx, INFO_SIZE);
    prepare(cpu, first);
    let mut data = vec![BEFORE_OPEN, proc, kind, handler, mode];
    data.extend_from_slice(search);
    Call {
        proc,
        id: 0,
        message: ICM_GETINFO,
        first,
        second: INFO_SIZE,
    }
    .start(cpu, ctx, data, stack)
}

// ICLocate tries the requested handler, then biCompression, then
// enumerates the list. Each rejected query closes its own instance.
pub fn locate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [kind, handler, input, output, mode] = args[..] else {
        unreachable!()
    };
    let registered = cpu
        .bus
        .win32
        .win16
        .icm
        .functions
        .iter()
        .any(|entry| upper(entry.kind) == upper(kind) && entry.proc != 0);
    if !registered || !matches!(mode, 2 | 3) {
        let args = [kind, handler, linear(cpu, input), linear(cpu, output), mode];
        return msvfw32::ic_locate(cpu, &args);
    }
    next_codec(
        cpu,
        Context::of(cpu),
        &[kind, handler, input, output, mode, 0],
    )
}

fn next_codec(cpu: &mut Cpu, ctx: Context, search: &[u32]) -> Option<u32> {
    let [kind, requested, input, _, _, stage] = search[..] else {
        unreachable!()
    };
    let mut next = search.to_vec();
    next[5] += 1;
    match stage {
        0 => try_codec(cpu, ctx, requested, &next),
        1 => {
            let at = linear(cpu, input);
            let compression = if at == 0 {
                0
            } else {
                super::read_32(cpu, at + 16)
            };
            try_codec(cpu, ctx, compression, &next)
        }
        _ => {
            let (ptr, _) = scratch(cpu, &ctx, INFO_SIZE);
            let found = enumerate(cpu, ctx, [kind, stage - 2, ptr], 0, Vec::new(), &next)?;
            try_found(cpu, ctx, ptr, found, &next)
        }
    }
}

fn try_found(cpu: &mut Cpu, ctx: Context, ptr: u32, found: u32, search: &[u32]) -> Option<u32> {
    if found == 0 || search.is_empty() {
        return Some(found);
    }
    let handler = super::read_32(cpu, linear(cpu, ptr) + 8);
    try_codec(cpu, ctx, handler, search)
}

fn try_codec(cpu: &mut Cpu, ctx: Context, handler: u32, search: &[u32]) -> Option<u32> {
    let [kind, _, input, output, mode, _] = search[..] else {
        unreachable!()
    };
    if let Some(entry) = function(cpu, kind, handler) {
        if entry.proc != 0 {
            return begin_open(cpu, ctx, entry.proc, kind, handler, mode, search);
        }
    } else if let Some(handle) = msvfw32::ic_open(cpu, &[kind, handler, mode])
        && handle != 0
    {
        let args = [handle, 0x400B, linear(cpu, input), linear(cpu, output)];
        if msvfw32::ic_send_message(cpu, &args) == Some(0) {
            return Some(handle);
        }
        msvfw32::ic_close_handle(cpu, handle);
    }
    next_codec(cpu, ctx, search)
}

/// Whether the module `handle` is MSVIDEO with codecs open, which go with
/// it.
pub fn closes_with(cpu: &Cpu, handle: u16) -> bool {
    !cpu.bus.win32.win16.icm.open.is_empty()
        && super::module_index(cpu, handle).is_some_and(|index| {
            let m = &cpu.bus.win32.win16.modules[index];
            m.builtin.is_some() && m.name == "MSVIDEO"
        })
}

/// The last FreeLibrary closes outstanding instances in open order: the
/// next one is, then the modules `going` go on (`freed::next_module`).
/// Some once none is left.
pub fn close_next(cpu: &mut Cpu, going: &[u16], ctx: Context) -> Option<()> {
    let entries = &mut cpu.bus.win32.win16.icm.open;
    if entries.is_empty() {
        return Some(());
    }
    let [handle, proc, id] = entries.remove(0);
    let stack = thunk::stack16_for(cpu, &ctx);
    let mut data = vec![FREED, handle];
    data.extend(going.iter().map(|&module| module as u32));
    Call {
        proc,
        id,
        message: DRV_CLOSE,
        first: 0,
        second: 0,
    }
    .start(cpu, ctx, data, stack);
    None
}

pub fn close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0];
    end_open(cpu, Context::of(cpu), handle, vec![CLOSE, handle])
}

fn end_open(cpu: &mut Cpu, ctx: Context, handle: u32, data: Vec<u32>) -> Option<u32> {
    let entries = &mut cpu.bus.win32.win16.icm.open;
    let Some(index) = entries.iter().position(|entry| entry[0] == handle) else {
        return Some(msvfw32::ic_close_handle(cpu, handle));
    };
    let [_, proc, id] = entries.remove(index);
    let stack = thunk::stack16_for(cpu, &ctx);
    Call {
        proc,
        id,
        message: DRV_CLOSE,
        first: 0,
        second: 0,
    }
    .start(cpu, ctx, data, stack)
}

/// _ICDecompress sends ICDECOMPRESS with the caller's original far
/// pointers, unlike the built-in decoder's flat copy.
pub fn decompress(cpu: &mut Cpu, handle: u32, fields: [u32; 6]) -> Option<Option<u32>> {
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

pub fn get_info(cpu: &mut Cpu, handle: u32, ptr: u32, size: u32) -> Option<Option<u32>> {
    if !cpu.bus.win32.win16.icm.open.iter().any(|e| e[0] == handle) {
        return None;
    }
    prepare(cpu, ptr);
    send(cpu, handle, ICM_GETINFO, ptr, size)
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
        [INFO] => 1,
        [ENUMERATE, kind, index, ptr, cursor, len, ref rest @ ..] => {
            let (search, seen) = rest.split_at_checked(len as usize)?;
            let mut seen = seen.to_vec();
            let found = if count_info(cpu, linear(cpu, ptr), &mut seen, index) {
                1
            } else {
                enumerate(cpu, *ctx, [kind, index, ptr], cursor as usize, seen, search)?
            };
            try_found(cpu, *ctx, ptr, found, search)?
        }
        [UNLOAD, module, handle] => {
            msvfw32::ic_close_handle(cpu, handle);
            super::module::release(cpu, module as u16);
            1
        }
        [FREED, handle, ref going @ ..] => {
            msvfw32::ic_close_handle(cpu, handle);
            let going: Vec<u16> = going.iter().map(|&module| module as u16).collect();
            super::freed::next_module(cpu, &going, *ctx)?
        }
        [BEFORE_OPEN, proc, kind, handler, mode, ref search @ ..] => {
            let (second, stack) = scratch(cpu, ctx, OPEN_SIZE);
            let at = linear(cpu, second);
            write_32(cpu, at + 4, lower(kind));
            write_32(cpu, at + 8, lower(handler));
            // The 98 SE version field spans the two adjacent words
            // from the original FourCCs, before case conversion.
            write_32(cpu, at + 12, (kind << 16) | (handler >> 16));
            write_32(cpu, at + 16, mode);
            let mut data = vec![OPEN, proc];
            data.extend_from_slice(search);
            return Call {
                proc,
                id: 0,
                message: DRV_OPEN,
                first: 0,
                second,
            }
            .start(cpu, *ctx, data, stack);
        }
        [OPEN, proc, ref search @ ..] if value != 0 => {
            let handle = msvfw32::open(cpu, 0);
            cpu.bus.win32.win16.icm.open.push([handle, proc, value]);
            if !search.is_empty() {
                let stack = thunk::stack16_for(cpu, ctx);
                let mut data = vec![QUERY, handle];
                data.extend_from_slice(search);
                return Call {
                    proc,
                    id: value,
                    message: 0x400B,
                    first: search[2],
                    second: search[3],
                }
                .start(cpu, *ctx, data, stack);
            }
            handle
        }
        [OPEN, _, ref search @ ..] if !search.is_empty() => next_codec(cpu, *ctx, search)?,
        [QUERY, handle, ref search @ ..] => {
            if value == 0 {
                handle
            } else {
                let mut data = vec![CLOSE, handle];
                data.extend_from_slice(search);
                end_open(cpu, *ctx, handle, data)?
            }
        }
        [CLOSE, handle, ref search @ ..] => {
            msvfw32::ic_close_handle(cpu, handle);
            if search.is_empty() {
                0
            } else {
                next_codec(cpu, *ctx, search)?
            }
        }
        [SEND] => value,
        _ => 0,
    };
    ctx.gpr[thunk::EDX] = (ctx.gpr[thunk::EDX] & 0xFFFF_0000) | (result >> 16);
    Some(result & 0xFFFF)
}
