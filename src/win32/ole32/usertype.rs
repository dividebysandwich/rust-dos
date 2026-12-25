//! WriteFmtUserTypeStg and ReadFmtUserTypeStg: the stream "\1CompObj" of
//! a storage, which names its object's class, its type for the user and
//! its clipboard format. The storage may be the program's, so each is a
//! task that calls its methods and the stream's (calls.rs).
//!
//! The stream's bytes and the results are as Windows 98 SE gives them
//! (`fixtures/probe-ole-data`). A name that the ANSI code page can't hold
//! goes into the stream's Unicode part, which ReadFmtUserTypeStg doesn't
//! read there either: it gives no name then.

use super::persist::{failed, method};
use super::regverbs::wide_block;
use super::storage::STG_E_READFAULT;
use super::{calls, task_alloc, task_free};
use crate::cpu::Cpu;
use crate::win32::com::{self, E_INVALIDARG, E_OUTOFMEMORY, Guid, S_OK};
use crate::win32::kernel32;
use crate::win32::registry::{self, HKEY_CLASSES_ROOT};
use crate::win32::task::{Next, Task};
use crate::win32::user32::input::register_clipboard_format;
use crate::win32::user32::user;

/// IStorage's CreateStream, OpenStream and Stat, IStream's Read and
/// Write, and Release.
const CREATE_STREAM: u32 = 3;
const OPEN_STREAM: u32 = 4;
const STAT: u32 = 17;
const READ: u32 = 3;
const WRITE: u32 = 4;
const RELEASE: u32 = 2;

const STATFLAG_NONAME: u32 = 1;
/// STGM_SHARE_EXCLUSIVE, with STGM_READ, or STGM_CREATE and STGM_WRITE.
const TO_READ: u32 = 0x10;
const TO_WRITE: u32 = 0x1011;

