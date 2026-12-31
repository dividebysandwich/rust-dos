//! ShellExecuteA, ShellExecuteExA and FindExecutableA: a program run, or
//! a document opened with the program its type's verb names in the
//! registry (HKEY_CLASSES_ROOT\.ext names the type, the type's
//! shell\<verb>\command the command line).
//!
//! Ported from Wine's dlls/shell32/shlexec.c and classes.c:
//!
//! Copyright 1998 Marcus Meissner
//! Copyright 2002 Eric Pouech
//!
//! This library is free software; you can redistribute it and/or
//! modify it under the terms of the GNU Lesser General Public
//! License as published by the Free Software Foundation; either
//! version 2.1 of the License, or (at your option) any later version.
//!
//! This library is distributed in the hope that it will be useful,
//! but WITHOUT ANY WARRANTY; without even the implied warranty of
//! MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
//! Lesser General Public License for more details.
//!
//! Differences from Wine: environment strings in the file name are
//! expanded only with SEE_MASK_DOENVSUBST, as Windows does; the whole
//! file name is looked for before a name with spaces is split into a
//! program and its arguments; a shell link runs what it links to.
//! There are no DDE conversations with the program a type names
//! (ddeexec), no "Open With" dialog and no error message boxes: the
//! program is started with its command line alone.

use super::link;
use crate::cpu::Cpu;
use crate::win32::directories::{self, Directories};
use crate::win32::kernel32::files;
use crate::win32::registry::{self, HKEY_CLASSES_ROOT, Open};
use crate::win32::user32::string_at;

const SE_ERR_FNF: u32 = 2;
const SE_ERR_PNF: u32 = 3;
const SE_ERR_NOASSOC: u32 = 31;
const ERROR_BAD_FORMAT: u32 = 11;
const ERROR_NO_ASSOCIATION: u32 = 1155;
const SE_ERR_ACCESSDENIED: u32 = 5;

/// Failures of `execute` that ShellExecuteExA and ShellExecuteA report by
/// different codes (`ex_code`, `plain_code`), under numbers that neither
/// reports: the extension's type has no key, and the program of the
/// type's command isn't there.
const NO_TYPE_KEY: u32 = 6;
const NO_PROGRAM: u32 = 7;

/// What ShellExecuteA returns once the program started. Windows 95
/// returns the program's instance handle; tests written on NT want 33,
/// and programs only compare it with 32.
const STARTED: u32 = 33;

const SEE_MASK_CLASSNAME: u32 = 0x1;
const SEE_MASK_CLASSALL: u32 = 0x3;
const SEE_MASK_IDLIST: u32 = 0x4;
const SEE_MASK_NOCLOSEPROCESS: u32 = 0x40;
const SEE_MASK_DOENVSUBST: u32 = 0x200;
const SEE_MASK_NO_CONSOLE: u32 = 0x8000;
/// Not one of Windows': the request is START.EXE's (`start`).
const FROM_START: u32 = 0x8000_0000;

/// The extensions of files that are programs, as win.ini's
/// [windows] programs= lists them.
const PROGRAMS: [&str; 4] = ["exe", "com", "bat", "pif"];

/// What a ShellExecuteExA call asks for.
#[derive(Default)]
struct Request {
    mask: u32,
    verb: Option<String>,
    file: String,
    parameters: String,
    directory: String,
    show: u32,
    class: Option<String>,
    id_list: u32,
}

/// The default value of the key `path` under HKEY_CLASSES_ROOT.
fn class_value(cpu: &mut Cpu, path: &str) -> Option<String> {
    registry::string_value(cpu, HKEY_CLASSES_ROOT, path, "")
}

fn class_key_exists(cpu: &mut Cpu, path: &str) -> bool {
    registry::key_exists(cpu, HKEY_CLASSES_ROOT, path)
}

