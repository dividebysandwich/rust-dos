//! File monikers in the Win16 OLE task allocator.

use super::object::{
    E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, add_ref, output_address, return_object, write_output,
};
use super::{CO_E_NOTINITIALIZED, ole_guid, read_guid, task_block, task_initialized_com};
use crate::cpu::Cpu;
use crate::win16::{builtin, linear, peek, read_32, selector_base, win16_ref};
use crate::win32::com::{S_FALSE, S_OK};
use crate::win32::kernel32::path::current_directory;
use crate::win32::nls;

const CLASS_FILE_MONIKER: u32 = 0x303;
const MKSYS_FILEMONIKER: u32 = 2;
const NAME_LENGTH: u32 = 8;
const NAME: u32 = 12;
const UNSUPPORTED: &str = "FileMonikerUnsupported";

// The IMoniker vtable begins with IUnknown and IPersistStream.
const METHODS: &[&str] = &[
    "FileMonikerQueryInterface",
    "ClipboardAddRef",
    "ClipboardRelease",
    "FileMonikerGetClassID",
    "FileMonikerIsDirty",
    UNSUPPORTED, // Load
    UNSUPPORTED, // Save
    "FileMonikerGetSizeMax",
    UNSUPPORTED, // BindToObject
    UNSUPPORTED, // BindToStorage
    UNSUPPORTED, // Reduce
    UNSUPPORTED, // ComposeWith
    UNSUPPORTED, // Enum
    "FileMonikerIsEqual",
    "FileMonikerHash",
    UNSUPPORTED, // IsRunning
    UNSUPPORTED, // GetTimeOfLastChange
    UNSUPPORTED, // Inverse
    UNSUPPORTED, // CommonPrefixWith
    UNSUPPORTED, // RelativePathTo
    "FileMonikerGetDisplayName",
    UNSUPPORTED, // ParseDisplayName
    "FileMonikerIsSystemMoniker",
];

fn normalize(cpu: &Cpu, name: &str) -> String {
    let mut name = name.replace('/', r"\");
    if let [drive, b':', ..] = name.as_bytes()
        && drive.is_ascii_alphabetic()
        && !name[2..].starts_with('\\')
    {
        let cwd = current_directory(cpu, drive.to_ascii_uppercase() - b'A');
        name = format!(r"{}\{}", cwd.trim_end_matches('\\'), &name[2..]);
    }
    let rooted = name.starts_with('\\')
        || (name.as_bytes().get(1) == Some(&b':') && name[2..].starts_with('\\'));
    let prefix_len = if name.starts_with(r"\\") {
        name.match_indices('\\')
            .nth(3)
            .map_or(name.len(), |(i, _)| i + 1)
    } else if name.starts_with('\\') {
        1
    } else if rooted {
        3
    } else {
        0
    };
    let (prefix, rest) = name.split_at(prefix_len);
    let mut parts = Vec::new();
    for piece in rest.split('\\') {
        match piece {
            "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            ".." if rooted => {}
            _ => parts.push(piece),
        }
    }
    format!("{}{}", prefix, parts.join(r"\"))
}

fn path_bytes(cpu: &Cpu, ptr: u32) -> Option<Vec<u8>> {
    let (base, limit, _) = selector_base(cpu, (ptr >> 16) as u16)?;
    let offset = ptr & 0xFFFF;
    let available = limit.min(0xFFFF).checked_sub(offset)? as usize + 1;
    let process = win16_ref(cpu)?;
    let bytes = crate::win32::loader::peek_string(
        &cpu.bus,
        &process.memory,
        base.checked_add(offset)?,
        available,
    )?;
    (bytes.len() < available).then_some(bytes)
}

pub(in crate::win16) fn create_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[path, out] = args else { unreachable!() };
    if !task_initialized_com(cpu) {
        return Some(CO_E_NOTINITIALIZED);
    }
    if !write_output(cpu, out, &[0; 4]) {
        return Some(E_INVALIDARG);
    }
    let Some(path) = path_bytes(cpu, path) else {
        return Some(E_INVALIDARG);
    };
    let ansi = nls::ansi(cpu);
    let name = normalize(cpu, &String::from_utf16_lossy(&ansi.decode(&path)));
    let units: Vec<_> = name.encode_utf16().collect();
    let name = ansi.encode(&units);
    let mut state = vec![name.len() as u32];
    for chunk in name.chunks(4) {
        let mut bytes = [0; 4];
        bytes[..chunk.len()].copy_from_slice(chunk);
        state.push(u32::from_le_bytes(bytes));
    }
    Some(return_object(cpu, out, METHODS, &state))
}

fn read_name(cpu: &mut Cpu, object: u32) -> Option<Vec<u8>> {
    let size = super::size(cpu, object)?;
    let at = linear(cpu, object);
    let vtable = read_32(cpu, at);
    let query_slot = output_address(cpu, vtable, 4)?;
    let kernel = builtin::find("KERNEL")?;
    let query = builtin::stub_address(cpu, kernel, METHODS[0])?;
    if read_32(cpu, query_slot) != query {
        return None;
    }
    let len = read_32(cpu, at + NAME_LENGTH);
    (len <= size.checked_sub(NAME)?)
        .then(|| peek(cpu, at + NAME, len as usize))
        .flatten()
}

pub(in crate::win16) fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if !write_output(cpu, out, &[0; 4]) {
        return Some(E_INVALIDARG);
    }
    let Some(iid) = output_address(cpu, iid, 16) else {
        return Some(E_INVALIDARG);
    };
    let guid = read_guid(cpu, iid);
    if ![0, 0xF, 0x109, 0x10C]
        .into_iter()
        .any(|id| guid == ole_guid(id))
    {
        return Some(E_NOINTERFACE);
    }
    if add_ref(cpu, &[this]) == Some(0) {
        return Some(E_INVALIDARG);
    }
    if write_output(cpu, out, &this.to_le_bytes()) {
        Some(S_OK)
    } else {
        super::object::release(cpu, &[this]);
        Some(E_INVALIDARG)
    }
}

pub(in crate::win16) fn get_class_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(write_value(cpu, args[1], &ole_guid(CLASS_FILE_MONIKER)))
}

