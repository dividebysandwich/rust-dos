//! LZExpand: reading files that COMPRESS.EXE packed (SZDD, its 'A'
//! method), as setup programs of Windows 3.1's and 95's time do with
//! files named like SETUP.EX_. Windows 95's KERNEL32 has these
//! functions, and LZ32.DLL exports the same ones.
//!
//! A handle LZInit gives is 400h and up, one of 16 a process may have;
//! other handles are the files' own, which LZRead, LZSeek and LZClose
//! pass on to _lread, _llseek and _lclose. The file is expanded whole
//! when LZInit opens it, and reads come from the expanded bytes. The
//! format and the expansion follow Wine's lzexpand.c (LGPL 2.1 or
//! later):
//!
//! Copyright 1996 Marcus Meissner

use super::{ERROR_CALL_NOT_IMPLEMENTED, file, set_error, string_at};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::process;

/// LZERROR_*: what the functions return when they fail.
const LZERROR_BADINHANDLE: i32 = -1;
const LZERROR_BADOUTHANDLE: i32 = -2;
const LZERROR_READ: i32 = -3;
const LZERROR_WRITE: i32 = -4;
const LZERROR_GLOBALLOC: i32 = -5;
const LZERROR_BADVALUE: i32 = -7;
const LZERROR_UNKNOWNALG: i32 = -8;

const HFILE_ERROR: u32 = 0xFFFF_FFFF;
/// OpenFile's styles: OF_READ is 0, and the sharing modes are 70h.
const OF_SHARE_MASK: u32 = 0x70;
/// OFSTRUCT's size; its error code is at 2, its path at 8.
const OFSTRUCT: usize = 136;

/// The first LZ handle, and how many a process may have.
const FIRST_HANDLE: u32 = 0x400;
const MAX_FILES: u32 = 16;

/// What starts a compressed file, then the method ('A'), the last
/// character of its name, and the expanded size.
const MAGIC: [u8; 8] = [b'S', b'Z', b'D', b'D', 0x88, 0xF0, 0x27, 0x33];
const HEADER: usize = 14;

/// A compressed file LZInit opened.
#[derive(Clone, Debug, Default)]
pub struct LzFile {
    /// Its handle's place: the handle is FIRST_HANDLE + slot.
    pub slot: u32,
    /// The file's own handle, which LZClose closes.
    pub file: u32,
    /// The expanded size the header gives, and the place reads go on
    /// from.
    pub length: u32,
    pub wanted: u32,
    /// The expanded bytes.
    pub data: Vec<u8>,
    // A legacy state has the expanded bytes but no token boundaries
    // or decoder cursor. An already-open truncated file from such a
    // state uses its original short-read behavior until reopened.
    truncated: Since<TRUNCATED_SAVED, Option<TruncatedRead>>,
}

pub(crate) const TRUNCATED_SAVED: u16 = 257;

/// A read can fail after Windows has delivered part of the output.
pub(crate) struct ReadPlan {
    pub bytes: Vec<u8>,
    pub result: i32,
    end: u32,
    progress: ReadProgress,
}

#[derive(Clone, Debug, Default)]
struct TruncatedRead {
    /// Output spans produced atomically by references. Other bytes are
    /// individual literal tokens. A complete stream needs no spans.
    references: Vec<(u32, u32)>,
    progress: ReadProgress,
}

#[derive(Clone, Copy, Debug, Default)]
struct ReadProgress {
    saved: Option<OutputWindow>,
    restart_before: u32,
}

#[derive(Clone, Copy, Debug, Default)]
struct OutputWindow {
    start: u32,
    end: u32,
}

impl LzFile {
    pub(crate) fn open(slot: u32, file: u32, length: u32, packed: &[u8]) -> Self {
        let data = expand(packed);
        let truncated = (data.len() < length as usize).then(|| {
            let mut truncated = TruncatedRead::default();
            let mut end = 0;
            for token in tokens(packed) {
                match token {
                    Token::Literal(_) => end += 1,
                    Token::Reference { count, .. } => {
                        let start = end;
                        end += count as u32;
                        truncated.references.push((start, end));
                    }
                }
            }
            truncated
        });
        Self {
            slot,
            file,
            length,
            wanted: 0,
            data,
            truncated: Since(truncated),
        }
    }

    pub(crate) fn plan_read(&self, count: u32, call_limit: u32) -> ReadPlan {
        let mut end = self.wanted;
        let mut progress = ReadProgress::default();
        let requested_end = end.saturating_add(count).min(self.length);
        let available = self.data.len().min(self.length as usize) as u32;
        let mut failed = false;
        if let Some(truncated) = self.truncated.as_ref() {
            progress = truncated.progress;
            // A zero-byte call before EOF can start the decoder without
            // decoding its first token. The next read extends that
            // empty output window (the LZ edge probe exercises this).
            if count == 0
                && end < self.length
                && (end < progress.restart_before
                    || (progress.restart_before == 0 && progress.saved.is_none()))
            {
                progress = ReadProgress {
                    saved: Some(OutputWindow::default()),
                    restart_before: 0,
                };
            }
            while end < requested_end {
                let call_end = end.saturating_add(call_limit).min(requested_end);
                if !truncated.read(&mut progress, &mut end, call_end, self.length, available) {
                    failed = true;
                    break;
                }
            }
        } else if end < requested_end {
            let copied_end = requested_end.min(available);
            failed = copied_end <= end;
            end = end.max(copied_end);
        }
        let from = self.wanted.min(available) as usize;
        let bytes = self.data[from..end.min(available) as usize].to_vec();
        let result = if failed { LZERROR_READ } else { bytes.len() as i32 };
        ReadPlan {
            bytes,
            result,
            end,
            progress,
        }
    }

