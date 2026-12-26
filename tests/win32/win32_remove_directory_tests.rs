//! RemoveDirectoryA and MSVCRT _rmdir against the Windows 98 SE probe in
//! `tests/win32/data/win98-remove-directory.c` and `.txt`.
//!
//! InstallShield 6 (Skipper & Skito: 1,2,3, #4240) leaves its process's
//! current directory inside its extracted temp folder and later calls
//! RemoveDirectoryA on it. Windows 98 SE returns ERROR_CURRENT_DIRECTORY
//! (16), which IKernel.exe treats as a benign in-use error, whereas
//! ERROR_ACCESS_DENIED (5) pops up a fatal 0x80070005 dialog.

use crate::cdimage;
use iced_x86::code_asm::*;
use rust_dos::config::WindowsVersion;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::disk::MountOptions;
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;
const SENTINEL: u32 = 0x1234_5678;

const ERROR_PATH_NOT_FOUND: u32 = 3;
const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_CURRENT_DIRECTORY: u32 = 16;
const ERROR_BAD_NETPATH: u32 = 53;
const ERROR_BAD_PATHNAME: u32 = 161;

const ENOENT: u32 = 2;
const EACCES: u32 = 13;

const KERNEL32: &[&str] = &[
    "CreateDirectoryA",
    "SetCurrentDirectoryA",
    "RemoveDirectoryA",
    "GetShortPathNameA",
    "SetLastError",
    "GetLastError",
    "CreateFileA",
    "WriteFile",
    "CloseHandle",
    "ExitProcess",
];

const MSVCRT: &[&str] = &["_rmdir", "_errno", "__doserrno"];

/// Put a NUL-terminated byte string into `data` at the next aligned offset
/// and return its offset.
fn put_bytes(data: &mut Vec<u8>, bytes: &[u8]) -> u32 {
    let at = data.len() as u32;
    data.extend_from_slice(bytes);
    data.push(0);
    while !data.len().is_multiple_of(4) {
        data.push(0);
    }
    at
}

/// Put a NUL-terminated ASCII string into `data` at the next aligned offset
/// and return its offset.
pub(crate) fn put_str(data: &mut Vec<u8>, s: &str) -> u32 {
    put_bytes(data, s.as_bytes())
}

pub(crate) fn run_program(
    name: &str,
    exe: Vec<u8>,
    setup: impl FnOnce(&PathBuf),
) -> (Box<Cpu>, PathBuf) {
    run_program_on(WindowsVersion::default(), name, exe, setup)
}

/// `run_program` on that version of Windows.
pub(crate) fn run_program_on(
    version: WindowsVersion,
    name: &str,
    exe: Vec<u8>,
    setup: impl FnOnce(&PathBuf),
) -> (Box<Cpu>, PathBuf) {
    let base = PathBuf::from(format!("target/test_win32_rmdir_{name}"));
    let cd = PathBuf::from(format!("target/test_win32_rmdir_{name}_cd"));
    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cd);
    fs::create_dir_all(&base).unwrap();
    fs::create_dir_all(&cd).unwrap();
    let image = cdimage::iso("TESTCD", &[cdimage::file("HELLO.TXT", b"hello")]);
    fs::write(cd.join("DISC.BIN"), cdimage::mode1_2352(&image)).unwrap();
    let cue = cd.join("DISC.CUE");
    fs::write(
        &cue,
        "FILE \"DISC.BIN\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
    )
    .unwrap();
    fs::write(base.join("T.EXE"), exe).unwrap();
    setup(&base);
    let mut cpu = Cpu::new(base.clone());
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.version = version;
    cpu.host_console = Some(HostConsole::default());
    cpu.bus
        .mount_drive(3, &cue, MountOptions::default(), false)
        .unwrap();
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..300 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            crate::assert_ended_by_itself(&cpu);
            return (cpu, base);
        }
    }
    panic!("T.EXE ({name}) didn't end");
}

pub(crate) fn read_u32s(path: PathBuf) -> Vec<u32> {
    let bytes = fs::read(path).expect("OUT.BIN written");
    let (chunks, rem) = bytes.as_chunks::<4>();
    assert!(rem.is_empty());
    chunks.iter().map(|c| u32::from_le_bytes(*c)).collect()
}

