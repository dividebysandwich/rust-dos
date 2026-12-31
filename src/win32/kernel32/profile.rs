//! Profiles: INI files read and written through DOS's files. WIN.INI and
//! the files named without a directory are in the Windows directory.
//! Each call reads the file again, and a change writes it again whole,
//! as "[section]" and "key=value" lines.

use super::path::ERROR_FILE_NOT_FOUND;
use super::text::{ansi_to_wide, read_string, read_wide_string, wide_to_ansi};
use super::{
    ERROR_INVALID_PARAMETER, ERROR_PATH_NOT_FOUND, FALSE, GENERIC_READ, GENERIC_WRITE, TRUE,
    set_error,
};
use crate::cpu::Cpu;
use crate::file_trouble::{self, Asked};

/// The Windows directory, where WIN.INI is.
pub(super) const WINDOWS_DIRECTORY: &str = "C:\\WINDOWS";

const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_WRITE: u32 = 2;
const ERROR_SHARING_VIOLATION: u32 = 32;

/// A line of a section: a key and its value, or a line without '=',
/// whose value is None.
#[derive(Default)]
struct Entry {
    key: Vec<u8>,
    value: Option<Vec<u8>>,
    /// The empty lines before it, which stay when the file is written.
    before: usize,
    /// The spaces at its end, which stay with a line that isn't changed.
    spaces: Vec<u8>,
}

/// A section, or with no name the lines before the first one.
#[derive(Default)]
struct Section {
    name: Option<Vec<u8>>,
    entries: Vec<Entry>,
    /// The empty lines at its end. They go with it when it is removed, and
    /// a new line goes before them (fixtures/probe-profile-struct).
    after: usize,
    /// What its first line has behind the ']'.
    rest: Vec<u8>,
    /// Its last line, the file's, has no end.
    open: bool,
}

fn trim(text: &[u8]) -> &[u8] {
    text.trim_ascii()
}

/// The first line of `text`, and the text after its end: "\r\n", '\n' or
/// '\r'.
///
/// '\r's before a '\n' are all part of its end: a C program that writes
/// "\r\n" to a text file makes "\r\r\n".
fn first_line(text: &[u8]) -> (&[u8], &[u8]) {
    let end = text.iter().position(|&b| b == b'\n' || b == b'\r');
    let Some(end) = end else {
        return (text, &[]);
    };
    let returns = text[end..].iter().take_while(|&&b| b == b'\r').count();
    let len = match text.get(end + returns) {
        Some(b'\n') => returns + 1,
        _ => 1,
    };
    (&text[..end], &text[end + len..])
}

/// The file's text from its first zero on. Windows reads the text as a
/// string, which ends there, and keeps the rest when it writes the file
/// (fixtures/probe-profile-same-value).
fn behind(text: &[u8]) -> &[u8] {
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    &text[end..]
}

/// The sections of the file's text, up to the first zero (`behind`), or
/// up to a 1Ah that ends the file, which a write drops
/// (fixtures/probe-profile-same-value).
fn parse(text: &[u8]) -> Vec<Section> {
    let mut sections = vec![Section::default()];
    let text = text.strip_suffix(b"\x1A").unwrap_or(text);
    let mut text = &text[..text.len() - behind(text).len()];
    let open = text.last().is_some_and(|&b| b != b'\n' && b != b'\r');
    while !text.is_empty() {
        let line;
        (line, text) = first_line(text);
        let spaces = line[line.trim_ascii_end().len()..].to_vec();
        let line = trim(line);
        let last = sections.last_mut().expect("a section");
        if line.is_empty() {
            last.after += 1;
            continue;
        }
        if line[0] == b'[' {
            let end = line.iter().rposition(|&b| b == b']').unwrap_or(line.len());
            // Windows 98 keeps the spaces inside the brackets: a program
            // asking for "sec" doesn't find "[ sec ]".
            let name = line[1..end.max(1)].to_vec();
            let rest = line.get(end + 1..).unwrap_or_default();
            sections.push(Section {
                name: Some(name),
                rest: if rest.is_empty() { Vec::new() } else { [rest, &spaces].concat() },
                ..Default::default()
            });
            continue;
        }
        let before = std::mem::take(&mut last.after);
        let entry = match line.iter().position(|&b| b == b'=') {
            Some(at) => Entry {
                key: trim(&line[..at]).to_vec(),
                value: Some(trim(&line[at + 1..]).to_vec()),
                before,
                spaces,
            },
            None => Entry {
                key: line.to_vec(),
                value: None,
                before,
                spaces,
            },
        };
        last.entries.push(entry);
    }
    sections.last_mut().expect("a section").open = open;
    sections
}

/// The file's text as it is written back.
fn unparse(sections: &[Section]) -> Vec<u8> {
    let mut out = Vec::new();
    for section in sections {
        if let Some(name) = &section.name {
            out.push(b'[');
            out.extend(name);
            out.push(b']');
            out.extend(&section.rest);
            out.extend(b"\r\n");
        }
        for entry in &section.entries {
            out.extend(b"\r\n".repeat(entry.before));
            out.extend(&entry.key);
            if let Some(value) = &entry.value {
                out.push(b'=');
                out.extend(value);
            }
            out.extend(&entry.spaces);
            out.extend(b"\r\n");
        }
        out.extend(b"\r\n".repeat(section.after));
    }
    if sections.last().is_some_and(|s| s.open) && out.ends_with(b"\r\n") {
        out.truncate(out.len() - 2);
    }
    out
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The section named `name`, its case and the spaces around it
/// ignored, as Windows 98 takes them off the name a program asks for.
fn find<'a>(sections: &'a [Section], name: &[u8]) -> Option<&'a Section> {
    let name = trim(name);
    sections
        .iter()
        .find(|s| s.name.as_deref().is_some_and(|n| same(n, name)))
}

/// The key's value, the quotes around it taken off. The spaces around
/// `key` are ignored, as Windows 98 takes them off the key a program
/// asks for. An empty key, or one of spaces alone, has no value, even
/// where the section has a line that starts with '='.
fn value_of<'a>(section: &'a Section, key: &[u8]) -> Option<&'a [u8]> {
    let key = trim(key);
    if key.is_empty() {
        return None;
    }
    let value = section
        .entries
        .iter()
        .find(|e| same(&e.key, key))?
        .value
        .as_deref()?;
    Some(unquoted(value))
}