/// What the stream starts with on Windows 98 SE, before a class id
/// (fixtures/probe-ole-data).
const START: [u8; 12] = [1, 0, 0xFE, 0xFF, 3, 0x0A, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
const HEADER: usize = START.len() + 16;
/// What the Unicode part starts with.
const UNICODE: u32 = 0x71B2_39F4;

/// The most of a stream that is read.
const LONGEST: u32 = 0x1000;

/// ReadFmtUserTypeStg's answer for a format that can't be registered.
const DV_E_CLIPFORMAT: u32 = 0x8004_006A;

/// The first of the registered clipboard formats.
const REGISTERED: u32 = 0xC000;

/// The scratch memory: a STATSTG, whose class id is at 48, the stream's
/// name, an interface and a count.
const S_CLSID: u32 = 48;
const S_NAME: u32 = 72;
const S_STREAM: u32 = 92;
const S_COUNT: u32 = 96;
const SCRATCH: u32 = 100;

/// The task's variables, after the function: whether it writes, the
/// storage, the clipboard format or where it goes, the name or where it
/// goes, the stream's bytes and their size, and the result.
const WRITING: usize = 1;
const STORAGE: usize = 2;
const FORMAT: usize = 3;
const NAME: usize = 4;
const BLOCK: usize = 5;
const SIZE: usize = 6;
const RESULT: usize = 7;

/// WriteFmtUserTypeStg(storage, format, name): write the stream, with
/// the storage's class and the ProgID that the registry has for it.
pub fn write_fmt_user_type_stg(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[storage, format, name] = args else {
        unreachable!()
    };
    if storage == 0 {
        return Some(E_INVALIDARG);
    }
    let vars = vec![calls::USER_TYPE, 1, storage, format & 0xFFFF, name];
    calls::start(cpu, vars, SCRATCH)
}

/// ReadFmtUserTypeStg(storage, format, name): what the stream has, each
/// where the caller wants it. No format is 0, and an empty name null.
pub fn read_fmt_user_type_stg(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[storage, format, name] = args else {
        unreachable!()
    };
    if storage == 0 {
        return Some(E_INVALIDARG);
    }
    if format != 0 && cpu.bus.guest_probe(format, 2, true) {
        cpu.bus.guest_write_16(format, 0);
    }
    if name != 0 {
        com::write_out(cpu, name, 0);
    }
    let vars = vec![calls::USER_TYPE, 0, storage, format, name];
    calls::start(cpu, vars, SCRATCH)
}

/// A length-prefixed ANSI string with its 0, which the length counts; an
/// empty one is a length of 0.
fn string(out: &mut Vec<u8>, text: &[u8]) {
    if text.is_empty() {
        out.extend_from_slice(&[0; 4]);
        return;
    }
    out.extend_from_slice(&(text.len() as u32 + 1).to_le_bytes());
    out.extend_from_slice(text);
    out.push(0);
}

/// The stream's bytes: a standard clipboard format is -1 and its number,
/// a registered one its name, and none a length of 0. `wide` is the name
/// if the ANSI code page can't hold it, and else empty.
fn compose(
    class: &Guid,
    name: &[u8],
    wide: &[u16],
    format: u32,
    registered: &[u8],
    prog_id: &[u8],
) -> Vec<u8> {
    let mut out = START.to_vec();
    out.extend_from_slice(&class.0);
    string(&mut out, name);
    if format != 0 && format < REGISTERED {
        out.extend_from_slice(&u32::MAX.to_le_bytes());
        out.extend_from_slice(&format.to_le_bytes());
    } else {
        string(&mut out, registered);
    }
    string(&mut out, prog_id);
    out.extend_from_slice(&UNICODE.to_le_bytes());
    // The name, with its size in bytes and its 0, and no format and no
    // ProgID.
    if wide.is_empty() {
        out.extend_from_slice(&[0; 4]);
    } else {
        out.extend_from_slice(&(2 * wide.len() as u32 + 2).to_le_bytes());
        out.extend(wide.iter().flat_map(|c| c.to_le_bytes()));
        out.extend_from_slice(&[0; 2]);
    }
    out.extend_from_slice(&[0; 8]);
    out
}

/// A clipboard format as the stream has it.
#[derive(Debug, PartialEq)]
enum Format<'a> {
    None,
    Standard(u32),
    Registered(&'a [u8]),
}

/// The name and the clipboard format that the stream's bytes have, or
/// None when it ends first.
fn parse(data: &[u8]) -> Option<(&[u8], Format<'_>)> {
    fn dword(data: &[u8]) -> Option<(u32, &[u8])> {
        let (head, rest) = data.split_first_chunk::<4>()?;
        Some((u32::from_le_bytes(*head), rest))
    }
    fn text(data: &[u8], size: u32) -> Option<(&[u8], &[u8])> {
        let (text, rest) = data.split_at_checked(size as usize)?;
        let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        Some((&text[..end], rest))
    }
    let (size, rest) = dword(data.get(HEADER..)?)?;
    let (name, rest) = text(rest, size)?;
    let format = match dword(rest)? {
        (0, _) => Format::None,
        // -1 is one of Windows' formats, and -2 one of the Macintosh's,
        // whose lower word Windows gives.
        (u32::MAX | 0xFFFF_FFFE, rest) => Format::Standard(dword(rest)?.0),
        (size, rest) => Format::Registered(text(rest, size)?.0),
    };
    Some((name, format))
}

/// A step of either.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let s = t.scratch;
    let storage = t.var(STORAGE);
    let writing = t.var(WRITING) != 0;
    match (writing, t.step) {
        (true, 0) => method(cpu, storage, STAT, &[s, STATFLAG_NONAME], 1),
        (true, 1) => {
            if failed(value) {
                return Next::Done(value);
            }
            let bytes = contents(cpu, t);
            let block = task_alloc(cpu, bytes.len() as u32);
            if block == 0 {
                return Next::Done(E_OUTOFMEMORY);
            }
            cpu.bus.guest_write_bytes(block, &bytes);
            t.set(BLOCK, block);
            t.set(SIZE, bytes.len() as u32);
            put_name(cpu, s);
            let args = [s + S_NAME, TO_WRITE, 0, 0, s + S_STREAM];
            method(cpu, storage, CREATE_STREAM, &args, 2)
        }
        (false, 0) => {
            let block = task_alloc(cpu, LONGEST);
            if block == 0 {
                return Next::Done(E_OUTOFMEMORY);
            }
            t.set(BLOCK, block);
            put_name(cpu, s);
            let args = [s + S_NAME, 0, TO_READ, 0, s + S_STREAM];
            method(cpu, storage, OPEN_STREAM, &args, 2)
        }
        (_, 2) => {
            if failed(value) {
                task_free(cpu, t.var(BLOCK));
                return Next::Done(value);
            }
            let stream = cpu.bus.guest_read_32(s + S_STREAM);
            let block = t.var(BLOCK);
            if writing {
                method(cpu, stream, WRITE, &[block, t.var(SIZE), 0], 3)
            } else {
                method(cpu, stream, READ, &[block, LONGEST, s + S_COUNT], 3)
            }
        }
        (_, 3) => {
            t.set(RESULT, value);
            let stream = cpu.bus.guest_read_32(s + S_STREAM);
            method(cpu, stream, RELEASE, &[], 4)
        }
        _ => {
            let (block, result) = (t.var(BLOCK), t.var(RESULT));
            let hr = if failed(result) {
                result
            } else if writing {
                S_OK
            } else {
                give(cpu, t)
            };
            task_free(cpu, block);
            Next::Done(hr)
        }
    }
}

