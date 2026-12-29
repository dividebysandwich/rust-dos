//! Win16 OLE2's IDataObject for the ordinary clipboard.

use super::{CO_E_NOTINITIALIZED, alloc, current, free, ole_guid, read_guid, task_initialized_com};
use crate::cpu::Cpu;
use crate::win16::{builtin, global, kernel, linear, peek, poke, read_16, read_32, write_32};
use crate::win32::com::{S_FALSE, S_OK};
use crate::win32::user32::input;

const E_NOTIMPL: u32 = 0x8000_0001;
const E_OUTOFMEMORY: u32 = 0x8000_0002;
const E_INVALIDARG: u32 = 0x8000_0003;
const E_NOINTERFACE: u32 = 0x8000_0004;
const E_FAIL: u32 = 0x8000_0008;
const OLE_E_ADVISENOTSUPPORTED: u32 = 0x8004_0003;
const DV_E_FORMATETC: u32 = 0x8004_0064;
const DV_E_TYMED: u32 = 0x8004_0069;
const DV_E_CLIPFORMAT: u32 = 0x8004_006A;
const CLIPBRD_E_CANT_OPEN: u32 = 0x8004_01D0;
const TYMED_HGLOBAL: u32 = 1;
const DVASPECT_CONTENT: u32 = 1;
const DATADIR_GET: u32 = 1;
const CF_TEXT: u16 = 1;
const CF_OEMTEXT: u16 = 7;
const CF_LOCALE: u16 = 16;

const REFS: u32 = 4;
const INDEX: u32 = 8;
const COUNT: u32 = 12;
const FORMATS: u32 = 16;
const FORMATETC_SIZE: u32 = 18;

const OBJECT_METHODS: &[&str] = &[
    "ClipboardObjectQueryInterface",
    "ClipboardAddRef",
    "ClipboardRelease",
    "ClipboardGetData",
    "ClipboardGetDataHere",
    "ClipboardQueryGetData",
    "ClipboardGetCanonicalFormat",
    "ClipboardSetData",
    "ClipboardEnumFormats",
    "ClipboardDAdvise",
    "ClipboardDUnadvise",
    "ClipboardEnumDAdvise",
];

const ENUM_METHODS: &[&str] = &[
    "ClipboardEnumQueryInterface",
    "ClipboardAddRef",
    "ClipboardRelease",
    "ClipboardEnumNext",
    "ClipboardEnumSkip",
    "ClipboardEnumReset",
    "ClipboardEnumClone",
];

/// Put the vtable and its small state in the task allocator's guest
/// memory, so the object and its reference count survive a save state.
fn make_object(cpu: &mut Cpu, methods: &[&str], state: &[u32]) -> Result<u32, u32> {
    let vtable_offset = 8 + u32::try_from(state.len())
        .map_err(|_| E_OUTOFMEMORY)?
        .checked_mul(4)
        .ok_or(E_OUTOFMEMORY)?;
    let bytes = vtable_offset + 4 * methods.len() as u32;
    if bytes > u16::MAX.into() {
        return Err(E_OUTOFMEMORY);
    }
    let module = builtin::find("KERNEL").ok_or(E_NOTIMPL)?;
    let addresses: Vec<_> = methods
        .iter()
        .map(|name| builtin::stub_address(cpu, module, name))
        .collect::<Option<_>>()
        .ok_or(E_NOTIMPL)?;
    let object = alloc(cpu, bytes);
    if object == 0 {
        return Err(E_OUTOFMEMORY);
    }
    let at = linear(cpu, object);
    write_32(cpu, at, object + vtable_offset);
    write_32(cpu, at + REFS, 1);
    for (i, &word) in state.iter().chain(&addresses).enumerate() {
        write_32(cpu, at + 8 + 4 * i as u32, word);
    }
    Ok(object)
}

fn output_address(cpu: &Cpu, out: u32, bytes: u32) -> Option<u32> {
    (!kernel::bad_range(cpu, out, bytes)).then(|| linear(cpu, out))
}

fn write_output(cpu: &mut Cpu, out: u32, bytes: &[u8]) -> bool {
    output_address(cpu, out, bytes.len() as u32).is_some_and(|at| poke(cpu, at, bytes))
}