/// A value with the quotes around it taken off.
fn unquoted(value: &[u8]) -> &[u8] {
    let quoted = value.len() >= 2
        && (value[0] == b'"' || value[0] == b'\'')
        && value[value.len() - 1] == value[0];
    if quoted {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

/// The DOS path of the profile `name`: WIN.INI for NULL, and in the
/// Windows directory when the name has no directory.
fn path_of(name: Option<&[u8]>) -> String {
    let name = crate::dosstr::from_bytes(name.unwrap_or(b"WIN.INI"));
    if name.contains(['\\', '/', ':']) {
        name
    } else {
        format!("{}\\{}", WINDOWS_DIRECTORY, name)
    }
}

/// The text of the file at `path`, or the error opening it.
fn read_file(cpu: &mut Cpu, path: &str) -> Result<Vec<u8>, u32> {
    if super::path::open_sharing(cpu, path).is_some_and(|s| s & FILE_SHARE_READ == 0) {
        return Err(ERROR_SHARING_VIOLATION);
    }
    let owner = cpu.bus.win32.psp;
    let disk = &mut cpu.bus.disk;
    // As a Win32 open, which a full DOS file table doesn't stop.
    let handle = disk
        .win32_open_call(|disk| disk.open_file(path, 0, owner))
        .map_err(u32::from)?;
    Ok(read_and_close(cpu, handle))
}

/// The text of the open file `handle`, which is closed.
fn read_and_close(cpu: &mut Cpu, handle: u16) -> Vec<u8> {
    let disk = &mut cpu.bus.disk;
    let mut text = Vec::new();
    loop {
        match disk.read_file(handle, 0x8000) {
            Ok(chunk) if !chunk.is_empty() => text.extend(chunk),
            _ => break,
        }
    }
    disk.close_file(handle);
    text
}

/// The sections of the profile `file` (NULL for WIN.INI; "" is none).
fn load(cpu: &mut Cpu, file: Option<&[u8]>) -> Vec<Section> {
    if file == Some(b"") {
        return Vec::new();
    }
    let path = path_of(file);
    parse(&read_file(cpu, &path).unwrap_or_default())
}

/// The sections of the profile `file` as a program reads them: WIN.INI
/// names the built-in Windows' printer (gdi32/print.rs) as the default
/// one while there is a printer, in the lines Windows 98 writes for it,
/// where the file has no value of its own. Nothing is written to the
/// file.
fn read(cpu: &mut Cpu, file: Option<&[u8]>) -> Vec<Section> {
    let mut sections = match file {
        Some(b"") => Vec::new(),
        _ => match read_file(cpu, &path_of(file)) {
            Ok(text) => parse(&text),
            Err(code) => {
                // The program still gets its defaults
                // (fixtures/probe-mfc42-profile-write).
                if code == ERROR_FILE_NOT_FOUND {
                    set_error(cpu, code);
                }
                parse(b"")
            }
        },
    };
    let win_ini = format!(r"{}\WIN.INI", WINDOWS_DIRECTORY);
    let is_win_ini = file != Some(b"") && path_of(file).eq_ignore_ascii_case(&win_ini);
    if cpu.bus.windows_printer() && is_win_ini {
        use crate::win32::gdi32::print::{DEVICE, DRIVER, PORT};
        let lines = [
            ("windows", "device".to_string(), format!("{},{},{}", DEVICE, DRIVER, PORT)),
            ("devices", DEVICE.to_string(), format!("{},{}", DRIVER, PORT)),
            ("PrinterPorts", DEVICE.to_string(), format!("{},{},15,45", DRIVER, PORT)),
        ];
        for (section, key, value) in lines {
            let i = section_index(&mut sections, section.as_bytes());
            let entries = &mut sections[i].entries;
            if !entries.iter().any(|e| same(&e.key, key.as_bytes())) {
                entries.push(Entry {
                    key: key.into_bytes(),
                    value: Some(value.into_bytes()),
                    ..Default::default()
                });
            }
        }
    }
    sections
}

/// The guest string at `at`, or None for NULL; Err(()) if a page isn't
/// there.
fn optional(cpu: &mut Cpu, at: u32) -> Result<Option<Vec<u8>>, ()> {
    match at {
        0 => Ok(None),
        _ => read_string(cpu, at).map(Some).ok_or(()),
    }
}

/// Write `items`, each with its zero, into the buffer at `to` of `size`
/// bytes, with a zero after the last: the list GetPrivateProfileSection
/// and the key list return. Returns its length without the last zero;
/// when it doesn't fit, the last string is cut and the length is size - 2.
fn put_list(cpu: &mut Cpu, to: u32, size: u32, items: &[Vec<u8>]) -> Option<u32> {
    if size < 3 {
        return put_zeros(cpu, to, size);
    }
    let (out, len) = list(size as usize, items);
    if !cpu.bus.guest_probe(to, out.len(), true) {
        return None;
    }
    cpu.bus.guest_write_bytes(to, &out);
    Some(len)
}

/// `put_list` of UTF-16 strings, into a buffer of `size` characters.
fn put_wide_list(cpu: &mut Cpu, to: u32, size: u32, items: &[Vec<u16>]) -> Option<u32> {
    if size < 3 {
        return put_zeros(cpu, to, size.saturating_mul(2));
    }
    let (out, len) = list(size as usize, items);
    let out: Vec<u8> = out.iter().flat_map(|c| c.to_le_bytes()).collect();
    if !cpu.bus.guest_probe(to, out.len(), true) {
        return None;
    }
    cpu.bus.guest_write_bytes(to, &out);
    Some(len)
}

/// The list `put_list` writes, in a buffer of `size` units (3 or more),
/// and the length it returns.
fn list<T: Copy + Default>(size: usize, items: &[Vec<T>]) -> (Vec<T>, u32) {
    let mut out = Vec::new();
    let mut room = size - 1;
    let mut full = false;
    for item in items {
        let take = item.len().min(room.saturating_sub(1));
        out.extend(&item[..take]);
        out.push(T::default());
        room -= take + 1;
        if room < 2 {
            full = true;
            break;
        }
    }
    out.push(T::default());
    let len = if full || room <= 1 {
        let n = out.len();
        if n >= 2 {
            out[n - 2] = T::default();
        }
        size as u32 - 2
    } else {
        out.len() as u32 - 1
    };
    (out, len)
}

/// A buffer too small for a list: zeros.
fn put_zeros(cpu: &mut Cpu, to: u32, size: u32) -> Option<u32> {
    if !cpu.bus.guest_probe(to, size as usize, true) {
        return None;
    }
    cpu.bus.guest_fill(to, size as usize, 0);
    Some(0)
}

/// The names of the sections into the buffer at `to` of `size` bytes, as
/// GetPrivateProfileSectionNames returns them.
fn put_section_names(cpu: &mut Cpu, sections: &[Section], to: u32, size: u32) -> Option<u32> {
    if size < 2 {
        return put_zeros(cpu, to, size);
    }
    let size = size as usize;
    let mut out = Vec::new();
    let mut room = size - 1;
    let mut len = None;
    for name in sections.iter().filter_map(|s| s.name.as_ref()) {
        if name.is_empty() {
            continue;
        }
        if name.len() + 1 >= room {
            if room > 0 {
                out.extend(&name[..room - 1]);
                out.push(0);
            }
            len = Some(size as u32 - 2);
            break;
        }
        out.extend(name);
        out.push(0);
        room -= name.len() + 1;
    }
    let len = len.unwrap_or(out.len() as u32);
    out.push(0);
    if !cpu.bus.guest_probe(to, out.len(), true) {
        return None;
    }
    cpu.bus.guest_write_bytes(to, &out);
    Some(len.min(size as u32))
}

/// The keys of `section` that have values, or with `values` its lines
/// as "key=value".
fn section_lines(section: &Section, values: bool) -> Vec<Vec<u8>> {
    let lines = section.entries.iter().filter(|e| !e.key.starts_with(b";"));
    if values {
        lines
            .map(|e| match &e.value {
                Some(v) => [&e.key[..], b"=", v].concat(),
                None => e.key.clone(),
            })
            .collect()
    } else {
        lines
            .filter(|e| e.value.is_some() && !e.key.is_empty())
            .map(|e| e.key.clone())
            .collect()
    }
}

/// What GetPrivateProfileStringA and GetProfileStringA do: the value of
/// `key` in `section` of `file`, or the default (its trailing spaces
/// cut), cut to fit the buffer; the section names for no section, the
/// section's keys for no key.
fn get_string(cpu: &mut Cpu, args: [u32; 5], file: Option<Vec<u8>>) -> Option<u32> {
    let [section, key, default, to, size] = args;
    if to == 0 || size == 0 {
        return Some(0);
    }
    let (Ok(section), Ok(key), Ok(default)) = (
        optional(cpu, section),
        optional(cpu, key),
        optional(cpu, default),
    ) else {
        return None;
    };
    let sections = read(cpu, file.as_deref());
    let Some(section) = section else {
        return put_section_names(cpu, &sections, to, size);
    };
    let found = find(&sections, &section);
    let Some(key) = key else {
        let lines = found.map_or(Vec::new(), |s| section_lines(s, false));
        return put_list(cpu, to, size, &lines);
    };
    let default = default.unwrap_or_default();
    let value = match found.and_then(|s| value_of(s, &key)) {
        Some(value) => value.to_vec(),
        None => default.trim_ascii_end().to_vec(),
    };
    let take = value.len().min(size as usize - 1);
    let mut out = value[..take].to_vec();
    out.push(0);
    if !cpu.bus.guest_probe(to, out.len(), true) {
        return None;
    }
    cpu.bus.guest_write_bytes(to, &out);
    Some(take as u32)
}

/// GetPrivateProfileStringA(section, key, default, buffer, size, file).
pub(super) fn get_private_profile_string_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(file) = optional(cpu, args[5]) else {
        return None;
    };
    get_string(cpu, [args[0], args[1], args[2], args[3], args[4]], file)
}

/// GetProfileStringA(section, key, default, buffer, size): WIN.INI's.
pub(super) fn get_profile_string_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_string(cpu, [args[0], args[1], args[2], args[3], args[4]], None)
}

/// The number at the start of `text` as GetPrivateProfileIntA reads it on
/// Windows 98 SE (fixtures/probe-profile-int): digits in base 10, until an
/// `x` or `X` switches to base 16 and keeps what was read (`12x1` is
/// 0xC1, `0x07` is 7); each `-`, wherever it is, turns the sign over
/// (`5-` is -5, `--5` is 5). Any other character ends the number, `+`
/// and spaces included. The number wraps at 32 bits.
fn parse_int(text: &[u8]) -> u32 {
    let mut n = 0u32;
    let mut base = 10;
    let mut negative = false;
    for &c in text {
        match c {
            b'-' => negative = !negative,
            b'x' | b'X' => base = 16,
            _ => match (c as char).to_digit(base) {
                Some(d) => n = n.wrapping_mul(base).wrapping_add(d),
                None => break,
            },
        }
    }
    if negative { n.wrapping_neg() } else { n }
}

/// What GetPrivateProfileIntA and GetProfileIntA do: the key's value as
/// a number, the default if there is no value, and 0 for no section or
/// key.
fn get_int(
    cpu: &mut Cpu,
    section: u32,
    key: u32,
    default: u32,
    file: Option<Vec<u8>>,
) -> Option<u32> {
    if section == 0 || key == 0 {
        return Some(0);
    }
    let section = read_string(cpu, section)?;
    let key = read_string(cpu, key)?;
    let sections = read(cpu, file.as_deref());
    Some(int_in(&sections, &section, &key, default))
}

/// The number that `key` has in `section` of `sections`, or `default`
/// when the section has no such key or its value is empty.
fn int_in(sections: &[Section], section: &[u8], key: &[u8], default: u32) -> u32 {
    match find(sections, section).and_then(|s| value_of(s, key)) {
        Some(value) if !value.is_empty() => parse_int(value),
        _ => default,
    }
}

pub(super) fn get_private_profile_int_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(file) = optional(cpu, args[3]) else {
        return None;
    };
    get_int(cpu, args[0], args[1], args[2], file)
}

pub(super) fn get_profile_int_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_int(cpu, args[0], args[1], args[2], None)
}

/// What GetPrivateProfileSectionA and GetProfileSectionA do: the lines of
/// the section, "key=value" each.
fn get_section(
    cpu: &mut Cpu,
    section: u32,
    to: u32,
    size: u32,
    file: Option<Vec<u8>>,
) -> Option<u32> {
    if section == 0 || to == 0 || size == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let section = read_string(cpu, section)?;
    let sections = read(cpu, file.as_deref());
    let lines = find(&sections, &section).map_or(Vec::new(), |s| section_lines(s, true));
    put_list(cpu, to, size, &lines)
}

pub(super) fn get_private_profile_section_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(file) = optional(cpu, args[3]) else {
        return None;
    };
    get_section(cpu, args[0], args[1], args[2], file)
}

