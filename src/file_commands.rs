//! The shell's commands for files and directories: COPY, DEL (ERASE), REN
//! (RENAME), TYPE, MD (MKDIR), RD (RMDIR) and VOL, on every kind of drive
//! the disk controller has (host directories, disk images, drives in memory
//! and CD-ROMs, which refuse to be written).
//!
//! They take names in double quotes as COMMAND.COM in Windows 98 SE does,
//! and what they say and do with them is what that does
//! (`fixtures/probe-quoted-names`, whose README lists the differences). A
//! line with quotes runs as a long-name call: its files are found by their
//! long names too, and new ones keep theirs. A line without quotes keeps to
//! 8.3 names, for the files it finds by wildcards and the ones it makes, as
//! MS-DOS does. Windows 98 SE uses long names there too. A '/' separates
//! folders, in quotes or not, where it can (`arguments`).

use crate::command::ShellCommand;
use crate::cpu::Cpu;
use crate::disk::{drive_letter, parse_drive_prefix};
use crate::video::print_string;

/// DOS's message for an error code of the disk controller.
fn error_text(code: u8) -> &'static str {
    match code {
        0x02 => "File not found",
        0x03 => "Path not found",
        0x05 => "Access denied",
        0x0F => "Invalid drive specification",
        0x13 => "Write protect error",
        0x27 => "Insufficient disk space",
        0x50 => "File exists",
        _ => "General failure",
    }
}

/// The message for an error with a file's name. COMMAND.COM's "Access
/// denied" has a blank at its end.
fn error_with_name(code: u8, name: &str) -> String {
    let blank = if code == 0x05 { " " } else { "" };
    format!("{}{} - {}", error_text(code), blank, name)
}

/// What a command line gives a file command.
#[derive(Debug, PartialEq, Eq)]
enum Argument {
    Name(String),
    /// A word that starts with a '/' outside quotes and is more than a
    /// switch: a path from the root, such as `/GAME/A.TXT`.
    Rooted(String),
    /// The text after the '/'.
    Switch(String),
    /// The '+' between two of COPY's sources.
    Plus,
}

/// One word of a command line, or COPY's '+'.
#[derive(Default)]
struct Word {
    text: String,
    /// Where `text` has a '/' that wasn't in quotes.
    slashes: Vec<usize>,
    plus: bool,
}

/// The words on a file command's line. Blanks, commas, semicolons and
/// equals signs stand between them, and with `joins`, for COPY, so does a
/// '+'. In double quotes all of these are part of the word. A word can be
/// quoted in part, and `""` is none. The blanks are a space and a tab
/// alone: `line` has a char for each byte (`dosstr`), and à and á, 85h and
/// A0h in code page 437, are chars that Unicode counts as blanks.
fn words(line: &str, joins: bool) -> Vec<Word> {
    let mut found = vec![Word::default()];
    let mut quoted = false;
    for c in line.chars() {
        let word = found.last_mut().unwrap();
        match c {
            '"' => quoted = !quoted,
            '+' if joins && !quoted => {
                found.push(Word { plus: true, ..Word::default() });
                found.push(Word::default());
            }
            ' ' | '\t' | ',' | ';' | '=' if !quoted => found.push(Word::default()),
            _ => {
                if c == '/' && !quoted {
                    word.slashes.push(word.text.len());
                }
                word.text.push(c);
            }
        }
    }
    found.retain(|word| word.plus || !word.text.is_empty());
    found
}

/// The arguments on a file command's line (`words`). COMMAND.COM starts a
/// switch at each '/' outside quotes. Here a '/' separates folders where it
/// can: rust-dos has always taken `DEL C:/GAME/A.TXT`, players'
/// configurations have such lines, and `DEL GAME/Q` as a switch would
/// delete all of GAME's files. A switch is a word of a '/' and one letter,
/// or of several of those (`/F/Q`). Right after a name, only COPY, with
/// `joins`, has switches, its own alone: `A.TXT/B`. A name with a '/' in it
/// takes them as words of their own, since `GAME/SUB/B` can name a file B.
fn arguments(line: &str, joins: bool) -> Vec<Argument> {
    let switch = |s: &str| s.len() < 2 || joins && s.eq_ignore_ascii_case("-Y");
    let copys = |s: &str| ["A", "B", "V", "Y", "-Y"].iter().any(|t| s.eq_ignore_ascii_case(t));
    let mut found = Vec::new();
    for Word { mut text, slashes, plus } in words(line, joins) {
        let first = slashes.first().copied();
        let after = |i: usize| text[i + 1..].split('/').map(str::to_string).collect::<Vec<_>>();
        match first {
            _ if plus => found.push(Argument::Plus),
            Some(0) if after(0).iter().all(|s| switch(s)) => {
                found.extend(after(0).into_iter().map(Argument::Switch));
            }
            Some(0) => found.push(Argument::Rooted(text)),
            Some(i) if joins && after(i).iter().all(|s| copys(s)) => {
                let switches = after(i).into_iter().map(Argument::Switch);
                text.truncate(i);
                found.push(Argument::Name(text));
                found.extend(switches);
            }
            _ => found.push(Argument::Name(text)),
        }
    }
    found
}

