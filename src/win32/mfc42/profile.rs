//! CWinApp's settings: SetRegistryKey, and the profile's numbers and
//! strings, in the registry under the vendor's key or, without one, in
//! the program's .INI file. See fixtures/probe-mfc42-profile and
//! fixtures/probe-mfc42-profile-write for the Windows 98 SE observations.

use super::super::registry::{self, HKEY_CURRENT_USER, Open, REG_DWORD, REG_SZ};
use super::disk::kernel;
use super::thread::{PROFILE_NAME, REGISTRY_KEY};
use super::{APP_NAME, Cpu, assign, copy_name, empty, get, msvcrt, put, state};
use crate::dosstr::from_bytes;

/// Where a machine saved by a version without the application's own field
/// has the vendor's key, a CString.
pub(super) const OLD_KEY: u32 = 0x1118;

/// GetProfileString's buffer for a string from the .INI file.
const FILE_TEXT: u32 = 4096;

/// SetRegistryKey(key) copies the key's name, and names the profile after
/// the application instead of its .INI file.
pub(super) fn set_registry_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let app = cpu.ecx();
    let vendor = msvcrt::cstr(cpu, args[0])?;
    replace_name(cpu, app.wrapping_add(REGISTRY_KEY), Some(&vendor))?;
    let name = match get(cpu, app.wrapping_add(APP_NAME)) {
        0 => None,
        name => Some(msvcrt::cstr(cpu, name)?),
    };
    replace_name(cpu, app.wrapping_add(PROFILE_NAME), name.as_deref())?;
    Some(0)
}

fn replace_name(cpu: &mut Cpu, field: u32, text: Option<&[u8]>) -> Option<()> {
    let new = match text {
        Some(text) => copy_name(cpu, text)?,
        None => 0,
    };
    let old = get(cpu, field);
    if old != 0 {
        msvcrt::heap_free(cpu, old);
    }
    put(cpu, field, new);
    Some(())
}

/// The path of the application's own key, or None if its profile is an
/// .INI file.
fn app_key(cpu: &mut Cpu) -> Option<Option<String>> {
    let app = cpu.ecx();
    // The version that kept the key in the module's state left the .INI
    // file's name in the application, so its key goes by the application's
    // name.
    let (vendor, field) = match get(cpu, app.wrapping_add(REGISTRY_KEY)) {
        0 => (get(cpu, state() + OLD_KEY), APP_NAME),
        own => (own, PROFILE_NAME),
    };
    if vendor == 0 {
        return Some(None);
    }
    let vendor = from_bytes(&msvcrt::cstr(cpu, vendor)?);
    // The program may have put another name there. Before AfxWinMain names
    // an application that has no name of its own, there is none, and the
    // sections are the vendor key's own.
    Some(Some(match get(cpu, app.wrapping_add(field)) {
        0 => format!("Software\\{vendor}"),
        name => {
            let name = from_bytes(&msvcrt::cstr(cpu, name)?);
            format!("Software\\{vendor}\\{name}")
        }
    }))
}

/// The key at `path` for the current user, made if it isn't there.
fn open_key(cpu: &mut Cpu, path: &str) -> Option<u32> {
    let registry = registry::get(cpu);
    let Open::Key(user) = registry.open(HKEY_CURRENT_USER, 0) else {
        return None;
    };
    Some(registry.create(user, path).0)
}

/// The key of `section` in the application's key `app`, both made if they
/// aren't there. A backslash at the name's start or end changes nothing,
/// but Windows refuses two in a row, and makes only the application's key.
fn section_key(cpu: &mut Cpu, app: &str, section: &str) -> Option<u32> {
    let key = open_key(cpu, app)?;
    if section.contains("\\\\") {
        return None;
    }
    Some(registry::get(cpu).create(key, section).0)
}

/// A section or an entry's name, where NULL names a key's default value.
fn name(cpu: &mut Cpu, at: u32) -> Option<String> {
    match at {
        0 => Some(String::new()),
        at => Some(from_bytes(&msvcrt::cstr(cpu, at)?)),
    }
}

/// The value of `entry` in `section` of the key `app`. The read makes a
/// section that isn't there.
fn read(cpu: &mut Cpu, app: &str, section: u32, entry: u32) -> Option<Option<Vec<u8>>> {
    let section = name(cpu, section)?;
    let entry = name(cpu, entry)?;
    let Some(key) = section_key(cpu, app, &section) else {
        return Some(None);
    };
    let value = registry::get(cpu).value(key, &entry);
    Some(value.map(|value| value.data.clone()))
}