pub(super) fn get_profile_section_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_section(cpu, args[0], args[1], args[2], None)
}

/// GetPrivateProfileSectionW(section, buffer, size, file): as the A
/// function, in UTF-16, `size` in characters.
pub(super) fn get_private_profile_section_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[section, to, size, file] = args else {
        unreachable!()
    };
    if section == 0 || to == 0 || size == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let section = read_wide_string(cpu, section)?;
    let section = wide_to_ansi(cpu, &section);
    let file = match file {
        0 => None,
        at => {
            let units = read_wide_string(cpu, at)?;
            Some(wide_to_ansi(cpu, &units))
        }
    };
    let sections = read(cpu, file.as_deref());
    let lines = find(&sections, &section).map_or(Vec::new(), |s| section_lines(s, true));
    let lines: Vec<Vec<u16>> = lines.iter().map(|line| ansi_to_wide(cpu, line)).collect();
    put_wide_list(cpu, to, size, &lines)
}

/// The value of `key` in `section` of the profile `file`, for the
/// system's own use: OpenDriver's aliases in SYSTEM.INI, and the
/// InstallShield setup launcher's language in SETUP.LID. None when the
/// file isn't there or doesn't have the key.
pub(crate) fn profile_value(
    cpu: &mut Cpu,
    file: &[u8],
    section: &[u8],
    key: &[u8],
) -> Option<Vec<u8>> {
    let sections = load(cpu, Some(file));
    find(&sections, section)
        .and_then(|s| value_of(s, key))
        .map(<[u8]>::to_vec)
}

/// The value of `key` in `section` of a profile's text, read as Windows
/// reads it: the first section of that name and the first line of the
/// key in it, the quotes around the value taken off. For the files of a
/// Windows that isn't running, such as the SYSTEM.INI of one in a folder
/// a game's DOSBox configuration mounts (import/dosbox.rs).
pub(crate) fn profile_text_value(text: &[u8], section: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    find(&parse(text), section)
        .and_then(|s| value_of(s, key))
        .map(<[u8]>::to_vec)
}

/// Change the lines of `section` in the profile `file` with `change`, for
/// the system's own use: SETUPX's UpdateInis (win32/inf.rs). A line is
/// its key and its value, None for a line without '='. The section is
/// made at the end of the file if it isn't there, and the file if it
/// isn't. The file is written only if the lines changed; false if it
/// couldn't be, also when a program has it open without sharing it for
/// reading and writing, as WritePrivateProfileStringA refuses then: read
/// as empty, the file would be written back with this section alone.
pub(crate) fn update_profile(
    cpu: &mut Cpu,
    file: &[u8],
    section: &[u8],
    change: impl FnOnce(&mut Vec<(String, Option<String>)>),
) -> bool {
    let path = path_of(Some(file));
    let both = FILE_SHARE_READ | FILE_SHARE_WRITE;
    if super::path::open_sharing(cpu, &path).is_some_and(|s| s & both != both) {
        return false;
    }
    // A file another program made since a read that lacked it is read,
    // and keeps its keys (`look_again`).
    cpu.bus.disk.look_again();
    let old = read_file(cpu, &path).unwrap_or_default();
    let mut sections = parse(&old);
    let i = section_index(&mut sections, section);
    let text = |b: &[u8]| crate::dosstr::from_bytes(b);
    let before: Vec<(String, Option<String>)> = sections[i]
        .entries
        .iter()
        .map(|e| (text(&e.key), e.value.as_deref().map(text)))
        .collect();
    let mut lines = before.clone();
    change(&mut lines);
    if lines == before {
        return true;
    }
    sections[i].entries = lines
        .into_iter()
        .map(|(key, value)| Entry {
            key: crate::dosstr::to_bytes(&key),
            value: value.map(|v| crate::dosstr::to_bytes(&v)),
            ..Default::default()
        })
        .collect();
    let data = [&unparse(&sections), behind(&old)].concat();
    cpu.bus
        .disk
        .long_name_call(|disk| disk.replace_whole_file(&path, &data))
        .is_ok()
}

/// The values of the keys of `section` in the profile `file`, in their
/// order, for the system's own use: WIN.INI's `[Fonts]`, which GDI
/// loads as it starts. They are read as a program reads them, listing
/// the keys (GetProfileStringA with no key) and then each key's value,
/// so a comment line (';') and a line without '=' have none, and a key
/// listed twice has its first value twice. The file is read from the
/// disk, not through a process's file handle, which a program holding
/// it open without sharing it could refuse.
pub(in crate::win32) fn profile_values(cpu: &mut Cpu, file: &[u8], section: &[u8]) -> Vec<Vec<u8>> {
    let path = path_of(Some(file));
    let Some(data) = cpu.bus.disk.file_data(&path) else {
        return Vec::new();
    };
    let Ok(text) = data.read() else {
        return Vec::new();
    };
    let sections = parse(&text);
    find(&sections, section).map_or(Vec::new(), |s| {
        section_lines(s, false)
            .iter()
            .filter_map(|key| value_of(s, key).map(<[u8]>::to_vec))
            .collect()
    })
}

/// The keys of `section` in the profile `file` with their values, in
/// their order, for the system's own use: MSACM32's drivers in
/// SYSTEM.INI's `[drivers32]`. A comment line (';') and a line without
/// '=' are left out. As `profile_values`, the file is read from the
/// disk.
pub(in crate::win32) fn profile_entries(
    cpu: &mut Cpu,
    file: &[u8],
    section: &[u8],
) -> Vec<(Vec<u8>, Vec<u8>)> {
    let path = path_of(Some(file));
    let Some(data) = cpu.bus.disk.file_data(&path) else {
        return Vec::new();
    };
    let Ok(text) = data.read() else {
        return Vec::new();
    };
    let sections = parse(&text);
    let Some(s) = find(&sections, section) else {
        return Vec::new();
    };
    s.entries
        .iter()
        .filter(|e| !e.key.is_empty() && !e.key.starts_with(b";"))
        .filter_map(|e| Some((e.key.clone(), unquoted(e.value.as_deref()?).to_vec())))
        .collect()
}

/// `profile_value` as a number, as GetPrivateProfileIntA reads it:
/// `default` when the file doesn't have the key or its value is empty.
pub(in crate::win32) fn profile_int(
    cpu: &mut Cpu,
    file: &[u8],
    section: &[u8],
    key: &[u8],
    default: u32,
) -> u32 {
    let sections = load(cpu, Some(file));
    int_in(&sections, section, key, default)
}

/// `profile_value` as a number, as GetPrivateProfileIntA reads it, or
/// None where it gives its default: the file doesn't have the key, or
/// its value is empty.
pub(in crate::win32) fn profile_number(
    cpu: &mut Cpu,
    file: &[u8],
    section: &[u8],
    key: &[u8],
) -> Option<u32> {
    let sections = load(cpu, Some(file));
    find(&sections, section)
        .and_then(|s| value_of(s, key))
        .filter(|value| !value.is_empty())
        .map(parse_int)
}

/// GetPrivateProfileSectionNamesA(buffer, size, file).
pub(super) fn get_private_profile_section_names_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[to, size, file] = args else {
        unreachable!()
    };
    let Ok(file) = optional(cpu, file) else {
        return None;
    };
    if to == 0 {
        return Some(0);
    }
    let sections = read(cpu, file.as_deref());
    put_section_names(cpu, &sections, to, size)
}

/// Write the profile `file` back if `change` changed its text or the
/// file does not exist: Windows 98 creates an empty profile even when
/// asked to delete a section or key that is not there.
///
/// As on Windows 98 SE (fixtures/probe-profile-same-value), the file is
/// opened to read and write, shared for reading, before the change is
/// looked at. So a write that changes nothing fails too, with
/// ERROR_ACCESS_DENIED if the file is read-only and with
/// ERROR_SHARING_VIOLATION if another handle of it can write or doesn't
/// share both. A file on a CD opens, and the write then succeeds and
/// changes nothing.
fn store(
    cpu: &mut Cpu,
    file: Option<Vec<u8>>,
    change: impl FnOnce(&mut Vec<Section>) -> bool,
) -> Option<u32> {
    if file.as_deref() == Some(b"") {
        set_error(cpu, ERROR_PATH_NOT_FOUND);
        return Some(FALSE);
    }
    let path = path_of(file.as_deref());
    // As in `update_profile`.
    cpu.bus.disk.look_again();
    let access = GENERIC_READ | GENERIC_WRITE;
    if super::file::sharing_violation(cpu, &path, access, FILE_SHARE_READ) {
        set_error(cpu, ERROR_SHARING_VIOLATION);
        return Some(FALSE);
    }
    let owner = cpu.bus.win32.psp;
    let opened = cpu
        .bus
        .disk
        .win32_open_call(|disk| disk.open_file(&path, 2, owner));
    let text = match opened {
        Ok(handle) => {
            let on_cd = cpu.bus.disk.on_cd(handle);
            let text = read_and_close(cpu, handle);
            if on_cd {
                return Some(TRUE);
            }
            Some(text)
        }
        Err(e) if u32::from(e) == ERROR_FILE_NOT_FOUND => None,
        // A profile's folder has to be there: none is made.
        Err(e) if u32::from(e) == ERROR_PATH_NOT_FOUND => {
            set_error(cpu, ERROR_PATH_NOT_FOUND);
            return Some(FALSE);
        }
        Err(e) => {
            file_trouble::failed(cpu, Asked::Create, &path, e.into());
            set_error(cpu, e.into());
            return Some(FALSE);
        }
    };
    let new = text.is_none();
    let old = text.as_deref().unwrap_or_default();
    let mut sections = parse(old);
    if !change(&mut sections) && text.is_some() {
        return Some(TRUE);
    }
    let data = [&unparse(&sections), behind(old)].concat();
    if text.is_some_and(|text| text == data) {
        return Some(TRUE);
    }
    // A new file's name keeps the case it is given, as on Windows 9x.
    let written = cpu
        .bus
        .disk
        .long_name_call(|disk| disk.replace_whole_file(&path, &data));
    match file_trouble::note_dos(cpu, Asked::Create, &path, written) {
        Ok(()) => {
            // A call that makes the file succeeds, with the last error of
            // looking for it (fixtures/probe-mfc42-profile-write).
            if new {
                set_error(cpu, ERROR_FILE_NOT_FOUND);
            }
            Some(TRUE)
        }
        Err(code) => {
            set_error(cpu, code as u32);
            Some(FALSE)
        }
    }
}

