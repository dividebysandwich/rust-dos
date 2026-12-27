//! Paths and directories: the current directory, full and short names,
//! the Windows, system and temporary directories, searches with
//! FindFirstFileA, and making, removing, copying and moving files and
//! directories, all through DOS's drives (`DiskController`).
//!
//! The built-in DOS has no long file names (INT 21h AX=71xxh), but its
//! host drives keep the host's names, which are the long ones Windows 95
//! shows; its 8.3 names are what DOS programs see. Names on disk images
//! and CDs are 8.3 alone.

use super::{
    ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER,
    ERROR_PATH_NOT_FOUND, FALSE, INVALID_HANDLE_VALUE, ReadAt, TRUE, set_error, string_at,
    virtual_memory,
};
use crate::cpu::Cpu;
use crate::disk::{NameFilter, char_device};
use crate::file_trouble::{self, Asked};
use crate::win32::nls;
use crate::win32::object::{self, FindEntry, Kind};
use std::collections::HashMap;

pub(super) const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_CURRENT_DIRECTORY: u32 = 16;
const ERROR_NO_MORE_FILES: u32 = 18;
pub(super) const ERROR_BAD_NETPATH: u32 = 53;
pub(super) const ERROR_FILE_EXISTS: u32 = 80;
const ERROR_DISK_FULL: u32 = 112;
pub(super) const ERROR_INVALID_NAME: u32 = 123;
pub(super) const ERROR_DIRECTORY: u32 = 267;
pub(super) const ERROR_BAD_PATHNAME: u32 = 161;
pub(super) const ERROR_FILENAME_EXCED_RANGE: u32 = 206;

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_ATTRIBUTE_DEVICE: u32 = 0x40;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
/// Read-only, hidden, system and archive.
const SETTABLE_ATTRIBUTES: u32 = 0x27;
const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;

/// Where Windows 95 is, as far as programs ask.
pub(crate) const WINDOWS: &str = "C:\\WINDOWS";
pub(crate) const SYSTEM: &str = "C:\\WINDOWS\\SYSTEM";

/// WIN32_FIND_DATAA's fields' bytes, and where its names are. The
/// struct is 320 bytes with its padding, which Windows 95 leaves alone:
/// Encarta 97's Wise setup keeps a string right after 318 bytes (#1965).
const FIND_DATA: usize = 318;
const FIND_NAME: u32 = 44;
const FIND_SHORT_NAME: u32 = 304;

/// The longest name a WIN32_FIND_DATAA holds.
const MAX_PATH: usize = 260;

/// A Win32 path as DOS takes it: '/' as '\', and the dots and spaces that
/// end a name gone, as Windows drops them ("Remove Me." is "Remove Me").
/// Leading drive prefixes ("C:..") stay intact so drive-relative "." and
/// ".." keep their dots.
pub(crate) fn dos_path(path: &str) -> String {
    let s = path.replace('/', "\\");
    let bytes = s.as_bytes();
    let (prefix, rest) = match bytes {
        [d, b':', ..] if d.is_ascii_alphabetic() => (&s[..2], &s[2..]),
        _ => ("", s.as_str()),
    };
    let joined = rest
        .split('\\')
        .map(|part| match part.trim_end_matches(['.', ' ']) {
            _ if part == "." || part == ".." => part,
            "" => part,
            trimmed => trimmed,
        })
        .collect::<Vec<_>>()
        .join("\\");
    format!("{prefix}{joined}")
}

/// Whether a path has wildcards, which no file's name has.
pub(crate) fn has_wildcards(path: &str) -> bool {
    path.contains(['*', '?'])
}

/// Whether the file or directory a path names has wildcards in its name,
/// or one of the folders it is in does. A part that ".." takes out
/// doesn't count: "C:\GAME\*.*\..\Data" names "C:\GAME\Data", as on
/// Windows 98 SE (tests/win32/data/win98-path-wildcards.md). adidas Power
/// Soccer's setup copies its data to such a path (#1155).
pub(super) fn names_wildcards(cpu: &Cpu, path: &str) -> bool {
    has_wildcards(path) && has_wildcards(&full_path(cpu, path))
}

/// Whether a path has a character that Windows 98 SE refuses anywhere in
/// one with ERROR_BAD_PATHNAME, even in a part that ".." takes out
/// (tests/win32/data/win98-path-wildcards.md). The second byte of a
/// double-byte character is part of that character: the katakana PO is
/// 83h 7Ch in code page 932, and 7Ch alone is "|".
pub(super) fn has_bad_characters(cpu: &Cpu, path: &str) -> bool {
    let page = nls::ansi(cpu);
    // A char is one of the program's bytes.
    let mut chars = path.chars().peekable();
    while let Some(c) = chars.next() {
        if c < ' ' || matches!(c, '|' | '<' | '>') {
            return true;
        }
        if u8::try_from(c).is_ok_and(|byte| page.is_lead(byte)) {
            // No code page has a trail byte below 40h.
            let _ = chars.next_if(|&trail| trail >= '\u{40}');
        }
    }
    false
}

/// Which part of a path DOS's long name calls refuse (`first_refused`).
pub(crate) enum Refused {
    /// The last one, for its wildcard or bad character.
    Last,
    /// A folder's, for its wildcard.
    WildFolder,
    /// A folder's, for its bad character or because it is above the root.
    Folder,
}

/// The first part of `path` that the long name calls of INT 21h
/// (`lfn::refused`) don't take, though a ".." may take it out: they go
/// through the parts one by one (fixtures/probe-lfn-paths).
pub(crate) fn first_refused(cpu: &Cpu, path: &str, wildcards: bool) -> Option<Refused> {
    let path = path.replace('/', "\\");
    if path.starts_with("\\\\") {
        return None;
    }
    let rest = match path.as_bytes() {
        [d, b':', ..] if d.is_ascii_alphabetic() => &path[2..],
        _ => &path,
    };
    let mut depth = match rest.starts_with('\\') {
        true => 0,
        false => {
            let here = &path[..path.len() - rest.len()];
            let here = full_path(cpu, here);
            here[2..].split('\\').filter(|p| !p.is_empty()).count()
        }
    };
    let mut parts = rest.split('\\').filter(|p| !p.is_empty()).peekable();
    while let Some(part) = parts.next() {
        let last = parts.peek().is_none();
        if has_bad_characters(cpu, part) {
            return Some(if last { Refused::Last } else { Refused::Folder });
        }
        if has_wildcards(part) && !(last && wildcards) {
            return Some(if last { Refused::Last } else { Refused::WildFolder });
        }
        depth = match part {
            "." => depth,
            ".." => match depth.checked_sub(1) {
                Some(depth) => depth,
                None => return Some(Refused::Folder),
            },
            _ if is_dots(part) => match depth.checked_sub(part.len() - 1) {
                Some(depth) => depth,
                None => return Some(Refused::Folder),
            },
            _ => depth + 1,
        };
    }
    None
}

/// Whether a part of a path is three dots or more: "..." is two folders
/// up from there and "...." three (fixtures/probe-create-directory-ex).
fn is_dots(part: &str) -> bool {
    part.len() > 2 && part.bytes().all(|b| b == b'.')
}

/// A Win32 path as `dos_path` gives it, or its full path if it has a part
/// of three dots or more, which DOS doesn't know.
pub(super) fn win32_path(cpu: &Cpu, name: &str) -> String {
    let path = dos_path(name);
    if !path.starts_with("\\\\") && path.split(['\\', ':']).any(is_dots) {
        full_path(cpu, &path)
    } else {
        path
    }
}

/// The letter of the drive `drive` (0 for A:).
fn letter(drive: u8) -> char {
    (b'A' + drive) as char
}

/// The drive a full path ("C:\...") is on.
pub(crate) fn drive_of(full: &str) -> u8 {
    full.as_bytes()[0].to_ascii_uppercase().wrapping_sub(b'A')
}

/// The current directory of the drive `drive`, fully qualified ("C:\" or
/// "C:\GAMES"): as SetCurrentDirectoryA was given it, with long names,
/// while DOS's is still that directory.
pub(crate) fn current_directory(cpu: &Cpu, drive: u8) -> String {
    let dir = cpu
        .bus
        .disk
        .get_current_directory_of(drive)
        .unwrap_or_default();
    let short = format!("{}:\\{}", letter(drive), dir);
    cpu.bus
        .win32
        .long_dirs
        .iter()
        .find(|(s, _)| s.eq_ignore_ascii_case(&short))
        .map_or(short, |(_, long)| long.clone())
}

/// The full path of `path`, as GetFullPathNameA makes it: on the drive it
/// names or the current one, from its root or that drive's current
/// directory, with ".", ".." and "..." (`is_dots`) taken out. It ends
/// with a backslash when `path` does. Network paths ("\\server\share")
/// stay as they are.
pub(crate) fn full_path(cpu: &Cpu, path: &str) -> String {
    let path = path.replace('/', "\\");
    if path.starts_with("\\\\") {
        return path;
    }
    let bytes = path.as_bytes();
    let (drive, rest) = match bytes {
        [d, b':', ..] if d.is_ascii_alphabetic() => (d.to_ascii_uppercase() - b'A', &path[2..]),
        _ => (cpu.bus.disk.get_current_drive(), path.as_str()),
    };
    let base = if rest.starts_with('\\') {
        String::new()
    } else {
        current_directory(cpu, drive)
    };
    let mut parts: Vec<&str> = base
        .get(3..)
        .unwrap_or("")
        .split('\\')
        .filter(|p| !p.is_empty())
        .collect();
    for part in rest.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ if is_dots(part) => parts.truncate(parts.len().saturating_sub(part.len() - 1)),
            _ => parts.push(part),
        }
    }
    let mut full = format!("{}:\\{}", letter(drive), parts.join("\\"));
    if rest.ends_with('\\') && !parts.is_empty() {
        full.push('\\');
    }
    full
}

