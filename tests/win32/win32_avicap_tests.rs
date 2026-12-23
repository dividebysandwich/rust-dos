//! AVICAP32.DLL without a capture card (fixtures/probe-avicap32), and
//! loading a DLL again and again that needs what isn't there, as Java 1.5
//! did with UNICOWS.DLL while AVICAP32.DLL was missing.

use iced_x86::code_asm::*;
use rust_dos::cpu::Cpu;
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;

const BASE: u32 = 0x40_0000;
const DATA: u32 = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
const CODE: u32 = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;

/// The exit code of the program `files[0]`, run with the others beside it.
fn run(name: &str, files: &[(&str, Vec<u8>)]) -> u8 {
    let path = std::env::temp_dir().join(format!("rust-dos-{name}-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    for (file, data) in files {
        fs::write(path.join(file), data).unwrap();
    }
    let mut cpu = Cpu::new(path.clone());
    cpu.bus.win32.enabled = true;
    cpu.load_shell();
    assert!(cpu.load_executable(files[0].0, None));
    for _ in 0..2000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            let result = cpu.errorlevel;
            drop(cpu);
            fs::remove_dir_all(path).unwrap();
            return result;
        }
    }
    panic!("{name} didn't exit");
}

/// No driver has a description, and both texts come back empty. The
/// window is made and takes a callback, and no driver connects.
#[test]
fn a_capture_window_without_a_card() {
    let program = capture_program().unwrap();
    assert_eq!(run("avicap", &[("CAP.EXE", program)]), 0, "the wrong step");
}

fn capture_program() -> Result<Vec<u8>, IcedError> {
    let mut image = Builder::exe(BASE);
    let iat = image.imports(&[
        ("KERNEL32.DLL", &[Imp::Name("ExitProcess")]),
        (
            "USER32.DLL",
            &[Imp::Name("SendMessageA"), Imp::Name("GetClassNameA")],
        ),
        (
            "AVICAP32.DLL",
            &[
                Imp::Name("capCreateCaptureWindowA"),
                Imp::Name("capGetDriverDescriptionA"),
            ],
        ),
    ]);
    let func = |dll: usize, index: usize| dword_ptr(iat[dll][index] as u64);
    let (name, version, title) = (BASE + image.next_rva(), 8, 16);
    image.section(".data", b"before1\0before2\0Capture\0", DATA);
    let code = image.next_rva();

    let mut a = CodeAssembler::new(32)?;
    let mut fail = a.create_label();
    a.mov(ebx, 1)?;
    for arg in [8, name + version, 8, name, 0] {
        a.push(arg as i32)?;
    }
    a.call(func(2, 1))?;
    a.test(eax, eax)?;
    a.jnz(fail)?;
    a.mov(ebx, 2)?;
    a.cmp(byte_ptr(name as u64), 0)?;
    a.jne(fail)?;
    a.cmp(byte_ptr((name + version) as u64), 0)?;
    a.jne(fail)?;
    a.mov(ebx, 3)?;
    for arg in [0, 0, 100, 160, 0, 0, 0x9000_0000, name + title] {
        a.push(arg as i32)?;
    }
    a.call(func(2, 0))?;
    a.mov(esi, eax)?;
    a.test(eax, eax)?;
    a.jz(fail)?;
    a.mov(ebx, 4)?;
    a.push(16)?;
    a.push(name as i32)?;
    a.push(esi)?;
    a.call(func(1, 1))?;
    a.cmp(eax, "ClsCapWin".len() as i32)?;
    a.jne(fail)?;
    // WM_CAP_SET_CALLBACK_ERRORA and WM_CAP_DRIVER_CONNECT.
    for (step, message, result) in [(5, 0x402, 1), (6, 0x40A, 0)] {
        a.mov(ebx, step)?;
        for arg in [0, 0, message] {
            a.push(arg)?;
        }
        a.push(esi)?;
        a.call(func(1, 0))?;
        a.cmp(eax, result)?;
        a.jne(fail)?;
    }
    a.xor(ebx, ebx)?;
    a.set_label(&mut fail)?;
    a.push(ebx)?;
    a.call(func(0, 0))?;
    let text = a.assemble((BASE + code) as u64)?;
    let entry = image.section(".text", &text, CODE);
    image.entry(entry);
    Ok(image.build())
}

/// BAD.DLL can't load, as it needs a DLL that isn't there, and it imports
/// 100 functions that KERNEL32 lacks. After 50 tries, more stubs than a
/// process has if each try takes its own, GOOD.DLL still loads, which
/// imports one such function too.
#[test]
fn failed_loads_dont_use_up_the_stubs_of_missing_functions() {
    let names: Vec<String> = (0..100).map(|i| format!("NoSuchFunction{i}")).collect();
    let missing: Vec<Imp> = names.iter().map(|n| Imp::Name(n)).collect();
    let absent = ("NOSUCH.DLL", &[Imp::Name("Anything")][..]);
    let bad = library("BAD.DLL", &[("KERNEL32.DLL", &missing), absent]);
    let good = library("GOOD.DLL", &[("KERNEL32.DLL", &missing[..1])]);
    let files = [
        ("LOADS.EXE", load_program().unwrap()),
        ("BAD.DLL", bad),
        ("GOOD.DLL", good),
    ];
    assert_eq!(
        run("stubs", &files),
        0,
        "1: BAD.DLL loaded, 2: GOOD.DLL didn't"
    );
}

fn library(name: &str, imports: &[(&str, &[Imp])]) -> Vec<u8> {
    let mut image = Builder::dll(0x1000_0000, name);
    image.imports(imports);
    // DllMain: TRUE.
    let entry = image.section(".text", &[0xB8, 1, 0, 0, 0, 0xC2, 12, 0], CODE);
    image.entry(entry);
    image.build()
}

fn load_program() -> Result<Vec<u8>, IcedError> {
    let mut image = Builder::exe(BASE);
    let names = ["ExitProcess", "LoadLibraryA"].map(Imp::Name);
    let iat = image.imports(&[("KERNEL32.DLL", &names)]);
    let func = |index: usize| dword_ptr(iat[0][index] as u64);
    let data = BASE + image.section(".data", b"BAD.DLL\0GOOD.DLL\0", DATA);
    let code = image.next_rva();

    let mut a = CodeAssembler::new(32)?;
    let mut again = a.create_label();
    let mut fail = a.create_label();
    a.mov(ebx, 1)?;
    a.mov(esi, 50)?;
    a.set_label(&mut again)?;
    a.push(data as i32)?;
    a.call(func(1))?;
    a.test(eax, eax)?;
    a.jnz(fail)?;
    a.dec(esi)?;
    a.jnz(again)?;
    a.mov(ebx, 2)?;
    a.push((data + 8) as i32)?;
    a.call(func(1))?;
    a.test(eax, eax)?;
    a.jz(fail)?;
    a.xor(ebx, ebx)?;
    a.set_label(&mut fail)?;
    a.push(ebx)?;
    a.call(func(0))?;
    let text = a.assemble((BASE + code) as u64)?;
    let entry = image.section(".text", &text, CODE);
    image.entry(entry);
    Ok(image.build())
}