    pub(crate) fn finish_read(&mut self, plan: &ReadPlan) {
        self.wanted = plan.end;
        if let Some(truncated) = self.truncated.as_mut() {
            truncated.progress = plan.progress;
        }
    }
}

impl TruncatedRead {
    /// Model the partial writes observed on Windows 98 SE
    /// (fixtures/probe-lzread-end). Earlier output can reach the
    /// caller before the next decode reports missing input.
    fn read(
        &self,
        progress: &mut ReadProgress,
        cursor: &mut u32,
        end: u32,
        length: u32,
        available: u32,
    ) -> bool {
        const WINDOW: u32 = 1024;
        const LOOK_BEHIND: u32 = 16;

        let mut window = progress.saved;
        if *cursor < progress.restart_before {
            window = None;
        } else if window.is_none() && progress.restart_before != 0 {
            return false;
        }
        while *cursor < end {
            if let Some(current) = window
                && (current.start..current.end).contains(cursor)
            {
                *cursor = current.end.min(end);
                continue;
            }

            let decoded = window.map_or(0, |current| current.end);
            let target = window.map_or_else(
                || cursor.saturating_sub(LOOK_BEHIND),
                |current| current.end.saturating_add(WINDOW - LOOK_BEHIND),
            );
            let target = target.min(end).min(length - 1);
            let reference = self.references.partition_point(|&(_, end)| end <= target);
            let produced = match self.references.get(reference) {
                Some(&(start, end)) if start <= target => end,
                _ => target + 1,
            };
            let produced = decoded.max(produced.min(available));
            let rolled = produced.saturating_sub(decoded).saturating_sub(1) / WINDOW * WINDOW;
            let start = decoded + rolled;
            if produced < target || produced == decoded || start > *cursor {
                progress.restart_before = start;
                return false;
            }
            window = Some(OutputWindow { start, end: produced });
        }
        progress.saved = window;
        progress.restart_before = window.map_or(0, |current| current.start);
        true
    }
}

enum Token {
    Literal(u8),
    Reference { start: usize, count: usize },
}

fn tokens(packed: &[u8]) -> impl Iterator<Item = Token> + '_ {
    let mut input = packed.iter().copied();
    let mut flags = 1u16;
    std::iter::from_fn(move || {
        if flags == 1 {
            flags = u16::from(input.next()?) | 0x100;
        }
        let literal = flags & 1 != 0;
        flags >>= 1;
        if literal {
            Some(Token::Literal(input.next()?))
        } else {
            let first = usize::from(input.next()?);
            let second = usize::from(input.next()?);
            Some(Token::Reference {
                start: first | ((second & 0xf0) << 4),
                count: (second & 0xf) + 3,
            })
        }
    })
}

/// Expand the compressed bytes after the header: a flag byte says of
/// each of the next eight items whether it is a byte (1) or a reference
/// (0) to up to 18 bytes of the 4 KB window, which starts as spaces with
/// its pointer 16 bytes before its end.
pub fn expand(packed: &[u8]) -> Vec<u8> {
    let mut window = [b' '; 0x1000];
    let mut at = 0xFF0usize;
    let mut out = Vec::with_capacity(packed.len() * 2);
    for token in tokens(packed) {
        match token {
            Token::Literal(byte) => {
                out.push(byte);
                window[at] = byte;
                at = (at + 1) & 0xFFF;
            }
            Token::Reference { start, count } => {
                for offset in 0..count {
                    let byte = window[(start + offset) & 0xFFF];
                    out.push(byte);
                    window[at] = byte;
                    at = (at + 1) & 0xFFF;
                }
            }
        }
    }
    out
}

/// The header of a compressed file: its method, the last character of
/// its name and its expanded size; None when `bytes` don't start with
/// one.
pub fn header(bytes: &[u8]) -> Option<(u8, u8, u32)> {
    if bytes.len() < HEADER || bytes[..8] != MAGIC {
        return None;
    }
    let size = u32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]);
    Some((bytes[8], bytes[9], size))
}

/// The LZ file of the handle `handle` in the running process.
fn lz_file(cpu: &mut Cpu, handle: u32) -> Option<&mut LzFile> {
    let slot = handle.checked_sub(FIRST_HANDLE)?;
    process(cpu).lz_files.iter_mut().find(|f| f.slot == slot)
}