/// `full` without the backslash at its end, but a root's.
pub(crate) fn trim_slash(full: &str) -> &str {
    match full.strip_suffix('\\') {
        Some(trimmed) if trimmed.len() > 2 => trimmed,
        _ => full,
    }
}

/// The error for a file that isn't there: its directory isn't either
/// (ERROR_PATH_NOT_FOUND), or it is (ERROR_FILE_NOT_FOUND).
pub(crate) fn not_found(cpu: &Cpu, full: &str) -> u32 {
    let full = trim_slash(full);
    let parent = match full.rfind('\\') {
        Some(i) if i <= 2 => &full[..3],
        Some(i) => &full[..i],
        None => full,
    };
    if cpu.bus.disk.is_directory(parent) {
        ERROR_FILE_NOT_FOUND
    } else {
        ERROR_PATH_NOT_FOUND
    }
}

/// Copy `s` and its NUL to the buffer at `buffer` of `size` bytes, as the
/// functions that give a path do: its length; or when it doesn't fit, the
/// size it needs, and the buffer as it was.
pub(super) fn put_string(cpu: &mut Cpu, buffer: u32, size: u32, s: &str) -> Option<u32> {
    let mut bytes = crate::dosstr::to_bytes(s);
    let len = bytes.len() as u32;
    if size <= len {
        return Some(len + 1);
    }
    bytes.push(0);
    cpu.bus.guest_write_bytes(buffer, &bytes);
    (!cpu.bus.guest_faulted()).then_some(len)
}

/// `put_string` for the functions that also give where the file's name
/// starts in it (`*filepart`): NULL for a path ending in a backslash.
fn put_path(cpu: &mut Cpu, buffer: u32, size: u32, filepart: u32, s: &str) -> Option<u32> {
    let len = put_string(cpu, buffer, size, s)?;
    if len as usize == s.len() && filepart != 0 {
        let name = match s.rfind('\\') {
            Some(i) if i + 1 < s.len() => buffer + i as u32 + 1,
            Some(_) => 0,
            None => buffer,
        };
        cpu.bus.guest_write_32(filepart, name);
    }
    Some(len)
}

/// `put_string` for the functions whose buffer Windows 98's KERNEL32
/// checks first: a buffer the program can't write to fails the call with
/// 0 and ERROR_INVALID_PARAMETER, and raises no exception in the program
/// (`fixtures/probe-directory-buffer`). Nothing is written then, not even
/// the part of the path that would fit before the page it can't reach.
fn put_string_checked(cpu: &mut Cpu, buffer: u32, size: u32, s: &str) -> Option<u32> {
    let len = crate::dosstr::to_bytes(s).len();
    if size as usize > len && !cpu.bus.guest_probe(buffer, len + 1, true) {
        if cpu.bus.take_access_violation() {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            return Some(0);
        }
        // A page the system puts there: the call runs again after it.
        return None;
    }
    put_string(cpu, buffer, size, s)
}

/// GetWindowsDirectoryA(buffer, size).
pub(super) fn get_windows_directory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_string_checked(cpu, args[0], args[1], WINDOWS)
}

/// GetSystemDirectoryA(buffer, size).
pub(super) fn get_system_directory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_string_checked(cpu, args[0], args[1], SYSTEM)
}

/// GetCurrentDirectoryA(size, buffer). Windows 98 checks a buffer that
/// isn't NULL (Yoda Stories' WaveMix passes 0x104, #3026). A NULL one
/// with room for the path faults there: Windows 98 ends the program
/// without calling its handlers, where the write here raises an access
/// violation that the program's handlers get.
pub(super) fn get_current_directory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let dir = current_directory(cpu, cpu.bus.disk.get_current_drive());
    match args[1] {
        0 => put_string(cpu, 0, args[0], &dir),
        buffer => put_string_checked(cpu, buffer, args[0], &dir),
    }
}

/// SetCurrentDirectoryA(path): the directory, and its drive, become the
/// current ones. The directory is kept as it was named, long names and
/// all, for GetCurrentDirectoryA; DOS keeps it in short names.
pub(super) fn set_current_directory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let name = string_at(cpu, args[0])?;
    if let Err(code) = change_directory(cpu, &name) {
        set_error(cpu, code);
        return Some(FALSE);
    }
    Some(TRUE)
}

/// Make the directory `name` and its drive the current ones, as
/// SetCurrentDirectoryA and MSVCRT's _chdir do: the error code when it
/// isn't there, ERROR_DIRECTORY for a file
/// (tests/win32/data/win98-path-more.txt).
pub(crate) fn change_directory(cpu: &mut Cpu, name: &str) -> Result<(), u32> {
    if name.is_empty() || has_bad_characters(cpu, name) {
        return Err(ERROR_BAD_PATHNAME);
    }
    if names_wildcards(cpu, name) {
        return Err(ERROR_FILE_NOT_FOUND);
    }
    go_to_directory(cpu, name)
}

/// Make the directory `name` the current one, for `change_directory` and
/// for DOS's own call, INT 21h AX=713Bh (lfn.rs), which check the name in
/// their own ways first.
pub(crate) fn go_to_directory(cpu: &mut Cpu, name: &str) -> Result<(), u32> {
    let full = full_path(cpu, &dos_path(name));
    let full = trim_slash(&full).to_string();
    let disk = &mut cpu.bus.disk;
    if disk.is_file(&full) {
        return Err(ERROR_DIRECTORY);
    }
    if !disk.is_directory(&full) || !disk.set_current_directory(&full) {
        return Err(not_found(cpu, &full));
    }
    let drive = drive_of(&full);
    disk.set_current_drive(drive);
    crate::win32::dos(cpu, |cpu| crate::dos_data::write_cds(&mut cpu.bus, drive));
    let short = format!(
        "{}:\\{}",
        letter(drive),
        cpu.bus
            .disk
            .get_current_directory_of(drive)
            .unwrap_or_default()
    );
    let long_dirs = &mut cpu.bus.win32.long_dirs;
    long_dirs.retain(|(s, _)| drive_of(s) != drive);
    if !short.eq_ignore_ascii_case(&full) {
        long_dirs.push((short, full));
    }
    Ok(())
}

/// GetFullPathNameA(path, size, buffer, filepart).
pub(super) fn get_full_path_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[name, size, buffer, filepart] = args else {
        unreachable!()
    };
    let name = string_at(cpu, name)?;
    if name.is_empty() || has_bad_characters(cpu, &name) {
        set_error(cpu, ERROR_BAD_PATHNAME);
        return Some(0);
    }
    let full = full_path(cpu, &name);
    put_path(cpu, buffer, size, filepart, &full)
}

/// The 8.3 name of the entry `name` of the directory `dir` (a full
/// path): its own on drives that have no long names. The alias DOSBox's
/// rule gave an entry gives the alias it has
/// (`DiskController::old_alias_entry`).
fn short_name(cpu: &Cpu, dir: &str, name: &str) -> String {
    let names = cpu.bus.disk.long_names(dir).unwrap_or_default();
    let upper = name.to_ascii_uppercase();
    names
        .iter()
        .find(|(long, _)| long.eq_ignore_ascii_case(name))
        .or_else(|| names.iter().find(|(_, short)| *short == upper))
        .cloned()
        .or_else(|| cpu.bus.disk.old_alias_entry(dir, name))
        .map_or(upper, |(_, short)| short)
}

/// The path `path` with each name its 8.3 one, as GetShortPathNameA makes
/// it: a relative path stays relative.
pub(crate) fn short_path(cpu: &Cpu, path: &str) -> String {
    let path = dos_path(path);
    let bytes = path.as_bytes();
    let prefix_len = match bytes {
        [d, b':', b'\\', ..] if d.is_ascii_alphabetic() => 3,
        [d, b':', ..] if d.is_ascii_alphabetic() => 2,
        [b'\\', ..] => 1,
        _ => 0,
    };
    let (prefix, rest) = path.split_at(prefix_len);
    let mut dir = trim_slash(&full_path(
        cpu,
        if prefix.is_empty() { "." } else { prefix },
    ))
    .to_string();
    let mut out = prefix.to_string();
    let parts: Vec<&str> = rest.split('\\').collect();
    for (i, part) in parts.iter().enumerate() {
        let name = match *part {
            "" => String::new(),
            "." | ".." => part.to_string(),
            _ => short_name(cpu, &dir, part),
        };
        out.push_str(&name);
        if i + 1 < parts.len() {
            out.push('\\');
        }
        if !part.is_empty() {
            dir = trim_slash(&full_path(cpu, &format!("{}\\{}", dir, part))).to_string();
        }
    }
    out
}

/// GetShortPathNameA(path, buffer, size): the path of a file or
/// directory that is there in 8.3 names.
pub(super) fn get_short_path_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[name, buffer, size] = args else {
        unreachable!()
    };
    if name == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let name = string_at(cpu, name)?;
    if name.is_empty() {
        set_error(cpu, ERROR_BAD_PATHNAME);
        return Some(0);
    }
    match path_of_entries(cpu, &name, short_name) {
        Ok(short) => put_string(cpu, buffer, size, &short),
        Err(code) => {
            set_error(cpu, code);
            Some(0)
        }
    }
}

