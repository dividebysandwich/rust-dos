//! SHFOLDER.DLL: SHGetFolderPath for shells that don't have it, as
//! Windows 98 SE ships it (version 5.00.2614.3500, from Internet Explorer
//! 5). Windows 95 has it only once Internet Explorer 5, or a program's
//! setup that brings it, is installed, so it is there under Windows 98
//! alone (`loader::from_windows_98`).
//!
//! Programs of the 2000s import it to find where to keep their saved
//! games and settings: Need for Speed Underground 2's SPEED2.EXE imports
//! SHGetFolderPathA, and without the DLL it didn't start.
//!
//! Windows 98 SE's SHELL32 (4.72) has no SHGetFolderPath of its own, so
//! the DLL does the work itself. It asks the shell's
//! SHGetSpecialFolderPathA for the folders below 1Ch, the shell's own.
//! It keeps a table of the newer ones: Local AppData (1Ch), the Internet
//! cache, cookies and history (20h to 22h), Common AppData (23h), My
//! Pictures (27h) and Common Documents (2Eh). Each has a value in the
//! "User Shell Folders" or "Shell Folders" key, of the current user or
//! of the machine for the common ones, and a default path when neither
//! has one. Windows (24h), System (25h) and Program Files (26h) come
//! from the system. Any other folder fails with E_INVALIDARG.

use super::registry::{self, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, Open, REG_EXPAND_SZ, REG_SZ};
use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "SHFOLDER.DLL",
    base: 0xBF3A_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

const fn stdcall(
    name: &'static str,
    ordinal: u16,
    args: u8,
    handler: super::stubs::Handler,
) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// The functions, with Windows 98 SE's ordinals. Append only (see
/// `stubs`).
static APIS: &[Api] = &[
    stdcall("SHGetFolderPathA", 1, 5, sh_get_folder_path_a),
    stdcall("SHGetFolderPathW", 2, 5, sh_get_folder_path_w),
];

const S_OK: u32 = 0;
const S_FALSE: u32 = 1;
const E_INVALIDARG: u32 = 0x8007_0057;
const MAX_PATH: u32 = 260;

/// CSIDL_FLAG_CREATE: make the folder if it isn't there.
const FLAG_CREATE: u32 = 0x8000;

const SHELL_FOLDERS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders";
const USER_SHELL_FOLDERS: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders";

/// A folder of the DLL's table: its CSIDL, the registry root of its
/// Shell Folders keys, its value there, and its path when neither key
/// has the value. These are the paths of Windows 98 SE's DLL on a
/// machine without user profiles: under the Windows folder, and the
/// common ones under its All Users.
struct Entry {
    csidl: u32,
    root: u32,
    value: &'static str,
    default: Default,
}

enum Default {
    Path(&'static str),
    /// My Pictures: inside My Documents (CSIDL_PERSONAL), made if it
    /// isn't there.
    InPersonal(&'static str),
}

static TABLE: &[Entry] = &[
    Entry {
        csidl: 0x1C,
        root: HKEY_CURRENT_USER,
        value: "Local AppData",
        default: Default::Path("C:\\WINDOWS\\Local Settings\\Application Data"),
    },
    Entry {
        csidl: 0x23,
        root: HKEY_LOCAL_MACHINE,
        value: "Common AppData",
        default: Default::Path("C:\\WINDOWS\\All Users\\Application Data"),
    },
    Entry {
        csidl: 0x27,
        root: HKEY_CURRENT_USER,
        value: "My Pictures",
        default: Default::InPersonal("My Pictures"),
    },
    Entry {
        csidl: 0x2E,
        root: HKEY_LOCAL_MACHINE,
        value: "Common Documents",
        default: Default::Path("C:\\WINDOWS\\All Users\\Documents"),
    },
];

/// SHGetFolderPathA(hwnd, csidl, token, flags, path): the path of the
/// special folder `csidl` in `path`, MAX_PATH bytes. S_OK with the path;
/// S_FALSE and an empty string for a folder of the table that isn't
/// there and wasn't asked to be made; E_INVALIDARG for a `path` that
/// can't take MAX_PATH bytes, a token or flags that aren't 0, or a folder
/// the DLL doesn't know.
fn sh_get_folder_path_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_, csidl, token, flags, out] = args else {
        unreachable!()
    };
    if !writable(cpu, out, MAX_PATH) {
        return Some(E_INVALIDARG);
    }
    let (result, path) = folder_path(cpu, csidl, token, flags);
    let mut bytes = crate::dosstr::to_bytes(&path);
    bytes.truncate(MAX_PATH as usize - 1);
    bytes.push(0);
    cpu.bus.guest_write_bytes(out, &bytes);
    Some(result)
}