/// The names on the line of a command that takes no switches but the ones
/// in `switches`, or the message for another one.
fn names(line: &str, switches: &[&str]) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for argument in arguments(line, false) {
        match argument {
            Argument::Name(name) | Argument::Rooted(name) => names.push(name),
            Argument::Switch(s) if switches.iter().any(|t| s.eq_ignore_ascii_case(t)) => {}
            Argument::Switch(s) => return Err(format!("Invalid switch - /{}", s)),
            Argument::Plus => {}
        }
    }
    Ok(names)
}

/// The one name on the line of a command that takes no more, or what
/// COMMAND.COM says of the line.
fn one_name(line: &str, switches: &[&str]) -> Result<String, String> {
    let mut names = names(line, switches)?.into_iter();
    match (names.next(), names.next()) {
        (Some(name), None) => Ok(name),
        (None, _) => Err("Required parameter missing".to_string()),
        (_, Some(more)) => Err(format!("Too many parameters - {}", more)),
    }
}

/// Run a command on its line, as a long-name call if a name in it is in
/// quotes, and print the message it ends with, if any.
fn run_line(cpu: &mut Cpu, line: &str, run: impl FnOnce(&mut Cpu, &str) -> Result<(), String>) {
    let was = cpu.bus.disk.set_long_name_call(line.contains('"'));
    let result = run(cpu, line);
    cpu.bus.disk.set_long_name_call(was);
    if let Err(message) = result {
        print_string(cpu, &format!("{}\r\n", message));
    }
}

/// A file or directory that a command found.
struct Found {
    /// Its full DOS path, by which the call that found it reaches it: in
    /// 8.3 names alone, unless that is a long-name call.
    path: String,
    /// The name it is shown by and copied under: its long name in a
    /// long-name call.
    name: String,
    time: u16,
    date: u16,
}

/// The files that `spec` names, with wildcards in its last part or not,
/// and with `directories` the directories too, but no hidden or system
/// ones. A long-name call finds them by their long names and their 8.3
/// ones. Another call finds 8.3 names, and the file that a whole long name
/// without a blank names, such as `Readme.first`. With `system`, for COPY
/// and REN, they find system files too.
fn find_files(
    cpu: &mut Cpu,
    spec: &str,
    directories: bool,
    system: bool,
) -> Result<Vec<Found>, u8> {
    let left_out: u32 = if system { 0x02 } else { 0x02 | 0x04 };
    const DIRECTORY: u32 = 0x10;
    let long = cpu.bus.disk.in_long_name_call();
    if !long {
        let attributes = if directories { DIRECTORY as u16 } else { 0 };
        let attributes = attributes | if system { 0x04 } else { 0 };
        let listed = cpu.bus.disk.list_directory(spec, attributes);
        let dir = cpu.bus.disk.qualify_directory(spec).ok_or(0x03u8)?;
        let dir = dir.trim_end_matches('\\');
        match listed {
            Ok(entries) if entries.is_empty() && !has_wildcards(spec) => {}
            Err(_) if !has_wildcards(spec) => {}
            Err(e) => return Err(e),
            Ok(entries) => {
                return Ok(entries
                    .into_iter()
                    .filter(|e| (directories || !e.is_dir) && !e.filename.starts_with('.'))
                    .map(|e| Found {
                        path: format!("{}\\{}", dir, e.filename),
                        name: e.filename,
                        time: e.dos_time,
                        date: e.dos_date,
                    })
                    .collect());
            }
        }
    }
    let was = cpu.bus.disk.set_long_name_call(true);
    let dir = cpu.bus.disk.qualify_directory(spec);
    let pattern = &spec[directory_part(spec).len()..];
    let entries = match &dir {
        Some(dir) => crate::win32::kernel32::path::find_entries(cpu, dir, pattern),
        None => Err(0x03),
    };
    // The caller's DOS calls don't find a folder by its long name on a
    // disk image.
    let dir = match dir {
        Some(dir) if !long => crate::win32::kernel32::path::short_path(cpu, &dir),
        dir => dir.unwrap_or_default(),
    };
    cpu.bus.disk.set_long_name_call(was);
    Ok(entries
        .map_err(|e| e as u8)?
        .into_iter()
        .filter(|e| e.attributes & left_out == 0)
        .filter(|e| directories || e.attributes & DIRECTORY == 0)
        .filter(|e| e.name != "." && e.name != "..")
        .map(|e| {
            let short = if e.short.is_empty() { &e.name } else { &e.short };
            Found {
                path: format!("{}\\{}", dir.trim_end_matches('\\'), short),
                name: if long { e.name.clone() } else { short.clone() },
                time: e.time,
                date: e.date,
            }
        })
        .collect())
}