/// The first subkey of the key `path` under HKEY_CLASSES_ROOT.
fn first_subkey(cpu: &mut Cpu, path: &str) -> Option<String> {
    let registry = registry::get(cpu);
    let Open::Key(root) = registry.open(HKEY_CLASSES_ROOT, 0) else {
        return None;
    };
    let key = registry.find(root, path)?;
    let child = *registry.key(key).children.first()?;
    Some(registry.key(child).name.clone())
}

/// The verb to use for the type `class`: `verb` if given, else the
/// default its shell key names, else "open", else its first verb
/// (Wine's HCR_GetDefaultVerbW).
fn default_verb(cpu: &mut Cpu, class: &str, verb: Option<&str>) -> Option<String> {
    if let Some(verb) = verb {
        return Some(verb.to_string());
    }
    let shell = format!("{}\\shell", class);
    if let Some(named) = class_value(cpu, &shell).filter(|v| !v.is_empty())
        && class_key_exists(cpu, &format!("{}\\{}\\command", shell, named))
    {
        return Some(named);
    }
    if class_key_exists(cpu, &format!("{}\\open\\command", shell)) {
        return Some("open".to_string());
    }
    first_subkey(cpu, &shell)
}

/// The command line the type `class` has for `verb`.
fn class_command(cpu: &mut Cpu, class: &str, verb: Option<&str>) -> Option<String> {
    let verb = default_verb(cpu, class, verb)?;
    class_value(cpu, &format!("{}\\shell\\{}\\command", class, verb))
}

/// The first argument in `args` and the text after it. Arguments are
/// separated by spaces alone; one that starts with a quote runs to the
/// closing quote, and two quotes inside it stand for one.
fn next_token(args: &str) -> (String, &str) {
    let args = args.trim_start_matches(' ');
    let mut token = String::new();
    if let Some(quoted) = args.strip_prefix('"') {
        let mut chars = quoted.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            if c != '"' {
                token.push(c);
            } else if chars.peek().is_some_and(|&(_, n)| n == '"') {
                token.push('"');
                chars.next();
            } else {
                return (token, &quoted[at + 1..]);
            }
        }
        return (token, "");
    }
    let end = args.find(' ').unwrap_or(args.len());
    token.push_str(&args[..end]);
    (token, &args[end..])
}

/// The command line `format` with its escapes replaced, as Windows
/// does: %1 and %L the file, %2 to %9 the arguments one by one, %* all
/// of them as given, %~N the text after argument N-1, %I the item id
/// list, %NAME% an environment variable. Also whether the file went in.
fn argify(
    cpu: &mut Cpu,
    format: &str,
    file: &str,
    id_list: u32,
    args: Option<&str>,
) -> (String, bool) {
    let mut out = String::new();
    let mut found_file = false;
    let mut done = false;
    let chars: Vec<char> = format.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '%' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        i += 1;
        let c = chars.get(i).copied().unwrap_or('\0');
        match c {
            '\0' | '%' => out.push('%'),
            '*' => out.push_str(args.unwrap_or("")),
            '2'..='9' => {
                let mut rest = args.unwrap_or("");
                let mut token = String::new();
                for _ in 0..(c as u32 - '1' as u32) {
                    (token, rest) = next_token(rest);
                }
                out.push_str(&token);
            }
            '~' if chars.get(i + 1).is_some_and(|d| ('2'..='9').contains(d)) => {
                i += 1;
                let mut rest = args.unwrap_or("");
                for _ in 0..(chars[i] as u32 - '2' as u32) {
                    rest = next_token(rest).1;
                }
                out.push_str(rest);
            }
            '1' | '0' => {
                if !done || c == '1' {
                    let path = files::search(cpu, None, file).unwrap_or(file.to_string());
                    out.push_str(&path);
                }
                found_file = true;
            }
            'l' | 'L' => {
                out.push_str(file);
                found_file = true;
            }
            'i' | 'I' => {
                if id_list != 0 {
                    out.push_str(&format!(":{}", id_list));
                }
                found_file = true;
            }
            _ => {
                let rest: String = chars[i..].iter().collect();
                if let Some(end) = rest.find('%') {
                    let name = &rest[..end];
                    let value = files::expand(cpu, &format!("%{}%", name));
                    if value == format!("%{}%", name) {
                        out.push_str(name);
                    } else {
                        out.push_str(&value);
                    }
                    i += end;
                }
                done = true;
            }
        }
        if i < chars.len() {
            i += 1;
        }
    }
    (out, found_file)
}

