//! The standard handles of a DOS program that a Windows program starts:
//! handles 0 to 2 of its PSP.
//!
//! On Windows 98 SE (cases h1 to h9, ha and hb of
//! fixtures/probe-dos-starts-windows) these are STARTUPINFO's with
//! STARTF_USESTDHANDLES, whether CreateProcessA has handles inherited or
//! not and whether they can be, and else those of the console program that
//! started it. Files and pipes go to the programs of a batch file, too,
//! DOS's and Windows'.
//!
//! A pipe is a device of DOS's (`CharDevice::Pipe`) that stands for the
//! pipe's object (`State::pipes`). A read waits until there is something or
//! no writer is left, and then fails with access denied, as on Windows 98 SE
//! (cases p3 and p4 of fixtures/probe-dos-starts-windows). What a DOS
//! program writes goes into the pipe whatever its size, which is our choice:
//! how Windows 98 has a DOS program wait for a reader isn't known. The
//! reader finds the pipe's end when the DOS programs have ended. On Windows
//! 98 SE ReadFile didn't come back then, though the DOS box had gone, in a
//! run of case p1 whose log isn't kept.

use crate::cpu::Cpu;
use crate::disk::CharDevice;
use crate::dos_files;
use crate::win32::object::Kind;

use super::Session;

/// The entries in DOS's file table for the standard handles `std` of a DOS
/// program that is about to start: none for the console, which is what
/// DOS gives it. Each has a reference of its own, as the caller can close
/// its handles before the program starts.
pub(super) fn entries(cpu: &mut Cpu, std: [Option<u32>; 3]) -> Vec<Option<u16>> {
    let mut entries: Vec<Option<u16>> = Vec::new();
    for (at, object) in std.into_iter().enumerate() {
        // Two handles of one pipe are one entry.
        let same = object.and_then(|id| std[..at].iter().position(|&o| o == Some(id)));
        let entry = match same {
            Some(first) => entries[first].inspect(|&sft| {
                cpu.bus.disk.add_ref(sft);
            }),
            None => object.and_then(|id| entry(cpu, id)),
        };
        entries.push(entry);
    }
    entries
}

fn entry(cpu: &mut Cpu, object: u32) -> Option<u16> {
    let psp = cpu.bus.win32.psp;
    let sft = match cpu.bus.win32.objects.get(object)?.kind {
        Kind::File { sft, .. } => sft,
        Kind::Dos { handle } => {
            crate::win32::dos(cpu, |cpu| dos_files::sft_of(&mut cpu.bus, psp, handle))?
        }
        Kind::PipeRead { .. } | Kind::PipeWrite { .. } => {
            let sft = cpu.bus.disk.open_pipe(psp).ok()?;
            // A pipe that had the entry before has gone from it.
            let_go(cpu, |at, _| at != sft);
            cpu.bus.win32.objects.hold(object);
            cpu.bus.win32.dosvm.pipes.push((sft, object));
            return Some(sft);
        }
        _ => return None,
    };
    // A process's table of handles has a byte for each, and FFh is none.
    if cpu.bus.disk.handle_device(sft) == Some(CharDevice::Con) || sft >= 0xFF {
        return None;
    }
    cpu.bus.disk.add_ref(sft).then_some(sft)
}

/// The process `psp`, just loaded, gets the entries `std` as its handles.
pub(super) fn give(cpu: &mut Cpu, psp: u16, std: Vec<Option<u16>>) {
    for (handle, sft) in std.into_iter().enumerate() {
        if let Some(sft) = sft {
            dos_files::replace(&mut cpu.bus, psp, handle as u16, sft);
        }
    }
}

/// The DOS program of `session` has ended or never starts: the entries that
/// it didn't get are closed, and the pipes that no DOS program has any more
/// let go of, so that a Windows program that reads one finds its end.
pub(super) fn drop_unused(cpu: &mut Cpu, session: &Session) {
    for &sft in session.std.iter().flatten() {
        cpu.bus.disk.close_file(sft);
    }
    drop_closed(cpu);
}