/// The place of the section `name`, made at the end if there is none.
fn section_index(sections: &mut Vec<Section>, name: &[u8]) -> usize {
    position(sections, name).unwrap_or_else(|| {
        // The name goes into the file without the spaces after it, and
        // with those before it, which a lookup then doesn't find.
        // An empty line comes before it, and those at the file's end stay
        // there.
        let any = |s: &Section| s.name.is_some() || !s.entries.is_empty();
        let gap = usize::from(sections.iter().any(any));
        let last = sections.last_mut().expect("the lines before the sections");
        let after = std::mem::replace(&mut last.after, gap);
        let open = std::mem::take(&mut last.open);
        sections.push(Section {
            name: Some(name.trim_ascii_end().to_vec()),
            after,
            open,
            ..Default::default()
        });
        sections.len() - 1
    })
}

/// The index of the section `find` finds.
fn position(sections: &[Section], name: &[u8]) -> Option<usize> {
    let name = trim(name);
    sections
        .iter()
        .position(|s| s.name.as_deref().is_some_and(|n| same(n, name)))
}

/// Set `key` of `section` to `value`, or remove it (no value) or the
/// section (no key). Whether there was anything to do. The names are
/// looked up as reads look them up (`find`, `value_of`); a key that
/// isn't there goes in without the spaces after it, as Windows 98
/// writes it (fixtures/probe-profile-key-spaces). There is nothing to do
/// for the value the key has, unless quotes around it or spaces behind it
/// have to go (fixtures/probe-profile-same-value).
fn set_string(
    sections: &mut Vec<Section>,
    section: &[u8],
    key: Option<&[u8]>,
    value: Option<&[u8]>,
) -> bool {
    let found = position(sections, section);
    let Some(key) = key else {
        if let Some(i) = found {
            sections.remove(i);
        }
        return found.is_some();
    };
    let name = trim(key);
    let Some(value) = value else {
        let Some(s) = found.map(|i| &mut sections[i]) else {
            return false;
        };
        let count = s.entries.len();
        // The empty lines before it stay.
        let mut kept = 0;
        s.entries.retain_mut(|e| {
            e.before += std::mem::take(&mut kept);
            let stays = !same(&e.key, name);
            if !stays {
                kept = e.before;
            }
            stays
        });
        s.after += kept;
        return s.entries.len() != count;
    };
    let i = section_index(sections, section);
    let entries = &mut sections[i].entries;
    match entries.iter_mut().find(|e| same(&e.key, name)) {
        Some(e) => {
            let old = e.value.as_ref().map(|v| [&v[..], &e.spaces].concat());
            e.value = Some(value.to_vec());
            e.spaces.clear();
            old.as_deref() != Some(value)
        }
        None => {
            entries.push(Entry {
                key: key.trim_ascii_end().to_vec(),
                value: Some(value.to_vec()),
                ..Default::default()
            });
            true
        }
    }
}

/// What WritePrivateProfileStringA and WriteProfileStringA do.
fn write_string(cpu: &mut Cpu, args: [u32; 3], file: Option<Vec<u8>>) -> Option<u32> {
    let [section, key, value] = args;
    let (Ok(section), Ok(key), Ok(value)) = (
        optional(cpu, section),
        optional(cpu, key),
        optional(cpu, value),
    ) else {
        return None;
    };
    let Some(section) = section else {
        // The all-NULL WIN.INI cache flush returns FALSE. We cache
        // nothing and do not touch the file or last error.
        return Some(FALSE);
    };
    store(cpu, file, |sections| {
        set_string(sections, &section, key.as_deref(), value.as_deref())
    })
}

pub(super) fn write_private_profile_string_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(file) = optional(cpu, args[3]) else {
        return None;
    };
    if args[..3] == [0, 0, 0] {
        // Windows 98 rejects a NULL filename here. A supplied filename
        // requests a cache flush, which returns FALSE without writing.
        if file.is_none() {
            set_error(cpu, ERROR_INVALID_PARAMETER);
        }
        return Some(FALSE);
    }
    write_string(cpu, [args[0], args[1], args[2]], file)
}

pub(super) fn write_profile_string_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    write_string(cpu, [args[0], args[1], args[2]], None)
}

fn byte_sum(data: &[u8]) -> u8 {
    data.iter().fold(0, |sum, &b| sum.wrapping_add(b))
}

/// The text that WritePrivateProfileStructA gives a structure of `data`:
/// two hexadecimal digits a byte, and two of the bytes' sum at the end.
fn struct_text(data: &[u8]) -> Vec<u8> {
    let bytes = data.iter().copied().chain([byte_sum(data)]);
    bytes.flat_map(|b| format!("{b:02X}").into_bytes()).collect()
}

/// The structure of `size` bytes that the value `text` holds, and
/// whether its sum is right; None if the value has another length. A
/// character that is no hexadecimal digit counts as Windows 98 counts it
/// (fixtures/probe-profile-struct): its code without bit 5, less 0x37, of
/// which a byte's second digit gives the low four bits.
fn struct_of(text: &[u8], size: usize) -> Option<(Vec<u8>, bool)> {
    if text.len() != size.checked_mul(2)?.checked_add(2)? {
        return None;
    }
    let digit = |c: u8| match c {
        b'0'..=b'9' => c - b'0',
        _ => (c & 0xDF).wrapping_sub(0x37),
    };
    let mut bytes: Vec<u8> = text
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| digit(p[0]) << 4 | digit(p[1]) & 0xF)
        .collect();
    let sum = bytes.pop()?;
    let right = sum == byte_sum(&bytes);
    Some((bytes, right))
}

/// The profile the structure calls take for the name at `at`, as `read`
/// and `store` want it: they take WIN.INI for an empty name too, where
/// the string calls fail.
fn struct_file(cpu: &mut Cpu, at: u32) -> Result<Option<Vec<u8>>, ()> {
    Ok(optional(cpu, at)?.filter(|name| !name.is_empty()))
}

/// Set the last error to the one of opening the profile `file`, if it
/// can't be opened. Windows 98's structure calls leave it even when they
/// then make the file and succeed.
fn note_missing(cpu: &mut Cpu, file: Option<&[u8]>) {
    if let Err(error) = read_file(cpu, &path_of(file)) {
        set_error(cpu, error);
    }
}

/// WritePrivateProfileStructA(section, key, structure, size, file). No
/// structure removes the key, whatever the size. (Windows 98 SE can
/// fail these calls and change nothing if the size isn't 0. In the logged
/// run of fixtures/probe-profile-struct it failed all but one of them, in
/// other runs a few.)
pub(super) fn write_private_profile_struct_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [from, size] = [args[2], args[3]];
    let section = optional(cpu, args[0]).ok()?;
    let key = optional(cpu, args[1]).ok()?;
    let file = struct_file(cpu, args[4]).ok()?;
    let text = if from == 0 {
        None
    } else {
        if !cpu.bus.guest_probe(from, size as usize, false) {
            return None;
        }
        let mut data = vec![0; size as usize];
        cpu.bus.guest_read_bytes(from, &mut data);
        Some(struct_text(&data))
    };
    let Some(section) = section else {
        return Some(FALSE);
    };
    note_missing(cpu, file.as_deref());
    store(cpu, file, |sections| {
        set_string(sections, &section, key.as_deref(), text.as_deref())
    })
}

/// GetPrivateProfileStructA(section, key, structure, size, file). A
/// structure of the right size is written even if its sum is wrong and
/// the call fails.
pub(super) fn get_private_profile_struct_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [to, size] = [args[2], args[3]];
    let section = optional(cpu, args[0]).ok()?;
    let key = optional(cpu, args[1]).ok()?;
    let file = struct_file(cpu, args[4]).ok()?;
    let (Some(section), Some(key)) = (section, key) else {
        return Some(FALSE);
    };
    note_missing(cpu, file.as_deref());
    let sections = read(cpu, file.as_deref());
    let text = find(&sections, &section).and_then(|s| value_of(s, &key));
    let Some((data, right)) = text.and_then(|t| struct_of(t, size as usize)) else {
        return Some(FALSE);
    };
    if !cpu.bus.guest_probe(to, data.len(), true) {
        return None;
    }
    cpu.bus.guest_write_bytes(to, &data);
    Some(u32::from(right))
}

/// What WritePrivateProfileSectionA and WriteProfileSectionA do: the
/// section's lines replaced by the strings at `lines` ("key=value", each
/// with its zero, a zero after the last), or with NULL the section
/// removed.
fn write_section(cpu: &mut Cpu, section: u32, lines: u32, file: Option<Vec<u8>>) -> Option<u32> {
    if section == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let section = read_string(cpu, section)?;
    let mut entries = Vec::new();
    if lines != 0 {
        let mut at = lines;
        loop {
            let line = read_string(cpu, at)?;
            if line.is_empty() {
                break;
            }
            at = at.wrapping_add(line.len() as u32 + 1);
            entries.extend(parse(&line).into_iter().flat_map(|s| s.entries));
        }
    }
    store(cpu, file, |sections| {
        if lines == 0 {
            return set_string(sections, &section, None, None);
        }
        set_section(sections, &section, entries);
        true
    })
}

