//! The built-in Windows as Windows 98 (the `windows_version` setting): the
//! version programs read, and the functions only Windows 98 has. The
//! values are those a Windows 98 SE install gives. The programs are PE
//! files made here with rust-dos-pe's builder, their code assembled with
//! iced.

use iced_x86::code_asm::*;
use rust_dos::config::WindowsVersion;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

/// Where a test program's data and imports are, for its code.
struct Layout {
    /// The data's address.
    data: u32,
    /// The import address table slot of each function, in the order the
    /// program imports them.
    iat: Vec<u32>,
}

impl Layout {
    /// The address of byte `offset` of the data.
    fn at(&self, offset: u32) -> u64 {
        (self.data + offset) as u64
    }

    /// The import address table slot of the function `index`.
    fn import(&self, index: usize) -> AsmMemoryOperand {
        dword_ptr(self.iat[index] as u64)
    }
}

/// A program importing `imports`, with `data` and the code `f` makes.
fn program(
    imports: &[(&str, &[&str])],
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    let lists: Vec<Vec<Imp>> = imports
        .iter()
        .map(|(_, names)| names.iter().map(|n| Imp::Name(n)).collect())
        .collect();
    let dlls: Vec<(&str, &[Imp])> = imports
        .iter()
        .zip(&lists)
        .map(|((dll, _), list)| (*dll, list.as_slice()))
        .collect();
    let iat = if dlls.is_empty() {
        Vec::new()
    } else {
        b.imports(&dlls).concat()
    };
    let data_rva = b.section(
        ".data",
        data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let layout = Layout {
        data: BASE + data_rva,
        iat,
    };
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    f(&mut a, &layout).unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);
    b.build()
}

fn scratch(name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let base = PathBuf::from("target/test_win32_win98").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        let path = base.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    base
}

/// Run `program` as T.EXE under `version` to its end; its exit code and
/// what it printed.
fn run(version: WindowsVersion, test: &str, program: Vec<u8>) -> (u8, String) {
    run_with(version, test, program, &[])
}

/// `run`, with more files next to T.EXE.
fn run_with(
    version: WindowsVersion,
    test: &str,
    program: Vec<u8>,
    more: &[(&str, Vec<u8>)],
) -> (u8, String) {
    let cpu = run_to_any_end(version, test, program, more);
    crate::assert_ended_by_itself(&cpu);
    (cpu.errorlevel, printed(&cpu))
}

/// Run `program`, which has to be stopped: what it printed.
fn run_stopped(version: WindowsVersion, test: &str, program: Vec<u8>) -> String {
    let cpu = run_to_any_end(version, test, program, &[]);
    let text = printed(&cpu);
    assert!(
        crate::stopped_for(&cpu).is_some(),
        "the program ended with {:02X}: {text}",
        cpu.errorlevel
    );
    text
}

/// The machine once T.EXE ended, however it did.
fn run_to_any_end(
    version: WindowsVersion,
    test: &str,
    program: Vec<u8>,
    more: &[(&str, Vec<u8>)],
) -> Box<Cpu> {
    let name = format!("{}_{}", test, version.name());
    let mut files = vec![("T.EXE", program)];
    files.extend(more.iter().cloned());
    let mut cpu = Cpu::new(scratch(&name, &files));
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.version = version;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    let mut ended = false;
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            ended = true;
            break;
        }
    }
    assert!(ended, "the program didn't end: {:?}", printed(&cpu));
    cpu
}

/// What the program printed, to standard output and error.
fn printed(cpu: &Cpu) -> String {
    let console = cpu.host_console.as_ref().unwrap();
    let mut text = console.stdout.clone();
    text.extend(&console.stderr);
    String::from_utf8_lossy(&text).into_owned()
}

use WindowsVersion::{Win95, Win98, Win98Se};

/// Check StackBase minus ESP as measured by probe-win98-entry-stack
/// on Windows 98 SE. Also check that our existing return address still
/// works. Earlier versions keep their old layout.
#[test]
fn process_entry_leaves_the_windows_98_se_startup_frame() {
    for (version, distance) in [(Win98Se, 452), (Win98, 4), (Win95, 4)] {
        let exe = program(&[], &[0], |a, _| {
            a.mov(eax, dword_ptr(4).fs())?;
            a.sub(eax, esp)?;
            a.cmp(eax, distance)?;
            a.sete(al)?;
            a.movzx(eax, al)?;
            a.imul_3(eax, eax, 37)?;
            a.ret()
        });
        assert_eq!(run(version, "entry_frame", exe).0, 37);
    }
}

/// Silent Hill 2 read past the top of a worker's stack on exit. Check
/// the distances measured by data/win98-thread-entry.c, the parameter
/// and the thread's return through KERNEL32.
#[test]
fn create_thread_leaves_room_for_the_windows_98_se_startup_frame() {
    let names = [
        "CreateThread",
        "GetThreadContext",
        "ResumeThread",
        "WaitForSingleObject",
        "GetExitCodeThread",
        "SetThreadContext",
        "ExitProcess",
    ];
    for (version, suspended, entry) in [(Win98Se, 72, 100), (Win98, 8, 8), (Win95, 8, 8)] {
        for (flags, change_ebx) in [(0, false), (4, false), (4, true)] {
            let exe = program(&[("KERNEL32.DLL", &names)], &[0; 0xD4], |a, l| {
                let mut parent = a.create_label();
                let mut finish = a.create_label();
                let mut fail = a.create_label();
                a.push(0)?;
                a.push(flags)?;
                a.push(12345)?;
                a.call(parent)?;
                // Thread procedure. Save StackBase, return StackBase - ESP.
                a.mov(eax, dword_ptr(4).fs())?;
                a.mov(dword_ptr(l.at(0xCC)), eax)?;
                a.sub(eax, esp)?;
                a.cmp(dword_ptr(esp + 4), 12345)?;
                a.je(finish)?;
                a.xor(eax, eax)?;
                a.set_label(&mut finish)?;
                a.ret_1(4)?;
                a.set_label(&mut parent)?;
                a.mov(ebp, dword_ptr(esp))?; // thread procedure
                a.push(0x3000)?;
                a.push(0)?;
                a.call(l.import(0))?;
                a.mov(edi, eax)?;
                if flags != 0 {
                    a.mov(dword_ptr(l.at(0)), 0x10003)?; // CONTROL | INTEGER
                    a.push(l.at(0) as i32)?;
                    a.push(edi)?;
                    a.call(l.import(1))?;
                    a.test(eax, eax)?;
                    a.je(fail)?;
                    if version == Win98Se {
                        a.mov(edx, dword_ptr(l.at(0xC4)))?;
                        a.cmp(dword_ptr(edx + 60), ebp)?;
                        a.jne(fail)?;
                        a.cmp(dword_ptr(edx + 64), 12345)?;
                        a.jne(fail)?;
                        // A marker in the future argument slot is
                        // overwritten when the thread starts.
                        a.cmp(dword_ptr(edx - 24), 12345)?;
                        a.je(fail)?;
                        a.mov(dword_ptr(edx - 24), 34567)?;
                    }
                    if change_ebx {
                        a.mov(dword_ptr(l.at(0)), 0x10002)?; // INTEGER
                        a.mov(dword_ptr(l.at(0xA4)), 23456)?; // CONTEXT.Ebx
                        a.push(l.at(0) as i32)?;
                        a.push(edi)?;
                        a.call(l.import(5))?;
                        a.test(eax, eax)?;
                        a.je(fail)?;
                        a.mov(dword_ptr(l.at(0xA4)), 0)?;
                        a.push(l.at(0) as i32)?;
                        a.push(edi)?;
                        a.call(l.import(1))?;
                        a.cmp(dword_ptr(l.at(0xA4)), 23456)?;
                        a.jne(fail)?;
                    }
                    a.push(edi)?;
                    a.call(l.import(2))?;
                }
                a.push(-1)?;
                a.push(edi)?;
                a.call(l.import(3))?;
                a.push(l.at(0xD0) as i32)?;
                a.push(edi)?;
                a.call(l.import(4))?;
                if flags != 0 {
                    a.mov(eax, dword_ptr(l.at(0xCC)))?;
                    a.sub(eax, dword_ptr(l.at(0xC4)))?; // CONTEXT.Esp
                    a.cmp(eax, suspended)?;
                    a.jne(fail)?;
                }
                a.cmp(dword_ptr(l.at(0xD0)), entry)?;
                a.sete(al)?;
                a.movzx(eax, al)?;
                a.ret()?;
                a.set_label(&mut fail)?;
                a.push(0)?;
                a.call(l.import(6))
            });
            let (code, _) = run(version, "thread_frame", exe);
            assert_eq!(code, 1, "{version:?} {flags} {change_ebx}");
        }
    }
}

/// A program that ends with GetVersion's value shifted right by `shift`.
fn get_version(shift: u32) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetVersion"])];
    program(imports, &[0], |a, l| {
        a.call(l.import(0))?;
        a.shr(eax, shift)?;
        a.ret()
    })
}

#[test]
fn get_version_follows_the_setting() {
    // The minor version is in the high byte of the low word.
    assert_eq!(run(Win95, "version_minor", get_version(8)).0, 0);
    assert_eq!(run(Win98, "version_minor", get_version(8)).0, 10);
    assert_eq!(run(Win98Se, "version_minor", get_version(8)).0, 10);
    assert_eq!(run(Win98Se, "version_major", get_version(0)).0, 4);
    // Bit 31 for Windows 9x, and 30 as well.
    assert_eq!(run(Win98Se, "version_high", get_version(24)).0, 0xC0);
}

/// A program that fills a version structure of `size` bytes with CCh,
/// calls GetVersionExA on it, and ends with its result in bit 8 and the
/// byte `byte` of the structure in the low byte (DOS keeps the low byte,
/// so a test of the result asks for `byte` past the end, which reads
/// 0).
fn get_version_ex(size: u32, byte: u32) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetVersionExA"])];
    let mut data = vec![0xCCu8; 0x100];
    data[..4].copy_from_slice(&size.to_le_bytes());
    data.resize(0x200, 0);
    program(imports, &data, |a, l| {
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.mov(ecx, eax)?;
        a.shl(ecx, 8)?;
        a.movzx(eax, byte_ptr(l.at(byte)))?;
        a.or(eax, ecx)?;
        a.ret()
    })
}

#[test]
fn get_version_ex_gives_the_build_and_service_pack() {
    // dwMinorVersion, the low byte of dwBuildNumber (2222 is 8AEh), and
    // szCSDVersion's " A ".
    assert_eq!(run(Win98Se, "ex_minor", get_version_ex(148, 8)).0, 10);
    assert_eq!(run(Win98Se, "ex_build", get_version_ex(148, 12)).0, 0xAE);
    assert_eq!(run(Win98, "ex_build", get_version_ex(148, 12)).0, 0xCE);
    assert_eq!(run(Win95, "ex_build", get_version_ex(148, 12)).0, 0xB6);
    assert_eq!(run(Win98Se, "ex_csd", get_version_ex(148, 21)).0, b'A');
    assert_eq!(run(Win95, "ex_csd", get_version_ex(148, 20)).0, 0);
}

#[test]
fn windows_98_writes_the_service_pack_up_to_its_end() {
    // After " A " and its 0, Windows 98 SE leaves the rest as it was;
    // the built-in Windows 95 clears it.
    assert_eq!(run(Win98Se, "ex_rest", get_version_ex(148, 24)).0, 0xCC);
    assert_eq!(run(Win95, "ex_rest", get_version_ex(148, 24)).0, 0);
}

#[test]
fn windows_98_takes_the_extended_structure() {
    // OSVERSIONINFOEXA's 156 bytes: TRUE in bit 8 on Windows 98, which
    // DOS's 8-bit exit code drops, so the test reads the low byte of
    // dwMajorVersion instead: 4 once filled, CCh when the call failed.
    assert_eq!(run(Win98Se, "ex_size", get_version_ex(156, 4)).0, 4);
    // wServicePackMajor: Windows 98 SE clears the extended fields.
    assert_eq!(run(Win98Se, "ex_fields", get_version_ex(156, 148)).0, 0);
    assert_eq!(run(Win95, "ex_size", get_version_ex(156, 4)).0, 0xCC);
    assert_eq!(run(Win98Se, "ex_bad_size", get_version_ex(100, 4)).0, 0xCC);
}

/// A program that ends with the byte `byte` of MSVCRT's variable
/// `name`.
fn msvcrt_variable(name: &str, byte: u32) -> Vec<u8> {
    let names = [name];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.DLL", &names)];
    program(imports, &[0], |a, l| {
        a.mov(eax, l.import(0))?;
        a.movzx(eax, byte_ptr(eax + byte))?;
        a.ret()
    })
}

#[test]
fn msvcrt_has_the_version_in_its_variables() {
    assert_eq!(
        run(Win98Se, "winminor", msvcrt_variable("_winminor", 0)).0,
        10
    );
    assert_eq!(run(Win98Se, "winver", msvcrt_variable("_winver", 0)).0, 10);
    assert_eq!(
        run(Win98Se, "winver_major", msvcrt_variable("_winver", 1)).0,
        4
    );
    // Windows 98 SE's MSVCRT keeps GetVersion's top bit in _osver.
    assert_eq!(run(Win98Se, "osver", msvcrt_variable("_osver", 1)).0, 0xC0);
    assert_eq!(run(Win95, "osver", msvcrt_variable("_osver", 1)).0, 0x40);
    assert_eq!(run(Win95, "winminor", msvcrt_variable("_winminor", 0)).0, 0);
}

/// A program that ends with 0 when MSVFW32's VideoForWindowsVersion
/// returns `version`, 1 when it returns anything else.
fn vfw_version_is(version: u32) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("MSVFW32.DLL", &["VideoForWindowsVersion"])];
    program(imports, &[0], |a, l| {
        a.call(l.import(0))?;
        a.cmp(eax, version as i32)?;
        a.setne(al)?;
        a.movzx(eax, al)?;
        a.ret()
    })
}

/// What a probe measured for Windows 98 SE.
const VFW_VERSION: u32 = 0x0403_07CE;

/// Windows 98 SE's VideoForWindowsVersion returns the value in the
/// probe's log.
#[test]
fn video_for_windows_version_is_the_measured_one_on_windows_98_se() {
    let log = include_str!("data/win98se-vfw-version.txt");
    assert!(log.contains(&format!("ordinal 2 returned {VFW_VERSION:08X},")));
    let (code, text) = run(Win98Se, "vfw_version", vfw_version_is(VFW_VERSION));
    assert_eq!(code, 0, "{text}");
}

/// What VideoForWindowsVersion returns on Windows 95 and the first
/// Windows 98 isn't known, so a call there ends the program, and the
/// message has the function's name.
#[test]
fn video_for_windows_version_ends_the_program_where_it_is_not_known() {
    for version in [Win95, Win98] {
        let program = vfw_version_is(VFW_VERSION);
        let text = run_stopped(version, "vfw_version_unknown", program);
        assert!(text.contains("function VideoForWindowsVersion "), "{text}");
    }
}

/// That message also names the setting that has the function, and keeps
/// the words the conformance tests look for in it.
#[test]
fn the_message_for_video_for_windows_version_names_the_setting_that_has_it() {
    let message = "which the built-in Windows doesn't have yet under this version: \
                   windows_version=98se has it.";
    for version in [Win95, Win98] {
        let program = vfw_version_is(VFW_VERSION);
        let text = run_stopped(version, "vfw_version_setting", program);
        assert!(text.contains(message), "{text}");
    }
}

/// A program that ends with 1 when GetProcAddress finds USER32's
/// `function`, 0 when it doesn't.
fn finds(function: &str) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &["GetModuleHandleA", "LoadLibraryA", "GetProcAddress"],
    )];
    let mut data = b"USER32.DLL\0".to_vec();
    data.resize(0x20, 0);
    data.extend_from_slice(function.as_bytes());
    data.push(0);
    program(imports, &data, |a, l| {
        a.push(l.at(0) as i32)?;
        a.call(l.import(1))?;
        a.push(l.at(0x20) as i32)?;
        a.push(eax)?;
        a.call(l.import(2))?;
        a.test(eax, eax)?;
        a.setne(al)?;
        a.movzx(eax, al)?;
        a.ret()
    })
}

#[test]
fn functions_of_windows_98_are_found_only_under_98() {
    assert_eq!(run(Win95, "find_track", finds("TrackMouseEvent")).0, 0);
    assert_eq!(run(Win98, "find_track", finds("TrackMouseEvent")).0, 1);
    assert_eq!(run(Win98Se, "find_track", finds("TrackMouseEvent")).0, 1);
    // A function both have.
    assert_eq!(run(Win95, "find_message_box", finds("MessageBoxA")).0, 1);
}

#[test]
fn a_program_importing_a_function_of_windows_98_needs_98() {
    let imports: &[(&str, &[&str])] = &[("USER32.DLL", &["GetAncestor"])];
    let exe = || {
        program(imports, &[0], |a, _| {
            a.mov(eax, 0x2A)?;
            a.ret()
        })
    };
    let (code, text) = run(Win95, "import_98", exe());
    assert_ne!(code, 0x2A);
    assert!(text.contains("missing export"), "{}", text);
    assert!(text.contains("GetAncestor"), "{}", text);
    assert!(text.contains("windows_version=98"), "{}", text);
    assert_eq!(run(Win98Se, "import_98", exe()).0, 0x2A);
}

/// A program that ends with the low byte of GetSystemMetrics(index).
fn system_metric(index: i32) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("USER32.DLL", &["GetSystemMetrics"])];
    program(imports, &[0], |a, l| {
        a.push(index)?;
        a.call(l.import(0))?;
        a.ret()
    })
}

#[test]
fn an_overlapped_frame_adds_the_caption_only_at_the_top() {
    let names: &[&str] = &["AdjustWindowRect", "GetSystemMetrics"];
    let exe = program(&[("USER32.DLL", names)], &[0; 16], |a, l| {
        let fail = a.create_label();
        a.push(32)?; // SM_CXFRAME
        a.call(l.import(1))?;
        expect_eax(a, fail, 6, 4)?;
        a.push(4)?; // SM_CYCAPTION
        a.call(l.import(1))?;
        expect_eax(a, fail, 7, 19)?;

        // A 320 by 200 client at the origin, no menu.
        a.mov(dword_ptr(l.at(8)), 320)?;
        a.mov(dword_ptr(l.at(12)), 200)?;
        a.push(0)?;
        a.push(0x00CF_0000)?; // WS_OVERLAPPEDWINDOW
        a.push(l.data)?;
        a.call(l.import(0))?;
        expect_eax(a, fail, 1, 1)?;
        expect_dword(a, fail, 2, l.at(0), -4i32 as u32)?;
        expect_dword(a, fail, 3, l.at(4), -23i32 as u32)?;
        expect_dword(a, fail, 4, l.at(8), 324)?;
        expect_dword(a, fail, 5, l.at(12), 204)?;
        end_checks(a, fail)
    });
    assert_eq!(run(Win95, "frame", exe).0, 0);
}

#[test]
fn system_brush_indices_end_after_the_info_background() {
    let names: &[&str] = &["GetSysColor", "GetSysColorBrush"];
    let exe = program(&[("USER32.DLL", names)], &[0], |a, l| {
        let fail = a.create_label();
        a.push(15)?; // COLOR_BTNFACE
        a.call(l.import(0))?;
        expect_eax(a, fail, 1, 0xC0C0C0)?;
        a.push(24)?; // COLOR_INFOBK
        a.call(l.import(0))?;
        expect_eax(a, fail, 2, 0xE1FFFF)?;
        a.push(24)?;
        a.call(l.import(1))?;
        a.mov(ebx, 3)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.push(25)?;
        a.call(l.import(1))?;
        expect_eax(a, fail, 4, 0)?;
        end_checks(a, fail)
    });
    assert_eq!(run(Win95, "colors", exe).0, 0);
}

#[test]
fn windows_98_has_the_virtual_screen_metrics() {
    // SM_CMONITORS and SM_CXVIRTUALSCREEN (640, 80h in its low byte).
    assert_eq!(run(Win98Se, "cmonitors", system_metric(80)).0, 1);
    assert_eq!(run(Win98Se, "cxvirtual", system_metric(78)).0, 0x80);
    assert_eq!(run(Win95, "cmonitors", system_metric(80)).0, 0);
}

const MONITOR: u32 = 0x11A2;

#[test]
fn the_monitor_functions_find_the_screen() {
    let imports: &[(&str, &[&str])] = &[(
        "USER32.DLL",
        &["MonitorFromWindow", "MonitorFromPoint", "GetDesktopWindow"],
    )];
    let exe = program(imports, &[0], |a, l| {
        // A bit for each answer as Windows 98 SE gives it.
        a.xor(ebx, ebx)?;
        let check = |a: &mut CodeAssembler, bit: u32, want: u32| {
            a.cmp(eax, want as i32)?;
            a.sete(cl)?;
            a.movzx(ecx, cl)?;
            a.shl(ecx, bit)?;
            a.or(ebx, ecx)
        };
        // No window and MONITOR_DEFAULTTONULL: none; with
        // MONITOR_DEFAULTTOPRIMARY the screen's.
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(0))?;
        check(a, 0, 0)?;
        a.push(1)?;
        a.push(0)?;
        a.call(l.import(0))?;
        check(a, 1, MONITOR)?;
        a.call(l.import(2))?;
        a.push(0)?;
        a.push(eax)?;
        a.call(l.import(0))?;
        check(a, 2, MONITOR)?;
        // A point far off the screen, then one on it.
        a.push(0)?;
        a.push(0)?;
        a.push(-5000)?;
        a.call(l.import(1))?;
        check(a, 3, 0)?;
        a.push(0)?;
        a.push(5)?;
        a.push(5)?;
        a.call(l.import(1))?;
        check(a, 4, MONITOR)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    assert_eq!(run(Win98Se, "monitor_from", exe).0, 0x1F);
}

/// A program that fills a MONITORINFO of `size` with CCh, and ends with
/// GetMonitorInfoA's result in bit 7 and the byte `byte` of it in the
/// low bits.
fn monitor_info(size: u32, byte: u32) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("USER32.DLL", &["GetMonitorInfoA"])];
    let mut data = vec![0xCCu8; 0x80];
    data[..4].copy_from_slice(&size.to_le_bytes());
    program(imports, &data, |a, l| {
        a.push(l.at(0) as i32)?;
        a.push(MONITOR as i32)?;
        a.call(l.import(0))?;
        a.shl(eax, 7)?;
        a.movzx(ecx, byte_ptr(l.at(byte)))?;
        a.and(ecx, 0x7F)?;
        a.or(eax, ecx)?;
        a.ret()
    })
}

#[test]
fn get_monitor_info_gives_the_screen() {
    // rcMonitor's bottom, 480 (E0h, 60h in the low 7 bits), dwFlags
    // MONITORINFOF_PRIMARY, and MONITORINFOEXA's device name.
    assert_eq!(
        run(Win98Se, "info_bottom", monitor_info(40, 16)).0,
        0x80 | 0x60
    );
    assert_eq!(run(Win98Se, "info_flags", monitor_info(40, 36)).0, 0x81);
    assert_eq!(
        run(Win98Se, "info_name", monitor_info(72, 44)).0,
        0x80 | b'D'
    );
    // A wrong size fails and leaves the structure.
    assert_eq!(run(Win98Se, "info_size", monitor_info(12, 4)).0, 0x4C);
}

/// A program that lists the display adapter with EnumDisplayDevicesA,
/// then device `number` on it by the adapter's name, and ends with the
/// second call's result in bit 7 and the byte `byte` of what it wrote
/// in the low bits.
fn display_device_on_adapter(number: u32, byte: u32) -> Vec<u8> {
    const SIZE: u32 = 424;
    let imports: &[(&str, &[&str])] = &[("USER32.DLL", &["EnumDisplayDevicesA"])];
    let mut data = vec![0u8; 2 * SIZE as usize];
    data[..4].copy_from_slice(&SIZE.to_le_bytes());
    data[SIZE as usize..SIZE as usize + 4].copy_from_slice(&SIZE.to_le_bytes());
    program(imports, &data, |a, l| {
        a.push(0)?;
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(0))?;
        // DeviceName is at 4.
        a.push(0)?;
        a.push(l.at(SIZE) as i32)?;
        a.push(number as i32)?;
        a.push(l.at(4) as i32)?;
        a.call(l.import(0))?;
        a.shl(eax, 7)?;
        a.movzx(ecx, byte_ptr(l.at(SIZE + byte)))?;
        a.and(ecx, 0x7F)?;
        a.or(eax, ecx)?;
        a.ret()
    })
}

#[test]
fn enum_display_devices_finds_the_monitor_on_the_adapter() {
    // The monitor is device 0 of the adapter, with the adapter's
    // StateFlags (at 164) as on Windows 98 SE, 15h: bit 0 is
    // DISPLAY_DEVICE_ACTIVE. It is named "\\.\Display1\Monitor1" (the
    // 'M' at 17, the '1' at 24) and described as "Default Monitor" (the
    // 'D' at 36).
    assert_eq!(
        run(Win98Se, "monitor_flags", display_device_on_adapter(0, 164)).0,
        0x80 | 0x15
    );
    assert_eq!(
        run(Win98Se, "monitor_name", display_device_on_adapter(0, 17)).0,
        0x80 | b'M'
    );
    assert_eq!(
        run(Win98Se, "monitor_number", display_device_on_adapter(0, 24)).0,
        0x80 | b'1'
    );
    assert_eq!(
        run(Win98Se, "monitor_string", display_device_on_adapter(0, 36)).0,
        0x80 | b'D'
    );
    // There is one monitor: device 1 fails and leaves the structure.
    assert_eq!(
        run(Win98Se, "monitor_1", display_device_on_adapter(1, 4)).0,
        0
    );
}

/// A program that calls ChangeDisplaySettingsExA with no DEVMODE for the
/// device named in its data, with `window` and `flags`, and ends with
/// the result's low byte.
fn change_display_settings_ex(device: &str, window: i32, flags: i32) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("USER32.DLL", &["ChangeDisplaySettingsExA"])];
    let mut data = device.as_bytes().to_vec();
    data.push(0);
    program(imports, &data, |a, l| {
        a.push(0)?;
        a.push(flags)?;
        a.push(window)?;
        a.push(0)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.ret()
    })
}

#[test]
fn change_display_settings_ex_takes_the_adapters_name() {
    // The desktop's mode again: DISP_CHANGE_SUCCESSFUL. Another device:
    // DISP_CHANGE_BADPARAM, -5. Windows 98 SE gives -5 too for a window,
    // which must be NULL, and for CDS_VIDEOPARAMETERS (20h).
    let own = "\\\\.\\DISPLAY1";
    let cdsex = |test, device, window, flags| {
        let program = change_display_settings_ex(device, window, flags);
        run(Win98Se, test, program).0
    };
    assert_eq!(cdsex("cdsex_own", own, 0, 0), 0);
    assert_eq!(cdsex("cdsex_other", "\\\\.\\Display2", 0, 0), 0xFB);
    assert_eq!(cdsex("cdsex_window", own, 1, 0), 0xFB);
    assert_eq!(cdsex("cdsex_video", own, 0, 0x20), 0xFB);
}

#[test]
fn enum_display_monitors_calls_back_for_the_screen() {
    let imports: &[(&str, &[&str])] = &[("USER32.DLL", &["EnumDisplayMonitors"])];
    let exe = program(imports, &[0; 0x40], |a, l| {
        // The callback's code, which the call skips, its address pushed.
        let mut over = a.create_label();
        a.call(over)?;
        // callback(monitor, hdc, rect, data)
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(dword_ptr(l.at(0)), eax)?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(eax, dword_ptr(eax + 12))?;
        a.mov(dword_ptr(l.at(4)), eax)?;
        a.mov(eax, dword_ptr(esp + 16))?;
        a.mov(dword_ptr(l.at(8)), eax)?;
        a.mov(eax, 1)?;
        a.ret_1(16)?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        a.push(0x55)?;
        a.push(eax)?;
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(0))?;
        // The result, the monitor, the rectangle's bottom and the data.
        a.xor(ebx, ebx)?;
        a.cmp(eax, 1)?;
        a.sete(bl)?;
        a.cmp(dword_ptr(l.at(0)), MONITOR as i32)?;
        a.sete(cl)?;
        a.shl(cl, 1)?;
        a.or(bl, cl)?;
        a.cmp(dword_ptr(l.at(4)), 480)?;
        a.sete(cl)?;
        a.shl(cl, 2)?;
        a.or(bl, cl)?;
        a.cmp(dword_ptr(l.at(8)), 0x55)?;
        a.sete(cl)?;
        a.shl(cl, 3)?;
        a.or(bl, cl)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    assert_eq!(run(Win98Se, "enum_monitors", exe).0, 0xF);
}

#[test]
fn the_interlocked_functions_of_windows_98_work() {
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &["InterlockedCompareExchange", "InterlockedExchangeAdd"],
    )];
    let mut data = 5u32.to_le_bytes().to_vec();
    data.resize(0x10, 0);
    let exe = program(imports, &data, |a, l| {
        // 5 is there: 9 goes in. 7 isn't: nothing changes.
        a.push(5)?;
        a.push(9)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.mov(ebx, eax)?;
        a.push(7)?;
        a.push(1)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.shl(eax, 4)?;
        a.or(ebx, eax)?;
        a.push(3)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(1))?;
        // The old values 5 and 9 and 9, and the variable at 12.
        a.cmp(eax, 9)?;
        a.jne(0)?;
        a.cmp(ebx, 0x95)?;
        a.jne(0)?;
        a.mov(eax, dword_ptr(l.at(0)))?;
        a.ret()
    });
    assert_eq!(run(Win98Se, "interlocked", exe).0, 12);
}

#[test]
fn get_disk_free_space_ex_gives_bytes() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetDiskFreeSpaceExA"])];
    let exe = || {
        program(imports, &[0; 0x40], |a, l| {
            a.push(l.at(0x20) as i32)?;
            a.push(l.at(0x10) as i32)?;
            a.push(l.at(0) as i32)?;
            a.push(0)?;
            a.call(l.import(0))?;
            // TRUE, a total of some bytes, and the free bytes the same
            // for the caller as for all.
            a.mov(ecx, dword_ptr(l.at(0x10)))?;
            a.or(ecx, dword_ptr(l.at(0x14)))?;
            a.setne(cl)?;
            a.and(al, cl)?;
            a.mov(ecx, dword_ptr(l.at(0)))?;
            a.cmp(ecx, dword_ptr(l.at(0x20)))?;
            a.sete(cl)?;
            a.and(al, cl)?;
            a.movzx(eax, al)?;
            a.ret()
        })
    };
    // Windows 95 OSR2 has it as well.
    assert_eq!(run(Win98Se, "disk_free_ex", exe()).0, 1);
    assert_eq!(run(Win95, "disk_free_ex", exe()).0, 1);
}

/// A setup checks a whole install against the free space, so a folder
/// hard disk has more room under the built-in Windows than DOS's fake
/// 1 GB: about 3.75 GB when empty. GetDiskFreeSpaceExA gives it all.
/// GetDiskFreeSpaceA gives it as Windows 95 and 98 do, through INT 21h
/// AH=36h's 16-bit numbers: 65535 clusters of 32 KB, just under 2 GB.
#[test]
fn a_folder_hard_disk_has_room_for_an_install() {
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &["GetDiskFreeSpaceA", "GetDiskFreeSpaceExA"],
    )];
    let mut data = vec![0u8; 0x40];
    data.extend_from_slice(b"C:\\\0");
    let exe = program(imports, &data, |a, l| {
        // Sectors per cluster, bytes per sector, free and total clusters.
        a.push(l.at(0x0C) as i32)?;
        a.push(l.at(0x08) as i32)?;
        a.push(l.at(0x04) as i32)?;
        a.push(l.at(0) as i32)?;
        a.push(l.at(0x40) as i32)?;
        a.call(l.import(0))?;
        a.cmp(eax, 0)?;
        a.je(0)?;
        a.cmp(dword_ptr(l.at(0)), 64)?;
        a.jne(0)?;
        a.cmp(dword_ptr(l.at(0x04)), 512)?;
        a.jne(0)?;
        a.cmp(dword_ptr(l.at(0x0C)), 0xFFFF)?;
        a.jne(0)?;
        a.cmp(dword_ptr(l.at(0x08)), 0xFFFF)?;
        a.jne(0)?;
        // GetDiskFreeSpaceExA's free bytes: under 3.75 GB by what T.EXE
        // takes, with nothing above 4 GB.
        a.push(0)?;
        a.push(0)?;
        a.push(l.at(0x10) as i32)?;
        a.push(l.at(0x40) as i32)?;
        a.call(l.import(1))?;
        a.cmp(eax, 0)?;
        a.je(0)?;
        a.cmp(dword_ptr(l.at(0x14)), 0)?;
        a.jne(0)?;
        a.mov(eax, dword_ptr(l.at(0x10)))?;
        a.cmp(eax, 0xEFF0_0000u32 as i32)?;
        a.jb(0)?;
        a.cmp(eax, 0xF000_0000u32 as i32)?;
        a.ja(0)?;
        a.mov(eax, 1)?;
        a.ret()
    });
    assert_eq!(run(Win98Se, "disk_room", exe).0, 1);
}

#[test]
fn get_file_attributes_ex_gives_the_size() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetFileAttributesExA"])];
    let mut data = b"Long File Name.dat\0".to_vec();
    data.resize(0x20, 0);
    data.resize(0x60, 0xCC);
    let exe = program(imports, &data, |a, l| {
        a.push(l.at(0x20) as i32)?;
        a.push(0)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.test(eax, eax)?;
        a.je(0)?;
        // nFileSizeLow, after the attributes and three times.
        a.mov(eax, dword_ptr(l.at(0x20 + 32)))?;
        a.ret()
    });
    let file = ("Long File Name.dat", vec![7u8; 77]);
    assert_eq!(run_with(Win98Se, "attributes_ex", exe, &[file]).0, 77);
}

/// Windows 98's KERNEL32 exports GetFileAttributesExW as one of its
/// Unicode stubs: it fails with ERROR_CALL_NOT_IMPLEMENTED (120) and
/// returns FALSE. A program that imports it loads there; Windows 95 has
/// no such export.
#[test]
fn get_file_attributes_ex_w_is_a_stub_of_windows_98() {
    let imports: &[(&str, &[&str])] =
        &[("KERNEL32.DLL", &["GetFileAttributesExW", "GetLastError"])];
    let mut data = b"a\0b\0\0\0".to_vec();
    data.resize(0x20, 0);
    data.resize(0x60, 0xCC);
    let exe = || {
        program(imports, &data, |a, l| {
            let mut succeeded = a.create_label();
            a.push(l.at(0x20) as i32)?;
            a.push(0)?;
            a.push(l.at(0) as i32)?;
            a.call(l.import(0))?;
            a.test(eax, eax)?;
            a.jne(succeeded)?;
            a.call(l.import(1))?;
            a.ret()?;
            a.set_label(&mut succeeded)?;
            a.mov(eax, 0xFF)?;
            a.ret()
        })
    };
    assert_eq!(run(Win98Se, "attributes_ex_w", exe()).0, 120);
    assert_eq!(run(Win98, "attributes_ex_w", exe()).0, 120);
    let (code, text) = run(Win95, "attributes_ex_w", exe());
    assert_ne!(code, 120);
    assert!(text.contains("GetFileAttributesExW"), "{text}");
}

/// Windows 98 SE's GetCharABCWidthsFloatA and GetCharABCWidthsFloatW
/// are stubs: they fail with ERROR_CALL_NOT_IMPLEMENTED (120) for a
/// screen DC's font and leave the buffer as it was
/// (fixtures/probe-get-char-abc-widths-float). Smart Steps 3rd Grade
/// calls the A one on its title screen.
#[test]
fn get_char_abc_widths_float_is_a_stub_of_windows_98() {
    let imports: &[(&str, &[&str])] = &[
        ("USER32.DLL", &["GetDC"]),
        (
            "GDI32.DLL",
            &["GetCharABCWidthsFloatA", "GetCharABCWidthsFloatW"],
        ),
        ("KERNEL32.DLL", &["GetLastError"]),
    ];
    let data = vec![0x55u8; 0x40];
    let exe = program(imports, &data, |a, l| {
        a.push(0)?;
        a.call(l.import(0))?;
        a.mov(esi, eax)?;
        for f in [1, 2] {
            a.push(l.at(0) as i32)?;
            a.push(0x43)?;
            a.push(0x41)?;
            a.push(esi)?;
            a.call(l.import(f))?;
            a.test(eax, eax)?;
            a.jne(0)?;
            a.call(l.import(3))?;
            a.cmp(eax, 120)?;
            a.jne(0)?;
            a.cmp(dword_ptr(l.at(0)), 0x5555_5555)?;
            a.jne(0)?;
            a.cmp(dword_ptr(l.at(0x20)), 0x5555_5555)?;
            a.jne(0)?;
        }
        a.mov(eax, 7)?;
        a.ret()
    });
    assert_eq!(run(Win98Se, "abc_float", exe).0, 7);
}

#[test]
fn get_long_path_name_gives_the_long_names() {
    let imports: &[(&str, &[&str])] =
        &[("KERNEL32.DLL", &["GetShortPathNameA", "GetLongPathNameA"])];
    let mut data = b"Long File Name.dat\0".to_vec();
    data.resize(0x100, 0);
    let exe = program(imports, &data, |a, l| {
        a.push(0x40)?;
        a.push(l.at(0x40) as i32)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.push(0x40)?;
        a.push(l.at(0x80) as i32)?;
        a.push(l.at(0x40) as i32)?;
        a.call(l.import(1))?;
        // The length, 18, and its first and last letters.
        a.mov(ebx, eax)?;
        a.cmp(byte_ptr(l.at(0x80)), b'L' as i32)?;
        a.jne(0)?;
        a.cmp(byte_ptr(l.at(0x80 + 17)), b't' as i32)?;
        a.jne(0)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let file = ("Long File Name.dat", vec![1u8; 3]);
    assert_eq!(run_with(Win98Se, "long_path", exe, &[file]).0, 18);
}

/// A program that asks to restart Windows, and ends with 9 if the call
/// comes back.
fn restarts_windows() -> Vec<u8> {
    const EWX_REBOOT: i32 = 2;
    let imports: &[(&str, &[&str])] = &[("USER32.DLL", &["ExitWindowsEx"])];
    program(imports, &[0u8; 0x10], |a, l| {
        a.push(0)?;
        a.push(EWX_REBOOT)?;
        a.call(l.import(0))?;
        a.mov(eax, 9)?;
        a.ret()
    })
}

#[test]
fn exit_windows_ex_ends_the_program() {
    assert_eq!(run(Win98Se, "restart", restarts_windows()).0, 0);
}

/// A program that adds its command line and a line break to C:\RAN.TXT,
/// and ends with 5.
fn notes_its_command_line() -> Vec<u8> {
    const GENERIC_WRITE: i32 = 0x4000_0000;
    const OPEN_ALWAYS: i32 = 4;
    const FILE_END: i32 = 2;
    let kernel32 = [
        "GetCommandLineA",
        "lstrlenA",
        "CreateFileA",
        "SetFilePointer",
        "WriteFile",
        "CloseHandle",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &kernel32)];
    let mut data = b"C:\\RAN.TXT\0".to_vec();
    data.resize(0x20, 0);
    data.extend_from_slice(b"\r\n");
    data.resize(0x40, 0);
    program(imports, &data, |a, l| {
        a.call(l.import(0))?;
        a.mov(esi, eax)?;
        a.push(esi)?;
        a.call(l.import(1))?;
        a.mov(edi, eax)?;
        a.push(0)?;
        a.push(0x80)?;
        a.push(OPEN_ALWAYS)?;
        a.push(0)?;
        a.push(0)?;
        a.push(GENERIC_WRITE)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(2))?;
        a.mov(ebx, eax)?;
        a.push(FILE_END)?;
        a.push(0)?;
        a.push(0)?;
        a.push(ebx)?;
        a.call(l.import(3))?;
        for (at, len) in [(None, None), (Some(0x20), Some(2))] {
            a.push(0)?;
            a.push(l.at(0x30) as i32)?;
            match len {
                Some(len) => a.push(len)?,
                None => a.push(edi)?,
            }
            match at {
                Some(at) => a.push(l.at(at) as i32)?,
                None => a.push(esi)?,
            }
            a.push(ebx)?;
            a.call(l.import(4))?;
        }
        a.push(ebx)?;
        a.call(l.import(5))?;
        a.mov(eax, 5)?;
        a.ret()
    })
}