/// What a folder's part of a path ends in: DOS's calls take a '/' for a
/// '\' too.
const SEPARATORS: [char; 3] = ['\\', '/', ':'];

fn has_wildcards(spec: &str) -> bool {
    spec.contains(['*', '?'])
}

/// A path as a search spec for the files in it: a directory (or a drive,
/// "D:") stands for everything in it.
fn files_spec(cpu: &Cpu, spec: &str) -> String {
    if spec.ends_with(SEPARATORS) {
        format!("{}*.*", spec)
    } else if !has_wildcards(spec) && cpu.bus.disk.is_directory(spec) {
        format!("{}\\*.*", spec)
    } else {
        spec.to_string()
    }
}

/// Whether a path names a directory to put files in: one that exists, a
/// path ending in a backslash, or a drive.
fn is_directory_target(cpu: &Cpu, path: &str) -> bool {
    path.ends_with(SEPARATORS) || (!has_wildcards(path) && cpu.bus.disk.is_directory(path))
}

/// The directory part of a path, with its separator: "C:\GAMES\" of
/// "C:\GAMES\*.TXT", "A:" of "A:*.*", nothing of "*.TXT".
fn directory_part(path: &str) -> &str {
    path.rfind(SEPARATORS).map_or("", |i| &path[..=i])
}

/// The name REN and COPY give `name` after `template`, which may have
/// wildcards: a '?' keeps the character at its place, a '*' the rest of
/// the name (or extension), anything else takes the place of the
/// character there. REN *.TXT *.BAK, COPY A?.DAT B?.DAT.
pub fn apply_template(name: &str, template: &str) -> String {
    fn part(source: &str, template: &str) -> String {
        let source: Vec<char> = source.chars().collect();
        let mut out = String::new();
        for (i, c) in template.chars().enumerate() {
            match c {
                '*' => {
                    out.extend(source.iter().skip(i));
                    break;
                }
                '?' => out.extend(source.get(i)),
                _ => out.push(c),
            }
        }
        out
    }
    let (base, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let (template_base, template_ext) = template.split_once('.').unwrap_or((template, ""));
    let (base, ext) = (part(base, template_base), part(ext, template_ext));
    if ext.is_empty() { base } else { format!("{}.{}", base, ext) }
}

/// Take the time a file's reading or writing takes on its drive's disk.
pub(crate) fn disk_activity(cpu: &mut Cpu, path: &str, bytes: usize, write: bool) {
    if let Some(drive) = cpu.bus.disk.drive_of(path) {
        let key = cpu.bus.disk.file_key(path);
        let access = crate::disknoise::Access::File { write, key };
        cpu.bus.drive_activity(drive, crate::diskio::OPEN_BYTES + bytes as u32, access);
        if !write {
            cpu.bus.cd_path_read(path, bytes as u32);
        }
    }
}

/// The contents of a file, with the time reading it takes; with `ascii`,
/// up to its end of file mark (^Z).
fn read_file(cpu: &mut Cpu, path: &str, ascii: bool) -> Result<Vec<u8>, u8> {
    let data = cpu.bus.disk.file_data(path).ok_or(0x02u8)?.read().map_err(|_| 0x05u8)?;
    disk_activity(cpu, path, data.len(), false);
    let end = if ascii { data.iter().position(|&b| b == 0x1A).unwrap_or(data.len()) } else { data.len() };
    Ok(data[..end].to_vec())
}

/// COPY's command line: the files to copy, joined by '+' to concatenate
/// them, and where to.
#[derive(Debug, Default, PartialEq, Eq)]
struct CopyArgs {
    sources: Vec<String>,
    destination: Option<String>,
    /// For each source, whether an /A or /B after it, or before it and not
    /// changed since, says that it is text, up to its end of file mark, or
    /// binary. None: text when concatenated.
    ascii_sources: Vec<Option<bool>>,
    /// /B before the first source: files joined get no end of file mark,
    /// whatever the switches after it.
    binary_first: bool,
    /// /A after the destination: it gets an end of file mark; /B, before
    /// an /A or after it: it gets none. None: as the last source's.
    ascii_destination: Option<bool>,
}

fn parse_copy(line: &str) -> Result<CopyArgs, String> {
    let mut copy = CopyArgs::default();
    let mut joined = true;
    let mut ascii_source = None;
    for argument in arguments(line, true) {
        match argument {
            Argument::Plus => joined = true,
            Argument::Name(name) if joined && copy.destination.is_none() => {
                copy.sources.push(name);
                copy.ascii_sources.push(ascii_source);
                joined = false;
            }
            Argument::Name(name) if copy.destination.is_none() => copy.destination = Some(name),
            Argument::Name(_) => return Err("Too many parameters".to_string()),
            // No path from the root here: `/QUIET` would become a file.
            Argument::Rooted(switch) => return Err(format!("Invalid switch - {}", switch)),
            Argument::Switch(switch) => {
                let upper = switch.to_ascii_uppercase();
                match (upper.as_str(), upper.chars().next()) {
                    ("A" | "B", _) => {
                        let ascii = Some(upper == "A");
                        if copy.destination.is_some() {
                            if copy.ascii_destination != Some(false) {
                                copy.ascii_destination = ascii;
                            }
                        } else {
                            ascii_source = ascii;
                            match copy.ascii_sources.last_mut() {
                                Some(source) => *source = ascii,
                                None => copy.binary_first = upper == "B",
                            }
                        }
                    }
                    // COMMAND.COM passes over a letter it doesn't know.
                    ("V" | "Y" | "-Y", _) => {}
                    (_, None | Some('-' | '?')) => {
                        return Err(format!("Invalid switch - /{}", switch));
                    }
                    _ => {}
                }
            }
        }
    }
    if copy.sources.is_empty() {
        return Err("Required parameter missing".to_string());
    }
    Ok(copy)
}

/// COPY source[+source...] [destination] [/A|/B] [/V] [/Y|/-Y]: copy files
/// (or directories' files) to a directory or under another name, the
/// wildcards of the destination taking the source's characters, or join
/// them into one. Plain copies keep their date and time. A destination of
/// CON prints the files.
///
/// A folder's name may end in a backslash, as `COPY *.* C:\GAME\`, where
/// COMMAND.COM says "Invalid directory".
pub struct CopyCommand;
impl ShellCommand for CopyCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        run_line(cpu, args, copy_line);
    }
}