/// The path `path` with each name the one that `renamed` gives for it in
/// its folder, as GetShortPathNameA and GetLongPathNameA make it. Windows
/// 98 SE looks for each part in turn, a folder that ".." takes out later
/// too, and a wildcard is the first name that matches it. A part that
/// isn't there gives ERROR_FILE_NOT_FOUND, and a drive that isn't
/// ERROR_PATH_NOT_FOUND (tests/win32/data/win98-path-wildcards.md).
pub(super) fn path_of_entries(
    cpu: &Cpu,
    path: &str,
    renamed: fn(&Cpu, &str, &str) -> String,
) -> Result<String, u32> {
    let path = dos_path(path);
    // There is no network.
    if path.starts_with("\\\\") {
        return Err(ERROR_PATH_NOT_FOUND);
    }
    let bytes = path.as_bytes();
    let prefix_len = match bytes {
        [d, b':', b'\\', ..] if d.is_ascii_alphabetic() => 3,
        [d, b':', ..] if d.is_ascii_alphabetic() => 2,
        [b'\\', ..] => 1,
        _ => 0,
    };
    let (prefix, rest) = path.split_at(prefix_len);
    let start = if prefix.is_empty() { "." } else { prefix };
    let mut dir = trim_slash(&full_path(cpu, start)).to_string();
    if !cpu.bus.disk.is_mounted(drive_of(&dir)) {
        return Err(ERROR_PATH_NOT_FOUND);
    }
    let mut out = prefix.to_string();
    for (i, part) in rest.split('\\').enumerate() {
        if i > 0 {
            out.push('\\');
        }
        if part.is_empty() {
            continue;
        }
        let at = |name: &str| trim_slash(&full_path(cpu, &format!("{dir}\\{name}"))).to_string();
        let name = if part == "." || part == ".." {
            part.to_string()
        } else if has_bad_characters(cpu, part) {
            return Err(ERROR_BAD_PATHNAME);
        } else if has_wildcards(part) {
            match find_entries(cpu, &dir, part)
                .unwrap_or_default()
                .into_iter()
                .next()
            {
                Some(entry) if matches!(entry.name.as_str(), "." | "..") => entry.name,
                Some(entry) => renamed(cpu, &dir, &entry.name),
                None => return Err(ERROR_FILE_NOT_FOUND),
            }
        } else if cpu.bus.disk.exists(&at(part)) {
            renamed(cpu, &dir, part)
        } else {
            return Err(ERROR_FILE_NOT_FOUND);
        };
        dir = at(&name);
        out.push_str(&name);
    }
    Ok(out)
}

/// The value of the environment variable `name`, if it is set: the
/// running process's, or with none (as when the boot starts a program)
/// DOS's.
fn environment(cpu: &mut Cpu, name: &str) -> Option<String> {
    let value = match crate::win32::running(cpu) {
        Some(process) => crate::win32::variable_value(&process.environment, name)?.to_string(),
        None => {
            let environment = crate::win32::dos_environment(cpu, cpu.bus.win32.psp);
            crate::win32::variable_value(&environment, name)?.to_string()
        }
    };
    (!value.is_empty()).then_some(value)
}

/// GetTempPathA(size, buffer): TMP's directory, or TEMP's, or the
/// current one, as a full path ("C:" is that drive's current directory)
/// with a backslash at its end. A folder that isn't there is made: on
/// Windows it always is (C:\WINDOWS\TEMP comes with Windows), but a
/// game's C: drive starts without it, and Wise's installer stops with
/// "Internal Error" when GetTempFileNameA can't make its file there.
pub(super) fn get_temp_path(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let dir = temp_dir(cpu);
    put_string(cpu, args[1], args[0], &dir)
}

/// The folder GetTempPathA gives, with a backslash at its end, made if
/// it isn't there.
pub(super) fn temp_dir(cpu: &mut Cpu) -> String {
    let dir = environment(cpu, "TMP")
        .or_else(|| environment(cpu, "TEMP"))
        .unwrap_or_else(|| ".".to_string());
    let mut dir = full_path(cpu, &dir);
    if super::files::attributes(cpu, &dir).is_err() {
        crate::win32::shell32::make_directories(cpu, dir.trim_end_matches('\\'));
    }
    if !dir.ends_with('\\') {
        dir.push('\\');
    }
    dir
}

/// GetTempFileNameA(directory, prefix, unique, buffer): the name
/// "<directory>\<3 of the prefix><number>.TMP" to `buffer`. With
/// `unique` 0 a number no file has yet, whose file it makes, empty;
/// otherwise `unique`, and no file. Windows 95 wants a prefix.
pub(super) fn get_temp_file_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[dir, prefix, unique, buffer] = args else {
        unreachable!()
    };
    let dir = string_at(cpu, dir)?;
    if prefix == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let prefix: String = string_at(cpu, prefix)?.chars().take(3).collect();
    let mut base = dir;
    if !base.is_empty() && !base.ends_with(['\\', '/']) {
        base.push('\\');
    }
    let name = |n: u32| format!("{}{}{:X}.TMP", base, prefix, n);
    if unique != 0 {
        let unique = unique & 0xFFFF;
        put_string(cpu, buffer, u32::MAX, &name(unique))?;
        return Some(unique);
    }
    let start = (cpu.bus.clock.now_micros() / 1000) as u32;
    for i in 0..0xFFFF {
        let n = (start.wrapping_add(i) & 0xFFFF).max(1);
        let file = name(n);
        match super::file::open_file(cpu, &file, super::file::GENERIC_WRITE, 0, 1) {
            Ok((sft, _)) => {
                // A name such as COM1.TMP opened a serial port.
                super::comm::file_closed(&mut cpu.bus, sft);
                cpu.bus.disk.close_file(sft);
                put_string(cpu, buffer, u32::MAX, &file)?;
                set_error(cpu, 0);
                return Some(n);
            }
            Err(ERROR_FILE_EXISTS | ERROR_ACCESS_DENIED)
                if cpu.bus.disk.exists(&dos_path(&file)) => {}
            Err(code) => {
                set_error(cpu, code);
                return Some(0);
            }
        }
    }
    set_error(cpu, ERROR_FILE_EXISTS);
    Some(0)
}

/// The directories SearchPathA looks in when it isn't given any: the
/// program's, the current one, the system and Windows directories, and
/// those of PATH. With no program running, as when the boot starts one,
/// the program is Explorer, in the Windows directory, which starts the
/// RunOnce commands on Windows.
fn search_directories(cpu: &mut Cpu) -> Vec<String> {
    let mut dirs = vec![
        program_directory(cpu),
        current_directory(cpu, cpu.bus.disk.get_current_drive()),
    ];
    dirs.extend(shared_directories(cpu));
    dirs
}

/// The directories every program finds files in: the system and Windows
/// directories, and those of PATH.
fn shared_directories(cpu: &mut Cpu) -> Vec<String> {
    let mut dirs = vec![SYSTEM.to_string(), WINDOWS.to_string()];
    if let Some(path) = environment(cpu, "PATH") {
        dirs.extend(
            path.split(';')
                .filter(|d| !d.is_empty())
                .map(str::to_string),
        );
    }
    dirs
}

fn program_directory(cpu: &Cpu) -> String {
    let Some(program) = crate::win32::running(cpu) else {
        return WINDOWS.to_string();
    };
    program
        .path
        .rsplit_once('\\')
        .map_or_else(String::new, |(dir, _)| dir.to_string())
}

/// Whether the name `name` says where the file is, so that SearchPathA
/// looks there alone: a drive, the root, or the current directory or its
/// parent ("." or "..", alone or before a backslash) first. A name such
/// as DISK1\SETUP.EXE is looked for in each directory in turn, as a file
/// name is (Wine's contains_path).
fn names_directory(name: &str) -> bool {
    let dots = name.strip_prefix("..").or_else(|| name.strip_prefix('.'));
    name.as_bytes().get(1) == Some(&b':')
        || name.starts_with(['\\', '/'])
        || dots.is_some_and(|rest| rest.is_empty() || rest.starts_with(['\\', '/']))
}

/// The full path of the file `name` in the first of `dirs` (separated by
/// semicolons) that has it, or of those `search_directories` gives
/// (`search_in`).
pub(super) fn search(cpu: &mut Cpu, dirs: Option<&str>, name: &str) -> Option<String> {
    let dirs: Vec<String> = match dirs {
        Some(dirs) => dirs.split(';').map(str::to_string).collect(),
        None => search_directories(cpu),
    };
    search_in(cpu, &dirs, name)
}

/// The full path of the file or folder `name` that SearchPathA finds, in
/// the first of its directories that has it
/// (tests/win32/data/win98-path-more.txt).
fn search_any(cpu: &mut Cpu, dirs: Option<&str>, name: &str) -> Option<String> {
    let found = |cpu: &Cpu, full: &String| {
        cpu.bus.disk.is_file(&dos_path(full)) || super::is_directory(cpu, full)
    };
    if names_directory(name) {
        return Some(full_path(cpu, name)).filter(|full| found(cpu, full));
    }
    let dirs: Vec<String> = match dirs {
        Some(dirs) => dirs.split(';').map(str::to_string).collect(),
        None => search_directories(cpu),
    };
    let dirs = dirs.iter().filter(|dir| !dir.is_empty());
    dirs.map(|dir| full_path(cpu, &format!("{}\\{name}", dir.trim_end_matches('\\'))))
        .find(|full| found(cpu, full))
}