/// The whole of the file `handle`, from its start.
fn read_all(cpu: &mut Cpu, handle: u32) -> Result<Vec<u8>, u32> {
    super::seek_file(cpu, handle, 0, 0)?;
    let mut bytes = Vec::new();
    loop {
        let chunk = super::read_file(cpu, handle, 0x8000)?;
        if chunk.is_empty() {
            break;
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// LZInit(file): an LZ handle for a compressed file; the file's own
/// handle, its pointer back at its start, for one that isn't.
fn lz_init_handle(cpu: &mut Cpu, file: u32) -> i32 {
    // The header first: a file that isn't compressed isn't read whole.
    let head = super::seek_file(cpu, file, 0, 0)
        .and_then(|_| super::read_file(cpu, file, HEADER as u32));
    let Ok(head) = head else {
        return LZERROR_BADINHANDLE;
    };
    let Some((method, _, length)) = header(&head) else {
        let _ = super::seek_file(cpu, file, 0, 0);
        return file as i32;
    };
    if method != b'A' {
        let _ = super::seek_file(cpu, file, 0, 0);
        return LZERROR_UNKNOWNALG;
    }
    let Ok(bytes) = read_all(cpu, file) else {
        return LZERROR_BADINHANDLE;
    };
    let files = &mut process(cpu).lz_files;
    let Some(slot) = (0..MAX_FILES).find(|s| files.iter().all(|f| f.slot != *s)) else {
        return LZERROR_GLOBALLOC;
    };
    files.push(LzFile::open(slot, file, length, &bytes[HEADER..]));
    (FIRST_HANDLE + slot) as i32
}

pub(in crate::win32) fn lz_init(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(lz_init_handle(cpu, args[0]) as u32)
}

/// LZStart(): 1. LZDone(): nothing to do.
pub(in crate::win32) fn lz_start(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}

pub(in crate::win32) fn lz_done(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// LZRead(handle, buffer, count): the count read, including zero at
/// the end of the expanded file, as on Windows 98 SE.
pub(in crate::win32) fn lz_read(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, buffer, count] = args else {
        unreachable!()
    };
    let Some(f) = lz_file(cpu, handle) else {
        return file::lread(cpu, args);
    };
    let signed = count as i32;
    let (count, call_limit) = if signed < 0 {
        let narrowed = count as i16;
        if narrowed < 0 {
            return Some(LZERROR_BADVALUE as u32);
        }
        (narrowed as u32, u32::MAX)
    } else {
        // The large and boundary cases of the native probe show which
        // earlier bytes remain visible if the next group cannot read.
        (count, 0x7000)
    };
    let plan = f.plan_read(count, call_limit);
    if !plan.bytes.is_empty() {
        if !cpu.bus.guest_probe(buffer, plan.bytes.len(), true) {
            return None;
        }
        cpu.bus.guest_write_bytes(buffer, &plan.bytes);
    }
    if let Some(f) = lz_file(cpu, handle) {
        f.finish_read(&plan);
    }
    Some(plan.result as u32)
}

/// LZSeek(handle, offset, origin): the new place, which can't be past
/// the expanded end.
pub(in crate::win32) fn lz_seek(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, offset, origin] = args else {
        unreachable!()
    };
    let Some(f) = lz_file(cpu, handle) else {
        return file::llseek(cpu, args);
    };
    let offset = offset as i32 as i64;
    let wanted = match origin {
        1 => f.wanted as i64 + offset,
        2 => f.length as i64 - offset,
        _ => offset,
    };
    if !(0..=f.length as i64).contains(&wanted) {
        return Some(LZERROR_BADVALUE as u32);
    }
    f.wanted = wanted as u32;
    Some(wanted as u32)
}

/// LZCopy reads and writes 32 KiB blocks: as on Windows 98 SE
/// (fixtures/probe-win32-lzcopy-wide), a lock on a later block leaves
/// the earlier ones written.
const COPY_BLOCK: usize = 0x8000;

/// LZCopy(source, dest) and CopyLZFile: copy from the start, preserving
/// the LZ seek position for compressed files, and copy the file time.
/// Return the full count or an LZERROR.
pub(in crate::win32) fn lz_copy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[source, dest] = args else {
        unreachable!()
    };
    if file::open_of(cpu, dest).is_none() {
        return Some(LZERROR_BADINHANDLE as u32);
    }
    let (result, real) = if let Some(f) = lz_file(cpu, source) {
        let end = (f.length as usize).min(f.data.len());
        let bytes = f.data[..end].to_vec();
        let real = f.file;
        (write_copy_blocks(cpu, dest, &bytes, LZERROR_BADOUTHANDLE), real)
    } else {
        let result = match expand_raw(cpu, source) {
            Ok(Some(bytes)) => write_copy_blocks(cpu, dest, &bytes, LZERROR_BADOUTHANDLE),
            Ok(None) => copy_plain(cpu, source, dest),
            Err(_) => return Some(0),
        };
        (result, source)
    };
    match result {
        Ok(count) => {
            copy_time(cpu, real, dest);
            Some(count)
        }
        Err(code) => Some(code as u32),
    }
}

/// The expanded contents of the file `file` when it is compressed, its
/// pointer then at its end; None, its pointer at its start, when it
/// isn't. On Windows 98 SE (fixtures/probe-win32-lzcopy-handles), LZCopy
/// expands a file's own handle without taking an LZ handle, so it works
/// with every LZ handle taken, and the file's handle stays open after a
/// copy that works or fails.
fn expand_raw(cpu: &mut Cpu, file: u32) -> Result<Option<Vec<u8>>, i32> {
    let head = super::seek_file(cpu, file, 0, 0)
        .and_then(|_| super::read_file(cpu, file, HEADER as u32))
        .map_err(|_| LZERROR_BADINHANDLE)?;
    let Some((method, _, length)) = header(&head) else {
        let _ = super::seek_file(cpu, file, 0, 0);
        return Ok(None);
    };
    if method != b'A' {
        let _ = super::seek_file(cpu, file, 0, 0);
        return Err(LZERROR_UNKNOWNALG);
    }
    let bytes = read_all(cpu, file).map_err(|_| LZERROR_BADINHANDLE)?;
    let mut data = expand(&bytes[HEADER..]);
    data.truncate(length as usize);
    Ok(Some(data))
}

/// Write buffered contents a block at a time. Windows 98 reports a
/// failed write of a compressed source as -2 rather than -4.
fn write_copy_blocks(
    cpu: &mut Cpu,
    dest: u32,
    bytes: &[u8],
    write_error: i32,
) -> Result<u32, i32> {
    for chunk in bytes.chunks(COPY_BLOCK) {
        let done = super::write_file(cpu, dest, chunk).map_err(|_| write_error)?;
        if done as usize != chunk.len() {
            return Err(LZERROR_WRITE);
        }
    }
    Ok(bytes.len() as u32)
}

/// Copy the raw source a block at a time. If its write fails, only the
/// blocks read so far have advanced the source position.
fn copy_plain(cpu: &mut Cpu, src: u32, dest: u32) -> Result<u32, i32> {
    let source = file::open_of(cpu, src).ok_or(LZERROR_READ)?;
    let target = file::open_of(cpu, dest).ok_or(LZERROR_WRITE)?;
    let disk = &cpu.bus.disk;
    let eof = disk.file_size(source.sft).ok_or(LZERROR_READ)?;
    if disk.handle_key(source.sft) == disk.handle_key(target.sft) {
        // Preserve the original contents when these handles name one
        // file, rather than overwriting part of the input as we read.
        let bytes = read_all(cpu, src).map_err(|_| LZERROR_READ)?;
        return write_copy_blocks(cpu, dest, &bytes, LZERROR_WRITE);
    }

    let mut count = 0;
    loop {
        // Do not chase an extending file, even if its other handle
        // has a different identity in the guest file table.
        let at = cpu.bus.disk.position(source.sft).ok_or(LZERROR_READ)?;
        let size = (eof as u64).saturating_sub(at).min(COPY_BLOCK as u64) as u32;
        if size == 0 {
            return Ok(count);
        }
        let bytes = super::read_file(cpu, src, size).map_err(|_| LZERROR_READ)?;
        if bytes.is_empty() {
            return Ok(count);
        }
        let done = super::write_file(cpu, dest, &bytes).map_err(|_| LZERROR_WRITE)?;
        if done as usize != bytes.len() {
            return Err(LZERROR_WRITE);
        }
        count += done;
    }
}

/// Give the file `to` the time of the last write of the file `from`.
fn copy_time(cpu: &mut Cpu, from: u32, to: u32) {
    let (Some(from), Some(to)) = (file::open_of(cpu, from), file::open_of(cpu, to)) else {
        return;
    };
    let disk = &mut cpu.bus.disk;
    if let Ok((time, date)) = disk.file_time(from.sft) {
        let _ = disk.set_file_time(to.sft, time, date);
    }
}

/// LZClose(handle): the LZ handle and its file, or the file `handle`.
pub(in crate::win32) fn lz_close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0];
    let Some(slot) = lz_file(cpu, handle).map(|f| f.slot) else {
        file::lclose(cpu, args);
        return Some(0);
    };
    let files = &mut process(cpu).lz_files;
    let i = files.iter().position(|f| f.slot == slot)?;
    let f = files.remove(i);
    crate::win32::object::close(cpu, f.file);
    Some(0)
}