/// The file `name` in `directory`, or the current one if it is empty, and
/// then in the system and Windows directories and on PATH, ".exe" added if
/// it has no extension. The running program's directory isn't looked in:
/// a "setup.exe" that goes to another folder and opens "setup.exe" gets
/// the one there (fixtures/probe-application-name, on Windows 98 SE).
fn search(cpu: &mut Cpu, directory: &str, name: &str) -> Option<String> {
    let file = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let candidates = if file.contains('.') {
        vec![name.to_string()]
    } else {
        vec![name.to_string(), format!("{}.exe", name)]
    };
    for candidate in candidates {
        if let Some(found) = files::search_from(cpu, directory, &candidate) {
            // The file system drops dots at the end of a name.
            let file = found.rsplit(['\\', '/']).next().unwrap_or(&found);
            if file.trim_end_matches('.').is_empty() {
                return Some(found);
            }
            return Some(found.trim_end_matches('.').to_string());
        }
    }
    None
}

fn extension(path: &str) -> Option<&str> {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    file.rsplit_once('.')
        .map(|(_, e)| e)
        .filter(|e| !e.is_empty())
}

pub fn is_program(path: &str) -> bool {
    extension(path).is_some_and(|e| PROGRAMS.iter().any(|p| e.eq_ignore_ascii_case(p)))
}

fn is_directory(cpu: &mut Cpu, path: &str) -> bool {
    files::attributes(cpu, path).is_ok_and(|a| a & 0x10 != 0)
}

/// What FindExecutable finds for the file `path`, found already: the
/// command line its type has for `verb`, escapes replaced, or the
/// SE_ERR_ code.
fn find_command(
    cpu: &mut Cpu,
    path: &str,
    verb: Option<&str>,
    id_list: u32,
    args: Option<&str>,
) -> Result<String, u32> {
    let class = if is_directory(cpu, path) {
        "Folder".to_string()
    } else {
        let ext = extension(path).ok_or(SE_ERR_NOASSOC)?;
        if PROGRAMS.iter().any(|p| ext.eq_ignore_ascii_case(p)) {
            return Ok(path.to_string());
        }
        class_value(cpu, &format!(".{}", ext))
            .filter(|c| !c.is_empty())
            .ok_or(SE_ERR_NOASSOC)?
    };
    if class != "Folder" && !class_key_exists(cpu, &class) {
        // A type that Windows has and this registry doesn't: nothing here
        // opens it.
        if registry::windows_has_type(&class) {
            return Err(SE_ERR_NOASSOC);
        }
        return Err(NO_TYPE_KEY);
    }
    let command = class_command(cpu, &class, verb).ok_or(SE_ERR_NOASSOC)?;
    Ok(argify(cpu, &command, path, id_list, args).0)
}