fn return_object(cpu: &mut Cpu, out: u32, methods: &[&str], state: &[u32]) -> u32 {
    let object = match make_object(cpu, methods, state) {
        Ok(object) => object,
        Err(status) => return status,
    };
    // Allocating an object can move the Win16 heap that holds the
    // caller's output. Resolve that far pointer after the allocation.
    if write_output(cpu, out, &object.to_le_bytes()) {
        S_OK
    } else {
        free(cpu, object);
        E_INVALIDARG
    }
}

// These OLE calls open the clipboard internally. Win98 SE refuses
// that open while any task already has the clipboard open.
fn clipboard_is_open(cpu: &mut Cpu) -> bool {
    crate::win32::user32::user(cpu).clipboard.open_tid != 0
}

/// Before initialization, Windows 98 SE leaves the output untouched.
/// An initialized Win16 task gets an IDataObject even on an empty
/// clipboard. The object can answer queries and enumerate its formats.
pub(in crate::win16) fn get(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !task_initialized_com(cpu) {
        return Some(CO_E_NOTINITIALIZED);
    }
    if !write_output(cpu, args[0], &[0; 4]) {
        return Some(E_INVALIDARG);
    }
    if clipboard_is_open(cpu) {
        return Some(CLIPBRD_E_CANT_OPEN);
    }
    Some(return_object(cpu, args[0], OBJECT_METHODS, &[]))
}

fn query_interface_of(cpu: &mut Cpu, args: &[u32], iid: u32) -> Option<u32> {
    let [object, requested, out] = args[..] else {
        unreachable!()
    };
    let Some(out) = output_address(cpu, out, 4) else {
        return Some(E_INVALIDARG);
    };
    write_32(cpu, out, 0);
    let Some(requested) = output_address(cpu, requested, 16) else {
        return Some(E_INVALIDARG);
    };
    let guid = read_guid(cpu, requested);
    if guid != ole_guid(0) && guid != ole_guid(iid) {
        return Some(E_NOINTERFACE);
    }
    if add_ref(cpu, &[object]) != Some(0) {
        write_32(cpu, out, object);
    } else {
        return Some(E_INVALIDARG);
    }
    Some(S_OK)
}

pub(in crate::win16) fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    query_interface_of(cpu, args, 0x10E)
}

pub(in crate::win16) fn enum_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    query_interface_of(cpu, args, 0x103)
}

pub(in crate::win16) fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !super::size(cpu, args[0]).is_some_and(|size| size >= 8) {
        return Some(0);
    }
    let at = linear(cpu, args[0]) + REFS;
    let refs = read_32(cpu, at).saturating_add(1);
    write_32(cpu, at, refs);
    Some(refs)
}

pub(in crate::win16) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !super::size(cpu, args[0]).is_some_and(|size| size >= 8) {
        return Some(0);
    }
    let at = linear(cpu, args[0]) + REFS;
    let refs = read_32(cpu, at).saturating_sub(1);
    if refs == 0 {
        free(cpu, args[0]);
    } else {
        write_32(cpu, at, refs);
    }
    Some(refs)
}

fn read_format(cpu: &Cpu, format: u32) -> Result<u16, u32> {
    let at = output_address(cpu, format, FORMATETC_SIZE).ok_or(E_INVALIDARG)?;
    Ok(read_16(cpu, at))
}

fn read_data_format(cpu: &Cpu, format: u32) -> Result<(u16, u32), u32> {
    let at = output_address(cpu, format, FORMATETC_SIZE).ok_or(E_INVALIDARG)?;
    if read_32(cpu, at + 6) != DVASPECT_CONTENT {
        return Err(DV_E_FORMATETC);
    }
    Ok((read_16(cpu, at), read_32(cpu, at + 14)))
}

fn has_format(cpu: &mut Cpu, format: u16) -> bool {
    input::clipboard_has_global_data(cpu, format.into())
        || (matches!(format, CF_OEMTEXT | CF_LOCALE)
            && input::clipboard_has_global_data(cpu, CF_TEXT.into()))
}

pub(in crate::win16) fn query_get_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let format = match read_format(cpu, args[1]) {
        Ok(format) => format,
        Err(status) => return Some(status),
    };
    Some(if has_format(cpu, format) {
        S_OK
    } else {
        DV_E_CLIPFORMAT
    })
}