/// The full path of the file `name` in the first of the directories
/// `dirs` that has it. A name that says where the file is
/// (`names_directory`) is looked for there alone. Each directory is one
/// string here, since a long name can have a semicolon in it.
pub(super) fn search_in(cpu: &Cpu, dirs: &[String], name: &str) -> Option<String> {
    if names_directory(name) {
        let full = full_path(cpu, name);
        return cpu.bus.disk.is_file(&dos_path(&full)).then_some(full);
    }
    dirs.iter()
        .filter(|d| !d.is_empty())
        .map(|d| full_path(cpu, &format!("{}\\{}", d.trim_end_matches('\\'), name)))
        .find(|full| cpu.bus.disk.is_file(&dos_path(full)))
}

/// The full path of the file `name` where ShellExecuteExA and
/// FindExecutableA look for it: in `directory`, or the current one when it
/// is empty, then in the system and Windows directories and PATH's. The
/// running program's directory isn't one of them
/// (fixtures/probe-application-name), nor is the current one when a
/// `directory` is given, even one that isn't there (lines.c).
pub(super) fn search_from(cpu: &mut Cpu, directory: &str, name: &str) -> Option<String> {
    let mut dirs = vec![if directory.is_empty() {
        current_directory(cpu, cpu.bus.disk.get_current_drive())
    } else {
        directory.to_string()
    }];
    dirs.extend(shared_directories(cpu));
    search_in(cpu, &dirs, name)
}

/// Find the copy usable by VerFindFile. Its explicit directories skip
/// locked copies. Its remaining lookup chooses the first existing
/// copy, then checks whether it can be read.
pub(super) fn find_version_file(
    cpu: &mut Cpu,
    name: &str,
    app: &str,
    shared: bool,
) -> Option<String> {
    let readable = |cpu: &mut Cpu, full: &str| {
        let path = dos_path(full);
        cpu.bus.disk.is_file(&path)
            && !super::file::sharing_violation(cpu, &path, super::GENERIC_READ, super::FILE_SHARE_READ)
    };
    if names_directory(name) {
        let full = full_path(cpu, name);
        return readable(cpu, &full).then_some(full);
    }

    let dirs = if shared {
        [WINDOWS, SYSTEM, app]
    } else {
        [app, WINDOWS, SYSTEM]
    };
    for dir in dirs.into_iter().filter(|dir| !dir.is_empty()) {
        let dir = full_path(cpu, dir);
        let full = full_path(cpu, &format!("{}\\{name}", dir.trim_end_matches('\\')));
        if readable(cpu, &full) {
            return Some(full);
        }
    }

    let cwd = current_directory(cpu, cpu.bus.disk.get_current_drive());
    let program = program_directory(cpu);
    let path = environment(cpu, "PATH").unwrap_or_default();
    let full = [cwd.as_str(), program.as_str()]
        .into_iter()
        .chain(path.split(';'))
        .filter(|dir| !dir.is_empty())
        .map(|dir| full_path(cpu, &format!("{}\\{name}", dir.trim_end_matches('\\'))))
        .find(|full| cpu.bus.disk.is_file(&dos_path(full)))?;
    readable(cpu, &full).then_some(full)
}

/// Add `extension` to the path `name` if its file name has none, as
/// SearchPathA does.
pub(super) fn add_extension(name: &mut String, extension: &str) {
    let file = name.rsplit(['\\', '/']).next().unwrap_or("");
    if !file.contains('.') {
        name.push_str(extension);
    }
}

/// SearchPathA(path, name, extension, size, buffer, filepart): the full
/// path of the file `name`, with `extension` added if it has none, in
/// the directories of `path`, or where `search_directories` says.
pub(super) fn search_path(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[dirs, name, extension, size, buffer, filepart] = args else {
        unreachable!()
    };
    let dirs = if dirs == 0 {
        None
    } else {
        Some(string_at(cpu, dirs)?)
    };
    if name == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let mut name = string_at(cpu, name)?;
    if extension != 0 {
        let extension = string_at(cpu, extension)?;
        add_extension(&mut name, &extension);
    }
    if name.is_empty() && dirs.is_some() {
        // In a folder an empty name is a file that isn't there
        // (tests/win32/data/win98-path-more.txt).
        set_error(cpu, ERROR_FILE_NOT_FOUND);
        return Some(0);
    }
    if name.is_empty() || has_bad_characters(cpu, &name) {
        set_error(cpu, ERROR_BAD_PATHNAME);
        return Some(0);
    }
    match search_any(cpu, dirs.as_deref(), &name) {
        Some(full) => put_path(cpu, buffer, size, filepart, &full),
        None => {
            let full = full_path(cpu, &name);
            let code = if names_directory(&name) && !has_wildcards(&full) {
                not_found(cpu, &full)
            } else {
                ERROR_FILE_NOT_FOUND
            };
            set_error(cpu, code);
            Some(0)
        }
    }
}

/// The path at `at` as DOS takes it. For none, an empty one or one that has
/// a bad character, the last error is set and None is inside. None if a page
/// isn't there.
pub(super) fn path_arg(cpu: &mut Cpu, at: u32) -> Option<Option<String>> {
    if at == 0 {
        set_error(cpu, ERROR_PATH_NOT_FOUND);
        return Some(None);
    }
    let name = string_at(cpu, at)?;
    if name.is_empty() || has_bad_characters(cpu, &name) {
        set_error(cpu, ERROR_BAD_PATHNAME);
        return Some(None);
    }
    Some(Some(win32_path(cpu, &name)))
}

/// Whether a full path is a drive's root ("C:\").
pub(crate) fn is_root(full: &str) -> bool {
    full.len() <= 3
}

/// CreateDirectoryA(path, security).
pub(super) fn create_directory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !directory_args(cpu, &args[..1], args[1]) {
        return Some(FALSE);
    }
    let path = dos_path(&string_at(cpu, args[0])?);
    let done = make_directory(cpu, &path);
    let done = file_trouble::note(cpu, Asked::MakeFolder, &path, done);
    Some(result(cpu, done))
}

/// CreateDirectoryExA(template, path, security): a directory with the
/// attributes of `template`, which can be a file
/// (fixtures/probe-create-directory-ex).
pub(super) fn create_directory_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !directory_args(cpu, &args[..2], args[2]) {
        return Some(FALSE);
    }
    let template = dos_path(&string_at(cpu, args[0])?);
    let path = dos_path(&string_at(cpu, args[1])?);
    let done = make_directory_like(cpu, &template, &path);
    let done = file_trouble::note(cpu, Asked::MakeFolder, &path, done);
    Some(result(cpu, done))
}

/// Make the directory `path` with the attributes of `template`, both as
/// `dos_path` gives them.
fn make_directory_like(cpu: &mut Cpu, template: &str, path: &str) -> Result<(), u32> {
    let attr = template_attributes(cpu, template)?;
    make_directory(cpu, path)?;
    match attr & SETTABLE_ATTRIBUTES {
        0 => Ok(()),
        attr => set_attributes(cpu, path, attr),
    }
}

/// Whether the names at `names` and the security attributes of a call
/// that makes a directory can be read, NULL being no name: if not, the
/// error is set.
fn directory_args(cpu: &mut Cpu, names: &[u32], security: u32) -> bool {
    const SECURITY_ATTRIBUTES: u32 = 12;
    let bad = |cpu: &mut Cpu, at| virtual_memory::bad_string(cpu, at, u32::MAX, 1) != FALSE;
    let good = names.iter().all(|&at| at != 0 && !bad(cpu, at))
        && (security == 0
            || virtual_memory::allows(cpu, security, SECURITY_ATTRIBUTES, false));
    if !good {
        set_error(cpu, ERROR_INVALID_PARAMETER);
    }
    good
}

/// The longest full path a new directory can have, without a backslash
/// at its end.
const MAX_DIRECTORY: usize = 246;

/// What a directory's name is given for: CreateDirectoryExA's template or
/// the new directory. Their errors differ.
#[derive(Clone, Copy, PartialEq)]
enum NameOf {
    Template,
    New,
}