fn copy_line(cpu: &mut Cpu, line: &str) -> Result<(), String> {
    let copy = parse_copy(line)?;
    if copy.sources.iter().any(|s| crate::disk::char_device(s).is_some()) {
        return Err("Copying from a device isn't supported".to_string());
    }
    // Everything each source stands for. Of sources to join, one that
    // isn't there is passed over without a word, as on Windows 98 SE. With
    // a destination, that goes for all of them. Without one, the first is
    // the destination.
    let mut found: Vec<(String, Found, Option<bool>)> = Vec::new();
    let mut wildcards = false;
    for (source, &ascii) in copy.sources.iter().zip(&copy.ascii_sources) {
        let spec = files_spec(cpu, source);
        wildcards |= has_wildcards(&spec);
        let folder = directory_part(&spec);
        let files = find_files(cpu, &spec, false, true).unwrap_or_default();
        found.extend(files.into_iter().map(|f| (format!("{}{}", folder, f.name), f, ascii)));
        if found.is_empty() && copy.sources.len() == 1 {
            print_string(cpu, &format!("File not found - {}\r\n", spec));
        }
    }
    let destination = copy
        .destination
        .clone()
        .unwrap_or_else(|| format!("{}:", drive_letter(cpu.bus.disk.get_current_drive())));
    let into_directory = is_directory_target(cpu, &destination);
    let joining = copy.sources.len() > 1
        || (wildcards
            && copy.destination.is_some()
            && !into_directory
            && !has_wildcards(&destination));
    let copied = if found.is_empty() {
        0
    } else if joining {
        join_files(cpu, &copy, &found, &destination, into_directory, wildcards)
    } else {
        copy_files(cpu, &copy, &found, &destination, into_directory, wildcards)
    };
    print_string(cpu, &format!("{:>9} file(s) copied\r\n", copied));
    Ok(())
}

