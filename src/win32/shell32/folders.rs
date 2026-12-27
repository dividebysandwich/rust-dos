//! The special folders, by their CSIDL numbers: where Windows 95 keeps
//! the desktop, the Start Menu and the rest on drive C:, and the shell's
//! folders that aren't on a disk (My Computer, the Control Panel).
//!
//! A folder on disk has its path in the registry, in the "Shell Folders"
//! key of the current user, as Windows 95's Explorer writes it there;
//! a value that isn't there is set to the folder Windows 95 Setup makes.
//! The folder is made when a program first asks for it, as Explorer has
//! made them all on Windows by the time a program runs.

use super::pidl::{self, Item, PT_GUID, PT_SHELLEXT, PT_YAGUID};
use crate::cpu::Cpu;
use crate::win32::com::Guid;
use crate::win32::registry::{self, HKEY_CURRENT_USER, Open, REG_SZ};

/// Where Shell Folders is, under HKEY_CURRENT_USER.
const SHELL_FOLDERS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders";

/// What a special folder is.
pub enum Folder {
    /// The desktop: the empty list, its files in Desktop.
    Desktop,
    /// A folder on disk: its value in Shell Folders (or None for one
    /// that isn't kept there) and its path when the value isn't there.
    Disk(Option<&'static str>, &'static str),
    /// A folder that isn't on a disk: CLSID items, from the desktop down.
    Virtual(&'static [(u8, Guid)]),
}

/// The special folder `csidl`. Windows 95's SHELL32 4.00 has 00h to 15h;
/// the shell of Internet Explorer 4 (4.71) adds Application Data and
/// the cache's folders, which programs of the time ask for too. The
/// folders shared by all users (16h to 19h) are the current user's, as
/// Windows 95 has a single set.
pub fn folder(csidl: u32) -> Option<Folder> {
    use Folder::{Desktop, Disk, Virtual};
    const MY_COMPUTER: (u8, Guid) = (PT_GUID, pidl::CLSID_MY_COMPUTER);
    Some(match csidl & 0xFF {
        0x00 => Desktop,
        0x01 => Virtual(&[(PT_GUID, pidl::CLSID_INTERNET)]),
        0x02 | 0x17 => Disk(Some("Programs"), PROGRAMS),
        0x03 => Virtual(&[MY_COMPUTER, (PT_SHELLEXT, pidl::CLSID_CONTROL_PANEL)]),
        0x04 => Virtual(&[MY_COMPUTER, (PT_YAGUID, pidl::CLSID_PRINTERS)]),
        0x05 => Disk(Some("Personal"), "C:\\My Documents"),
        0x06 => Disk(Some("Favorites"), "C:\\WINDOWS\\Favorites"),
        0x07 | 0x18 => Disk(
            Some("Startup"),
            "C:\\WINDOWS\\Start Menu\\Programs\\StartUp",
        ),
        0x08 => Disk(Some("Recent"), "C:\\WINDOWS\\Recent"),
        0x09 => Disk(Some("SendTo"), "C:\\WINDOWS\\SendTo"),
        0x0A => Virtual(&[(PT_GUID, pidl::CLSID_RECYCLE_BIN)]),
        0x0B | 0x16 => Disk(Some("Start Menu"), "C:\\WINDOWS\\Start Menu"),
        0x10 | 0x19 => Disk(Some("Desktop"), "C:\\WINDOWS\\Desktop"),
        0x11 => Virtual(&[MY_COMPUTER]),
        0x12 => Virtual(&[(PT_GUID, pidl::CLSID_NETWORK)]),
        0x13 => Disk(Some("NetHood"), "C:\\WINDOWS\\NetHood"),
        0x14 => Disk(Some("Fonts"), "C:\\WINDOWS\\FONTS"),
        0x15 => Disk(Some("Templates"), "C:\\WINDOWS\\ShellNew"),
        0x1A => Disk(Some("AppData"), "C:\\WINDOWS\\Application Data"),
        0x1B => Disk(Some("PrintHood"), "C:\\WINDOWS\\PrintHood"),
        0x20 => Disk(Some("Cache"), "C:\\WINDOWS\\Temporary Internet Files"),
        0x21 => Disk(Some("Cookies"), "C:\\WINDOWS\\Cookies"),
        0x22 => Disk(Some("History"), "C:\\WINDOWS\\History"),
        // Shell 5.0's, which programs written for later Windows ask for.
        0x24 => Disk(None, "C:\\WINDOWS"),
        0x25 => Disk(None, "C:\\WINDOWS\\SYSTEM"),
        0x26 => Disk(None, "C:\\Program Files"),
        0x2B => Disk(None, "C:\\Program Files\\Common Files"),
        _ => return None,
    })
}

/// The path of a folder on disk: its value in Shell Folders, set there
/// if it wasn't.
fn disk_path(cpu: &mut Cpu, value: Option<&str>, default: &str) -> String {
    let Some(value) = value else {
        return default.to_string();
    };
    let registry = registry::get(cpu);
    let Open::Key(user) = registry.open(HKEY_CURRENT_USER, 0) else {
        return default.to_string();
    };
    let (key, _) = registry.create(user, SHELL_FOLDERS);
    if let Some(v) = registry.value(key, value)
        && v.kind == REG_SZ
    {
        let path = v.text();
        if !path.is_empty() {
            return path;
        }
    }
    let mut data = crate::dosstr::to_bytes(default);
    data.push(0);
    registry.set_value(key, value, REG_SZ, data);
    default.to_string()
}

/// Make the directory `path` and those it is in, where they aren't.
/// Only a full path ("C:\...") is made: a path from the registry can be
/// anything a program wrote there.
pub fn make_directories(cpu: &mut Cpu, path: &str) {
    let b = path.as_bytes();
    if b.len() <= 3 || b[1] != b':' || b[2] != b'\\' {
        return;
    }
    if crate::win32::kernel32::files::attributes(cpu, path).is_ok() {
        return;
    }
    let mut at = 3;
    while at <= path.len() {
        let end = path[at..].find('\\').map_or(path.len(), |i| at + i);
        let part = &path[..end];
        if crate::win32::kernel32::files::attributes(cpu, part).is_err() {
            let _ = crate::win32::kernel32::files::create_directory(cpu, part);
        }
        at = end + 1;
    }
}

/// Make the special folder at `path`, and the special folders inside it,
/// such as StartUp in Programs: Explorer has made them all on Windows,
/// so a setup that lists the folders in Programs finds StartUp there
/// (#3042). They are those the current user's Shell Folders key names,
/// and those `key` names, the Shell Folders key a program read `path`
/// from: the one under HKEY_LOCAL_MACHINE has the folders that all
/// users share. Neither key is made: one that isn't there names none.
/// Whenever Programs is made, it gets the groups Windows Setup makes in
/// it (`PROGRAM_GROUPS`): as the folder at `path`, as a special folder
/// inside it (Programs in Start Menu) or as the folder StartUp is in.
pub fn make_folder(cpu: &mut Cpu, key: Option<u32>, path: &str) {
    make_directories(cpu, path);
    let user = {
        let registry = registry::get(cpu);
        match registry.open(HKEY_CURRENT_USER, 0) {
            Open::Key(user) => registry.find(user, SHELL_FOLDERS),
            _ => None,
        }
    };
    let keys = [user, key.filter(|&k| Some(k) != user)];
    let registry = &*registry::get(cpu);
    let inside: Vec<String> = keys
        .into_iter()
        .flatten()
        .flat_map(|k| registry.key(k).values.iter())
        .filter(|v| v.kind == REG_SZ)
        .map(|v| v.text())
        .filter(|p| is_within(p, path) && !is_within(path, p))
        .collect();
    let programs = keys
        .into_iter()
        .flatten()
        .find_map(|k| registry.value(k, "Programs").filter(|v| v.kind == REG_SZ))
        .map(|v| v.text());
    let groups: Vec<String> = match programs {
        Some(programs)
            if std::iter::once(path)
                .chain(inside.iter().map(String::as_str))
                .any(|p| is_within(p, &programs)) =>
        {
            let programs = programs.trim_end_matches('\\');
            PROGRAM_GROUPS
                .iter()
                .map(|g| format!("{programs}\\{g}"))
                .collect()
        }
        _ => Vec::new(),
    };
    for folder in inside.iter().chain(&groups) {
        make_directories(cpu, folder);
    }
}

/// Whether `path` is the folder `dir` or a folder inside it, whatever
/// the case of its names.
fn is_within(path: &str, dir: &str) -> bool {
    let path = path.trim_end_matches('\\');
    let dir = dir.trim_end_matches('\\');
    !dir.is_empty()
        && path.len() >= dir.len()
        && path.is_char_boundary(dir.len())
        && path[..dir.len()].eq_ignore_ascii_case(dir)
        && (path.len() == dir.len() || path.as_bytes()[dir.len()] == b'\\')
}

/// The groups Windows Setup makes in the Start Menu's Programs, besides
/// StartUp, in Windows 95 OSR2.5 and Windows 98 SE alike. A setup that
/// lists the folders in Programs for the player to pick one shows them.
/// They are made empty. On Windows they hold shortcuts to the accessories
/// and to the online services' setups, of which the built-in Windows has
/// only Notepad (user32/notepad.rs), and no program is known to look
/// inside them.
const PROGRAM_GROUPS: [&str; 2] = ["Accessories", "Online Services"];

/// The path of the special folder `csidl` on disk, made if it isn't
/// there, with the special folders inside it (`make_folder`); None for
/// folders that aren't on disk or aren't known.
pub fn path(cpu: &mut Cpu, csidl: u32) -> Option<String> {
    let path = match folder(csidl)? {
        Folder::Desktop => disk_path(cpu, Some("Desktop"), "C:\\WINDOWS\\Desktop"),
        Folder::Disk(value, default) => disk_path(cpu, value, default),
        Folder::Virtual(_) => return None,
    };
    make_folder(cpu, None, &path);
    Some(path)
}

/// The path of the special folder `csidl` as `path` finds it, read
/// without making the folder or the registry's value; None for folders
/// that aren't on disk or aren't known.
pub fn found_path(cpu: &Cpu, csidl: u32) -> Option<String> {
    let (value, default) = match folder(csidl)? {
        Folder::Desktop => (Some("Desktop"), "C:\\WINDOWS\\Desktop"),
        Folder::Disk(value, default) => (value, default),
        Folder::Virtual(_) => return None,
    };
    let found = value.and_then(|value| registry::user_text(cpu, SHELL_FOLDERS, value));
    Some(
        found
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| default.to_string()),
    )
}