/// Run the command line `line` in `directory`, if that is one: the
/// process's handle, or the SE_ERR_ code. The caller's current drive
/// and its directories on every drive are as they were afterwards.
///
/// A console program or a DOS program gets a console of its own, unless
/// `mask` has SEE_MASK_NO_CONSOLE (cases k10 and k17 of
/// fixtures/probe-dos-starts-windows, on Windows 98 SE).
fn run(cpu: &mut Cpu, line: &str, directory: &str, show: u32, mask: u32) -> Result<u32, u32> {
    let before = Directories::now(cpu);
    // With a directory that isn't there the program starts in the root of
    // its drive, and with a drive that isn't there not at all
    // (fixtures/probe-application-name, lines.c).
    let mut directory = directory.to_string();
    if !directory.is_empty() && !is_directory(cpu, &directory) {
        directory = files::full_path(cpu, &directory);
        directory.truncate(3);
        if !is_directory(cpu, &directory) {
            return Err(SE_ERR_ACCESSDENIED);
        }
    }
    let moved = !directory.is_empty() && files::change_directory(cpu, &directory).is_ok();
    cpu.bus
        .log_string(&format!("[W32] ShellExecute runs {}", line));
    let how = files::Start {
        show,
        apart: mask & SEE_MASK_NO_CONSOLE == 0,
        from_start: mask & FROM_START != 0,
    };
    let started = files::run(cpu, line, how);
    if moved {
        directories::put_back(cpu, before);
    }
    started.map_err(|code| match code {
        2 => SE_ERR_FNF,
        3 => SE_ERR_PNF,
        _ => ERROR_BAD_FORMAT,
    })
}

/// The program and arguments a shell link at `path` runs: its target,
/// its arguments and then `parameters`, and its working directory.
fn link_target(cpu: &mut Cpu, path: &str) -> Option<link::LinkData> {
    let (data, _, _) = crate::win32::kernel32::read_path(cpu, path).ok()?;
    link::parse(&data, crate::win32::nls::ansi(cpu))
}

/// Carry out `request`: SE_ERR_ code or STARTED, and the process's
/// handle when one was started.
fn execute(cpu: &mut Cpu, mut request: Request) -> (u32, Option<u32>) {
    let mut singular = false;
    while request.file.starts_with('"') {
        let inner = &request.file[1..];
        request.file = inner.strip_suffix('"').unwrap_or(inner).to_string();
        singular = true;
    }
    if request.mask & SEE_MASK_IDLIST != 0
        && request.id_list != 0
        && let Some(path) = super::il::path_of(cpu, request.id_list)
    {
        request.file = path;
        singular = true;
    }
    if request.mask & SEE_MASK_CLASSALL == SEE_MASK_CLASSNAME
        && let Some(class) = request.class.clone()
    {
        let Some(command) = class_command(cpu, &class, request.verb.as_deref()) else {
            return (SE_ERR_NOASSOC, None);
        };
        let file = request.file.clone();
        let (mut line, found) = argify(cpu, &command, &file, request.id_list, None);
        if !found && !file.is_empty() {
            line = format!("{} \"{}\"", line, file);
        }
        return finish(cpu, &line, &request);
    }
    if request.mask & SEE_MASK_DOENVSUBST != 0 {
        request.file = files::expand(cpu, &request.file);
        request.parameters = files::expand(cpu, &request.parameters);
        request.directory = files::expand(cpu, &request.directory);
    }
    let directory = request.directory.clone();
    let mut found = search(cpu, &directory, &request.file);
    if found.is_none() && request.parameters.is_empty() && !singular {
        // A name with spaces may be a program and its arguments.
        let file = request.file.clone();
        for (at, _) in file.match_indices(' ') {
            if let Some(path) = search(cpu, &directory, &file[..at]) {
                request.parameters = file[at + 1..].trim_start().to_string();
                request.file = file[..at].to_string();
                found = Some(path);
                break;
            }
        }
    }
    let Some(path) = found else {
        if is_directory(cpu, &request.file) {
            return open_folder(cpu, &request.file.clone(), &request);
        }
        if let Some((scheme, _)) = request.file.split_once(':')
            && scheme.len() > 1
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        {
            return url(cpu, scheme, &request);
        }
        if request.file.len() > 4 && request.file[..4].eq_ignore_ascii_case("www.") {
            let scheme = "http";
            request.file = format!("http://{}", request.file);
            return url(cpu, scheme, &request);
        }
        return (SE_ERR_FNF, None);
    };
    if is_directory(cpu, &path) {
        return open_folder(cpu, &path, &request);
    }
    let verb = request.verb.clone();
    let opens = verb
        .as_deref()
        .is_none_or(|v| v.eq_ignore_ascii_case("open"));
    if is_program(&path) && opens {
        // A Windows program gets the blank without parameters too, and a
        // DOS program an empty command tail (fixtures/probe-application-name,
        // on Windows 98 SE).
        let dos = request.parameters.is_empty()
            && cpu
                .peek_program_file(&path)
                .is_some_and(|file| crate::win32::dosvm::is_program(&path, &file));
        let blank = if dos { "" } else { " " };
        let line = format!("\"{}\"{}{}", path, blank, request.parameters);
        return finish(cpu, &line, &request);
    }
    if extension(&path).is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        && opens
        && let Some(data) = link_target(cpu, &path)
    {
        let parameters = match (data.arguments.as_str(), request.parameters.as_str()) {
            (a, "") => a.to_string(),
            ("", p) => p.to_string(),
            (a, p) => format!("{} {}", a, p),
        };
        let inner = Request {
            mask: request.mask & (SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NO_CONSOLE),
            verb: None,
            file: format!("\"{}\"", data.path),
            parameters,
            directory: if data.directory.is_empty() {
                request.directory.clone()
            } else {
                data.directory.clone()
            },
            show: request.show,
            ..Request::default()
        };
        return execute(cpu, inner);
    }
    let parameters = request.parameters.clone();
    let line = match find_command(
        cpu,
        &path,
        verb.as_deref(),
        request.id_list,
        Some(&parameters),
    ) {
        Ok(line) => line,
        Err(code) => return (code, None),
    };
    match finish(cpu, &line, &request) {
        (SE_ERR_FNF, process) => (NO_PROGRAM, process),
        result => result,
    }
}