/// Where a copy of `path`, named `name`, goes: into the destination
/// directory, under the destination's name with its wildcards filled in,
/// or to the destination.
fn target_of(destination: &str, into_directory: bool, name: &str) -> String {
    if into_directory {
        let dir = if destination.ends_with(SEPARATORS) {
            destination.to_string()
        } else {
            format!("{}\\", destination)
        };
        format!("{}{}", dir, name)
    } else if has_wildcards(destination) {
        let leaf = &destination[directory_part(destination).len()..];
        format!("{}{}", directory_part(destination), apply_template(name, leaf))
    } else {
        destination.to_string()
    }
}

/// Copy each of `found`, which is a name to show, a file, and whether it is
/// text (`CopyArgs::ascii_sources`).
fn copy_files(
    cpu: &mut Cpu,
    copy: &CopyArgs,
    found: &[(String, Found, Option<bool>)],
    destination: &str,
    into_directory: bool,
    show_names: bool,
) -> usize {
    // For the screen, the printer or a serial port, a file is text unless
    // a /B says otherwise, also one after the device.
    let device = crate::disk::char_device(destination).is_some();
    let mut copied = 0;
    for (shown, file, ascii) in found {
        let ascii = match device {
            true => ascii.or(copy.ascii_destination).unwrap_or(true),
            false => ascii.unwrap_or(false),
        };
        let mark = !device && copy.ascii_destination.unwrap_or(ascii);
        if show_names {
            print_string(cpu, &format!("{}\r\n", shown));
        }
        let data = match read_file(cpu, &file.path, ascii) {
            Ok(data) => data,
            Err(e) => {
                print_string(cpu, &format!("{}\r\n", error_with_name(e, shown)));
                continue;
            }
        };
        let target = target_of(destination, into_directory, &file.name);
        let stamp = Some((file.time, file.date));
        if write_target(cpu, &file.path, &target, data, mark, stamp) {
            copied += 1;
        }
    }
    copied
}

/// COPY A+B C, or *.TXT into one file: the files one after the other, as
/// text (up to their end of file marks, with one at the end) unless /B
/// says they are binary. They go to the destination that the first would
/// have, or without one are added to the first. A file that wildcards find
/// is text here also when it is the only one: `COPY *.SAV A.BAK` ends a
/// copy at its first 1Ah, as on Windows 98 SE.
fn join_files(
    cpu: &mut Cpu,
    copy: &CopyArgs,
    found: &[(String, Found, Option<bool>)],
    destination: &str,
    into_directory: bool,
    wildcards: bool,
) -> usize {
    let last = copy.ascii_sources.last().copied().flatten();
    let by_sources = !copy.binary_first && last.unwrap_or(true);
    let mut mark = copy.ascii_destination.unwrap_or(by_sources);
    // The screen, the printer and a serial port get the mark only after
    // the files that wildcards find (fixtures/probe-quoted-names).
    let device = crate::disk::char_device(destination).is_some();
    mark &= wildcards || !device;
    let target = match &copy.destination {
        Some(_) => target_of(destination, into_directory, &found[0].1.name),
        None => found[0].1.path.clone(),
    };
    let mut data = Vec::new();
    // Without a destination and with a first source that isn't there, what
    // is found first counts as written over, too.
    let first_missing = copy.destination.is_none()
        && find_files(cpu, &copy.sources[0], false, true).map_or(true, |f| f.is_empty());
    for (i, (shown, file, ascii)) in found.iter().enumerate() {
        print_string(cpu, &format!("{}\r\n", shown));
        // By now the file has been written over by those before it.
        if (i > 0 || first_missing) && same_file(cpu, &file.path, &target) {
            print_string(cpu, "Content of destination lost before copy\r\n");
            if found.len() == 1 {
                return 1;
            }
            mark &= i + 1 < found.len();
            continue;
        }
        let after = if device { copy.ascii_destination } else { None };
        match read_file(cpu, &file.path, ascii.or(after).unwrap_or(true)) {
            Ok(bytes) => data.extend(bytes),
            Err(e) => print_string(cpu, &format!("{}\r\n", error_with_name(e, shown))),
        }
    }
    let source = found[0].1.path.as_str();
    let from = if same_file(cpu, source, &target) { "" } else { source };
    usize::from(write_target(cpu, from, &target, data, mark, None))
}

/// Whether two paths name one file, by whichever of its names.
fn same_file(cpu: &Cpu, a: &str, b: &str) -> bool {
    let disk = &cpu.bus.disk;
    crate::disk::char_device(b).is_none() && disk.file_key(a) == disk.file_key(b)
}

