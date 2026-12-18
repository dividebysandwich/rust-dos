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
//! Pictures (27h) and Common Documents (2Eh). Each can have a value in
//! the "User Shell Folders" key, of the current user or of the machine
//! for the common ones, and has a default path for when it hasn't. The
//! DLL reads no "Shell Folders" value, and writes the path it found
//! there. Windows (24h), System (25h) and Program Files (26h) come from
//! the system. Any other folder fails with E_INVALIDARG.
//!
//! Windows Installer 1.2 installs a newer SHFOLDER.DLL (5.0.2919.200) in
//! the system folder, and Windows Installer then asks it for the
//! Administrative Tools folders. The built-in DLL is the one that runs,
//! so when the file Windows would load is newer, it answers as that
//! version does (`fixtures/probe-shfolder-versions`): Common Files (2Bh)
//! from the registry's CommonFilesDir, Common Administrative Tools (2Fh)
//! and Administrative Tools (30h) from its table, and any token and
//! flags ignored.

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
/// HRESULT_FROM_WIN32(ERROR_PATH_NOT_FOUND).
const E_PATH_NOT_FOUND: u32 = 0x8007_0003;
/// HRESULT_FROM_WIN32(ERROR_ENVVAR_NOT_FOUND).
const E_ENVVAR_NOT_FOUND: u32 = 0x8007_00CB;
const MAX_PATH: u32 = 260;

/// CSIDL_FLAG_CREATE: make the folder if it isn't there.
const FLAG_CREATE: u32 = 0x8000;

const SHELL_FOLDERS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders";
const USER_SHELL_FOLDERS: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders";

/// A folder of the DLL's table: its CSIDL, the registry root of its
/// Shell Folders keys, its value there, and its path when User Shell
/// Folders hasn't the value. These are the paths of Windows 98 SE's DLL
/// on a machine without user profiles: under the Windows folder, and the
/// common ones under its All Users. The newer DLL's Administrative Tools
/// are in the shell's Programs and Common Programs: Common Administrative
/// Tools follows Common Programs when User Shell Folders moves it
/// (`shfp3.c`). Administrative Tools is taken to follow Programs alike;
/// the probe couldn't move Programs, so that rests on 2Fh. The built-in
/// shell gives the user's Programs for Common Programs (#4488), so both
/// are there on the built-in Windows.
struct Entry {
    csidl: u32,
    root: u32,
    value: &'static str,
    default: Default,
    /// Whether only a newer DLL than Windows 98 SE's has it (`newer`).
    newer: bool,
}

