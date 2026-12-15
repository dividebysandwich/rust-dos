//! Compatibility shims (src/win32/shims): a program a game fix names
//! (`game_fixes::Kind::Win32Shims`) runs with an older Windows's
//! behaviour of a function, and every other program with Windows 98's.
//! The programs are PE files made here with rust-dos-pe's builder, their
//! code assembled with iced, under the name and at the size of the
//! game's program file.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos::game_fixes::{FIXES, Kind};
use rust_dos::win32::shims::Shim;
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const BASE: u32 = 0x40_0000;
const GMEM_MOVEABLE: i32 = 2;

/// The functions the program imports, in the order of its import table.
const NAMES: &[&str] = &[
    "GlobalAlloc",
    "GlobalLock",
    "GlobalUnlock",
    "GlobalFlags",
    "LocalFlags",
];

/// A program that makes a moveable block, locks it twice and unlocks it
/// once, and ends with GlobalFlags' lock count, LocalFlags' times 10h,
/// and 80h if GlobalUnlock said the block was still locked. On Windows
/// 98 that is 81h | 11h; with Win32s's GlobalFlags, 81h | 10h.
fn program(size: usize) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let imports: Vec<Imp> = NAMES.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("KERNEL32.DLL", &imports)]).concat();
    let f = |name: &str| dword_ptr(iat[NAMES.iter().position(|n| *n == name).unwrap()] as u64);
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    a.push(0x200).unwrap();
    a.push(GMEM_MOVEABLE).unwrap();
    a.call(f("GlobalAlloc")).unwrap();
    a.mov(esi, eax).unwrap();
    for _ in 0..2 {
        a.push(esi).unwrap();
        a.call(f("GlobalLock")).unwrap();
    }
    a.push(esi).unwrap();
    a.call(f("GlobalUnlock")).unwrap();
    a.shl(eax, 7).unwrap();
    a.mov(edi, eax).unwrap();
    a.push(esi).unwrap();
    a.call(f("GlobalFlags")).unwrap();
    a.and(eax, 0xFF).unwrap();
    a.or(edi, eax).unwrap();
    a.push(esi).unwrap();
    a.call(f("LocalFlags")).unwrap();
    a.and(eax, 0xFF).unwrap();
    a.shl(eax, 4).unwrap();
    a.or(eax, edi).unwrap();
    a.ret().unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    let rva = b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    assert_eq!(rva, code_rva);
    b.entry(code_rva);
    let mut file = b.build();
    assert!(file.len() <= size);
    file.resize(size, 0);
    file
}

/// Run `program`'s file of `size` bytes as `name`, with `game_fixes` at
/// `fixes`: its exit code, and the game fix lines of the log.
fn run(test: &str, name: &str, size: usize, fixes: bool) -> (u8, Vec<String>) {
    run_file(test, name, program(size), fixes)
}

/// Run `file` as `name`, with `game_fixes` at `fixes`: its exit code, and
/// the game fix lines of the log.
fn run_file(test: &str, name: &str, file: Vec<u8>, fixes: bool) -> (u8, Vec<String>) {
    let dir = PathBuf::from("target/test_win32").join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(name), file).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.bus.game_fixes = fixes;
    cpu.host_console = Some(HostConsole::default());
    let lines = Arc::new(Mutex::new(Vec::new()));
    let sink = lines.clone();
    cpu.bus.log_hook = Some(Box::new(move |line: &str| {
        if line.contains("[game fix]") {
            sink.lock().unwrap().push(line.to_string());
        }
    }));
    cpu.load_shell();
    assert!(cpu.load_executable(name, None));
    let mut ended = false;
    for _ in 0..200 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            ended = true;
            break;
        }
    }
    assert!(ended, "{name} didn't end");
    let lines = lines.lock().unwrap().clone();
    (cpu.errorlevel, lines)
}

/// The programs the game fixes give Win32s's GlobalFlags, with their
/// fix's name and their file's size. Other fixes give other shims, such
/// as a Win16 program's Windows 3.1 version (tests/win16).
fn shimmed() -> Vec<(&'static str, &'static str, usize)> {
    let found: Vec<_> = FIXES
        .iter()
        .filter_map(|fix| match fix.kind {
            Kind::Win32Shims {
                program,
                size,
                shims,
            } if shims.has(Shim::GlobalFlagsWithoutLockCount) => Some((fix.name, program, size)),
            _ => None,
        })
        .collect();
    assert!(!found.is_empty());
    found
}

#[test]
fn a_win32s_program_gets_global_flags_without_the_lock_count() {
    for (fix, program, size) in shimmed() {
        let (code, lines) = run(&format!("shims_{fix}"), program, size, true);
        // GlobalUnlock and LocalFlags still count the two locks less the
        // one unlock; GlobalFlags gives 0.
        assert_eq!(code, 0x90, "{program}");
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains(fix), "{lines:?}");
    }
}

#[test]
fn other_programs_get_windows_98_s_global_flags() {
    for (fix, program, size) in shimmed() {
        // With the game fixes off, of another size, and of another name.
        let runs = [
            (format!("shims_{fix}_off"), program, size, false),
            (format!("shims_{fix}_size"), program, size + 0x200, true),
            (format!("shims_{fix}_name"), "OTHER.EXE", size, true),
        ];
        for (test, name, size, fixes) in runs {
            let (code, lines) = run(&test, name, size, fixes);
            assert_eq!(code, 0x91, "{test}");
            assert!(lines.is_empty(), "{test}: {lines:?}");
        }
    }
}