/// Write a copy to `target`, or print it for CON; a file isn't copied onto
/// itself. Whether it was written. With `ascii` it gets an end of file
/// mark.
fn write_target(cpu: &mut Cpu, source: &str, target: &str, mut data: Vec<u8>, ascii: bool, stamp: Option<(u16, u16)>) -> bool {
    if ascii {
        data.push(0x1A);
    }
    match crate::disk::char_device(target) {
        Some(crate::disk::CharDevice::Con) => {
            crate::video::on_console(cpu, |cpu| crate::video::print_console(cpu, &data));
            return true;
        }
        Some(device) => {
            if let Some(n) = device.com_port() {
                for &byte in &data {
                    cpu.bus.serial_send(n, byte);
                }
            }
            if device == crate::disk::CharDevice::Prn {
                for &byte in &data {
                    cpu.bus.printer_put(byte);
                }
            }
            return true;
        }
        None => {}
    }
    if !source.is_empty() && same_file(cpu, source, target) {
        print_string(cpu, "File cannot be copied onto itself\r\n");
        return false;
    }
    // As a program's AH=3Ch, this leaves a running program's or loaded
    // DLL's file (`loaded_module`).
    if crate::win32::kernel32::loaded_module(cpu, target) {
        print_string(cpu, &format!("{}\r\n", error_with_name(0x05, target)));
        return false;
    }
    match cpu.bus.disk.write_whole_file(target, &data, stamp) {
        Ok(()) => {
            disk_activity(cpu, target, data.len(), true);
            true
        }
        Err(e) => {
            print_string(cpu, &format!("{}\r\n", error_with_name(e, target)));
            false
        }
    }
}

/// DEL (ERASE) files: a name, a name with wildcards, or a directory for
/// all of its files. Unlike COMMAND.COM it asks no question, for a whole
/// directory or with /P, so it takes /P and ignores it. It takes `cmd.exe`'s
/// /Q (no question for wildcards) and /F (read-only files too, which it
/// leaves) as well, which Windows 98 SE's refuses as invalid switches: a
/// player's line that has them deletes the files, as it always has here.
/// /S promises the files of subfolders, and is refused.
pub struct DelCommand;
impl ShellCommand for DelCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        run_line(cpu, args, del_line);
    }
}

fn read_only(cpu: &Cpu, path: &str) -> bool {
    cpu.bus.disk.get_file_attribute(path).is_ok_and(|attribute| attribute & 1 != 0)
}

fn del_line(cpu: &mut Cpu, line: &str) -> Result<(), String> {
    // `DEL /OLD` can be a switch it doesn't have as well as a folder, whose
    // files it would delete.
    for argument in arguments(line, false) {
        if let Argument::Rooted(word) = argument {
            return Err(format!("Invalid switch - {}", word));
        }
    }
    let spec = files_spec(cpu, &one_name(line, &["P", "Q", "F"])?);
    let files = find_files(cpu, &spec, false, false).map_err(|e| error_text(e).to_string())?;
    if files.is_empty() {
        return Err("File not found".to_string());
    }
    for file in files {
        // As a program's AH=41h, this leaves a running program's or loaded
        // DLL's file (`loaded_module`).
        let deleted = if crate::win32::kernel32::loaded_module(cpu, &file.path) {
            Err(0x05)
        } else {
            cpu.bus.disk.delete_file(&file.path)
        };
        match deleted {
            Ok(()) => disk_activity(cpu, &file.path, 0, true),
            // Of the files that wildcards find, COMMAND.COM passes over a
            // read-only one without a word.
            Err(_) if has_wildcards(&spec) && read_only(cpu, &file.path) => {}
            Err(e) if has_wildcards(&spec) => {
                print_string(cpu, &format!("{}\r\n", error_with_name(e, &file.name)));
            }
            Err(e) => return Err(error_text(e).to_string()),
        }
    }
    Ok(())
}

/// REN (RENAME) old new: give files new names in their directory; with
/// wildcards, every matching file, after the new name's template. A
/// directory gets a new name by its name or by wildcards in quotes. What
/// follows the new name is ignored, as COMMAND.COM does.
pub struct RenCommand;
impl ShellCommand for RenCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        run_line(cpu, args, ren_line);
    }
}