/// The full path a directory's name (as `dos_path` gives it) stands for,
/// or the error of Windows 98 SE, which checks in this order
/// (fixtures/probe-create-directory-ex).
fn directory_name(cpu: &mut Cpu, path: &str, of: NameOf) -> Result<String, u32> {
    // A name that can't be there, and one of a device.
    let (limit, odd, device) = match of {
        NameOf::Template => (MAX_PATH - 1, ERROR_FILE_NOT_FOUND, ERROR_FILE_NOT_FOUND),
        NameOf::New => (MAX_DIRECTORY, ERROR_PATH_NOT_FOUND, ERROR_ACCESS_DENIED),
    };
    // A server's name alone is no path, and rust-dos has no network.
    if let Some(network) = path.strip_prefix("\\\\") {
        return Err(if network.split('\\').count() > 2 {
            ERROR_ACCESS_DENIED
        } else {
            ERROR_BAD_PATHNAME
        });
    }
    let full = full_path(cpu, path);
    // A char is one of the program's bytes.
    if trim_slash(&full).chars().count() > limit {
        return Err(ERROR_FILENAME_EXCED_RANGE);
    }
    let bad_drive = matches!(path.as_bytes(), [d, b':', ..] if !d.is_ascii_alphabetic());
    if path.is_empty() || bad_drive || has_bad_characters(cpu, path) {
        return Err(ERROR_BAD_PATHNAME);
    }
    if names_wildcards(cpu, path) {
        return Err(odd);
    }
    let (drive, rest) = full.split_at(3);
    let mut parts = Vec::new();
    for part in rest.split('\\').filter(|part| !part.is_empty()) {
        let dots = part.trim_end_matches(' ');
        if dots.is_empty() || !part.trim_end_matches(['.', ' ']).is_empty() {
            // Only spaces: the folder it is in.
            if !dots.is_empty() {
                parts.push(part);
            }
        } else if dots.contains(' ') {
            // Spaces before the dots: the folder it is in too.
        } else if dots.len() < part.len() {
            return Err(ERROR_ACCESS_DENIED);
        } else {
            // "..." is two folders up, "...." three.
            parts.truncate(parts.len().saturating_sub(dots.len() - 1));
        }
    }
    let Some((leaf, folders)) = parts.split_last() else {
        return Ok(drive.to_string());
    };
    // A quote, or a colon that ends no drive.
    let quoted = |part: &str| part.contains(['"', ':']);
    if quoted(leaf) {
        return Err(odd);
    }
    if folders.iter().any(|part| quoted(part)) {
        return Err(ERROR_PATH_NOT_FOUND);
    }
    let lpt4 = leaf.eq_ignore_ascii_case("LPT4");
    if lpt4 || char_device(leaf).is_some() {
        let folder = format!("{drive}{}", folders.join("\\"));
        let there = attributes(cpu, &folder).is_ok_and(|a| a & FILE_ATTRIBUTE_DIRECTORY != 0);
        return Err(if there && !lpt4 { device } else { ERROR_PATH_NOT_FOUND });
    }
    Ok(format!("{drive}{}", parts.join("\\")))
}

/// The attributes of CreateDirectoryExA's template.
fn template_attributes(cpu: &mut Cpu, path: &str) -> Result<u32, u32> {
    let full = directory_name(cpu, path, NameOf::Template)?;
    attributes(cpu, &full)
}

/// Whether the full path `full` is on a CD-ROM drive.
fn is_cd(cpu: &Cpu, full: &str) -> bool {
    cpu.bus.disk.drive_kind(drive_of(full)) == Some(crate::disk::DriveKind::CdRom)
}

/// TRUE for `Ok`, or FALSE with the error set.
fn result(cpu: &mut Cpu, done: Result<(), u32>) -> u32 {
    match done {
        Ok(()) => TRUE,
        Err(code) => {
            set_error(cpu, code);
            FALSE
        }
    }
}

/// Make the directory `path` (as `dos_path` gives it). The errors are
/// Windows 98 SE's (fixtures/probe-create-directory-ex).
pub(super) fn make_directory(cpu: &mut Cpu, path: &str) -> Result<(), u32> {
    let full = directory_name(cpu, path, NameOf::New)?;
    let on_cd = is_cd(cpu, &full);
    let disk = &mut cpu.bus.disk;
    if is_root(&full) {
        return Err(if disk.is_mounted(drive_of(&full)) {
            ERROR_ALREADY_EXISTS
        } else {
            ERROR_PATH_NOT_FOUND
        });
    }
    // A folder another program made since a read that lacked it is there
    // (`look_again`), and the call fails with ERROR_ALREADY_EXISTS.
    // `create_directory` looks again too, but answers access denied.
    disk.look_again();
    if disk.exists(&full) {
        return Err(ERROR_ALREADY_EXISTS);
    }
    if on_cd {
        return Err(ERROR_DISK_FULL);
    }
    disk.long_name_call(|disk| disk.create_directory(&full))
        .map_err(u32::from)
}

/// RemoveDirectoryA(path): an empty directory, not the current one.
pub(super) fn remove_directory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        set_error(cpu, ERROR_PATH_NOT_FOUND);
        return Some(FALSE);
    }
    let name = string_at(cpu, args[0])?;
    let path = win32_path(cpu, &name);
    // As the name was given: `win32_path` can have taken the part with a
    // bad character out.
    let done = match has_bad_characters(cpu, &name) {
        true => Err(ERROR_BAD_PATHNAME),
        false => unmake_directory(cpu, &path),
    };
    let done = file_trouble::note(cpu, Asked::RemoveFolder, &path, done);
    Some(result(cpu, done))
}

/// Remove the empty directory `path` (as `dos_path` gives it).
///
/// Windows 98 SE compares the normalized path string case-insensitively
/// against the process's single current directory before touching the
/// disk, failing with ERROR_CURRENT_DIRECTORY (16) even on a read-only
/// drive (`tests/win32/data/win98-remove-directory.txt`).
pub(super) fn unmake_directory(cpu: &mut Cpu, path: &str) -> Result<(), u32> {
    if path.is_empty() || has_bad_characters(cpu, path) {
        return Err(ERROR_BAD_PATHNAME);
    }
    if names_wildcards(cpu, path) {
        return Err(ERROR_PATH_NOT_FOUND);
    }
    let full = full_path(cpu, path);
    if full.starts_with("\\\\") {
        return Err(ERROR_BAD_NETPATH);
    }
    // Trailing-space dot segments (". ", ".. ") would otherwise fold to
    // "." / ".." in `DiskController::dos_component`; Windows 98 SE returns
    // ERROR_ACCESS_DENIED (5) for ". " instead of ERROR_CURRENT_DIRECTORY
    // (`tests/win32/data/win98-remove-directory.txt`).
    if full
        .get(3..)
        .unwrap_or("")
        .split('\\')
        .any(|p| p != "." && p != ".." && matches!(p.trim_end_matches(' '), "." | ".."))
    {
        return Err(ERROR_ACCESS_DENIED);
    }
    let full = trim_slash(&full);
    let cwd = current_directory(cpu, cpu.bus.disk.get_current_drive());
    if full.to_uppercase() == trim_slash(&cwd).to_uppercase() {
        return Err(ERROR_CURRENT_DIRECTORY);
    }
    let cleared = cpu
        .bus
        .disk
        .remove_directory_for_win32(full)
        .map_err(u32::from)?;
    if let Some(drive) = cleared {
        cpu.bus
            .win32
            .long_dirs
            .retain(|(s, _)| drive_of(s) != drive);
        crate::win32::dos(cpu, |cpu| crate::dos_data::write_cds(&mut cpu.bus, drive));
    }
    Ok(())
}

/// DeleteFileA(path): a file; a directory is access denied.
pub(super) fn delete_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(path) = path_arg(cpu, args[0])? else {
        return Some(FALSE);
    };
    let done = delete(cpu, &path);
    let done = file_trouble::note(cpu, Asked::Delete, &path, done);
    Some(result(cpu, done))
}

/// Delete the file `path` (as `dos_path` gives it).
pub(super) fn delete(cpu: &mut Cpu, path: &str) -> Result<(), u32> {
    if names_wildcards(cpu, path) {
        return Err(ERROR_FILE_NOT_FOUND);
    }
    let disk = &mut cpu.bus.disk;
    if disk.is_directory(path) {
        return Err(ERROR_ACCESS_DENIED);
    }
    // A read-only file stays, which hosts don't all see to.
    if disk.get_file_attribute(path).is_ok_and(|a| a & 0x01 != 0) {
        return Err(ERROR_ACCESS_DENIED);
    }
    // So does a program's or DLL's file while a process has it loaded.
    if super::loaded_module(cpu, path) {
        return Err(ERROR_ACCESS_DENIED);
    }
    cpu.bus.disk.delete_file(path).map_err(u32::from)
}

/// A file's bytes, its DOS time and date and its attributes.
type Whole = (Vec<u8>, (u16, u16), u16);

/// The file `path`, read through DOS.
pub(super) fn read_whole(cpu: &mut Cpu, path: &str) -> Result<Whole, u32> {
    read_while(cpu, path, |_| true)
}

/// The file `path`, read through DOS as long as `keep` is true of the
/// bytes read so far: a reader that sees from its first ones that the
/// file isn't one it takes stops there.
pub(super) fn read_while(
    cpu: &mut Cpu,
    path: &str,
    keep: impl Fn(&[u8]) -> bool,
) -> Result<Whole, u32> {
    let sft = open_to_read(cpu, path)?;
    let mut data = Vec::new();
    let result = loop {
        if !keep(&data) {
            break Ok(());
        }
        match cpu.bus.disk.read_file(sft, 0x8000) {
            Ok(bytes) if bytes.is_empty() => break Ok(()),
            Ok(bytes) => {
                // The drive's time and noise, as a handle's read takes
                // them.
                let n = bytes.len() as u32;
                data.extend(bytes);
                crate::interrupts::int21::bus_file_io(&mut cpu.bus, sft, n, Some(false));
            }
            Err(code) => break Err(code as u32),
        }
    };
    let disk = &mut cpu.bus.disk;
    let stamp = disk.file_time(sft).unwrap_or((0, 0x21));
    disk.close_file(sft);
    let attr = disk.get_file_attribute(path).unwrap_or(0x20);
    result.map(|()| (data, stamp, attr))
}