/// Write `count` dwords from `results_at` to `OUT.BIN` and exit with 0.
pub(crate) fn emit_write_and_exit(
    a: &mut CodeAssembler,
    f_k32: &impl Fn(&str) -> AsmMemoryOperand,
    out_name: i32,
    results_at: i32,
    written_at: i32,
    byte_count: i32,
) {
    // CreateFileA(out_name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, 0)
    a.push(0).unwrap();
    a.push(0x80).unwrap();
    a.push(2).unwrap();
    a.push(0).unwrap();
    a.push(0).unwrap();
    a.push(0x4000_0000).unwrap();
    a.push(out_name).unwrap();
    a.call(f_k32("CreateFileA")).unwrap();
    a.mov(esi, eax).unwrap();
    // WriteFile(esi, results_at, byte_count, written_at, NULL)
    a.push(0).unwrap();
    a.push(written_at).unwrap();
    a.push(byte_count).unwrap();
    a.push(results_at).unwrap();
    a.push(esi).unwrap();
    a.call(f_k32("WriteFile")).unwrap();
    a.push(esi).unwrap();
    a.call(f_k32("CloseHandle")).unwrap();
    a.push(0).unwrap();
    a.call(f_k32("ExitProcess")).unwrap();
    a.int3().unwrap();
}