/// WinExec drops the blanks before a program's name, so the program
/// doesn't get them from GetCommandLineA, and then finds no name in
/// quotes and none with a blank in its path, which it finds without
/// blanks in front (fixtures/probe-command-line, on Windows 98 SE). LEGO
/// Creator: Knights' Kingdom's setup starts DirectX Media's package with
/// a space first, and the package then missed its options.
#[test]
fn blanks_before_a_programs_name_are_dropped() {
    const LINES: [&[u8]; 6] = [
        b"  R.EXE  -a b \0",
        b"\tR.EXE\t-c\0",
        b" \"C:\\R.EXE\" -d\0",
        b" C:\\A B\\R.EXE -e\0",
        b"C:\\A B\\R.EXE -f\0",
        b"\"C:\\R.EXE\" -g\0",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["WinExec", "Sleep"])];
    let mut data = Vec::new();
    for line in LINES {
        data.extend_from_slice(line);
        data.resize(data.len().next_multiple_of(0x20), 0);
    }
    // The exit code has a bit for each line whose program started.
    let caller = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        for i in 0..LINES.len() as u32 {
            let mut failed = a.create_label();
            a.push(1)?;
            a.push(l.at(i * 0x20) as i32)?;
            a.call(l.import(0))?;
            a.cmp(eax, 31)?;
            a.jbe(failed)?;
            a.or(ebx, 1 << i)?;
            a.push(200)?;
            a.call(l.import(1))?;
            a.set_label(&mut failed)?;
        }
        a.mov(eax, ebx)?;
        a.ret()
    });
    let files = [
        ("T.EXE", caller),
        ("R.EXE", notes_its_command_line()),
        ("A B/R.EXE", notes_its_command_line()),
    ];
    let base = boot_scratch("blanks_before_name", &files);
    assert_eq!(run_in(&base, "T.EXE"), 0b11_0011, "the lines whose program started");
    let ran = fs::read_to_string(base.join("RAN.TXT")).unwrap();
    let lines: Vec<&str> = ran.lines().collect();
    assert_eq!(
        lines,
        [
            "R.EXE  -a b ",
            "R.EXE\t-c",
            "\"C:\\A B\\R.EXE\" -f",
            "\"C:\\R.EXE\" -g"
        ]
    );
}

/// A command line of blanks only is a bad path name to CreateProcessA,
/// and WinExec returns 0 for it (fixtures/probe-command-line, on Windows
/// 98 SE).
#[test]
fn a_command_line_of_blanks_starts_nothing() {
    const INFO: u32 = 0x10;
    const PROCESS: u32 = 0x60;
    let names = &["CreateProcessA", "GetLastError", "WinExec"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0; 0x80];
    data[..2].copy_from_slice(b"  ");
    data[INFO as usize] = 68;
    let caller = program(imports, &data, |a, l| {
        a.push(l.at(PROCESS) as i32)?;
        a.push(l.at(INFO) as i32)?;
        for _ in 0..6 {
            a.push(0)?;
        }
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.call(l.import(1))?;
        a.mov(ebx, eax)?;
        a.push(1)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(2))?;
        a.shl(eax, 8)?;
        a.or(eax, ebx)?;
        a.ret()
    });
    let base = boot_scratch("blank_command_line", &[("T.EXE", caller)]);
    assert_eq!(run_in(&base, "T.EXE"), 161, "WinExec's result and the error");
}

/// A program that CreateProcessA starts by its name alone gets its full
/// path from GetCommandLineA, in quotes when it has a blank
/// (fixtures/probe-command-line, on Windows 98 SE).
#[test]
fn a_program_started_without_a_command_line_gets_its_path() {
    const NAMES: [&[u8]; 4] = [
        b"C:\\R.EXE\0",
        b"C:\\A B\\R.EXE\0",
        b"R.EXE\0",
        b"A B\\R.EXE\0",
    ];
    const INFO: u32 = 0x80;
    const PROCESS: u32 = 0xD0;
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["CreateProcessA", "Sleep"])];
    let mut data = Vec::new();
    for name in NAMES {
        data.extend_from_slice(name);
        data.resize(data.len().next_multiple_of(0x20), 0);
    }
    data.resize(0xE0, 0);
    data[INFO as usize] = 68;
    // The exit code has a bit for each program that started.
    let caller = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        for i in 0..NAMES.len() as u32 {
            let mut failed = a.create_label();
            a.push(l.at(PROCESS) as i32)?;
            a.push(l.at(INFO) as i32)?;
            for _ in 0..7 {
                a.push(0)?;
            }
            a.push(l.at(i * 0x20) as i32)?;
            a.call(l.import(0))?;
            a.test(eax, eax)?;
            a.je(failed)?;
            a.or(ebx, 1 << i)?;
            a.push(200)?;
            a.call(l.import(1))?;
            a.set_label(&mut failed)?;
        }
        a.mov(eax, ebx)?;
        a.ret()
    });
    let files = [
        ("T.EXE", caller),
        ("R.EXE", notes_its_command_line()),
        ("A B/R.EXE", notes_its_command_line()),
    ];
    let base = boot_scratch("no_command_line", &files);
    assert_eq!(run_in(&base, "T.EXE"), 0b1111, "the programs that started");
    let ran = fs::read_to_string(base.join("RAN.TXT")).unwrap();
    assert_eq!(
        ran.lines().collect::<Vec<_>>(),
        [
            "C:\\R.EXE",
            "\"C:\\A B\\R.EXE\"",
            "C:\\R.EXE",
            "\"C:\\A B\\R.EXE\""
        ]
    );
}

/// CreateProcessA completes the program name it is given from the current
/// directory alone, adds no ".EXE", and gives error 5 for a directory
/// and 1157 for a file without an extension, where a name in the command
/// line is looked for in the program's own directory first
/// (fixtures/probe-application-name, on Windows 98 SE). Sydney 2000's
/// SETUP.EXE goes to the CD's DISK1 and starts the "setup.exe" there, and
/// started itself again without end.
#[test]
fn a_program_given_by_name_is_looked_for_in_the_current_directory_only() {
    // The names, and whether each is the command line.
    const NAMES: [(&[u8], bool); 10] = [
        (b"R.EXE\0", false),
        (b"R.EXE\0", true),
        (b"DEEP\\R.EXE\0", false),
        (b"R\0", false),
        (b"ROOT.EXE\0", false),
        (b"W.EXE\0", false),
        (b"C:R.EXE\0", false),
        (b"DEEP\0", false),
        (b"PLAIN\0", false),
        (b"PLAIN.\0", true),
    ];
    const INFO: u32 = 0x140;
    const PROCESS: u32 = 0x190;
    const FOLDER: u32 = 0x1A0;
    let names = &["CreateProcessA", "Sleep", "SetCurrentDirectoryA", "GetLastError"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = Vec::new();
    for (name, _) in NAMES {
        data.extend_from_slice(name);
        data.resize(data.len().next_multiple_of(0x20), 0);
    }
    data.resize(0x1B0, 0);
    data[INFO as usize] = 68;
    data[FOLDER as usize..][..7].copy_from_slice(b"C:\\SUB\0");
    // The exit code is the low byte of the errors' sum.
    let caller = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        a.push(l.at(FOLDER) as i32)?;
        a.call(l.import(2))?;
        for (i, (_, in_line)) in (0u32..).zip(NAMES) {
            let (mut failed, mut next) = (a.create_label(), a.create_label());
            let name = l.at(i * 0x20) as i32;
            a.push(l.at(PROCESS) as i32)?;
            a.push(l.at(INFO) as i32)?;
            for _ in 0..6 {
                a.push(0)?;
            }
            a.push(if in_line { name } else { 0 })?;
            a.push(if in_line { 0 } else { name })?;
            a.call(l.import(0))?;
            a.test(eax, eax)?;
            a.je(failed)?;
            a.push(200)?;
            a.call(l.import(1))?;
            a.jmp(next)?;
            a.set_label(&mut failed)?;
            a.call(l.import(3))?;
            a.add(ebx, eax)?;
            a.set_label(&mut next)?;
            a.nop()?;
        }
        a.mov(eax, ebx)?;
        a.ret()
    });
    let files = [
        ("T.EXE", caller),
        ("R.EXE", notes_its_command_line()),
        ("ROOT.EXE", notes_its_command_line()),
        ("WINDOWS/W.EXE", notes_its_command_line()),
        ("SUB/R.EXE", notes_its_command_line()),
        ("SUB/PLAIN", notes_its_command_line()),
        ("SUB/DEEP/R.EXE", notes_its_command_line()),
    ];
    let base = boot_scratch("application_name", &files);
    // R, ROOT.EXE, W.EXE and C:R.EXE aren't found, DEEP is a directory,
    // and PLAIN has no extension either way.
    let errors = 4 * 2 + 5 + 2 * 1157;
    assert_eq!(run_in(&base, "T.EXE"), errors as u8, "the errors' sum");
    let ran = fs::read_to_string(base.join("RAN.TXT")).unwrap();
    let lines: Vec<&str> = ran.lines().collect();
    assert_eq!(lines, ["C:\\SUB\\R.EXE", "R.EXE", "C:\\SUB\\DEEP\\R.EXE"]);
}

/// ShellExecuteA and MSVCRT.DLL's _spawnl and _spawnlp don't look in the
/// program's own directory, C:\APP: the current one comes first, _spawnl
/// looks nowhere else, and _spawnlp goes on to PATH, which has C:\ here,
/// and to C:\WINDOWS, which Windows 98 SE's PATH has
/// (fixtures/probe-application-name, on Windows 98 SE). The second
/// current directory has a semicolon in its name, which separates the
/// directories in PATH.
#[test]
fn shellexecute_and_spawn_skip_the_programs_own_directory() {
    for (test, folder) in [("spawn_names", "SUB"), ("spawn_names_semicolon", "S;B")] {
        shellexecute_and_spawn_in(test, folder);
    }
}

fn shellexecute_and_spawn_in(test: &str, folder: &str) {
    const FOLDER: u32 = 0x80;
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["SetCurrentDirectoryA", "Sleep"]),
        ("SHELL32.DLL", &["ShellExecuteA"]),
        ("MSVCRT.DLL", &["_spawnl", "_spawnlp"]),
    ];
    let mut data = Vec::new();
    let current = format!("C:\\{folder}");
    for name in ["R.EXE", "OWN.EXE", "W.EXE", "P.EXE", current.as_str()] {
        data.extend_from_slice(name.as_bytes());
        data.push(0);
        data.resize(data.len().next_multiple_of(0x20), 0);
    }
    let (r, own, w, p) = (0, 0x20, 0x40, 0x60);
    let (spawnl, spawnlp) = (3, 4);
    // The exit code has a bit for each call that started its program.
    let caller = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        a.push(l.at(FOLDER) as i32)?;
        a.call(l.import(0))?;
        for (bit, name) in [(1, r), (2, own)] {
            let mut failed = a.create_label();
            for argument in [1, 0, 0, l.at(name) as i32, 0, 0] {
                a.push(argument)?;
            }
            a.call(l.import(2))?;
            a.cmp(eax, 32)?;
            a.jbe(failed)?;
            a.or(ebx, bit)?;
            a.push(200)?;
            a.call(l.import(1))?;
            a.set_label(&mut failed)?;
            a.nop()?;
        }
        let calls = [
            (4, spawnl, r),
            (8, spawnl, own),
            (0x10, spawnl, w),
            (0x20, spawnlp, own),
            (0x40, spawnlp, w),
            (0x80, spawnlp, p),
        ];
        for (bit, function, name) in calls {
            let mut failed = a.create_label();
            // (_P_WAIT, name, name, NULL) gives the program's exit code.
            for argument in [0, l.at(name) as i32, l.at(name) as i32, 0] {
                a.push(argument)?;
            }
            a.call(l.import(function))?;
            a.add(esp, 16)?;
            a.cmp(eax, 5)?;
            a.jne(failed)?;
            a.or(ebx, bit)?;
            a.set_label(&mut failed)?;
            a.nop()?;
        }
        a.mov(eax, ebx)?;
        a.ret()
    });
    let current_r = format!("{folder}/R.EXE");
    let files = [
        ("APP/T.EXE", caller),
        ("APP/R.EXE", notes_its_command_line()),
        ("APP/OWN.EXE", notes_its_command_line()),
        ("WINDOWS/W.EXE", notes_its_command_line()),
        ("P.EXE", notes_its_command_line()),
        (current_r.as_str(), notes_its_command_line()),
    ];
    let base = boot_scratch(test, &files);
    let code = run_in(&base, "APP\\T.EXE");
    // ShellExecuteA and _spawnl of R, _spawnlp of W and P.
    assert_eq!(code, 0xC5, "{folder}: the calls that started a program");
    let ran = fs::read_to_string(base.join("RAN.TXT")).unwrap();
    let line = format!("\"C:\\{folder}\\R.EXE\" ");
    assert_eq!(ran.lines().next(), Some(line.as_str()));
}

/// _spawnl of a name without an extension finds the batch file of that
/// name, which starts if argv[0] names it with its extension, as
/// COMMAND.COM runs what the command line names: B.BAT with argv[0] C.BAT
/// runs C.BAT, and argv[0] "B" or "argv0" starts nothing
/// (fixtures/probe-application-name, lines.c, on Windows 98 SE).
#[test]
fn a_batch_file_starts_only_with_a_line_that_names_one() {
    let imports: &[(&str, &[&str])] = &[("MSVCRT.DLL", &["_spawnl"])];
    let mut data = Vec::new();
    for text in ["B", "one", "B.BAT", "argv0", "C.BAT"] {
        data.extend_from_slice(text.as_bytes());
        data.push(0);
        data.resize(data.len().next_multiple_of(0x10), 0);
    }
    let (name, one, full, argv0, other) = (0, 0x10, 0x20, 0x30, 0x40);
    // The exit code has a bit for each call that started the batch file.
    let caller = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        let calls = [
            (1, name, full),
            (2, name, name),
            (4, full, argv0),
            (8, full, other),
        ];
        for (bit, path, first) in calls {
            let mut failed = a.create_label();
            // (_P_WAIT, path, first, "one", NULL).
            a.push(0)?;
            for argument in [one, first, path] {
                a.push(l.at(argument) as i32)?;
            }
            a.push(0)?;
            a.call(l.import(0))?;
            a.add(esp, 20)?;
            a.cmp(eax, -1)?;
            a.je(failed)?;
            a.or(ebx, bit)?;
            a.set_label(&mut failed)?;
            a.nop()?;
        }
        a.mov(eax, ebx)?;
        a.ret()
    });
    let files = [
        ("T.EXE", caller),
        ("B.BAT", b"@echo B %1>>C:\\RAN.TXT\r\n".to_vec()),
        ("C.BAT", b"@echo C %1>>C:\\RAN.TXT\r\n".to_vec()),
    ];
    let base = boot_scratch("batch_line", &files);
    assert_eq!(run_in(&base, "T.EXE"), 9, "the calls that started one");
    let ran = fs::read_to_string(base.join("RAN.TXT")).unwrap();
    let ran: Vec<&str> = ran.lines().map(str::trim_end).collect();
    assert_eq!(ran, ["B one", "C one"]);
}

/// ShellExecuteA with a directory that isn't there starts a program that
/// it finds in the Windows directory in the root of the missing one's
/// drive, and a DOS program without parameters gets an empty command tail
/// (fixtures/probe-application-name, lines.c, on Windows 98 SE).
#[test]
fn shellexecute_starts_a_dos_program_in_the_root_for_a_missing_directory() {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["SetCurrentDirectoryA", "Sleep"]),
        ("SHELL32.DLL", &["ShellExecuteA"]),
    ];
    let mut data = Vec::new();
    for text in ["C:\\SUB", "TAIL.COM", "C:\\NONE"] {
        data.extend_from_slice(text.as_bytes());
        data.resize(data.len().next_multiple_of(0x10), 0);
    }
    let caller = program(imports, &data, |a, l| {
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        for argument in [1, l.at(0x20) as i32, 0, l.at(0x10) as i32, 0, 0] {
            a.push(argument)?;
        }
        a.call(l.import(2))?;
        a.mov(ebx, eax)?;
        a.push(2000)?;
        a.call(l.import(1))?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    // Writes the length byte of its command tail to TAIL.TXT in the
    // current directory.
    let mut tail = vec![
        0xB4, 0x3C, 0x33, 0xC9, 0xBA, 0x1A, 0x01, 0xCD, 0x21, 0x8B, 0xD8, 0xB4, 0x40, 0xB9, 0x01,
        0x00, 0xBA, 0x80, 0x00, 0xCD, 0x21, 0xB4, 0x4C, 0xCD, 0x21, 0x90,
    ];
    tail.extend_from_slice(b"TAIL.TXT\0");
    let files = [
        ("T.EXE", caller),
        ("SUB/HERE.TXT", Vec::new()),
        ("WINDOWS/TAIL.COM", tail),
    ];
    let base = boot_scratch("missing_directory", &files);
    assert!(run_in(&base, "T.EXE") > 32, "TAIL.COM starts");
    assert_eq!(fs::read(base.join("TAIL.TXT")).unwrap(), [0]);
}

/// What a setup program leaves for the next boot: WININIT.INI's renames
/// and deletes, and RunOnce commands in the three keys a boot runs, each
/// running R.EXE, with one command whose program isn't there.
fn boot_work() -> Vec<(&'static str, Vec<u8>)> {
    let wininit = b"[Other]\r\nNUL=C:\\KEEP.TXT\r\n\r\n[rename]\r\nNUL=C:\\OLD.TMP\r\n\
        C:\\WINDOWS\\SYSTEM\\Q.DLL=C:\\WINDOWS\\SYSTEM\\Q.NEW\r\nC:\\NEW.DLL=C:\\NEW.TMP\r\n";
    let registry = "REGEDIT4\r\n\r\n\
        [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce]\r\n\
        \"first\"=\"C:\\\\R.EXE lm\"\r\n\"missing\"=\"C:\\\\NOWHERE.EXE x\"\r\n\r\n\
        [HKEY_USERS\\.Default\\Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce]\r\n\
        \"user\"=\"R.EXE cu\"\r\n\r\n\
        [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\RunServicesOnce]\r\n\
        \"service\"=\"C:\\\\R.EXE services\"\r\n";
    vec![
        ("R.EXE", notes_its_command_line()),
        ("REGISTRY.REG", registry.as_bytes().to_vec()),
        ("WINDOWS/WININIT.INI", wininit.to_vec()),
        ("WINDOWS/SYSTEM/Q.DLL", b"old".to_vec()),
        ("WINDOWS/SYSTEM/Q.NEW", b"new".to_vec()),
        ("OLD.TMP", b"x".to_vec()),
        ("KEEP.TXT", b"x".to_vec()),
        ("NEW.TMP", b"new".to_vec()),
    ]
}

/// Run `exe` from the folder `base`, as drive C:, to its end: its exit
/// code.
fn run_in(base: &std::path::Path, exe: &str) -> u8 {
    run_machine(base, exe).errorlevel
}

/// `run_in`, giving the machine, back at the prompt.
fn run_machine(base: &std::path::Path, exe: &str) -> Box<Cpu> {
    let mut cpu = Cpu::new(base.to_path_buf());
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.version = Win98Se;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable(exe, None));
    for _ in 0..1000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            crate::assert_ended_by_itself(&cpu);
            return cpu;
        }
    }
    panic!("{} didn't end: {:?}", exe, printed(&cpu));
}

/// A folder for the test `name` with `files`, which may be in folders.
fn boot_scratch(name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let base = scratch(name, &[]);
    for (file, bytes) in files {
        let path = base.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    base
}

/// Check that the boot's work in `boot_work` is done: the renames and
/// deletes, WININIT.INI renamed, the commands run in the boot's order
/// before `last`, and their values gone from the registry.
fn check_boot_done(base: &std::path::Path, last: Option<&str>) {
    let windows = base.join("WINDOWS");
    assert!(!base.join("OLD.TMP").exists());
    assert!(base.join("KEEP.TXT").exists(), "only [rename] counts");
    let system = windows.join("SYSTEM");
    assert_eq!(fs::read(system.join("Q.DLL")).unwrap(), b"new");
    assert!(!system.join("Q.NEW").exists());
    assert_eq!(fs::read(base.join("NEW.DLL")).unwrap(), b"new");
    assert!(!base.join("NEW.TMP").exists());
    assert!(!windows.join("WININIT.INI").exists());
    assert!(windows.join("WININIT.BAK").exists());
    let ran = fs::read_to_string(base.join("RAN.TXT")).unwrap();
    let mut lines: Vec<&str> = ran.lines().collect();
    if let Some(last) = last {
        assert!(lines.pop().unwrap().ends_with(last), "{:?}", ran);
    }
    assert_eq!(lines, ["C:\\R.EXE services", "C:\\R.EXE lm", "R.EXE cu"]);
    let registry = rust_dos::dosstr::from_bytes(&fs::read(base.join("REGISTRY.REG")).unwrap());
    for name in ["first", "missing", "user", "service"] {
        assert!(!registry.contains(&format!("\"{}\"", name)), "{}", registry);
    }
    assert!(registry.contains("CurrentVersion\\RunOnce]"));
}

#[test]
fn a_restart_does_the_work_left_for_the_boot() {
    let mut files = boot_work();
    files.push(("T.EXE", restarts_windows()));
    let base = boot_scratch("boot_restart", &files);
    // DOS gets the exit code of the program that asked for the restart,
    // not R.EXE's 5.
    assert_eq!(run_in(&base, "T.EXE"), 0);
    check_boot_done(&base, None);
}

#[test]
fn a_session_starts_with_the_work_left_for_the_boot() {
    let base = boot_scratch("boot_session", &boot_work());
    // R.EXE itself is the program DOS starts, and it runs last.
    assert_eq!(run_in(&base, "R.EXE"), 5);
    check_boot_done(&base, Some("R.EXE "));
    // The work is done once: the next session has none.
    fs::remove_file(base.join("RAN.TXT")).unwrap();
    assert_eq!(run_in(&base, "R.EXE"), 5);
    let ran = fs::read_to_string(base.join("RAN.TXT")).unwrap();
    assert_eq!(ran.lines().count(), 1, "{:?}", ran);
}

/// DirectX 8.1's and 9.0c's setups leave RunOnce commands that have
/// STREAMCI.DLL register their broadcast codecs at the next boot:
/// `rundll32.exe streamci,StreamingDeviceSetup <device>,GLOBAL,<class>,
/// <inf>,<section>`. Without the DLL, RUNDLL32 stopped the boot with a
/// box for each. Here the first line names an INF of ours, the second
/// one that isn't there and the third has a sixth field. Windows 98 SE
/// registers the first two devices' interfaces, writes the section into
/// the first's Device Parameters, and registers nothing for the third
/// (fixtures/probe-streamci-setup). The fourth line's section deletes
/// Device Parameters with an `HKR` DelReg line before its AddReg lines,
/// which then have no key to write to; what Windows 98 SE does there
/// wasn't probed (#4892), and here the install mustn't write to a
/// deleted key, nor to the next key made in its place (HKLM\Software\T).
#[test]
fn streamci_registers_the_codecs_that_directx_leaves_for_the_boot() {
    let registry = "REGEDIT4\r\n\r\n\
        [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce]\r\n\
        \"T0\"=\"rundll32.exe streamci,StreamingDeviceSetup \
        {0D51C1A0-0001-4C11-9A00-000000000001},GLOBAL,\
        {6A1B2C3D-4E5F-4A6B-8C7D-9E0F1A2B3C4D},C:\\\\WINDOWS\\\\INF\\\\T.INF,Codec\"\r\n\
        \"T1\"=\"rundll32.exe streamci,StreamingDeviceSetup \
        {0D51C1A0-0001-4C11-9A00-000000000002},GLOBAL,\
        {6A1B2C3D-4E5F-4A6B-8C7D-9E0F1A2B3C4D},C:\\\\WINDOWS\\\\INF\\\\NONE.INF,Codec\"\r\n\
        \"T2\"=\"rundll32.exe streamci,StreamingDeviceSetup \
        {0D51C1A0-0001-4C11-9A00-000000000003},GLOBAL,\
        {6A1B2C3D-4E5F-4A6B-8C7D-9E0F1A2B3C4D},C:\\\\WINDOWS\\\\INF\\\\T.INF,Codec,more\"\r\n\
        \"T3\"=\"rundll32.exe streamci,StreamingDeviceSetup \
        {0D51C1A0-0001-4C11-9A00-000000000004},GLOBAL,\
        {6A1B2C3D-4E5F-4A6B-8C7D-9E0F1A2B3C4D},C:\\\\WINDOWS\\\\INF\\\\T.INF,Gone\"\r\n";
    let inf = b"[Version]\r\nsignature=\"$CHICAGO$\"\r\n\r\n\
        [Codec]\r\nAddReg=Codec.AddReg\r\n\r\n\
        [Gone]\r\nAddReg=Gone.AddReg,Codec.AddReg\r\nDelReg=Gone.DelReg\r\n\r\n\
        [Gone.DelReg]\r\nHKR\r\n\r\n\
        [Gone.AddReg]\r\nHKLM,Software\\T,V,,1\r\n\r\n\
        [Codec.AddReg]\r\nHKR,,CLSID,,%Proxy%\r\nHKR,,FriendlyName,,\"T Codec\"\r\n\
        HKR,,Merit,1,00,00,60,00\r\n\r\n\
        [Strings]\r\nProxy=\"{17CCA71B-ECD7-11D0-B908-00A0C9223196}\"\r\n";
    let files = [
        ("T.EXE", restarts_windows()),
        ("REGISTRY.REG", registry.as_bytes().to_vec()),
        ("WINDOWS/INF/T.INF", inf.to_vec()),
    ];
    let base = boot_scratch("streamci_boot", &files);
    assert_eq!(run_in(&base, "T.EXE"), 0);
    let saved = rust_dos::dosstr::from_bytes(&fs::read(base.join("REGISTRY.REG")).unwrap());
    let class = "{6a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d}";
    let parent = format!(
        "[HKEY_LOCAL_MACHINE\\System\\CurrentControlSet\\Control\\DeviceClasses\\\
         {class}\\##.#0000000000000000#{class}"
    );
    let first = format!("{parent}\\#{{0d51c1a0-0001-4c11-9a00-000000000001}}&GLOBAL");
    let lines: Vec<&str> = saved.lines().collect();
    // The lines of the key `key`, up to the next key's.
    let key = |key: &str| -> Option<Vec<&str>> {
        let at = lines.iter().position(|l| *l == format!("{key}]"))?;
        Some(
            lines[at + 1..]
                .iter()
                .take_while(|l| !l.starts_with('['))
                .copied()
                .collect(),
        )
    };
    let values = key(&parent).expect(&saved);
    assert!(values.contains(&"\"DeviceInstance\"=\"ROOT\\\\SWENUM\\\\0000\""));
    let link = key(&first).expect(&saved);
    assert!(link.contains(
        &"\"SymbolicLink\"=\"\\\\\\\\.\\\\0000000000000000#{6a1b2c3d-4e5f-4a6b-8c7d-\
           9e0f1a2b3c4d}\\\\{0d51c1a0-0001-4c11-9a00-000000000001}&GLOBAL\""
    ));
    let params = key(&format!("{first}\\Device Parameters")).expect(&saved);
    assert!(params.contains(&"\"CLSID\"=\"{17CCA71B-ECD7-11D0-B908-00A0C9223196}\""));
    assert!(params.contains(&"\"FriendlyName\"=\"T Codec\""));
    assert!(params.contains(&"\"Merit\"=hex:00,00,60,00"), "{params:?}");
    // No INF, no Device Parameters; a sixth field, no interface.
    let second = format!("{parent}\\#{{0d51c1a0-0001-4c11-9a00-000000000002}}&GLOBAL");
    assert!(key(&second).is_some());
    assert!(key(&format!("{second}\\Device Parameters")).is_none());
    assert!(!saved.contains("000000000003"), "{saved}");
    // The fourth's interface, linked, and its Device Parameters gone.
    let fourth = format!("{parent}\\#{{0d51c1a0-0001-4c11-9a00-000000000004}}&GLOBAL");
    let control = key(&format!("{fourth}\\Control")).expect(&saved);
    assert!(control.contains(&"\"Linked\"=dword:00000001"));
    assert!(key(&format!("{fourth}\\Device Parameters")).is_none());
    let t = key("[HKEY_LOCAL_MACHINE\\Software\\T").expect(&saved);
    assert_eq!(t[0], "\"V\"=\"1\"", "{saved}");
    assert!(t[1..].iter().all(|l| l.is_empty()), "{saved}");
}

/// A program that makes C:\WINDOWS the current directory.
fn changes_directory() -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["SetCurrentDirectoryA"])];
    let mut data = b"C:\\WINDOWS\0".to_vec();
    data.resize(0x10, 0);
    program(imports, &data, |a, l| {
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.mov(eax, 0)?;
        a.ret()
    })
}

/// A program that writes its current directory to C:\DIR.TXT.
fn notes_its_directory() -> Vec<u8> {
    const GENERIC_WRITE: i32 = 0x4000_0000;
    const CREATE_ALWAYS: i32 = 2;
    let kernel32 = [
        "GetCurrentDirectoryA",
        "CreateFileA",
        "WriteFile",
        "CloseHandle",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &kernel32)];
    let mut data = b"C:\\DIR.TXT\0".to_vec();
    data.resize(0x80, 0);
    program(imports, &data, |a, l| {
        a.push(l.at(0x20) as i32)?;
        a.push(0x40)?;
        a.call(l.import(0))?;
        a.mov(edi, eax)?;
        a.push(0)?;
        a.push(0x80)?;
        a.push(CREATE_ALWAYS)?;
        a.push(0)?;
        a.push(0)?;
        a.push(GENERIC_WRITE)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(1))?;
        a.mov(ebx, eax)?;
        a.push(0)?;
        a.push(l.at(0x70) as i32)?;
        a.push(edi)?;
        a.push(l.at(0x20) as i32)?;
        a.push(ebx)?;
        a.call(l.import(2))?;
        a.push(ebx)?;
        a.call(l.import(3))?;
        a.mov(eax, 0)?;
        a.ret()
    })
}

#[test]
fn the_program_dos_started_keeps_its_directory_after_the_commands() {
    let registry = "REGEDIT4\r\n\r\n\
        [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce]\r\n\
        \"cd\"=\"C:\\\\CD.EXE\"\r\n";
    let files = [
        ("CD.EXE", changes_directory()),
        ("D.EXE", notes_its_directory()),
        ("REGISTRY.REG", registry.as_bytes().to_vec()),
    ];
    let base = boot_scratch("boot_directory", &files);
    assert_eq!(run_in(&base, "D.EXE"), 0);
    let registry = rust_dos::dosstr::from_bytes(&fs::read(base.join("REGISTRY.REG")).unwrap());
    assert!(!registry.contains("\"cd\""), "the command ran: {}", registry);
    // CD.EXE's directory was its own: D.EXE starts in DOS's, the root.
    assert_eq!(fs::read_to_string(base.join("DIR.TXT")).unwrap(), "C:\\");
}

/// A program that starts C:\CD.EXE and then C:\D.EXE, in `directory`
/// if it isn't empty (CreateProcessA's lpCurrentDirectory), waiting for
/// each to end. It ends with what GetCurrentDirectoryA then gives, the
/// length of its own current directory.
fn starts_both(directory: &str) -> Vec<u8> {
    let kernel32 = [
        "CreateProcessA",
        "WaitForSingleObject",
        "GetCurrentDirectoryA",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &kernel32)];
    const STARTUP: u32 = 0x80;
    const INFO: u32 = 0xD0;
    const BUFFER: u32 = 0xE0;
    let mut data = vec![0u8; 0x120];
    data[..10].copy_from_slice(b"C:\\CD.EXE\0");
    data[0x20..0x29].copy_from_slice(b"C:\\D.EXE\0");
    data[0x40..0x40 + directory.len()].copy_from_slice(directory.as_bytes());
    // STARTUPINFOA's cb.
    data[STARTUP as usize] = 68;
    program(imports, &data, |a, l| {
        for (exe, dir) in [(0, 0), (0x20, if directory.is_empty() { 0 } else { 0x40 })] {
            a.push(l.at(INFO) as i32)?;
            a.push(l.at(STARTUP) as i32)?;
            a.push(if dir == 0 { 0 } else { l.at(dir) as i32 })?;
            for _ in 0..5 {
                a.push(0)?;
            }
            a.push(0)?;
            a.push(l.at(exe) as i32)?;
            a.call(l.import(0))?;
            a.push(-1)?;
            a.push(dword_ptr(l.at(INFO)))?;
            a.call(l.import(1))?;
        }
        a.push(l.at(BUFFER) as i32)?;
        a.push(0x40)?;
        a.call(l.import(2))?;
        a.ret()
    })
}

#[test]
fn a_process_keeps_its_directory_when_its_child_changes_its_own() {
    // Each Win32 process has its own current directory, which a process
    // it starts begins with: CD.EXE's move to C:\WINDOWS is its own, so
    // D.EXE, started after it ended, starts in the program's, C:\. The
    // program is still there too (3 is the length of "C:\").
    let files = [
        ("P.EXE", starts_both("")),
        ("CD.EXE", changes_directory()),
        ("D.EXE", notes_its_directory()),
    ];
    let base = boot_scratch("own_directory", &files);
    assert_eq!(run_in(&base, "P.EXE"), 3);
    assert_eq!(fs::read_to_string(base.join("DIR.TXT")).unwrap(), "C:\\");
}

#[test]
fn a_process_starts_in_the_directory_create_process_names() {
    // lpCurrentDirectory is the child's current directory, and the
    // parent's stays as it was.
    let files = [
        ("P.EXE", starts_both("C:\\SUB")),
        ("CD.EXE", changes_directory()),
        ("D.EXE", notes_its_directory()),
        ("SUB/KEEP.TXT", Vec::new()),
    ];
    let base = boot_scratch("start_directory", &files);
    assert_eq!(run_in(&base, "P.EXE"), 3);
    assert_eq!(fs::read_to_string(base.join("DIR.TXT")).unwrap(), "C:\\SUB");
}

#[test]
fn the_prompt_keeps_its_directory_after_a_windows_program() {
    // A Windows program started from a DOS box on Windows 98 has a
    // current directory of its own: the prompt is still at C:\ after
    // CD.EXE moved to C:\WINDOWS.
    let base = boot_scratch("prompt_directory", &[("CD.EXE", changes_directory())]);
    let cpu = run_machine(&base, "CD.EXE");
    assert_eq!(cpu.bus.disk.get_current_directory(), "");
}

/// A setup program that leaves work for the next boot, a file to delete
/// in WININIT.INI and a RunOnce command, then ends the session with
/// ExitWindowsEx(`flags`). It ends with 9 if the call comes back.
fn leaves_work_and_exits_windows(flags: i32) -> Vec<u8> {
    const HKEY_LOCAL_MACHINE: i32 = 0x8000_0002_u32 as i32;
    const REG_SZ: i32 = 1;
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["WritePrivateProfileStringA"]),
        (
            "ADVAPI32.DLL",
            &["RegCreateKeyA", "RegSetValueExA", "RegCloseKey"],
        ),
        ("USER32.DLL", &["ExitWindowsEx"]),
    ];
    let mut data = Vec::new();
    for (at, text) in [
        (0x00, &b"rename"[..]),
        (0x10, b"NUL"),
        (0x20, b"C:\\LATER.TMP"),
        (0x40, b"WININIT.INI"),
        (0x60, b"Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce"),
        (0xA0, b"later"),
        (0xB0, b"C:\\R.EXE later"),
    ] {
        data.resize(at, 0);
        data.extend_from_slice(text);
        data.push(0);
    }
    data.resize(0x100, 0);
    program(imports, &data, |a, l| {
        for at in [0x40, 0x20, 0x10, 0x00] {
            a.push(l.at(at) as i32)?;
        }
        a.call(l.import(0))?;
        a.push(l.at(0xD0) as i32)?;
        a.push(l.at(0x60) as i32)?;
        a.push(HKEY_LOCAL_MACHINE)?;
        a.call(l.import(1))?;
        a.push(15)?;
        a.push(l.at(0xB0) as i32)?;
        a.push(REG_SZ)?;
        a.push(0)?;
        a.push(l.at(0xA0) as i32)?;
        a.push(dword_ptr(l.at(0xD0)))?;
        a.call(l.import(2))?;
        a.push(dword_ptr(l.at(0xD0)))?;
        a.call(l.import(3))?;
        a.push(0)?;
        a.push(flags)?;
        a.call(l.import(4))?;
        a.mov(eax, 9)?;
        a.ret()
    })
}

#[test]
fn a_restart_runs_what_the_session_left_for_it() {
    const EWX_REBOOT: i32 = 2;
    let files = [
        ("T.EXE", leaves_work_and_exits_windows(EWX_REBOOT)),
        ("R.EXE", notes_its_command_line()),
        ("LATER.TMP", b"x".to_vec()),
    ];
    let base = boot_scratch("boot_left_restart", &files);
    assert_eq!(run_in(&base, "T.EXE"), 0);
    assert!(!base.join("LATER.TMP").exists());
    assert!(base.join("WINDOWS").join("WININIT.BAK").exists());
    let ran = fs::read_to_string(base.join("RAN.TXT")).unwrap();
    assert_eq!(ran, "C:\\R.EXE later\r\n");
    let registry = rust_dos::dosstr::from_bytes(&fs::read(base.join("REGISTRY.REG")).unwrap());
    assert!(!registry.contains("\"later\""), "{}", registry);
}

#[test]
fn a_shutdown_leaves_the_work_for_the_next_session() {
    const EWX_SHUTDOWN: i32 = 1;
    let files = [
        ("T.EXE", leaves_work_and_exits_windows(EWX_SHUTDOWN)),
        ("R.EXE", notes_its_command_line()),
        ("LATER.TMP", b"x".to_vec()),
    ];
    let base = boot_scratch("boot_left_shutdown", &files);
    assert_eq!(run_in(&base, "T.EXE"), 0);
    let wininit = base.join("WINDOWS").join("WININIT.INI");
    assert!(wininit.exists(), "a shutdown doesn't boot");
    assert!(base.join("LATER.TMP").exists());
    assert!(!base.join("RAN.TXT").exists());
    // The next session, as in a later run of the emulator, boots first.
    assert_eq!(run_in(&base, "R.EXE"), 5);
    assert!(!wininit.exists());
    assert!(!base.join("LATER.TMP").exists());
    let ran = fs::read_to_string(base.join("RAN.TXT")).unwrap();
    let lines: Vec<&str> = ran.lines().collect();
    assert_eq!(lines.len(), 2, "{:?}", ran);
    assert_eq!(lines[0], "C:\\R.EXE later");
}

