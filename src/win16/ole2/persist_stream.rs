//! COM persistence calls used by Win16 OLE streams.

use super::object::{E_INVALIDARG, E_OUTOFMEMORY, output_address, write_output};
use super::{alloc, call_method, cdecl_words, dx_ax, free, method_address};
use crate::cpu::Cpu;
use crate::dpmi::Context;
use crate::win16::{kernel, thunk};

const GET_CLASS_ID: u32 = 3;
const WRITE: u32 = 4;
const SAVE: u32 = 6;
const CLASS_READY: u32 = 0;
const CLASS_WRITTEN: u32 = 1;
const OBJECT_SAVED: u32 = 2;
const BUFFER_WRITTEN: u32 = 3;

pub(in crate::win16) fn write_class(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[stream, class] = args else {
        unreachable!()
    };
    if output_address(cpu, class, 16).is_none() || method_address(cpu, stream, WRITE) == 0 {
        return Some(E_INVALIDARG);
    }
    call_method(cpu, stream, WRITE, &[class, 16, 0], "lll", None)
}

pub(in crate::win16) fn save(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[object, stream] = args else {
        unreachable!()
    };
    if method_address(cpu, object, SAVE) == 0 || method_address(cpu, stream, WRITE) == 0 {
        return Some(E_INVALIDARG);
    }
    let resume = Context::of(cpu);
    let (ss, sp) = thunk::stack16_for(cpu, &resume);
    // A GUID above eight argument words and a far return.
    let Some(frame) = sp.checked_sub(36) else {
        return Some(E_OUTOFMEMORY);
    };
    let base = u32::from(ss) << 16;
    let scratch = base | u32::from(frame + 20);
    if kernel::bad_range(cpu, base | u32::from(frame), 36) || !write_output(cpu, scratch, &[0; 16])
    {
        return Some(E_OUTOFMEMORY);
    }
    Save {
        object,
        stream,
        scratch,
    }
    .call(cpu, resume, object, GET_CLASS_ID, &[scratch], CLASS_READY)
}

struct Save {
    object: u32,
    stream: u32,
    scratch: u32,
}

impl Save {
    fn call(
        &self,
        cpu: &mut Cpu,
        resume: Context,
        this: u32,
        slot: u32,
        args: &[u32],
        stage: u32,
    ) -> Option<u32> {
        let target = method_address(cpu, this, slot);
        let target = if stage == OBJECT_SAVED {
            super::moniker::save_entry(cpu, this, target)
        } else {
            target
        };
        if target == 0 {
            return Some(E_INVALIDARG);
        }
        let words = cdecl_words(this, args, "lll");
        let stack = ((self.scratch >> 16) as u16, self.scratch as u16);
        thunk::call16_at(
            cpu,
            target,
            &words,
            0,
            resume,
            thunk::THEN_OLE_PERSIST_STREAM,
            vec![stage, self.object, self.stream, self.scratch],
            stack,
        );
        None
    }
}

pub(in crate::win16) fn then_persist(
    cpu: &mut Cpu,
    value: u32,
    data: &[u32],
    resume: &mut Context,
) -> Option<u32> {
    let [stage, object, stream, scratch] = data[..] else {
        unreachable!()
    };
    if stage == BUFFER_WRITTEN {
        free(cpu, scratch);
        return dx_ax(resume, value);
    }
    if (value as i32) < 0 {
        return dx_ax(resume, value);
    }
    let save = Save {
        object,
        stream,
        scratch,
    };
    let result = match stage {
        CLASS_READY => save.call(
            cpu,
            *resume,
            stream,
            WRITE,
            &[scratch, 16, 0],
            CLASS_WRITTEN,
        ),
        CLASS_WRITTEN => save.call(cpu, *resume, object, SAVE, &[stream, 1], OBJECT_SAVED),
        _ => Some(value),
    };
    result.and_then(|status| dx_ax(resume, status))
}

/// Give a built-in moniker's serialized bytes to the caller's IStream.
pub(super) fn write_bytes(cpu: &mut Cpu, stream: u32, bytes: &[u8]) -> Option<u32> {
    let target = method_address(cpu, stream, WRITE);
    if target == 0 {
        return Some(E_INVALIDARG);
    }
    let Ok(count) = u32::try_from(bytes.len()) else {
        return Some(E_OUTOFMEMORY);
    };
    let scratch = alloc(cpu, count);
    if scratch == 0 {
        return Some(E_OUTOFMEMORY);
    }
    if !write_output(cpu, scratch, bytes) {
        free(cpu, scratch);
        return Some(E_OUTOFMEMORY);
    }
    let resume = Context::of(cpu);
    let words = cdecl_words(stream, &[scratch, count, 0], "lll");
    thunk::call16(
        cpu,
        target,
        &words,
        0,
        resume,
        thunk::THEN_OLE_PERSIST_STREAM,
        vec![BUFFER_WRITTEN, 0, stream, scratch],
    );
    None
}
