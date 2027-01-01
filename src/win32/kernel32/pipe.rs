//! Synchronous anonymous byte pipes on Windows 98 SE. See
//! fixtures/probe-win98-pipe and fixtures/probe-kernel32-win98.

use super::{
    ERROR_ACCESS_DENIED, ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, FALSE, TRUE, file,
    set_error,
};
use crate::cpu::Cpu;
use crate::win32::object::{self, Kind, Objects};
use crate::win32::process;

const ERROR_BROKEN_PIPE: u32 = 109;

pub(in crate::win32) fn is_pipe(objects: &Objects, id: u32) -> bool {
    matches!(
        objects.get(id).map(|o| &o.kind),
        Some(Kind::PipeRead { .. } | Kind::PipeWrite { .. })
    )
}

pub(super) fn endpoint(cpu: &mut Cpu, handle: u32) -> Option<u32> {
    let id = object::resolve(cpu, handle)?;
    is_pipe(object::objects(cpu), id).then_some(id)
}

pub(super) fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[read, write, attributes, size] = args else {
        unreachable!()
    };
    let inherit = attributes != 0 && cpu.bus.guest_read_32(attributes.wrapping_add(8)) != 0;
    if cpu.bus.guest_faulted()
        || !cpu.bus.guest_probe(read, 4, true)
        || !cpu.bus.guest_probe(write, 4, true)
    {
        return None;
    }
    let objects = object::objects(cpu);
    let r = objects.add(
        Kind::PipeRead {
            writer: None,
            capacity: if size == 0 { 4096 } else { size },
            data: Vec::new(),
            head: 0,
        },
        None,
    );
    let w = objects.add(
        Kind::PipeWrite {
            reader: Some(r),
            pending: Vec::new(),
        },
        None,
    );
    if let Kind::PipeRead { writer, .. } = &mut objects.get_mut(r)?.kind {
        *writer = Some(w);
    }
    for (at, id) in [(read, r), (write, w)] {
        let handle = object::new_handle(cpu, id);
        if !inherit {
            process(cpu).handles.exclude_from_inheritance(handle);
        }
        cpu.bus.guest_write_32(at, handle);
    }
    Some(TRUE)
}

pub(super) fn peek(cpu: &mut Cpu, id: u32, args: &[u32]) -> Option<u32> {
    let &[_, buffer, n, read, available, left] = args else {
        unreachable!()
    };
    let Kind::PipeRead { data, head, .. } = &object::objects(cpu).get(id)?.kind else {
        set_error(cpu, ERROR_ACCESS_DENIED);
        return Some(FALSE);
    };
    let bytes = &data[*head as usize..];
    let total = bytes.len() as u32;
    let count = if buffer == 0 { 0 } else { n.min(total) };
    if count != 0 {
        let copy = bytes[..count as usize].to_vec();
        cpu.bus.guest_write_bytes(buffer, &copy);
    }
    for (at, value) in [(read, count), (available, total), (left, 0)] {
        if at != 0 {
            cpu.bus.guest_write_32(at, value);
        }
    }
    Some(TRUE)
}

// Sleep the calling guest thread only. As for console reads, retry the
// trap when the scheduler wakes it, giving the peer time to make progress.
fn wait(cpu: &mut Cpu) -> Option<Result<u32, u32>> {
    let deadline = cpu.bus.clock.now_micros() + 1000;
    file::retry_at(cpu, Some(deadline));
    None
}

fn read(cpu: &mut Cpu, id: u32, buffer: u32, n: u32) -> Option<Result<u32, u32>> {
    let Kind::PipeRead {
        writer, data, head, ..
    } = &object::objects(cpu).get(id)?.kind
    else {
        return Some(Err(ERROR_ACCESS_DENIED));
    };
    let bytes = &data[*head as usize..];
    if bytes.is_empty() && n != 0 {
        return if writer.is_none() {
            Some(Err(ERROR_BROKEN_PIPE))
        } else {
            wait(cpu)
        };
    }
    let count = bytes.len().min(n as usize);
    let copy = bytes[..count].to_vec();
    if !cpu.bus.guest_probe(buffer, count, true) {
        return None;
    }
    cpu.bus.guest_write_bytes(buffer, &copy);
    if let Kind::PipeRead { head, data, .. } = &mut object::objects(cpu).get_mut(id)?.kind {
        *head += count as u32;
        if *head as usize == data.len() {
            data.clear();
            *head = 0;
        }
    }
    Some(Ok(count as u32))
}