/// The file `path` opened through DOS to read, others still free to
/// write it: its file table entry.
fn open_to_read(cpu: &mut Cpu, path: &str) -> Result<u16, u32> {
    let psp = cpu.bus.win32.psp;
    let disk = &mut cpu.bus.disk;
    if disk.is_directory(path) {
        return Err(ERROR_ACCESS_DENIED);
    }
    // As a Win32 open, which a full DOS file table doesn't stop.
    disk.win32_open_call(|disk| disk.open_file(path, 0x20, psp))
        .map_err(|e| e as u32)
}

/// Run `parts` on the file at the DOS path `path`, opened as read_whole
/// opens it, with a function that reads parts of it (`ReadAt`). The
/// file is closed after. A seek or read that fails gives its error, as
/// read_whole does, whatever `parts` made of the None it got.
pub(super) fn read_parts<R>(
    cpu: &mut Cpu,
    path: &str,
    parts: impl FnOnce(&mut ReadAt) -> R,
) -> Result<R, u32> {
    let sft = open_to_read(cpu, path)?;
    let disk = &mut cpu.bus.disk;
    let mut failed = None;
    let mut read = |offset: usize, len: usize| -> Option<Vec<u8>> {
        // An offset past what a seek takes is past the end of the file.
        let to = i64::try_from(offset).ok()?;
        if let Err(code) = disk.seek_file(sft, to, 0) {
            failed.get_or_insert(code);
            return None;
        }
        let mut data = Vec::with_capacity(len.min(1 << 20));
        while data.len() < len {
            match disk.read_file(sft, (len - data.len()).min(0x8000)) {
                Ok(bytes) if !bytes.is_empty() => data.extend(bytes),
                Ok(_) => return None,
                Err(code) => {
                    failed.get_or_insert(code);
                    return None;
                }
            }
        }
        Some(data)
    };
    let result = parts(&mut read);
    disk.close_file(sft);
    match failed {
        Some(code) => Err(code as u32),
        None => Ok(result),
    }
}

/// Copy the file `from` to `to` through DOS: its bytes, time and
/// read-only attribute.
fn copy(cpu: &mut Cpu, from: &str, to: &str) -> Result<(), u32> {
    use super::file::{
        CREATE_ALWAYS, ERROR_SHARING_VIOLATION, GENERIC_READ, GENERIC_WRITE, sharing_violation,
        write_refused,
    };
    // The source is read sharing reading and writing, the copy written
    // sharing nothing, as handles of them would be.
    if sharing_violation(cpu, from, GENERIC_READ, 3) {
        return Err(ERROR_SHARING_VIOLATION);
    }
    let (data, stamp, attr) = read_whole(cpu, from)?;
    if cpu.bus.disk.is_file(to) && sharing_violation(cpu, to, GENERIC_WRITE, 0) {
        // A read-only file refuses the copy first, open or not
        // (fixtures/probe-temp-file-name).
        return Err(if write_refused(cpu, to, GENERIC_WRITE, CREATE_ALWAYS) {
            ERROR_ACCESS_DENIED
        } else {
            ERROR_SHARING_VIOLATION
        });
    }
    let disk = &mut cpu.bus.disk;
    if disk.is_directory(to) {
        return Err(ERROR_ACCESS_DENIED);
    }
    // DOS's error of a full disk is 39, Windows's 112 (Windows 98 SE,
    // WMOVE.EXE of fixtures/probe-msvcrt-wide-files).
    disk.long_name_call(|disk| disk.write_whole_file(to, &data, Some(stamp)))
        .map_err(|e| match e as u32 {
            39 => ERROR_DISK_FULL,
            e => e,
        })?;
    if attr & 0x01 != 0 {
        let _ = disk.set_file_attribute(to, 0x01);
    }
    Ok(())
}

/// CopyFileA(from, to, fail if there): the file's copy, made anew.
pub(super) fn copy_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(from) = path_arg(cpu, args[0])? else {
        return Some(FALSE);
    };
    let Some(to) = path_arg(cpu, args[1])? else {
        return Some(FALSE);
    };
    let done = copy_path(cpu, &from, &to, args[2] != 0);
    note_copy(cpu, &from, &to, done);
    if done.is_ok() {
        // Windows 98 SE clears it (fixtures/probe-temp-file-name).
        set_error(cpu, 0);
    }
    Some(result(cpu, done))
}

/// Note a copy of `from` to `to` that failed: the file that wasn't there,
/// or the one that couldn't be made.
pub(super) fn note_copy(cpu: &mut Cpu, from: &str, to: &str, done: Result<(), u32>) {
    if let Err(code) = done {
        let (asked, path) = match cpu.bus.disk.is_file(from) {
            true => (Asked::Create, to),
            false => (Asked::Copy, from),
        };
        file_trouble::failed(cpu, asked, path, code);
    }
}

/// Note a rename of `from` to `to` that failed, by the name that is in its
/// way.
pub(crate) fn note_move(cpu: &mut Cpu, from: &str, to: &str, done: Result<(), u32>) {
    if let Err(code) = done {
        let (asked, path) = match cpu.bus.disk.exists(from) {
            true => (Asked::RenameTo, to),
            false => (Asked::Rename, from),
        };
        file_trouble::failed(cpu, asked, path, code);
    }
}

/// Copy the file `from` to `to` (as `dos_path` gives them) as CopyFileA
/// does, failing if `to` is there and `fail_if_there`.
pub(super) fn copy_path(
    cpu: &mut Cpu,
    from: &str,
    to: &str,
    fail_if_there: bool,
) -> Result<(), u32> {
    if names_wildcards(cpu, from) {
        return Err(ERROR_FILE_NOT_FOUND);
    }
    if !cpu.bus.disk.is_file(from) {
        let full = full_path(cpu, from);
        return Err(not_found(cpu, &full));
    }
    if names_wildcards(cpu, to) {
        return Err(ERROR_FILE_NOT_FOUND);
    }
    cpu.bus.disk.look_again();
    // A file copied to itself: there already.
    let same = full_path(cpu, from).eq_ignore_ascii_case(&full_path(cpu, to));
    if same || (fail_if_there && cpu.bus.disk.exists(to)) {
        return Err(ERROR_FILE_EXISTS);
    }
    copy(cpu, from, to)
}

/// The sharing that the handles CreateFileA opened of the file at `path`
/// all allow (FILE_SHARE_READ, FILE_SHARE_WRITE), or None if none has it
/// open. A file on a CD allows both, since its sharing isn't checked
/// (`DiskController::on_cd`), and one that is out of the drive isn't the
/// one of its name on the disc that is in (`DiskController::disc_out`).
pub(super) fn open_sharing(cpu: &Cpu, path: &str) -> Option<u32> {
    let disk = &cpu.bus.disk;
    let path = disk.qualify_path(path)?;
    let both = super::FILE_SHARE_READ | super::FILE_SHARE_WRITE;
    let objects = cpu.bus.win32.objects.objects.iter().flatten();
    objects
        .filter_map(|o| match o.kind {
            Kind::File { sft, share, .. } => disk
                .open_path(sft)
                .is_some_and(|p| p.eq_ignore_ascii_case(&path) && !disk.disc_out(sft))
                .then(|| if disk.on_cd(sft) { both } else { share }),
            _ => None,
        })
        .reduce(|a, b| a & b)
}

/// MoveFileA(from, to): a file or directory renamed, or a file moved to
/// another drive (copied, then deleted). The new name mustn't be there,
/// and Windows 9x refuses to rename a file a program has open.
pub(super) fn move_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(from) = path_arg(cpu, args[0])? else {
        return Some(FALSE);
    };
    // A name to move that isn't there comes before a bad new one, which it
    // doesn't for CopyFileA (tests/win32/data/win98-path-more.txt).
    let gone = missing(cpu, &from);
    if let Some(code) = gone.filter(|_| args[1] != 0) {
        note_move(cpu, &from, "", Err(code));
        set_error(cpu, code);
        return Some(FALSE);
    }
    let Some(to) = path_arg(cpu, args[1])? else {
        return Some(FALSE);
    };
    let done = move_path(cpu, &from, &to);
    note_move(cpu, &from, &to, done);
    Some(result(cpu, done))
}

/// The error of MoveFileA for a name to move that isn't there.
pub(super) fn missing(cpu: &mut Cpu, from: &str) -> Option<u32> {
    let full = full_path(cpu, from);
    let full = trim_slash(&full);
    if has_wildcards(full) {
        Some(ERROR_FILE_NOT_FOUND)
    } else if !cpu.bus.disk.exists(from) {
        Some(not_found(cpu, full))
    } else {
        None
    }
}