/// LZOpenFileA(name, ofstruct, style): OpenFile's handle, through LZInit
/// when the file is opened for reading, so a compressed one reads
/// expanded. As on Windows 9x, the name isn't tried again with its last
/// character "_", and when the file isn't there the OFSTRUCT keeps all
/// but its error code.
pub(in crate::win32) fn lz_open_file_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_, of, style] = args else {
        unreachable!()
    };
    if !cpu.bus.guest_probe(of, OFSTRUCT, true) {
        return None;
    }
    let mut before = [0u8; OFSTRUCT];
    cpu.bus.guest_read_bytes(of, &mut before);
    let handle = file::open_file_16(cpu, args)?;
    if handle == HFILE_ERROR {
        let code = [cpu.bus.guest_read_8(of + 2), cpu.bus.guest_read_8(of + 3)];
        before[2..4].copy_from_slice(&code);
        cpu.bus.guest_write_bytes(of, &before);
        return Some(LZERROR_BADINHANDLE as u32);
    }
    if style & !OF_SHARE_MASK != 0 {
        return Some(handle);
    }
    let lz = lz_init_handle(cpu, handle);
    Some(if lz <= 0 { handle } else { lz as u32 })
}

/// LZOpenFileW and GetExpandedNameW: Windows 95 has no Unicode ones.
pub(in crate::win32) fn lz_open_file_w(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
    Some(LZERROR_BADINHANDLE as u32)
}