/// A program that ends with 7 when the DLL `dll` is a file of the system
/// directory (1), loads (2) and has `function` (4).
fn finds_system_dll(dll: &str, function: &str) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &["GetFileAttributesA", "LoadLibraryA", "GetProcAddress"],
    )];
    let mut data = format!("C:\\WINDOWS\\SYSTEM\\{}\0", dll).into_bytes();
    data.resize(0x40, 0);
    data.extend_from_slice(format!("{}\0", dll).as_bytes());
    data.resize(0x60, 0);
    data.extend_from_slice(format!("{}\0", function).as_bytes());
    program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.cmp(eax, -1)?;
        a.setne(bl)?;
        a.push(l.at(0x40) as i32)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        let mut done = a.create_label();
        a.jz(done)?;
        a.or(ebx, 2)?;
        a.push(l.at(0x60) as i32)?;
        a.push(eax)?;
        a.call(l.import(2))?;
        a.test(eax, eax)?;
        a.jz(done)?;
        a.or(ebx, 4)?;
        a.set_label(&mut done)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

/// One call of `asks_msacm32`: the function, its arguments, what it
/// returns, and what the program's output variable holds after it.
struct AcmCall(&'static str, &'static [i32], i32, Option<i32>);

/// Stand-ins in a call's arguments for the addresses of `asks_msacm32`'s
/// data, a handle no driver or stream has, and an address that isn't
/// memory the program has.
const OUT: i32 = -1;
const FORMAT: i32 = -2;
const HANDLE: i32 = 0x1234;
const UNMAPPED: i32 = 0x10;

/// acmStreamOpen's arguments: the first to convert, the second to ask if
/// a conversion can be done.
const STREAM: &[i32] = &[OUT, 0, FORMAT, FORMAT, 0, 0, 0, 0];
const STREAM_QUERY: &[i32] = &[0, 0, FORMAT, FORMAT, 0, 0, 0, 1];
const STREAM_OF_DRIVER: &[i32] = &[OUT, HANDLE, FORMAT, FORMAT, 0, 0, 0, 0];
const STREAM_NO_OUT: &[i32] = &[0, 0, FORMAT, FORMAT, 0, 0, 0, 0];
const STREAM_BAD_OUT: &[i32] = &[UNMAPPED, 0, FORMAT, FORMAT, 0, 0, 0, 0];
const STREAM_NO_FORMATS: &[i32] = &[OUT, 0, 0, 0, 0, 0, 0, 0];

/// What MSACM32's code answers with no drivers but the PCM converter and
/// the two ADPCM codecs Windows installs, read from the code of Windows
/// 98 SE's 4.03.1998: acmMetrics counts those three drivers, and
/// MAX_SIZE_FORMAT is MS ADPCM's size, so programs that size a buffer by
/// it run. A PCM to PCM stream opens, as the PCM converter opens it, and
/// its handle is the output. acmFormatEnumA, acmFormatTagEnumA and
/// acmFormatTagDetailsA check the arguments first.
const ACM_CALLS: &[AcmCall] = &[
    AcmCall("acmMetrics", &[0, 50, OUT], 0, Some(50)),
    AcmCall("acmMetrics", &[0, 51, OUT], 512, Some(0)),
    AcmCall("acmMetrics", &[0, 1, OUT], 0, Some(3)),
    AcmCall("acmMetrics", &[0, 24, OUT], 0, Some(0)),
    AcmCall("acmMetrics", &[0, 30, OUT], 5, Some(-1)),
    AcmCall("acmMetrics", &[0, 100, OUT], 5, Some(0)),
    // The object goes first, then the metric, then the output.
    AcmCall("acmMetrics", &[HANDLE, 7, 0], 5, None),
    AcmCall("acmMetrics", &[0, 7, 0], 8, None),
    AcmCall("acmMetrics", &[0, 50, 0], 11, None),
    AcmCall("acmMetrics", &[0, 50, UNMAPPED], 11, None),
    AcmCall("acmStreamOpen", STREAM, 0, None),
    AcmCall("acmStreamOpen", STREAM_QUERY, 0, None),
    AcmCall("acmStreamOpen", STREAM_OF_DRIVER, 5, Some(0)),
    AcmCall("acmStreamOpen", STREAM_NO_OUT, 11, None),
    AcmCall("acmStreamOpen", STREAM_BAD_OUT, 11, None),
    AcmCall("acmStreamOpen", STREAM_NO_FORMATS, 11, Some(0)),
    AcmCall("acmStreamSize", &[HANDLE, 0, OUT, 0], 5, Some(0)),
    AcmCall("acmDriverOpen", &[OUT, HANDLE, 0], 5, Some(0)),
    AcmCall("acmDriverEnum", &[0, 0, 0], 11, None),
    AcmCall("acmDriverPriority", &[0, 0, 0x1_0000], 0, None),
    AcmCall("acmDriverPriority", &[0, 0, 0x2_0000], 0, None),
    AcmCall("acmDriverPriority", &[0, 0, 0], 10, None),
    AcmCall("acmDriverPriority", &[HANDLE, 0, 0], 5, None),
    AcmCall("acmFormatEnumA", &[0, 0, 0, 0, 0], 11, None),
    AcmCall("acmFormatTagEnumA", &[0, 0, 0, 0, 0], 11, None),
    AcmCall("acmFilterEnumA", &[0, 0, 0, 0, 0], 0, None),
    AcmCall("acmFormatDetailsA", &[0, 0, 0], 6, None),
    AcmCall("acmFilterDetailsA", &[0, 0, 0], 6, None),
    AcmCall("acmFormatTagDetailsA", &[0, 0, 1], 11, None),
];

/// A program that asks acmMetrics for the largest wave format as Test
/// Drive 4 does, into a variable on its stack, and then makes the calls
/// of `ACM_CALLS`. It ends with 0, with 255 if the question failed, or
/// with the number from 1 of the call that didn't answer as listed.
fn asks_msacm32() -> Vec<u8> {
    let mut names: Vec<&str> = ACM_CALLS.iter().map(|c| c.0).collect();
    names.sort();
    names.dedup();
    let imports: &[(&str, &[&str])] = &[("MSACM32.DLL", &names)];
    // The output variable, then a 22 kHz 8-bit mono PCM format.
    let mut data = vec![0xFFu8; 4];
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&22050u32.to_le_bytes());
    data.extend_from_slice(&22050u32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&8u16.to_le_bytes());
    program(imports, &data, |a, l| {
        let mut failed = a.create_label();
        a.mov(ebx, 255)?;
        a.push(0)?;
        a.push(esp)?;
        a.push(50)?;
        a.push(0)?;
        a.call(l.import(names.iter().position(|n| *n == "acmMetrics").unwrap()))?;
        a.pop(ecx)?;
        a.test(eax, eax)?;
        a.jnz(failed)?;
        a.cmp(ecx, 50)?;
        a.jne(failed)?;
        for (number, call) in ACM_CALLS.iter().enumerate() {
            a.mov(ebx, number as i32 + 1)?;
            a.mov(dword_ptr(l.at(0)), -1)?;
            for &arg in call.1.iter().rev() {
                a.push(match arg {
                    OUT => l.at(0) as i32,
                    FORMAT => l.at(4) as i32,
                    other => other,
                })?;
            }
            a.call(l.import(names.iter().position(|n| *n == call.0).unwrap()))?;
            a.cmp(eax, call.2)?;
            a.jne(failed)?;
            if let Some(value) = call.3 {
                a.cmp(dword_ptr(l.at(0)), value)?;
                a.jne(failed)?;
            }
        }
        a.xor(ebx, ebx)?;
        a.set_label(&mut failed)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

#[test]
fn msacm32_answers_without_codecs() {
    assert_eq!(run(Win98Se, "msacm32", asks_msacm32()).0, 0);
    assert_eq!(run(Win95, "msacm32", asks_msacm32()).0, 0);
}

/// A program that ends with acmGetVersion's minor version.
fn asks_acm_version() -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("MSACM32.DLL", &["acmGetVersion"])];
    program(imports, &[0u8; 4], |a, l| {
        a.call(l.import(0))?;
        a.shr(eax, 16)?;
        a.ret()
    })
}

#[test]
fn msacm32_has_the_version_of_its_windows() {
    assert_eq!(run(Win95, "acm_version", asks_acm_version()).0, 0);
    assert_eq!(run(Win98, "acm_version", asks_acm_version()).0, 3);
    assert_eq!(run(Win98Se, "acm_version", asks_acm_version()).0, 3);
}

/// A program that asks acmFormatTagDetails about format tags as Enemy
/// Nations does, for the largest (`WAVE_FORMAT_UNKNOWN` with
/// `ACM_FORMATTAGDETAILSF_LARGESTSIZE`), then for IMA ADPCM's and an
/// MPEG Layer 3 tag by their tags, the largest again in Unicode, then
/// by index with no driver and for PCM with a handle no driver has. It
/// ends with a bit for each answer that is Windows' with its codecs:
/// 1 for MS ADPCM's numbers, 2 for its name, 4 for IMA ADPCM's numbers,
/// 8 for ACMERR_NOTPOSSIBLE for MPEG Layer 3, 16 for the Unicode name,
/// 32 and 64 for MMSYSERR_INVALHANDLE by index and for the bad handle.
fn asks_format_tags() -> Vec<u8> {
    let names = ["acmFormatTagDetailsA", "acmFormatTagDetailsW"];
    let imports: &[(&str, &[&str])] = &[("MSACM32.DLL", &names)];
    // An ACMFORMATTAGDETAILSW's room, which an A one fits in too.
    program(imports, &[0u8; 120], |a, l| {
        let details = l.at(0) as i32;
        let field = |offset: u32| dword_ptr(l.at(offset));
        let ask = |a: &mut CodeAssembler, cb: i32, tag: i32, flags: i32, w: usize| {
            a.mov(field(0), cb)?;
            a.mov(field(8), tag)?;
            a.push(flags)?;
            a.push(details)?;
            a.push(0)?;
            a.call(l.import(w))
        };
        a.xor(ebx, ebx)?;
        // The largest: MS ADPCM, the second tag of its codec.
        let mut not_ms = a.create_label();
        ask(a, 72, 0, 2, 0)?;
        a.test(eax, eax)?;
        a.jnz(not_ms)?;
        for (offset, value) in [(0, 72), (4, 1), (8, 2), (12, 50), (16, 1), (20, 8)] {
            a.cmp(field(offset), value)?;
            a.jne(not_ms)?;
        }
        a.or(ebx, 1)?;
        a.set_label(&mut not_ms)?;
        // "Microsoft ADPCM": its first and last four characters.
        let mut not_named = a.create_label();
        a.cmp(field(24), i32::from_le_bytes(*b"Micr"))?;
        a.jne(not_named)?;
        a.cmp(field(35), i32::from_le_bytes(*b"DPCM"))?;
        a.jne(not_named)?;
        a.cmp(byte_ptr(l.at(39)), 0)?;
        a.jne(not_named)?;
        a.or(ebx, 2)?;
        a.set_label(&mut not_named)?;
        // IMA ADPCM by its tag.
        let mut not_ima = a.create_label();
        ask(a, 72, 0x11, 1, 0)?;
        a.test(eax, eax)?;
        a.jnz(not_ima)?;
        for (offset, value) in [(4, 1), (8, 0x11), (12, 20), (16, 1), (20, 8)] {
            a.cmp(field(offset), value)?;
            a.jne(not_ima)?;
        }
        a.or(ebx, 4)?;
        a.set_label(&mut not_ima)?;
        // MPEG Layer 3, which no codec of Windows 98 has.
        let mut not_refused = a.create_label();
        ask(a, 72, 0x55, 1, 0)?;
        a.cmp(eax, 512)?;
        a.jne(not_refused)?;
        a.or(ebx, 8)?;
        a.set_label(&mut not_refused)?;
        // The largest in Unicode: "Mi" in its first four bytes.
        let mut not_wide = a.create_label();
        ask(a, 120, 0, 2, 1)?;
        a.test(eax, eax)?;
        a.jnz(not_wide)?;
        a.cmp(field(0), 120)?;
        a.jne(not_wide)?;
        a.cmp(field(24), 0x0069_004D)?;
        a.jne(not_wide)?;
        a.or(ebx, 16)?;
        a.set_label(&mut not_wide)?;
        // By its index, which needs a driver's handle.
        let mut not_index = a.create_label();
        ask(a, 72, 0, 0, 0)?;
        a.cmp(eax, 5)?;
        a.jne(not_index)?;
        a.or(ebx, 32)?;
        a.set_label(&mut not_index)?;
        // A handle that no open driver has, asked for PCM.
        let mut not_handle = a.create_label();
        a.mov(field(0), 72)?;
        a.mov(field(8), 1)?;
        a.push(1)?;
        a.push(details)?;
        a.push(0x1234)?;
        a.call(l.import(0))?;
        a.cmp(eax, 5)?;
        a.jne(not_handle)?;
        a.or(ebx, 64)?;
        a.set_label(&mut not_handle)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

#[test]
fn msacm32_tells_of_its_codecs_format_tags() {
    assert_eq!(run(Win98Se, "format_tags", asks_format_tags()).0, 127);
    assert_eq!(run(Win95, "format_tags", asks_format_tags()).0, 127);
}

/// A program that looks for a format as Enemy Nations does: it calls
/// acmFormatEnumA with no driver, an ACMFORMATDETAILSA whose dwFormatTag
/// is `tag` and whose pwfx, of `room` bytes, holds 4-bit mono at `rate`
/// of that tag, and the flags that match the tag, the channels, the
/// rate and the bits. Its callback counts its calls, sets the variable
/// its instance points to and returns FALSE. It ends with a bit for
/// each answer: 1 for MMSYSERR_NOERROR, 2 for one call, 4 for the
/// variable set, 8 for the format's index (4, 22,050 Hz mono, of MS
/// ADPCM), 16 for the tag, what the codec supports (a codec) and the
/// ANSI size in the structure, 32 for the name's start, 64 for the
/// block of 512 bytes in pwfx, the callback's driver (a codec's handle,
/// which isn't 0) and support (a codec), and 128 for no call.
fn enums_formats(tag: u16, rate: u32, room: u32) -> Vec<u8> {
    // A field's check that passes for any value but 0.
    const NOT_ZERO: i32 = i32::MIN;
    let imports: &[(&str, &[&str])] = &[("MSACM32.DLL", &["acmFormatEnumA"])];
    // The ACMFORMATDETAILSA, pwfx at 0xB0, the variable at 0xF0 and the
    // callback's calls and arguments after it.
    let mut data = vec![0u8; 0x110];
    data[0..4].copy_from_slice(&0x98u32.to_le_bytes());
    data[8..12].copy_from_slice(&(tag as u32).to_le_bytes());
    data[0x14..0x18].copy_from_slice(&room.to_le_bytes());
    data[0xB0..0xB2].copy_from_slice(&tag.to_le_bytes());
    data[0xB2..0xB4].copy_from_slice(&1u16.to_le_bytes());
    data[0xB4..0xB8].copy_from_slice(&rate.to_le_bytes());
    data[0xBE..0xC0].copy_from_slice(&4u16.to_le_bytes());
    program(imports, &data, |a, l| {
        let field = |offset: u32| dword_ptr(l.at(offset));
        a.mov(field(0x10), l.at(0xB0) as i32)?;
        // The callback(driver id, details, instance, support), which
        // the call skips, its address pushed.
        let mut over = a.create_label();
        a.call(over)?;
        a.inc(field(0xF4))?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(field(0xF8), eax)?;
        a.mov(eax, dword_ptr(esp + 16))?;
        a.mov(field(0xFC), eax)?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(eax), 1)?;
        a.xor(eax, eax)?;
        a.ret_1(16)?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        a.push(0x000F_0000)?;
        a.push(l.at(0xF0) as i32)?;
        a.push(eax)?;
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.xor(ebx, ebx)?;
        let checks: &[(u32, &[(u32, i32)])] = &[
            (2, &[(0xF4, 1)]),
            (4, &[(0xF0, 1)]),
            (8, &[(4, 4)]),
            (16, &[(8, tag as i32), (0x0C, 1), (0, 0x98)]),
            (32, &[(0x18, i32::from_le_bytes(*b"22,0"))]),
            (64, &[(0xBC, 512), (0xF8, NOT_ZERO), (0xFC, 1)]),
            (128, &[(0xF4, 0)]),
        ];
        let mut not_ok = a.create_label();
        a.test(eax, eax)?;
        a.jnz(not_ok)?;
        a.or(ebx, 1)?;
        a.set_label(&mut not_ok)?;
        for &(bit, fields) in checks {
            let mut not_this = a.create_label();
            for &(offset, value) in fields {
                if value == NOT_ZERO {
                    a.cmp(field(offset), 0)?;
                    a.je(not_this)?;
                    continue;
                }
                if offset == 0xBC {
                    a.cmp(word_ptr(l.at(offset)), value)?;
                } else {
                    a.cmp(field(offset), value)?;
                }
                a.jne(not_this)?;
            }
            a.or(ebx, bit as i32)?;
            a.set_label(&mut not_this)?;
        }
        a.mov(eax, ebx)?;
        a.ret()
    })
}

#[test]
fn msacm32_lists_its_codecs_formats() {
    // Enemy Nations' sound, MS ADPCM at 22,050 Hz: found.
    let found = enums_formats(2, 22050, 50);
    assert_eq!(run(Win98Se, "format_enum", found).0, 127);
    // No standard format has this rate, and no codec MPEG Layer 3:
    // nothing to call back for, and no error.
    let odd_rate = enums_formats(2, 12345, 50);
    assert_eq!(run(Win98Se, "format_enum_rate", odd_rate).0, 129);
    let mp3 = enums_formats(0x55, 22050, 50);
    assert_eq!(run(Win98Se, "format_enum_mp3", mp3).0, 129);
    // pwfx with no room for the largest format: MMSYSERR_INVALPARAM.
    let small = enums_formats(2, 22050, 20);
    assert_eq!(run(Win98Se, "format_enum_small", small).0, 128);
}

/// acmFormatEnum's flags that list what a source converts to, and what
/// the drivers suggest for it.
const ENUM_CONVERT: u32 = 0x0010_0000;
const ENUM_SUGGEST: u32 = 0x0020_0000;
const ENUM_TAG: u32 = 0x0001_0000;
const ENUM_BITS: u32 = 0x0008_0000;

/// A program that calls acmFormatEnumA with no driver, `flags` and an
/// ACMFORMATDETAILSA whose pwfx, of 50 bytes, holds `source`. Its
/// callback counts its calls and keeps the cbwfx and the rate of the
/// last format it gets. It ends with the count, plus 64 if that cbwfx
/// was 16 (the program's is 50), plus 128 if that rate was 32,000 Hz,
/// or with 255 if the call failed.
fn enums_conversions(flags: u32, source: &[u8]) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("MSACM32.DLL", &["acmFormatEnumA"])];
    // The ACMFORMATDETAILSA, pwfx at 0xB0, and after it the count, the
    // last cbwfx and the last rate.
    let mut data = vec![0u8; 0x120];
    data[0..4].copy_from_slice(&0x98u32.to_le_bytes());
    data[8..10].copy_from_slice(&source[0..2]);
    data[0x14..0x18].copy_from_slice(&50u32.to_le_bytes());
    data[0xB0..0xB0 + source.len()].copy_from_slice(source);
    program(imports, &data, |a, l| {
        let field = |offset: u32| dword_ptr(l.at(offset));
        a.mov(field(0x10), l.at(0xB0) as i32)?;
        // The callback(driver id, details, instance, support), which
        // the call skips, its address pushed.
        let mut over = a.create_label();
        a.call(over)?;
        a.inc(field(0x100))?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(ecx, dword_ptr(eax + 0x14))?;
        a.mov(field(0x104), ecx)?;
        a.mov(eax, dword_ptr(eax + 0x10))?;
        a.mov(ecx, dword_ptr(eax + 4))?;
        a.mov(field(0x108), ecx)?;
        a.mov(eax, 1)?;
        a.ret_1(16)?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        a.push(flags as i32)?;
        a.push(0)?;
        a.push(eax)?;
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.call(l.import(0))?;
        let mut failed = a.create_label();
        let mut not_16 = a.create_label();
        let mut not_32000 = a.create_label();
        a.test(eax, eax)?;
        a.jnz(failed)?;
        a.mov(eax, field(0x100))?;
        a.cmp(field(0x104), 16)?;
        a.jne(not_16)?;
        a.or(eax, 64)?;
        a.set_label(&mut not_16)?;
        a.cmp(field(0x108), 32000)?;
        a.jne(not_32000)?;
        a.or(eax, 128)?;
        a.set_label(&mut not_32000)?;
        a.ret()?;
        a.set_label(&mut failed)?;
        a.mov(eax, 255)?;
        a.ret()
    })
}

/// A PCM WAVEFORMATEX of `channels`, `rate` and `bits`.
fn pcm_source(channels: u16, rate: u32, bits: u16) -> Vec<u8> {
    let align = channels * bits / 8;
    let mut wfx = Vec::new();
    wfx.extend(1u16.to_le_bytes());
    wfx.extend(channels.to_le_bytes());
    wfx.extend(rate.to_le_bytes());
    wfx.extend((rate * align as u32).to_le_bytes());
    wfx.extend(align.to_le_bytes());
    wfx.extend(bits.to_le_bytes());
    wfx.extend(0u16.to_le_bytes());
    wfx
}

/// What Windows 98 SE's drivers list for these, where they are the
/// drivers built in (`fixtures/probe-acm-enum-convert`, results of
/// MS-PCM, Microsoft IMA ADPCM and MS-ADPCM). The built-in codecs don't
/// encode (issue 578), so a PCM source gets the PCM converter's formats.
#[test]
fn msacm32_lists_what_a_format_converts_to() {
    let pcm_8 = pcm_source(1, 11025, 8);
    // The PCM converter's 16 standard formats, its suggestion (the
    // source) among them; the last is 44,100 Hz.
    let convert = enums_conversions(ENUM_CONVERT, &pcm_8);
    assert_eq!(run(Win98Se, "format_enum_convert", convert).0, 16);
    // Only those of 8 bits.
    let bits = enums_conversions(ENUM_CONVERT | ENUM_BITS, &pcm_8);
    assert_eq!(run(Win98Se, "format_enum_convert_bits", bits).0, 8);
    // The converter suggests the source.
    let suggest = enums_conversions(ENUM_SUGGEST, &pcm_8);
    assert_eq!(run(Win98Se, "format_enum_suggest", suggest).0, 1);
    // A rate no standard format has: the 16, then the suggestion of
    // 32,000 Hz, its cbwfx its own 16 bytes.
    let odd_rate = enums_conversions(ENUM_CONVERT, &pcm_source(1, 32000, 16));
    assert_eq!(
        run(Win98Se, "format_enum_convert_rate", odd_rate).0,
        17 + 64 + 128
    );
    // MS ADPCM, 22,050 Hz mono: its codec decodes it to its PCM of that
    // rate and channels in 8 and 16 bits, and suggests 16.
    let mut ms = vec![0u8; 50];
    for (at, value) in [
        (0, 2u32),
        (2, 1),
        (12, 512),
        (14, 4),
        (16, 32),
        (18, 1012),
        (20, 7),
    ] {
        ms[at..at + 2].copy_from_slice(&(value as u16).to_le_bytes());
    }
    ms[4..8].copy_from_slice(&22050u32.to_le_bytes());
    ms[8..12].copy_from_slice(&11155u32.to_le_bytes());
    let coefficients: [i16; 14] = [
        256, 0, 512, -256, 0, 0, 192, 64, 240, 0, 460, -208, 392, -232,
    ];
    for (i, c) in coefficients.iter().enumerate() {
        ms[22 + 2 * i..24 + 2 * i].copy_from_slice(&c.to_le_bytes());
    }
    let adpcm = enums_conversions(ENUM_CONVERT, &ms);
    assert_eq!(run(Win98Se, "format_enum_convert_adpcm", adpcm).0, 2);
    let adpcm = enums_conversions(ENUM_SUGGEST, &ms);
    assert_eq!(run(Win98Se, "format_enum_suggest_adpcm", adpcm).0, 1);
    // At 32,000 Hz, which no standard format has, only the suggestion:
    // 16 bits, cbwfx 16.
    let mut ms_32000 = ms.clone();
    ms_32000[4..8].copy_from_slice(&32000u32.to_le_bytes());
    ms_32000[8..12].copy_from_slice(&16189u32.to_le_bytes());
    let adpcm = enums_conversions(ENUM_CONVERT, &ms_32000);
    assert_eq!(
        run(Win98Se, "format_enum_convert_adpcm_rate", adpcm).0,
        1 + 64 + 128
    );
    // With WFORMATTAG the formats have the source's tag, MS ADPCM, which
    // no codec converts MS ADPCM to: nothing, and no error.
    let tag = enums_conversions(ENUM_CONVERT | ENUM_TAG, &ms);
    assert_eq!(run(Win98Se, "format_enum_convert_tag", tag).0, 0);
    // The same for PCM with no driver: Windows 98 SE asks its IMA ADPCM
    // codec, which lists the PCM it decodes to, none of it from PCM.
    let tag = enums_conversions(ENUM_CONVERT | ENUM_TAG, &pcm_8);
    assert_eq!(run(Win98Se, "format_enum_convert_tag_pcm", tag).0, 0);
    // PCM whose nAvgBytesPerSec isn't its rate times its block align:
    // no driver takes it.
    let mut no_average = pcm_8.clone();
    no_average[8..12].copy_from_slice(&0u32.to_le_bytes());
    let average = enums_conversions(ENUM_CONVERT, &no_average);
    assert_eq!(run(Win98Se, "format_enum_convert_average", average).0, 0);
}

/// A program that imports DCIMAN32.DLL as ActiveMovie's QUARTZ.DLL does,
/// and ends with a bit for each answer that is Windows' on a display
/// driver without DCI: 1 if DCIOpenProvider gives no DC, 2 if
/// DCICreatePrimary fails with DCI_FAIL_UNSUPPORTED and 4 if it clears
/// the surface pointer, 8 if GetDCRegionData sizes the desktop DC's
/// visible region as one rectangle (an RGNDATA of 48 bytes) and 16 if
/// it writes that one, and 32 if GetWindowRegionData sizes the desktop
/// window's the same.
fn asks_dciman32() -> Vec<u8> {
    const DCI_FAIL_UNSUPPORTED: i32 = -4;
    let imports: &[(&str, &[&str])] = &[
        (
            "DCIMAN32.DLL",
            &[
                "DCIOpenProvider",
                "DCICreatePrimary",
                "GetDCRegionData",
                "GetWindowRegionData",
            ],
        ),
        ("USER32.DLL", &["GetDC", "GetDesktopWindow"]),
    ];
    let mut data = vec![0xFFu8; 4];
    data.resize(0x100, 0);
    program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        a.call(l.import(0))?;
        a.test(eax, eax)?;
        let mut provider = a.create_label();
        a.jnz(provider)?;
        a.or(ebx, 1)?;
        a.set_label(&mut provider)?;

        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.call(l.import(1))?;
        a.cmp(eax, DCI_FAIL_UNSUPPORTED)?;
        let mut primary = a.create_label();
        a.jne(primary)?;
        a.or(ebx, 2)?;
        a.set_label(&mut primary)?;
        a.cmp(dword_ptr(l.at(0)), 0)?;
        let mut cleared = a.create_label();
        a.jne(cleared)?;
        a.or(ebx, 4)?;
        a.set_label(&mut cleared)?;

        a.push(0)?;
        a.call(l.import(4))?;
        a.mov(esi, eax)?;
        a.push(0)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(l.import(2))?;
        a.cmp(eax, 48)?;
        let mut sized = a.create_label();
        a.jne(sized)?;
        a.or(ebx, 8)?;
        a.set_label(&mut sized)?;

        a.push(l.at(0x10) as i32)?;
        a.push(0xF0)?;
        a.push(esi)?;
        a.call(l.import(2))?;
        a.cmp(eax, 48)?;
        let mut written = a.create_label();
        a.jne(written)?;
        // One rectangle, of RDH_RECTANGLES, starting at the screen's
        // corner.
        a.cmp(dword_ptr(l.at(0x18)), 1)?;
        a.jne(written)?;
        a.cmp(dword_ptr(l.at(0x14)), 1)?;
        a.jne(written)?;
        a.cmp(dword_ptr(l.at(0x30)), 0)?;
        a.jne(written)?;
        a.or(ebx, 16)?;
        a.set_label(&mut written)?;

        a.call(l.import(5))?;
        a.push(0)?;
        a.push(0)?;
        a.push(eax)?;
        a.call(l.import(3))?;
        a.cmp(eax, 48)?;
        let mut window = a.create_label();
        a.jne(window)?;
        a.or(ebx, 32)?;
        a.set_label(&mut window)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

#[test]
fn dciman32_has_no_provider_and_gives_visible_regions() {
    assert_eq!(run(Win98Se, "dciman32", asks_dciman32()).0, 63);
    assert_eq!(run(Win95, "dciman32", asks_dciman32()).0, 63);
}

#[test]
fn msimg32_dll_comes_with_windows_98() {
    let finds = || finds_system_dll("MSIMG32.DLL", "GradientFill");
    assert_eq!(run(Win95, "msimg32", finds()).0, 0);
    assert_eq!(run(Win98, "msimg32", finds()).0, 7);
    assert_eq!(run(Win98Se, "msimg32", finds()).0, 7);
}

/// SHLWAPI.DLL is part of Windows 98, and of Windows 95 only once
/// Internet Explorer 4 is installed. The built-in Windows 95 has its
/// registry key (src/win32/registry.rs), but not its DLLs.
#[test]
fn shlwapi_dll_comes_with_windows_98() {
    let finds = || finds_system_dll("SHLWAPI.DLL", "PathFindFileNameA");
    assert_eq!(run(Win95, "shlwapi", finds()).0, 0);
    assert_eq!(run(Win98, "shlwapi", finds()).0, 7);
    assert_eq!(run(Win98Se, "shlwapi", finds()).0, 7);
}

/// The UTF-16 of `text`, with a zero after it.
fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(|u| u.to_le_bytes())
        .collect()
}

/// A DLL with nothing but a DllMain and a resource whose type and name
/// are "REGINST".
fn resource_dll() -> Vec<u8> {
    const DLL_BASE: u32 = 0x1000_0000;
    let mut b = Builder::dll(DLL_BASE, "RES.DLL");
    let rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    a.mov(eax, 1).unwrap();
    a.ret_1(12).unwrap();
    let code = a.assemble((DLL_BASE + rva) as u64).unwrap();
    b.section(".text", &code, pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ);
    b.entry(rva);
    b.named_named_resource("REGINST", "REGINST", 0x409, b"[Version]");
    b.build()
}

/// Calls SHLWAPI's ordinals 83 (GetModuleHandleWrapW) and 51
/// (CreateEventWrapW) as msxml3.dll's DllMain does, and 66
/// (FindResourceWrapW) as its DllRegisterServer does; a bit of the exit
/// code for each that returns what Windows 98 SE's does.
fn calls_shlwapi_wrappers() -> Vec<u8> {
    let mut data = vec![0u8; 0xC0];
    data[..13].copy_from_slice(b"KERNEL32.DLL\0");
    data[0x10..0x1C].copy_from_slice(b"SHLWAPI.DLL\0");
    let put = |data: &mut Vec<u8>, at: usize, bytes: &[u8]| {
        data[at..at + bytes.len()].copy_from_slice(bytes)
    };
    put(&mut data, 0x20, &wide("KERNEL32.DLL"));
    put(&mut data, 0x40, &wide("NOSUCH.DLL"));
    put(&mut data, 0x58, &wide("ShlEvent"));
    put(&mut data, 0x70, b"S\0");
    put(&mut data, 0x78, b"RES.DLL\0");
    put(&mut data, 0x80, b"REGINST\0");
    put(&mut data, 0x88, &wide("reginst"));
    put(&mut data, 0x98, &wide("REGINST"));
    put(&mut data, 0xA8, &wide("R"));
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &[
            "ExitProcess",
            "LoadLibraryA",
            "GetProcAddress",
            "GetModuleHandleA",
            "GetLastError",
            "OpenEventA",
            "FindResourceA",
        ],
    )];
    let (exit, load, get_proc, get_module, last_error, open_event) = (0, 1, 2, 3, 4, 5);
    let find_resource = 6;
    program(imports, &data, |a, l| {
        let bit = |a: &mut CodeAssembler, n: u32| -> Result<(), IcedError> {
            a.sete(al)?;
            a.movzx(eax, al)?;
            a.shl(eax, n)?;
            a.or(ebx, eax)
        };
        a.xor(ebx, ebx)?;
        a.push(l.at(0x10) as i32)?;
        a.call(l.import(load))?;
        a.mov(esi, eax)?;
        a.push(83)?;
        a.push(esi)?;
        a.call(l.import(get_proc))?;
        a.mov(edi, eax)?;
        a.test(edi, edi)?;
        let mut end = a.create_label();
        a.je(end)?;
        // 83: GetModuleHandleA of the name, the program's for NULL, and
        // 0 with ERROR_MOD_NOT_FOUND for a module that isn't loaded.
        a.push(l.at(0) as i32)?;
        a.call(l.import(get_module))?;
        a.mov(ebp, eax)?;
        a.push(l.at(0x20) as i32)?;
        a.call(edi)?;
        a.cmp(eax, ebp)?;
        bit(a, 0)?;
        a.push(0)?;
        a.call(edi)?;
        a.cmp(eax, BASE as i32)?;
        bit(a, 1)?;
        a.push(l.at(0x40) as i32)?;
        a.call(edi)?;
        a.test(eax, eax)?;
        bit(a, 2)?;
        a.call(l.import(last_error))?;
        a.cmp(eax, 126)?;
        bit(a, 3)?;
        // 51: an event named by the bytes of the name, "S".
        a.push(51)?;
        a.push(esi)?;
        a.call(l.import(get_proc))?;
        a.test(eax, eax)?;
        a.je(end)?;
        a.push(l.at(0x58) as i32)?;
        a.push(0)?;
        a.push(1)?;
        a.push(0)?;
        a.call(eax)?;
        a.test(eax, eax)?;
        a.setne(al)?;
        a.movzx(eax, al)?;
        a.shl(eax, 4)?;
        a.or(ebx, eax)?;
        a.push(l.at(0x70) as i32)?;
        a.push(0)?;
        a.push(0x1F_0003)?;
        a.call(l.import(open_event))?;
        a.test(eax, eax)?;
        a.setne(al)?;
        a.movzx(eax, al)?;
        a.shl(eax, 5)?;
        a.or(ebx, eax)?;
        // 66: FindResourceA's resource for the names in ANSI, in any
        // case, and 0 where it finds none.
        a.push(66)?;
        a.push(esi)?;
        a.call(l.import(get_proc))?;
        a.test(eax, eax)?;
        a.je(end)?;
        a.mov(edi, eax)?;
        a.push(l.at(0x78) as i32)?;
        a.call(l.import(load))?;
        a.mov(esi, eax)?;
        a.push(l.at(0x80) as i32)?;
        a.push(l.at(0x80) as i32)?;
        a.push(esi)?;
        a.call(l.import(find_resource))?;
        a.mov(ebp, eax)?;
        a.push(l.at(0x98) as i32)?;
        a.push(l.at(0x88) as i32)?;
        a.push(esi)?;
        a.call(edi)?;
        a.test(eax, eax)?;
        a.setne(cl)?;
        a.cmp(eax, ebp)?;
        a.sete(al)?;
        a.and(al, cl)?;
        a.movzx(eax, al)?;
        a.shl(eax, 6)?;
        a.or(ebx, eax)?;
        a.push(l.at(0xA8) as i32)?;
        a.push(l.at(0xA8) as i32)?;
        a.push(esi)?;
        a.call(edi)?;
        a.test(eax, eax)?;
        bit(a, 7)?;
        a.set_label(&mut end)?;
        a.push(ebx)?;
        a.call(l.import(exit))
    })
}

/// SHLWAPI's ordinals 83, 51 and 66, which msxml3.dll calls when
/// Etherlords II's setup registers MSXML 3 (#3891). Windows 98 SE's
/// (fixtures/probe-reginstall): 83 gives what GetModuleHandleA gives for
/// the name in ANSI, and 51 makes an event named by the name's bytes as
/// an ANSI string, so L"ShlEvent" names "S". 66 finds what
/// FindResourceA finds for the names in ANSI.
#[test]
fn shlwapi_wrappers_of_windows_98_se() {
    let dll = [("RES.DLL", resource_dll())];
    let program = calls_shlwapi_wrappers();
    assert_eq!(run_with(Win98Se, "shlwapi_wrappers", program, &dll).0, 0xFF);
}

/// RICHED20.DLL, Rich Edit 2.0, is part of Windows 98 beside Rich Edit
/// 1.0's RICHED32.DLL, which Windows 95 has alone. The built-in one
/// exports no CreateTextServices, so the program ends with 3.
#[test]
fn riched20_dll_comes_with_windows_98() {
    let finds = || finds_system_dll("RICHED20.DLL", "CreateTextServices");
    assert_eq!(run(Win95, "riched20", finds()).0, 0);
    assert_eq!(run(Win98, "riched20", finds()).0, 3);
    assert_eq!(run(Win98Se, "riched20", finds()).0, 3);
}

/// WININET.DLL is part of Windows 98 SE, from Internet Explorer 5, and
/// of Windows 95 only once Internet Explorer is installed. The built-in
/// Windows 95 has its registry key (src/win32/registry.rs), but not its
/// DLLs.
#[test]
fn wininet_dll_comes_with_windows_98() {
    let finds = || finds_system_dll("WININET.DLL", "InternetGetConnectedState");
    assert_eq!(run(Win95, "wininet", finds()).0, 0);
    assert_eq!(run(Win98, "wininet", finds()).0, 7);
    assert_eq!(run(Win98Se, "wininet", finds()).0, 7);
}

/// A program that fills its data with CCh, calls `function` of WININET
/// with `args` (where -1 stands for the data's address, -2 for byte 8 of
/// it), and ends with its result in bit 0, bit 1 set when the flags in
/// the first dword aren't 0, and bit 2 set when byte 8 isn't 0.
fn connected_state(function: &str, args: &[i32]) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("WININET.DLL", &[function])];
    program(imports, &[0xCC; 0x20], |a, l| {
        for &arg in args.iter().rev() {
            match arg {
                -1 => a.push(l.at(0) as i32)?,
                -2 => a.push(l.at(8) as i32)?,
                _ => a.push(arg)?,
            }
        }
        a.call(l.import(0))?;
        a.mov(ebx, eax)?;
        a.and(ebx, 1)?;
        a.cmp(dword_ptr(l.at(0)), 0)?;
        a.setne(al)?;
        a.movzx(eax, al)?;
        a.shl(eax, 1)?;
        a.or(ebx, eax)?;
        a.cmp(byte_ptr(l.at(8)), 0)?;
        a.setne(al)?;
        a.movzx(eax, al)?;
        a.shl(eax, 2)?;
        a.or(eax, ebx)?;
        a.ret()
    })
}