pub(in crate::win16) fn is_dirty(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_FALSE)
}

fn parent_prefix(mut name: &[u8]) -> (u32, &[u8]) {
    let mut levels = 0;
    while let Some(rest) = name.strip_prefix(br"..\") {
        levels += 1;
        name = rest;
    }
    (levels, name)
}

pub(in crate::win16) fn get_size_max(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(name) = read_name(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let (_, name) = parent_prefix(&name);
    let size = 56 + 4 * name.len() as u64;
    Some(write_value(cpu, args[1], &size.to_le_bytes()))
}

fn upper_name(cpu: &Cpu, bytes: &[u8]) -> Vec<u16> {
    nls::ansi(cpu)
        .decode(bytes)
        .into_iter()
        .map(nls::uppercase_unit)
        .collect()
}

pub(in crate::win16) fn is_equal(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (Some(a), Some(b)) = (read_name(cpu, args[0]), read_name(cpu, args[1])) else {
        return Some(S_FALSE);
    };
    Some(if upper_name(cpu, &a) == upper_name(cpu, &b) {
        S_OK
    } else {
        S_FALSE
    })
}

pub(in crate::win16) fn hash(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(name) = read_name(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let (levels, rest) = parent_prefix(&name);
    let hash = upper_name(cpu, rest)
        .into_iter()
        .fold(0u32, |hash, c| hash.wrapping_mul(3) ^ u32::from(c))
        .wrapping_add(levels);
    Some(write_value(cpu, args[1], &hash.to_le_bytes()))
}

pub(in crate::win16) fn get_display_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, bind, _, out] = args else {
        unreachable!()
    };
    if bind == 0 || !write_output(cpu, out, &[0; 4]) {
        return Some(E_INVALIDARG);
    }
    let Some(mut name) = read_name(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    name.push(0);
    task_block(cpu, out, &name)
}

pub(in crate::win16) fn is_system_moniker(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(write_value(cpu, args[1], &MKSYS_FILEMONIKER.to_le_bytes()))
}

fn write_value(cpu: &mut Cpu, out: u32, bytes: &[u8]) -> u32 {
    if write_output(cpu, out, bytes) {
        S_OK
    } else {
        E_INVALIDARG
    }
}

pub(in crate::win16) fn unsupported(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(E_NOTIMPL)
}
