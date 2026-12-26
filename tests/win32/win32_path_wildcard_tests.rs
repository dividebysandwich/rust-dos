//! KERNEL32's calls that take a path, against what
//! `tests/win32/data/win98-path-wildcards.c` and `win98-path-more.c` there
//! logged on Windows 98 SE: names with a wildcard or a character that no
//! path takes, which ".." takes out or doesn't.
//!
//! adidas Power Soccer's setup copies its data to
//! "C:\PROGRA~1\PSYGNO~1\ADIDAS~1\\*.*\..\Data" and stopped when
//! GetFileAttributesA found nothing there (#1155).

use crate::win32_remove_directory_tests::{emit_write_and_exit, put_str, run_program_on};
use iced_x86::code_asm::*;
use rust_dos::config::WindowsVersion;
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;

const BASE: u32 = 0x40_0000;
const LOG: &str = include_str!("data/win98-path-wildcards.txt");
const MORE: &str = include_str!("data/win98-path-more.txt");
const KERNEL32: &[&str] = &[
    "CloseHandle",
    "CopyFileA",
    "CreateDirectoryA",
    "CreateDirectoryExA",
    "CreateFileA",
    "DeleteFileA",
    "ExitProcess",
    "FindClose",
    "FindCloseChangeNotification",
    "FindFirstChangeNotificationA",
    "FindFirstFileA",
    "GetCurrentDirectoryA",
    "GetFileAttributesA",
    "GetFileAttributesExA",
    "GetFullPathNameA",
    "GetLastError",
    "GetLongPathNameA",
    "GetShortPathNameA",
    "MoveFileA",
    "OpenFile",
    "RemoveDirectoryA",
    "SearchPathA",
    "SetCurrentDirectoryA",
    "SetFileAttributesA",
    "SetLastError",
    "WriteFile",
    "_lclose",
    "_lcreat",
    "_lopen",
];

/// What a call leaves: its result, the last error, the attributes of the
/// file or directory it was to change, and the path or name it gives.
const RECORD: u32 = 80;
const TEXT: u32 = 12;
const NONE: u32 = 0xFFFF_FFFF;