/// The emulated PC has no network card and no dial-up networking, so the
/// built-in WININET finds no connection to the Internet and none set up:
/// InternetGetConnectedState returns FALSE with no flags, as does
/// InternetGetConnectedStateExA (and InternetGetConnectedStateEx, the
/// same function), which gives no connection name either. EA's EReg.exe
/// asks it at the end of Need for Speed Underground 2's setup.
#[test]
fn wininet_finds_no_connection() {
    // Byte 8 isn't the function's: it stays CCh.
    let state = connected_state("InternetGetConnectedState", &[-1, 0]);
    assert_eq!(run(Win98Se, "wininet_state", state).0, 4);
    let without_flags = connected_state("InternetGetConnectedState", &[0, 0]);
    // The data stays as it was.
    assert_eq!(run(Win98Se, "wininet_no_flags", without_flags).0, 6);
    for function in ["InternetGetConnectedStateExA", "InternetGetConnectedStateEx"] {
        let ex = connected_state(function, &[-1, -2, 16, 0]);
        assert_eq!(run(Win98Se, "wininet_ex", ex).0, 0, "{function}");
    }
}

/// Windows 98 SE's InternetGetConnectedStateExA checks its arguments
/// before it writes anything: with a reserved argument that isn't 0 it
/// fails and leaves the flags as they were. A name buffer it can write
/// gets its 0 even when the length given is 0.
#[test]
fn wininet_checks_its_arguments_first() {
    let reserved = connected_state("InternetGetConnectedState", &[-1, 1]);
    assert_eq!(run(Win98Se, "wininet_reserved", reserved).0, 6);
    let ex_reserved = connected_state("InternetGetConnectedStateExA", &[-1, -2, 16, 1]);
    assert_eq!(run(Win98Se, "wininet_ex_reserved", ex_reserved).0, 6);
    let no_length = connected_state("InternetGetConnectedStateExA", &[-1, -2, 0, 0]);
    assert_eq!(run(Win98Se, "wininet_no_length", no_length).0, 0);
}

/// A session opens on a machine with no network, as MFC's
/// CInternetSession opens it in Cyberswine's player (issue 3743), and
/// behaves as Windows 98 SE's does (`fixtures/probe-wininet-offline`):
/// its user agent comes back without its 0, the status callback it had
/// before comes back, a URL of a named server fails with
/// ERROR_INTERNET_NAME_NOT_RESOLVED, and it closes once. The program
/// ends with a bit set for each step that went as on Windows.
#[test]
fn wininet_opens_a_session_with_no_network() {
    let imports: &[(&str, &[&str])] = &[
        (
            "WININET.DLL",
            &[
                "InternetOpenA",
                "InternetQueryOptionA",
                "InternetSetStatusCallback",
                "InternetOpenUrlA",
                "InternetCloseHandle",
            ],
        ),
        ("KERNEL32.DLL", &["GetLastError"]),
    ];
    let mut data = vec![0u8; 0x200];
    data[..10].copy_from_slice(b"Projector\0");
    let url = b"http://www.cyberswine.com/\0";
    data[0x100..0x100 + url.len()].copy_from_slice(url);
    let exe = program(imports, &data, |a, l| {
        // Sets bit `n` of edi when the flags say equal.
        let bit = |a: &mut CodeAssembler, n: u32| -> Result<(), IcedError> {
            a.setz(al)?;
            a.movzx(eax, al)?;
            a.shl(eax, n)?;
            a.or(edi, eax)
        };
        a.xor(edi, edi)?;
        // InternetOpenA("Projector", PRECONFIG, NULL, NULL, 0).
        for arg in [0, 0, 0, 0] {
            a.push(arg)?;
        }
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.mov(esi, eax)?;
        a.cmp(esi, 0x00CC_0004)?;
        bit(a, 0)?;
        // The user agent, 9 bytes and its 0, in 256.
        a.mov(dword_ptr(l.at(0x20)), 256)?;
        a.push(l.at(0x20) as i32)?;
        a.push(l.at(0x40) as i32)?;
        a.push(41)?;
        a.push(esi)?;
        a.call(l.import(1))?;
        a.cmp(eax, 1)?;
        bit(a, 1)?;
        a.cmp(dword_ptr(l.at(0x20)), 9)?;
        bit(a, 2)?;
        // The first callback replaces none, the second the first.
        a.push(0x1234)?;
        a.push(esi)?;
        a.call(l.import(2))?;
        a.test(eax, eax)?;
        bit(a, 3)?;
        a.push(0x5678)?;
        a.push(esi)?;
        a.call(l.import(2))?;
        a.cmp(eax, 0x1234)?;
        bit(a, 4)?;
        // InternetOpenUrlA fails: the server's name isn't resolved.
        for arg in [0, 0, 0, 0] {
            a.push(arg)?;
        }
        a.push(l.at(0x100) as i32)?;
        a.push(esi)?;
        a.call(l.import(3))?;
        a.mov(ebx, eax)?;
        a.call(l.import(5))?;
        a.cmp(eax, 12007)?;
        bit(a, 5)?;
        // It closes once; the second time the handle is invalid.
        a.push(esi)?;
        a.call(l.import(4))?;
        a.cmp(eax, 1)?;
        bit(a, 6)?;
        a.push(esi)?;
        a.call(l.import(4))?;
        a.call(l.import(5))?;
        a.cmp(eax, 6)?;
        bit(a, 7)?;
        a.mov(eax, edi)?;
        a.or(eax, ebx)?;
        a.ret()
    });
    assert_eq!(run(Win98Se, "wininet_session", exe).0, 0xFF);
}

/// SHFOLDER.DLL is part of Windows 98 SE, from Internet Explorer 5, and
/// of Windows 95 only once Internet Explorer 5 or a program's setup has
/// brought it, which the built-in Windows 95 has not.
#[test]
fn shfolder_dll_comes_with_windows_98() {
    let finds = || finds_system_dll("SHFOLDER.DLL", "SHGetFolderPathA");
    assert_eq!(run(Win95, "shfolder", finds()).0, 0);
    assert_eq!(run(Win98, "shfolder", finds()).0, 7);
    assert_eq!(run(Win98Se, "shfolder", finds()).0, 7);
}

/// A program that calls SHGetFolderPathA(NULL, `csidl`, `token`, 0,
/// buffer) and ends with the result's low 7 bits, and bit 7 set when the
/// buffer then holds `expected` (lstrcmpiA).
fn folder_path(csidl: i32, token: i32, expected: &str) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[
        ("SHFOLDER.DLL", &["SHGetFolderPathA"]),
        ("KERNEL32.DLL", &["lstrcmpiA"]),
    ];
    let mut data = expected.as_bytes().to_vec();
    data.push(0);
    data.resize(0x400, 0xCC);
    program(imports, &data, |a, l| {
        a.push(l.at(0x200) as i32)?;
        a.push(0)?;
        a.push(token)?;
        a.push(csidl)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.mov(ebx, eax)?;
        a.and(ebx, 0x7F)?;
        a.push(l.at(0x200) as i32)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        a.setz(al)?;
        a.movzx(eax, al)?;
        a.shl(eax, 7)?;
        a.or(eax, ebx)?;
        a.ret()
    })
}

/// Windows 98 SE's SHGetFolderPathA: the shell's folders from
/// SHGetSpecialFolderPathA; Local AppData, My Pictures and Common
/// AppData from its own table, S_FALSE and no path for one that isn't
/// there unless CSIDL_FLAG_CREATE asks for it to be made; the Windows
/// and System folders; Program Files from the registry; and
/// E_INVALIDARG with no path for a folder it doesn't know (Program
/// Files' Common Files) or a token that isn't 0. Need for Speed
/// Underground 2 imports it.
#[test]
fn shfolder_gives_the_folders_paths() {
    const S_OK_SAME: u8 = 0x80;
    const S_FALSE_EMPTY: u8 = 0x81;
    const E_INVALIDARG_EMPTY: u8 = 0xD7;
    let local = "C:\\WINDOWS\\Local Settings\\Application Data";
    let cases: &[(&str, i32, i32, &str, u8)] = &[
        ("shf_local", 0x1C, 0, "", S_FALSE_EMPTY),
        ("shf_local_create", 0x801C, 0, local, S_OK_SAME),
        (
            "shf_common_appdata",
            0x8023,
            0,
            "C:\\WINDOWS\\All Users\\Application Data",
            S_OK_SAME,
        ),
        ("shf_windows", 0x24, 0, "C:\\WINDOWS", S_OK_SAME),
        ("shf_system", 0x25, 0, "C:\\WINDOWS\\SYSTEM", S_OK_SAME),
        ("shf_progfiles", 0x26, 0, "C:\\Program Files", S_OK_SAME),
        ("shf_personal", 0x05, 0, "C:\\My Documents", S_OK_SAME),
        (
            "shf_pictures",
            0x8027,
            0,
            "C:\\My Documents\\My Pictures",
            S_OK_SAME,
        ),
        ("shf_common_files", 0x2B, 0, "", E_INVALIDARG_EMPTY),
        ("shf_token", 0x24, 1, "", E_INVALIDARG_EMPTY),
    ];
    for &(test, csidl, token, expected, code) in cases {
        let program = folder_path(csidl, token, expected);
        assert_eq!(run(Win98Se, test, program).0, code, "{test}");
    }
}

/// A DLL named SHFOLDER.DLL whose version resource says `ms`.`ls`, for
/// the system folder: only its version is read.
fn shfolder_file(ms: u32, ls: u32) -> Vec<u8> {
    let mut b = Builder::dll(0x7000_0000, "SHFOLDER.DLL");
    // mov eax, 1; ret 12
    let text = b.section(
        ".text",
        &[0xB8, 1, 0, 0, 0, 0xC2, 0x0C, 0x00],
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(text);
    // VS_VERSIONINFO: its header and key, padded to 4 bytes, and a
    // VS_FIXEDFILEINFO of 13 dwords.
    let mut version = Vec::new();
    version.extend_from_slice(&[92, 0, 52, 0, 0, 0]);
    for unit in "VS_VERSION_INFO\0".encode_utf16() {
        version.extend_from_slice(&unit.to_le_bytes());
    }
    version.extend_from_slice(&[0, 0]);
    let fixed = [
        0xFEEF_04BD,
        0x0001_0000,
        ms,
        ls,
        ms,
        ls,
        0x3F,
        0,
        0x4_0004,
        2,
        0,
        0,
        0,
    ];
    for dword in fixed {
        version.extend_from_slice(&u32::to_le_bytes(dword));
    }
    b.resource(16, 1, 0x409, &version);
    b.build()
}

/// SHGetFolderPathA with Windows Installer 1.2's SHFOLDER.DLL
/// (5.0.2919.200) in the system folder, as its setup leaves it: the
/// built-in DLL answers as that version does on Windows 98 SE
/// (`fixtures/probe-shfolder-versions`), with Common Files (2Bh) from the
/// registry, and Common Administrative Tools (2Fh) and Administrative
/// Tools (30h) as S_FALSE with no path until CSIDL_FLAG_CREATE makes them,
/// both inside the shell's Programs folder, which is Common Programs too
/// on the built-in Windows, and a token ignored (`shfp.c` to `shfp3.c`
/// there). Windows Installer stopped Fur Fighters' install with Internal
/// Error 2103 when 30h failed. With Windows 98 SE's own DLL in the system
/// folder, the shown one, the three are E_INVALIDARG
/// (`shfolder_gives_the_folders_paths`). A newer copy beside the program
/// is the one Windows loads, before the system folder's.
#[test]
fn a_newer_shfolder_dll_gives_the_administrative_tools() {
    const S_OK_SAME: u8 = 0x80;
    const S_FALSE_EMPTY: u8 = 0x81;
    const E_INVALIDARG_EMPTY: u8 = 0xD7;
    let tools = "C:\\WINDOWS\\Start Menu\\Programs\\Administrative Tools";
    let installer = shfolder_file(0x0005_0000, 0x0B67_00C8);
    // Windows 98 SE's own version, 5.00.2614.3500, as a file.
    let windows = shfolder_file(0x0005_0000, 0x0A36_0DAC);
    // The test's name, the DLL's file, the CSIDL, the token, the path
    // expected and the exit code.
    type Case<'a> = (&'a str, &'a [u8], i32, i32, &'a str, u8);
    let cases: &[Case] = &[
        (
            "shfn_common_files",
            &installer,
            0x2B,
            0,
            "C:\\Program Files\\Common Files",
            S_OK_SAME,
        ),
        ("shfn_common_tools", &installer, 0x2F, 0, "", S_FALSE_EMPTY),
        (
            "shfn_common_tools_make",
            &installer,
            0x802F,
            0,
            tools,
            S_OK_SAME,
        ),
        ("shfn_tools", &installer, 0x30, 0, "", S_FALSE_EMPTY),
        ("shfn_tools_make", &installer, 0x8030, 0, tools, S_OK_SAME),
        ("shfn_other", &installer, 0x31, 0, "", E_INVALIDARG_EMPTY),
        (
            "shfn_98se_tools",
            &windows,
            0x8030,
            0,
            "",
            E_INVALIDARG_EMPTY,
        ),
        ("shfn_token", &installer, 0x8030, 1, tools, S_OK_SAME),
        ("shfn_98se_token", &windows, 0x24, 1, "", E_INVALIDARG_EMPTY),
    ];
    for &(test, dll, csidl, token, expected, code) in cases {
        let program = folder_path(csidl, token, expected);
        let more = [("WINDOWS/SYSTEM/SHFOLDER.DLL", dll.to_vec())];
        assert_eq!(run_with(Win98Se, test, program, &more).0, code, "{test}");
    }
    let program = folder_path(0x8030, 0, tools);
    let more = [
        ("SHFOLDER.DLL", installer.clone()),
        ("WINDOWS/SYSTEM/SHFOLDER.DLL", windows.clone()),
    ];
    assert_eq!(
        run_with(Win98Se, "shfn_beside", program, &more).0,
        S_OK_SAME
    );
}

/// With Windows Installer 1.2's SHFOLDER.DLL in the system folder,
/// Administrative Tools made with CSIDL_FLAG_CREATE and then removed is
/// S_FALSE with an empty path again when asked without the flag, as on
/// Windows 98 SE (`fixtures/probe-shfolder-versions`, `shfp2.c`, "gone"):
/// looking for it doesn't make the folder again. The exit code is the
/// second call's result's low bits, with 80h for an empty path.
#[test]
fn a_removed_administrative_tools_folder_is_not_made_again() {
    let imports: &[(&str, &[&str])] = &[
        ("SHFOLDER.DLL", &["SHGetFolderPathA"]),
        ("KERNEL32.DLL", &["RemoveDirectoryA"]),
    ];
    let data = vec![0xCC; 0x400];
    let program = program(imports, &data, |a, l| {
        for (csidl, at) in [(0x8030, 0), (0x30, 0x200)] {
            if at != 0 {
                a.push(l.at(0) as i32)?;
                a.call(l.import(1))?;
            }
            a.push(l.at(at) as i32)?;
            a.push(0)?;
            a.push(0)?;
            a.push(csidl)?;
            a.push(0)?;
            a.call(l.import(0))?;
        }
        a.mov(ebx, eax)?;
        a.and(ebx, 0x7F)?;
        a.mov(eax, l.at(0x200) as i32)?;
        a.cmp(byte_ptr(eax), 0)?;
        a.setz(al)?;
        a.movzx(eax, al)?;
        a.shl(eax, 7)?;
        a.or(eax, ebx)?;
        a.ret()
    });
    let installer = shfolder_file(0x0005_0000, 0x0B67_00C8);
    let more = [("WINDOWS/SYSTEM/SHFOLDER.DLL", installer)];
    assert_eq!(run_with(Win98Se, "shfn_gone", program, &more).0, 0x81);
}

/// Windows 95 and 98 both have an NTDLL.DLL with RtlUnwind, which
/// Microsoft's D3DRM.DLL imports (Submarine Titans ships it beside the
/// game), as does DirectX 6.1a's ADVPACK.DLL.
#[test]
fn ntdll_dll_is_there_under_windows_95_and_98() {
    let finds = || finds_system_dll("NTDLL.DLL", "RtlUnwind");
    assert_eq!(run(Win95, "ntdll", finds()).0, 7);
    assert_eq!(run(Win98, "ntdll", finds()).0, 7);
    assert_eq!(run(Win98Se, "ntdll", finds()).0, 7);
}

/// The critical section functions and the interlocked ones of Windows 98
/// SE's KERNEL32, from its code: the program's CRITICAL_SECTION has the
/// type byte 4 and a pointer to the section's object in the shared arena,
/// and InitializeCriticalSection leaves its other bytes as they were. The
/// object has the recursion count at 4, the owner at 8 (its TIB here),
/// the lock count at 10h (1 when free) and the CRITICAL_SECTION at 1Ch.
/// TryEnterCriticalSection is one of the stubs that fail with
/// ERROR_CALL_NOT_IMPLEMENTED. EnterCriticalSection raises an access
/// violation for a CRITICAL_SECTION that wasn't initialized, and goes on
/// when the handler continues. The program ends with the number of the
/// first check that failed, or 0.
#[test]
fn critical_sections_are_windows_98s() {
    let names: &[&str] = &[
        "InitializeCriticalSection",
        "EnterCriticalSection",
        "LeaveCriticalSection",
        "TryEnterCriticalSection",
        "GetLastError",
        "InterlockedIncrement",
        "InterlockedDecrement",
        "InterlockedExchange",
        "InterlockedCompareExchange",
        "InterlockedExchangeAdd",
        "DeleteCriticalSection",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // A CRITICAL_SECTION of AAh bytes at 0, a variable at 20h, a
    // CRITICAL_SECTION of zeros at 40h, the exception's code at 60h.
    let mut data = vec![0xAA; 0x18];
    data.resize(0x20, 0);
    data.extend_from_slice(&5u32.to_le_bytes());
    data.resize(0x80, 0);
    let exe = program(imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let section = l.at(0) as i32;
        let var = l.at(0x20) as i32;
        let zeros = l.at(0x40) as i32;
        let mut fail = a.create_label();
        a.push(section)?;
        a.call(f("InitializeCriticalSection"))?;
        a.mov(ebx, 1)?;
        a.cmp(byte_ptr(l.at(0)), 4)?;
        a.jne(fail)?;
        a.mov(ebx, 2)?;
        a.cmp(byte_ptr(l.at(1)), 0xAA)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(8)), 0xAAAA_AAAAu32 as i32)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(0x14)), 0xAAAA_AAAAu32 as i32)?;
        a.jne(fail)?;
        a.mov(esi, dword_ptr(l.at(4)))?;
        a.mov(ebx, 3)?;
        a.cmp(esi, 0x8000_0000u32 as i32)?;
        a.jb(fail)?;
        a.cmp(esi, 0xC000_0000u32 as i32)?;
        a.jae(fail)?;
        a.mov(ebx, 4)?;
        a.cmp(byte_ptr(esi), 4)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 4), 0)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 8), 0)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 0x10), 1)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 0x1C), section)?;
        a.jne(fail)?;
        // In twice: the count at 2, the thread the owner.
        a.push(section)?;
        a.call(f("EnterCriticalSection"))?;
        a.push(section)?;
        a.call(f("EnterCriticalSection"))?;
        a.mov(ebx, 5)?;
        a.cmp(dword_ptr(esi + 4), 2)?;
        a.jne(fail)?;
        a.mov(eax, dword_ptr(0x18u64).fs())?;
        a.cmp(dword_ptr(esi + 8), eax)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 0x10), -1)?;
        a.jne(fail)?;
        a.push(section)?;
        a.call(f("LeaveCriticalSection"))?;
        a.mov(ebx, 6)?;
        a.cmp(dword_ptr(esi + 4), 1)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 0x10), 0)?;
        a.jne(fail)?;
        a.push(section)?;
        a.call(f("LeaveCriticalSection"))?;
        a.mov(ebx, 7)?;
        a.cmp(dword_ptr(esi + 4), 0)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 8), 0)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 0x10), 1)?;
        a.jne(fail)?;
        a.push(section)?;
        a.call(f("TryEnterCriticalSection"))?;
        a.mov(ebx, 8)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.call(f("GetLastError"))?;
        a.cmp(eax, 120)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 0x10), 1)?;
        a.jne(fail)?;
        // The interlocked functions, from 5.
        a.push(var)?;
        a.call(f("InterlockedIncrement"))?;
        a.mov(ebx, 9)?;
        a.cmp(eax, 6)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(0x20)), 6)?;
        a.jne(fail)?;
        a.push(var)?;
        a.call(f("InterlockedDecrement"))?;
        a.mov(ebx, 10)?;
        a.cmp(eax, 5)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(0x20)), 5)?;
        a.jne(fail)?;
        a.push(3)?;
        a.push(var)?;
        a.call(f("InterlockedExchangeAdd"))?;
        a.mov(ebx, 11)?;
        a.cmp(eax, 5)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(0x20)), 8)?;
        a.jne(fail)?;
        a.push(8)?;
        a.push(1)?;
        a.push(var)?;
        a.call(f("InterlockedCompareExchange"))?;
        a.mov(ebx, 12)?;
        a.cmp(eax, 8)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(0x20)), 1)?;
        a.jne(fail)?;
        a.push(8)?;
        a.push(9)?;
        a.push(var)?;
        a.call(f("InterlockedCompareExchange"))?;
        a.mov(ebx, 13)?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(0x20)), 1)?;
        a.jne(fail)?;
        a.push(7)?;
        a.push(var)?;
        a.call(f("InterlockedExchange"))?;
        a.mov(ebx, 14)?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(0x20)), 7)?;
        a.jne(fail)?;
        // Deleted, the CRITICAL_SECTION stays as it was.
        a.push(section)?;
        a.call(f("DeleteCriticalSection"))?;
        a.mov(ebx, 15)?;
        a.cmp(byte_ptr(l.at(0)), 4)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(4)), esi)?;
        a.jne(fail)?;
        // A handler that keeps the exception's code, initializes the
        // section and continues, whose address the CALL over it pushes.
        let mut over = a.create_label();
        a.call(over)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(eax, dword_ptr(eax))?;
        a.mov(dword_ptr(l.at(0x60)), eax)?;
        a.push(zeros)?;
        a.call(f("InitializeCriticalSection"))?;
        a.xor(eax, eax)?;
        a.ret()?;
        a.set_label(&mut over)?;
        a.push(dword_ptr(0).fs())?;
        a.mov(dword_ptr(0).fs(), esp)?;
        a.push(zeros)?;
        a.call(f("EnterCriticalSection"))?;
        a.pop(dword_ptr(0).fs())?;
        a.add(esp, 4)?;
        a.mov(ebx, 16)?;
        a.cmp(dword_ptr(l.at(0x60)), 0xC000_0005u32 as i32)?;
        a.jne(fail)?;
        a.mov(ebx, 17)?;
        a.mov(eax, dword_ptr(l.at(0x44)))?;
        a.mov(ecx, dword_ptr(0x18u64).fs())?;
        a.cmp(dword_ptr(eax + 8), ecx)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(eax + 4), 1)?;
        a.jne(fail)?;
        a.xor(eax, eax)?;
        a.ret()?;
        a.set_label(&mut fail)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, text) = run(Win98Se, "critical_sections", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// A thread that enters a section another is in waits, counted in the
/// section's lock count, and gets the section when the other leaves it:
/// its owner then, with the count at 1. The program ends with the number
/// of the first check that failed, or 0.
#[test]
fn a_section_left_goes_to_the_thread_waiting_for_it() {
    let names: &[&str] = &[
        "InitializeCriticalSection",
        "EnterCriticalSection",
        "LeaveCriticalSection",
        "CreateThread",
        "Sleep",
        "WaitForSingleObject",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The CRITICAL_SECTION at 0, a flag the thread sets in the section at
    // 20h, the thread's TIB at 24h.
    let exe = program(imports, &[0; 0x40], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let section = l.at(0) as i32;
        let mut fail = a.create_label();
        let mut over = a.create_label();
        a.push(section)?;
        a.call(f("InitializeCriticalSection"))?;
        a.push(section)?;
        a.call(f("EnterCriticalSection"))?;
        a.mov(esi, dword_ptr(l.at(4)))?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(over)?;
        // The thread: in, the flag and its TIB, out.
        a.push(section)?;
        a.call(f("EnterCriticalSection"))?;
        a.mov(dword_ptr(l.at(0x20)), 1)?;
        a.mov(eax, dword_ptr(0x18u64).fs())?;
        a.mov(dword_ptr(l.at(0x24)), eax)?;
        a.push(section)?;
        a.call(f("LeaveCriticalSection"))?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.mov(edi, eax)?;
        // The thread runs meanwhile and waits.
        a.push(50)?;
        a.call(f("Sleep"))?;
        a.mov(ebx, 1)?;
        a.cmp(dword_ptr(esi + 0x10), -1)?;
        a.jne(fail)?;
        a.mov(ebx, 2)?;
        a.cmp(dword_ptr(l.at(0x20)), 0)?;
        a.jne(fail)?;
        a.push(section)?;
        a.call(f("LeaveCriticalSection"))?;
        // The thread's now, which hasn't run yet.
        a.mov(ebx, 3)?;
        a.mov(ebp, dword_ptr(esi + 8))?;
        a.test(ebp, ebp)?;
        a.je(fail)?;
        a.cmp(ebp, dword_ptr(0x18u64).fs())?;
        a.je(fail)?;
        a.cmp(dword_ptr(esi + 4), 1)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 0x10), 0)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(0x20)), 0)?;
        a.jne(fail)?;
        a.push(-1)?;
        a.push(edi)?;
        a.call(f("WaitForSingleObject"))?;
        a.mov(ebx, 4)?;
        a.cmp(dword_ptr(l.at(0x20)), 1)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(0x24)), ebp)?;
        a.jne(fail)?;
        a.mov(ebx, 5)?;
        a.cmp(dword_ptr(esi + 0x10), 1)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 8), 0)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 4), 0)?;
        a.jne(fail)?;
        a.xor(eax, eax)?;
        a.ret()?;
        a.set_label(&mut fail)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, text) = run(Win98Se, "section_handed_over", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

#[test]
fn try_enter_critical_section_is_exported_from_windows_98_on() {
    let finds = || finds_system_dll("KERNEL32.DLL", "TryEnterCriticalSection");
    assert_eq!(run(Win95, "try_enter", finds()).0, 3);
    assert_eq!(run(Win98Se, "try_enter", finds()).0, 7);
}

/// The last error and the TLS slots are in the thread's TIB where
/// Windows 98 SE has them, so a program that reads `fs:[60h]` or the
/// slots through `fs:[2Ch]` sees what GetLastError and TlsGetValue
/// return: SetLastError writes fs:[60h] (1) and GetLastError reads it
/// (2); fs:[2Ch] points at TIB+88h (3), where TlsSetValue's value is (4);
/// TlsGetValue reads it and clears the last error (5); an index past the
/// 80 slots fails with ERROR_INVALID_PARAMETER in TlsGetValue (6) and
/// TlsSetValue (7); an error set by a function written in Rust lands in
/// fs:[60h] (8); and a second thread has a last error of its own, which
/// leaves the first one's as it was (9). The program ends with the
/// number of the first check that failed, or 0.
fn tib_fields() -> Vec<u8> {
    let names: &[&str] = &[
        "GetLastError",
        "SetLastError",
        "TlsAlloc",
        "TlsGetValue",
        "TlsSetValue",
        "GetEnvironmentVariableA",
        "CreateThread",
        "WaitForSingleObject",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // A variable's name at 0, the slot at 20h, what the thread saw at 24h.
    let mut data = b"RD_NO_SUCH_VARIABLE\0".to_vec();
    data.resize(0x40, 0);
    program(imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut fail = a.create_label();
        let mut over = a.create_label();
        a.mov(ebx, 1)?;
        a.push(0x1234)?;
        a.call(f("SetLastError"))?;
        a.cmp(dword_ptr(0x60u64).fs(), 0x1234)?;
        a.jne(fail)?;
        a.mov(ebx, 2)?;
        a.mov(dword_ptr(0x60u64).fs(), 0x55)?;
        a.call(f("GetLastError"))?;
        a.cmp(eax, 0x55)?;
        a.jne(fail)?;
        a.mov(ebx, 3)?;
        a.call(f("TlsAlloc"))?;
        a.mov(esi, eax)?;
        a.mov(dword_ptr(l.at(0x20)), eax)?;
        a.mov(edi, dword_ptr(0x18u64).fs())?;
        a.add(edi, 0x88)?;
        a.cmp(dword_ptr(0x2Cu64).fs(), edi)?;
        a.jne(fail)?;
        a.mov(ebx, 4)?;
        a.push(0xABCD)?;
        a.push(esi)?;
        a.call(f("TlsSetValue"))?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(edi + esi * 4), 0xABCD)?;
        a.jne(fail)?;
        a.mov(ebx, 5)?;
        a.push(5)?;
        a.call(f("SetLastError"))?;
        a.push(esi)?;
        a.call(f("TlsGetValue"))?;
        a.cmp(eax, 0xABCD)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(0x60u64).fs(), 0)?;
        a.jne(fail)?;
        a.mov(ebx, 6)?;
        a.push(80)?;
        a.call(f("TlsGetValue"))?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.call(f("GetLastError"))?;
        a.cmp(eax, 87)?;
        a.jne(fail)?;
        a.mov(ebx, 7)?;
        a.push(0)?;
        a.call(f("SetLastError"))?;
        a.push(1)?;
        a.push(80)?;
        a.call(f("TlsSetValue"))?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(0x60u64).fs(), 87)?;
        a.jne(fail)?;
        // ERROR_ENVVAR_NOT_FOUND.
        a.mov(ebx, 8)?;
        a.push(0x10)?;
        a.push(l.at(0x30) as i32)?;
        a.push(l.at(0) as i32)?;
        a.call(f("GetEnvironmentVariableA"))?;
        a.cmp(dword_ptr(0x60u64).fs(), 203)?;
        a.jne(fail)?;
        a.mov(ebx, 9)?;
        a.push(0x11)?;
        a.call(f("SetLastError"))?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(over)?;
        // The thread: its own last error and slot.
        a.push(0x22)?;
        a.call(f("SetLastError"))?;
        a.push(dword_ptr(l.at(0x20)))?;
        a.call(f("TlsGetValue"))?;
        a.mov(dword_ptr(l.at(0x28)), eax)?;
        a.push(0x33)?;
        a.call(f("SetLastError"))?;
        a.call(f("GetLastError"))?;
        a.mov(dword_ptr(l.at(0x24)), eax)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.push(-1)?;
        a.push(eax)?;
        a.call(f("WaitForSingleObject"))?;
        a.cmp(dword_ptr(l.at(0x24)), 0x33)?;
        a.jne(fail)?;
        // A slot of the new thread starts at 0.
        a.cmp(dword_ptr(l.at(0x28)), 0)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(0x60u64).fs(), 0x11)?;
        a.jne(fail)?;
        a.xor(eax, eax)?;
        a.ret()?;
        a.set_label(&mut fail)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

#[test]
fn the_last_error_and_tls_slots_are_in_the_tib() {
    for version in [Win95, Win98Se] {
        let (code, text) = run(version, "tib_fields", tib_fields());
        assert_eq!(code, 0, "{:?}: check {} failed: {}", version, code, text);
    }
}