fn ren_line(cpu: &mut Cpu, line: &str) -> Result<(), String> {
    let names = names(line, &[])?;
    let [from, to, ..] = &names[..] else {
        return Err("Required parameter missing".to_string());
    };
    // Windows 98 SE takes a '/' here, in quotes, and moves the file.
    let slash = words(line, false).get(1).is_some_and(|word| !word.slashes.is_empty());
    if slash || to.contains(['\\', ':']) {
        return Err(format!("Invalid parameter - {}", to));
    }
    let directories = cpu.bus.disk.in_long_name_call() || !has_wildcards(from);
    let files = match find_files(cpu, from, directories, true) {
        Ok(files) if !files.is_empty() => files,
        Ok(_) | Err(0x02) => return Err(format!("File not found - {}", from)),
        Err(e) => return Err(error_text(e).to_string()),
    };
    let dir = directory_part(from);
    for file in files {
        let target = format!("{}{}", dir, apply_template(&file.name, to));
        // As a program's AH=56h, this leaves a running program's or loaded
        // DLL's file (`loaded_module`).
        let renamed = if crate::win32::kernel32::loaded_module(cpu, &file.path) {
            Err(0x05)
        } else {
            cpu.bus.disk.rename_file(&file.path, &target)
        };
        match renamed {
            Ok(()) => {}
            Err(0x03) => return Err(error_text(0x03).to_string()),
            Err(_) => return Err("Duplicate file name or file in use".to_string()),
        }
    }
    Ok(())
}

/// TYPE file: show a text file.
pub struct TypeCommand;
impl ShellCommand for TypeCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        run_line(cpu, args, type_line);
    }
}

fn type_line(cpu: &mut Cpu, line: &str) -> Result<(), String> {
    let names = names(line, &[])?;
    let name = match &names[..] {
        [] => return Err("Required parameter missing".to_string()),
        [name] => name,
        _ => return Err("Too many parameters".to_string()),
    };
    if crate::disk::char_device(name) == Some(crate::disk::CharDevice::Nul) {
        return Ok(());
    }
    // A hidden file is shown too, which `find_files` leaves out.
    let mut file = cpu.bus.disk.file_data(name);
    if file.is_none()
        && !has_wildcards(name)
        && let Some(found) = find_files(cpu, name, false, false).unwrap_or_default().first()
    {
        file = cpu.bus.disk.file_data(&found.path);
    }
    let Some(file) = file else {
        let error = if has_wildcards(name) {
            0x02
        } else if name.ends_with(['\\', '/']) {
            0x03
        } else if cpu.bus.disk.is_directory(name) {
            0x05
        } else {
            find_files(cpu, name, false, false).err().unwrap_or(0x02)
        };
        return Err(error_with_name(error, name));
    };
    let bytes = file.read().map_err(|_| "Error reading file".to_string())?;
    crate::video::print_console(cpu, &type_text(&bytes));
    if cpu.bus.console_cursor().0 != 0 {
        print_string(cpu, "\r\n");
    }
    Ok(())
}

/// A text file as TYPE shows it: up to its end of file mark (^Z), with its
/// lines ending in CR LF even where the file has LF alone.
fn type_text(bytes: &[u8]) -> Vec<u8> {
    let end = bytes.iter().position(|&b| b == 0x1A).unwrap_or(bytes.len());
    let mut text = Vec::with_capacity(end);
    for (i, &b) in bytes[..end].iter().enumerate() {
        if b == b'\n' && (i == 0 || bytes[i - 1] != b'\r') {
            text.push(b'\r');
        }
        text.push(b);
    }
    text
}

/// MD (MKDIR) directory.
pub struct MdCommand;
impl ShellCommand for MdCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        run_line(cpu, args, |cpu, line| {
            let dir = one_name(line, &[])?;
            let made = cpu.bus.disk.create_directory(&dir);
            made.map_err(|_| "Unable to create directory".to_string())
        });
    }
}

/// RD (RMDIR) directory, which has to be empty. It takes `cmd.exe`'s /Q (no
/// question) and ignores it. /S would promise the whole tree.
pub struct RdCommand;
impl ShellCommand for RdCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        run_line(cpu, args, |cpu, line| {
            let dir = one_name(line, &["Q"])?;
            cpu.bus.disk.remove_directory(&dir).map_err(|_| {
                "Invalid path, not directory,\r\nor directory not empty".to_string()
            })
        });
    }
}

