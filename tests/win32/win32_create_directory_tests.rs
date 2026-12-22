//! CreateDirectoryA and CreateDirectoryExA against the log of
//! `fixtures/probe-create-directory-ex` on Windows 98 SE.
//!
//! Blade Runner makes its folder for saved games with CreateDirectoryExA
//! the first time that the player saves.

use crate::win32_remove_directory_tests::{emit_write_and_exit, put_str, read_u32s, run_program};
use iced_x86::code_asm::*;
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::Path;

const BASE: u32 = 0x40_0000;
const LOG: &str = include_str!("../../fixtures/probe-create-directory-ex/results-win98se.txt");
const KERNEL32: &[&str] = &[
    "CreateDirectoryA",
    "CreateDirectoryExA",
    "GetFileAttributesA",
    "SetCurrentDirectoryA",
    "SetLastError",
    "GetLastError",
    "CreateFileA",
    "WriteFile",
    "CloseHandle",
    "ExitProcess",
];
/// The attributes that a host drive keeps: directory and read-only.
const KEPT: u32 = 0x11;

/// One call of the log: its names, its security argument, and what
/// Windows gave: the result, the last error, and the new directory's
/// attributes if CreateDirectoryExA made one.
struct Call {
    line: &'static str,
    template: Option<&'static str>,
    path: &'static str,
    security: i32,
    expected: [u32; 3],
}

fn calls() -> Vec<Call> {
    let mut calls = Vec::new();
    for line in LOG.lines() {
        let (names, security) = match line.split_once(": ") {
            Some(("bad security", _)) => ("ex C:\\CDX\\TH -> C:\\CDX\\N31", 1),
            Some(("plain bad security", _)) => ("plain C:\\CDX\\N40", 1),
            _ => match line.rsplit_once(": ") {
                Some((names, _)) => (names, 0),
                None => continue,
            },
        };
        let (template, path) = if let Some(names) = names.strip_prefix("ex ") {
            let (template, path) = names.split_once(" -> ").unwrap();
            (Some(template), path)
        } else if let Some(path) = names.strip_prefix("plain ") {
            (None, path)
        } else {
            continue;
        };
        let mut words = line.rsplit_once(": ").unwrap().1.split(' ');
        let made = words.next().unwrap().parse().unwrap();
        let error = words.nth(1).unwrap().parse().unwrap();
        let attributes = words
            .nth(1)
            .map_or(0, |a| u32::from_str_radix(a, 16).unwrap());
        let kept = if made == 1 { attributes & KEPT } else { 0 };
        calls.push(Call {
            line,
            template,
            path,
            security,
            expected: [made, error, kept],
        });
    }
    calls
}

/// The probe's directories and files, in the program's drive C:.
fn templates(drive: &Path) {
    let root = drive.join("CDX");
    for name in ["T/SUB", "TR", "TH", "TS", "TA", "TALL"] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    for name in ["F", "FH", "T/INSIDE.TXT"] {
        fs::write(root.join(name), b"").unwrap();
    }
    for name in ["TR", "TALL"] {
        set_read_only(&root.join(name), true);
    }
}

fn set_read_only(path: &Path, on: bool) {
    let mut permissions = fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(on);
    fs::set_permissions(path, permissions).unwrap();
}

#[test]
fn create_directory_matches_win98se_probe() {
    let calls = calls();
    assert!(calls.len() > 100, "{} calls read from the log", calls.len());
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let imports: Vec<Imp> = KERNEL32.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("KERNEL32.DLL", &imports)]).concat();

    // The written count, then three dwords for each call.
    const RESULTS: usize = 4;
    let mut data = vec![0u8; RESULTS + calls.len() * 12];
    let out = put_str(&mut data, "C:\\OUT.BIN");
    let root = put_str(&mut data, "C:\\CDX");
    let data_rva = b.next_rva();
    let mut name = |s: &str| match s {
        "NULL" => 0,
        "1" => 1,
        s => (BASE + data_rva + put_str(&mut data, s)) as i32,
    };
    let names: Vec<_> = calls
        .iter()
        .map(|call| (call.template.map(&mut name), name(call.path)))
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

    let mut a = CodeAssembler::new(32).unwrap();
    a.push(at(root)).unwrap();
    a.call(f("SetCurrentDirectoryA")).unwrap();
    for (i, (call, &(template, path))) in calls.iter().zip(&names).enumerate() {
        let result = at((RESULTS + i * 12) as u32);
        a.push(0x1234).unwrap();
        a.call(f("SetLastError")).unwrap();
        a.push(call.security).unwrap();
        a.push(path).unwrap();
        match template {
            Some(template) => {
                a.push(template).unwrap();
                a.call(f("CreateDirectoryExA")).unwrap();
            }
            None => a.call(f("CreateDirectoryA")).unwrap(),
        }
        a.mov(dword_ptr(result), eax).unwrap();
        a.call(f("GetLastError")).unwrap();
        a.mov(dword_ptr(result + 4), eax).unwrap();
        if template.is_some() && call.expected[0] == 1 {
            a.push(path).unwrap();
            a.call(f("GetFileAttributesA")).unwrap();
            a.and(eax, KEPT as i32).unwrap();
            a.mov(dword_ptr(result + 8), eax).unwrap();
        }
    }
    emit_write_and_exit(
        &mut a,
        &f,
        at(out),
        at(RESULTS as u32),
        at(0),
        calls.len() as i32 * 12,
    );
    let code_rva = b.next_rva();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);

    let (_cpu, drive) = run_program("create", b.build(), |drive| templates(drive));
    // A folder that can't be written can't be deleted by the next run.
    for name in ["TR", "TALL", "N2", "N6"] {
        set_read_only(&drive.join("CDX").join(name), false);
    }
    let results = read_u32s(drive.join("OUT.BIN"));
    let wrong: Vec<_> = calls
        .iter()
        .zip(results.as_chunks::<3>().0)
        .filter(|(call, got)| call.expected != **got)
        .map(|(call, got)| format!("{}\n    here: {got:x?}", call.line))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