/// Move or rename `from` to `to` (as `dos_path` gives them) as MoveFileA
/// does.
pub(super) fn move_path(cpu: &mut Cpu, from: &str, to: &str) -> Result<(), u32> {
    // A folder may be named with a slash at its end ("C:\SAVES\"), which
    // DOS's rename refuses (`rename_file`).
    let (from_full, to_full) = (full_path(cpu, from), full_path(cpu, to));
    let (from_full, to_full) = (trim_slash(&from_full), trim_slash(&to_full));
    if let Some(code) = missing(cpu, from) {
        return Err(code);
    }
    if has_wildcards(to_full) {
        return Err(ERROR_FILE_NOT_FOUND);
    }
    // The same name in another case renames it (`rename_file`).
    let recased = from_full.eq_ignore_ascii_case(to_full);
    if from_full == to_full {
        return Ok(());
    }
    let same_drive = drive_of(from_full) == drive_of(to_full);
    // Nor anything on a CD (fixtures/probe-cd-change, cdmore.c).
    if same_drive && is_cd(cpu, from_full) {
        return Err(ERROR_ACCESS_DENIED);
    }
    // Nor one whose program or DLL a process has loaded.
    let in_use = open_sharing(cpu, from).is_some() || super::loaded_module(cpu, from);
    if in_use && same_drive {
        return Err(ERROR_ACCESS_DENIED);
    }
    // A file another program made under the new name since a read that
    // lacked it is there (`look_again`), so `name_taken` finds it and the
    // move fails, from another drive too.
    cpu.bus.disk.look_again();
    let disk = &mut cpu.bus.disk;
    // So does another of the file's own names: Windows 98 renames "Third
    // file.txt" to its alias "THIRDF~1.TXT" (`rename_file`).
    let itself = recased || disk.file_key(to) == disk.file_key(from);
    // A shown system file doesn't take the name (`name_taken`): the move
    // puts the file in its place, as a copy over it does.
    if disk.name_taken(to) && !itself {
        // To another drive it is a copy that fails if the name is there.
        let kept = disk.is_directory(to) || disk.get_file_attribute(to).is_ok_and(|a| a & 1 != 0);
        return Err(match (same_drive, kept) {
            (true, _) => ERROR_ALREADY_EXISTS,
            (false, true) => ERROR_ACCESS_DENIED,
            (false, false) => ERROR_FILE_EXISTS,
        });
    }
    if same_drive {
        disk.long_name_call(|disk| disk.rename_file(from_full, to_full))
            .map_err(|e| e as u32)
    } else if disk.windows_drive_kind(drive_of(to_full)).is_none() || disk.is_directory(from) {
        // A folder doesn't move to another drive, and nothing to one that
        // isn't there (Windows 98 SE, WMOVE.EXE of
        // fixtures/probe-msvcrt-wide-files, as for the rest here).
        Err(ERROR_ACCESS_DENIED)
    } else if to_full
        .rsplit_once('\\')
        .is_some_and(|(folder, _)| folder.len() > 2 && !disk.is_directory(folder))
    {
        // The write would make the folder on a disk image.
        Err(ERROR_PATH_NOT_FOUND)
    } else {
        copy(cpu, from_full, to_full)?;
        // A read-only file is deleted too, but the first try leaves this
        // last error. A file in use or on a CD stays, and the move succeeds
        // all the same.
        if in_use {
            set_error(cpu, ERROR_ACCESS_DENIED);
        } else if delete(cpu, from_full).is_err() {
            set_error(cpu, ERROR_ACCESS_DENIED);
            let disk = &mut cpu.bus.disk;
            if disk.set_file_attribute(from_full, 0).is_ok() {
                let _ = disk.delete_file(from_full);
            }
        }
        Ok(())
    }
}

/// GetFileAttributesA(path): FILE_ATTRIBUTE_* as DOS's attributes have
/// them, or INVALID_FILE_ATTRIBUTES.
pub(super) fn get_file_attributes(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(path) = path_arg(cpu, args[0])? else {
        return Some(INVALID_FILE_ATTRIBUTES);
    };
    match attributes(cpu, &path) {
        Ok(attr) => Some(attr),
        Err(code) => {
            set_error(cpu, code);
            Some(INVALID_FILE_ATTRIBUTES)
        }
    }
}

/// The attributes of `path` (as `dos_path` gives it), as
/// GetFileAttributesA has them.
pub(super) fn attributes(cpu: &mut Cpu, path: &str) -> Result<u32, u32> {
    let full = full_path(cpu, path);
    if has_wildcards(&full) {
        return Err(ERROR_FILE_NOT_FOUND);
    }
    let disk = &cpu.bus.disk;
    if is_root(&full) {
        return if disk.is_mounted(drive_of(&full)) {
            Ok(FILE_ATTRIBUTE_DIRECTORY)
        } else {
            Err(ERROR_PATH_NOT_FOUND)
        };
    }
    disk.windows_attributes(trim_slash(&full))
        .map_err(u32::from)
}

/// SetFileAttributesA(path, attributes): DOS's (read-only, hidden,
/// system, archive), of which host drives keep read-only.
pub(super) fn set_file_attributes(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(path) = path_arg(cpu, args[0])? else {
        return Some(FALSE);
    };
    let attr = if args[1] == FILE_ATTRIBUTE_NORMAL {
        0
    } else {
        args[1] & SETTABLE_ATTRIBUTES
    };
    let done = set_attributes(cpu, &path, attr);
    Some(result(cpu, done))
}

/// Set the DOS attributes of `path` (as `dos_path` gives it).
pub(super) fn set_attributes(cpu: &mut Cpu, path: &str, attr: u32) -> Result<(), u32> {
    if names_wildcards(cpu, path) {
        return Err(ERROR_FILE_NOT_FOUND);
    }
    cpu.bus
        .disk
        .set_file_attribute(path, attr as u16)
        .map_err(u32::from)
}

/// Whether `name` matches the pattern `pattern` as Windows 95 matches
/// them: '*' any characters, '?' one or none at the end of a name or its
/// extension, "*.*" anything, and a '.' at the pattern's end a name with
/// no extension. Case doesn't count.
pub(crate) fn matches(name: &str, pattern: &str) -> bool {
    fn glob(n: &[u8], p: &[u8]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some((b'*', rest)) => (0..=n.len()).any(|i| glob(&n[i..], rest)),
            Some((b'?', rest)) => {
                (!n.is_empty() && glob(&n[1..], rest))
                    || ((n.is_empty() || n[0] == b'.') && glob(n, rest))
            }
            Some((b'.', rest)) if n.is_empty() => glob(n, rest),
            Some((c, rest)) => {
                n.first().is_some_and(|b| b.eq_ignore_ascii_case(c)) && glob(&n[1..], rest)
            }
        }
    }
    pattern == "*.*" || glob(name.as_bytes(), pattern.as_bytes())
}

/// The entries of the directory `dir` (a full path) whose long or short
/// names match `pattern`. On a host drive only those are statted, and a
/// pattern without wildcards is looked up as a path is
/// (`DiskController::list_directory_where`): installers ask for each file
/// they are about to copy, in folders of hundreds.
pub(crate) fn find_entries(cpu: &Cpu, dir: &str, pattern: &str) -> Result<Vec<FindEntry>, u32> {
    let disk = &cpu.bus.disk;
    let spec = format!("{}\\*.*", dir.trim_end_matches('\\'));
    let wanted = NameFilter {
        keep: &|long, short| matches(long, pattern) || matches(short, pattern),
        name: (!has_wildcards(pattern)).then_some(pattern),
    };
    let listed = disk
        .list_directory_where(&spec, 0x16, &wanted)
        .map_err(|e| e as u32)?;
    // A miss needs no long names: reading them stats the folder again.
    if listed.is_empty() {
        return Ok(Vec::new());
    }
    // The long name of each short one, the first where two had one.
    let names = disk.long_names(dir).unwrap_or_default();
    let mut long = HashMap::new();
    for (name, short) in names.iter() {
        long.entry(short.as_str()).or_insert(name.as_str());
    }
    let mut entries = Vec::new();
    let drive = drive_of(&spec);
    for entry in listed {
        let name = long
            .get(entry.filename.as_str())
            .map_or_else(|| entry.filename.clone(), |name| name.to_string());
        if !matches(&name, pattern) && !matches(&entry.filename, pattern) {
            continue;
        }
        let short = if name == entry.filename {
            String::new()
        } else {
            entry.filename.clone()
        };
        entries.push(FindEntry {
            attributes: disk.windows_attributes_on(drive, entry.attr as u32),
            date: entry.dos_date,
            time: entry.dos_time,
            size: entry.size,
            name,
            short,
        });
    }
    // A directory's own entries come first, "." before "..", as they do
    // on FAT; the DOS listing has them the other way round.
    let dots = |e: &FindEntry| match e.name.as_str() {
        "." => 0,
        ".." => 1,
        _ => 2,
    };
    entries.sort_by_key(dots);
    // A name with a "~" that no entry has may be the alias DOSBox's rule
    // gave one (`DiskController::old_alias_entry`): the search finds that
    // entry, as CreateFileA does, by the alias it has.
    if entries.is_empty()
        && !has_wildcards(pattern)
        && let Some((_, short)) = disk.old_alias_entry(dir, pattern)
        && !short.eq_ignore_ascii_case(pattern)
    {
        return find_entries(cpu, dir, &short);
    }
    Ok(entries)
}

/// Write `entry` as the WIN32_FIND_DATAA at `at`.
fn write_find_data(cpu: &mut Cpu, at: u32, entry: &FindEntry) -> Option<()> {
    if !cpu.bus.guest_probe(at, FIND_DATA, true) {
        return None;
    }
    cpu.bus.guest_fill(at, FIND_DATA, 0);
    cpu.bus.guest_write_32(at, entry.attributes);
    let ticks = crate::win32::convert::dos_to_ticks(entry.date, entry.time).unwrap_or(0);
    for time in 0..3 {
        cpu.bus.guest_write_32(at + 4 + 8 * time, ticks as u32);
        cpu.bus
            .guest_write_32(at + 8 + 8 * time, (ticks >> 32) as u32);
    }
    cpu.bus.guest_write_32(at + 32, entry.size);
    let mut name = crate::dosstr::to_bytes(&entry.name);
    name.truncate(MAX_PATH - 1);
    cpu.bus.guest_write_bytes(at + FIND_NAME, &name);
    let mut short = crate::dosstr::to_bytes(&entry.short);
    short.truncate(13);
    cpu.bus.guest_write_bytes(at + FIND_SHORT_NAME, &short);
    Some(())
}