pub(in crate::win16) fn get_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !write_output(cpu, args[2], &[0; 12]) {
        return Some(E_INVALIDARG);
    }
    let (format, allowed) = match read_data_format(cpu, args[1]) {
        Ok(format) => format,
        Err(status) => return Some(status),
    };
    if clipboard_is_open(cpu) {
        return Some(CLIPBRD_E_CANT_OPEN);
    }
    let Some(bytes) = input::clipboard_bytes(cpu, format.into()) else {
        return Some(DV_E_FORMATETC);
    };
    if allowed & TYMED_HGLOBAL == 0 {
        return Some(DV_E_TYMED);
    }
    let owner = current(cpu);
    let handle = global::alloc(cpu, global::GMEM_MOVEABLE, bytes.len() as u32, owner, false);
    if handle == 0 {
        return Some(E_OUTOFMEMORY);
    }
    let pointer = u32::from(global::handle_to_sel(handle)) << 16;
    let destination = linear(cpu, pointer);
    if !poke(cpu, destination, &bytes) {
        global::free(cpu, handle);
        return Some(E_OUTOFMEMORY);
    }
    let mut medium = [0; 12];
    medium[..4].copy_from_slice(&TYMED_HGLOBAL.to_le_bytes());
    medium[4..6].copy_from_slice(&handle.to_le_bytes());
    if !write_output(cpu, args[2], &medium) {
        global::free(cpu, handle);
        return Some(E_INVALIDARG);
    }
    Some(S_OK)
}

/// GetDataHere copies into the caller's existing global block.
pub(in crate::win16) fn get_data_here(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (format, _) = match read_data_format(cpu, args[1]) {
        Ok(format) => format,
        Err(status) => return Some(status),
    };
    if clipboard_is_open(cpu) {
        return Some(CLIPBRD_E_CANT_OPEN);
    }
    let medium = output_address(cpu, args[2], 12);
    let Some(bytes) = input::clipboard_bytes(cpu, format.into()) else {
        let missing_handle = medium.is_some_and(|at| {
            read_32(cpu, at) == TYMED_HGLOBAL && read_16(cpu, at + 4) == 0
        });
        return Some(if missing_handle { DV_E_CLIPFORMAT } else { DV_E_FORMATETC });
    };
    let Some(medium) = medium else {
        return Some(E_INVALIDARG);
    };
    let handle = read_16(cpu, medium + 4);
    if read_32(cpu, medium) != TYMED_HGLOBAL {
        return Some(DV_E_TYMED);
    }
    if handle == 0 {
        return Some(S_OK);
    }
    if (global::size(cpu, handle) as usize) < bytes.len() {
        return Some(E_FAIL);
    }
    let destination = linear(cpu, u32::from(global::handle_to_sel(handle)) << 16);
    Some(if poke(cpu, destination, &bytes) {
        S_OK
    } else {
        E_INVALIDARG
    })
}

pub(in crate::win16) fn set_data(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(E_FAIL)
}

/// The Win16 clipboard object keeps the format and medium mask, and
/// normalizes the device, aspect and index even for unavailable data.
pub(in crate::win16) fn canonical_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(input) = output_address(cpu, args[1], FORMATETC_SIZE) else {
        return Some(E_INVALIDARG);
    };
    let Some(out) = output_address(cpu, args[2], FORMATETC_SIZE) else {
        return Some(E_INVALIDARG);
    };
    let Some(mut format) = peek(cpu, input, FORMATETC_SIZE as usize) else {
        return Some(E_INVALIDARG);
    };
    format[2..6].fill(0);
    format[6..10].copy_from_slice(&DVASPECT_CONTENT.to_le_bytes());
    format[10..14].copy_from_slice(&u32::MAX.to_le_bytes());
    Some(if poke(cpu, out, &format) {
        S_OK
    } else {
        E_INVALIDARG
    })
}

pub(in crate::win16) fn advise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    write_output(cpu, args[4], &[0; 4]);
    Some(OLE_E_ADVISENOTSUPPORTED)
}

pub(in crate::win16) fn advise_not_supported(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(OLE_E_ADVISENOTSUPPORTED)
}