fn write(cpu: &mut Cpu, id: u32, buffer: u32, n: u32) -> Option<Result<u32, u32>> {
    let tid = process(cpu).current_thread()?.id;
    let objects = object::objects(cpu);
    let Kind::PipeWrite { reader, pending } = &mut objects.get_mut(id)?.kind else {
        unreachable!()
    };
    if n == 0 {
        return Some(Ok(0));
    }
    let sent = pending.iter().find(|p| p.0 == tid).map_or(0, |p| p.1);
    let Some(reader) = *reader else {
        // A writer that already filled the buffer gets a successful
        // short write if the last reader closes before the next chunk.
        pending.retain(|p| p.0 != tid);
        return Some(if sent == 0 {
            Err(ERROR_BROKEN_PIPE)
        } else {
            Ok(sent)
        });
    };
    let Kind::PipeRead {
        capacity,
        data,
        head,
        ..
    } = &objects.get(reader)?.kind
    else {
        unreachable!()
    };
    // A DOS program puts all that it writes there (dosvm/standard.rs).
    let space = capacity.saturating_sub(data.len() as u32 - *head);
    let count = space.min(n.saturating_sub(sent)).min(file::CHUNK);
    if count == 0 {
        return wait(cpu);
    }
    let at = buffer.wrapping_add(sent);
    // Windows accepts address zero as a source and transfers a byte.
    // Model the system's read with the guest's identity-mapped low
    // memory, never a host pointer. Probe the rest normally.
    let low = if buffer == 0 {
        count.min(0x10_0000u32.saturating_sub(at))
    } else {
        0
    };
    let rest = at.wrapping_add(low);
    if low < count && !cpu.bus.guest_probe(rest, (count - low) as usize, false) {
        return None;
    }
    let mut copy = vec![0; count as usize];
    if low != 0 {
        cpu.bus.read_into(at as usize, &mut copy[..low as usize]);
    }
    if low < count {
        cpu.bus.guest_read_bytes(rest, &mut copy[low as usize..]);
    }
    let objects = object::objects(cpu);
    if let Kind::PipeRead { data, head, .. } = &mut objects.get_mut(reader)?.kind {
        if *head != 0 && *head as usize >= data.len() / 2 {
            data.drain(..*head as usize);
            *head = 0;
        }
        data.extend_from_slice(&copy);
    }
    if let Kind::PipeWrite { pending, .. } = &mut objects.get_mut(id)?.kind {
        pending.retain(|p| p.0 != tid);
        if sent + count < n {
            pending.push((tid, sent + count));
            return wait(cpu);
        }
    }
    Some(Ok(n))
}

pub(super) enum Operation {
    Read,
    Write,
    Console,
}

pub(super) fn transfer(cpu: &mut Cpu, id: u32, args: &[u32], op: Operation) -> Option<u32> {
    let &[_, buffer, n, done, overlapped] = args else {
        unreachable!()
    };
    if done != 0 && !cpu.bus.guest_probe(done, 4, true) {
        return None;
    }
    let writer = matches!(object::objects(cpu).get(id)?.kind, Kind::PipeWrite { .. });
    let result = match op {
        Operation::Read if writer => Err(ERROR_ACCESS_DENIED),
        Operation::Write | Operation::Console if !writer => Err(ERROR_ACCESS_DENIED),
        Operation::Console => Err(ERROR_INVALID_HANDLE),
        _ if overlapped != 0 => Err(ERROR_INVALID_PARAMETER),
        Operation::Read => read(cpu, id, buffer, n)?,
        Operation::Write => write(cpu, id, buffer, n)?,
    };
    if done != 0 {
        cpu.bus.guest_write_32(done, result.unwrap_or(0));
    }
    if let Err(error) = result {
        set_error(cpu, error);
        return Some(FALSE);
    }
    Some(TRUE)
}