/// GetExpandedNameA(name, out): the name the compressed file `name` had,
/// from the last character its header keeps ("SETUP.EX_" with 'E' is
/// "SETUP.EXE"; a name ending in "." loses it), in the case of the
/// name's last letter; `name` itself for a file that isn't compressed.
/// 1, or LZERROR_BADINHANDLE when the file can't be opened.
pub(in crate::win32) fn get_expanded_name_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[name, out] = args else { unreachable!() };
    let text = string_at(cpu, name)?;
    let handle = match super::open_handle(cpu, &text, file::GENERIC_READ, 3, file::OPEN_EXISTING) {
        Ok(handle) => handle,
        Err(code) => {
            set_error(cpu, code);
            return Some(LZERROR_BADINHANDLE as u32);
        }
    };
    let head = super::read_file(cpu, handle, HEADER as u32).unwrap_or_default();
    crate::win32::object::close(cpu, handle);
    let mut bytes = crate::dosstr::to_bytes(&text);
    if let Some((_, last, _)) = header(&head) {
        bytes = expanded_name(&bytes, last);
    }
    bytes.push(0);
    if !cpu.bus.guest_probe(out, bytes.len(), true) {
        return None;
    }
    cpu.bus.guest_write_bytes(out, &bytes);
    Some(1)
}

/// The expanded name of the compressed file `name` whose header keeps
/// `last` as its name's last character.
pub fn expanded_name(name: &[u8], last: u8) -> Vec<u8> {
    let mut out = name.to_vec();
    let base = out
        .iter()
        .rposition(|&c| matches!(c, b'/' | b'\\' | b':'))
        .map_or(0, |i| i + 1);
    if base == out.len() {
        return out;
    }
    let lower = out
        .iter()
        .rev()
        .find(|c| c.is_ascii_alphabetic())
        .is_none_or(|c| c.is_ascii_lowercase());
    let last = if !last.is_ascii_alphabetic() {
        last
    } else if lower {
        last.to_ascii_lowercase()
    } else {
        last.to_ascii_uppercase()
    };
    if let Some(dot) = out[base..].iter().position(|&c| c == b'.') {
        let dot = base + dot;
        if dot + 1 == out.len() {
            out.truncate(dot);
        } else if out.last() == Some(&b'_') {
            *out.last_mut().unwrap() = last;
        }
    }
    out
}

crate::state_fields!(LzFile {
    slot,
    file,
    length,
    wanted,
    data,
    truncated
});
crate::state_fields!(TruncatedRead {
    references,
    progress
});
crate::state_fields!(ReadProgress {
    saved,
    restart_before
});
crate::state_fields!(OutputWindow { start, end });

#[cfg(test)]
mod tests {
    use super::*;

    /// "This is a test file." as COMPRESS.EXE packed it, the file of
    /// Wine's lzexpand test.
    const PACKED: [u8; 36] = [
        0x53, 0x5A, 0x44, 0x44, 0x88, 0xF0, 0x27, 0x33, 0x41, 0x74, 0x75, 0x14, 0x00, 0x00, 0xDF,
        0x54, 0x68, 0x69, 0x73, 0x20, 0xF2, 0xF0, 0x61, 0x20, 0xFF, 0x74, 0x65, 0x73, 0x74, 0x20,
        0x66, 0x69, 0x6C, 0x03, 0x65, 0x2E,
    ];

    #[test]
    fn expands_compress_exe_output() {
        // Wine's file declares 0x1475 bytes. The decoder expands the
        // 20 bytes actually present.
        let (method, last, size) = header(&PACKED).unwrap();
        assert_eq!((method, last, size), (b'A', b't', 0x1475));
        assert_eq!(expand(&PACKED[HEADER..]), b"This is a test file.");
    }

    /// Our bytes, with a different value on each side of a block
    /// boundary. A result containing just the last block can't pass.
    fn large_file() -> Vec<u8> {
        (0..0x1_0001u32)
            .map(|i| (i ^ (i >> 7) ^ (i >> 15)) as u8)
            .collect()
    }

    fn literal_szdd(expected: &[u8]) -> Vec<u8> {
        let mut packed = MAGIC.to_vec();
        packed.extend_from_slice(b"At");
        packed.extend_from_slice(&(expected.len() as u32).to_le_bytes());
        for chunk in expected.chunks(8) {
            // Eight literal bytes, or as many as are left.
            packed.push(0xFF);
            packed.extend_from_slice(chunk);
        }
        packed
    }

    /// InstallShield can expand an intermediate larger than 64 KiB.
    /// The copy starts at the beginning, leaving its LZ seek alone.
    #[test]
    fn copies_an_expanded_file_larger_than_a_dos_write() {
        let root = crate::test_dir::path("lz-copy-large");
        std::fs::create_dir_all(&root).unwrap();
        let mut cpu = Cpu::new(root.clone());
        let win32 = &mut cpu.bus.win32;
        let id = win32.new_id();
        let process = win32
            .objects
            .add(crate::win32::object::Kind::Process { id, exit_code: None }, None);
        win32.processes.push(crate::win32::Process {
            id,
            object: process,
            ..Default::default()
        });

        let expected = large_file();
        std::fs::write(root.join("SOURCE.DA_"), literal_szdd(&expected)).unwrap();
        let source = super::super::open_handle(
            &mut cpu,
            "C:\\SOURCE.DA_",
            file::GENERIC_READ,
            0,
            file::OPEN_EXISTING,
        )
        .unwrap();
        let dest = super::super::open_handle(
            &mut cpu,
            "C:\\RESULT.DAT",
            file::GENERIC_WRITE,
            0,
            file::CREATE_ALWAYS,
        )
        .unwrap();
        let source = lz_init(&mut cpu, &[source]).unwrap();
        assert_eq!(source, FIRST_HANDLE);
        assert_eq!(lz_seek(&mut cpu, &[source, 7, 0]), Some(7));
        assert_eq!(
            lz_copy(&mut cpu, &[source, crate::win32::object::CURRENT_PROCESS]),
            Some(LZERROR_BADINHANDLE as u32)
        );
        assert_eq!(lz_copy(&mut cpu, &[source, dest]), Some(expected.len() as u32));
        assert_eq!(lz_seek(&mut cpu, &[source, 0, 1]), Some(7));
        lz_close(&mut cpu, &[source]);
        crate::win32::object::close(&mut cpu, dest);
        assert_eq!(std::fs::read(root.join("RESULT.DAT")).unwrap(), expected);
    }