pub(in crate::win16) fn enum_advise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    write_output(cpu, args[1], &[0; 4]);
    Some(OLE_E_ADVISENOTSUPPORTED)
}

pub(in crate::win16) fn enum_formats(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !write_output(cpu, args[2], &[0; 4]) {
        return Some(E_INVALIDARG);
    }
    if args[1] != DATADIR_GET {
        return Some(E_NOTIMPL);
    }
    if clipboard_is_open(cpu) {
        return Some(CLIPBRD_E_CANT_OPEN);
    }
    let clipboard = crate::win32::user32::user(cpu).clipboard.formats.clone();
    let mut state = vec![0, 0];
    for (format, _) in clipboard {
        if u16::try_from(format).is_ok() && input::clipboard_has_global_data(cpu, format) {
            state.push(format);
        }
    }
    if state[2..].contains(&u32::from(CF_TEXT)) {
        for format in [CF_LOCALE, CF_OEMTEXT].map(u32::from) {
            if !state[2..].contains(&format) {
                state.push(format);
            }
        }
    }
    state[1] = (state.len() - 2) as u32;
    Some(return_object(cpu, args[2], ENUM_METHODS, &state))
}

/// The enumerator's saved cursor and the format list in its block.
fn enum_state(cpu: &mut Cpu, pointer: u32) -> Option<(u32, u32, u32)> {
    let size = super::size(cpu, pointer)?;
    let capacity = size.checked_sub(FORMATS)? / 4;
    let at = linear(cpu, pointer);
    let position = read_32(cpu, at + INDEX);
    let count = read_32(cpu, at + COUNT);
    (position <= count && count <= capacity).then_some((at, position, count))
}

pub(in crate::win16) fn enum_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((enumerator, position, count)) = enum_state(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let requested = args[1];
    let take = requested.min(count.saturating_sub(position));
    let fetched = output_address(cpu, args[3], 4);
    if fetched.is_none() && args[3] != 0 {
        return Some(E_INVALIDARG);
    }
    if let Some(fetched) = fetched {
        write_32(cpu, fetched, 0);
    }
    if requested == 0 {
        return Some(E_INVALIDARG);
    }
    if take != 0 {
        let Some(out) = output_address(cpu, args[2], take.saturating_mul(FORMATETC_SIZE)) else {
            return Some(E_INVALIDARG);
        };
        for i in 0..take {
            let format = read_32(cpu, enumerator + FORMATS + 4 * (position + i));
            let out = out + FORMATETC_SIZE * i;
            let mut record = [0; FORMATETC_SIZE as usize];
            record[..2].copy_from_slice(&(format as u16).to_le_bytes());
            record[6..10].copy_from_slice(&DVASPECT_CONTENT.to_le_bytes());
            record[10..14].copy_from_slice(&u32::MAX.to_le_bytes());
            record[14..18].copy_from_slice(&TYMED_HGLOBAL.to_le_bytes());
            if !poke(cpu, out, &record) {
                return Some(E_INVALIDARG);
            }
        }
        write_32(cpu, enumerator + INDEX, position + take);
        if let Some(fetched) = fetched {
            write_32(cpu, fetched, take);
        }
    }
    Some(if take == requested { S_OK } else { S_FALSE })
}

pub(in crate::win16) fn enum_skip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((enumerator, position, count)) = enum_state(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let take = args[1].min(count.saturating_sub(position));
    write_32(cpu, enumerator + INDEX, position + take);
    Some(if take == args[1] { S_OK } else { S_FALSE })
}

pub(in crate::win16) fn enum_reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((enumerator, _, _)) = enum_state(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    write_32(cpu, enumerator + INDEX, 0);
    Some(S_OK)
}

pub(in crate::win16) fn enum_clone(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((enumerator, _, count)) = enum_state(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !write_output(cpu, args[1], &[0; 4]) {
        return Some(E_INVALIDARG);
    }
    if count == 0 {
        return Some(E_OUTOFMEMORY);
    }
    let Some(bytes) = peek(cpu, enumerator + INDEX, 8 + count as usize * 4) else {
        return Some(E_INVALIDARG);
    };
    let state: Vec<_> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| u32::from_le_bytes(*word))
        .collect();
    Some(return_object(cpu, args[1], ENUM_METHODS, &state))
}
