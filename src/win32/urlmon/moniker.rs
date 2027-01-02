//! URL monikers: CreateURLMoniker and their methods, but for
//! BindToStorage (bind.rs). A moniker's block has its references and the
//! address of its name (name.rs), in memory of the task allocator.

use super::callback::{QUERY_INTERFACE, RELEASE, is_object};
use super::{
    FN_LOAD, FN_NAVIGATE, FN_SAVE, dll_index, failed, method, name, reach, task_string, vtable,
};
use crate::cpu::Cpu;
use crate::win32::com::{
    self, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_OUTOFMEMORY, E_POINTER, Guid, IID_IUNKNOWN,
    S_FALSE, S_OK,
};
use crate::win32::kernel32;
use crate::win32::ole32;
use crate::win32::task::{self, Next, Task};

const E_FAIL: u32 = 0x8000_4005;
const MK_E_NEEDGENERIC: u32 = 0x8004_01E2;
const MK_E_UNAVAILABLE: u32 = 0x8004_01E3;
const MK_E_SYNTAX: u32 = 0x8004_01E4;
const MK_E_NOINVERSE: u32 = 0x8004_01EC;
const MK_S_REDUCED_TO_SELF: u32 = 0x0004_01E2;
const MK_S_HIM: u32 = 0x0004_01E5;
/// IsSystemMoniker's answer.
const MKSYS_URLMONIKER: u32 = 6;

const CLSID_URLMONIKER: Guid = Guid::new(
    0x79EA_C9E0,
    0xBAF9,
    0x11CE,
    [0x8C, 0x82, 0x00, 0xAA, 0x00, 0x4B, 0xA9, 0x0B],
);
const IID_IASYNCMONIKER: Guid = Guid::new(
    0x79EA_C9D3,
    0xBAF9,
    0x11CE,
    [0x8C, 0x82, 0x00, 0xAA, 0x00, 0x4B, 0xA9, 0x0B],
);
/// IMoniker, IPersist and IPersistStream.
const IID_IMONIKER: Guid = Guid::new(0xF, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IPERSIST: Guid = Guid::new(0x10C, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IPERSISTSTREAM: Guid = Guid::new(0x109, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IOLEOBJECT: Guid = Guid::new(0x112, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

const REFS: u32 = com::HEADER;
const NAME: u32 = com::HEADER + 4;

// Places in the vtables of IStream and IMoniker.
const READ: u32 = 3;
const WRITE: u32 = 4;
const GET_DISPLAY_NAME: u32 = 20;

/// The most bytes of a name that Load reads.
const MAX_SAVED: u32 = 0x1_0000;

/// The name of the moniker `this`, if it is one of these.
pub fn name_of(cpu: &mut Cpu, this: u32) -> Option<String> {
    let (v, _) = com::interface_of(cpu, dll_index(), this)?;
    if v != vtable("IUrlMoniker") {
        return None;
    }
    let at = cpu.bus.guest_read_32(this + NAME);
    Some(String::from_utf16_lossy(&kernel32::read_wide_string(
        cpu, at,
    )?))
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// The name for the URL `url`, relative to `base` if there is one.
fn make_name(base: Option<&str>, url: &[u16]) -> Option<String> {
    let url = String::from_utf16_lossy(url);
    match base {
        Some(base) => name::relative(base, &url),
        None => name::absolute(&url),
    }
}

/// A new moniker named `name` at `out`, which can be written.
fn give(cpu: &mut Cpu, name: &str, out: u32) -> u32 {
    let Some(text) = task_string(cpu, &units(name)) else {
        return E_OUTOFMEMORY;
    };
    let Some(at) = com::new_interface(cpu, dll_index(), vtable("IUrlMoniker"), 0, 8) else {
        ole32::task_free(cpu, text);
        return E_OUTOFMEMORY;
    };
    cpu.bus.guest_write_32(at + REFS, 1);
    cpu.bus.guest_write_32(at + NAME, text);
    com::write_out(cpu, out, at);
    S_OK
}

/// CreateURLMoniker(base, url, out). A base that isn't a URL moniker
/// counts as none.
pub fn create_url_moniker(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[base, url, out] = args else {
        unreachable!()
    };
    if url == 0 || out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(E_INVALIDARG);
    }
    let url = kernel32::read_wide_string(cpu, url)?;
    let base = name_of(cpu, base);
    if cpu.bus.guest_faulted() {
        return None;
    }
    com::write_out(cpu, out, 0);
    Some(match make_name(base.as_deref(), &url) {
        Some(name) => give(cpu, &name, out),
        None => MK_E_SYNTAX,
    })
}

pub fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if !com::write_out(cpu, out, 0) {
        return Some(E_POINTER);
    }
    let known = [
        IID_IUNKNOWN,
        IID_IMONIKER,
        IID_IPERSIST,
        IID_IPERSISTSTREAM,
        IID_IASYNCMONIKER,
    ];
    match Guid::read(cpu, iid) {
        Some(iid) if known.contains(&iid) && name_of(cpu, this).is_some() => {
            add_ref(cpu, &[this]);
            com::write_out(cpu, out, this);
            Some(S_OK)
        }
        _ => Some(E_NOINTERFACE),
    }
}

pub fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if name_of(cpu, args[0]).is_none() {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(args[0] + REFS) + 1;
    cpu.bus.guest_write_32(args[0] + REFS, refs);
    Some(refs)
}

pub fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if name_of(cpu, this).is_none() {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS).saturating_sub(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    if refs == 0 {
        let name = cpu.bus.guest_read_32(this + NAME);
        ole32::task_free(cpu, name);
        com::free_interface(cpu, this);
    }
    Some(refs)
}

pub fn get_class_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(match CLSID_URLMONIKER.write(cpu, args[1]) {
        true => S_OK,
        false => E_INVALIDARG,
    })
}

/// IsDirty: S_OK, which means it is.
pub fn is_dirty(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

/// What Save writes: the bytes of the name with its 0, and those.
fn saved(name: &str) -> Vec<u8> {
    let text: Vec<u8> = units(name)
        .iter()
        .chain([&0])
        .flat_map(|c| c.to_le_bytes())
        .collect();
    [&(text.len() as u32).to_le_bytes()[..], &text].concat()
}

/// GetSizeMax(this, size (64 bits)).
pub fn get_size_max(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out] = args else { unreachable!() };
    let Some(name) = name_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 || !cpu.bus.guest_probe(out, 8, true) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_32(out, saved(&name).len() as u32);
    cpu.bus.guest_write_32(out + 4, 0);
    Some(S_OK)
}

/// Save(this, stream, clear dirty).
pub fn save(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, stream, _] = args else {
        unreachable!()
    };
    let Some(name) = name_of(cpu, this).filter(|_| is_object(cpu, stream, WRITE)) else {
        return Some(E_INVALIDARG);
    };
    let size = saved(&name).len() as u32;
    if !reach(cpu, size, 4) {
        return None;
    }
    task::start(cpu, task::URLMON, vec![FN_SAVE, this, stream, size], size)
}

pub fn save_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.step != 0 {
        return Next::Done(if failed(value) { value } else { S_OK });
    }
    let bytes = name_of(cpu, t.var(1)).map(|name| saved(&name));
    cpu.bus
        .guest_write_bytes(t.scratch, &bytes.unwrap_or_default());
    method(cpu, t.var(2), WRITE, &[t.scratch, t.var(3), 0], 1)
}