/// One line of the log.
struct Call {
    line: &'static str,
    /// Whether it is from the second probe.
    in_more: bool,
    /// What the probe calls the function, and the name it gave it.
    function: &'static str,
    name: &'static str,
    /// The first name of a copy or a move whose two are both the log's.
    from: Option<&'static str>,
    /// The result, and the last error if the call failed.
    worked: bool,
    error: u32,
    /// The path whose attributes the probe read afterwards, or as the
    /// call itself, and those attributes: NONE if it wasn't there.
    after: Option<(&'static str, u32)>,
    text: Option<&'static str>,
}

fn calls() -> Vec<Call> {
    let mut calls = Vec::new();
    let first = LOG.lines().map(|line| (line, false));
    let lines = first.chain(MORE.lines().map(|line| (line, true)));
    for (line, in_more) in lines.filter(|(line, _)| line.starts_with("  ")) {
        // The first name in C:\ is another one on each machine. The list
        // boxes and OpenFile's structure aren't these calls'. The probe's
        // OF_CREATE had made MISSING before the last of its lines.
        let other = [
            "BOOTLOG.TXT",
            "LB_DIR",
            "DlgDirListA",
            ", bytes ",
            "  start ",
            "empty OpenFile",
            "DIR for MISSING",
            "MISSING to : ",
        ];
        if other.iter().any(|other| line.contains(other)) {
            continue;
        }
        let (call, answer) = line.trim_start().split_once(": ").unwrap();
        let (function, name) = call.rsplit_once(' ').unwrap();
        // "copy C:\WP\DIR\F.TXT to C:\WP\DIR\N"
        let both = function.strip_suffix(" to").and_then(|f| f.split_once(' '));
        let (function, from) = match both.filter(|(_, from)| from.contains(':')) {
            Some((function, from)) => (function, Some(from)),
            None => (function, None),
        };
        let (result, rest) = answer.split_once(" error ").unwrap();
        let (error, more) = rest.split_once(", ").unwrap_or((rest, ""));
        let worked = match function {
            // OF_PARSE gives 0, or -1 for an error.
            "OpenFile parse" => result == "0",
            _ => result != "0" && result != "ffffffff",
        };
        let gives_text = function.starts_with("search in ") || matches!(
            function,
            "OpenFile" | "OpenFile parse" | "find" | "full" | "short" | "long" | "search" | "chdir"
        );
        // These have text after a failure too: the directory that is
        // still the current one, and the path OpenFile didn't write.
        let text_after_failure = matches!(function, "OpenFile" | "OpenFile parse" | "chdir");
        let attributes = |hex: &str| u32::from_str_radix(hex, 16).unwrap();
        calls.push(Call {
            line,
            in_more,
            function,
            name,
            from,
            worked,
            error: if worked { 0 } else { error.parse().unwrap() },
            after: match function {
                "attributes" => Some((name, attributes(result))),
                _ => more
                    .rsplit_once(' ')
                    .filter(|_| !gives_text)
                    .map(|(path, hex)| (path, attributes(hex))),
            },
            text: (gives_text && (worked || text_after_failure))
                .then(|| more.strip_prefix("of ").unwrap_or(more)),
        });
    }
    calls
}

#[test]
fn path_calls_match_win98se_probe() {
    let calls = calls();
    assert!(
        calls.len() > 1000,
        "{} calls read from the log",
        calls.len()
    );
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let kernel32: Vec<Imp> = KERNEL32.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("KERNEL32.DLL", &kernel32)]).concat();

    // The written count, room for a structure (OFSTRUCT, WIN32_FIND_DATAA)
    // and the records.
    const ROOM: u32 = 0x10;
    const RESULTS: u32 = 0x210;
    let mut data = vec![0u8; (RESULTS + calls.len() as u32 * RECORD) as usize];
    let data_rva = b.next_rva();
    let mut string = |s: &str| (BASE + data_rva + put_str(&mut data, s)) as i32;
    let out = string("C:\\OUT.BIN");
    let root = string("C:\\WP");
    let dir = string("C:\\WP\\DIR");
    let file = string("C:\\WP\\DIR\\F.TXT");
    let old = string("C:\\WP\\DIR\\OLD");
    let new = string("C:\\WP\\DIR\\N");
    let names: Vec<_> = calls
        .iter()
        .map(|call| {
            let after = call.after.map(|(path, _)| string(path));
            let from = call.from.map_or(0, &mut string);
            (string(call.name), from, after)
        })
        .collect();
    b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let at = |offset: u32| (BASE + data_rva + offset) as i32;
    let f = |name: &str| {
        let i = KERNEL32.iter().position(|n| *n == name).unwrap();
        dword_ptr(iat[i] as u64)
    };
    // A call with its arguments in their order.
    let call = |a: &mut CodeAssembler, name: &str, args: &[i32]| {
        for &arg in args.iter().rev() {
            a.push(arg).unwrap();
        }
        a.call(f(name)).unwrap();
    };

    let mut a = CodeAssembler::new(32).unwrap();
    let mut start = a.create_label();
    a.jmp(start).unwrap();
    // C:\WP\DIR with F.TXT and the empty OLD in it, and no N.
    let mut reset = a.create_label();
    a.set_label(&mut reset).unwrap();
    call(&mut a, "SetCurrentDirectoryA", &[root]);
    call(&mut a, "CreateDirectoryA", &[dir, 0]);
    call(&mut a, "SetFileAttributesA", &[file, 0]);
    call(&mut a, "CreateFileA", &[file, 0x4000_0000, 0, 0, 2, 0, 0]);
    a.push(eax).unwrap();
    a.call(f("CloseHandle")).unwrap();
    call(&mut a, "CreateDirectoryA", &[old, 0]);
    call(&mut a, "SetFileAttributesA", &[new, 0]);
    call(&mut a, "DeleteFileA", &[new]);
    call(&mut a, "RemoveDirectoryA", &[new]);
    call(&mut a, "SetLastError", &[0x1234]);
    a.ret().unwrap();
    a.set_label(&mut start).unwrap();

    const READ: i32 = 0x8000_0000u32 as i32;
    const WRITE: i32 = 0x4000_0000;
    let room = at(ROOM);
    for (i, (c, &(name, from, after))) in calls.iter().zip(&names).enumerate() {
        let record = RESULTS + i as u32 * RECORD;
        let text = at(record + TEXT);
        let size = (RECORD - TEXT) as i32;
        a.call(reset).unwrap();
        // The function, its arguments, and what closes its handle.
        let (function, args, close): (&str, Vec<i32>, &str) = match c.function {
            "attributes" => ("GetFileAttributesA", vec![name], ""),
            "attributes_ex" => ("GetFileAttributesExA", vec![name, 0, room], ""),
            "set_attributes" => ("SetFileAttributesA", vec![name, 1], ""),
            "mkdir" => ("CreateDirectoryA", vec![name, 0], ""),
            "mkdir_ex to" => ("CreateDirectoryExA", vec![root, name, 0], ""),
            "mkdir_ex like" => ("CreateDirectoryExA", vec![name, new, 0], ""),
            "rmdir" => ("RemoveDirectoryA", vec![name], ""),
            "open" => (
                "CreateFileA",
                vec![name, READ, 0, 0, 3, 0, 0],
                "CloseHandle",
            ),
            "create_new" => (
                "CreateFileA",
                vec![name, WRITE, 0, 0, 1, 0, 0],
                "CloseHandle",
            ),
            "create" => (
                "CreateFileA",
                vec![name, WRITE, 0, 0, 2, 0, 0],
                "CloseHandle",
            ),
            "OpenFile" => ("OpenFile", vec![name, room, 0], "_lclose"),
            // The path is at 8 in the OFSTRUCT.
            "OpenFile parse" => ("OpenFile", vec![name, room, 0x100], ""),
            "OpenFile delete" => ("OpenFile", vec![name, room, 0x200], ""),
            "_lcreat" => ("_lcreat", vec![name, 0], "_lclose"),
            "_lopen" => ("_lopen", vec![name, 0], "_lclose"),
            "watch" => {
                let close = "FindCloseChangeNotification";
                ("FindFirstChangeNotificationA", vec![name, 0, 1], close)
            }
            "delete" => ("DeleteFileA", vec![name], ""),
            "copy" => ("CopyFileA", vec![from, name, 0], ""),
            "move" => ("MoveFileA", vec![from, name], ""),
            "copy from" => ("CopyFileA", vec![name, new, 0], ""),
            "copy to" => ("CopyFileA", vec![file, name, 0], ""),
            "move from" => ("MoveFileA", vec![name, new], ""),
            "move to" => ("MoveFileA", vec![file, name], ""),
            "find" => ("FindFirstFileA", vec![name, room], "FindClose"),
            "full" => ("GetFullPathNameA", vec![name, size, text, room], ""),
            "short" => ("GetShortPathNameA", vec![name, text, size], ""),
            "long" => ("GetLongPathNameA", vec![name, text, size], ""),
            // The second probe gave it no folders to look in.
            "search" => {
                let dirs = if c.in_more { 0 } else { root };
                ("SearchPathA", vec![dirs, name, 0, size, text, room], "")
            }
            "search in C:\\WP\\DIR for" => ("SearchPathA", vec![dir, name, 0, size, text, room], ""),
            "search in C:\\WP for" => ("SearchPathA", vec![root, name, 0, size, text, room], ""),
            "chdir" => ("SetCurrentDirectoryA", vec![name], ""),
            other => panic!("{other} in the log"),
        };
        if c.function.starts_with("OpenFile") {
            // No path in the OFSTRUCT, as the probe had it.
            a.mov(byte_ptr(room + 8), 0).unwrap();
        }
        call(&mut a, function, &args);
        a.mov(ebx, eax).unwrap();
        a.mov(dword_ptr(at(record)), eax).unwrap();
        a.call(f("GetLastError")).unwrap();
        a.mov(dword_ptr(at(record + 4)), eax).unwrap();
        if !close.is_empty() {
            let mut failed = a.create_label();
            a.cmp(ebx, -1).unwrap();
            a.je(failed).unwrap();
            a.push(ebx).unwrap();
            a.call(f(close)).unwrap();
            a.set_label(&mut failed).unwrap();
            a.nop().unwrap();
        }
        let from = match c.function {
            "OpenFile" | "OpenFile parse" => Some(8),
            "find" => Some(44),
            _ => None,
        };
        if let Some(from) = from {
            a.mov(esi, room + from).unwrap();
            a.mov(edi, text).unwrap();
            a.mov(ecx, size / 4).unwrap();
            a.rep().movsd().unwrap();
        }
        if c.function == "chdir" {
            call(&mut a, "GetCurrentDirectoryA", &[size, text]);
        }
        if let Some(after) = after {
            call(&mut a, "GetFileAttributesA", &[after]);
            a.mov(dword_ptr(at(record + 8)), eax).unwrap();
        }
    }
    a.call(reset).unwrap();
    let count = calls.len() as i32 * RECORD as i32;
    emit_write_and_exit(&mut a, &f, out, at(RESULTS), at(0), count);
    let code_rva = b.next_rva();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);

    let (_cpu, drive) = run_program_on(WindowsVersion::Win98Se, "path", b.build(), |drive| {
        fs::create_dir(drive.join("WP")).unwrap();
    });
    let results = fs::read(drive.join("OUT.BIN")).unwrap();
    assert_eq!(results.len(), calls.len() * RECORD as usize);
    let mut wrong = Vec::new();
    for (call, got) in calls.iter().zip(results.chunks_exact(RECORD as usize)) {
        let word = |i: usize| u32::from_le_bytes(got[i..i + 4].try_into().unwrap());
        let failed = match call.function {
            "OpenFile parse" => word(0) != 0,
            _ => word(0) == 0 || word(0) == NONE,
        };
        let text: Vec<u8> = got[TEXT as usize..]
            .iter()
            .copied()
            .take_while(|&b| b != 0)
            .collect();
        let text = String::from_utf8_lossy(&text);
        // Windows keeps the second of two backslashes in a full path, and
        // a file in a folder of the host always has the archive bit.
        const ARCHIVE: u32 = 0x20;
        let right = failed != call.worked
            && (!failed || word(4) == call.error)
            && call
                .after
                .is_none_or(|(_, attributes)| attributes | ARCHIVE == word(8) | ARCHIVE)
            && call.text.is_none_or(|t| t.replace("\\\\", "\\") == text);
        if !right {
            wrong.push(format!(
                "{}\n    here: {:x} error {}, after {:x}, {text}",
                call.line,
                word(0),
                word(4),
                word(8)
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