/// ShellExecuteExA's hInstApp for the result `code` of `execute`, as
/// Windows 98 SE and 95 give it (fixtures/probe-shell-execute-errors).
/// Without SEE_MASK_NOCLOSEPROCESS in `mask`, a file whose type has no
/// key, whose program is missing, or whose program (or itself) is no
/// program gives 5. With it the codes are ShellExecuteA's. A bad program
/// of a class given by name, a URL scheme or a shortcut wasn't probed and
/// is taken to do the same (#4427).
fn ex_code(mask: u32, code: u32) -> u32 {
    match code {
        NO_TYPE_KEY | NO_PROGRAM | ERROR_BAD_FORMAT if mask & SEE_MASK_NOCLOSEPROCESS == 0 => {
            SE_ERR_ACCESSDENIED
        }
        code => plain_code(code),
    }
}

/// What ShellExecuteA returns for the result `code` of `execute`, from the
/// same probe. For a missing program Windows asks where it is and returns
/// 1 once that is cancelled; nothing asks here, and 2 says what is wrong.
fn plain_code(code: u32) -> u32 {
    match code {
        NO_TYPE_KEY => SE_ERR_NOASSOC,
        NO_PROGRAM => SE_ERR_FNF,
        code => code,
    }
}

/// Set the last error that goes with the failure `code`: the code itself,
/// but ERROR_NO_ASSOCIATION for a type that nothing opens (the same
/// probe).
fn set_failure(cpu: &mut Cpu, code: u32) {
    let error = match code {
        SE_ERR_NOASSOC => ERROR_NO_ASSOCIATION,
        code => code,
    };
    crate::win32::user32::set_error(cpu, error);
}

/// A folder opened as Explorer opens it: by the Folder type's command,
/// or else with a window of its own (as Explorer is part of this
/// Windows, nothing is started).
fn open_folder(cpu: &mut Cpu, path: &str, request: &Request) -> (u32, Option<u32>) {
    match find_command(cpu, path, request.verb.as_deref(), request.id_list, None) {
        Ok(line) => finish(cpu, &line, request),
        Err(_) => (STARTED, None),
    }
}

/// The common schemes that a fresh Windows 98 SE opens, with Internet
/// Explorer and the programs that come with it, which aren't here (the
/// same probe).
const WINDOWS_SCHEMES: [&str; 14] = [
    "http", "https", "ftp", "file", "gopher", "mailto", "news", "nntp", "snews", "telnet",
    "rlogin", "mms", "ldap", "callto",
];