/// The Start Menu's Programs, where the registry says, read without
/// making the folder or the registry's value as `path` does: for showing
/// what is in it while no program runs.
pub fn programs_folder(cpu: &Cpu) -> String {
    registry::user_text(cpu, SHELL_FOLDERS, "Programs")
        .filter(|path| !path.is_empty())
        .unwrap_or_else(|| PROGRAMS.to_string())
}

/// `programs_folder` of a C: that isn't mounted, from its registry file
/// `registry` (REGISTRY.REG), if it has one.
pub fn programs_folder_in(cpu: &Cpu, registry: Option<&[u8]>) -> String {
    registry
        .and_then(|bytes| registry::user_text_in(bytes, cpu, SHELL_FOLDERS, "Programs"))
        .filter(|path| !path.is_empty())
        .unwrap_or_else(|| PROGRAMS.to_string())
}

/// Where Windows 95 Setup makes the Start Menu's Programs.
const PROGRAMS: &str = "C:\\WINDOWS\\Start Menu\\Programs";

/// The desktop's folder on disk.
pub fn desktop(cpu: &mut Cpu) -> String {
    path(cpu, 0x10).unwrap_or_else(|| "C:\\WINDOWS\\Desktop".to_string())
}

/// The item ID list of the special folder `csidl`.
pub fn items(cpu: &mut Cpu, csidl: u32) -> Option<Vec<Item>> {
    match folder(csidl)? {
        Folder::Desktop => Some(Vec::new()),
        Folder::Virtual(ids) => Some(ids.iter().map(|(k, g)| pidl::guid_item(*k, g)).collect()),
        Folder::Disk(..) => {
            let path = path(cpu, csidl)?;
            pidl::from_path(cpu, &path, true)
        }
    }
}