const WS_CAPTION: u32 = 0x00C0_0000;
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const WS_VISIBLE: u32 = 0x1000_0000;

/// Buckmasters' SetWindowLong: its style, 14000120h, has no caption.
const BUCKMASTERS: &[(i32, u32)] = &[(GWL_STYLE, 0x1400_0120)];

/// The functions the frame program imports from USER32, in order.
const USER_NAMES: &[&str] = &["CreateWindowExA", "SetWindowLongA", "ClientToScreen"];

/// A program that does what Buckmasters Deer Hunting does to its window:
/// it makes a 640x480 window with a caption and WS_EX_CLIENTEDGE, makes
/// the SetWindowLong calls `calls` (index, value), Buckmasters' setting
/// its style to one with no caption, and asks for nothing else. It ends
/// with the client area's origin on the screen, x * 32 + y. On Windows
/// 98 the caption's frame stays (5, 24); with the frame recomputed for
/// Buckmasters' style only the edge is left (2, 2), 42h.
fn frame_program(size: usize, calls: &[(i32, u32)]) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_GUI);
    let imports: Vec<Imp> = USER_NAMES.iter().map(|n| Imp::Name(n)).collect();
    let iat = b.imports(&[("USER32.DLL", &imports)]).concat();
    let f = |name: &str| dword_ptr(iat[USER_NAMES.iter().position(|n| *n == name).unwrap()] as u64);
    // The class's name, then the POINT that ClientToScreen fills.
    let data_rva = b.next_rva();
    let mut data = b"STATIC\0\0".to_vec();
    let point = BASE + data_rva + data.len() as u32;
    data.extend_from_slice(&[0; 8]);
    let rva = b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    assert_eq!(rva, data_rva);
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    for arg in [0, 0, 0, 0, 480, 640, 0, 0, WS_CAPTION] {
        a.push(arg).unwrap();
    }
    a.push(0).unwrap();
    a.push(BASE + data_rva).unwrap();
    a.push(WS_EX_CLIENTEDGE).unwrap();
    a.call(f("CreateWindowExA")).unwrap();
    a.mov(esi, eax).unwrap();
    for &(index, value) in calls {
        a.push(value).unwrap();
        a.push(index).unwrap();
        a.push(esi).unwrap();
        a.call(f("SetWindowLongA")).unwrap();
    }
    a.push(point).unwrap();
    a.push(esi).unwrap();
    a.call(f("ClientToScreen")).unwrap();
    a.mov(eax, dword_ptr(point as u64)).unwrap();
    a.shl(eax, 5).unwrap();
    a.add(eax, dword_ptr(point as u64 + 4)).unwrap();
    a.ret().unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    let rva = b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    assert_eq!(rva, code_rva);
    b.entry(code_rva);
    let mut file = b.build();
    assert!(file.len() <= size);
    file.resize(size, 0);
    file
}

/// The programs the game fixes give `Shim::FrameFollowsStyle`.
fn framed() -> Vec<(&'static str, &'static str, usize)> {
    let found: Vec<_> = FIXES
        .iter()
        .filter_map(|fix| match fix.kind {
            Kind::Win32Shims {
                program,
                size,
                shims,
            } if shims.has(Shim::FrameFollowsStyle) => Some((fix.name, program, size)),
            _ => None,
        })
        .collect();
    assert!(!found.is_empty());
    found
}

#[test]
fn a_style_change_recomputes_the_frame_with_the_shim() {
    for (fix, program, size) in framed() {
        let (code, lines) = run_file(&format!("frame_{fix}"), program, frame_program(size, BUCKMASTERS), true);
        assert_eq!(code, 2 * 32 + 2, "{program}");
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains(fix), "{lines:?}");
    }
}

#[test]
fn other_programs_keep_the_old_frame() {
    for (fix, program, size) in framed() {
        let runs = [
            (format!("frame_{fix}_off"), program, size, false),
            (format!("frame_{fix}_size"), program, size + 0x200, true),
            (format!("frame_{fix}_name"), "OTHER.EXE", size, true),
        ];
        for (test, name, size, fixes) in runs {
            let (code, lines) = run_file(&test, name, frame_program(size, BUCKMASTERS), fixes);
            // The caption's frame stays, as on Windows 98 SE
            // (fixtures/probe-ddraw-fullscreen-frame).
            assert_eq!(code, 5 * 32 + 24, "{test}");
            assert!(lines.is_empty(), "{test}: {lines:?}");
        }
    }
}

/// The shim recomputes the frame only when a style bit it depends on
/// changes. The program first takes WS_EX_CLIENTEDGE away, which
/// SetWindowLong doesn't follow with a new frame, so the frame of the
/// caption and the edge stays (5, 24). It then sets a style that keeps
/// the caption and adds WS_VISIBLE alone: no frame bit changes, so the
/// frame stays as it was. A recomputed one would have no edge (3, 22).
#[test]
fn a_style_change_that_keeps_the_frame_bits_keeps_the_frame() {
    let calls = [(GWL_EXSTYLE, 0), (GWL_STYLE, WS_CAPTION | WS_VISIBLE)];
    for (fix, program, size) in framed() {
        let test = format!("frame_{fix}_same_bits");
        let (code, lines) = run_file(&test, program, frame_program(size, &calls), true);
        assert_eq!(code, 5 * 32 + 24, "{program}");
        assert_eq!(lines.len(), 1, "{lines:?}");
    }
}