#[test]
fn remove_directory_matches_win98se_probe() {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let k32_imps: Vec<Imp> = KERNEL32.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("KERNEL32.DLL", &k32_imps)]).concat();

    // Scratch slots at the start of .data:
    //   0x000: written dword
    //   0x010: short1 buffer (260 bytes)
    //   0x120: short2 buffer (260 bytes)
    //   0x230: short3 buffer (260 bytes)
    //   0x340: results array (31 cases * 2 dwords = 248 bytes)
    let mut data = vec![0u8; 0x460];
    let s_out = put_str(&mut data, "C:\\OUT.BIN");
    let s_root = put_str(&mut data, "C:\\RMDIRTST");
    let s_c_root = put_str(&mut data, "C:\\");
    let s_d_root = put_str(&mut data, "D:\\");
    let s_sub1 = put_str(&mut data, "C:\\RMDIRTST\\SubOne");
    let s_sub1_lo = put_str(&mut data, "c:\\rmdirtst\\subone");
    let s_sub1_dot = put_str(&mut data, "C:\\RMDIRTST\\SubOne.");
    let s_sub1_sp_dot = put_str(&mut data, "C:\\RMDIRTST\\SubOne\\. ");
    let s_dot_sp = put_str(&mut data, ". ");
    let s_acc_up = put_bytes(&mut data, b"C:\\RMDIRTST\\\xdcbung");
    let s_acc_lo = put_bytes(&mut data, b"C:\\RMDIRTST\\\xfcbung");
    let s_c_dotdot = put_str(&mut data, "C:..");
    let s_unc = put_str(&mut data, "\\\\server\\share");
    let s_guid = put_str(
        &mut data,
        "C:\\RMDIRTST\\{55dcf5d5-5e4b-11d5-b6fd-0090271a6b38}",
    );
    let s_guid_slash = put_str(
        &mut data,
        "C:\\RMDIRTST\\{55dcf5d5-5e4b-11d5-b6fd-0090271a6b38}\\",
    );
    let s_long1 = put_str(&mut data, "C:\\RMDIRTST\\LongFolderOne");
    let s_long2 = put_str(&mut data, "C:\\RMDIRTST\\LongFolderTwo");
    let s_long3 = put_str(&mut data, "C:\\RMDIRTST\\LongFolderThree");
    let s_subdot = put_str(&mut data, "C:\\RMDIRTST\\SUBDOT");
    let s_dot = put_str(&mut data, ".");
    let s_par = put_str(&mut data, "C:\\RMDIRTST\\PAR");
    let s_chd = put_str(&mut data, "C:\\RMDIRTST\\PAR\\CHD");
    let s_dotdot = put_str(&mut data, "..");
    let s_dotdot_sp = put_str(&mut data, ".. ");
    let s_nonempty = put_str(&mut data, "C:\\RMDIRTST\\NONEMPTY");
    let s_missing = put_str(&mut data, "C:\\RMDIRTST\\NOSUCH");
    let s_afile = put_str(&mut data, "C:\\RMDIRTST\\AFILE");
    let s_empty = put_str(&mut data, "");
    let s_trl_slash = put_str(&mut data, "C:\\RMDIRTST\\TRL\\");
    let s_subc = put_str(&mut data, "C:\\RMDIRTST\\LongSubC");
    let s_cd_file = put_str(&mut data, "D:\\HELLO.TXT");
    let s_cd_missing = put_str(&mut data, "D:\\NOSUCH");

    let data_rva = b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let at = |offset: u32| (BASE + data_rva + offset) as i32;
    let f = |name: &str| {
        let i = KERNEL32.iter().position(|n| *n == name).unwrap();
        dword_ptr(iat[i] as u64)
    };

    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    let mut slot = 0u32;
    let mut record_rm = |a: &mut CodeAssembler, path_at: i32| {
        a.push(SENTINEL as i32).unwrap();
        a.call(f("SetLastError")).unwrap();
        a.push(path_at).unwrap();
        a.call(f("RemoveDirectoryA")).unwrap();
        a.mov(ebx, eax).unwrap();
        a.call(f("GetLastError")).unwrap();
        let out = at(0x340 + slot * 8);
        a.mov(dword_ptr(out), ebx).unwrap();
        a.mov(dword_ptr(out + 4), eax).unwrap();
        slot += 1;
    };
    let set_cwd = |a: &mut CodeAssembler, path_at: i32| {
        a.push(path_at).unwrap();
        a.call(f("SetCurrentDirectoryA")).unwrap();
    };
    let get_short = |a: &mut CodeAssembler, path_at: i32, buf_at: i32| {
        a.push(260).unwrap();
        a.push(buf_at).unwrap();
        a.push(path_at).unwrap();
        a.call(f("GetShortPathNameA")).unwrap();
    };

    // 0..4: same_proc_cwd_short, lower, trailing_dot, trailing-space dot
    set_cwd(&mut a, at(s_sub1));
    record_rm(&mut a, at(s_sub1));
    record_rm(&mut a, at(s_sub1_lo));
    record_rm(&mut a, at(s_sub1_dot));
    record_rm(&mut a, at(s_sub1_sp_dot));
    record_rm(&mut a, at(s_dot_sp));

    // 5: accented CP1252 folder name (Ü vs ü)
    set_cwd(&mut a, at(s_acc_up));
    record_rm(&mut a, at(s_acc_lo));

    // 5..6: same_proc_cwd_guid_slash, after_chdir_guid_slash
    set_cwd(&mut a, at(s_guid));
    record_rm(&mut a, at(s_guid_slash));
    set_cwd(&mut a, at(s_root));
    record_rm(&mut a, at(s_guid_slash));

    // 7..10: cwd_long_rm_short, deleted_cwd_still_16,
    // cwd_short_rm_long, cwd_short_rm_short
    get_short(&mut a, at(s_long1), at(0x010));
    set_cwd(&mut a, at(s_long1));
    record_rm(&mut a, at(0x010));
    record_rm(&mut a, at(s_long1));

    get_short(&mut a, at(s_long2), at(0x120));
    set_cwd(&mut a, at(0x120));
    record_rm(&mut a, at(s_long2));

    get_short(&mut a, at(s_long3), at(0x230));
    set_cwd(&mut a, at(0x230));
    record_rm(&mut a, at(0x230));

    // 11: same_proc_cwd_dot
    set_cwd(&mut a, at(s_subdot));
    record_rm(&mut a, at(s_dot));

    // 12..15: parent_of_cwd_abs, dotdot, dotdot_sp, drive-relative "C:.."
    set_cwd(&mut a, at(s_chd));
    record_rm(&mut a, at(s_par));
    record_rm(&mut a, at(s_dotdot));
    record_rm(&mut a, at(s_dotdot_sp));
    record_rm(&mut a, at(s_c_dotdot));

    // 16..17: root_as_cwd, root_not_cwd
    set_cwd(&mut a, at(s_c_root));
    record_rm(&mut a, at(s_c_root));
    set_cwd(&mut a, at(s_root));
    record_rm(&mut a, at(s_c_root));

    // 18..23: non_empty, missing, file_not_dir, empty_path, unc_path,
    // trailing_slash_ok
    record_rm(&mut a, at(s_nonempty));
    record_rm(&mut a, at(s_missing));
    record_rm(&mut a, at(s_afile));
    record_rm(&mut a, at(s_empty));
    record_rm(&mut a, at(s_unc));
    record_rm(&mut a, at(s_trl_slash));

    // 24..29: drive-relative "C:.." from D:\, subc_after_chdir_d (long name),
    // root_d_as_cwd, root_d_not_cwd, cd_file, cd_missing
    set_cwd(&mut a, at(s_subc));
    set_cwd(&mut a, at(s_d_root));
    record_rm(&mut a, at(s_c_dotdot));
    record_rm(&mut a, at(s_subc));
    record_rm(&mut a, at(s_d_root));
    set_cwd(&mut a, at(s_root));
    record_rm(&mut a, at(s_d_root));
    record_rm(&mut a, at(s_cd_file));
    record_rm(&mut a, at(s_cd_missing));

    assert_eq!(slot, 31);
    emit_write_and_exit(&mut a, &f, at(s_out), at(0x340), at(0), (slot * 8) as i32);

    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);

    let (_cpu, base) = run_program("kernel32", b.build(), |base| {
        let r = base.join("RMDIRTST");
        for sub in [
            "SubOne",
            "\u{00dc}bung",
            "{55dcf5d5-5e4b-11d5-b6fd-0090271a6b38}",
            "LongFolderOne",
            "LongFolderTwo",
            "LongFolderThree",
            "SUBDOT",
            "PAR/CHD",
            "NONEMPTY",
            "TRL",
            "LongSubC",
        ] {
            fs::create_dir_all(r.join(sub)).unwrap();
        }
        // Local folder matching the UNC path to ensure UNC doesn't touch C:.
        fs::create_dir_all(base.join("server/share")).unwrap();
        fs::write(r.join("NONEMPTY/F.TXT"), b"x").unwrap();
        fs::write(r.join("AFILE"), b"x").unwrap();
    });

    let got = read_u32s(base.join("OUT.BIN"));
    let expected: &[(&str, u32, u32)] = &[
        ("same_proc_cwd_short", 0, ERROR_CURRENT_DIRECTORY),
        ("same_proc_cwd_lower", 0, ERROR_CURRENT_DIRECTORY),
        ("same_proc_cwd_trailing_dot", 0, ERROR_CURRENT_DIRECTORY),
        ("same_proc_cwd_sp_dot", 0, ERROR_ACCESS_DENIED),
        ("same_proc_cwd_dot_sp", 0, ERROR_ACCESS_DENIED),
        ("same_proc_cwd_accent_case", 0, ERROR_CURRENT_DIRECTORY),
        ("same_proc_cwd_guid_slash", 0, ERROR_CURRENT_DIRECTORY),
        ("after_chdir_guid_slash", 1, SENTINEL),
        ("cwd_long_rm_short", 1, SENTINEL),
        ("deleted_cwd_still_16", 0, ERROR_CURRENT_DIRECTORY),
        ("cwd_short_rm_long", 1, SENTINEL),
        ("cwd_short_rm_short", 0, ERROR_CURRENT_DIRECTORY),
        ("same_proc_cwd_dot", 0, ERROR_CURRENT_DIRECTORY),
        ("parent_of_cwd_abs", 0, ERROR_ACCESS_DENIED),
        ("parent_of_cwd_dotdot", 0, ERROR_ACCESS_DENIED),
        ("parent_of_cwd_dotdot_sp", 0, ERROR_ACCESS_DENIED),
        ("parent_of_cwd_c_dotdot", 0, ERROR_ACCESS_DENIED),
        ("root_as_cwd", 0, ERROR_CURRENT_DIRECTORY),
        ("root_not_cwd", 0, ERROR_ACCESS_DENIED),
        ("non_empty", 0, ERROR_ACCESS_DENIED),
        ("missing", 0, ERROR_PATH_NOT_FOUND),
        ("file_not_dir", 0, ERROR_ACCESS_DENIED),
        ("empty_path", 0, ERROR_BAD_PATHNAME),
        ("unc_path", 0, ERROR_BAD_NETPATH),
        ("trailing_slash_ok", 1, SENTINEL),
        ("c_dotdot_from_d", 0, ERROR_ACCESS_DENIED),
        ("subc_after_chdir_d", 1, SENTINEL),
        ("root_d_as_cwd", 0, ERROR_CURRENT_DIRECTORY),
        ("root_d_not_cwd", 0, ERROR_ACCESS_DENIED),
        ("cd_file", 0, ERROR_ACCESS_DENIED),
        ("cd_missing", 0, ERROR_ACCESS_DENIED),
    ];
    for (i, &(label, ok, err)) in expected.iter().enumerate() {
        assert_eq!(
            (got[i * 2], got[i * 2 + 1]),
            (ok, err),
            "{label}: expected ok={ok} err={err}"
        );
    }

    let r = base.join("RMDIRTST");
    assert!(r.join("SubOne").exists());
    assert!(r.join("\u{00dc}bung").exists());
    assert!(!r.join("{55dcf5d5-5e4b-11d5-b6fd-0090271a6b38}").exists());
    assert!(!r.join("LongFolderOne").exists());
    assert!(!r.join("LongFolderTwo").exists());
    assert!(r.join("LongFolderThree").exists());
    assert!(r.join("SUBDOT").exists());
    assert!(r.join("PAR").exists());
    assert!(r.join("NONEMPTY").exists());
    assert!(r.join("AFILE").exists());
    assert!(base.join("server/share").exists());
    assert!(!r.join("TRL").exists());
    assert!(!r.join("LongSubC").exists());
}