/// VOL [d:]: the label and serial number of a drive.
pub struct VolCommand;
impl ShellCommand for VolCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        let drive = match args.split_whitespace().next() {
            Some(arg) => match parse_drive_prefix(arg) {
                (Some(drive), "") => drive,
                _ => return print_string(cpu, "Invalid drive specification\r\n"),
            },
            None => cpu.bus.disk.get_current_drive(),
        };
        if !cpu.bus.disk.is_mounted(drive) {
            return print_string(cpu, "Invalid drive specification\r\n");
        }
        let letter = drive_letter(drive);
        let label = cpu.bus.disk.volume_label(drive).unwrap_or_default();
        let line = if label.is_empty() {
            format!(" Volume in drive {} has no label\r\n", letter)
        } else {
            format!(" Volume in drive {} is {}\r\n", letter, label)
        };
        print_string(cpu, &line);
        let serial = cpu.bus.disk.volume_serial(drive).unwrap_or(crate::interrupts::int21::VOLUME_SERIAL + drive as u32);
        print_string(cpu, &format!(" Volume Serial Number is {:04X}-{:04X}\r\n", serial >> 16, serial & 0xFFFF));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_fill_in_the_name() {
        assert_eq!(apply_template("REPORT.TXT", "*.BAK"), "REPORT.BAK");
        assert_eq!(apply_template("A1.DAT", "B?.DAT"), "B1.DAT");
        assert_eq!(apply_template("GAME.EXE", "*.*"), "GAME.EXE");
        assert_eq!(apply_template("GAME.EXE", "NEW"), "NEW");
        assert_eq!(apply_template("README", "*.TXT"), "README.TXT");
    }

    #[test]
    fn copy_lines_are_split_into_sources_and_a_destination() {
        let parsed = parse_copy("A.TXT+B.TXT /B C.TXT /A").unwrap();
        assert_eq!(parsed.sources, ["A.TXT", "B.TXT"]);
        assert_eq!(parsed.destination.as_deref(), Some("C.TXT"));
        assert_eq!(parsed.ascii_sources, [None, Some(false)]);
        assert_eq!(parsed.ascii_destination, Some(true));
        assert_eq!(parse_copy("A + B").unwrap().sources, ["A", "B"]);
        assert_eq!(parse_copy("*.* D:\\ /Y").unwrap().destination.as_deref(), Some("D:\\"));
        // Delimiters and switches in quotes are part of the name.
        let parsed = parse_copy(r#""A + B, C.TXT"/B;"D/E"\F.TXT"#).unwrap();
        assert_eq!(parsed.sources, ["A + B, C.TXT"]);
        assert_eq!(parsed.destination.as_deref(), Some(r"D/E\F.TXT"));
        assert!(parse_copy("A B C").is_err());
        assert!(parse_copy("").is_err());
    }

    #[test]
    fn a_slash_separates_folders_unless_it_is_a_switch() {
        let one = |line: &str| one_name(line, &["P", "Q", "F"]);
        for path in ["C:/GAME/A.TXT", "GAME/A.TXT", "GAME/P", "GAME/Q", "GAME/", "/GAME", "/A/BC"] {
            assert_eq!(one(path).as_deref(), Ok(path));
        }
        for line in ["A.TXT /Q", "/q A.TXT", "/F/Q A.TXT /P"] {
            assert_eq!(one(line).as_deref(), Ok("A.TXT"), "{line}");
        }
        assert_eq!(one("GAME /S"), Err("Invalid switch - /S".to_string()));
        assert_eq!(one("GAME /Q/S"), Err("Invalid switch - /S".to_string()));

        let copied = |line: &str| {
            parse_copy(line).map(|c| (c.sources.join("+"), c.destination.unwrap()))
        };
        let pair = |a: &str, b: &str| Ok((a.to_string(), b.to_string()));
        assert_eq!(copied("A.TXT GAME/Z.TXT"), pair("A.TXT", "GAME/Z.TXT"));
        assert_eq!(copied("C:/GAME/A.TXT X.TXT/Y"), pair("C:/GAME/A.TXT", "X.TXT"));
        assert_eq!(copied("A.TXT GAME/Z"), pair("A.TXT", "GAME/Z"));
        assert_eq!(copied("A.TXT/B+GAME/B.TXT /A/V X.TXT /Q"), pair("A.TXT+GAME/B.TXT", "X.TXT"));
        assert_eq!(copied("A.TXT GAME/SUB/B"), pair("A.TXT", "GAME/SUB/B"));
        assert_eq!(copied("GAME/B.TXT/A X.TXT"), pair("GAME/B.TXT/A", "X.TXT"));
        for switch in ["/QUIET", "/GAME/Z.TXT", "/AX", "/", "/?"] {
            let line = format!("A.TXT {switch}");
            assert_eq!(copied(&line), Err(format!("Invalid switch - {switch}")));
        }
    }

    #[test]
    fn a_letter_beyond_ascii_is_part_of_a_name() {
        // à and á in code page 437, blanks to `char::is_whitespace`.
        let found = names("VOIL\u{85}.TXT M\u{A0}S.TXT", &[]).unwrap();
        assert_eq!(found, ["VOIL\u{85}.TXT", "M\u{A0}S.TXT"]);
    }
}