/// Give the section `name` the lines `entries`. As on Windows 98
/// (fixtures/probe-profile-struct), a section that isn't there goes to the
/// file's end after a line end and an empty line, also where the file's
/// last line has its end, and its own last line gets none. In one that is
/// there the last line has its end. An empty line follows it if another
/// section does, however many there were
/// (fixtures/probe-profile-same-value).
fn set_section(sections: &mut Vec<Section>, name: &[u8], entries: Vec<Entry>) {
    if let Some(i) = position(sections, name) {
        let last = i + 1 == sections.len();
        let section = &mut sections[i];
        section.entries = entries;
        section.after = usize::from(!last);
        section.open &= !last;
        return;
    }
    let last = sections.last_mut().expect("the lines before the sections");
    last.after += if std::mem::take(&mut last.open) { 1 } else { 2 };
    sections.push(Section {
        name: Some(name.trim_ascii_end().to_vec()),
        entries,
        open: true,
        ..Default::default()
    });
}

pub(super) fn write_private_profile_section_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(file) = optional(cpu, args[2]) else {
        return None;
    };
    write_section(cpu, args[0], args[1], file)
}

pub(super) fn write_profile_section_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    write_section(cpu, args[0], args[1], None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::printer::PrinterOutput;

    /// What Windows 98 SE gave in fixtures/probe-profile-key-spaces: the
    /// spaces around the section and key a program asks for don't count,
    /// those inside a file's brackets do.
    #[test]
    fn lookups_ignore_spaces_around_the_names_asked_for() {
        let sections =
            parse(b"[init]\r\nmain=sys\r\n  spaced key  = two\r\n=4\r\n[ sec2 ]\r\nk=three\r\n");
        let get = |section: &[u8], key: &[u8]| {
            find(&sections, section)
                .and_then(|s| value_of(s, key))
                .map(<[u8]>::to_vec)
        };
        for (section, key) in [
            (&b"init"[..], &b"main"[..]),
            (b"init", b"main "),
            (b"init", b"  main  "),
            (b"init", b"main\t"),
            (b" init", b"main"),
            (b"init ", b"main"),
        ] {
            assert_eq!(get(section, key).as_deref(), Some(&b"sys"[..]));
        }
        assert_eq!(get(b"init", b" spaced key ").as_deref(), Some(&b"two"[..]));
        assert_eq!(get(b"init", b"spaced  key"), None);
        assert_eq!(get(b"sec2", b"k"), None);
        assert_eq!(get(b" sec2 ", b"k"), None);
        // A key of spaces alone is the empty key, which has no value
        // even where a line starts with '='.
        for key in [&b""[..], b" ", b" \t "] {
            assert_eq!(get(b"init", key), None);
            assert_eq!(int_in(&sections, b"init", key, 77), 77);
        }
    }

    /// What Windows 98 SE's GetPrivateProfileIntA gave for each value in
    /// fixtures/probe-profile-int, the same with the defaults 77 and -1.
    #[test]
    fn numbers_are_read_as_windows_98_reads_them() {
        let cases: &[(&str, u32)] = &[
            ("0x07", 7),
            ("0X1F", 31),
            ("0x1a2B", 6699),
            ("0x", 0),
            ("0xg", 0),
            ("0x7fffffff", 2147483647),
            ("0x80000000", 2147483648),
            ("0xffffffff", 4294967295),
            ("0x100000000", 0),
            ("0x123456789", 591751049),
            ("-0x10", 4294967280),
            ("+0x10", 0),
            (" 0x10", 16),
            ("0x10 ", 16),
            ("\"0x10\"", 16),
            ("'0x10'", 16),
            ("00x10", 16),
            ("x10", 16),
            ("0x 10", 0),
            ("0x10abc", 68284),
            ("0xABCDEFGH", 11259375),
            ("010", 10),
            ("0", 0),
            ("07", 7),
            ("12abc", 12),
            ("-5", 4294967291),
            ("+5", 0),
            ("- 5", 0),
            ("4294967297", 1),
            ("\t0x10", 16),
            ("0x-1", 4294967295),
            ("0x+1", 0),
            ("1e3", 1),
            ("0b101", 0),
            ("0o17", 0),
            ("&H10", 0),
            ("$10", 0),
            ("10h", 10),
            ("1x10", 272),
            ("12x1", 193),
            ("-x10", 4294967280),
            ("--5", 5),
            ("-0x-1", 1),
            ("0x1-2", 4294967278),
            ("5-", 4294967291),
            ("x", 0),
            ("-", 0),
            ("0x0x10", 16),
            ("0xx10", 16),
            ("1X", 1),
            (" -5", 4294967291),
            ("- 0x5", 0),
            ("-'5'", 0),
            ("'5", 0),
            ("5'", 5),
            ("\"5", 0),
            ("x-5", 4294967291),
            ("0x5x2", 82),
            ("9x", 9),
            ("-12x3", 4294967101),
            ("0xFFFFFFFF0", 4294967280),
            ("x1-", 4294967295),
            ("0X-a", 4294967286),
        ];
        for &(value, want) in cases {
            let text = format!("[s]\r\nk={value}\r\n");
            let sections = parse(text.as_bytes());
            assert_eq!(int_in(&sections, b"s", b"k", 77), want, "{value:?}");
            assert_eq!(int_in(&sections, b"s", b"k", u32::MAX), want, "{value:?}");
        }
    }

    /// The writes of fixtures/probe-profile-struct ("the rest of the file")
    /// to each text, one after another, and the file Windows 98 SE left
    /// after each. A write has the section, and "key=value", the key alone
    /// to remove it, or nothing to remove the section; or, for
    /// WritePrivateProfileSectionA, ":" and the lines, each with a '|'. A
    /// '\n' stands for "\r\n".
    #[test]
    fn a_write_keeps_the_other_lines() {
        let write = |old: &str, section: &str, what: &str| {
            let mut sections = parse(old.as_bytes());
            let section = section.as_bytes();
            if let Some(lines) = what.strip_prefix(':') {
                let lines = lines.replace('|', "\r\n");
                let entries = parse(lines.as_bytes()).remove(0).entries;
                set_section(&mut sections, section, entries);
            } else {
                let (key, value) = match what.split_once('=') {
                    Some((key, value)) => (key, Some(value.as_bytes())),
                    None => (what, None),
                };
                let key = (!key.is_empty()).then_some(key.as_bytes());
                set_string(&mut sections, section, key, value);
            }
            String::from_utf8(unparse(&sections)).unwrap()
        };
        let empty = "[a]\nk=1\n\nl=2\n\nm=3\n\n[b]\nk=4\n\n\n";
        let open = "[a]\nk=1\n[b]\nk=2";
        let files: &[(&str, &[(&str, &str, &str)])] = &[
            (
                "\n; first\n\n[a]\nk=1\n\n\n[b]\n; second\nk = 2 \n\nl=3\n\n",
                &[
                    (
                        "b",
                        "k=5",
                        "\n; first\n\n[a]\nk=1\n\n\n[b]\n; second\nk=5\n\nl=3\n\n",
                    ),
                    (
                        "a",
                        "m=5",
                        "\n; first\n\n[a]\nk=1\nm=5\n\n\n[b]\n; second\nk=5\n\nl=3\n\n",
                    ),
                    (
                        "b",
                        "m=5",
                        "\n; first\n\n[a]\nk=1\nm=5\n\n\n[b]\n; second\nk=5\n\nl=3\nm=5\n\n",
                    ),
                    (
                        "c",
                        "m=5",
                        "\n; first\n\n[a]\nk=1\nm=5\n\n\n[b]\n; second\nk=5\n\nl=3\nm=5\n\n[c]\nm=5\n\n",
                    ),
                    (
                        "a",
                        "",
                        "\n; first\n\n[b]\n; second\nk=5\n\nl=3\nm=5\n\n[c]\nm=5\n\n",
                    ),
                ],
            ),
            (
                empty,
                &[
                    ("a", "l=5", "[a]\nk=1\n\nl=5\n\nm=3\n\n[b]\nk=4\n\n\n"),
                    ("a", "n=6", "[a]\nk=1\n\nl=5\n\nm=3\nn=6\n\n[b]\nk=4\n\n\n"),
                    ("a", "l", "[a]\nk=1\n\n\nm=3\nn=6\n\n[b]\nk=4\n\n\n"),
                    ("a", "k", "[a]\n\n\nm=3\nn=6\n\n[b]\nk=4\n\n\n"),
                    ("a", "n", "[a]\n\n\nm=3\n\n[b]\nk=4\n\n\n"),
                    ("b", "", "[a]\n\n\nm=3\n\n"),
                    ("c", "k=7", "[a]\n\n\nm=3\n\n[c]\nk=7\n\n"),
                    ("c", "", "[a]\n\n\nm=3\n\n"),
                    ("a", "m", "[a]\n\n\n\n"),
                    ("a", "", ""),
                ],
            ),
            (
                empty,
                &[
                    ("a", ":l=5|x=6|", "[a]\nl=5\nx=6\n\n[b]\nk=4\n\n\n"),
                    (
                        "c",
                        ":x=6|",
                        "[a]\nl=5\nx=6\n\n[b]\nk=4\n\n\n\n\n[c]\nx=6",
                    ),
                    ("b", "", "[a]\nl=5\nx=6\n\n[c]\nx=6"),
                    ("c", "", "[a]\nl=5\nx=6\n\n"),
                    ("a", ":", "[a]\n"),
                ],
            ),
            (
                "; x = 1 \n[ a ] ; two \n  k = 1 \n ; y = 2 \n[a]\nk = 1 ; three\n\tl =  \"2\" \nm\n = 3\n[z]\nk=1\n",
                &[(
                    "z",
                    "k=2",
                    "; x=1 \n[ a ] ; two \nk=1 \n; y=2 \n[a]\nk=1 ; three\nl=\"2\" \nm\n=3\n[z]\nk=2\n",
                )],
            ),
            (
                "[a]\n   \nk=1\n\t\n[b]\nk=3\n",
                &[("a", "k=4", "[a]\n\nk=4\n\n[b]\nk=3\n")],
            ),
            (open, &[("c", "k=3", "[a]\nk=1\n[b]\nk=2\n\n[c]\nk=3")]),
            (open, &[("b", "", "[a]\nk=1\n")]),
            (open, &[("b", "k", "[a]\nk=1\n[b]")]),
            (open, &[("b", "k=3", "[a]\nk=1\n[b]\nk=3")]),
            (open, &[("b", ":l=3|", "[a]\nk=1\n[b]\nl=3\n")]),
            ("[a]\nk=1\n[b]", &[("b", "k=3", "[a]\nk=1\n[b]\nk=3")]),
            ("[a]\nk=1", &[("b", ":l=3|", "[a]\nk=1\n\n[b]\nl=3")]),
            (
                "[a]\nk=1\n",
                &[
                    ("b", ":l=3|", "[a]\nk=1\n\n\n[b]\nl=3"),
                    ("b", "k=4", "[a]\nk=1\n\n\n[b]\nl=3\nk=4"),
                    (
                        "c",
                        "k=5",
                        "[a]\nk=1\n\n\n[b]\nl=3\nk=4\n\n[c]\nk=5",
                    ),
                ],
            ),
            ("", &[("b", ":l=3|", "\n\n[b]\nl=3")]),
            ("; x\n\n", &[("b", ":l=3|", "; x\n\n\n\n[b]\nl=3")]),
            ("; x\n\n", &[("b", "l=3", "; x\n\n[b]\nl=3\n\n")]),
            ("\n\n", &[("b", "l=3", "[b]\nl=3\n\n\n")]),
            (
                empty,
                &[
                    ("a", ":", "[a]\n\n[b]\nk=4\n\n\n"),
                    ("b", ":", "[a]\n\n[b]\n"),
                    ("c", ":", "[a]\n\n[b]\n\n\n[c]"),
                ],
            ),
            (
                "[a]\n\n; one\n\nk=1\n\n; two\n\n[b]\nk=1\n",
                &[("a", ":k=2|", "[a]\nk=2\n\n[b]\nk=1\n")],
            ),
            ("[a]\nk = 1 \nl=2 \n", &[("a", "k=1", "[a]\nk=1\nl=2 \n")]),
            ("[a]\nk=\"1\" \nl=2 \n", &[("a", "k=1", "[a]\nk=1\nl=2 \n")]),
            ("[a]\nk=1 \nl=2 \n", &[("a", "K=1 ", "[a]\nk=1 \nl=2 \n")]),
            ("[a]\nk=1\n[b]\nl=2\n", &[("a", ":k=3|", "[a]\nk=3\n\n[b]\nl=2\n")]),
            ("[a]\nk=1\n\n\n\n[b]\nl=2\n", &[("a", ":k=3|", "[a]\nk=3\n\n[b]\nl=2\n")]),
            ("[a]\nk=1\n\n\n[b]\nl=2\n", &[("a", ":", "[a]\n\n[b]\nl=2\n")]),
        ];
        for &(old, writes) in files {
            let mut text = old.replace('\n', "\r\n");
            for &(section, what, after) in writes {
                let given = write(&text, section, what);
                assert_eq!(given, after.replace('\n', "\r\n"), "[{section}] {what} to {text:?}");
                text = given;
            }
        }
    }

    /// Files whose lines end otherwise. Windows 98 SE breaks these up
    /// (fixtures/probe-profile-struct); here their lines stay, with ends
    /// that Windows writes.
    #[test]
    fn a_write_keeps_the_lines_of_files_with_other_line_ends() {
        for end in ["\n", "\r", "\r\r\n"] {
            let old = "[a]\nk=1\n\nl=2\n[b]\nk=3\n".replace('\n', end);
            let mut sections = parse(old.as_bytes());
            set_string(&mut sections, b"a", Some(b"k"), Some(b"4"));
            let text = String::from_utf8(unparse(&sections)).unwrap();
            assert_eq!(text, "[a]\r\nk=4\r\n\r\nl=2\r\n[b]\r\nk=3\r\n", "{end:?}");
        }
    }

    /// The writes of fixtures/probe-profile-key-spaces, each on its own
    /// copy of the file, and the text Windows 98 SE left.
    #[test]
    fn writes_find_names_as_lookups_do() {
        const TEXT: &[u8] = b"[ sec2 ]\r\nk=three\r\n[ ]\r\nz=1\r\n[a]\r\nb=2\r\n";
        const HEAD: &str = "[ sec2 ]\r\nk=three\r\n[ ]\r\nz=1\r\n";
        let write = |section: &[u8], key: Option<&[u8]>, value: Option<&[u8]>| {
            let mut sections = parse(TEXT);
            set_string(&mut sections, section, key, value);
            String::from_utf8(unparse(&sections)).unwrap()
        };
        let a = "[a]\r\nb=2\r\n";
        for (section, key, value, after) in [
            (
                &b"sec2"[..],
                Some(&b"k"[..]),
                Some(&b"four"[..]),
                "\r\n[sec2]\r\nk=four\r\n",
            ),
            (
                b" sec2 ",
                Some(b"k"),
                Some(b"five"),
                "\r\n[ sec2]\r\nk=five\r\n",
            ),
            (
                b" sec2 ",
                Some(b" k "),
                Some(b"six"),
                "\r\n[ sec2]\r\n k=six\r\n",
            ),
            (
                b" new ",
                Some(b" fresh "),
                Some(b"nine"),
                "\r\n[ new]\r\n fresh=nine\r\n",
            ),
        ] {
            let text = format!("{HEAD}{a}{after}");
            assert_eq!(write(section, key, value), text, "{section:?} {key:?}");
        }
        assert_eq!(
            write(b"a ", Some(b" b "), Some(b"seven")),
            format!("{HEAD}[a]\r\nb=seven\r\n")
        );
        assert_eq!(
            write(b"a", Some(b"new "), Some(b"eight")),
            format!("{HEAD}{a}new=eight\r\n")
        );
        assert_eq!(write(b"sec2", None, None), format!("{HEAD}{a}"));
        assert_eq!(write(b" sec2 ", None, None), format!("{HEAD}{a}"));
        assert_eq!(write(b"a ", None, None), HEAD);
        assert_eq!(write(b"a", Some(b" b "), None), format!("{HEAD}[a]\r\n"));
        let names: Vec<_> = parse(TEXT).into_iter().filter_map(|s| s.name).collect();
        assert_eq!(names, [&b" sec2 "[..], b" ", b"a"]);
    }

    #[test]
    fn profile_flush_results_and_last_error_match_windows() {
        let dir = crate::test_dir::path("profile-write-flush");
        std::fs::create_dir(&dir).unwrap();
        let mut cpu = Cpu::new(dir.clone());
        cpu.bus.win32.processes.push(crate::win32::Process {
            tib: 0x81000,
            ..Default::default()
        });
        let file = 0x80000;
        let marker = 0x1234;
        cpu.bus.guest_write_bytes(file, b"C:\\FLUSH.INI\0");

        let path = dir.join("FLUSH.INI");
        set_error(&mut cpu, marker);
        assert_eq!(
            write_private_profile_string_a(&mut cpu, &[0, 0, 0, file]),
            Some(FALSE)
        );
        assert_eq!(crate::win32::last_error(&mut cpu), marker);
        assert!(!path.exists());

        let existing = b"; unchanged\n[Other]\nKey=1\n";
        std::fs::write(&path, existing).unwrap();
        set_error(&mut cpu, marker);
        assert_eq!(
            write_private_profile_string_a(&mut cpu, &[0, 0, 0, file]),
            Some(FALSE)
        );
        assert_eq!(crate::win32::last_error(&mut cpu), marker);
        assert_eq!(std::fs::read(path).unwrap(), existing);

        cpu.bus.guest_write_bytes(file, b"\0");
        set_error(&mut cpu, marker);
        assert_eq!(
            write_private_profile_string_a(&mut cpu, &[0, 0, 0, file]),
            Some(FALSE)
        );
        assert_eq!(crate::win32::last_error(&mut cpu), marker);

        set_error(&mut cpu, marker);
        assert_eq!(
            write_private_profile_string_a(&mut cpu, &[0, 0, 0, 0]),
            Some(FALSE)
        );
        assert_eq!(crate::win32::last_error(&mut cpu), ERROR_INVALID_PARAMETER);

        set_error(&mut cpu, marker);
        assert_eq!(write_profile_string_a(&mut cpu, &[0, 0, 0]), Some(FALSE));
        assert_eq!(crate::win32::last_error(&mut cpu), marker);
        assert!(!dir.join("WINDOWS").join("WIN.INI").exists());
    }

    /// Vampire: The Masquerade - Redemption stopped at its start for want
    /// of these two calls. What they give is Windows 98 SE's, from
    /// fixtures/probe-profile-struct.
    #[test]
    fn structures_are_kept_in_profiles_as_windows_98_keeps_them() {
        const SECTION: u32 = 0x80000;
        const KEY: u32 = 0x80020;
        const FILE: u32 = 0x80040;
        const DATA: u32 = 0x80080;
        const MARKER: u32 = 777;
        let dir = crate::test_dir::path("profile-struct");
        std::fs::create_dir_all(dir.join("WINDOWS")).unwrap();
        let mut cpu = Cpu::new(dir.clone());
        cpu.bus.win32.processes.push(crate::win32::Process {
            tib: 0x81000,
            ..Default::default()
        });
        cpu.bus.guest_write_bytes(SECTION, b"s\0");
        cpu.bus.guest_write_bytes(KEY, b"k\0");
        cpu.bus.guest_write_bytes(FILE, b"C:\\T.INI\0");
        let path = dir.join("T.INI");
        let kept = [0xA5, 0xAC, 0xB3, 0xBA];

        // The section, the key, the structure, its size, the result, the
        // last error, and the file after it.
        let writes: &[([u32; 4], u32, u32, &str)] = &[
            ([SECTION, KEY, DATA, 4], TRUE, 2, "[s]\r\nk=A5ACB3BABE\r\n"),
            ([SECTION, KEY, DATA, 3], TRUE, MARKER, "[s]\r\nk=A5ACB304\r\n"),
            ([SECTION, KEY, DATA, 0], TRUE, MARKER, "[s]\r\nk=00\r\n"),
            ([0, KEY, DATA, 4], FALSE, MARKER, "[s]\r\nk=00\r\n"),
            ([SECTION, KEY, 0, 4], TRUE, MARKER, "[s]\r\n"),
            ([SECTION, KEY, DATA, 0], TRUE, MARKER, "[s]\r\nk=00\r\n"),
            ([SECTION, KEY, 0, 0], TRUE, MARKER, "[s]\r\n"),
            ([SECTION, 0, DATA, 4], TRUE, MARKER, ""),
        ];
        for &([section, key, from, size], result, error, text) in writes {
            cpu.bus.guest_write_bytes(DATA, &kept);
            set_error(&mut cpu, MARKER);
            let args = [section, key, from, size, FILE];
            let what = format!("write {args:X?}");
            let given = write_private_profile_struct_a(&mut cpu, &args);
            assert_eq!(given, Some(result), "{what}");
            assert_eq!(crate::win32::last_error(&mut cpu), error, "{what}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{what}");
        }

        // The value, the size asked for, the result, and the bytes then in
        // a buffer that was full of EE.
        let reads: &[(&str, u32, u32, [u8; 4])] = &[
            ("01020306", 3, TRUE, [1, 2, 3, 0xEE]),
            ("0102abAe", 3, TRUE, [1, 2, 0xAB, 0xEE]),
            ("'01020306'", 3, TRUE, [1, 2, 3, 0xEE]),
            ("01020306", 2, FALSE, [0xEE; 4]),
            ("01020306", 0, FALSE, [0xEE; 4]),
            ("01020306x", 3, FALSE, [0xEE; 4]),
            ("", 0, FALSE, [0xEE; 4]),
            ("00", 0, TRUE, [0xEE; 4]),
            // A wrong sum, and characters that aren't digits.
            ("01020307", 3, FALSE, [1, 2, 3, 0xEE]),
            ("01G20306", 3, TRUE, [1, 2, 3, 0xEE]),
            ("01:20306", 3, FALSE, [1, 0x32, 3, 0xEE]),
            ("0102@306", 3, FALSE, [1, 2, 0x93, 0xEE]),
            ("0102`306", 3, FALSE, [1, 2, 0x93, 0xEE]),
            ("-1020306", 3, FALSE, [0x61, 2, 3, 0xEE]),
            ("/1020306", 3, FALSE, [0x81, 2, 3, 0xEE]),
            ("1G020306", 3, FALSE, [0x10, 2, 3, 0xEE]),
            ("1:020306", 3, FALSE, [0x13, 2, 3, 0xEE]),
            ("1-020306", 3, FALSE, [0x16, 2, 3, 0xEE]),
        ];
        for &(value, size, result, bytes) in reads {
            std::fs::write(&path, format!("[s]\r\nk={value}\r\n")).unwrap();
            cpu.bus.disk.look_again();
            cpu.bus.guest_write_bytes(DATA, &[0xEE; 4]);
            set_error(&mut cpu, MARKER);
            let args = [SECTION, KEY, DATA, size, FILE];
            let given = get_private_profile_struct_a(&mut cpu, &args);
            assert_eq!(given, Some(result), "{value}, {size} bytes");
            assert_eq!(crate::win32::last_error(&mut cpu), MARKER, "{value}");
            let mut got = [0; 4];
            cpu.bus.guest_read_bytes(DATA, &mut got);
            assert_eq!(got, bytes, "{value}, {size} bytes");
        }

        // An empty name is WIN.INI, and a missing file's error stays.
        cpu.bus.guest_write_bytes(DATA, &kept);
        let write = [SECTION, KEY, DATA, 4, 0];
        assert_eq!(write_private_profile_struct_a(&mut cpu, &write), Some(TRUE));
        cpu.bus.guest_write_bytes(FILE, b"\0");
        let read = [SECTION, KEY, DATA, 4, FILE];
        assert_eq!(get_private_profile_struct_a(&mut cpu, &read), Some(TRUE));
        cpu.bus.guest_write_bytes(FILE, b"C:\\GONE.INI\0");
        set_error(&mut cpu, MARKER);
        assert_eq!(get_private_profile_struct_a(&mut cpu, &read), Some(FALSE));
        assert_eq!(crate::win32::last_error(&mut cpu), ERROR_FILE_NOT_FOUND);
    }

    #[test]
    fn no_op_profile_writes_create_missing_files() {
        let dir = crate::test_dir::path("profile-write-create");
        std::fs::create_dir(&dir).unwrap();
        let mut cpu = Cpu::new(dir.clone());
        cpu.bus.win32.processes.push(crate::win32::Process {
            tib: 0x81000,
            ..Default::default()
        });
        let section = 0x80000;
        let key = section + 0x20;
        let file = section + 0x40;
        cpu.bus.guest_write_bytes(section, b"Test\0");
        cpu.bus.guest_write_bytes(key, b"Key\0");

        cpu.bus.guest_write_bytes(file, b"C:\\SECT.INI\0");
        assert_eq!(
            write_private_profile_string_a(&mut cpu, &[section, 0, 0, file]),
            Some(TRUE)
        );
        assert!(std::fs::read(dir.join("SECT.INI")).unwrap().is_empty());
        // Making the file leaves the error of looking for it, and a write
        // to one that is there leaves the last error alone
        // (fixtures/probe-mfc42-profile-write).
        assert_eq!(crate::win32::last_error(&mut cpu), ERROR_FILE_NOT_FOUND);
        set_error(&mut cpu, 4242);
        assert_eq!(
            write_private_profile_string_a(&mut cpu, &[section, key, section, file]),
            Some(TRUE)
        );
        assert_eq!(crate::win32::last_error(&mut cpu), 4242);
        // A read that finds no file leaves the same error.
        cpu.bus.guest_write_bytes(file, b"C:\\GONE.INI\0");
        assert_eq!(
            get_private_profile_int_a(&mut cpu, &[section, key, 71, file]),
            Some(71)
        );
        assert_eq!(crate::win32::last_error(&mut cpu), ERROR_FILE_NOT_FOUND);

        cpu.bus.guest_write_bytes(file, b"C:\\KEY.INI\0");
        assert_eq!(
            write_private_profile_string_a(&mut cpu, &[section, key, 0, file]),
            Some(TRUE)
        );
        assert!(std::fs::read(dir.join("KEY.INI")).unwrap().is_empty());

        cpu.bus.guest_write_bytes(file, b"C:\\SECTAPI.INI\0");
        assert_eq!(
            write_private_profile_section_a(&mut cpu, &[section, 0, file]),
            Some(TRUE)
        );
        assert!(std::fs::read(dir.join("SECTAPI.INI")).unwrap().is_empty());

        let existing = b"; unchanged\n[Other]\nKey=1\n";
        std::fs::write(dir.join("EXIST.INI"), existing).unwrap();
        cpu.bus.guest_write_bytes(file, b"C:\\EXIST.INI\0");
        assert_eq!(
            write_private_profile_string_a(&mut cpu, &[section, 0, 0, file]),
            Some(TRUE)
        );
        assert_eq!(std::fs::read(dir.join("EXIST.INI")).unwrap(), existing);

        cpu.bus.guest_write_bytes(file, b"C:\\ABSENT\\NO.INI\0");
        assert_eq!(
            write_private_profile_string_a(&mut cpu, &[section, 0, 0, file]),
            Some(FALSE)
        );
        assert_eq!(crate::win32::last_error(&mut cpu), ERROR_PATH_NOT_FOUND);
        assert!(!dir.join("ABSENT").exists());
    }

    /// The writes of fixtures/probe-profile-same-value: the result, the last
    /// error (777 before the call) and the file's text on Windows 98 SE.
    #[test]
    fn a_write_opens_the_file_before_it_looks_at_the_change() {
        use crate::win32::kernel32::{file::create_file, threads::close_handle};
        const TIDY: &str = "[s]\nk=1\nl=2\n";
        const SPACES: &str = "[s]\nk = 1 \nl=2\n";
        const NONE: Option<&str> = None;
        let dir = crate::test_dir::path("profile-same-value");
        let disc = dir.join("disc");
        std::fs::create_dir_all(&disc).unwrap();
        std::fs::write(disc.join("T.INI"), SPACES.replace('\n', "\r\n")).unwrap();
        let mut cpu = Cpu::new(dir.clone());
        let cd = crate::disk::MountOptions {
            kind: crate::disk::DriveKind::CdRom,
            ..Default::default()
        };
        let drive = crate::disk::DRIVE_D;
        cpu.bus.disk.mount(drive, &disc, cd, false).unwrap();
        cpu.bus.win32.processes.push(crate::win32::Process {
            tib: 0x81000,
            ..Default::default()
        });
        let host = dir.join("T.INI");
        // [s] `key` = `value` written to `file`.
        let write = |cpu: &mut Cpu, file: &str, key: &str, value: Option<&str>| {
            let mut args = [0x80000, 0x80010, 0, 0x80030];
            let texts = [Some("s"), Some(key), value, Some(file)];
            for (i, text) in texts.into_iter().enumerate() {
                let at = 0x80000 + i as u32 * 0x10;
                args[i] = if text.is_some() { at } else { 0 };
                let text = [text.unwrap_or_default().as_bytes(), b"\0"].concat();
                cpu.bus.guest_write_bytes(at, &text);
            }
            set_error(cpu, 777);
            let result = write_private_profile_string_a(cpu, &args).unwrap();
            (result, crate::win32::last_error(cpu))
        };
        let text = |s: &str| s.replace('\n', "\r\n").into_bytes();
        for (old, key, value, new) in [
            (TIDY, "k", Some("1"), TIDY),
            (SPACES, "k", Some("1"), TIDY),
            ("[s]\nk = 1\nl=2\n", "k", Some("1"), "[s]\nk = 1\nl=2\n"),
            ("[s]\n k =1\n", "k", Some("1"), "[s]\n k =1\n"),
            ("[s]\nk=1 \n x = 2 \n", "k", Some("1 "), "[s]\nk=1 \n x = 2 \n"),
            ("[s]\nk=1\n x = 2 \n", "k", Some("1"), "[s]\nk=1\n x = 2 \n"),
            (SPACES, "gone", NONE, SPACES),
            ("[s]\nk=1\nl=2\n\0", "k", Some("3"), "[s]\nk=3\nl=2\n\0"),
            ("[s]\nk=1\nl=2\x003\nm=4\n", "k", Some("3"), "[s]\nk=3\nl=2\x003\nm=4\n"),
            ("[s]\nk=1\n\0x", "new", Some("1"), "[s]\nk=1\nnew=1\n\0x"),
            ("[s]\nk=1\n\x1A", "k", Some("1"), "[s]\nk=1\n\x1A"),
            ("[s]\nk=1\n\x1A", "k", Some("3"), "[s]\nk=3\n"),
            ("[s]\nk=1\nl=2\x1A3\n", "k", Some("3"), "[s]\nk=3\nl=2\x1A3\n"),
        ] {
            std::fs::write(&host, text(old)).unwrap();
            let got = write(&mut cpu, "C:\\T.INI", key, value);
            assert_eq!(got, (TRUE, 777), "{key} {value:?} to {old:?}");
            assert_eq!(std::fs::read(&host).unwrap(), text(new), "{key} {value:?} to {old:?}");
        }
        // With '\n' alone Windows loses lines. Here the text stays.
        std::fs::write(&host, TIDY).unwrap();
        assert_eq!(write(&mut cpu, "C:\\T.INI", "k", Some("1")), (TRUE, 777));
        assert_eq!(std::fs::read(&host).unwrap(), TIDY.as_bytes());

        // Every write that a file isn't open for fails and changes nothing.
        let writes = [("k", Some("1")), ("k", Some("3")), ("gone", NONE)];
        let attributes = |cpu: &mut Cpu, a| cpu.bus.disk.set_file_attribute("C:\\T.INI", a).unwrap();
        for old in [TIDY, SPACES] {
            std::fs::write(&host, text(old)).unwrap();
            attributes(&mut cpu, 1);
            for (key, value) in writes {
                assert_eq!(write(&mut cpu, "C:\\T.INI", key, value), (FALSE, 5), "{key} {value:?}");
            }
            attributes(&mut cpu, 0);
            assert_eq!(std::fs::read(&host).unwrap(), text(old));
        }
        let both = FILE_SHARE_READ | FILE_SHARE_WRITE;
        for (access, share, refused) in [
            (GENERIC_READ | GENERIC_WRITE, both, true),
            (GENERIC_READ, both, false),
            (GENERIC_WRITE, both, true),
            (GENERIC_READ, FILE_SHARE_READ, true),
            (GENERIC_READ, FILE_SHARE_WRITE, true),
            (GENERIC_READ, 0, true),
        ] {
            std::fs::write(&host, text(TIDY)).unwrap();
            cpu.bus.guest_write_bytes(0x80040, b"C:\\T.INI\0");
            let handle = create_file(&mut cpu, &[0x80040, access, share, 0, 3, 0, 0]).unwrap();
            let result = if refused { (FALSE, ERROR_SHARING_VIOLATION) } else { (TRUE, 777) };
            for (key, value) in writes {
                let got = write(&mut cpu, "C:\\T.INI", key, value);
                assert_eq!(got, result, "{key} {value:?} with {access:X} {share}");
            }
            assert_eq!(close_handle(&mut cpu, &[handle]), Some(TRUE));
            let left = if refused { TIDY } else { "[s]\nk=3\nl=2\n" };
            assert_eq!(std::fs::read(&host).unwrap(), text(left), "{access:X} {share}");
        }

        // A CD's file takes any write without a change; none is made there.
        for (key, value) in writes {
            assert_eq!(write(&mut cpu, "D:\\T.INI", key, value), (TRUE, 777), "{key} {value:?}");
            assert_eq!(write(&mut cpu, "D:\\GONE.INI", key, value), (FALSE, 5), "{key} {value:?}");
        }
        assert_eq!(std::fs::read(disc.join("T.INI")).unwrap(), text(SPACES));
        assert!(!disc.join("GONE.INI").exists());
    }

    #[test]
    fn profile_writes_do_not_make_missing_fat_directories() {
        let dir = crate::test_dir::path("profile-write-fat");
        std::fs::create_dir(&dir).unwrap();
        let image = dir.join("profile.img");
        crate::diskimage::DiskImage::blank_hard_disk("profile.img", 8 << 20, Some("PROFILE"))
            .unwrap()
            .copy_to(&image)
            .unwrap();
        let mut cpu = Cpu::new(dir);
        cpu.bus
            .disk
            .mount(
                crate::disk::DRIVE_D,
                &image,
                crate::disk::MountOptions::default(),
                false,
            )
            .unwrap();
        cpu.bus.win32.processes.push(crate::win32::Process {
            tib: 0x81000,
            ..Default::default()
        });
        let section = 0x80000;
        let file = section + 0x40;
        let key = section + 0x80;
        let value = section + 0xc0;
        cpu.bus.guest_write_bytes(section, b"Test\0");
        cpu.bus.guest_write_bytes(key, b"Key\0");
        cpu.bus.guest_write_bytes(value, b"Value\0");
        cpu.bus.guest_write_bytes(file, b"D:\\ABSENT\\NO.INI\0");
        assert_eq!(
            write_private_profile_string_a(&mut cpu, &[section, 0, 0, file]),
            Some(FALSE)
        );
        assert_eq!(crate::win32::last_error(&mut cpu), ERROR_PATH_NOT_FOUND);
        assert!(!cpu.bus.disk.exists(r"D:\ABSENT"));
        set_error(&mut cpu, 0x1234);
        assert_eq!(
            write_private_profile_string_a(&mut cpu, &[section, key, value, file]),
            Some(FALSE)
        );
        assert_eq!(crate::win32::last_error(&mut cpu), ERROR_PATH_NOT_FOUND);
        assert!(!cpu.bus.disk.exists(r"D:\ABSENT"));
    }

    /// What GetProfileStringA gives for `key` of `section` of WIN.INI,
    /// with "none" as the default, on a machine without a WIN.INI.
    fn win_ini(cpu: &mut Cpu, section: &str, key: &str) -> String {
        let at = 0x0008_0000;
        let mut put = |offset: u32, s: &str| {
            cpu.bus.guest_write_bytes(at + offset, s.as_bytes());
            cpu.bus.guest_write_8(at + offset + s.len() as u32, 0);
            at + offset
        };
        let (section, key, default) = (put(0, section), put(0x40, key), put(0x80, "none"));
        let to = at + 0x100;
        let n = get_profile_string_a(cpu, &[section, key, default, to, 0x100]).unwrap();
        let bytes: Vec<u8> = (0..n).map(|i| cpu.bus.guest_read_8(to + i)).collect();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn win_ini_names_the_printer_while_there_is_one() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        // The `[printer]` output a configuration has unless it says.
        cpu.bus.printer_settings.output = crate::printer::PrinterSettings::default().output;
        assert_eq!(cpu.bus.printer_settings.output, PrinterOutput::Pdf);
        assert_eq!(win_ini(&mut cpu, "windows", "device"), "rust-dos Printer,RUSTDOS,LPT1:");
        assert_eq!(win_ini(&mut cpu, "devices", "rust-dos Printer"), "RUSTDOS,LPT1:");
        assert_eq!(win_ini(&mut cpu, "PrinterPorts", "rust-dos Printer"), "RUSTDOS,LPT1:,15,45");
        // Nothing else comes with it.
        assert_eq!(win_ini(&mut cpu, "windows", "load"), "none");

        cpu.bus.printer_settings.output = PrinterOutput::None;
        assert_eq!(win_ini(&mut cpu, "windows", "device"), "none");
        assert_eq!(win_ini(&mut cpu, "devices", "rust-dos Printer"), "none");
    }
}