/// A program that walks a Toolhelp32 snapshot of itself as SmartHeap's
/// start does: it finds CreateToolhelp32Snapshot and Heap32ListFirst
/// with GetProcAddress (1), takes a snapshot of its heaps, processes,
/// threads and modules (2), finds its process heap first in the heap
/// list, flagged as the default (3), walks that heap to a block it
/// allocated (4), finds itself as the first process (5), its main
/// thread (6) and its program's module (7), and ends with 0, or with
/// the number of the check that failed.
fn toolhelp_walk() -> Vec<u8> {
    let names: &[&str] = &[
        "GetModuleHandleA",
        "GetProcAddress",
        "CreateToolhelp32Snapshot",
        "Heap32ListFirst",
        "Heap32First",
        "Heap32Next",
        "Process32First",
        "Thread32First",
        "Module32First",
        "Module32Next",
        "GetProcessHeap",
        "HeapAlloc",
        "GetCurrentProcessId",
        "CloseHandle",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // Names at 0, 20h and 40h; HEAPLIST32 at 100h, HEAPENTRY32 at 120h,
    // THREADENTRY32 at 150h, PROCESSENTRY32 at 200h, MODULEENTRY32 at
    // 400h, each with its dwSize.
    let mut data = b"KERNEL32.DLL\0".to_vec();
    data.resize(0x20, 0);
    data.extend_from_slice(b"CreateToolhelp32Snapshot\0");
    data.resize(0x40, 0);
    data.extend_from_slice(b"Heap32ListFirst\0");
    data.resize(0x700, 0);
    for (at, size) in [
        (0x100, 16u32),
        (0x120, 36),
        (0x150, 28),
        (0x200, 296),
        (0x400, 548),
    ] {
        data[at..at + 4].copy_from_slice(&size.to_le_bytes());
    }
    program(imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut fail = a.create_label();
        a.mov(ebx, 1)?;
        a.push(l.at(0) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.mov(esi, eax)?;
        for name in [0x20, 0x40] {
            a.push(l.at(name) as i32)?;
            a.push(esi)?;
            a.call(f("GetProcAddress"))?;
            a.test(eax, eax)?;
            a.jz(fail)?;
        }
        a.mov(ebx, 2)?;
        a.push(0)?;
        a.push(0xF)?;
        a.call(f("CreateToolhelp32Snapshot"))?;
        a.cmp(eax, -1)?;
        a.je(fail)?;
        a.mov(edi, eax)?;
        a.mov(ebx, 3)?;
        a.push(l.at(0x100) as i32)?;
        a.push(edi)?;
        a.call(f("Heap32ListFirst"))?;
        a.test(eax, eax)?;
        a.jz(fail)?;
        a.call(f("GetProcessHeap"))?;
        a.mov(esi, eax)?;
        a.cmp(dword_ptr(l.at(0x108)), esi)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(0x10C)), 1)?;
        a.jne(fail)?;
        // A block of 40h bytes, and a walk of the heap until it comes.
        a.mov(ebx, 4)?;
        a.push(0x40)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(f("HeapAlloc"))?;
        a.mov(ebp, eax)?;
        a.call(f("GetCurrentProcessId"))?;
        a.push(esi)?;
        a.push(eax)?;
        a.push(l.at(0x120) as i32)?;
        a.call(f("Heap32First"))?;
        let mut next = a.create_label();
        let mut found = a.create_label();
        a.set_label(&mut next)?;
        a.test(eax, eax)?;
        a.jz(fail)?;
        a.cmp(dword_ptr(l.at(0x128)), ebp)?;
        a.je(found)?;
        a.push(l.at(0x120) as i32)?;
        a.call(f("Heap32Next"))?;
        a.jmp(next)?;
        a.set_label(&mut found)?;
        a.cmp(dword_ptr(l.at(0x12C)), 0x40)?;
        a.jne(fail)?;
        // LF32_FIXED.
        a.cmp(dword_ptr(l.at(0x130)), 1)?;
        a.jne(fail)?;
        a.mov(ebx, 5)?;
        a.call(f("GetCurrentProcessId"))?;
        a.mov(esi, eax)?;
        a.push(l.at(0x200) as i32)?;
        a.push(edi)?;
        a.call(f("Process32First"))?;
        a.test(eax, eax)?;
        a.jz(fail)?;
        a.cmp(dword_ptr(l.at(0x208)), esi)?;
        a.jne(fail)?;
        a.mov(ebx, 6)?;
        a.push(l.at(0x150) as i32)?;
        a.push(edi)?;
        a.call(f("Thread32First"))?;
        a.test(eax, eax)?;
        a.jz(fail)?;
        a.cmp(dword_ptr(l.at(0x15C)), esi)?;
        a.jne(fail)?;
        // The modules until the program's, at its base.
        a.mov(ebx, 7)?;
        a.push(l.at(0x400) as i32)?;
        a.push(edi)?;
        a.call(f("Module32First"))?;
        let mut module = a.create_label();
        let mut program_found = a.create_label();
        a.set_label(&mut module)?;
        a.test(eax, eax)?;
        a.jz(fail)?;
        a.cmp(dword_ptr(l.at(0x41C)), BASE as i32)?;
        a.je(program_found)?;
        a.push(l.at(0x400) as i32)?;
        a.push(edi)?;
        a.call(f("Module32Next"))?;
        a.jmp(module)?;
        a.set_label(&mut program_found)?;
        a.push(edi)?;
        a.call(f("CloseHandle"))?;
        a.xor(eax, eax)?;
        a.ret()?;
        a.set_label(&mut fail)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

#[test]
fn toolhelp32_walks_the_process_heaps_threads_and_modules() {
    for version in [Win95, Win98Se] {
        let (code, text) = run(version, "toolhelp", toolhelp_walk());
        assert_eq!(code, 0, "check {} failed: {}", code, text);
    }
}

/// Windows 98 SE's USER32 has no desktops or window stations: OpenDesktopA
/// and GetProcessWindowStation are its stubs that fail with
/// ERROR_CALL_NOT_IMPLEMENTED, GetThreadDesktop gives 12345678h for any
/// thread and SetThreadDesktop succeeds. QuickTime 5 calls OpenDesktopA
/// when it starts. The program imports the family's other stubs too, so
/// it loads only if USER32 has them all. It ends with the number of the
/// first check that failed, or 0.
#[test]
fn desktops_are_windows_98s_stubs() {
    let names: &[&str] = &[
        "OpenDesktopA",
        "GetProcessWindowStation",
        "GetThreadDesktop",
        "SetThreadDesktop",
        "CloseDesktop",
        "CloseWindowStation",
        "CreateDesktopA",
        "CreateDesktopW",
        "CreateWindowStationA",
        "CreateWindowStationW",
        "EnumDesktopWindows",
        "EnumDesktopsA",
        "EnumDesktopsW",
        "EnumWindowStationsA",
        "EnumWindowStationsW",
        "GetInputDesktop",
        "GetUserObjectInformationA",
        "GetUserObjectInformationW",
        "GetUserObjectSecurity",
        "LockWindowStation",
        "OpenDesktopW",
        "OpenInputDesktop",
        "OpenWindowStationA",
        "OpenWindowStationW",
        "SetProcessWindowStation",
        "SetUserObjectInformationA",
        "SetUserObjectInformationW",
        "SetUserObjectSecurity",
        "SwitchDesktop",
        "UnlockWindowStation",
    ];
    let (get_last_error, set_last_error) = (names.len(), names.len() + 1);
    let imports: &[(&str, &[&str])] = &[
        ("USER32.DLL", names),
        ("KERNEL32.DLL", &["GetLastError", "SetLastError"]),
    ];
    let exe = program(imports, b"Default\0", |a, l| {
        let mut fail = a.create_label();
        let check_error = |a: &mut CodeAssembler, n: i32, fail| {
            a.mov(ebx, n)?;
            a.call(l.import(get_last_error))?;
            a.cmp(eax, 120)?;
            a.jne(fail)
        };
        a.push(0)?;
        a.call(l.import(set_last_error))?;
        a.push(0x40)?;
        a.push(0)?;
        a.push(1)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.mov(ebx, 1)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        check_error(a, 2, fail)?;
        a.push(0)?;
        a.call(l.import(set_last_error))?;
        a.call(l.import(1))?;
        a.mov(ebx, 3)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        check_error(a, 4, fail)?;
        a.push(0)?;
        a.call(l.import(2))?;
        a.mov(ebx, 5)?;
        a.cmp(eax, 0x1234_5678)?;
        a.jne(fail)?;
        a.push(eax)?;
        a.call(l.import(3))?;
        a.mov(ebx, 6)?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, text) = run(Win98Se, "desktops", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

// IsProcessorFeaturePresent, SetThreadExecutionState, QueueUserAPC and
// PeekNamedPipe, as a probe found them on Windows 98 SE with a Pentium
// III and with a K6-2 (fixtures/probe-kernel32-win98).

/// Where the APC routine of `apc_routine` keeps what it saw.
const APC_COUNT: u32 = 0x00;
const APC_PARAM: u32 = 0x04;
const APC_THREAD: u32 = 0x08;
const APC_ADDRESS: u32 = 0x0C;

/// An APC routine, whose address goes to `APC_ADDRESS`: it counts its
/// calls and keeps its argument and the id of the thread it runs on. The
/// CALL over it pushes its address. `thread_id` is the import of
/// GetCurrentThreadId.
fn apc_routine(
    a: &mut CodeAssembler,
    l: &Layout,
    thread_id: AsmMemoryOperand,
) -> Result<(), IcedError> {
    let mut over = a.create_label();
    a.call(over)?;
    a.inc(dword_ptr(l.at(APC_COUNT)))?;
    a.mov(eax, dword_ptr(esp + 4))?;
    a.mov(dword_ptr(l.at(APC_PARAM)), eax)?;
    a.call(thread_id)?;
    a.mov(dword_ptr(l.at(APC_THREAD)), eax)?;
    a.ret_1(4)?;
    a.set_label(&mut over)?;
    a.pop(dword_ptr(l.at(APC_ADDRESS)))
}

/// Check `n`: the program ends with `n` unless EAX is `value`.
fn expect_eax(a: &mut CodeAssembler, fail: CodeLabel, n: i32, value: u32) -> Result<(), IcedError> {
    a.mov(ebx, n)?;
    a.cmp(eax, value as i32)?;
    a.jne(fail)
}

/// Check `n`: the program ends with `n` unless the dword at `at` is
/// `value`.
fn expect_dword(
    a: &mut CodeAssembler,
    fail: CodeLabel,
    n: i32,
    at: u64,
    value: u32,
) -> Result<(), IcedError> {
    a.mov(ebx, n)?;
    a.cmp(dword_ptr(at), value as i32)?;
    a.jne(fail)
}

/// The end of a program of checks: 0 if it gets here, or the number of
/// the check that failed, in EBX.
fn end_checks(a: &mut CodeAssembler, mut fail: CodeLabel) -> Result<(), IcedError> {
    a.xor(ebx, ebx)?;
    a.set_label(&mut fail)?;
    a.mov(eax, ebx)?;
    a.ret()
}

/// My Amazing Human Body's Java bootstrapper stops when GetProcAddress
/// can't find this export. Windows 98 SE has a failing stub. See
/// data/win98-descriptor-control.c and its results.
#[test]
fn get_security_descriptor_control_resolves_but_leaves_outputs_alone() {
    let names: &[&str] = &[
        "LoadLibraryA",
        "GetProcAddress",
        "SetLastError",
        "GetLastError",
    ];
    let mut data = b"ADVAPI32.DLL\0".to_vec();
    data.resize(16, 0);
    data.extend_from_slice(b"GetSecurityDescriptorControl\0");
    data.resize(80, 0);
    data[48] = 1; // SECURITY_DESCRIPTOR_REVISION
    let exe = program(&[("KERNEL32.DLL", names)], &data, |a, l| {
        let fail = a.create_label();
        a.push(l.at(0) as u32)?;
        a.call(l.import(0))?;
        a.mov(esi, eax)?;
        a.push(l.at(16) as u32)?;
        a.push(esi)?;
        a.call(l.import(1))?;
        a.mov(ebx, 1)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.mov(edi, eax)?;
        a.push(131)?;
        a.push(esi)?;
        a.call(l.import(1))?;
        a.mov(ebx, 2)?;
        a.cmp(eax, edi)?;
        a.jne(fail)?;
        for nulls in 0..8 {
            a.mov(dword_ptr(l.at(68)), 2345)?;
            a.mov(dword_ptr(l.at(72)), 123456)?;
            a.push(1234)?;
            a.call(l.import(2))?;
            for (bit, offset) in [(4, 72), (2, 68), (1, 48)] {
                a.push(if nulls & bit == 0 {
                    l.at(offset) as u32
                } else {
                    0
                })?;
            }
            a.call(edi)?;
            expect_eax(a, fail, 3, 0)?;
            a.call(l.import(3))?;
            expect_eax(a, fail, 4, 120)?;
            a.mov(ebx, 5)?;
            a.cmp(word_ptr(l.at(68)), 2345)?;
            a.jne(fail)?;
            expect_dword(a, fail, 6, l.at(72), 123456)?;
            for offset in [48, 52, 56, 60, 64] {
                expect_dword(a, fail, 7, l.at(offset), u32::from(offset == 48))?;
            }
        }
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "descriptor_control", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// The functions ADVAPI32 has as its shared stub on Windows 98 SE do what
/// they do there with 16 zeros on the stack: what they return, how much
/// they take off the stack and the last error, as
/// fixtures/probe-advapi32-stubs logged them. My Amazing Human Body's Java
/// installer gave up at GetKernelObjectSecurity, the first one missing
/// (#4269).
#[test]
fn advapi32_has_windows_98s_stubs() {
    let log = include_str!("../../fixtures/probe-advapi32-stubs/results-win98se.txt");
    let stubs: Vec<(&str, [u32; 2])> = log
        .lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once(": ret ")?;
            let words: Vec<&str> = rest.split(' ').collect();
            assert_eq!(words[3..], ["err", "120"], "{line}");
            Some((name, [words[0], words[2]].map(|w| w.parse().unwrap())))
        })
        .collect();
    assert_eq!(stubs.len(), 240);
    let names: &[&str] = &[
        "LoadLibraryA",
        "GetProcAddress",
        "SetLastError",
        "GetLastError",
    ];
    // The DLL's name, then for each stub 48 bytes: its name, and what it
    // returns and pops.
    const STRIDE: usize = 48;
    let mut data = b"ADVAPI32.DLL".to_vec();
    data.resize(16, 0);
    for (i, (name, results)) in stubs.iter().enumerate() {
        data.extend_from_slice(name.as_bytes());
        data.resize(16 + STRIDE * i + STRIDE - 8, 0);
        data.extend(results.iter().flat_map(|r| r.to_le_bytes()));
    }
    let exe = program(&[("KERNEL32.DLL", names)], &data, |a, l| {
        let mut next = a.create_label();
        let mut zero = a.create_label();
        let mut fail = a.create_label();
        a.push(l.at(0) as u32)?;
        a.call(l.import(0))?;
        a.mov(ebp, eax)?;
        // ebx is the number of the stub, from 1, and the exit code of a
        // failure.
        a.xor(ebx, ebx)?;
        a.mov(esi, l.at(16) as u32)?;
        a.set_label(&mut next)?;
        a.inc(ebx)?;
        a.push(esi)?;
        a.push(ebp)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.push(eax)?;
        a.push(1234)?;
        a.call(l.import(2))?;
        a.pop(eax)?;
        a.mov(edi, esp)?;
        a.mov(ecx, 16)?;
        a.set_label(&mut zero)?;
        a.push(0)?;
        a.loop_(zero)?;
        a.call(eax)?;
        a.lea(ecx, dword_ptr(esp + 64))?;
        a.sub(ecx, edi)?;
        a.mov(esp, edi)?;
        a.cmp(eax, dword_ptr(esi + STRIDE - 8))?;
        a.jne(fail)?;
        a.cmp(ecx, dword_ptr(esi + STRIDE - 4))?;
        a.jne(fail)?;
        a.call(l.import(3))?;
        a.cmp(eax, 120)?;
        a.jne(fail)?;
        a.add(esi, STRIDE as i32)?;
        a.cmp(ebx, stubs.len() as i32)?;
        a.jne(next)?;
        a.xor(eax, eax)?;
        a.ret()?;
        a.set_label(&mut fail)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, text) = run(Win98Se, "advapi32_stubs", exe);
    let name = stubs.get((code as usize).wrapping_sub(1)).map(|s| s.0);
    assert_eq!(code, 0, "{name:?} differs: {text}");
}

/// Windows 95 OSR2.5's ADVAPI32 exports 65 of those stubs not at all.
#[test]
fn windows_95_lacks_some_of_advapi32s_stubs() {
    use rust_dos::win32::version::exports;
    let names = |list: &'static str| -> Vec<&'static str> {
        let words = list.lines().map(|l| l.split(' ').collect::<Vec<_>>());
        words.filter(|w| w.len() == 3).map(|w| w[0]).collect()
    };
    let on_95 = names(include_str!(
        "../../fixtures/probe-advapi32-stubs/results-win95-osr25-static.txt"
    ));
    let on_98 = names(include_str!(
        "../../fixtures/probe-advapi32-stubs/results-win98se-static.txt"
    ));
    for name in on_98 {
        assert!(exports(Win98Se, "ADVAPI32.DLL", name), "{name}");
        assert_eq!(exports(Win95, "ADVAPI32.DLL", name), on_95.contains(&name), "{name}");
    }
}

/// Windows 98 SE has IsProcessorFeaturePresent as a stub: FALSE and
/// ERROR_CALL_NOT_IMPLEMENTED for every feature, on a Pentium III with
/// SSE too. The MSVC 7.1 runtime asks it for the Pentium's FDIV bug (0)
/// and for SSE2 (10).
#[test]
fn is_processor_feature_present_is_a_stub_of_windows_98() {
    let names: &[&str] = &["IsProcessorFeaturePresent", "SetLastError", "GetLastError"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let exe = program(imports, &[0; 4], |a, l| {
        let fail = a.create_label();
        for (n, feature) in [(1, 0), (3, 3), (5, 6), (7, 10), (9, 0xFFFF_FFFFu32)] {
            a.push(0)?;
            a.call(l.import(1))?;
            a.push(feature)?;
            a.call(l.import(0))?;
            expect_eax(a, fail, n, 0)?;
            a.call(l.import(2))?;
            expect_eax(a, fail, n + 1, 120)?;
        }
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "processor_feature", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// SetThreadExecutionState returns the thread's flags as they were, with
/// ES_CONTINUOUS. A call with ES_CONTINUOUS keeps ES_SYSTEM_REQUIRED and
/// ES_DISPLAY_REQUIRED of its flags, one without it keeps nothing, and
/// none fails or sets the last error: the probe's calls and results, in
/// its order. A new thread starts with ES_CONTINUOUS alone, and its calls
/// leave the first thread's flags.
#[test]
fn set_thread_execution_state_keeps_each_threads_continuous_flags() {
    let names: &[&str] = &[
        "SetThreadExecutionState",
        "SetLastError",
        "GetLastError",
        "CreateThread",
        "WaitForSingleObject",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let calls: &[(u32, u32)] = &[
        (0x0000_0001, 0x8000_0000),
        (0x0000_0002, 0x8000_0000),
        (0x0000_0004, 0x8000_0000),
        (0x8000_0000, 0x8000_0000),
        (0x8000_0001, 0x8000_0000),
        (0x0000_0001, 0x8000_0001),
        (0x0000_0000, 0x8000_0001),
        (0x8000_0002, 0x8000_0001),
        (0x8000_0004, 0x8000_0002),
        (0x8000_0000, 0x8000_0000),
        (0x0000_0008, 0x8000_0000),
        (0x4000_0000, 0x8000_0000),
        (0xC000_0000, 0x8000_0000),
        (0x8000_0003, 0x8000_0000),
        (0xFFFF_FFFF, 0x8000_0003),
        (0x0000_0000, 0x8000_0003),
        (0x8000_0000, 0x8000_0003),
        (0x8000_0003, 0x8000_0000),
    ];
    // The thread's result at 0, its id at 4, the calls from 100h.
    let mut data = vec![0u8; 0x100];
    for (flags, old) in calls {
        data.extend_from_slice(&flags.to_le_bytes());
        data.extend_from_slice(&old.to_le_bytes());
    }
    let end = 0x100 + 8 * calls.len() as u32;
    let exe = program(imports, &data, |a, l| {
        let fail = a.create_label();
        // The thread: its first call, whose result it keeps.
        let mut over = a.create_label();
        a.call(over)?;
        a.push(0x8000_0000u32)?;
        a.call(l.import(0))?;
        a.mov(dword_ptr(l.at(0)), eax)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.pop(edi)?;
        a.push(0x1234)?;
        a.call(l.import(1))?;
        a.mov(esi, l.at(0x100) as u32)?;
        a.mov(ebx, 1)?;
        let mut next = a.create_label();
        a.set_label(&mut next)?;
        a.push(dword_ptr(esi))?;
        a.call(l.import(0))?;
        a.cmp(eax, dword_ptr(esi + 4))?;
        a.jne(fail)?;
        a.add(esi, 8)?;
        a.inc(ebx)?;
        a.cmp(esi, l.at(end) as u32)?;
        a.jb(next)?;
        a.call(l.import(2))?;
        expect_eax(a, fail, 50, 0x1234)?;
        a.push(l.at(4) as u32)?;
        a.push(0)?;
        a.push(0)?;
        a.push(edi)?;
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(3))?;
        a.push(-1)?;
        a.push(eax)?;
        a.call(l.import(4))?;
        expect_dword(a, fail, 51, l.at(0), 0x8000_0000)?;
        a.push(0x8000_0000u32)?;
        a.call(l.import(0))?;
        expect_eax(a, fail, 52, 0x8000_0003)?;
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "execution_state", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// An APC that QueueUserAPC queues for the running thread runs at its
/// next alertable wait, on that thread, which returns WAIT_IO_COMPLETION
/// (C0h): SleepEx, WaitForSingleObjectEx and WaitForMultipleObjectsEx
/// with their alertable flag, even with the object signaled. Waits that
/// aren't alertable leave it queued, and all the APCs queued run in one
/// wait, in their order.
#[test]
fn queue_user_apc_runs_at_the_next_alertable_wait() {
    let names: &[&str] = &[
        "QueueUserAPC",
        "GetCurrentThread",
        "SleepEx",
        "WaitForSingleObject",
        "WaitForSingleObjectEx",
        "WaitForMultipleObjectsEx",
        "CreateEventA",
        "SetEvent",
        "GetCurrentThreadId",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    const EVENT: u32 = 0x10;
    let exe = program(imports, &[0; 0x20], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let fail = a.create_label();
        apc_routine(a, l, f("GetCurrentThreadId"))?;
        let queue = |a: &mut CodeAssembler, argument: u32| {
            a.push(argument)?;
            a.push(esi)?;
            a.push(dword_ptr(l.at(APC_ADDRESS)))?;
            a.call(f("QueueUserAPC"))
        };
        // A manual-reset event, not signaled.
        a.push(0)?;
        a.push(0)?;
        a.push(1)?;
        a.push(0)?;
        a.call(f("CreateEventA"))?;
        a.mov(dword_ptr(l.at(EVENT)), eax)?;
        a.call(f("GetCurrentThread"))?;
        a.mov(esi, eax)?;
        queue(a, 11)?;
        a.mov(ebx, 1)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("SleepEx"))?;
        expect_eax(a, fail, 2, 0)?;
        expect_dword(a, fail, 3, l.at(APC_COUNT), 0)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 4, 0x102)?;
        expect_dword(a, fail, 5, l.at(APC_COUNT), 0)?;
        a.push(1)?;
        a.push(10)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("WaitForSingleObjectEx"))?;
        expect_eax(a, fail, 6, 0xC0)?;
        expect_dword(a, fail, 7, l.at(APC_COUNT), 1)?;
        expect_dword(a, fail, 8, l.at(APC_PARAM), 11)?;
        a.call(f("GetCurrentThreadId"))?;
        a.mov(ebx, 9)?;
        a.cmp(eax, dword_ptr(l.at(APC_THREAD)))?;
        a.jne(fail)?;
        // With none queued, an alertable sleep sleeps.
        a.push(1)?;
        a.push(10)?;
        a.call(f("SleepEx"))?;
        expect_eax(a, fail, 10, 0)?;
        expect_dword(a, fail, 11, l.at(APC_COUNT), 1)?;
        queue(a, 21)?;
        queue(a, 22)?;
        a.push(1)?;
        a.push(-1)?;
        a.call(f("SleepEx"))?;
        expect_eax(a, fail, 12, 0xC0)?;
        expect_dword(a, fail, 13, l.at(APC_COUNT), 3)?;
        expect_dword(a, fail, 14, l.at(APC_PARAM), 22)?;
        // The APC comes before the signaled event, which stays signaled.
        queue(a, 31)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("SetEvent"))?;
        a.push(1)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("WaitForSingleObjectEx"))?;
        expect_eax(a, fail, 15, 0xC0)?;
        expect_dword(a, fail, 16, l.at(APC_COUNT), 4)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 17, 0)?;
        queue(a, 41)?;
        a.push(1)?;
        a.push(0)?;
        a.push(0)?;
        a.push(l.at(EVENT) as u32)?;
        a.push(1)?;
        a.call(f("WaitForMultipleObjectsEx"))?;
        expect_eax(a, fail, 18, 0xC0)?;
        expect_dword(a, fail, 19, l.at(APC_COUNT), 5)?;
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "apc_waits", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// An APC queued for a thread that sleeps alertably wakes it: the APC
/// runs on that thread, and its SleepEx(INFINITE, TRUE) returns
/// WAIT_IO_COMPLETION. Once the thread ended, QueueUserAPC returns 0 and
/// leaves the last error as it was.
#[test]
fn queue_user_apc_wakes_a_thread_that_sleeps_alertably() {
    let names: &[&str] = &[
        "QueueUserAPC",
        "CreateThread",
        "Sleep",
        "SleepEx",
        "WaitForSingleObject",
        "GetCurrentThreadId",
        "SetLastError",
        "GetLastError",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    const RESULT: u32 = 0x10;
    const THREAD_ID: u32 = 0x14;
    let exe = program(imports, &[0; 0x20], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let fail = a.create_label();
        apc_routine(a, l, f("GetCurrentThreadId"))?;
        // The thread, whose address the CALL over it pushes.
        let mut over = a.create_label();
        a.call(over)?;
        a.call(f("GetCurrentThreadId"))?;
        a.mov(dword_ptr(l.at(THREAD_ID)), eax)?;
        a.push(1)?;
        a.push(-1)?;
        a.call(f("SleepEx"))?;
        a.mov(dword_ptr(l.at(RESULT)), eax)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(eax)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.mov(esi, eax)?;
        // Once the thread sleeps, the APC wakes it.
        a.push(20)?;
        a.call(f("Sleep"))?;
        expect_dword(a, fail, 1, l.at(RESULT), 0)?;
        a.push(61)?;
        a.push(esi)?;
        a.push(dword_ptr(l.at(APC_ADDRESS)))?;
        a.call(f("QueueUserAPC"))?;
        a.mov(ebx, 2)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.push(1000)?;
        a.push(esi)?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 3, 0)?;
        expect_dword(a, fail, 4, l.at(RESULT), 0xC0)?;
        expect_dword(a, fail, 5, l.at(APC_COUNT), 1)?;
        expect_dword(a, fail, 6, l.at(APC_PARAM), 61)?;
        a.mov(ebx, 7)?;
        a.mov(eax, dword_ptr(l.at(APC_THREAD)))?;
        a.cmp(eax, dword_ptr(l.at(THREAD_ID)))?;
        a.jne(fail)?;
        a.push(0x1234)?;
        a.call(f("SetLastError"))?;
        a.push(71)?;
        a.push(esi)?;
        a.push(dword_ptr(l.at(APC_ADDRESS)))?;
        a.call(f("QueueUserAPC"))?;
        expect_eax(a, fail, 8, 0)?;
        a.call(f("GetLastError"))?;
        expect_eax(a, fail, 9, 0x1234)?;
        expect_dword(a, fail, 10, l.at(APC_COUNT), 1)?;
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "apc_thread", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// Alertable waits run APCs before signaled objects; ready input still
/// wins over queued APCs and objects.
#[test]
fn msg_wait_alertable_runs_apcs_before_ready_conditions() {
    let names: &[&str] = &[
        "QueueUserAPC",
        "GetCurrentThread",
        "CreateEventA",
        "WaitForSingleObject",
        "SetEvent",
        "GetCurrentThreadId",
        "MsgWaitForMultipleObjectsEx",
        "PostThreadMessageA",
        "PeekMessageA",
    ];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &names[..6]),
        ("USER32.DLL", &names[6..]),
    ];
    const EVENT: u32 = 0x20;
    const MSG: u32 = 0x30;
    const WM_USER: u32 = 0x0400;
    const QS_ALLINPUT: u32 = 0x00FF;
    const MWMO_ALERTABLE: u32 = 0x0002;
    const MWMO_INPUTAVAILABLE: u32 = 0x0004;
    const MWMO_WAITALL: u32 = 0x0001;
    let exe = program(imports, &[0; 0x40], |a, l| {
        let f = |name: &str| {
            l.import(names.iter().position(|n| *n == name).unwrap())
        };
        let fail = a.create_label();
        apc_routine(a, l, f("GetCurrentThreadId"))?;
        // An auto-reset event, initially unsignaled.
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateEventA"))?;
        a.mov(dword_ptr(l.at(EVENT)), eax)?;
        a.call(f("GetCurrentThread"))?;
        a.mov(esi, eax)?;
        let queue_apc = |a: &mut CodeAssembler, argument: u32| {
            a.push(argument as i32)?;
            a.push(esi)?;
            a.push(dword_ptr(l.at(APC_ADDRESS)))?;
            a.call(f("QueueUserAPC"))
        };

        queue_apc(a, 0x1234)?;
        a.mov(ebx, 1)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.push(MWMO_ALERTABLE as i32)?;
        a.push(0)?;
        a.push(0)?;
        a.push(l.at(EVENT) as i32)?;
        a.push(1)?;
        a.call(f("MsgWaitForMultipleObjectsEx"))?;
        expect_eax(a, fail, 2, 0xC0)?;
        expect_dword(a, fail, 3, l.at(APC_COUNT), 1)?;
        expect_dword(a, fail, 4, l.at(APC_PARAM), 0x1234)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 5, 0x102)?;

        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("SetEvent"))?;
        queue_apc(a, 0x2345)?;
        a.mov(ebx, 6)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.push((MWMO_ALERTABLE | MWMO_WAITALL) as i32)?;
        a.push(0)?;
        a.push(0)?;
        a.push(l.at(EVENT) as i32)?;
        a.push(1)?;
        a.call(f("MsgWaitForMultipleObjectsEx"))?;
        expect_eax(a, fail, 7, 0xC0)?;
        expect_dword(a, fail, 8, l.at(APC_COUNT), 2)?;
        expect_dword(a, fail, 9, l.at(APC_PARAM), 0x2345)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 10, 0)?;

        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("SetEvent"))?;
        a.call(f("GetCurrentThreadId"))?;
        a.push(0)?;
        a.push(1)?;
        a.push(WM_USER as i32)?;
        a.push(eax)?;
        a.call(f("PostThreadMessageA"))?;
        a.mov(ebx, 11)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        queue_apc(a, 0x3456)?;
        a.mov(ebx, 12)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.push((MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE) as i32)?;
        a.push(QS_ALLINPUT as i32)?;
        a.push(0)?;
        a.push(l.at(EVENT) as i32)?;
        a.push(1)?;
        a.call(f("MsgWaitForMultipleObjectsEx"))?;
        expect_eax(a, fail, 13, 1)?;
        expect_dword(a, fail, 14, l.at(APC_COUNT), 2)?;
        expect_dword(a, fail, 15, l.at(APC_PARAM), 0x2345)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 16, 0)?;
        a.push(1)?;
        a.push(WM_USER as i32)?;
        a.push(WM_USER as i32)?;
        a.push(0)?;
        a.push(l.at(MSG) as i32)?;
        a.call(f("PeekMessageA"))?;
        expect_eax(a, fail, 17, 1)?;
        a.push(MWMO_ALERTABLE as i32)?;
        a.push(0)?;
        a.push(0)?;
        a.push(l.at(EVENT) as i32)?;
        a.push(1)?;
        a.call(f("MsgWaitForMultipleObjectsEx"))?;
        expect_eax(a, fail, 18, 0xC0)?;
        expect_dword(a, fail, 19, l.at(APC_COUNT), 3)?;
        expect_dword(a, fail, 20, l.at(APC_PARAM), 0x3456)?;
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "msg_wait_alertable_apc", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// An APC queued from another thread wakes an alertable message wait.
#[test]
fn msg_wait_alertable_runs_apc_queued_while_blocked() {
    let names: &[&str] = &[
        "QueueUserAPC",
        "CreateThread",
        "Sleep",
        "WaitForSingleObject",
        "GetCurrentThreadId",
        "MsgWaitForMultipleObjectsEx",
    ];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &names[..5]),
        ("USER32.DLL", &names[5..]),
    ];
    const RESULT: u32 = 0x14;
    const THREAD_ID: u32 = 0x18;
    const MWMO_ALERTABLE: u32 = 0x0002;
    let exe = program(imports, &[0; 0x20], |a, l| {
        let f = |name: &str| {
            l.import(names.iter().position(|n| *n == name).unwrap())
        };
        let fail = a.create_label();
        apc_routine(a, l, f("GetCurrentThreadId"))?;
        // The worker blocks in MsgWaitForMultipleObjectsEx.
        let mut start = a.create_label();
        a.call(start)?;
        a.call(f("GetCurrentThreadId"))?;
        a.mov(dword_ptr(l.at(THREAD_ID)), eax)?;
        a.push(MWMO_ALERTABLE as i32)?;
        a.push(0)?;
        a.push(-1)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("MsgWaitForMultipleObjectsEx"))?;
        a.mov(dword_ptr(l.at(RESULT)), eax)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(eax)?;
        a.push(65536)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.mov(esi, eax)?;
        a.push(20)?;
        a.call(f("Sleep"))?;
        a.push(0x5678)?;
        a.push(esi)?;
        a.push(dword_ptr(l.at(APC_ADDRESS)))?;
        a.call(f("QueueUserAPC"))?;
        a.mov(ebx, 1)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.push(1000)?;
        a.push(esi)?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 2, 0)?;
        expect_dword(a, fail, 3, l.at(RESULT), 0xC0)?;
        expect_dword(a, fail, 4, l.at(APC_COUNT), 1)?;
        expect_dword(a, fail, 5, l.at(APC_PARAM), 0x5678)?;
        a.mov(ebx, 6)?;
        a.mov(eax, dword_ptr(l.at(APC_THREAD)))?;
        a.cmp(eax, dword_ptr(l.at(THREAD_ID)))?;
        a.jne(fail)?;
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "msg_wait_alertable_blocked_apc", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// A blocked alertable WAITALL ends on its event, leaving input queued.
#[test]
fn msg_wait_alertable_waitall_keeps_blocked_object_order() {
    let names: &[&str] = &[
        "CreateThread",
        "Sleep",
        "WaitForSingleObject",
        "GetCurrentThreadId",
        "CreateEventA",
        "SetEvent",
        "PostThreadMessageA",
        "MsgWaitForMultipleObjectsEx",
        "PeekMessageA",
    ];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &names[..6]),
        ("USER32.DLL", &names[6..]),
    ];
    const EVENT: u32 = 0x20;
    const THREAD: u32 = 0x24;
    const TID: u32 = 0x28;
    const MSG: u32 = 0x30;
    const WM_USER: u32 = 0x0400;
    const QS_ALLINPUT: u32 = 0x00FF;
    const MWMO_ALERTABLE: u32 = 0x0002;
    const MWMO_INPUTAVAILABLE: u32 = 0x0004;
    const MWMO_WAITALL: u32 = 0x0001;
    let exe = program(imports, &[0; 0x40], |a, l| {
        let f = |name: &str| {
            l.import(names.iter().position(|n| *n == name).unwrap())
        };
        let fail = a.create_label();
        a.call(f("GetCurrentThreadId"))?;
        a.mov(dword_ptr(l.at(TID)), eax)?;
        // Create an unsignaled auto-reset event.
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateEventA"))?;
        a.mov(dword_ptr(l.at(EVENT)), eax)?;
        // The worker posts input and sets the event after the wait starts.
        let mut start = a.create_label();
        a.call(start)?;
        a.push(20)?;
        a.call(f("Sleep"))?;
        a.push(0)?;
        a.push(0)?;
        a.push(WM_USER as i32)?;
        a.push(dword_ptr(l.at(TID)))?;
        a.call(f("PostThreadMessageA"))?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("SetEvent"))?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(eax)?;
        a.push(65536)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.mov(dword_ptr(l.at(THREAD)), eax)?;
        a.push((MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE) as i32)?;
        a.push(QS_ALLINPUT as i32)?;
        a.push(1000)?;
        a.push(l.at(EVENT) as i32)?;
        a.push(1)?;
        a.call(f("MsgWaitForMultipleObjectsEx"))?;
        expect_eax(a, fail, 1, 0)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 2, 0x102)?;
        a.push(1)?;
        a.push(WM_USER as i32)?;
        a.push(WM_USER as i32)?;
        a.push(0)?;
        a.push(l.at(MSG) as i32)?;
        a.call(f("PeekMessageA"))?;
        expect_eax(a, fail, 3, 1)?;
        a.push(1000)?;
        a.push(dword_ptr(l.at(THREAD)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 4, 0)?;
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "msg_wait_alertable_blocked_input", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// A blocked alertable message WAITALL waits for its input and event even
/// after an APC is queued, then leaves that APC for the next alertable wait.
#[test]
fn msg_wait_alertable_waitall_defers_blocked_apc_until_ready() {
    let names: &[&str] = &[
        "CreateThread",
        "Sleep",
        "WaitForSingleObject",
        "GetCurrentThreadId",
        "GetCurrentProcess",
        "GetCurrentThread",
        "DuplicateHandle",
        "QueueUserAPC",
        "CreateEventA",
        "SetEvent",
        "PostThreadMessageA",
        "MsgWaitForMultipleObjectsEx",
        "PeekMessageA",
    ];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &names[..10]),
        ("USER32.DLL", &names[10..]),
    ];
    const EVENT: u32 = 0x20;
    const THREAD: u32 = 0x24;
    const TID: u32 = 0x28;
    const THREAD_HANDLE: u32 = 0x2C;
    const MSG: u32 = 0x30;
    const WORKER_START: u32 = 0x50;
    const NO_EVENT: u32 = 0x54;
    const WM_USER: u32 = 0x0400;
    const QS_POSTMESSAGE: u32 = 0x0008;
    const MWMO_ALERTABLE: u32 = 0x0002;
    const MWMO_INPUTAVAILABLE: u32 = 0x0004;
    const MWMO_WAITALL: u32 = 0x0001;
    let exe = program(imports, &[0; 0x60], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let fail = a.create_label();
        apc_routine(a, l, f("GetCurrentThreadId"))?;
        a.call(f("GetCurrentThreadId"))?;
        a.mov(dword_ptr(l.at(TID)), eax)?;
        // Give the worker a real handle to the waiting thread.
        a.call(f("GetCurrentProcess"))?;
        a.mov(esi, eax)?;
        a.call(f("GetCurrentThread"))?;
        a.push(0)?;
        a.push(0)?;
        a.push(0x10)?;
        a.push(l.at(THREAD_HANDLE) as i32)?;
        a.push(esi)?;
        a.push(eax)?;
        a.push(esi)?;
        a.call(f("DuplicateHandle"))?;
        a.mov(ebx, 1)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        // Create an unsignaled auto-reset event.
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateEventA"))?;
        a.mov(dword_ptr(l.at(EVENT)), eax)?;
        // The worker posts, queues an APC, then signals the event.
        let mut start = a.create_label();
        let mut skip_event = a.create_label();
        a.call(start)?;
        a.push(20)?;
        a.call(f("Sleep"))?;
        a.push(0)?;
        a.push(0)?;
        a.push(WM_USER as i32)?;
        a.push(dword_ptr(l.at(TID)))?;
        a.call(f("PostThreadMessageA"))?;
        a.push(0x6789)?;
        a.push(dword_ptr(l.at(THREAD_HANDLE)))?;
        a.push(dword_ptr(l.at(APC_ADDRESS)))?;
        a.call(f("QueueUserAPC"))?;
        a.mov(eax, dword_ptr(l.at(NO_EVENT)))?;
        let mut delayed_event = a.create_label();
        let mut signal_event = a.create_label();
        a.cmp(eax, 2)?;
        a.je(delayed_event)?;
        a.jmp(signal_event)?;
        a.set_label(&mut delayed_event)?;
        a.push(100)?;
        a.call(f("Sleep"))?;
        a.set_label(&mut signal_event)?;
        a.mov(eax, dword_ptr(l.at(NO_EVENT)))?;
        a.cmp(eax, 1)?;
        a.je(skip_event)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("SetEvent"))?;
        a.set_label(&mut skip_event)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(WORKER_START)), eax)?;
        a.mov(dword_ptr(l.at(NO_EVENT)), 0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(eax)?;
        a.push(65536)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.mov(dword_ptr(l.at(THREAD)), eax)?;
        a.push((MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE) as i32)?;
        a.push(QS_POSTMESSAGE as i32)?;
        a.push(1000)?;
        a.push(l.at(EVENT) as i32)?;
        a.push(1)?;
        a.call(f("MsgWaitForMultipleObjectsEx"))?;
        expect_eax(a, fail, 1, 0)?;
        expect_dword(a, fail, 2, l.at(APC_COUNT), 0)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 3, 0x102)?;
        a.push(1)?;
        a.push(WM_USER as i32)?;
        a.push(WM_USER as i32)?;
        a.push(0)?;
        a.push(l.at(MSG) as i32)?;
        a.call(f("PeekMessageA"))?;
        expect_eax(a, fail, 4, 1)?;
        a.push(MWMO_ALERTABLE as i32)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("MsgWaitForMultipleObjectsEx"))?;
        expect_eax(a, fail, 5, 0xC0)?;
        expect_dword(a, fail, 6, l.at(APC_COUNT), 1)?;
        expect_dword(a, fail, 7, l.at(APC_PARAM), 0x6789)?;
        a.push(1000)?;
        a.push(dword_ptr(l.at(THREAD)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 8, 0)?;

        // Without the event, the ready message doesn't mask an APC on the
        // next scheduler wake. The event stays unsignaled.
        a.mov(dword_ptr(l.at(NO_EVENT)), 1)?;
        a.push(0)?;
        a.push(0)?;
        a.push(1)?;
        a.push(dword_ptr(l.at(WORKER_START)))?;
        a.push(65536)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.mov(dword_ptr(l.at(THREAD)), eax)?;
        a.push((MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE) as i32)?;
        a.push(QS_POSTMESSAGE as i32)?;
        a.push(1000)?;
        a.push(l.at(EVENT) as i32)?;
        a.push(1)?;
        a.call(f("MsgWaitForMultipleObjectsEx"))?;
        let mut got_apc = a.create_label();
        a.cmp(eax, 0xC0)?;
        a.je(got_apc)?;
        a.mov(ebx, eax)?;
        a.add(ebx, 20)?;
        a.jmp(fail)?;
        a.set_label(&mut got_apc)?;
        expect_dword(a, fail, 10, l.at(APC_COUNT), 2)?;
        expect_dword(a, fail, 11, l.at(APC_PARAM), 0x6789)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 12, 0x102)?;
        a.push(1)?;
        a.push(WM_USER as i32)?;
        a.push(WM_USER as i32)?;
        a.push(0)?;
        a.push(l.at(MSG) as i32)?;
        a.call(f("PeekMessageA"))?;
        expect_eax(a, fail, 13, 1)?;
        a.push(1000)?;
        a.push(dword_ptr(l.at(THREAD)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 14, 0)?;

        // If the worker doesn't signal until after the APC wakes the wait,
        // WAIT_IO_COMPLETION wins and the later event remains signaled.
        a.mov(dword_ptr(l.at(NO_EVENT)), 2)?;
        a.push(0)?;
        a.push(0)?;
        a.push(1)?;
        a.push(dword_ptr(l.at(WORKER_START)))?;
        a.push(65536)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.mov(dword_ptr(l.at(THREAD)), eax)?;
        a.push((MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE) as i32)?;
        a.push(QS_POSTMESSAGE as i32)?;
        a.push(1000)?;
        a.push(l.at(EVENT) as i32)?;
        a.push(1)?;
        a.call(f("MsgWaitForMultipleObjectsEx"))?;
        expect_eax(a, fail, 15, 0xC0)?;
        expect_dword(a, fail, 16, l.at(APC_COUNT), 3)?;
        expect_dword(a, fail, 17, l.at(APC_PARAM), 0x6789)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 18, 0x102)?;
        a.push(1)?;
        a.push(WM_USER as i32)?;
        a.push(WM_USER as i32)?;
        a.push(0)?;
        a.push(l.at(MSG) as i32)?;
        a.call(f("PeekMessageA"))?;
        expect_eax(a, fail, 19, 1)?;
        a.push(1000)?;
        a.push(dword_ptr(l.at(THREAD)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 20, 0)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 21, 0)?;
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "msg_wait_alertable_waitall_apc", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// Windows 98 SE's QueueUserAPC faults inside KERNEL32, reading at 54h,
/// for a handle that isn't a thread's: an event's, NULL. The program gets
/// the access violation, and nothing is queued.
#[test]
fn queue_user_apc_faults_for_a_handle_that_isnt_a_threads() {
    let names: &[&str] = &[
        "QueueUserAPC",
        "CreateEventA",
        "SleepEx",
        "GetCurrentThreadId",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    const FAULTS: u32 = 0x10;
    const CODE: u32 = 0x14;
    const ADDRESS: u32 = 0x18;
    let exe = program(imports, &[0; 0x20], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let fail = a.create_label();
        apc_routine(a, l, f("GetCurrentThreadId"))?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateEventA"))?;
        a.mov(edi, eax)?;
        // A handler that counts the faults, keeps the code and the
        // address read, and goes on after the call.
        let mut over = a.create_label();
        a.call(over)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.inc(dword_ptr(l.at(FAULTS)))?;
        a.mov(ecx, dword_ptr(eax))?;
        a.mov(dword_ptr(l.at(CODE)), ecx)?;
        a.mov(ecx, dword_ptr(eax + 0x18))?;
        a.mov(dword_ptr(l.at(ADDRESS)), ecx)?;
        a.xor(eax, eax)?;
        a.ret()?;
        a.set_label(&mut over)?;
        a.push(dword_ptr(0).fs())?;
        a.mov(dword_ptr(0).fs(), esp)?;
        for (n, handle) in [(1, Some(edi)), (4, None)] {
            a.push(1)?;
            match handle {
                Some(r) => a.push(r)?,
                None => a.push(0)?,
            }
            a.push(dword_ptr(l.at(APC_ADDRESS)))?;
            a.call(f("QueueUserAPC"))?;
            expect_dword(a, fail, n, l.at(FAULTS), if n == 1 { 1 } else { 2 })?;
            expect_dword(a, fail, n + 1, l.at(CODE), 0xC000_0005)?;
            expect_dword(a, fail, n + 2, l.at(ADDRESS), 0x54)?;
        }
        a.pop(dword_ptr(0).fs())?;
        a.add(esp, 4)?;
        a.push(1)?;
        a.push(0)?;
        a.call(f("SleepEx"))?;
        expect_eax(a, fail, 7, 0)?;
        expect_dword(a, fail, 8, l.at(APC_COUNT), 0)?;
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "apc_fault", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// A parent that closes its own writer must still get the child's data.
/// Peek twice before the child drains its inherited input, then wait for
/// the reply on a separate pipe.
#[test]
fn a_pipe_carries_a_childs_standard_output_until_the_last_writer_closes() {
    let child = program(
        &[(
            "KERNEL32.DLL",
            &[
                "GetStdHandle",
                "ReadFile",
                "WriteFile",
                "Sleep",
                "CloseHandle",
            ],
        )],
        &[0; 8],
        |a, l| {
            a.push(5)?;
            a.call(l.import(3))?;
            // The parent passed two handles of one writer. Closing
            // stdout must not invalidate stderr.
            a.push(-11)?;
            a.call(l.import(0))?;
            a.push(eax)?;
            a.call(l.import(4))?;
            for (i, std) in [-10, -12].into_iter().enumerate() {
                a.push(std)?;
                a.call(l.import(0))?;
                a.push(0)?;
                a.push(l.at(4) as u32)?;
                a.push(4)?;
                a.push(l.at(0) as u32)?;
                a.push(eax)?;
                a.call(l.import(i + 1))?;
            }
            a.ret()
        },
    );
    let names: &[&str] = &[
        "CreatePipe",
        "WriteFile",
        "PeekNamedPipe",
        "GetFileType",
        "CreateProcessA",
        "CloseHandle",
        "ReadFile",
        "GetLastError",
        "GetCurrentProcess",
        "DuplicateHandle",
    ];
    let mut data = vec![0; 160];
    data[16..20].copy_from_slice(b"ABCD");
    data[32..38].copy_from_slice(b"C.EXE\0");
    data[40] = 12; // SECURITY_ATTRIBUTES
    data[48] = 1;
    data[56] = 68; // STARTUPINFOA
    data[56 + 45] = 1; // STARTF_USESTDHANDLES
    let exe = program(&[("KERNEL32.DLL", names)], &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let fail = a.create_label();
        for at in [0, 8] {
            a.push(0)?;
            a.push(l.at(40) as u32)?;
            a.push(l.at(at + 4) as u32)?;
            a.push(l.at(at) as u32)?;
            a.call(f("CreatePipe"))?;
            expect_eax(a, fail, 1, 1)?;
            a.push(dword_ptr(l.at(at)))?;
            a.call(f("GetFileType"))?;
            expect_eax(a, fail, 2, 3)?;
        }
        for at in [16, 18] {
            a.push(0)?;
            a.push(l.at(20) as u32)?;
            a.push(2)?;
            a.push(l.at(at) as u32)?;
            a.push(dword_ptr(l.at(4)))?;
            a.call(f("WriteFile"))?;
            expect_eax(a, fail, 3, 1)?;
            expect_dword(a, fail, 4, l.at(20), 2)?;
        }
        for _ in 0..2 {
            a.push(l.at(28) as u32)?;
            a.push(l.at(24) as u32)?;
            a.push(l.at(20) as u32)?;
            a.push(2)?;
            a.push(l.at(144) as u32)?;
            a.push(dword_ptr(l.at(0)))?;
            a.call(f("PeekNamedPipe"))?;
            expect_eax(a, fail, 5, 1)?;
            expect_dword(a, fail, 6, l.at(144), 0x4241)?;
            expect_dword(a, fail, 7, l.at(20), 2)?;
            expect_dword(a, fail, 8, l.at(24), 4)?;
            expect_dword(a, fail, 9, l.at(28), 0)?;
        }
        a.call(f("GetCurrentProcess"))?;
        a.push(2)?; // DUPLICATE_SAME_ACCESS
        a.push(1)?;
        a.push(0)?; // desired access is ignored with DUPLICATE_SAME_ACCESS
        a.push(l.at(116) as u32)?; // STARTUPINFOA.hStdOutput
        a.push(eax)?;
        a.push(dword_ptr(l.at(12)))?;
        a.push(eax)?;
        a.call(f("DuplicateHandle"))?;
        expect_eax(a, fail, 18, 1)?;
        for (src, dst) in [(0, 112), (12, 120)] {
            a.mov(eax, dword_ptr(l.at(src)))?;
            a.mov(dword_ptr(l.at(dst)), eax)?;
        }
        a.push(l.at(124) as u32)?;
        a.push(l.at(56) as u32)?;
        for value in [0, 0, 0, 1, 0, 0, 0] {
            a.push(value)?;
        }
        a.push(l.at(32) as u32)?;
        a.call(f("CreateProcessA"))?;
        expect_eax(a, fail, 10, 1)?;
        for at in [12, 116] {
            a.push(dword_ptr(l.at(at)))?;
            a.call(f("CloseHandle"))?;
            expect_eax(a, fail, 11, 1)?;
        }
        for i in 0..2 {
            a.push(0)?;
            a.push(l.at(20) as u32)?;
            a.push(8)?;
            a.push(l.at(144) as u32)?;
            a.push(dword_ptr(l.at(8)))?;
            a.call(f("ReadFile"))?;
            if i == 0 {
                expect_eax(a, fail, 12, 1)?;
                expect_dword(a, fail, 13, l.at(20), 4)?;
                expect_dword(a, fail, 14, l.at(144), 0x4443_4241)?;
            } else {
                expect_eax(a, fail, 15, 0)?;
                a.call(f("GetLastError"))?;
                expect_eax(a, fail, 16, 109)?;
                expect_dword(a, fail, 17, l.at(20), 0)?;
            }
        }
        end_checks(a, fail)
    });
    let (code, text) = run_with(Win98Se, "pipe_child", exe, &[("C.EXE", child)]);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// Invalid handles and events clear the byte count even for overlapped
/// I/O, but a valid event gives access denied, not invalid handle.
#[test]
fn invalid_file_io_clears_the_count() {
    let names: &[&str] = &[
        "ReadFile",
        "WriteFile",
        "WriteConsoleA",
        "GetLastError",
        "CreateEventA",
    ];
    let exe = program(&[("KERNEL32.DLL", names)], &[0; 32], |a, l| {
        let fail = a.create_label();
        for value in [0, 0, 1, 0] {
            a.push(value)?;
        }
        a.call(l.import(4))?;
        a.mov(edi, eax)?;
        for event in [false, true] {
            for (i, ov) in [(0, false), (1, false), (0, true), (1, true), (2, false)] {
                a.mov(dword_ptr(l.at(0)), 999)?;
                a.push(if ov { l.at(8) as u32 } else { 0 })?;
                a.push(l.at(0) as u32)?;
                a.push(1)?;
                a.push(l.at(4) as u32)?;
                if event {
                    a.push(edi)?;
                } else {
                    a.push(0x1234)?;
                }
                a.call(l.import(i))?;
                expect_eax(a, fail, 1, 0)?;
                a.call(l.import(3))?;
                expect_eax(a, fail, 2, if event { 5 } else { 6 })?;
                expect_dword(a, fail, 3, l.at(0), 0)?;
            }
        }
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "invalid_io", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// Console and overlapped calls must not silently transfer pipe data.
/// A NULL source, unlike a NULL destination, transfers one byte.
#[test]
fn pipe_io_distinguishes_console_and_overlapped_calls() {
    let names: &[&str] = &[
        "CreatePipe",
        "ReadFile",
        "WriteFile",
        "ReadConsoleA",
        "WriteConsoleA",
        "GetLastError",
    ];
    let exe = program(&[("KERNEL32.DLL", names)], &[0; 40], |a, l| {
        let fail = a.create_label();
        a.push(0)?;
        a.push(0)?;
        a.push(l.at(4) as u32)?;
        a.push(l.at(0) as u32)?;
        a.call(l.import(0))?;
        expect_eax(a, fail, 1, 1)?;
        a.mov(dword_ptr(l.at(16)), 123)?;
        for (i, at, ov, null, error) in [
            (3, 0, false, false, 6),
            (3, 4, false, false, 6),
            (4, 0, false, false, 5),
            (4, 4, false, false, 6),
            (2, 4, true, false, 87),
            (2, 0, true, false, 5),
            (1, 4, true, false, 5),
            (2, 0, false, true, 5),
            (2, 4, true, true, 87),
            (2, 0, true, true, 5),
            (1, 0, true, true, 87),
            (1, 4, true, true, 87),
            (2, 4, false, true, 0),
            (1, 0, false, true, 87),
            (1, 4, false, true, 87),
            (1, 0, true, false, 87),
            (1, 0, false, false, 0),
        ] {
            a.mov(dword_ptr(l.at(8)), 999)?;
            a.push(if ov { l.at(16) as u32 } else { 0 })?;
            a.push(l.at(8) as u32)?;
            a.push(1)?;
            a.push(if null { 0 } else { l.at(12) as u32 })?;
            a.push(dword_ptr(l.at(at)))?;
            a.call(l.import(i))?;
            let ok = u32::from(error == 0);
            expect_eax(a, fail, 2, ok)?;
            if error != 0 {
                a.call(l.import(5))?;
                expect_eax(a, fail, 3, error)?;
            }
            expect_dword(a, fail, 4, l.at(8), if i == 3 { 999 } else { ok })?;
            if ov && !null {
                expect_dword(a, fail, 5, l.at(16), 123)?;
            }
        }
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "pipe_io", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// A blocked WriteFile must return the number of bytes accepted before
/// the last reader closed, rather than losing the count to error 109.
#[test]
fn pipe_write_returns_a_short_count_when_the_reader_closes() {
    let names: &[&str] = &[
        "CreatePipe",
        "WriteFile",
        "CreateThread",
        "Sleep",
        "WaitForSingleObject",
        "CloseHandle",
    ];
    let exe = program(&[("KERNEL32.DLL", names)], &[0; 144], |a, l| {
        let fail = a.create_label();
        a.push(64)?;
        a.push(0)?;
        a.push(l.at(4) as u32)?;
        a.push(l.at(0) as u32)?;
        a.call(l.import(0))?;
        expect_eax(a, fail, 1, 1)?;
        // CALL pushes the start address of the writer thread.
        let mut over = a.create_label();
        a.call(over)?;
        a.push(0)?;
        a.push(l.at(8) as u32)?;
        a.push(128)?;
        a.push(l.at(16) as u32)?;
        a.push(dword_ptr(l.at(4)))?;
        a.call(l.import(1))?;
        a.mov(dword_ptr(l.at(12)), eax)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(eax)?;
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(2))?;
        a.mov(esi, eax)?;
        a.push(20)?;
        a.call(l.import(3))?;
        a.push(0)?;
        a.push(esi)?;
        a.call(l.import(4))?;
        expect_eax(a, fail, 2, 258)?;
        a.push(dword_ptr(l.at(0)))?;
        a.call(l.import(5))?;
        expect_eax(a, fail, 3, 1)?;
        a.push(1000)?;
        a.push(esi)?;
        a.call(l.import(4))?;
        expect_eax(a, fail, 4, 0)?;
        expect_dword(a, fail, 5, l.at(12), 1)?;
        expect_dword(a, fail, 6, l.at(8), 64)?;
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "pipe_short", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// A duplicate keeps the pipe alive. Reusing the closed writer's slot
/// for another pipe must not reconnect either end to the old pipe.
#[test]
fn closing_the_last_pipe_writer_leaves_only_the_unread_bytes() {
    let names: &[&str] = &[
        "CreatePipe",
        "GetCurrentProcess",
        "DuplicateHandle",
        "CloseHandle",
        "ReadFile",
        "WriteFile",
        "PeekNamedPipe",
        "GetLastError",
        "WaitForSingleObject",
    ];
    let mut data = [0; 48];
    data[24..28].copy_from_slice(b"ABCD");
    let exe = program(&[("KERNEL32.DLL", names)], &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let fail = a.create_label();
        a.push(0)?;
        a.push(0)?;
        a.push(l.at(4) as u32)?;
        a.push(l.at(0) as u32)?;
        a.call(f("CreatePipe"))?;
        expect_eax(a, fail, 1, 1)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(0)))?;
        a.call(f("WaitForSingleObject"))?;
        expect_eax(a, fail, 5, u32::MAX)?;
        a.call(f("GetLastError"))?;
        expect_eax(a, fail, 6, 6)?;
        a.call(f("GetCurrentProcess"))?;
        a.push(2)?; // DUPLICATE_SAME_ACCESS
        a.push(0)?;
        a.push(0)?;
        a.push(l.at(8) as u32)?;
        a.push(eax)?;
        a.push(dword_ptr(l.at(4)))?;
        a.push(eax)?;
        a.call(f("DuplicateHandle"))?;
        expect_eax(a, fail, 2, 1)?;
        a.push(dword_ptr(l.at(4)))?;
        a.call(f("CloseHandle"))?;
        expect_eax(a, fail, 3, 1)?;
        for (i, (name, handle, size, error, count)) in [
            ("ReadFile", 8, 1, 5, 0),
            ("WriteFile", 0, 1, 5, 0),
            ("WriteFile", 8, 4, 0, 4),
            ("ReadFile", 0, 2, 0, 2),
            ("ReadFile", 0, 8, 0, 2),
            ("ReadFile", 0, 8, 109, 0),
            ("WriteFile", 16, 0, 0, 0),
            ("WriteFile", 16, 1, 109, 0),
        ]
        .into_iter()
        .enumerate()
        {
            // Close the duplicate just before draining the last bytes.
            if i == 4 {
                a.push(dword_ptr(l.at(8)))?;
                a.call(f("CloseHandle"))?;
                a.push(64)?;
                a.push(0)?;
                a.push(l.at(16) as u32)?;
                a.push(l.at(12) as u32)?;
                a.call(f("CreatePipe"))?;
                expect_eax(a, fail, 4, 1)?;
                a.push(dword_ptr(l.at(12)))?;
                a.call(f("CloseHandle"))?;
            }
            let check = 10 * (i as i32 + 1);
            a.mov(dword_ptr(l.at(20)), -1)?;
            a.push(0)?;
            a.push(l.at(20) as u32)?;
            a.push(size)?;
            a.push(l.at(if name == "WriteFile" { 24 } else { 32 }) as u32)?;
            a.push(dword_ptr(l.at(handle)))?;
            a.call(f(name))?;
            expect_eax(a, fail, check, u32::from(error == 0))?;
            if error != 0 {
                a.call(f("GetLastError"))?;
                expect_eax(a, fail, check + 1, error)?;
            }
            expect_dword(a, fail, check + 2, l.at(20), count)?;
        }
        expect_dword(a, fail, 90, l.at(32), 0x4443)?;
        a.push(0)?;
        a.push(l.at(20) as u32)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(0)))?;
        a.call(f("PeekNamedPipe"))?;
        expect_eax(a, fail, 91, 1)?;
        expect_dword(a, fail, 92, l.at(20), 0)?;
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "pipe_duplicate", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// PeekNamedPipe on a non-pipe writes nothing. Windows 98 SE gives
/// ERROR_INVALID_HANDLE for a file, NULL, a handle that isn't open,
/// INVALID_HANDLE_VALUE and the thread and process pseudo-handles. An
/// event gets ERROR_ACCESS_DENIED.
#[test]
fn peek_named_pipe_fails_for_handles_that_arent_pipes() {
    let names: &[&str] = &[
        "PeekNamedPipe",
        "CreateFileA",
        "CreateEventA",
        "GetLastError",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The counts at 0, the buffer at 10h, the name at 20h.
    let mut data = vec![0xCC; 0x20];
    data.extend_from_slice(b"T.EXE\0");
    let exe = program(imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let fail = a.create_label();
        a.push(0)?;
        a.push(0)?;
        a.push(3)?;
        a.push(0)?;
        a.push(1)?;
        a.push(0x8000_0000u32)?;
        a.push(l.at(0x20) as u32)?;
        a.call(f("CreateFileA"))?;
        a.mov(esi, eax)?;
        a.mov(ebx, 1)?;
        a.cmp(eax, -1)?;
        a.je(fail)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateEventA"))?;
        a.mov(edi, eax)?;
        let handles: [(Option<AsmRegister32>, u32, u32); 7] = [
            (Some(esi), 0, 6),
            (Some(edi), 0, 5),
            (None, 0, 6),
            (None, 0x1234, 6),
            (None, 0xFFFF_FFFF, 6),
            (None, 0xFFFF_FFFE, 6),
            (None, 0x7FFF_FFFF, 6),
        ];
        for (i, (register, handle, error)) in handles.into_iter().enumerate() {
            let n = 10 * (i as i32 + 1);
            a.push(l.at(8) as u32)?;
            a.push(l.at(4) as u32)?;
            a.push(l.at(0) as u32)?;
            a.push(16)?;
            a.push(l.at(0x10) as u32)?;
            match register {
                Some(r) => a.push(r)?,
                None => a.push(handle)?,
            }
            a.call(f("PeekNamedPipe"))?;
            expect_eax(a, fail, n, 0)?;
            a.call(f("GetLastError"))?;
            expect_eax(a, fail, n + 1, error)?;
            for (k, at) in [0, 4, 8, 0x10].into_iter().enumerate() {
                expect_dword(a, fail, n + 2 + k as i32, l.at(at), 0xCCCC_CCCC)?;
            }
        }
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "peek_named_pipe", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// Windows 98 SE's KERNEL32 checks the buffer GetCurrentDirectoryA,
/// GetWindowsDirectoryA and GetSystemDirectoryA write the path to: one
/// the program can't write to (0x104, in the first page, and NULL for the
/// last two) makes the call return 0 with ERROR_INVALID_PARAMETER (87),
/// and raises no exception. Yoda Stories' WaveMix calls
/// GetCurrentDirectoryA with its arguments swapped, a size of 0x10006DC0
/// and a buffer at 0x104, as its DLL loads (#3026). A probe gave these on
/// Windows 98 SE (`fixtures/probe-directory-buffer`).
#[test]
fn a_directory_in_a_buffer_the_program_cant_reach_fails_the_call() {
    let names: &[&str] = &[
        "GetCurrentDirectoryA",
        "GetWindowsDirectoryA",
        "GetSystemDirectoryA",
        "SetLastError",
        "GetLastError",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let exe = program(imports, &[0; 4], |a, l| {
        let fail = a.create_label();
        // Each call's arguments, the last one first, as they are pushed.
        let calls = [
            (0, [0x104, 0x1000_6DC0]),
            (0, [0x104, 260]),
            (1, [260, 0x104]),
            (1, [260, 0]),
            (2, [260, 0x104]),
            (2, [260, 0]),
        ];
        for (i, (function, [last, first])) in calls.into_iter().enumerate() {
            let n = 10 * (i as i32 + 1);
            a.push(0x1234)?;
            a.call(l.import(3))?;
            a.push(last)?;
            a.push(first)?;
            a.call(l.import(function))?;
            expect_eax(a, fail, n, 0)?;
            a.call(l.import(4))?;
            expect_eax(a, fail, n + 1, 87)?;
        }
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "directory_buffer", exe);
    assert_eq!(code, 0, "check {} failed: {}", code, text);
}

/// A program that sets its own unhandled exception filter, loads
/// MSVCRT.DLL, and ends with 1 if its filter is still in place after
/// that. Otherwise it puts back the one in place and writes to address
/// 0; its filter ends the process with 42.
fn filter_under_msvcrt() -> Vec<u8> {
    let names: &[&str] = &["SetUnhandledExceptionFilter", "LoadLibraryA", "ExitProcess"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    program(imports, b"MSVCRT.DLL\0\0", |a, l| {
        let mut filter = a.create_label();
        let mut over = a.create_label();
        let mut kept = a.create_label();
        // The address of a jump to the filter, in EDI.
        a.call(over)?;
        a.jmp(filter)?;
        a.set_label(&mut over)?;
        a.pop(edi)?;
        a.push(edi)?;
        a.call(l.import(0))?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(1))?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.cmp(eax, edi)?;
        a.je(kept)?;
        a.push(eax)?;
        a.call(l.import(0))?;
        a.mov(dword_ptr(0), 0)?;
        a.set_label(&mut kept)?;
        a.mov(eax, 1)?;
        a.ret()?;
        a.set_label(&mut filter)?;
        a.push(42)?;
        a.call(l.import(2))?;
        a.ret_1(4)
    })
}

/// MSVCRT.DLL's entry point puts its unhandled exception filter in place
/// of the program's, and for an exception that isn't C++'s its filter
/// calls the program's, as Windows 98 SE's MSVCRT.DLL does
/// (fixtures/probe-msvcrt-filter).
#[test]
fn msvcrt_takes_the_filter_and_calls_the_one_before() {
    let (code, text) = run(Win98Se, "msvcrt_filter", filter_under_msvcrt());
    assert_eq!(code, 42, "{text}");
    // Under Windows 95, which no probe ran on, the runtime's filter goes
    // in place only of none, as before.
    let (code, text) = run(Win95, "msvcrt_filter_95", filter_under_msvcrt());
    assert_eq!(code, 1, "{text}");
}

/// A program that sets filter A, loads MSVCRT.DLL, sets filter B and
/// frees MSVCRT.DLL, and ends with 2 unless A is back in place; then
/// sets A, loads CRTDLL.DLL, and ends with 3 unless A is still in place,
/// or with 0.
fn filter_after_msvcrt_and_crtdll() -> Vec<u8> {
    let names: &[&str] = &[
        "SetUnhandledExceptionFilter",
        "LoadLibraryA",
        "FreeLibrary",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    program(imports, b"MSVCRT.DLL\0\0CRTDLL.DLL\0\0", |a, l| {
        let mut over = a.create_label();
        let mut fail = a.create_label();
        // Filter A's address, which is never called, in EDI.
        a.call(over)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.pop(edi)?;
        a.push(edi)?;
        a.call(l.import(0))?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(1))?;
        a.mov(esi, eax)?;
        a.push(0x1234)?;
        a.call(l.import(0))?;
        a.push(esi)?;
        a.call(l.import(2))?;
        a.mov(ebx, 2)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.cmp(eax, edi)?;
        a.jne(fail)?;
        a.push(edi)?;
        a.call(l.import(0))?;
        a.push(l.at(12) as i32)?;
        a.call(l.import(1))?;
        a.mov(ebx, 3)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.cmp(eax, edi)?;
        a.jne(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(3))?;
        a.ret()
    })
}

/// MSVCRT.DLL's last FreeLibrary puts back the filter there was before
/// it loaded, whatever filter is in place then, and CRTDLL.DLL leaves
/// the program's filter as it is, as on Windows 98 SE
/// (fixtures/probe-msvcrt-filter, `crtuef2.c`).
#[test]
fn msvcrt_gives_the_filter_back_and_crtdll_leaves_it() {
    let (code, text) = run(Win98Se, "msvcrt_filter_back", filter_after_msvcrt_and_crtdll());
    assert_eq!(code, 0, "{text}");
}

/// A DLL, PLUGIN.DLL, that imports malloc from CRTDLL.DLL and whose
/// DllMain returns TRUE.
fn crtdll_plugin_dll() -> Vec<u8> {
    const DLL_BASE: u32 = 0x1000_0000;
    let mut b = Builder::dll(DLL_BASE, "PLUGIN.DLL");
    let malloc = [Imp::Name("malloc")];
    b.imports(&[("CRTDLL.DLL", &malloc[..])]);
    let rva = b.next_rva();
    let code = [0xB8, 1, 0, 0, 0, 0xC2, 12, 0];
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), rva);
    b.entry(rva);
    b.build()
}

/// A program that ends with 0, or with the number of the first check
/// that fails. With no filter set it loads PLUGIN.DLL, whose import
/// from CRTDLL.DLL brings the built-in MSVCRT.DLL (2), finds no filter
/// in place (3), sets filter B and frees PLUGIN.DLL, and finds B still
/// in place (4). It sets filter A, looks up CRTDLL.DLL's malloc with
/// GetProcAddress (5), which brings MSVCRT.DLL (6), and finds A still in
/// place (7). It loads MSVCRT.DLL itself, and finds another filter in
/// place (8). A load that fails ends it with 1.
fn filter_under_crtdll() -> Vec<u8> {
    let names: &[&str] = &[
        "SetUnhandledExceptionFilter",
        "LoadLibraryA",
        "FreeLibrary",
        "ExitProcess",
        "GetProcAddress",
        "GetModuleHandleA",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = b"CRTDLL.DLL\0\0MSVCRT.DLL\0\0malloc\0\0PLUGIN.DLL\0".to_vec();
    data.resize(48, 0);
    program(imports, &data, |a, l| {
        let (crtdll, msvcrt, malloc, plugin) = (l.at(0), l.at(12), l.at(24), l.at(32));
        let mut over = a.create_label();
        let mut fail = a.create_label();
        // The filters' address, which is never called, in EDI.
        a.call(over)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.pop(edi)?;
        // EAX is the filter in place, which goes back in place.
        let filter = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.push(0)?;
            a.call(l.import(0))?;
            a.mov(esi, eax)?;
            a.push(eax)?;
            a.call(l.import(0))?;
            a.mov(eax, esi)
        };
        let msvcrt_there = |a: &mut CodeAssembler, check: u32| -> Result<(), IcedError> {
            a.mov(ebx, check)?;
            a.push(msvcrt as i32)?;
            a.call(l.import(5))?;
            a.test(eax, eax)
        };
        a.mov(ebx, 1)?;
        a.push(plugin as i32)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        a.jz(fail)?;
        a.mov(ebp, eax)?;
        msvcrt_there(a, 2)?;
        a.jz(fail)?;
        a.mov(ebx, 3)?;
        filter(a)?;
        a.test(eax, eax)?;
        a.jnz(fail)?;
        a.push(edi)?;
        a.call(l.import(0))?;
        a.push(ebp)?;
        a.call(l.import(2))?;
        a.mov(ebx, 4)?;
        filter(a)?;
        a.cmp(eax, edi)?;
        a.jne(fail)?;
        a.mov(ebx, 1)?;
        a.push(crtdll as i32)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        a.jz(fail)?;
        a.mov(ebx, 5)?;
        a.push(malloc as i32)?;
        a.push(eax)?;
        a.call(l.import(4))?;
        a.test(eax, eax)?;
        a.jz(fail)?;
        msvcrt_there(a, 6)?;
        a.jz(fail)?;
        a.mov(ebx, 7)?;
        filter(a)?;
        a.cmp(eax, edi)?;
        a.jne(fail)?;
        a.mov(ebx, 1)?;
        a.push(msvcrt as i32)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        a.jz(fail)?;
        a.mov(ebx, 8)?;
        filter(a)?;
        a.cmp(eax, edi)?;
        a.je(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(3))?;
        a.ret()
    })
}

/// On Windows 98 SE, CRTDLL.DLL is a runtime of its own that never
/// touches the filter, whether a DLL imports from it or GetProcAddress
/// looks up its export, and MSVCRT.DLL loaded after it takes the filter
/// (fixtures/probe-msvcrt-filter, `crtuef3.c`'s steps 5 and 6). The
/// built-in CRTDLL.DLL forwards to MSVCRT.DLL, which leaves the filter
/// until a load of MSVCRT.DLL itself.
#[test]
fn crtdll_leaves_the_filter_until_msvcrt_loads() {
    let more = [("PLUGIN.DLL", crtdll_plugin_dll())];
    let (code, text) = run_with(Win98Se, "crtdll_filter", filter_under_crtdll(), &more);
    assert_eq!(code, 0, "{text}");
}

/// BROKEN.DLL, which imports MSVCRT.DLL's malloc and then a function of
/// NOWHERE.DLL, a file there is none of.
fn broken_dll_after_msvcrt() -> Vec<u8> {
    const DLL_BASE: u32 = 0x1100_0000;
    let mut b = Builder::dll(DLL_BASE, "BROKEN.DLL");
    let malloc = [Imp::Name("malloc")];
    let missing = [Imp::Name("Missing")];
    b.imports(&[("MSVCRT.DLL", &malloc[..]), ("NOWHERE.DLL", &missing[..])]);
    let rva = b.next_rva();
    let code = [0xB8, 1, 0, 0, 0, 0xC2, 12, 0];
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), rva);
    b.entry(rva);
    b.build()
}

/// A program that ends with 0, or with the number of the first check
/// that fails. It loads PLUGIN.DLL, which brings MSVCRT.DLL for
/// CRTDLL.DLL's forwarders without the filter (1), sets filter A, and
/// loads BROKEN.DLL, which fails (2), and finds A still in place (3).
fn filter_after_a_failed_load() -> Vec<u8> {
    let names: &[&str] = &["SetUnhandledExceptionFilter", "LoadLibraryA", "ExitProcess"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = b"PLUGIN.DLL\0\0BROKEN.DLL\0".to_vec();
    data.resize(32, 0);
    program(imports, &data, |a, l| {
        let (plugin, broken) = (l.at(0) as i32, l.at(12) as i32);
        let mut over = a.create_label();
        let mut fail = a.create_label();
        // The filter's address, which is never called, in EDI.
        a.call(over)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.pop(edi)?;
        a.mov(ebx, 1)?;
        a.push(plugin)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        a.jz(fail)?;
        a.push(edi)?;
        a.call(l.import(0))?;
        a.mov(ebx, 2)?;
        a.push(broken)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        a.jnz(fail)?;
        a.mov(ebx, 3)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.cmp(eax, edi)?;
        a.jne(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(2))?;
        a.ret()
    })
}

/// MSVCRT.DLL, there for CRTDLL.DLL's forwarders, doesn't keep the filter
/// it took for a DLL that imports it when that DLL's load fails: the
/// load is taken back, the filter with it. No probe shows what Windows
/// 98 SE does there (#4641).
#[test]
fn a_failed_load_leaves_the_filter() {
    let more = [
        ("PLUGIN.DLL", crtdll_plugin_dll()),
        ("BROKEN.DLL", broken_dll_after_msvcrt()),
    ];
    let (code, text) = run_with(Win98Se, "failed_load_filter", filter_after_a_failed_load(), &more);
    assert_eq!(code, 0, "{text}");
}

/// A program that sets filter A, loads MSVCRT.DLL as data, and ends
/// with 2 unless A is still in place; then loads it with LoadLibraryA,
/// and ends with 3 if A is still in place, or with 0. A load that fails
/// ends it with 1.
fn filter_after_msvcrt_as_data() -> Vec<u8> {
    let names: &[&str] = &[
        "SetUnhandledExceptionFilter",
        "LoadLibraryExA",
        "LoadLibraryA",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    program(imports, b"MSVCRT.DLL\0\0", |a, l| {
        let msvcrt = l.at(0) as i32;
        let mut over = a.create_label();
        let mut fail = a.create_label();
        a.call(over)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.pop(edi)?;
        a.push(edi)?;
        a.call(l.import(0))?;
        a.mov(ebx, 1)?;
        // LOAD_LIBRARY_AS_DATAFILE.
        a.push(2)?;
        a.push(0)?;
        a.push(msvcrt)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        a.jz(fail)?;
        a.mov(ebx, 2)?;
        a.push(edi)?;
        a.call(l.import(0))?;
        a.cmp(eax, edi)?;
        a.jne(fail)?;
        a.mov(ebx, 1)?;
        a.push(msvcrt)?;
        a.call(l.import(2))?;
        a.test(eax, eax)?;
        a.jz(fail)?;
        a.mov(ebx, 3)?;
        a.push(edi)?;
        a.call(l.import(0))?;
        a.cmp(eax, edi)?;
        a.je(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(3))?;
        a.ret()
    })
}

/// A data load runs no entry point, so on Windows 98 SE MSVCRT.DLL
/// loaded as data leaves the program's filter in place
/// (fixtures/probe-msvcrt-filter, `crtuef3.c`'s step 9); the built-in
/// one, which a data load attaches (#4202), puts it back, and takes it at
/// the plain load after.
#[test]
fn msvcrt_as_data_leaves_the_filter() {
    let (code, text) = run(Win98Se, "msvcrt_data_filter", filter_after_msvcrt_as_data());
    assert_eq!(code, 0, "{text}");
}

/// A program that loads QUARTZ.DLL with LoadLibraryExA's `flags` and
/// frees it again, and ends with a bit for each time MSVCRT.DLL is in the
/// process: before (1), while QUARTZ.DLL is loaded (2), after (4); and 8
/// if the load failed.
fn msvcrt_with_quartz(flags: i32) -> Vec<u8> {
    let names: &[&str] = &["LoadLibraryExA", "GetModuleHandleA", "FreeLibrary"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = b"QUARTZ.DLL\0\0MSVCRT.DLL\0".to_vec();
    data.resize(32, 0);
    program(imports, &data, |a, l| {
        let (quartz, msvcrt) = (l.at(0) as i32, l.at(12) as i32);
        let here = |a: &mut CodeAssembler, bit: u32| -> Result<(), IcedError> {
            let mut skip = a.create_label();
            a.push(msvcrt)?;
            a.call(l.import(1))?;
            a.test(eax, eax)?;
            a.jz(skip)?;
            a.or(ebx, bit)?;
            a.set_label(&mut skip)?;
            a.nop()
        };
        a.push(ebx)?;
        a.xor(ebx, ebx)?;
        here(a, 1)?;
        a.push(flags)?;
        a.push(0)?;
        a.push(quartz)?;
        a.call(l.import(0))?;
        a.mov(esi, eax)?;
        let mut loaded = a.create_label();
        a.test(eax, eax)?;
        a.jnz(loaded)?;
        a.or(ebx, 8)?;
        a.set_label(&mut loaded)?;
        here(a, 2)?;
        a.push(esi)?;
        a.call(l.import(2))?;
        here(a, 4)?;
        a.mov(eax, ebx)?;
        a.pop(ebx)?;
        a.ret()
    })
}

/// Windows 98 SE's QUARTZ.DLL (DirectX 9.0c's) imports MSVCRT.DLL, so
/// loading it loads MSVCRT.DLL, and freeing it frees MSVCRT.DLL again;
/// the built-in QUARTZ.DLL does the same (`system_imports`). Loaded as
/// data (2) it loads no imports. Windows 98 SE loads them with
/// DONT_RESOLVE_DLL_REFERENCES (1) as without it
/// (fixtures/probe-system-imports). The imports of Windows 95's DLLs and
/// of the first edition of Windows 98's haven't been read yet (#4102,
/// #4629), so there it loads nothing more.
#[test]
fn quartz_brings_msvcrt_under_windows_98() {
    let quartz = |version, test, flags| run(version, test, msvcrt_with_quartz(flags)).0;
    assert_eq!(quartz(Win98Se, "quartz_msvcrt", 0), 2);
    assert_eq!(quartz(Win98Se, "quartz_msvcrt_data", 2), 0);
    assert_eq!(quartz(Win98Se, "quartz_msvcrt_unresolved", 1), 2);
    assert_eq!(quartz(Win98, "quartz_msvcrt", 0), 0);
    assert_eq!(quartz(Win95, "quartz_msvcrt", 0), 0);
}

/// A program that loads QUARTZ.DLL as data, then with LoadLibraryA, then
/// frees the second, and ends with a bit for each time MSVCRT.DLL is in
/// the process: after the data load (1), after the plain one (2), after
/// the FreeLibrary (4); 8 if a load failed, 16 if GetModuleHandle finds
/// QUARTZ.DLL after the data load, 32 if GetProcAddress finds
/// DllGetClassObject in the data load, and 64 if it doesn't in the plain
/// one.
fn msvcrt_with_quartz_after_data() -> Vec<u8> {
    let names: &[&str] = &[
        "LoadLibraryExA",
        "GetModuleHandleA",
        "LoadLibraryA",
        "FreeLibrary",
        "GetProcAddress",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = b"QUARTZ.DLL\0\0MSVCRT.DLL\0\0DllGetClassObject\0".to_vec();
    data.resize(48, 0);
    program(imports, &data, |a, l| {
        let (quartz, msvcrt) = (l.at(0) as i32, l.at(12) as i32);
        let export = l.at(24) as i32;
        let here = |a: &mut CodeAssembler, bit: u32| -> Result<(), IcedError> {
            let mut skip = a.create_label();
            a.push(msvcrt)?;
            a.call(l.import(1))?;
            a.test(eax, eax)?;
            a.jz(skip)?;
            a.or(ebx, bit)?;
            a.set_label(&mut skip)?;
            a.nop()
        };
        let failed = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            let mut loaded = a.create_label();
            a.test(eax, eax)?;
            a.jnz(loaded)?;
            a.or(ebx, 8)?;
            a.set_label(&mut loaded)?;
            a.nop()
        };
        a.push(ebx)?;
        a.xor(ebx, ebx)?;
        // LOAD_LIBRARY_AS_DATAFILE.
        a.push(2)?;
        a.push(0)?;
        a.push(quartz)?;
        a.call(l.import(0))?;
        failed(a)?;
        a.mov(edi, eax)?;
        here(a, 1)?;
        let mut no_code = a.create_label();
        a.push(export)?;
        a.push(edi)?;
        a.call(l.import(4))?;
        a.test(eax, eax)?;
        a.jz(no_code)?;
        a.or(ebx, 32)?;
        a.set_label(&mut no_code)?;
        let mut hidden = a.create_label();
        a.push(quartz)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        a.jz(hidden)?;
        a.or(ebx, 16)?;
        a.set_label(&mut hidden)?;
        a.push(quartz)?;
        a.call(l.import(2))?;
        failed(a)?;
        a.mov(esi, eax)?;
        here(a, 2)?;
        let mut code = a.create_label();
        a.push(export)?;
        a.push(esi)?;
        a.call(l.import(4))?;
        a.test(eax, eax)?;
        a.jnz(code)?;
        a.or(ebx, 64)?;
        a.set_label(&mut code)?;
        a.push(esi)?;
        a.call(l.import(3))?;
        here(a, 4)?;
        a.mov(eax, ebx)?;
        a.pop(ebx)?;
        a.ret()
    })
}

/// On Windows 98 SE a data load maps QUARTZ.DLL without its imports, where
/// GetModuleHandle doesn't find it, and a LoadLibrary after it loads the
/// DLL with them, which its FreeLibrary takes away again
/// (fixtures/probe-system-imports, the `data` and `dataplain` steps).
/// The built-in QUARTZ.DLL is mapped as data from its file
/// (`loader::builtin_as_data`), where GetProcAddress finds no code to
/// run.
#[test]
fn quartz_loaded_as_data_first_brings_msvcrt_later() {
    let exe = msvcrt_with_quartz_after_data();
    assert_eq!(run(Win98Se, "quartz_data_then_plain", exe).0, 2);
}

/// A program that makes DirectShow's filter graph with CoCreateInstance,
/// and ends with a bit for each time MSVCRT.DLL is in the process: before
/// (1) and after (2); and 4 if CoCreateInstance failed. With `data_first`
/// it loads QUARTZ.DLL as data first.
fn msvcrt_with_filter_graph(data_first: bool) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["GetModuleHandleA", "LoadLibraryExA"]),
        ("OLE32.DLL", &["CoInitialize", "CoCreateInstance"]),
    ];
    // CLSID_FilterGraph and IID_IGraphBuilder as they are in memory, the
    // module's name, and the place for the graph.
    let mut data: Vec<u8> = vec![
        0xB3, 0xEB, 0x36, 0xE4, 0x4F, 0x52, 0xCE, 0x11, 0x9F, 0x53, 0x00, 0x20, 0xAF, 0x0B, 0xA7,
        0x70, 0xA9, 0x68, 0xA8, 0x56, 0xD4, 0x0A, 0xCE, 0x11, 0xB0, 0x3A, 0x00, 0x20, 0xAF, 0x0B,
        0xA7, 0x70,
    ];
    data.extend_from_slice(b"MSVCRT.DLL\0");
    data.resize(64, 0);
    data.extend_from_slice(b"QUARTZ.DLL\0");
    data.resize(80, 0);
    program(imports, &data, |a, l| {
        let msvcrt = l.at(32) as i32;
        let here = |a: &mut CodeAssembler, bit: u32| -> Result<(), IcedError> {
            let mut skip = a.create_label();
            a.push(msvcrt)?;
            a.call(l.import(0))?;
            a.test(eax, eax)?;
            a.jz(skip)?;
            a.or(ebx, bit)?;
            a.set_label(&mut skip)?;
            a.nop()
        };
        a.push(ebx)?;
        a.xor(ebx, ebx)?;
        here(a, 1)?;
        if data_first {
            // LOAD_LIBRARY_AS_DATAFILE.
            a.push(2)?;
            a.push(0)?;
            a.push(l.at(64) as i32)?;
            a.call(l.import(1))?;
        }
        a.push(0)?;
        a.call(l.import(2))?;
        // CoCreateInstance(clsid, NULL, CLSCTX_INPROC_SERVER, iid, out).
        a.push(l.at(48) as i32)?;
        a.push(l.at(16) as i32)?;
        a.push(1)?;
        a.push(0)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(3))?;
        let mut made = a.create_label();
        a.test(eax, eax)?;
        a.jz(made)?;
        a.or(ebx, 4)?;
        a.set_label(&mut made)?;
        here(a, 2)?;
        a.mov(eax, ebx)?;
        a.pop(ebx)?;
        a.ret()
    })
}

/// COM loads a class's DLL as LoadLibrary does, its imports with it, so
/// on Windows 98 SE the filter graph's QUARTZ.DLL brings MSVCRT.DLL; the
/// built-in COM does the same (`loader::map_builtin_named`), also after a
/// data load of QUARTZ.DLL, which brings no imports.
#[test]
fn a_filter_graph_brings_msvcrt_under_windows_98() {
    let exe = msvcrt_with_filter_graph;
    assert_eq!(run(Win98Se, "graph_msvcrt", exe(false)).0, 2);
    assert_eq!(run(Win98Se, "graph_msvcrt_data", exe(true)).0, 2);
    assert_eq!(run(Win95, "graph_msvcrt", exe(false)).0, 0);
}

#[test]
fn console_title_a_reads_the_title_set_by_the_guest() {
    let names = [
        "SetConsoleTitleA",
        "GetConsoleTitleA",
        "FreeConsole",
        "SetLastError",
        "GetLastError",
        "AllocConsole",
        "CreateFileA",
        "SetStdHandle",
        "GetStdHandle",
        "GetConsoleMode",
    ];
    let data = b"TitleProbe\0.............NUL\0";
    let exe = program(&[("KERNEL32.DLL", &names)], data, |a, l| {
        let fail = a.create_label();
        a.push(l.at(0) as u32)?;
        a.call(l.import(0))?;
        expect_eax(a, fail, 1, 1)?;

        a.push(12)?;
        a.push(l.at(11) as u32)?;
        a.call(l.import(1))?;
        expect_eax(a, fail, 2, 10)?;
        expect_dword(a, fail, 3, l.at(11), u32::from_le_bytes(*b"Titl"))?;
        expect_dword(a, fail, 4, l.at(15), u32::from_le_bytes(*b"ePro"))?;
        expect_dword(a, fail, 5, l.at(19), u32::from_le_bytes(*b"be\0."))?;

        // Win98 SE fills a short buffer without writing a terminator.
        a.mov(dword_ptr(l.at(11)), 0x2e2e_2e2e)?;
        a.push(3)?;
        a.push(l.at(11) as u32)?;
        a.call(l.import(1))?;
        expect_eax(a, fail, 6, 3)?;
        expect_dword(a, fail, 7, l.at(11), u32::from_le_bytes(*b"Tit."))?;

        a.push(4660)?;
        a.call(l.import(3))?;
        a.call(l.import(2))?;
        expect_eax(a, fail, 8, 1)?;
        a.call(l.import(4))?;
        expect_eax(a, fail, 9, 0)?;
        a.push(4660)?;
        a.call(l.import(3))?;
        a.push(12)?;
        a.push(l.at(11) as u32)?;
        a.call(l.import(1))?;
        expect_eax(a, fail, 10, 0)?;
        a.call(l.import(4))?;
        expect_eax(a, fail, 11, 1)?;
        expect_dword(a, fail, 12, l.at(11), u32::from_le_bytes(*b"Tit."))?;

        // Redirected standard output does not attach a console.
        a.push(0)?;
        a.push(0)?;
        a.push(3)?;
        a.push(0)?;
        a.push(3)?;
        a.push(0xc000_0000u32)?;
        a.push(l.at(24) as u32)?;
        a.call(l.import(6))?;
        a.mov(ebx, 13)?;
        a.cmp(eax, -1)?;
        a.je(fail)?;
        a.mov(esi, eax)?;
        a.push(eax)?;
        a.push(-11)?;
        a.call(l.import(7))?;
        expect_eax(a, fail, 14, 1)?;

        a.push(4660)?;
        a.call(l.import(3))?;
        a.call(l.import(2))?;
        expect_eax(a, fail, 15, 0)?;
        a.call(l.import(4))?;
        expect_eax(a, fail, 16, 1)?;

        a.push(4660)?;
        a.call(l.import(3))?;
        a.call(l.import(5))?;
        expect_eax(a, fail, 17, 1)?;
        a.call(l.import(4))?;
        expect_eax(a, fail, 18, 4660)?;
        a.push(-11)?;
        a.call(l.import(8))?;
        a.mov(ebx, 19)?;
        a.cmp(eax, esi)?;
        a.jne(fail)?;
        a.push(l.at(11) as u32)?;
        a.push(eax)?;
        a.call(l.import(9))?;
        expect_eax(a, fail, 20, 0)?;
        a.call(l.import(4))?;
        expect_eax(a, fail, 21, 6)?;
        a.push(12)?;
        a.push(l.at(11) as u32)?;
        a.call(l.import(1))?;
        expect_eax(a, fail, 22, 1)?;
        expect_dword(a, fail, 23, l.at(11), u32::from_le_bytes(*b"T\0t."))?;

        a.call(l.import(2))?;
        expect_eax(a, fail, 24, 1)?;
        a.push(-11)?;
        a.call(l.import(8))?;
        a.mov(ebx, 25)?;
        a.cmp(eax, esi)?;
        a.jne(fail)?;
        end_checks(a, fail)
    });
    let (code, text) = run(Win98Se, "console_title_a", exe);
    assert_eq!(code, 0, "console title check {code} failed: {text}");
}

/// A console child changes its parent's title only if it shares the
/// console. A suspended child does not change it until it runs.
#[test]
fn console_titles_follow_child_console_attachment() {
    let child_names = ["GetConsoleTitleA", "SetConsoleTitleA", "GetLastError"];
    let child = |title: &[u8; 4], attached: bool| {
        let data = b"Kid\0....";
        program(&[("KERNEL32.DLL", &child_names)], data, |a, l| {
            let fail = a.create_label();
            a.push(4)?;
            a.push(l.at(4) as u32)?;
            a.call(l.import(0))?;
            let len = if attached {
                title.iter().position(|&byte| byte == 0).unwrap() as u32
            } else {
                0
            };
            expect_eax(a, fail, 1, len)?;
            expect_dword(a, fail, 2, l.at(4), u32::from_le_bytes(*title))?;
            a.push(l.at(0) as u32)?;
            a.call(l.import(1))?;
            expect_eax(a, fail, 3, u32::from(attached))?;
            if !attached {
                a.call(l.import(2))?;
                expect_eax(a, fail, 4, 1)?;
            }
            end_checks(a, fail)
        })
    };
    let names = [
        "CreateProcessA",
        "ResumeThread",
        "WaitForSingleObject",
        "GetExitCodeProcess",
        "SetConsoleTitleA",
        "GetConsoleTitleA",
    ];
    let mut data = [0; 128];
    data[..24].copy_from_slice(b"c.EXE\0N.EXE\0D.EXE\0New\0\0\0");
    data[24..28].copy_from_slice(b"Dad\0");
    data[32] = 68; // STARTUPINFOA
    let exe = program(&[("KERNEL32.DLL", &names)], &data, |a, l| {
        let fail = a.create_label();
        let read_title = |a: &mut CodeAssembler, check, title| {
            a.push(4)?;
            a.push(l.at(28) as u32)?;
            a.call(l.import(5))?;
            expect_eax(a, fail, check, 3)?;
            expect_dword(a, fail, check, l.at(28), u32::from_le_bytes(title))
        };
        for (check, name, flags, expected) in [
            (10, 0, 4, *b"Kid\0"),  // CREATE_SUSPENDED
            (20, 6, 16, *b"Dad\0"), // CREATE_NEW_CONSOLE
            (30, 12, 8, *b"Dad\0"), // DETACHED_PROCESS
        ] {
            a.push(l.at(24) as u32)?;
            a.call(l.import(4))?;
            expect_eax(a, fail, check, 1)?;
            if flags == 16 {
                a.mov(dword_ptr(l.at(44)), l.at(18) as u32)?; // lpTitle
            } else {
                a.mov(dword_ptr(l.at(44)), 0)?;
            }
            a.push(l.at(100) as u32)?; // PROCESS_INFORMATION
            a.push(l.at(32) as u32)?;
            a.push(0)?;
            a.push(0)?;
            a.push(flags)?;
            a.push(0)?;
            a.push(0)?;
            a.push(0)?;
            a.push(0)?;
            a.push(l.at(name) as u32)?;
            a.call(l.import(0))?;
            expect_eax(a, fail, check + 1, 1)?;
            if flags == 4 {
                read_title(a, check + 2, *b"Dad\0")?;
                a.push(dword_ptr(l.at(104)))?;
                a.call(l.import(1))?;
                expect_eax(a, fail, check + 3, 1)?;
            }
            a.push(-1)?;
            a.push(dword_ptr(l.at(100)))?;
            a.call(l.import(2))?;
            expect_eax(a, fail, check + 4, 0)?;
            a.push(l.at(116) as u32)?;
            a.push(dword_ptr(l.at(100)))?;
            a.call(l.import(3))?;
            expect_eax(a, fail, check + 5, 1)?;
            expect_dword(a, fail, check + 6, l.at(116), 0)?;
            read_title(a, check + 7, expected)?;
        }
        end_checks(a, fail)
    });
    let children = [
        ("C.EXE", child(b"c\0..", true)),
        ("N.EXE", child(b"New\0", true)),
        ("D.EXE", child(b"....", false)),
    ];
    let (code, text) = run_with(Win98Se, "console_title_child", exe, &children);
    assert_eq!(code, 0, "console title child check {code} failed: {text}");
}

/// Push `args` (the first pushed last, as C does) and call `target`.
fn call_args(
    a: &mut CodeAssembler,
    target: AsmMemoryOperand,
    args: &[i32],
) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg)?;
    }
    a.call(target)
}

/// The INF the SETUPAPI test reads: a string, a quoted field, a line
/// without a key, two lines of one key, and an install section whose
/// file goes to a folder id the program sets.
const SETUPAPI_INF: &[u8] = b"[Version]\r\n\
Signature=\"$Chicago$\"\r\n\
[Strings]\r\n\
NAME=\"Probe\"\r\n\
[First]\r\n\
key1 = one, \"two, three\", %NAME%\r\n\
nokey, field2\r\n\
Key1 = second\r\n\
[Install]\r\n\
CopyFiles=Files.Copy\r\n\
[DestinationDirs]\r\n\
Files.Copy=49000\r\n\
[Files.Copy]\r\n\
INST.TXT,SRC.TXT,,0\r\n";

/// Windows 98 has a SETUPAPI.DLL that reads INF files and copies files
/// through queues, as the ADVPACK.DLL of DirectX Media 6.0's
/// DXM6PTCH.EXE does (fixtures/probe-setupapi has what Windows 98 SE
/// does). The program finds lines by key, case aside, reads fields with
/// the strings put in, gets ERROR_INSUFFICIENT_BUFFER with the size for
/// a buffer too small, ERROR_LINE_NOT_FOUND for a section that isn't
/// there, and ERROR_INVALID_PARAMETER for a folder id below 0x8000. A
/// queue's copy and an install's file go through its callback, which
/// hears 7 notifications for each one file, and an install with flags
/// past SPINST_FILES fails with ERROR_INVALID_FLAGS. It ends with the
/// number of the first check that failed, or 0. Without the DLL, it
/// doesn't start.
#[test]
fn setupapi_reads_infs_and_copies_through_queues() {
    let names: &[&str] = &[
        "SetupOpenInfFileA",
        "SetupFindFirstLineA",
        "SetupGetStringFieldA",
        "SetupGetLineTextA",
        "SetupFindNextMatchLineA",
        "SetupSetDirectoryIdA",
        "SetupOpenFileQueue",
        "SetupInitDefaultQueueCallbackEx",
        "SetupQueueCopyA",
        "SetupCommitFileQueueA",
        "SetupDefaultQueueCallbackA",
        "SetupInstallFromInfSectionA",
    ];
    let kernel32: &[&str] = &["GetLastError", "GetFileAttributesA"];
    let imports: &[(&str, &[&str])] = &[("SETUPAPI.DLL", names), ("KERNEL32.DLL", kernel32)];
    let mut data = vec![0u8; 0x300];
    let mut put = |at: usize, text: &[u8]| data[at..at + text.len()].copy_from_slice(text);
    put(0x000, b"C:\\TEST.INF\0");
    put(0x020, b"First\0");
    put(0x028, b"KEY1\0");
    put(0x030, b"Missing\0");
    put(0x040, b"C:\\DEST\0");
    put(0x050, b"C:\\\0");
    put(0x058, b"SRC.TXT\0");
    put(0x060, b"COPY.TXT\0");
    put(0x070, b"Disk\0");
    put(0x078, b"Install\0");
    put(0x080, b"C:\\DEST\\COPY.TXT\0");
    put(0x0A0, b"C:\\DEST\\INST.TXT\0");
    put(0x0C0, b"key1\0");
    // Two INFCONTEXTs at 100h and 110h; the size at 120h, the INF at
    // 124h, the queue at 128h, the default callback's context at 12Ch,
    // the notifications counted at 130h, the callback's address at 134h;
    // the buffer at 200h.
    let exe = program(imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let k =
            |name: &str| l.import(names.len() + kernel32.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| l.at(offset) as i32;
        let var = |offset: u32| dword_ptr(l.at(offset));
        let mut fail = a.create_label();
        // The callback: count, then the default callback's answer.
        let mut over = a.create_label();
        a.call(over)?;
        a.inc(dword_ptr(l.at(0x130)))?;
        a.jmp(f("SetupDefaultQueueCallbackA"))?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        a.mov(var(0x134), eax)?;

        a.mov(ebx, 1)?;
        call_args(a, f("SetupOpenInfFileA"), &[at(0), 0, 2, 0])?;
        a.cmp(eax, -1)?;
        a.je(fail)?;
        a.mov(var(0x124), eax)?;

        a.mov(ebx, 2)?;
        for arg in [at(0x100), at(0x28), at(0x20)] {
            a.push(arg)?;
        }
        a.push(var(0x124))?;
        a.call(f("SetupFindFirstLineA"))?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;

        a.mov(ebx, 3)?;
        let field = |n: i32| [at(0x100), n, at(0x200), 64, at(0x120)];
        call_args(a, f("SetupGetStringFieldA"), &field(2))?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.cmp(var(0x120), 11)?;
        a.jne(fail)?;

        a.mov(ebx, 4)?;
        call_args(a, f("SetupGetStringFieldA"), &field(3))?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.cmp(var(0x200), i32::from_le_bytes(*b"Prob"))?;
        a.jne(fail)?;

        a.mov(ebx, 5)?;
        let text = [at(0x100), 0, 0, 0, at(0x200), 3, at(0x120)];
        call_args(a, f("SetupGetLineTextA"), &text)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.call(k("GetLastError"))?;
        a.cmp(eax, 0x7A)?;
        a.jne(fail)?;
        a.cmp(var(0x120), 21)?;
        a.jne(fail)?;

        a.mov(ebx, 6)?;
        call_args(
            a,
            f("SetupFindNextMatchLineA"),
            &[at(0x100), at(0xC0), at(0x110)],
        )?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        let second = [at(0x110), 1, at(0x200), 64, at(0x120)];
        call_args(a, f("SetupGetStringFieldA"), &second)?;
        a.cmp(var(0x200), i32::from_le_bytes(*b"seco"))?;
        a.jne(fail)?;

        a.mov(ebx, 7)?;
        for arg in [at(0x100), 0, at(0x30)] {
            a.push(arg)?;
        }
        a.push(var(0x124))?;
        a.call(f("SetupFindFirstLineA"))?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.call(k("GetLastError"))?;
        a.cmp(eax, 0xE000_0102u32 as i32)?;
        a.jne(fail)?;

        a.mov(ebx, 8)?;
        a.push(at(0x40))?;
        a.push(5)?;
        a.push(var(0x124))?;
        a.call(f("SetupSetDirectoryIdA"))?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.call(k("GetLastError"))?;
        a.cmp(eax, 0x57)?;
        a.jne(fail)?;

        a.mov(ebx, 9)?;
        a.push(at(0x40))?;
        a.push(49000)?;
        a.push(var(0x124))?;
        a.call(f("SetupSetDirectoryIdA"))?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;

        a.mov(ebx, 10)?;
        a.call(f("SetupOpenFileQueue"))?;
        a.mov(var(0x128), eax)?;
        call_args(a, f("SetupInitDefaultQueueCallbackEx"), &[-1, 0, 0, 0, 0])?;
        a.mov(var(0x12C), eax)?;
        for arg in [0, at(0x60), at(0x40), 0, at(0x70), at(0x58), 0, at(0x50)] {
            a.push(arg)?;
        }
        a.push(var(0x128))?;
        a.call(f("SetupQueueCopyA"))?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.push(var(0x12C))?;
        a.push(var(0x134))?;
        a.push(var(0x128))?;
        a.push(0)?;
        a.call(f("SetupCommitFileQueueA"))?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.cmp(var(0x130), 7)?;
        a.jne(fail)?;

        a.mov(ebx, 11)?;
        call_args(a, k("GetFileAttributesA"), &[at(0x80)])?;
        a.cmp(eax, -1)?;
        a.je(fail)?;

        // SetupInstallFromInfSectionA(owner, inf, section, flags, key,
        // source, copy flags, callback, context, device set, device).
        for (check, flags) in [(12, 0x7F), (13, 0x10)] {
            a.mov(ebx, check)?;
            a.push(0)?;
            a.push(0)?;
            a.push(var(0x12C))?;
            a.push(var(0x134))?;
            a.push(0)?;
            a.push(0)?;
            a.push(0)?;
            a.push(flags)?;
            a.push(at(0x78))?;
            a.push(var(0x124))?;
            a.push(0)?;
            a.call(f("SetupInstallFromInfSectionA"))?;
            if flags == 0x7F {
                a.test(eax, eax)?;
                a.jne(fail)?;
                a.call(k("GetLastError"))?;
                a.cmp(eax, 0x3EC)?;
                a.jne(fail)?;
            } else {
                a.cmp(eax, 1)?;
                a.jne(fail)?;
                a.cmp(var(0x130), 14)?;
                a.jne(fail)?;
            }
        }

        a.mov(ebx, 14)?;
        call_args(a, k("GetFileAttributesA"), &[at(0xA0)])?;
        a.cmp(eax, -1)?;
        a.je(fail)?;

        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let more = [
        ("TEST.INF", SETUPAPI_INF.to_vec()),
        ("SRC.TXT", b"source".to_vec()),
    ];
    let (code, text) = run_with(Win98Se, "setupapi", exe, &more);
    assert_eq!(code, 0, "SETUPAPI check {code} failed: {text}");
}

/// A cabinet of a few bytes with a header's reserved area of 20 bytes,
/// laid out as DirectX 9.0c's signed cabinets are, and at its end a
/// PKCS #7 blob that holds the digest of the signed parts and no
/// signer. The built-in WINTRUST.DLL checks the digest alone, where
/// Windows also checks the signer (#4585).
fn signed_cabinet() -> Vec<u8> {
    use sha1::{Digest, Sha1};
    fn der(tag: u8, inner: &[u8]) -> Vec<u8> {
        let mut out = vec![tag, inner.len() as u8];
        out.extend_from_slice(inner);
        out
    }
    let mut cab = vec![0u8; 60];
    cab[..4].copy_from_slice(b"MSCF");
    cab[30] = 4;
    cab[36] = 20;
    cab.extend_from_slice(b"folders, files and data");
    let end = cab.len();
    let mut sha = Sha1::new();
    for part in [&cab[..4], &cab[8..36], &cab[38..40], &cab[60..end]] {
        sha.update(part);
    }
    let digest = sha.finalize();
    // ContentInfo { oid, [0] SignedData { version, algorithms,
    // contentInfo { oid, [0] SpcIndirectDataContent { data, DigestInfo
    // } } } }.
    let mut algorithm = der(0x06, &[0x2B, 0x0E, 0x03, 0x02, 0x1A]);
    algorithm.extend(der(0x05, &[]));
    let mut digest_info = der(0x30, &algorithm);
    digest_info.extend(der(0x04, &digest));
    let mut indirect = der(0x30, &der(0x06, &[1]));
    indirect.extend(der(0x30, &digest_info));
    let mut content = der(0x06, &[2]);
    content.extend(der(0xA0, &der(0x30, &indirect)));
    let mut signed = der(0x02, &[1]);
    signed.extend(der(0x31, &[]));
    signed.extend(der(0x30, &content));
    let mut info = der(0x06, &[3]);
    info.extend(der(0xA0, &der(0x30, &signed)));
    let signature = der(0x30, &info);
    cab[44..48].copy_from_slice(&(end as u32).to_le_bytes());
    cab[48..52].copy_from_slice(&(signature.len() as u32).to_le_bytes());
    cab.extend_from_slice(&signature);
    cab
}

/// Windows 98 SE has a WINTRUST.DLL whose WinVerifyTrust checks a signed
/// cabinet, as DirectX 9.0c's DSETUP32.DLL asks it to before it opens
/// each of its cabinets (#2830; fixtures/probe-wintrust has what Windows
/// 98 SE answers). The program asks, with WINTRUST_ACTION_GENERIC_VERIFY_V2
/// and the file's path: 0 for the signed cabinet, TRUST_E_BAD_DIGEST for
/// the same with a byte changed, TRUST_E_NOSIGNATURE for one without a
/// signature, CRYPT_E_FILE_ERROR with error 2 for one that isn't there,
/// and TRUST_E_PROVIDER_UNKNOWN for another action. It ends with the
/// number of the first check that failed, or 0. Without the DLL, it
/// doesn't start.
#[test]
fn wintrust_checks_signed_cabinets() {
    let wintrust: &[&str] = &["WinVerifyTrust"];
    let kernel32: &[&str] = &["GetLastError"];
    let imports: &[(&str, &[&str])] = &[("WINTRUST.DLL", wintrust), ("KERNEL32.DLL", kernel32)];
    let mut data = vec![0u8; 0x200];
    let mut put = |at: usize, bytes: &[u8]| data[at..at + bytes.len()].copy_from_slice(bytes);
    // WINTRUST_ACTION_GENERIC_VERIFY_V2 at 0, another GUID at 10h.
    put(
        0x00,
        &[
            0x6B, 0xC5, 0xAA, 0x00, 0x44, 0xCD, 0xD0, 0x11, 0x8C, 0xC2, 0x00, 0xC0, 0x4F, 0xC2,
            0x95, 0xEE,
        ],
    );
    put(0x10, &[7; 16]);
    // The paths, in UTF-16, at 100h, 120h, 140h and 160h.
    let wide = |s: &str| -> Vec<u8> {
        s.encode_utf16()
            .chain([0])
            .flat_map(|u| u.to_le_bytes())
            .collect()
    };
    put(0x100, &wide("C:\\S.CAB"));
    put(0x120, &wide("C:\\B.CAB"));
    put(0x140, &wide("C:\\P.CAB"));
    put(0x160, &wide("C:\\M.CAB"));
    // WINTRUST_FILE_INFO at 40h, WINTRUST_DATA at 60h: no UI, a file.
    put(0x40, &0x10u32.to_le_bytes());
    put(0x60, &0x30u32.to_le_bytes());
    put(0x6C, &2u32.to_le_bytes());
    put(0x74, &1u32.to_le_bytes());
    let exe = program(imports, &data, |a, l| {
        let verify = l.import(0);
        let last_error = l.import(1);
        let at = |offset: u32| l.at(offset) as i32;
        let mut fail = a.create_label();
        a.mov(dword_ptr(l.at(0x78)), at(0x40))?;
        let checks = [
            (1, 0x100, 0, 0),
            (2, 0x120, 0, 0x8009_6010u32),
            (3, 0x140, 0, 0x800B_0100),
            (4, 0x160, 0, 0x8009_2003),
            (6, 0x100, 0x10, 0x800B_0001),
        ];
        for (check, path, action, want) in checks {
            a.mov(ebx, check)?;
            a.mov(dword_ptr(l.at(0x44)), at(path))?;
            a.push(at(0x60))?;
            a.push(at(action))?;
            a.push(-1)?;
            a.call(verify)?;
            a.cmp(eax, want as i32)?;
            a.jne(fail)?;
            if check == 4 {
                a.mov(ebx, 5)?;
                a.call(last_error)?;
                a.cmp(eax, 2)?;
                a.jne(fail)?;
            }
        }
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let signed = signed_cabinet();
    let mut changed = signed.clone();
    changed[62] ^= 0x5A;
    let mut plain = signed[..60].to_vec();
    plain[30] = 0;
    let more = [("S.CAB", signed), ("B.CAB", changed), ("P.CAB", plain)];
    let (code, text) = run_with(Win98Se, "wintrust", exe, &more);
    assert_eq!(code, 0, "WINTRUST check {code} failed: {text}");
}

/// The MSZIP cabinet of fixtures/probe-setupapi-cabinet's cabs.h:
/// SMALL.TXT (28 bytes) and BIG.TXT (103982 bytes, four blocks).
fn probe_zip_cabinet() -> Vec<u8> {
    let header = include_str!("../../fixtures/probe-setupapi-cabinet/cabs.h");
    let body = &header[header.find("zip_cab[").unwrap()..];
    let body = &body[body.find('{').unwrap() + 1..body.find("};").unwrap()];
    body.split(',')
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .map(|b| u8::from_str_radix(b.trim_start_matches("0x"), 16).unwrap())
        .collect()
}

/// Windows 98 SE's SETUPAPI.DLL extracts cabinets for a callback, as
/// DirectX 9.0c's DSETUP32.DLL has it extract its own (#2830;
/// fixtures/probe-setupapi-cabinet has what Windows 98 SE does), and
/// gives an INF's SP_INF_INFORMATION. The program iterates over the
/// probe's MSZIP cabinet with a callback that puts SMALL.TXT at
/// C:\S.TXT and the other file at C:\B.TXT: the iteration succeeds, the
/// callback hears five notifications (the cabinet, and each file and its
/// extraction), and both files are there at their sizes. An INF's
/// information needs 64 bytes: the header, one entry of 24, its path and
/// its [Version] line. It ends with the number of the first check that
/// failed, or 0. Without these functions, it doesn't start.
#[test]
fn setupapi_extracts_cabinets() {
    let names: &[&str] = &[
        "SetupIterateCabinetA",
        "SetupOpenInfFileA",
        "SetupGetInfInformationA",
    ];
    let kernel32: &[&str] = &["GetFileSize", "CreateFileA"];
    let imports: &[(&str, &[&str])] = &[("SETUPAPI.DLL", names), ("KERNEL32.DLL", kernel32)];
    let mut data = vec![0u8; 0x100];
    let mut put = |at: usize, text: &[u8]| data[at..at + text.len()].copy_from_slice(text);
    put(0x00, b"C:\\Z.CAB\0");
    put(0x10, b"C:\\S.TXT\0");
    put(0x20, b"C:\\B.TXT\0");
    put(0x30, b"C:\\TEST.INF\0");
    // The notifications counted at 80h, the callback's address at 84h,
    // the size at 88h.
    let exe = program(imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let k =
            |name: &str| l.import(names.len() + kernel32.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| l.at(offset) as i32;
        let var = |offset: u32| dword_ptr(l.at(offset));
        let mut fail = a.create_label();
        // The callback(context, notification, param1, param2): for
        // FILEINCABINET, the target by the file's size, and FILEOP_DOIT;
        // else NO_ERROR.
        let mut over = a.create_label();
        let mut other = a.create_label();
        let mut copy = a.create_label();
        a.call(over)?;
        a.inc(var(0x80))?;
        a.cmp(dword_ptr(esp + 8), 0x11)?;
        a.jne(other)?;
        a.push(esi)?;
        a.push(edi)?;
        a.mov(edi, dword_ptr(esp + 20))?;
        a.mov(esi, at(0x20))?;
        a.cmp(dword_ptr(edi + 4), 28)?;
        a.jne(copy)?;
        a.mov(esi, at(0x10))?;
        a.set_label(&mut copy)?;
        a.add(edi, 18)?;
        a.mov(ecx, 9)?;
        a.rep().movsb()?;
        a.pop(edi)?;
        a.pop(esi)?;
        a.mov(eax, 1)?;
        a.ret_1(16)?;
        a.set_label(&mut other)?;
        a.xor(eax, eax)?;
        a.ret_1(16)?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        a.mov(var(0x84), eax)?;

        a.mov(ebx, 1)?;
        a.push(0)?;
        a.push(var(0x84))?;
        a.push(0)?;
        a.push(at(0))?;
        a.call(f("SetupIterateCabinetA"))?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.mov(ebx, 2)?;
        a.cmp(var(0x80), 5)?;
        a.jne(fail)?;
        for (check, path, size) in [(3, 0x10, 28), (4, 0x20, 103_982)] {
            a.mov(ebx, check)?;
            // CreateFileA(path, GENERIC_READ, share read, 0, OPEN_EXISTING,
            // 0, 0).
            call_args(
                a,
                k("CreateFileA"),
                &[at(path), 0x8000_0000u32 as i32, 1, 0, 3, 0, 0],
            )?;
            a.cmp(eax, -1)?;
            a.je(fail)?;
            a.push(0)?;
            a.push(eax)?;
            a.call(k("GetFileSize"))?;
            a.cmp(eax, size)?;
            a.jne(fail)?;
        }

        a.mov(ebx, 5)?;
        call_args(a, f("SetupOpenInfFileA"), &[at(0x30), 0, 2, 0])?;
        a.cmp(eax, -1)?;
        a.je(fail)?;
        // SetupGetInfInformationA(inf, INFINFO_INF_SPEC_IS_HINF, no
        // buffer, 0, the size).
        a.push(at(0x88))?;
        a.push(0)?;
        a.push(0)?;
        a.push(1)?;
        a.push(eax)?;
        a.call(f("SetupGetInfInformationA"))?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.mov(ebx, 6)?;
        a.cmp(var(0x88), 64)?;
        a.jne(fail)?;

        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let more = [
        ("Z.CAB", probe_zip_cabinet()),
        (
            "TEST.INF",
            b"[Version]\r\nSignature=\"$Chicago$\"\r\n".to_vec(),
        ),
    ];
    let (code, text) = run_with(Win98Se, "setupapi_cabinets", exe, &more);
    assert_eq!(code, 0, "SETUPAPI cabinet check {code} failed: {text}");
}

/// Windows 98 SE's SETUPAPI.DLL copies an INF into C:\WINDOWS\INF as
/// oemN.inf and gives its name, and lists the machine's devices with
/// their registry properties, as DirectX 9.0c's DXUPDATE.DLL needs to
/// start (#4590; fixtures/probe-setupapi-devices has what Windows 98 SE
/// does). The program copies C:\T.INF, which becomes
/// C:\WINDOWS\INF\oem0.inf (24 bytes with its zero), lists every class's
/// devices, reads the first one's HardwareID size, sets its ConfigFlags
/// to 20h and reads them back as REG_BINARY, walks the list to its end
/// (ERROR_NO_MORE_ITEMS) and destroys it. It ends with the number of the
/// first check that failed, or 0. Without these functions, it doesn't
/// start.
#[test]
fn setupapi_copies_infs_and_lists_devices() {
    let names: &[&str] = &[
        "SetupCopyOEMInfA",
        "SetupDiGetClassDevsA",
        "SetupDiEnumDeviceInfo",
        "SetupDiGetDeviceRegistryPropertyA",
        "SetupDiSetDeviceRegistryPropertyA",
        "SetupDiDestroyDeviceInfoList",
    ];
    let kernel32: &[&str] = &["GetLastError"];
    let imports: &[(&str, &[&str])] = &[("SETUPAPI.DLL", names), ("KERNEL32.DLL", kernel32)];
    let mut data = vec![0u8; 0x200];
    let mut put = |at: usize, text: &[u8]| data[at..at + text.len()].copy_from_slice(text);
    put(0x00, b"C:\\T.INF\0");
    put(0x190, b"C:\\WINDOWS\\INF\\oem0.inf\0");
    // The name at 40h, its size at 150h, the set at 154h, the device's
    // SP_DEVINFO_DATA at 158h, a property's type at 178h and size at 17Ch,
    // its value at 180h, the index at 184h. The set's handle is pushed
    // from memory, so the calls that take it push their arguments one by
    // one.
    let exe = program(imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let k =
            |name: &str| l.import(names.len() + kernel32.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| l.at(offset) as i32;
        let var = |offset: u32| dword_ptr(l.at(offset));
        let mut fail = a.create_label();

        // SetupCopyOEMInfA(path, no media, SPOST_PATH, 0, the name,
        // MAX_PATH, its size, no component).
        a.mov(ebx, 1)?;
        call_args(
            a,
            f("SetupCopyOEMInfA"),
            &[at(0), 0, 1, 0, at(0x40), 0x104, at(0x150), 0],
        )?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.mov(ebx, 2)?;
        a.cmp(var(0x150), 24)?;
        a.jne(fail)?;
        a.mov(ebx, 3)?;
        a.mov(esi, at(0x40))?;
        a.mov(edi, at(0x190))?;
        a.mov(ecx, 24)?;
        a.repe().cmpsb()?;
        a.jne(fail)?;

        // SetupDiGetClassDevsA(no class, no enumerator, no window,
        // DIGCF_ALLCLASSES).
        a.mov(ebx, 4)?;
        call_args(a, f("SetupDiGetClassDevsA"), &[0, 0, 0, 4])?;
        a.cmp(eax, -1)?;
        a.je(fail)?;
        a.mov(var(0x154), eax)?;
        a.mov(ebx, 5)?;
        a.mov(var(0x158), 28)?;
        a.push(at(0x158))?;
        a.push(0)?;
        a.push(var(0x154))?;
        a.call(f("SetupDiEnumDeviceInfo"))?;
        a.cmp(eax, 0)?;
        a.je(fail)?;
        // SPDRP_HARDWAREID's size: TRUE on Windows 98 SE.
        a.mov(ebx, 6)?;
        a.mov(var(0x17C), 0)?;
        a.push(at(0x17C))?;
        a.push(0)?;
        a.push(0)?;
        a.push(at(0x178))?;
        a.push(1)?;
        a.push(at(0x158))?;
        a.push(var(0x154))?;
        a.call(f("SetupDiGetDeviceRegistryPropertyA"))?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.cmp(var(0x17C), 0)?;
        a.je(fail)?;
        // SPDRP_CONFIGFLAGS set to 20h, then read back.
        a.mov(ebx, 7)?;
        a.mov(var(0x180), 0x20)?;
        a.push(4)?;
        a.push(at(0x180))?;
        a.push(0xA)?;
        a.push(at(0x158))?;
        a.push(var(0x154))?;
        a.call(f("SetupDiSetDeviceRegistryPropertyA"))?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.mov(ebx, 8)?;
        a.mov(var(0x180), 0)?;
        a.push(at(0x17C))?;
        a.push(4)?;
        a.push(at(0x180))?;
        a.push(at(0x178))?;
        a.push(0xA)?;
        a.push(at(0x158))?;
        a.push(var(0x154))?;
        a.call(f("SetupDiGetDeviceRegistryPropertyA"))?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.cmp(var(0x180), 0x20)?;
        a.jne(fail)?;
        a.cmp(var(0x178), 3)?;
        a.jne(fail)?;

        // The devices to the end of the list.
        a.mov(ebx, 9)?;
        let mut next = a.create_label();
        a.mov(var(0x184), 0)?;
        a.set_label(&mut next)?;
        a.inc(var(0x184))?;
        a.cmp(var(0x184), 1000)?;
        a.je(fail)?;
        a.push(at(0x158))?;
        a.push(var(0x184))?;
        a.push(var(0x154))?;
        a.call(f("SetupDiEnumDeviceInfo"))?;
        a.cmp(eax, 0)?;
        a.jne(next)?;
        a.call(k("GetLastError"))?;
        a.cmp(eax, 0x103)?;
        a.jne(fail)?;

        a.mov(ebx, 10)?;
        a.push(var(0x154))?;
        a.call(f("SetupDiDestroyDeviceInfoList"))?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;

        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let more = [(
        "T.INF",
        b"[Version]\r\nSignature=\"$Chicago$\"\r\nClass=Media\r\n".to_vec(),
    )];
    let (code, text) = run_with(Win98Se, "setupapi_devices", exe, &more);
    assert_eq!(code, 0, "SETUPAPI device check {code} failed: {text}");
}

/// The supported modules left after the last FreeLibrary, and the
/// filter still installed then. See data/getadaptersinfo/load.txt.
#[test]
fn iphlpapi_releases_its_own_module_but_keeps_network_modules_and_the_crt_filter() {
    let names = &[
        "LoadLibraryA",
        "FreeLibrary",
        "GetModuleHandleA",
        "SetUnhandledExceptionFilter",
    ];
    let mut data = Vec::new();
    let mut offsets = Vec::new();
    for dll in ["IPHLPAPI", "MSVCRT", "WS2_32", "WININET", "SHLWAPI", "WSOCK32"] {
        offsets.push(data.len() as u32);
        data.extend_from_slice(dll.as_bytes());
        data.push(0);
    }
    let exe = program(&[("KERNEL32.DLL", names)], &data, |a, l| {
        let mut wrong = a.create_label();
        let mut after = a.create_label();
        a.call(after)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut after)?;
        a.pop(edi)?;
        a.push(edi)?;
        a.call(l.import(3))?;
        for round in 0..2 {
            a.push(l.at(0) as i32)?;
            a.call(l.import(0))?;
            a.test(eax, eax)?;
            a.je(wrong)?;
            a.mov(esi, eax)?;
            if round == 0 {
                a.push(0)?;
                a.call(l.import(3))?;
                a.test(eax, eax)?;
                a.je(wrong)?;
                a.cmp(eax, edi)?;
                a.je(wrong)?;
                a.mov(ebx, eax)?;
                a.push(ebx)?;
                a.call(l.import(3))?;
            }
            a.push(esi)?;
            a.call(l.import(1))?;
            for &offset in &offsets {
                a.push(l.at(offset) as i32)?;
                a.call(l.import(2))?;
                a.test(eax, eax)?;
                if offset == 0 {
                    a.jne(wrong)?;
                } else {
                    a.je(wrong)?;
                }
                if offset == offsets[1] {
                    // The filter must lie in MSVCRT's image. Read
                    // SizeOfImage from its PE32 optional header.
                    a.mov(ecx, dword_ptr(eax + 0x3c))?;
                    a.mov(edx, ebx)?;
                    a.sub(edx, eax)?;
                    a.cmp(edx, dword_ptr(eax + ecx + 0x50))?;
                    a.jae(wrong)?;
                }
            }
            a.push(ebx)?;
            a.call(l.import(3))?;
            a.cmp(eax, ebx)?;
            a.jne(wrong)?;
        }
        a.mov(eax, 42)?;
        a.ret()?;
        a.set_label(&mut wrong)?;
        a.mov(eax, 99)?;
        a.ret()
    });
    let (code, text) = run(Win98Se, "iphlpapi_release", exe);
    assert_eq!(code, 42, "{text}");
}

/// A fiber gets its own stack and callback parameter, while the
/// thread's last error survives switching back (probe-win98-fibers).
#[test]
fn fibers_resume_on_their_own_stack_and_share_the_threads_last_error() {
    let names: &[&str] = &[
        "ConvertThreadToFiber",
        "CreateFiber",
        "SwitchToFiber",
        "DeleteFiber",
        "SetLastError",
        "GetLastError",
        "ExitProcess",
    ];
    let image = program(&[("KERNEL32.DLL", names)], &[0; 8], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut fail = a.create_label();
        let mut create = a.create_label();
        let current = dword_ptr(0x10u64).fs();
        a.push(71)?;
        a.call(f("ConvertThreadToFiber"))?;
        a.mov(dword_ptr(l.at(0)), eax)?;
        a.cmp(eax, current)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(eax), 71)?;
        a.jne(fail)?;
        a.mov(edi, esp)?;
        a.mov(esi, dword_ptr(4u64).fs())?;
        a.push(73)?;
        // CALL pushes the start address for CreateFiber.
        a.call(create)?;
        a.cmp(dword_ptr(esp + 4), 73)?;
        a.jne(fail)?;
        a.mov(eax, current)?;
        a.cmp(dword_ptr(eax), 73)?;
        a.jne(fail)?;
        a.mov(esi, dword_ptr(4u64).fs())?;
        a.mov(edi, esp)?;
        a.push(27)?;
        a.call(f("SetLastError"))?;
        for _ in 0..2 {
            a.push(dword_ptr(l.at(0)))?;
            a.call(f("SwitchToFiber"))?;
            a.cmp(esp, edi)?;
            a.jne(fail)?;
            a.cmp(esi, dword_ptr(4u64).fs())?;
            a.jne(fail)?;
            a.inc(dword_ptr(l.at(4)))?;
        }
        a.set_label(&mut fail)?;
        a.push(1)?;
        a.call(f("ExitProcess"))?;
        a.set_label(&mut create)?;
        a.push(0)?;
        a.call(f("CreateFiber"))?;
        a.mov(ebx, eax)?;
        for _ in 0..2 {
            a.push(ebx)?;
            a.call(f("SwitchToFiber"))?;
            a.cmp(esp, edi)?;
            a.jne(fail)?;
            a.cmp(esi, dword_ptr(4u64).fs())?;
            a.jne(fail)?;
            a.call(f("GetLastError"))?;
            a.cmp(eax, 27)?;
            a.jne(fail)?;
        }
        a.cmp(dword_ptr(l.at(4)), 1)?;
        a.jne(fail)?;
        a.push(ebx)?;
        a.call(f("DeleteFiber"))?;
        a.push(0)?;
        a.call(f("ExitProcess"))
    });
    let (code, text) = run(Win98Se, "fibers", image);
    assert_eq!(code, 0, "{text}");
}

/// Bits of the exit code: a window made with an owner of only a high word
/// has no owner; one whose owner's handle has a high word added has that
/// owner; one of a wrong low word isn't made; and a message box of such
/// an owner comes up, which a timer ends with 7.
fn owner_handles() -> Vec<u8> {
    const STATIC: u32 = 0;
    const GW_OWNER: i32 = 4;
    const WS_POPUP: u32 = 0x8000_0000;
    let imports: &[(&str, &[&str])] = &[(
        "USER32.DLL",
        &[
            "CreateWindowExA",
            "GetWindow",
            "MessageBoxA",
            "SetTimer",
            "GetActiveWindow",
            "EndDialog",
        ],
    )];
    program(imports, b"Static\0\0", |a, l| {
        // CreateWindowExA of a popup, whose owner is in EAX.
        let make = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            let owner = eax;
            for arg in [0, 0, 0] {
                a.push(arg)?;
            }
            a.push(owner)?;
            for arg in [10, 10, 0, 0, WS_POPUP as i32, 0] {
                a.push(arg)?;
            }
            a.push(l.at(STATIC) as i32)?;
            a.push(0)?;
            a.call(l.import(0))
        };
        // The call pushes the address of the timer's function: edi.
        let mut start = a.create_label();
        a.call(start)?;
        a.push(7)?;
        a.call(l.import(4))?;
        a.push(eax)?;
        a.call(l.import(5))?;
        a.ret_1(16)?;
        a.set_label(&mut start)?;
        a.pop(edi)?;
        a.xor(ebx, ebx)?;
        // The first window: esi.
        a.mov(eax, 0x1234_0000)?;
        make(a)?;
        a.mov(esi, eax)?;
        a.push(GW_OWNER)?;
        a.push(esi)?;
        a.call(l.import(1))?;
        let mut next = a.create_label();
        a.test(esi, esi)?;
        a.jz(next)?;
        a.test(eax, eax)?;
        a.jnz(next)?;
        a.or(ebx, 1)?;
        a.set_label(&mut next)?;
        a.mov(eax, esi)?;
        a.or(eax, 0x1234_0000)?;
        make(a)?;
        a.push(GW_OWNER)?;
        a.push(eax)?;
        a.call(l.import(1))?;
        let mut next = a.create_label();
        a.cmp(eax, esi)?;
        a.jne(next)?;
        a.or(ebx, 2)?;
        a.set_label(&mut next)?;
        a.mov(eax, 0x1234_0003)?;
        make(a)?;
        let mut next = a.create_label();
        a.test(eax, eax)?;
        a.jnz(next)?;
        a.or(ebx, 4)?;
        a.set_label(&mut next)?;
        a.push(edi)?;
        a.push(50)?;
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(3))?;
        a.push(0)?;
        a.push(l.at(STATIC) as i32)?;
        a.push(l.at(STATIC) as i32)?;
        a.push(BASE as i32)?;
        a.call(l.import(2))?;
        let mut next = a.create_label();
        a.cmp(eax, 7)?;
        a.jne(next)?;
        a.or(ebx, 8)?;
        a.set_label(&mut next)?;
        a.mov(eax, ebx)?;
        a.ret()
    })
}

/// Windows 98 SE takes an owner's handle by its low word
/// (fixtures/probe-owner-handle). Ancient Evil's setup gives MessageBoxA
/// its instance, 00400000, and none of its boxes came up.
#[test]
fn an_owner_is_its_handles_low_word() {
    assert_eq!(run(Win98Se, "owner_handles", owner_handles()).0, 0xF);
}

/// A program that imports URLMON.DLL for functions it never calls starts,
/// as Deer Hunter 2's configuration program does for MFC's monikers, and
/// the server functions answer S_OK (fixtures/probe-urlmon-server). No
/// file of the built-in DLL is in the system directory, so that a setup
/// still copies its own there.
#[test]
fn a_program_that_never_calls_urlmon_starts() {
    let imports: &[(&str, &[&str])] = &[
        (
            "URLMON.DLL",
            &["CreateURLMoniker", "DllRegisterServer", "DllCanUnloadNow"],
        ),
        ("KERNEL32.DLL", &["GetFileAttributesA"]),
        ("VERSION.DLL", &["GetFileVersionInfoSizeA"]),
    ];
    let exe = program(imports, b"C:\\WINDOWS\\SYSTEM\\URLMON.DLL\0", |a, l| {
        a.call(l.import(1))?;
        a.mov(ebx, eax)?;
        a.call(l.import(2))?;
        a.or(ebx, eax)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(3))?;
        // 0xFFFFFFFF, INVALID_FILE_ATTRIBUTES, makes this 0.
        a.inc(eax)?;
        a.or(ebx, eax)?;
        a.push(0)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(4))?;
        a.or(eax, ebx)?;
        a.add(eax, 42)?;
        a.ret()
    });
    let (code, text) = run(Win98Se, "urlmon_uncalled", exe);
    assert_eq!(code, 42, "{text}");
}

/// What MFC's CRichEditView does with a rich edit control: it calls
/// SetHostNames of the IRichEditOle that EM_GETOLEINTERFACE gives, where a
/// null pointer crashed Sydney 2000's readme viewer (#5252), and sends
/// EM_SETOLECALLBACK, EM_SETOPTIONS and EM_SETTARGETDEVICE. The control is
/// destroyed while the program holds the interface, so it doesn't release
/// the callback. These results are Windows 98 SE's
/// (fixtures/probe-rich-edit-ole), but for the program's last Release
/// after that, which wasn't asked of Rich Edit 2.0.
#[test]
fn a_rich_edit_gives_what_mfc_asks_it_for() {
    let rich_10 = mfc_rich_edit("rich_edit_ole", b"RICHED32.DLL\0", b"RICHEDIT\0");
    assert_eq!(rich_10, 0x7F, "Rich Edit 1.0's answers that are right");
    let rich_20 = mfc_rich_edit("rich_edit_ole_20", b"RICHED20.DLL\0", b"RichEdit20A\0");
    assert_eq!(rich_20, 0x7F, "Rich Edit 2.0's answers that are right");
}

/// Send MFC's messages to a control of `class` from `dll`: a bit for each
/// answer that is right.
fn mfc_rich_edit(test: &str, dll: &[u8], class: &[u8]) -> u8 {
    const EM_GETLINECOUNT: u32 = 0x00BA;
    const EM_GETOLEINTERFACE: u32 = 0x043C;
    const EM_SETOLECALLBACK: u32 = 0x0446;
    const EM_SETTARGETDEVICE: u32 = 0x0448;
    const EM_SETOPTIONS: u32 = 0x044D;
    const EM_GETOPTIONS: u32 = 0x044E;
    // The callback is an object whose vtable's AddRef and Release count.
    const TEXT: u32 = 0x20;
    const OUT: u32 = 0x60;
    const CALLBACK: u32 = 0x64;
    const VTABLE: u32 = 0x68;
    const ADDED: u32 = 0x74;
    const RELEASED: u32 = 0x78;
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["LoadLibraryA"]),
        ("USER32.DLL", &["CreateWindowExA", "SendMessageA", "DestroyWindow"]),
    ];
    let mut data = vec![0u8; 0x80];
    data[..dll.len()].copy_from_slice(dll);
    data[0x10..][..class.len()].copy_from_slice(class);
    let text = b"one two three four five six seven eight nine ten eleven twelve\0";
    data[TEXT as usize..][..text.len()].copy_from_slice(text);
    let viewer = program(imports, &data, |a, l| {
        let word = |offset: u32| dword_ptr(l.at(offset));
        // AddRef and Release, which the call skips, their address pushed.
        for (method, count) in [(VTABLE + 4, ADDED), (VTABLE + 8, RELEASED)] {
            let mut over = a.create_label();
            a.call(over)?;
            a.inc(word(count))?;
            a.mov(eax, 1)?;
            a.ret_1(4)?;
            a.set_label(&mut over)?;
            a.pop(eax)?;
            a.mov(word(method), eax)?;
        }
        a.mov(word(CALLBACK), l.at(VTABLE) as i32)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        // CreateWindowExA(0, class, text, WS_POPUP | WS_VISIBLE |
        // ES_MULTILINE, 0, 0, 100, 100, 0, 0, 0, NULL).
        for argument in [0, 0, 0, 0, 100, 100, 0, 0, 0x9000_0004u32 as i32] {
            a.push(argument)?;
        }
        a.push(l.at(TEXT) as i32)?;
        a.push(l.at(0x10) as i32)?;
        a.push(0)?;
        a.call(l.import(1))?;
        a.mov(esi, eax)?;
        // The exit code has a bit for each answer that is right.
        a.xor(ebx, ebx)?;
        let send = |a: &mut CodeAssembler, msg: u32, wp: u32, lp: u32| {
            a.push(lp as i32)?;
            a.push(wp as i32)?;
            a.push(msg as i32)?;
            a.push(esi)?;
            a.call(l.import(2))
        };
        let right = |a: &mut CodeAssembler, bit: i32, skip: CodeLabel| {
            let mut skip = skip;
            a.or(ebx, bit)?;
            a.set_label(&mut skip)?;
            a.nop()
        };
        // SetHostNames(object, NULL, NULL).
        send(a, EM_GETOLEINTERFACE, 0, l.at(OUT) as u32)?;
        a.mov(edi, word(OUT))?;
        a.push(0)?;
        a.push(0)?;
        a.push(edi)?;
        a.mov(eax, dword_ptr(edi))?;
        a.call(dword_ptr(eax + 40))?;
        let skip = a.create_label();
        a.test(eax, eax)?;
        a.jne(skip)?;
        right(a, 1, skip)?;
        send(a, EM_SETOLECALLBACK, 0, l.at(CALLBACK) as u32)?;
        let skip = a.create_label();
        a.cmp(word(ADDED), 1)?;
        a.jne(skip)?;
        right(a, 2, skip)?;
        // With a width and no device the lines don't wrap.
        send(a, EM_SETTARGETDEVICE, 0, 1)?;
        send(a, EM_GETLINECOUNT, 0, 0)?;
        let skip = a.create_label();
        a.cmp(eax, 1)?;
        a.jne(skip)?;
        right(a, 4, skip)?;
        send(a, EM_SETTARGETDEVICE, 0, 0)?;
        send(a, EM_GETLINECOUNT, 0, 0)?;
        let skip = a.create_label();
        a.cmp(eax, 1)?;
        a.jbe(skip)?;
        right(a, 8, skip)?;
        // ECOOP_OR with ECO_READONLY and ECO_AUTOWORDSELECTION.
        send(a, EM_SETOPTIONS, 2, 0x801)?;
        send(a, EM_GETOPTIONS, 0, 0)?;
        let skip = a.create_label();
        a.cmp(eax, 0x801)?;
        a.jne(skip)?;
        right(a, 0x10, skip)?;
        a.push(esi)?;
        a.call(l.import(3))?;
        let skip = a.create_label();
        a.cmp(word(RELEASED), 0)?;
        a.jne(skip)?;
        right(a, 0x20, skip)?;
        // The program's reference was the last one.
        a.push(edi)?;
        a.mov(eax, dword_ptr(edi))?;
        a.call(dword_ptr(eax + 8))?;
        let skip = a.create_label();
        a.test(eax, eax)?;
        a.jne(skip)?;
        right(a, 0x40, skip)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let base = boot_scratch(test, &[("T.EXE", viewer)]);
    run_in(&base, "T.EXE")
}

/// Set the bit `bit` of EBX, the checks that failed, unless `jump` goes to
/// the label it gets.
fn check_bit(
    a: &mut CodeAssembler,
    bit: u32,
    jump: impl FnOnce(&mut CodeAssembler, CodeLabel) -> Result<(), IcedError>,
) -> Result<(), IcedError> {
    let mut good = a.create_label();
    jump(a, good)?;
    a.or(ebx, 1 << bit)?;
    a.set_label(&mut good)?;
    a.nop()
}

/// A program that starts as DirectX 1's DXSETUP.EXE does, through
/// CRTDLL.DLL's own names, as the probe saw them on Windows 98 SE
/// (fixtures/probe-crtdll-startup): it sets `_fmode_dll` and
/// `_commode_dll`, reads the version, and has `__GetMainArgs` split a
/// command line whose wildcards find two files, made in the other order.
/// Quotes after an argument's start don't keep its wildcards. A second
/// call without wildcards gives the line's own arguments. The character
/// table has 81h for A and 28h for a tab. The program ends in the
/// function that it has put into `_aexit_rtn_dll`, which `_amsg_exit`
/// calls with 255, and with a bit for each check that failed.
#[test]
fn crtdll_has_its_own_startup_names() {
    let crt: &[&str] = &[
        "__GetMainArgs",
        "__argc_dll",
        "_acmdln_dll",
        "_aexit_rtn_dll",
        "_amsg_exit",
        "_baseversion_dll",
        "_commode_dll",
        "_environ_dll",
        "_exit",
        "_fmode_dll",
        "_osversion_dll",
        "_pctype_dll",
        "strcmp",
    ];
    let imports: &[(&str, &[&str])] =
        &[("CRTDLL.DLL", crt), ("KERNEL32.DLL", &["ExitProcess"])];
    const LINE: u32 = 0x10;
    const EXPECTED: [(u32, u32, &[u8]); 5] = [
        (1, 0x40, b"q1.qqx\0"),
        (2, 0x50, b"Q2.QQX\0"),
        (3, 0x60, b"Q*.QQX\0"),
        (4, 0x70, b"n*.no\0"),
        (0, 0x80, b"T.EXE\0"),
    ];
    let mut data = vec![0u8; 0x90];
    let line = b"T.EXE q\"?\".qqx \"Q*.QQX\" n*.no\0";
    data[LINE as usize..][..line.len()].copy_from_slice(line);
    for (_, at, text) in EXPECTED {
        data[at as usize..][..text.len()].copy_from_slice(text);
    }
    let exe = program(imports, &data, |a, l| {
        let c = |name: &str| l.import(crt.iter().position(|n| *n == name).unwrap());
        a.xor(ebx, ebx)?;
        a.mov(eax, c("_fmode_dll"))?;
        a.mov(dword_ptr(eax), 0x8000)?;
        a.mov(eax, c("_commode_dll"))?;
        a.mov(dword_ptr(eax), 0x4000)?;
        a.mov(eax, c("_osversion_dll"))?;
        a.cmp(dword_ptr(eax), 0x0A04)?;
        check_bit(a, 0, |a, good| a.je(good))?;
        a.mov(eax, c("_baseversion_dll"))?;
        a.cmp(dword_ptr(eax), 0xC000)?;
        check_bit(a, 1, |a, good| a.je(good))?;
        a.mov(eax, c("_aexit_rtn_dll"))?;
        a.mov(eax, dword_ptr(eax))?;
        a.cmp(eax, c("_exit"))?;
        check_bit(a, 2, |a, good| a.je(good))?;
        a.mov(eax, c("_acmdln_dll"))?;
        a.mov(dword_ptr(eax), l.at(LINE) as i32)?;
        // __GetMainArgs(&argc, &argv, &env, 1).
        a.push(1)?;
        for offset in [8, 4, 0] {
            a.push(l.at(offset) as i32)?;
        }
        a.call(c("__GetMainArgs"))?;
        a.add(esp, 16)?;
        a.cmp(dword_ptr(l.at(0)), 5)?;
        check_bit(a, 3, |a, good| a.je(good))?;
        a.mov(eax, c("_environ_dll"))?;
        a.mov(eax, dword_ptr(eax))?;
        a.cmp(eax, dword_ptr(l.at(8)))?;
        check_bit(a, 4, |a, good| a.je(good))?;
        for (i, at, _) in EXPECTED {
            a.mov(eax, dword_ptr(l.at(4)))?;
            a.push(l.at(at) as i32)?;
            a.push(dword_ptr(eax + 4 * i))?;
            a.call(c("strcmp"))?;
            a.add(esp, 8)?;
            a.test(eax, eax)?;
            check_bit(a, 5, |a, good| a.je(good))?;
        }
        for _ in 0..2 {
            // The second time __argv is right and only __argc isn't.
            a.mov(eax, c("__argc_dll"))?;
            a.mov(dword_ptr(eax), 9)?;
            a.push(0)?;
            for offset in [8, 4, 0] {
                a.push(l.at(offset) as i32)?;
            }
            a.call(c("__GetMainArgs"))?;
            a.add(esp, 16)?;
            a.cmp(dword_ptr(l.at(0)), 4)?;
            check_bit(a, 6, |a, good| a.je(good))?;
        }
        a.mov(eax, c("_pctype_dll"))?;
        a.mov(eax, dword_ptr(eax))?;
        for (character, class) in [(b'A', 0x81), (b'\t', 0x28)] {
            a.cmp(word_ptr(eax + 2 * u32::from(character)), class)?;
            check_bit(a, 7, |a, good| a.je(good))?;
        }
        // The address of the function that ends the program, from a call
        // past it.
        let mut past = a.create_label();
        a.call(past)?;
        a.cmp(dword_ptr(esp + 4), 255)?;
        check_bit(a, 8, |a, good| a.je(good))?;
        a.push(ebx)?;
        a.call(l.import(crt.len()))?;
        a.set_label(&mut past)?;
        a.pop(eax)?;
        a.mov(ecx, c("_aexit_rtn_dll"))?;
        a.mov(dword_ptr(ecx), eax)?;
        a.push(9)?;
        a.call(c("_amsg_exit"))?;
        a.int3()
    });
    let files = [("Q2.QQX", vec![0]), ("q1.qqx", vec![0])];
    let (code, text) = run_with(Win98Se, "crtdll_startup", exe, &files);
    assert_eq!(code, 0, "the checks that failed: {code:06b}, {text}");
}

/// The frame of Visual C++ 2's __try, for CRTDLL.DLL's `_except_handler2`,
/// as on Windows 98 SE (fixtures/probe-crtdll-startup): the filter, the
/// `__finally` block inside the __try and the handler get the function's
/// EBP from the frame's fifth field, the filter finds the exception
/// through the sixth, and they run in that order. A function that leaves
/// the __try with `_local_unwind2` has the block run with its own EBP. A
/// handler that takes the frame for one of `_except_handler3`'s fails at the
/// filter. The handler starts on a stack it can use, whatever the word is
/// that holds `_except_handler3`'s stack pointer. The program ends with 50h
/// and the count of blocks run, or with the count at the check that failed.
#[test]
fn crtdll_runs_the_older_try_frames() {
    let imports: &[(&str, &[&str])] = &[
        ("CRTDLL.DLL", &["_except_handler2", "_local_unwind2"]),
        ("KERNEL32.DLL", &["RaiseException", "ExitProcess"]),
    ];
    const CODE: u32 = 0xE000_0001;
    // The count of the blocks run so far, then the scope table.
    const STEPS: u32 = 0;
    const SCOPE: u32 = 0x10;
    let mut data = vec![0u8; 0x40];
    data[SCOPE as usize..][..4].copy_from_slice(&u32::MAX.to_le_bytes());
    let exe = program(imports, &data, |a, l| {
        let mut filter = a.create_label();
        let mut finally = a.create_label();
        let mut handler = a.create_label();
        let mut end = a.create_label();
        a.push(ebp)?;
        a.mov(ebp, esp)?;
        a.sub(esp, 0x60)?;
        for (at, label) in [(4, filter), (8, handler), (20, finally)] {
            // The address of a jump to the label, from a call past it.
            let mut past = a.create_label();
            a.call(past)?;
            a.jmp(label)?;
            a.set_label(&mut past)?;
            a.pop(eax)?;
            a.mov(dword_ptr(l.at(SCOPE + at)), eax)?;
        }
        a.mov(dword_ptr(ebp - 4), 0x1234)?;
        a.mov(dword_ptr(ebp - 0x40), 0x10)?;
        // The frame, at EBP - 38h, in the inner level.
        a.mov(dword_ptr(ebp - 0x10), esp)?;
        a.mov(dword_ptr(ebp - 0x28), ebp)?;
        a.mov(dword_ptr(ebp - 0x2C), 1)?;
        a.mov(dword_ptr(ebp - 0x30), l.at(SCOPE) as i32)?;
        a.mov(eax, l.import(0))?;
        a.mov(dword_ptr(ebp - 0x34), eax)?;
        a.mov(eax, dword_ptr(0).fs())?;
        a.mov(dword_ptr(ebp - 0x38), eax)?;
        a.lea(eax, dword_ptr(ebp - 0x38))?;
        a.mov(dword_ptr(0).fs(), eax)?;
        // Out of the inner __try: the block runs, and the level is 0.
        a.push(0)?;
        a.push(eax)?;
        a.call(l.import(1))?;
        a.add(esp, 8)?;
        a.cmp(dword_ptr(l.at(STEPS)), 1)?;
        a.jne(end)?;
        a.cmp(dword_ptr(ebp - 0x2C), 0)?;
        a.jne(end)?;
        a.mov(dword_ptr(ebp - 0x2C), 1)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(CODE as i32)?;
        a.call(l.import(2))?;
        a.int3()?;

        // Step 2: the filter. EBP is the function's.
        a.set_label(&mut filter)?;
        a.cmp(dword_ptr(ebp - 4), 0x1234)?;
        a.jne(end)?;
        a.cmp(dword_ptr(l.at(STEPS)), 1)?;
        a.jne(end)?;
        a.inc(dword_ptr(l.at(STEPS)))?;
        a.mov(eax, dword_ptr(ebp - 0x24))?;
        a.mov(eax, dword_ptr(eax))?;
        a.cmp(dword_ptr(eax), CODE as i32)?;
        a.jne(end)?;
        a.mov(eax, 1)?;
        a.ret()?;

        // Steps 1 and 3: the __finally block.
        a.set_label(&mut finally)?;
        a.cmp(dword_ptr(ebp - 4), 0x1234)?;
        a.jne(end)?;
        a.inc(dword_ptr(l.at(STEPS)))?;
        a.ret()?;

        // Step 4: the handler, with the level of the enclosing __try.
        a.set_label(&mut handler)?;
        a.push(eax)?;
        a.cmp(dword_ptr(ebp - 4), 0x1234)?;
        a.jne(end)?;
        a.mov(esp, dword_ptr(ebp - 0x10))?;
        a.cmp(dword_ptr(ebp - 0x2C), -1)?;
        a.jne(end)?;
        a.inc(dword_ptr(l.at(STEPS)))?;
        a.mov(eax, dword_ptr(ebp - 0x38))?;
        a.mov(dword_ptr(0).fs(), eax)?;
        a.mov(esp, ebp)?;
        a.pop(ebp)?;
        a.mov(eax, dword_ptr(l.at(STEPS)))?;
        a.add(eax, 0x50)?;
        a.ret()?;

        // A check failed: the step it was in.
        a.set_label(&mut end)?;
        a.mov(eax, dword_ptr(l.at(STEPS)))?;
        a.push(eax)?;
        a.call(l.import(3))
    });
    let (code, text) = run(Win98Se, "crtdll_older_try", exe);
    assert_eq!(code, 0x54, "failed after step {code}, {text}");
}

/// CRTDLL.DLL's `struct _stat` is 32 bytes with a 16-bit st_rdev, as on
/// Windows 98 SE (fixtures/probe-crtdll-startup): the size is at 16, and
/// what follows the structure stays as it was. MSVCRT.DLL's own puts
/// st_rdev there. A folder's size is 0. The program ends with a bit for
/// each check that failed.
#[test]
fn crtdll_stat_fills_its_own_structure() {
    let imports: &[(&str, &[&str])] = &[("CRTDLL.DLL", &["_stat", "_fstat", "_open"])];
    const NAME: u32 = 0x40;
    const FOLDER: u32 = 0x48;
    const ROOT: u32 = 0x50;
    let mut data = vec![0xCCu8; 0x60];
    data[NAME as usize..][..6].copy_from_slice(b"F.TXT\0");
    data[FOLDER as usize..][..4].copy_from_slice(b"SUB\0");
    data[ROOT as usize..][..2].copy_from_slice(b"\\\0");
    let exe = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        for function in 0..2 {
            for offset in (0..0x40).step_by(4) {
                a.mov(dword_ptr(l.at(offset)), 0xCCCC_CCCCu32 as i32)?;
            }
            a.push(l.at(0) as i32)?;
            if function == 0 {
                a.push(l.at(NAME) as i32)?;
            } else {
                a.push(0)?;
                a.push(l.at(NAME) as i32)?;
                a.call(l.import(2))?;
                a.add(esp, 8)?;
                a.push(eax)?;
            }
            a.call(l.import(function))?;
            a.add(esp, 8)?;
            a.test(eax, eax)?;
            check_bit(a, 0, |a, good| a.je(good))?;
            // st_mode, a file that can be read and written, and st_nlink.
            a.cmp(dword_ptr(l.at(4)), 0x0001_81B6)?;
            check_bit(a, 1, |a, good| a.je(good))?;
            a.cmp(word_ptr(l.at(14)), 0xCCCCu32 as i16 as i32)?;
            check_bit(a, 2, |a, good| a.je(good))?;
            a.cmp(dword_ptr(l.at(16)), 5)?;
            check_bit(a, 3, |a, good| a.je(good))?;
            a.cmp(dword_ptr(l.at(32)), 0xCCCC_CCCCu32 as i32)?;
            check_bit(a, 4, |a, good| a.je(good))?;
        }
        a.push(l.at(0) as i32)?;
        a.push(l.at(FOLDER) as i32)?;
        a.call(l.import(0))?;
        a.add(esp, 8)?;
        a.or(eax, dword_ptr(l.at(16)))?;
        check_bit(a, 5, |a, good| a.je(good))?;
        // A root's three times.
        a.push(l.at(0) as i32)?;
        a.push(l.at(ROOT) as i32)?;
        a.call(l.import(0))?;
        a.add(esp, 8)?;
        for offset in [20, 24, 28] {
            a.cmp(dword_ptr(l.at(offset)), -1)?;
            check_bit(a, 6, |a, good| a.je(good))?;
        }
        a.mov(eax, ebx)?;
        a.ret()
    });
    let files = [
        ("F.TXT", b"12345".to_vec()),
        ("SUB/G.TXT", b"1".to_vec()),
    ];
    let (code, text) = run_with(Win98Se, "crtdll_stat", exe, &files);
    assert_eq!(code, 0, "the checks that failed: {code:06b}, {text}");
}

/// A program that looks for the files of `names` below `root` with
/// SearchTreeForFile and prints each path it gets, or `-`, and a line end.
fn tree_searcher(root: &str, names: &[&str]) -> Vec<u8> {
    const PATH: u32 = 0x100;
    const NAMES: u32 = 0x200;
    let mut data = vec![0u8; NAMES as usize + 0x20 * names.len()];
    data[..root.len()].copy_from_slice(root.as_bytes());
    data[0x80] = b'-';
    data[0x90] = b'\n';
    for (i, name) in names.iter().enumerate() {
        data[NAMES as usize + 0x20 * i..][..name.len()].copy_from_slice(name.as_bytes());
    }
    let imports: &[(&str, &[&str])] = &[
        ("IMAGEHLP.DLL", &["SearchTreeForFile"]),
        ("KERNEL32.DLL", &["GetStdHandle", "WriteFile", "lstrlenA"]),
    ];
    program(imports, &data, |a, l| {
        a.push(-11)?; // STD_OUTPUT_HANDLE
        a.call(l.import(1))?;
        a.mov(ebx, eax)?;
        for i in 0..names.len() as u32 {
            a.push(l.at(PATH) as i32)?;
            a.push(l.at(NAMES + 0x20 * i) as i32)?;
            a.push(l.at(0) as i32)?;
            a.call(l.import(0))?;
            let mut found = a.create_label();
            a.mov(esi, l.at(PATH) as i32)?;
            a.test(eax, eax)?;
            a.jne(found)?;
            a.mov(esi, l.at(0x80) as i32)?;
            a.set_label(&mut found)?;
            for text in [esi, edi] {
                a.mov(edi, l.at(0x90) as i32)?;
                a.push(text)?;
                a.call(l.import(3))?;
                a.push(0)?;
                a.push(l.at(0xA0) as i32)?;
                a.push(eax)?;
                a.push(text)?;
                a.push(ebx)?;
                a.call(l.import(2))?;
            }
        }
        a.xor(eax, eax)?;
        a.ret()
    })
}

/// IMAGEHLP's SearchTreeForFile finds a file by its long name alone, in a
/// folder further down too, as on Windows 98 SE
/// (fixtures/probe-search-tree). Without it the menu on Carmageddon II's
/// Sold Out CD put up two error boxes and didn't start (#3589).
#[test]
fn a_tree_is_searched_for_a_file() {
    let files = [
        ("TREE/Sub/Deeper/A long name.ocx", b"1".to_vec()),
        ("TREE/TOP.TXT", b"1".to_vec()),
    ];
    let names = ["a LONG name.ocx", "x\\top.txt", "none.txt", "Sub", "*.txt", "ALONGN~1.OCX"];
    let exe = tree_searcher("C:\\TREE", &names);
    let (_, text) = run_with(Win98Se, "search_tree", exe, &files);
    let expected = "C:\\TREE\\Sub\\Deeper\\A long name.ocx\nC:\\TREE\\TOP.TXT\n-\n-\n-\n-\n";
    assert_eq!(text, expected);
}

/// A program that reads the address `url` as the Shockwave Flash control
/// does: it registers a callback, makes a URL moniker and binds it to a
/// stream. It prints a letter for each call of the callback (`p` and the
/// code's letter for OnProgress, `e` and the result's last digit as a
/// letter for OnStopBinding), the 5 bytes OnDataAvailable reads, and then
/// the last digit of BindToStorage's result and what is left of the stream.
/// With `releases`, OnDataAvailable also calls ReleaseStgMedium.
fn film_reader(url: &str, releases: bool) -> Vec<u8> {
    const OBJECT: u32 = 44;
    const END: u32 = 48;
    const CONTEXT: u32 = 52;
    const MONIKER: u32 = 56;
    const STREAM: u32 = 60;
    const COUNT: u32 = 64;
    const IID: u32 = 80;
    const URL: u32 = 100;
    const LOG: u32 = 256;
    let mut data = vec![0u8; 512];
    data[IID as usize] = 0xC; // IID_IStream
    data[IID as usize + 8] = 0xC0;
    data[IID as usize + 15] = 0x46;
    for (i, c) in url.bytes().enumerate() {
        data[URL as usize + 2 * i] = c;
    }
    let imports: &[(&str, &[&str])] = &[
        ("OLE32.DLL", &["CreateBindCtx", "ReleaseStgMedium"]),
        ("URLMON.DLL", &["RegisterBindStatusCallback", "CreateURLMoniker"]),
        ("KERNEL32.DLL", &["GetStdHandle", "WriteFile"]),
    ];
    program(imports, &data, |a, l| {
        let var = |offset: u32| dword_ptr(l.at(offset));
        let mut log = a.create_label();
        let mut methods: Vec<CodeLabel> = (0..11).map(|_| a.create_label()).collect();
        for (i, method) in methods.iter().enumerate() {
            a.lea(eax, dword_ptr(*method))?;
            a.mov(var(4 * i as u32), eax)?;
        }
        a.mov(var(OBJECT), l.at(0) as i32)?;
        a.mov(var(END), l.at(LOG) as i32)?;
        a.push(l.at(CONTEXT) as i32)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.push(0)?;
        a.push(0)?;
        a.push(l.at(OBJECT) as i32)?;
        a.push(var(CONTEXT))?;
        a.call(l.import(2))?;
        a.push(l.at(MONIKER) as i32)?;
        a.push(l.at(URL) as i32)?;
        a.push(0)?;
        a.call(l.import(3))?;
        // BindToStorage, then the releases, then what is left to read.
        a.push(l.at(STREAM) as i32)?;
        a.push(l.at(IID) as i32)?;
        a.push(0)?;
        a.push(var(CONTEXT))?;
        a.mov(eax, var(MONIKER))?;
        a.push(eax)?;
        a.mov(eax, dword_ptr(eax))?;
        a.call(dword_ptr(eax + 4 * 9))?;
        a.and(eax, 15)?;
        a.add(eax, 'a' as i32)?;
        a.call(log)?;
        for object in [MONIKER, CONTEXT] {
            a.mov(eax, var(object))?;
            a.push(eax)?;
            a.mov(eax, dword_ptr(eax))?;
            a.call(dword_ptr(eax + 8))?;
        }
        let mut none = a.create_label();
        a.mov(eax, var(STREAM))?;
        a.test(eax, eax)?;
        a.je(none)?;
        a.push(l.at(COUNT) as i32)?;
        a.push(99)?;
        a.push(var(END))?;
        a.push(eax)?;
        a.mov(eax, dword_ptr(eax))?;
        a.call(dword_ptr(eax + 4 * 3))?;
        a.mov(eax, var(COUNT))?;
        a.add(var(END), eax)?;
        a.set_label(&mut none)?;
        a.push(-11)?; // STD_OUTPUT_HANDLE
        a.call(l.import(4))?;
        a.push(0)?;
        a.push(l.at(COUNT) as i32)?;
        a.mov(ecx, var(END))?;
        a.sub(ecx, l.at(LOG) as i32)?;
        a.push(ecx)?;
        a.push(l.at(LOG) as i32)?;
        a.push(eax)?;
        a.call(l.import(5))?;
        a.xor(eax, eax)?;
        a.ret()?;

        a.set_label(&mut log)?;
        a.mov(edx, var(END))?;
        a.mov(byte_ptr(edx), al)?;
        a.inc(var(END))?;
        a.ret()?;
        // QueryInterface, AddRef, Release, OnStartBinding, GetPriority,
        // OnLowResource, OnProgress, OnStopBinding, GetBindInfo,
        // OnDataAvailable and OnObjectAvailable.
        let arguments = [3, 1, 1, 3, 2, 2, 5, 3, 3, 5, 3];
        for (i, method) in methods.iter_mut().enumerate() {
            a.set_label(method)?;
            a.mov(al, b"QARsgwpeido"[i] as i32)?;
            a.call(log)?;
            match i {
                6 | 7 => {
                    let at = if i == 6 { 16 } else { 8 };
                    a.mov(eax, dword_ptr(esp + at))?;
                    a.and(eax, 15)?;
                    a.add(eax, 'a' as i32)?;
                    a.call(log)?;
                }
                8 => {
                    a.mov(eax, dword_ptr(esp + 8))?;
                    a.mov(dword_ptr(eax), 3)?;
                }
                9 => {
                    a.mov(eax, dword_ptr(esp + 20))?;
                    a.mov(eax, dword_ptr(eax + 4))?;
                    a.push(0)?;
                    a.push(5)?;
                    a.push(var(END))?;
                    a.push(eax)?;
                    a.mov(eax, dword_ptr(eax))?;
                    a.call(dword_ptr(eax + 4 * 3))?;
                    a.add(var(END), 5)?;
                    if releases {
                        a.push(dword_ptr(esp + 20))?;
                        a.call(l.import(1))?;
                    }
                }
                _ => {}
            }
            a.mov(eax, if i == 0 { 0x8000_4002u32 as i32 } else { 0 })?;
            a.ret_1(4 * arguments[i])?;
        }
        Ok(())
    })
}

/// A URL moniker's file is bound while BindToStorage runs, with the calls
/// of the callback that Windows 98 SE makes, in its order
/// (fixtures/probe-url-moniker), and the stream goes on after them. The
/// Flash control shows nothing if the data doesn't come, and stopped the
/// program when the functions weren't there (#3589).
#[test]
fn a_url_moniker_reads_a_file_through_its_callback() {
    let files = [("F.SWF", b"0123456789AB".to_vec())];
    let exe = film_reader("file:///C:/F.SWF", false);
    let (_, text) = run_with(Win98Se, "url_moniker", exe, &files);
    assert_eq!(text, "QAiQsQplpnpepopgd01234eaaR56789AB");
    // A callback that releases the medium leaves the stream that
    // BindToStorage returns.
    let exe = film_reader("file:///C:/F.SWF", true);
    let (_, text) = run_with(Win98Se, "url_moniker_released", exe, &files);
    assert_eq!(text, "QAiQsQplpnpepopgd01234eaaR56789AB");
    let exe = film_reader("C:\\NONE.SWF", false);
    let (_, text) = run(Win98Se, "url_moniker_missing", exe);
    assert_eq!(text, "QAiQsQpleffR");
    // Not a place: no binding starts.
    let (_, text) = run(Win98Se, "url_moniker_relative", film_reader("F.SWF", false));
    assert_eq!(text, "QAiQnR");
}