/// SHGetFolderPathW: the same, with MAX_PATH UTF-16 characters at
/// `path`.
fn sh_get_folder_path_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_, csidl, token, flags, out] = args else {
        unreachable!()
    };
    if !writable(cpu, out, 2 * MAX_PATH) {
        return Some(E_INVALIDARG);
    }
    let (result, path) = folder_path(cpu, csidl, token, flags);
    let mut units: Vec<u16> = crate::dosstr::to_bytes(&path)
        .iter()
        .map(|&b| b as u16)
        .collect();
    units.truncate(MAX_PATH as usize - 1);
    units.push(0);
    for (i, unit) in units.iter().enumerate() {
        cpu.bus.guest_write_16(out + 2 * i as u32, *unit);
    }
    Some(result)
}

/// Whether `len` bytes at `at` can be written (IsBadWritePtr's test).
fn writable(cpu: &Cpu, at: u32, len: u32) -> bool {
    at != 0 && super::kernel32::virtual_memory::allows(cpu, at, len, true)
}

/// What SHGetFolderPath gives for `csidl`: its result and the path, empty
/// on failure.
fn folder_path(cpu: &mut Cpu, csidl: u32, token: u32, flags: u32) -> (u32, String) {
    let create = csidl & FLAG_CREATE != 0;
    let csidl = csidl & !FLAG_CREATE;
    if token != 0 || flags != 0 {
        return (E_INVALIDARG, String::new());
    }
    // The shell's folders: SHGetSpecialFolderPathA, which makes them.
    if csidl < 0x1C
        && let Some(path) = super::shell32::special_folder_path(cpu, csidl)
    {
        return (S_OK, path);
    }
    match csidl {
        // The cache, cookies and history, which Internet Explorer has
        // made, in the shell's Shell Folders values.
        0x20..=0x22 => match super::shell32::special_folder_path(cpu, csidl) {
            Some(path) => (S_OK, path),
            None => (E_INVALIDARG, String::new()),
        },
        0x24 => (S_OK, super::loader::WINDOWS_DIR.to_string()),
        0x25 => (S_OK, super::loader::SYSTEM_DIR.to_string()),
        0x26 => match program_files(cpu) {
            Some(path) => (S_OK, path),
            None => (S_FALSE, String::new()),
        },
        _ => match TABLE.iter().find(|e| e.csidl == csidl) {
            Some(entry) => table_folder(cpu, entry, create),
            None => (E_INVALIDARG, String::new()),
        },
    }
}

/// A folder of the table: its path from the registry or its default.
/// One that isn't there is made if `create` asks, and is otherwise
/// S_FALSE with no path. The path found is written to the Shell Folders
/// key, as Windows 98 SE's DLL does.
fn table_folder(cpu: &mut Cpu, entry: &Entry, create: bool) -> (u32, String) {
    let path = match registered(cpu, entry.root, entry.value) {
        Some(path) => path,
        None => match entry.default {
            Default::Path(path) => path.to_string(),
            Default::InPersonal(name) => {
                let Some(personal) = super::shell32::special_folder_path(cpu, 0x05) else {
                    return (S_FALSE, String::new());
                };
                format!("{}\\{name}", personal.trim_end_matches('\\'))
            }
        },
    };
    if super::kernel32::files::attributes(cpu, &path).is_err() {
        if !create {
            return (S_FALSE, String::new());
        }
        super::shell32::make_directories(cpu, &path);
        if let Err(error) = super::kernel32::files::attributes(cpu, &path) {
            return (0x8007_0000 | (error & 0xFFFF), String::new());
        }
    }
    let registry = registry::get(cpu);
    if let Open::Key(root) = registry.open(entry.root, 0) {
        let (key, _) = registry.create(root, SHELL_FOLDERS);
        let mut data = crate::dosstr::to_bytes(&path);
        data.push(0);
        registry.set_value(key, entry.value, REG_SZ, data);
    }
    (S_OK, path)
}

/// The folder `value` names under `root`: in User Shell Folders, with
/// its environment variables expanded, or else in Shell Folders.
fn registered(cpu: &mut Cpu, root: u32, value: &str) -> Option<String> {
    let found = {
        let registry = registry::get(cpu);
        let Open::Key(root) = registry.open(root, 0) else {
            return None;
        };
        [USER_SHELL_FOLDERS, SHELL_FOLDERS].iter().find_map(|path| {
            let key = registry.find(root, path)?;
            let v = registry.value(key, value)?;
            let text = v.text();
            ((v.kind == REG_SZ || v.kind == REG_EXPAND_SZ) && !text.is_empty())
                .then_some((v.kind, text))
        })
    };
    let (kind, text) = found?;
    Some(if kind == REG_EXPAND_SZ {
        super::kernel32::files::expand(cpu, &text)
    } else {
        text
    })
}

/// ProgramFilesDir under HKEY_LOCAL_MACHINE's CurrentVersion key.
fn program_files(cpu: &mut Cpu) -> Option<String> {
    let registry = registry::get(cpu);
    let Open::Key(root) = registry.open(HKEY_LOCAL_MACHINE, 0) else {
        return None;
    };
    let key = registry.find(root, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion")?;
    let v = registry.value(key, "ProgramFilesDir")?;
    let text = v.text();
    (v.kind == REG_SZ && !text.is_empty()).then_some(text)
}