/// A URL opened by the command of its scheme's key. One whose scheme has
/// no key gives 5, as on Windows 98 SE, unless Windows would have opened
/// it.
fn url(cpu: &mut Cpu, scheme: &str, request: &Request) -> (u32, Option<u32>) {
    let Some(command) = class_command(cpu, scheme, request.verb.as_deref()) else {
        let known = WINDOWS_SCHEMES
            .iter()
            .any(|s| scheme.eq_ignore_ascii_case(s));
        let code = match known || class_key_exists(cpu, scheme) {
            true => SE_ERR_NOASSOC,
            false => SE_ERR_ACCESSDENIED,
        };
        return (code, None);
    };
    let file = request.file.clone();
    let parameters = request.parameters.clone();
    let (line, _) = argify(cpu, &command, &file, 0, Some(&parameters));
    finish(cpu, &line, request)
}

fn finish(cpu: &mut Cpu, line: &str, request: &Request) -> (u32, Option<u32>) {
    match run(cpu, line, &request.directory, request.show, request.mask) {
        Ok(process) if request.mask & SEE_MASK_NOCLOSEPROCESS != 0 => (STARTED, Some(process)),
        Ok(process) => {
            files::close(cpu, process);
            (STARTED, None)
        }
        Err(code) => (code, None),
    }
}

fn optional_string(cpu: &mut Cpu, at: u32) -> Option<Option<String>> {
    match at {
        0 => Some(None),
        at => Some(Some(string_at(cpu, at)?)),
    }
}

/// Open a shortcut with the shell's usual argument and directory rules.
pub(super) fn open_shortcut(cpu: &mut Cpu, file: String) {
    let request = Request {
        file,
        show: 1,
        ..Request::default()
    };
    execute(cpu, request);
}

/// What START.EXE does with its command line (start.rs): the process's
/// handle, for a program that was started and has one, or the error.
pub(in crate::win32) fn start(
    cpu: &mut Cpu,
    file: &str,
    parameters: &str,
    show: u32,
) -> Result<Option<u32>, u32> {
    let request = Request {
        mask: SEE_MASK_NOCLOSEPROCESS | FROM_START,
        file: file.to_string(),
        parameters: parameters.to_string(),
        show,
        ..Request::default()
    };
    match execute(cpu, request) {
        (code, _) if code <= 32 => Err(plain_code(code)),
        (_, process) => Ok(process),
    }
}

/// ShellExecuteA(window, verb, file, parameters, directory, show).
pub fn shell_execute(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [_, verb, file, parameters, directory, show] = args[..] else {
        return Some(0);
    };
    let request = Request {
        verb: optional_string(cpu, verb)?.filter(|v| !v.is_empty()),
        file: optional_string(cpu, file)?.unwrap_or_default(),
        parameters: optional_string(cpu, parameters)?.unwrap_or_default(),
        directory: optional_string(cpu, directory)?.unwrap_or_default(),
        show,
        ..Request::default()
    };
    let code = plain_code(execute(cpu, request).0);
    if code <= 32 {
        set_failure(cpu, code);
    }
    Some(code)
}

/// SHELLEXECUTEINFOA's size and the fields read and written.
const INFO_SIZE: u32 = 60;