/// Call KERNEL32's function `api` with `args` and the .INI file's name.
fn file_call(cpu: &mut Cpu, api: &str, args: &[u32]) -> Option<u32> {
    let file = get(cpu, cpu.ecx().wrapping_add(PROFILE_NAME));
    kernel(cpu, api, &[args, &[file]].concat())
}

/// GetProfileInt(section, entry, default).
pub(super) fn get_int(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(app) = app_key(cpu)? else {
        return file_call(cpu, "GetPrivateProfileIntA", &args[..3]);
    };
    // MFC reads up to four bytes even from non-DWORD entries.
    // The high bytes of short values are unspecified. Zero them.
    let mut bytes = [0; 4];
    match read(cpu, &app, args[0], args[1])? {
        Some(data) if data.len() <= bytes.len() => {
            bytes[..data.len()].copy_from_slice(&data);
            Some(u32::from_le_bytes(bytes))
        }
        _ => Some(args[2]),
    }
}

/// GetProfileString(section, entry, default), whose first argument here is
/// where the CString goes.
pub(super) fn get_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[to, section, entry, default] = args else {
        unreachable!()
    };
    let text = match app_key(cpu)? {
        Some(app) => match read(cpu, &app, section, entry)? {
            Some(data) => data.split(|&b| b == 0).next().unwrap_or_default().to_vec(),
            None if default != 0 => msvcrt::cstr(cpu, default)?,
            None => Vec::new(),
        },
        None => {
            let default = if default == 0 { empty(cpu) } else { default };
            let buffer = msvcrt::heap_alloc(cpu, FILE_TEXT)?;
            let args = [section, entry, default, buffer, FILE_TEXT];
            let read = file_call(cpu, "GetPrivateProfileStringA", &args)
                .and_then(|_| msvcrt::cstr_n(cpu, buffer, FILE_TEXT as usize));
            msvcrt::heap_free(cpu, buffer);
            read?
        }
    };
    let nil = empty(cpu);
    put(cpu, to, nil);
    assign(cpu, to, &text)
}

/// WriteProfileInt(section, entry, value).
pub(super) fn write_int(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[section, entry, value] = args else {
        unreachable!()
    };
    let Some(app) = app_key(cpu)? else {
        let text = copy_name(cpu, (value as i32).to_string().as_bytes())?;
        let written = file_call(cpu, "WritePrivateProfileStringA", &[section, entry, text]);
        msvcrt::heap_free(cpu, text);
        return written;
    };
    let data = value.to_le_bytes().to_vec();
    set(cpu, &app, section, entry, REG_DWORD, data)
}

/// WriteProfileString(section, entry, value). NULL for the value removes
/// the entry, and NULL for the entry the section, with the keys in it.
/// The result says whether there was one.
pub(super) fn write_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[section, entry, value] = args else {
        unreachable!()
    };
    let Some(app) = app_key(cpu)? else {
        return file_call(cpu, "WritePrivateProfileStringA", args);
    };
    if entry != 0 && value != 0 {
        let mut data = msvcrt::cstr(cpu, value)?;
        data.push(0);
        return set(cpu, &app, section, entry, REG_SZ, data);
    }
    let null = section == 0;
    let section = name(cpu, section)?;
    let removed = if entry == 0 {
        // This makes the application's key, but not the section.
        let Some(key) = open_key(cpu, &app) else {
            return Some(0);
        };
        // An empty name or a lone backslash stands for the application's
        // own key, but RegDeleteKey refuses NULL, a name after a backslash
        // and two backslashes in a row.
        let section = if section == "\\" { "" } else { &section };
        let refused = null || section.starts_with('\\') || section.contains("\\\\");
        let registry = registry::get(cpu);
        let found = if refused {
            None
        } else {
            registry.find(key, section)
        };
        if let Some(section) = found {
            registry.delete(section);
        }
        found.is_some()
    } else {
        let entry = name(cpu, entry)?;
        let Some(key) = section_key(cpu, &app, &section) else {
            return Some(0);
        };
        registry::get(cpu).delete_value(key, &entry)
    };
    registry::save(cpu);
    Some(u32::from(removed))
}

fn set(
    cpu: &mut Cpu,
    app: &str,
    section: u32,
    entry: u32,
    kind: u32,
    data: Vec<u8>,
) -> Option<u32> {
    let section = name(cpu, section)?;
    let entry = name(cpu, entry)?;
    let Some(key) = section_key(cpu, app, &section) else {
        return Some(0);
    };
    registry::get(cpu).set_value(key, &entry, kind, data);
    registry::save(cpu);
    Some(1)
}