enum Default {
    Path(&'static str),
    /// A folder of this name inside the shell's special folder of the
    /// CSIDL, which CSIDL_FLAG_CREATE makes with the folder: My Pictures
    /// inside My Documents (CSIDL_PERSONAL), and Administrative Tools
    /// inside Programs (CSIDL_PROGRAMS) and Common Programs
    /// (CSIDL_COMMON_PROGRAMS).
    Inside(u32, &'static str),
}

static TABLE: &[Entry] = &[
    Entry {
        csidl: 0x1C,
        root: HKEY_CURRENT_USER,
        value: "Local AppData",
        default: Default::Path("C:\\WINDOWS\\Local Settings\\Application Data"),
        newer: false,
    },
    Entry {
        csidl: 0x23,
        root: HKEY_LOCAL_MACHINE,
        value: "Common AppData",
        default: Default::Path("C:\\WINDOWS\\All Users\\Application Data"),
        newer: false,
    },
    Entry {
        csidl: 0x27,
        root: HKEY_CURRENT_USER,
        value: "My Pictures",
        default: Default::Inside(0x05, "My Pictures"),
        newer: false,
    },
    Entry {
        csidl: 0x2E,
        root: HKEY_LOCAL_MACHINE,
        value: "Common Documents",
        default: Default::Path("C:\\WINDOWS\\All Users\\Documents"),
        newer: false,
    },
    Entry {
        csidl: 0x2F,
        root: HKEY_LOCAL_MACHINE,
        value: "Common Administrative Tools",
        default: Default::Inside(0x17, "Administrative Tools"),
        newer: true,
    },
    Entry {
        csidl: 0x30,
        root: HKEY_CURRENT_USER,
        value: "Administrative Tools",
        default: Default::Inside(0x02, "Administrative Tools"),
        newer: true,
    },
];

/// Windows 98 SE's SHFOLDER.DLL's version, 5.00.2614.3500 (MS, LS).
const WINDOWS_98_SE: u64 = (5 << 48) | (2614 << 16) | 3500;

/// Whether the SHFOLDER.DLL that Windows would load is newer than
/// Windows 98 SE's, as the one Windows Installer 1.2 puts in the system
/// folder is. That is the first file of the name in the folders
/// LoadLibrary looks in (`kernel32::search_file`), the program's first,
/// so a newer copy beside the program counts; with none, the built-in
/// DLL's own file in the system folder. Windows keeps the DLL it loaded,
/// so a process decides once, at its first call: a file copied in later
/// doesn't change what it gets. Windows decides when it loads the DLL,
/// which is earlier where a program imports it and then copies a newer
/// file before its first call.
fn newer(cpu: &mut Cpu) -> bool {
    if let Some(newer) = super::process(cpu).shfolder_newer {
        return newer;
    }
    let newer = super::verdll::file_version(cpu, DLL.name).is_some_and(|v| v > WINDOWS_98_SE);
    super::process(cpu).shfolder_newer = Some(newer);
    newer
}

/// SHGetFolderPathA(hwnd, csidl, token, flags, path): the path of the
/// special folder `csidl` in `path`, MAX_PATH bytes. S_OK with the path;
/// S_FALSE and an empty string for a folder of the table that isn't
/// there and wasn't asked to be made; E_INVALIDARG for a `path` that
/// can't take MAX_PATH bytes, a token or flags that aren't 0, or a folder
/// the DLL doesn't know; and an error for a folder of the table that has
/// no full path or can't be made (`table_folder`).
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
    // MultiByteToWideChar with the ANSI code page, as Windows 98 SE's
    // does.
    let mut units = super::kernel32::ansi_to_wide(cpu, &crate::dosstr::to_bytes(&path));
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
    let newer = newer(cpu);
    // Windows 98 SE's own DLL fails any token and flags; Windows
    // Installer's newer one ignores them, dwFlags 1 (SHGFP_TYPE_DEFAULT)
    // included (`shfp3.c`).
    if (token != 0 || flags != 0) && !newer {
        return (E_INVALIDARG, String::new());
    }
    // The shell's folders: SHGetSpecialFolderPathA, which makes them.
    if csidl < 0x1C
        && let Some(path) = super::shell32::special_folder_path(cpu, csidl)
    {
        return (S_OK, path);
    }
    match csidl {
        // The cache, cookies and history. Windows 98 SE's DLL keeps them
        // in its table, read from User Shell Folders. The built-in
        // Windows has them in the shell's Shell Folders values alone
        // (shell32/folders.rs), at the paths Internet Explorer uses, so
        // they come from there, made if they aren't there.
        0x20..=0x22 => match super::shell32::special_folder_path(cpu, csidl) {
            Some(path) => (S_OK, path),
            None => (E_INVALIDARG, String::new()),
        },
        0x24 => (S_OK, super::loader::WINDOWS_DIR.to_string()),
        0x25 => (S_OK, super::loader::SYSTEM_DIR.to_string()),
        0x26 => match program_files(cpu, "ProgramFilesDir") {
            Some(path) => (S_OK, path),
            None => (S_FALSE, String::new()),
        },
        0x2B if newer => match program_files(cpu, "CommonFilesDir") {
            Some(path) => (S_OK, path),
            None => (S_FALSE, String::new()),
        },
        _ => match TABLE
            .iter()
            .find(|e| e.csidl == csidl)
            .filter(|e| !e.newer || newer)
        {
            Some(entry) => table_folder(cpu, entry, create),
            None => (E_INVALIDARG, String::new()),
        },
    }
}

/// A folder of the table: its path from User Shell Folders or its
/// default. A path that still starts with '%' after expanding fails with
/// ERROR_ENVVAR_NOT_FOUND, and one with neither a drive ("C:") nor a
/// server ("\\") with ERROR_PATH_NOT_FOUND, as Windows 98 SE's DLL
/// fails them. One that isn't there is made if `create` asks, and is
/// otherwise S_FALSE with no path. The path found is written to the
/// Shell Folders key, as that DLL does.
fn table_folder(cpu: &mut Cpu, entry: &Entry, create: bool) -> (u32, String) {
    let path = match registered(cpu, entry.root, entry.value) {
        Some(path) => path,
        None => match entry.default {
            Default::Path(path) => path.to_string(),
            // The shell's folder, read without making it: a folder of
            // the table that was made and then deleted is S_FALSE again
            // without CSIDL_FLAG_CREATE (`shfp2.c`, "gone").
            Default::Inside(folder, name) => {
                let Some(parent) = super::shell32::found_folder_path(cpu, folder) else {
                    return (E_PATH_NOT_FOUND, String::new());
                };
                format!("{}\\{name}", parent.trim_end_matches('\\'))
            }
        },
    };
    if path.starts_with('%') {
        return (E_ENVVAR_NOT_FOUND, String::new());
    }
    if path.chars().nth(1) != Some(':') && !path.starts_with("\\\\") {
        return (E_PATH_NOT_FOUND, String::new());
    }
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

/// The folder `value` names in User Shell Folders under `root`, with its
/// environment variables expanded for a REG_EXPAND_SZ. Windows 98 SE's
/// DLL reads that key alone, takes a value of another kind as it is,
/// and an empty string as a path; only a value with no data is missing.
fn registered(cpu: &mut Cpu, root: u32, value: &str) -> Option<String> {
    let (kind, text) = {
        let registry = registry::get(cpu);
        let Open::Key(root) = registry.open(root, 0) else {
            return None;
        };
        let key = registry.find(root, USER_SHELL_FOLDERS)?;
        let v = registry.value(key, value)?;
        if v.data.is_empty() {
            return None;
        }
        (v.kind, v.text())
    };
    Some(if kind == REG_EXPAND_SZ {
        super::kernel32::files::expand(cpu, &text)
    } else {
        text
    })
}

/// ProgramFilesDir or CommonFilesDir (`value`) under
/// HKEY_LOCAL_MACHINE's CurrentVersion key.
fn program_files(cpu: &mut Cpu, value: &str) -> Option<String> {
    let registry = registry::get(cpu);
    let Open::Key(root) = registry.open(HKEY_LOCAL_MACHINE, 0) else {
        return None;
    };
    let key = registry.find(root, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion")?;
    let v = registry.value(key, value)?;
    let text = v.text();
    (v.kind == REG_SZ && !text.is_empty()).then_some(text)
}