/// Load(this, stream): the name that Save wrote, in place of this one's.
pub fn load(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, stream] = args else {
        unreachable!()
    };
    if name_of(cpu, this).is_none() || !is_object(cpu, stream, READ) {
        return Some(E_INVALIDARG);
    }
    if !reach(cpu, 8, 4) {
        return None;
    }
    task::start(cpu, task::URLMON, vec![FN_LOAD, this, stream, 0, 0], 8)
}

/// Its steps. Variables: 1 the moniker, 2 the stream, 3 the new name, 4
/// its bytes. The scratch space has the count and what Read read.
pub fn load_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let s = t.scratch;
    let (stream, done) = (t.var(2), cpu.bus.guest_read_32(s + 4));
    match t.step {
        0 => method(cpu, stream, READ, &[s, 4, s + 4], 1),
        1 => {
            let size = cpu.bus.guest_read_32(s);
            if failed(value) || done != 4 || size > MAX_SAVED {
                return Next::Done(if failed(value) { value } else { E_FAIL });
            }
            let at = ole32::task_alloc(cpu, size + 2);
            if at == 0 {
                return Next::Done(E_OUTOFMEMORY);
            }
            cpu.bus.guest_fill(at, size as usize + 2, 0);
            t.set(3, at);
            t.set(4, size);
            method(cpu, stream, READ, &[at, size, s + 4], 2)
        }
        _ => {
            if failed(value) || done != t.var(4) || name_of(cpu, t.var(1)).is_none() {
                ole32::task_free(cpu, t.var(3));
                return Next::Done(if failed(value) { value } else { E_FAIL });
            }
            let old = cpu.bus.guest_read_32(t.var(1) + NAME);
            cpu.bus.guest_write_32(t.var(1) + NAME, t.var(3));
            ole32::task_free(cpu, old);
            Next::Done(S_OK)
        }
    }
}