    /// Windows 98 keeps the first block when a lock stops the second.
    /// A plain source has already read block two; an LZ source doesn't
    /// change its logical seek position.
    #[test]
    fn keeps_only_the_blocks_written_before_a_conflicting_lock() {
        for packed in [false, true] {
            let name = if packed { "lz-lock-packed" } else { "lz-lock-plain" };
            let root = crate::test_dir::path(name);
            std::fs::create_dir_all(&root).unwrap();
            let expected = large_file();
            let bytes = if packed { literal_szdd(&expected) } else { expected.clone() };
            std::fs::write(root.join("SOURCE.DA_"), bytes).unwrap();

            let mut cpu = Cpu::new(root.clone());
            cpu.bus.win32.processes.push(Default::default());
            let source = super::super::open_handle(
                &mut cpu,
                "C:\\SOURCE.DA_",
                file::GENERIC_READ,
                0,
                file::OPEN_EXISTING,
            )
            .unwrap();
            let source = lz_init(&mut cpu, &[source]).unwrap();
            let access = file::GENERIC_READ | file::GENERIC_WRITE;
            let share = file::FILE_SHARE_READ | file::FILE_SHARE_WRITE;
            let dest = super::super::open_handle(
                &mut cpu,
                "C:\\RESULT.DAT",
                access,
                share,
                file::CREATE_ALWAYS,
            )
            .unwrap();
            let locker = super::super::open_handle(
                &mut cpu,
                "C:\\RESULT.DAT",
                access,
                share,
                file::OPEN_EXISTING,
            )
            .unwrap();
            assert_eq!(file::lock_file(&mut cpu, &[locker, 49152, 0, 1, 0]), Some(1));

            let error = if packed { LZERROR_BADOUTHANDLE } else { LZERROR_WRITE };
            assert_eq!(lz_copy(&mut cpu, &[source, dest]), Some(error as u32));
            let source_at = if packed { 0 } else { 2 * COPY_BLOCK as u32 };
            assert_eq!(lz_seek(&mut cpu, &[source, 0, 1]), Some(source_at));
            assert_eq!(
                super::super::seek_file(&mut cpu, dest, 0, 1),
                Ok(COPY_BLOCK as u32)
            );
            lz_close(&mut cpu, &[source]);
            crate::win32::object::close(&mut cpu, locker);
            crate::win32::object::close(&mut cpu, dest);
            assert_eq!(
                std::fs::read(root.join("RESULT.DAT")).unwrap(),
                expected[..COPY_BLOCK]
            );
        }
    }

    /// As on Windows 98 SE (fixtures/probe-win32-lzcopy-handles), a copy
    /// from a compressed file's own handle takes no LZ handle, works with
    /// all of them taken, and leaves that handle open at the file's end,
    /// whether the copy works or a lock stops it.
    #[test]
    fn copies_from_a_raw_handle_without_an_lz_handle() {
        let root = crate::test_dir::path("lz-copy-raw");
        std::fs::create_dir_all(&root).unwrap();
        let expected = large_file();
        let packed = literal_szdd(&expected);
        std::fs::write(root.join("SOURCE.DA_"), &packed).unwrap();
        let mut cpu = Cpu::new(root.clone());
        cpu.bus.win32.processes.push(Default::default());
        let open = |cpu: &mut Cpu, name: &str, access, disposition| {
            let share = file::FILE_SHARE_READ | file::FILE_SHARE_WRITE;
            super::super::open_handle(cpu, name, access, share, disposition).unwrap()
        };

        let mut taken = Vec::new();
        loop {
            let raw = open(&mut cpu, "C:\\SOURCE.DA_", file::GENERIC_READ, file::OPEN_EXISTING);
            let handle = lz_init_handle(&mut cpu, raw);
            if handle < 0 {
                assert_eq!(handle, LZERROR_GLOBALLOC);
                crate::win32::object::close(&mut cpu, raw);
                break;
            }
            taken.push(handle as u32);
        }
        let in_use = process(&mut cpu).lz_files.len();

        let access = file::GENERIC_READ | file::GENERIC_WRITE;
        for locked in [false, true] {
            let raw = open(&mut cpu, "C:\\SOURCE.DA_", file::GENERIC_READ, file::OPEN_EXISTING);
            let dest = open(&mut cpu, "C:\\RESULT.DAT", access, file::CREATE_ALWAYS);
            let locker = open(&mut cpu, "C:\\RESULT.DAT", access, file::OPEN_EXISTING);
            if locked {
                assert_eq!(file::lock_file(&mut cpu, &[locker, 0, 0, 1, 0]), Some(1));
            }
            let want = if locked { LZERROR_BADOUTHANDLE as u32 } else { expected.len() as u32 };
            assert_eq!(lz_copy(&mut cpu, &[raw, dest]), Some(want));
            assert_eq!(process(&mut cpu).lz_files.len(), in_use);
            assert_eq!(super::super::seek_file(&mut cpu, raw, 0, 1), Ok(packed.len() as u32));
            for handle in [raw, locker, dest] {
                crate::win32::object::close(&mut cpu, handle);
            }
            if !locked {
                assert_eq!(std::fs::read(root.join("RESULT.DAT")).unwrap(), expected);
            }
        }
        for handle in taken {
            lz_close(&mut cpu, &[handle]);
        }
    }