/// "\1CompObj" in the scratch memory.
fn put_name(cpu: &mut Cpu, scratch: u32) {
    for (i, c) in "\u{1}CompObj\0".encode_utf16().enumerate() {
        cpu.bus.guest_write_16(scratch + S_NAME + 2 * i as u32, c);
    }
    cpu.bus.guest_write_32(scratch + S_STREAM, 0);
}

/// The bytes that WriteFmtUserTypeStg writes, once the scratch memory has
/// the storage's STATSTG.
fn contents(cpu: &mut Cpu, t: &Task) -> Vec<u8> {
    let (format, name) = (t.var(FORMAT), t.var(NAME));
    let class = Guid::read(cpu, t.scratch + S_CLSID).unwrap_or(com::GUID_NULL);
    let units = if name == 0 {
        Vec::new()
    } else {
        super::moniker::units_at(cpu, name).unwrap_or_default()
    };
    // The Unicode part is there only for a name that the code page can't
    // hold. An accented letter that it lacks is written as the bare one, as
    // on Windows 98 SE (fixtures/probe-ole-data).
    let page = crate::win32::nls::ansi(cpu);
    let mut name = Vec::new();
    let mut wide = Vec::new();
    for &c in &units {
        let Some(encoded) = page.best_fit_encoded(c) else {
            name.clear();
            wide.clone_from(&units);
            break;
        };
        encoded.push_to(&mut name);
    }
    let registered = format
        .checked_sub(REGISTERED)
        .and_then(|i| user(cpu).registered.get(i as usize).cloned())
        .unwrap_or_default();
    let key = format!("CLSID\\{class}\\ProgID");
    let prog_id = registry::string_value(cpu, HKEY_CLASSES_ROOT, &key, "").unwrap_or_default();
    let registered = crate::dosstr::to_bytes(&registered);
    let prog_id = crate::dosstr::to_bytes(&prog_id);
    compose(&class, &name, &wide, format, &registered, &prog_id)
}