/// ShellExecuteExA(info): TRUE once started, with hInstApp 33 and, for
/// SEE_MASK_NOCLOSEPROCESS, hProcess the process's handle; else FALSE
/// with hInstApp the SE_ERR_ code.
pub fn shell_execute_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 || !cpu.bus.guest_probe(at, INFO_SIZE as usize, true) {
        return Some(0);
    }
    let field = |cpu: &mut Cpu, offset: u32| cpu.bus.guest_read_32(at + offset);
    if field(cpu, 0) != INFO_SIZE {
        crate::win32::user32::set_error(cpu, 87);
        return Some(0);
    }
    let mask = field(cpu, 4);
    let (verb, file, parameters, directory) = (
        field(cpu, 12),
        field(cpu, 16),
        field(cpu, 20),
        field(cpu, 24),
    );
    let (show, id_list, class) = (field(cpu, 28), field(cpu, 36), field(cpu, 40));
    let request = Request {
        mask,
        verb: optional_string(cpu, verb)?.filter(|v| !v.is_empty()),
        file: optional_string(cpu, file)?.unwrap_or_default(),
        parameters: optional_string(cpu, parameters)?.unwrap_or_default(),
        directory: optional_string(cpu, directory)?.unwrap_or_default(),
        show,
        class: if mask & SEE_MASK_CLASSALL == SEE_MASK_CLASSNAME {
            optional_string(cpu, class)?
        } else {
            None
        },
        id_list,
    };
    cpu.bus.guest_write_32(at + 56, 0);
    let (code, process) = execute(cpu, request);
    let code = ex_code(mask, code);
    cpu.bus.guest_write_32(at + 32, code);
    if let Some(process) = process {
        cpu.bus.guest_write_32(at + 56, process);
    }
    if code <= 32 {
        set_failure(cpu, code);
    }
    Some((code > 32) as u32)
}

/// FindExecutableA(file, directory, result): the program that opens the
/// file into `result` (MAX_PATH bytes), and 33; or an SE_ERR_ code.
pub fn find_executable(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [file, directory, result] = args[..] else {
        return Some(0);
    };
    if result != 0 {
        if !cpu.bus.guest_probe(result, 1, true) {
            return None;
        }
        cpu.bus.guest_write_8(result, 0);
    }
    let Some(file) = optional_string(cpu, file)? else {
        return Some(SE_ERR_FNF);
    };
    let directory = optional_string(cpu, directory)?.unwrap_or_default();
    let Some(path) = search(cpu, &directory, &file).or_else(|| {
        // A folder is opened with the Folder type's command.
        let name = match directory.as_str() {
            "" => file.clone(),
            d => format!("{}\\{}", d.trim_end_matches('\\'), file),
        };
        let path = files::full_path(cpu, &name);
        is_directory(cpu, &path).then_some(path)
    }) else {
        return Some(SE_ERR_FNF);
    };
    let line = match find_command(cpu, &path, None, 0, None) {
        Ok(line) => line,
        Err(code) => return Some(plain_code(code)),
    };
    // The program alone, as CreateProcessA finds it in the line; one that
    // isn't there is what is in the quotes, or before the first space.
    let program = match crate::win32::kernel32::program_in_line(cpu, &line) {
        Some(found) => found.name.to_string(),
        None => match line.strip_prefix('"') {
            Some(rest) => rest.split('"').next().unwrap_or(rest).to_string(),
            None => line.split(' ').next().unwrap_or(&line).to_string(),
        },
    };
    if result != 0 {
        let mut bytes = crate::dosstr::to_bytes(&program);
        bytes.truncate(259);
        bytes.push(0);
        if !cpu.bus.guest_probe(result, bytes.len(), true) {
            return None;
        }
        cpu.bus.guest_write_bytes(result, &bytes);
    }
    Some(STARTED)
}

/// The arguments in the Unicode command line `line`, as the C runtime
/// splits one (Wine's CommandLineToArgvW): spaces and tabs outside
/// quotes separate them, quotes are dropped, and backslashes are
/// literal but before a quote, where each two stand for one and an odd
/// one makes the quote literal.
fn split_command_line(line: &[u16]) -> Vec<Vec<u16>> {
    const QUOTE: u16 = b'"' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    let blank = |c: u16| c == b' ' as u16 || c == b'\t' as u16;
    let mut args = Vec::new();
    let mut arg = Vec::new();
    let mut started = false;
    let mut in_quotes = false;
    let mut backslashes = 0;
    let mut i = 0;
    while i < line.len() {
        let c = line[i];
        if blank(c) && !in_quotes {
            args.push(std::mem::take(&mut arg));
            while i < line.len() && blank(line[i]) {
                i += 1;
            }
            started = false;
            backslashes = 0;
            continue;
        }
        started = true;
        if c == BACKSLASH {
            arg.push(c);
            backslashes += 1;
        } else if c == QUOTE {
            arg.truncate(arg.len() - backslashes / 2);
            if backslashes % 2 == 0 {
                in_quotes = !in_quotes;
            } else {
                arg.pop();
                arg.push(QUOTE);
            }
            backslashes = 0;
        } else {
            arg.push(c);
            backslashes = 0;
        }
        i += 1;
    }
    if started {
        args.push(arg);
    }
    args
}