/// BindToObject(this, context, left, iid, out): not done here. Windows
/// makes an object of the class that the file's type names.
pub fn bind_to_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    crate::win32::log_stand_in(
        cpu,
        "URLMON.DLL",
        "IMoniker::BindToObject",
        "makes no object of a URL and fails",
    );
    com::write_out(cpu, args[4], 0);
    Some(E_NOTIMPL)
}

/// Reduce(this, context, how far, left, out): itself.
pub fn reduce(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, _, _, _, out] = args else {
        unreachable!()
    };
    if !com::write_out(cpu, out, this) {
        return Some(E_INVALIDARG);
    }
    add_ref(cpu, &[this]);
    Some(MK_S_REDUCED_TO_SELF)
}

/// ComposeWith(this, right, only if not generic, out): a URL moniker on
/// the right is taken relative to this one. Another gives a generic
/// composite on Windows, which the built-in OLE32 doesn't have.
pub fn compose_with(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, right, only, out] = args else {
        unreachable!()
    };
    let Some(base) = name_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if right == 0 || !com::write_out(cpu, out, 0) {
        return Some(E_INVALIDARG);
    }
    Some(match name_of(cpu, right) {
        Some(url) => match make_name(Some(&base), &units(&url)) {
            Some(name) => give(cpu, &name, out),
            None => MK_E_SYNTAX,
        },
        None if only != 0 => MK_E_NEEDGENERIC,
        None => E_NOTIMPL,
    })
}

/// Enum(this, forward, out): null, as it has no parts.
pub fn enumerate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(match com::write_out(cpu, args[2], 0) {
        true => S_OK,
        false => E_INVALIDARG,
    })
}

/// IsEqual(this, other): a URL moniker of the same name, in the same case.
pub fn is_equal(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, other] = args else { unreachable!() };
    if other == 0 {
        return Some(E_INVALIDARG);
    }
    let (name, other) = (name_of(cpu, this), name_of(cpu, other));
    Some(if name.is_some() && name == other {
        S_OK
    } else {
        S_FALSE
    })
}

/// Hash(this, out): the same for equal monikers. How Windows computes its
/// values isn't known, and these are others.
pub fn hash(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(name) = name_of(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let hash = units(&name).iter().fold(0u32, |hash, &unit| {
        hash.wrapping_mul(0x0100_0193) ^ u32::from(unit)
    });
    Some(match com::write_out(cpu, args[1], hash) {
        true => S_OK,
        false => E_INVALIDARG,
    })
}

/// IsRunning(this, context, left, newly running).
pub fn is_running(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, context, _, newly] = args else {
        unreachable!()
    };
    if context == 0 {
        return Some(E_INVALIDARG);
    }
    match newly {
        0 => Some(S_FALSE),
        newly => is_equal(cpu, &[this, newly]),
    }
}

pub fn get_time_of_last_change(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(MK_E_UNAVAILABLE)
}

pub fn inverse(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(MK_E_NOINVERSE)
}

pub fn common_prefix_with(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    com::write_out(cpu, args[2], 0);
    Some(E_NOTIMPL)
}

/// RelativePathTo(this, other, out): the other moniker itself, which is
/// always an answer. Windows makes a relative one for some.
pub fn relative_path_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_, other, out] = args else {
        unreachable!()
    };
    if !com::write_out(cpu, out, 0) || name_of(cpu, other).is_none() {
        return Some(E_INVALIDARG);
    }
    add_ref(cpu, &[other]);
    com::write_out(cpu, out, other);
    Some(MK_S_HIM)
}

/// GetDisplayName(this, context, left, out).
pub fn get_display_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, _, _, out] = args else {
        unreachable!()
    };
    let Some(name) = name_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if !com::write_out(cpu, out, 0) {
        return Some(E_INVALIDARG);
    }
    let Some(text) = task_string(cpu, &units(&name)) else {
        return Some(E_OUTOFMEMORY);
    };
    com::write_out(cpu, out, text);
    Some(S_OK)
}