/// Give ReadFmtUserTypeStg's caller what the stream has.
fn give(cpu: &mut Cpu, t: &Task) -> u32 {
    let (block, format_at, name_at) = (t.var(BLOCK), t.var(FORMAT), t.var(NAME));
    let count = cpu.bus.guest_read_32(t.scratch + S_COUNT).min(LONGEST);
    let mut data = vec![0; count as usize];
    cpu.bus.guest_read_bytes(block, &mut data);
    let Some((name, format)) = parse(&data) else {
        return STG_E_READFAULT;
    };
    // A name of 40 characters works on Windows 98 SE and one of 399 fails
    // (fixtures/probe-ole-data). Where between them the limit is wasn't
    // probed: 255 is the most that an atom takes ("AddAtomA function",
    // Microsoft's reference of winbase.h).
    if matches!(format, Format::Registered(name) if name.len() > 255) {
        return DV_E_CLIPFORMAT;
    }
    if name_at != 0 && !name.is_empty() {
        let units = kernel32::ansi_to_wide(cpu, name);
        let at = wide_block(cpu, &units);
        if at == 0 {
            return E_OUTOFMEMORY;
        }
        com::write_out(cpu, name_at, at);
    }
    let format = match format {
        Format::None => 0,
        Format::Standard(format) => format,
        Format::Registered(name) => {
            // The block is as large as the stream, whose name it is.
            cpu.bus.guest_write_bytes(block, name);
            cpu.bus.guest_write_8(block + name.len() as u32, 0);
            register_clipboard_format(cpu, &[block]).unwrap_or(0)
        }
    };
    if format_at != 0 && cpu.bus.guest_probe(format_at, 2, true) {
        cpu.bus.guest_write_16(format_at, format as u16);
    }
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLASS: Guid = Guid::new(0x5A1D_E4B1, 0x7D2C, 0x4B7E, [0x91, 0x33, 0, 1, 2, 3, 4, 5]);

    /// The sizes of the streams that Windows 98 SE wrote for the same
    /// names (`fixtures/probe-ole-data`), and what is read back.
    #[test]
    fn the_stream_is_the_size_of_windows_and_is_read_back() {
        let name = b"A user type";
        let own = b"OleData Probe Format";
        let null = com::GUID_NULL;
        let cases: [(&Guid, &[u8], u32, &[u8], &[u8], usize); 5] = [
            (&null, name, 1, b"", b"", 72),
            (&CLASS, name, 0xC001, own, b"", 89),
            (&null, b"", 0, b"", b"", 56),
            (&CLASS, name, 0xC001, own, b"OleDataProbe.1", 104),
            (&null, b"", 1, b"", b"", 60),
        ];
        for (class, name, format, registered, prog_id, size) in cases {
            let data = compose(class, name, &[], format, registered, prog_id);
            assert_eq!(data.len(), size, "format {format}");
            assert_eq!(data[12..28], class.0);
            let format = match format {
                0 => Format::None,
                f if f < REGISTERED => Format::Standard(f),
                _ => Format::Registered(registered),
            };
            assert_eq!(parse(&data), Some((name, format)));
        }
        let wide: Vec<u16> = "Name \u{4E00}".encode_utf16().collect();
        let data = compose(&null, b"", &wide, 1, b"", b"");
        assert_eq!(data.len(), 74);
        assert_eq!(data[44..54], [0xF4, 0x39, 0xB2, 0x71, 14, 0, 0, 0, b'N', 0]);
        assert_eq!(parse(&data), Some((&b""[..], Format::Standard(1))));
    }

    /// The Macintosh's formats, which a stream marks with -2, are read as
    /// their number, as on Windows 98 SE.
    #[test]
    fn a_macintosh_format_is_its_number() {
        let mut data = compose(&com::GUID_NULL, b"Name", &[], 1, b"", b"");
        data[HEADER + 9..HEADER + 17].copy_from_slice(b"\xFE\xFF\xFF\xFFTXET");
        assert_eq!(parse(&data), Some((&b"Name"[..], Format::Standard(0x5445_5854))));
    }

    /// A stream that ends early, or a length past its end, is no name and
    /// no panic.
    #[test]
    fn a_short_stream_has_nothing() {
        let data = compose(&CLASS, b"Name", &[], 0xC001, b"Format", b"");
        for size in 0..HEADER + 4 + 5 + 4 + 6 {
            assert_eq!(parse(&data[..size]), None, "{size} bytes");
        }
        let mut long = data.clone();
        long[HEADER..HEADER + 4].copy_from_slice(&0x7FFF_FFFFu32.to_le_bytes());
        assert_eq!(parse(&long), None);
    }
}