/// CommandLineToArgvW(line, count): the arguments of `line` in one
/// LocalAlloc block, their pointers first, and their number in `count`.
/// An empty line gives the program's path. Programs built for NT, as
/// Wine's tests are, import it.
pub fn command_line_to_argv(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[line, count] = args else {
        return Some(0);
    };
    if line == 0 {
        return Some(0);
    }
    let mut units = Vec::new();
    loop {
        let p = line.wrapping_add(2 * units.len() as u32);
        if units.len() > 0x8000 || !cpu.bus.guest_probe(p, 2, false) {
            return None;
        }
        match cpu.bus.guest_read_16(p) {
            0 => break,
            c => units.push(c),
        }
    }
    let list = if units.is_empty() {
        let Some(path) = crate::win32::kernel32::program_path(cpu) else {
            return Some(0);
        };
        let bytes = crate::dosstr::to_bytes(&path);
        vec![crate::win32::kernel32::ansi_to_wide(cpu, &bytes)]
    } else {
        split_command_line(&units)
    };
    let strings: usize = list.iter().map(|a| 2 * (a.len() + 1)).sum();
    let size = (4 * list.len() + strings) as u32;
    let block = crate::win32::kernel32::global_alloc(cpu, 0, size);
    if block == 0 {
        return Some(0);
    }
    let mut at = block + 4 * list.len() as u32;
    for (n, arg) in list.iter().enumerate() {
        cpu.bus.guest_write_32(block + 4 * n as u32, at);
        for &unit in arg.iter().chain(std::iter::once(&0)) {
            cpu.bus.guest_write_16(at, unit);
            at += 2;
        }
    }
    if count != 0 {
        if !cpu.bus.guest_probe(count, 4, true) {
            return None;
        }
        cpu.bus.guest_write_32(count, list.len() as u32);
    }
    Some(block)
}

#[cfg(test)]
mod tests {
    use super::extension;

    #[test]
    fn extensions_come_from_the_file_name() {
        assert_eq!(extension("C:\\A.B\\file"), None);
        assert_eq!(extension("C:\\A\\file.txt"), Some("txt"));
        assert_eq!(extension("C:\\A\\file."), None);
    }

    #[test]
    fn command_lines_split_as_the_c_runtime_splits_them() {
        let split = |line: &str| -> Vec<String> {
            let units: Vec<u16> = line.encode_utf16().collect();
            super::split_command_line(&units)
                .iter()
                .map(|a| String::from_utf16_lossy(a))
                .collect()
        };
        assert_eq!(split("one two"), ["one", "two"]);
        assert_eq!(split(" one"), ["", "one"]);
        assert_eq!(split(r#"a="b c" d"#), ["a=b c", "d"]);
        assert_eq!(split(r#"\"a\\" b"#), [r#""a\ b"#]);
    }

    #[test]
    fn arguments_are_split_at_spaces_alone() {
        assert_eq!(super::next_token("a\tb c"), ("a\tb".to_string(), " c"));
        assert_eq!(
            super::next_token(r#""a:""s t""" x"#),
            (r#"a:"s t""#.to_string(), " x")
        );
        assert_eq!(super::next_token(r#""a:\"s"#), (r#"a:\"#.to_string(), "s"));
    }
}