    /// Two handles can name one file. An overlapping destination one
    /// block ahead must not become an infinite source of more input.
    #[test]
    fn plain_copy_preserves_an_overlapping_source() {
        let root = crate::test_dir::path("lz-copy-overlap");
        std::fs::create_dir_all(&root).unwrap();
        let data = large_file();
        let path = root.join("SOURCE.DAT");
        std::fs::write(&path, &data).unwrap();
        let mut cpu = Cpu::new(root);
        cpu.bus.win32.processes.push(Default::default());
        let share = file::FILE_SHARE_READ | file::FILE_SHARE_WRITE;
        let src = super::super::open_handle(
            &mut cpu,
            "C:\\SOURCE.DAT",
            file::GENERIC_READ,
            share,
            file::OPEN_EXISTING,
        )
        .unwrap();
        let dest = super::super::open_handle(
            &mut cpu,
            "C:\\SOURCE.DAT",
            file::GENERIC_WRITE,
            share,
            file::OPEN_EXISTING,
        )
        .unwrap();
        assert_eq!(
            super::super::seek_file(&mut cpu, dest, COPY_BLOCK as i64, 0),
            Ok(COPY_BLOCK as u32)
        );
        assert_eq!(lz_copy(&mut cpu, &[src, dest]), Some(data.len() as u32));
        crate::win32::object::close(&mut cpu, src);
        crate::win32::object::close(&mut cpu, dest);
        let result = std::fs::read(path).unwrap();
        assert_eq!(&result[..COPY_BLOCK], &data[..COPY_BLOCK]);
        assert_eq!(&result[COPY_BLOCK..], data);
    }

    #[test]
    fn zero_count_starts_the_truncated_stream_without_delivering_bytes() {
        let mut file = LzFile::open(0, 5, 5, b"\xffabc");
        let zero = file.plan_read(0, 0x7000);
        assert!(zero.bytes.is_empty());
        assert_eq!(zero.result, 0);
        file.finish_read(&zero);

        let read = file.plan_read(8, 0x7000);
        assert!(read.bytes.is_empty());
        assert_eq!(read.result, LZERROR_READ);
        file.finish_read(&read);
        assert_eq!(file.wanted, 0);
    }

    #[test]
    fn legacy_lz_state_keeps_its_expanded_bytes_and_short_read() {
        use crate::savestate::{Reader, State, Writer};

        let mut writer = Writer::new();
        writer.section(b"W32 ", TRUNCATED_SAVED - 1, |writer| {
            0u32.save(writer); // slot
            5u32.save(writer); // file
            5u32.save(writer); // declared length
            0u32.save(writer); // wanted position
            b"abc".to_vec().save(writer);
        });
        let mut reader = Reader::new(&writer.buf)
            .section(b"W32 ", TRUNCATED_SAVED - 1)
            .unwrap();
        let mut file = LzFile::default();
        file.load(&mut reader).unwrap();
        assert!(reader.is_empty());

        let plan = file.plan_read(8, 0x7000);
        assert_eq!(plan.bytes.as_slice(), b"abc");
        assert_eq!(plan.result, 3);
        file.finish_read(&plan);
        assert_eq!(file.wanted, 3);
        assert_eq!(file.plan_read(8, 0x7000).result, LZERROR_READ);
    }

    #[test]
    fn saved_lz_progress_preserves_the_unread_part_of_a_window() {
        use crate::savestate::{Reader, State, Writer};

        let mut file = LzFile::open(0, 5, 5, b"\xffabc");
        let plan = file.plan_read(2, 0x7000);
        assert_eq!(plan.bytes.as_slice(), b"ab");
        file.finish_read(&plan);
        let mut writer = Writer::new();
        writer.section(b"W32 ", TRUNCATED_SAVED, |writer| file.save(writer));
        let mut reader = Reader::new(&writer.buf)
            .section(b"W32 ", TRUNCATED_SAVED)
            .unwrap();
        let mut resumed = LzFile::default();
        resumed.load(&mut reader).unwrap();
        assert!(reader.is_empty());

        let plan = resumed.plan_read(8, 0x7000);
        assert_eq!(plan.bytes.as_slice(), b"c");
        assert_eq!(plan.result, LZERROR_READ);
        resumed.finish_read(&plan);
        assert_eq!(resumed.wanted, 3);
    }