/// ParseDisplayName(this, context, left, name, eaten, out): a moniker of
/// the name relative to this one.
pub fn parse_display_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, _, _, text, eaten, out] = args else {
        unreachable!()
    };
    if text == 0 || eaten == 0 || out == 0 {
        return Some(E_INVALIDARG);
    }
    let Some(base) = name_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let text = kernel32::read_wide_string(cpu, text)?;
    if !cpu.bus.guest_probe(eaten, 4, true) || !cpu.bus.guest_probe(out, 4, true) {
        return None;
    }
    com::write_out(cpu, out, 0);
    let Some(name) = make_name(Some(&base), &text) else {
        return Some(MK_E_SYNTAX);
    };
    com::write_out(cpu, eaten, text.len() as u32);
    Some(give(cpu, &name, out))
}

pub fn is_system_moniker(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(match com::write_out(cpu, args[1], MKSYS_URLMONIKER) {
        true => S_OK,
        false => E_INVALIDARG,
    })
}

/// HlinkSimpleNavigateToMoniker(moniker, location, text, object, context,
/// callback, flags, reserved): S_OK, or E_FAIL for a file that isn't there.
/// Windows shows the address in Internet Explorer, a text too, and starts no
/// program that it names. The built-in Windows has no browser until one is
/// installed, so the program that the registry has for the address or for
/// the file's type opens it. A place in a file, after a `#` or as the
/// location, isn't passed on, and the callback isn't used. Windows also asks
/// the object's site for the browser that it is in.
pub fn navigate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[moniker, _, _, object, context, ..] = args else {
        unreachable!()
    };
    if moniker == 0 {
        return Some(E_INVALIDARG);
    }
    if !reach(cpu, 20, 4) {
        return None;
    }
    let vars = vec![FN_NAVIGATE, moniker, object, context];
    task::start(cpu, task::URLMON, vars, 20)
}

/// FILE_ATTRIBUTE_DIRECTORY.
const DIRECTORY: u32 = 0x10;

/// The files that the shell would start and a browser doesn't. Of these the
/// probe tried an .exe.
const PROGRAMS: [&str; 6] = ["exe", "com", "bat", "pif", "scr", "lnk"];

/// Its steps. The scratch space has an object's or a string's address and
/// IOleObject's IID.
pub fn navigate_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let s = t.scratch;
    let (moniker, object, context) = (t.var(1), t.var(2), t.var(3));
    let found = cpu.bus.guest_read_32(s);
    match t.step {
        0 if object != 0 => {
            IID_IOLEOBJECT.write(cpu, s + 4);
            method(cpu, object, QUERY_INTERFACE, &[s + 4, s], 1)
        }
        1 if value == S_OK && found != 0 => method(cpu, found, RELEASE, &[], 2),
        0..=2 => {
            cpu.bus.guest_write_32(s, 0);
            method(cpu, moniker, GET_DISPLAY_NAME, &[context, 0, s], 3)
        }
        _ => {
            if failed(value) || found == 0 {
                return Next::Done(if failed(value) { value } else { E_FAIL });
            }
            let name = kernel32::read_wide_string(cpu, found).unwrap_or_default();
            ole32::task_free(cpu, found);
            let mut name = crate::dosstr::from_bytes(&kernel32::wide_to_ansi(cpu, &name));
            if let Some(path) = name.strip_prefix(name::FILE) {
                let path = match name::has_drive(path) {
                    true => path.replacen('|', ":", 1),
                    false => path.to_string(),
                };
                let attributes = |cpu: &mut Cpu, p: &str| kernel32::files::attributes(cpu, p).ok();
                let path = if attributes(cpu, &path).is_some() {
                    path
                } else {
                    // A place can have a `\` in it, and a folder has none.
                    let is_file = |at: &usize| {
                        attributes(cpu, &path[..*at]).is_some_and(|a| a & DIRECTORY == 0)
                    };
                    match path.match_indices('#').map(|(at, _)| at).find(is_file) {
                        Some(at) => path[..at].to_string(),
                        None => return Next::Done(E_FAIL),
                    }
                };
                name = path.clone();
                let extension = path.rsplit_once('.').map_or("", |(_, e)| e);
                if PROGRAMS.iter().any(|p| p.eq_ignore_ascii_case(extension)) {
                    let line = format!("[W32] URLMON: the program {path} isn't started");
                    cpu.bus.log_string(&line);
                    return Next::Done(S_OK);
                }
            }
            match crate::win32::shell32::start(cpu, &name, "", 1) {
                Ok(Some(process)) => kernel32::files::close(cpu, process),
                Ok(None) => {}
                Err(error) => {
                    let line = format!("[W32] URLMON: nothing opens the address {name} ({error})");
                    cpu.bus.log_string(&line);
                }
            }
            Next::Done(S_OK)
        }
    }
}