/// Let go of the pipes that no DOS program has open any more.
pub(super) fn drop_closed(cpu: &mut Cpu) {
    let_go(cpu, |sft, device| device(sft) == Some(CharDevice::Pipe));
}

/// Let go of the pipes for whose entry `keep` is false.
fn let_go(cpu: &mut Cpu, keep: impl Fn(u16, &dyn Fn(u16) -> Option<CharDevice>) -> bool) {
    let pipes = std::mem::take(&mut *cpu.bus.win32.dosvm.pipes);
    for (sft, object) in pipes {
        let disk = &cpu.bus.disk;
        if keep(sft, &|sft| disk.handle_device(sft)) {
            cpu.bus.win32.dosvm.pipes.push((sft, object));
        } else {
            cpu.bus.win32.objects.release(object);
        }
    }
}

/// The object of the pipe at `sft` in DOS's file table.
pub(super) fn pipe(cpu: &Cpu, sft: u16) -> Option<u32> {
    let mut pipes = cpu.bus.win32.dosvm.pipes.iter();
    pipes.find(|&&(at, _)| at == sft).map(|&(_, object)| object)
}

/// Up to `count` bytes of the pipe at `sft`, and none at its end; None
/// while it is empty and a writer is left.
pub(crate) fn read(cpu: &mut Cpu, sft: u16, count: usize) -> Option<Vec<u8>> {
    let object = pipe(cpu, sft).and_then(|id| cpu.bus.win32.objects.get_mut(id));
    let Some(Kind::PipeRead {
        writer, data, head, ..
    }) = object.map(|object| &mut object.kind)
    else {
        return Some(Vec::new());
    };
    let there = &data[*head as usize..];
    if there.is_empty() && writer.is_some() && count != 0 {
        return None;
    }
    let taken = there[..count.min(there.len())].to_vec();
    *head += taken.len() as u32;
    if *head as usize == data.len() {
        data.clear();
        *head = 0;
    }
    Some(taken)
}

/// AX=4400h's word for the pipe at `sft`, as on Windows 98 SE for a
/// program's handles 0 and 1 (cases p1 and p3). Handle 2 had 80A0h there.
pub(crate) fn device_word(cpu: &Cpu, sft: u16) -> u16 {
    let object = pipe(cpu, sft).and_then(|id| cpu.bus.win32.objects.get(id));
    match object.map(|object| &object.kind) {
        Some(Kind::PipeRead { .. }) => 0x80A1,
        _ => 0x80E2,
    }
}

/// Whether a read of the pipe at `sft` wouldn't wait.
pub(crate) fn ready(cpu: &mut Cpu, sft: u16) -> bool {
    let object = pipe(cpu, sft).and_then(|id| cpu.bus.win32.objects.get(id));
    match object.map(|object| &object.kind) {
        Some(Kind::PipeRead {
            writer, data, head, ..
        }) => data.len() > *head as usize || writer.is_none(),
        _ => true,
    }
}

/// Whether the pipe at `sft` is at its end: empty, with no writer left.
pub(crate) fn ended(cpu: &Cpu, sft: u16) -> bool {
    let object = pipe(cpu, sft).and_then(|id| cpu.bus.win32.objects.get(id));
    matches!(
        object.map(|object| &object.kind),
        Some(Kind::PipeRead { writer: None, data, head, .. }) if data.len() <= *head as usize
    )
}

/// `bytes` go into the pipe at `sft`; nowhere once its reader has gone.
pub(crate) fn write(cpu: &mut Cpu, sft: u16, bytes: &[u8]) {
    let objects = &mut cpu.bus.win32.objects;
    let mut pipes = cpu.bus.win32.dosvm.pipes.iter();
    let id = pipes.find(|&&(at, _)| at == sft).map(|&(_, object)| object);
    let reader = match id.and_then(|id| objects.get(id)).map(|object| &object.kind) {
        Some(&Kind::PipeWrite { reader, .. }) => reader,
        _ => None,
    };
    let reader = reader.and_then(|id| objects.get_mut(id));
    if let Some(Kind::PipeRead { data, .. }) = reader.map(|object| &mut object.kind) {
        data.extend_from_slice(bytes);
    }
}