#[test]
fn msvcrt_rmdir_matches_win98se_probe() {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let k32_imps: Vec<Imp> = KERNEL32.iter().map(|n| Imp::Name(n)).collect();
    let crt_imps: Vec<Imp> = MSVCRT.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("KERNEL32.DLL", &k32_imps), ("MSVCRT.DLL", &crt_imps)]);
    let (k32_iat, crt_iat) = (&iat[0], &iat[1]);

    // 0x000: written dword
    // 0x010: results array (5 cases * 4 dwords = 80 bytes)
    let mut data = vec![0u8; 0x100];
    let s_out = put_str(&mut data, "C:\\OUT.BIN");
    let s_root = put_str(&mut data, "C:\\RMDIRTST");
    let s_d_root = put_str(&mut data, "D:\\");
    let s_crtsub = put_str(&mut data, "C:\\RMDIRTST\\CRTSUB");
    let s_crtne = put_str(&mut data, "C:\\RMDIRTST\\CRTNE");
    let s_crttrl = put_str(&mut data, "C:\\RMDIRTST\\CRTTRL\\");
    let s_empty = put_str(&mut data, "");
    let s_crtd = put_str(&mut data, "C:\\RMDIRTST\\CRTD");

    let data_rva = b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let at = |offset: u32| (BASE + data_rva + offset) as i32;
    let f_k32 = |name: &str| {
        let i = KERNEL32.iter().position(|n| *n == name).unwrap();
        dword_ptr(k32_iat[i] as u64)
    };
    let f_crt = |name: &str| {
        let i = MSVCRT.iter().position(|n| *n == name).unwrap();
        dword_ptr(crt_iat[i] as u64)
    };

    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    let mut slot = 0u32;
    let mut record_crt = |a: &mut CodeAssembler, path_at: i32| {
        // Clear errno and _doserrno, set sentinel LastError, call _rmdir.
        a.call(f_crt("_errno")).unwrap();
        a.mov(dword_ptr(eax), 0).unwrap();
        a.call(f_crt("__doserrno")).unwrap();
        a.mov(dword_ptr(eax), 0).unwrap();
        a.push(SENTINEL as i32).unwrap();
        a.call(f_k32("SetLastError")).unwrap();
        a.push(path_at).unwrap();
        a.call(f_crt("_rmdir")).unwrap();
        a.add(esp, 4).unwrap();
        a.mov(ebx, eax).unwrap();
        let out = at(0x010 + slot * 16);
        a.mov(dword_ptr(out), ebx).unwrap();
        a.call(f_crt("_errno")).unwrap();
        a.mov(eax, dword_ptr(eax)).unwrap();
        a.mov(dword_ptr(out + 4), eax).unwrap();
        a.call(f_crt("__doserrno")).unwrap();
        a.mov(eax, dword_ptr(eax)).unwrap();
        a.mov(dword_ptr(out + 8), eax).unwrap();
        a.call(f_k32("GetLastError")).unwrap();
        a.mov(dword_ptr(out + 12), eax).unwrap();
        slot += 1;
    };
    let set_cwd = |a: &mut CodeAssembler, path_at: i32| {
        a.push(path_at).unwrap();
        a.call(f_k32("SetCurrentDirectoryA")).unwrap();
    };

    // 0: msvcrt_rmdir_cwd
    set_cwd(&mut a, at(s_crtsub));
    record_crt(&mut a, at(s_crtsub));
    set_cwd(&mut a, at(s_root));

    // 1: msvcrt_rmdir_nonempty
    record_crt(&mut a, at(s_crtne));

    // 2: msvcrt_rmdir_trailing_slash
    record_crt(&mut a, at(s_crttrl));

    // 3: msvcrt_rmdir_empty
    record_crt(&mut a, at(s_empty));

    // 4: msvcrt_rmdir_after_chdir_d
    set_cwd(&mut a, at(s_crtd));
    set_cwd(&mut a, at(s_d_root));
    record_crt(&mut a, at(s_crtd));

    assert_eq!(slot, 5);
    emit_write_and_exit(
        &mut a,
        &f_k32,
        at(s_out),
        at(0x010),
        at(0),
        (slot * 16) as i32,
    );

    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);

    let (_cpu, base) = run_program("msvcrt", b.build(), |base| {
        let r = base.join("RMDIRTST");
        for sub in ["CRTSUB", "CRTNE", "CRTTRL", "CRTD"] {
            fs::create_dir_all(r.join(sub)).unwrap();
        }
        fs::write(r.join("CRTNE/F.TXT"), b"x").unwrap();
    });

    let got = read_u32s(base.join("OUT.BIN"));
    let expected: &[(&str, u32, u32, u32, u32)] = &[
        (
            "msvcrt_rmdir_cwd",
            u32::MAX,
            EACCES,
            ERROR_CURRENT_DIRECTORY,
            ERROR_CURRENT_DIRECTORY,
        ),
        (
            "msvcrt_rmdir_nonempty",
            u32::MAX,
            EACCES,
            ERROR_ACCESS_DENIED,
            ERROR_ACCESS_DENIED,
        ),
        ("msvcrt_rmdir_trailing_slash", 0, 0, 0, SENTINEL),
        (
            "msvcrt_rmdir_empty",
            u32::MAX,
            ENOENT,
            ERROR_BAD_PATHNAME,
            ERROR_BAD_PATHNAME,
        ),
        ("msvcrt_rmdir_after_chdir_d", 0, 0, 0, SENTINEL),
    ];
    for (i, &(label, r, errno, doserrno, gle)) in expected.iter().enumerate() {
        assert_eq!(
            (got[i * 4], got[i * 4 + 1], got[i * 4 + 2], got[i * 4 + 3]),
            (r, errno, doserrno, gle),
            "{label}: expected r={r} errno={errno} doserrno={doserrno} gle={gle}"
        );
    }

    let r = base.join("RMDIRTST");
    assert!(r.join("CRTSUB").exists());
    assert!(r.join("CRTNE").exists());
    assert!(!r.join("CRTTRL").exists());
    assert!(!r.join("CRTD").exists());
}