/// FindFirstFileA's search for the DOS path `path`: every file or
/// directory whose name matches its last part in the directory before
/// it, or the device it names. ERROR_FILE_NOT_FOUND when nothing
/// matches, ERROR_PATH_NOT_FOUND when there is no such directory.
pub(crate) fn find_path(cpu: &Cpu, path: &str) -> Result<Vec<FindEntry>, u32> {
    let full = full_path(cpu, path);
    let (dir, pattern) = match full.rfind('\\') {
        Some(i) if i <= 2 => (&full[..3], &full[i + 1..]),
        Some(i) => (&full[..i], &full[i + 1..]),
        None => (full.as_str(), ""),
    };
    let disk = &cpu.bus.disk;
    if !disk.is_directory(dir) {
        Err(ERROR_PATH_NOT_FOUND)
    } else if pattern.is_empty() {
        Err(ERROR_FILE_NOT_FOUND)
    } else if disk.device(pattern).is_some() && !has_wildcards(pattern) {
        Ok(vec![FindEntry {
            attributes: FILE_ATTRIBUTE_DEVICE,
            name: pattern.to_string(),
            date: 0x21,
            ..FindEntry::default()
        }])
    } else {
        find_entries(cpu, dir, pattern).and_then(|e| {
            if e.is_empty() {
                Err(ERROR_FILE_NOT_FOUND)
            } else {
                Ok(e)
            }
        })
    }
}

/// FindFirstFileA(pattern, data): the first file or directory whose name
/// matches the last part of `pattern` in the directory before it, to
/// `data`, and a handle for FindNextFileA; a device's name finds the
/// device. INVALID_HANDLE_VALUE with ERROR_FILE_NOT_FOUND when nothing
/// matches, ERROR_PATH_NOT_FOUND when there is no such directory.
pub(super) fn find_first_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(path) = path_arg(cpu, args[0])? else {
        return Some(INVALID_HANDLE_VALUE);
    };
    let found = find_path(cpu, &path);
    cpu.bus.log_listing_notes();
    let mut entries = match found {
        Ok(entries) => entries,
        Err(code) => {
            set_error(cpu, code);
            return Some(INVALID_HANDLE_VALUE);
        }
    };
    let first = entries.remove(0);
    write_find_data(cpu, args[1], &first)?;
    Some(object::create(cpu, Kind::Find { entries }, None))
}

/// FindNextFileA(handle, data): the search's next entry, or
/// ERROR_NO_MORE_FILES.
pub(super) fn find_next_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = object::resolve(cpu, args[0]);
    let entries = match id.and_then(|id| object::objects(cpu).get_mut(id)) {
        Some(object::Object {
            kind: Kind::Find { entries },
            ..
        }) => entries,
        _ => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            return Some(FALSE);
        }
    };
    let Some(next) = entries.first().cloned() else {
        set_error(cpu, ERROR_NO_MORE_FILES);
        return Some(FALSE);
    };
    write_find_data(cpu, args[1], &next)?;
    if let Some(id) = id
        && let Some(object::Object {
            kind: Kind::Find { entries },
            ..
        }) = object::objects(cpu).get_mut(id)
    {
        entries.remove(0);
    }
    Some(TRUE)
}

/// FindClose(handle): the search's handle goes.
pub(super) fn find_close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !matches!(object::kind_of(cpu, args[0]), Some(Kind::Find { .. })) {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    }
    object::close(cpu, args[0]);
    Some(TRUE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A FAT volume keeps the hidden, system and archive attributes too,
    /// which a folder of the host doesn't, so the ones CreateDirectoryExA
    /// copies show there.
    #[test]
    fn a_new_directory_takes_its_templates_attributes() {
        let dir = crate::test_dir::path("create-directory-ex-fat");
        std::fs::create_dir(&dir).unwrap();
        let image = dir.join("d.img");
        crate::diskimage::DiskImage::blank_hard_disk("d.img", 8 << 20, Some("D"))
            .unwrap()
            .copy_to(&image)
            .unwrap();
        let mut cpu = Cpu::new(dir);
        // As a program's call has it (`stubs::call`).
        cpu.bus.disk.set_long_name_call(true);
        let options = crate::disk::MountOptions::default();
        cpu.bus
            .disk
            .mount(crate::disk::DRIVE_D, &image, options, false)
            .unwrap();
        for attr in [0, 0x01, 0x02, 0x04, 0x20, 0x27] {
            let (template, new) = (format!("D:\\T{attr}"), format!("D:\\A new one {attr}"));
            make_directory(&mut cpu, &template).unwrap();
            set_attributes(&mut cpu, &template, attr).unwrap();
            make_directory_like(&mut cpu, &template, &new).unwrap();
            assert_eq!(attributes(&mut cpu, &new), Ok(0x10 | attr));
        }
    }

    /// A CD's folders have no attributes and its files are read-only
    /// alone, by name, in a search and for a new directory. No directory
    /// can be made on one, and nothing renamed.
    #[test]
    fn a_cd_has_templates_and_no_room() {
        let dir = crate::test_dir::path("create-directory-ex-cd");
        let cd = dir.join("cd");
        std::fs::create_dir_all(cd.join("FOLDER")).unwrap();
        std::fs::write(cd.join("FILE.TXT"), b"").unwrap();
        let mut cpu = Cpu::new(dir);
        cpu.bus.disk.set_long_name_call(true);
        let options = crate::disk::MountOptions {
            kind: crate::disk::DriveKind::CdRom,
            read_only: true,
            ..Default::default()
        };
        cpu.bus
            .disk
            .mount(crate::disk::DRIVE_D, &cd, options, false)
            .unwrap();
        for (template, attr) in [("D:\\", 0), ("D:\\FOLDER", 0), ("D:\\FILE.TXT", 0x01)] {
            let given = template_attributes(&mut cpu, template).unwrap();
            assert_eq!(given & SETTABLE_ATTRIBUTES, attr, "{template}");
        }
        for (name, attr) in [("FOLDER", 0x10), ("FILE.TXT", 0x01)] {
            assert_eq!(attributes(&mut cpu, &format!("D:\\{name}")), Ok(attr));
            let found = find_entries(&cpu, "D:\\", name).unwrap();
            assert_eq!(found.len(), 1, "{name}");
            assert_eq!(found[0].attributes, attr, "{name}");
        }
        let moved = move_path(&mut cpu, "D:\\FILE.TXT", "D:\\NEW.TXT");
        assert_eq!(moved, Err(ERROR_ACCESS_DENIED));
        let made = make_directory_like(&mut cpu, "D:\\FOLDER", "D:\\NEW");
        assert_eq!(made, Err(ERROR_DISK_FULL));
        let there = make_directory(&mut cpu, "D:\\FOLDER");
        assert_eq!(there, Err(ERROR_ALREADY_EXISTS));
    }

    /// A trail byte is part of its character: the katakana PO, 83h 7Ch in
    /// code page 932, has a "|" in it only where 83h is a character of
    /// its own, by code page 932's own rules: no probe ran on a Japanese
    /// Windows. KERNEL32's calls, and the other DLLs' ways to them
    /// (`files`), refuse the same names.
    #[test]
    fn a_trail_byte_is_no_bad_character() {
        use crate::win32::kernel32::files;
        let dir = crate::test_dir::path("path-trail-byte");
        std::fs::create_dir(&dir).unwrap();
        let mut cpu = Cpu::new(dir);
        let name = |bytes: &[u8]| crate::dosstr::from_bytes(bytes);
        let po = name(b"C:\\\x83\x7C.SAV");
        let bar = name(b"C:\\\x83\x7C|.SAV");
        assert_eq!(files::attributes(&mut cpu, &po), Err(ERROR_BAD_PATHNAME));
        cpu.bus.win32.os_locale = nls::Win32Locale::JaJp;
        assert_eq!(files::attributes(&mut cpu, &po), Err(ERROR_FILE_NOT_FOUND));
        assert_eq!(files::attributes(&mut cpu, &bar), Err(ERROR_BAD_PATHNAME));
        // A lead byte doesn't hide a control character after it.
        assert!(has_bad_characters(&cpu, &name(b"C:\\\x83\x01")));
    }

    /// The limit is on the program's bytes: those from 80h up take two
    /// each in a `String` here.
    #[test]
    fn a_name_of_high_bytes_can_be_as_long_as_one_of_letters() {
        let dir = crate::test_dir::path("create-directory-high");
        std::fs::create_dir(&dir).unwrap();
        let mut cpu = Cpu::new(dir);
        let long = |bytes: &[u8]| format!("C:\\{}", crate::dosstr::from_bytes(bytes));
        let outer = long(&[0xE9; 70]);
        assert_eq!(make_directory(&mut cpu, &outer), Ok(()));
        let inner = crate::dosstr::from_bytes(&[0xE9; 70]);
        let full = format!("{outer}\\{inner}");
        assert!(full.len() > MAX_PATH);
        assert_eq!(make_directory(&mut cpu, &full), Ok(()));
        let over = make_directory(&mut cpu, &long(&[b'L'; MAX_DIRECTORY - 2]));
        assert_eq!(over, Err(ERROR_FILENAME_EXCED_RANGE));
    }
}