    #[test]
    fn a_reference_window_can_fail_then_resume_from_the_same_position() {
        let mut packed = Vec::new();
        for _ in 0..15 {
            // Eight 18-byte references into the initial dictionary.
            packed.extend_from_slice(&[0, 0, 15, 0, 15, 0, 15, 0, 15, 0, 15, 0, 15, 0, 15, 0, 15]);
        }
        let mut file = LzFile::open(0, 5, 2162, &packed);
        let plan = file.plan_read(2162, 0x7000);
        assert_eq!(plan.bytes.as_slice(), &[b' '; 18]);
        assert_eq!(plan.result, LZERROR_READ);
        file.finish_read(&plan);
        assert_eq!(file.wanted, 18);

        let plan = file.plan_read(1, 0x7000);
        assert_eq!(plan.bytes.as_slice(), b" ");
        assert_eq!(plan.result, 1);
        file.finish_read(&plan);
        assert_eq!(file.wanted, 19);
    }

    #[test]
    fn a_large_win32_read_keeps_output_from_the_first_sub_read() {
        let mut cpu = Cpu::new(crate::test_dir::path("win32-lz-large-truncated"));
        cpu.bus.win32.processes.push(Default::default());
        let mut packed = Vec::new();
        for _ in 0..4050 {
            packed.extend_from_slice(b"\xffaaaaaaaa");
        }
        process(&mut cpu)
            .lz_files
            .push(LzFile::open(0, 0, 32402, &packed));
        let buffer = 0x20000usize;
        cpu.bus.load_bytes(buffer, &[b'Z'; 32402]);

        assert_eq!(
            lz_read(&mut cpu, &[FIRST_HANDLE, buffer as u32, 32402]),
            Some(LZERROR_READ as u32)
        );
        assert_eq!(lz_seek(&mut cpu, &[FIRST_HANDLE, 0, 1]), Some(31700));
        assert_eq!(cpu.bus.read_8(buffer + 31699), b'a');
        assert_eq!(cpu.bus.read_8(buffer + 31700), b'Z');
        assert_eq!(lz_read(&mut cpu, &[FIRST_HANDLE, buffer as u32, 1]), Some(1));
        assert_eq!(lz_seek(&mut cpu, &[FIRST_HANDLE, 0, 1]), Some(31701));
    }

    #[test]
    fn a_later_truncated_window_keeps_the_current_read_output() {
        let mut cpu = Cpu::new(crate::test_dir::path("win32-lz-truncated"));
        cpu.bus.win32.processes.push(Default::default());
        let mut packed = Vec::new();
        for group in [b"aaaaaaaa".as_slice(); 126] {
            packed.push(0xff);
            packed.extend(group);
        }
        packed.extend_from_slice(b"\xffb");
        process(&mut cpu)
            .lz_files
            .push(LzFile::open(0, 0, 1011, &packed));
        let buffer = 0x20000usize;
        cpu.bus.load_bytes(buffer, &[b'Z'; 1011]);

        // Windows delivers 1009 bytes, then returns an error for
        // the two missing bytes.
        assert_eq!(
            lz_read(&mut cpu, &[FIRST_HANDLE, buffer as u32, 1011]),
            Some(LZERROR_READ as u32)
        );
        assert_eq!(cpu.bus.read_8(buffer + 1007), b'a');
        assert_eq!(cpu.bus.read_8(buffer + 1008), b'b');
        assert_eq!(cpu.bus.read_8(buffer + 1009), b'Z');
        assert_eq!(lz_seek(&mut cpu, &[FIRST_HANDLE, 0, 1]), Some(1009));
    }

    #[test]
    fn read_at_expanded_eof_returns_zero() {
        let mut cpu = Cpu::new(crate::test_dir::path("win32-lz-eof"));
        cpu.bus.win32.processes.push(Default::default());
        process(&mut cpu).lz_files.push(LzFile {
            slot: 0,
            file: 0,
            length: 1,
            wanted: 1,
            data: vec![b'a'],
            ..Default::default()
        });
        let buffer = 0x20000;
        let args = [FIRST_HANDLE, buffer as u32, 8];
        cpu.bus.load_bytes(buffer, b"unchanged");
        assert_eq!(lz_read(&mut cpu, &args), Some(0));
        assert_eq!(lz_read(&mut cpu, &args), Some(0));
        assert_eq!(cpu.bus.read_8(buffer), b'u');

        lz_file(&mut cpu, FIRST_HANDLE).unwrap().data.clear();
        // Seeking to the declared end need not decode a truncated file.
        assert_eq!(lz_seek(&mut cpu, &[FIRST_HANDLE, 0, 2]), Some(1));
        assert_eq!(lz_read(&mut cpu, &args), Some(0));
    }

    #[test]
    fn expanded_names() {
        assert_eq!(expanded_name(b"SETUP.EX_", b'e'), b"SETUP.EXE");
        assert_eq!(
            expanded_name(b"c:\\dir.x\\setup.ex_", b'E'),
            b"c:\\dir.x\\setup.exe"
        );
        assert_eq!(expanded_name(b"file.", b'x'), b"file");
        assert_eq!(expanded_name(b"noext", b'x'), b"noext");
        assert_eq!(expanded_name(b"a.b_c", b'x'), b"a.b_c");
    }
}
