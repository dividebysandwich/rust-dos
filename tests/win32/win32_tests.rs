//! The built-in Windows (win32): Win32 console programs started from the
//! DOS prompt, which call the built-in KERNEL32 and end back at the
//! prompt. The programs are PE files made here with rust-dos-pe's builder,
//! their code assembled with iced.

use iced_x86::code_asm::*;
use rust_dos::cpu::{CoreMode, Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos::voodoo::Board;
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

use crate::cdimage;
use crate::dyndiff;
use crate::win16;

const BASE: u32 = 0x40_0000;
const STD_OUTPUT_HANDLE: i32 = -11;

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

/// A program at `base` importing `imports`, with `data` and the code `f`
/// makes. With `relocatable` it has relocations for the addresses in its
/// code and data that point into it, found by their values.
fn program(
    base: u32,
    relocatable: bool,
    imports: &[(&str, &[&str])],
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    program_for(pe::SUBSYSTEM_CONSOLE, base, relocatable, imports, data, f)
}

/// `program`, for the subsystem `subsystem`: a console or a GUI one.
fn program_for(
    subsystem: u16,
    base: u32,
    relocatable: bool,
    imports: &[(&str, &[&str])],
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    let mut b = Builder::exe(base);
    b.subsystem(subsystem);
    program_with(b, relocatable, imports, data, f)
}

/// `program`, made with `b`, a builder whose headers are set up already.
fn program_with(
    mut b: Builder,
    relocatable: bool,
    imports: &[(&str, &[&str])],
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    let base = b.image_base();
    let lists: Vec<Vec<Imp>> = imports
        .iter()
        .map(|(_, names)| names.iter().map(|n| import(n)).collect())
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
        data: base + data_rva,
        iat,
    };
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    f(&mut a, &layout).unwrap();
    let code = a.assemble((base + code_rva) as u64).unwrap();
    assert_eq!(
        b.section(
            ".text",
            &code,
            pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ
        ),
        code_rva
    );
    let end = b.next_rva();
    if relocatable {
        let mut words = |section: &[u8], rva: u32| {
            for i in 0..section.len().saturating_sub(3) {
                let value = u32::from_le_bytes(section[i..i + 4].try_into().unwrap());
                if (base..base + end).contains(&value) {
                    b.reloc(rva + i as u32);
                }
            }
        };
        words(data, data_rva);
        words(&code, code_rva);
    }
    b.entry(code_rva);
    b.build()
}

/// The import `name` says: "#35" is ordinal 35, any other a name.
fn import(name: &str) -> Imp<'_> {
    match name.strip_prefix('#').and_then(|n| n.parse().ok()) {
        Some(ordinal) => Imp::Ordinal(ordinal),
        None => Imp::Name(name),
    }
}

fn scratch(name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let base = PathBuf::from("target/test_win32").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        fs::write(base.join(file), bytes).unwrap();
    }
    base
}

/// A machine with the built-in Windows on, `program` loaded from the
/// shell as T.EXE, and what it prints kept.
fn machine(test: &str, program: Vec<u8>) -> Box<Cpu> {
    machine_with(test, &[("T.EXE", program)])
}

/// A machine with the built-in Windows on, T.EXE of `files` loaded from
/// the shell, and what it prints kept.
fn machine_with(test: &str, files: &[(&str, Vec<u8>)]) -> Box<Cpu> {
    let mut cpu = Cpu::new(scratch(test, files));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

/// Run the machine until the program ends and the shell is back, for at
/// most `batches` batches.
fn run_to_exit(cpu: &mut Cpu, batches: usize) -> bool {
    for _ in 0..batches {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            return true;
        }
    }
    false
}

/// What the program printed, to standard output and error.
fn printed(cpu: &Cpu) -> String {
    let console = cpu.host_console.as_ref().unwrap();
    let mut text = console.stdout.clone();
    text.extend(&console.stderr);
    String::from_utf8_lossy(&text).into_owned()
}

/// Run `program` to its end; its exit code and what it printed.
fn run(test: &str, program: Vec<u8>) -> (u8, String) {
    let mut cpu = machine(test, program);
    assert!(
        run_to_exit(&mut cpu, 200),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    assert!(!cpu.bus.win32.active());
    (cpu.errorlevel, printed(&cpu))
}

const HELLO: &[u8] = b"Hello from Win32\r\n";

/// Writes HELLO to standard output with WriteFile, then ends with the
/// count WriteFile says it wrote.
fn hello(base: u32, relocatable: bool) -> Vec<u8> {
    let mut data = HELLO.to_vec();
    data.resize(0x40, 0);
    // A pointer to the text, which a relocation moves with the image.
    data[0x20..0x24].copy_from_slice(&(base + 0x2000).to_le_bytes());
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.dll",
        &["GetStdHandle", "WriteFile", "ExitProcess"],
    )];
    program(base, relocatable, imports, &data, |a, l| {
        a.push(STD_OUTPUT_HANDLE)?;
        a.call(l.import(0))?;
        a.push(0)?;
        a.push(l.at(0x30) as i32)?;
        a.push(HELLO.len() as i32)?;
        a.push(dword_ptr(l.at(0x20)))?;
        a.push(eax)?;
        a.call(l.import(1))?;
        a.push(dword_ptr(l.at(0x30)))?;
        a.call(l.import(2))?;
        a.int3()
    })
}

#[test]
fn a_program_writes_to_its_console_and_exits() {
    let (code, text) = run("hello", hello(BASE, false));
    assert_eq!(text, "Hello from Win32\r\n");
    assert_eq!(code as usize, HELLO.len());
}

#[test]
fn a_write_of_more_than_64_kb_is_counted_whole() {
    // 70000 bytes, past what DOS counts in 16 bits: the count's high word
    // is the exit code.
    const LEN: u32 = 70_000;
    let mut data = vec![0u8; 0x40];
    data.resize(0x40 + LEN as usize, b'x');
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.dll",
        &["GetStdHandle", "WriteFile", "ExitProcess"],
    )];
    let exe = program(BASE, false, imports, &data, |a, l| {
        a.push(STD_OUTPUT_HANDLE)?;
        a.call(l.import(0))?;
        a.push(0)?;
        a.push(l.at(0x30) as i32)?;
        a.push(LEN as i32)?;
        a.push(l.at(0x40) as i32)?;
        a.push(eax)?;
        a.call(l.import(1))?;
        a.mov(eax, dword_ptr(l.at(0x30)))?;
        a.shr(eax, 16)?;
        a.push(eax)?;
        a.call(l.import(2))?;
        a.int3()
    });
    let mut cpu = machine("write_64k", exe);
    assert!(run_to_exit(&mut cpu, 2000), "{:?}", printed(&cpu));
    assert_eq!(cpu.errorlevel, (LEN >> 16) as u8);
    assert_eq!(printed(&cpu).len(), LEN as usize);
}

#[test]
fn a_program_runs_on_the_dynamic_recompiler() {
    let mut cpu = machine("dynamic", hello(BASE, false));
    cpu.core = CoreMode::Dynamic;
    assert!(run_to_exit(&mut cpu, 200));
    assert_eq!(printed(&cpu), "Hello from Win32\r\n");
    assert_eq!(cpu.errorlevel as usize, HELLO.len());
}

/// Doubles for `_ftol`: zeros, fractions of both signs, values past 32
/// bits, the largest double under 2^63 and -2^63, then what is out of
/// range, denormals, infinities and NaNs.
const FTOL_DOUBLES: &[f64] = &[
    0.0,
    -0.0,
    0.5,
    -0.5,
    0.999_999,
    -0.999_999,
    1.0,
    -1.0,
    1.5,
    -1.5,
    2.5,
    -2.5,
    2.999_999_9,
    -2.999_999_9,
    123_456_789.987,
    -123_456_789.987,
    2_147_483_647.75,
    -2_147_483_648.5,
    1_099_511_627_776.75,
    -4_503_599_627_370_495.5,
    9_223_372_036_854_774_784.0,
    -9_223_372_036_854_775_808.0,
    9_223_372_036_854_775_808.0,
    -9_223_372_036_854_777_856.0,
    1e300,
    -1e300,
    5e-324,
    -5e-324,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
    -f64::NAN,
];

/// 80-bit values for `_ftol` (sign and exponent, mantissa) whose 80 bits
/// hold more than a double, and what FISTP stores of them truncated:
/// 3 - 2^-62 and its negative, which a double would round to 3, 2^63 - 1,
/// which a double would round past the range, and -(2^63 + 1).
const FTOL_EXTENDED: &[(u16, u64, i64)] = &[
    (0x4000, 0xBFFF_FFFF_FFFF_FFFF, 2),
    (0xC000, 0xBFFF_FFFF_FFFF_FFFF, -2),
    (0x403D, 0xFFFF_FFFF_FFFF_FFFF, i64::MAX),
    (0xC03E, 0x8000_0000_0000_0001, i64::MIN),
];

/// What `_ftol` gives for `x`: truncated toward zero, or the integer
/// indefinite for a NaN, an infinity or a value out of range.
fn ftol_of(x: f64) -> i64 {
    if x.is_nan() || x.abs() >= 9_223_372_036_854_775_808.0 {
        i64::MIN
    } else {
        x.trunc() as i64
    }
}

/// A program that calls MSVCRT's `_ftol` on each of `FTOL_DOUBLES` and
/// `FTOL_EXTENDED`, 200 times over, with the control word `control`, and
/// ends with 0 if every call returned what `ftol_of` says in EDX:EAX, left
/// the control word as it was and popped ST(0). Otherwise it ends with the
/// case's number plus 1 for a wrong result, 101 for a changed control word
/// and 201 for a register left on the stack.
fn ftol_program(control: u16) -> Vec<u8> {
    const DOUBLES: u32 = 0x000;
    const EXPECTED: u32 = 0x100;
    const EXTENDED: u32 = 0x200;
    const EXTENDED_EXPECTED: u32 = 0x280;
    const CONTROL: u32 = 0x300;
    const STORED: u32 = 0x304;
    let mut data = vec![0u8; 0x310];
    let put = |data: &mut Vec<u8>, at: u32, bytes: &[u8]| {
        data[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    };
    for (i, &x) in FTOL_DOUBLES.iter().enumerate() {
        put(&mut data, DOUBLES + 8 * i as u32, &x.to_le_bytes());
        put(
            &mut data,
            EXPECTED + 8 * i as u32,
            &ftol_of(x).to_le_bytes(),
        );
    }
    for (i, &(exponent, mantissa, n)) in FTOL_EXTENDED.iter().enumerate() {
        put(&mut data, EXTENDED + 16 * i as u32, &mantissa.to_le_bytes());
        put(
            &mut data,
            EXTENDED + 16 * i as u32 + 8,
            &exponent.to_le_bytes(),
        );
        put(
            &mut data,
            EXTENDED_EXPECTED + 8 * i as u32,
            &n.to_le_bytes(),
        );
    }
    put(&mut data, CONTROL, &control.to_le_bytes());
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["ExitProcess"]),
        ("MSVCRT.DLL", &["_ftol"]),
    ];
    let doubles = FTOL_DOUBLES.len() as u32;
    let extended = FTOL_EXTENDED.len() as u32;
    program(BASE, false, imports, &data, |a, l| {
        let mut again = a.create_label();
        let mut double = a.create_label();
        let mut wide = a.create_label();
        let mut check = a.create_label();
        let mut wrong = a.create_label();
        let mut changed = a.create_label();
        let mut left = a.create_label();
        let mut exit = a.create_label();
        a.fninit()?;
        a.fldcw(word_ptr(l.at(CONTROL)))?;
        a.mov(edi, 200u32)?;
        a.set_label(&mut again)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut double)?;
        a.fld(qword_ptr(ebx * 8 + l.at(DOUBLES) as i32))?;
        a.call(l.import(1))?;
        a.mov(ecx, ebx)?;
        a.cmp(eax, dword_ptr(ebx * 8 + l.at(EXPECTED) as i32))?;
        a.jne(wrong)?;
        a.cmp(edx, dword_ptr(ebx * 8 + (l.at(EXPECTED) + 4) as i32))?;
        a.jne(wrong)?;
        a.call(check)?;
        a.inc(ebx)?;
        a.cmp(ebx, doubles)?;
        a.jb(double)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut wide)?;
        a.mov(esi, ebx)?;
        a.shl(esi, 4)?;
        a.fld(tword_ptr(esi + l.at(EXTENDED) as i32))?;
        a.call(l.import(1))?;
        a.lea(ecx, dword_ptr(ebx + doubles as i32))?;
        a.cmp(eax, dword_ptr(ebx * 8 + l.at(EXTENDED_EXPECTED) as i32))?;
        a.jne(wrong)?;
        a.cmp(
            edx,
            dword_ptr(ebx * 8 + (l.at(EXTENDED_EXPECTED) + 4) as i32),
        )?;
        a.jne(wrong)?;
        a.call(check)?;
        a.inc(ebx)?;
        a.cmp(ebx, extended)?;
        a.jb(wide)?;
        a.dec(edi)?;
        a.jnz(again)?;
        a.xor(eax, eax)?;
        a.jmp(exit)?;
        // The control word as the caller had it, and the stack empty.
        a.set_label(&mut check)?;
        a.fnstcw(word_ptr(l.at(STORED)))?;
        a.mov(ax, word_ptr(l.at(STORED)))?;
        a.cmp(ax, word_ptr(l.at(CONTROL)))?;
        a.jne(changed)?;
        a.fnstsw(ax)?;
        a.test(ax, 0x3800)?;
        a.jnz(left)?;
        a.ret()?;
        a.set_label(&mut wrong)?;
        a.lea(eax, dword_ptr(ecx + 1))?;
        a.jmp(exit)?;
        a.set_label(&mut changed)?;
        a.lea(eax, dword_ptr(ecx + 101))?;
        a.jmp(exit)?;
        a.set_label(&mut left)?;
        a.lea(eax, dword_ptr(ecx + 201))?;
        a.set_label(&mut exit)?;
        a.push(eax)?;
        a.call(l.import(0))?;
        a.int3()
    })
}

/// MSVCRT's `_ftol` is Windows 98 SE's code, which the recompiler
/// translates with the program's: on both cores it truncates toward zero,
/// gives 8000000000000000h for what has no 64-bit integer, truncates the
/// 80 bits of a register that holds more than a double, and leaves the
/// caller's control word as it was, whatever it rounds to.
#[test]
fn ftol_truncates_and_keeps_the_control_word_on_both_cores() {
    let calls = 200 * (FTOL_DOUBLES.len() + FTOL_EXTENDED.len()) as u64;
    for control in [0x027F, 0x037F, 0x0F7F, 0x077F, 0x0B7F, 0x007F] {
        for core in [CoreMode::Normal, CoreMode::Dynamic] {
            let mut cpu = machine(
                &format!("ftol_{control:04x}_{core:?}"),
                ftol_program(control),
            );
            cpu.core = core;
            let what = format!("control word {control:04X}h, {core:?}");
            assert!(run_to_exit(&mut cpu, 400), "{what}: {}", printed(&cpu));
            assert_eq!(cpu.errorlevel, 0, "{what}: case {} failed", cpu.errorlevel);
            if core == CoreMode::Dynamic && rust_dos::dynrec::AVAILABLE {
                // Each call runs 19 to 21 instructions of the loop and the
                // 16 of _ftol, which the import reaches without the stub.
                // Over 30 translated a call means _ftol ran translated.
                let translated = cpu.dynrec.counts().executed;
                assert!(
                    translated > calls * 30,
                    "{what}: {translated} translated for {calls} calls"
                );
            }
        }
    }
}

#[test]
fn a_program_is_relocated_when_its_base_is_taken() {
    // 90000000h is in the shared arena, where no program goes.
    let (code, text) = run("relocated", hello(0x9000_0000, true));
    assert_eq!(text, "Hello from Win32\r\n");
    assert_eq!(code as usize, HELLO.len());
}

/// Windows 98 leaves the headers of a module it relocated as the file
/// has them: their image base is the one the file asks for. Petite's
/// unpacker checksums its DLL's mapped headers (Grom's CmdLineExt02.dll)
/// and stops with "This file has been tampered with" otherwise.
#[test]
fn a_relocated_program_keeps_the_file_image_base_in_its_headers() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetModuleHandleA", "ExitProcess"])];
    // 8FFFFFFFh, which the relocations leave alone, is one below the
    // base the file asks for.
    let below = 0x8FFF_FFFFu32 as i32;
    let (code, out) = run(
        "relocated_headers",
        program(0x9000_0000, true, imports, &[0; 4], |a, l| {
            let mut moved = a.create_label();
            let mut kept = a.create_label();
            a.push(0)?;
            a.call(l.import(0))?;
            // Not at the base it asked for, or the test says nothing.
            a.mov(ecx, eax)?;
            a.sub(ecx, below)?;
            a.cmp(ecx, 1)?;
            a.jne(moved)?;
            a.push(99)?;
            a.call(l.import(1))?;
            a.set_label(&mut moved)?;
            // 1 if the optional header's ImageBase is the file's, else 2.
            a.mov(ecx, dword_ptr(eax + 0x3C))?;
            a.mov(ecx, dword_ptr(eax + ecx + 0x34))?;
            a.sub(ecx, below)?;
            a.cmp(ecx, 1)?;
            a.je(kept)?;
            a.mov(ecx, 2)?;
            a.set_label(&mut kept)?;
            a.push(ecx)?;
            a.call(l.import(1))?;
            a.int3()
        }),
    );
    assert_eq!(code, 1, "{}", out);
}

#[test]
fn a_program_that_must_stay_at_its_base_is_refused() {
    let (code, text) = run("fixed", hello(0x9000_0000, false));
    assert_eq!(code, 1);
    assert!(text.contains("must be loaded at 90000000h"), "{}", text);
}

#[test]
fn without_the_built_in_windows_the_dos_stub_runs() {
    let mut cpu = machine("off", hello(BASE, false));
    cpu.bus.win32.enabled = false;
    // Loaded again, now with it off.
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(run_to_exit(&mut cpu, 200));
    assert!(
        printed(&cpu).contains("This program cannot be run in DOS mode."),
        "{}",
        printed(&cpu)
    );
    assert_eq!(cpu.errorlevel, 1);
}

/// 1000 calls of QueryPerformanceCounter in a row take the time Windows
/// 98's VTD takes for its port accesses, about 2.75 us each, at a speed
/// where the loop's own instructions take a fraction of that: the count
/// moves on by 1000 calls' worth of PIT ticks, at 1.193182 MHz.
#[test]
fn query_performance_counter_takes_the_time_of_its_port_accesses() {
    let names: &[&str] = &["QueryPerformanceCounter"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let image = program(BASE, false, imports, &[0; 16], |a, l| {
        let mut again = a.create_label();
        a.push(l.data)?;
        a.call(l.import(0))?;
        a.mov(esi, 1000)?;
        a.set_label(&mut again)?;
        a.push(l.data + 8)?;
        a.call(l.import(0))?;
        a.dec(esi)?;
        a.jnz(again)?;
        // The ticks between the first call and the last, by 64.
        a.mov(eax, dword_ptr(l.data + 8))?;
        a.sub(eax, dword_ptr(l.data))?;
        a.shr(eax, 6)?;
        a.ret()
    });
    let mut cpu = machine("qpc_cost", image);
    cpu.bus.clock.set_cycles_per_ms(200_000);
    assert!(
        run_to_exit(&mut cpu, 200),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    // 1000 * 2.75 us is 3281 ticks, 51 by 64; the instructions add a few.
    let ticks_by_64 = cpu.errorlevel as u32;
    assert!((51..=53).contains(&ticks_by_64), "{ticks_by_64} * 64 ticks");
}

#[test]
fn returning_from_the_entry_point_ends_with_its_value() {
    let (code, _) = run(
        "return",
        program(BASE, false, &[], &[0], |a, _| {
            a.mov(eax, 0x2A)?;
            a.ret()
        }),
    );
    assert_eq!(code, 0x2A);
}

#[test]
fn are_file_apis_ansi_follows_set_file_apis_to_oem_and_ansi() {
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &["AreFileApisANSI", "SetFileApisToOEM", "SetFileApisToANSI"],
    )];
    // Bit 0: ANSI at the start; bit 1: OEM after SetFileApisToOEM; bit
    // 2: ANSI again after SetFileApisToANSI.
    let (code, _) = run(
        "file_apis",
        program(BASE, false, imports, &[0], |a, l| {
            a.call(l.import(0))?;
            a.mov(ebx, eax)?;
            a.call(l.import(1))?;
            a.call(l.import(0))?;
            a.test(eax, eax)?;
            a.sete(al)?;
            a.movzx(eax, al)?;
            a.shl(eax, 1)?;
            a.or(ebx, eax)?;
            a.call(l.import(2))?;
            a.call(l.import(0))?;
            a.shl(eax, 2)?;
            a.or(eax, ebx)?;
            a.ret()
        }),
    );
    assert_eq!(code, 7);
}

/// Run Test Drive 4's last intro shot in a program made of the
/// `td4-intro-camera` fix's pieces, at their RVAs in a file of the size
/// the fix wants, with `game_fixes` at `fixes`, on the game's track
/// `track`. The program runs the 40 ticks of the shot through the tick's
/// jump table at view 11, then `frames` frames through the frame's code
/// for view 11, and ends with the camera's distance / 4096.
fn td4_intro_camera(fixes: bool, track: u32, frames: u32) -> u8 {
    use rust_dos::game_fixes::{Kind, by_name};
    let Kind::Win32 {
        program,
        size,
        code,
    } = by_name("td4-intro-camera").unwrap().kind
    else {
        panic!("td4-intro-camera patches a Win32 program");
    };
    const DISTANCE: u64 = 0x46_ADCC;
    const TRACK: u64 = 0x45_A675;
    const TEXT: usize = 0x1000;
    let mut a = CodeAssembler::new(32).unwrap();
    let mut tick = a.create_label();
    let mut ticks = a.create_label();
    let mut frame = a.create_label();
    let mut done = a.create_label();
    a.mov(dword_ptr(DISTANCE), 972_800).unwrap();
    a.mov(dword_ptr(TRACK), track).unwrap();
    a.mov(esi, 40).unwrap();
    a.set_label(&mut ticks).unwrap();
    a.push(0).unwrap();
    a.call(tick).unwrap();
    a.add(esp, 4).unwrap();
    a.dec(esi).unwrap();
    a.jnz(ticks).unwrap();
    a.mov(esi, frames).unwrap();
    a.test(esi, esi).unwrap();
    a.jz(done).unwrap();
    a.set_label(&mut frame).unwrap();
    a.call(0x40_852C).unwrap();
    a.dec(esi).unwrap();
    a.jnz(frame).unwrap();
    a.set_label(&mut done).unwrap();
    a.mov(eax, dword_ptr(DISTANCE)).unwrap();
    a.sar(eax, 12).unwrap();
    a.ret().unwrap();
    // The tick's function up to its switch, at view 11: through its
    // jump table, which the fix changes.
    a.set_label(&mut tick).unwrap();
    a.push(ebx).unwrap();
    a.push(esi).unwrap();
    a.push(edi).unwrap();
    a.push(ebp).unwrap();
    a.mov(ebp, esp).unwrap();
    a.jmp(dword_ptr(0x40_86B5u64)).unwrap();
    let entry = a.assemble((BASE as usize + TEXT) as u64).unwrap();

    let mut text = vec![0u8; 0x7800];
    text[..entry.len()].copy_from_slice(&entry);
    let pieces = code
        .checks
        .iter()
        .chain(code.patches.iter().map(|(old, _)| old));
    for b in pieces {
        text[b.at - TEXT..][..b.bytes.len()].copy_from_slice(b.bytes);
    }
    // What the game's code calls and jumps to: the camera's update, a
    // ret here, the frame's code after the sub, and the functions' end.
    text[0x7A0B - TEXT] = 0xC3;
    text[0x8536 - TEXT] = 0xC3;
    text[0x8714 - TEXT..][..7].copy_from_slice(&[0x89, 0xEC, 0x5D, 0x5F, 0x5E, 0x5B, 0xC3]);

    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let code_rva = b.section(
        ".text",
        &text,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    assert_eq!(code_rva as usize, TEXT);
    let rva = b.next_rva();
    b.section_sized(
        ".bss",
        &[],
        0x6_B000 - rva,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    b.entry(code_rva);
    let mut file = b.build();
    assert!(file.len() <= size);
    file.resize(size, 0);

    let test = format!("td4_intro_camera_{fixes}_{track}_{frames}");
    let mut cpu = Cpu::new(scratch(&test, &[(program, file)]));
    cpu.bus.win32.enabled = true;
    cpu.bus.game_fixes = fixes;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable(program, None));
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    cpu.errorlevel
}

#[test]
fn test_drive_4_s_race_camera_ends_the_intro_where_the_race_view_is() {
    // 972800 - 40 * 3700h is 409600, the race's chase view.
    assert_eq!(td4_intro_camera(true, 0, 69), 100);
    // As the game shipped it, 69 frames (60 a second) take the camera to
    // 1280.
    assert_eq!(td4_intro_camera(false, 0, 69), 0);
}

#[test]
fn test_drive_4_s_race_camera_stays_put_on_the_track_without_an_intro() {
    // Track 12 runs the tick's code for view 11 through its race, and
    // the frame's not at all: the camera stays at 972800 either way.
    assert_eq!(td4_intro_camera(true, 12, 0), 237);
    assert_eq!(td4_intro_camera(false, 12, 0), 237);
}

/// A texture descriptor of Cyberswine's film player, as the search for a
/// free one sees it.
#[derive(Clone, Copy)]
enum Descriptor {
    /// In use (state 2).
    Busy,
    /// Free (state 0).
    Free,
    /// State 5 on no list, with no owner and nothing held: lost.
    Lost,
    /// State 5 and still owned by a texture, which loads it again.
    Owned,
    /// State 5 on the kept list.
    Kept,
    /// State 5 with no owner and on no list, but with its video memory
    /// surface.
    Holding,
    /// The same, but with its system memory surface.
    HoldingSystem,
    /// The same, but with its texture interface.
    HoldingInterface,
}

/// Run the search for a free texture descriptor of Cyberswine's film
/// player, in a program made of the `cyberswine-texture-leak` fix's
/// pieces at their RVAs in a file of the size the fix wants, with
/// `game_fixes` at `fixes`. The cache's ring starts with `ring`, and the
/// rest of its 4096 descriptors are in use. The descriptor the search
/// takes goes to its setup, which ends the program with the
/// descriptor's place in `ring` (from 1) times 16 plus the ring's
/// position, or FFh if its state isn't 0. None if the search never ends,
/// as the game's does when nothing is free.
fn cyberswine_texture_search(fixes: bool, ring: &[Descriptor]) -> Option<u8> {
    use rust_dos::game_fixes::{Kind, by_name};
    let Kind::Win32 {
        program,
        size,
        code,
    } = by_name("cyberswine-texture-leak").unwrap().kind
    else {
        panic!("cyberswine-texture-leak patches a Win32 program");
    };
    const TEXT: u32 = 0x1000;
    // The descriptors' method table and the setup, in the code.
    const METHODS: u32 = 0x2000;
    const SETUP: u32 = 0x2100;
    // The data: the cache (with the ring's address at +400A0h), the
    // ring, its table, the descriptors (the first one the busy one that
    // fills the rest of the table) and the entry's stack pointer.
    const DATA: u32 = 0x5D000;
    const RING: u32 = 0x41000;
    const TABLE: u32 = 0x42000;
    const DESCRIPTORS: u32 = 0x47000;
    const SAVED: u32 = 0x48000;
    let va = |rva: u32| BASE + rva;
    let data_va = |offset: u32| BASE + DATA + offset;

    let mut a = CodeAssembler::new(32).unwrap();
    a.mov(dword_ptr(u64::from(data_va(SAVED))), esp).unwrap();
    a.mov(edi, data_va(0)).unwrap();
    a.xor(edx, edx).unwrap();
    // The search's frame: the setup takes two of its arguments, from
    // above the entry's return address.
    a.sub(esp, 0x40).unwrap();
    a.jmp(u64::from(va(0x5B6BD))).unwrap();
    let entry = a.assemble(u64::from(va(TEXT))).unwrap();

    let mut s = CodeAssembler::new(32).unwrap();
    let mut bad = s.create_label();
    s.cmp(dword_ptr(ecx + 0xC), 0).unwrap();
    s.jne(bad).unwrap();
    s.mov(eax, dword_ptr(ecx + 0x54)).unwrap();
    s.shl(eax, 4).unwrap();
    s.add(eax, dword_ptr(u64::from(data_va(RING + 4)))).unwrap();
    s.mov(esp, dword_ptr(u64::from(data_va(SAVED)))).unwrap();
    s.ret().unwrap();
    s.set_label(&mut bad).unwrap();
    s.mov(eax, 0xFF).unwrap();
    s.mov(esp, dword_ptr(u64::from(data_va(SAVED)))).unwrap();
    s.ret().unwrap();
    let setup = s.assemble(u64::from(va(SETUP))).unwrap();

    let mut text = vec![0u8; 0x5B300];
    let at = |rva: u32| (rva - TEXT) as usize;
    text[..entry.len()].copy_from_slice(&entry);
    text[at(SETUP)..][..setup.len()].copy_from_slice(&setup);
    text[at(METHODS) + 0x18..][..4].copy_from_slice(&va(SETUP).to_le_bytes());
    let pieces = code
        .checks
        .iter()
        .chain(code.patches.iter().map(|(old, _)| old));
    for b in pieces {
        text[b.at - TEXT as usize..][..b.bytes.len()].copy_from_slice(b.bytes);
    }

    let mut data = vec![0u8; SAVED as usize + 0x100];
    let mut put = |offset: u32, value: u32| {
        data[offset as usize..][..4].copy_from_slice(&value.to_le_bytes());
    };
    put(0x400A0, data_va(RING));
    put(RING, data_va(TABLE));
    let busy = std::iter::once(Descriptor::Busy);
    for (id, d) in busy.chain(ring.iter().copied()).enumerate() {
        let at = DESCRIPTORS + id as u32 * 0x60;
        put(at, va(METHODS));
        // State, owner, list, system and video memory surfaces, texture
        // interface.
        let (state, owner, list, system, video, interface) = match d {
            Descriptor::Busy => (2, 0, 0, 0, 0, 0),
            Descriptor::Free => (0, 0, 0, 0, 0, 0),
            Descriptor::Lost => (5, 0, 0, 0, 0, 0),
            Descriptor::Owned => (5, data_va(SAVED + 0x10), 0, 0, 0, 0),
            Descriptor::Kept => (5, 0, data_va(SAVED + 0x20), 0, 0, 0),
            Descriptor::Holding => (5, 0, 0, 0, data_va(SAVED + 0x30), 0),
            Descriptor::HoldingSystem => (5, 0, 0, data_va(SAVED + 0x40), 0, 0),
            Descriptor::HoldingInterface => (5, 0, 0, 0, 0, data_va(SAVED + 0x50)),
        };
        put(at + 0xC, state);
        put(at + 0x20, owner);
        put(at + 0x24, list);
        put(at + 0x44, system);
        put(at + 0x48, video);
        put(at + 0x4C, interface);
        put(at + 0x54, id as u32);
    }
    for i in 0..4096 {
        let id = if i < ring.len() { i as u32 + 1 } else { 0 };
        put(TABLE + i as u32 * 4, data_va(DESCRIPTORS + id * 0x60));
    }

    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let code_rva = b.section(
        ".text",
        &text,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    assert_eq!(code_rva, TEXT);
    assert_eq!(b.next_rva(), DATA);
    b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    b.entry(code_rva);
    let mut file = b.build();
    assert!(file.len() <= size);
    file.resize(size, 0);

    let test = format!("cyberswine_texture_search_{fixes}_{}", ring.len());
    let mut cpu = Cpu::new(scratch(&test, &[(program, file)]));
    cpu.bus.win32.enabled = true;
    cpu.bus.game_fixes = fixes;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable(program, None));
    run_to_exit(&mut cpu, 100).then_some(cpu.errorlevel)
}

#[test]
fn cyberswine_s_player_takes_a_lost_texture_descriptor_again() {
    use Descriptor::*;
    // With nothing free the game's search never ends; the fix takes the
    // lost descriptor, in state 0, and leaves the ring after it.
    assert_eq!(cyberswine_texture_search(true, &[Lost]), Some(0x11));
    assert_eq!(cyberswine_texture_search(false, &[Lost]), None);
    // A descriptor in state 5 that a texture owns, that is kept or that
    // holds a surface or a texture interface isn't lost.
    let ring = [Owned, Kept, Holding, HoldingSystem, HoldingInterface, Lost];
    assert_eq!(cyberswine_texture_search(true, &ring), Some(0x66));
    assert_eq!(cyberswine_texture_search(false, &ring), None);
}

#[test]
fn cyberswine_s_player_takes_the_first_of_a_free_and_a_lost_descriptor() {
    use Descriptor::*;
    assert_eq!(cyberswine_texture_search(true, &[Free, Lost]), Some(0x11));
    assert_eq!(cyberswine_texture_search(false, &[Free, Lost]), Some(0x11));
    assert_eq!(cyberswine_texture_search(true, &[Lost, Free]), Some(0x11));
    assert_eq!(cyberswine_texture_search(false, &[Lost, Free]), Some(0x22));
}

#[test]
fn a_function_the_built_in_windows_lacks_ends_the_program() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetVersion", "VirtualAllocEx"])];
    let (code, text) = run(
        "missing",
        program(BASE, false, imports, &[0], |a, l| {
            a.call(l.import(1))?;
            a.mov(eax, 0x2A)?;
            a.ret()
        }),
    );
    assert_eq!(code, 0xFF);
    assert!(
        text.contains("T.EXE needs KERNEL32.DLL's function VirtualAllocEx"),
        "{}",
        text
    );
}

#[test]
fn a_program_importing_an_unknown_dll_is_refused() {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["ExitProcess"]),
        ("NOSUCH.DLL", &["Function"]),
    ];
    let (code, text) = run(
        "unknown_dll",
        program(BASE, false, imports, &[0], |a, _| a.ret()),
    );
    assert_eq!(code, 1);
    assert!(text.contains("T.EXE needs NOSUCH.DLL"), "{}", text);
}

#[test]
fn an_exception_ends_the_program_with_a_message() {
    let (code, text) = run("exception", program(BASE, false, &[], &[0], |a, _| a.ud2()));
    assert_eq!(code, 0xFF);
    assert!(
        text.contains("T.EXE ended: invalid opcode (exception 06h)"),
        "{}",
        text
    );
}

#[test]
fn a_program_cannot_reach_the_first_megabyte() {
    let (code, text) = run(
        "supervisor",
        program(BASE, false, &[], &[0], |a, _| {
            a.mov(eax, dword_ptr(0x46Cu64))?;
            a.ret()
        }),
    );
    assert_eq!(code, 0xFF);
    assert!(
        text.contains("page fault (exception 0Eh, error 5, address 0000046C)"),
        "{}",
        text
    );
}

/// Writes its command line and the results of GetVersion and
/// GetModuleHandleA(NULL) and ("kernel32") as hex, then returns.
#[test]
fn a_program_finds_its_command_line_version_and_modules() {
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &[
            "GetCommandLineA",
            "GetVersion",
            "GetModuleHandleA",
            "GetStdHandle",
            "WriteFile",
        ],
    )];
    let mut data = b"kernel32\0".to_vec();
    data.resize(0x40, 0);
    let (code, text) = run(
        "queries",
        program(BASE, false, imports, &data, |a, l| {
            let mut strlen = a.create_label();
            let mut done = a.create_label();
            a.call(l.import(0))?;
            a.mov(esi, eax)?;
            a.mov(ecx, esi)?;
            a.set_label(&mut strlen)?;
            a.cmp(byte_ptr(ecx), 0)?;
            a.je(done)?;
            a.inc(ecx)?;
            a.jmp(strlen)?;
            a.set_label(&mut done)?;
            a.sub(ecx, esi)?;
            a.mov(edi, ecx)?;
            a.push(STD_OUTPUT_HANDLE)?;
            a.call(l.import(3))?;
            a.push(0)?;
            a.push(l.at(0x30) as i32)?;
            a.push(edi)?;
            a.push(esi)?;
            a.push(eax)?;
            a.call(l.import(4))?;
            // The checks, a bit each in the exit code.
            a.xor(ebx, ebx)?;
            a.call(l.import(1))?;
            a.cmp(eax, 0xC000_0004u32 as i32)?;
            a.sete(bl)?;
            a.push(0)?;
            a.call(l.import(2))?;
            a.cmp(eax, BASE as i32)?;
            a.sete(al)?;
            a.shl(al, 1)?;
            a.or(bl, al)?;
            a.push(l.at(0) as i32)?;
            a.call(l.import(2))?;
            a.cmp(eax, 0xBFF7_0000u32 as i32)?;
            a.sete(al)?;
            a.shl(al, 2)?;
            a.or(bl, al)?;
            a.mov(eax, ebx)?;
            a.ret()
        }),
    );
    assert_eq!(code, 7);
    assert!(text.ends_with("T.EXE"), "{}", text);
}

/// Static TLS: the program's variable, as its template has it, through
/// fs:[2Ch] and the index the loader wrote.
#[test]
fn a_program_reads_its_static_tls() {
    // The directory at 0, the index at 0x20, the template at 0x30.
    let mut data = vec![0u8; 0x40];
    let at = |offset: u32| BASE + 0x1000 + offset;
    for (i, value) in [at(0x30), at(0x34), at(0x20), 0, 0, 0]
        .into_iter()
        .enumerate()
    {
        data[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    data[0x20..0x24].copy_from_slice(&0xFFFFu32.to_le_bytes());
    data[0x30..0x34].copy_from_slice(&0x2Au32.to_le_bytes());
    let mut b = Builder::exe(BASE);
    let data_rva = b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    assert_eq!(data_rva, 0x1000);
    let mut a = CodeAssembler::new(32).unwrap();
    a.mov(eax, dword_ptr(0x2Cu64).fs()).unwrap();
    a.mov(ecx, dword_ptr((BASE + 0x1020) as u64)).unwrap();
    a.mov(eax, dword_ptr(eax + ecx * 4)).unwrap();
    a.mov(eax, dword_ptr(eax)).unwrap();
    a.ret().unwrap();
    let code_rva = b.next_rva();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.directory(pe::DIR_TLS, data_rva, 24).entry(code_rva);
    let (code, _) = run("tls", b.build());
    assert_eq!(code, 0x2A);
}

/// A wait on the system's time, as Magic & Mayhem's between two lives:
/// GetSystemTimeAsFileTime until 20 ms have gone. The time moves on with
/// emulated time, as GetTickCount's count does, though the host's clock
/// stands still, so the wait ends; one machine skips the passes and the
/// other runs them all, and they come out the same after every batch.
#[test]
fn a_wait_on_the_system_time_moves_with_the_machine_and_is_skipped() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetSystemTimeAsFileTime"])];
    let image = program(BASE, false, imports, &[0; 8], |a, l| {
        let mut wait = a.create_label();
        a.push(l.data)?;
        a.call(l.import(0))?;
        a.mov(ebx, dword_ptr(l.data))?;
        a.set_label(&mut wait)?;
        a.push(l.data)?;
        a.call(l.import(0))?;
        // FILETIME counts 100 ns: 20 ms is 200,000 of them.
        a.mov(eax, dword_ptr(l.data))?;
        a.sub(eax, ebx)?;
        a.cmp(eax, 200_000)?;
        a.jb(wait)?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let start = |name: &str, core: CoreMode, skip: bool| {
        let mut cpu = machine(name, image.clone());
        cpu.core = core;
        cpu.bus.observe.enabled = skip;
        cpu
    };
    rust_dos::hosttime::fix(
        chrono::NaiveDate::from_ymd_opt(2026, 9, 25)
            .unwrap()
            .and_hms_opt(14, 3, 5),
    );
    let mut plain = start("system_time_wait_plain", CoreMode::Normal, false);
    let mut skipping = start("system_time_wait_skipping", CoreMode::Dynamic, true);
    let run = dyndiff::lockstep(&mut plain, &mut skipping, 300, 10_000, |_, _| {});
    if let Err(e) = run {
        panic!("{e}\n  {:?}", skipping.bus.observe.stats);
    }
    assert_eq!(plain.errorlevel, 0x2A, "the wait ended");
    assert_eq!(skipping.errorlevel, 0x2A, "{:?}", skipping.bus.observe.stats);
    let stats = &skipping.bus.observe.stats;
    assert!(stats.proofs >= 10, "a proof for most milliseconds: {stats:?}");
    assert!(stats.skipped > 0, "{stats:?}");
}

/// SetSystemTime sets the system's time also when the machine's clock
/// is already at the time set: the host's clock stands still, the
/// system's time moves 5 ms on from it, and the program sets it back to
/// the host's time. GetSystemTime then reads the time set, to the
/// millisecond.
#[test]
fn set_system_time_to_the_machine_clock_takes_the_system_time_back() {
    // The SYSTEMTIME to set, Friday 2026-09-25 14:03:05.000, two
    // FILETIMEs and the SYSTEMTIME read back.
    let mut data = vec![0u8; 48];
    for (i, value) in [2026u16, 9, 5, 25, 14, 3, 5, 0].into_iter().enumerate() {
        data[2 * i..2 * i + 2].copy_from_slice(&value.to_le_bytes());
    }
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &["GetSystemTimeAsFileTime", "SetSystemTime", "GetSystemTime"],
    )];
    let image = program(BASE, false, imports, &data, |a, l| {
        let mut wait = a.create_label();
        let mut fail = a.create_label();
        a.push(l.data + 16)?;
        a.call(l.import(0))?;
        a.mov(ebx, dword_ptr(l.at(16)))?;
        a.set_label(&mut wait)?;
        a.push(l.data + 24)?;
        a.call(l.import(0))?;
        a.mov(eax, dword_ptr(l.at(24)))?;
        a.sub(eax, ebx)?;
        a.cmp(eax, 50_000)?;
        a.jb(wait)?;
        a.push(l.data)?;
        a.call(l.import(1))?;
        a.push(l.data + 32)?;
        a.call(l.import(2))?;
        // wSecond and wMilliseconds: 5 and 0.
        a.cmp(dword_ptr(l.at(44)), 5)?;
        a.jne(fail)?;
        a.mov(eax, 0x2A)?;
        a.ret()?;
        a.set_label(&mut fail)?;
        a.mov(eax, 1)?;
        a.ret()
    });
    rust_dos::hosttime::fix(
        chrono::NaiveDate::from_ymd_opt(2026, 9, 25)
            .unwrap()
            .and_hms_opt(14, 3, 5),
    );
    let (code, _) = run("set_system_time_back", image);
    assert_eq!(code, 0x2A, "GetSystemTime read the time set");
}

/// A frame limiter that calls GetTickCount or timeGetTime until the time
/// comes: one machine skips the passes and the other runs them all, and
/// they must come out the same after every batch, each of the milliseconds
/// that end the skips included.
#[test]
fn a_wait_on_the_clock_is_skipped_exactly() {
    let imports: &[(&str, &[&str])] =
        &[("KERNEL32.DLL", &["GetTickCount"]), ("WINMM.DLL", &["timeGetTime"])];
    let image = program(BASE, false, imports, &[0], |a, l| {
        for clock in 0..2 {
            let mut wait = a.create_label();
            a.call(l.import(clock))?;
            a.lea(ebx, dword_ptr(eax + 20))?;
            a.set_label(&mut wait)?;
            a.call(l.import(clock))?;
            a.cmp(eax, ebx)?;
            a.jb(wait)?;
        }
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let start = |name: &str, core: CoreMode, skip: bool| {
        let mut cpu = machine(name, image.clone());
        cpu.core = core;
        cpu.bus.observe.enabled = skip;
        cpu
    };
    // The host clock is frozen while the two machines run, so the wait loop
    // reads the same time on both (see `hosttime::fix`). Without it the two
    // machines read the wall clock at different moments and diverge.
    rust_dos::hosttime::fix(
        chrono::NaiveDate::from_ymd_opt(2026, 9, 25)
            .unwrap()
            .and_hms_opt(14, 3, 5),
    );
    let mut plain = start("clock_wait_plain", CoreMode::Normal, false);
    let mut skipping = start("clock_wait_skipping", CoreMode::Dynamic, true);
    // The machines' call counts before each batch, by turns: the program's
    // end takes them away, so they are looked at as it runs.
    let mut calls = Vec::new();
    let run = dyndiff::lockstep(&mut plain, &mut skipping, 300, 10_000, |_, cpu| {
        calls.push(cpu.bus.win32.calls);
    });
    if let Err(e) = run {
        panic!("{e}\n  {:?}", skipping.bus.observe.stats);
    }
    assert_eq!(skipping.errorlevel, 0x2A, "{:?}", skipping.bus.observe.stats);
    let stats = &skipping.bus.observe.stats;
    assert!(stats.proofs >= 30, "a proof for most milliseconds: {stats:?}");
    assert!(stats.skipped > 0, "{stats:?}");
    assert!(calls.iter().any(|&n| n > 0), "the program made calls");
    for (batch, pair) in calls.chunks(2).enumerate() {
        assert_eq!(pair[0], pair[1], "the reads skipped count too, batch {batch}");
    }
}

/// An idle loop that waits for a deadline as Tribal Rage's MFC loop does
/// (#1339): it counts its passes in RAM, reads GetTickCount and compares
/// how long it has waited with its deadline. The compare's flags reach
/// the next pass's call, and change with the time. A count proof follows
/// the time as it follows a count, so the passes it skips run up to the
/// deadline rather than to the clock's next millisecond, and they come
/// out the same as when they all run.
#[test]
fn an_idle_loop_that_waits_for_a_deadline_by_get_tick_count_is_skipped_to_it() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetTickCount"])];
    // The count at 0.
    let image = program(BASE, false, imports, &[0; 8], |a, l| {
        let mut spin = a.create_label();
        a.call(l.import(0))?;
        a.mov(ebx, eax)?;
        a.set_label(&mut spin)?;
        a.inc(dword_ptr(l.data))?;
        a.call(l.import(0))?;
        a.sub(eax, ebx)?;
        a.cmp(eax, 200)?;
        a.jb(spin)?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let start = |name: &str, core: CoreMode, skip: bool| {
        let mut cpu = machine(name, image.clone());
        cpu.core = core;
        cpu.bus.observe.enabled = skip;
        cpu
    };
    rust_dos::hosttime::fix(
        chrono::NaiveDate::from_ymd_opt(2026, 9, 25)
            .unwrap()
            .and_hms_opt(14, 3, 5),
    );
    let mut plain = start("deadline_plain", CoreMode::Normal, false);
    let mut skipping = start("deadline_skipping", CoreMode::Dynamic, true);
    let run = dyndiff::lockstep(&mut plain, &mut skipping, 60, 1_000_000, |_, _| {});
    if let Err(e) = run {
        panic!("{e}\n  {:?}", skipping.bus.observe.stats);
    }
    assert_eq!(plain.errorlevel, 0x2A, "the wait ended");
    let stats = &skipping.bus.observe.stats;
    assert_eq!(skipping.errorlevel, 0x2A, "{stats:?}");
    // A proof that held only to the clock's next millisecond would skip
    // less than a millisecond's instructions.
    let ms = skipping.bus.clock.cycles_per_ms() as u64;
    assert!(stats.proofs >= 1 && stats.skipped > 100 * ms, "{stats:?}");
    assert!(stats.skipped / stats.proofs > 4 * ms, "{stats:?}");
}

/// Run a loop that waits 200 ms by GetTickCount and in every pass calls
/// the functions of `pass` with the object `create` made (and a timeout
/// of 0 where it says so), on a machine that skips passes and one that
/// runs them all, in lockstep. What the skipping one skipped, and its
/// instructions a millisecond.
fn object_loop(
    test: &str,
    create: (&str, &[i32]),
    pass: &[(&str, bool)],
) -> (rust_dos::idle::IdleStats, u64) {
    let names: Vec<&str> = ["GetTickCount", create.0]
        .into_iter()
        .chain(pass.iter().map(|&(name, _)| name))
        .collect();
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &names)];
    let image = program(BASE, false, imports, &[0; 8], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut spin = a.create_label();
        for &arg in create.1.iter().rev() {
            a.push(arg)?;
        }
        a.call(f(create.0))?;
        a.mov(esi, eax)?;
        a.call(f("GetTickCount"))?;
        a.mov(ebx, eax)?;
        a.set_label(&mut spin)?;
        for &(name, timeout) in pass {
            if timeout {
                a.push(0)?;
            }
            a.push(esi)?;
            a.call(f(name))?;
        }
        a.call(f("GetTickCount"))?;
        a.sub(eax, ebx)?;
        a.cmp(eax, 200)?;
        a.jb(spin)?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let start = |name: &str, core: CoreMode, skip: bool| {
        let mut cpu = machine(name, image.clone());
        cpu.core = core;
        cpu.bus.observe.enabled = skip;
        cpu
    };
    rust_dos::hosttime::fix(
        chrono::NaiveDate::from_ymd_opt(2026, 9, 25)
            .unwrap()
            .and_hms_opt(14, 3, 5),
    );
    let mut plain = start(&format!("{test}_plain"), CoreMode::Normal, false);
    let mut skipping = start(&format!("{test}_skipping"), CoreMode::Dynamic, true);
    let run = dyndiff::lockstep(&mut plain, &mut skipping, 60, 1_000_000, |_, _| {});
    if let Err(e) = run {
        panic!("{e}\n  {:?}", skipping.bus.observe.stats);
    }
    assert_eq!(plain.errorlevel, 0x2A, "the wait ended");
    assert_eq!(
        skipping.errorlevel, 0x2A,
        "{:?}",
        skipping.bus.observe.stats
    );
    let ms = skipping.bus.clock.cycles_per_ms() as u64;
    (skipping.bus.observe.stats, ms)
}

/// Zanzarah's wait for its next frame (#1240): it takes a free mutex with
/// WaitForSingleObject(mutex, 0) and releases it in every pass, and reads
/// the clock. Every pass leaves the mutex free, as the one before found
/// it, so the passes are skipped, and come out the same as when they all
/// run.
#[test]
fn a_loop_that_takes_and_releases_a_free_mutex_is_skipped() {
    let (stats, ms) = object_loop(
        "mutex_pass",
        ("CreateMutexA", &[0, 0, 0]),
        &[("WaitForSingleObject", true), ("ReleaseMutex", false)],
    );
    assert!(stats.proofs >= 1 && stats.skipped > 100 * ms, "{stats:?}");
}

/// The same with an auto-reset event that is signaled: the wait takes the
/// signal and SetEvent gives it back in every pass.
#[test]
fn a_loop_that_takes_and_sets_an_event_is_skipped() {
    let (stats, ms) = object_loop(
        "event_pass",
        ("CreateEventA", &[0, 0, 1, 0]),
        &[("WaitForSingleObject", true), ("SetEvent", false)],
    );
    assert!(stats.proofs >= 1 && stats.skipped > 100 * ms, "{stats:?}");
}

/// A loop that takes the mutex in every pass and never releases it owns
/// it once more after each pass: no pass leaves the machine as the one
/// before found it, and none is skipped.
#[test]
fn a_loop_that_takes_a_mutex_without_releasing_it_is_not_skipped() {
    let (stats, _) = object_loop(
        "mutex_held",
        ("CreateMutexA", &[0, 0, 0]),
        &[("WaitForSingleObject", true)],
    );
    assert_eq!(stats.skipped, 0, "{stats:?}");
    assert!(
        stats.failed_by.iter().any(|&(why, n)| why == "object" && n > 0),
        "{stats:?}"
    );
}

/// Bink's timer, as Zanzarah's frame wait reads it (#2252): a loop that
/// waits 200 ms by QueryPerformanceCounter, which it reads into the stack,
/// subtracts the start count from in 64 bits (SUB, SBB), multiplies the
/// difference by 1000 (MUL of each half), divides it by the counter's
/// rate (DIV) and takes the absolute value of the milliseconds (CDQ, XOR,
/// SUB). It reads GetTickCount too, as Bink's timer reads timeGetTime,
/// whose reads arm the loop. The count moves on in every pass. A count
/// proof follows it through that arithmetic, so the passes are skipped up
/// to the next timer event, and come out the same as when they all run.
#[test]
fn a_loop_that_waits_by_the_performance_counter_through_a_division_is_skipped() {
    let imports: &[(&str, &[&str])] =
        &[("KERNEL32.DLL", &["QueryPerformanceCounter", "GetTickCount"])];
    let image = program(BASE, false, imports, &[0; 8], |a, l| {
        let mut spin = a.create_label();
        // The start count at [esp], the count now at [esp+8].
        a.sub(esp, 16)?;
        a.mov(eax, esp)?;
        a.push(eax)?;
        a.call(l.import(0))?;
        a.mov(edi, 1000)?;
        a.set_label(&mut spin)?;
        a.lea(eax, ptr(esp + 8))?;
        a.push(eax)?;
        a.call(l.import(0))?;
        a.call(l.import(1))?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(edx, dword_ptr(esp + 12))?;
        a.sub(eax, dword_ptr(esp))?;
        a.sbb(edx, dword_ptr(esp + 4))?;
        // EDX:EAX times 1000.
        a.mov(ecx, eax)?;
        a.mov(eax, edx)?;
        a.mul(edi)?;
        a.mov(esi, eax)?;
        a.mov(eax, ecx)?;
        a.mul(edi)?;
        a.add(edx, esi)?;
        a.mov(ecx, 1_193_182)?;
        a.div(ecx)?;
        a.cdq()?;
        a.xor(eax, edx)?;
        a.sub(eax, edx)?;
        a.cmp(eax, 200)?;
        a.jb(spin)?;
        a.add(esp, 16)?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let start = |name: &str, core: CoreMode, skip: bool| {
        let mut cpu = machine(name, image.clone());
        cpu.core = core;
        cpu.bus.observe.enabled = skip;
        cpu
    };
    rust_dos::hosttime::fix(
        chrono::NaiveDate::from_ymd_opt(2026, 9, 25)
            .unwrap()
            .and_hms_opt(14, 3, 5),
    );
    let mut plain = start("performance_plain", CoreMode::Normal, false);
    let mut skipping = start("performance_skipping", CoreMode::Dynamic, true);
    let run = dyndiff::lockstep(&mut plain, &mut skipping, 60, 1_000_000, |_, _| {});
    if let Err(e) = run {
        panic!("{e}\n  {:?}", skipping.bus.observe.stats);
    }
    assert_eq!(plain.errorlevel, 0x2A, "the wait ended");
    let stats = &skipping.bus.observe.stats;
    assert_eq!(skipping.errorlevel, 0x2A, "{stats:?}");
    let ms = skipping.bus.clock.cycles_per_ms() as u64;
    assert!(stats.proofs >= 1 && stats.skipped > 100 * ms, "{stats:?}");
}

/// Tribal Rage's MFC idle loop (#1729): it counts its passes in RAM, hands
/// the count to OnIdle, which compares it with 0 and 1, and waits for a
/// deadline by GetTickCount. A proof skips up to the next timer event,
/// hundreds of passes at the speed below, and the passes skipped must come
/// out as when they all run. The model of the counts finds how many run
/// the same without running each of them: they move the count by one and
/// read the clock as the one before did until its next millisecond.
#[test]
fn an_idle_loop_that_counts_its_passes_is_proven_without_modelling_each() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetTickCount"])];
    // The count at 0.
    let image = program(BASE, false, imports, &[0; 8], |a, l| {
        let mut spin = a.create_label();
        let mut idle = a.create_label();
        a.call(l.import(0))?;
        a.mov(ebx, eax)?;
        a.set_label(&mut spin)?;
        a.mov(ecx, dword_ptr(l.data))?;
        a.inc(dword_ptr(l.data))?;
        // OnIdle(count): more idle work for counts 0 and 1.
        a.test(ecx, ecx)?;
        a.jle(idle)?;
        a.cmp(ecx, 1)?;
        a.je(idle)?;
        a.set_label(&mut idle)?;
        // OnIdle returns with ECX as it left it, not the count.
        a.mov(ecx, 0)?;
        a.call(l.import(0))?;
        a.sub(eax, ebx)?;
        a.cmp(eax, 200)?;
        a.jb(spin)?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let start = |name: &str, core: CoreMode, skip: bool| {
        let mut cpu = machine(name, image.clone());
        cpu.core = core;
        cpu.bus.observe.enabled = skip;
        cpu.bus.set_cycles_per_ms(100_000);
        cpu
    };
    rust_dos::hosttime::fix(
        chrono::NaiveDate::from_ymd_opt(2026, 9, 25)
            .unwrap()
            .and_hms_opt(14, 3, 5),
    );
    let mut plain = start("idle_count_plain", CoreMode::Normal, false);
    let mut skipping = start("idle_count_skipping", CoreMode::Dynamic, true);
    let run = dyndiff::lockstep(&mut plain, &mut skipping, 400, 100_000, |_, _| {});
    if let Err(e) = run {
        panic!("{e}\n  {:?}", skipping.bus.observe.stats);
    }
    assert_eq!(plain.errorlevel, 0x2A, "the wait ended");
    let stats = &skipping.bus.observe.stats;
    assert_eq!(skipping.errorlevel, 0x2A, "{stats:?}");
    assert!(stats.proofs >= 10 && stats.skipped > 100 * 100_000, "{stats:?}");
    // A few passes of the model for each proof, where running each pass
    // skipped would take hundreds.
    assert!(stats.modelled < 20 * stats.proofs, "{stats:?}");
}

/// Run `image` on a machine that skips passes (on the recompiler) and one
/// that runs them all (on the interpreter), in lockstep: they must come
/// out the same after every batch, and the program must end with 2Ah.
/// What the skipping one skipped, which ran with paging on.
fn idle_lockstep(test: &str, image: Vec<u8>) -> rust_dos::idle::IdleStats {
    let start = |name: &str, core: CoreMode, skip: bool| {
        let mut cpu = machine(name, image.clone());
        cpu.core = core;
        cpu.bus.observe.enabled = skip;
        cpu
    };
    rust_dos::hosttime::fix(
        chrono::NaiveDate::from_ymd_opt(2026, 9, 25)
            .unwrap()
            .and_hms_opt(14, 3, 5),
    );
    let mut plain = start(&format!("{test}_plain"), CoreMode::Normal, false);
    let mut skipping = start(&format!("{test}_skipping"), CoreMode::Dynamic, true);
    let mut paged = false;
    let run = dyndiff::lockstep(&mut plain, &mut skipping, 300, 10_000, |_, cpu| {
        paged |= cpu.cr0 & rust_dos::cpu::CR0_PG != 0;
    });
    if let Err(e) = run {
        panic!("{e}\n  {:?}", skipping.bus.observe.stats);
    }
    assert!(paged, "the program ran with paging on");
    assert_eq!(plain.errorlevel, 0x2A, "the wait ended");
    assert_eq!(
        skipping.errorlevel, 0x2A,
        "{:?}",
        skipping.bus.observe.stats
    );
    skipping.bus.observe.stats
}

/// A thread that waits for a flag in a Sleep(0) loop while the main
/// thread sleeps, as MDK2's worker thread waits while the main thread
/// waits for the retrace (#1007): with no other thread ready, Sleep(0)
/// returns at once and changes nothing, so the loop's passes are skipped
/// to the end of the main thread's Sleep, and come out the same as when
/// they all run.
#[test]
fn a_sleep_zero_loop_with_nothing_else_ready_is_skipped() {
    let names: &[&str] = &["CreateThread", "Sleep", "WaitForSingleObject"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The flag at 0.
    let image = program(BASE, false, imports, &[0; 8], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut over = a.create_label();
        let mut spin = a.create_label();
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(over)?;
        // The thread: Sleep(0) until the flag is set.
        a.set_label(&mut spin)?;
        a.push(0)?;
        a.call(f("Sleep"))?;
        a.cmp(dword_ptr(l.data), 0)?;
        a.je(spin)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.mov(esi, eax)?;
        a.push(30)?;
        a.call(f("Sleep"))?;
        a.mov(dword_ptr(l.data), 1)?;
        a.push(-1)?;
        a.push(esi)?;
        a.call(f("WaitForSingleObject"))?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let stats = idle_lockstep("sleep_zero_wait", image);
    assert!(stats.proofs > 0, "{stats:?}");
    assert!(stats.skipped > 100_000, "{stats:?}");
}

/// The same wait with a count of its passes in memory, as
/// `while (!flag) { Sleep(0); n++; }` keeps: the passes differ in the
/// count alone, and are skipped with it moved on as they would have.
#[test]
fn a_sleep_zero_loop_that_counts_while_it_waits_is_skipped() {
    let names: &[&str] = &["CreateThread", "Sleep", "WaitForSingleObject"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The flag at 0, the count at 4.
    let image = program(BASE, false, imports, &[0; 8], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut over = a.create_label();
        let mut spin = a.create_label();
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(over)?;
        // The thread: Sleep(0) and count until the flag is set.
        a.set_label(&mut spin)?;
        a.push(0)?;
        a.call(f("Sleep"))?;
        a.inc(dword_ptr(l.at(4)))?;
        a.cmp(dword_ptr(l.data), 0)?;
        a.je(spin)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.mov(esi, eax)?;
        a.push(30)?;
        a.call(f("Sleep"))?;
        a.mov(dword_ptr(l.data), 1)?;
        a.push(-1)?;
        a.push(esi)?;
        a.call(f("WaitForSingleObject"))?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let stats = idle_lockstep("sleep_zero_count_wait", image);
    assert!(stats.skipped > 100_000, "{stats:?}");
}

/// A wait for a timer's WM_TIMER in a loop of PeekMessageA, as Wizardry
/// Gold waits between the steps of its animations (#1692), then the same
/// with a GetTickCount in each pass, as its loop over its mouse hot spots
/// does. A PeekMessageA that finds nothing changes nothing up to the
/// timer, so the passes are skipped to it in both loops, and come out the
/// same as when they all run.
#[test]
fn a_peek_message_loop_that_waits_for_a_timer_is_skipped() {
    let names: &[&str] = &["SetTimer", "PeekMessageA"];
    let imports: &[(&str, &[&str])] =
        &[("USER32.DLL", names), ("KERNEL32.DLL", &["GetTickCount"])];
    // The MSG at 0.
    let image = program(BASE, false, imports, &[0; 32], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.push(0)?;
        a.push(50)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("SetTimer"))?;
        for clock in [false, true] {
            let mut spin = a.create_label();
            a.set_label(&mut spin)?;
            if clock {
                a.call(l.import(names.len()))?;
            }
            a.push(1)?;
            a.push(0)?;
            a.push(0)?;
            a.push(0)?;
            a.push(l.data)?;
            a.call(f("PeekMessageA"))?;
            a.test(eax, eax)?;
            a.jz(spin)?;
            // WM_TIMER.
            a.cmp(dword_ptr(l.at(4)), 0x113)?;
            a.jne(spin)?;
        }
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let (stats, ms) = peek_lockstep("peek_timer", image);
    // The two waits come to 100 ms; the passes run to prove the loops
    // are a small part of them.
    assert!(stats.skipped > 80 * ms, "{stats:?}");
}

/// A loop that draws a frame between its PeekMessageAs (PM_NOREMOVE)
/// until the timer's WM_TIMER comes, as a game's main loop does: its
/// passes peek close enough together to arm the place, but each writes
/// another frame number over the frame, so they aren't all the same.
/// Whatever the proofs make of them, the program draws as many frames,
/// and leaves its memory and registers, as when every pass runs.
#[test]
fn a_peek_message_loop_that_draws_between_peeks_runs_as_it_would() {
    let names: &[&str] = &["SetTimer", "PeekMessageA"];
    let imports: &[(&str, &[&str])] = &[("USER32.DLL", names)];
    // The MSG at 0, the frame of 64 dwords at 32, the frames drawn after.
    let image = program(BASE, false, imports, &[0; 0x200], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.push(0)?;
        a.push(50)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("SetTimer"))?;
        a.xor(ebx, ebx)?;
        let mut spin = a.create_label();
        a.set_label(&mut spin)?;
        a.inc(ebx)?;
        a.mov(eax, ebx)?;
        a.mov(edi, l.data + 32)?;
        a.mov(ecx, 64)?;
        a.rep().stosd()?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(l.data)?;
        a.call(f("PeekMessageA"))?;
        a.test(eax, eax)?;
        a.jz(spin)?;
        // WM_TIMER.
        a.cmp(dword_ptr(l.at(4)), 0x113)?;
        a.jne(spin)?;
        a.mov(dword_ptr(l.at(0x120)), ebx)?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let (stats, _) = peek_lockstep("peek_draw", image);
    assert!(stats.arms > 0, "the peeks armed the loop: {stats:?}");
}

/// A PeekMessageA loop that takes five of a 20 ms timer's WM_TIMERs: each
/// wait is skipped up to the timer, and the peek after the skip finds the
/// message. The place isn't proven again right there, where the proof
/// would end at that peek, but once the loop has peeked its way back to
/// waiting; a proof that a message ends hasn't failed.
#[test]
fn a_peek_message_loop_is_not_proven_again_where_its_timer_comes() {
    let names: &[&str] = &["SetTimer", "PeekMessageA"];
    let imports: &[(&str, &[&str])] = &[("USER32.DLL", names)];
    // The MSG at 0.
    let image = program(BASE, false, imports, &[0; 32], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.push(0)?;
        a.push(20)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("SetTimer"))?;
        a.mov(esi, 5)?;
        let mut spin = a.create_label();
        a.set_label(&mut spin)?;
        // PM_REMOVE.
        a.push(1)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(l.data)?;
        a.call(f("PeekMessageA"))?;
        a.test(eax, eax)?;
        a.jz(spin)?;
        // WM_TIMER.
        a.cmp(dword_ptr(l.at(4)), 0x113)?;
        a.jne(spin)?;
        a.dec(esi)?;
        a.jnz(spin)?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let (stats, ms) = peek_lockstep("peek_timers", image);
    assert!(stats.skipped > 80 * ms, "{stats:?}");
    // Armed again where the timer comes, every wait would fail a proof
    // at its first peek. A proof that is running when the timer comes
    // (the last one is due a few instructions after the event before it)
    // ends at the peek that finds its message, as at a timer event.
    assert_eq!(stats.failures, 0, "{stats:?}");
}

/// Shadow of the Horned Rat's wait on its screens (#1284), as the game
/// makes it in USER32: SwapMouseButton(FALSE) twice, GetCursorPos,
/// GetWindowRect of the desktop, PtInRect of the cursor in that
/// rectangle and GetAsyncKeyState(VK_RETURN) in every pass, for 200 ms
/// by GetTickCount. None changes anything but the POINT and the RECT
/// written, so the passes are skipped, and come out the same as when
/// they all run. The program ends with 0x2A only if the cursor was in
/// the rectangle.
#[test]
fn a_win32_loop_that_asks_where_the_cursor_is_on_a_window_is_skipped() {
    let names: &[&str] = &[
        "GetDesktopWindow",
        "SwapMouseButton",
        "GetCursorPos",
        "GetWindowRect",
        "PtInRect",
        "GetAsyncKeyState",
    ];
    let imports: &[(&str, &[&str])] = &[("USER32.DLL", names), ("KERNEL32.DLL", &["GetTickCount"])];
    // The POINT at 0, the RECT at 16, PtInRect's answer at 32.
    let image = program(BASE, false, imports, &[0; 48], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let tick = l.import(names.len());
        let mut spin = a.create_label();
        let mut outside = a.create_label();
        a.call(f("GetDesktopWindow"))?;
        a.mov(esi, eax)?;
        a.call(tick)?;
        a.mov(ebx, eax)?;
        a.set_label(&mut spin)?;
        for _ in 0..2 {
            a.push(0)?;
            a.call(f("SwapMouseButton"))?;
        }
        a.push(l.data)?;
        a.call(f("GetCursorPos"))?;
        a.push(l.data + 16)?;
        a.push(esi)?;
        a.call(f("GetWindowRect"))?;
        // The POINT by value: y, then x, then the RECT.
        a.push(dword_ptr(l.at(4)))?;
        a.push(dword_ptr(l.at(0)))?;
        a.push(l.data + 16)?;
        a.call(f("PtInRect"))?;
        a.mov(dword_ptr(l.at(32)), eax)?;
        // VK_RETURN.
        a.push(0x0D)?;
        a.call(f("GetAsyncKeyState"))?;
        a.call(tick)?;
        a.sub(eax, ebx)?;
        a.cmp(eax, 200)?;
        a.jb(spin)?;
        a.cmp(dword_ptr(l.at(32)), 1)?;
        a.jne(outside)?;
        a.mov(eax, 0x2A)?;
        a.ret()?;
        a.set_label(&mut outside)?;
        a.mov(eax, 1)?;
        a.ret()
    });
    let (stats, ms) = peek_lockstep("cursor_on_window", image);
    assert!(stats.skipped > 100 * ms, "{stats:?}");
}

/// Run `image` on a machine that skips idle loops and one that doesn't,
/// in lockstep, up to its exit with 0x2A: the skips found and the
/// instructions in a millisecond.
fn peek_lockstep(test: &str, image: Vec<u8>) -> (rust_dos::idle::IdleStats, u64) {
    let start = |name: &str, core: CoreMode, skip: bool| {
        let mut cpu = machine(name, image.clone());
        cpu.core = core;
        cpu.bus.observe.enabled = skip;
        cpu
    };
    // Both machines start their clocks at the same host time, which a
    // second passing between them would otherwise make differ.
    rust_dos::hosttime::fix(
        chrono::NaiveDate::from_ymd_opt(2026, 9, 25)
            .unwrap()
            .and_hms_opt(14, 3, 5),
    );
    let mut plain = start(&format!("{test}_plain"), CoreMode::Normal, false);
    let mut skipping = start(&format!("{test}_skipping"), CoreMode::Dynamic, true);
    let run = dyndiff::lockstep(&mut plain, &mut skipping, 60, 1_000_000, |_, _| {});
    if let Err(e) = run {
        panic!("{e}\n  {:?}", skipping.bus.observe.stats);
    }
    assert_eq!(plain.errorlevel, 0x2A, "the waits ended");
    let stats = skipping.bus.observe.stats;
    assert_eq!(skipping.errorlevel, 0x2A, "{stats:?}");
    (stats, skipping.bus.clock.cycles_per_ms() as u64)
}

/// A Sleep(0) loop that leaves after 50 ms by GetTickCount, alone in its
/// process: skipped or run, it reads the clock 50 ms on when it leaves,
/// neither sooner nor later.
#[test]
fn a_sleep_zero_loop_with_a_timeout_leaves_on_time() {
    let names: &[&str] = &["GetTickCount", "Sleep"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let image = program(BASE, false, imports, &[0; 8], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut spin = a.create_label();
        let mut late = a.create_label();
        a.call(f("GetTickCount"))?;
        a.mov(ebx, eax)?;
        a.set_label(&mut spin)?;
        a.push(0)?;
        a.call(f("Sleep"))?;
        a.call(f("GetTickCount"))?;
        a.sub(eax, ebx)?;
        a.cmp(eax, 50)?;
        a.jb(spin)?;
        a.jne(late)?;
        a.mov(eax, 0x2A)?;
        a.ret()?;
        a.set_label(&mut late)?;
        a.ret()
    });
    let stats = idle_lockstep("sleep_zero_timeout", image);
    assert!(stats.skipped > 0, "{stats:?}");
}

/// Sleep(0) loops that count their passes, in memory and in a register,
/// and leave after 100000: every pass counts, skipped or run.
#[test]
fn a_sleep_zero_loop_that_counts_runs_all_its_passes() {
    let names: &[&str] = &["Sleep", "SleepEx"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The count at 0.
    let image = program(BASE, false, imports, &[0; 8], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut memory = a.create_label();
        let mut register = a.create_label();
        let mut wrong = a.create_label();
        a.set_label(&mut memory)?;
        a.push(0)?;
        a.call(f("Sleep"))?;
        a.inc(dword_ptr(l.data))?;
        a.cmp(dword_ptr(l.data), 100_000)?;
        a.jb(memory)?;
        // Alertable: no APC is queued, so it returns 0.
        a.mov(edi, 100_000)?;
        a.set_label(&mut register)?;
        a.push(1)?;
        a.push(0)?;
        a.call(f("SleepEx"))?;
        a.test(eax, eax)?;
        a.jnz(wrong)?;
        a.dec(edi)?;
        a.jnz(register)?;
        a.cmp(dword_ptr(l.data), 100_000)?;
        a.jne(wrong)?;
        a.mov(eax, 0x2A)?;
        a.ret()?;
        a.set_label(&mut wrong)?;
        a.mov(eax, 1)?;
        a.ret()
    });
    let stats = idle_lockstep("sleep_zero_count", image);
    // The memory loop's flags at the head come from comparing its count,
    // so no two passes leave the same there: the passes skipped leave
    // those of the last.
    assert!(stats.skipped > 0, "{stats:?}");
    assert_eq!(failed_by(&stats, "count passes"), 0, "{stats:?}");
    assert!(stats.starts < 1000, "{stats:?}");
}

/// A thread of normal priority waits in a Sleep(0) loop for a flag that a
/// thread of the lowest priority sets: Sleep(0) doesn't give way to that
/// one, which gets the processor at the end of the waiting one's turn,
/// skipped or run.
#[test]
fn a_sleep_zero_loop_waits_for_a_thread_of_a_lower_priority() {
    let names: &[&str] = &[
        "CreateThread",
        "SetThreadPriority",
        "ResumeThread",
        "Sleep",
        "WaitForSingleObject",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The flag at 0.
    let image = program(BASE, false, imports, &[0; 8], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut over = a.create_label();
        let mut count = a.create_label();
        let mut spin = a.create_label();
        a.push(0)?;
        a.push(4)?; // CREATE_SUSPENDED
        a.push(0)?;
        a.call(over)?;
        // The thread: count a while, then set the flag.
        a.mov(ecx, 1000)?;
        a.set_label(&mut count)?;
        a.loop_(count)?;
        a.mov(dword_ptr(l.data), 1)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.mov(esi, eax)?;
        a.push(-2)?; // THREAD_PRIORITY_LOWEST
        a.push(esi)?;
        a.call(f("SetThreadPriority"))?;
        a.push(esi)?;
        a.call(f("ResumeThread"))?;
        a.set_label(&mut spin)?;
        a.push(0)?;
        a.call(f("Sleep"))?;
        a.cmp(dword_ptr(l.data), 0)?;
        a.je(spin)?;
        a.push(-1)?;
        a.push(esi)?;
        a.call(f("WaitForSingleObject"))?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let stats = idle_lockstep("sleep_zero_lower", image);
    assert!(stats.skipped > 0, "{stats:?}");
}

/// A program whose one thread waits in a Sleep(0) loop for a flag that
/// its multimedia timer's function sets 20 ms on: the loop leaves when
/// the timer comes, skipped or run. The timer's thread keeps the process
/// alive, so it ends with ExitProcess.
#[test]
fn a_sleep_zero_loop_waits_for_a_multimedia_timer() {
    let k32: &[&str] = &["GetTickCount", "Sleep", "ExitProcess"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", k32), ("WINMM.DLL", &["timeSetEvent"])];
    // The flag at 0.
    let image = program(BASE, false, imports, &[0; 8], |a, l| {
        let f = |name: &str| l.import(k32.iter().position(|n| *n == name).unwrap());
        let mut over = a.create_label();
        let mut spin = a.create_label();
        let mut wrong = a.create_label();
        let mut exit = a.create_label();
        a.call(f("GetTickCount"))?;
        a.mov(ebx, eax)?;
        a.push(0)?; // TIME_ONESHOT
        a.push(0)?;
        a.call(over)?;
        // The timer's function.
        a.mov(dword_ptr(l.data), 1)?;
        a.ret_1(20)?;
        a.set_label(&mut over)?;
        a.push(1)?;
        a.push(20)?;
        a.call(l.import(k32.len()))?;
        a.test(eax, eax)?;
        a.jz(wrong)?;
        a.set_label(&mut spin)?;
        a.push(0)?;
        a.call(f("Sleep"))?;
        a.cmp(dword_ptr(l.data), 0)?;
        a.je(spin)?;
        // The timer came 20 ms on, to the millisecond.
        a.call(f("GetTickCount"))?;
        a.sub(eax, ebx)?;
        a.sub(eax, 20)?;
        a.cmp(eax, 1)?;
        a.ja(wrong)?;
        a.mov(eax, 0x2A)?;
        a.jmp(exit)?;
        a.set_label(&mut wrong)?;
        a.mov(eax, 1)?;
        a.set_label(&mut exit)?;
        a.push(eax)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let stats = idle_lockstep("sleep_zero_timer", image);
    assert!(stats.skipped > 0, "{stats:?}");
}

/// A program whose main thread spins for `ms` milliseconds by
/// GetTickCount, once for each of `peeks`, with a PeekMessageA of those
/// flags in each pass when there are some. Meanwhile a second thread of
/// the same priority runs a short loop and calls Sleep(0), again and
/// again, and counts how long each Sleep(0) took by
/// QueryPerformanceCounter, in half milliseconds up to 63. For each spin
/// it prints a line: the spin's number, the second thread's passes, the
/// main thread's, and each length that came with its count.
fn turns_program(peeks: &[Option<u32>], ms: i32) -> Vec<u8> {
    let k32: &[&str] = &[
        "GetTickCount",
        "CreateThread",
        "Sleep",
        "WaitForSingleObject",
        "CloseHandle",
        "GetStdHandle",
        "WriteFile",
        "ExitProcess",
        "QueryPerformanceCounter",
        "QueryPerformanceFrequency",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", k32), ("USER32.DLL", &["PeekMessageA"])];
    // The stop flag at 0, the second thread's passes at 4, the main
    // thread's at 8, the spin's start at 0xC, the MSG at 0x10, the digits
    // up to 0x40, the count written at 0x40, the output's handle at 0x44,
    // the second thread's start at 0x48 and its id at 0x4C (which Windows
    // 98's CreateThread fails without), the line's end at 0x50, the
    // counter before and after a Sleep at 0x60 and 0x68, its counts in
    // half a millisecond at 0x70 and in a second at 0x78, the counts of
    // the lengths from 0x100.
    let mut data = vec![0; 0x200];
    data[0x50..0x52].copy_from_slice(b"\r\n");
    program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(k32.iter().position(|n| *n == name).unwrap());
        let mut over = a.create_label();
        let mut print = a.create_label();
        let mut pass = a.create_label();
        let mut work = a.create_label();
        a.call(over)?;
        // The second thread: a short loop and Sleep(0), until stopped.
        a.set_label(&mut pass)?;
        a.mov(ecx, 100)?;
        a.set_label(&mut work)?;
        a.dec(ecx)?;
        a.jnz(work)?;
        a.push(l.at(0x60) as i32)?;
        a.call(f("QueryPerformanceCounter"))?;
        a.push(0)?;
        a.call(f("Sleep"))?;
        a.push(l.at(0x68) as i32)?;
        a.call(f("QueryPerformanceCounter"))?;
        a.mov(eax, dword_ptr(l.at(0x68)))?;
        a.sub(eax, dword_ptr(l.at(0x60)))?;
        a.xor(edx, edx)?;
        a.div(dword_ptr(l.at(0x70)))?;
        let mut small = a.create_label();
        a.cmp(eax, 63)?;
        a.jbe(small)?;
        a.mov(eax, 63)?;
        a.set_label(&mut small)?;
        a.inc(dword_ptr(eax * 4 + l.at(0x100)))?;
        a.inc(dword_ptr(l.at(4)))?;
        a.cmp(dword_ptr(l.data), 0)?;
        a.je(pass)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        // Print eax in decimal and a space.
        a.set_label(&mut print)?;
        a.mov(edi, l.at(0x3F) as i32)?;
        a.mov(byte_ptr(edi), b' ' as i32)?;
        a.mov(ecx, 10)?;
        let mut digit = a.create_label();
        a.set_label(&mut digit)?;
        a.dec(edi)?;
        a.xor(edx, edx)?;
        a.div(ecx)?;
        a.add(dl, b'0' as i32)?;
        a.mov(byte_ptr(edi), dl)?;
        a.test(eax, eax)?;
        a.jnz(digit)?;
        a.mov(edx, l.at(0x40) as i32)?;
        a.sub(edx, edi)?;
        a.push(0)?;
        a.push(l.at(0x40) as i32)?;
        a.push(edx)?;
        a.push(edi)?;
        a.push(dword_ptr(l.at(0x44)))?;
        a.call(f("WriteFile"))?;
        a.ret()?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(0x48)), eax)?;
        a.push(STD_OUTPUT_HANDLE)?;
        a.call(f("GetStdHandle"))?;
        a.mov(dword_ptr(l.at(0x44)), eax)?;
        a.push(l.at(0x78) as i32)?;
        a.call(f("QueryPerformanceFrequency"))?;
        a.mov(eax, dword_ptr(l.at(0x78)))?;
        a.xor(edx, edx)?;
        a.mov(ecx, 2000)?;
        a.div(ecx)?;
        a.mov(dword_ptr(l.at(0x70)), eax)?;
        for (n, peek) in peeks.iter().enumerate() {
            a.mov(dword_ptr(l.data), 0)?;
            a.mov(dword_ptr(l.at(4)), 0)?;
            a.mov(dword_ptr(l.at(8)), 0)?;
            a.push(l.at(0x4C) as i32)?;
            a.push(0)?;
            a.push(0)?;
            a.push(dword_ptr(l.at(0x48)))?;
            a.push(0)?;
            a.push(0)?;
            a.call(f("CreateThread"))?;
            a.mov(esi, eax)?;
            a.call(f("GetTickCount"))?;
            a.mov(dword_ptr(l.at(0xC)), eax)?;
            let mut spin = a.create_label();
            a.set_label(&mut spin)?;
            if let Some(flags) = *peek {
                a.push(flags as i32)?;
                a.push(0)?;
                a.push(0)?;
                a.push(0)?;
                a.push(l.at(0x10) as i32)?;
                a.call(l.import(k32.len()))?;
            }
            a.inc(dword_ptr(l.at(8)))?;
            a.call(f("GetTickCount"))?;
            a.sub(eax, dword_ptr(l.at(0xC)))?;
            a.cmp(eax, ms)?;
            a.jb(spin)?;
            a.mov(dword_ptr(l.data), 1)?;
            a.push(-1)?;
            a.push(esi)?;
            a.call(f("WaitForSingleObject"))?;
            a.push(esi)?;
            a.call(f("CloseHandle"))?;
            a.mov(eax, n as u32)?;
            a.call(print)?;
            a.mov(eax, dword_ptr(l.at(4)))?;
            a.call(print)?;
            a.mov(eax, dword_ptr(l.at(8)))?;
            a.call(print)?;
            a.xor(ebx, ebx)?;
            let mut bucket = a.create_label();
            let mut empty = a.create_label();
            a.set_label(&mut bucket)?;
            a.mov(eax, dword_ptr(ebx * 4 + l.at(0x100)))?;
            a.test(eax, eax)?;
            a.jz(empty)?;
            a.mov(eax, ebx)?;
            a.call(print)?;
            a.mov(eax, dword_ptr(ebx * 4 + l.at(0x100)))?;
            a.call(print)?;
            a.mov(dword_ptr(ebx * 4 + l.at(0x100)), 0)?;
            a.set_label(&mut empty)?;
            a.inc(ebx)?;
            a.cmp(ebx, 64)?;
            a.jb(bucket)?;
            a.push(0)?;
            a.push(l.at(0x40) as i32)?;
            a.push(2)?;
            a.push(l.at(0x50) as i32)?;
            a.push(dword_ptr(l.at(0x44)))?;
            a.call(f("WriteFile"))?;
        }
        a.push(0)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    })
}

/// A thread that gives up its turn with Sleep(0) while another of the
/// same priority spins gets the processor back when the spinning one's
/// turn ends, 20 ms later, at the fourth of Windows 98's 5 ms ticks. The
/// spinning thread reads GetTickCount, and then PeekMessageA too, as Dark
/// Omen's main thread does while its movie decoder gives up its turn once
/// a picture (#1802). Turns that ended at the BIOS's 55 ms interrupt left
/// the decoder 2 pictures a second. The same program with spins of two
/// seconds, run on Windows 98 SE, gave the second thread 109 and 137
/// passes, its Sleeps taking 5 to 20 ms in steps of 5 ms, 20 ms most
/// often, and a few longer ones as the system's own threads ran.
#[test]
fn a_thread_that_sleeps_zero_gets_the_processor_back_after_a_turn() {
    const PM_REMOVE: u32 = 1;
    let mut cpu = machine("turns", turns_program(&[None, Some(PM_REMOVE)], 1000));
    assert!(run_to_exit(&mut cpu, 1000), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0);
    let out = printed(&cpu);
    let lines: Vec<Vec<u32>> = out
        .lines()
        .map(|line| {
            line.split_whitespace()
                .map(|n| n.parse().unwrap())
                .collect()
        })
        .collect();
    assert_eq!(lines.len(), 2, "{out}");
    for line in &lines {
        let (passes, lengths) = (line[1], line[3..].chunks(2));
        // A pass for each turn of 20 ms, and the first, whose Sleep(0) can
        // come before the spin begins.
        assert!((49..=50).contains(&passes), "{out}");
        // A turn is 39 or 40 half milliseconds by the counter read on both
        // sides of the Sleep, and never more.
        let turns: u32 = lengths.clone().filter(|c| c[0] >= 39).map(|c| c[1]).sum();
        assert!(turns + 1 >= passes, "{out}");
        assert!(lengths.into_iter().all(|c| c[0] <= 40), "{out}");
    }
}

/// `thread_times` in the debug server's `/api/win32`: each thread's
/// emulated time and instructions. In `turns_program` the main thread
/// spins while a second thread gives up its turn with Sleep(0) as soon as
/// it gets it, so the main thread has nearly all the time, and between
/// two reads the two together have all the time that passed.
#[test]
fn each_threads_time_and_instructions_are_counted() {
    let mut cpu = machine("thread_times", turns_program(&[None], 1000));
    let mut start = None;
    let times = loop {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        let stop = run_batch(&mut cpu, &mut NoHook, false);
        assert_ne!(stop, StopReason::ShellReloaded, "{}", printed(&cpu));
        let times = rust_dos::win32::thread_times(&mut cpu);
        let now = cpu.bus.clock.now_micros();
        let us: u64 = times.iter().map(|t| t.1).sum();
        if times.is_empty() {
            continue;
        }
        // The time counted at the first read, and when that was.
        let (base, since) = *start.get_or_insert((us, now));
        if now - since >= 300_000 {
            // The two threads and no idle loop, as the main thread is
            // always ready. Asserted here so that the loop can't run on.
            assert_eq!(times.len(), 2, "{times:?}");
            assert_eq!(us - base, now - since, "{times:?}");
            break times;
        }
    };
    let main = times.iter().max_by_key(|t| t.1).unwrap();
    let other = times.iter().min_by_key(|t| t.1).unwrap();
    assert!(other.1 > 0 && other.1 < main.1 / 10, "{times:?}");
    assert!(main.2 > other.2 && other.2 > 0, "{times:?}");
    // A read charges the time to the running thread and changes nothing
    // else: another at once finds the same counts.
    assert_eq!(rust_dos::win32::thread_times(&mut cpu), times);
}

/// A thread that ends its process with ExitProcess keeps its time:
/// `end_process` charges it before the process goes and the next thread
/// runs. T.EXE starts C.EXE and waits for it; C.EXE runs a loop of 4
/// million instructions with no thread switch and calls ExitProcess;
/// T.EXE then spins 200 ms and ends. Read while T.EXE spins, C.EXE's
/// thread (the later id) has the loop's instructions. Without the
/// charge they went to T.EXE's thread, and C.EXE's had none.
#[test]
fn a_thread_that_ends_its_process_keeps_its_time() {
    let child = {
        let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["ExitProcess"])];
        program(BASE, false, imports, &[0; 4], |a, l| {
            a.mov(ecx, 2_000_000)?;
            let mut work = a.create_label();
            a.set_label(&mut work)?;
            a.dec(ecx)?;
            a.jnz(work)?;
            a.push(0)?;
            a.call(l.import(0))?;
            a.int3()
        })
    };
    let names: &[&str] = &[
        "CreateProcessA",
        "WaitForSingleObject",
        "GetTickCount",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The command line at 0, STARTUPINFO at 0x40, PROCESS_INFORMATION at
    // 0x90, the spin's start at 0xA0.
    let mut data = b"C.EXE".to_vec();
    data.resize(0xB0, 0);
    data[0x40] = 68;
    let parent = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.push(l.at(0x90) as i32)?;
        a.push(l.at(0x40) as i32)?;
        for _ in 0..6 {
            a.push(0)?;
        }
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.call(f("CreateProcessA"))?;
        a.push(-1)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("WaitForSingleObject"))?;
        a.call(f("GetTickCount"))?;
        a.mov(dword_ptr(l.at(0xA0)), eax)?;
        let mut spin = a.create_label();
        a.set_label(&mut spin)?;
        a.call(f("GetTickCount"))?;
        a.sub(eax, dword_ptr(l.at(0xA0)))?;
        a.cmp(eax, 200)?;
        a.jb(spin)?;
        a.push(0)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let mut cpu = machine_with("thread_times_exit", &[("T.EXE", parent), ("C.EXE", child)]);
    // The last counts read while a program ran: the shell's reload after
    // T.EXE ends starts the built-in Windows over (`Win32::reset`).
    let mut last = Vec::new();
    for _ in 0..10_000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            break;
        }
        if cpu.bus.win32.active() {
            last = rust_dos::win32::thread_times(&mut cpu);
        }
    }
    let threads: Vec<_> = last.iter().filter(|t| t.0 != 0).collect();
    assert_eq!(threads.len(), 2, "{last:x?}");
    let child = threads.iter().max_by_key(|t| t.0).unwrap();
    assert!(child.2 >= 4_000_000, "{last:x?}");
}

/// A program that spins on GetTickCount for `ms` milliseconds and ends.
fn spin_program(ms: i32) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetTickCount", "ExitProcess"])];
    program(BASE, false, imports, &[0; 4], |a, l| {
        a.call(l.import(0))?;
        a.mov(ebx, eax)?;
        let mut spin = a.create_label();
        a.set_label(&mut spin)?;
        a.call(l.import(0))?;
        a.sub(eax, ebx)?;
        a.cmp(eax, ms)?;
        a.jb(spin)?;
        a.push(0)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

/// The DOS time between two Win32 programs that a DOS program starts in
/// turn, with no shell in between to start the built-in Windows over,
/// goes to no thread: the last process's end drops the counts' mark.
/// P.COM starts A.EXE, waits six timer ticks (about 330 ms) in DOS and
/// starts B.EXE; each spins 100 ms. Read while B.EXE runs, the counts
/// hold the two programs' time and no more. Before, B.EXE's first switch
/// gave the DOS wait to the idle loop.
#[test]
fn thread_times_leave_out_dos_between_programs() {
    // The names, the command tail and EXEC's block at fixed places after
    // the code, as 16-bit code can't address a label.
    let (a_exe, b_exe, tail, block) = (0x180, 0x186, 0x18C, 0x18E);
    let mut a = CodeAssembler::new(16).unwrap();
    let mut exec = a.create_label();
    let mut wait = a.create_label();
    // Give back the memory past 64 KB, for the programs.
    a.mov(ah, 0x4A).unwrap();
    a.mov(bx, 0x1000).unwrap();
    a.int(0x21).unwrap();
    a.mov(dx, a_exe).unwrap();
    a.call(exec).unwrap();
    // Six ticks of the BIOS's count at 0040:006C.
    a.push(0x40).unwrap();
    a.pop(es).unwrap();
    a.mov(si, word_ptr(0x6C).es()).unwrap();
    a.add(si, 6).unwrap();
    a.set_label(&mut wait).unwrap();
    a.cmp(si, word_ptr(0x6C).es()).unwrap();
    a.jne(wait).unwrap();
    a.mov(dx, b_exe).unwrap();
    a.call(exec).unwrap();
    a.mov(ax, 0x4C00).unwrap();
    a.int(0x21).unwrap();
    // EXEC of the name at DX, with the parameter block filled in.
    a.set_label(&mut exec).unwrap();
    a.push(cs).unwrap();
    a.pop(es).unwrap();
    a.mov(bx, block).unwrap();
    a.mov(word_ptr(bx), 0).unwrap();
    a.mov(word_ptr(bx + 2), tail).unwrap();
    a.mov(word_ptr(bx + 4), cs).unwrap();
    a.mov(ax, 0x4B00).unwrap();
    a.int(0x21).unwrap();
    a.push(cs).unwrap();
    a.pop(ds).unwrap();
    a.ret().unwrap();
    let mut com = a.assemble(0x100).unwrap();
    assert!(com.len() <= 0x80);
    com.resize(0x80, 0);
    com.extend_from_slice(b"A.EXE\0B.EXE\0\0\x0D");
    com.resize(0x80 + 0x1C, 0);
    let files = [
        ("P.COM", com),
        ("A.EXE", spin_program(100)),
        ("B.EXE", spin_program(100)),
    ];
    let mut cpu = Cpu::new(scratch("thread_times_dos", &files));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("P.COM", None));
    // The emulated time each program ran, and the counts read last while
    // one ran.
    let (mut ran, mut last) = (0, Vec::new());
    for _ in 0..20_000 {
        let before = cpu.bus.clock.now_micros();
        let active = cpu.bus.win32.active();
        cpu.bus.start_batch(cpu.bus.clock.icount + 10_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            break;
        }
        if active || cpu.bus.win32.active() {
            ran += cpu.bus.clock.now_micros() - before;
        }
        if cpu.bus.win32.active() {
            last = rust_dos::win32::thread_times(&mut cpu);
        }
    }
    let us: u64 = last.iter().map(|t| t.1).sum();
    assert_eq!(last.iter().filter(|t| t.0 != 0).count(), 2, "{last:x?}");
    assert!(
        (190_000..=ran).contains(&us),
        "{us} us counted, {ran} us run: {last:x?}"
    );
}

/// A loop that waits for the time by GetTickCount, acquiring the
/// keyboard again and reading its buffered data with DirectInput in each
/// pass, and peeking at its messages, as Dark Omen's main thread does
/// while a movie plays (#1802). Acquire finds the keyboard acquired and
/// GetDeviceData finds no keys, so neither changes anything, and the
/// passes are skipped to the time, coming out the same as when they all
/// run.
#[test]
fn a_loop_that_polls_directinput_while_it_waits_is_skipped() {
    // IDirectInputA's CreateDevice, IDirectInputDeviceA's methods.
    const CREATE_DEVICE: u32 = 3;
    const SET_PROPERTY: u32 = 6;
    const ACQUIRE: u32 = 7;
    const GET_DEVICE_DATA: u32 = 10;
    const SET_DATA_FORMAT: u32 = 11;
    const SET_COOPERATIVE_LEVEL: u32 = 13;
    const DIPROP_BUFFERSIZE: i32 = 1;
    const DISCL_NONEXCLUSIVE_BACKGROUND: i32 = 2 | 8;
    const DI_NOEFFECT: i32 = 1;
    let k32: &[&str] = &["GetModuleHandleA", "GetTickCount", "ExitProcess"];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", k32),
        ("DINPUT.DLL", &["DirectInputCreateA"]),
        ("USER32.DLL", &["PeekMessageA"]),
    ];
    // The interfaces at 0 and 4, the start at 8, the count at 0xC,
    // GUID_SysKeyboard at 0x10, the buffer's size as a DIPROPDWORD at
    // 0x20, the data format at 0x40 with its keys at 0x200, the MSG at
    // 0x60, the events read at 0x80.
    let mut data = vec![0u8; 0x1200];
    let mut put = |at: usize, words: &[u32]| {
        for (i, w) in words.iter().enumerate() {
            data[at + 4 * i..at + 4 * i + 4].copy_from_slice(&w.to_le_bytes());
        }
    };
    put(0x10, &[0x6F1D_2B61, 0x11CF_D5A0, 0x4544_C7BF, 0x0000_5453]);
    put(0x20, &[20, 16, 0, 0, 16]);
    put(0x40, &[24, 16, 0, 256, 256, 0]);
    for key in 0..256 {
        // DIDFT_OPTIONAL | DIDFT_BUTTON, a key a byte, as c_dfDIKeyboard.
        put(0x200 + 16 * key as usize, &[0, key, 0x8000_000C | key << 8, 0]);
    }
    let image = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(k32.iter().position(|n| *n == name).unwrap());
        let mut fail = a.create_label();
        let mut spin = a.create_label();
        let method = |a: &mut CodeAssembler, object: u32, index: u32, args: &[i32]| {
            push_args(a, args)?;
            a.mov(eax, dword_ptr(l.at(object)))?;
            a.push(eax)?;
            a.mov(ecx, dword_ptr(eax))?;
            a.call(dword_ptr(ecx + 4 * index))
        };
        let at = |offset: u32| l.at(offset) as i32;
        a.mov(dword_ptr(l.at(0x54)), at(0x200))?;
        a.push(0)?;
        a.call(f("GetModuleHandleA"))?;
        push_args(a, &[0, 0x500, at(0), 0])?;
        a.mov(dword_ptr(esp), eax)?;
        a.call(l.import(k32.len()))?;
        a.mov(ebx, 1)?;
        a.test(eax, eax)?;
        a.jnz(fail)?;
        let setup: [(u32, Vec<i32>); 4] = [
            (SET_DATA_FORMAT, vec![at(0x40)]),
            (SET_COOPERATIVE_LEVEL, vec![0, DISCL_NONEXCLUSIVE_BACKGROUND]),
            (SET_PROPERTY, vec![DIPROP_BUFFERSIZE, at(0x20)]),
            (ACQUIRE, vec![]),
        ];
        method(a, 0, CREATE_DEVICE, &[at(0x10), at(4), 0])?;
        a.inc(ebx)?;
        a.test(eax, eax)?;
        a.jnz(fail)?;
        for (index, args) in &setup {
            method(a, 4, *index, args)?;
            a.inc(ebx)?;
            a.test(eax, eax)?;
            a.jnz(fail)?;
        }
        a.call(f("GetTickCount"))?;
        a.mov(dword_ptr(l.at(8)), eax)?;
        // The loop: Acquire, which has nothing to do, GetDeviceData,
        // which finds nothing, and PeekMessageA, for 30 ms.
        a.set_label(&mut spin)?;
        a.mov(ebx, 10)?;
        method(a, 4, ACQUIRE, &[])?;
        a.cmp(eax, DI_NOEFFECT)?;
        a.jne(fail)?;
        a.mov(dword_ptr(l.at(0xC)), 16)?;
        method(a, 4, GET_DEVICE_DATA, &[16, at(0x80), at(0xC), 0])?;
        a.inc(ebx)?;
        a.test(eax, eax)?;
        a.jnz(fail)?;
        a.inc(ebx)?;
        a.cmp(dword_ptr(l.at(0xC)), 0)?;
        a.jne(fail)?;
        push_args(a, &[at(0x60), 0, 0, 0, 1])?;
        a.call(l.import(k32.len() + 1))?;
        a.call(f("GetTickCount"))?;
        a.sub(eax, dword_ptr(l.at(8)))?;
        a.cmp(eax, 30)?;
        a.jb(spin)?;
        a.mov(ebx, 0x2A)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let stats = idle_lockstep("poll_directinput", image);
    assert!(stats.proofs > 0, "{stats:?}");
    assert!(stats.skipped > 100_000, "{stats:?}");
}

/// The number of proofs that failed for `why`.
fn failed_by(stats: &rust_dos::idle::IdleStats, why: &str) -> u64 {
    stats
        .failed_by
        .iter()
        .find(|(w, _)| *w == why)
        .map_or(0, |&(_, n)| n)
}

/// A thread that polls an event with WaitForSingleObject and no time to
/// wait, while the main thread sleeps and then sets it: the waits that
/// find it unset change nothing, so the loop's passes are skipped to the
/// end of the main thread's Sleep, and come out the same as when they all
/// run (#1222).
#[test]
fn a_loop_that_polls_an_event_with_no_time_to_wait_is_skipped() {
    let names: &[&str] = &[
        "CreateThread",
        "CreateEventA",
        "SetEvent",
        "Sleep",
        "WaitForSingleObject",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The event's handle at 0.
    let image = program(BASE, false, imports, &[0; 8], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut over = a.create_label();
        let mut spin = a.create_label();
        a.push(0)?;
        a.push(0)?;
        a.push(1)?;
        a.push(0)?;
        a.call(f("CreateEventA"))?;
        a.mov(dword_ptr(l.data), eax)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(over)?;
        // The thread: poll the event until it is set.
        a.set_label(&mut spin)?;
        a.push(0)?;
        a.push(dword_ptr(l.data))?;
        a.call(f("WaitForSingleObject"))?;
        a.test(eax, eax)?;
        a.jnz(spin)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.mov(esi, eax)?;
        a.push(30)?;
        a.call(f("Sleep"))?;
        a.push(dword_ptr(l.data))?;
        a.call(f("SetEvent"))?;
        a.push(-1)?;
        a.push(esi)?;
        a.call(f("WaitForSingleObject"))?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let stats = idle_lockstep("poll_event", image);
    assert!(stats.proofs > 0, "{stats:?}");
    assert!(stats.skipped > 100_000, "{stats:?}");
}

/// A thread that polls a mutex with WaitForMultipleObjects and no time to
/// wait while the main thread holds it and sleeps, counting its passes in
/// memory, with the handles in an array on its stack or elsewhere: the
/// waits read only their arguments and that array, and the passes are
/// skipped with the count moved on as they would have. The main thread
/// then releases the mutex, and the thread takes it.
fn mutex_poll(handles_on_stack: bool) -> rust_dos::idle::IdleStats {
    let names: &[&str] = &[
        "CreateThread",
        "CreateMutexA",
        "ReleaseMutex",
        "Sleep",
        "WaitForSingleObject",
        "WaitForMultipleObjects",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The mutex's handle at 0, the count at 4, the array elsewhere at 8.
    let image = program(BASE, false, imports, &[0; 0x10], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut over = a.create_label();
        let mut spin = a.create_label();
        // The mutex, taken by the main thread.
        a.push(0)?;
        a.push(1)?;
        a.push(0)?;
        a.call(f("CreateMutexA"))?;
        a.mov(dword_ptr(l.data), eax)?;
        a.mov(dword_ptr(l.at(8)), eax)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(over)?;
        // The thread: poll the mutex, counting, until it has it.
        a.sub(esp, 8)?;
        a.mov(eax, dword_ptr(l.data))?;
        a.mov(dword_ptr(esp), eax)?;
        a.set_label(&mut spin)?;
        if handles_on_stack {
            a.lea(eax, dword_ptr(esp))?;
        } else {
            a.mov(eax, l.at(8) as i32)?;
        }
        a.push(0)?;
        a.push(0)?;
        a.push(eax)?;
        a.push(1)?;
        a.call(f("WaitForMultipleObjects"))?;
        // Counted after the call, so that the flags the call is reached
        // with are the compare's, the same in every pass.
        a.add(dword_ptr(l.at(4)), 1)?;
        a.cmp(eax, 0x102)?;
        a.je(spin)?;
        a.add(esp, 8)?;
        a.push(dword_ptr(l.data))?;
        a.call(f("ReleaseMutex"))?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.mov(esi, eax)?;
        a.push(30)?;
        a.call(f("Sleep"))?;
        a.push(dword_ptr(l.data))?;
        a.call(f("ReleaseMutex"))?;
        a.push(-1)?;
        a.push(esi)?;
        a.call(f("WaitForSingleObject"))?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let test = if handles_on_stack {
        "poll_mutex_stack"
    } else {
        "poll_mutex_data"
    };
    idle_lockstep(test, image)
}

#[test]
fn a_loop_that_polls_a_mutex_and_counts_is_skipped() {
    let stats = mutex_poll(true);
    // A proof here skips about ten thousand instructions, too few for a
    // proof over counts to pay for itself again and again (`costly`), so
    // the head backs off after the first proofs.
    assert!(stats.proofs > 0, "{stats:?}");
    assert!(stats.skipped > 0, "{stats:?}");
}

/// The same loop with the handles' array away from the stack: the wait
/// names the array it reads (`idle::reads_also`), which holds no count,
/// so the passes are skipped as with the array on the stack.
#[test]
fn a_loop_that_polls_handles_elsewhere_and_counts_is_skipped() {
    let stats = mutex_poll(false);
    assert!(stats.proofs > 0, "{stats:?}");
    assert!(stats.skipped > 0, "{stats:?}");
    assert_eq!(failed_by(&stats, "count service"), 0, "{stats:?}");
}

/// Waits with no time to wait, which return at once, and SetEvent from
/// another thread ending a wait: what they return, the last error they
/// leave, and what they take (#1222). A failed check exits with its
/// number; all passing, with 0x2A.
#[test]
fn waits_with_no_time_to_wait_return_what_windows_returns() {
    let names: &[&str] = &[
        "CreateThread",
        "CreateEventA",
        "CreateMutexA",
        "SetEvent",
        "ReleaseMutex",
        "Sleep",
        "WaitForSingleObject",
        "WaitForMultipleObjects",
        "SetLastError",
        "GetLastError",
        "GetExitCodeThread",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // An unset event at 0 and again at 8, a set one at 4, a mutex at
    // 0xC, the event a thread waits for at 0x10, that
    // thread's exit code at 0x14.
    let data = vec![0; 0x20];
    let (code, out) = run(
        "wait_results",
        program(BASE, false, imports, &data, |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let mut fail = a.create_label();
            let mut main_start = a.create_label();
            a.jmp(main_start)?;
            a.set_label(&mut fail)?;
            a.push(ebx)?;
            a.call(f("ExitProcess"))?;
            a.set_label(&mut main_start)?;
            for (at, initial) in [(0, 0), (4, 1), (0x10, 0)] {
                a.push(0)?;
                a.push(initial)?;
                a.push(0)?;
                a.push(0)?;
                a.call(f("CreateEventA"))?;
                a.mov(dword_ptr(l.at(at)), eax)?;
            }
            a.mov(eax, dword_ptr(l.at(0)))?;
            a.mov(dword_ptr(l.at(8)), eax)?;
            a.push(0)?;
            a.push(0)?;
            a.push(0)?;
            a.call(f("CreateMutexA"))?;
            a.mov(dword_ptr(l.at(0xC)), eax)?;
            let check = |a: &mut CodeAssembler, n: u32, want: u32| {
                a.mov(ebx, n)?;
                a.cmp(eax, want)?;
                a.jne(fail)
            };
            // An unset event: WAIT_TIMEOUT, the last error as it was.
            a.push(0x1234)?;
            a.call(f("SetLastError"))?;
            a.push(0)?;
            a.push(dword_ptr(l.at(0)))?;
            a.call(f("WaitForSingleObject"))?;
            check(a, 1, 0x102)?;
            a.call(f("GetLastError"))?;
            check(a, 2, 0x1234)?;
            // One of an unset and a set auto-reset event: the second,
            // which the wait resets.
            a.push(0)?;
            a.push(0)?;
            a.push(l.at(0) as i32)?;
            a.push(2)?;
            a.call(f("WaitForMultipleObjects"))?;
            check(a, 3, 1)?;
            a.push(0)?;
            a.push(dword_ptr(l.at(4)))?;
            a.call(f("WaitForSingleObject"))?;
            check(a, 4, 0x102)?;
            // Both, with one unset: WAIT_TIMEOUT, and the set one stays
            // set.
            a.push(dword_ptr(l.at(4)))?;
            a.call(f("SetEvent"))?;
            a.push(0)?;
            a.push(1)?;
            a.push(l.at(0) as i32)?;
            a.push(2)?;
            a.call(f("WaitForMultipleObjects"))?;
            check(a, 5, 0x102)?;
            a.push(0)?;
            a.push(dword_ptr(l.at(4)))?;
            a.call(f("WaitForSingleObject"))?;
            check(a, 6, 0)?;
            // Not a handle: WAIT_FAILED, ERROR_INVALID_HANDLE.
            a.push(0)?;
            a.push(0xDEAD)?;
            a.call(f("WaitForSingleObject"))?;
            check(a, 7, 0xFFFF_FFFF)?;
            a.call(f("GetLastError"))?;
            check(a, 8, 6)?;
            // A mutex whose owner ended holding it: WAIT_ABANDONED_0 and
            // its index, and the waiter owns it.
            let mut over = a.create_label();
            a.push(0)?;
            a.push(0)?;
            a.push(0)?;
            a.call(over)?;
            a.push(-1)?;
            a.push(dword_ptr(l.at(0xC)))?;
            a.call(f("WaitForSingleObject"))?;
            a.ret_1(4)?;
            a.set_label(&mut over)?;
            a.push(0)?;
            a.push(0)?;
            a.call(f("CreateThread"))?;
            a.push(-1)?;
            a.push(eax)?;
            a.call(f("WaitForSingleObject"))?;
            check(a, 9, 0)?;
            a.push(0)?;
            a.push(0)?;
            a.push(l.at(8) as i32)?;
            a.push(2)?;
            a.call(f("WaitForMultipleObjects"))?;
            check(a, 10, 0x81)?;
            a.push(dword_ptr(l.at(0xC)))?;
            a.call(f("ReleaseMutex"))?;
            check(a, 11, 1)?;
            // Released again: not the owner.
            a.push(dword_ptr(l.at(0xC)))?;
            a.call(f("ReleaseMutex"))?;
            check(a, 12, 0)?;
            a.call(f("GetLastError"))?;
            check(a, 13, 288)?;
            // SetEvent ends another thread's wait for the event, which
            // returns WAIT_OBJECT_0 as the thread's exit code.
            let mut over = a.create_label();
            a.push(0)?;
            a.push(0)?;
            a.push(0)?;
            a.call(over)?;
            a.push(-1)?;
            a.push(dword_ptr(l.at(0x10)))?;
            a.call(f("WaitForSingleObject"))?;
            a.ret_1(4)?;
            a.set_label(&mut over)?;
            a.push(0)?;
            a.push(0)?;
            a.call(f("CreateThread"))?;
            a.mov(esi, eax)?;
            a.push(10)?;
            a.call(f("Sleep"))?;
            a.push(dword_ptr(l.at(0x10)))?;
            a.call(f("SetEvent"))?;
            a.push(-1)?;
            a.push(esi)?;
            a.call(f("WaitForSingleObject"))?;
            check(a, 14, 0)?;
            a.push(l.at(0x14) as i32)?;
            a.push(esi)?;
            a.call(f("GetExitCodeThread"))?;
            a.mov(eax, dword_ptr(l.at(0x14)))?;
            check(a, 16, 0)?;
            // The thread's wait took the auto-reset event.
            a.push(0)?;
            a.push(dword_ptr(l.at(0x10)))?;
            a.call(f("WaitForSingleObject"))?;
            check(a, 15, 0x102)?;
            a.push(0x2A)?;
            a.call(f("ExitProcess"))?;
            a.int3()
        }),
    );
    assert_eq!(code, 0x2A, "{}", out);
}

/// A wait on the clock that counts its passes in memory, as a frame
/// limiter counts the passes it waited: with paging on, as the built-in
/// Windows runs, the passes are skipped as long as the counts let them
/// run the same, and the counts come out as the passes would leave them.
#[test]
fn a_wait_on_the_clock_that_counts_its_passes_is_skipped() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetTickCount"])];
    let image = program(BASE, false, imports, &[0; 8], |a, l| {
        let mut wait = a.create_label();
        a.call(l.import(0))?;
        a.lea(ebx, dword_ptr(eax + 20))?;
        a.set_label(&mut wait)?;
        a.call(l.import(0))?;
        a.inc(dword_ptr(l.data))?;
        a.add(dword_ptr(l.at(4)), 3)?;
        a.cmp(eax, ebx)?;
        a.jb(wait)?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let stats = idle_lockstep("counting_clock_wait", image);
    assert!(stats.proofs >= 10, "{stats:?}");
    assert!(stats.skipped > 0, "{stats:?}");
}

/// A program that runs `setup`, then waits `ms` on the clock calling
/// `poll` in every pass, as Biosys waits in its menus (#1306), and then
/// runs `after`. GetTickCount is its first import. A failed step returns
/// its number in `ebx` instead of 2Ah.
fn poll_wait(
    imports: &[(&str, &[&str])],
    data: &[u8],
    ms: i32,
    setup: impl FnOnce(&mut CodeAssembler, &Layout, CodeLabel) -> Result<(), IcedError>,
    poll: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
    after: impl FnOnce(&mut CodeAssembler, &Layout, CodeLabel) -> Result<(), IcedError>,
) -> Vec<u8> {
    program(BASE, false, imports, data, |a, l| {
        let mut fail = a.create_label();
        let mut wait = a.create_label();
        a.push(ebx)?;
        a.push(esi)?;
        setup(a, l, fail)?;
        a.call(l.import(0))?;
        a.lea(esi, dword_ptr(eax + ms))?;
        a.set_label(&mut wait)?;
        poll(a, l)?;
        a.call(l.import(0))?;
        a.cmp(eax, esi)?;
        a.jb(wait)?;
        after(a, l, fail)?;
        a.mov(ebx, 0x2A)?;
        a.set_label(&mut fail)?;
        a.mov(eax, ebx)?;
        a.pop(esi)?;
        a.pop(ebx)?;
        a.ret()
    })
}

/// Set `ebx` to `step` and go to `fail` if the call before returned
/// other than 0.
fn fail_unless_ok(a: &mut CodeAssembler, fail: CodeLabel, step: i32) -> Result<(), IcedError> {
    a.mov(ebx, step)?;
    a.test(eax, eax)?;
    a.jnz(fail)
}

/// A wait on the clock that asks IsIconic in every pass, as Biosys's
/// menus do (#1306): IsIconic changes nothing, so the passes are skipped
/// and come out as when they all run.
#[test]
fn a_wait_that_asks_is_iconic_is_skipped() {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["GetTickCount"]),
        ("USER32.DLL", &["IsIconic"]),
    ];
    let image = poll_wait(
        imports,
        &[0; 8],
        20,
        |_, _, _| Ok(()),
        |a, l| {
            a.push(0)?;
            a.call(l.import(1))
        },
        |_, _, _| Ok(()),
    );
    let stats = idle_lockstep("is_iconic_wait", image);
    assert!(stats.proofs > 0, "{stats:?}");
    assert!(stats.skipped > 100_000, "{stats:?}");
}

/// A wait on the clock that asks IDirectDrawSurface::IsLost of the
/// primary surface in every pass, as Biosys's menus do (#1306): IsLost
/// changes nothing, so the passes are skipped and come out as when they
/// all run.
#[test]
fn a_wait_that_asks_is_lost_is_skipped() {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["GetTickCount"]),
        ("DDRAW.DLL", &["DirectDrawCreate"]),
    ];
    // DirectDraw at 0, the surface at 4, its DDSURFACEDESC at 0x10:
    // DDSD_CAPS and DDSCAPS_PRIMARYSURFACE.
    let mut data = vec![0u8; 0x80];
    data[0x10..0x14].copy_from_slice(&108u32.to_le_bytes());
    data[0x14..0x18].copy_from_slice(&1u32.to_le_bytes());
    data[0x78..0x7C].copy_from_slice(&0x200u32.to_le_bytes());
    let image = poll_wait(
        imports,
        &data,
        20,
        |a, l, fail| {
            // DirectDrawCreate(NULL, &dd, NULL).
            a.push(0)?;
            a.push(l.at(0) as i32)?;
            a.push(0)?;
            a.call(l.import(1))?;
            fail_unless_ok(a, fail, 1)?;
            // SetCooperativeLevel(dd, NULL, DDSCL_NORMAL).
            com_call(a, l, 0, 20, &[0, 8])?;
            fail_unless_ok(a, fail, 2)?;
            // CreateSurface(dd, &desc, &surface, NULL).
            com_call(a, l, 0, 6, &[l.at(0x10) as i32, l.at(4) as i32, 0])?;
            fail_unless_ok(a, fail, 3)
        },
        |a, l| com_call(a, l, 4, 24, &[]),
        |a, l, fail| {
            com_call(a, l, 4, 24, &[])?;
            fail_unless_ok(a, fail, 4)
        },
    );
    let stats = idle_lockstep("is_lost_wait", image);
    assert!(stats.proofs > 0, "{stats:?}");
    assert!(stats.skipped > 100_000, "{stats:?}");
}

/// A DirectSound program's data: DirectSound at 0, the buffer at 4, the
/// status at 8, a DSBUFFERDESC at 0x10 for `bytes` of 16-bit mono at
/// 22050 Hz with DSBCAPS_GLOBALFOCUS, its WAVEFORMATEX at 0x30 (the
/// program points the description at it).
fn status_wait_data(bytes: u32) -> Vec<u8> {
    let mut data = vec![0u8; 0x80];
    let mut put = |at: usize, value: u32| data[at..at + 4].copy_from_slice(&value.to_le_bytes());
    put(0x10, 20);
    put(0x14, 0x8000);
    put(0x18, bytes);
    put(0x30, 1 | (1 << 16));
    put(0x34, 22050);
    put(0x38, 44100);
    put(0x3C, 2 | (16 << 16));
    data
}

/// A wait on the clock that asks IDirectSoundBuffer::GetStatus of a
/// buffer in every pass, as Biosys's close-ups do (#1306), the buffer
/// played once first if `play`: a stopped buffer's status changes only
/// with a call, a playing one's when it ends, so the passes are skipped,
/// up to the end of the sound if it plays, and come out as when they all
/// run. The buffer is stopped at the end either way.
fn status_wait(test: &str, play: bool) -> rust_dos::idle::IdleStats {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["GetTickCount"]),
        ("DSOUND.DLL", &["DirectSoundCreate"]),
    ];
    // 10 ms of sound, inside a wait of 20 ms.
    let image = poll_wait(
        imports,
        &status_wait_data(442),
        20,
        |a, l, fail| {
            a.mov(dword_ptr(l.at(0x20)), l.at(0x30) as u32)?;
            // DirectSoundCreate(NULL, &ds, NULL).
            a.push(0)?;
            a.push(l.at(0) as i32)?;
            a.push(0)?;
            a.call(l.import(1))?;
            fail_unless_ok(a, fail, 1)?;
            // SetCooperativeLevel(ds, NULL, DSSCL_NORMAL).
            com_call(a, l, 0, 6, &[0, 1])?;
            fail_unless_ok(a, fail, 2)?;
            // CreateSoundBuffer(ds, &desc, &buffer, NULL).
            com_call(a, l, 0, 3, &[l.at(0x10) as i32, l.at(4) as i32, 0])?;
            fail_unless_ok(a, fail, 3)?;
            if play {
                // Play(buffer, 0, 0, 0): once, no loop.
                com_call(a, l, 4, 12, &[0, 0, 0])?;
                fail_unless_ok(a, fail, 4)?;
            }
            Ok(())
        },
        |a, l| {
            // GetStatus(buffer, &status).
            com_call(a, l, 4, 9, &[l.at(8) as i32])
        },
        |a, l, fail| {
            a.mov(eax, dword_ptr(l.at(8)))?;
            fail_unless_ok(a, fail, 5)
        },
    );
    idle_lockstep(test, image)
}

#[test]
fn a_wait_that_asks_a_stopped_buffers_status_is_skipped() {
    let stats = status_wait("stopped_status_wait", false);
    assert!(stats.proofs > 0, "{stats:?}");
    assert!(stats.skipped > 100_000, "{stats:?}");
}

#[test]
fn a_wait_that_asks_a_playing_buffers_status_is_skipped_to_its_end() {
    let stats = status_wait("playing_status_wait", true);
    assert!(stats.proofs > 0, "{stats:?}");
    assert!(stats.skipped > 100_000, "{stats:?}");
}

/// A wait on the clock as MFC's CWinThread::Run waits for a message
/// (#1308): it counts its passes in EDI and hands the count to its
/// OnIdle, which keeps it in ESI and compares it with 0 and 1, runs
/// `body` with it there, and returns TRUE. GetTickCount and IsIconic are
/// its imports.
fn idle_count_wait(
    body: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["GetTickCount"]),
        ("USER32.DLL", &["IsIconic"]),
    ];
    program(BASE, false, imports, &[0; 16], |a, l| {
        let mut wait = a.create_label();
        let mut on_idle = a.create_label();
        let mut later = a.create_label();
        a.push(ebx)?;
        a.push(esi)?;
        a.push(edi)?;
        a.xor(edi, edi)?;
        a.call(l.import(0))?;
        a.lea(ebx, dword_ptr(eax + 20))?;
        a.set_label(&mut wait)?;
        a.push(edi)?;
        a.mov(eax, edi)?;
        a.inc(edi)?;
        a.call(on_idle)?;
        // (As MFC asks what OnIdle returned.)
        a.test(eax, eax)?;
        a.call(l.import(0))?;
        a.cmp(eax, ebx)?;
        a.jb(wait)?;
        a.mov(dword_ptr(l.data), edi)?;
        a.mov(eax, 0x2A)?;
        a.pop(edi)?;
        a.pop(esi)?;
        a.pop(ebx)?;
        a.ret()?;
        // OnIdle(count), as CWinApp's: the first passes differ.
        a.set_label(&mut on_idle)?;
        a.push(esi)?;
        a.mov(esi, dword_ptr(esp + 8))?;
        a.test(esi, esi)?;
        a.jg(later)?;
        a.inc(dword_ptr(l.at(4)))?;
        a.set_label(&mut later)?;
        a.cmp(esi, 1)?;
        body(a, l)?;
        a.mov(eax, 1)?;
        a.pop(esi)?;
        a.ret_1(4)
    })
}

/// MFC's idle loop with an OnIdle that asks IsIconic: the count in EDI
/// and its copies on the stack and in ESI change from pass to pass, but
/// only compares with 0 and 1 look at them, so the passes are skipped,
/// with the count moved on as the passes would have.
#[test]
fn a_wait_that_counts_its_passes_in_a_register_is_skipped() {
    let image = idle_count_wait(|a, l| {
        a.push(0)?;
        a.call(l.import(1))
    });
    let stats = idle_lockstep("register_count_wait", image);
    // A millisecond here is a few passes, too few for a proof over counts
    // to pay for itself again and again (`costly`), so the head backs off
    // after the first proofs.
    assert!(stats.proofs > 0, "{stats:?}");
    assert!(stats.skipped > 0, "{stats:?}");
}

/// The count handed to a built-in function as its argument: what it does
/// may depend on it, and the passes aren't skipped.
#[test]
fn a_wait_whose_count_is_a_calls_argument_is_not_skipped() {
    let image = idle_count_wait(|a, l| {
        a.push(esi)?;
        a.call(l.import(1))
    });
    let stats = idle_lockstep("register_count_argument_wait", image);
    assert_eq!(stats.skipped, 0, "{stats:?}");
}

/// The count's lowest bit chooses what a pass does, as an animation that
/// runs from OnIdle would: no two passes in a row run the same, and none
/// are skipped.
#[test]
fn a_wait_whose_count_chooses_what_it_does_is_not_skipped() {
    let image = idle_count_wait(|a, l| {
        let mut even = a.create_label();
        a.test(esi, 1)?;
        a.jz(even)?;
        a.inc(dword_ptr(l.at(8)))?;
        a.set_label(&mut even)?;
        a.push(0)?;
        a.call(l.import(1))
    });
    let stats = idle_lockstep("register_count_parity_wait", image);
    assert_eq!(stats.skipped, 0, "{stats:?}");
}

/// The program, waiting on the clock, asks where a file is and seeks to
/// there with SetFilePointer, and asks for an accelerator table it doesn't
/// have, as Railroad Tycoon II's main loop does, and with `count` counts
/// its passes in memory.
fn file_and_table_wait(table: bool, count: bool) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.DLL",
            &["GetTickCount", "CreateFileA", "SetFilePointer"],
        ),
        ("USER32.DLL", &["LoadAcceleratorsA"]),
    ];
    let mut data = vec![0; 0x20];
    put(&mut data, 0x10, b"T.EXE\0");
    put(&mut data, 0x18, b"Accel\0");
    program(BASE, false, imports, &data, |a, l| {
        use Arg::{Esi, I};
        let mut wait = a.create_label();
        let at = |offset: u32| I(l.at(offset) as u32);
        let open = [at(0x10), I(0x8000_0000), I(1), I(0), I(3), I(0x80), I(0)];
        call_with(a, l.import(1), &open)?;
        a.mov(esi, eax)?;
        a.call(l.import(0))?;
        a.lea(ebx, dword_ptr(eax + 20))?;
        a.set_label(&mut wait)?;
        a.call(l.import(0))?;
        a.mov(edi, eax)?;
        call_with(a, l.import(2), &[Esi, I(0), I(0), I(1)])?;
        call_with(a, l.import(2), &[Esi, I(0), I(0), I(0)])?;
        if table {
            call_with(a, l.import(3), &[I(0), at(0x18)])?;
        }
        if count {
            a.inc(dword_ptr(l.data))?;
        }
        a.cmp(edi, ebx)?;
        a.jb(wait)?;
        a.mov(eax, 0x2A)?;
        a.ret()
    })
}

/// Neither the query of a file's place, nor a seek to where it is, nor a
/// look for an accelerator table that isn't there changes anything: a
/// wait that calls them is skipped.
#[test]
fn a_wait_that_asks_where_a_file_is_and_for_a_missing_table_is_skipped() {
    let stats = idle_lockstep("file_table_wait", file_and_table_wait(true, false));
    assert!(stats.proofs >= 10, "{stats:?}");
    assert!(stats.skipped > 0, "{stats:?}");
}

/// SetFilePointer reads nothing but its arguments: a wait that calls it
/// and counts its passes is skipped too.
#[test]
fn a_wait_that_asks_where_a_file_is_and_counts_its_passes_is_skipped() {
    let stats = idle_lockstep("file_count_wait", file_and_table_wait(false, true));
    assert!(stats.proofs >= 10, "{stats:?}");
    assert!(stats.skipped > 0, "{stats:?}");
}

/// The program, waiting on the clock, reads 128 bytes of T.EXE from its
/// end in every pass, as Smacker's read-ahead does once a movie's file is
/// all read, and with `count` counts its passes in memory. It returns 2Ah
/// if every read read nothing.
fn end_of_file_wait(count: bool) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &["GetTickCount", "CreateFileA", "SetFilePointer", "ReadFile"],
    )];
    let mut data = vec![0; 0x200];
    put(&mut data, 0x10, b"T.EXE\0");
    program(BASE, false, imports, &data, |a, l| {
        use Arg::{Esi, I};
        let mut wait = a.create_label();
        let mut fail = a.create_label();
        let at = |offset: u32| I(l.at(offset) as u32);
        let open = [at(0x10), I(0x8000_0000), I(1), I(0), I(3), I(0x80), I(0)];
        call_with(a, l.import(1), &open)?;
        a.mov(esi, eax)?;
        call_with(a, l.import(2), &[Esi, I(0), I(0), I(2)])?;
        a.call(l.import(0))?;
        a.lea(ebx, dword_ptr(eax + 20))?;
        a.set_label(&mut wait)?;
        a.call(l.import(0))?;
        a.mov(edi, eax)?;
        call_with(a, l.import(3), &[Esi, at(0x100), I(0x80), at(0x20), I(0)])?;
        a.cmp(dword_ptr(l.at(0x20)), 0)?;
        a.jne(fail)?;
        if count {
            a.inc(dword_ptr(l.data))?;
        }
        a.cmp(edi, ebx)?;
        a.jb(wait)?;
        a.mov(eax, 0x2A)?;
        a.ret()?;
        a.set_label(&mut fail)?;
        a.mov(eax, 1)?;
        a.ret()
    })
}

/// A read at the end of a file reads nothing and changes nothing: a wait
/// that makes one in every pass is skipped, also when it counts its
/// passes, as ReadFile reads nothing but its arguments.
#[test]
fn a_wait_that_reads_at_the_end_of_a_file_is_skipped() {
    for (test, count) in [("eof_wait", false), ("eof_count_wait", true)] {
        let stats = idle_lockstep(test, end_of_file_wait(count));
        assert!(stats.proofs >= 10, "{test}: {stats:?}");
        assert!(stats.skipped > 0, "{test}: {stats:?}");
    }
}

/// LoadAcceleratorsA reads the table's name and the program's resources,
/// which a count could be in: a wait that calls it and counts its passes
/// isn't skipped.
#[test]
fn a_wait_that_counts_its_passes_and_reads_more_than_its_arguments_is_not_skipped() {
    let stats = idle_lockstep("table_count_wait", file_and_table_wait(true, true));
    assert_eq!(stats.proofs, 0, "{stats:?}");
    assert!(failed_by(&stats, "count service") > 0, "{stats:?}");
}

/// KERNEL's LocalLock has the trap id KERNEL32's GetTickCount has, in the
/// numbering of the 16-bit modules, and reads no clock: calls of it in a
/// row don't arm their stub.
#[test]
fn a_16_bit_function_with_the_clock_s_trap_id_arms_nothing() {
    let mut code = win16::Code::new();
    code.emit(&[0xB9, 0x40, 0x00]); // mov cx, 64
    let top = code.here();
    code.emit(&[0x51]); // push cx
    code.push(0).call("KERNEL", 8); // LocalLock(0)
    code.emit(&[0x59]); // pop cx
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0xE2, back as u8]); // loop top
    code.emit(&[0xB0, 0x2A]); // mov al, 2Ah
    code.exit_al();
    let mut cpu = machine("clock_id_16_bit", win16::program(&code, win16::CODE));
    assert!(run_to_exit(&mut cpu, 400));
    assert_eq!(cpu.errorlevel, 0x2A);
    const LOCAL_LOCK_STUB: u32 = 10 * 8;
    let stats = &cpu.bus.observe.stats;
    assert!(
        !stats.heads.iter().any(|h| h.arms > 0 && h.eip == LOCAL_LOCK_STUB),
        "{stats:?}"
    );
}

/// Waits for the BIOS's tick count, which the timer interrupt advances
/// while the program runs, to pass a value, then ends.
#[test]
fn hardware_interrupts_reach_dos_while_a_program_runs_and_a_state_resumes_it() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetTickCount"])];
    let image = program(BASE, false, imports, &[0], |a, l| {
        let mut wait = a.create_label();
        a.call(l.import(0))?;
        a.lea(ebx, dword_ptr(eax + 300))?;
        a.set_label(&mut wait)?;
        a.call(l.import(0))?;
        a.cmp(eax, ebx)?;
        a.jb(wait)?;
        a.mov(eax, 0x2A)?;
        a.ret()
    });
    let mut cpu = machine("irq", image);
    let ticks = |cpu: &Cpu| cpu.bus.read_32(0x46C);
    let start = ticks(&cpu);
    while !cpu.bus.win32.active() {
        cpu.bus.start_batch(cpu.bus.clock.icount + 10_000);
        run_batch(&mut cpu, &mut NoHook, false);
    }
    for _ in 0..20 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 10_000);
        run_batch(&mut cpu, &mut NoHook, false);
    }
    assert!(cpu.bus.win32.active() && cpu.pe());
    let state = rust_dos::savestate::machine::save(&cpu);
    assert!(run_to_exit(&mut cpu, 2000));
    assert_eq!(cpu.errorlevel, 0x2A);
    // 300 ms is about 5 ticks of 55 ms.
    let elapsed = ticks(&cpu).wrapping_sub(start);
    assert!(elapsed >= 4, "{} ticks", elapsed);

    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert!(cpu.bus.win32.active());
    cpu.errorlevel = 0;
    assert!(run_to_exit(&mut cpu, 2000));
    assert_eq!(cpu.errorlevel, 0x2A);
    assert!(!cpu.bus.win32.active());
}

/// The process heap, a TLS slot, an environment variable and
/// GetProcAddress, a bit each in the exit code.
#[test]
fn a_program_uses_the_heap_tls_environment_and_exports() {
    let names: &[&str] = &[
        "GetProcessHeap",
        "HeapAlloc",
        "HeapReAlloc",
        "HeapSize",
        "HeapFree",
        "TlsAlloc",
        "TlsSetValue",
        "TlsGetValue",
        "SetEnvironmentVariableA",
        "GetEnvironmentVariableA",
        "GetModuleHandleA",
        "GetProcAddress",
        "GetTickCount",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // Strings: the variable's name and value, the module and the function;
    // a buffer at 0x40.
    let mut data = b"RD_TEST\0value\0KERNEL32\0GetTickCount\0".to_vec();
    data.resize(0x80, 0);
    let (code, _) = run(
        "services",
        program(BASE, false, imports, &data, |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            a.xor(ebx, ebx)?;
            // 100 zeroed bytes, grown to 5000.
            a.call(f("GetProcessHeap"))?;
            a.mov(esi, eax)?;
            a.push(100)?;
            a.push(8)?;
            a.push(esi)?;
            a.call(f("HeapAlloc"))?;
            a.mov(edi, eax)?;
            a.cmp(dword_ptr(edi + 96), 0)?;
            a.sete(bl)?;
            a.push(5000)?;
            a.push(edi)?;
            a.push(0)?;
            a.push(esi)?;
            a.call(f("HeapReAlloc"))?;
            a.mov(edi, eax)?;
            a.push(edi)?;
            a.push(0)?;
            a.push(esi)?;
            a.call(f("HeapSize"))?;
            a.cmp(eax, 5000)?;
            a.sete(al)?;
            a.shl(al, 1)?;
            a.or(bl, al)?;
            a.push(edi)?;
            a.push(0)?;
            a.push(esi)?;
            a.call(f("HeapFree"))?;
            a.shl(al, 2)?;
            a.or(bl, al)?;
            // A TLS slot keeps its value.
            a.call(f("TlsAlloc"))?;
            a.mov(esi, eax)?;
            a.push(0x1234)?;
            a.push(esi)?;
            a.call(f("TlsSetValue"))?;
            a.push(esi)?;
            a.call(f("TlsGetValue"))?;
            a.cmp(eax, 0x1234)?;
            a.sete(al)?;
            a.shl(al, 3)?;
            a.or(bl, al)?;
            // A variable set reads back, five characters long.
            a.push(l.at(8) as i32)?;
            a.push(l.at(0) as i32)?;
            a.call(f("SetEnvironmentVariableA"))?;
            a.push(0x40)?;
            a.push(l.at(0x40) as i32)?;
            a.push(l.at(0) as i32)?;
            a.call(f("GetEnvironmentVariableA"))?;
            a.cmp(eax, 5)?;
            a.sete(al)?;
            a.shl(al, 4)?;
            a.or(bl, al)?;
            // GetProcAddress finds what the import table has.
            a.push(l.at(14) as i32)?;
            a.call(f("GetModuleHandleA"))?;
            a.push(l.at(23) as i32)?;
            a.push(eax)?;
            a.call(f("GetProcAddress"))?;
            a.cmp(eax, f("GetTickCount"))?;
            a.sete(al)?;
            a.shl(al, 5)?;
            a.or(bl, al)?;
            a.mov(eax, ebx)?;
            a.ret()
        }),
    );
    assert_eq!(code, 0x3F, "the checks that failed: {:06b}", !code & 0x3F);
}

/// Run T.EXE, which starts the program the command line `line` names
/// with CreateProcessA, waits for it and ends with what it learned, from
/// a folder with the folders `dirs` and C.EXE at `child`. C.EXE ends with
/// 7, or 8 when its command line starts with a quote, so 71h is the
/// program started, waited for and its exit code read.
fn start_child(test: &str, line: &str, child: &str, dirs: &[&str]) -> u8 {
    start_program(test, line, child, child_program(), dirs)
}

/// `start_child`'s C.EXE: it ends with 7, or 8 when its command line
/// starts with a quote.
fn child_program() -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetCommandLineA", "ExitProcess"])];
    program(BASE, false, imports, &[0; 4], |a, l| {
        a.call(l.import(0))?;
        a.cmp(byte_ptr(eax), b'"' as i32)?;
        a.sete(al)?;
        a.movzx(eax, al)?;
        a.add(eax, 7)?;
        a.push(eax)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

/// `start_child`, with `program_bytes` for C.EXE: T.EXE's exit code is 1
/// for CreateProcessA's TRUE, the wait's result shifted left by one, and
/// the child's exit code shifted left by four.
fn start_program(test: &str, line: &str, child: &str, program_bytes: Vec<u8>, dirs: &[&str]) -> u8 {
    start_program_from(test, "T.EXE", line, child, program_bytes, dirs)
}

/// `start_program`, with T.EXE at `parent_at` and run from the shell by
/// that path, so that its folder needn't be the current one.
fn start_program_from(
    test: &str,
    parent_at: &str,
    line: &str,
    child: &str,
    program_bytes: Vec<u8>,
    dirs: &[&str],
) -> u8 {
    start_programs(test, parent_at, line, vec![(child, program_bytes)], dirs)
}

/// `start_program_from`, with the files `files` (each a path and its
/// bytes) in place of C.EXE.
fn start_programs(
    test: &str,
    parent_at: &str,
    line: &str,
    files: Vec<(&str, Vec<u8>)>,
    dirs: &[&str],
) -> u8 {
    start_programs_in(test, parent_at, line, None, files, dirs)
}

/// `start_programs`, with `directory` as CreateProcessA's
/// lpCurrentDirectory. When CreateProcessA fails, T.EXE ends with the
/// low byte of GetLastError's code instead.
fn start_programs_in(
    test: &str,
    parent_at: &str,
    line: &str,
    directory: Option<&str>,
    files: Vec<(&str, Vec<u8>)>,
    dirs: &[&str],
) -> u8 {
    start_programs_using(test, parent_at, line, directory, 0, files, dirs)
}

/// `start_programs_in`, with a parent that first commits `used` bytes
/// (VirtualAlloc), writes to each of their pages and releases them.
fn start_programs_using(
    test: &str,
    parent_at: &str,
    line: &str,
    directory: Option<&str>,
    used: u32,
    files: Vec<(&str, Vec<u8>)>,
    dirs: &[&str],
) -> u8 {
    let names: &[&str] = &[
        "CreateProcessA",
        "WaitForSingleObject",
        "GetExitCodeProcess",
        "CloseHandle",
        "ExitProcess",
        "GetLastError",
        "VirtualAlloc",
        "VirtualFree",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The command line, STARTUPINFO at 0x40, PROCESS_INFORMATION at 0x90,
    // the exit code at 0xA0, the directory at 0xB0.
    let mut data = line.as_bytes().to_vec();
    assert!(data.len() < 0x40);
    data.resize(0xF0, 0);
    data[0x40] = 68;
    if let Some(directory) = directory {
        assert!(directory.len() < 0x40);
        data[0xB0..0xB0 + directory.len()].copy_from_slice(directory.as_bytes());
    }
    let parent = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        if used > 0 {
            // MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE.
            a.push(4)?;
            a.push(0x3000)?;
            a.push(used as i32)?;
            a.push(0)?;
            a.call(f("VirtualAlloc"))?;
            a.mov(edi, eax)?;
            a.mov(ecx, used / 0x1000)?;
            let mut touch = a.create_label();
            a.set_label(&mut touch)?;
            a.mov(byte_ptr(eax), 1)?;
            a.add(eax, 0x1000)?;
            a.dec(ecx)?;
            a.jnz(touch)?;
            // MEM_RELEASE.
            a.push(0x8000)?;
            a.push(0)?;
            a.push(edi)?;
            a.call(f("VirtualFree"))?;
        }
        a.push(l.at(0x90) as i32)?;
        a.push(l.at(0x40) as i32)?;
        a.push(directory.map_or(0, |_| l.at(0xB0) as i32))?;
        for _ in 0..5 {
            a.push(0)?;
        }
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.call(f("CreateProcessA"))?;
        a.mov(ebx, eax)?;
        let mut started = a.create_label();
        a.test(eax, eax)?;
        a.jnz(started)?;
        a.call(f("GetLastError"))?;
        a.push(eax)?;
        a.call(f("ExitProcess"))?;
        a.set_label(&mut started)?;
        a.push(-1)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("WaitForSingleObject"))?;
        a.shl(eax, 1)?;
        a.or(ebx, eax)?;
        a.push(l.at(0xA0) as i32)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("GetExitCodeProcess"))?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("CloseHandle"))?;
        a.push(dword_ptr(l.at(0x94)))?;
        a.call(f("CloseHandle"))?;
        // 1 for CreateProcessA, the wait's result above it, and the
        // child's exit code in the high nibble.
        a.mov(eax, dword_ptr(l.at(0xA0)))?;
        a.shl(eax, 4)?;
        a.or(eax, ebx)?;
        a.push(eax)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let base = scratch(test, &[]);
    for dir in dirs {
        fs::create_dir_all(base.join(dir)).unwrap();
    }
    for (at, bytes) in [(parent_at, parent)].into_iter().chain(files) {
        let file = base.join(at.replace('\\', "/"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable(parent_at, None));
    assert!(run_to_exit(&mut cpu, 200), "{}", printed(&cpu));
    assert!(!cpu.bus.win32.active());
    cpu.errorlevel
}

#[test]
fn a_program_starts_another_and_waits_for_its_exit_code() {
    let code = start_child("child_process", "C.EXE an argument", "C.EXE", &[]);
    assert_eq!(code, 0x71);
}

/// CreateProcessA of a Windows 3.1 program, which Windows 98 runs as a
/// task of its 16-bit system: it succeeds, the process handle is
/// signaled when the task ends, and GetExitCodeProcess gives the task's
/// exit code. The child ends with 7 when its command tail is the line's
/// arguments, " an argument", else 9; so 71h.
#[test]
fn a_program_starts_a_windows_3_1_program_and_waits_for_it() {
    let mut code = win16::Code::new();
    code.emit(&[
        0x26, 0xA0, 0x80, 0x00, // mov al,es:[80h]: the tail's length
        0x3C, 0x0C, // cmp al,12
        0xB0, 0x07, // mov al,7
        0x74, 0x02, // je end
        0xB0, 0x09, // mov al,9
    ])
    .exit_al();
    let child = win16::program(&code, win16::CODE);
    let code = start_program("child_win16", "C.EXE an argument", "C.EXE", child, &[]);
    assert_eq!(code, 0x71);
}

/// CreateProcessA of a DOS program, which Windows 98 runs in a DOS box:
/// it succeeds, the process handle is signaled when the program ends,
/// and GetExitCodeProcess gives its exit code. The child (a COM file)
/// ends with 7 when its command tail is the line's arguments, " an
/// argument", else 9; so 71h.
#[test]
fn a_program_starts_a_dos_program_and_waits_for_it() {
    let child = vec![
        0xA0, 0x80, 0x00, // mov al,[80h]: the tail's length
        0x3C, 0x0C, // cmp al,12
        0xB0, 0x07, // mov al,7
        0x74, 0x02, // je end
        0xB0, 0x09, // mov al,9
        0xB4, 0x4C, 0xCD, 0x21, // end: mov ah,4Ch; int 21h
    ];
    let code = start_program("child_dos", "C.COM an argument", "C.COM", child, &[]);
    assert_eq!(code, 0x71);
}

/// SHARE's installation check (INT 2Fh AX=1000h) from a DOS program
/// Windows started: installed, AL=FFh, as in a DOS box of Windows 98 SE,
/// whose VSHARE keeps the locks. The child ends with 7 for FFh, else 9.
#[test]
fn a_dos_program_windows_started_finds_share() {
    let child = vec![
        0xB8, 0x00, 0x10, // mov ax,1000h
        0xCD, 0x2F, // int 2Fh
        0x3C, 0xFF, // cmp al,0FFh
        0xB0, 0x07, // mov al,7
        0x74, 0x02, // je end
        0xB0, 0x09, // mov al,9
        0xB4, 0x4C, 0xCD, 0x21, // end: mov ah,4Ch; int 21h
    ];
    let code = start_program("child_dos_share", "C.COM", "C.COM", child, &[]);
    assert_eq!(code, 0x71);
}

/// CreateProcessA of a batch file: Windows 98 runs it with COMMAND.COM
/// /C in a DOS box, and the programs it starts see its arguments. The
/// batch file starts the DOS program D.COM with its first argument,
/// which writes C:\MARK.TXT (`win16::dos_marker`).
#[test]
fn a_program_starts_a_batch_file() {
    let batch = b"@D.COM %1\r\n".to_vec();
    let files = vec![("C.BAT", batch), ("D.COM", win16::dos_marker())];
    let code = start_programs("child_batch", "T.EXE", "C.BAT ARG", files, &[]);
    let base = PathBuf::from("target/test_win32/child_batch");
    // CreateProcessA's TRUE and the wait's WAIT_OBJECT_0.
    assert_eq!(code & 0x0F, 0x01);
    let written = fs::read(base.join("MARK.TXT")).unwrap();
    assert_eq!(&written[2..], b" ARG");
}

/// CreateProcessA of a PIF: Windows 98 runs the program the PIF names,
/// in the PIF's working folder, with the parameters of its 386 enhanced
/// record in place of those of its basic section (as Wine's winevdm
/// reads them). The program, a batch file named without a folder, is
/// found in the PIF's folder, and the DOS program it starts writes
/// MARK.TXT in its current folder with its command tail.
#[test]
fn a_program_starts_a_pif() {
    let pif = win16::pif("Z.BAT", "C:\\GAME\\RUN", "/B", "/E");
    let files = vec![
        ("GAME\\Z.PIF", pif),
        ("GAME\\Z.BAT", b"@C:\\GAME\\MARK.COM %1\r\n".to_vec()),
        ("GAME\\MARK.COM", win16::dos_folder_marker()),
    ];
    let line = "C:\\GAME\\Z.PIF";
    let code = start_programs("child_pif", "T.EXE", line, files, &["GAME/RUN"]);
    // CreateProcessA's TRUE and the wait's WAIT_OBJECT_0.
    assert_eq!(code & 0x0F, 0x01);
    let base = PathBuf::from("target/test_win32/child_pif");
    let written = fs::read(base.join("GAME/RUN/MARK.TXT")).unwrap();
    assert_eq!(written, b" /E");
}

/// CreateProcessA with lpCurrentDirectory starts a DOS program in that
/// folder, and fails with ERROR_DIRECTORY for a folder that isn't
/// there.
#[test]
fn a_dos_program_starts_in_the_current_directory_it_is_given() {
    let files = vec![("MARK.COM", win16::dos_folder_marker())];
    let line = "C:\\MARK.COM X";
    let sub = Some("C:\\SUB");
    let code = start_programs_in("child_dos_dir", "T.EXE", line, sub, files, &["SUB"]);
    // 5 from the program, WAIT_OBJECT_0 and TRUE.
    assert_eq!(code, 0x51);
    let base = PathBuf::from("target/test_win32/child_dos_dir");
    assert_eq!(fs::read(base.join("SUB/MARK.TXT")).unwrap(), b" X");
    assert!(!base.join("MARK.TXT").exists());
    let files = vec![("MARK.COM", win16::dos_folder_marker())];
    let none = Some("C:\\NONE");
    let code = start_programs_in("child_dos_no_dir", "T.EXE", line, none, files, &[]);
    // ERROR_DIRECTORY's low byte (267, 10Bh).
    assert_eq!(code, 0x0B);
}

/// CreateProcessA of a Windows program with lpCurrentDirectory: a folder
/// that is there lets it start as without one (#1611: it starts in its
/// parent's folder for now), and one that isn't fails with
/// ERROR_DIRECTORY before the program is looked at, for a Win32 and a
/// Windows 3.1 child alike, as Windows 98's CreateProcessA does.
#[test]
fn a_windows_program_given_a_missing_current_directory_does_not_start() {
    let line = "C.EXE an argument";
    let sub = Some("C:\\SUB");
    let files = vec![("C.EXE", child_program())];
    let code = start_programs_in("child_win32_dir", "T.EXE", line, sub, files, &["SUB"]);
    assert_eq!(code, 0x71);
    let none = Some("C:\\NONE");
    let files = vec![("C.EXE", child_program())];
    let code = start_programs_in("child_win32_no_dir", "T.EXE", line, none, files, &[]);
    // ERROR_DIRECTORY's low byte (267, 10Bh).
    assert_eq!(code, 0x0B);
    let mut code = win16::Code::new();
    code.emit(&[0xB0, 0x07]).exit_al(); // mov al,7
    let files = vec![("C.EXE", win16::program(&code, win16::CODE))];
    let code = start_programs_in("child_win16_no_dir", "T.EXE", line, none, files, &[]);
    assert_eq!(code, 0x0B);
}

/// A DOS program (a COM file) that changes what Windows 98 keeps apart
/// for each DOS machine and leaves it so: the FPU's control word, the
/// mouse driver's event handler, the master PIC's mask (IRQ 6 masked),
/// the timer's rate (1000 Hz) and DOS's memory strategy. It counts down
/// for a while, then ends with 7.
fn dos_machine_changer() -> Vec<u8> {
    let mut code = vec![
        0xDB, 0xE3, // fninit
        0xD9, 0x2E, 0x00, 0x00, // fldcw [cw]
        0xB8, 0x0C, 0x00, // mov ax,000Ch
        0xB9, 0x7F, 0x00, // mov cx,007Fh
        0x0E, 0x07, // push cs; pop es
        0xBA, 0x00, 0x00, // mov dx,handler
        0xCD, 0x33, // int 33h
        0xE4, 0x21, // in al,21h
        0x0C, 0x40, // or al,40h
        0xE6, 0x21, // out 21h,al
        0xB0, 0x36, // mov al,36h
        0xE6, 0x43, // out 43h,al
        0xB8, 0xA9, 0x04, // mov ax,1193
        0xE6, 0x40, // out 40h,al
        0x88, 0xE0, // mov al,ah
        0xE6, 0x40, // out 40h,al
        0xB8, 0x01, 0x58, // mov ax,5801h
        0xBB, 0x02, 0x00, // mov bx,0002h: last fit
        0xCD, 0x21, // int 21h
        0xBB, 0x04, 0x00, // mov bx,4
        0xB9, 0xFF, 0xFF, // outer: mov cx,0FFFFh
        0xE2, 0xFE, // inner: loop inner
        0x4B, // dec bx
        0x75, 0xF8, // jnz outer
        0xB8, 0x07, 0x4C, // mov ax,4C07h
        0xCD, 0x21, // int 21h
    ];
    let handler = 0x100 + code.len() as u16;
    code.push(0xCB); // retf
    let cw = 0x100 + code.len() as u16;
    code.extend_from_slice(&0x0F7Fu16.to_le_bytes());
    code[4..6].copy_from_slice(&cw.to_le_bytes());
    code[15..17].copy_from_slice(&handler.to_le_bytes());
    code
}

/// T.EXE sets the FPU's control word to 027Fh, starts C.COM
/// (`dos_machine_changer`) with CreateProcessA, waits for it and ends
/// with 1 for CreateProcessA's TRUE, the wait's result shifted left by
/// one, 8 if its control word changed, and the child's exit code
/// shifted left by four: 71h. With `reload`, a state saved while C.COM
/// runs is loaded once the run has ended, and runs to the end again.
/// Each run checks what C.COM changed when it has ended.
fn run_dos_machine_changer(test: &str, reload: bool) {
    const CW: u16 = 0x027F;
    let names: &[&str] = &[
        "CreateProcessA",
        "WaitForSingleObject",
        "GetExitCodeProcess",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The command line, STARTUPINFO at 0x40, PROCESS_INFORMATION at 0x90,
    // the exit code at 0xA0, the control words at 0xA4 and 0xA6.
    let mut data = b"C.COM".to_vec();
    data.resize(0xB0, 0);
    data[0x40] = 68;
    data[0xA4..0xA6].copy_from_slice(&CW.to_le_bytes());
    let parent = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.fldcw(word_ptr(l.at(0xA4)))?;
        a.push(l.at(0x90) as i32)?;
        a.push(l.at(0x40) as i32)?;
        for _ in 0..6 {
            a.push(0)?;
        }
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.call(f("CreateProcessA"))?;
        a.mov(ebx, eax)?;
        a.push(-1)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("WaitForSingleObject"))?;
        a.shl(eax, 1)?;
        a.or(ebx, eax)?;
        a.push(l.at(0xA0) as i32)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("GetExitCodeProcess"))?;
        a.fnstcw(word_ptr(l.at(0xA6)))?;
        a.cmp(word_ptr(l.at(0xA6)), CW as i32)?;
        a.setne(al)?;
        a.movzx(eax, al)?;
        a.shl(eax, 3)?;
        a.or(ebx, eax)?;
        a.mov(eax, dword_ptr(l.at(0xA0)))?;
        a.shl(eax, 4)?;
        a.or(eax, ebx)?;
        a.push(eax)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let files = [("T.EXE", parent), ("C.COM", dos_machine_changer())];
    let mut cpu = machine_with(test, &files);
    let seen = std::rc::Rc::new(std::cell::Cell::new((false, false)));
    let hook = seen.clone();
    cpu.bus.log_hook = Some(Box::new(move |line: &str| {
        let (started, ended) = hook.get();
        hook.set((
            started || line.contains("C.COM starts"),
            ended || line.contains("C.COM ended with exit code 7"),
        ));
    }));
    let before = (
        cpu.bus.pic.master.imr,
        cpu.bus.pit0.reload(),
        cpu.bus.mouse.callback_cs,
        cpu.alloc_strategy,
    );
    // Runs until C.COM has ended, then checks what it changed is back,
    // then runs to the end: T.EXE's exit code.
    let finish = |cpu: &mut Cpu| {
        let mut batches = 0;
        while !seen.get().1 {
            batches += 1;
            assert!(batches < 2_000_000, "C.COM didn't end: {}", printed(cpu));
            cpu.bus.start_batch(cpu.bus.clock.icount + 1);
            run_batch(cpu, &mut NoHook, false);
        }
        let after = (
            cpu.bus.pic.master.imr,
            cpu.bus.pit0.reload(),
            cpu.bus.mouse.callback_cs,
            cpu.alloc_strategy,
        );
        assert_eq!(after, before, "the machine as C.COM left it");
        assert!(run_to_exit(cpu, 200), "{}", printed(cpu));
        cpu.errorlevel
    };
    // Up to C.COM's count.
    while !seen.get().0 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 1_000);
        run_batch(&mut cpu, &mut NoHook, false);
    }
    cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
    run_batch(&mut cpu, &mut NoHook, false);
    assert!(!seen.get().1, "C.COM ended before the state");
    let state = reload.then(|| rust_dos::savestate::machine::save(&cpu));
    assert_eq!(finish(&mut cpu), 0x71);
    if let Some(state) = state {
        rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
        seen.set((true, false));
        assert_eq!(finish(&mut cpu), 0x71, "after the load");
    }
}

/// What a DOS program changes of the machine that Windows 98 keeps for
/// its DOS machine alone is as it was for the program that started it
/// when it ends: the thread's FPU, the PIC's masks, the timer's rate,
/// the mouse driver's event handler and DOS's memory strategy.
#[test]
fn a_dos_program_leaves_the_machine_as_it_found_it() {
    run_dos_machine_changer("dos_machine", false);
}

/// A state saved while a DOS program a Windows program started runs
/// loads with it running, and it ends as it would have.
#[test]
fn a_state_saved_while_a_dos_program_runs_goes_on_with_it() {
    run_dos_machine_changer("dos_machine_state", true);
}

/// A DOS program that asks the XMS driver for its free memory (function
/// 88h, as MEM /C does) and writes the largest free block and the total
/// free, in KB, to XMS.BIN: exit code 5, or 6 if there is no XMS driver
/// or the file can't be made.
fn xms_reporter() -> Vec<u8> {
    const NAME: u16 = 0x0180;
    const FREE: u16 = 0x0190;
    const ENTRY: u16 = 0x01A0;
    let assemble = || -> Result<Vec<u8>, IcedError> {
        let mut a = CodeAssembler::new(16)?;
        let mut fail = a.create_label();
        a.mov(ax, 0x4300)?;
        a.int(0x2F)?;
        a.cmp(al, 0x80)?;
        a.jne(fail)?;
        a.mov(ax, 0x4310)?;
        a.int(0x2F)?;
        a.mov(word_ptr(ENTRY), bx)?;
        a.mov(word_ptr(ENTRY + 2), es)?;
        a.mov(ah, 0x88)?;
        // call far [ENTRY]
        let [lo, hi] = ENTRY.to_le_bytes();
        a.db(&[0xFF, 0x1E, lo, hi])?;
        a.mov(dword_ptr(FREE), eax)?;
        a.mov(dword_ptr(FREE + 4), edx)?;
        a.mov(ah, 0x3C)?;
        a.xor(cx, cx)?;
        a.mov(dx, NAME as u32)?;
        a.int(0x21)?;
        a.jc(fail)?;
        a.mov(bx, ax)?;
        a.mov(ah, 0x40)?;
        a.mov(cx, 8)?;
        a.mov(dx, FREE as u32)?;
        a.int(0x21)?;
        a.mov(ah, 0x3E)?;
        a.int(0x21)?;
        a.mov(ax, 0x4C05)?;
        a.int(0x21)?;
        a.set_label(&mut fail)?;
        a.mov(ax, 0x4C06)?;
        a.int(0x21)?;
        a.assemble(0x100)
    };
    let mut code = assemble().unwrap();
    assert!(code.len() <= (NAME - 0x100) as usize);
    code.resize((NAME - 0x100) as usize, 0x90);
    code.extend_from_slice(b"XMS.BIN\0");
    code
}

/// The largest free block of XMS and the XMS free, in KB, that a DOS
/// program a Windows program starts finds, after the Windows program
/// used and released `used` bytes of memory.
fn xms_free_after(test: &str, used: u32) -> (u32, u32) {
    let files = vec![("XMS.COM", xms_reporter())];
    let code = start_programs_using(test, "T.EXE", "C:\\XMS.COM", None, used, files, &[]);
    // 5 from the program, WAIT_OBJECT_0 and TRUE.
    assert_eq!(code, 0x51);
    let base = PathBuf::from("target/test_win32").join(test);
    let report = fs::read(base.join("XMS.BIN")).unwrap();
    let word = |at: usize| u32::from_le_bytes(report[at..at + 4].try_into().unwrap());
    (word(0), word(4))
}

/// A DOS program a Windows program starts gets the memory the Windows
/// programs have free as XMS, as in a DOS box of Windows 98, where the
/// VMM gives it from the memory the system has: memory a Windows program
/// used and gave back counts as well as memory never used. 4 MB used and
/// released before CreateProcessA leaves the XMS the DOS program finds
/// as it was without them (a page table or two of the system's may
/// stay).
#[test]
fn a_dos_program_gets_the_memory_windows_programs_gave_back_as_xms() {
    let (largest, total) = xms_free_after("dos_xms_unused", 0);
    assert!(largest >= 8 * 1024, "only {largest} KB of XMS");
    let (largest_after, total_after) = xms_free_after("dos_xms_given_back", 0x40_0000);
    assert!(
        largest_after + 64 >= largest,
        "{largest_after} KB, {largest} KB before"
    );
    assert!(
        total_after + 64 >= total,
        "{total_after} KB, {total} KB before"
    );
}

/// The pages a Windows program keeps while a DOS program it starts runs
/// stay its own, with their bytes, wherever the system put them to lend
/// the memory under them (`memory::compact`): T.EXE fills a view of a
/// mapping of the swap file and, above 2 MB it touches and releases, a
/// block it may run code in, each page with its address, and calls a
/// function in that block. It then starts XMS.COM (`xms_reporter`),
/// waits for it, and ends with 1 for CreateProcessA's TRUE, 2 if the
/// block's pages read back right, 4 if the view's do, 8 if the function
/// returns what it did, and the child's exit code shifted left by four:
/// 5Fh. The XMS the child finds is what it finds when no memory was used
/// and released, less what T.EXE still holds: the block moved down into
/// the pages released, which the DOS program got.
#[test]
fn a_programs_pages_read_back_after_a_dos_program_got_the_memory_under_them() {
    const RELEASED: i32 = 0x20_0000;
    const KEPT: i32 = 0x1_0000;
    const RESULT: i32 = 0x1234_5678;
    let names: &[&str] = &[
        "CreateFileMappingA",
        "MapViewOfFile",
        "VirtualAlloc",
        "VirtualFree",
        "CreateProcessA",
        "WaitForSingleObject",
        "GetExitCodeProcess",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The command line, STARTUPINFO at 0x40, PROCESS_INFORMATION at 0x90,
    // the exit code at 0xA0, the view's address at 0xB0 and the block's
    // at 0xB4.
    let mut data = b"C:\\XMS.COM".to_vec();
    data.resize(0xC0, 0);
    data[0x40] = 68;
    let parent = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        // Each of the `KEPT / 4096` pages from eax on gets its address.
        let fill = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.mov(ecx, KEPT as u32 / 0x1000)?;
            let mut page = a.create_label();
            a.set_label(&mut page)?;
            a.mov(dword_ptr(eax), eax)?;
            a.add(eax, 0x1000)?;
            a.dec(ecx)?;
            a.jnz(page)
        };
        // `bit` in ebx if each of those pages from eax on still has it.
        let check = |a: &mut CodeAssembler, bit: u32| -> Result<(), IcedError> {
            a.mov(edx, bit)?;
            a.mov(ecx, KEPT as u32 / 0x1000)?;
            let mut page = a.create_label();
            let mut same = a.create_label();
            a.set_label(&mut page)?;
            a.cmp(dword_ptr(eax), eax)?;
            a.je(same)?;
            a.xor(edx, edx)?;
            a.set_label(&mut same)?;
            a.add(eax, 0x1000)?;
            a.dec(ecx)?;
            a.jnz(page)?;
            a.or(ebx, edx)
        };
        // A mapping of the swap file (PAGE_READWRITE), its view
        // (FILE_MAP_WRITE), filled.
        a.push(0)?;
        a.push(KEPT)?;
        a.push(0)?;
        a.push(4)?;
        a.push(0)?;
        a.push(-1)?;
        a.call(f("CreateFileMappingA"))?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(2)?;
        a.push(eax)?;
        a.call(f("MapViewOfFile"))?;
        a.mov(dword_ptr(l.at(0xB0)), eax)?;
        fill(a)?;
        // The memory released later: MEM_COMMIT | MEM_RESERVE,
        // PAGE_READWRITE, each page touched.
        a.push(4)?;
        a.push(0x3000)?;
        a.push(RELEASED)?;
        a.push(0)?;
        a.call(f("VirtualAlloc"))?;
        a.mov(edi, eax)?;
        a.mov(ecx, RELEASED as u32 / 0x1000)?;
        let mut touch = a.create_label();
        a.set_label(&mut touch)?;
        a.mov(byte_ptr(eax), 1)?;
        a.add(eax, 0x1000)?;
        a.dec(ecx)?;
        a.jnz(touch)?;
        // The block kept, PAGE_EXECUTE_READWRITE, filled, with
        // `mov eax,RESULT; ret` in its last page, which runs once.
        a.push(0x40)?;
        a.push(0x3000)?;
        a.push(KEPT)?;
        a.push(0)?;
        a.call(f("VirtualAlloc"))?;
        a.mov(dword_ptr(l.at(0xB4)), eax)?;
        fill(a)?;
        a.mov(esi, dword_ptr(l.at(0xB4)))?;
        a.add(esi, KEPT - 0x1000 + 0x100)?;
        let [r0, r1, r2, r3] = RESULT.to_le_bytes();
        a.mov(dword_ptr(esi), u32::from_le_bytes([0xB8, r0, r1, r2]))?;
        a.mov(dword_ptr(esi + 4), u32::from_le_bytes([r3, 0xC3, 0, 0]))?;
        a.call(esi)?;
        // MEM_RELEASE.
        a.push(0x8000)?;
        a.push(0)?;
        a.push(edi)?;
        a.call(f("VirtualFree"))?;
        a.push(l.at(0x90) as i32)?;
        a.push(l.at(0x40) as i32)?;
        for _ in 0..6 {
            a.push(0)?;
        }
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.call(f("CreateProcessA"))?;
        a.mov(ebx, eax)?;
        a.push(-1)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("WaitForSingleObject"))?;
        a.push(l.at(0xA0) as i32)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("GetExitCodeProcess"))?;
        a.mov(eax, dword_ptr(l.at(0xB4)))?;
        check(a, 2)?;
        a.mov(eax, dword_ptr(l.at(0xB0)))?;
        check(a, 4)?;
        a.mov(esi, dword_ptr(l.at(0xB4)))?;
        a.add(esi, KEPT - 0x1000 + 0x100)?;
        a.call(esi)?;
        a.cmp(eax, RESULT)?;
        a.sete(al)?;
        a.movzx(eax, al)?;
        a.shl(eax, 3)?;
        a.or(ebx, eax)?;
        a.mov(eax, dword_ptr(l.at(0xA0)))?;
        a.shl(eax, 4)?;
        a.or(eax, ebx)?;
        a.push(eax)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let test = "dos_xms_pages_kept";
    let base = scratch(test, &[]);
    fs::write(base.join("T.EXE"), parent).unwrap();
    fs::write(base.join("XMS.COM"), xms_reporter()).unwrap();
    let mut cpu = Cpu::new(base.clone());
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(run_to_exit(&mut cpu, 200), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0x5F);
    let report = fs::read(base.join("XMS.BIN")).unwrap();
    let total = u32::from_le_bytes(report[4..8].try_into().unwrap());
    let (_, before) = xms_free_after("dos_xms_pages_kept_unused", 0);
    // The view, the block and a page table or two.
    assert!(total + 256 >= before, "{total} KB, {before} KB without");
}

/// A DPMI client (a 16-bit COM file) that asks the host for its free
/// memory (INT 31h AX=0500h) and a block of `size` bytes (0501h), writes
/// the block's offset XOR 5A5A5A5Ah into the first dword of each of its
/// pages, reads them all back, and writes the 8 bytes at offset
/// `size - 3000h` of the block to VM.BIN through DOS (INT 21h AH=40h,
/// which the host translates). Exit code 5; 6 if it can't become a
/// client, 7 if the largest free block is smaller than `size`, 8 if the
/// block can't be had, 9 if a selector can't, 0Ah if a page reads back
/// wrong, 0Bh if the file can't be written.
fn dpmi_block_filler(size: u32) -> Vec<u8> {
    const ENTRY: u32 = 0x1F00;
    const INFO: u32 = 0x1F10;
    const BLOCK: u32 = 0x1F40;
    const NAME: u32 = 0x1F50;
    const OFF: u32 = 0x3000;
    let assemble = || -> Result<Vec<u8>, IcedError> {
        let mut a = CodeAssembler::new(16)?;
        let mut fails: Vec<CodeLabel> = (6..=0xB).map(|_| a.create_label()).collect();
        a.push(cs)?;
        a.pop(es)?;
        a.mov(bx, 0x1000)?;
        a.mov(ah, 0x4A)?;
        a.int(0x21)?;
        a.mov(ax, 0x1687)?;
        a.int(0x2F)?;
        a.test(ax, ax)?;
        a.jnz(fails[0])?;
        a.mov(word_ptr(ENTRY), di)?;
        a.mov(word_ptr(ENTRY + 2), es)?;
        a.mov(bx, si)?;
        a.mov(ah, 0x48)?;
        a.int(0x21)?;
        a.jc(fails[0])?;
        a.mov(es, ax)?;
        a.xor(ax, ax)?;
        // call far [ENTRY]: a 16-bit client.
        a.db(&[0xFF, 0x1E])?;
        a.dw(&[ENTRY as u16])?;
        a.jc(fails[0])?;
        // The free memory.
        a.push(ds)?;
        a.pop(es)?;
        a.mov(di, INFO)?;
        a.mov(ax, 0x0500)?;
        a.int(0x31)?;
        a.cmp(dword_ptr(INFO), size)?;
        a.jb(fails[1])?;
        // The block.
        a.mov(bx, size >> 16)?;
        a.mov(cx, size & 0xFFFF)?;
        a.mov(ax, 0x0501)?;
        a.int(0x31)?;
        a.jc(fails[2])?;
        a.mov(word_ptr(BLOCK), cx)?;
        a.mov(word_ptr(BLOCK + 2), bx)?;
        // A selector for all of it, in SI.
        a.xor(ax, ax)?;
        a.mov(cx, 1)?;
        a.int(0x31)?;
        a.jc(fails[3])?;
        a.mov(si, ax)?;
        a.mov(bx, si)?;
        a.mov(cx, word_ptr(BLOCK + 2))?;
        a.mov(dx, word_ptr(BLOCK))?;
        a.mov(ax, 0x0007)?;
        a.int(0x31)?;
        a.jc(fails[3])?;
        a.mov(bx, si)?;
        a.mov(cx, 0xFFFF)?;
        a.mov(dx, 0xFFFF)?;
        a.mov(ax, 0x0008)?;
        a.int(0x31)?;
        a.jc(fails[3])?;
        // Each page's first dword, then each read back.
        a.push(ds)?;
        a.mov(ds, si)?;
        a.xor(edi, edi)?;
        a.mov(ecx, size / 0x1000)?;
        let mut fill = a.create_label();
        a.set_label(&mut fill)?;
        a.mov(eax, edi)?;
        a.xor(eax, 0x5A5A_5A5A)?;
        a.mov(dword_ptr(edi), eax)?;
        a.add(edi, 0x1000)?;
        a.dec(ecx)?;
        a.jnz(fill)?;
        a.xor(edi, edi)?;
        a.mov(ecx, size / 0x1000)?;
        let mut check = a.create_label();
        let mut wrong = a.create_label();
        a.set_label(&mut check)?;
        a.mov(eax, edi)?;
        a.xor(eax, 0x5A5A_5A5A)?;
        a.cmp(dword_ptr(edi), eax)?;
        a.jne(wrong)?;
        a.add(edi, 0x1000)?;
        a.dec(ecx)?;
        a.jnz(check)?;
        a.pop(ds)?;
        // VM.BIN, its handle in BP.
        a.mov(ah, 0x3C)?;
        a.xor(cx, cx)?;
        a.mov(dx, NAME)?;
        a.int(0x21)?;
        a.jc(fails[5])?;
        a.mov(bp, ax)?;
        // The selector's base at the bytes to write.
        a.mov(eax, dword_ptr(BLOCK))?;
        a.add(eax, size - OFF)?;
        a.mov(dx, ax)?;
        a.shr(eax, 16)?;
        a.mov(cx, ax)?;
        a.mov(bx, si)?;
        a.mov(ax, 0x0007)?;
        a.int(0x31)?;
        a.push(ds)?;
        a.mov(ds, si)?;
        a.mov(bx, bp)?;
        a.mov(cx, 8)?;
        a.xor(dx, dx)?;
        a.mov(ah, 0x40)?;
        a.int(0x21)?;
        a.pop(ds)?;
        a.jc(fails[5])?;
        a.mov(bx, bp)?;
        a.mov(ah, 0x3E)?;
        a.int(0x21)?;
        a.mov(ax, 0x4C05)?;
        a.int(0x21)?;
        a.set_label(&mut wrong)?;
        a.pop(ds)?;
        a.mov(ax, 0x4C0A)?;
        a.int(0x21)?;
        for (code, label) in (6u32..=0xB).zip(fails.iter_mut()) {
            a.set_label(label)?;
            a.mov(ax, 0x4C00 | code)?;
            a.int(0x21)?;
        }
        a.assemble(0x100)
    };
    let mut code = assemble().unwrap();
    assert!(code.len() <= (ENTRY - 0x100) as usize);
    code.resize((NAME - 0x100) as usize, 0);
    code.extend_from_slice(b"VM.BIN\0");
    code
}

/// Run `dpmi_block_filler` of `size` bytes from a PIF that gives its DOS
/// machine `dpmi_kb` KB of DPMI memory (0 for Auto), started by a Windows
/// program: T.EXE's exit code, and VM.BIN.
fn run_dpmi_block_filler(test: &str, size: u32, dpmi_kb: u16) -> (u8, Option<Vec<u8>>) {
    let mut pif = win16::pif("VM.COM", "C:\\GAME", "", "");
    // The Windows 95 record's DPMI memory, at 1A8h in its data.
    pif[0x21B + 0x1A8..0x21B + 0x1AA].copy_from_slice(&dpmi_kb.to_le_bytes());
    let files = vec![("GAME\\VM.PIF", pif), ("GAME\\VM.COM", dpmi_block_filler(size))];
    let code = start_programs(test, "T.EXE", "C:\\GAME\\VM.PIF", files, &[]);
    let base = PathBuf::from("target/test_win32").join(test);
    (code, fs::read(base.join("GAME/VM.BIN")).ok())
}

/// A DOS program started through a PIF that gives its DOS machine 32 MB
/// of DPMI memory gets a 24 MB block on a 16 MB machine, as on Windows
/// 98, whose VMM pages a DOS machine's DPMI memory to the swap file up
/// to the PIF's limit: Redguard's launcher starts the game so, and the
/// game asks for about 45 MB on a 32 MB machine. Every page holds what
/// was written to it, though most went to the page file and came back,
/// and DOS writes the bytes of a page near the end of the block.
#[test]
fn a_dos_program_gets_the_dpmi_memory_its_pif_allows_past_the_machines() {
    const SIZE: u32 = 0x180_0000;
    let (code, written) = run_dpmi_block_filler("dos_dpmi_virtual", SIZE, 0x8000);
    // 5 from the program, WAIT_OBJECT_0 and TRUE.
    assert_eq!(code, 0x51);
    let mut expected = ((SIZE - 0x3000) ^ 0x5A5A_5A5A).to_le_bytes().to_vec();
    expected.extend_from_slice(&[0; 4]);
    assert_eq!(written.unwrap(), expected);
}

/// With its PIF's DPMI memory on Auto, a DOS program gets the memory
/// that is free as it is: no 24 MB block on a 16 MB machine (7, the
/// largest free block is smaller).
#[test]
fn a_dos_program_whose_pif_has_auto_dpmi_memory_gets_what_is_free() {
    let (code, _) = run_dpmi_block_filler("dos_dpmi_auto", 0x180_0000, 0);
    assert_eq!(code, 0x71);
}

#[test]
fn win_exec_starts_a_program_or_says_why_not() {
    let child = {
        let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["ExitProcess"])];
        program(BASE, false, imports, &[0; 4], |a, l| {
            a.push(0)?;
            a.call(l.import(0))?;
            a.int3()
        })
    };
    let names: &[&str] = &["WinExec", "Sleep", "ExitProcess"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = b"C.EXE an argument ".to_vec();
    data.resize(0x20, 0);
    data.extend_from_slice(b"NONE.EXE ");
    data.resize(0x40, 0);
    let parent = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        // 33 for the program started, 2 for the one not found.
        a.push(1)?;
        a.push(l.at(0) as i32)?;
        a.call(f("WinExec"))?;
        a.cmp(eax, 33)?;
        a.sete(bl)?;
        a.push(1)?;
        a.push(l.at(0x20) as i32)?;
        a.call(f("WinExec"))?;
        a.cmp(eax, 2)?;
        a.sete(al)?;
        a.shl(al, 1)?;
        a.or(bl, al)?;
        // The child ends before the parent.
        a.push(100)?;
        a.call(f("Sleep"))?;
        a.movzx(eax, bl)?;
        a.push(eax)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let mut cpu = Cpu::new(scratch("win_exec", &[("T.EXE", parent), ("C.EXE", child)]));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(run_to_exit(&mut cpu, 200), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 3, "{}", printed(&cpu));
}

/// LoadModule, which Windows 95 and 98 export and Smacker's UPX-packed
/// SMACKW32.DLL imports: a name without an extension is a program's
/// (C, for C.EXE), the child's command line is its path, a space and
/// the LOADPARMS32's Pascal string, unquoted when the path has a space
/// in it, its environment is the block's and its STARTUPINFOA has the
/// show command at lpCmdShow. Over 31 for a program started, 2 for one
/// not found.
#[test]
fn load_module_starts_a_program_or_says_why_not() {
    let child = {
        let names: &[&str] = &["GetStdHandle", "GetCommandLineA", "lstrlenA", "WriteFile"];
        let more: &[&str] = &["ExitProcess", "GetEnvironmentStringsA", "GetStartupInfoA"];
        let names = [names, more].concat();
        let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &names)];
        // The count WriteFile writes at 0, the STARTUPINFOA at 4 and the
        // text that shows its flags and show command at 0x48.
        program(BASE, false, imports, &[0; 0x50], |a, l| {
            a.push(STD_OUTPUT_HANDLE)?;
            a.call(l.import(0))?;
            a.mov(ebx, eax)?;
            // The command line, then the environment's first string.
            for get in [1, 5] {
                a.call(l.import(get))?;
                a.mov(esi, eax)?;
                a.push(eax)?;
                a.call(l.import(2))?;
                a.push(0)?;
                a.push(l.at(0) as i32)?;
                a.push(eax)?;
                a.push(esi)?;
                a.push(ebx)?;
                a.call(l.import(3))?;
            }
            // "S", then dwFlags' low byte and wShowWindow as digits.
            a.push(l.at(4) as i32)?;
            a.call(l.import(6))?;
            a.mov(byte_ptr(l.at(0x48)), b'S' as i32)?;
            for (field, at) in [(44, 0x49), (48, 0x4A)] {
                a.mov(al, byte_ptr(l.at(4 + field)))?;
                a.add(al, b'0' as i32)?;
                a.mov(byte_ptr(l.at(at)), al)?;
            }
            a.push(0)?;
            a.push(l.at(0) as i32)?;
            a.push(3)?;
            a.push(l.at(0x48) as i32)?;
            a.push(ebx)?;
            a.call(l.import(3))?;
            a.push(0)?;
            a.call(l.import(4))?;
            a.int3()
        })
    };
    let names: &[&str] = &["LoadModule", "Sleep", "ExitProcess"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The names at 0, 0x10 and 0x48, LOADPARMS32 at 0x20, the arguments
    // at 0x30, the show command at 0x40 and the environment at 0x58.
    let mut data = b"C".to_vec();
    data.resize(0x10, 0);
    data.extend_from_slice(b"NONE");
    data.resize(0x40, 0);
    data[0x30] = 11;
    data[0x31..0x3C].copy_from_slice(b"an argument");
    // SW_SHOWMINNOACTIVE, 7.
    data.extend_from_slice(&[2, 0, 7, 0]);
    data.resize(0x48, 0);
    data.extend_from_slice(b"SUB DIR\\D");
    data.resize(0x58, 0);
    data.extend_from_slice(b"LM=1\0\0");
    data.resize(0x60, 0);
    let parent = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        for (field, value) in [(0x20, 0x58), (0x24, 0x30), (0x28, 0x40)] {
            a.mov(dword_ptr(l.at(field)), l.at(value) as i32)?;
        }
        a.xor(ebx, ebx)?;
        // Bit 0 and 1 for C and SUB DIR\D started, 2 for NONE not found.
        for (name, bit) in [(0, 0), (0x48, 1), (0x10, 2)] {
            a.push(l.at(0x20) as i32)?;
            a.push(l.at(name) as i32)?;
            a.call(f("LoadModule"))?;
            if bit < 2 {
                a.cmp(eax, 31)?;
                a.seta(al)?;
            } else {
                a.cmp(eax, 2)?;
                a.sete(al)?;
            }
            a.shl(al, bit)?;
            a.or(bl, al)?;
        }
        // The children end before the parent.
        a.push(100)?;
        a.call(f("Sleep"))?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let files = &[("T.EXE", parent), ("C.EXE", child.clone())];
    let base = scratch("load_module", files);
    fs::create_dir_all(base.join("SUB DIR")).unwrap();
    fs::write(base.join("SUB DIR/D.EXE"), child).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(run_to_exit(&mut cpu, 200), "{}", printed(&cpu));
    let text = printed(&cpu);
    assert_eq!(cpu.errorlevel, 7, "{text}");
    assert!(text.contains("C:\\C.EXE an argument"), "{text}");
    // Given as is, as Wine gives it with the program named.
    assert!(text.contains("C:\\SUB DIR\\D.EXE an argument"), "{text}");
    assert!(!text.contains('"'), "{text}");
    assert_eq!(text.matches("LM=1").count(), 2, "{text}");
    // STARTF_USESHOWWINDOW and the show command from lpCmdShow.
    assert_eq!(text.matches("S17").count(), 2, "{text}");
}

/// A command line naming its program without quotes, in a folder with
/// spaces in its name: the program is found by the line up to each space
/// in turn ("V1.0", "V1.0 GAME\C.EXE"), as Windows finds it, and starts.
/// The folder V1.0 isn't a program, so the search goes on past it. The
/// program gets its name in quotes, as on Windows 98, so 81h, also when
/// blanks come before it.
#[test]
fn an_unquoted_program_path_with_spaces_is_found() {
    let line = "V1.0 GAME\\C.EXE an argument";
    let code = start_child("unquoted_path", line, "V1.0 GAME/C.EXE", &["V1.0"]);
    assert_eq!(code, 0x81);
    let line = " \tV1.0 GAME\\C.EXE an argument";
    let code = start_child("unquoted_path_blanks", line, "V1.0 GAME/C.EXE", &["V1.0"]);
    assert_eq!(code, 0x81);
}

/// A command line naming its program by a relative path, DISK1\C.EXE, as
/// a CD's menu does: Windows looks for it where it looks for a name
/// alone, the starting program's folder first, so a menu on E: starts
/// its setup whatever the current directory is. A path that starts with
/// ".\" is the current directory's alone.
#[test]
fn a_relative_program_path_is_found_beside_the_starting_program() {
    let child = |code| {
        let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["ExitProcess"])];
        program(BASE, false, imports, &[0; 4], |a, l| {
            a.push(code)?;
            a.call(l.import(0))?;
            a.int3()
        })
    };
    // T.EXE in C:\CD, started from C:\, the current directory.
    let start =
        |test, line, at, code| start_program_from(test, "CD\\T.EXE", line, at, child(code), &[]);
    assert_eq!(
        start("relative_path", "DISK1\\C.EXE", "CD\\DISK1\\C.EXE", 7),
        0x71
    );
    // Then the current directory.
    assert_eq!(
        start("relative_path_current", "DISK1\\C.EXE", "DISK1\\C.EXE", 5),
        0x51
    );
    // With both, the program's folder wins: the first run's folder, with
    // C:\DISK1\C.EXE, which ends with 5, added.
    let base = PathBuf::from("target/test_win32").join("relative_path");
    fs::create_dir_all(base.join("DISK1")).unwrap();
    fs::write(base.join("DISK1/C.EXE"), child(5)).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("CD\\T.EXE", None));
    assert!(run_to_exit(&mut cpu, 200), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0x71, "C:\\CD\\DISK1\\C.EXE");
    let code = start(
        "relative_path_dot",
        ".\\DISK1\\C.EXE",
        "CD\\DISK1\\C.EXE",
        7,
    );
    assert_eq!(code & 1, 0, "not looked for beside the program");
}

#[test]
fn threads_take_turns_wait_for_each_other_and_share_a_critical_section() {
    let names: &[&str] = &[
        "CreateThread",
        "WaitForSingleObject",
        "GetExitCodeThread",
        "InitializeCriticalSection",
        "EnterCriticalSection",
        "LeaveCriticalSection",
        "Sleep",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The critical section at 0, a counter at 0x20, the thread's exit
    // code at 0x24, a flag the thread waits for at 0x28.
    let data = vec![0; 0x40];
    let (code, out) = run(
        "threads",
        program(BASE, false, imports, &data, |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let mut over = a.create_label();
            let mut spin = a.create_label();
            let mut add = a.create_label();
            a.push(l.at(0) as i32)?;
            a.call(f("InitializeCriticalSection"))?;
            // The thread, with 1000 as its argument.
            a.push(0)?;
            a.push(0)?;
            a.push(1000)?;
            // Its address, which the CALL over it pushes.
            a.call(over)?;
            // The thread: count its argument's times, wait for the flag
            // with Sleep(0), return 5.
            a.push(ebx)?;
            a.mov(ebx, dword_ptr(esp + 8))?;
            let mut again = a.create_label();
            a.set_label(&mut again)?;
            a.push(l.at(0) as i32)?;
            a.call(f("EnterCriticalSection"))?;
            a.add(dword_ptr(l.at(0x20)), 1)?;
            a.push(l.at(0) as i32)?;
            a.call(f("LeaveCriticalSection"))?;
            a.dec(ebx)?;
            a.jnz(again)?;
            a.set_label(&mut spin)?;
            a.push(0)?;
            a.call(f("Sleep"))?;
            a.cmp(dword_ptr(l.at(0x28)), 0)?;
            a.je(spin)?;
            a.pop(ebx)?;
            a.mov(eax, 5)?;
            a.ret_1(4)?;
            a.set_label(&mut over)?;
            a.push(0)?;
            a.push(0)?;
            a.call(f("CreateThread"))?;
            a.mov(esi, eax)?;
            // The main thread adds 1000 too, in the section.
            a.mov(edi, 1000)?;
            a.set_label(&mut add)?;
            a.push(l.at(0) as i32)?;
            a.call(f("EnterCriticalSection"))?;
            a.add(dword_ptr(l.at(0x20)), 1)?;
            a.push(l.at(0) as i32)?;
            a.call(f("LeaveCriticalSection"))?;
            a.dec(edi)?;
            a.jnz(add)?;
            // Let the thread go on, which spins until then.
            a.mov(dword_ptr(l.at(0x28)), 1)?;
            a.push(-1)?;
            a.push(esi)?;
            a.call(f("WaitForSingleObject"))?;
            a.mov(ebx, eax)?;
            a.push(l.at(0x24) as i32)?;
            a.push(esi)?;
            a.call(f("GetExitCodeThread"))?;
            // 5: the count less 2000, plus the thread's exit code and
            // the wait's WAIT_OBJECT_0.
            a.mov(eax, dword_ptr(l.at(0x20)))?;
            a.sub(eax, 2000)?;
            a.add(eax, dword_ptr(l.at(0x24)))?;
            a.add(eax, ebx)?;
            a.push(eax)?;
            a.call(f("ExitProcess"))?;
            a.int3()
        }),
    );
    assert_eq!(code, 5, "{}", out);
}

/// How many milliseconds a Sleep(10) took by QueryPerformanceCounter,
/// rounded, with a second thread that spins all the while when `spin`.
fn slept_ms(test: &str, spin: bool) -> u8 {
    let names: &[&str] = &[
        "CreateThread",
        "QueryPerformanceCounter",
        "QueryPerformanceFrequency",
        "Sleep",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The counter before at 0, after at 8, the frequency at 0x10, the
    // spinning thread's count at 0x18.
    let data = vec![0; 0x20];
    let (code, out) = run(
        test,
        program(BASE, false, imports, &data, |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let mut over = a.create_label();
            if spin {
                a.push(0)?;
                a.push(0)?;
                a.push(0)?;
                a.call(over)?;
                // The thread: count for ever.
                let mut again = a.create_label();
                a.set_label(&mut again)?;
                a.add(dword_ptr(l.at(0x18)), 1)?;
                a.jmp(again)?;
                a.set_label(&mut over)?;
                a.push(0)?;
                a.push(0)?;
                a.call(f("CreateThread"))?;
            }
            a.push(l.at(0x10) as i32)?;
            a.call(f("QueryPerformanceFrequency"))?;
            a.push(l.at(0) as i32)?;
            a.call(f("QueryPerformanceCounter"))?;
            a.push(10)?;
            a.call(f("Sleep"))?;
            a.push(l.at(8) as i32)?;
            a.call(f("QueryPerformanceCounter"))?;
            // (after - before) * 1000000 / frequency microseconds, to
            // the nearest millisecond.
            a.mov(eax, dword_ptr(l.at(8)))?;
            a.sub(eax, dword_ptr(l.at(0)))?;
            a.mov(ecx, 1_000_000)?;
            a.mul(ecx)?;
            a.div(dword_ptr(l.at(0x10)))?;
            a.add(eax, 500)?;
            a.xor(edx, edx)?;
            a.mov(ecx, 1000)?;
            a.div(ecx)?;
            a.push(eax)?;
            a.call(f("ExitProcess"))?;
            a.int3()
        }),
    );
    assert!(out.is_empty(), "{out}");
    code
}

/// A Sleep ends when its time is up, to the millisecond: with no other
/// thread to run, and with another of the program's threads spinning,
/// which the sleeping thread takes the processor from when it wakes (the
/// boost Windows gives a thread whose wait ends). It used to end at the
/// timer's next interrupt, up to 55 ms later, and the spinning thread
/// kept the processor until its turn was over. Windows 98 SE, measured,
/// is slower to hand over to a thread of the spinning one's priority: a
/// 30 ms Sleep there ended a median 9 ms late, at one of its 5 ms ticks,
/// which the built-in Windows' scheduler doesn't follow yet (#1239).
#[test]
fn a_sleep_ends_on_time_also_while_another_thread_spins() {
    let slept = [slept_ms("sleep_alone", false), slept_ms("sleep_spinning", true)];
    assert_eq!(slept, [10, 10], "alone, spinning");
}

/// Whether a thread of priority `priority`, which counts for ever, ran
/// while the main thread, of normal priority, called Sleep(0) 10 times
/// right after starting it.
fn ran_during_sleep_zero(test: &str, priority: i32) -> bool {
    let names: &[&str] = &[
        "CreateThread",
        "SetThreadPriority",
        "ResumeThread",
        "Sleep",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The thread's count at 0.
    let data = vec![0; 0x10];
    let (code, out) = run(
        test,
        program(BASE, false, imports, &data, |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let mut over = a.create_label();
            let mut again = a.create_label();
            let mut yield_ = a.create_label();
            a.push(0)?;
            a.push(4)?; // CREATE_SUSPENDED
            a.push(0)?;
            a.call(over)?;
            // The thread: count for ever.
            a.set_label(&mut again)?;
            a.add(dword_ptr(l.at(0)), 1)?;
            a.jmp(again)?;
            a.set_label(&mut over)?;
            a.push(0)?;
            a.push(0)?;
            a.call(f("CreateThread"))?;
            a.mov(esi, eax)?;
            a.push(priority)?;
            a.push(esi)?;
            a.call(f("SetThreadPriority"))?;
            a.push(esi)?;
            a.call(f("ResumeThread"))?;
            a.mov(edi, 10)?;
            a.set_label(&mut yield_)?;
            a.push(0)?;
            a.call(f("Sleep"))?;
            a.dec(edi)?;
            a.jnz(yield_)?;
            // 1 if the thread counted, else 0.
            a.xor(eax, eax)?;
            a.cmp(dword_ptr(l.at(0)), 0)?;
            a.setne(al)?;
            a.push(eax)?;
            a.call(f("ExitProcess"))?;
            a.int3()
        }),
    );
    assert!(out.is_empty(), "{out}");
    code == 1
}

/// Sleep(0) gives the rest of the thread's turn to a ready thread of its
/// priority, and returns at once when the only one ready has a lower
/// priority, as Sleep's documentation had it until Windows Server 2003.
/// The calls are made well within the main thread's turn, which a thread
/// of a lower priority wouldn't get at all on Windows 98 while it can
/// run.
#[test]
fn sleep_zero_gives_way_to_a_thread_of_its_priority_only() {
    let normal = ran_during_sleep_zero("sleep_zero_normal", 0);
    let lowest = ran_during_sleep_zero("sleep_zero_lowest", -2);
    assert_eq!((normal, lowest), (true, false), "normal, lowest");
}

/// Threads started and ended one after another, more than the LDT has
/// selectors for and more stacks than memory holds at once: each takes
/// the place of one that ended. The exit code is the last one's.
#[test]
fn ended_threads_make_room_for_new_ones() {
    let names: &[&str] = &[
        "CreateThread",
        "WaitForSingleObject",
        "GetExitCodeThread",
        "CloseHandle",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let (code, out) = run(
        "thread_places",
        program(BASE, false, imports, &[0; 0x10], |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let mut over = a.create_label();
            let mut again = a.create_label();
            let mut failed = a.create_label();
            // The thread's address in EBP, which the CALL over it pushes.
            a.call(over)?;
            // The thread returns its argument.
            a.mov(eax, dword_ptr(esp + 4))?;
            a.ret_1(4)?;
            a.set_label(&mut over)?;
            a.pop(ebp)?;
            a.mov(edi, 9000)?;
            a.set_label(&mut again)?;
            a.push(0)?;
            a.push(0)?;
            a.push(edi)?;
            a.push(ebp)?;
            a.push(0)?;
            a.push(0)?;
            a.call(f("CreateThread"))?;
            a.test(eax, eax)?;
            a.jz(failed)?;
            a.mov(esi, eax)?;
            a.push(-1)?;
            a.push(esi)?;
            a.call(f("WaitForSingleObject"))?;
            a.push(l.at(0) as i32)?;
            a.push(esi)?;
            a.call(f("GetExitCodeThread"))?;
            a.push(esi)?;
            a.call(f("CloseHandle"))?;
            a.dec(edi)?;
            a.jnz(again)?;
            // The last thread's argument and exit code was 1.
            a.push(dword_ptr(l.at(0)))?;
            a.call(f("ExitProcess"))?;
            a.set_label(&mut failed)?;
            a.push(99)?;
            a.call(f("ExitProcess"))?;
            a.int3()
        }),
    );
    assert_eq!(code, 1, "{}", out);
}

#[test]
fn a_handler_on_the_exception_chain_resumes_after_a_divide_error() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["ExitProcess"])];
    let (code, out) = run(
        "seh",
        program(BASE, false, imports, &[0; 4], |a, l| {
            let mut over = a.create_label();
            // The handler's address, which the CALL over it pushes.
            a.call(over)?;
            // The handler: the faulting DIV is two bytes long; go on
            // after it with EAX 42 (CONTEXT's Eip at B8h, Eax at B0h).
            a.mov(eax, dword_ptr(esp + 12))?;
            a.add(dword_ptr(eax + 0xB8), 2)?;
            a.mov(dword_ptr(eax + 0xB0), 42)?;
            a.xor(eax, eax)?;
            a.ret()?;
            a.set_label(&mut over)?;
            // A registration on the stack: the next one, then the
            // handler, which is on the stack already.
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            a.xor(edx, edx)?;
            a.xor(ecx, ecx)?;
            a.mov(eax, 1)?;
            a.div(ecx)?;
            a.pop(dword_ptr(0).fs())?;
            a.add(esp, 4)?;
            a.push(eax)?;
            a.call(l.import(0))?;
            a.int3()
        }),
    );
    assert_eq!(code, 42, "{}", out);
}

/// As Windows 98's KERNEL32 calls a handler: with a frame of its own on
/// top of the chain, whose next frame and third word are the handler's
/// own frame, and off the chain again when the handler returns. Petite's
/// unpacker finds its stack through `fs:[0]`'s next frame that way.
#[test]
fn a_handler_runs_below_the_systems_frame_on_the_chain() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["ExitProcess"])];
    let (code, out) = run(
        "seh_guard",
        program(BASE, false, imports, &[0; 4], |a, l| {
            let mut over = a.create_label();
            let mut bad = a.create_label();
            let mut kept = a.create_label();
            a.call(over)?;
            // The handler: EDX 1 if fs:[0] is a frame whose next and
            // third word are the frame it was called for (its second
            // argument), then on after the 2-byte DIV with that in EAX.
            a.xor(edx, edx)?;
            a.mov(eax, dword_ptr(0).fs())?;
            a.mov(ecx, dword_ptr(esp + 8))?;
            a.cmp(eax, ecx)?;
            a.je(bad)?;
            a.cmp(dword_ptr(eax), ecx)?;
            a.jne(bad)?;
            a.cmp(dword_ptr(eax + 8), ecx)?;
            a.jne(bad)?;
            a.mov(edx, 1)?;
            a.set_label(&mut bad)?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.add(dword_ptr(eax + 0xB8), 2)?;
            a.mov(dword_ptr(eax + 0xB0), edx)?;
            a.xor(eax, eax)?;
            a.ret()?;
            a.set_label(&mut over)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            a.xor(edx, edx)?;
            a.xor(ecx, ecx)?;
            a.mov(eax, 1)?;
            a.div(ecx)?;
            // The program's frame is first on the chain again.
            a.cmp(dword_ptr(0).fs(), esp)?;
            a.je(kept)?;
            a.add(eax, 10)?;
            a.set_label(&mut kept)?;
            a.pop(dword_ptr(0).fs())?;
            a.add(esp, 4)?;
            a.push(eax)?;
            a.call(l.import(0))?;
            a.int3()
        }),
    );
    assert_eq!(code, 1, "{}", out);
}

/// A handler that runs on a stack of its own above the thread's, as
/// Petite's unpacker does in Grom's CmdLineExt02.dll, and takes an
/// exception there, still returns to the system that called it once it is
/// back on the thread's stack. The exception on the other stack isn't a
/// sign that the program left the call of the first handler.
#[test]
fn a_handler_on_a_stack_above_the_threads_returns_to_its_caller() {
    const MEM_COMMIT_RESERVE: i32 = 0x3000;
    const PAGE_READWRITE: i32 = 4;
    const HIGH: i32 = 0x6000_0000;
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["VirtualAlloc", "ExitProcess"])];
    // Data: the thread's stack pointer in the first handler, and the
    // second handler's calls.
    let (code, out) = run(
        "seh_other_stack",
        program(BASE, false, imports, &[0; 8], |a, l| {
            let mut first = a.create_label();
            let mut second = a.create_label();
            let mut start = a.create_label();
            let mut fail = a.create_label();
            a.jmp(start)?;
            a.set_label(&mut fail)?;
            a.push(99)?;
            a.call(l.import(1))?;
            // The second handler, on the high stack: on after the 2-byte
            // DIV.
            a.set_label(&mut second)?;
            a.inc(dword_ptr(l.at(4)))?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.add(dword_ptr(eax + 0xB8), 2)?;
            a.xor(eax, eax)?;
            a.ret()?;
            // The first handler: over to the high stack, a frame there
            // and a DIV by zero, back to the thread's stack, and on after
            // the program's DIV with 1 in EAX.
            a.set_label(&mut first)?;
            a.mov(dword_ptr(l.at(0)), esp)?;
            a.mov(esp, HIGH + 0x8000)?;
            push_label(a, second)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            a.xor(edx, edx)?;
            a.xor(ecx, ecx)?;
            a.mov(eax, 1)?;
            a.div(ecx)?;
            a.pop(dword_ptr(0).fs())?;
            a.mov(esp, dword_ptr(l.at(0)))?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.add(dword_ptr(eax + 0xB8), 2)?;
            a.mov(dword_ptr(eax + 0xB0), 1)?;
            a.xor(eax, eax)?;
            a.ret()?;
            a.set_label(&mut start)?;
            push_args(a, &[HIGH, 0x10000, MEM_COMMIT_RESERVE, PAGE_READWRITE])?;
            a.call(l.import(0))?;
            a.cmp(eax, HIGH)?;
            a.jne(fail)?;
            push_label(a, first)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            a.xor(edx, edx)?;
            a.xor(ecx, ecx)?;
            a.mov(eax, 7)?;
            a.div(ecx)?;
            a.pop(dword_ptr(0).fs())?;
            a.add(esp, 4)?;
            // 1 from the first handler, 2 more if the second one ran once.
            a.cmp(dword_ptr(l.at(4)), 1)?;
            a.jne(fail)?;
            a.add(eax, 2)?;
            a.push(eax)?;
            a.call(l.import(1))?;
            a.int3()
        }),
    );
    assert_eq!(code, 3, "{}", out);
}

/// A thread that runs on a stack of committed pages it hasn't touched
/// yet, as a program's own coroutine stacks are, and takes an exception
/// there: the record and context go on pages of the page file, which the
/// system's writes bring in, and the handler runs.
#[test]
fn an_exception_on_a_stack_of_untouched_pages_reaches_its_handler() {
    const MEM_COMMIT_RESERVE: i32 = 0x3000;
    const PAGE_READWRITE: i32 = 4;
    const HIGH: i32 = 0x6000_0000;
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["VirtualAlloc", "ExitProcess"])];
    // Data: the thread's stack pointer.
    let (code, out) = run(
        "seh_untouched_stack",
        program(BASE, false, imports, &[0; 4], |a, l| {
            let mut handler = a.create_label();
            let mut start = a.create_label();
            let mut fail = a.create_label();
            a.jmp(start)?;
            a.set_label(&mut fail)?;
            a.push(99)?;
            a.call(l.import(1))?;
            // The handler: on after the 2-byte DIV with 5 in EAX.
            a.set_label(&mut handler)?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.add(dword_ptr(eax + 0xB8), 2)?;
            a.mov(dword_ptr(eax + 0xB0), 5)?;
            a.xor(eax, eax)?;
            a.ret()?;
            a.set_label(&mut start)?;
            push_args(a, &[HIGH, 0x10000, MEM_COMMIT_RESERVE, PAGE_READWRITE])?;
            a.call(l.import(0))?;
            a.cmp(eax, HIGH)?;
            a.jne(fail)?;
            // 40h bytes above a page boundary: the frame is on the page
            // above it, the record and the context go on the page below,
            // which nothing has touched.
            a.mov(dword_ptr(l.at(0)), esp)?;
            a.mov(esp, HIGH + 0x8040)?;
            push_label(a, handler)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            a.xor(edx, edx)?;
            a.xor(ecx, ecx)?;
            a.mov(eax, 1)?;
            a.div(ecx)?;
            a.pop(dword_ptr(0).fs())?;
            a.mov(esp, dword_ptr(l.at(0)))?;
            a.push(eax)?;
            a.call(l.import(1))?;
            a.int3()
        }),
    );
    assert_eq!(code, 5, "{}", out);
}

/// An exception raised in a handler, as Windows 98 dispatches it: the
/// system's frame around that handler marks it as nested, the handlers
/// up to and with the frame whose handler raised it see
/// EXCEPTION_NESTED_CALL (10h), and those after it don't.
#[test]
fn an_exception_in_a_handler_is_nested_until_its_frame() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["ExitProcess"])];
    // Data: the inner handler's calls, and the flags it and the outer
    // handler saw for the second exception.
    let (code, out) = run(
        "seh_nested",
        program(BASE, false, imports, &[0; 12], |a, l| {
            let mut outer = a.create_label();
            let mut inner = a.create_label();
            let mut again = a.create_label();
            let mut start = a.create_label();
            let mut once = a.create_label();
            a.jmp(start)?;
            // The outer handler: notes the flags, goes on after the
            // 5-byte MOV that faulted in the inner handler.
            a.set_label(&mut outer)?;
            a.mov(eax, dword_ptr(esp + 4))?;
            a.mov(eax, dword_ptr(eax + 4))?;
            a.mov(dword_ptr(l.at(8)), eax)?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.add(dword_ptr(eax + 0xB8), 5)?;
            a.xor(eax, eax)?;
            a.ret()?;
            // The inner handler: called first for the DIV, it faults; for
            // that fault it notes the flags and searches on. Back from
            // the fault, it goes on after the DIV.
            a.set_label(&mut inner)?;
            a.inc(dword_ptr(l.at(0)))?;
            a.cmp(dword_ptr(l.at(0)), 1)?;
            a.jne(again)?;
            a.mov(eax, dword_ptr(0))?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.add(dword_ptr(eax + 0xB8), 2)?;
            a.xor(eax, eax)?;
            a.ret()?;
            a.set_label(&mut again)?;
            a.mov(eax, dword_ptr(esp + 4))?;
            a.mov(eax, dword_ptr(eax + 4))?;
            a.mov(dword_ptr(l.at(4)), eax)?;
            a.mov(eax, 1)?;
            a.ret()?;
            a.set_label(&mut start)?;
            push_label(a, outer)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            push_label(a, inner)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            a.xor(edx, edx)?;
            a.xor(ecx, ecx)?;
            a.mov(eax, 1)?;
            a.div(ecx)?;
            a.pop(dword_ptr(0).fs())?;
            a.add(esp, 4)?;
            a.pop(dword_ptr(0).fs())?;
            a.add(esp, 4)?;
            // 1 for the inner handler's NESTED_CALL, 2 for none at the
            // outer one's, 4 for the inner handler called twice.
            a.xor(eax, eax)?;
            a.mov(ecx, dword_ptr(l.at(4)))?;
            a.shr(ecx, 4)?;
            a.and(ecx, 1)?;
            a.or(eax, ecx)?;
            a.mov(ecx, dword_ptr(l.at(8)))?;
            a.not(ecx)?;
            a.shr(ecx, 3)?;
            a.and(ecx, 2)?;
            a.or(eax, ecx)?;
            a.cmp(dword_ptr(l.at(0)), 2)?;
            a.jne(once)?;
            a.or(eax, 4)?;
            a.set_label(&mut once)?;
            a.push(eax)?;
            a.call(l.import(0))?;
            a.int3()
        }),
    );
    assert_eq!(code, 7, "{}", out);
}

/// RtlUnwind calls a handler as the dispatcher does, with Windows 98's
/// frame for a collided unwind on top of the chain, its next and third
/// word the frame being unwound, and takes the frame off the chain.
#[test]
fn rtl_unwind_calls_a_handler_below_the_systems_frame() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["RtlUnwind", "ExitProcess"])];
    let (code, out) = run(
        "seh_unwind_guard",
        program(BASE, false, imports, &[0; 4], |a, l| {
            let mut handler = a.create_label();
            let mut bad = a.create_label();
            let mut start = a.create_label();
            let mut kept = a.create_label();
            a.jmp(start)?;
            // The inner frame's handler: 1 in the data if fs:[0]'s next
            // and third word are its frame, and the unwinding flag set.
            a.set_label(&mut handler)?;
            a.mov(eax, dword_ptr(0).fs())?;
            a.mov(ecx, dword_ptr(esp + 8))?;
            a.cmp(eax, ecx)?;
            a.je(bad)?;
            a.cmp(dword_ptr(eax), ecx)?;
            a.jne(bad)?;
            a.cmp(dword_ptr(eax + 8), ecx)?;
            a.jne(bad)?;
            a.mov(eax, dword_ptr(esp + 4))?;
            a.test(dword_ptr(eax + 4), 2)?;
            a.je(bad)?;
            a.mov(dword_ptr(l.at(0)), 1)?;
            a.set_label(&mut bad)?;
            a.mov(eax, 1)?;
            a.ret()?;
            a.set_label(&mut start)?;
            // An outer frame whose handler is never called, then the
            // inner one; unwind to the outer one.
            push_label(a, handler)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            a.mov(ebx, esp)?;
            push_label(a, handler)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            a.push(0)?;
            a.push(0)?;
            a.push(0)?;
            a.push(ebx)?;
            a.call(l.import(0))?;
            a.mov(eax, dword_ptr(l.at(0)))?;
            a.cmp(dword_ptr(0).fs(), ebx)?;
            a.je(kept)?;
            a.add(eax, 10)?;
            a.set_label(&mut kept)?;
            a.mov(esp, ebx)?;
            a.pop(dword_ptr(0).fs())?;
            a.add(esp, 4)?;
            a.push(eax)?;
            a.call(l.import(1))?;
            a.int3()
        }),
    );
    assert_eq!(code, 1, "{}", out);
}

/// A handler that answers what the dispatcher doesn't take (5) gets
/// STATUS_INVALID_DISPOSITION (C0000026h) raised, as Windows 98's
/// dispatcher does: it can't be continued, and its record leads to the
/// exception the handler answered for.
#[test]
fn a_bad_answer_from_a_handler_raises_invalid_disposition() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["ExitProcess"])];
    // Data: the inner handler's calls.
    let (code, out) = run(
        "seh_disposition",
        program(BASE, false, imports, &[0; 4], |a, l| {
            let mut outer = a.create_label();
            let mut inner = a.create_label();
            let mut start = a.create_label();
            let mut done = a.create_label();
            let mut continuable = a.create_label();
            let mut search = a.create_label();
            a.jmp(start)?;
            // The outer handler: 1 for C0000026h, 2 if it can't be
            // continued, 4 if its record leads to the divide error's.
            a.set_label(&mut outer)?;
            a.mov(eax, dword_ptr(esp + 4))?;
            a.xor(edx, edx)?;
            a.cmp(dword_ptr(eax), 0xC000_0026u32 as i32)?;
            a.jne(done)?;
            a.or(edx, 1)?;
            a.test(dword_ptr(eax + 4), 1)?;
            a.je(continuable)?;
            a.or(edx, 2)?;
            a.set_label(&mut continuable)?;
            a.mov(ecx, dword_ptr(eax + 8))?;
            a.test(ecx, ecx)?;
            a.je(done)?;
            a.cmp(dword_ptr(ecx), 0xC000_0094u32 as i32)?;
            a.jne(done)?;
            a.or(edx, 4)?;
            a.set_label(&mut done)?;
            a.push(edx)?;
            a.call(l.import(0))?;
            // The inner handler: 5 for the divide error, then on.
            a.set_label(&mut inner)?;
            a.inc(dword_ptr(l.at(0)))?;
            a.mov(eax, 1)?;
            a.cmp(dword_ptr(l.at(0)), 1)?;
            a.jne(search)?;
            a.mov(eax, 5)?;
            a.set_label(&mut search)?;
            a.ret()?;
            a.set_label(&mut start)?;
            push_label(a, outer)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            push_label(a, inner)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            a.xor(edx, edx)?;
            a.xor(ecx, ecx)?;
            a.mov(eax, 1)?;
            a.div(ecx)?;
            a.push(99)?;
            a.call(l.import(0))?;
            a.int3()
        }),
    );
    assert_eq!(code, 7, "{}", out);
}

/// An unwind handler that unwinds again collides with the unwind that
/// called it, as in Windows 98's RtlUnwind: the second unwind reaches the
/// system's frame around that handler first and goes on after the frame
/// the first was unwinding, without calling that frame's handler again.
#[test]
fn an_unwind_inside_an_unwind_handler_collides() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["RtlUnwind", "ExitProcess"])];
    // Data: the inner and middle handlers' calls, and the outer frame.
    let (code, out) = run(
        "seh_collided",
        program(BASE, false, imports, &[0; 12], |a, l| {
            let mut inner = a.create_label();
            let mut middle = a.create_label();
            let mut start = a.create_label();
            let mut again = a.create_label();
            let mut twice = a.create_label();
            let mut other = a.create_label();
            let mut moved = a.create_label();
            a.jmp(start)?;
            // The middle handler: counted, then on.
            a.set_label(&mut middle)?;
            a.inc(dword_ptr(l.at(4)))?;
            a.mov(eax, 1)?;
            a.ret()?;
            // The inner handler: called first, it unwinds to the outer
            // frame again, then ends the program with 1 if it was called
            // once, 2 if the middle handler was, 4 if the outer frame is
            // first on the chain.
            a.set_label(&mut inner)?;
            a.inc(dword_ptr(l.at(0)))?;
            a.cmp(dword_ptr(l.at(0)), 1)?;
            a.jne(again)?;
            a.push(0)?;
            a.push(0)?;
            a.push(0)?;
            a.push(dword_ptr(l.at(8)))?;
            a.call(l.import(0))?;
            a.xor(edx, edx)?;
            a.cmp(dword_ptr(l.at(0)), 1)?;
            a.jne(twice)?;
            a.or(edx, 1)?;
            a.set_label(&mut twice)?;
            a.cmp(dword_ptr(l.at(4)), 1)?;
            a.jne(other)?;
            a.or(edx, 2)?;
            a.set_label(&mut other)?;
            a.mov(eax, dword_ptr(l.at(8)))?;
            a.cmp(dword_ptr(0).fs(), eax)?;
            a.jne(moved)?;
            a.or(edx, 4)?;
            a.set_label(&mut moved)?;
            a.push(edx)?;
            a.call(l.import(1))?;
            a.set_label(&mut again)?;
            a.mov(eax, 1)?;
            a.ret()?;
            a.set_label(&mut start)?;
            // The outer frame, whose handler is never called, the middle
            // and the inner one; unwind to the outer one.
            push_label(a, middle)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            a.mov(dword_ptr(l.at(8)), esp)?;
            push_label(a, middle)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            push_label(a, inner)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            a.push(0)?;
            a.push(0)?;
            a.push(0)?;
            a.push(dword_ptr(l.at(8)))?;
            a.call(l.import(0))?;
            a.push(99)?;
            a.call(l.import(1))?;
            a.int3()
        }),
    );
    assert_eq!(code, 7, "{}", out);
}

/// As on Windows 98, where SafeDisc's loader does this: the program finds
/// the IDT with SIDT, writes its own code over the handler the divide
/// error's gate leads to, divides by zero to run it at level 0, and puts
/// the handler back, after which a divide error reaches the program's
/// handlers as before.
#[test]
fn a_program_runs_level_0_code_through_the_idt_as_on_windows_98() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["ExitProcess"])];
    // The level 0 code, at 30h: it puts CR0 in EBX and goes on after the
    // 2-byte DIV.
    let mut data = vec![0u8; 0x40];
    data[0x30..0x3B].copy_from_slice(&[
        0x0F, 0x20, 0xC3, // mov ebx, cr0
        0x83, 0x04, 0x24, 0x02, // add dword [esp], 2
        0xCF, // iretd
        0x90, 0x90, 0x90,
    ]);
    let (code, out) = run(
        "idt_ring0",
        program(BASE, false, imports, &data, |a, l| {
            let mut over = a.create_label();
            let mut fail = a.create_label();
            // The IDT's base, from SIDT's 6 bytes at 0.
            a.sidt(ptr(l.at(0)))?;
            a.mov(esi, dword_ptr(l.at(2)))?;
            // The divide error's handler, from its gate.
            a.movzx(edi, word_ptr(esi + 6))?;
            a.shl(edi, 16)?;
            a.mov(di, word_ptr(esi))?;
            // Keep its first 16 bytes at 10h and write ours there.
            a.push(edi)?;
            a.mov(esi, edi)?;
            a.mov(edi, l.at(0x10) as u32)?;
            a.mov(ecx, 16)?;
            a.rep().movsb()?;
            a.mov(esi, l.at(0x30) as u32)?;
            a.mov(edi, dword_ptr(esp))?;
            a.mov(ecx, 16)?;
            a.rep().movsb()?;
            a.pop(edi)?;
            // Run it.
            a.xor(ebx, ebx)?;
            a.xor(edx, edx)?;
            a.xor(ecx, ecx)?;
            a.mov(eax, 1)?;
            a.div(ecx)?;
            a.test(ebx, 1)?;
            a.mov(ebx, 2)?;
            a.je(fail)?;
            // Put the handler back.
            a.lea(esi, ptr(l.at(0x10)))?;
            a.mov(ecx, 16)?;
            a.rep().movsb()?;
            // A divide error now goes to the program's own handler, which
            // goes on after the DIV with EAX 42.
            a.call(over)?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.add(dword_ptr(eax + 0xB8), 2)?;
            a.mov(dword_ptr(eax + 0xB0), 42)?;
            a.xor(eax, eax)?;
            a.ret()?;
            a.set_label(&mut over)?;
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
            a.xor(edx, edx)?;
            a.xor(ecx, ecx)?;
            a.mov(eax, 1)?;
            a.div(ecx)?;
            a.pop(dword_ptr(0).fs())?;
            a.add(esp, 4)?;
            a.mov(ebx, eax)?;
            a.set_label(&mut fail)?;
            a.push(ebx)?;
            a.call(l.import(0))?;
            a.int3()
        }),
    );
    assert_eq!(code, 42, "{}", out);
}

/// SafeDisc 1's loader (Omikron's RUNTIME.EXE) goes on at level 0 with
/// interrupts on: its divide error's handler returns to the program's code
/// with CS 0028, leaving the user's EFLAGS (IF set), and that code divides
/// by zero again, through a handler that returns to level 3. A timer
/// interrupt between the two comes from level 0, on the level 0 stack 8
/// bytes below the top, so its frame lies where one from level 3 would.
/// With a dword pushed there, the frame lies where one from level 3 with
/// an error code would, and its EFLAGS (CF set, by the wait's CMP) where
/// that frame's CS would. As on Windows 98 the interrupt is served and the
/// level 0 code goes on.
#[test]
fn a_timer_interrupt_in_level_0_code_returns_to_it() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["ExitProcess"])];
    let mut data = vec![0u8; 0x40];
    // SafeDisc's first handler, at 30h: drop the frame's EIP and CS and
    // return at level 0 to EBX.
    data[0x30..0x35].copy_from_slice(&[
        0x58, // pop eax
        0x58, // pop eax
        0x0E, // push cs
        0x53, // push ebx
        0xCF, // iretd
    ]);
    let build = |pushed: bool| {
        program(BASE, false, imports, &data, |a, l| {
            let mut level0 = a.create_label();
            let mut spin = a.create_label();
            let mut served = a.create_label();
            let mut back = a.create_label();
            let mut fail = a.create_label();
            // The divide error's handler, from the IDT's gate, in EDI; its
            // first 16 bytes kept at 10h and the first handler written
            // there.
            a.sidt(ptr(l.at(0)))?;
            a.mov(esi, dword_ptr(l.at(2)))?;
            a.movzx(edi, word_ptr(esi + 6))?;
            a.shl(edi, 16)?;
            a.mov(di, word_ptr(esi))?;
            a.mov(esi, edi)?;
            a.push(edi)?;
            a.mov(edi, l.at(0x10) as u32)?;
            a.mov(ecx, 16)?;
            a.rep().movsb()?;
            a.mov(edi, dword_ptr(esp))?;
            a.mov(esi, l.at(0x30) as u32)?;
            a.mov(ecx, 16)?;
            a.rep().movsb()?;
            a.pop(edi)?;
            // The program's code segment, for the way back.
            a.mov(word_ptr(l.at(8)), cs)?;
            push_label(a, level0)?;
            a.pop(ebx)?;
            a.xor(edx, edx)?;
            a.xor(ecx, ecx)?;
            a.mov(eax, 1)?;
            a.div(ecx)?;
            // Level 0, interrupts on, ESP 8 bytes below the stack's top, or
            // 12 with a dword pushed: wait for an interrupt's frame (CS
            // 0028) to appear below ESP.
            a.set_label(&mut level0)?;
            if pushed {
                a.push(eax)?;
            }
            a.mov(dword_ptr(esp - 8), 0)?;
            a.mov(edx, 1_000_000)?;
            a.set_label(&mut spin)?;
            a.cmp(dword_ptr(esp - 8), 0x28)?;
            a.je(served)?;
            a.dec(edx)?;
            a.jnz(spin)?;
            a.set_label(&mut served)?;
            if pushed {
                a.pop(eax)?;
            }
            // The second handler: pop eax, pop eax, push ecx, push ebx,
            // iretd, back to level 3 at `back` with the first frame's ESP
            // and SS.
            a.mov(dword_ptr(edi + 1), 0xCF53_5158u32)?;
            a.mov(byte_ptr(edi), 0x58)?;
            a.movzx(ecx, word_ptr(l.at(8)))?;
            push_label(a, back)?;
            a.pop(ebx)?;
            a.xor(eax, eax)?;
            a.div(eax)?;
            a.set_label(&mut back)?;
            // Put the handler back; 42 if an interrupt came at level 0.
            a.mov(esi, l.at(0x10) as u32)?;
            a.mov(ecx, 16)?;
            a.rep().movsb()?;
            a.mov(ebx, 2)?;
            a.test(edx, edx)?;
            a.je(fail)?;
            a.mov(ebx, 42)?;
            a.set_label(&mut fail)?;
            a.push(ebx)?;
            a.call(l.import(0))?;
            a.int3()
        })
    };
    for pushed in [false, true] {
        let exe = build(pushed);
        for core in [CoreMode::Normal, CoreMode::Dynamic] {
            let mut cpu = machine("idt_ring0_irq", exe.clone());
            cpu.core = core;
            // 55 ms between timer interrupts is 165,000 cycles.
            cpu.bus.set_cycles_per_ms(3000);
            let what = format!("{:?}, pushed {}", core, pushed);
            assert!(run_to_exit(&mut cpu, 200), "{}: {}", what, printed(&cpu));
            assert_eq!(cpu.errorlevel, 42, "{}: {}", what, printed(&cpu));
        }
    }
}

/// What a debugger sees of a program whose main thread spins while a
/// second thread waits for an event and a third was made suspended.
#[test]
fn a_snapshot_shows_the_processes_threads_and_handles() {
    use rust_dos::win32::snapshot::{Field, Registers, ThreadState};
    let names: &[&str] = &[
        "CreateEventA",
        "CreateThread",
        "WaitForSingleObject",
        "SetLastError",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // A flag nothing sets at 0, the event's handle at 0x10.
    let data = [0u8; 0x20];
    let image = program(BASE, false, imports, &data, |a, l| {
        let mut main = a.create_label();
        let mut spin = a.create_label();
        // The worker, whose address the call leaves on the stack.
        a.call(main)?;
        a.push(-1)?;
        a.push(dword_ptr(l.at(0x10)))?;
        a.call(l.import(2))?;
        a.ret_1(4)?;
        a.set_label(&mut main)?;
        a.pop(esi)?;
        a.push(0)?;
        a.push(0)?;
        a.push(1)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.mov(dword_ptr(l.at(0x10)), eax)?;
        // One thread that runs, one suspended (CREATE_SUSPENDED).
        for flags in [0, 4] {
            a.push(0)?;
            a.push(flags)?;
            a.push(0)?;
            a.push(esi)?;
            a.push(0)?;
            a.push(0)?;
            a.call(l.import(1))?;
        }
        a.push(0x57)?;
        a.call(l.import(3))?;
        a.set_label(&mut spin)?;
        a.cmp(dword_ptr(l.at(0)), 0)?;
        a.je(spin)?;
        a.ret()
    });
    let mut cpu = machine("snapshot", image);
    let waiting = |cpu: &Cpu| {
        let s = rust_dos::win32::snapshot(cpu);
        s.processes.first().is_some_and(|p| {
            p.threads.len() == 3
                && p.threads[1].state == ThreadState::Waiting
                && p.threads[0].state == ThreadState::Running
        })
    };
    let mut batches = 0;
    while !waiting(&cpu) {
        batches += 1;
        assert!(batches < 2000, "the second thread didn't wait");
        cpu.bus.start_batch(cpu.bus.clock.icount + 10_000);
        run_batch(&mut cpu, &mut NoHook, false);
    }
    let s = rust_dos::win32::snapshot(&cpu);
    assert!(s.enabled && s.active && s.pending.is_none());
    assert_eq!(s.processes.len(), 1);
    let p = &s.processes[0];
    assert_eq!(p.name, "T.EXE");
    assert!(p.path.ends_with("T.EXE"), "{}", p.path);
    assert!(
        p.command_line
            .as_deref()
            .is_some_and(|c| c.contains("T.EXE")),
        "{:?}",
        p.command_line
    );
    assert_eq!(p.image_base, BASE);
    assert!(p.running && p.root && p.exit_code.is_none());

    let module = |name: &str| p.modules.iter().find(|m| m.name == name).unwrap();
    assert!(!module("T.EXE").builtin);
    assert_eq!(module("T.EXE").base, BASE);
    assert!(module("KERNEL32.DLL").builtin);

    let (main, worker, suspended) = (&p.threads[0], &p.threads[1], &p.threads[2]);
    assert!(matches!(
        main.registers,
        Registers::Cpu | Registers::Interrupted
    ));
    assert!(
        (BASE..BASE + 0x10000).contains(&main.eip),
        "{:08X}",
        main.eip
    );
    assert_eq!(main.last_error, 0x57);
    assert_ne!(main.tib, worker.tib);
    assert_eq!(worker.registers, Registers::Saved);
    let wait = worker.wait.as_ref().unwrap();
    assert_eq!(wait.timeout_ms, None);
    assert_eq!(wait.objects.len(), 1);
    let (handle, event) = &wait.objects[0];
    assert_eq!(event.kind, "event");
    let event_handle = handle.unwrap();
    assert_eq!(suspended.state, ThreadState::Suspended);
    assert_eq!(suspended.suspended, 1);
    assert!(suspended.wait.is_none());

    let kinds: Vec<(&str, u32)> = p
        .handles
        .iter()
        .map(|h| (h.object.kind, h.handle))
        .collect();
    assert_eq!(kinds.iter().filter(|(k, _)| *k == "dos").count(), 3);
    assert_eq!(kinds.iter().filter(|(k, _)| *k == "thread").count(), 2);
    let event = p.handles.iter().find(|h| h.handle == event_handle).unwrap();
    assert_eq!(event.object.kind, "event");
    let state = &event.object.state;
    assert!(state.contains(&("manual", Field::Bool(true))));
    assert!(state.contains(&("signaled", Field::Bool(false))));
    // The handle, and the wait's hold.
    assert_eq!(event.object.refs, 2);
}

/// The registry: a key made and a value set under HKEY_CURRENT_USER,
/// which the file on drive C: gets when the key closes; Windows 95's
/// version in the keys every registry starts with; and a key the file
/// had before the program started. A bit each in the exit code.
#[test]
fn a_program_reads_and_writes_the_registry() {
    const HKEY_CURRENT_USER: i32 = 0x8000_0001u32 as i32;
    const HKEY_LOCAL_MACHINE: i32 = 0x8000_0002u32 as i32;
    let names: &[&str] = &[
        "RegCreateKeyA",
        "RegSetValueExA",
        "RegCloseKey",
        "RegOpenKeyExA",
        "RegQueryValueExA",
        "RegOpenKeyA",
    ];
    let imports: &[(&str, &[&str])] = &[("ADVAPI32.DLL", names)];
    // Strings at 0, 0x10, 0x14, 0x40 and 0x80; handles at 0x50, 0x54
    // and 0x90; a DWORD to store at 0x58, a size at 0x5C and a buffer at
    // 0x60.
    let mut data = b"Software\\Test\0\0\0V\0\0\0".to_vec();
    data.extend(b"Software\\Microsoft\\Windows\\CurrentVersion\0");
    data.resize(0x40, 0);
    data.extend(b"VersionNumber\0");
    data.resize(0x58, 0);
    data.extend(0x1234_5678u32.to_le_bytes());
    data.resize(0x80, 0);
    data.extend(b"Software\\Pre\0");
    data.resize(0xA0, 0);
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let bit = |a: &mut CodeAssembler, n: u32| -> Result<(), IcedError> {
            a.sete(al)?;
            a.movzx(eax, al)?;
            a.shl(eax, n)?;
            a.or(ebx, eax)
        };
        a.xor(ebx, ebx)?;
        a.push(l.at(0x50) as i32)?;
        a.push(l.at(0) as i32)?;
        a.push(HKEY_CURRENT_USER)?;
        a.call(f("RegCreateKeyA"))?;
        a.test(eax, eax)?;
        bit(a, 0)?;
        a.push(4)?;
        a.push(l.at(0x58) as i32)?;
        a.push(4)?;
        a.push(0)?;
        a.push(l.at(0x10) as i32)?;
        a.push(dword_ptr(l.at(0x50)))?;
        a.call(f("RegSetValueExA"))?;
        a.test(eax, eax)?;
        bit(a, 1)?;
        a.push(dword_ptr(l.at(0x50)))?;
        a.call(f("RegCloseKey"))?;
        a.test(eax, eax)?;
        bit(a, 2)?;
        a.push(l.at(0x54) as i32)?;
        a.push(0x2_0019)?;
        a.push(0)?;
        a.push(l.at(0x14) as i32)?;
        a.push(HKEY_LOCAL_MACHINE)?;
        a.call(f("RegOpenKeyExA"))?;
        a.test(eax, eax)?;
        bit(a, 3)?;
        a.mov(dword_ptr(l.at(0x5C)), 32)?;
        a.push(l.at(0x5C) as i32)?;
        a.push(l.at(0x60) as i32)?;
        a.push(0)?;
        a.push(0)?;
        a.push(l.at(0x40) as i32)?;
        a.push(dword_ptr(l.at(0x54)))?;
        a.call(f("RegQueryValueExA"))?;
        a.test(eax, eax)?;
        bit(a, 4)?;
        // "4.00.950" and its zero.
        a.cmp(dword_ptr(l.at(0x5C)), 9)?;
        bit(a, 5)?;
        // The value set is in another key.
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(l.at(0x10) as i32)?;
        a.push(dword_ptr(l.at(0x54)))?;
        a.call(f("RegQueryValueExA"))?;
        a.cmp(eax, 2)?;
        bit(a, 6)?;
        a.push(l.at(0x90) as i32)?;
        a.push(l.at(0x80) as i32)?;
        a.push(HKEY_CURRENT_USER)?;
        a.call(f("RegOpenKeyA"))?;
        a.test(eax, eax)?;
        bit(a, 7)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let before = b"REGEDIT4\r\n\r\n[HKEY_CURRENT_USER\\Software\\Pre]\r\n\"P\"=dword:7\r\n";
    let dir = scratch(
        "registry",
        &[("T.EXE", exe), ("REGISTRY.REG", before.to_vec())],
    );
    let mut cpu = Cpu::new(dir.clone());
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    let code = cpu.errorlevel;
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
    let saved = fs::read_to_string(dir.join("REGISTRY.REG")).unwrap();
    assert!(saved.starts_with("REGEDIT4\r\n"));
    let test = "[HKEY_USERS\\.Default\\Software\\Test]\r\n\"V\"=dword:12345678\r\n";
    assert!(saved.contains(test), "{}", saved);
    let pre = "[HKEY_USERS\\.Default\\Software\\Pre]\r\n\"P\"=dword:00000007\r\n";
    assert!(saved.contains(pre), "{}", saved);
}

/// Push the arguments `args` of a stdcall function, the last first.
fn push_args(a: &mut CodeAssembler, args: &[i32]) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg)?;
    }
    Ok(())
}

/// Push the address of a jump to the code at `label`: a CALL over that
/// jump, since 32-bit code can't take a label's address.
fn push_label(a: &mut CodeAssembler, label: CodeLabel) -> Result<(), IcedError> {
    let mut over = a.create_label();
    a.call(over)?;
    a.jmp(label)?;
    a.set_label(&mut over)?;
    a.nop()
}

/// Set bit `bit` of EBX when the flags say equal.
fn bit_if_equal(a: &mut CodeAssembler, bit: u32) -> Result<(), IcedError> {
    let mut skip = a.create_label();
    a.jne(skip)?;
    a.or(ebx, 1 << bit)?;
    a.set_label(&mut skip)?;
    a.nop()
}

/// A region reserved, a page of it committed, queried, protected and
/// checked with IsBad*Ptr, then released; and GetSystemInfo. A bit each
/// in the exit code.
#[test]
fn a_program_reserves_commits_and_protects_memory() {
    const MEM_COMMIT: i32 = 0x1000;
    const MEM_RESERVE: i32 = 0x2000;
    const MEM_RELEASE: i32 = 0x8000;
    const MEM_FREE: i32 = 0x1_0000;
    const PAGE_NOACCESS: i32 = 1;
    const PAGE_READONLY: i32 = 2;
    const PAGE_READWRITE: i32 = 4;
    let names: &[&str] = &[
        "VirtualAlloc",
        "VirtualQuery",
        "VirtualProtect",
        "VirtualFree",
        "IsBadReadPtr",
        "IsBadWritePtr",
        "GetSystemInfo",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let (code, text) = run(
        "virtual",
        program(BASE, false, imports, &[0; 0x100], |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let info = l.at(0x40) as i32;
            let old = l.at(0x80) as i32;
            a.xor(ebx, ebx)?;
            // Three pages reserved, the second committed.
            push_args(a, &[0, 0x3000, MEM_RESERVE, PAGE_NOACCESS])?;
            a.call(f("VirtualAlloc"))?;
            a.mov(esi, eax)?;
            a.lea(edi, dword_ptr(esi + 0x1000))?;
            push_args(a, &[0x1000, MEM_COMMIT, PAGE_READWRITE])?;
            a.push(edi)?;
            a.call(f("VirtualAlloc"))?;
            a.cmp(eax, edi)?;
            bit_if_equal(a, 0)?;
            a.mov(dword_ptr(edi), 0x55)?;
            // The first page is reserved, the second committed.
            push_args(a, &[info, 28])?;
            a.push(esi)?;
            a.call(f("VirtualQuery"))?;
            a.mov(eax, dword_ptr(info as u64 + 16))?;
            a.cmp(eax, MEM_RESERVE)?;
            bit_if_equal(a, 1)?;
            push_args(a, &[info, 28])?;
            a.push(edi)?;
            a.call(f("VirtualQuery"))?;
            a.mov(eax, dword_ptr(info as u64 + 20))?;
            a.cmp(eax, PAGE_READWRITE)?;
            bit_if_equal(a, 2)?;
            // Read only now, after read and write.
            push_args(a, &[0x1000, PAGE_READONLY, old])?;
            a.push(edi)?;
            a.call(f("VirtualProtect"))?;
            a.mov(eax, dword_ptr(old as u64))?;
            a.cmp(eax, PAGE_READWRITE)?;
            bit_if_equal(a, 3)?;
            // Not writable, readable; the reserved page isn't readable.
            a.push(4)?;
            a.push(edi)?;
            a.call(f("IsBadWritePtr"))?;
            a.mov(ebp, eax)?;
            a.push(4)?;
            a.push(edi)?;
            a.call(f("IsBadReadPtr"))?;
            a.shl(eax, 1)?;
            a.or(ebp, eax)?;
            a.push(1)?;
            a.push(esi)?;
            a.call(f("IsBadReadPtr"))?;
            a.shl(eax, 2)?;
            a.or(ebp, eax)?;
            a.cmp(ebp, 5)?;
            bit_if_equal(a, 4)?;
            // Released, it is free.
            push_args(a, &[0, MEM_RELEASE])?;
            a.push(esi)?;
            a.call(f("VirtualFree"))?;
            push_args(a, &[info, 28])?;
            a.push(esi)?;
            a.call(f("VirtualQuery"))?;
            a.mov(eax, dword_ptr(info as u64 + 16))?;
            a.cmp(eax, MEM_FREE)?;
            bit_if_equal(a, 5)?;
            // 4 KB pages, 64 KB granularity, a 486.
            a.push(info)?;
            a.call(f("GetSystemInfo"))?;
            a.mov(eax, dword_ptr(info as u64 + 4))?;
            a.add(eax, dword_ptr(info as u64 + 28))?;
            a.add(eax, dword_ptr(info as u64 + 24))?;
            a.cmp(eax, 0x1000 + 0x1_0000 + 486)?;
            bit_if_equal(a, 6)?;
            a.mov(eax, ebx)?;
            a.ret()
        }),
    );
    assert_eq!(
        code,
        0x7F,
        "the checks that failed: {:07b} {}",
        !code & 0x7F,
        text
    );
}

/// A program builder at `BASE` whose stack reserve and commit sizes are
/// `reserve` and `commit`.
fn with_stack(reserve: u32, commit: u32) -> Builder {
    let mut b = Builder::exe(BASE);
    b.stack(reserve, commit);
    b
}

/// A stack's reservation goes 64 KB below its 64 KB multiple of the
/// reserve, as on Windows 98, whose main thread and CreateThread's
/// threads of a program with a 20 KB reserve have 128 KB between
/// VirtualQuery's AllocationBase and the TIB's stack top. Watcom's C
/// library takes the allocation base plus 76 KB as the lowest its
/// stack may go on Windows 95 and 98 (Cryo's Riverworld stops with
/// "Stack Overflow!" without it). A bit each in the exit code.
#[test]
fn a_stack_reservation_has_64_kb_below_the_stack() {
    let names: &[&str] = &["VirtualQuery", "CreateThread", "WaitForSingleObject"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let b = with_stack(0x5000, 0x5000);
    let program = program_with(b, false, imports, &[0; 0x100], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let info = l.at(0x40) as i32;
        let thread_info = l.at(0x80) as i32;
        let thread_span = l.at(0xC0);
        let mut over = a.create_label();
        a.xor(ebx, ebx)?;
        // The main thread's stack, from its allocation base to its top.
        push_args(a, &[info, 28])?;
        a.push(esp)?;
        a.call(f("VirtualQuery"))?;
        a.mov(eax, dword_ptr(4).fs())?;
        a.sub(eax, dword_ptr(info as u64 + 4))?;
        a.cmp(eax, 0x2_0000)?;
        bit_if_equal(a, 0)?;
        // Its committed pages end at the top.
        a.mov(eax, dword_ptr(info as u64))?;
        a.add(eax, dword_ptr(info as u64 + 12))?;
        a.cmp(eax, dword_ptr(4).fs())?;
        bit_if_equal(a, 1)?;
        // A thread with the program's stack size, which measures its own:
        // its parameter, flags and where its id goes (which Windows 98
        // needs).
        push_args(a, &[0, 0, l.at(0xC4) as i32])?;
        // Its address, which the CALL over it pushes.
        a.call(over)?;
        push_args(a, &[thread_info, 28])?;
        a.push(esp)?;
        a.call(f("VirtualQuery"))?;
        a.mov(eax, dword_ptr(4).fs())?;
        a.sub(eax, dword_ptr(thread_info as u64 + 4))?;
        a.mov(dword_ptr(thread_span), eax)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        push_args(a, &[0, 0])?;
        a.call(f("CreateThread"))?;
        a.push(-1)?;
        a.push(eax)?;
        a.call(f("WaitForSingleObject"))?;
        a.cmp(dword_ptr(thread_span), 0x2_0000)?;
        bit_if_equal(a, 2)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, text) = run("stack_floor", program);
    assert_eq!(
        code,
        7,
        "the checks that failed: {:03b} {}",
        !code & 7,
        text
    );
}

/// A thread's stack grows down to the floor below it, and a page fault in
/// the floor is a stack overflow: a thread with a 128 KB stack, 64 KB of
/// it committed, reads 96 KB below its top and then 32 KB into the floor,
/// and the unhandled exception filter ends the program with a bit each
/// for the exception's code, its address and the read that grew the
/// stack.
#[test]
fn a_stack_grows_to_its_floor_and_overflows_in_it() {
    let names: &[&str] = &[
        "SetUnhandledExceptionFilter",
        "CreateThread",
        "WaitForSingleObject",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let b = with_stack(0x1_0000, 0x1000);
    let program = program_with(b, false, imports, &[0; 0x10], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let (grew, floor, id) = (l.at(0), l.at(4), l.at(8));
        let mut over_filter = a.create_label();
        let mut over_thread = a.create_label();
        // The filter, whose address the CALL over it pushes as
        // SetUnhandledExceptionFilter's argument: the record's code at
        // 0, the fault's address at 24.
        a.call(over_filter)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(ecx, dword_ptr(eax))?;
        a.xor(ebx, ebx)?;
        a.cmp(dword_ptr(ecx), 0xC000_00FDu32 as i32)?;
        bit_if_equal(a, 0)?;
        a.mov(eax, dword_ptr(ecx + 24))?;
        a.cmp(eax, dword_ptr(floor))?;
        bit_if_equal(a, 1)?;
        a.cmp(dword_ptr(grew), 1)?;
        bit_if_equal(a, 2)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()?;
        a.set_label(&mut over_filter)?;
        a.call(f("SetUnhandledExceptionFilter"))?;
        // A thread with a 128 KB stack: its parameter, flags and where
        // its id goes, then its address, which the CALL over it pushes.
        push_args(a, &[0, 0, id as i32])?;
        a.call(over_thread)?;
        a.mov(eax, dword_ptr(4).fs())?;
        a.mov(ecx, dword_ptr(eax - 0x1_8000))?;
        a.mov(dword_ptr(grew), 1)?;
        a.sub(eax, 0x2_8000)?;
        a.mov(dword_ptr(floor), eax)?;
        a.mov(ecx, dword_ptr(eax))?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut over_thread)?;
        push_args(a, &[0, 0x2_0000])?;
        a.call(f("CreateThread"))?;
        a.push(-1)?;
        a.push(eax)?;
        a.call(f("WaitForSingleObject"))?;
        // The thread ended without a fault.
        a.xor(eax, eax)?;
        a.ret()
    });
    let (code, text) = run("stack_overflow", program);
    assert_eq!(
        code,
        7,
        "the checks that failed: {:03b} {}",
        !code & 7,
        text
    );
}

/// A heap of its own with a maximum size, a moveable global block, and a
/// mapping of the swap file viewed twice. A bit each in the exit code.
#[test]
fn a_program_uses_heaps_global_memory_and_mappings() {
    const GMEM_MOVEABLE: i32 = 2;
    const PAGE_READWRITE: i32 = 4;
    const FILE_MAP_WRITE: i32 = 2;
    const FILE_MAP_READ: i32 = 4;
    let names: &[&str] = &[
        "HeapCreate",
        "HeapAlloc",
        "HeapDestroy",
        "GlobalAlloc",
        "GlobalLock",
        "GlobalFlags",
        "CreateFileMappingA",
        "MapViewOfFile",
        "UnmapViewOfFile",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let (code, text) = run(
        "heaps",
        program(BASE, false, imports, &[0; 0x40], |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            a.xor(ebx, ebx)?;
            // 64 KB at most: a larger block doesn't fit, a small one does.
            push_args(a, &[0, 0x1000, 0x1_0000])?;
            a.call(f("HeapCreate"))?;
            a.mov(esi, eax)?;
            push_args(a, &[0, 0x1_0001])?;
            a.push(esi)?;
            a.call(f("HeapAlloc"))?;
            a.mov(edi, eax)?;
            push_args(a, &[8, 0x100])?;
            a.push(esi)?;
            a.call(f("HeapAlloc"))?;
            a.test(eax, eax)?;
            a.setne(al)?;
            a.test(edi, edi)?;
            a.sete(ah)?;
            a.cmp(ax, 0x0101)?;
            bit_if_equal(a, 0)?;
            a.push(esi)?;
            a.call(f("HeapDestroy"))?;
            a.cmp(eax, 1)?;
            bit_if_equal(a, 1)?;
            // A moveable block's handle points at its address.
            push_args(a, &[GMEM_MOVEABLE, 16])?;
            a.call(f("GlobalAlloc"))?;
            a.mov(esi, eax)?;
            a.push(esi)?;
            a.call(f("GlobalLock"))?;
            a.cmp(eax, dword_ptr(esi))?;
            bit_if_equal(a, 2)?;
            a.push(esi)?;
            a.call(f("GlobalFlags"))?;
            a.cmp(eax, 1)?;
            bit_if_equal(a, 3)?;
            // Two views of a mapping, at one address in the shared arena.
            push_args(a, &[-1, 0, PAGE_READWRITE, 0, 0x2000, 0])?;
            a.call(f("CreateFileMappingA"))?;
            a.mov(ebp, eax)?;
            push_args(a, &[FILE_MAP_WRITE, 0, 0, 0])?;
            a.push(ebp)?;
            a.call(f("MapViewOfFile"))?;
            a.mov(esi, eax)?;
            push_args(a, &[FILE_MAP_READ, 0, 0, 0])?;
            a.push(ebp)?;
            a.call(f("MapViewOfFile"))?;
            a.mov(edi, eax)?;
            a.cmp(esi, edi)?;
            bit_if_equal(a, 4)?;
            // The data stays while one view is left.
            a.mov(dword_ptr(esi + 0x1000), 7)?;
            a.push(esi)?;
            a.call(f("UnmapViewOfFile"))?;
            a.cmp(dword_ptr(edi + 0x1000), 7)?;
            bit_if_equal(a, 5)?;
            a.mov(eax, ebx)?;
            a.ret()
        }),
    );
    assert_eq!(
        code,
        0x3F,
        "the checks that failed: {:06b} {}",
        !code & 0x3F,
        text
    );
}

/// Run T.EXE from a folder with `files` to its end, on a machine with
/// `memory_mb` MB of RAM; its exit code and what it printed.
fn run_files_in(test: &str, files: &[(&str, Vec<u8>)], memory_mb: usize) -> (u8, String) {
    let (code, text, _) = run_files_counted(test, files, memory_mb);
    (code, text)
}

/// `run_files_in`, with the paging counts of the run, as they were at
/// the end of its last batch that ran before the built-in Windows gave
/// its memory back and its counts went with it.
fn run_files_counted(
    test: &str,
    files: &[(&str, Vec<u8>)],
    memory_mb: usize,
) -> (u8, String, rust_dos::win32::PagingCounts) {
    let mut cpu = Cpu::with_memory(scratch(test, files), memory_mb);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    let mut counts = rust_dos::win32::PagingCounts::default();
    let mut ended = false;
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        let stop = run_batch(&mut cpu, &mut NoHook, false);
        if cpu.bus.win32.active() {
            counts = rust_dos::win32::paging_counts(&cpu.bus);
        }
        if stop == StopReason::ShellReloaded {
            ended = true;
            break;
        }
    }
    assert!(ended, "the program didn't end: {:?}", printed(&cpu));
    assert!(!cpu.bus.win32.active());
    (cpu.errorlevel, printed(&cpu), counts)
}

/// A program whose image is larger than the machine's memory: 24 MB of
/// initialized data on a 16 MB machine, as Shadow of the Horned Rat loads
/// a DLL of 10 MB of bitmaps beside its own memory. The image's pages go
/// out to the page file as the loader maps them, and come back as the
/// program touches them: it finds each page's number there, writes a
/// value to each page, and finds the values after the pages went out
/// again. A bit each in the exit code.
#[test]
fn an_image_larger_than_memory_loads_and_its_pages_come_back() {
    const PAGES: u32 = 24 * 256;
    const MARK: u32 = 0x3C3C_0000;
    let mut data = vec![0u8; (PAGES * 0x1000) as usize];
    for page in 0..PAGES {
        let at = (page * 0x1000) as usize;
        data[at..at + 4].copy_from_slice(&page.to_le_bytes());
    }
    // The page at EAX << 12 of the data at ESI, in EAX: whether it has
    // its number (EDX) at 0, and with `mark` the number xor MARK at 8.
    let compare = |a: &mut CodeAssembler, wrong: CodeLabel, mark: bool| {
        a.mov(eax, edx)?;
        a.shl(eax, 12)?;
        a.cmp(dword_ptr(esi + eax), edx)?;
        a.jne(wrong)?;
        if mark {
            a.mov(ecx, edx)?;
            a.xor(ecx, MARK as i32)?;
            a.cmp(dword_ptr(esi + eax + 8), ecx)?;
            a.jne(wrong)?;
        }
        Ok::<(), IcedError>(())
    };
    let exe = program(BASE, false, &[], &data, |a, l| {
        a.xor(ebx, ebx)?;
        a.mov(esi, l.at(0) as u32)?;
        for (bit, mark) in [(0, false), (1, true)] {
            if mark {
                let mut write = a.create_label();
                a.xor(edx, edx)?;
                a.set_label(&mut write)?;
                a.mov(eax, edx)?;
                a.shl(eax, 12)?;
                a.mov(ecx, edx)?;
                a.xor(ecx, MARK as i32)?;
                a.mov(dword_ptr(esi + eax + 8), ecx)?;
                a.inc(edx)?;
                a.cmp(edx, PAGES as i32)?;
                a.jne(write)?;
            }
            let mut check = a.create_label();
            let mut wrong = a.create_label();
            a.xor(edx, edx)?;
            a.set_label(&mut check)?;
            compare(a, wrong, mark)?;
            a.inc(edx)?;
            a.cmp(edx, PAGES as i32)?;
            a.jne(check)?;
            a.set_label(&mut wrong)?;
            a.cmp(edx, PAGES as i32)?;
            bit_if_equal(a, bit)?;
        }
        a.mov(eax, ebx)?;
        a.ret()
    });
    let test = "image_larger_than_memory";
    let (code, text) = run_files_in(test, &[("T.EXE", exe)], 16);
    assert_eq!(code, 3, "the checks that failed: {:02b} {}", !code & 3, text);
}

/// A read-only mapping of a file larger than the machine's memory, as
/// Windows 95 has it: making and viewing it takes no memory, a page is
/// read from the file when it is touched, by the program or by a system
/// call reading the view (WriteFile), and pages not used lately make
/// room for others, read again when they are touched again. Submarine
/// Titans maps several hundred MB of data files whole on a 128 MB
/// machine. A bit each in the exit code.
#[test]
fn a_mapping_of_a_file_larger_than_memory_reads_pages_as_they_are_touched() {
    const PAGES: u32 = 24 * 256;
    const MARK: u32 = 0x1234_5678;
    const TEXT_AT: u32 = 3000 * 0x1000 + 0x10;
    const TEXT: &[u8] = b"read from the mapping\r\n";
    const GENERIC_READ: i32 = 0x8000_0000u32 as i32;
    const FILE_SHARE_READ: i32 = 1;
    const OPEN_EXISTING: i32 = 3;
    const PAGE_READONLY: i32 = 2;
    const FILE_MAP_READ: i32 = 4;
    const MEM_COMMIT: i32 = 0x1000;
    // Each page starts with its number; the first has MARK after it.
    let mut file = vec![0u8; (PAGES * 0x1000) as usize];
    for page in 0..PAGES {
        let at = (page * 0x1000) as usize;
        file[at..at + 4].copy_from_slice(&page.to_le_bytes());
    }
    file[4..8].copy_from_slice(&MARK.to_le_bytes());
    file[TEXT_AT as usize..TEXT_AT as usize + TEXT.len()].copy_from_slice(TEXT);
    let names: &[&str] = &[
        "CreateFileA",
        "CreateFileMappingA",
        "MapViewOfFile",
        "IsBadReadPtr",
        "VirtualQuery",
        "GetStdHandle",
        "WriteFile",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // Data: the file's name at 0, WriteFile's count at 10h, and a
    // MEMORY_BASIC_INFORMATION at 20h.
    let mut data = b"BIG.DAT\0".to_vec();
    data.resize(0x40, 0);
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let (written, info) = (l.at(0x10), l.at(0x20));
        a.xor(ebx, ebx)?;
        push_args(
            a,
            &[l.at(0) as i32, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0],
        )?;
        a.call(f("CreateFileA"))?;
        push_args(a, &[PAGE_READONLY, 0, 0, 0])?;
        a.push(0)?;
        a.push(eax)?;
        a.call(f("CreateFileMappingA"))?;
        a.test(eax, eax)?;
        a.setne(cl)?;
        a.cmp(cl, 1)?;
        bit_if_equal(a, 0)?;
        push_args(a, &[FILE_MAP_READ, 0, 0, 0])?;
        a.push(eax)?;
        a.call(f("MapViewOfFile"))?;
        a.mov(esi, eax)?;
        // Pages not touched yet are there to IsBadReadPtr and committed
        // to VirtualQuery.
        a.push(0x1000)?;
        a.lea(eax, dword_ptr(esi + 0x140_0000))?;
        a.push(eax)?;
        a.call(f("IsBadReadPtr"))?;
        a.cmp(eax, 0)?;
        bit_if_equal(a, 1)?;
        a.push(28)?;
        a.push(info as i32)?;
        a.lea(eax, dword_ptr(esi + 0x100_0000))?;
        a.push(eax)?;
        a.call(f("VirtualQuery"))?;
        a.cmp(dword_ptr(info + 16), MEM_COMMIT)?;
        bit_if_equal(a, 2)?;
        // WriteFile reads a page of the view the program never touched.
        a.push(STD_OUTPUT_HANDLE)?;
        a.call(f("GetStdHandle"))?;
        a.push(0)?;
        a.push(written as i32)?;
        a.push(TEXT.len() as i32)?;
        a.lea(ecx, dword_ptr(esi + TEXT_AT))?;
        a.push(ecx)?;
        a.push(eax)?;
        a.call(f("WriteFile"))?;
        a.cmp(dword_ptr(written), TEXT.len() as i32)?;
        bit_if_equal(a, 3)?;
        // Every page has its number, more of them than memory holds.
        let mut next = a.create_label();
        let mut wrong = a.create_label();
        a.xor(edx, edx)?;
        a.set_label(&mut next)?;
        a.mov(eax, edx)?;
        a.shl(eax, 12)?;
        a.cmp(dword_ptr(esi + eax), edx)?;
        a.jne(wrong)?;
        a.inc(edx)?;
        a.cmp(edx, PAGES as i32)?;
        a.jne(next)?;
        a.set_label(&mut wrong)?;
        a.cmp(edx, PAGES as i32)?;
        bit_if_equal(a, 4)?;
        // The first page, given back for the later ones, is read again.
        a.cmp(dword_ptr(esi + 4), MARK as i32)?;
        bit_if_equal(a, 5)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, text) = run_files_in(
        "mapping_larger_than_memory",
        &[("T.EXE", exe), ("BIG.DAT", file)],
        16,
    );
    assert_eq!(
        code,
        0x3F,
        "the checks that failed: {:06b} {}",
        !code & 0x3F,
        text
    );
    assert_eq!(text, "read from the mapping\r\n");
}

/// A view of a read-write mapping of a file writes back the pages it
/// read, here one that it changed, and leaves the rest of the file as it
/// was. A bit each in the exit code.
#[test]
fn a_read_write_mapping_writes_back_only_the_pages_it_read() {
    const GENERIC_READ_WRITE: i32 = 0xC000_0000u32 as i32;
    const OPEN_EXISTING: i32 = 3;
    const PAGE_READWRITE: i32 = 4;
    const FILE_MAP_WRITE: i32 = 2;
    // Three pages of 1s, 2s and 3s.
    let file: Vec<u8> = (1..=3u8).flat_map(|b| [b; 0x1000]).collect();
    let names: &[&str] = &[
        "CreateFileA",
        "CreateFileMappingA",
        "MapViewOfFile",
        "UnmapViewOfFile",
        "CloseHandle",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = b"RW.DAT\0".to_vec();
    data.resize(0x10, 0);
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.xor(ebx, ebx)?;
        push_args(
            a,
            &[l.at(0) as i32, GENERIC_READ_WRITE, 0, 0, OPEN_EXISTING, 0, 0],
        )?;
        a.call(f("CreateFileA"))?;
        a.mov(edi, eax)?;
        push_args(a, &[0, PAGE_READWRITE, 0, 0, 0])?;
        a.push(edi)?;
        a.call(f("CreateFileMappingA"))?;
        a.mov(ebp, eax)?;
        push_args(a, &[FILE_MAP_WRITE, 0, 0, 0])?;
        a.push(ebp)?;
        a.call(f("MapViewOfFile"))?;
        a.mov(esi, eax)?;
        a.cmp(byte_ptr(esi + 0x1004), 2)?;
        bit_if_equal(a, 0)?;
        a.mov(byte_ptr(esi + 0x1005), 0x55)?;
        a.push(esi)?;
        a.call(f("UnmapViewOfFile"))?;
        a.cmp(eax, 1)?;
        bit_if_equal(a, 1)?;
        a.push(ebp)?;
        a.call(f("CloseHandle"))?;
        a.push(edi)?;
        a.call(f("CloseHandle"))?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let test = "mapping_writes_back";
    let (code, text) = run_files_in(test, &[("T.EXE", exe), ("RW.DAT", file.clone())], 16);
    assert_eq!(code, 3, "the checks that failed: {:02b} {}", !code & 3, text);
    let mut expected = file;
    expected[0x1005] = 0x55;
    let written = fs::read(PathBuf::from("target/test_win32").join(test).join("RW.DAT")).unwrap();
    assert!(written == expected, "the file isn't the one expected");
}

/// The data file of the mapping tests that write every page: `pages`
/// pages, each starting with its number.
fn numbered_pages(pages: u32) -> Vec<u8> {
    let mut file = vec![0u8; (pages * 0x1000) as usize];
    for page in 0..pages {
        let at = (page * 0x1000) as usize;
        file[at..at + 4].copy_from_slice(&page.to_le_bytes());
    }
    file
}

/// Write `page ^ mark` at offset 8 of each of `pages` pages of the view
/// at ESI, then check twice that each still has its number at 0 and that
/// value at 8, setting `bit` of EBX if all do the first time and the next
/// bit if they do the second, when pages that left memory once come back
/// a second time. Uses EAX, ECX and EDX.
fn write_and_check_every_page(
    a: &mut CodeAssembler,
    pages: u32,
    mark: u32,
    bit: u32,
) -> Result<(), IcedError> {
    let mut write = a.create_label();
    a.xor(edx, edx)?;
    a.set_label(&mut write)?;
    a.mov(eax, edx)?;
    a.shl(eax, 12)?;
    a.mov(ecx, edx)?;
    a.xor(ecx, mark as i32)?;
    a.mov(dword_ptr(esi + eax + 8), ecx)?;
    a.inc(edx)?;
    a.cmp(edx, pages as i32)?;
    a.jne(write)?;
    for pass in 0..2 {
        let mut check = a.create_label();
        let mut wrong = a.create_label();
        a.xor(edx, edx)?;
        a.set_label(&mut check)?;
        a.mov(eax, edx)?;
        a.shl(eax, 12)?;
        a.cmp(dword_ptr(esi + eax), edx)?;
        a.jne(wrong)?;
        a.mov(ecx, edx)?;
        a.xor(ecx, mark as i32)?;
        a.cmp(dword_ptr(esi + eax + 8), ecx)?;
        a.jne(wrong)?;
        a.inc(edx)?;
        a.cmp(edx, pages as i32)?;
        a.jne(check)?;
        a.set_label(&mut wrong)?;
        a.cmp(edx, pages as i32)?;
        bit_if_equal(a, bit + pass)?;
    }
    Ok(())
}

/// The paging of a run that went three times through a view of `pages`
/// pages, more than memory holds (`write_and_check_every_page`). Each
/// pass brings most of its pages in, and none twice: fewer than three
/// times `pages` in all, where views that thrash bring in millions. A
/// search for pages to give back gives back a batch, so it serves many
/// faults: one search for every 16 pages brought in, at most.
fn paged_a_view_without_thrashing(counts: rust_dos::win32::PagingCounts, pages: u32) {
    let faults = counts.ins + counts.reads + counts.zero_ins;
    assert!(faults > pages as u64, "{counts:?}");
    assert!(faults < 3 * pages as u64, "pages came in again: {counts:?}");
    assert!(counts.sweeps * 16 <= faults, "{counts:?}");
}

/// A copy-on-write view (PAGE_WRITECOPY, FILE_MAP_COPY) of a file larger
/// than the machine's memory, every page of it written, as Oni maps and
/// fixes up its level files: the written pages leave memory for the page
/// file and come back from there, and the file keeps what it had. Then,
/// with memory full of the view's pages, services write and read memory
/// the program committed and never touched (ReadFile into it, WriteFile
/// from it), whose pages need room that only the view's pages can make.
/// Windows 98 pages all of it. A bit each in the exit code.
#[test]
fn a_copy_on_write_mapping_larger_than_memory_sends_written_pages_to_the_page_file() {
    const PAGES: u32 = 24 * 256;
    const MARK: u32 = 0xA5A5_0000;
    const TEXT: &[u8] = b"read into memory the page file held\r\n";
    const GENERIC_READ: i32 = 0x8000_0000u32 as i32;
    const FILE_SHARE_READ: i32 = 1;
    const OPEN_EXISTING: i32 = 3;
    const PAGE_WRITECOPY: i32 = 8;
    const FILE_MAP_COPY: i32 = 1;
    const MEM_COMMIT: i32 = 0x1000;
    const PAGE_READWRITE: i32 = 4;
    const BUFFER: i32 = 0x10000;
    let file = numbered_pages(PAGES);
    let names: &[&str] = &[
        "CreateFileA",
        "CreateFileMappingA",
        "MapViewOfFile",
        "VirtualAlloc",
        "ReadFile",
        "GetStdHandle",
        "WriteFile",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // Data: the files' names at 0 and 10h, ReadFile's count at 20h and
    // WriteFile's at 24h.
    let mut data = b"BIG.DAT\0".to_vec();
    data.resize(0x10, 0);
    data.extend_from_slice(b"SMALL.TXT\0");
    data.resize(0x30, 0);
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let (read, written) = (l.at(0x20), l.at(0x24));
        let open = |a: &mut CodeAssembler, name: u64| {
            push_args(
                a,
                &[name as i32, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0],
            )?;
            a.call(f("CreateFileA"))
        };
        a.xor(ebx, ebx)?;
        open(a, l.at(0))?;
        push_args(a, &[PAGE_WRITECOPY, 0, 0, 0])?;
        a.push(0)?;
        a.push(eax)?;
        a.call(f("CreateFileMappingA"))?;
        push_args(a, &[FILE_MAP_COPY, 0, 0, 0])?;
        a.push(eax)?;
        a.call(f("MapViewOfFile"))?;
        a.mov(esi, eax)?;
        a.test(esi, esi)?;
        a.setne(cl)?;
        a.cmp(cl, 1)?;
        bit_if_equal(a, 0)?;
        write_and_check_every_page(a, PAGES, MARK, 1)?;
        // Committed, in the page file and never touched.
        push_args(a, &[0, BUFFER, MEM_COMMIT, PAGE_READWRITE])?;
        a.call(f("VirtualAlloc"))?;
        a.mov(edi, eax)?;
        open(a, l.at(0x10))?;
        a.push(0)?;
        a.push(read as i32)?;
        a.push(TEXT.len() as i32)?;
        a.lea(ecx, dword_ptr(edi + 0x8000))?;
        a.push(ecx)?;
        a.push(eax)?;
        a.call(f("ReadFile"))?;
        a.cmp(dword_ptr(read), TEXT.len() as i32)?;
        bit_if_equal(a, 3)?;
        a.push(STD_OUTPUT_HANDLE)?;
        a.call(f("GetStdHandle"))?;
        a.push(0)?;
        a.push(written as i32)?;
        a.push(TEXT.len() as i32)?;
        a.lea(ecx, dword_ptr(edi + 0x8000))?;
        a.push(ecx)?;
        a.push(eax)?;
        a.call(f("WriteFile"))?;
        a.cmp(dword_ptr(written), TEXT.len() as i32)?;
        bit_if_equal(a, 4)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let test = "mapping_copy_on_write_pages";
    let files = [
        ("T.EXE", exe),
        ("BIG.DAT", file.clone()),
        ("SMALL.TXT", TEXT.to_vec()),
    ];
    let (code, text, counts) = run_files_counted(test, &files, 16);
    assert_eq!(code, 0x1F, "the checks that failed: {:05b} {}", !code & 0x1F, text);
    paged_a_view_without_thrashing(counts, PAGES);
    assert_eq!(text.as_bytes(), TEXT);
    let after = fs::read(PathBuf::from("target/test_win32").join(test).join("BIG.DAT")).unwrap();
    assert!(after == file, "the file of a copy-on-write view changed");
}

/// A read-write view of a file larger than the machine's memory, every
/// page of it written: the written pages are written to the file as they
/// leave memory, and read from it again when they are touched again. A
/// bit each in the exit code.
#[test]
fn a_read_write_mapping_larger_than_memory_writes_pages_to_its_file_as_they_leave() {
    const PAGES: u32 = 24 * 256;
    const MARK: u32 = 0x5A5A_0000;
    const GENERIC_READ_WRITE: i32 = 0xC000_0000u32 as i32;
    const OPEN_EXISTING: i32 = 3;
    const PAGE_READWRITE: i32 = 4;
    const FILE_MAP_WRITE: i32 = 2;
    let file = numbered_pages(PAGES);
    let names: &[&str] = &[
        "CreateFileA",
        "CreateFileMappingA",
        "MapViewOfFile",
        "UnmapViewOfFile",
        "CloseHandle",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = b"BIG.DAT\0".to_vec();
    data.resize(0x10, 0);
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.xor(ebx, ebx)?;
        push_args(
            a,
            &[l.at(0) as i32, GENERIC_READ_WRITE, 0, 0, OPEN_EXISTING, 0, 0],
        )?;
        a.call(f("CreateFileA"))?;
        a.mov(edi, eax)?;
        push_args(a, &[PAGE_READWRITE, 0, 0, 0])?;
        a.push(0)?;
        a.push(edi)?;
        a.call(f("CreateFileMappingA"))?;
        a.mov(ebp, eax)?;
        push_args(a, &[FILE_MAP_WRITE, 0, 0, 0])?;
        a.push(ebp)?;
        a.call(f("MapViewOfFile"))?;
        a.mov(esi, eax)?;
        a.test(esi, esi)?;
        a.setne(cl)?;
        a.cmp(cl, 1)?;
        bit_if_equal(a, 0)?;
        write_and_check_every_page(a, PAGES, MARK, 1)?;
        a.push(esi)?;
        a.call(f("UnmapViewOfFile"))?;
        a.push(ebp)?;
        a.call(f("CloseHandle"))?;
        a.push(edi)?;
        a.call(f("CloseHandle"))?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let test = "mapping_read_write_pages";
    let files = [("T.EXE", exe), ("BIG.DAT", file.clone())];
    let (code, text, counts) = run_files_counted(test, &files, 16);
    assert_eq!(code, 7, "the checks that failed: {:03b} {}", !code & 7, text);
    paged_a_view_without_thrashing(counts, PAGES);
    // The pages that left memory are in the file already, the rest since
    // the view went.
    let after = fs::read(PathBuf::from("target/test_win32").join(test).join("BIG.DAT")).unwrap();
    let mut expected = file;
    for page in 0..PAGES {
        let at = (page * 0x1000 + 8) as usize;
        expected[at..at + 4].copy_from_slice(&(page ^ MARK).to_le_bytes());
    }
    assert!(after == expected, "the file doesn't have what the view wrote");
}

/// A program whose image and a copy-on-write view of a file, 12 MB each,
/// are together more than the 16 MB machine holds, and whose loops touch
/// a page of each in turn: it writes `page ^ mark` at offset 8 of every
/// page of both, then checks twice that each has its number at 0 and its
/// value at 8. The image's pages and the view's written ones go out to
/// the page file on one clock and come back, and neither kind thrashes
/// for the other. A bit each in the exit code.
#[test]
fn an_image_and_a_copy_on_write_view_larger_than_memory_together_page() {
    const PAGES: u32 = 12 * 256;
    const IMAGE_MARK: u32 = 0x6969_0000;
    const VIEW_MARK: u32 = 0x9696_0000;
    const GENERIC_READ: i32 = 0x8000_0000u32 as i32;
    const FILE_SHARE_READ: i32 = 1;
    const OPEN_EXISTING: i32 = 3;
    const PAGE_WRITECOPY: i32 = 8;
    const FILE_MAP_COPY: i32 = 1;
    let names: &[&str] = &["CreateFileA", "CreateFileMappingA", "MapViewOfFile"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // Data: the file's name in the first page, after its number.
    let mut data = numbered_pages(PAGES);
    data[0x10..0x18].copy_from_slice(b"BIG.DAT\0");
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.xor(ebx, ebx)?;
        push_args(
            a,
            &[l.at(0x10) as i32, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0],
        )?;
        a.call(f("CreateFileA"))?;
        push_args(a, &[PAGE_WRITECOPY, 0, 0, 0])?;
        a.push(0)?;
        a.push(eax)?;
        a.call(f("CreateFileMappingA"))?;
        push_args(a, &[FILE_MAP_COPY, 0, 0, 0])?;
        a.push(eax)?;
        a.call(f("MapViewOfFile"))?;
        a.mov(edi, eax)?;
        a.mov(esi, l.at(0) as u32)?;
        a.test(edi, edi)?;
        a.setne(cl)?;
        a.cmp(cl, 1)?;
        bit_if_equal(a, 0)?;
        let mut write = a.create_label();
        a.xor(edx, edx)?;
        a.set_label(&mut write)?;
        a.mov(eax, edx)?;
        a.shl(eax, 12)?;
        for (base, mark) in [(esi, IMAGE_MARK), (edi, VIEW_MARK)] {
            a.mov(ecx, edx)?;
            a.xor(ecx, mark as i32)?;
            a.mov(dword_ptr(base + eax + 8), ecx)?;
        }
        a.inc(edx)?;
        a.cmp(edx, PAGES as i32)?;
        a.jne(write)?;
        for pass in 0..2 {
            let mut check = a.create_label();
            let mut wrong = a.create_label();
            a.xor(edx, edx)?;
            a.set_label(&mut check)?;
            a.mov(eax, edx)?;
            a.shl(eax, 12)?;
            for (base, mark) in [(esi, IMAGE_MARK), (edi, VIEW_MARK)] {
                a.cmp(dword_ptr(base + eax), edx)?;
                a.jne(wrong)?;
                a.mov(ecx, edx)?;
                a.xor(ecx, mark as i32)?;
                a.cmp(dword_ptr(base + eax + 8), ecx)?;
                a.jne(wrong)?;
            }
            a.inc(edx)?;
            a.cmp(edx, PAGES as i32)?;
            a.jne(check)?;
            a.set_label(&mut wrong)?;
            a.cmp(edx, PAGES as i32)?;
            bit_if_equal(a, 1 + pass)?;
        }
        a.mov(eax, ebx)?;
        a.ret()
    });
    let test = "image_and_copy_on_write_view";
    let file = numbered_pages(PAGES);
    let files = [("T.EXE", exe), ("BIG.DAT", file.clone())];
    let (code, text, counts) = run_files_counted(test, &files, 16);
    assert_eq!(code, 7, "the checks that failed: {:03b} {}", !code & 7, text);
    paged_a_view_without_thrashing(counts, 2 * PAGES);
    // Both kinds left memory.
    assert!(counts.outs > PAGES as u64 / 2, "{counts:?}");
    assert!(counts.evicted > PAGES as u64 / 2, "{counts:?}");
    let after = fs::read(PathBuf::from("target/test_win32").join(test).join("BIG.DAT")).unwrap();
    assert!(after == file, "the file of a copy-on-write view changed");
}

/// A CD-ROM read that the system finishes after the call, into a buffer
/// on a page of a read-write view of a file that left memory while the
/// read waited: the program reads through the rest of the view, more
/// than memory holds, before it waits for the read. The system reads the
/// page in again to write the sector there, as the program's own write
/// would. A bit each in the exit code.
#[test]
fn a_read_finished_later_into_a_view_page_that_left_memory_reaches_it() {
    const PAGES: u32 = 24 * 256;
    const GENERIC_READ_WRITE: i32 = 0xC000_0000u32 as i32;
    const OPEN_EXISTING: i32 = 3;
    const PAGE_READWRITE: i32 = 4;
    const FILE_MAP_WRITE: i32 = 2;
    const SRB: u32 = 0x40;
    const EVENT: u32 = 0x100;
    let dir = cdimage::scratch("wnaspi32_view");
    let image = cdimage::iso("TESTDISC", &[cdimage::file("HELLO.TXT", b"hello")]);
    fs::write(dir.join("GAME.BIN"), cdimage::mode1_2352(&image)).unwrap();
    let cue = dir.join("GAME.CUE");
    let sheet = "FILE \"GAME.BIN\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n";
    fs::write(&cue, sheet).unwrap();

    let file = numbered_pages(PAGES);
    let aspi: &[&str] = &["GetASPI32SupportInfo", "SendASPI32Command"];
    let kernel: &[&str] = &[
        "CreateFileA",
        "CreateFileMappingA",
        "MapViewOfFile",
        "UnmapViewOfFile",
        "CloseHandle",
        "CreateEventA",
        "WaitForSingleObject",
    ];
    let imports: &[(&str, &[&str])] = &[("WNASPI32.DLL", aspi), ("KERNEL32.DLL", kernel)];
    // Data: the file's name at 0, a READ(10) of the primary volume
    // descriptor with SRB_EVENT_NOTIFY at SRB, its event at EVENT.
    let mut data = b"BIG.DAT\0".to_vec();
    data.resize(0x110, 0);
    let mut srb = read10_srb(16);
    srb[3] |= 0x40;
    data[SRB as usize..SRB as usize + srb.len()].copy_from_slice(&srb);
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| match aspi.iter().position(|n| *n == name) {
            Some(i) => l.import(i),
            None => l.import(aspi.len() + kernel.iter().position(|n| *n == name).unwrap()),
        };
        a.xor(ebx, ebx)?;
        push_args(
            a,
            &[l.at(0) as i32, GENERIC_READ_WRITE, 0, 0, OPEN_EXISTING, 0, 0],
        )?;
        a.call(f("CreateFileA"))?;
        a.mov(edi, eax)?;
        push_args(a, &[PAGE_READWRITE, 0, 0, 0])?;
        a.push(0)?;
        a.push(edi)?;
        a.call(f("CreateFileMappingA"))?;
        a.mov(ebp, eax)?;
        push_args(a, &[FILE_MAP_WRITE, 0, 0, 0])?;
        a.push(ebp)?;
        a.call(f("MapViewOfFile"))?;
        a.mov(esi, eax)?;
        // A manual-reset event, not signaled, in the block and kept.
        push_args(a, &[0, 1, 0, 0])?;
        a.call(f("CreateEventA"))?;
        a.mov(dword_ptr(l.at(SRB + 24)), eax)?;
        a.mov(dword_ptr(l.at(EVENT)), eax)?;
        // The read into the view's first page: pending, as the drive
        // spins up first.
        a.mov(dword_ptr(l.at(SRB + 0x10)), esi)?;
        a.push(l.at(SRB) as i32)?;
        a.call(f("SendASPI32Command"))?;
        a.add(esp, 4)?;
        a.cmp(eax, 0)?;
        bit_if_equal(a, 0)?;
        // Every other page has its number, and is written as the first
        // one was: more of them than memory holds, so the first page
        // leaves memory.
        let mut next = a.create_label();
        let mut wrong = a.create_label();
        a.mov(edx, 1)?;
        a.set_label(&mut next)?;
        a.mov(eax, edx)?;
        a.shl(eax, 12)?;
        a.cmp(dword_ptr(esi + eax), edx)?;
        a.jne(wrong)?;
        a.mov(dword_ptr(esi + eax + 8), edx)?;
        a.inc(edx)?;
        a.cmp(edx, PAGES as i32)?;
        a.jne(next)?;
        a.set_label(&mut wrong)?;
        a.cmp(edx, PAGES as i32)?;
        bit_if_equal(a, 1)?;
        // The read was still pending then, so it ends after the page left.
        a.cmp(byte_ptr(l.at(SRB + 1)), 0)?;
        bit_if_equal(a, 5)?;
        // The read ends, done, with the sector in the buffer.
        a.push(-1)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(f("WaitForSingleObject"))?;
        a.cmp(eax, 0)?;
        bit_if_equal(a, 2)?;
        a.cmp(byte_ptr(l.at(SRB + 1)), 1)?;
        bit_if_equal(a, 3)?;
        a.cmp(dword_ptr(esi + 1), 0x3030_4443)?;
        bit_if_equal(a, 4)?;
        a.push(esi)?;
        a.call(f("UnmapViewOfFile"))?;
        a.push(ebp)?;
        a.call(f("CloseHandle"))?;
        a.push(edi)?;
        a.call(f("CloseHandle"))?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let test = "aspi_into_view_page";
    let files = [("T.EXE", exe), ("BIG.DAT", file)];
    let mut cpu = Cpu::with_memory(scratch(test, &files), 16);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.bus
        .mount_drive(3, &cue, rust_dos::disk::MountOptions::default(), false)
        .unwrap();
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    let mut evicted = 0;
    let mut ended = false;
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        let stop = run_batch(&mut cpu, &mut NoHook, false);
        if cpu.bus.win32.active() {
            evicted = rust_dos::win32::paging_counts(&cpu.bus).evicted;
        }
        if stop == StopReason::ShellReloaded {
            ended = true;
            break;
        }
    }
    assert!(ended, "the program didn't end: {:?}", printed(&cpu));
    let (code, text) = (cpu.errorlevel, printed(&cpu));
    assert_eq!(code, 0x3F, "the checks that failed: {:06b} {}", !code & 0x3F, text);
    assert!(evicted as u32 > PAGES / 2, "{evicted} pages of the view left memory");
    // The sector reached the file too, when the view went.
    let after = fs::read(PathBuf::from("target/test_win32").join(test).join("BIG.DAT")).unwrap();
    assert_eq!(&after[1..6], b"CD001");
}

/// ReleaseStgMedium, as Windows' table of it has it: a global block no
/// object owns is freed, a stream and the object that owns a medium are
/// released, a block an object owns is left alone, and the medium is
/// TYMED_NULL with no owner after. A bit each in the exit code.
#[test]
fn release_stg_medium_frees_what_the_medium_holds() {
    const GMEM_MOVEABLE: i32 = 2;
    const TYMED_HGLOBAL: i32 = 1;
    const TYMED_ISTREAM: i32 = 4;
    let names: &[&str] = &["GlobalAlloc", "GlobalSize"];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", names),
        ("OLE32.DLL", &["ReleaseStgMedium"]),
    ];
    // Data: the count of Release calls at 0, an object's vtable at 10h,
    // the object at 20h, the STGMEDIUM at 30h.
    let (code, text) = run(
        "release_stg_medium",
        program(BASE, false, imports, &[0; 0x40], |a, l| {
            let mut release = a.create_label();
            let mut start = a.create_label();
            let medium = l.at(0x30);
            let release_medium = |a: &mut CodeAssembler| {
                a.push(medium as i32)?;
                a.call(l.import(2))
            };
            a.jmp(start)?;
            // The object's Release, stdcall with its interface.
            a.set_label(&mut release)?;
            a.inc(dword_ptr(l.at(0)))?;
            a.xor(eax, eax)?;
            a.ret_1(4)?;
            a.set_label(&mut start)?;
            a.xor(ebx, ebx)?;
            push_label(a, release)?;
            a.pop(dword_ptr(l.at(0x18)))?;
            a.mov(dword_ptr(l.at(0x20)), l.at(0x10) as i32)?;
            // A global block nobody owns: freed, and the type cleared.
            push_args(a, &[GMEM_MOVEABLE, 16])?;
            a.call(l.import(0))?;
            a.mov(esi, eax)?;
            a.mov(dword_ptr(medium), TYMED_HGLOBAL)?;
            a.mov(dword_ptr(medium + 4), esi)?;
            a.mov(dword_ptr(medium + 8), 0)?;
            release_medium(a)?;
            a.push(esi)?;
            a.call(l.import(1))?;
            a.test(eax, eax)?;
            bit_if_equal(a, 0)?;
            a.cmp(dword_ptr(medium), 0)?;
            bit_if_equal(a, 1)?;
            // A stream with an owner: both released, the owner cleared.
            a.mov(dword_ptr(medium), TYMED_ISTREAM)?;
            a.mov(dword_ptr(medium + 4), l.at(0x20) as i32)?;
            a.mov(dword_ptr(medium + 8), l.at(0x20) as i32)?;
            release_medium(a)?;
            a.cmp(dword_ptr(l.at(0)), 2)?;
            bit_if_equal(a, 2)?;
            a.cmp(dword_ptr(medium + 8), 0)?;
            bit_if_equal(a, 3)?;
            // A global block an object owns: only the owner released.
            push_args(a, &[GMEM_MOVEABLE, 16])?;
            a.call(l.import(0))?;
            a.mov(esi, eax)?;
            a.mov(dword_ptr(medium), TYMED_HGLOBAL)?;
            a.mov(dword_ptr(medium + 4), esi)?;
            a.mov(dword_ptr(medium + 8), l.at(0x20) as i32)?;
            release_medium(a)?;
            a.push(esi)?;
            a.call(l.import(1))?;
            a.cmp(eax, 16)?;
            bit_if_equal(a, 4)?;
            a.cmp(dword_ptr(l.at(0)), 3)?;
            bit_if_equal(a, 5)?;
            a.mov(eax, ebx)?;
            a.ret()
        }),
    );
    assert_eq!(
        code,
        0x3F,
        "the checks that failed: {:06b} {}",
        !code & 0x3F,
        text
    );
}

/// OLE32's CoFileTimeToDosDateTime and CoDosDateTimeToFileTime convert as
/// KERNEL32's FileTimeToDosDateTime and DosDateTimeToFileTime do, with no
/// time zone: 2001-03-15 12:34:56 is the DOS date 2A6Fh and time 645Ch
/// both ways, and a time before 1980 has no DOS date. A bit each in the
/// exit code.
#[test]
fn ole32_converts_between_file_times_and_dos_times() {
    const FILE_TIME: u64 = 0x01C0_AD4C_574A_9800;
    const BEFORE_1980: u64 = 0x01A8_E79F_E0A4_5300;
    let imports: &[(&str, &[&str])] = &[(
        "OLE32.DLL",
        &["CoFileTimeToDosDateTime", "CoDosDateTimeToFileTime"],
    )];
    // Data: FILE_TIME at 0, BEFORE_1980 at 8, the DOS date at 10h and
    // time at 12h, the FILETIME made back at 18h.
    let mut data = vec![0u8; 0x20];
    data[..8].copy_from_slice(&FILE_TIME.to_le_bytes());
    data[8..16].copy_from_slice(&BEFORE_1980.to_le_bytes());
    let (code, text) = run(
        "ole32_dos_date_time",
        program(BASE, false, imports, &data, |a, l| {
            a.xor(ebx, ebx)?;
            let to_dos = |a: &mut CodeAssembler, from: u32| {
                a.push(l.at(0x12) as i32)?;
                a.push(l.at(0x10) as i32)?;
                a.push(l.at(from) as i32)?;
                a.call(l.import(0))
            };
            to_dos(a, 0)?;
            a.cmp(eax, 1)?;
            bit_if_equal(a, 0)?;
            a.cmp(word_ptr(l.at(0x10)), 0x2A6F)?;
            bit_if_equal(a, 1)?;
            a.cmp(word_ptr(l.at(0x12)), 0x645C)?;
            bit_if_equal(a, 2)?;
            a.push(l.at(0x18) as i32)?;
            a.push(0x645C)?;
            a.push(0x2A6F)?;
            a.call(l.import(1))?;
            a.cmp(eax, 1)?;
            bit_if_equal(a, 3)?;
            a.cmp(dword_ptr(l.at(0x18)), FILE_TIME as u32 as i32)?;
            bit_if_equal(a, 4)?;
            a.cmp(dword_ptr(l.at(0x1C)), (FILE_TIME >> 32) as i32)?;
            bit_if_equal(a, 5)?;
            to_dos(a, 8)?;
            a.test(eax, eax)?;
            bit_if_equal(a, 6)?;
            a.mov(eax, ebx)?;
            a.ret()
        }),
    );
    assert_eq!(
        code,
        0x7F,
        "the checks that failed: {:07b} {}",
        !code & 0x7F,
        text
    );
}

/// HeapAlloc with HEAP_GENERATE_EXCEPTIONS raises STATUS_NO_MEMORY when
/// the heap is full; with no handler the program ends saying so.
#[test]
fn a_full_heap_raises_an_exception_with_heap_generate_exceptions() {
    const HEAP_GENERATE_EXCEPTIONS: i32 = 4;
    let names: &[&str] = &["HeapCreate", "HeapAlloc"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let (code, text) = run(
        "heapexception",
        program(BASE, false, imports, &[0], |a, l| {
            push_args(a, &[HEAP_GENERATE_EXCEPTIONS, 0x1000, 0x1_0000])?;
            a.call(l.import(0))?;
            push_args(a, &[0, 0x2_0000])?;
            a.push(eax)?;
            a.call(l.import(1))?;
            a.ret()
        }),
    );
    assert_eq!(code, 0xFF);
    assert!(text.contains("C0000017"), "{}", text);
}

/// The memory a program commits is backed by the page file, as on
/// Windows 98: a zeroed GlobalAlloc block as large as the machine's
/// memory succeeds, another one after it too, and the program can touch
/// every page of both, more than the machine has, and read back what it
/// wrote, pages it never wrote being zeros. GlobalMemoryStatus's page
/// file has less room after, and a commit past the memory and the page
/// file together fails. A bit each in the exit code.
#[test]
fn a_program_commits_and_touches_more_memory_than_the_machine_has() {
    const GMEM_ZEROINIT: i32 = 0x40;
    const MEM_COMMIT_RESERVE: i32 = 0x3000;
    const PAGE_READWRITE: i32 = 4;
    const SECOND: i32 = 0x40_0000;
    const PATTERN: i32 = 0x5A5A_5A5A;
    let names: &[&str] = &["GlobalMemoryStatus", "GlobalAlloc", "VirtualAlloc"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // MEMORYSTATUS before at 0 and after at 20h; the blocks at 40h, 44h.
    let (code, text) = run(
        "pagefile",
        program(BASE, false, imports, &[0; 0x50], |a, l| {
            let total = dword_ptr(l.at(8));
            let mut end = a.create_label();
            a.xor(ebx, ebx)?;
            a.push(l.at(0) as i32)?;
            a.call(l.import(0))?;
            a.push(total)?;
            a.push(GMEM_ZEROINIT)?;
            a.call(l.import(1))?;
            a.mov(dword_ptr(l.at(0x40)), eax)?;
            a.test(eax, eax)?;
            a.je(end)?;
            a.or(ebx, 1)?;
            push_args(a, &[0, SECOND])?;
            a.call(l.import(1))?;
            a.mov(dword_ptr(l.at(0x44)), eax)?;
            a.test(eax, eax)?;
            a.je(end)?;
            a.or(ebx, 2)?;
            // The first dword of every page of both: its address, mixed.
            for (block, pages) in [(0x40, None), (0x44, Some(SECOND >> 12))] {
                let mut next = a.create_label();
                a.mov(esi, dword_ptr(l.at(block)))?;
                match pages {
                    Some(pages) => a.mov(ecx, pages)?,
                    None => {
                        a.mov(ecx, total)?;
                        a.shr(ecx, 12)?;
                    }
                }
                a.set_label(&mut next)?;
                a.mov(eax, esi)?;
                a.xor(eax, PATTERN)?;
                a.mov(dword_ptr(esi), eax)?;
                a.add(esi, 0x1000)?;
                a.dec(ecx)?;
                a.jnz(next)?;
            }
            // Read back, with the rest of the zeroed block's pages zeros.
            a.xor(edx, edx)?;
            for (block, pages) in [(0x40, None), (0x44, Some(SECOND >> 12))] {
                let mut next = a.create_label();
                let mut same = a.create_label();
                let mut zero = a.create_label();
                a.mov(esi, dword_ptr(l.at(block)))?;
                match pages {
                    Some(pages) => a.mov(ecx, pages)?,
                    None => {
                        a.mov(ecx, total)?;
                        a.shr(ecx, 12)?;
                    }
                }
                a.set_label(&mut next)?;
                a.mov(eax, esi)?;
                a.xor(eax, PATTERN)?;
                a.cmp(dword_ptr(esi), eax)?;
                a.je(same)?;
                a.inc(edx)?;
                a.set_label(&mut same)?;
                if pages.is_none() {
                    a.cmp(dword_ptr(esi + 0x800), 0)?;
                    a.je(zero)?;
                    a.inc(edx)?;
                    a.set_label(&mut zero)?;
                }
                a.add(esi, 0x1000)?;
                a.dec(ecx)?;
                a.jnz(next)?;
            }
            a.test(edx, edx)?;
            bit_if_equal(a, 2)?;
            a.push(l.at(0x20) as i32)?;
            a.call(l.import(0))?;
            a.mov(eax, dword_ptr(l.at(0x34)))?;
            a.cmp(eax, dword_ptr(l.at(0x14)))?;
            let mut more = a.create_label();
            a.jae(more)?;
            a.or(ebx, 8)?;
            a.set_label(&mut more)?;
            // The memory and the page file's room together, and a page
            // more, can't be committed; a megabyte can.
            a.mov(eax, dword_ptr(l.at(0x2C)))?;
            a.add(eax, dword_ptr(l.at(0x34)))?;
            a.add(eax, 0x1000)?;
            a.push(PAGE_READWRITE)?;
            a.push(MEM_COMMIT_RESERVE)?;
            a.push(eax)?;
            a.push(0)?;
            a.call(l.import(2))?;
            a.test(eax, eax)?;
            bit_if_equal(a, 4)?;
            push_args(a, &[0, 0x10_0000, MEM_COMMIT_RESERVE, PAGE_READWRITE])?;
            a.call(l.import(2))?;
            a.test(eax, eax)?;
            let mut failed = a.create_label();
            a.je(failed)?;
            a.or(ebx, 0x20)?;
            a.set_label(&mut failed)?;
            a.nop()?;
            a.set_label(&mut end)?;
            a.mov(eax, ebx)?;
            a.ret()
        }),
    );
    assert_eq!(
        code,
        0x3F,
        "the checks that failed: {:06b} {}",
        !code & 0x3F,
        text
    );
}

/// A zeroed block takes no physical memory until it is touched: after
/// GlobalAlloc(GMEM_ZEROINIT) of 8 MB, GlobalMemoryStatus has nearly as
/// much physical memory available as before, and 8 MB less room in the
/// page file, with a page or so more for the heap's own bytes around the
/// block (Windows 98's header before it and end marker after it).
/// Touching a page takes it from the physical memory. A bit each in the
/// exit code.
#[test]
fn a_zeroed_block_takes_no_memory_until_it_is_touched() {
    const GMEM_ZEROINIT: i32 = 0x40;
    const SIZE: i32 = 0x80_0000;
    let names: &[&str] = &["GlobalMemoryStatus", "GlobalAlloc"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // MEMORYSTATUS before at 0, after the block at 20h, after a touch at
    // 40h.
    let (code, text) = run(
        "zeroedblock",
        program(BASE, false, imports, &[0; 0x60], |a, l| {
            a.xor(ebx, ebx)?;
            a.push(l.at(0) as i32)?;
            a.call(l.import(0))?;
            push_args(a, &[GMEM_ZEROINIT, SIZE])?;
            a.call(l.import(1))?;
            a.mov(esi, eax)?;
            a.push(l.at(0x20) as i32)?;
            a.call(l.import(0))?;
            // dwAvailPhys down by less than 64 KB (the heap's own pages).
            a.mov(eax, dword_ptr(l.at(0x0C)))?;
            a.sub(eax, dword_ptr(l.at(0x2C)))?;
            a.cmp(eax, 0x1_0000)?;
            let mut much = a.create_label();
            a.jae(much)?;
            a.or(ebx, 1)?;
            a.set_label(&mut much)?;
            // dwAvailPageFile down by the block, and by less than 64 KB
            // more: the pages of the heap's bytes before and after it.
            a.mov(eax, dword_ptr(l.at(0x14)))?;
            a.sub(eax, dword_ptr(l.at(0x34)))?;
            a.sub(eax, SIZE)?;
            a.cmp(eax, 0x1_0000)?;
            let mut more = a.create_label();
            a.jae(more)?;
            a.or(ebx, 2)?;
            a.set_label(&mut more)?;
            // A page of it touched: a page less physical memory, a page
            // more room in the page file.
            a.mov(dword_ptr(esi + 0x4000), 1)?;
            a.push(l.at(0x40) as i32)?;
            a.call(l.import(0))?;
            a.mov(eax, dword_ptr(l.at(0x2C)))?;
            a.sub(eax, dword_ptr(l.at(0x4C)))?;
            a.cmp(eax, 0x1000)?;
            bit_if_equal(a, 2)?;
            a.mov(eax, dword_ptr(l.at(0x54)))?;
            a.sub(eax, dword_ptr(l.at(0x34)))?;
            a.cmp(eax, 0x1000)?;
            bit_if_equal(a, 3)?;
            a.mov(eax, ebx)?;
            a.ret()
        }),
    );
    assert_eq!(
        code,
        0xF,
        "the checks that failed: {:04b} {}",
        !code & 0xF,
        text
    );
}

/// A program that commits memory until VirtualAlloc fails, in the page
/// file first and, with it full, the machine's last pages, can touch all
/// it committed: the pages it took from the machine go out to the page
/// file too, to make room for those that come in. A bit each in the exit
/// code.
#[test]
fn a_program_touches_memory_committed_to_the_last_page() {
    const MEM_COMMIT_RESERVE: i32 = 0x3000;
    const PAGE_READWRITE: i32 = 4;
    const BLOCK: i32 = 0x10_0000;
    const PATTERN: i32 = 0x5A5A_5A5A;
    let names: &[&str] = &["VirtualAlloc"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The first block's address at 0, the last page's at 4.
    let exe = program(BASE, false, imports, &[0; 8], |a, l| {
        let mut blocks = a.create_label();
        let mut kept = a.create_label();
        let mut pages = a.create_label();
        let mut full = a.create_label();
        let mut end = a.create_label();
        a.xor(ebx, ebx)?;
        // Blocks of a megabyte while there is room for one.
        a.set_label(&mut blocks)?;
        push_args(a, &[0, BLOCK, MEM_COMMIT_RESERVE, PAGE_READWRITE])?;
        a.call(l.import(0))?;
        a.test(eax, eax)?;
        a.je(pages)?;
        a.cmp(dword_ptr(l.at(0)), 0)?;
        a.jne(kept)?;
        a.mov(dword_ptr(l.at(0)), eax)?;
        a.set_label(&mut kept)?;
        a.jmp(blocks)?;
        // Then pages while there is room for one.
        a.set_label(&mut pages)?;
        push_args(a, &[0, 0x1000, MEM_COMMIT_RESERVE, PAGE_READWRITE])?;
        a.call(l.import(0))?;
        a.test(eax, eax)?;
        a.je(full)?;
        a.mov(dword_ptr(l.at(4)), eax)?;
        a.jmp(pages)?;
        a.set_label(&mut full)?;
        a.cmp(dword_ptr(l.at(0)), 0)?;
        a.je(end)?;
        a.cmp(dword_ptr(l.at(4)), 0)?;
        a.je(end)?;
        a.or(ebx, 1)?;
        // The first dword of every page of the first block and of the
        // last page: its address, mixed; then read back.
        for check in [false, true] {
            let mut next = a.create_label();
            a.xor(edx, edx)?;
            a.mov(esi, dword_ptr(l.at(0)))?;
            a.mov(ecx, BLOCK >> 12)?;
            a.set_label(&mut next)?;
            a.mov(eax, esi)?;
            a.xor(eax, PATTERN)?;
            if check {
                let mut same = a.create_label();
                a.cmp(dword_ptr(esi), eax)?;
                a.je(same)?;
                a.inc(edx)?;
                a.set_label(&mut same)?;
            } else {
                a.mov(dword_ptr(esi), eax)?;
            }
            a.add(esi, 0x1000)?;
            a.dec(ecx)?;
            a.jnz(next)?;
            a.mov(esi, dword_ptr(l.at(4)))?;
            a.mov(eax, esi)?;
            a.xor(eax, PATTERN)?;
            if check {
                let mut same = a.create_label();
                a.cmp(dword_ptr(esi), eax)?;
                a.je(same)?;
                a.inc(edx)?;
                a.set_label(&mut same)?;
            } else {
                a.mov(dword_ptr(esi), eax)?;
            }
        }
        a.test(edx, edx)?;
        bit_if_equal(a, 1)?;
        a.set_label(&mut end)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, text) = run_files_in("pagefile_last_page", &[("T.EXE", exe)], 8);
    assert_eq!(
        code,
        3,
        "the checks that failed: {:02b} {}",
        !code & 3,
        text
    );
}

/// An argument a test program passes: a value, or ESI.
#[derive(Clone, Copy)]
enum Arg {
    I(u32),
    Esi,
}

/// Call the import `slot` with `args`, pushed last first.
fn call_with(a: &mut CodeAssembler, slot: AsmMemoryOperand, args: &[Arg]) -> Result<(), IcedError> {
    for arg in args.iter().rev() {
        match *arg {
            Arg::I(value) => a.push(value as i32)?,
            Arg::Esi => a.push(esi)?,
        }
    }
    a.call(slot)
}

/// Set bit `bit` of EBX if the flags say not equal (`ne`) or equal.
fn check(a: &mut CodeAssembler, ne: bool, bit: u32) -> Result<(), IcedError> {
    if ne {
        a.setne(al)?;
    } else {
        a.sete(al)?;
    }
    a.movzx(eax, al)?;
    a.shl(eax, bit)?;
    a.or(ebx, eax)
}

/// Put `bytes` at `offset` of `data`.
fn put(data: &mut [u8], offset: usize, bytes: &[u8]) {
    data[offset..offset + bytes.len()].copy_from_slice(bytes);
}

#[test]
fn a_program_makes_reads_finds_moves_and_deletes_files() {
    use Arg::{Esi, I};
    let names: &[&str] = &[
        "CreateDirectoryA",
        "CreateFileA",
        "WriteFile",
        "CloseHandle",
        "GetFileSize",
        "SetFilePointer",
        "ReadFile",
        "FindFirstFileA",
        "FindClose",
        "MoveFileA",
        "DeleteFileA",
        "RemoveDirectoryA",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The directory, the file, a pattern, the new name, the text; a count
    // at 50h, a buffer at 60h, WIN32_FIND_DATA at 100h.
    let mut data = vec![0; 0x300];
    put(&mut data, 0, b"D\0");
    put(&mut data, 0x10, b"D\\F.TXT\0");
    put(&mut data, 0x20, b"D\\*.TXT\0");
    put(&mut data, 0x30, b"G.TXT\0");
    put(&mut data, 0x40, b"hello");
    let mut cpu = machine(
        "files",
        program(BASE, false, imports, &data, |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let at = |offset: u32| I(l.at(offset) as u32);
            let (file, count, buffer) = (at(0x10), at(0x50), at(0x60));
            a.xor(ebx, ebx)?;
            call_with(a, f("CreateDirectoryA"), &[at(0), I(0)])?;
            a.test(eax, eax)?;
            check(a, true, 0)?;
            // Five bytes written to a new file.
            let new = [file, I(0x4000_0000), I(0), I(0), I(1), I(0x80), I(0)];
            call_with(a, f("CreateFileA"), &new)?;
            a.mov(esi, eax)?;
            call_with(a, f("WriteFile"), &[Esi, at(0x40), I(5), count, I(0)])?;
            a.cmp(dword_ptr(l.at(0x50)), 5)?;
            check(a, false, 1)?;
            call_with(a, f("CloseHandle"), &[Esi])?;
            // Read back from the second byte on.
            let open = [file, I(0x8000_0000), I(1), I(0), I(3), I(0x80), I(0)];
            call_with(a, f("CreateFileA"), &open)?;
            a.mov(esi, eax)?;
            call_with(a, f("GetFileSize"), &[Esi, I(0)])?;
            a.cmp(eax, 5)?;
            check(a, false, 2)?;
            call_with(a, f("SetFilePointer"), &[Esi, I(1), I(0), I(0)])?;
            a.cmp(eax, 1)?;
            check(a, false, 3)?;
            call_with(a, f("ReadFile"), &[Esi, buffer, I(8), count, I(0)])?;
            a.cmp(dword_ptr(l.at(0x60)), u32::from_le_bytes(*b"ello") as i32)?;
            check(a, false, 4)?;
            call_with(a, f("CloseHandle"), &[Esi])?;
            // A search finds it, five bytes long.
            call_with(a, f("FindFirstFileA"), &[at(0x20), at(0x100)])?;
            a.mov(esi, eax)?;
            call_with(a, f("FindClose"), &[Esi])?;
            a.cmp(dword_ptr(l.at(0x100 + 32)), 5)?;
            check(a, false, 5)?;
            // Moved out of the directory, deleted, and the directory gone.
            call_with(a, f("MoveFileA"), &[file, at(0x30)])?;
            a.test(eax, eax)?;
            check(a, true, 6)?;
            call_with(a, f("DeleteFileA"), &[at(0x30)])?;
            call_with(a, f("RemoveDirectoryA"), &[at(0)])?;
            a.test(eax, eax)?;
            check(a, true, 7)?;
            a.mov(eax, ebx)?;
            a.ret()
        }),
    );
    assert!(
        run_to_exit(&mut cpu, 200),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    let code = cpu.errorlevel;
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
    let dir = PathBuf::from("target/test_win32/files");
    assert!(!dir.join("D").exists() && !dir.join("G.TXT").exists());
}

/// The names a Win32 program makes keep the case it gives them, as
/// Windows 98's VFAT keeps them: CreateDirectoryA's "Program Files" and
/// "Base", CreateFileA's "config.cfg" (an 8.3 name, which DOS's own calls
/// uppercase), MoveFileA's "Old.cfg" and CopyFileA's "save.dat". MoveFileA
/// gives "save.dat" another case, as Windows 9x lets it. American McGee's
/// Alice's installer makes its folders so, and the game its files.
#[test]
fn win32_calls_make_names_in_the_case_they_are_given() {
    use Arg::{Esi, I};
    let names: &[&str] = &[
        "CreateDirectoryA",
        "CreateFileA",
        "CloseHandle",
        "MoveFileA",
        "CopyFileA",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0; 0x100];
    put(&mut data, 0, b"C:\\Program Files\0");
    put(&mut data, 0x20, b"C:\\Program Files\\Base\0");
    put(&mut data, 0x40, b"C:\\Program Files\\Base\\config.cfg\0");
    put(&mut data, 0x80, b"C:\\Program Files\\Base\\Old.cfg\0");
    put(&mut data, 0xC0, b"C:\\Program Files\\Base\\save.dat\0");
    put(&mut data, 0xE0, b"C:\\Program Files\\Base\\Save.dat\0");
    let (code, text) = run(
        "name_case",
        program(BASE, false, imports, &data, |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let at = |offset: u32| I(l.at(offset) as u32);
            a.xor(ebx, ebx)?;
            call_with(a, f("CreateDirectoryA"), &[at(0), I(0)])?;
            a.test(eax, eax)?;
            check(a, true, 0)?;
            call_with(a, f("CreateDirectoryA"), &[at(0x20), I(0)])?;
            a.test(eax, eax)?;
            check(a, true, 1)?;
            // CREATE_ALWAYS.
            let new = [at(0x40), I(0x4000_0000), I(0), I(0), I(2), I(0x80), I(0)];
            call_with(a, f("CreateFileA"), &new)?;
            a.mov(esi, eax)?;
            a.cmp(eax, -1)?;
            check(a, true, 2)?;
            call_with(a, f("CloseHandle"), &[Esi])?;
            call_with(a, f("MoveFileA"), &[at(0x40), at(0x80)])?;
            a.test(eax, eax)?;
            check(a, true, 3)?;
            call_with(a, f("CopyFileA"), &[at(0x80), at(0xC0), I(1)])?;
            a.test(eax, eax)?;
            check(a, true, 4)?;
            call_with(a, f("MoveFileA"), &[at(0xC0), at(0xE0)])?;
            a.test(eax, eax)?;
            check(a, true, 5)?;
            a.mov(eax, ebx)?;
            a.or(eax, 0xC0)?;
            a.ret()
        }),
    );
    assert_eq!(code, 0xFF, "the checks that failed: {:08b} {}", !code, text);
    let listed = |dir: &str| {
        let mut names: Vec<String> =
            fs::read_dir(PathBuf::from("target/test_win32/name_case").join(dir))
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
        names.sort();
        names
    };
    assert!(listed("").contains(&"Program Files".to_string()));
    assert_eq!(listed("Program Files"), ["Base"]);
    assert_eq!(listed("Program Files/Base"), ["Old.cfg", "Save.dat"]);
}

/// Win32 calls name files on a FAT disk image (D:) by their long names,
/// as Windows 98's VFAT does: CreateDirectoryA and CreateFileA make "My
/// Saves" and "Saved game.dat" with long name entries, CreateFileA and
/// GetFileAttributesA find the file by its long name in another case,
/// FindFirstFileA gives the long name in cFileName and the alias
/// SAVEDG~1.DAT in cAlternateFileName, and MoveFileA finds the source by
/// its long name. Each check sets a bit of the exit code.
#[test]
fn win32_calls_name_files_by_long_names_on_a_disk_image() {
    use Arg::{Esi, I};
    let names: &[&str] = &[
        "CreateDirectoryA",
        "CreateFileA",
        "CloseHandle",
        "GetFileAttributesA",
        "FindFirstFileA",
        "FindClose",
        "lstrcmpA",
        "MoveFileA",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0; 0x300];
    put(&mut data, 0, b"D:\\My Saves\0");
    put(&mut data, 0x20, b"D:\\My Saves\\Saved game.dat\0");
    put(&mut data, 0x40, b"D:\\my saves\\SAVED GAME.DAT\0");
    put(&mut data, 0x60, b"D:\\My Saves\\Saved*\0");
    put(&mut data, 0x80, b"Saved game.dat\0");
    put(&mut data, 0x90, b"SAVEDG~1.DAT\0");
    put(&mut data, 0xA0, b"D:\\My Saves\\Slot one.sav\0");
    // WIN32_FIND_DATAA at 100h: cFileName at 44, cAlternateFileName
    // after its 260 bytes.
    let find = 0x100;
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| I(l.at(offset) as u32);
        a.xor(ebx, ebx)?;
        call_with(a, f("CreateDirectoryA"), &[at(0), I(0)])?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        // GENERIC_WRITE, CREATE_NEW.
        let new = [at(0x20), I(0x4000_0000), I(0), I(0), I(1), I(0x80), I(0)];
        call_with(a, f("CreateFileA"), &new)?;
        a.mov(esi, eax)?;
        a.cmp(eax, -1)?;
        check(a, true, 1)?;
        call_with(a, f("CloseHandle"), &[Esi])?;
        // GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING.
        let open = [at(0x40), I(0x8000_0000), I(1), I(0), I(3), I(0x80), I(0)];
        call_with(a, f("CreateFileA"), &open)?;
        a.mov(esi, eax)?;
        a.cmp(eax, -1)?;
        check(a, true, 2)?;
        call_with(a, f("CloseHandle"), &[Esi])?;
        call_with(a, f("GetFileAttributesA"), &[at(0x40)])?;
        a.cmp(eax, -1)?;
        check(a, true, 3)?;
        call_with(a, f("FindFirstFileA"), &[at(0x60), at(find)])?;
        a.mov(esi, eax)?;
        a.cmp(eax, -1)?;
        check(a, true, 4)?;
        call_with(a, f("lstrcmpA"), &[at(0x80), at(find + 44)])?;
        a.test(eax, eax)?;
        check(a, false, 5)?;
        call_with(a, f("lstrcmpA"), &[at(0x90), at(find + 44 + 260)])?;
        a.test(eax, eax)?;
        check(a, false, 6)?;
        call_with(a, f("FindClose"), &[Esi])?;
        call_with(a, f("MoveFileA"), &[at(0x40), at(0xA0)])?;
        a.test(eax, eax)?;
        check(a, true, 7)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let image_dir = PathBuf::from("target/test_win32/long_names_image_d");
    let _ = fs::remove_dir_all(&image_dir);
    fs::create_dir_all(&image_dir).unwrap();
    let image = image_dir.join("d.img");
    rust_dos::diskimage::DiskImage::blank_hard_disk("d.img", 8 << 20, Some("SAVES"))
        .unwrap()
        .copy_to(&image)
        .unwrap();
    let mut cpu = machine("long_names_image", exe);
    cpu.bus
        .disk
        .mount(3, &image, rust_dos::disk::MountOptions::default(), true)
        .unwrap();
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    let code = cpu.errorlevel;
    assert_eq!(
        code,
        0xFF,
        "the checks that failed: {:08b} {}",
        !code,
        printed(&cpu)
    );
    let volume = cpu.bus.disk.fat_volume(3).unwrap();
    let listed = |path: &[&str]| -> Vec<(String, Option<String>)> {
        volume
            .list(path)
            .unwrap()
            .into_iter()
            .map(|e| (e.name, e.long_name))
            .collect()
    };
    let named = |name: &str, long: Option<&str>| (name.to_string(), long.map(str::to_string));
    assert_eq!(listed(&[]), [named("MYSAVE~1", Some("My Saves"))]);
    assert_eq!(
        listed(&["MYSAVE~1"]),
        [
            named(".", None),
            named("..", None),
            named("SLOTON~1.SAV", Some("Slot one.sav")),
        ]
    );
}

/// A file opened by its long name and by its 8.3 alias is one file, as
/// on Windows 98, where VFAT finds the same directory entry through both
/// names: on drive `drive` the program writes "Saved game one.dat",
/// asks GetShortPathNameA for its alias, and checks that a CREATE_ALWAYS
/// by the long name empties the file that an open by the alias then reads
/// (GetFileSize 0), and that a handle opened by either name with no
/// sharing makes an open by the other fail with ERROR_SHARING_VIOLATION.
/// Each check sets a bit of the exit code.
fn check_long_name_and_alias_are_one_file(test: &str, drive: &str, image: bool) {
    use Arg::{Esi, I};
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const CREATE_ALWAYS: u32 = 2;
    const OPEN_EXISTING: u32 = 3;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    let names: &[&str] = &[
        "CreateFileA",
        "WriteFile",
        "CloseHandle",
        "GetShortPathNameA",
        "GetFileSize",
        "GetLastError",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0; 0x200];
    put(&mut data, 0, format!("{drive}\\Saved game one.dat\0").as_bytes());
    // The alias, at 40h; the bytes to write and the count written.
    let (alias, old, written) = (0x40, 0x180, 0x190);
    put(&mut data, old, b"old data");
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let at = |offset: usize| I(l.at(offset as u32) as u32);
        let open = |a: &mut CodeAssembler, name, access, share, disposition| {
            let args = [at(name), I(access), I(share), I(0), I(disposition), I(0x80), I(0)];
            call_with(a, f("CreateFileA"), &args)
        };
        a.xor(ebx, ebx)?;
        open(a, 0, GENERIC_WRITE, 0, CREATE_ALWAYS)?;
        a.mov(esi, eax)?;
        call_with(a, f("WriteFile"), &[Esi, at(old), I(8), at(written), I(0)])?;
        call_with(a, f("CloseHandle"), &[Esi])?;
        a.cmp(dword_ptr(l.at(written as u32)), 8)?;
        check(a, false, 0)?;
        call_with(a, f("GetShortPathNameA"), &[at(0), at(alias), I(0x100)])?;
        a.test(eax, eax)?;
        check(a, true, 1)?;
        // Emptied at the create, for whatever name the file is opened by
        // next.
        open(a, 0, GENERIC_WRITE, 3, CREATE_ALWAYS)?;
        a.mov(esi, eax)?;
        open(a, alias, GENERIC_READ, 3, OPEN_EXISTING)?;
        a.mov(edi, eax)?;
        a.push(0)?;
        a.push(edi)?;
        a.call(f("GetFileSize"))?;
        a.test(eax, eax)?;
        check(a, false, 2)?;
        a.push(edi)?;
        a.call(f("CloseHandle"))?;
        call_with(a, f("CloseHandle"), &[Esi])?;
        // Opened by one name with no sharing, the file can't be opened
        // by the other.
        for (bit, (first, second)) in [(3, (0, alias)), (5, (alias, 0))] {
            open(a, first, GENERIC_READ, 0, OPEN_EXISTING)?;
            a.mov(esi, eax)?;
            open(a, second, GENERIC_READ, 1, OPEN_EXISTING)?;
            a.cmp(eax, -1)?;
            check(a, false, bit)?;
            a.call(f("GetLastError"))?;
            a.cmp(eax, ERROR_SHARING_VIOLATION)?;
            check(a, false, bit + 1)?;
            call_with(a, f("CloseHandle"), &[Esi])?;
        }
        a.mov(eax, ebx)?;
        a.or(eax, 0x80)?;
        a.ret()
    });
    let mut cpu = machine(test, exe);
    if image {
        let image_dir = PathBuf::from("target/test_win32").join(format!("{test}_d"));
        let _ = fs::remove_dir_all(&image_dir);
        fs::create_dir_all(&image_dir).unwrap();
        let image = image_dir.join("d.img");
        rust_dos::diskimage::DiskImage::blank_hard_disk("d.img", 8 << 20, Some("SAVES"))
            .unwrap()
            .copy_to(&image)
            .unwrap();
        let options = rust_dos::disk::MountOptions::default();
        cpu.bus.disk.mount(3, &image, options, true).unwrap();
    }
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    let code = cpu.errorlevel;
    assert_eq!(
        code,
        0xFF,
        "the checks that failed: {:08b} {}",
        !code,
        printed(&cpu)
    );
}

#[test]
fn a_file_opened_by_its_long_name_and_its_alias_is_one_file_on_a_host_drive() {
    check_long_name_and_alias_are_one_file("one_file_host", "C:", false);
}

#[test]
fn a_file_opened_by_its_long_name_and_its_alias_is_one_file_on_a_disk_image() {
    check_long_name_and_alias_are_one_file("one_file_image", "D:", true);
}

/// MoveFileA renames a file to its own 8.3 alias, as on Windows 98 SE
/// (checked in 86Box): "Third file.txt" becomes THIRDF~1.TXT, where the
/// call had found the name taken by the file itself (183). The program
/// also makes MADE~1.TXT and then MADE.TXT, and renames "Fourth file.txt"
/// to FOURTH~1.TXT with msvcrt's rename, which calls MoveFileA on Windows
/// 98. Each check sets a bit of the exit code. Returns the machine, for
/// its drive's names.
fn rename_to_own_alias(test: &str, drive: &str, image: bool) -> Box<Cpu> {
    use Arg::{Esi, I};
    let names: &[&str] = &[
        "CreateFileA",
        "CloseHandle",
        "MoveFileA",
        "GetShortPathNameA",
        "lstrcmpA",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names), ("MSVCRT.DLL", &["rename"])];
    let mut data = vec![0; 0x200];
    for (at, name) in [
        (0x00, "Third file.txt"),
        (0x20, "THIRDF~1.TXT"),
        (0x40, "MADE~1.TXT"),
        (0x60, "MADE.TXT"),
        (0x80, "Fourth file.txt"),
        (0xA0, "FOURTH~1.TXT"),
    ] {
        put(&mut data, at, format!("{drive}\\{name}\0").as_bytes());
    }
    let buf = 0x100;
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| I(l.at(offset) as u32);
        let make = |a: &mut CodeAssembler, name, bit| {
            // GENERIC_WRITE, CREATE_NEW.
            let args = [at(name), I(0x4000_0000), I(0), I(0), I(1), I(0x80), I(0)];
            call_with(a, f("CreateFileA"), &args)?;
            a.mov(esi, eax)?;
            a.cmp(eax, -1)?;
            check(a, true, bit)?;
            call_with(a, f("CloseHandle"), &[Esi])
        };
        a.xor(ebx, ebx)?;
        make(a, 0x00, 0)?;
        call_with(a, f("MoveFileA"), &[at(0x00), at(0x20)])?;
        a.test(eax, eax)?;
        check(a, true, 1)?;
        call_with(a, f("GetShortPathNameA"), &[at(0x20), at(buf), I(0x100)])?;
        call_with(a, f("lstrcmpA"), &[at(0x20), at(buf)])?;
        a.test(eax, eax)?;
        check(a, false, 2)?;
        make(a, 0x40, 3)?;
        make(a, 0x60, 4)?;
        make(a, 0x80, 5)?;
        // rename(old, new) is cdecl, and returns 0 when it renames.
        call_with(a, l.import(names.len()), &[at(0x80), at(0xA0)])?;
        a.add(esp, 8)?;
        a.test(eax, eax)?;
        check(a, false, 6)?;
        a.mov(eax, ebx)?;
        a.or(eax, 0x80)?;
        a.ret()
    });
    let mut cpu = machine(test, exe);
    if image {
        let image_dir = PathBuf::from("target/test_win32").join(format!("{test}_d"));
        let _ = fs::remove_dir_all(&image_dir);
        fs::create_dir_all(&image_dir).unwrap();
        let image = image_dir.join("d.img");
        rust_dos::diskimage::DiskImage::blank_hard_disk("d.img", 8 << 20, Some("SAVES"))
            .unwrap()
            .copy_to(&image)
            .unwrap();
        let options = rust_dos::disk::MountOptions::default();
        cpu.bus.disk.mount(3, &image, options, true).unwrap();
    }
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    let code = cpu.errorlevel;
    assert_eq!(
        code,
        0xFF,
        "the checks that failed: {:08b} {}",
        !code,
        printed(&cpu)
    );
    cpu
}

/// On a FAT image the renamed file keeps the DOS name THIRDF~1.TXT and
/// gets long name entries holding it, as Windows 98 SE writes them for
/// an 8.3 name beside a numeric tail made from its start: its own old
/// alias. So does MADE.TXT, made beside MADE~1.TXT, which has none.
#[test]
fn move_file_renames_a_file_to_its_own_alias_on_a_disk_image() {
    let cpu = rename_to_own_alias("own_alias_image", "D:", true);
    let volume = cpu.bus.disk.fat_volume(3).unwrap();
    let mut listed: Vec<(String, Option<String>)> = volume
        .list(&[])
        .unwrap()
        .into_iter()
        .map(|e| (e.name, e.long_name))
        .collect();
    listed.sort();
    let named = |name: &str, long: Option<&str>| (name.to_string(), long.map(str::to_string));
    assert_eq!(
        listed,
        [
            named("FOURTH~1.TXT", Some("FOURTH~1.TXT")),
            named("MADE.TXT", Some("MADE.TXT")),
            named("MADE~1.TXT", None),
            named("THIRDF~1.TXT", Some("THIRDF~1.TXT")),
        ]
    );
}

/// On a host folder the files are named THIRDF~1.TXT and FOURTH~1.TXT on
/// the host.
#[test]
fn move_file_renames_a_file_to_its_own_alias_on_a_host_drive() {
    rename_to_own_alias("own_alias_host", "C:", false);
    let dir = PathBuf::from("target/test_win32/own_alias_host");
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".TXT") || n.ends_with(".txt"))
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["FOURTH~1.TXT", "MADE.TXT", "MADE~1.TXT", "THIRDF~1.TXT"]
    );
}

/// Folders keep their 8.3 aliases as on Windows 98 SE (checked in 86Box):
/// on drive `drive` the program makes "Parent zeta" (PARENT~1) and
/// "Parent alpha" (PARENT~2), renames "Parent zeta" to "Parent moved",
/// which gets PARENT~3 (its own alias is held during the rename), and
/// makes "Parent again", which takes the freed PARENT~1, while "Parent
/// alpha" keeps PARENT~2. GetShortPathNameA gives the aliases. Each check
/// sets a bit of the exit code.
fn check_folders_keep_their_aliases(test: &str, drive: &str, image: bool) {
    use Arg::I;
    let names: &[&str] = &["CreateDirectoryA", "MoveFileA", "GetShortPathNameA", "lstrcmpA"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0; 0x200];
    for (at, name) in [
        (0x00, "Parent zeta"),
        (0x20, "Parent alpha"),
        (0x40, "Parent moved"),
        (0x60, "Parent again"),
        (0x80, "PARENT~3"),
        (0x90, "PARENT~2"),
        (0xA0, "PARENT~1"),
    ] {
        put(&mut data, at, format!("{drive}\\{name}\0").as_bytes());
    }
    // GetShortPathNameA's answer.
    let buf = 0x100;
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| I(l.at(offset) as u32);
        let alias_is = |a: &mut CodeAssembler, long, short, bit| {
            call_with(a, f("GetShortPathNameA"), &[at(long), at(buf), I(0x100)])?;
            call_with(a, f("lstrcmpA"), &[at(short), at(buf)])?;
            a.test(eax, eax)?;
            check(a, false, bit)
        };
        a.xor(ebx, ebx)?;
        call_with(a, f("CreateDirectoryA"), &[at(0x00), I(0)])?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        call_with(a, f("CreateDirectoryA"), &[at(0x20), I(0)])?;
        a.test(eax, eax)?;
        check(a, true, 1)?;
        call_with(a, f("MoveFileA"), &[at(0x00), at(0x40)])?;
        a.test(eax, eax)?;
        check(a, true, 2)?;
        alias_is(a, 0x40, 0x80, 3)?;
        call_with(a, f("CreateDirectoryA"), &[at(0x60), I(0)])?;
        a.test(eax, eax)?;
        check(a, true, 4)?;
        alias_is(a, 0x60, 0xA0, 5)?;
        alias_is(a, 0x20, 0x90, 6)?;
        a.mov(eax, ebx)?;
        a.or(eax, 0x80)?;
        a.ret()
    });
    let mut cpu = machine(test, exe);
    if image {
        let image_dir = PathBuf::from("target/test_win32").join(format!("{test}_d"));
        let _ = fs::remove_dir_all(&image_dir);
        fs::create_dir_all(&image_dir).unwrap();
        let image = image_dir.join("d.img");
        rust_dos::diskimage::DiskImage::blank_hard_disk("d.img", 8 << 20, Some("SAVES"))
            .unwrap()
            .copy_to(&image)
            .unwrap();
        let options = rust_dos::disk::MountOptions::default();
        cpu.bus.disk.mount(3, &image, options, true).unwrap();
    }
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    let code = cpu.errorlevel;
    assert_eq!(
        code,
        0xFF,
        "the checks that failed: {:08b} {}",
        !code,
        printed(&cpu)
    );
}

#[test]
fn folders_keep_their_aliases_on_a_host_drive() {
    check_folders_keep_their_aliases("aliases_host", "C:", false);
}

#[test]
fn folders_keep_their_aliases_on_a_disk_image() {
    check_folders_keep_their_aliases("aliases_image", "D:", true);
}

/// SetFileTime on a file in a host folder, as Windows 98 SE does it on
/// FAT: the time of the last write is rounded up to an even second
/// (2001-10-08 19:20:01.5 is kept as 19:20:02), a time before 1980 fails
/// with ERROR_INVALID_DATA (13), and a handle opened only for reading
/// fails with ERROR_ACCESS_DENIED (5). The program ends with the number
/// of the first check that failed, or 0.
#[test]
fn set_file_time_rounds_up_to_even_seconds() {
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &[
            "CreateFileA",
            "SetFileTime",
            "GetFileTime",
            "GetLastError",
            "CloseHandle",
        ],
    )];
    let mut data = b"F.TXT\0".to_vec();
    data.resize(0x10, 0);
    // FILETIMEs: 2001-10-08 19:20:01.5 and 1979-10-08 19:20:04 (UTC, which
    // is the built-in Windows' local time), then room for one read back.
    data.extend(0x01C1_502E_3A01_D1C0u64.to_le_bytes());
    data.extend(0x01A8_A576_DBF0_4A00u64.to_le_bytes());
    data.resize(0x28, 0);
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut fail = a.create_label();
        let open = |a: &mut CodeAssembler, access: u32, share, disposition| {
            for arg in [0, 0, disposition, 0, share, access as i32, l.at(0) as i32] {
                a.push(arg)?;
            }
            a.call(l.import(0))?;
            a.mov(esi, eax)
        };
        let set = |a: &mut CodeAssembler, at: u32| {
            a.push(l.at(at) as i32)?;
            a.push(0)?;
            a.push(0)?;
            a.push(esi)?;
            a.call(l.import(1))
        };
        // GENERIC_WRITE, CREATE_ALWAYS.
        open(a, 0x4000_0000, 0, 2)?;
        set(a, 0x10)?;
        a.mov(ebx, 1)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.push(l.at(0x20) as i32)?;
        a.push(0)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(l.import(2))?;
        a.mov(ebx, 2)?;
        a.cmp(dword_ptr(l.at(0x20)), 0x3A4E_1D00)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(0x24)), 0x01C1_502E)?;
        a.jne(fail)?;
        set(a, 0x18)?;
        a.mov(ebx, 3)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.call(l.import(3))?;
        a.mov(ebx, 4)?;
        a.cmp(eax, 13)?;
        a.jne(fail)?;
        a.push(esi)?;
        a.call(l.import(4))?;
        // GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING.
        open(a, 0x8000_0000, 1, 3)?;
        set(a, 0x10)?;
        a.mov(ebx, 5)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.call(l.import(3))?;
        a.mov(ebx, 6)?;
        a.cmp(eax, 5)?;
        a.jne(fail)?;
        a.push(esi)?;
        a.call(l.import(4))?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let mut cpu = machine_with("set_file_time", &[("T.EXE", exe)]);
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0);
}

/// A change notification for C:\ with FILE_NOTIFY_CHANGE_FILE_NAME isn't
/// signaled (bit 0) until a file is made there (1), stays signaled (2)
/// until FindNextChangeNotification (3), and closes (4). One with
/// FILE_NOTIFY_CHANGE_DIR_NAME isn't signaled by a file (5), and one with
/// no change in its filter isn't made (6).
#[test]
fn a_change_notification_is_signaled_by_a_new_file() {
    use Arg::{Esi, I};
    const WAIT_TIMEOUT: i32 = 0x102;
    let names: &[&str] = &[
        "FindFirstChangeNotificationA",
        "FindNextChangeNotification",
        "FindCloseChangeNotification",
        "WaitForSingleObject",
        "CreateFileA",
        "CloseHandle",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0; 0x100];
    put(&mut data, 0, b"C:\\\0");
    put(&mut data, 0x10, b"C:\\A.TXT\0");
    put(&mut data, 0x20, b"C:\\B.TXT\0");
    let (code, text) = run(
        "change",
        program(BASE, false, imports, &data, |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let at = |offset: u32| I(l.at(offset) as u32);
            let make = |a: &mut CodeAssembler, name: Arg| -> Result<(), IcedError> {
                let new = [name, I(0x4000_0000), I(0), I(0), I(2), I(0x80), I(0)];
                call_with(a, f("CreateFileA"), &new)?;
                a.push(eax)?;
                a.call(f("CloseHandle"))
            };
            a.xor(ebx, ebx)?;
            call_with(a, f("FindFirstChangeNotificationA"), &[at(0), I(0), I(1)])?;
            a.mov(esi, eax)?;
            call_with(a, f("WaitForSingleObject"), &[Esi, I(0)])?;
            a.cmp(eax, WAIT_TIMEOUT)?;
            check(a, false, 0)?;
            make(a, at(0x10))?;
            call_with(a, f("WaitForSingleObject"), &[Esi, I(0)])?;
            a.test(eax, eax)?;
            check(a, false, 1)?;
            call_with(a, f("WaitForSingleObject"), &[Esi, I(0)])?;
            a.test(eax, eax)?;
            check(a, false, 2)?;
            call_with(a, f("FindNextChangeNotification"), &[Esi])?;
            call_with(a, f("WaitForSingleObject"), &[Esi, I(0)])?;
            a.cmp(eax, WAIT_TIMEOUT)?;
            check(a, false, 3)?;
            call_with(a, f("FindCloseChangeNotification"), &[Esi])?;
            a.test(eax, eax)?;
            check(a, true, 4)?;
            // Directory names only: a new file doesn't signal it.
            call_with(a, f("FindFirstChangeNotificationA"), &[at(0), I(0), I(2)])?;
            a.mov(esi, eax)?;
            make(a, at(0x20))?;
            call_with(a, f("WaitForSingleObject"), &[Esi, I(0)])?;
            a.cmp(eax, WAIT_TIMEOUT)?;
            check(a, false, 5)?;
            call_with(a, f("FindCloseChangeNotification"), &[Esi])?;
            call_with(a, f("FindFirstChangeNotificationA"), &[at(0), I(0), I(0)])?;
            a.cmp(eax, -1)?;
            check(a, false, 6)?;
            a.mov(eax, ebx)?;
            a.or(eax, 0x80)?;
            a.ret()
        }),
    );
    assert_eq!(code, 0xFF, "the checks that failed: {:08b} {}", !code, text);
}

/// A change notification for C:\ and the directories below it with
/// FILE_NOTIFY_CHANGE_FILE_NAME isn't signaled by an empty directory made
/// below (bit 0), which is a directory's name, and is by a file made in it
/// (1). One for a directory in a directory that isn't there isn't made
/// (2), with ERROR_PATH_NOT_FOUND (3).
#[test]
fn a_subtree_change_notification_watches_the_files_below() {
    use Arg::{Esi, I};
    const WAIT_TIMEOUT: i32 = 0x102;
    let names: &[&str] = &[
        "FindFirstChangeNotificationA",
        "FindCloseChangeNotification",
        "WaitForSingleObject",
        "CreateDirectoryA",
        "CreateFileA",
        "CloseHandle",
        "GetLastError",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0; 0x100];
    put(&mut data, 0, b"C:\\\0");
    put(&mut data, 0x10, b"C:\\SUB\0");
    put(&mut data, 0x20, b"C:\\SUB\\A.TXT\0");
    put(&mut data, 0x40, b"C:\\NO\\WHERE\0");
    let (code, text) = run(
        "change_subtree",
        program(BASE, false, imports, &data, |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let at = |offset: u32| I(l.at(offset) as u32);
            a.xor(ebx, ebx)?;
            call_with(a, f("FindFirstChangeNotificationA"), &[at(0), I(1), I(1)])?;
            a.mov(esi, eax)?;
            call_with(a, f("CreateDirectoryA"), &[at(0x10), I(0)])?;
            call_with(a, f("WaitForSingleObject"), &[Esi, I(0)])?;
            a.cmp(eax, WAIT_TIMEOUT)?;
            check(a, false, 0)?;
            let new = [at(0x20), I(0x4000_0000), I(0), I(0), I(2), I(0x80), I(0)];
            call_with(a, f("CreateFileA"), &new)?;
            a.push(eax)?;
            a.call(f("CloseHandle"))?;
            call_with(a, f("WaitForSingleObject"), &[Esi, I(0)])?;
            a.test(eax, eax)?;
            check(a, false, 1)?;
            call_with(a, f("FindCloseChangeNotification"), &[Esi])?;
            call_with(a, f("FindFirstChangeNotificationA"), &[at(0x40), I(0), I(1)])?;
            a.cmp(eax, -1)?;
            check(a, false, 2)?;
            a.call(f("GetLastError"))?;
            a.cmp(eax, 3)?;
            check(a, false, 3)?;
            a.mov(eax, ebx)?;
            a.or(eax, 0xF0)?;
            a.ret()
        }),
    );
    assert_eq!(code, 0xFF, "the checks that failed: {:08b} {}", !code, text);
}

/// A thread that waits for a change notification with no timeout goes on
/// when the directory changes, here by a file another program (the host)
/// puts there.
#[test]
fn a_wait_for_a_change_notification_ends_when_the_directory_changes() {
    use Arg::{Esi, I};
    let names: &[&str] = &["FindFirstChangeNotificationA", "WaitForSingleObject"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0; 0x10];
    put(&mut data, 0, b"C:\\\0");
    let mut cpu = machine(
        "change_wait",
        program(BASE, false, imports, &data, |a, l| {
            call_with(a, l.import(0), &[I(l.at(0) as u32), I(0), I(1)])?;
            a.mov(esi, eax)?;
            call_with(a, l.import(1), &[Esi, I(0xFFFF_FFFF)])?;
            a.add(eax, 0x40)?;
            a.ret()
        }),
    );
    assert!(!run_to_exit(&mut cpu, 20), "the wait ended with no change");
    fs::write("target/test_win32/change_wait/HOST.TXT", b"host").unwrap();
    assert!(
        run_to_exit(&mut cpu, 200),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    assert_eq!(cpu.errorlevel, 0x40, "WAIT_OBJECT_0");
}

/// `cycles=auto` gives a Win32 program that computes without drawing,
/// reading or waiting (a game unpacking its level) all the host has: the
/// built-in Windows halts the processor when no thread can run, so one
/// that keeps it from halting is at work, as under Windows 98.
#[test]
fn auto_speed_gives_a_busy_win32_program_all_the_host_has() {
    use rust_dos::timer::{CpuSpeed, Pacer};
    use std::time::{Duration, Instant};
    // A loop that counts for ever.
    let mut cpu = machine(
        "busy",
        program(BASE, false, &[], &[0; 4], |a, _| {
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            a.inc(eax)?;
            a.jmp(top)
        }),
    );
    let mut pacer = Pacer::new(CpuSpeed::default(), None, Instant::now());
    // Up to two seconds of emulated time, a 16 ms frame at a time, on a
    // host that runs 333,000 instructions in 2 ms.
    for _ in 0..125 {
        if cpu.bus.clock.cycles_per_ms() > 100_000 {
            break;
        }
        let frame = cpu.bus.clock.cycles_per_ms() as u64 * 16;
        cpu.bus.start_batch(cpu.bus.clock.icount + frame);
        run_batch(&mut cpu, &mut NoHook, false);
        let fast = Duration::from_millis(2);
        if let Some(speed) = pacer.end_cpu_frame(&mut cpu, 333_000, fast, Duration::ZERO) {
            cpu.bus.set_cycles_per_ms(speed);
        }
    }
    assert!(cpu.bus.win32.active());
    let speed = cpu.bus.clock.cycles_per_ms();
    assert!(speed > 100_000, "{}", speed);
}

/// A program that reads a file with ReadFile and the C runtime's _read
/// moves its bytes on the drive, as a DOS program's reads do: what
/// `cycles=auto` sees a program load by.
#[test]
fn a_programs_file_reads_count_as_disk_activity() {
    use Arg::I;
    const SIZE: usize = 0x10000;
    let names: &[&str] = &["VirtualAlloc", "CreateFileA", "ReadFile", "CloseHandle"];
    let crt: &[&str] = &["_open", "_read", "_close"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names), ("MSVCRT.dll", crt)];
    // The file's name at 0, a count at 10h. The buffer is allocated, so
    // that the program, which DOS reads to start it, stays small.
    let mut data = vec![0; 0x20];
    put(&mut data, 0, b"R.DAT\0");
    let program = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let c = |name: &str| l.import(names.len() + crt.iter().position(|n| *n == name).unwrap());
        let (file, count) = (I(l.at(0) as u32), l.at(0x10) as i32);
        // VirtualAlloc(NULL, SIZE, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE)
        call_with(
            a,
            f("VirtualAlloc"),
            &[I(0), I(SIZE as u32), I(0x3000), I(4)],
        )?;
        a.mov(edi, eax)?;
        let open = [file, I(0x8000_0000), I(1), I(0), I(3), I(0x80), I(0)];
        call_with(a, f("CreateFileA"), &open)?;
        a.mov(esi, eax)?;
        a.push(0)?;
        a.push(count)?;
        a.push(SIZE as i32)?;
        a.push(edi)?;
        a.push(esi)?;
        a.call(f("ReadFile"))?;
        call_with(a, f("CloseHandle"), &[Arg::Esi])?;
        // _open(name, O_RDONLY | O_BINARY), cdecl.
        call_with(a, c("_open"), &[file, I(0x8000)])?;
        a.add(esp, 8)?;
        a.mov(esi, eax)?;
        a.push(SIZE as i32)?;
        a.push(edi)?;
        a.push(esi)?;
        a.call(c("_read"))?;
        a.add(esp, 12)?;
        call_with(a, c("_close"), &[Arg::Esi])?;
        a.add(esp, 4)?;
        a.xor(eax, eax)?;
        a.ret()
    });
    let files = [("T.EXE", program), ("R.DAT", vec![0x5A; SIZE])];
    let mut cpu = machine_with("file_reads", &files);
    let before = cpu.bus.activity.io_bytes;
    assert!(
        run_to_exit(&mut cpu, 200),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    assert_eq!(cpu.errorlevel, 0);
    let moved = cpu.bus.activity.io_bytes - before;
    assert!(moved >= 2 * SIZE as u64, "{} bytes moved", moved);
}

#[test]
fn a_program_finds_its_paths_and_console() {
    use Arg::{Esi, I};
    let names: &[&str] = &[
        "GetWindowsDirectoryA",
        "GetFullPathNameA",
        "GetCurrentDirectoryA",
        "GetStdHandle",
        "GetConsoleMode",
        "GetConsoleScreenBufferInfo",
        "GetTempFileNameA",
        "DeleteFileA",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // A relative path, the temporary directory and prefix; a pointer at
    // 30h, a buffer at 40h, CONSOLE_SCREEN_BUFFER_INFO at 100h.
    let mut data = vec![0; 0x200];
    put(&mut data, 0, b"x\\..\\a.b\0");
    put(&mut data, 0x10, b".\0");
    put(&mut data, 0x18, b"pfx\0");
    let (code, _) = run(
        "paths",
        program(BASE, false, imports, &data, |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let at = |offset: u32| I(l.at(offset) as u32);
            let buffer = at(0x40);
            a.xor(ebx, ebx)?;
            // C:\WINDOWS.
            call_with(a, f("GetWindowsDirectoryA"), &[buffer, I(0x40)])?;
            a.cmp(eax, 10)?;
            check(a, false, 0)?;
            // C:\a.b, its name from the fourth character.
            let full = [at(0), I(0x40), buffer, at(0x30)];
            call_with(a, f("GetFullPathNameA"), &full)?;
            a.cmp(eax, 6)?;
            check(a, false, 1)?;
            a.cmp(dword_ptr(l.at(0x30)), (l.at(0x40) + 3) as i32)?;
            check(a, false, 2)?;
            // C:\.
            call_with(a, f("GetCurrentDirectoryA"), &[I(0x40), buffer])?;
            a.cmp(eax, 3)?;
            check(a, false, 3)?;
            // The console's input has a mode, its output 80 columns.
            call_with(a, f("GetStdHandle"), &[I(-10i32 as u32)])?;
            a.mov(esi, eax)?;
            call_with(a, f("GetConsoleMode"), &[Esi, at(0x30)])?;
            a.test(eax, eax)?;
            check(a, true, 4)?;
            let output = I(STD_OUTPUT_HANDLE as u32);
            call_with(a, f("GetStdHandle"), &[output])?;
            a.mov(esi, eax)?;
            call_with(a, f("GetConsoleScreenBufferInfo"), &[Esi, at(0x100)])?;
            a.cmp(word_ptr(l.at(0x100)), 80)?;
            check(a, false, 5)?;
            // A temporary file made, and deleted.
            let temp = [at(0x10), at(0x18), I(0), buffer];
            call_with(a, f("GetTempFileNameA"), &temp)?;
            a.test(eax, eax)?;
            check(a, true, 6)?;
            call_with(a, f("DeleteFileA"), &[buffer])?;
            a.test(eax, eax)?;
            check(a, true, 7)?;
            a.mov(eax, ebx)?;
            a.ret()
        }),
    );
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

/// GetLargestConsoleWindowSize, which Borland C++'s runtime calls as a
/// program starts (#812): 0 and ERROR_INVALID_HANDLE for a handle that
/// isn't the console's, as for a GUI program's failed CONOUT$, and the
/// screen's columns and rows for the console's output.
#[test]
fn a_program_asks_for_the_largest_console_window() {
    use Arg::{Esi, I};
    let names: &[&str] = &["GetStdHandle", "GetLargestConsoleWindowSize", "GetLastError"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let (code, _) = run(
        "largest_console",
        program(BASE, false, imports, &[0; 0x10], |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            a.xor(ebx, ebx)?;
            // INVALID_HANDLE_VALUE: 0, and the error.
            call_with(a, f("GetLargestConsoleWindowSize"), &[I(u32::MAX)])?;
            a.test(eax, eax)?;
            check(a, false, 0)?;
            a.call(f("GetLastError"))?;
            a.cmp(eax, 6)?;
            check(a, false, 1)?;
            // The console's output: 80 columns and 25 rows, in a COORD.
            call_with(a, f("GetStdHandle"), &[I(STD_OUTPUT_HANDLE as u32)])?;
            a.mov(esi, eax)?;
            call_with(a, f("GetLargestConsoleWindowSize"), &[Esi])?;
            a.mov(ecx, eax)?;
            a.cmp(cx, 80)?;
            check(a, false, 2)?;
            a.shr(ecx, 16)?;
            a.cmp(cx, 25)?;
            check(a, false, 3)?;
            a.or(ebx, 0xF0)?;
            a.mov(eax, ebx)?;
            a.ret()
        }),
    );
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

/// Code for a module's function, which may use the module's layout.
type Function<'a> = (
    &'a str,
    &'a dyn Fn(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
);

/// A DLL named `dll` (or with None a program) at `base`, importing
/// `imports`, with `data`, the functions `functions`, each in a section
/// of its own, and the resources `resources` (type, name, language,
/// data). The first function is the entry point; a DLL exports the others
/// by name, from ordinal 1. It has relocations for the addresses in its
/// code and data that point into it, found by their values.
fn module_image(
    base: u32,
    dll: Option<&str>,
    imports: &[(&str, &[&str])],
    data: &[u8],
    functions: &[Function],
    resources: &[(u16, u16, u16, &[u8])],
) -> Vec<u8> {
    let mut b = match dll {
        Some(name) => Builder::dll(base, name),
        None => Builder::exe(base),
    };
    let lists: Vec<Vec<Imp>> = imports
        .iter()
        .map(|(_, names)| names.iter().map(|n| import(n)).collect())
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
        data: base + data_rva,
        iat,
    };
    let mut sections = vec![(data_rva, data.to_vec())];
    for (i, (name, f)) in functions.iter().enumerate() {
        let rva = b.next_rva();
        let mut a = CodeAssembler::new(32).unwrap();
        f(&mut a, &layout).unwrap();
        let code = a.assemble((base + rva) as u64).unwrap();
        b.section(
            &format!(".t{}", i),
            &code,
            pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
        );
        if i == 0 {
            b.entry(rva);
        } else if dll.is_some() {
            b.export(Some(name), i as u16, rva);
        }
        sections.push((rva, code));
    }
    let end = b.next_rva();
    for (rva, bytes) in &sections {
        for i in 0..bytes.len().saturating_sub(3) {
            let value = u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
            if (base..base + end).contains(&value) {
                b.reloc(rva + i as u32);
            }
        }
    }
    for &(kind, name, language, data) in resources {
        b.resource(kind, name, language, data);
    }
    b.build()
}

/// Run T.EXE from a folder with `files` to its end; its exit code and
/// what it printed.
fn run_files(test: &str, files: &[(&str, Vec<u8>)]) -> (u8, String) {
    let mut cpu = machine_with(test, files);
    assert!(
        run_to_exit(&mut cpu, 400),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    assert!(!cpu.bus.win32.active());
    (cpu.errorlevel, printed(&cpu))
}

/// The test programs' data, when they import functions: after the import
/// section. The DLLs count their entry points' calls there, by reason:
/// B.DLL's at 100h, A.DLL's at 110h, and at 120h what B.DLL's count of
/// DLL_PROCESS_ATTACH was when A.DLL's ran.
const PROGRAM_DATA: u32 = BASE + 0x2000;

const B_COUNTS: u32 = PROGRAM_DATA + 0x100;

const A_COUNTS: u32 = PROGRAM_DATA + 0x110;

const B_FIRST: u32 = PROGRAM_DATA + 0x120;

/// Both DLLs want to be at 5A000000h, so the second loaded is relocated.
/// (Bytes of the base's address in code are told from others by it.)
const DLL_BASE: u32 = 0x5A00_0000;

/// B.DLL: counts its entry point's calls in the program's data, and says
/// "B detached" when it is; exports Seven, which returns 7.
fn dll_b() -> Vec<u8> {
    let mut data = b"B detached\r\n".to_vec();
    data.resize(0x40, 0);
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetStdHandle", "WriteFile"])];
    let main = |a: &mut CodeAssembler, l: &Layout| {
        let mut done = a.create_label();
        a.mov(eax, dword_ptr(esp + 8))?;
        a.inc(dword_ptr(eax * 4 + B_COUNTS as i32))?;
        a.test(eax, eax)?;
        a.jne(done)?;
        a.push(STD_OUTPUT_HANDLE)?;
        a.call(l.import(0))?;
        a.push(0)?;
        a.push(l.at(0x20) as i32)?;
        a.push(12)?;
        a.push(l.at(0) as i32)?;
        a.push(eax)?;
        a.call(l.import(1))?;
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let seven = |a: &mut CodeAssembler, _: &Layout| {
        a.mov(eax, 7)?;
        a.ret()
    };
    module_image(
        DLL_BASE,
        Some("B.DLL"),
        imports,
        &data,
        &[("", &main), ("Seven", &seven)],
        &[],
    )
}

/// A.DLL: imports B.DLL, counts its entry point's calls, and exports
/// Value, which returns B's Seven plus 35, read through a pointer that a
/// relocation moves with it.
fn dll_a() -> Vec<u8> {
    let mut data = vec![0u8; 0x10];
    data[0..4].copy_from_slice(&(DLL_BASE + 0x2004).to_le_bytes());
    data[4..8].copy_from_slice(&35u32.to_le_bytes());
    let imports: &[(&str, &[&str])] = &[("B.DLL", &["Seven"])];
    let main = |a: &mut CodeAssembler, l: &Layout| {
        assert_eq!(l.data, DLL_BASE + 0x2000);
        let mut done = a.create_label();
        a.mov(eax, dword_ptr(esp + 8))?;
        a.inc(dword_ptr(eax * 4 + A_COUNTS as i32))?;
        a.cmp(eax, 1)?;
        a.jne(done)?;
        a.mov(eax, dword_ptr((B_COUNTS + 4) as u64))?;
        a.mov(dword_ptr(B_FIRST as u64), eax)?;
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let value = |a: &mut CodeAssembler, l: &Layout| {
        a.call(l.import(0))?;
        a.mov(ecx, dword_ptr(l.at(0)))?;
        a.add(eax, dword_ptr(ecx))?;
        a.ret()
    };
    module_image(
        DLL_BASE,
        Some("A.DLL"),
        imports,
        &data,
        &[("", &main), ("Value", &value)],
        &[],
    )
}

/// A DLL the program imports, which imports another, both with entry
/// points, one relocated: the entry points run before the program's,
/// those a DLL imports from first, and learn of the process's end.
#[test]
fn a_program_imports_dlls_from_disk() {
    let imports: &[(&str, &[&str])] = &[("A.DLL", &["Value"])];
    let main = |a: &mut CodeAssembler, l: &Layout| {
        assert_eq!(l.data, PROGRAM_DATA);
        a.xor(ebx, ebx)?;
        a.call(l.import(0))?;
        a.cmp(eax, 42)?;
        check(a, false, 0)?;
        a.cmp(dword_ptr((A_COUNTS + 4) as u64), 1)?;
        check(a, false, 1)?;
        a.cmp(dword_ptr((B_COUNTS + 4) as u64), 1)?;
        check(a, false, 2)?;
        a.cmp(dword_ptr(B_FIRST as u64), 1)?;
        check(a, false, 3)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, &[0; 0x200], &[("", &main)], &[]);
    let (code, text) = run_files(
        "dll_static",
        &[("T.EXE", exe), ("A.DLL", dll_a()), ("B.DLL", dll_b())],
    );
    assert_eq!(
        code,
        0x0F,
        "the checks that failed: {:04b} {}",
        !code & 0x0F,
        text
    );
    assert_eq!(text, "B detached\r\n");
}

/// LoadLibraryA of a DLL that imports another, GetProcAddress, threads
/// that the DLLs' entry points learn of (but not B.DLL's, after
/// DisableThreadLibraryCalls), and FreeLibrary, which frees both.
#[test]
fn a_program_loads_and_frees_dlls() {
    let names: &[&str] = &[
        "LoadLibraryA",
        "GetProcAddress",
        "FreeLibrary",
        "GetModuleHandleA",
        "GetLastError",
        "CreateThread",
        "WaitForSingleObject",
        "DisableThreadLibraryCalls",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = b"NOPE.DLL\0A.DLL\0Value\0B\0".to_vec();
    data.resize(0x200, 0);
    let main = |a: &mut CodeAssembler, l: &Layout| {
        assert_eq!(l.data, PROGRAM_DATA);
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut after = a.create_label();
        a.xor(ebx, ebx)?;
        // A DLL that isn't there: Windows 95's ERROR_DLL_NOT_FOUND.
        a.push(l.at(0) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.mov(esi, eax)?;
        a.call(f("GetLastError"))?;
        // (The machine is a 486, without CMOV.)
        let mut wrong = a.create_label();
        a.cmp(eax, 1157)?;
        a.jne(wrong)?;
        a.test(esi, esi)?;
        a.set_label(&mut wrong)?;
        check(a, false, 0)?;
        // A.DLL, and B.DLL with it.
        a.push(l.at(9) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.mov(esi, eax)?;
        a.push(l.at(15) as i32)?;
        a.push(esi)?;
        a.call(f("GetProcAddress"))?;
        a.call(eax)?;
        a.cmp(eax, 42)?;
        check(a, false, 1)?;
        a.mov(eax, dword_ptr((A_COUNTS + 4) as u64))?;
        a.add(eax, dword_ptr((B_COUNTS + 4) as u64))?;
        a.add(eax, dword_ptr(B_FIRST as u64))?;
        a.cmp(eax, 3)?;
        check(a, false, 2)?;
        // A thread.
        a.push(l.at(21) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.push(eax)?;
        a.call(f("DisableThreadLibraryCalls"))?;
        // The thread's function, whose address the call leaves.
        a.call(after)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut after)?;
        a.pop(eax)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(eax)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.push(-1)?;
        a.push(eax)?;
        a.call(f("WaitForSingleObject"))?;
        a.mov(eax, dword_ptr((A_COUNTS + 8) as u64))?;
        a.add(eax, dword_ptr((A_COUNTS + 12) as u64))?;
        a.add(eax, dword_ptr((B_COUNTS + 8) as u64))?;
        a.add(eax, dword_ptr((B_COUNTS + 12) as u64))?;
        a.cmp(eax, 2)?;
        check(a, false, 3)?;
        // Freed, both.
        a.push(esi)?;
        a.call(f("FreeLibrary"))?;
        a.add(eax, dword_ptr(A_COUNTS as u64))?;
        a.add(eax, dword_ptr(B_COUNTS as u64))?;
        a.cmp(eax, 3)?;
        check(a, false, 4)?;
        a.push(l.at(21) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.test(eax, eax)?;
        check(a, false, 5)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, &data, &[("", &main)], &[]);
    let (code, text) = run_files(
        "dll_dynamic",
        &[("T.EXE", exe), ("A.DLL", dll_a()), ("B.DLL", dll_b())],
    );
    assert_eq!(code, 0x3F, "the checks that failed: {:06b}", !code & 0x3F);
    assert_eq!(text, "B detached\r\n");
}

/// OLE32's CoLoadLibrary loads a DLL by its wide path, with the DLLs it
/// imports looked for in its own folder first, as
/// LoadLibraryEx(name, NULL, LOAD_WITH_ALTERED_SEARCH_PATH) does, and
/// CoFreeLibrary frees it as FreeLibrary does. InstallShield's setup
/// engine loads its DLLs so (#2678).
#[test]
fn co_load_library_loads_a_dll_from_its_folder_and_co_free_library_frees_it() {
    let names: &[&str] = &["GetModuleHandleA", "GetLastError"];
    let ole: &[&str] = &["CoLoadLibrary", "CoFreeLibrary"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names), ("OLE32.DLL", ole)];
    const MODULE: u32 = 0x180;
    const PATH: u32 = 0x1C0;
    const MISSING: u32 = 0x200;
    let mut data = vec![0u8; 0x240];
    data[0x130..0x136].copy_from_slice(b"A.DLL\0");
    let path = wide("C:\\SUB\\A.DLL");
    data[PATH as usize..PATH as usize + path.len()].copy_from_slice(&path);
    let missing = wide("C:\\SUB\\NOPE.DLL");
    data[MISSING as usize..MISSING as usize + missing.len()].copy_from_slice(&missing);
    let main = |a: &mut CodeAssembler, l: &Layout| {
        assert_eq!(l.data, PROGRAM_DATA);
        let k = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let o = |name: &str| l.import(names.len() + ole.iter().position(|n| *n == name).unwrap());
        a.xor(ebx, ebx)?;
        // A.DLL from C:\SUB, and B.DLL, which it imports, from there too.
        a.push(1)?;
        a.push(l.at(PATH) as i32)?;
        a.call(o("CoLoadLibrary"))?;
        a.mov(dword_ptr(l.at(MODULE)), eax)?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        a.mov(eax, dword_ptr((A_COUNTS + 4) as u64))?;
        a.add(eax, dword_ptr((B_COUNTS + 4) as u64))?;
        a.cmp(eax, 2)?;
        check(a, false, 1)?;
        a.push(l.at(0x130) as i32)?;
        a.call(k("GetModuleHandleA"))?;
        a.cmp(eax, dword_ptr(l.at(MODULE)))?;
        check(a, false, 2)?;
        // Freed, both.
        a.push(dword_ptr(l.at(MODULE)))?;
        a.call(o("CoFreeLibrary"))?;
        a.mov(eax, dword_ptr(A_COUNTS as u64))?;
        a.add(eax, dword_ptr(B_COUNTS as u64))?;
        a.cmp(eax, 2)?;
        check(a, false, 3)?;
        a.push(l.at(0x130) as i32)?;
        a.call(k("GetModuleHandleA"))?;
        a.test(eax, eax)?;
        check(a, false, 4)?;
        // A DLL that isn't there: NULL, and Windows 95's
        // ERROR_DLL_NOT_FOUND.
        a.push(0)?;
        a.push(l.at(MISSING) as i32)?;
        a.call(o("CoLoadLibrary"))?;
        a.mov(esi, eax)?;
        a.call(k("GetLastError"))?;
        let mut wrong = a.create_label();
        a.cmp(eax, 1157)?;
        a.jne(wrong)?;
        a.test(esi, esi)?;
        a.set_label(&mut wrong)?;
        check(a, false, 5)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, &data, &[("", &main)], &[]);
    let dir = scratch("co_load_library", &[("T.EXE", exe)]);
    fs::create_dir_all(dir.join("SUB")).unwrap();
    fs::write(dir.join("SUB").join("A.DLL"), dll_a()).unwrap();
    fs::write(dir.join("SUB").join("B.DLL"), dll_b()).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(
        run_to_exit(&mut cpu, 400),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    let (code, text) = (cpu.errorlevel, printed(&cpu));
    assert_eq!(code, 0x3F, "the checks that failed: {:06b}", !code & 0x3F);
    assert_eq!(text, "B detached\r\n");
}

/// RPCRT4's UuidCreate makes random UUIDs (version 4), a new one each
/// call; UuidToStringA writes one as 36 small letters, digits and
/// dashes in a block that RpcStringFreeA frees, clearing the pointer,
/// and UuidFromStringA reads it back.
/// InstallShield 7's setup engine names its folders so (#2678).
#[test]
fn uuid_create_makes_new_uuids_that_uuid_to_string_writes() {
    let names: &[&str] = &[
        "UuidCreate",
        "UuidToStringA",
        "RpcStringFreeA",
        "UuidFromStringA",
    ];
    let imports: &[(&str, &[&str])] = &[("RPCRT4.DLL", names)];
    const FIRST: u32 = 0x40;
    const SECOND: u32 = 0x50;
    const TEXT: u32 = 0x60;
    let main = |a: &mut CodeAssembler, l: &Layout| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.xor(ebx, ebx)?;
        a.push(l.at(FIRST) as i32)?;
        a.call(f("UuidCreate"))?;
        a.mov(esi, eax)?;
        a.push(l.at(SECOND) as i32)?;
        a.call(f("UuidCreate"))?;
        a.or(eax, esi)?;
        check(a, false, 0)?;
        // Version 4, and the two differ.
        a.movzx(eax, byte_ptr(l.at(FIRST + 7)))?;
        a.and(eax, 0xF0)?;
        a.cmp(eax, 0x40)?;
        check(a, false, 1)?;
        a.mov(eax, dword_ptr(l.at(FIRST)))?;
        a.cmp(eax, dword_ptr(l.at(SECOND)))?;
        check(a, true, 2)?;
        a.push(l.at(TEXT) as i32)?;
        a.push(l.at(FIRST) as i32)?;
        a.call(f("UuidToStringA"))?;
        a.test(eax, eax)?;
        check(a, false, 3)?;
        // "xxxxxxxx-xxxx-4xxx-...", 36 characters.
        a.mov(esi, dword_ptr(l.at(TEXT)))?;
        a.movzx(eax, byte_ptr(esi + 8))?;
        a.movzx(ecx, byte_ptr(esi + 14))?;
        a.shl(ecx, 8)?;
        a.or(eax, ecx)?;
        a.movzx(ecx, byte_ptr(esi + 36))?;
        a.shl(ecx, 16)?;
        a.or(eax, ecx)?;
        a.cmp(eax, 0x34_2D)?;
        check(a, false, 4)?;
        // UuidFromStringA reads the string back over the second.
        a.push(l.at(SECOND) as i32)?;
        a.push(esi)?;
        a.call(f("UuidFromStringA"))?;
        a.mov(ecx, dword_ptr(l.at(FIRST)))?;
        a.xor(ecx, dword_ptr(l.at(SECOND)))?;
        a.or(eax, ecx)?;
        a.mov(ecx, dword_ptr(l.at(FIRST + 12)))?;
        a.xor(ecx, dword_ptr(l.at(SECOND + 12)))?;
        a.or(eax, ecx)?;
        check(a, false, 6)?;
        a.push(l.at(TEXT) as i32)?;
        a.call(f("RpcStringFreeA"))?;
        a.or(eax, dword_ptr(l.at(TEXT)))?;
        check(a, false, 5)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, &[0; 0x80], &[("", &main)], &[]);
    let (code, text) = run_files("uuid_create", &[("T.EXE", exe)]);
    assert_eq!(
        code,
        0x7F,
        "the checks that failed: {:07b} {text}",
        !code & 0x7F
    );
}

/// GetThreadContext writes the parts of the CONTEXT its flags name and
/// nothing else. SafeDisc 1's loader keeps a CONTEXT of Windows 98's
/// headers, 0CCh bytes, with its own pointers after it, and asks for the
/// control and integer registers. With every part asked for, the 0CCh
/// bytes are written and nothing after them.
#[test]
fn get_thread_context_writes_only_the_parts_asked_for() {
    let names: &[&str] = &["GetCurrentThread", "GetThreadContext"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // A CONTEXT asking for CONTEXT_i386 | CONTEXT_CONTROL, and one for
    // CONTEXT_FULL | CONTEXT_DEBUG_REGISTERS, each in 300h bytes of 5Ah.
    const CONTROL: u32 = 0x40;
    const ALL: u32 = 0x340;
    let mut data = vec![0u8; CONTROL as usize];
    data.resize(ALL as usize + 0x300, 0x5A);
    put(&mut data, CONTROL as usize, &0x1_0001u32.to_le_bytes());
    put(&mut data, ALL as usize, &0x1_001Fu32.to_le_bytes());
    let main = |a: &mut CodeAssembler, l: &Layout| {
        // Whether the dwords from `from` to `to` of the CONTEXT at `ctx`
        // all are `value`, in bit `bit`.
        let unchanged = |a: &mut CodeAssembler, ctx: u32, from: u32, to: u32, value: u32, bit| {
            a.mov(edi, l.at(ctx + from) as u32)?;
            a.mov(ecx, (to - from) / 4)?;
            a.mov(eax, value)?;
            a.repe().scasd()?;
            check(a, false, bit)
        };
        a.xor(ebx, ebx)?;
        a.cld()?;
        for ctx in [CONTROL, ALL] {
            a.call(l.import(0))?;
            a.push(l.at(ctx) as i32)?;
            a.push(eax)?;
            a.call(l.import(1))?;
        }
        // The second call returned TRUE. A first one that failed
        // leaves ESP as it was.
        a.test(eax, eax)?;
        check(a, true, 0)?;
        // Asked for the control registers: the flags as they were, ESP
        // written, and the debug, floating-point, segment and integer
        // registers and the 200h bytes after the 0CCh as they were.
        a.cmp(dword_ptr(l.at(CONTROL)), 0x1_0001)?;
        check(a, false, 1)?;
        a.cmp(dword_ptr(l.at(CONTROL + 0xC4)), 0x5A5A_5A5A)?;
        check(a, true, 2)?;
        unchanged(a, CONTROL, 4, 0xB4, 0x5A5A_5A5A, 3)?;
        unchanged(a, CONTROL, 0xCC, 0x2CC, 0x5A5A_5A5A, 4)?;
        // Asked for all: ESP written, the debug registers 0, and the
        // 200h bytes after the 0CCh as they were.
        a.cmp(dword_ptr(l.at(ALL + 0xC4)), 0x5A5A_5A5A)?;
        check(a, true, 5)?;
        unchanged(a, ALL, 4, 0x1C, 0, 6)?;
        unchanged(a, ALL, 0xCC, 0x2CC, 0x5A5A_5A5A, 7)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, &data, &[("", &main)], &[]);
    let (code, text) = run("get_thread_context", exe);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b} {text}", !code);
}

/// GetThreadContext on a thread made suspended, which hasn't run yet,
/// gives the FPU's state it will start with: FNINIT's, with the
/// precision at 53 bits (control word 27Fh) and every register empty
/// (tag word FFFFh). SafeDisc 1's loader reads such a thread's context.
#[test]
fn get_thread_context_of_a_new_thread_gives_its_starting_fpu() {
    let names: &[&str] = &["CreateThread", "GetThreadContext", "ExitProcess"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    const CTX: u32 = 0x40;
    let mut data = vec![0u8; CTX as usize + 0xCC];
    // CONTEXT_i386 | CONTEXT_FLOATING_POINT.
    put(&mut data, CTX as usize, &0x1_0008u32.to_le_bytes());
    let main = |a: &mut CodeAssembler, l: &Layout| {
        a.xor(ebx, ebx)?;
        // CREATE_SUSPENDED, so the thread never runs: its start address
        // doesn't matter.
        a.push(0)?;
        a.push(4)?;
        a.push(0)?;
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.push(l.at(CTX) as i32)?;
        a.push(eax)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        // FloatSave's ControlWord and TagWord, at 1Ch and 24h.
        a.cmp(word_ptr(l.at(CTX + 0x1C)), 0x027F)?;
        check(a, false, 1)?;
        a.cmp(word_ptr(l.at(CTX + 0x24)), -1)?;
        check(a, false, 2)?;
        // The suspended thread keeps the process alive past a return.
        a.push(ebx)?;
        a.call(l.import(2))?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, &data, &[("", &main)], &[]);
    let (code, text) = run("new_thread_fpu", exe);
    assert_eq!(code, 7, "the checks that failed: {:03b} {text}", !code & 7);
}

/// Check that KERNEL32's `name` is one of Windows 98 SE's stubs that
/// fail: GetProcAddress finds it, and the call with `args` (pushed last
/// first: `Some(offset)` the address of the data at `offset`, `None`
/// NULL) returns 0 with the stack balanced, GetLastError gives
/// ERROR_CALL_NOT_IMPLEMENTED (120), and the `len` bytes the call was to
/// fill at offset `out` of the data, a multiple of 4, are as they were.
fn check_failing_stub(test: &str, name: &str, args: &[Option<u32>], out: u32, len: u32) {
    const NAME: u32 = 13;
    assert!(NAME as usize + name.len() < 0x40 && out >= 0x40 && len.is_multiple_of(4));
    let names: &[&str] = &["GetModuleHandleA", "GetProcAddress", "GetLastError"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = b"KERNEL32.DLL\0".to_vec();
    data.extend_from_slice(name.as_bytes());
    data.resize(out as usize, 0);
    data.resize((out + len) as usize, 0x5A);
    let main = |a: &mut CodeAssembler, l: &Layout| {
        let mut end = a.create_label();
        a.xor(ebx, ebx)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.push(l.at(NAME) as i32)?;
        a.push(eax)?;
        a.call(l.import(1))?;
        a.mov(esi, eax)?;
        a.test(esi, esi)?;
        check(a, true, 0)?;
        a.test(esi, esi)?;
        a.je(end)?;
        a.mov(edi, esp)?;
        for arg in args.iter().rev() {
            a.push(arg.map_or(0, |offset| l.at(offset) as i32))?;
        }
        a.call(esi)?;
        a.test(eax, eax)?;
        check(a, false, 1)?;
        a.cmp(esp, edi)?;
        check(a, false, 2)?;
        a.call(l.import(2))?;
        a.cmp(eax, 120)?;
        check(a, false, 3)?;
        a.cld()?;
        a.mov(edi, l.at(out) as u32)?;
        a.mov(ecx, len / 4)?;
        a.mov(eax, 0x5A5A_5A5A)?;
        a.repe().scasd()?;
        check(a, false, 4)?;
        a.set_label(&mut end)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, &data, &[("", &main)], &[]);
    let (code, _) = run(test, exe);
    assert_eq!(code, 0x1F, "the checks that failed: {:05b}", !code & 0x1F);
}

/// GetStartupInfoW, which SafeDisc 1's loader looks up with
/// GetProcAddress, is there as Windows 98 SE's stub: it takes its one
/// argument, fails with ERROR_CALL_NOT_IMPLEMENTED and leaves the
/// 68-byte structure as it was.
#[test]
fn get_startup_info_w_is_a_stub_that_fails() {
    check_failing_stub("startup_info_w", "GetStartupInfoW", &[Some(0x40)], 0x40, 68);
}

/// SystemTimeToTzSpecificLocalTime, which Myth II 1.8.3 imports, is
/// there as Windows 98 SE's stub: it takes its three arguments, fails
/// with ERROR_CALL_NOT_IMPLEMENTED and leaves the SYSTEMTIME it was to
/// fill as it was.
#[test]
fn system_time_to_tz_specific_local_time_is_a_stub_that_fails() {
    let name = "SystemTimeToTzSpecificLocalTime";
    // No time zone, the SYSTEMTIME given at 0x40, the one to fill at 0x50.
    let args = &[None, Some(0x40), Some(0x50)];
    check_failing_stub("tz_specific_local_time", name, args, 0x50, 16);
}

/// INT 68h, WDEB386's interface, as Windows 98 has it without the
/// debugger: the program goes on after it with its registers as they
/// were. SafeDisc 1's loader asks it with AX=4300h for a debugger.
#[test]
fn int_68h_finds_no_debugger() {
    let main = |a: &mut CodeAssembler, _: &Layout| {
        a.xor(ebx, ebx)?;
        a.mov(eax, 0x4300)?;
        a.mov(ecx, 0x1234_5678)?;
        a.int(0x68)?;
        a.cmp(eax, 0x4300)?;
        check(a, false, 0)?;
        a.cmp(ecx, 0x1234_5678)?;
        check(a, false, 1)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, &[], &[0; 4], &[("", &main)], &[]);
    let (code, text) = run("int_68h", exe);
    assert_eq!(code, 3, "the checks that failed: {:02b} {}", !code & 3, text);
}

/// HLT, which only the system may run, raises a privileged-instruction
/// exception (C0000096) for the program's handlers, as on Windows 98.
/// The handler ends the program with 1 for that code, 0 for another.
#[test]
fn hlt_raises_a_privileged_instruction_exception() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["ExitProcess"])];
    let (code, text) = run(
        "privileged",
        program(BASE, false, imports, &[0; 4], |a, l| {
            let mut setup = a.create_label();
            // The CALL pushes the handler's address, which follows it.
            a.call(setup)?;
            a.mov(eax, dword_ptr(esp + 4))?;
            a.mov(eax, dword_ptr(eax))?;
            a.xor(ecx, ecx)?;
            a.cmp(eax, 0xC000_0096u32 as i32)?;
            a.sete(cl)?;
            a.push(ecx)?;
            a.call(l.import(0))?;
            a.int3()?;
            a.set_label(&mut setup)?;
            a.push(dword_ptr(0u64).fs())?;
            a.mov(dword_ptr(0u64).fs(), esp)?;
            a.hlt()?;
            a.ret()
        }),
    );
    assert_eq!(code, 1, "{}", text);
}

/// CLI and STI at level 3 go on with no exception, as Windows 98's VMM
/// simulates them for the system VM. SafeDisc 2.30 brackets its writes
/// to the IDT with them. A handler would end the program with 2.
#[test]
fn cli_and_sti_go_on_as_on_windows_98() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["ExitProcess"])];
    let (code, text) = run(
        "cli_sti",
        program(BASE, false, imports, &[0; 4], |a, l| {
            let mut setup = a.create_label();
            a.call(setup)?;
            a.push(2)?;
            a.call(l.import(0))?;
            a.int3()?;
            a.set_label(&mut setup)?;
            a.push(dword_ptr(0u64).fs())?;
            a.mov(dword_ptr(0u64).fs(), esp)?;
            a.cli()?;
            a.sti()?;
            a.cli()?;
            a.sti()?;
            a.push(1)?;
            a.call(l.import(0))?;
            a.int3()
        }),
    );
    assert_eq!(code, 1, "{}", text);
}

/// The GDT has Windows 98's level 0 flat code segment at 28h. SafeDisc
/// 2.30 writes a gate of its own into the IDT with that selector and
/// raises its vector from level 3 (INT 5, through a gate of level 3) to
/// run its code at level 0. The code puts CR0 in EBX and returns, and
/// the program ends with CR0's PE bit, 1.
#[test]
fn a_gate_to_selector_28h_runs_level_0_code() {
    let (code, text) = run_through_gate_28h(
        "gate_28h",
        &[
            0x0F, 0x20, 0xC3, // mov ebx, cr0
            0xCF, // iretd
        ],
    );
    assert_eq!(code, 1, "{}", text);
}

/// A VxD service call at level 0, INT 20h and the service's dword, as
/// SafeDisc 2.30's level 0 code makes one, of a service the built-in
/// Windows doesn't have: there being no VxDs, the program ends, naming
/// the service and the INT's address. Bit 15 of the service's word marks
/// a VxDJmp and isn't part of its number.
#[test]
fn a_vxd_call_at_level_0_names_the_service() {
    let (code, text) = run_through_gate_28h(
        "vxd_level0",
        &[
            0xCD, 0x20, // int 20h
            0x02, 0x80, 0x27, 0x00, // VXDLDR's service 0002h, as a VxDJmp
        ],
    );
    assert_eq!(code, 0xFF, "{}", text);
    assert!(text.contains("VxD 0027h's service 0002h"), "{}", text);
    // The INT, at 30h of the data section, which starts at a page.
    let at = text
        .split_once("doesn't have at 0028:")
        .and_then(|(_, rest)| u32::from_str_radix(rest.get(..8)?, 16).ok());
    assert_eq!(at.map(|at| at & 0xFFF), Some(0x30), "{}", text);
}

/// VMM_GetVxDLocationList from level 0, as SafeDisc 2.30 (Anachronox)
/// calls it: as on Windows 98 SE, EAX has the list, EDX the number of
/// VxDs and ECX the list's size, the flags are those of `or eax, eax`
/// (SF set: the list is above 2 GB) and the other registers stay as they
/// were (EDI here). The built-in Windows lists VMM alone: a record of its
/// DDB, whose name is "VMM     ", and one object, 14 bytes. The code sets
/// EBX to 1 when all of that holds.
#[test]
fn vmm_get_vxd_location_list_lists_vmm() {
    let (code, text) = run_through_gate_28h(
        "vxd_location_list",
        &[
            0xBF, 0x78, 0x56, 0x34, 0x12, // mov edi, 12345678h
            0xCD, 0x20, 0x3E, 0x01, 0x01, 0x00, // VMMCall GetVxDLocationList
            0x79, 0x31, // jns done
            0x81, 0xFF, 0x78, 0x56, 0x34, 0x12, // cmp edi, 12345678h
            0x75, 0x29, // jne done
            0x83, 0xFA, 0x01, // cmp edx, 1
            0x75, 0x24, // jne done
            0x83, 0xF9, 0x0E, // cmp ecx, 14
            0x75, 0x1F, // jne done
            0x8B, 0x30, // mov esi, [eax]: the DDB
            0x81, 0x7E, 0x0C, 0x56, 0x4D, 0x4D, 0x20, // cmp [esi+0Ch], "VMM "
            0x75, 0x14, // jne done
            0x81, 0x7E, 0x10, 0x20, 0x20, 0x20, 0x20, // cmp [esi+10h], "    "
            0x75, 0x0B, // jne done
            0x80, 0x78, 0x04, 0x01, // cmp byte [eax+4], 1: one object
            0x75, 0x05, // jne done
            0xBB, 0x01, 0x00, 0x00, 0x00, // mov ebx, 1
            0xCF, // done: iretd
        ],
    );
    assert_eq!(code, 1, "{}", text);
}

/// A VxD service called by INT 20h leaves the interrupt flag of the level
/// 0 code that calls it as it was, as Windows 98's do: off here, after
/// CLI. The code sets EBX to 1 when the flag is still off after the call.
#[test]
fn a_vxd_service_at_level_0_keeps_interrupts_off() {
    let (code, text) = run_through_gate_28h(
        "vxd_interrupt_flag",
        &[
            0xFA, // cli
            0xCD, 0x20, 0x3E, 0x01, 0x01, 0x00, // VMMCall GetVxDLocationList
            0x9C, // pushfd
            0x58, // pop eax
            0xF6, 0xC4, 0x02, // test ah, 2: IF
            0x0F, 0x94, 0xC3, // sete bl
            0xCF, // iretd
        ],
    );
    assert_eq!(code, 1, "{}", text);
}

/// VXDLDR_GetDeviceList from level 0 through VxDJmp, which returns to the
/// caller's caller, after the CALL that led to the VxDJmp. As on Windows
/// 98 SE, the list has the VxDs loaded since the start, the IDE port
/// driver ESDI_506 first, the one loaded last. Each DeviceInfo has the
/// signature "XVLD" at 0Fh, its DDB at 05h is the one Get_DDB finds by
/// the DDB's name and lies in the VxD's locked code object, which the
/// ObjectInfo array at 17h describes, and the module's name at 0Bh is
/// ESDI_506's for the first. The service leaves the flags as they were:
/// CF, set before the CALL, is still set. The machine has no PCI bus, so
/// PCI's VxD isn't loaded: the list has 9 VxDs, and Get_DDB doesn't find
/// PCI's id.
#[test]
fn vxdldr_get_device_list_lists_the_vxds_loaded_since_the_start() {
    let program = gate_28h_program(&device_list_level0(9, false));
    let (code, text) = run("vxdldr_device_list", program);
    assert_eq!(code, 1, "{}", text);
}

/// The VxDs loaded since the start on a machine with a PCI bus (a
/// Voodoo2 on it): PCI's VxD too, 10 in all, and Get_DDB finds its id.
#[test]
fn vxdldr_get_device_list_has_pci_on_a_machine_with_a_pci_bus() {
    let program = gate_28h_program(&device_list_level0(10, true));
    let mut cpu = Cpu::new(scratch("vxdldr_device_list_pci", &[("T.EXE", program)]));
    cpu.bus.configure_voodoo(Some(Board::Voodoo2));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(run_to_exit(&mut cpu, 200), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 1, "{}", printed(&cpu));
}

/// Level 0 code that walks VXDLDR's device list as
/// `vxdldr_get_device_list_lists_the_vxds_loaded_since_the_start` says,
/// and sets EBX to 1 when it has `vxds` VxDs and Get_DDB finds PCI's id
/// (0043h) if `pci`, and doesn't if not.
fn device_list_level0(vxds: u32, pci: bool) -> Vec<u8> {
    level0_code(|a| {
        let mut jump = a.create_label();
        let mut walk = a.create_label();
        let mut end = a.create_label();
        let mut fail = a.create_label();
        a.push(ebp)?;
        a.push(esi)?;
        a.push(edi)?;
        a.xor(ebp, ebp)?;
        a.mov(eax, 0xFFFF_FFFFu32)?;
        a.stc()?;
        a.call(jump)?;
        a.jnc(fail)?;
        a.mov(esi, eax)?;
        // The first module's name.
        a.mov(edx, dword_ptr(esi + 0x0B))?;
        a.cmp(dword_ptr(edx), 0x4944_5345)?; // "ESDI"
        a.jne(fail)?;
        a.set_label(&mut walk)?;
        a.test(esi, esi)?;
        a.jz(end)?;
        a.cmp(dword_ptr(esi + 0x0F), 0x444C_5658)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 0x13), 1)?;
        a.jne(fail)?;
        // Get_DDB by the DDB's name finds the DDB.
        a.mov(edx, dword_ptr(esi + 5))?;
        a.lea(edi, dword_ptr(edx + 0x0C))?;
        a.xor(eax, eax)?;
        a.int(0x20)?;
        a.dd(&[0x0001_0146])?;
        a.cmp(ecx, edx)?;
        a.jne(fail)?;
        // The DDB is in the locked code object.
        a.mov(edi, dword_ptr(esi + 0x17))?;
        a.cmp(dword_ptr(edi + 8), 1)?;
        a.jne(fail)?;
        a.mov(eax, dword_ptr(edi))?;
        a.cmp(edx, eax)?;
        a.jb(fail)?;
        a.add(eax, dword_ptr(edi + 4))?;
        a.cmp(edx, eax)?;
        a.jae(fail)?;
        a.inc(ebp)?;
        a.mov(esi, dword_ptr(esi))?;
        a.jmp(walk)?;
        a.set_label(&mut end)?;
        a.cmp(ebp, vxds)?;
        a.jne(fail)?;
        // Get_DDB of PCI's id.
        a.mov(eax, 0x43)?;
        a.int(0x20)?;
        a.dd(&[0x0001_0146])?;
        a.test(ecx, ecx)?;
        if pci {
            a.jz(fail)?;
        } else {
            a.jnz(fail)?;
        }
        a.mov(ebx, 1)?;
        a.set_label(&mut fail)?;
        a.pop(edi)?;
        a.pop(esi)?;
        a.pop(ebp)?;
        a.iretd()?;
        // VxDJmp VXDLDR_GetDeviceList
        a.set_label(&mut jump)?;
        a.int(0x20)?;
        a.dd(&[0x0027_8005])
    })
}

/// VMM_GetDDBList returns VMM's DDB, the first of the list of all VxDs,
/// and Get_DDB finds VxDs in that list as Windows 98 SE's does: by id in
/// EAX (BIOS's, 003Dh) with ECX the DDB and the arithmetic flags clear,
/// and with an id no VxD has with ECX 0 and CF set. The DDB found by id
/// is in the list, after VMM's, and EAX, EDX and EDI stay as they were.
/// VMM's DDB has its reserved signatures as MASM stores 'Rsv1' ("1vsR"
/// in memory), and its DDB_Prev is the list's last DDB. The code sets EBX
/// to 1 when all of that holds.
#[test]
fn get_ddb_finds_vxds_in_the_ddb_list() {
    let level0 = level0_code(|a| {
        let mut walk = a.create_label();
        let mut found = a.create_label();
        let mut fail = a.create_label();
        a.push(esi)?;
        a.push(edi)?;
        a.int(0x20)?;
        a.dd(&[0x0001_013F])?; // VMM_GetDDBList
        a.mov(esi, eax)?;
        a.cmp(dword_ptr(esi + 0x0C), 0x204D_4D56)?; // "VMM "
        a.jne(fail)?;
        a.cmp(dword_ptr(esi + 0x44), 0x5273_7631)?; // "1vsR"
        a.jne(fail)?;
        // VMM's DDB_Prev is the last DDB, with no DDB_Next.
        a.mov(edx, dword_ptr(esi + 0x3C))?;
        a.cmp(edx, esi)?;
        a.je(fail)?;
        a.cmp(dword_ptr(edx), 0)?;
        a.jne(fail)?;
        a.mov(eax, 0x3D)?;
        a.mov(edx, 0x5A5A_5A5A)?;
        a.mov(edi, 0x1111_1111)?;
        a.stc()?;
        a.int(0x20)?;
        a.dd(&[0x0001_0146])?; // Get_DDB
        a.pushfd()?;
        a.pop(ebx)?;
        a.test(ebx, 0x8D5)?; // the arithmetic flags
        a.mov(ebx, 0)?;
        a.jnz(fail)?;
        a.cmp(eax, 0x3D)?;
        a.jne(fail)?;
        a.cmp(edx, 0x5A5A_5A5A)?;
        a.jne(fail)?;
        a.cmp(edi, 0x1111_1111)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(ecx + 0x0C), 0x534F_4942)?; // "BIOS"
        a.jne(fail)?;
        a.set_label(&mut walk)?;
        a.mov(esi, dword_ptr(esi))?;
        a.test(esi, esi)?;
        a.jz(fail)?;
        a.cmp(esi, ecx)?;
        a.je(found)?;
        a.jmp(walk)?;
        a.set_label(&mut found)?;
        a.mov(eax, 0x1234)?;
        a.int(0x20)?;
        a.dd(&[0x0001_0146])?; // Get_DDB of no VxD
        a.jnc(fail)?;
        a.test(ecx, ecx)?;
        a.jnz(fail)?;
        a.mov(ebx, 1)?;
        a.set_label(&mut fail)?;
        a.pop(edi)?;
        a.pop(esi)?;
        a.iretd()
    });
    let (code, text) = run_through_gate_28h("get_ddb", &level0);
    assert_eq!(code, 1, "{}", text);
}

/// Where a Simulate_Iret test puts the frame the service pops: at a
/// linear address, or at an offset in the thread's TIB (FS).
#[derive(Clone, Copy)]
enum FrameAt {
    Linear(u32),
    Tib(u32),
}

/// A call of Simulate_Iret: the VM's status and the client's SS, ESP and
/// EFlags before it, the frame's words and where they are, and Client_EIP,
/// Client_CS, Client_EFlags and Client_ESP after it.
struct IretCase {
    status: u32,
    ss: u16,
    esp: u32,
    eflags: u32,
    frame: &'static [u16],
    frame_at: FrameAt,
    expected: (u32, u16, u32, u32),
}

/// The intra-application communication area of the BIOS's data
/// (0040:00F0h), 16 bytes no system uses, where the tests put a frame
/// for the client's SS:SP to point at.
const ICA: u32 = 0x4F0;

/// Level 0 code that calls Simulate_Iret through INT 20h in `case`: it
/// finds the client register structure through Get_Cur_VM_Handle and the
/// VM's CB_Client_Pointer, saves the VM's status and the client's
/// registers the service uses, puts the case's in their place and the
/// frame where it goes, and calls the service. EBX is 1 when the
/// registers came back as they were and the client's are what the case
/// expects. The client's registers and the status are put back before
/// the IRETD, which they are the frame of.
fn simulate_iret_level0(case: &IretCase) -> Vec<u8> {
    level0_code(|a| {
        let mut fail = a.create_label();
        let mut restore = a.create_label();
        a.push(ebp)?;
        a.push(esi)?;
        a.push(edi)?;
        a.int(0x20)?;
        a.dd(&[0x0001_0001])?; // Get_Cur_VM_Handle
        a.mov(edx, ebx)?;
        a.mov(edi, dword_ptr(edx + 8))?; // CB_Client_Pointer
        a.push(dword_ptr(edx))?; // CB_VM_Status
        for field in [0x24, 0x28, 0x2C, 0x30, 0x34] {
            a.push(dword_ptr(edi + field))?;
        }
        for (i, &word) in case.frame.iter().enumerate() {
            let offset = 2 * i as u32;
            match case.frame_at {
                FrameAt::Linear(at) => a.mov(word_ptr(at + offset), word as u32)?,
                FrameAt::Tib(at) => a.mov(word_ptr(at + offset).fs(), word as u32)?,
            }
        }
        a.mov(dword_ptr(edx), case.status)?;
        a.mov(dword_ptr(edi + 0x34), case.ss as u32)?;
        a.mov(dword_ptr(edi + 0x30), case.esp)?;
        a.mov(dword_ptr(edi + 0x2C), case.eflags)?;
        a.mov(dword_ptr(edi + 0x24), 0xCCCC_CCCCu32)?;
        a.mov(dword_ptr(edi + 0x28), 0)?;
        a.mov(eax, 0x1111_1111)?;
        a.mov(ebx, 0x3333_3333)?;
        a.mov(ecx, 0x2222_2222)?;
        a.mov(esi, 0x4444_4444)?;
        a.mov(ebp, 0x5555_5555)?;
        a.int(0x20)?;
        a.dd(&[0x0001_0047])?; // Simulate_Iret
        // EDX and EDI are checked by what follows using them.
        for (reg, value) in [
            (eax, 0x1111_1111u32),
            (ebx, 0x3333_3333),
            (ecx, 0x2222_2222),
            (esi, 0x4444_4444),
            (ebp, 0x5555_5555),
        ] {
            a.cmp(reg, value)?;
            a.jne(fail)?;
        }
        let (client_eip, client_cs, client_eflags, client_esp) = case.expected;
        a.cmp(dword_ptr(edi + 0x24), client_eip)?;
        a.jne(fail)?;
        a.cmp(word_ptr(edi + 0x28), client_cs as u32)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(edi + 0x2C), client_eflags)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(edi + 0x30), client_esp)?;
        a.jne(fail)?;
        a.mov(eax, 1)?;
        a.jmp(restore)?;
        a.set_label(&mut fail)?;
        a.xor(eax, eax)?;
        a.set_label(&mut restore)?;
        for field in [0x34, 0x30, 0x2C, 0x28, 0x24] {
            a.pop(dword_ptr(edi + field))?;
        }
        a.pop(dword_ptr(edx))?;
        a.mov(ebx, eax)?;
        a.pop(edi)?;
        a.pop(esi)?;
        a.pop(ebp)?;
        a.iretd()
    })
}

/// Simulate_Iret for a VM in V86 mode (CB_VM_Status without
/// VMStat_PM_Exec): it pops IP, CS and FLAGS from the VM's memory at
/// SS * 16 + SP, the upper halves of Client_EIP and Client_ESP stay, and
/// the flags are the popped word with NT and IOPL clear and VM set.
#[test]
fn simulate_iret_pops_a_v86_frame() {
    let case = IretCase {
        status: 0,
        ss: 0x0040,
        esp: 0x1234_00F0,
        eflags: 0x0004_0000,
        frame: &[0x1234, 0x5678, 0x7202],
        frame_at: FrameAt::Linear(ICA),
        expected: (0xCCCC_1234, 0x5678, 0x0002_0202, 0x1234_00F6),
    };
    let (code, text) = run_through_gate_28h("simulate_iret_v86", &simulate_iret_level0(&case));
    assert_eq!(code, 1, "{}", text);
}

/// Simulate_Iret for a 16-bit protected-mode client (VMStat_PM_Exec
/// alone): three words at SS:SP through the client's selector, Client_EIP
/// the popped IP and Client_ESP SP + 6, zero-extended; only the low word
/// of Client_EFlags comes from the frame. The interrupt flag goes from
/// set to clear as the frame has it.
#[test]
fn simulate_iret_pops_a_16_bit_frame() {
    let case = IretCase {
        status: 0x60,
        ss: 0x013F,
        esp: 0x1234_0000 | ICA,
        eflags: 0x0004_0202,
        frame: &[0x1234, 0x0137, 0x0046],
        frame_at: FrameAt::Linear(ICA),
        expected: (0x1234, 0x0137, 0x0004_0046, ICA + 6),
    };
    let (code, text) = run_through_gate_28h("simulate_iret_pm16", &simulate_iret_level0(&case));
    assert_eq!(code, 1, "{}", text);
}

/// A frame that turns the client's interrupt flag on: Simulate_Iret
/// writes the flags with it off and turns it on through Enable_VM_Ints,
/// so the client has it on afterwards.
#[test]
fn simulate_iret_enables_the_vm_s_interrupts() {
    let case = IretCase {
        status: 0x60,
        ss: 0x013F,
        esp: ICA,
        eflags: 0x0004_0002,
        frame: &[0x1234, 0x0137, 0x0203],
        frame_at: FrameAt::Linear(ICA),
        expected: (0x1234, 0x0137, 0x0004_0203, ICA + 6),
    };
    let (code, text) = run_through_gate_28h("simulate_iret_sti", &simulate_iret_level0(&case));
    assert_eq!(code, 1, "{}", text);
}

/// Simulate_Iret for a 32-bit client (VMStat_PM_Use32) on a stack
/// segment above 64K: three dwords at SS:ESP, CS and the flags the low
/// words of theirs, Client_ESP 12 bytes on. The interrupt flag goes from
/// set to clear as the frame has it.
#[test]
fn simulate_iret_pops_a_32_bit_frame() {
    let case = IretCase {
        status: 0xE0,
        ss: 0x013F,
        esp: ICA,
        eflags: 0x0004_0202,
        frame: &[0x4321, 0x8765, 0x0137, 0xFFFF, 0x0046, 0xFFFF],
        frame_at: FrameAt::Linear(ICA),
        expected: (0x8765_4321, 0x0137, 0x0004_0046, ICA + 12),
    };
    let (code, text) = run_through_gate_28h("simulate_iret_pm32", &simulate_iret_level0(&case));
    assert_eq!(code, 1, "{}", text);
}

/// Simulate_Iret in VxD nested execution (VMStat_VxD_Exec) pops a 32-bit
/// frame too, and on a stack segment of 64K or less (the TIB's, 4K) at
/// SP: ESP's upper half doesn't count.
#[test]
fn simulate_iret_pops_a_32_bit_frame_at_sp_in_a_small_segment() {
    let case = IretCase {
        status: 0x160,
        ss: 0x0147,
        esp: 0xABCD_0FE0,
        eflags: 0x0004_0202,
        frame: &[0x5678, 0x0000, 0x0137, 0x0000, 0x0202, 0x0000],
        frame_at: FrameAt::Tib(0xFE0),
        expected: (0x5678, 0x0137, 0x0004_0202, 0x0FEC),
    };
    let (code, text) = run_through_gate_28h("simulate_iret_vxd", &simulate_iret_level0(&case));
    assert_eq!(code, 1, "{}", text);
}

/// A 32-bit frame that turns the client's interrupt flag on goes through
/// the same flags handling as a 16-bit one: the flags are written with IF
/// off and Enable_VM_Ints turns it on.
#[test]
fn simulate_iret_enables_the_vm_s_interrupts_from_a_32_bit_frame() {
    let case = IretCase {
        status: 0xE0,
        ss: 0x013F,
        esp: ICA,
        eflags: 0x0004_0002,
        frame: &[0x4321, 0x8765, 0x0137, 0xFFFF, 0x0203, 0xFFFF],
        frame_at: FrameAt::Linear(ICA),
        expected: (0x8765_4321, 0x0137, 0x0004_0203, ICA + 12),
    };
    let (code, text) = run_through_gate_28h("simulate_iret_pm32_sti", &simulate_iret_level0(&case));
    assert_eq!(code, 1, "{}", text);
}

/// The client register structure is the frame of the interrupt that
/// brought the program to level 0, so Simulate_Iret there changes where
/// the level 0 code's IRETD goes: the program pushes an IRET frame to a
/// place of its own and raises the interrupt, and the level 0 code calls
/// Simulate_Iret and returns. The frame is a 32-bit one, so the level 0
/// code sets VMStat_PM_Use32 for the call: the system VM's status, as on
/// Windows 98 SE, is a 16-bit client's. The program goes on at its place,
/// with its stack as before the frame.
#[test]
fn simulate_iret_changes_where_level_0_code_returns_to() {
    let level0 = level0_code(|a| {
        a.push(ebx)?;
        a.int(0x20)?;
        a.dd(&[0x0001_0001])?; // Get_Cur_VM_Handle
        a.or(dword_ptr(ebx), 0x80)?; // VMStat_PM_Use32
        a.int(0x20)?;
        a.dd(&[0x0001_0047])?; // Simulate_Iret
        a.and(dword_ptr(ebx), !0x80)?;
        a.pop(ebx)?;
        a.iretd()
    });
    let program = gate_28h_program_calling(&level0, |a| {
        let mut setup = a.create_label();
        let mut done = a.create_label();
        a.xor(ebx, ebx)?;
        a.mov(esi, esp)?;
        a.pushfd()?;
        a.push(cs)?;
        // The frame's EIP, the CALL's return address: the code after it.
        a.call(setup)?;
        a.cmp(esp, esi)?;
        a.jne(done)?;
        a.mov(ebx, 1)?;
        a.jmp(done)?;
        a.set_label(&mut setup)?;
        a.int(5)?;
        // Back here, the frame unused.
        a.add(esp, 12)?;
        a.set_label(&mut done)?;
        a.nop()
    });
    let (code, text) = run("simulate_iret_return", program);
    assert_eq!(code, 1, "{}", text);
}

/// The VM's status, read through Get_Cur_VM_Handle and CB_VM_Status, is
/// the one Windows 98 SE's system VM has while a Win32 program runs, as a
/// probe read it there: 1A62h, VMStat_PM_Exec and VMStat_PM_App set and
/// VMStat_PM_Use32 clear.
#[test]
fn the_vm_s_status_is_windows_98_s_system_vm_s() {
    let level0 = level0_code(|a| {
        a.int(0x20)?;
        a.dd(&[0x0001_0001])?; // Get_Cur_VM_Handle
        a.cmp(dword_ptr(ebx), 0x1A62)?;
        a.sete(bl)?;
        a.iretd()
    });
    let (code, text) = run_through_gate_28h("vm_status", &level0);
    assert_eq!(code, 1, "{}", text);
}

/// A VxDJmp to a service VMM runs as guest code, Get_Cur_VM_Handle,
/// jumps to it, so that it returns to the caller of the code that made
/// the VxDJmp, with EBX the VM's handle: a control block whose status
/// has VMStat_PM_Exec. Coming back after the dword instead clears EBX.
#[test]
fn a_vxd_jmp_to_a_guest_code_service_returns_to_the_caller_s_caller() {
    let level0 = level0_code(|a| {
        let mut jumper = a.create_label();
        let mut done = a.create_label();
        a.push(esi)?;
        a.push(edi)?;
        a.mov(edi, esp)?;
        a.call(jumper)?;
        a.mov(eax, ebx)?;
        a.xor(ebx, ebx)?;
        a.cmp(esp, edi)?;
        a.jne(done)?;
        a.test(eax, eax)?;
        a.jz(done)?;
        a.test(byte_ptr(eax), 0x20)?;
        a.jz(done)?;
        a.mov(ebx, 1)?;
        a.set_label(&mut done)?;
        a.pop(edi)?;
        a.pop(esi)?;
        a.iretd()?;
        a.set_label(&mut jumper)?;
        a.int(0x20)?;
        a.dd(&[0x0001_8001])?; // VxDJmp Get_Cur_VM_Handle
        a.xor(ebx, ebx)?;
        a.ret()
    });
    let (code, text) = run_through_gate_28h("vxd_jmp_guest_service", &level0);
    assert_eq!(code, 1, "{}", text);
}

/// INT 20h for a VMM service goes through VMM's service table, as on
/// Windows 98, where VMM rewrites the INT 20h into a call through it: a
/// program that replaces the entry of VMM_GetDDBList, which the built-in
/// Windows runs in Rust, with a hook of its own gets its hook called,
/// and once it puts the entry back, the service again. The hook returns
/// 12345678h; the service returns VMM's DDB.
#[test]
fn a_hook_in_vmm_s_service_table_is_called() {
    let level0 = level0_code(|a| {
        let mut get_hook = a.create_label();
        let mut done = a.create_label();
        a.push(esi)?;
        a.push(edi)?;
        a.xor(ebx, ebx)?;
        // The hook's address, which the CALL pushes.
        a.call(get_hook)?;
        a.mov(eax, 0x1234_5678)?;
        a.ret()?;
        a.set_label(&mut get_hook)?;
        a.pop(edx)?;
        a.int(0x20)?;
        a.dd(&[0x0001_013F])?; // VMM_GetDDBList
        a.mov(esi, eax)?; // VMM's DDB
        a.mov(edi, dword_ptr(eax + 0x30))?; // DDB_Service_Table_Ptr
        a.add(edi, 4 * 0x13F)?;
        a.push(dword_ptr(edi))?;
        a.mov(dword_ptr(edi), edx)?;
        a.int(0x20)?;
        a.dd(&[0x0001_013F])?;
        a.pop(dword_ptr(edi))?;
        a.cmp(eax, 0x1234_5678)?;
        a.jne(done)?;
        a.int(0x20)?;
        a.dd(&[0x0001_013F])?;
        a.cmp(eax, esi)?;
        a.jne(done)?;
        a.mov(ebx, 1)?;
        a.set_label(&mut done)?;
        a.pop(edi)?;
        a.pop(esi)?;
        a.iretd()
    });
    let (code, text) = run_through_gate_28h("vmm_table_hook", &level0);
    assert_eq!(code, 1, "{}", text);
}

/// Level 0 code assembled by `f`, which may jump only within itself.
fn level0_code(f: impl FnOnce(&mut CodeAssembler) -> Result<(), IcedError>) -> Vec<u8> {
    let mut a = CodeAssembler::new(32).unwrap();
    f(&mut a).unwrap();
    a.assemble(0).unwrap()
}

/// Run `level0` at level 0 (`gate_28h_program`).
fn run_through_gate_28h(name: &str, level0: &[u8]) -> (u8, String) {
    run(name, gate_28h_program(level0))
}

/// A program that runs `level0` at level 0, as SafeDisc 2.30 does: at 30h
/// of the data section, through a gate of level 3 for vector 5 with
/// selector 28h. The program ends with EBX's bit 0 after it returns.
fn gate_28h_program(level0: &[u8]) -> Vec<u8> {
    gate_28h_program_calling(level0, |a| {
        a.xor(ebx, ebx)?;
        a.int(5)
    })
}

/// `gate_28h_program` with `call` raising vector 5, which sets EBX.
fn gate_28h_program_calling(
    level0: &[u8],
    call: impl FnOnce(&mut CodeAssembler) -> Result<(), IcedError>,
) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["ExitProcess"])];
    let mut data = vec![0u8; 0x30 + level0.len().max(0x10)];
    data[0x30..0x30 + level0.len()].copy_from_slice(level0);
    program(BASE, false, imports, &data, |a, l| {
        // The IDT's base, from SIDT's 6 bytes at 0, and vector 5's
        // gate, kept at 10h.
        a.sidt(ptr(l.at(0)))?;
        a.mov(esi, dword_ptr(l.at(2)))?;
        a.add(esi, 5 * 8)?;
        a.mov(eax, dword_ptr(esi))?;
        a.mov(dword_ptr(l.at(0x10)), eax)?;
        a.mov(eax, dword_ptr(esi + 4))?;
        a.mov(dword_ptr(l.at(0x14)), eax)?;
        // A 32-bit interrupt gate of level 3 to the code at 30h,
        // selector 28h.
        a.mov(eax, l.at(0x30) as u32)?;
        a.mov(word_ptr(esi), ax)?;
        a.mov(word_ptr(esi + 2), 0x28)?;
        a.mov(word_ptr(esi + 4), 0xEE00)?;
        a.shr(eax, 16)?;
        a.mov(word_ptr(esi + 6), ax)?;
        // ESI, which has the gate's address, stays as it is.
        a.push(esi)?;
        call(a)?;
        a.pop(esi)?;
        // Put the gate back.
        a.mov(eax, dword_ptr(l.at(0x10)))?;
        a.mov(dword_ptr(esi), eax)?;
        a.mov(eax, dword_ptr(l.at(0x14)))?;
        a.mov(dword_ptr(esi + 4), eax)?;
        a.and(ebx, 1)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    })
}

/// C.DLL, whose entry point returns FALSE, and exports F.
fn dll_c() -> Vec<u8> {
    let main = |a: &mut CodeAssembler, _: &Layout| {
        a.xor(eax, eax)?;
        a.ret_1(12)
    };
    let f = |a: &mut CodeAssembler, _: &Layout| a.ret();
    module_image(
        DLL_BASE,
        Some("C.DLL"),
        &[],
        &[0; 4],
        &[("", &main), ("F", &f)],
        &[],
    )
}

#[test]
fn a_dll_whose_entry_point_fails_is_not_loaded() {
    let names: &[&str] = &["LoadLibraryA", "GetLastError", "GetModuleHandleA"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let main = |a: &mut CodeAssembler, l: &Layout| {
        a.xor(ebx, ebx)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.test(eax, eax)?;
        check(a, false, 0)?;
        a.call(l.import(1))?;
        a.cmp(eax, 1114)?;
        check(a, false, 1)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(2))?;
        a.test(eax, eax)?;
        check(a, false, 2)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, b"C.DLL\0", &[("", &main)], &[]);
    let (code, _) = run_files("dll_fails", &[("T.EXE", exe), ("C.DLL", dll_c())]);
    assert_eq!(code, 7, "the checks that failed: {:03b}", !code & 7);

    // One the program imports ends it before it starts.
    let imports: &[(&str, &[&str])] = &[("C.DLL", &["F"])];
    let main = |a: &mut CodeAssembler, _: &Layout| {
        a.mov(eax, 0x2A)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, &[0; 4], &[("", &main)], &[]);
    let (code, text) = run_files("dll_fails_static", &[("T.EXE", exe), ("C.DLL", dll_c())]);
    assert_eq!(code, 0xFF);
    assert!(
        text.contains("Initialization of the dynamic link library C:\\C.DLL failed"),
        "{}",
        text
    );
}

/// MSVCRT.DLL loaded by a program that doesn't import it, as Windows 98
/// SE does it: LoadLibrary counts, the last FreeLibrary takes it out of the
/// process, so that GetModuleHandle, GetProcAddress and FreeLibrary fail
/// for it, and the next load starts the C runtime again (rand's seed).
#[test]
fn a_program_loads_and_frees_msvcrt_without_importing_it() {
    let names: &[&str] = &[
        "LoadLibraryA",
        "GetProcAddress",
        "FreeLibrary",
        "GetModuleHandleA",
        "GetLastError",
        "SetUnhandledExceptionFilter",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let data = b"MSVCRT.DLL\0strlen\0srand\0rand\0";
    const NAME: u32 = 0;
    const STRLEN: u32 = 11;
    const SRAND: u32 = 18;
    const RAND: u32 = 24;
    let main = |a: &mut CodeAssembler, l: &Layout| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.xor(ebx, ebx)?;
        a.push(l.at(NAME) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.test(eax, eax)?;
        check(a, false, 0)?;
        // Loaded, and known by its name.
        a.push(l.at(NAME) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.mov(esi, eax)?;
        a.push(l.at(NAME) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.cmp(eax, esi)?;
        check(a, false, 1)?;
        // A function of it works.
        a.push(l.at(STRLEN) as i32)?;
        a.push(esi)?;
        a.call(f("GetProcAddress"))?;
        a.push(l.at(STRLEN) as i32)?;
        a.call(eax)?;
        a.add(esp, 4)?;
        a.cmp(eax, 6)?;
        check(a, false, 2)?;
        // Two references, the same module.
        a.push(l.at(NAME) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.cmp(eax, esi)?;
        check(a, false, 3)?;
        a.push(esi)?;
        a.call(f("FreeLibrary"))?;
        a.push(l.at(NAME) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.cmp(eax, esi)?;
        check(a, false, 4)?;
        // A seed for the state that the last free ends.
        a.push(l.at(SRAND) as i32)?;
        a.push(esi)?;
        a.call(f("GetProcAddress"))?;
        a.push(5)?;
        a.call(eax)?;
        a.add(esp, 4)?;
        a.push(esi)?;
        a.call(f("FreeLibrary"))?;
        a.push(l.at(NAME) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.mov(edi, eax)?;
        // The C++ filter it set went with it.
        a.push(0)?;
        a.call(f("SetUnhandledExceptionFilter"))?;
        a.or(eax, edi)?;
        check(a, false, 5)?;
        // The handle is no longer one: ERROR_INVALID_HANDLE.
        let mut wrong = a.create_label();
        a.push(l.at(STRLEN) as i32)?;
        a.push(esi)?;
        a.call(f("GetProcAddress"))?;
        a.mov(edi, eax)?;
        a.call(f("GetLastError"))?;
        a.cmp(eax, 6)?;
        a.jne(wrong)?;
        a.push(esi)?;
        a.call(f("FreeLibrary"))?;
        a.or(edi, eax)?;
        a.set_label(&mut wrong)?;
        check(a, false, 6)?;
        // Loaded again, seeded with 1 as a new runtime is.
        a.push(l.at(NAME) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.push(l.at(RAND) as i32)?;
        a.push(eax)?;
        a.call(f("GetProcAddress"))?;
        a.call(eax)?;
        a.cmp(eax, 41)?;
        check(a, false, 7)?;
        // All bits set is also the exit code of a program that faults, as
        // this one does on a NULL from GetProcAddress.
        a.mov(eax, ebx)?;
        a.xor(eax, 0x55)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, data, &[("", &main)], &[]);
    let (code, text) = run_files("load_msvcrt", &[("T.EXE", exe)]);
    assert_eq!(
        code ^ 0x55,
        0xFF,
        "the checks that failed: {:08b}, {}",
        !(code ^ 0x55),
        text
    );
}

/// MSVCRT's run-time type information and `exception`, as Visual C++ 6's
/// MSVCRT.DLL has them (the values a probe read on it): type_info::name
/// undecorates the type's name once and keeps it, __RTtypeid and
/// __RTDynamicCast follow the object's complete object locator, the
/// exception constructor keeps a copy of its message for what(), with
/// the vtable the DLL exports, and __unDName undecorates a function, but
/// returns 0 without an allocator, even with a buffer.
#[test]
fn msvcrt_has_rtti_and_the_exception_class() {
    let crt: &[&str] = &[
        "?name@type_info@@QBEPBDXZ",
        "__RTtypeid",
        "__RTDynamicCast",
        "??0exception@@QAE@ABQBD@Z",
        "?what@exception@@UBEPBDXZ",
        "??_7exception@@6B@",
        "__unDName",
        "strcmp",
        "malloc",
        "free",
    ];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.DLL", crt)];
    let mut data = vec![0; 0x160];
    put(&mut data, 0x00, b"?f@@YAXH@Z\0");
    put(&mut data, 0x10, b"void __cdecl f(int)\0");
    put(&mut data, 0x30, b"class T<int>\0");
    put(&mut data, 0x40, b"hello\0");
    // Type descriptors: no vtable, an empty cache, the decorated name.
    put(&mut data, 0xA8, b".?AV?$T@H@@\0");
    put(&mut data, 0xC0, b".?AVD@@\0");
    put(&mut data, 0xD0, b".?AVB@@\0");
    put(&mut data, 0xE0, b".?AVU@@\0");
    // D derives from B: the base class descriptors of D and B (the type,
    // the bases it contains, where it is (0, -1, 0), its attributes) at
    // E8h and 100h, their array at 118h, the hierarchy at 120h, the
    // locator at 130h, D's vtable at 148h after a pointer to the locator,
    // and a D at 150h. The program fills in the pointers.
    put(&mut data, 0xEC, &1u32.to_le_bytes());
    put(&mut data, 0xF4, &u32::MAX.to_le_bytes());
    put(&mut data, 0x10C, &u32::MAX.to_le_bytes());
    put(&mut data, 0x128, &2u32.to_le_bytes());
    const TD_T: u32 = 0xA0;
    const TD_D: u32 = 0xB8;
    const TD_B: u32 = 0xC8;
    const TD_U: u32 = 0xD8;
    const OBJECT: u32 = 0x150;
    let pointers: &[(u32, u32)] = &[
        (0xE8, TD_D),
        (0x100, TD_B),
        (0x118, 0xE8),
        (0x11C, 0x100),
        (0x12C, 0x118),
        (0x13C, TD_D),
        (0x140, 0x120),
        (0x144, 0x130),
        (OBJECT, 0x148),
        (0x48, 0x40),
    ];
    let exe = program(BASE, false, imports, &data, |a, l| {
        use Arg::I;
        let c = |name: &str| l.import(crt.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| I(l.at(offset) as u32);
        for &(offset, to) in pointers {
            a.mov(dword_ptr(l.at(offset)), l.at(to) as i32)?;
        }
        a.xor(ebx, ebx)?;
        // The name, then the same pointer again.
        a.mov(ecx, l.at(TD_T) as u32)?;
        a.call(c("?name@type_info@@QBEPBDXZ"))?;
        a.mov(esi, eax)?;
        call_with(a, c("strcmp"), &[Arg::Esi, at(0x30)])?;
        a.add(esp, 8)?;
        a.test(eax, eax)?;
        check(a, false, 0)?;
        a.mov(ecx, l.at(TD_T) as u32)?;
        a.call(c("?name@type_info@@QBEPBDXZ"))?;
        a.cmp(eax, esi)?;
        check(a, false, 1)?;
        // typeid of the D, and casts of it from B to D and to U.
        call_with(a, c("__RTtypeid"), &[at(OBJECT)])?;
        a.add(esp, 4)?;
        a.cmp(eax, l.at(TD_D) as u32)?;
        check(a, false, 2)?;
        let cast = |to: u32| [at(OBJECT), I(0), at(TD_B), at(to), I(0)];
        call_with(a, c("__RTDynamicCast"), &cast(TD_D))?;
        a.add(esp, 20)?;
        a.cmp(eax, l.at(OBJECT) as u32)?;
        check(a, false, 3)?;
        call_with(a, c("__RTDynamicCast"), &cast(TD_U))?;
        a.add(esp, 20)?;
        a.test(eax, eax)?;
        check(a, false, 4)?;
        // exception("hello"): what() and the vtable.
        a.mov(ecx, l.at(0x50) as u32)?;
        call_with(a, c("??0exception@@QAE@ABQBD@Z"), &[at(0x48)])?;
        a.mov(ecx, l.at(0x50) as u32)?;
        a.call(c("?what@exception@@UBEPBDXZ"))?;
        a.mov(esi, eax)?;
        call_with(a, c("strcmp"), &[Arg::Esi, at(0x40)])?;
        a.add(esp, 8)?;
        a.test(eax, eax)?;
        check(a, false, 5)?;
        a.mov(eax, c("??_7exception@@6B@"))?;
        a.cmp(eax, dword_ptr(l.at(0x50)))?;
        check(a, false, 6)?;
        // __unDName(buffer, name, 64, NULL, NULL, 0) is 0, then
        // __unDName(buffer, name, 64, malloc, free, 0) the buffer.
        call_with(
            a,
            c("__unDName"),
            &[at(0x60), at(0x00), I(64), I(0), I(0), I(0)],
        )?;
        a.add(esp, 24)?;
        a.mov(edi, eax)?;
        a.push(0)?;
        a.push(c("free"))?;
        a.push(c("malloc"))?;
        a.push(64)?;
        a.push(l.at(0x00) as i32)?;
        a.push(l.at(0x60) as i32)?;
        a.call(c("__unDName"))?;
        a.add(esp, 24)?;
        call_with(a, c("strcmp"), &[at(0x60), at(0x10)])?;
        a.add(esp, 8)?;
        a.or(eax, edi)?;
        check(a, false, 7)?;
        a.mov(eax, ebx)?;
        a.xor(eax, 0x55)?;
        a.ret()
    });
    let (code, text) = run_files("msvcrt_rtti", &[("T.EXE", exe)]);
    assert_eq!(
        code ^ 0x55,
        0xFF,
        "the checks that failed: {:08b}, {}",
        !(code ^ 0x55),
        text
    );
}

/// The MSVCRT functions Visual C++ 6's MSVCP60, MSVCIRT and MFC42 import,
/// with the values a probe read on Visual C++ 6's MSVCRT.DLL: _Getdays'
/// names, _Strftime with the "C" locale's long date (whose "dd" keeps its
/// zero, '#' or not), __crtCompareStringA with a count past the string's
/// end, _ismbcdigit and _ismbcspace of a byte (its class bit) and of
/// code page 932's full-width digit and space (0, as the built-in
/// KERNEL32 has no types for them, #919), the descriptors' table and its
/// bad entry, a longjmp out of a C++ frame whose objects
/// __CxxLongjmpUnwind destroys, and malloc after _set_new_handler.
#[test]
fn msvcrt_has_what_msvcp60_msvcirt_and_mfc42_import() {
    let crt: &[&str] = &[
        "_Getdays",
        "_Strftime",
        "__crtCompareStringA",
        "_ismbcdigit",
        "_ismbcspace",
        "_setmbcp",
        "__pioinfo",
        "__badioinfo",
        "_get_osfhandle",
        "_set_new_handler",
        "malloc",
        "strcmp",
        "_setjmp3",
        "longjmp",
        "__CxxLongjmpUnwind",
    ];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.DLL", crt)];
    let mut data = vec![0; 0x1A0];
    put(
        &mut data,
        0x00,
        b":Sun:Sunday:Mon:Monday:Tue:Tuesday:Wed:Wednesday:Thu:Thursday:Fri:Friday:Sat:Saturday\0",
    );
    put(&mut data, 0x60, b"%#x\0");
    put(&mut data, 0x68, b"Wednesday, January 02, 1980\0");
    put(&mut data, 0x88, b"abc\0");
    put(&mut data, 0x90, b"ABC\0");
    // 2 Jan 1980, 00:03:05, a Wednesday.
    let tm: Vec<u8> = [5u32, 3, 0, 2, 0, 80, 3, 1, 0]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    put(&mut data, 0xA0, &tm);
    // A C++ function's frame at D0h in state 1, its FuncInfo at E0h with
    // two states, and the unwind map at 100h: state 1 destroys with the
    // code at 118h (adds 10h to the counter at C8h) and goes to state 0,
    // which destroys with the code at 110h (adds 1) and goes to -1. The
    // program fills in the addresses.
    const COUNTER: u32 = 0xC8;
    const FRAME: u32 = 0xD0;
    const BUFFER: u32 = 0x120;
    put(&mut data, 0xE0, &[0x20, 0x05, 0x93, 0x19, 2, 0, 0, 0]);
    put(&mut data, 0x100, &u32::MAX.to_le_bytes());
    put(&mut data, 0x110, &[0xFF, 0x05, 0, 0, 0, 0, 0xC3]);
    put(&mut data, 0x118, &[0x83, 0x05, 0, 0, 0, 0, 0x10, 0xC3]);
    let pointers: &[(u32, u32)] = &[
        (0xE8, 0x100),
        (0x104, 0x110),
        (0x10C, 0x118),
        (0x112, COUNTER),
        (0x11A, COUNTER),
    ];
    let exe = program(BASE, false, imports, &data, |a, l| {
        use Arg::I;
        let c = |name: &str| l.import(crt.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| I(l.at(offset) as u32);
        for &(offset, to) in pointers {
            a.mov(dword_ptr(l.at(offset)), l.at(to) as i32)?;
        }
        a.xor(ebx, ebx)?;
        // _Getdays.
        a.call(c("_Getdays"))?;
        a.mov(esi, eax)?;
        call_with(a, c("strcmp"), &[Arg::Esi, at(0x00)])?;
        a.add(esp, 8)?;
        a.test(eax, eax)?;
        check(a, false, 0)?;
        // _Strftime(buffer, 64, "%#x", tm, NULL): 27 and the long date.
        call_with(
            a,
            c("_Strftime"),
            &[at(0x160), I(64), at(0x60), at(0xA0), I(0)],
        )?;
        a.add(esp, 20)?;
        a.mov(edi, eax)?;
        call_with(a, c("strcmp"), &[at(0x160), at(0x68)])?;
        a.add(esp, 8)?;
        a.sub(edi, 27)?;
        a.or(eax, edi)?;
        check(a, false, 1)?;
        // "abc" (a count of 9) and "ABC", case ignored: equal.
        call_with(
            a,
            c("__crtCompareStringA"),
            &[I(0x409), I(1), at(0x88), I(9), at(0x90), I(u32::MAX), I(0)],
        )?;
        a.add(esp, 28)?;
        a.cmp(eax, 2)?;
        check(a, false, 2)?;
        // '7' is a digit (4), ' ' a space (8). In code page 932 the
        // full-width digit 0x824F and space 0x8140 give 0 (and
        // _setmbcp 0).
        call_with(a, c("_ismbcdigit"), &[I(0x37)])?;
        a.add(esp, 4)?;
        a.mov(esi, eax)?;
        call_with(a, c("_ismbcspace"), &[I(0x20)])?;
        a.add(esp, 4)?;
        a.add(esi, eax)?;
        call_with(a, c("_setmbcp"), &[I(932)])?;
        a.add(esp, 4)?;
        a.add(esi, eax)?;
        call_with(a, c("_ismbcdigit"), &[I(0x824F)])?;
        a.add(esp, 4)?;
        a.add(esi, eax)?;
        call_with(a, c("_ismbcspace"), &[I(0x8140)])?;
        a.add(esp, 4)?;
        a.add(eax, esi)?;
        a.cmp(eax, 12)?;
        check(a, false, 3)?;
        // stdout's handle in the first block, as _get_osfhandle has it.
        a.mov(eax, c("__pioinfo"))?;
        a.mov(eax, dword_ptr(eax))?;
        a.mov(esi, dword_ptr(eax + 36))?;
        call_with(a, c("_get_osfhandle"), &[I(1)])?;
        a.add(esp, 4)?;
        a.cmp(eax, esi)?;
        check(a, false, 4)?;
        // malloc works after _set_new_handler.
        call_with(a, c("_set_new_handler"), &[I(0)])?;
        a.add(esp, 4)?;
        call_with(a, c("malloc"), &[I(16)])?;
        a.add(esp, 4)?;
        a.test(eax, eax)?;
        check(a, true, 5)?;
        // In the frame: _setjmp3(buffer, 3, __CxxLongjmpUnwind, -1,
        // FuncInfo), then longjmp(buffer, 7), which destroys both objects.
        let mut back = a.create_label();
        a.mov(eax, dword_ptr(0u64).fs())?;
        a.mov(dword_ptr(l.at(FRAME)), eax)?;
        a.mov(dword_ptr(l.at(FRAME + 8)), 1)?;
        a.mov(eax, l.at(FRAME) as u32)?;
        a.mov(dword_ptr(0u64).fs(), eax)?;
        a.push(l.at(0xE0) as i32)?;
        a.push(-1)?;
        a.push(c("__CxxLongjmpUnwind"))?;
        a.push(3)?;
        a.push(l.at(BUFFER) as i32)?;
        a.call(c("_setjmp3"))?;
        a.add(esp, 20)?;
        a.cmp(eax, 7)?;
        a.je(back)?;
        call_with(a, c("longjmp"), &[at(BUFFER), I(7)])?;
        a.int3()?;
        a.set_label(&mut back)?;
        a.mov(eax, dword_ptr(l.at(FRAME)))?;
        a.mov(dword_ptr(0u64).fs(), eax)?;
        a.cmp(dword_ptr(l.at(COUNTER)), 0x11)?;
        check(a, false, 6)?;
        // The frame left in state -1; the bad entry's handle is -1.
        a.mov(eax, c("__badioinfo"))?;
        a.mov(eax, dword_ptr(eax))?;
        a.and(eax, dword_ptr(l.at(FRAME + 8)))?;
        a.cmp(eax, -1)?;
        check(a, false, 7)?;
        a.mov(eax, ebx)?;
        a.xor(eax, 0x55)?;
        a.ret()
    });
    let (code, text) = run_files("msvcrt_msvcp60", &[("T.EXE", exe)]);
    assert_eq!(
        code ^ 0x55,
        0xFF,
        "the checks that failed: {:08b}, {}",
        !(code ^ 0x55),
        text
    );
}

/// wcsftime as MSVCRT 6's: it formats into twice `size` bytes, then
/// mbstowcs makes at most `size` wide characters of the text. "Wed 02"
/// in 4 gives "Wed " with no 0 and 4; in 8 the text and its 0, and 6; in
/// 3 nothing, as 6 bytes leave no room for the 0.
#[test]
fn msvcrt_wcsftime_takes_twice_its_size() {
    let crt: &[&str] = &["wcsftime", "memcmp"];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.DLL", crt)];
    fn wide(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }
    let mut data = vec![0; 0x100];
    put(&mut data, 0x00, &wide("%a %d\0"));
    // 2 Jan 1980, a Wednesday.
    let tm: Vec<u8> = [5u32, 3, 0, 2, 0, 80, 3, 1, 0]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    put(&mut data, 0x20, &tm);
    put(&mut data, 0x50, &wide("xxxxxxxxxxxxxxxx"));
    put(&mut data, 0x70, &wide("xxxxxxxxxxxxxxxx"));
    put(&mut data, 0x90, &wide("xxxxxxxxxxxxxxxx"));
    put(&mut data, 0xB0, &wide("Wed x"));
    put(&mut data, 0xC0, &wide("Wed 02\0"));
    let exe = program(BASE, false, imports, &data, |a, l| {
        use Arg::I;
        let c = |name: &str| l.import(crt.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| I(l.at(offset) as u32);
        a.xor(ebx, ebx)?;
        let cases: &[(u32, u32, u32, u32, u32)] = &[
            // (buffer, size, result, expected text, its bytes)
            (0x50, 4, 4, 0xB0, 10),
            (0x70, 8, 6, 0xC0, 14),
            (0x90, 3, 0, 0, 0),
        ];
        for (i, &(buffer, size, result, expected, len)) in cases.iter().enumerate() {
            let bit = 2 * i as u32;
            call_with(a, c("wcsftime"), &[at(buffer), I(size), at(0x00), at(0x20)])?;
            a.add(esp, 16)?;
            a.cmp(eax, result)?;
            check(a, false, bit)?;
            if len != 0 {
                call_with(a, c("memcmp"), &[at(buffer), at(expected), I(len)])?;
                a.add(esp, 12)?;
                a.test(eax, eax)?;
                check(a, false, bit + 1)?;
            } else {
                // Nothing written.
                a.cmp(dword_ptr(l.at(buffer)), 0x0078_0078)?;
                check(a, false, bit + 1)?;
            }
        }
        a.mov(eax, ebx)?;
        a.xor(eax, 0x55)?;
        a.ret()
    });
    let (code, text) = run_files("msvcrt_wcsftime", &[("T.EXE", exe)]);
    assert_eq!(
        code ^ 0x55,
        0x3F,
        "the checks that failed: {:06b}, {}",
        !(code ^ 0x55) & 0x3F,
        text
    );
}

/// _setjmp3 and _setjmp fill the jump buffer as the probe saw Visual
/// C++ 6's MSVCRT.DLL fill it, in an exception frame at level 1: the
/// frame, a level, the cookie "VC20", the unwind function and up to six
/// words of its data, from the words after the count (0: the frame's
/// level and no function; 2: the given level and function; 3: one word
/// of data; 9: six), the rest of the buffer left as it was. _setjmp
/// writes the frame and its level, and nothing after them. A count of 1
/// takes the frame's level, which MSVCRT 6 reads from 0Ch bytes into
/// the unwind function instead; no compiler passes that count.
#[test]
fn msvcrt_setjmp3_fills_the_jump_buffer() {
    let crt: &[&str] = &["_setjmp3", "_setjmp", "memcmp"];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.DLL", crt)];
    const FRAME: u32 = 0x00;
    const AA: u32 = 0xAAAA_AAAA;
    const VC20: u32 = 0x5643_3230;
    // (count, or None for _setjmp, then the words from Registration on:
    // Registration, TryLevel, Cookie, UnwindFunc, UnwindData[6], and two
    // words after the buffer.)
    let cases: &[(Option<u32>, [u32; 11])] = &[
        (Some(0), [1, VC20, 0, AA, AA, AA, AA, AA, AA, AA, AA]),
        (Some(1), [1, VC20, 0x1111, AA, AA, AA, AA, AA, AA, AA, AA]),
        (
            Some(2),
            [0x2222, VC20, 0x1111, AA, AA, AA, AA, AA, AA, AA, AA],
        ),
        (
            Some(3),
            [0x2222, VC20, 0x1111, 0x3333, AA, AA, AA, AA, AA, AA, AA],
        ),
        (
            Some(9),
            [
                0x2222, VC20, 0x1111, 0x3333, 0x4444, 0x5555, 0x6666, 0x7777, 0x8888, AA, AA,
            ],
        ),
        (None, [1, AA, AA, AA, AA, AA, AA, AA, AA, AA, AA]),
    ];
    let buffer = |i: usize| 0x40 + 0x50 * i as u32;
    let expected = |i: usize| 0x300 + 0x30 * i as u32;
    let mut data = vec![0; 0x420];
    // The frame: the next one, its handler, its scope table, level 1.
    put(&mut data, FRAME as usize + 12, &1u32.to_le_bytes());
    for (i, (_, words)) in cases.iter().enumerate() {
        put(&mut data, buffer(i) as usize, &[0xAA; 0x50]);
        let image: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        put(&mut data, expected(i) as usize + 4, &image);
    }
    let exe = program(BASE, false, imports, &data, |a, l| {
        use Arg::I;
        let c = |name: &str| l.import(crt.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| I(l.at(offset) as u32);
        a.xor(ebx, ebx)?;
        a.mov(eax, dword_ptr(0u64).fs())?;
        a.mov(dword_ptr(l.at(FRAME)), eax)?;
        a.mov(eax, l.at(FRAME) as u32)?;
        a.mov(dword_ptr(0u64).fs(), eax)?;
        for (i, &(count, _)) in cases.iter().enumerate() {
            a.mov(dword_ptr(l.at(expected(i))), l.at(FRAME) as i32)?;
            match count {
                Some(count) => {
                    let words = [0x1111, 0x2222, 0x3333, 0x4444, 0x5555, 0x6666, 0x7777];
                    let mut args = vec![at(buffer(i)), I(count)];
                    args.extend(words.iter().chain(&[0x8888, 0x9999]).map(|&w| I(w)));
                    call_with(a, c("_setjmp3"), &args)?;
                    a.add(esp, 4 * args.len() as i32)?;
                }
                None => {
                    call_with(a, c("_setjmp"), &[at(buffer(i))])?;
                    a.add(esp, 4)?;
                }
            }
            call_with(
                a,
                c("memcmp"),
                &[at(buffer(i) + 24), at(expected(i)), I(48)],
            )?;
            a.add(esp, 12)?;
            a.test(eax, eax)?;
            check(a, false, i as u32)?;
        }
        a.mov(eax, dword_ptr(l.at(FRAME)))?;
        a.mov(dword_ptr(0u64).fs(), eax)?;
        a.mov(eax, ebx)?;
        a.xor(eax, 0x55)?;
        a.ret()
    });
    let (code, text) = run_files("msvcrt_setjmp3", &[("T.EXE", exe)]);
    assert_eq!(
        code ^ 0x55,
        0x3F,
        "the checks that failed: {:06b}, {}",
        !(code ^ 0x55) & 0x3F,
        text
    );
}

/// longjmp unwinds the exception frames made after setjmp, as the probe
/// saw Visual C++ 6's MSVCRT.DLL do, even where setjmp was called outside
/// every frame of the program's: the __finally of a frame of
/// _except_handler3's runs once, then setjmp returns the value.
#[test]
fn msvcrt_longjmp_runs_the_finally_blocks_above_setjmp() {
    let crt: &[&str] = &["_setjmp3", "longjmp", "_except_handler3"];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.DLL", crt)];
    const BUFFER: u32 = 0x00;
    const SCOPE: u32 = 0x40;
    const COUNTER: u32 = 0x50;
    const FINALLY: u32 = 0x60;
    let mut data = vec![0; 0x80];
    // The scope table's one entry: no enclosing level, no filter (a
    // __finally), and the block, which adds 1 to the counter.
    put(&mut data, SCOPE as usize, &u32::MAX.to_le_bytes());
    put(&mut data, FINALLY as usize, &[0xFF, 0x05, 0, 0, 0, 0, 0xC3]);
    let exe = program(BASE, false, imports, &data, |a, l| {
        use Arg::I;
        let c = |name: &str| l.import(crt.iter().position(|n| *n == name).unwrap());
        a.xor(ebx, ebx)?;
        a.mov(dword_ptr(l.at(SCOPE + 8)), l.at(FINALLY) as i32)?;
        a.mov(dword_ptr(l.at(FINALLY + 2)), l.at(COUNTER) as i32)?;
        let mut back = a.create_label();
        call_with(a, c("_setjmp3"), &[I(l.at(BUFFER) as u32), I(0)])?;
        a.add(esp, 8)?;
        a.cmp(eax, 9)?;
        a.je(back)?;
        // A frame of _except_handler3's at EBP - 10h, in its __try.
        a.push(ebp)?;
        a.mov(ebp, esp)?;
        a.push(0)?;
        a.push(l.at(SCOPE) as i32)?;
        a.push(c("_except_handler3"))?;
        a.push(dword_ptr(0u64).fs())?;
        a.mov(dword_ptr(0u64).fs(), esp)?;
        a.sub(esp, 8)?;
        call_with(a, c("longjmp"), &[I(l.at(BUFFER) as u32), I(9)])?;
        a.int3()?;
        a.set_label(&mut back)?;
        a.cmp(dword_ptr(l.at(COUNTER)), 1)?;
        check(a, false, 0)?;
        a.mov(eax, ebx)?;
        a.xor(eax, 0x55)?;
        a.ret()
    });
    let (code, text) = run_files("msvcrt_longjmp_seh", &[("T.EXE", exe)]);
    assert_eq!(code ^ 0x55, 1, "the __finally didn't run once: {}", text);
}

/// The last FreeLibrary of MSVCRT.DLL, as a probe measured it on Windows
/// 98 SE. A stream left open isn't flushed and its file stays open, so
/// its handle still works and a load of a file with no sharing fails.
/// The runtime's heap goes: a block malloc gave is free address space
/// after it, and a program that loads, mallocs 256 KB and frees the DLL
/// 600 times neither runs out nor changes the process heap.
#[test]
fn the_last_free_of_msvcrt_takes_its_heap_and_leaves_its_streams() {
    let names: &[&str] = &[
        "LoadLibraryA",
        "GetProcAddress",
        "FreeLibrary",
        "CreateFileA",
        "CloseHandle",
        "GetFileSize",
        "GetLastError",
        "VirtualQuery",
        "GetProcessHeap",
        "HeapAlloc",
        "HeapFree",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let data = b"MSVCRT.DLL\0fopen\0fprintf\0_fileno\0_get_osfhandle\0malloc\0T.TMP\0w\0buffered\0";
    const NAME: u32 = 0;
    const FOPEN: u32 = 11;
    const FPRINTF: u32 = 17;
    const FILENO: u32 = 25;
    const OSFHANDLE: u32 = 33;
    const MALLOC: u32 = 48;
    const FILE: u32 = 55;
    const MODE: u32 = 61;
    const TEXT: u32 = 63;
    /// MEMORY_BASIC_INFORMATION, and its State.
    const QUERY: u32 = PROGRAM_DATA + 0x100;
    const STATE: u32 = QUERY + 16;
    const MEM_COMMIT: i32 = 0x1000;
    const MEM_FREE: i32 = 0x10000;
    const GENERIC_READ_WRITE: u32 = 0xC000_0000;
    const OPEN_EXISTING: i32 = 3;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const CYCLES: i32 = 600;
    let main = |a: &mut CodeAssembler, l: &Layout| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let crt = |a: &mut CodeAssembler, name: u32| -> Result<(), IcedError> {
            a.push(l.at(name) as i32)?;
            a.push(esi)?;
            a.call(f("GetProcAddress"))
        };
        let open_alone = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.push(0)?;
            a.push(0)?;
            a.push(OPEN_EXISTING)?;
            a.push(0)?;
            a.push(0)?;
            a.push(GENERIC_READ_WRITE as i32)?;
            a.push(l.at(FILE) as i32)?;
            a.call(f("CreateFileA"))
        };
        let query = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.push(28)?;
            a.push(QUERY as i32)?;
            a.push(edi)?;
            a.call(f("VirtualQuery"))
        };
        let new_block = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.call(f("GetProcessHeap"))?;
            a.push(32)?;
            a.push(0)?;
            a.push(eax)?;
            a.call(f("HeapAlloc"))?;
            a.mov(edi, eax)?;
            a.call(f("GetProcessHeap"))?;
            a.push(edi)?;
            a.push(0)?;
            a.push(eax)?;
            a.call(f("HeapFree"))
        };
        a.xor(ebx, ebx)?;
        // A stream with text in its buffer, and its handle.
        a.push(l.at(NAME) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.mov(esi, eax)?;
        crt(a, FOPEN)?;
        a.push(l.at(MODE) as i32)?;
        a.push(l.at(FILE) as i32)?;
        a.call(eax)?;
        a.add(esp, 8)?;
        a.mov(edi, eax)?;
        crt(a, FPRINTF)?;
        a.push(l.at(TEXT) as i32)?;
        a.push(edi)?;
        a.call(eax)?;
        a.add(esp, 8)?;
        crt(a, FILENO)?;
        a.push(edi)?;
        a.call(eax)?;
        a.add(esp, 4)?;
        a.mov(edi, eax)?;
        crt(a, OSFHANDLE)?;
        a.push(edi)?;
        a.call(eax)?;
        a.add(esp, 4)?;
        a.mov(ebp, eax)?;
        a.push(esi)?;
        a.call(f("FreeLibrary"))?;
        // The file is open still, and has none of the text.
        open_alone(a)?;
        a.call(f("GetLastError"))?;
        a.cmp(eax, ERROR_SHARING_VIOLATION)?;
        check(a, false, 0)?;
        a.push(0)?;
        a.push(ebp)?;
        a.call(f("GetFileSize"))?;
        a.test(eax, eax)?;
        check(a, false, 1)?;
        // Closing the handle ends that.
        a.push(ebp)?;
        a.call(f("CloseHandle"))?;
        open_alone(a)?;
        a.mov(edi, eax)?;
        a.cmp(eax, -1)?;
        check(a, true, 2)?;
        a.push(edi)?;
        a.call(f("CloseHandle"))?;
        // A block is there until the runtime goes.
        a.push(l.at(NAME) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.mov(esi, eax)?;
        crt(a, MALLOC)?;
        a.push(100)?;
        a.call(eax)?;
        a.add(esp, 4)?;
        a.mov(edi, eax)?;
        query(a)?;
        a.cmp(dword_ptr(STATE as u64), MEM_COMMIT)?;
        check(a, false, 3)?;
        a.push(esi)?;
        a.call(f("FreeLibrary"))?;
        query(a)?;
        a.cmp(dword_ptr(STATE as u64), MEM_FREE)?;
        check(a, false, 4)?;
        // Blocks left behind again and again.
        new_block(a)?;
        a.mov(ebp, edi)?;
        a.mov(edi, CYCLES)?;
        let mut again = a.create_label();
        let mut out = a.create_label();
        a.set_label(&mut again)?;
        a.push(l.at(NAME) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.mov(esi, eax)?;
        crt(a, MALLOC)?;
        a.push(0x40000)?;
        a.call(eax)?;
        a.add(esp, 4)?;
        a.test(eax, eax)?;
        a.je(out)?;
        a.mov(byte_ptr(eax + 0x3FFFF), 1)?;
        a.push(esi)?;
        a.call(f("FreeLibrary"))?;
        a.dec(edi)?;
        a.jne(again)?;
        a.set_label(&mut out)?;
        a.test(edi, edi)?;
        check(a, false, 5)?;
        new_block(a)?;
        a.cmp(edi, ebp)?;
        check(a, false, 6)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, data, &[("", &main)], &[]);
    let (code, text) = run_files("msvcrt_last_free", &[("T.EXE", exe)]);
    assert_eq!(code, 0x7F, "the checks that passed: {code:07b}, {text}");
}

/// Built-in DLLs loaded while a second thread runs. MSVCRT.DLL comes
/// with a DLL file that calls it from its entry point and goes with it;
/// OLE32.DLL goes at its FreeLibrary. A DLL the program imports stays, as
/// does KERNEL32.DLL, whatever FreeLibrary it gets.
#[test]
fn a_built_in_dll_stays_while_something_holds_it() {
    const SEEN: u32 = PROGRAM_DATA + 0x100;
    let dll_data = b"hello\0";
    let dll_imports: &[(&str, &[&str])] = &[("MSVCRT.DLL", &["strlen"])];
    let entry = |a: &mut CodeAssembler, l: &Layout| {
        let mut done = a.create_label();
        a.cmp(dword_ptr(esp + 8), 1)?;
        a.jne(done)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.add(esp, 4)?;
        a.mov(dword_ptr(SEEN as u64), eax)?;
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let dll = module_image(
        DLL_BASE,
        Some("X.DLL"),
        dll_imports,
        dll_data,
        &[("", &entry)],
        &[],
    );

    let names: &[&str] = &[
        "LoadLibraryA",
        "FreeLibrary",
        "GetModuleHandleA",
        "CreateThread",
        "Sleep",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] =
        &[("KERNEL32.DLL", names), ("ADVAPI32.DLL", &["RegCloseKey"])];
    let mut data = b"MSVCRT.DLL\0X.DLL\0OLE32.DLL\0ADVAPI32.DLL\0KERNEL32.DLL\0".to_vec();
    data.resize(0x200, 0);
    const MSVCRT: u32 = 0;
    const X: u32 = 11;
    const OLE32: u32 = 17;
    const ADVAPI32: u32 = 27;
    const KERNEL32: u32 = 40;
    let main = |a: &mut CodeAssembler, l: &Layout| {
        assert_eq!(l.data, PROGRAM_DATA);
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut after = a.create_label();
        a.xor(ebx, ebx)?;
        // A thread that sleeps, whose function's address the call leaves.
        a.call(after)?;
        a.push(-1)?;
        a.call(f("Sleep"))?;
        a.set_label(&mut after)?;
        a.pop(eax)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(eax)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        // Its entry point called strlen.
        a.push(l.at(X) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.mov(esi, eax)?;
        a.mov(eax, dword_ptr(SEEN as u64))?;
        a.cmp(eax, 5)?;
        check(a, false, 0)?;
        a.push(l.at(MSVCRT) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.test(eax, eax)?;
        check(a, true, 1)?;
        a.push(esi)?;
        a.call(f("FreeLibrary"))?;
        a.push(l.at(MSVCRT) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.test(eax, eax)?;
        check(a, false, 2)?;
        // A built-in DLL with no variables goes as well.
        a.push(l.at(OLE32) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.push(eax)?;
        a.call(f("FreeLibrary"))?;
        a.push(l.at(OLE32) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.test(eax, eax)?;
        check(a, false, 3)?;
        for (name, bit) in [(ADVAPI32, 4), (KERNEL32, 5)] {
            a.push(l.at(name) as i32)?;
            a.call(f("GetModuleHandleA"))?;
            a.push(eax)?;
            a.call(f("FreeLibrary"))?;
            a.push(l.at(name) as i32)?;
            a.call(f("GetModuleHandleA"))?;
            a.test(eax, eax)?;
            check(a, true, bit)?;
        }
        a.push(ebx)?;
        a.call(f("ExitProcess"))
    };
    let exe = module_image(BASE, None, imports, &data, &[("", &main)], &[]);
    let (code, text) = run_files("builtin_held", &[("T.EXE", exe), ("X.DLL", dll)]);
    assert_eq!(
        code,
        0x3F,
        "the checks that failed: {:06b}, {}",
        !code & 0x3F,
        text
    );
}

/// A DLL's DLL_PROCESS_DETACH loads the built-in DLL that is going with
/// it: the load holds it, so it stays, under the handle the load gave.
#[test]
fn a_built_in_dll_loaded_as_it_goes_stays() {
    const SEEN: u32 = PROGRAM_DATA + 0x100;
    let dll_imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["LoadLibraryA"]),
        ("MSVCRT.DLL", &["strlen"]),
    ];
    let entry = |a: &mut CodeAssembler, l: &Layout| {
        let mut done = a.create_label();
        a.cmp(dword_ptr(esp + 8), 0)?;
        a.jne(done)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.mov(dword_ptr(SEEN as u64), eax)?;
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let dll = module_image(
        DLL_BASE,
        Some("X.DLL"),
        dll_imports,
        b"MSVCRT.DLL\0",
        &[("", &entry)],
        &[],
    );

    let names: &[&str] = &["LoadLibraryA", "FreeLibrary", "GetModuleHandleA"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = b"X.DLL\0MSVCRT.DLL\0".to_vec();
    data.resize(0x200, 0);
    const X: u32 = 0;
    const MSVCRT: u32 = 6;
    let main = |a: &mut CodeAssembler, l: &Layout| {
        assert_eq!(l.data, PROGRAM_DATA);
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.xor(ebx, ebx)?;
        a.push(l.at(X) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.push(eax)?;
        a.call(f("FreeLibrary"))?;
        a.push(l.at(MSVCRT) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        a.push(l.at(MSVCRT) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.cmp(eax, dword_ptr(SEEN as u64))?;
        check(a, false, 1)?;
        a.push(l.at(X) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.test(eax, eax)?;
        check(a, false, 2)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, &data, &[("", &main)], &[]);
    let (code, text) = run_files("builtin_revived", &[("T.EXE", exe), ("X.DLL", dll)]);
    assert_eq!(
        code,
        7,
        "the checks that failed: {:03b}, {}",
        !code & 7,
        text
    );
}

/// The DirectX 5 redistributable's DSETUP.DLL at ExitProcess (#1803): D.DLL
/// loads E.DLL in its DLL_PROCESS_ATTACH, E.DLL imports from D.DLL, and
/// D.DLL's DLL_PROCESS_DETACH frees E.DLL. The program has let go of
/// D.DLL, so E.DLL's import holds the last reference to it. At process
/// exit the FreeLibrary succeeds and does nothing, as Wine's LdrUnloadDll
/// does while the process detaches: each DLL learns once that the process
/// ends, and D.DLL's code is still there when its FreeLibrary returns. A
/// FreeLibrary of NULL still fails.
#[test]
fn a_dll_freeing_a_dll_as_the_process_ends_stays_mapped() {
    let d_imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &["LoadLibraryA", "FreeLibrary", "GetStdHandle", "WriteFile"],
    )];
    let mut d_data = b"E.DLL\0\0\0D detached\r\n".to_vec();
    d_data.resize(0x28, 0);
    d_data.extend_from_slice(b"D freed E\r\n\0D null\r\n");
    d_data.resize(0x40, 0);
    const D_TEXT: u32 = 8;
    const D_HANDLE: u32 = 0x20;
    const D_WRITTEN: u32 = 0x24;
    const D_FREED: u32 = 0x28;
    const D_NULL: u32 = 0x34;
    let d_main = |a: &mut CodeAssembler, l: &Layout| {
        let say = |a: &mut CodeAssembler, at: u32, len: i32| -> Result<(), IcedError> {
            a.push(STD_OUTPUT_HANDLE)?;
            a.call(l.import(2))?;
            a.push(0)?;
            a.push(l.at(D_WRITTEN) as i32)?;
            a.push(len)?;
            a.push(l.at(at) as i32)?;
            a.push(eax)?;
            a.call(l.import(3))
        };
        let (mut detach, mut null, mut done) =
            (a.create_label(), a.create_label(), a.create_label());
        a.mov(eax, dword_ptr(esp + 8))?;
        a.cmp(eax, 1)?;
        a.jne(detach)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.mov(dword_ptr(l.at(D_HANDLE)), eax)?;
        a.jmp(done)?;
        a.set_label(&mut detach)?;
        a.test(eax, eax)?;
        a.jne(done)?;
        say(a, D_TEXT, 12)?;
        // As DSETUP.DLL does: the handle stays where it was.
        a.push(dword_ptr(l.at(D_HANDLE)))?;
        a.call(l.import(1))?;
        // Back in D.DLL's code, with the free a success.
        a.test(eax, eax)?;
        a.je(null)?;
        say(a, D_FREED, 11)?;
        a.set_label(&mut null)?;
        a.push(0)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        a.jne(done)?;
        say(a, D_NULL, 8)?;
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let seven = |a: &mut CodeAssembler, _: &Layout| {
        a.mov(eax, 7)?;
        a.ret()
    };
    let d = module_image(
        DLL_BASE,
        Some("D.DLL"),
        d_imports,
        &d_data,
        &[("", &d_main), ("Seven", &seven)],
        &[],
    );

    let e_imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["GetStdHandle", "WriteFile"]),
        ("D.DLL", &["Seven"]),
    ];
    let mut e_data = b"E detached\r\n".to_vec();
    e_data.resize(0x40, 0);
    let e_main = |a: &mut CodeAssembler, l: &Layout| {
        let mut done = a.create_label();
        a.cmp(dword_ptr(esp + 8), 0)?;
        a.jne(done)?;
        a.push(STD_OUTPUT_HANDLE)?;
        a.call(l.import(0))?;
        a.push(0)?;
        a.push(l.at(0x20) as i32)?;
        a.push(12)?;
        a.push(l.at(0) as i32)?;
        a.push(eax)?;
        a.call(l.import(1))?;
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let e = module_image(
        DLL_BASE,
        Some("E.DLL"),
        e_imports,
        &e_data,
        &[("", &e_main)],
        &[],
    );

    let names: &[&str] = &["LoadLibraryA", "FreeLibrary", "GetModuleHandleA"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = b"D.DLL\0".to_vec();
    data.resize(0x200, 0);
    let main = |a: &mut CodeAssembler, l: &Layout| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.xor(ebx, ebx)?;
        a.push(l.at(0) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.mov(esi, eax)?;
        a.test(esi, esi)?;
        check(a, true, 0)?;
        a.push(esi)?;
        a.call(f("FreeLibrary"))?;
        // E.DLL's import keeps it.
        a.push(l.at(0) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.cmp(eax, esi)?;
        check(a, false, 1)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, &data, &[("", &main)], &[]);
    let (code, text) = run_files(
        "dll_exit_free",
        &[("T.EXE", exe), ("D.DLL", d), ("E.DLL", e)],
    );
    assert_eq!(
        code,
        3,
        "the checks that failed: {:02b}, {}",
        !code & 3,
        text
    );
    assert_eq!(text.matches("D detached\r\n").count(), 1, "{text}");
    assert_eq!(text.matches("E detached\r\n").count(), 1, "{text}");
    assert_eq!(text.matches("D freed E\r\n").count(), 1, "{text}");
    assert_eq!(text.matches("D null\r\n").count(), 1, "{text}");
}

/// Write the `len` bytes at `at` in a test module's data to standard
/// output, with GetStdHandle and WriteFile at its import slots `get` and
/// `write`, the count going to `written` in its data.
fn say_from(
    a: &mut CodeAssembler,
    l: &Layout,
    (get, write): (usize, usize),
    at: u32,
    len: i32,
    written: u32,
) -> Result<(), IcedError> {
    a.push(STD_OUTPUT_HANDLE)?;
    a.call(l.import(get))?;
    a.push(0)?;
    a.push(l.at(written) as i32)?;
    a.push(len)?;
    a.push(l.at(at) as i32)?;
    a.push(eax)?;
    a.call(l.import(write))
}

/// D.DLL for the nested FreeLibrary tests: an entry point that does
/// nothing, and Seven, which X.DLL imports.
fn seven_dll() -> Vec<u8> {
    let entry = |a: &mut CodeAssembler, _: &Layout| {
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let seven = |a: &mut CodeAssembler, _: &Layout| {
        a.mov(eax, 7)?;
        a.ret()
    };
    let data = [0u8; 0x10];
    module_image(
        DLL_BASE,
        Some("D.DLL"),
        &[],
        &data,
        &[("", &entry), ("Seven", &seven)],
        &[],
    )
}

/// The program of the nested FreeLibrary tests: it loads D.DLL, then
/// `first`, and frees `first`. Then `first` and `gone` are gone, and
/// D.DLL is there with its export, under the handle the load gave.
fn nested_free_program(first: &str, gone: &str) -> Vec<u8> {
    let names: &[&str] = &[
        "LoadLibraryA",
        "FreeLibrary",
        "GetModuleHandleA",
        "GetProcAddress",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = b"D.DLL\0Seven\0".to_vec();
    data.resize(0x10, 0);
    data.extend_from_slice(first.as_bytes());
    data.resize(0x20, 0);
    data.extend_from_slice(gone.as_bytes());
    data.resize(0x40, 0);
    const D: u32 = 0;
    const SEVEN: u32 = 6;
    const FIRST: u32 = 0x10;
    const GONE: u32 = 0x20;
    let main = |a: &mut CodeAssembler, l: &Layout| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.xor(ebx, ebx)?;
        a.push(l.at(D) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.mov(esi, eax)?;
        a.push(l.at(FIRST) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.mov(edi, eax)?;
        a.test(edi, edi)?;
        check(a, true, 0)?;
        a.push(edi)?;
        a.call(f("FreeLibrary"))?;
        a.test(eax, eax)?;
        check(a, true, 1)?;
        a.push(l.at(FIRST) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.test(eax, eax)?;
        check(a, false, 2)?;
        a.push(l.at(GONE) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.test(eax, eax)?;
        check(a, false, 3)?;
        a.push(l.at(D) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.cmp(eax, esi)?;
        check(a, false, 4)?;
        a.push(l.at(SEVEN) as i32)?;
        a.push(esi)?;
        a.call(f("GetProcAddress"))?;
        a.test(eax, eax)?;
        check(a, true, 5)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    module_image(BASE, None, imports, &data, &[("", &main)], &[])
}

/// X.DLL's DLL_PROCESS_DETACH loads X.DLL and frees it again (#1893).
/// The load finds it still there and the FreeLibrary inside DllMain only
/// takes that reference away, as Wine's LdrUnloadDll does: X.DLL's code
/// is there when it returns, and it goes when the program's FreeLibrary
/// does. D.DLL, which X.DLL imports from and the program loaded as well,
/// loses X.DLL's reference once and stays. X.DLL learns once that it is
/// detached because the load doesn't attach it again; Wine's LdrLoadDll
/// would, and what Windows 9x does is open in #2014.
#[test]
fn a_dll_freeing_itself_as_it_detaches_goes_after_the_outer_free() {
    let x_imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.DLL",
            &["LoadLibraryA", "FreeLibrary", "GetStdHandle", "WriteFile"],
        ),
        ("D.DLL", &["Seven"]),
    ];
    let mut x_data = b"X.DLL\0\0\0X detached\r\nX back\r\n".to_vec();
    x_data.resize(0x40, 0);
    const NAME: u32 = 0;
    const DETACHED: u32 = 8;
    const BACK: u32 = 20;
    const WRITTEN: u32 = 0x30;
    let x_main = |a: &mut CodeAssembler, l: &Layout| {
        let mut done = a.create_label();
        a.cmp(dword_ptr(esp + 8), 0)?;
        a.jne(done)?;
        say_from(a, l, (2, 3), DETACHED, 12, WRITTEN)?;
        a.push(l.at(NAME) as i32)?;
        a.call(l.import(0))?;
        a.push(eax)?;
        a.call(l.import(1))?;
        // Back in X.DLL's code, which is still there.
        say_from(a, l, (2, 3), BACK, 8, WRITTEN)?;
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let x = module_image(
        DLL_BASE,
        Some("X.DLL"),
        x_imports,
        &x_data,
        &[("", &x_main)],
        &[],
    );
    let exe = nested_free_program("X.DLL", "X.DLL");
    let (code, text) = run_files(
        "nested_free_self",
        &[("T.EXE", exe), ("X.DLL", x), ("D.DLL", seven_dll())],
    );
    assert_eq!(
        code,
        0x3F,
        "the checks that failed: {:06b}, {}",
        !code & 0x3F,
        text
    );
    assert_eq!(text.matches("X detached\r\n").count(), 1, "{text}");
    assert_eq!(text.matches("X back\r\n").count(), 1, "{text}");
}

/// Y.DLL imports from X.DLL, which imports from D.DLL. The program frees
/// Y.DLL, the last reference to both, and Y.DLL's DLL_PROCESS_DETACH
/// loads X.DLL and frees it again (#1893). That inner FreeLibrary only
/// lowers X.DLL's count: X.DLL learns that it is detached after Y.DLL's
/// DllMain has returned, as Wine's process_detach tells it when the
/// outermost FreeLibrary ends, and D.DLL, which the program loaded as
/// well, loses X.DLL's reference once and stays.
#[test]
fn a_free_inside_a_dllmain_leaves_the_detach_to_the_outer_free() {
    let x_imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["GetStdHandle", "WriteFile"]),
        ("D.DLL", &["Seven"]),
    ];
    let mut x_data = b"X detached\r\n".to_vec();
    x_data.resize(0x40, 0);
    let x_main = |a: &mut CodeAssembler, l: &Layout| {
        let mut done = a.create_label();
        a.cmp(dword_ptr(esp + 8), 0)?;
        a.jne(done)?;
        say_from(a, l, (0, 1), 0, 12, 0x30)?;
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let six = |a: &mut CodeAssembler, _: &Layout| {
        a.mov(eax, 6)?;
        a.ret()
    };
    let x = module_image(
        DLL_BASE,
        Some("X.DLL"),
        x_imports,
        &x_data,
        &[("", &x_main), ("Six", &six)],
        &[],
    );

    let y_imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.DLL",
            &["LoadLibraryA", "FreeLibrary", "GetStdHandle", "WriteFile"],
        ),
        ("X.DLL", &["Six"]),
    ];
    let mut y_data = b"X.DLL\0\0\0Y freed X\r\n".to_vec();
    y_data.resize(0x40, 0);
    let y_main = |a: &mut CodeAssembler, l: &Layout| {
        let mut done = a.create_label();
        a.cmp(dword_ptr(esp + 8), 0)?;
        a.jne(done)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.push(eax)?;
        a.call(l.import(1))?;
        say_from(a, l, (2, 3), 8, 11, 0x30)?;
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let y = module_image(
        DLL_BASE,
        Some("Y.DLL"),
        y_imports,
        &y_data,
        &[("", &y_main)],
        &[],
    );

    let exe = nested_free_program("Y.DLL", "X.DLL");
    let (code, text) = run_files(
        "nested_free_other",
        &[
            ("T.EXE", exe),
            ("Y.DLL", y),
            ("X.DLL", x),
            ("D.DLL", seven_dll()),
        ],
    );
    assert_eq!(
        code,
        0x3F,
        "the checks that failed: {:06b}, {}",
        !code & 0x3F,
        text
    );
    assert_eq!(text.matches("X detached\r\n").count(), 1, "{text}");
    let freed = text.find("Y freed X\r\n");
    let detached = text.find("X detached\r\n");
    assert!(
        freed.is_some() && freed < detached,
        "X.DLL learned that it is detached before Y.DLL's FreeLibrary returned: {text}"
    );
}

/// A DLL named `name` whose DLL_PROCESS_DETACH writes `says` (shorter
/// than 30h bytes) to standard output.
fn telling_dll(name: &str, says: &'static [u8]) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetStdHandle", "WriteFile"])];
    let mut data = says.to_vec();
    data.resize(0x40, 0);
    let main = |a: &mut CodeAssembler, l: &Layout| {
        let mut done = a.create_label();
        a.cmp(dword_ptr(esp + 8), 0)?;
        a.jne(done)?;
        say_from(a, l, (0, 1), 0, says.len() as i32, 0x30)?;
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    module_image(DLL_BASE, Some(name), imports, &data, &[("", &main)], &[])
}

/// Y.DLL loads Z.DLL as it attaches and frees it as it detaches, which
/// lets go of Z.DLL's last reference while the program's FreeLibrary of
/// Y.DLL runs (#1893). Z.DLL isn't among the modules that FreeLibrary
/// let go of, and the inner FreeLibrary only lowers its count: Z.DLL
/// learns that it is detached once Y.DLL's DllMain has returned, and
/// goes with Y.DLL.
#[test]
fn a_dll_a_dllmain_frees_is_detached_after_the_dllmain_returns() {
    let y_imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &["LoadLibraryA", "FreeLibrary", "GetStdHandle", "WriteFile"],
    )];
    let mut y_data = b"Z.DLL\0\0\0Y freed Z\r\n".to_vec();
    y_data.resize(0x40, 0);
    const HANDLE: u32 = 0x20;
    let y_main = |a: &mut CodeAssembler, l: &Layout| {
        let mut detach = a.create_label();
        let mut done = a.create_label();
        a.cmp(dword_ptr(esp + 8), 1)?;
        a.jne(detach)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.mov(dword_ptr(l.at(HANDLE)), eax)?;
        a.jmp(done)?;
        a.set_label(&mut detach)?;
        a.cmp(dword_ptr(esp + 8), 0)?;
        a.jne(done)?;
        a.push(dword_ptr(l.at(HANDLE)))?;
        a.call(l.import(1))?;
        say_from(a, l, (2, 3), 8, 11, 0x30)?;
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let y = module_image(
        DLL_BASE,
        Some("Y.DLL"),
        y_imports,
        &y_data,
        &[("", &y_main)],
        &[],
    );
    let exe = nested_free_program("Y.DLL", "Z.DLL");
    let (code, text) = run_files(
        "nested_free_loaded",
        &[
            ("T.EXE", exe),
            ("Y.DLL", y),
            ("Z.DLL", telling_dll("Z.DLL", b"Z detached\r\n")),
            ("D.DLL", seven_dll()),
        ],
    );
    assert_eq!(
        code,
        0x3F,
        "the checks that failed: {:06b}, {}",
        !code & 0x3F,
        text
    );
    assert_eq!(text.matches("Z detached\r\n").count(), 1, "{text}");
    let freed = text.find("Y freed Z\r\n");
    let detached = text.find("Z detached\r\n");
    assert!(
        freed.is_some() && freed < detached,
        "Z.DLL learned that it is detached before Y.DLL's FreeLibrary returned: {text}"
    );
}

/// A second thread frees X.DLL, whose DLL_PROCESS_DETACH calls
/// ExitThread, so that FreeLibrary's chain of DllMain calls ends with
/// the thread and never finishes. The main thread's FreeLibrary of
/// W.DLL after it is the outermost one, not one nested in a chain that
/// is gone: W.DLL learns that it is detached and goes, and X.DLL, which
/// the ended chain let go of, goes with it.
#[test]
fn a_free_after_a_chain_ended_with_its_thread_detaches_and_unmaps() {
    let names: &[&str] = &[
        "CreateThread",
        "WaitForSingleObject",
        "LoadLibraryA",
        "FreeLibrary",
        "GetModuleHandleA",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = b"X.DLL\0\0\0W.DLL\0".to_vec();
    data.resize(0x10, 0);
    const X: u32 = 0;
    const W: u32 = 8;
    let main = |a: &mut CodeAssembler, l: &Layout| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut over = a.create_label();
        a.xor(ebx, ebx)?;
        // CreateThread's flags, parameter and thread ID, then the
        // thread's address as the call's return address.
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(over)?;
        // The thread: load X.DLL and free it.
        a.push(l.at(X) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.push(eax)?;
        a.call(f("FreeLibrary"))?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut over)?;
        a.push(0)?;
        a.push(0)?;
        a.call(f("CreateThread"))?;
        a.push(-1)?;
        a.push(eax)?;
        a.call(f("WaitForSingleObject"))?;
        a.push(l.at(W) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.mov(esi, eax)?;
        a.test(esi, esi)?;
        check(a, true, 0)?;
        a.push(esi)?;
        a.call(f("FreeLibrary"))?;
        a.test(eax, eax)?;
        check(a, true, 1)?;
        a.push(l.at(W) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.test(eax, eax)?;
        check(a, false, 2)?;
        a.push(l.at(X) as i32)?;
        a.call(f("GetModuleHandleA"))?;
        a.test(eax, eax)?;
        check(a, false, 3)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, &data, &[("", &main)], &[]);

    let x_imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["ExitThread"])];
    let x_main = |a: &mut CodeAssembler, l: &Layout| {
        let mut done = a.create_label();
        a.cmp(dword_ptr(esp + 8), 0)?;
        a.jne(done)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let x = module_image(
        DLL_BASE,
        Some("X.DLL"),
        x_imports,
        &[0; 0x10],
        &[("", &x_main)],
        &[],
    );
    let (code, text) = run_files(
        "nested_free_ended",
        &[
            ("T.EXE", exe),
            ("X.DLL", x),
            ("W.DLL", telling_dll("W.DLL", b"W detached\r\n")),
        ],
    );
    assert_eq!(
        code,
        0xF,
        "the checks that failed: {:04b}, {}",
        !code & 0xF,
        text
    );
    assert_eq!(text.matches("W detached\r\n").count(), 1, "{text}");
}

/// A state saved after the last free of a built-in DLL has its mapping and
/// stub pages: after a load the DLL isn't there, and it loads again where
/// it was, with a new runtime.
#[test]
fn a_freed_built_in_dll_comes_back_after_a_saved_state() {
    let names: &[&str] = &["LoadLibraryA", "FreeLibrary", "GetProcAddress", "Sleep"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let data = b"MSVCRT.DLL\0rand\0";
    const NAME: u32 = 0;
    const RAND: u32 = 11;
    let main = |a: &mut CodeAssembler, l: &Layout| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.push(l.at(NAME) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.mov(esi, eax)?;
        a.push(300)?;
        a.call(f("Sleep"))?;
        a.push(esi)?;
        a.call(f("FreeLibrary"))?;
        a.push(300)?;
        a.call(f("Sleep"))?;
        a.push(l.at(NAME) as i32)?;
        a.call(f("LoadLibraryA"))?;
        a.push(l.at(RAND) as i32)?;
        a.push(eax)?;
        a.call(f("GetProcAddress"))?;
        a.call(eax)?;
        a.ret()
    };
    let image = module_image(BASE, None, imports, data, &[("", &main)], &[]);
    let mut cpu = machine("builtin_saved", image);
    let has_crt = |cpu: &Cpu| {
        let modules = cpu.bus.win32.modules();
        modules.iter().any(|(name, ..)| name == "MSVCRT.DLL")
    };
    let run_until = |cpu: &mut Cpu, wanted: bool| {
        for _ in 0..400_000 {
            if has_crt(cpu) == wanted {
                return;
            }
            cpu.bus.start_batch(cpu.bus.clock.icount + 1_000);
            run_batch(cpu, &mut NoHook, false);
        }
        panic!("MSVCRT.DLL never went to {}", wanted);
    };
    run_until(&mut cpu, true);
    run_until(&mut cpu, false);
    let state = rust_dos::savestate::machine::save(&cpu);
    assert!(run_to_exit(&mut cpu, 2000), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 41, "before the load");

    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert!(!has_crt(&cpu));
    cpu.errorlevel = 0;
    assert!(run_to_exit(&mut cpu, 2000), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 41, "after the load");
}

/// A DLL file over the place of a built-in DLL keeps it: that built-in
/// DLL doesn't load, and nothing is written over the file's image.
#[test]
fn a_built_in_dll_does_not_load_over_a_dll_file() {
    // Up to past BF740000h, where OPENGL32.DLL goes.
    const X_BASE: u32 = 0xBF73_0000;
    const OPENGL32_RVA: u32 = 0x1_0000;
    let entry = |a: &mut CodeAssembler, _: &Layout| {
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let dll_data = vec![0x5A; 0x1_2000];
    let dll = module_image(X_BASE, Some("X.DLL"), &[], &dll_data, &[("", &entry)], &[]);

    let names: &[&str] = &["LoadLibraryA"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let data = b"X.DLL\0OPENGL32.DLL\0";
    const X: u32 = 0;
    const OPENGL32: u32 = 6;
    let main = |a: &mut CodeAssembler, l: &Layout| {
        a.xor(ebx, ebx)?;
        a.push(l.at(X) as i32)?;
        a.call(l.import(0))?;
        a.cmp(eax, X_BASE as i32)?;
        check(a, false, 0)?;
        a.push(l.at(OPENGL32) as i32)?;
        a.call(l.import(0))?;
        a.test(eax, eax)?;
        check(a, false, 1)?;
        a.cmp(
            dword_ptr((X_BASE + OPENGL32_RVA) as u64),
            0x5A5A_5A5Au32 as i32,
        )?;
        check(a, false, 2)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, data, &[("", &main)], &[]);
    let (code, text) = run_files("builtin_over_file", &[("T.EXE", exe), ("X.DLL", dll)]);
    assert_eq!(
        code,
        7,
        "the checks that failed: {:03b}, {}",
        !code & 7,
        text
    );
}

#[test]
fn a_program_missing_a_dll_function_is_refused() {
    let imports: &[(&str, &[&str])] = &[("C.DLL", &["G"])];
    let main = |a: &mut CodeAssembler, _: &Layout| a.ret();
    let exe = module_image(BASE, None, imports, &[0; 4], &[("", &main)], &[]);
    let (code, text) = run_files("dll_missing", &[("T.EXE", exe), ("C.DLL", dll_c())]);
    assert_eq!(code, 1);
    assert!(
        text.contains("T.EXE is linked to missing export C.DLL:G"),
        "{}",
        text
    );
}

/// A resource of the program found, loaded and measured, one that isn't
/// there, the types enumerated, and the program's file name.
#[test]
fn a_program_reads_its_resources_and_file_name() {
    let names: &[&str] = &[
        "FindResourceA",
        "LoadResource",
        "LockResource",
        "SizeofResource",
        "GetLastError",
        "GetModuleFileNameA",
        "EnumResourceTypesA",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    const RT_RCDATA: u16 = 10;
    let main = |a: &mut CodeAssembler, l: &Layout| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut after = a.create_label();
        a.xor(ebx, ebx)?;
        a.push(RT_RCDATA as i32)?;
        a.push(5)?;
        a.push(0)?;
        a.call(f("FindResourceA"))?;
        a.mov(esi, eax)?;
        a.push(esi)?;
        a.push(0)?;
        a.call(f("SizeofResource"))?;
        a.cmp(eax, 5)?;
        check(a, false, 0)?;
        a.push(esi)?;
        a.push(0)?;
        a.call(f("LoadResource"))?;
        a.push(eax)?;
        a.call(f("LockResource"))?;
        a.cmp(dword_ptr(eax), 0x6C6C6568)?;
        check(a, false, 1)?;
        a.push(RT_RCDATA as i32)?;
        a.push(6)?;
        a.push(0)?;
        a.call(f("FindResourceA"))?;
        a.mov(esi, eax)?;
        a.call(f("GetLastError"))?;
        // (The machine is a 486, without CMOV.)
        let mut wrong = a.create_label();
        a.cmp(eax, 1814)?;
        a.jne(wrong)?;
        a.test(esi, esi)?;
        a.set_label(&mut wrong)?;
        check(a, false, 2)?;
        // "C:\T.EXE", and cut to fit 4 bytes with its NUL.
        a.push(0x100)?;
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.call(f("GetModuleFileNameA"))?;
        a.cmp(eax, 8)?;
        check(a, false, 3)?;
        a.push(4)?;
        a.push(l.at(0x100) as i32)?;
        a.push(0)?;
        a.call(f("GetModuleFileNameA"))?;
        a.cmp(eax, 3)?;
        check(a, false, 4)?;
        // The callback, whose address the call leaves: it keeps the type.
        a.call(after)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(l.at(0x180)), eax)?;
        a.mov(eax, 1)?;
        a.ret_1(12)?;
        a.set_label(&mut after)?;
        a.pop(eax)?;
        a.push(0)?;
        a.push(eax)?;
        a.push(0)?;
        a.call(f("EnumResourceTypesA"))?;
        a.cmp(dword_ptr(l.at(0x180)), RT_RCDATA as i32)?;
        check(a, false, 5)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(
        BASE,
        None,
        imports,
        &[0; 0x200],
        &[("", &main)],
        &[(RT_RCDATA, 5, 0x409, b"hello")],
    );
    let (code, _) = run_files("resources", &[("T.EXE", exe)]);
    assert_eq!(code, 0x3F, "the checks that failed: {:06b}", !code & 0x3F);
}

/// Set bit `bit` of EBX if each dword at the addresses holds its value.
fn check_all(a: &mut CodeAssembler, values: &[(u32, u32)], bit: u32) -> Result<(), IcedError> {
    let mut wrong = a.create_label();
    for (i, &(at, value)) in values.iter().enumerate() {
        a.cmp(dword_ptr(at as u64), value as i32)?;
        if i + 1 < values.len() {
            a.jne(wrong)?;
        }
    }
    a.set_label(&mut wrong)?;
    check(a, false, bit)
}

/// The W resource functions, which Windows 98's KERNEL32 has alongside
/// the A ones (Windows Installer's MSIEXEC.EXE for 9x calls
/// EnumResourceNamesW). They call back with the module as the program
/// named it, a named type first as a UTF-16 string, and the type the
/// program passed; FindResourceW looks for any language, and
/// FindResourceExW for the language asked for, its primary language
/// alone and the neutral ones, not for others of the same primary
/// language. A "#number" past FFFFh is ERROR_INVALID_PARAMETER.
#[test]
fn the_wide_resource_functions_find_and_enumerate_resources() {
    use Arg::I;
    let names: &[&str] = &[
        "FindResourceW",
        "FindResourceExW",
        "EnumResourceTypesW",
        "EnumResourceNamesW",
        "EnumResourceLanguagesW",
        "GetLastError",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    const RT_RCDATA: u32 = 10;
    // L"WAVE" at 0, L"#10" at 10h, L"#70000" at 20h; what the functions
    // returned and their callbacks saw from 100h.
    let wide = |text: &str| -> Vec<u8> {
        let units = text.encode_utf16().chain([0]);
        units.flat_map(|u| u.to_le_bytes()).collect()
    };
    let mut data = vec![0; 0x200];
    put(&mut data, 0, &wide("WAVE"));
    put(&mut data, 0x10, &wide("#10"));
    put(&mut data, 0x20, &wide("#70000"));
    const TYPES: u32 = 0x100;
    const FIRST_TYPE: u32 = 0x104;
    const ID_TYPE: u32 = 0x108;
    const TYPES_MODULE: u32 = 0x10C;
    const NAMES_TYPE: u32 = 0x110;
    const NAME: u32 = 0x114;
    const NAMES_MODULE: u32 = 0x118;
    const LANGUAGE: u32 = 0x120;
    const RETURNED: u32 = 0x130;
    const ERROR: u32 = 0x140;
    const TYPES_PROC: u32 = 0x150;
    const NAMES_PROC: u32 = 0x154;
    const LANGUAGES_PROC: u32 = 0x158;
    let mut b = Builder::exe(BASE);
    b.resource(RT_RCDATA as u16, 5, 0x409, b"hello");
    b.named_resource("WAVE", 7, 0x409, b"wave");
    let program = program_with(b, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| l.at(offset) as u32;
        let keep = |a: &mut CodeAssembler, offset: u32| a.mov(dword_ptr(at(offset) as u64), eax);
        // The callbacks, each one's address kept from the call over it.
        let mut over = a.create_label();
        a.call(over)?;
        // EnumResTypeProcW(module, type, param): the first type's first
        // two characters, then the second type.
        let mut second = a.create_label();
        let mut counted = a.create_label();
        a.mov(eax, dword_ptr(esp + 4))?;
        keep(a, TYPES_MODULE)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.cmp(dword_ptr(at(TYPES) as u64), 0)?;
        a.jne(second)?;
        a.mov(eax, dword_ptr(eax))?;
        keep(a, FIRST_TYPE)?;
        a.jmp(counted)?;
        a.set_label(&mut second)?;
        keep(a, ID_TYPE)?;
        a.set_label(&mut counted)?;
        a.inc(dword_ptr(at(TYPES) as u64))?;
        a.mov(eax, 1)?;
        a.ret_1(12)?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        keep(a, TYPES_PROC)?;
        let mut over = a.create_label();
        a.call(over)?;
        // EnumResNameProcW(module, type, name, param).
        a.mov(eax, dword_ptr(esp + 4))?;
        keep(a, NAMES_MODULE)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        keep(a, NAMES_TYPE)?;
        a.mov(eax, dword_ptr(esp + 12))?;
        keep(a, NAME)?;
        a.mov(eax, 1)?;
        a.ret_1(16)?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        keep(a, NAMES_PROC)?;
        let mut over = a.create_label();
        a.call(over)?;
        // EnumResLangProcW(module, type, name, language, param).
        a.mov(eax, dword_ptr(esp + 16))?;
        keep(a, LANGUAGE)?;
        a.mov(eax, 1)?;
        a.ret_1(20)?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        keep(a, LANGUAGES_PROC)?;

        a.xor(ebx, ebx)?;
        // Found in US English though no language is asked for.
        call_with(a, f("FindResourceW"), &[I(0), I(5), I(at(0x10))])?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        call_with(
            a,
            f("FindResourceExW"),
            &[I(0), I(at(0x10)), I(5), I(0x409)],
        )?;
        a.test(eax, eax)?;
        check(a, true, 1)?;
        // UK English isn't US English.
        call_with(
            a,
            f("FindResourceExW"),
            &[I(0), I(RT_RCDATA), I(5), I(0x809)],
        )?;
        a.test(eax, eax)?;
        check(a, false, 2)?;
        call_with(a, f("FindResourceW"), &[I(0), I(5), I(at(0x20))])?;
        keep(a, RETURNED)?;
        a.call(f("GetLastError"))?;
        keep(a, ERROR)?;
        check_all(a, &[(at(RETURNED), 0), (at(ERROR), 87)], 3)?;
        // The types, "WAVE" first, with NULL as the module.
        a.push(0)?;
        a.push(dword_ptr(at(TYPES_PROC) as u64))?;
        a.push(0)?;
        a.call(f("EnumResourceTypesW"))?;
        keep(a, RETURNED)?;
        let first = (at(FIRST_TYPE), 0x0041_0057);
        let listed = [(at(RETURNED), 1), (at(TYPES), 2), first];
        check_all(a, &listed, 4)?;
        let rcdata = [(at(ID_TYPE), RT_RCDATA), (at(TYPES_MODULE), 0)];
        check_all(a, &rcdata, 5)?;
        // The names of the type "WAVE", with the type as the program
        // passed it.
        a.push(0)?;
        a.push(dword_ptr(at(NAMES_PROC) as u64))?;
        a.push(at(0) as i32)?;
        a.push(0)?;
        a.call(f("EnumResourceNamesW"))?;
        keep(a, RETURNED)?;
        let named = [
            (at(RETURNED), 1),
            (at(NAME), 7),
            (at(NAMES_TYPE), at(0)),
            (at(NAMES_MODULE), 0),
        ];
        check_all(a, &named, 6)?;
        // The languages of RT_RCDATA 5.
        a.push(0)?;
        a.push(dword_ptr(at(LANGUAGES_PROC) as u64))?;
        a.push(5)?;
        a.push(RT_RCDATA as i32)?;
        a.push(0)?;
        a.call(f("EnumResourceLanguagesW"))?;
        keep(a, RETURNED)?;
        check_all(a, &[(at(RETURNED), 1), (at(LANGUAGE), 0x409)], 7)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, text) = run_files("wide_resources", &[("T.EXE", program)]);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b} {text}", !code);
}

/// MsgWaitForMultipleObjects returns the index of a signaled object
/// before the input: the input is the last of the things waited for, and
/// as in WaitForMultipleObjects the first one ready is the answer. Rage
/// Rally's setup waits this way for INSTMSIA.EXE to end, peeking at its
/// messages without taking them, and waited for ever when the message
/// it left in the queue came first.
#[test]
fn msg_wait_gives_a_signaled_object_before_the_input() {
    use Arg::I;
    let names: &[&str] = &[
        "CreateEventA",
        "ResetEvent",
        "GetCurrentThreadId",
        "PeekMessageA",
        "PostThreadMessageA",
        "MsgWaitForMultipleObjects",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &names[..3]), ("USER32.DLL", &names[3..])];
    const WM_USER: u32 = 0x0400;
    const QS_ALLINPUT: u32 = 0xFF;
    // The event's handle at 0, a MSG at 10h.
    let program = program(BASE, false, imports, &[0; 0x40], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| l.at(offset) as u32;
        a.xor(ebx, ebx)?;
        // A manual-reset event, signaled.
        call_with(a, f("CreateEventA"), &[I(0), I(1), I(1), I(0)])?;
        a.mov(dword_ptr(at(0) as u64), eax)?;
        // The thread's queue, and a message in it, new since the peek.
        call_with(a, f("PeekMessageA"), &[I(at(0x10)), I(0), I(0), I(0), I(0)])?;
        call_with(a, f("GetCurrentThreadId"), &[])?;
        a.push(0)?;
        a.push(0)?;
        a.push(WM_USER as i32)?;
        a.push(eax)?;
        a.call(f("PostThreadMessageA"))?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        let wait = [I(1), I(at(0)), I(0), I(0), I(QS_ALLINPUT)];
        call_with(a, f("MsgWaitForMultipleObjects"), &wait)?;
        a.test(eax, eax)?;
        check(a, false, 1)?;
        // With the event reset, the message ends the wait.
        a.push(dword_ptr(at(0) as u64))?;
        a.call(f("ResetEvent"))?;
        call_with(a, f("MsgWaitForMultipleObjects"), &wait)?;
        a.cmp(eax, 1)?;
        check(a, false, 2)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, text) = run_files("msg_wait_object_first", &[("T.EXE", program)]);
    assert_eq!(code, 7, "the checks that failed: {:03b} {text}", !code & 7);
}

/// LoadImageA with LR_CREATEDIBSECTION of an RLE8 bitmap gives a DIB
/// section with the codes unpacked into plain rows, as Windows 95 and 98
/// do (CreateDIBSection itself refuses a compressed one). Beasts and
/// Bumpkins loads its fonts this way, and crashed when it got none.
#[test]
fn load_image_unpacks_an_rle8_bitmap_into_a_dib_section() {
    let names: &[&str] = &["GetModuleHandleA", "LoadImageA", "GetObjectA"];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &names[..1]),
        ("USER32.DLL", &names[1..2]),
        ("GDI32.DLL", &names[2..]),
    ];
    const RT_BITMAP: u16 = 2;
    const LR_CREATEDIBSECTION: u32 = 0x2000;
    const DIBSECTION: u32 = 0x100;
    // A 4x2 bitmap of 8 bits, two colors. Bottom row: two of color 5 and
    // two of 7; top row: four of 9; then the end of the bitmap.
    let mut dib = Vec::new();
    for w in [40u32, 4, 2, 1 | 8 << 16, 1, 8, 0, 0, 2, 0] {
        dib.extend_from_slice(&w.to_le_bytes());
    }
    dib.extend_from_slice(&[0; 8]);
    dib.extend_from_slice(&[2, 5, 2, 7, 0, 0, 4, 9, 0, 1]);
    let main = |a: &mut CodeAssembler, l: &Layout| {
        a.xor(ebx, ebx)?;
        call_with(a, l.import(0), &[Arg::I(0)])?;
        a.mov(esi, eax)?;
        let image = [Arg::Esi, Arg::I(3), Arg::I(0), Arg::I(0), Arg::I(0)];
        let flags = [Arg::I(LR_CREATEDIBSECTION)];
        call_with(a, l.import(1), &[&image[..], &flags[..]].concat())?;
        a.mov(esi, eax)?;
        a.test(esi, esi)?;
        check(a, true, 0)?;
        let out = l.at(DIBSECTION) as u32;
        call_with(a, l.import(2), &[Arg::Esi, Arg::I(84), Arg::I(out)])?;
        a.cmp(eax, 84)?;
        check(a, false, 1)?;
        // dsBmih.biCompression: plain rows.
        a.cmp(dword_ptr(l.at(DIBSECTION + 40)), 0)?;
        check(a, false, 2)?;
        a.mov(esi, dword_ptr(l.at(DIBSECTION + 20)))?;
        let mut no_bits = a.create_label();
        a.test(esi, esi)?;
        a.jz(no_bits)?;
        a.cmp(dword_ptr(esi), 0x0707_0505)?;
        check(a, false, 3)?;
        a.cmp(dword_ptr(esi + 4), 0x0909_0909)?;
        check(a, false, 4)?;
        a.set_label(&mut no_bits)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(
        BASE,
        None,
        imports,
        &[0; 0x200],
        &[("", &main)],
        &[(RT_BITMAP, 3, 0x409, &dib)],
    );
    let (code, text) = run_files("load_image_rle8", &[("T.EXE", exe)]);
    assert_eq!(code, 0x1F, "the checks that failed: {:05b} {text}", !code & 0x1F);
}

/// LoadImageA's LR_LOADTRANSPARENT and LR_LOADMAP3DCOLORS change the
/// color table of the bitmap it makes, as LoadImage's documentation has
/// it: the first pixel's entry becomes COLOR_WINDOW, or COLOR_3DFACE
/// with both flags, and the second flag turns 128, 192 and 223 grey
/// into COLOR_3DSHADOW, COLOR_3DFACE and COLOR_3DLIGHT. The resource
/// keeps its colors. The scheme's colors differ from the greys, so
/// each mapping shows, and its COLOR_3DFACE is the 223 grey, which the
/// first pixel's entry keeps with both flags. InstallShield 6 setups
/// (Anachronox) load their buttons' pictures this way, which have a
/// magenta background.
#[test]
fn load_image_maps_a_bitmaps_transparent_and_3d_colors() {
    let names: &[&str] = &[
        "GetModuleHandleA",
        "LoadImageA",
        "SetSysColors",
        "CreateCompatibleDC",
        "SelectObject",
        "GetDIBColorTable",
        "GetPixel",
    ];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &names[..1]),
        ("USER32.DLL", &names[1..3]),
        ("GDI32.DLL", &names[3..]),
    ];
    const RT_BITMAP: u16 = 2;
    const LR_LOADTRANSPARENT: u32 = 0x0020;
    const LR_LOADMAP3DCOLORS: u32 = 0x1000;
    const LR_CREATEDIBSECTION: u32 = 0x2000;
    const TABLE: u32 = 0x100;
    const SCHEME: u32 = 0x180;
    // COLOR_WINDOW, COLOR_3DSHADOW, COLOR_3DFACE and COLOR_3DLIGHT, and
    // the colors SetSysColors gives them: red and blue alike, so a
    // COLORREF and an RGBQUAD read the same.
    let (window, shadow, face, light) = (0x20_4020u32, 0x50_6050, 0xDF_DFDF, 0x70_A070);
    let mut data = vec![0u8; 0x200];
    for (i, w) in [5u32, 16, 15, 22, window, shadow, face, light].into_iter().enumerate() {
        let at = SCHEME as usize + 4 * i;
        data[at..at + 4].copy_from_slice(&w.to_le_bytes());
    }
    // A 2x1 bitmap of 4 bits with five colors, its first pixel magenta
    // (entry 1, in the byte's high half).
    let colors = [0x80_8080u32, 0xFF_00FF, 0xC0_C0C0, 0xDF_DFDF, 0x12_3456];
    let mut dib = Vec::new();
    for w in [40u32, 2, 1, 1 | 4 << 16, 0, 4, 0, 0, 5, 0] {
        dib.extend_from_slice(&w.to_le_bytes());
    }
    for c in colors {
        dib.extend_from_slice(&c.to_le_bytes());
    }
    dib.extend_from_slice(&[0x10, 0, 0, 0]);
    let both = [shadow, face, face, light, colors[4]];
    let mut transparent = colors;
    transparent[1] = window;
    let map_3d = [shadow, colors[1], face, light, colors[4]];
    let cases = [
        (LR_LOADTRANSPARENT | LR_LOADMAP3DCOLORS, both),
        (LR_LOADTRANSPARENT, transparent),
        (LR_LOADMAP3DCOLORS, map_3d),
        (0, colors),
    ];
    let main = |a: &mut CodeAssembler, l: &Layout| {
        a.xor(ebx, ebx)?;
        call_with(a, l.import(0), &[Arg::I(0)])?;
        a.mov(esi, eax)?;
        call_with(a, l.import(3), &[Arg::I(0)])?;
        a.mov(edi, eax)?;
        // LoadImageA, and the bitmap selected into the DC in EDI.
        let load = |a: &mut CodeAssembler, flags: u32| -> Result<(), IcedError> {
            let image = [Arg::Esi, Arg::I(3), Arg::I(0), Arg::I(0), Arg::I(0)];
            call_with(a, l.import(1), &[&image[..], &[Arg::I(flags)]].concat())?;
            a.push(eax)?;
            a.push(edi)?;
            a.call(l.import(4))
        };
        // A bitmap of GDI's, in the default scheme: its first pixel is
        // the button face's grey.
        load(a, LR_LOADTRANSPARENT | LR_LOADMAP3DCOLORS)?;
        a.push(0)?;
        a.push(0)?;
        a.push(edi)?;
        a.call(l.import(6))?;
        a.cmp(eax, 0xC0_C0C0)?;
        check(a, false, 0)?;
        let at = |offset: u32| Arg::I(l.at(offset) as u32);
        call_with(a, l.import(2), &[Arg::I(4), at(SCHEME), at(SCHEME + 16)])?;
        // The color tables of DIB sections, in the scheme set above.
        for (bit, (flags, want)) in cases.into_iter().enumerate() {
            load(a, flags | LR_CREATEDIBSECTION)?;
            a.push(l.at(TABLE) as i32)?;
            a.push(5)?;
            a.push(0)?;
            a.push(edi)?;
            a.call(l.import(5))?;
            let mut wrong = a.create_label();
            for (i, c) in want.into_iter().enumerate() {
                a.cmp(dword_ptr(l.at(TABLE + 4 * i as u32)), c as i32)?;
                a.jne(wrong)?;
            }
            a.set_label(&mut wrong)?;
            check(a, false, bit as u32 + 1)?;
        }
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(
        BASE,
        None,
        imports,
        &data,
        &[("", &main)],
        &[(RT_BITMAP, 3, 0x409, &dib)],
    );
    let (code, text) = run_files("load_image_3d_colors", &[("T.EXE", exe)]);
    assert_eq!(code, 0x1F, "the checks that failed: {:05b} {text}", !code & 0x1F);
}

/// LoadImageA of a bitmap file takes its bits where the file header's
/// bfOffBits says, as a GDI bitmap and as a DIB section, and from after
/// the color table when bfOffBits is 0, as Wine's LoadImage reads it.
/// GAP.BMP has four bytes between its table and its bits, ZERO.BMP a
/// bfOffBits of 0. Each is one magenta pixel, entry 1 of its table;
/// the gap's bytes and the file header's first are other entries.
#[test]
fn load_image_takes_a_bitmap_files_bits_at_bf_off_bits() {
    let names: &[&str] = &["LoadImageA", "CreateCompatibleDC", "SelectObject", "GetPixel"];
    let imports: &[(&str, &[&str])] = &[("USER32.DLL", &names[..1]), ("GDI32.DLL", &names[1..])];
    const LR_LOADFROMFILE: u32 = 0x0010;
    const LR_CREATEDIBSECTION: u32 = 0x2000;
    // A 1x1 bitmap of 8 bits, its table black and magenta.
    let file = |offset: u32, gap: usize| {
        let mut f = b"BM".to_vec();
        for w in [0u32, 0, offset] {
            f.extend_from_slice(&w.to_le_bytes());
        }
        for w in [40u32, 1, 1, 1 | 8 << 16, 0, 4, 0, 0, 2, 0, 0, 0xFF_00FF] {
            f.extend_from_slice(&w.to_le_bytes());
        }
        f.extend(std::iter::repeat_n(0, gap));
        f.extend_from_slice(&[1, 0, 0, 0]);
        f
    };
    let gap = file(14 + 40 + 8 + 4, 4);
    let zero = file(0, 0);
    let mut data = vec![0u8; 0x40];
    data[..8].copy_from_slice(b"GAP.BMP\0");
    data[0x10..0x19].copy_from_slice(b"ZERO.BMP\0");
    let main = |a: &mut CodeAssembler, l: &Layout| {
        a.xor(ebx, ebx)?;
        call_with(a, l.import(1), &[Arg::I(0)])?;
        a.mov(esi, eax)?;
        let mut bit = 0;
        for name in [0, 0x10] {
            for flags in [LR_LOADFROMFILE, LR_LOADFROMFILE | LR_CREATEDIBSECTION] {
                let path = Arg::I(l.at(name) as u32);
                let image = [Arg::I(0), path, Arg::I(0), Arg::I(0), Arg::I(0), Arg::I(flags)];
                call_with(a, l.import(0), &image)?;
                a.push(eax)?;
                a.push(esi)?;
                a.call(l.import(2))?;
                call_with(a, l.import(3), &[Arg::Esi, Arg::I(0), Arg::I(0)])?;
                a.cmp(eax, 0xFF_00FF)?;
                check(a, false, bit)?;
                bit += 1;
            }
        }
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, &data, &[("", &main)], &[]);
    let files = [("T.EXE", exe), ("GAP.BMP", gap), ("ZERO.BMP", zero)];
    let (code, text) = run_files("load_image_bf_off_bits", &files);
    assert_eq!(code, 0xF, "the checks that failed: {:04b} {text}", !code & 0xF);
}

/// LoadImageA of a bitmap with a cx and a cy stretches it to that size,
/// from a file and from the module's resources, as a GDI bitmap and as a
/// DIB section, as Windows does: Men in Black asks for a 38 by 36 icon
/// at 36 by 38 and makes a DirectDraw surface the size GetObjectA gives.
/// WIDE.BMP, and the resource 3 of the same DIB, are 2 by 1, magenta
/// then green, and are asked for at 4 by 2. For each case, a bit for the
/// width and the height, and one for magenta at (0, 1) and green at
/// (3, 0).
#[test]
fn load_image_stretches_a_bitmap_to_the_size_asked_for() {
    let names: &[&str] = &[
        "GetModuleHandleA",
        "LoadImageA",
        "CreateCompatibleDC",
        "SelectObject",
        "GetPixel",
        "GetObjectA",
    ];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &names[..1]),
        ("USER32.DLL", &names[1..2]),
        ("GDI32.DLL", &names[2..]),
    ];
    const RT_BITMAP: u16 = 2;
    const LR_LOADFROMFILE: u32 = 0x0010;
    const LR_CREATEDIBSECTION: u32 = 0x2000;
    const MAGENTA: u32 = 0xFF_00FF;
    const GREEN: u32 = 0xFF00;
    // A 2x1 bitmap of 8 bits, its table black, magenta and green.
    let mut wide = b"BM".to_vec();
    for w in [0u32, 0, 14 + 40 + 12] {
        wide.extend_from_slice(&w.to_le_bytes());
    }
    for w in [40u32, 2, 1, 1 | 8 << 16, 0, 4, 0, 0, 3, 0, 0, 0xFF_00FF, 0xFF00] {
        wide.extend_from_slice(&w.to_le_bytes());
    }
    wide.extend_from_slice(&[1, 2, 0, 0]);
    // The resource: the file without its BITMAPFILEHEADER.
    let dib = wide[14..].to_vec();
    // The name, GetObjectA's BITMAP at 0x20, the two pixels at 0x38 and
    // the module's handle at 0x40.
    let mut data = vec![0u8; 0x48];
    data[..9].copy_from_slice(b"WIDE.BMP\0");
    // Whether from the file, and the flags.
    let cases = [
        (true, LR_LOADFROMFILE),
        (true, LR_LOADFROMFILE | LR_CREATEDIBSECTION),
        (false, 0),
        (false, LR_CREATEDIBSECTION),
    ];
    let main = |a: &mut CodeAssembler, l: &Layout| {
        let at = |offset: u32| l.at(offset) as u32;
        a.xor(ebx, ebx)?;
        call_with(a, l.import(0), &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(0x40)), eax)?;
        call_with(a, l.import(2), &[Arg::I(0)])?;
        a.mov(esi, eax)?;
        for (i, (file, flags)) in cases.into_iter().enumerate() {
            let bit = 2 * i as u32;
            // LoadImageA(module, name, IMAGE_BITMAP, 4, 2, flags).
            for value in [flags, 2, 4, 0] {
                a.push(value as i32)?;
            }
            if file {
                a.push(at(0) as i32)?;
                a.push(0)?;
            } else {
                a.push(3)?;
                a.push(dword_ptr(l.at(0x40)))?;
            }
            a.call(l.import(1))?;
            a.mov(edi, eax)?;
            // GetObjectA(bitmap, 24, BITMAP).
            a.push(at(0x20) as i32)?;
            a.push(24)?;
            a.push(edi)?;
            a.call(l.import(5))?;
            check_all(a, &[(at(0x24), 4), (at(0x28), 2)], bit)?;
            a.push(edi)?;
            a.push(esi)?;
            a.call(l.import(3))?;
            call_with(a, l.import(4), &[Arg::Esi, Arg::I(0), Arg::I(1)])?;
            a.mov(dword_ptr(l.at(0x38)), eax)?;
            call_with(a, l.import(4), &[Arg::Esi, Arg::I(3), Arg::I(0)])?;
            a.mov(dword_ptr(l.at(0x3C)), eax)?;
            check_all(a, &[(at(0x38), MAGENTA), (at(0x3C), GREEN)], bit + 1)?;
        }
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(
        BASE,
        None,
        imports,
        &data,
        &[("", &main)],
        &[(RT_BITMAP, 3, 0x409, &dib)],
    );
    let files = [("T.EXE", exe), ("WIDE.BMP", wide)];
    let (code, text) = run_files("load_image_stretch", &files);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b} {text}", !code);
}

/// LoadLibraryA of files Windows 95 can't load: an empty one is in a bad
/// format, and one whose PE header has no optional header gives
/// ERROR_GEN_FAILURE, as Wine's loader test found on Windows 9x.
#[test]
fn a_dll_that_is_not_an_image_is_refused() {
    let mut bad = vec![0u8; 0x40];
    bad[..2].copy_from_slice(b"MZ");
    bad[0x3C] = 0x40;
    bad.extend_from_slice(b"PE\0\0");
    let mut header = [0u8; 20];
    header[..2].copy_from_slice(&0x14Cu16.to_le_bytes());
    header[2] = 1;
    header[18..].copy_from_slice(&0x2002u16.to_le_bytes());
    bad.extend_from_slice(&header);
    let mut section = [0u8; 40];
    section[..7].copy_from_slice(b".rodata");
    bad.extend_from_slice(&section);
    bad.extend_from_slice(b"section data\0\0\0\0");
    let names: &[&str] = &["LoadLibraryA", "GetLastError"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let main = |a: &mut CodeAssembler, l: &Layout| {
        a.xor(ebx, ebx)?;
        for (bit, (at, error)) in [(0u32, 11u32), (10, 31)].into_iter().enumerate() {
            let mut wrong = a.create_label();
            a.push(l.at(at) as i32)?;
            a.call(l.import(0))?;
            a.mov(esi, eax)?;
            a.call(l.import(1))?;
            a.cmp(eax, error as i32)?;
            a.jne(wrong)?;
            a.test(esi, esi)?;
            a.set_label(&mut wrong)?;
            check(a, false, bit as u32)?;
        }
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(
        BASE,
        None,
        imports,
        b"EMPTY.DLL\0BAD.DLL\0",
        &[("", &main)],
        &[],
    );
    let (code, _) = run_files(
        "dll_bad",
        &[("T.EXE", exe), ("EMPTY.DLL", Vec::new()), ("BAD.DLL", bad)],
    );
    assert_eq!(code, 3, "the checks that failed: {:02b}", !code & 3);
}

/// A profile written through DOS's files reads back, and is on the disk
/// as Windows writes it; a bit each in the exit code.
#[test]
fn a_program_writes_and_reads_a_profile() {
    let names: &[&str] = &[
        "WritePrivateProfileStringA",
        "GetPrivateProfileIntA",
        "GetPrivateProfileStringA",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The section, key, value and file; a buffer at 0x20.
    let mut data = b"App\0key\x0042\0.\\T.INI\0".to_vec();
    data.resize(0x40, 0);
    let (code, _) = run(
        "profile",
        program(BASE, false, imports, &data, |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            a.xor(ebx, ebx)?;
            a.push(l.at(0x0B) as i32)?;
            a.push(l.at(0x08) as i32)?;
            a.push(l.at(0x04) as i32)?;
            a.push(l.at(0x00) as i32)?;
            a.call(f("WritePrivateProfileStringA"))?;
            a.cmp(eax, 1)?;
            a.sete(bl)?;
            // The value as a number.
            a.push(l.at(0x0B) as i32)?;
            a.push(7)?;
            a.push(l.at(0x04) as i32)?;
            a.push(l.at(0x00) as i32)?;
            a.call(f("GetPrivateProfileIntA"))?;
            a.cmp(eax, 42)?;
            a.sete(al)?;
            a.shl(al, 1)?;
            a.or(bl, al)?;
            // The section's keys: "key" and its zero, 4 bytes.
            a.push(l.at(0x0B) as i32)?;
            a.push(0x20)?;
            a.push(l.at(0x20) as i32)?;
            a.push(l.at(0x0A) as i32)?;
            a.push(0)?;
            a.push(l.at(0x00) as i32)?;
            a.call(f("GetPrivateProfileStringA"))?;
            a.cmp(eax, 4)?;
            a.sete(al)?;
            a.shl(al, 2)?;
            a.or(bl, al)?;
            // A key that isn't there gives the default.
            a.push(l.at(0x0B) as i32)?;
            a.push(7)?;
            a.push(l.at(0x00) as i32)?;
            a.push(l.at(0x00) as i32)?;
            a.call(f("GetPrivateProfileIntA"))?;
            a.cmp(eax, 7)?;
            a.sete(al)?;
            a.shl(al, 3)?;
            a.or(bl, al)?;
            a.mov(eax, ebx)?;
            a.ret()
        }),
    );
    assert_eq!(code, 0xF, "the checks that failed: {:04b}", !code & 0xF);
    let file = fs::read("target/test_win32/profile/T.INI").unwrap();
    assert_eq!(file, b"[App]\r\nkey=42\r\n");
}

/// FormatMessageA's inserts, EnumSystemLocalesA calling the program
/// back, MulDiv, GetDateFormatA, the performance counter's rate and
/// lstrcmpiA; a bit each in the exit code.
#[test]
fn a_program_formats_text_and_enumerates_locales() {
    let names: &[&str] = &[
        "FormatMessageA",
        "EnumSystemLocalesA",
        "MulDiv",
        "GetDateFormatA",
        "QueryPerformanceFrequency",
        "lstrcmpiA",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The message, its string insert, two strings to compare, a date
    // picture and the date (2 January 2000); the inserts' array at 0x40,
    // the callback's count at 0x48, the rate at 0x50 and buffers at 0x60
    // and 0xA0.
    let mut data = vec![0u8; 0xC0];
    data[0x00..0x09].copy_from_slice(b"%1!d!-%2\0");
    data[0x10..0x12].copy_from_slice(b"x\0");
    data[0x14..0x18].copy_from_slice(b"abc\0");
    data[0x18..0x1C].copy_from_slice(b"ABC\0");
    data[0x20..0x2F].copy_from_slice(b"yyyy-MM-dd ddd\0");
    data[0x30..0x38].copy_from_slice(&[0xD0, 0x07, 1, 0, 0, 0, 2, 0]);
    data[0x40] = 5;
    let (code, _) = run(
        "format",
        program(BASE, false, imports, &data, |a, l| {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            a.xor(ebx, ebx)?;
            // "%1!d!-%2" with 5 and "x" from an array: "5-x".
            a.mov(dword_ptr(l.at(0x44)), l.at(0x10) as u32)?;
            a.push(l.at(0x40) as i32)?;
            a.push(0x40)?;
            a.push(l.at(0x60) as i32)?;
            a.push(0)?;
            a.push(0)?;
            a.push(l.at(0x00) as i32)?;
            a.push(0x2400)?;
            a.call(f("FormatMessageA"))?;
            a.cmp(eax, 3)?;
            a.sete(bl)?;
            a.cmp(dword_ptr(l.at(0x60)), 0x0078_2D35)?;
            a.sete(al)?;
            a.and(bl, al)?;
            // Every locale of win32_locale, then TRUE. The call over
            // the callback pushes its address, the first argument.
            let mut enumerate = a.create_label();
            a.push(1)?;
            a.call(enumerate)?;
            // The callback: counts its calls and goes on.
            a.add(dword_ptr(l.at(0x48)), 1)?;
            a.mov(eax, 1)?;
            a.ret_1(4)?;
            a.set_label(&mut enumerate)?;
            a.call(f("EnumSystemLocalesA"))?;
            let locales = rust_dos::win32::nls::LOCALES.len() as u32;
            a.cmp(dword_ptr(l.at(0x48)), locales)?;
            a.sete(cl)?;
            a.cmp(eax, 1)?;
            a.sete(al)?;
            a.and(al, cl)?;
            a.shl(al, 1)?;
            a.or(bl, al)?;
            // 10 * 3 / 4 = 7.5, rounded up.
            a.push(4)?;
            a.push(3)?;
            a.push(10)?;
            a.call(f("MulDiv"))?;
            a.cmp(eax, 8)?;
            a.sete(al)?;
            a.shl(al, 2)?;
            a.or(bl, al)?;
            // "2000-01-02 Sun", the day of the week worked out.
            a.push(0x20)?;
            a.push(l.at(0xA0) as i32)?;
            a.push(l.at(0x20) as i32)?;
            a.push(l.at(0x30) as i32)?;
            a.push(0)?;
            a.push(0x409)?;
            a.call(f("GetDateFormatA"))?;
            a.cmp(eax, 15)?;
            a.sete(cl)?;
            a.cmp(dword_ptr(l.at(0xAB)), 0x006E_7553)?;
            a.sete(al)?;
            a.and(al, cl)?;
            a.shl(al, 3)?;
            a.or(bl, al)?;
            // The PIT's rate.
            a.push(l.at(0x50) as i32)?;
            a.call(f("QueryPerformanceFrequency"))?;
            a.cmp(dword_ptr(l.at(0x50)), 1_193_182)?;
            a.sete(al)?;
            a.shl(al, 4)?;
            a.or(bl, al)?;
            // The same but for case.
            a.push(l.at(0x18) as i32)?;
            a.push(l.at(0x14) as i32)?;
            a.call(f("lstrcmpiA"))?;
            a.test(eax, eax)?;
            a.sete(al)?;
            a.shl(al, 5)?;
            a.or(bl, al)?;
            a.mov(eax, ebx)?;
            a.ret()
        }),
    );
    assert_eq!(code, 0x3F, "the checks that failed: {:06b}", !code & 0x3F);
}

/// Data for a test program: strings and buffers, each at its offset.
#[derive(Default)]
struct Data(Vec<u8>);

impl Data {
    /// Add `bytes` on a four-byte boundary: their offset.
    fn add(&mut self, bytes: &[u8]) -> u32 {
        self.0.resize(self.0.len().next_multiple_of(4), 0);
        let at = self.0.len() as u32;
        self.0.extend_from_slice(bytes);
        at
    }

    /// Add `text` and a 0.
    fn text(&mut self, text: &str) -> u32 {
        let at = self.add(text.as_bytes());
        self.0.push(0);
        at
    }
}

#[test]
fn a_program_prints_with_msvcrt() {
    let names: &[&str] = &["printf", "exit"];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.dll", names)];
    let format = "%d|%5i|%-5u|%x|%X|%o|%c|%s|%.2s|%08.3f|%e|%g|%p|%I64d|%hd|%+d|%#x|%%|%n\n";
    let mut d = Data::default();
    let format_at = d.text(format);
    let count_format = d.text("%d %.1f %s\n");
    let abc = d.text("abc");
    let xyz = d.text("xyz");
    let doubles = d.add(
        &[1.23456f64, 12345.678, 0.0001, -2.25]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<u8>>(),
    );
    let count = d.add(&[0; 4]);
    let exe = program(BASE, false, imports, &d.0, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let double = |a: &mut CodeAssembler, i: u32| -> Result<(), IcedError> {
            a.push(dword_ptr(l.at(doubles + 8 * i + 4)))?;
            a.push(dword_ptr(l.at(doubles + 8 * i)))
        };
        // Pushed last first.
        a.push(l.at(count) as i32)?;
        a.push(255)?;
        a.push(5)?;
        a.push(70000)?;
        a.push(1)?;
        a.push(0)?;
        a.push(0x1234)?;
        double(a, 2)?;
        double(a, 1)?;
        double(a, 0)?;
        a.push(l.at(xyz) as i32)?;
        a.push(l.at(abc) as i32)?;
        a.push(b'A' as i32)?;
        a.push(8)?;
        a.push(255)?;
        a.push(255)?;
        a.push(7)?;
        a.push(42)?;
        a.push(-42)?;
        a.push(l.at(format_at) as i32)?;
        a.call(f("printf"))?;
        a.add(esp, 4 * 22)?;
        a.push(l.at(abc) as i32)?;
        double(a, 3)?;
        a.push(dword_ptr(l.at(count)))?;
        a.push(l.at(count_format) as i32)?;
        a.call(f("printf"))?;
        a.add(esp, 20)?;
        a.push(3)?;
        a.call(f("exit"))?;
        a.int3()
    });
    let (code, text) = run("msvcrt_printf", exe);
    let line = "-42|   42|7    |ff|FF|10|A|abc|xy|0001.235|1.234568e+004|0.0001|\
                00001234|4294967296|4464|+5|0xff|%|";
    assert_eq!(text, format!("{}\r\n{} -2.3 abc\r\n", line, line.len()));
    assert_eq!(code, 3);
}

/// A width of 2^31 - 1 fills the buffer _snprintf has and no more, and
/// says it didn't fit.
#[test]
fn a_huge_printf_width_fills_only_the_buffer() {
    let names: &[&str] = &["_snprintf", "exit"];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.dll", names)];
    let mut d = Data::default();
    let format = d.text("%*d");
    let buffer = d.add(&[b'x'; 12]);
    let exe = program(BASE, false, imports, &d.0, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.push(1)?;
        a.push(0x7FFF_FFFF)?;
        a.push(l.at(format) as i32)?;
        a.push(8)?;
        a.push(l.at(buffer) as i32)?;
        a.call(f("_snprintf"))?;
        a.add(esp, 20)?;
        // -1, and the ninth byte untouched: 0xFF ^ 'x' ^ 'x'.
        a.movzx(ecx, byte_ptr(l.at(buffer + 8)))?;
        a.xor(eax, ecx)?;
        a.xor(eax, b'x' as i32)?;
        a.push(eax)?;
        a.call(f("exit"))?;
        a.int3()
    });
    let (code, text) = run("msvcrt_width", exe);
    assert_eq!(code, 0xFF, "{}", text);
}

#[test]
fn a_program_uses_msvcrt_files_heap_and_callbacks() {
    let names: &[&str] = &[
        "fopen",
        "fprintf",
        "fputs",
        "fclose",
        "fread",
        "fgets",
        "strcmp",
        "malloc",
        "realloc",
        "free",
        "_msize",
        "qsort",
        "memcmp",
        "atexit",
        "puts",
        "sscanf",
        "_setjmp3",
        "longjmp",
        "exit",
        "strtol",
        "_except_handler3",
        "_local_unwind2",
        "printf",
    ];
    let imports: &[(&str, &[&str])] =
        &[("MSVCRT.dll", names), ("KERNEL32.dll", &["RaiseException"])];
    let mut d = Data::default();
    let name = d.text("T.TXT");
    let w = d.text("w");
    let r = d.text("r");
    let rb = d.text("rb");
    let line_format = d.text("%s %d\n");
    let line = d.text("line");
    let second = d.text("second\n");
    let first_line = d.text("line 7\n");
    let bye = d.text("bye");
    let bits_format = d.text("%x\n");
    let scan_text = d.text("12 abc 0x1F");
    let scan_format = d.text("%d %s %x");
    let number = d.text("  -0x7fz");
    let numbers = d.add(
        &[5u32, 3, 9, 1, 7]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<u8>>(),
    );
    let sorted = d.add(
        &[1u32, 3, 5, 7, 9]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<u8>>(),
    );
    let buffer = d.add(&[0; 100]);
    let scanned = d.add(&[0; 16]);
    let jump = d.add(&[0; 64]);
    let scope = d.add(&[0; 24]);
    let bits = d.add(&[0; 4]);
    let end = d.add(&[0; 4]);
    let data_len = d.0.len() as u32;
    let exe = program(BASE, false, imports, &d.0, |a, l| {
        // The code is assembled once to find where the callbacks are.
        let code = |a: &mut CodeAssembler, at: [u32; 5]| -> Result<[CodeLabel; 5], IcedError> {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let mut compare = a.create_label();
            let mut at_exit = a.create_label();
            let mut filter = a.create_label();
            let mut handler = a.create_label();
            let mut finally = a.create_label();
            let mut after_jump = a.create_label();
            let mut after_try = a.create_label();
            let set = |a: &mut CodeAssembler, bit: u32| a.or(dword_ptr(l.at(bits)), bit as i32);
            // Write two lines, then read them back raw (CR LF on the disk)
            // and as text.
            a.push(l.at(w) as i32)?;
            a.push(l.at(name) as i32)?;
            a.call(f("fopen"))?;
            a.add(esp, 8)?;
            a.mov(esi, eax)?;
            a.push(7)?;
            a.push(l.at(line) as i32)?;
            a.push(l.at(line_format) as i32)?;
            a.push(esi)?;
            a.call(f("fprintf"))?;
            a.add(esp, 16)?;
            a.push(esi)?;
            a.push(l.at(second) as i32)?;
            a.call(f("fputs"))?;
            a.add(esp, 8)?;
            a.push(esi)?;
            a.call(f("fclose"))?;
            a.add(esp, 4)?;
            a.push(l.at(rb) as i32)?;
            a.push(l.at(name) as i32)?;
            a.call(f("fopen"))?;
            a.add(esp, 8)?;
            a.mov(esi, eax)?;
            a.push(esi)?;
            a.push(100)?;
            a.push(1)?;
            a.push(l.at(buffer) as i32)?;
            a.call(f("fread"))?;
            a.add(esp, 16)?;
            a.cmp(eax, 16)?;
            let mut skip = a.create_label();
            a.jne(skip)?;
            set(a, 1)?;
            a.set_label(&mut skip)?;
            a.push(esi)?;
            a.call(f("fclose"))?;
            a.add(esp, 4)?;
            a.push(l.at(r) as i32)?;
            a.push(l.at(name) as i32)?;
            a.call(f("fopen"))?;
            a.add(esp, 8)?;
            a.mov(esi, eax)?;
            a.push(esi)?;
            a.push(100)?;
            a.push(l.at(buffer) as i32)?;
            a.call(f("fgets"))?;
            a.add(esp, 12)?;
            a.push(l.at(first_line) as i32)?;
            a.push(l.at(buffer) as i32)?;
            a.call(f("strcmp"))?;
            a.add(esp, 8)?;
            let mut skip = a.create_label();
            a.test(eax, eax)?;
            a.jne(skip)?;
            set(a, 2)?;
            a.set_label(&mut skip)?;
            a.push(esi)?;
            a.call(f("fclose"))?;
            a.add(esp, 4)?;
            // The heap: a block grown keeps its size.
            a.push(16)?;
            a.call(f("malloc"))?;
            a.add(esp, 4)?;
            a.push(3000)?;
            a.push(eax)?;
            a.call(f("realloc"))?;
            a.add(esp, 8)?;
            a.mov(esi, eax)?;
            a.push(esi)?;
            a.call(f("_msize"))?;
            a.add(esp, 4)?;
            let mut skip = a.create_label();
            a.cmp(eax, 3000)?;
            a.jne(skip)?;
            set(a, 4)?;
            a.set_label(&mut skip)?;
            a.push(esi)?;
            a.call(f("free"))?;
            a.add(esp, 4)?;
            // qsort with the program's compare function.
            a.mov(eax, at[0])?;
            a.push(eax)?;
            a.push(4)?;
            a.push(5)?;
            a.push(l.at(numbers) as i32)?;
            a.call(f("qsort"))?;
            a.add(esp, 16)?;
            a.push(20)?;
            a.push(l.at(sorted) as i32)?;
            a.push(l.at(numbers) as i32)?;
            a.call(f("memcmp"))?;
            a.add(esp, 12)?;
            let mut skip = a.create_label();
            a.test(eax, eax)?;
            a.jne(skip)?;
            set(a, 8)?;
            a.set_label(&mut skip)?;
            // sscanf: three conversions.
            a.push(l.at(scanned + 4) as i32)?;
            a.push(l.at(scanned + 8) as i32)?;
            a.push(l.at(scanned) as i32)?;
            a.push(l.at(scan_format) as i32)?;
            a.push(l.at(scan_text) as i32)?;
            a.call(f("sscanf"))?;
            a.add(esp, 20)?;
            let mut skip = a.create_label();
            a.cmp(eax, 3)?;
            a.jne(skip)?;
            a.cmp(dword_ptr(l.at(scanned)), 12)?;
            a.jne(skip)?;
            a.cmp(dword_ptr(l.at(scanned + 4)), 0x1F)?;
            a.jne(skip)?;
            set(a, 0x10)?;
            a.set_label(&mut skip)?;
            // strtol: the end after the digits.
            a.push(16)?;
            a.push(l.at(end) as i32)?;
            a.push(l.at(number) as i32)?;
            a.call(f("strtol"))?;
            a.add(esp, 12)?;
            let mut skip = a.create_label();
            a.cmp(eax, -0x7F)?;
            a.jne(skip)?;
            a.cmp(dword_ptr(l.at(end)), l.at(number + 7) as i32)?;
            a.jne(skip)?;
            set(a, 0x20)?;
            a.set_label(&mut skip)?;
            // setjmp, then longjmp back to it with 5.
            a.push(0)?;
            a.push(l.at(jump) as i32)?;
            a.call(f("_setjmp3"))?;
            a.add(esp, 8)?;
            a.cmp(eax, 5)?;
            a.je(after_jump)?;
            a.push(5)?;
            a.push(l.at(jump) as i32)?;
            a.call(f("longjmp"))?;
            a.int3()?;
            a.set_label(&mut after_jump)?;
            set(a, 0x40)?;
            // __try with a filter and handler at level 0, a __finally at 1.
            a.mov(eax, at[2])?;
            a.mov(dword_ptr(l.at(scope + 4)), eax)?;
            a.mov(eax, at[3])?;
            a.mov(dword_ptr(l.at(scope + 8)), eax)?;
            a.mov(dword_ptr(l.at(scope)), -1)?;
            a.mov(dword_ptr(l.at(scope + 12)), 0)?;
            a.mov(dword_ptr(l.at(scope + 16)), 0)?;
            a.mov(eax, at[4])?;
            a.mov(dword_ptr(l.at(scope + 20)), eax)?;
            a.push(ebp)?;
            a.mov(ebp, esp)?;
            a.push(-1)?;
            a.push(l.at(scope) as i32)?;
            a.push(f("_except_handler3"))?;
            a.push(dword_ptr(0u64).fs())?;
            a.mov(dword_ptr(0u64).fs(), esp)?;
            a.sub(esp, 8)?;
            a.mov(dword_ptr(ebp - 0x18), esp)?;
            // __finally run by _local_unwind2, as for a return from it.
            a.mov(dword_ptr(ebp - 4), 1)?;
            a.lea(eax, dword_ptr(ebp - 0x10))?;
            a.push(0)?;
            a.push(eax)?;
            a.call(f("_local_unwind2"))?;
            a.add(esp, 8)?;
            a.cmp(dword_ptr(ebp - 4), 0)?;
            let mut skip = a.create_label();
            a.jne(skip)?;
            set(a, 0x80)?;
            a.set_label(&mut skip)?;
            a.push(0)?;
            a.push(0)?;
            a.push(0)?;
            a.push(0xE000_0001u32 as i32)?;
            a.call(dword_ptr(l.iat[names.len()] as u64))?;
            a.int3()?;
            a.set_label(&mut handler)?;
            a.mov(esp, dword_ptr(ebp - 0x18))?;
            a.cmp(dword_ptr(ebp - 4), -1)?;
            a.jne(after_try)?;
            set(a, 0x100)?;
            a.set_label(&mut after_try)?;
            a.mov(ecx, dword_ptr(ebp - 0x10))?;
            a.mov(dword_ptr(0u64).fs(), ecx)?;
            a.mov(esp, ebp)?;
            a.pop(ebp)?;
            // atexit's function runs at exit.
            a.mov(eax, at[1])?;
            a.push(eax)?;
            a.call(f("atexit"))?;
            a.add(esp, 4)?;
            a.push(dword_ptr(l.at(bits)))?;
            a.push(l.at(bits_format) as i32)?;
            a.call(f("printf"))?;
            a.add(esp, 8)?;
            a.push(0)?;
            a.call(f("exit"))?;
            a.int3()?;

            a.set_label(&mut compare)?;
            a.mov(eax, dword_ptr(esp + 4))?;
            a.mov(eax, dword_ptr(eax))?;
            a.mov(ecx, dword_ptr(esp + 8))?;
            a.sub(eax, dword_ptr(ecx))?;
            a.ret()?;

            a.set_label(&mut at_exit)?;
            a.push(l.at(bye) as i32)?;
            a.call(f("puts"))?;
            a.add(esp, 4)?;
            a.ret()?;

            // The filter: the handler for E0000001h, seen through the frame.
            a.set_label(&mut filter)?;
            a.mov(eax, dword_ptr(ebp - 0x14))?;
            a.mov(eax, dword_ptr(eax))?;
            a.cmp(dword_ptr(eax), 0xE000_0001u32 as i32)?;
            a.sete(al)?;
            a.movzx(eax, al)?;
            a.ret()?;

            a.set_label(&mut finally)?;
            a.cmp(dword_ptr(ebp - 4), 0)?;
            let mut skip = a.create_label();
            a.jne(skip)?;
            set(a, 0x200)?;
            a.set_label(&mut skip)?;
            a.ret()?;
            Ok([compare, at_exit, filter, handler, finally])
        };
        let labels = code(a, [0; 5])?;
        let ip = (l.data + data_len).next_multiple_of(0x1000) as u64;
        let options = iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
        let result = a.assemble_options(ip, options)?;
        let mut at = [0; 5];
        for (i, label) in labels.iter().enumerate() {
            at[i] = result.label_ip(label)? as u32;
        }
        a.reset();
        code(a, at)?;
        Ok(())
    });
    let (code, text) = run("msvcrt_files", exe);
    let file = PathBuf::from("target/test_win32/msvcrt_files/T.TXT");
    assert_eq!(fs::read(&file).unwrap(), b"line 7\r\nsecond\r\n");
    assert_eq!(text, "3ff\r\nbye\r\n");
    assert_eq!(code, 0);
}

/// qsort isn't stable, and bsearch finds one of the elements equal to the
/// key: which order and which element a program gets depends on the
/// steps each takes. Max Payne sorts its font's characters by width
/// before it packs them into the font's texture, and another order of
/// the characters of equal width gave its menu text other pixels. The
/// orders here are what MSVCRT.DLL 6.00.8337 gives these elements, key
/// and tag each, compared by key alone.
#[test]
fn msvcrt_qsort_and_bsearch_order_equal_elements_as_visual_cpp_6() {
    let names: &[&str] = &["qsort", "bsearch", "printf", "exit"];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.dll", names)];
    let keys = [0u32, 1, 2, 1, 2, 1, 0, 2, 1, 0, 0, 2, 1, 1, 2, 1, 0];
    let mut d = Data::default();
    let tag_format = d.text("%d ");
    let none = d.text("- ");
    let elements = d.add(
        &keys
            .iter()
            .enumerate()
            .flat_map(|(tag, key)| [key.to_le_bytes(), (tag as u32).to_le_bytes()])
            .flatten()
            .collect::<Vec<u8>>(),
    );
    let key = d.add(&[0; 4]);
    let data_len = d.0.len() as u32;
    let count = keys.len() as i32;
    let exe = program(BASE, false, imports, &d.0, |a, l| {
        // Assembled once to find where the compare function is.
        let code = |a: &mut CodeAssembler, compare_at: u32| -> Result<CodeLabel, IcedError> {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let mut compare = a.create_label();
            // (mov is the same length for every address, push isn't.)
            a.mov(edi, compare_at)?;
            a.push(edi)?;
            a.push(8)?;
            a.push(count)?;
            a.push(l.at(elements) as i32)?;
            a.call(f("qsort"))?;
            a.add(esp, 16)?;
            // The tags in their order.
            a.xor(esi, esi)?;
            let mut next = a.create_label();
            a.set_label(&mut next)?;
            a.push(dword_ptr(esi * 8 + l.at(elements + 4)))?;
            a.push(l.at(tag_format) as i32)?;
            a.call(f("printf"))?;
            a.add(esp, 8)?;
            a.inc(esi)?;
            a.cmp(esi, count)?;
            a.jb(next)?;
            // The element bsearch finds for the keys 0 to 3.
            a.xor(esi, esi)?;
            let mut search = a.create_label();
            a.set_label(&mut search)?;
            a.mov(dword_ptr(l.at(key)), esi)?;
            a.push(edi)?;
            a.push(8)?;
            a.push(count)?;
            a.push(l.at(elements) as i32)?;
            a.push(l.at(key) as i32)?;
            a.call(f("bsearch"))?;
            a.add(esp, 20)?;
            let mut found = a.create_label();
            let mut printed = a.create_label();
            a.test(eax, eax)?;
            a.jne(found)?;
            a.push(l.at(none) as i32)?;
            a.call(f("printf"))?;
            a.add(esp, 4)?;
            a.jmp(printed)?;
            a.set_label(&mut found)?;
            a.push(dword_ptr(eax + 4))?;
            a.push(l.at(tag_format) as i32)?;
            a.call(f("printf"))?;
            a.add(esp, 8)?;
            a.set_label(&mut printed)?;
            a.inc(esi)?;
            a.cmp(esi, 4)?;
            a.jb(search)?;
            a.push(0)?;
            a.call(f("exit"))?;
            a.int3()?;
            // compare(a, b): the keys' order.
            a.set_label(&mut compare)?;
            a.mov(eax, dword_ptr(esp + 4))?;
            a.mov(eax, dword_ptr(eax))?;
            a.mov(ecx, dword_ptr(esp + 8))?;
            a.sub(eax, dword_ptr(ecx))?;
            a.ret()?;
            Ok(compare)
        };
        let label = code(a, 0)?;
        let ip = (l.data + data_len).next_multiple_of(0x1000) as u64;
        let options = iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
        let result = a.assemble_options(ip, options)?;
        let compare_at = result.label_ip(&label)? as u32;
        a.reset();
        code(a, compare_at)?;
        Ok(())
    });
    let (code, text) = run("msvcrt_sort", exe);
    assert_eq!(
        text, "9 16 6 10 0 5 3 1 8 13 12 15 11 14 4 2 7 10 8 11 - ",
        "the order and the elements found"
    );
    assert_eq!(code, 0);
}

#[test]
fn a_program_catches_its_cxx_exceptions() {
    let names: &[&str] = &["__CxxFrameHandler", "_CxxThrowException", "printf", "exit"];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.dll", names)];
    let mut d = Data::default();
    let boom = d.text("boom");
    let bits_format = d.text("%x\n");
    // A char * thrown: its type, the type it can be caught as, the list
    // of those and the ThrowInfo.
    let char_pointer = d.add(&[0; 8]);
    d.text(".PAD");
    let catchable = d.add(&[0; 28]);
    let list = d.add(&[0; 8]);
    let throw_info = d.add(&[0; 16]);
    let thrown = d.add(&[0; 4]);
    // The outer function: a try (state 0) with a catch (char *) into
    // EBP - 14h. The inner one: an object (state 0), destroyed by
    // `destroy`, and a try (state 1) with a catch (...) that throws the
    // exception on with `throw;`.
    let outer = d.add(&[0; 28]);
    let outer_unwind = d.add(&[0; 16]);
    let outer_try = d.add(&[0; 20]);
    let outer_handler = d.add(&[0; 16]);
    let inner = d.add(&[0; 28]);
    let inner_unwind = d.add(&[0; 24]);
    let inner_try = d.add(&[0; 20]);
    let inner_handler = d.add(&[0; 16]);
    let destroyed = d.add(&[0; 4]);
    let bits = d.add(&[0; 4]);
    let outer_esp = d.add(&[0; 4]);
    let data_len = d.0.len() as u32;
    let exe = program(BASE, false, imports, &d.0, |a, l| {
        let code = |a: &mut CodeAssembler, at: [u32; 6]| -> Result<[CodeLabel; 6], IcedError> {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let mut outer_thunk = a.create_label();
            let mut inner_thunk = a.create_label();
            let mut outer_catch = a.create_label();
            let mut inner_catch = a.create_label();
            let mut destroy = a.create_label();
            let mut after = a.create_label();
            let mut inner_function = a.create_label();
            let mut thrower = a.create_label();
            let set = |a: &mut CodeAssembler, bit: u32| a.or(dword_ptr(l.at(bits)), bit as i32);
            let put = |a: &mut CodeAssembler, offset: u32, value: u32| {
                a.mov(dword_ptr(l.at(offset)), value as i32)
            };
            let data = |offset: u32| l.at(offset) as u32;
            // The tables.
            put(a, catchable, 1)?;
            put(a, catchable + 4, data(char_pointer))?;
            put(a, catchable + 12, u32::MAX)?;
            put(a, catchable + 20, 4)?;
            put(a, list, 1)?;
            put(a, list + 4, data(catchable))?;
            put(a, throw_info + 12, data(list))?;
            for (info, states, unwind, entry) in
                [(outer, 2, outer_unwind, outer_try), (inner, 3, inner_unwind, inner_try)]
            {
                put(a, info, 0x1993_0520)?;
                put(a, info + 4, states)?;
                put(a, info + 8, data(unwind))?;
                put(a, info + 12, 1)?;
                put(a, info + 16, data(entry))?;
            }
            put(a, outer_unwind, u32::MAX)?;
            put(a, outer_unwind + 8, u32::MAX)?;
            put(a, outer_try + 8, 1)?;
            put(a, outer_try + 12, 1)?;
            put(a, outer_try + 16, data(outer_handler))?;
            put(a, outer_handler + 4, data(char_pointer))?;
            put(a, outer_handler + 8, -0x14i32 as u32)?;
            put(a, outer_handler + 12, at[2])?;
            put(a, inner_unwind, u32::MAX)?;
            put(a, inner_unwind + 4, at[4])?;
            put(a, inner_try, 1)?;
            put(a, inner_try + 4, 1)?;
            put(a, inner_try + 8, 2)?;
            put(a, inner_try + 12, 1)?;
            put(a, inner_try + 16, data(inner_handler))?;
            put(a, inner_handler + 12, at[3])?;

            // The outer function's frame, as MSVC makes it.
            a.push(ebp)?;
            a.mov(ebp, esp)?;
            a.push(-1)?;
            a.mov(eax, at[0])?;
            a.push(eax)?;
            a.push(dword_ptr(0u64).fs())?;
            a.mov(dword_ptr(0u64).fs(), esp)?;
            a.sub(esp, 0x10)?;
            a.mov(dword_ptr(ebp - 0x10), esp)?;
            a.mov(dword_ptr(l.at(outer_esp)), esp)?;
            a.mov(dword_ptr(ebp - 4), 0)?;
            a.call(inner_function)?;
            a.int3()?;

            // catch (char *p): p is what was thrown. A try in the catch
            // block would save the block's ESP as the function's.
            a.set_label(&mut outer_catch)?;
            a.mov(dword_ptr(ebp - 0x10), esp)?;
            a.cmp(dword_ptr(ebp - 0x14), data(boom) as i32)?;
            let mut skip = a.create_label();
            a.jne(skip)?;
            set(a, 4)?;
            a.set_label(&mut skip)?;
            a.mov(eax, at[5])?;
            a.ret()?;

            // On after the try, with the function's stack from before
            // the catch, the inner object destroyed once.
            a.set_label(&mut after)?;
            let mut skip = a.create_label();
            a.cmp(esp, dword_ptr(l.at(outer_esp)))?;
            a.jne(skip)?;
            a.cmp(esp, dword_ptr(ebp - 0x10))?;
            a.jne(skip)?;
            set(a, 8)?;
            a.set_label(&mut skip)?;
            let mut skip = a.create_label();
            a.cmp(dword_ptr(l.at(destroyed)), 1)?;
            a.jne(skip)?;
            set(a, 2)?;
            a.set_label(&mut skip)?;
            a.mov(ecx, dword_ptr(ebp - 0x0C))?;
            a.mov(dword_ptr(0u64).fs(), ecx)?;
            a.mov(esp, ebp)?;
            a.pop(ebp)?;
            a.push(dword_ptr(l.at(bits)))?;
            a.push(l.at(bits_format) as i32)?;
            a.call(f("printf"))?;
            a.add(esp, 8)?;
            a.push(0)?;
            a.call(f("exit"))?;
            a.int3()?;

            a.set_label(&mut inner_function)?;
            a.push(ebp)?;
            a.mov(ebp, esp)?;
            a.push(-1)?;
            a.mov(eax, at[1])?;
            a.push(eax)?;
            a.push(dword_ptr(0u64).fs())?;
            a.mov(dword_ptr(0u64).fs(), esp)?;
            a.sub(esp, 0x10)?;
            a.mov(dword_ptr(ebp - 0x10), esp)?;
            a.mov(dword_ptr(ebp - 4), 0)?;
            a.mov(dword_ptr(ebp - 4), 1)?;
            a.call(thrower)?;
            a.int3()?;

            // catch (...): throw;
            a.set_label(&mut inner_catch)?;
            set(a, 1)?;
            a.push(0)?;
            a.push(0)?;
            a.call(f("_CxxThrowException"))?;
            a.int3()?;

            a.set_label(&mut destroy)?;
            a.inc(dword_ptr(l.at(destroyed)))?;
            a.ret()?;

            // throw "boom";
            a.set_label(&mut thrower)?;
            put(a, thrown, data(boom))?;
            a.push(data(throw_info) as i32)?;
            a.push(data(thrown) as i32)?;
            a.call(f("_CxxThrowException"))?;
            a.int3()?;

            a.set_label(&mut outer_thunk)?;
            a.mov(eax, data(outer))?;
            a.jmp(f("__CxxFrameHandler"))?;
            a.set_label(&mut inner_thunk)?;
            a.mov(eax, data(inner))?;
            a.jmp(f("__CxxFrameHandler"))?;
            Ok([outer_thunk, inner_thunk, outer_catch, inner_catch, destroy, after])
        };
        let labels = code(a, [0; 6])?;
        let ip = (l.data + data_len).next_multiple_of(0x1000) as u64;
        let options = iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
        let result = a.assemble_options(ip, options)?;
        let mut at = [0; 6];
        for (i, label) in labels.iter().enumerate() {
            at[i] = result.label_ip(label)? as u32;
        }
        a.reset();
        code(a, at)?;
        Ok(())
    });
    let (code, text) = run("msvcrt_cxx", exe);
    assert_eq!(text, "f\r\n");
    assert_eq!(code, 0);
}

/// A program whose functions make their frames with MSVCRT's
/// `_EH_prolog`, as Visual C++ 6 builds them. It prints in hex the bits
/// of what held:
/// 1     EBX, ECX, EDX, ESI and EDI kept through the call
/// 2     EAX the return address
/// 4     EBP where the return address was, with the caller's EBP there
///       and the function's return address above it
/// 8     below EBP the state -1, the handler and the old fs:[0]
/// 10h   fs:[0] and ESP the frame, at EBP - 0Ch
/// 20h   the function's epilogue back in its caller with ESP, EBP and
///       fs:[0] as before the call
/// 40h   a char * thrown two frames up caught in the outer frame
/// 80h   on after its try with the function's ESP
/// 100h  the object of the inner frame destroyed once on the way
/// 200h  the outer function back in its caller with ESP, EBP and fs:[0]
///       as before the call
fn eh_prolog_program() -> Vec<u8> {
    let names: &[&str] = &[
        "_EH_prolog",
        "__CxxFrameHandler",
        "_CxxThrowException",
        "printf",
        "exit",
    ];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.dll", names)];
    let mut d = Data::default();
    let boom = d.text("boom");
    let bits_format = d.text("%x\n");
    let char_pointer = d.add(&[0; 8]);
    d.text(".PAD");
    let catchable = d.add(&[0; 28]);
    let list = d.add(&[0; 8]);
    let throw_info = d.add(&[0; 16]);
    let thrown = d.add(&[0; 4]);
    // The outer function: a try (state 0) with a catch (char *) into
    // EBP - 14h. The inner one: an object (state 0) `destroy` destroys.
    let outer = d.add(&[0; 28]);
    let outer_unwind = d.add(&[0; 16]);
    let outer_try = d.add(&[0; 20]);
    let outer_handler = d.add(&[0; 16]);
    let inner = d.add(&[0; 28]);
    let inner_unwind = d.add(&[0; 8]);
    let destroyed = d.add(&[0; 4]);
    let bits = d.add(&[0; 4]);
    let saved_fs = d.add(&[0; 4]);
    let esp_before = d.add(&[0; 4]);
    let outer_esp = d.add(&[0; 4]);
    let data_len = d.0.len() as u32;
    const CALLER_EBP: u32 = 0x1234_5678;
    const KEPT: [(AsmRegister32, u32); 5] = [
        (ebx, 0xB0B0_B0B0),
        (ecx, 0xC0C0_C0C0),
        (edx, 0xD0D0_D0D0),
        (esi, 0x5151_5151),
        (edi, 0xD1D1_D1D1),
    ];
    program(BASE, false, imports, &d.0, |a, l| {
        let code = |a: &mut CodeAssembler, at: [u32; 7]| -> Result<[CodeLabel; 7], IcedError> {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let [
                outer_thunk_at,
                inner_thunk_at,
                catch_at,
                destroy_at,
                after_at,
                prolog_back,
                main_back_at,
            ] = at;
            let mut outer_thunk = a.create_label();
            let mut inner_thunk = a.create_label();
            let mut outer_catch = a.create_label();
            let mut destroy = a.create_label();
            let mut after = a.create_label();
            let mut after_prolog = a.create_label();
            let mut main_back = a.create_label();
            let mut probe = a.create_label();
            let mut outer_function = a.create_label();
            let mut inner_function = a.create_label();
            let mut thrower = a.create_label();
            let mut as_before = a.create_label();
            let set = |a: &mut CodeAssembler, bit: u32| a.or(dword_ptr(l.at(bits)), bit as i32);
            let put = |a: &mut CodeAssembler, offset: u32, value: u32| {
                a.mov(dword_ptr(l.at(offset)), value as i32)
            };
            let data = |offset: u32| l.at(offset) as u32;
            // The tables.
            put(a, catchable, 1)?;
            put(a, catchable + 4, data(char_pointer))?;
            put(a, catchable + 12, u32::MAX)?;
            put(a, catchable + 20, 4)?;
            put(a, list, 1)?;
            put(a, list + 4, data(catchable))?;
            put(a, throw_info + 12, data(list))?;
            put(a, outer, 0x1993_0520)?;
            put(a, outer + 4, 2)?;
            put(a, outer + 8, data(outer_unwind))?;
            put(a, outer + 12, 1)?;
            put(a, outer + 16, data(outer_try))?;
            put(a, outer_unwind, u32::MAX)?;
            put(a, outer_unwind + 8, u32::MAX)?;
            put(a, outer_try + 8, 1)?;
            put(a, outer_try + 12, 1)?;
            put(a, outer_try + 16, data(outer_handler))?;
            put(a, outer_handler + 4, data(char_pointer))?;
            put(a, outer_handler + 8, -0x14i32 as u32)?;
            put(a, outer_handler + 12, catch_at)?;
            put(a, inner, 0x1993_0520)?;
            put(a, inner + 4, 1)?;
            put(a, inner + 8, data(inner_unwind))?;
            put(a, inner_unwind, u32::MAX)?;
            put(a, inner_unwind + 4, destroy_at)?;

            // The caller: known registers, then the two functions.
            a.mov(eax, dword_ptr(0u64).fs())?;
            a.mov(dword_ptr(l.at(saved_fs)), eax)?;
            a.mov(ebp, CALLER_EBP)?;
            for (register, value) in KEPT {
                a.mov(register, value)?;
            }
            a.mov(dword_ptr(l.at(esp_before)), esp)?;
            a.call(probe)?;
            a.set_label(&mut main_back)?;
            a.call(as_before)?;
            let mut skip = a.create_label();
            a.jne(skip)?;
            set(a, 0x20)?;
            a.set_label(&mut skip)?;
            a.call(outer_function)?;
            a.call(as_before)?;
            let mut skip = a.create_label();
            a.jne(skip)?;
            set(a, 0x200)?;
            a.set_label(&mut skip)?;
            a.push(dword_ptr(l.at(bits)))?;
            a.push(l.at(bits_format) as i32)?;
            a.call(f("printf"))?;
            a.add(esp, 8)?;
            a.push(0)?;
            a.call(f("exit"))?;
            a.int3()?;

            // ZF set if ESP (less this call's return address), EBP and
            // fs:[0] are as the caller had them before its first call.
            a.set_label(&mut as_before)?;
            a.lea(eax, dword_ptr(esp + 4))?;
            a.cmp(eax, dword_ptr(l.at(esp_before)))?;
            let mut done = a.create_label();
            a.jne(done)?;
            a.cmp(ebp, CALLER_EBP as i32)?;
            a.jne(done)?;
            a.mov(eax, dword_ptr(0u64).fs())?;
            a.cmp(eax, dword_ptr(l.at(saved_fs)))?;
            a.set_label(&mut done)?;
            a.ret()?;

            // A function that only makes its frame and takes it down.
            a.set_label(&mut probe)?;
            a.mov(eax, outer_thunk_at)?;
            a.call(f("_EH_prolog"))?;
            a.set_label(&mut after_prolog)?;
            let mut skip = a.create_label();
            for (register, value) in KEPT {
                a.cmp(register, value as i32)?;
                a.jne(skip)?;
            }
            set(a, 1)?;
            a.set_label(&mut skip)?;
            let mut skip = a.create_label();
            a.cmp(eax, prolog_back as i32)?;
            a.jne(skip)?;
            set(a, 2)?;
            a.set_label(&mut skip)?;
            let mut skip = a.create_label();
            a.mov(eax, dword_ptr(l.at(esp_before)))?;
            a.sub(eax, 8)?;
            a.cmp(ebp, eax)?;
            a.jne(skip)?;
            a.cmp(dword_ptr(ebp), CALLER_EBP as i32)?;
            a.jne(skip)?;
            a.cmp(dword_ptr(ebp + 4), main_back_at as i32)?;
            a.jne(skip)?;
            set(a, 4)?;
            a.set_label(&mut skip)?;
            let mut skip = a.create_label();
            a.cmp(dword_ptr(ebp - 4), -1)?;
            a.jne(skip)?;
            a.cmp(dword_ptr(ebp - 8), outer_thunk_at as i32)?;
            a.jne(skip)?;
            a.mov(eax, dword_ptr(l.at(saved_fs)))?;
            a.cmp(dword_ptr(ebp - 0x0C), eax)?;
            a.jne(skip)?;
            set(a, 8)?;
            a.set_label(&mut skip)?;
            let mut skip = a.create_label();
            a.lea(eax, dword_ptr(ebp - 0x0C))?;
            a.cmp(esp, eax)?;
            a.jne(skip)?;
            a.cmp(dword_ptr(0u64).fs(), eax)?;
            a.jne(skip)?;
            set(a, 0x10)?;
            a.set_label(&mut skip)?;
            a.mov(ecx, dword_ptr(ebp - 0x0C))?;
            a.mov(dword_ptr(0u64).fs(), ecx)?;
            a.mov(esp, ebp)?;
            a.pop(ebp)?;
            a.ret()?;

            // try { inner(); } catch (char *p) { }
            a.set_label(&mut outer_function)?;
            a.mov(eax, outer_thunk_at)?;
            a.call(f("_EH_prolog"))?;
            a.sub(esp, 0x10)?;
            a.mov(dword_ptr(ebp - 0x10), esp)?;
            a.mov(dword_ptr(l.at(outer_esp)), esp)?;
            a.mov(dword_ptr(ebp - 4), 0)?;
            a.call(inner_function)?;
            a.int3()?;

            a.set_label(&mut outer_catch)?;
            let mut skip = a.create_label();
            a.cmp(dword_ptr(ebp - 0x14), data(boom) as i32)?;
            a.jne(skip)?;
            set(a, 0x40)?;
            a.set_label(&mut skip)?;
            a.mov(eax, after_at)?;
            a.ret()?;

            a.set_label(&mut after)?;
            let mut skip = a.create_label();
            a.cmp(esp, dword_ptr(l.at(outer_esp)))?;
            a.jne(skip)?;
            a.cmp(esp, dword_ptr(ebp - 0x10))?;
            a.jne(skip)?;
            set(a, 0x80)?;
            a.set_label(&mut skip)?;
            let mut skip = a.create_label();
            a.cmp(dword_ptr(l.at(destroyed)), 1)?;
            a.jne(skip)?;
            set(a, 0x100)?;
            a.set_label(&mut skip)?;
            a.mov(ecx, dword_ptr(ebp - 0x0C))?;
            a.mov(dword_ptr(0u64).fs(), ecx)?;
            a.mov(esp, ebp)?;
            a.pop(ebp)?;
            a.ret()?;

            // An object, then a call that throws.
            a.set_label(&mut inner_function)?;
            a.mov(eax, inner_thunk_at)?;
            a.call(f("_EH_prolog"))?;
            a.push(ecx)?;
            a.mov(dword_ptr(ebp - 0x10), esp)?;
            a.mov(dword_ptr(ebp - 4), 0)?;
            a.call(thrower)?;
            a.int3()?;

            a.set_label(&mut destroy)?;
            a.inc(dword_ptr(l.at(destroyed)))?;
            a.ret()?;

            // throw "boom";
            a.set_label(&mut thrower)?;
            put(a, thrown, data(boom))?;
            a.push(data(throw_info) as i32)?;
            a.push(data(thrown) as i32)?;
            a.call(f("_CxxThrowException"))?;
            a.int3()?;

            a.set_label(&mut outer_thunk)?;
            a.mov(eax, data(outer))?;
            a.jmp(f("__CxxFrameHandler"))?;
            a.set_label(&mut inner_thunk)?;
            a.mov(eax, data(inner))?;
            a.jmp(f("__CxxFrameHandler"))?;
            Ok([
                outer_thunk,
                inner_thunk,
                outer_catch,
                destroy,
                after,
                after_prolog,
                main_back,
            ])
        };
        // The first pass's addresses take as many bytes as the real ones:
        // CMP with a value below 80h has a shorter form.
        let labels = code(a, [BASE; 7])?;
        let ip = (l.data + data_len).next_multiple_of(0x1000) as u64;
        let options = iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
        let result = a.assemble_options(ip, options)?;
        let mut at = [0; 7];
        for (i, label) in labels.iter().enumerate() {
            at[i] = result.label_ip(label)? as u32;
        }
        a.reset();
        code(a, at)?;
        Ok(())
    })
}

/// MSVCRT's `__setlc_active` and `__unguarded_readlc_active` are
/// variables the program can write, as MSVCP60's locale code does: it
/// counts itself in and out of the second with InterlockedIncrement and
/// InterlockedDecrement (Max Payne). The first is 0 while no setlocale
/// runs. The program ends with the count it wrote and read back in the
/// low four bits and the first variable above them: 1.
#[test]
fn msvcrt_locale_guards_are_variables() {
    let names: &[&str] = &["__setlc_active", "__unguarded_readlc_active", "exit"];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.dll", names)];
    let exe = program(BASE, false, imports, &[], |a, l| {
        a.mov(eax, l.import(1))?;
        a.lock().inc(dword_ptr(eax))?;
        a.mov(ecx, dword_ptr(eax))?;
        a.mov(eax, l.import(0))?;
        a.mov(edx, dword_ptr(eax))?;
        a.shl(edx, 4)?;
        a.add(ecx, edx)?;
        a.push(ecx)?;
        a.call(l.import(2))?;
        a.int3()
    });
    let (code, _) = run("msvcrt_locale_guards", exe);
    assert_eq!(code, 1);
}

/// MSVCRT's `_EH_prolog` makes the frame Visual C++ 6's code asks of it
/// (Max Payne's DLLs call it), and __CxxFrameHandler and
/// _CxxThrowException catch and unwind through such frames, on both
/// cores.
#[test]
fn eh_prolog_frames_hold_cxx_exceptions_on_both_cores() {
    for core in [CoreMode::Normal, CoreMode::Dynamic] {
        let mut cpu = machine(&format!("eh_prolog_{core:?}"), eh_prolog_program());
        cpu.core = core;
        assert!(run_to_exit(&mut cpu, 200), "{core:?}: {}", printed(&cpu));
        assert_eq!(printed(&cpu), "3ff\r\n", "{core:?}");
        assert_eq!(cpu.errorlevel, 0, "{core:?}");
    }
}

/// What a script for `update_script` does to the window, or checks.
#[derive(Clone, Copy)]
enum Upd {
    /// SetWindowPos to this size, with SWP_NOREDRAW.
    Size(i32, i32),
    /// SetWindowPos to the corner of the screen or parent, SWP_NOREDRAW.
    MoveHome,
    /// SetWindowRgn with a 50x50 region, or with none.
    Region,
    NoRegion,
    /// ValidateRect, of this rectangle or the client area.
    Validate(Option<[i32; 4]>),
    /// RedrawWindow of the whole window with these flags.
    Redraw(i32),
    /// Dispatch what is queued, up to 20 WM_PAINTs, with the counts of
    /// `Sent` from zero. The procedure answers WM_PAINT with ValidateRect.
    Pump,
    /// GetUpdateRect says TRUE and gives this rectangle.
    Update([i32; 4]),
    /// GetUpdateRect says FALSE.
    NoUpdate,
    /// GetUpdateRgn says NULLREGION.
    EmptyUpdateRgn,
    /// The last `Pump` saw this many WM_PAINTs and WM_NCPAINTs.
    Sent(i32, i32),
    /// The last `Pump` saw no endless WM_PAINT.
    NoLoop,
    /// SetWindowPos with SWP_FRAMECHANGED, SWP_NOSIZE, SWP_NOMOVE,
    /// SWP_NOZORDER and SWP_NOACTIVATE, as DrawMenuBar does, with the
    /// counts of `Sent` from zero.
    FrameChanged,
}

const RDW_INVALIDATE: i32 = 0x0001;
const RDW_VALIDATE: i32 = 0x0008;
const RDW_FRAME: i32 = 0x0400;
const RDW_NOFRAME: i32 = 0x0800;
const POPUP: i32 = WS_POPUP | WS_VISIBLE;
const POPUP_BORDER: i32 = POPUP | 0x0080_0000;

/// Where a script for `update_script` runs: a window of `style` at `at`
/// of `size`, or a child of it at (x, y) and this size, which the script
/// then works on.
#[derive(Clone, Copy)]
struct UpdWindow {
    class_style: i32,
    style: i32,
    at: (i32, i32),
    size: (i32, i32),
    child: Option<(i32, i32, i32)>,
}

const WINDOW_100: UpdWindow = UpdWindow {
    class_style: 0,
    style: POPUP,
    at: (0, 0),
    size: (100, 100),
    child: None,
};

/// Run `script` on `window`. The exit code: the number of the first
/// step that went differently, from 1, or 0.
fn update_script(test: &str, window: UpdWindow, script: &[Upd]) -> u8 {
    const WM_PAINT: i32 = 0x000F;
    const WM_NCPAINT: i32 = 0x0085;
    const PM_REMOVE: i32 = 1;
    const SWP_NOMOVE_NOZORDER_NOACTIVATE_NOREDRAW: i32 = 0x001E;
    const SWP_NOSIZE_NOZORDER_NOACTIVATE_NOREDRAW: i32 = 0x001D;
    const SWP_FRAMECHANGED_IN_PLACE: i32 = 0x0037;
    const LOOP_CAP: i32 = 20;
    const NULLREGION: i32 = 1;
    let names: &[&str] = &[
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "SetWindowPos",
        "SetWindowRgn",
        "ValidateRect",
        "RedrawWindow",
        "GetUpdateRect",
        "GetUpdateRgn",
        "PeekMessageA",
        "DispatchMessageA",
    ];
    let gdi: &[&str] = &["CreateRectRgn"];
    let kernel: &[&str] = &["ExitProcess"];
    let imports: &[(&str, &[&str])] = &[
        ("USER32.dll", names),
        ("GDI32.dll", gdi),
        ("KERNEL32.dll", kernel),
    ];
    let mut d = Data::default();
    let name = d.text("UpdateScript");
    let msg = d.add(&[0; 28]);
    let paints = d.add(&[0; 4]);
    let ncpaints = d.add(&[0; 4]);
    let rect = d.add(&[0; 16]);
    let named = d.add(&[0; 16]);
    let mut wndclass = [0; 40];
    wndclass[0..4].copy_from_slice(&window.class_style.to_le_bytes());
    wndclass[16..20].copy_from_slice(&BASE.to_le_bytes());
    let class = d.add(&wndclass);
    let exe = program(BASE, false, imports, &d.0, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut start = a.create_label();
        let mut done = a.create_label();
        a.call(start)?;
        // The window procedure.
        let mut not_paint = a.create_label();
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), WM_PAINT)?;
        a.jne(not_paint)?;
        a.inc(dword_ptr(l.at(paints)))?;
        a.push(0)?;
        a.push(dword_ptr(esp + 8))?;
        a.call(f("ValidateRect"))?;
        a.xor(eax, eax)?;
        a.ret_1(16)?;
        a.set_label(&mut not_paint)?;
        a.cmp(dword_ptr(esp + 8), WM_NCPAINT)?;
        a.jne(other)?;
        a.inc(dword_ptr(l.at(ncpaints)))?;
        a.set_label(&mut other)?;
        a.jmp(f("DefWindowProcA"))?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(class + 4)), eax)?;
        a.mov(dword_ptr(l.at(class + 36)), l.at(name) as i32)?;
        a.push(l.at(class) as i32)?;
        a.call(f("RegisterClassA"))?;
        let (x, y) = window.at;
        let (w, h) = window.size;
        for value in [0, BASE as i32, 0, 0, h, w, y, x, window.style] {
            a.push(value)?;
        }
        a.push(l.at(name) as i32)?;
        a.push(l.at(name) as i32)?;
        a.push(0)?;
        a.call(f("CreateWindowExA"))?;
        a.mov(ebx, eax)?;
        if let Some((x, y, size)) = window.child {
            const WS_CHILD_VISIBLE: i32 = 0x5000_0000;
            a.push(0)?;
            a.push(BASE as i32)?;
            a.push(0)?;
            a.push(ebx)?;
            for value in [size, size, y, x, WS_CHILD_VISIBLE] {
                a.push(value)?;
            }
            a.push(l.at(name) as i32)?;
            a.push(l.at(name) as i32)?;
            a.push(0)?;
            a.call(f("CreateWindowExA"))?;
            a.mov(ebx, eax)?;
        }
        for (i, step) in script.iter().enumerate() {
            let number = i as i32 + 1;
            match *step {
                Upd::Size(w, h) => {
                    let flags = SWP_NOMOVE_NOZORDER_NOACTIVATE_NOREDRAW;
                    for value in [flags, h, w, 0, 0, 0] {
                        a.push(value)?;
                    }
                    a.push(ebx)?;
                    a.call(f("SetWindowPos"))?;
                }
                Upd::MoveHome => {
                    let flags = SWP_NOSIZE_NOZORDER_NOACTIVATE_NOREDRAW;
                    for value in [flags, 0, 0, 0, 0, 0] {
                        a.push(value)?;
                    }
                    a.push(ebx)?;
                    a.call(f("SetWindowPos"))?;
                }
                Upd::Region => {
                    for value in [50, 50, 0, 0] {
                        a.push(value)?;
                    }
                    a.call(l.import(names.len()))?;
                    a.push(0)?;
                    a.push(eax)?;
                    a.push(ebx)?;
                    a.call(f("SetWindowRgn"))?;
                }
                Upd::NoRegion => {
                    a.push(0)?;
                    a.push(0)?;
                    a.push(ebx)?;
                    a.call(f("SetWindowRgn"))?;
                }
                Upd::Validate(None) => {
                    a.push(0)?;
                    a.push(ebx)?;
                    a.call(f("ValidateRect"))?;
                }
                Upd::Validate(Some(r)) => {
                    for (j, value) in r.into_iter().enumerate() {
                        a.mov(dword_ptr(l.at(named + 4 * j as u32)), value)?;
                    }
                    a.push(l.at(named) as i32)?;
                    a.push(ebx)?;
                    a.call(f("ValidateRect"))?;
                }
                Upd::Redraw(flags) => {
                    for value in [flags, 0, 0] {
                        a.push(value)?;
                    }
                    a.push(ebx)?;
                    a.call(f("RedrawWindow"))?;
                }
                Upd::Pump => {
                    let mut again = a.create_label();
                    let mut empty = a.create_label();
                    a.mov(dword_ptr(l.at(paints)), 0)?;
                    a.mov(dword_ptr(l.at(ncpaints)), 0)?;
                    a.set_label(&mut again)?;
                    a.cmp(dword_ptr(l.at(paints)), LOOP_CAP)?;
                    a.jge(empty)?;
                    for value in [PM_REMOVE, 0, 0, 0] {
                        a.push(value)?;
                    }
                    a.push(l.at(msg) as i32)?;
                    a.call(f("PeekMessageA"))?;
                    a.test(eax, eax)?;
                    a.je(empty)?;
                    a.push(l.at(msg) as i32)?;
                    a.call(f("DispatchMessageA"))?;
                    a.jmp(again)?;
                    a.set_label(&mut empty)?;
                }
                Upd::Update(r) => {
                    a.push(0)?;
                    a.push(l.at(rect) as i32)?;
                    a.push(ebx)?;
                    a.call(f("GetUpdateRect"))?;
                    a.test(eax, eax)?;
                    a.mov(eax, number)?;
                    a.je(done)?;
                    for (j, value) in r.into_iter().enumerate() {
                        a.cmp(dword_ptr(l.at(rect + 4 * j as u32)), value)?;
                        a.jne(done)?;
                    }
                }
                Upd::NoUpdate => {
                    a.push(0)?;
                    a.push(0)?;
                    a.push(ebx)?;
                    a.call(f("GetUpdateRect"))?;
                    a.test(eax, eax)?;
                    a.mov(eax, number)?;
                    a.jne(done)?;
                }
                Upd::EmptyUpdateRgn => {
                    for value in [0, 0, 0, 0] {
                        a.push(value)?;
                    }
                    a.call(l.import(names.len()))?;
                    a.push(0)?;
                    a.push(eax)?;
                    a.push(ebx)?;
                    a.call(f("GetUpdateRgn"))?;
                    a.cmp(eax, NULLREGION)?;
                    a.mov(eax, number)?;
                    a.jne(done)?;
                }
                Upd::Sent(p, nc) => {
                    a.mov(eax, number)?;
                    a.cmp(dword_ptr(l.at(paints)), p)?;
                    a.jne(done)?;
                    a.cmp(dword_ptr(l.at(ncpaints)), nc)?;
                    a.jne(done)?;
                }
                Upd::NoLoop => {
                    a.mov(eax, number)?;
                    a.cmp(dword_ptr(l.at(paints)), LOOP_CAP)?;
                    a.jge(done)?;
                }
                Upd::FrameChanged => {
                    a.mov(dword_ptr(l.at(paints)), 0)?;
                    a.mov(dword_ptr(l.at(ncpaints)), 0)?;
                    for value in [SWP_FRAMECHANGED_IN_PLACE, 0, 0, 0, 0, 0] {
                        a.push(value)?;
                    }
                    a.push(ebx)?;
                    a.call(f("SetWindowPos"))?;
                }
            }
        }
        a.xor(eax, eax)?;
        a.set_label(&mut done)?;
        a.push(eax)?;
        a.call(l.import(names.len() + 1))?;
        Ok(())
    });
    run(test, exe).0
}

/// An erase BeginPaint asked for and the window didn't do stays asked for,
/// as Diablo's STORM.DLL needs: its menus' controls draw only when fErase
/// is set, which it gets by taking the class brush away for BeginPaint, and
/// their animations invalidate without an erase. A window of a class
/// without a brush, whose WM_ERASEBKGND goes to DefWindowProcA and returns
/// 0, invalidated with an erase, reports fErase from its first BeginPaint
/// (bit 0). An erase sent outside BeginPaint, as at a show, isn't kept:
/// ReactOS keeps only IntBeginPaint's. After InvalidateRect without an
/// erase the window gets WM_ERASEBKGND again and reports fErase again (bits
/// 1 and 2). A BeginPaint with nothing to paint doesn't end the erase: the
/// next one sends WM_ERASEBKGND (bit 4) and reports fErase (bit 5).
/// Validated with nothing left to paint, it no longer does (bit 3).
#[test]
fn begin_paint_keeps_an_erase_the_window_did_not_do() {
    const WM_ERASEBKGND: i32 = 0x0014;
    let names: &[&str] = &[
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "BeginPaint",
        "EndPaint",
        "InvalidateRect",
        "ValidateRect",
    ];
    let imports: &[(&str, &[&str])] = &[("USER32.dll", names)];
    let mut d = Data::default();
    let name = d.text("KeepErase");
    let erases = d.add(&[0; 4]);
    let ps = d.add(&[0; 64]);
    let mut wndclass = [0; 40];
    wndclass[16..20].copy_from_slice(&BASE.to_le_bytes());
    let class = d.add(&wndclass);
    let exe = program(BASE, false, imports, &d.0, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut start = a.create_label();
        a.call(start)?;
        // The window procedure: counts WM_ERASEBKGND, which
        // DefWindowProcA answers with 0 for a class without a brush.
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), WM_ERASEBKGND)?;
        a.jne(other)?;
        a.inc(dword_ptr(l.at(erases)))?;
        a.set_label(&mut other)?;
        a.jmp(f("DefWindowProcA"))?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(class + 4)), eax)?;
        a.mov(dword_ptr(l.at(class + 36)), l.at(name) as i32)?;
        a.push(l.at(class) as i32)?;
        a.call(f("RegisterClassA"))?;
        for value in [0, BASE as i32, 0, 0, 100, 100, 0, 0, POPUP] {
            a.push(value)?;
        }
        a.push(l.at(name) as i32)?;
        a.push(l.at(name) as i32)?;
        a.push(0)?;
        a.call(f("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        a.xor(ebx, ebx)?;
        // Shown, the window was erased outside BeginPaint: validated and
        // invalidated with an erase, it leaves the erase to BeginPaint.
        a.push(0)?;
        a.push(esi)?;
        a.call(f("ValidateRect"))?;
        a.push(1)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(f("InvalidateRect"))?;
        // BeginPaint and EndPaint; bit `bit` if fErase is `erase`.
        let paint = |a: &mut CodeAssembler, erase: i32, bit: u32| -> Result<(), IcedError> {
            a.mov(dword_ptr(l.at(ps + 4)), 0x7F)?;
            a.push(l.at(ps) as i32)?;
            a.push(esi)?;
            a.call(f("BeginPaint"))?;
            a.push(l.at(ps) as i32)?;
            a.push(esi)?;
            a.call(f("EndPaint"))?;
            a.cmp(dword_ptr(l.at(ps + 4)), erase)?;
            bit_if_equal(a, bit)
        };
        let invalidate = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.push(0)?;
            a.push(0)?;
            a.push(esi)?;
            a.call(f("InvalidateRect"))
        };
        paint(a, 1, 0)?;
        a.mov(dword_ptr(l.at(erases)), 0)?;
        invalidate(a)?;
        paint(a, 1, 1)?;
        a.cmp(dword_ptr(l.at(erases)), 1)?;
        bit_if_equal(a, 2)?;
        // Nothing to paint: whether this one erases isn't checked.
        paint(a, 0, 6)?;
        a.mov(dword_ptr(l.at(erases)), 0)?;
        invalidate(a)?;
        paint(a, 1, 5)?;
        a.cmp(dword_ptr(l.at(erases)), 1)?;
        bit_if_equal(a, 4)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(f("ValidateRect"))?;
        invalidate(a)?;
        paint(a, 0, 3)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    assert_eq!(run("keep_erase", exe).0 & 0x3F, 0x3F);
}

/// An erase sent outside BeginPaint, as at a show, isn't kept when the
/// window doesn't do it: ReactOS keeps only the erase IntBeginPaint sends,
/// and Wine's comctl32 trackbar sequences, recorded on Windows, show a
/// trackbar's later BeginPaints without WM_ERASEBKGND. A visible popup of
/// a class without a brush is erased once at its show (bit 2), and after
/// its first BeginPaint and an InvalidateRect without an erase, the next
/// BeginPaint sends no WM_ERASEBKGND (bit 0) and reports fErase 0 (bit 1).
#[test]
fn begin_paint_does_not_keep_an_erase_from_a_show() {
    const WM_ERASEBKGND: i32 = 0x0014;
    let names: &[&str] = &[
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "BeginPaint",
        "EndPaint",
        "InvalidateRect",
    ];
    let imports: &[(&str, &[&str])] = &[("USER32.dll", names)];
    let mut d = Data::default();
    let name = d.text("ShowErase");
    let erases = d.add(&[0; 4]);
    let ps = d.add(&[0; 64]);
    let mut wndclass = [0; 40];
    wndclass[16..20].copy_from_slice(&BASE.to_le_bytes());
    let class = d.add(&wndclass);
    let exe = program(BASE, false, imports, &d.0, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut start = a.create_label();
        a.call(start)?;
        // The window procedure: counts WM_ERASEBKGND, which
        // DefWindowProcA answers with 0 for a class without a brush.
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), WM_ERASEBKGND)?;
        a.jne(other)?;
        a.inc(dword_ptr(l.at(erases)))?;
        a.set_label(&mut other)?;
        a.jmp(f("DefWindowProcA"))?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(class + 4)), eax)?;
        a.mov(dword_ptr(l.at(class + 36)), l.at(name) as i32)?;
        a.push(l.at(class) as i32)?;
        a.call(f("RegisterClassA"))?;
        for value in [0, BASE as i32, 0, 0, 100, 100, 0, 0, POPUP] {
            a.push(value)?;
        }
        a.push(l.at(name) as i32)?;
        a.push(l.at(name) as i32)?;
        a.push(0)?;
        a.call(f("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        a.xor(ebx, ebx)?;
        a.cmp(dword_ptr(l.at(erases)), 1)?;
        bit_if_equal(a, 2)?;
        let paint = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.mov(dword_ptr(l.at(ps + 4)), 0x7F)?;
            a.push(l.at(ps) as i32)?;
            a.push(esi)?;
            a.call(f("BeginPaint"))?;
            a.push(l.at(ps) as i32)?;
            a.push(esi)?;
            a.call(f("EndPaint"))
        };
        paint(a)?;
        a.mov(dword_ptr(l.at(erases)), 0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(f("InvalidateRect"))?;
        paint(a)?;
        a.cmp(dword_ptr(l.at(ps + 4)), 0)?;
        bit_if_equal(a, 1)?;
        a.cmp(dword_ptr(l.at(erases)), 0)?;
        bit_if_equal(a, 0)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    assert_eq!(run("show_erase", exe).0 & 7, 7);
}

/// A window beneath a WS_EX_TRANSPARENT window draws there, so a window
/// that shows, moves or goes down under a transparent one leaves the
/// transparent one to paint again over it, which Windows paints after
/// the siblings beneath. A popup shown under a transparent popup with
/// SetWindowPos (bit 0), one lowered under it (bit 1), one moved under
/// it (bit 2), a window under it raised in place above a popup that
/// covered part of it (bit 3) and a child shown in a window under it
/// (bit 4) each give the transparent popup an update region.
#[test]
fn a_window_under_a_transparent_one_leaves_it_to_paint() {
    const WS_EX_TRANSPARENT: i32 = 0x20;
    const WS_CHILD: i32 = 0x4000_0000;
    const HWND_BOTTOM: i32 = 1;
    const SWP_NOSIZE: i32 = 0x1;
    const SWP_NOMOVE: i32 = 0x2;
    const SWP_NOZORDER: i32 = 0x4;
    const SWP_NOACTIVATE: i32 = 0x10;
    const SWP_SHOWWINDOW: i32 = 0x40;
    let names: &[&str] = &[
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "ValidateRect",
        "SetWindowPos",
        "GetUpdateRect",
    ];
    let imports: &[(&str, &[&str])] = &[("USER32.dll", names)];
    let mut d = Data::default();
    let name = d.text("UnderGlass");
    let rect = d.add(&[0; 16]);
    let window = d.add(&[0; 4]);
    let mut wndclass = [0; 40];
    wndclass[16..20].copy_from_slice(&BASE.to_le_bytes());
    let class = d.add(&wndclass);
    let exe = program(BASE, false, imports, &d.0, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut start = a.create_label();
        a.call(start)?;
        a.jmp(f("DefWindowProcA"))?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(class + 4)), eax)?;
        a.mov(dword_ptr(l.at(class + 36)), l.at(name) as i32)?;
        a.push(l.at(class) as i32)?;
        a.call(f("RegisterClassA"))?;
        // CreateWindowExA(ex, class, name, style, x, y, w, h, 0, 0, BASE,
        // 0), the window in eax.
        let create =
            |a: &mut CodeAssembler, ex: i32, style: i32, at: [i32; 4]| -> Result<(), IcedError> {
                for value in [0, BASE as i32, 0, 0, at[3], at[2], at[1], at[0], style] {
                    a.push(value)?;
                }
                a.push(l.at(name) as i32)?;
                a.push(l.at(name) as i32)?;
                a.push(ex)?;
                a.call(f("CreateWindowExA"))
            };
        // A window, then the glass over it and beyond it: esi.
        create(a, 0, POPUP, [0, 0, 200, 200])?;
        a.mov(dword_ptr(l.at(window)), eax)?;
        create(a, WS_EX_TRANSPARENT, POPUP, [0, 0, 300, 300])?;
        a.mov(esi, eax)?;
        a.xor(ebx, ebx)?;
        let validate = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.push(0)?;
            a.push(esi)?;
            a.call(f("ValidateRect"))
        };
        // Bit `bit` if the glass has an update region.
        let glass_updates = |a: &mut CodeAssembler, bit: u32| -> Result<(), IcedError> {
            a.push(0)?;
            a.push(l.at(rect) as i32)?;
            a.push(esi)?;
            a.call(f("GetUpdateRect"))?;
            a.test(eax, eax)?;
            let mut skip = a.create_label();
            a.je(skip)?;
            a.or(ebx, 1 << bit)?;
            a.set_label(&mut skip)?;
            a.nop()
        };
        // SetWindowPos(edi, after, x, y, 0, 0, flags).
        let set_pos = |a: &mut CodeAssembler,
                       after: i32,
                       xy: (i32, i32),
                       flags: i32|
         -> Result<(), IcedError> {
            for value in [flags, 0, 0, xy.1, xy.0] {
                a.push(value)?;
            }
            a.push(after)?;
            a.push(edi)?;
            a.call(f("SetWindowPos"))
        };
        // A hidden popup shown just under the glass.
        create(a, 0, WS_POPUP, [50, 50, 40, 40])?;
        a.mov(edi, eax)?;
        validate(a)?;
        a.push(SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(esi)?;
        a.push(edi)?;
        a.call(f("SetWindowPos"))?;
        glass_updates(a, 0)?;
        let lower = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // A popup over the glass beside the window, lowered to the
        // bottom, where nothing but the glass covers it: it uncovers
        // nothing, and only the glass going over it paints.
        create(a, 0, POPUP, [220, 20, 40, 40])?;
        a.mov(edi, eax)?;
        validate(a)?;
        set_pos(a, HWND_BOTTOM, (0, 0), lower)?;
        glass_updates(a, 1)?;
        // A popup over the window, lowered to the bottom, where the window
        // hides it, then moved under the glass beside the window.
        create(a, 0, POPUP, [120, 120, 40, 40])?;
        a.mov(edi, eax)?;
        set_pos(a, HWND_BOTTOM, (0, 0), lower)?;
        validate(a)?;
        set_pos(a, 0, (220, 220), SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE)?;
        glass_updates(a, 2)?;
        // The window, raised in place above the first popup, which
        // covered part of it, and still under the glass: it paints
        // where the popup was.
        a.mov(edi, dword_ptr(l.at(window)))?;
        validate(a)?;
        a.push(lower)?;
        for _ in 0..4 {
            a.push(0)?;
        }
        a.push(esi)?;
        a.push(edi)?;
        a.call(f("SetWindowPos"))?;
        glass_updates(a, 3)?;
        // A hidden child of the window under the glass, shown.
        for value in [0, BASE as i32, 0] {
            a.push(value)?;
        }
        a.push(dword_ptr(l.at(window)))?;
        for value in [40, 40, 20, 20, WS_CHILD] {
            a.push(value)?;
        }
        a.push(l.at(name) as i32)?;
        a.push(l.at(name) as i32)?;
        a.push(0)?;
        a.call(f("CreateWindowExA"))?;
        a.mov(edi, eax)?;
        validate(a)?;
        set_pos(a, 0, (0, 0), lower | SWP_NOZORDER | SWP_SHOWWINDOW)?;
        glass_updates(a, 4)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    assert_eq!(run("under_glass", exe).0, 0b1_1111);
}

/// The update region survives a shrink, as on Windows 98 and 11: a
/// 100x100 window made 50x50 reports 50x50, but grown back without being
/// validated it has all 100x100 still to paint. Validating is what ends
/// it: this time nothing comes back.
#[test]
fn the_update_region_survives_a_shrink_until_it_is_validated() {
    use Upd::*;
    let script = [
        Size(50, 50),
        Update([0, 0, 50, 50]),
        Size(100, 100),
        Update([0, 0, 100, 100]),
        Size(50, 50),
        Validate(None),
        NoUpdate,
        Size(100, 100),
        NoUpdate,
    ];
    assert_eq!(update_script("upd_regrow", WINDOW_100, &script), 0);
}

/// Omikron's window: Windows 98 reports 640x480 of a 641x481 window on
/// its 640x480 screen, and ValidateRect leaves nothing when it then
/// shrinks to 640x480. Omikron's frames ran only with no WM_PAINT waiting.
#[test]
fn a_window_larger_than_the_screen_stops_asking_for_wm_paint() {
    use Upd::*;
    let window = UpdWindow {
        size: (641, 481),
        ..WINDOW_100
    };
    let script = [
        Update([0, 0, 640, 480]),
        Size(640, 480),
        Validate(None),
        NoUpdate,
        Pump,
        Sent(0, 0),
    ];
    assert_eq!(update_script("upd_omikron", window, &script), 0);
}

/// Windows 98 reports what of the client area is on the screen, 40
/// columns here, but the region keeps the rest: the window moved back
/// reports all of it.
#[test]
fn the_screen_limits_what_is_reported_not_the_update_region() {
    use Upd::*;
    let window = UpdWindow {
        at: (600, 0),
        ..WINDOW_100
    };
    let script = [Update([0, 0, 40, 100]), MoveHome, Update([0, 0, 100, 100])];
    assert_eq!(update_script("upd_screen", window, &script), 0);
}

/// A child hanging out of its parent reports only the part inside the
/// parent, on Windows 98 and 11, and keeps the rest: moved back into the
/// parent it reports all of it.
#[test]
fn a_parent_limits_what_is_reported_of_a_child_and_not_its_update_region() {
    use Upd::*;
    let window = UpdWindow {
        child: Some((80, 0, 60)),
        ..WINDOW_100
    };
    let script = [Update([0, 0, 20, 60]), MoveHome, Update([0, 0, 60, 60])];
    assert_eq!(update_script("upd_child_out", window, &script), 0);
}

/// Any ValidateRect clips what is left to the client area, as on
/// Windows 98 and 11: of a rectangle in it, of one elsewhere, of an
/// empty one. Grown back, the window has 50x50 to paint, not 100x100.
#[test]
fn any_validate_clips_the_rest_to_the_client_area() {
    use Upd::*;
    for (test, rect) in [
        ("upd_valid_inside", [0, 0, 10, 10]),
        ("upd_valid_outside", [60, 60, 70, 70]),
        ("upd_valid_empty", [5, 5, 5, 5]),
    ] {
        let script = [
            Size(50, 50),
            Validate(Some(rect)),
            Size(100, 100),
            Update([0, 0, 50, 50]),
        ];
        assert_eq!(update_script(test, WINDOW_100, &script), 0, "{test}");
    }
}

/// Validating with RDW_FRAME validates nothing on Windows 98 and 11, and
/// clips nothing: the whole region comes back.
#[test]
fn rdw_validate_with_rdw_frame_leaves_the_update_region() {
    use Upd::*;
    let script = [
        Size(50, 50),
        Redraw(RDW_VALIDATE | RDW_FRAME),
        Update([0, 0, 50, 50]),
        Size(100, 100),
        Update([0, 0, 100, 100]),
    ];
    assert_eq!(update_script("upd_rdw_frame", WINDOW_100, &script), 0);
}

/// SetWindowRgn doesn't crop the update region, as on Windows 98 and
/// 11, and neither does invalidating: GetUpdateRect gives the whole
/// client area of a 100x100 window with a 50x50 region. Validating 50x50
/// of it leaves nothing, and taking the region off shows none was kept.
#[test]
fn a_window_region_limits_what_validating_keeps_and_nothing_else() {
    use Upd::*;
    let script = [
        Region,
        Update([0, 0, 100, 100]),
        Validate(Some([0, 0, 50, 50])),
        NoUpdate,
        NoRegion,
        NoUpdate,
        Region,
        Redraw(RDW_INVALIDATE),
        Update([0, 0, 100, 100]),
    ];
    assert_eq!(update_script("upd_region", WINDOW_100, &script), 0);
}

/// A window that shrinks so that its update region lies under its new
/// frame: on Windows 98 validating leaves nothing, and neither WM_PAINT
/// nor WM_NCPAINT comes, as that frame was never invalidated.
#[test]
fn a_shrink_into_the_frame_gives_no_wm_ncpaint() {
    use Upd::*;
    let window = UpdWindow {
        style: POPUP_BORDER,
        ..WINDOW_100
    };
    let script = [
        Size(50, 50),
        Update([0, 0, 48, 48]),
        Validate(None),
        NoUpdate,
        Pump,
        Sent(0, 0),
        Size(100, 100),
        NoUpdate,
    ];
    assert_eq!(update_script("upd_frame_shrink", window, &script), 0);
}

/// A CS_PARENTDC child shrunk from 60 to 30 reports 30x30 on Windows 98,
/// and validated it has nothing left. A plain child does the same. The
/// WM_PAINT Windows sends after that goes to the parent.
#[test]
fn a_shrunk_child_has_nothing_left_after_validating() {
    use Upd::*;
    const CS_PARENTDC: i32 = 0x0080;
    let script = [
        Size(30, 30),
        Update([0, 0, 30, 30]),
        Validate(None),
        NoUpdate,
        Pump,
        NoLoop,
        NoUpdate,
    ];
    for (test, class_style) in [("upd_child", 0), ("upd_parentdc", CS_PARENTDC)] {
        let window = UpdWindow {
            class_style,
            child: Some((0, 0, 60)),
            ..WINDOW_100
        };
        assert_eq!(update_script(test, window, &script), 0, "{test}");
    }
}

/// A top-level window's frame change that leaves the client area where it
/// was repaints the frame and not the client area: the window gets
/// WM_NCPAINT during SetWindowPos and no WM_PAINT after it. On Windows no
/// WM_PAINT follows (msg.c's WmDrawMenuBarSeq and WmSWP_FrameChanged_clip,
/// where WM_NCPAINT within the call is allowed and not required).
/// DrawMenuBar is that SetWindowPos, and Galapagos calls it in every
/// WM_PAINT: when the frame change invalidated the client area too, the
/// window asked for WM_PAINT again forever, and the queue was never empty
/// for a dialog to show (#2682).
#[test]
fn a_frame_change_in_place_leaves_the_client_area_painted() {
    use Upd::*;
    let window = UpdWindow {
        style: POPUP_BORDER,
        ..WINDOW_100
    };
    let script = [
        Pump,
        NoUpdate,
        FrameChanged,
        Sent(0, 1),
        NoUpdate,
        Pump,
        Sent(0, 0),
    ];
    assert_eq!(update_script("upd_frame_changed", window, &script), 0);
}

/// A frame invalidated on purpose is out of ValidateRect's reach on
/// Windows 98: GetUpdateRgn is then empty, GetUpdateRect still gives the
/// client area, and one WM_PAINT and one WM_NCPAINT follow.
#[test]
fn an_invalidated_frame_survives_validate_rect() {
    use Upd::*;
    let window = UpdWindow {
        style: POPUP_BORDER,
        ..WINDOW_100
    };
    let script = [
        Pump,
        Redraw(RDW_INVALIDATE | RDW_FRAME),
        Update([0, 0, 98, 98]),
        Validate(None),
        Update([0, 0, 98, 98]),
        EmptyUpdateRgn,
        Pump,
        Sent(1, 1),
        NoUpdate,
    ];
    assert_eq!(update_script("upd_frame", window, &script), 0);
}

/// With a frame still to paint validating keeps it, by the window as it
/// is now: on Windows 98 the 50x50 ring of a shrunk window is left, which
/// grown back reports as 49x49 of the client area. RDW_NOFRAME drops the
/// frame first, and with it all of the rest.
#[test]
fn a_pending_frame_is_clipped_to_the_window_when_validating() {
    use Upd::*;
    let window = UpdWindow {
        style: POPUP_BORDER,
        ..WINDOW_100
    };
    let script = [
        Pump,
        Redraw(RDW_INVALIDATE | RDW_FRAME),
        Size(50, 50),
        Validate(None),
        Size(100, 100),
        Update([0, 0, 49, 49]),
        Pump,
        Sent(1, 1),
    ];
    assert_eq!(update_script("upd_frame_clip", window, &script), 0);
    let script = [
        Pump,
        Redraw(RDW_INVALIDATE | RDW_FRAME),
        Size(50, 50),
        Redraw(RDW_VALIDATE | RDW_NOFRAME),
        Size(100, 100),
        NoUpdate,
        Pump,
        Sent(0, 0),
    ];
    assert_eq!(update_script("upd_noframe", window, &script), 0);
}

const SET_TRANSLATOR: &str = "?_set_se_translator@@YAP6AXIPAU_EXCEPTION_POINTERS@@@ZP6AXI0@Z@Z";
const SET_TERMINATE: &str = "?set_terminate@@YAP6AXXZP6AXXZ@Z";

/// A program with a translator and a try with one catch, in which an
/// access violation happens: the translator gets its code and record, and
/// with `throws` throws (char *)0x55 for the catch (char *) to take;
/// otherwise it returns, and the catch is a catch (...). `ehs` marks the
/// function as built with /EHs. The exit code has a bit each.
fn translator_program(throws: bool, ehs: bool) -> Vec<u8> {
    let names: &[&str] = &[
        "__CxxFrameHandler",
        "_CxxThrowException",
        SET_TRANSLATOR,
        "exit",
    ];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.dll", names)];
    let mut d = Data::default();
    let char_pointer = d.add(&[0; 8]);
    d.text(".PAD");
    let catchable = d.add(&[0; 28]);
    let list = d.add(&[0; 8]);
    let throw_info = d.add(&[0; 16]);
    let thrown = d.add(&[0; 4]);
    let info = d.add(&[0; 36]);
    let unwind = d.add(&[0; 16]);
    let entry = d.add(&[0; 20]);
    let handler = d.add(&[0; 16]);
    let bits = d.add(&[0; 4]);
    let data_len = d.0.len() as u32;
    program(BASE, false, imports, &d.0, |a, l| {
        let code = |a: &mut CodeAssembler, at: [u32; 4]| -> Result<[CodeLabel; 4], IcedError> {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let mut thunk = a.create_label();
            let mut catch = a.create_label();
            let mut after = a.create_label();
            let mut translator = a.create_label();
            let put = |a: &mut CodeAssembler, offset: u32, value: u32| {
                a.mov(dword_ptr(l.at(offset)), value as i32)
            };
            let data = |offset: u32| l.at(offset) as u32;
            put(a, catchable, 1)?;
            put(a, catchable + 4, data(char_pointer))?;
            put(a, catchable + 12, u32::MAX)?;
            put(a, catchable + 20, 4)?;
            put(a, list, 1)?;
            put(a, list + 4, data(catchable))?;
            put(a, throw_info + 12, data(list))?;
            put(a, info, if ehs { 0x1993_0522 } else { 0x1993_0520 })?;
            put(a, info + 4, 2)?;
            put(a, info + 8, data(unwind))?;
            put(a, info + 12, 1)?;
            put(a, info + 16, data(entry))?;
            put(a, info + 32, ehs as u32)?;
            put(a, unwind, u32::MAX)?;
            put(a, unwind + 8, u32::MAX)?;
            put(a, entry + 8, 1)?;
            put(a, entry + 12, 1)?;
            put(a, entry + 16, data(handler))?;
            if throws {
                put(a, handler + 4, data(char_pointer))?;
            }
            put(a, handler + 8, -0x14i32 as u32)?;
            put(a, handler + 12, at[1])?;

            // The second call gets the translator the first set.
            a.push(0x1234)?;
            a.call(f(SET_TRANSLATOR))?;
            a.add(esp, 4)?;
            a.mov(ecx, at[2])?;
            a.push(ecx)?;
            a.call(f(SET_TRANSLATOR))?;
            a.add(esp, 4)?;
            let mut skip = a.create_label();
            a.cmp(eax, 0x1234)?;
            a.jne(skip)?;
            a.or(dword_ptr(l.at(bits)), 1)?;
            a.set_label(&mut skip)?;

            a.push(ebp)?;
            a.mov(ebp, esp)?;
            a.push(-1)?;
            a.mov(eax, at[0])?;
            a.push(eax)?;
            a.push(dword_ptr(0u64).fs())?;
            a.mov(dword_ptr(0u64).fs(), esp)?;
            a.sub(esp, 0x10)?;
            a.mov(dword_ptr(ebp - 0x10), esp)?;
            a.mov(dword_ptr(ebp - 4), 0)?;
            a.xor(eax, eax)?;
            a.mov(eax, dword_ptr(eax))?;
            a.int3()?;

            // catch (char *p): p is what the translator threw.
            a.set_label(&mut catch)?;
            let mut skip = a.create_label();
            if throws {
                a.cmp(dword_ptr(ebp - 0x14), 0x55)?;
                a.jne(skip)?;
            }
            a.or(dword_ptr(l.at(bits)), 4)?;
            a.set_label(&mut skip)?;
            a.mov(eax, at[3])?;
            a.ret()?;

            a.set_label(&mut after)?;
            a.mov(ecx, dword_ptr(ebp - 0x0C))?;
            a.mov(dword_ptr(0u64).fs(), ecx)?;
            a.mov(esp, ebp)?;
            a.pop(ebp)?;
            a.push(dword_ptr(l.at(bits)))?;
            a.call(f("exit"))?;
            a.int3()?;

            // translator(code, pointers): throw (char *)0x55; or return.
            a.set_label(&mut translator)?;
            let mut skip = a.create_label();
            a.mov(eax, dword_ptr(esp + 8))?;
            a.mov(eax, dword_ptr(eax))?;
            a.mov(eax, dword_ptr(eax))?;
            a.cmp(eax, dword_ptr(esp + 4))?;
            a.jne(skip)?;
            a.cmp(eax, 0xC000_0005u32 as i32)?;
            a.jne(skip)?;
            a.or(dword_ptr(l.at(bits)), 2)?;
            a.set_label(&mut skip)?;
            if throws {
                put(a, thrown, 0x55)?;
                a.push(data(throw_info) as i32)?;
                a.push(data(thrown) as i32)?;
                a.call(f("_CxxThrowException"))?;
                a.int3()?;
            } else {
                a.ret()?;
            }

            a.set_label(&mut thunk)?;
            a.mov(eax, data(info))?;
            a.jmp(f("__CxxFrameHandler"))?;
            Ok([thunk, catch, translator, after])
        };
        let labels = code(a, [0; 4])?;
        let ip = (l.data + data_len).next_multiple_of(0x1000) as u64;
        let options = iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
        let result = a.assemble_options(ip, options)?;
        let mut at = [0; 4];
        for (i, label) in labels.iter().enumerate() {
            at[i] = result.label_ip(label)? as u32;
        }
        a.reset();
        code(a, at)?;
        Ok(())
    })
}

/// _set_se_translator: the C++ exception the translator throws reaches
/// the catch.
#[test]
fn a_translator_turns_a_fault_into_a_cxx_exception() {
    let (code, _) = run("msvcrt_se_translator", translator_program(true, false));
    assert_eq!(code, 7);
}

/// A translator that returns leaves the exception to the catch (...).
#[test]
fn a_catch_all_takes_a_fault_the_translator_returned_from() {
    let (code, _) = run(
        "msvcrt_se_translator_returns",
        translator_program(false, false),
    );
    assert_eq!(code, 7);
}

/// A function built with /EHs handles C++ exceptions only: its translator
/// isn't called for the fault, which nothing else handles, so the
/// program ends with FFh. That is what MSVCRT.DLL of Windows 11 does.
/// Windows 98's DLL knows only magic 19930520h and ends the program with
/// terminate() for this table; the built-in one takes the later magic
/// numbers for the programs that use them.
#[test]
fn a_function_built_with_ehs_does_not_translate() {
    let (code, _) = run("msvcrt_se_translator_ehs", translator_program(true, true));
    assert_eq!(code, 0xFF);
}

/// What a translator of `nested_frames_program` does: throws (char *)0x55,
/// the same with a destructor in the throw's ThrowInfo, that on its first
/// call and returns after it, returns or faults.
#[derive(Clone, Copy, PartialEq)]
enum Translator {
    Throws,
    ThrowsWithDestructor,
    ThrowsOnce,
    Returns,
    Faults,
}

/// The inner function's try: a catch (char), which takes neither the fault
/// nor the (char *) thrown; a catch (...) before a catch (char); no try
/// block at all; a catch (...) whose block faults; that with a try around
/// it whose catch (...) sets the 10h bit; or a FuncInfo with a bad magic.
#[derive(Clone, Copy, PartialEq)]
enum Inner {
    CatchChar,
    CatchAllFirst,
    NoTry,
    CatchFaults,
    CatchFaultsInTry,
    BadMagic,
    /// A catch (...) whose block does `throw;`.
    CatchRethrows,
    /// A catch (char *) whose block faults.
    CaughtFaults,
    /// The frame in state 9, past its table.
    BadState,
    /// A throw with no frame on the chain.
    Uncaught,
}

/// The outer function: none, a catch (char *) or a catch (...).
#[derive(Clone, Copy, PartialEq)]
enum Outer {
    None,
    CatchPointer,
    CatchAll,
}

/// A program with a translator, a __except-like SEH frame of its own and,
/// inside it, the outer function and the inner one, which runs into an
/// access violation or, with `int3`, a breakpoint. The exit code says what
/// happened: the low four bits how many times the translator ran, 10h that
/// the outer catch ran, 20h that it got 55h, 40h that the SEH frame saw
/// the exception the inner function raised with its parameters, 80h that
/// the thrown object's destructor ran.
fn nested_frames_program(
    translator: Translator,
    inner: Inner,
    outer: Outer,
    int3: bool,
) -> Vec<u8> {
    const STATES: u32 = 2;
    let names: &[&str] = &[
        "__CxxFrameHandler",
        "_CxxThrowException",
        SET_TRANSLATOR,
        SET_TERMINATE,
        "exit",
    ];
    let imports: &[(&str, &[&str])] = &[("MSVCRT.dll", names)];
    let mut d = Data::default();
    let char_pointer = d.add(&[0; 8]);
    d.text(".PAD");
    let char_type = d.add(&[0; 8]);
    d.text(".D");
    let catchable = d.add(&[0; 28]);
    let list = d.add(&[0; 8]);
    let throw_info = d.add(&[0; 16]);
    let thrown = d.add(&[0; 4]);
    let inner_info = d.add(&[0; 36]);
    let outer_info = d.add(&[0; 36]);
    let unwind = d.add(&[0; 16]);
    let inner_try = d.add(&[0; 40]);
    let outer_try = d.add(&[0; 20]);
    let inner_handlers = d.add(&[0; 32]);
    let outer_handler = d.add(&[0; 16]);
    let bits = d.add(&[0; 4]);
    let data_len = d.0.len() as u32;
    program(BASE, false, imports, &d.0, |a, l| {
        let code = |a: &mut CodeAssembler, at: [u32; 11]| -> Result<[CodeLabel; 11], IcedError> {
            let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
            let put = |a: &mut CodeAssembler, offset: u32, value: u32| {
                a.mov(dword_ptr(l.at(offset)), value as i32)
            };
            let data = |offset: u32| l.at(offset) as u32;
            let mut inner_thunk = a.create_label();
            let mut outer_thunk = a.create_label();
            let mut inner_code = a.create_label();
            let mut outer_code = a.create_label();
            let mut outer_catch = a.create_label();
            let mut outer_after = a.create_label();
            let mut translate = a.create_label();
            let mut seh = a.create_label();
            let mut destructor = a.create_label();
            let mut faulting_catch = a.create_label();
            let mut around_catch = a.create_label();
            let mut inner_after = a.create_label();
            let mut on_terminate = a.create_label();
            let [
                inner_at,
                outer_at,
                catch_at,
                after_at,
                translate_at,
                seh_at,
                destructor_at,
                faulting_at,
                around_at,
                inner_after_at,
                terminate_at,
            ] = at;

            put(a, catchable, 1)?;
            put(a, catchable + 4, data(char_pointer))?;
            put(a, catchable + 12, u32::MAX)?;
            put(a, catchable + 20, 4)?;
            put(a, list, 1)?;
            put(a, list + 4, data(catchable))?;
            if matches!(
                translator,
                Translator::ThrowsWithDestructor | Translator::ThrowsOnce
            ) {
                put(a, throw_info + 4, destructor_at)?;
            }
            put(a, throw_info + 12, data(list))?;
            let tries = match inner {
                Inner::NoTry => 0,
                Inner::CatchFaultsInTry => 2,
                _ => 1,
            };
            for (info, tries, entry) in [(inner_info, tries, inner_try), (outer_info, 1, outer_try)]
            {
                let bad = info == inner_info && inner == Inner::BadMagic;
                put(a, info, if bad { 0x1234_5678 } else { 0x1993_0520 })?;
                put(a, info + 4, STATES)?;
                put(a, info + 8, data(unwind))?;
                put(a, info + 12, tries)?;
                put(a, info + 16, data(entry))?;
            }
            put(a, unwind, u32::MAX)?;
            // In the inner catch block, state 1, the try around it holds.
            let before = if inner == Inner::CatchFaultsInTry {
                0
            } else {
                u32::MAX
            };
            put(a, unwind + 8, before)?;
            for entry in [inner_try, outer_try] {
                put(a, entry + 8, 1)?;
            }
            // The inner catches aren't taken: a return from one is an int3.
            put(
                a,
                inner_try + 12,
                1 + (inner == Inner::CatchAllFirst) as u32,
            )?;
            put(a, inner_try + 16, data(inner_handlers))?;
            match inner {
                Inner::CatchChar => put(a, inner_handlers + 4, data(char_type))?,
                Inner::CatchFaults | Inner::CatchFaultsInTry | Inner::CatchRethrows => {
                    put(a, inner_handlers + 12, faulting_at)?;
                }
                Inner::CaughtFaults => {
                    put(a, inner_handlers + 4, data(char_pointer))?;
                    put(a, inner_handlers + 8, -0x14i32 as u32)?;
                    put(a, inner_handlers + 12, faulting_at)?;
                }
                _ => put(a, inner_handlers + 16 + 4, data(char_type))?,
            }
            // The try around it: its first state to 2, its catch to 3.
            put(a, inner_try + 20 + 4, 2)?;
            put(a, inner_try + 20 + 8, 3)?;
            put(a, inner_try + 20 + 12, 1)?;
            put(a, inner_try + 20 + 16, data(inner_handlers + 16))?;
            if inner == Inner::CatchFaultsInTry {
                put(a, inner_handlers + 16 + 12, around_at)?;
            }
            put(a, outer_try + 12, 1)?;
            put(a, outer_try + 16, data(outer_handler))?;
            if outer == Outer::CatchPointer {
                put(a, outer_handler + 4, data(char_pointer))?;
            }
            put(a, outer_handler + 8, -0x14i32 as u32)?;
            put(a, outer_handler + 12, catch_at)?;

            a.mov(ecx, translate_at)?;
            a.push(ecx)?;
            a.call(f(SET_TRANSLATOR))?;
            a.add(esp, 4)?;
            if matches!(inner, Inner::BadState | Inner::Uncaught) {
                a.mov(ecx, terminate_at)?;
                a.push(ecx)?;
                a.call(f(SET_TERMINATE))?;
                a.add(esp, 4)?;
            }
            a.mov(eax, seh_at)?;
            a.push(eax)?;
            a.push(dword_ptr(0u64).fs())?;
            a.mov(dword_ptr(0u64).fs(), esp)?;
            if outer == Outer::None {
                a.call(inner_code)?;
            } else {
                a.call(outer_code)?;
            }
            a.pop(dword_ptr(0u64).fs())?;
            a.add(esp, 4)?;
            a.push(dword_ptr(l.at(bits)))?;
            a.call(f("exit"))?;
            a.int3()?;

            // A function with a try around what it does.
            let frame = |a: &mut CodeAssembler, thunk: u32| -> Result<(), IcedError> {
                a.push(ebp)?;
                a.mov(ebp, esp)?;
                a.push(-1)?;
                a.mov(eax, thunk)?;
                a.push(eax)?;
                a.push(dword_ptr(0u64).fs())?;
                a.mov(dword_ptr(0u64).fs(), esp)?;
                a.sub(esp, 0x10)?;
                a.mov(dword_ptr(ebp - 0x10), esp)?;
                a.mov(dword_ptr(ebp - 4), 0)
            };
            a.set_label(&mut inner_code)?;
            frame(a, inner_at)?;
            if inner == Inner::BadState {
                a.mov(dword_ptr(ebp - 4), 9)?;
            }
            if inner == Inner::Uncaught {
                a.mov(dword_ptr(0u64).fs(), -1)?;
                a.push(data(throw_info) as i32)?;
                a.push(data(thrown) as i32)?;
                a.call(f("_CxxThrowException"))?;
            } else if int3 {
                a.int3()?;
            } else {
                a.xor(eax, eax)?;
                a.mov(eax, dword_ptr(eax))?;
            }
            a.int3()?;

            // The inner catches.
            a.set_label(&mut faulting_catch)?;
            if inner == Inner::CatchRethrows {
                a.push(0)?;
                a.push(0)?;
                a.call(f("_CxxThrowException"))?;
            } else {
                a.xor(eax, eax)?;
                a.mov(eax, dword_ptr(eax))?;
            }
            a.int3()?;
            a.set_label(&mut around_catch)?;
            a.or(dword_ptr(l.at(bits)), 0x10)?;
            a.mov(eax, inner_after_at)?;
            a.ret()?;
            a.set_label(&mut inner_after)?;
            a.mov(ecx, dword_ptr(ebp - 0x0C))?;
            a.mov(dword_ptr(0u64).fs(), ecx)?;
            a.mov(esp, ebp)?;
            a.pop(ebp)?;
            a.ret()?;

            a.set_label(&mut outer_code)?;
            frame(a, outer_at)?;
            a.call(inner_code)?;
            a.int3()?;

            // The outer catch.
            a.set_label(&mut outer_catch)?;
            let mut skip = a.create_label();
            a.or(dword_ptr(l.at(bits)), 0x10)?;
            a.cmp(dword_ptr(ebp - 0x14), 0x55)?;
            a.jne(skip)?;
            a.or(dword_ptr(l.at(bits)), 0x20)?;
            a.set_label(&mut skip)?;
            a.mov(eax, after_at)?;
            a.ret()?;

            a.set_label(&mut outer_after)?;
            a.mov(ecx, dword_ptr(ebp - 0x0C))?;
            a.mov(dword_ptr(0u64).fs(), ecx)?;
            a.mov(esp, ebp)?;
            a.pop(ebp)?;
            a.ret()?;

            // translator(code, pointers): count, then do what it does.
            a.set_label(&mut translate)?;
            a.add(dword_ptr(l.at(bits)), 1)?;
            match translator {
                Translator::Throws | Translator::ThrowsWithDestructor => {
                    put(a, thrown, 0x55)?;
                    a.push(data(throw_info) as i32)?;
                    a.push(data(thrown) as i32)?;
                    a.call(f("_CxxThrowException"))?;
                    a.int3()?;
                }
                Translator::Returns => a.ret()?,
                Translator::ThrowsOnce => {
                    let mut once = a.create_label();
                    a.cmp(dword_ptr(l.at(bits)), 1)?;
                    a.je(once)?;
                    a.ret()?;
                    a.set_label(&mut once)?;
                    put(a, thrown, 0x55)?;
                    a.push(data(throw_info) as i32)?;
                    a.push(data(thrown) as i32)?;
                    a.call(f("_CxxThrowException"))?;
                    a.int3()?;
                }
                Translator::Faults => {
                    let mut go_on = a.create_label();
                    a.cmp(dword_ptr(l.at(bits)), 4)?;
                    a.jb(go_on)?;
                    a.push(dword_ptr(l.at(bits)))?;
                    a.call(f("exit"))?;
                    a.set_label(&mut go_on)?;
                    a.xor(eax, eax)?;
                    a.mov(eax, dword_ptr(eax))?;
                    a.ret()?;
                }
            }

            // The SEH frame's handler: ends the program.
            a.set_label(&mut seh)?;
            let mut skip = a.create_label();
            a.mov(eax, dword_ptr(esp + 4))?;
            let raised = if int3 { 0x8000_0003u32 } else { 0xC000_0005 };
            a.cmp(dword_ptr(eax), raised as i32)?;
            a.jne(skip)?;
            // NumberParameters: 2 for a fault, 1 for a breakpoint.
            a.cmp(dword_ptr(eax + 16), if int3 { 1 } else { 2 })?;
            a.jne(skip)?;
            a.or(dword_ptr(l.at(bits)), 0x40)?;
            a.set_label(&mut skip)?;
            a.push(dword_ptr(l.at(bits)))?;
            a.call(f("exit"))?;
            a.int3()?;

            a.set_label(&mut destructor)?;
            a.or(dword_ptr(l.at(bits)), 0x80)?;
            a.ret()?;

            // The terminate handler.
            a.set_label(&mut on_terminate)?;
            a.or(dword_ptr(l.at(bits)), 0x70)?;
            a.push(dword_ptr(l.at(bits)))?;
            a.call(f("exit"))?;
            a.int3()?;

            a.set_label(&mut inner_thunk)?;
            a.mov(eax, data(inner_info))?;
            a.jmp(f("__CxxFrameHandler"))?;
            a.set_label(&mut outer_thunk)?;
            a.mov(eax, data(outer_info))?;
            a.jmp(f("__CxxFrameHandler"))?;
            Ok([
                inner_thunk,
                outer_thunk,
                outer_catch,
                outer_after,
                translate,
                seh,
                destructor,
                faulting_catch,
                around_catch,
                inner_after,
                on_terminate,
            ])
        };
        let labels = code(a, [0; 11])?;
        let ip = (l.data + data_len).next_multiple_of(0x1000) as u64;
        let options = iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
        let result = a.assemble_options(ip, options)?;
        let mut at = [0; 11];
        for (i, label) in labels.iter().enumerate() {
            at[i] = result.label_ip(label)? as u32;
        }
        a.reset();
        code(a, at)?;
        Ok(())
    })
}

/// `nested_frames_program` run: its exit code.
fn run_nested(test: &str, translator: Translator, inner: Inner, outer: Outer) -> u8 {
    run(test, nested_frames_program(translator, inner, outer, false)).0
}

/// `throw;` in a catch (...) of a fault: the block's guard runs the
/// translator, the block ends and the search that found the catch goes on,
/// so that the SEH frame gets the fault's own record.
#[test]
fn a_rethrown_fault_keeps_its_record() {
    let code = run_nested(
        "msvcrt_rethrow_fault",
        Translator::Returns,
        Inner::CatchRethrows,
        Outer::None,
    );
    assert_eq!(code, 0x42);
}

/// The same with a catch (...) outside: one more call, and it takes the
/// fault.
#[test]
fn a_rethrown_fault_reaches_the_outer_catch() {
    let code = run_nested(
        "msvcrt_rethrow_fault_outer",
        Translator::Returns,
        Inner::CatchRethrows,
        Outer::CatchAll,
    );
    assert_eq!(code, 0x13);
}

/// A catch block an exception leaves ends as if it returned: the catch
/// (char *) faults, three more calls of the translator follow, and the
/// unwind for the outer catch (...) destroys the object of the first.
#[test]
fn an_abandoned_catch_destroys_its_object() {
    let code = run_nested(
        "msvcrt_abandoned_catch",
        Translator::ThrowsOnce,
        Inner::CaughtFaults,
        Outer::CatchAll,
    );
    assert_eq!(code, 0x94);
}

/// A state past the table is terminate(), before the translator, and the
/// thread's terminate handler runs.
#[test]
fn a_bad_state_calls_the_terminate_handler() {
    let code = run_nested(
        "msvcrt_bad_state",
        Translator::Returns,
        Inner::BadState,
        Outer::None,
    );
    assert_eq!(code, 0x70);
}

/// A C++ exception nothing takes reaches MSVCRT's unhandled exception
/// filter, which is terminate().
#[test]
fn an_uncaught_exception_calls_the_terminate_handler() {
    let code = run_nested(
        "msvcrt_uncaught",
        Translator::Returns,
        Inner::Uncaught,
        Outer::None,
    );
    assert_eq!(code, 0x70);
}

/// MSVCRT.DLL 6.00.8397 looks for the exception a translator throws in the
/// function it ran for and no further: with no catch there the exception
/// is destroyed and the fault goes on to the outer function, whose handler
/// runs the translator again, so that one's throw is what the outer
/// catch (char *) gets.
#[test]
fn a_translated_exception_stays_in_its_function() {
    let code = run_nested(
        "msvcrt_se_translator_outer",
        Translator::Throws,
        Inner::CatchChar,
        Outer::CatchPointer,
    );
    assert_eq!(code, 0x32);
}

/// The same with a catch (...) outside: two calls, and the outer one's
/// throw is what it takes.
#[test]
fn a_catch_all_outside_gets_the_second_translation() {
    let code = run_nested(
        "msvcrt_se_translator_outer_all",
        Translator::Throws,
        Inner::CatchChar,
        Outer::CatchAll,
    );
    assert_eq!(code, 0x12);
}

/// Past the last function with a try, a frame of another kind sees the
/// access violation, never the C++ exception.
#[test]
fn an_seh_frame_sees_the_fault_and_not_the_translation() {
    let code = run_nested(
        "msvcrt_se_translator_seh",
        Translator::Throws,
        Inner::CatchChar,
        Outer::None,
    );
    assert_eq!(code, 0x41);
}

/// The exception nothing took is destroyed on the way.
#[test]
fn a_dropped_translation_is_destroyed() {
    let code = run_nested(
        "msvcrt_se_translator_destroyed",
        Translator::ThrowsWithDestructor,
        Inner::CatchChar,
        Outer::None,
    );
    assert_eq!(code, 0xC1);
}

/// A fault in the translator is terminate(): abort()'s exit code 3, after
/// one call and with the catch (...) never reached.
#[test]
fn a_fault_in_the_translator_terminates() {
    let code = run_nested(
        "msvcrt_se_translator_faults",
        Translator::Faults,
        Inner::CatchChar,
        Outer::CatchAll,
    );
    assert_eq!(code, 3);
}

/// For an exception other than C++ the DLL looks at the last handler of a
/// try only, so a catch (...) ahead of another handler doesn't take it.
#[test]
fn only_the_last_handler_takes_a_fault() {
    let code = run_nested(
        "msvcrt_se_translator_not_last",
        Translator::Returns,
        Inner::CatchAllFirst,
        Outer::None,
    );
    assert_eq!(code, 0x41);
}

/// A translator that returns is called once for each function with a try,
/// innermost first, up to the one that takes the fault.
#[test]
fn a_translator_runs_for_each_function_with_a_try() {
    let code = run_nested(
        "msvcrt_se_translator_each",
        Translator::Returns,
        Inner::CatchChar,
        Outer::CatchAll,
    );
    assert_eq!(code, 0x12);
}

/// A function with no try block doesn't call it.
#[test]
fn a_function_without_try_blocks_does_not_translate() {
    let code = run_nested(
        "msvcrt_se_translator_no_try",
        Translator::Returns,
        Inner::NoTry,
        Outer::CatchAll,
    );
    assert_eq!(code, 0x11);
}

/// In a catch block the DLL has a guard frame on top of the function's, and
/// both call the translator: the fault there runs it twice more, three
/// calls with the one for the fault the catch took.
#[test]
fn a_fault_in_a_catch_block_translates_twice() {
    let code = run_nested(
        "msvcrt_se_translator_in_catch",
        Translator::Returns,
        Inner::CatchFaults,
        Outer::None,
    );
    assert_eq!(code, 0x43);
}

/// With a try around the catch block, the catch (...) of that try is only
/// looked at from the function's frame, after both calls.
#[test]
fn a_try_around_a_catch_block_comes_after_both_calls() {
    let code = run_nested(
        "msvcrt_se_translator_around_catch",
        Translator::Returns,
        Inner::CatchFaultsInTry,
        Outer::None,
    );
    assert_eq!(code, 0x13);
}

/// A translator that throws there: the guard's call finds nothing at its
/// depth and the exception is dropped, the frame's call throws again, and
/// the try around the catch block takes that.
#[test]
fn a_throw_in_a_catch_block_goes_to_the_try_around_it() {
    let code = run_nested(
        "msvcrt_se_translator_throw_in_catch",
        Translator::Throws,
        Inner::CatchFaultsInTry,
        Outer::None,
    );
    assert_eq!(code, 0x13);
}

/// A FuncInfo with a bad magic number is terminate(), before anything else.
#[test]
fn a_bad_func_info_terminates() {
    let code = run_nested(
        "msvcrt_bad_func_info",
        Translator::Returns,
        Inner::BadMagic,
        Outer::None,
    );
    assert_eq!(code, 3);
}

/// The 1999 DLL translates a breakpoint as any other exception; later ones
/// skip it. Its record has one parameter on Windows 98 and later.
#[test]
fn a_breakpoint_is_translated() {
    let program = nested_frames_program(Translator::Returns, Inner::CatchChar, Outer::None, true);
    let (code, _) = run("msvcrt_se_translator_int3", program);
    assert_eq!(code, 0x41);
}

/// A drive's current directory as MSVCRT's _chdir keeps it, in a variable
/// whose name starts with "=", set and read back; a name with "=" further
/// on is refused with ERROR_INVALID_PARAMETER. A bit each in the exit
/// code.
#[test]
fn a_variable_name_can_start_with_an_equals_sign() {
    let names: &[&str] = &[
        "SetEnvironmentVariableA",
        "GetEnvironmentVariableA",
        "GetLastError",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0u8; 0x40];
    data[..4].copy_from_slice(b"=D:\0");
    data[4..8].copy_from_slice(b"D:\\\0");
    data[8..12].copy_from_slice(b"A=B\0");
    let exe = program(BASE, false, imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        // SetEnvironmentVariableA("=D:", "D:\") succeeds.
        a.push(l.at(4) as i32)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.test(eax, eax)?;
        a.setne(bl)?;
        // GetEnvironmentVariableA("=D:") gives "D:\", 3 long.
        a.push(0x20)?;
        a.push(l.at(0x20) as i32)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(1))?;
        a.cmp(eax, 3)?;
        a.sete(al)?;
        a.shl(al, 1)?;
        a.or(bl, al)?;
        a.cmp(dword_ptr(l.at(0x20)), 0x005C_3A44)?;
        a.sete(al)?;
        a.shl(al, 2)?;
        a.or(bl, al)?;
        // SetEnvironmentVariableA("A=B", "D:\") fails.
        a.push(l.at(4) as i32)?;
        a.push(l.at(8) as i32)?;
        a.call(l.import(0))?;
        a.test(eax, eax)?;
        a.sete(al)?;
        a.shl(al, 3)?;
        a.or(bl, al)?;
        a.call(l.import(2))?;
        a.cmp(eax, 87)?;
        a.sete(al)?;
        a.shl(al, 4)?;
        a.or(bl, al)?;
        a.movzx(eax, bl)?;
        a.ret()
    });
    assert_eq!(run("drive_variable", exe).0, 0b1_1111);
}

/// A child given the environment "=D:=D:\" and "A=1" finds only "A=1" in
/// the C runtime's: MSVCRT leaves out the strings whose name starts with
/// "=". Its exit code is the count, with 0x10 if the one it found is A's.
#[test]
fn the_c_runtime_leaves_drive_variables_out_of_its_environment() {
    let child = {
        let imports: &[(&str, &[&str])] = &[("MSVCRT.dll", &["__getmainargs", "exit"])];
        // argc, argv, env and the startup info.
        program(BASE, false, imports, &[0; 0x20], |a, l| {
            a.push(l.at(0x10) as i32)?;
            a.push(0)?;
            a.push(l.at(8) as i32)?;
            a.push(l.at(4) as i32)?;
            a.push(l.at(0) as i32)?;
            a.call(l.import(0))?;
            a.add(esp, 20)?;
            a.mov(esi, dword_ptr(l.at(8)))?;
            a.xor(ebx, ebx)?;
            let mut count = a.create_label();
            let mut counted = a.create_label();
            a.set_label(&mut count)?;
            a.cmp(dword_ptr(esi + ebx * 4), 0)?;
            a.je(counted)?;
            a.inc(ebx)?;
            a.jmp(count)?;
            a.set_label(&mut counted)?;
            a.mov(eax, dword_ptr(esi))?;
            a.cmp(byte_ptr(eax), b'A' as i32)?;
            a.sete(al)?;
            a.shl(al, 4)?;
            a.or(bl, al)?;
            a.push(ebx)?;
            a.call(l.import(1))?;
            a.int3()
        })
    };
    let names: &[&str] = &[
        "CreateProcessA",
        "WaitForSingleObject",
        "GetExitCodeProcess",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The command line, the environment block at 0x10, STARTUPINFO at
    // 0x40, PROCESS_INFORMATION at 0x90, the exit code at 0xA0.
    let mut data = b"C.EXE\0".to_vec();
    data.resize(0xB0, 0);
    data[0x10..0x1D].copy_from_slice(b"=D:=D:\\\0A=1\0\0");
    data[0x40] = 68;
    let parent = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.push(l.at(0x90) as i32)?;
        a.push(l.at(0x40) as i32)?;
        a.push(0)?;
        a.push(l.at(0x10) as i32)?;
        for _ in 0..4 {
            a.push(0)?;
        }
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.call(f("CreateProcessA"))?;
        a.push(-1)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("WaitForSingleObject"))?;
        a.push(l.at(0xA0) as i32)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("GetExitCodeProcess"))?;
        a.push(dword_ptr(l.at(0xA0)))?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let mut cpu = Cpu::new(scratch(
        "drive_variables_environ",
        &[("T.EXE", parent), ("C.EXE", child)],
    ));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(run_to_exit(&mut cpu, 200), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0x11, "{}", printed(&cpu));
}

const GENERIC_WRITE: i32 = 0x4000_0000;
const CREATE_ALWAYS: i32 = 2;
const INFINITE: i32 = -1;
const WAIT_TIMEOUT: i32 = 0x102;
const WAIT_FAILED: i32 = -1;
const WM_CLOSE: i32 = 0x0010;
const WS_POPUP: i32 = 0x8000_0000u32 as i32;

/// A program for `subsystem` importing `kernel32` from KERNEL32 and
/// `user32` from USER32, with `data` and the code `f` makes, which is
/// given the import address table slot of a function by its name.
fn win_program(
    subsystem: u16,
    kernel32: &[&str],
    user32: &[&str],
    data: &[u8],
    f: impl FnOnce(
        &mut CodeAssembler,
        &Layout,
        &dyn Fn(&str) -> AsmMemoryOperand,
    ) -> Result<(), IcedError>,
) -> Vec<u8> {
    let mut imports: Vec<(&str, &[&str])> = vec![("KERNEL32.DLL", kernel32)];
    if !user32.is_empty() {
        imports.push(("USER32.DLL", user32));
    }
    let names: Vec<&str> = kernel32.iter().chain(user32).copied().collect();
    program_for(subsystem, BASE, false, &imports, data, |a, l| {
        let slot = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        f(a, l, &slot)
    })
}

/// A GUI program that works for 300 ms, writes the file `name` and only
/// then gets messages, from a timer whose first one ends it: until then
/// it isn't idle.
fn works_then_waits_for_input(name: &str) -> Vec<u8> {
    let kernel32 = ["Sleep", "CreateFileA", "CloseHandle", "ExitProcess"];
    let user32 = ["SetTimer", "GetMessageA"];
    // The file's name, then a MSG at 0x20.
    let mut data = name.as_bytes().to_vec();
    data.resize(0x40, 0);
    win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        a.push(300)?;
        a.call(f("Sleep"))?;
        push_args(
            a,
            &[l.at(0) as i32, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0],
        )?;
        a.call(f("CreateFileA"))?;
        a.push(eax)?;
        a.call(f("CloseHandle"))?;
        push_args(a, &[0, 0, 100, 0])?;
        a.call(f("SetTimer"))?;
        push_args(a, &[l.at(0x20) as i32, 0, 0, 0])?;
        a.call(f("GetMessageA"))?;
        a.push(0)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    })
}

/// A program for `subsystem` that never gets messages: it sleeps until
/// it is ended.
fn never_waits_for_input(subsystem: u16) -> Vec<u8> {
    win_program(subsystem, &["Sleep"], &[], &[0; 4], |a, _, f| {
        a.push(INFINITE)?;
        a.call(f("Sleep"))?;
        a.int3()
    })
}

/// A console program that works for 300 ms, writes the file `name` and
/// ends.
fn console_writes(name: &str) -> Vec<u8> {
    let kernel32 = ["Sleep", "CreateFileA", "CloseHandle", "ExitProcess"];
    let mut data = name.as_bytes().to_vec();
    data.resize(0x20, 0);
    win_program(pe::SUBSYSTEM_CONSOLE, &kernel32, &[], &data, |a, l, f| {
        a.push(300)?;
        a.call(f("Sleep"))?;
        push_args(
            a,
            &[l.at(0) as i32, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0],
        )?;
        a.call(f("CreateFileA"))?;
        a.push(eax)?;
        a.call(f("CloseHandle"))?;
        a.push(0)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    })
}

/// Run T.EXE, which starts the other programs of `files`, to its end:
/// its exit code.
fn run_family(test: &str, files: &[(&str, Vec<u8>)]) -> u8 {
    run_family_for(test, files, 400)
}

/// `run_family`, for at most `batches` batches.
fn run_family_for(test: &str, files: &[(&str, Vec<u8>)], batches: usize) -> u8 {
    let mut cpu = Cpu::new(scratch(test, files));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(run_to_exit(&mut cpu, batches), "{}", printed(&cpu));
    cpu.errorlevel
}

/// Set bit `bit` of EBX if the condition `cc` sets AL.
fn bit_if(
    a: &mut CodeAssembler,
    cc: fn(&mut CodeAssembler, AsmRegister8) -> Result<(), IcedError>,
    bit: u32,
) -> Result<(), IcedError> {
    cc(a, al)?;
    a.movzx(eax, al)?;
    a.shl(eax, bit)?;
    a.or(ebx, eax)
}

fn eq(a: &mut CodeAssembler, r: AsmRegister8) -> Result<(), IcedError> {
    a.sete(r)
}

fn ne(a: &mut CodeAssembler, r: AsmRegister8) -> Result<(), IcedError> {
    a.setne(r)
}

/// CreateProcessA of the command line at `line` of the data, with the
/// STARTUPINFO at 0x40 and the PROCESS_INFORMATION at 0x90.
fn create_child(
    a: &mut CodeAssembler,
    l: &Layout,
    f: &dyn Fn(&str) -> AsmMemoryOperand,
    line: u32,
) -> Result<(), IcedError> {
    a.push(l.at(0x90) as i32)?;
    a.push(l.at(0x40) as i32)?;
    for _ in 0..6 {
        a.push(0)?;
    }
    a.push(l.at(line) as i32)?;
    a.push(0)?;
    a.call(f("CreateProcessA"))
}

/// WaitForInputIdle of the process at 0x90 for `ms`.
fn idle(
    a: &mut CodeAssembler,
    l: &Layout,
    f: &dyn Fn(&str) -> AsmMemoryOperand,
    ms: i32,
) -> Result<(), IcedError> {
    a.push(ms)?;
    a.push(dword_ptr(l.at(0x90)))?;
    a.call(f("WaitForInputIdle"))
}

/// Data with `texts` at their offsets, a STARTUPINFO at 0x40 and room
/// for a PROCESS_INFORMATION at 0x90 and more up to 0x100.
fn child_data(texts: &[(usize, &str)]) -> Vec<u8> {
    let mut data = Vec::new();
    for &(at, text) in texts {
        data.resize(at, 0);
        data.extend_from_slice(text.as_bytes());
    }
    data.resize(0x100, 0);
    data[0x40] = 68;
    data
}

#[test]
fn win_exec_returns_once_the_program_waits_for_input() {
    // C.EXE writes C.DAT before it gets messages, so it is there when
    // WinExec returns. D.EXE is a console program, which WinExec doesn't
    // wait for: D.DAT isn't there yet.
    let kernel32 = ["WinExec", "GetFileAttributesA", "Sleep", "ExitProcess"];
    let user32 = ["WaitForInputIdle"];
    let data = child_data(&[
        (0, "C.EXE"),
        (0x10, "C.DAT"),
        (0x20, "D.EXE"),
        (0x30, "D.DAT"),
    ]);
    let parent = win_program(
        pe::SUBSYSTEM_CONSOLE,
        &kernel32,
        &user32,
        &data,
        |a, l, f| {
            a.xor(ebx, ebx)?;
            push_args(a, &[l.at(0) as i32, 1])?;
            a.call(f("WinExec"))?;
            a.cmp(eax, 33)?;
            bit_if(a, eq, 0)?;
            a.push(l.at(0x10) as i32)?;
            a.call(f("GetFileAttributesA"))?;
            a.cmp(eax, -1)?;
            bit_if(a, ne, 1)?;
            push_args(a, &[l.at(0x20) as i32, 1])?;
            a.call(f("WinExec"))?;
            a.cmp(eax, 33)?;
            bit_if(a, eq, 2)?;
            a.push(l.at(0x30) as i32)?;
            a.call(f("GetFileAttributesA"))?;
            a.cmp(eax, -1)?;
            bit_if(a, eq, 3)?;
            // The children end before the parent.
            a.push(1000)?;
            a.call(f("Sleep"))?;
            a.push(ebx)?;
            a.call(f("ExitProcess"))?;
            a.int3()
        },
    );
    let code = run_family(
        "win_exec_idle",
        &[
            ("T.EXE", parent),
            ("C.EXE", works_then_waits_for_input("C.DAT")),
            ("D.EXE", console_writes("D.DAT")),
        ],
    );
    assert_eq!(code, 0xF, "the checks that failed: {:04b}", !code & 0xF);
}

#[test]
fn wait_for_input_idle_waits_for_the_program_or_times_out() {
    let kernel32 = [
        "CreateProcessA",
        "TerminateProcess",
        "WaitForSingleObject",
        "GetFileAttributesA",
        "GetTickCount",
        "ExitProcess",
    ];
    let user32 = ["WaitForInputIdle"];
    // The command lines and A.DAT; the time a wait started at 0xA0.
    let texts = [
        (0, "A.EXE"),
        (0x10, "B.EXE"),
        (0x20, "E.EXE"),
        (0x30, "A.DAT"),
    ];
    let data = child_data(&texts);
    let parent = win_program(
        pe::SUBSYSTEM_CONSOLE,
        &kernel32,
        &user32,
        &data,
        |a, l, f| {
            let started = |a: &mut CodeAssembler| {
                a.call(f("GetTickCount"))?;
                a.mov(dword_ptr(l.at(0xA0)), eax)
            };
            let elapsed = |a: &mut CodeAssembler| {
                a.call(f("GetTickCount"))?;
                a.sub(eax, dword_ptr(l.at(0xA0)))
            };
            let terminate = |a: &mut CodeAssembler| {
                a.push(0)?;
                a.push(dword_ptr(l.at(0x90)))?;
                a.call(f("TerminateProcess"))
            };
            a.xor(ebx, ebx)?;
            // A.EXE: 0 once it waits for input, by when it wrote
            // A.DAT; once it ended, WAIT_FAILED.
            create_child(a, l, f, 0)?;
            idle(a, l, f, 5000)?;
            a.test(eax, eax)?;
            bit_if(a, eq, 0)?;
            a.push(l.at(0x30) as i32)?;
            a.call(f("GetFileAttributesA"))?;
            a.cmp(eax, -1)?;
            bit_if(a, ne, 1)?;
            a.push(INFINITE)?;
            a.push(dword_ptr(l.at(0x90)))?;
            a.call(f("WaitForSingleObject"))?;
            idle(a, l, f, 100)?;
            a.cmp(eax, WAIT_FAILED)?;
            bit_if(a, eq, 2)?;
            // B.EXE never gets messages: WAIT_TIMEOUT once the 200 ms
            // passed.
            create_child(a, l, f, 0x10)?;
            started(a)?;
            idle(a, l, f, 200)?;
            a.cmp(eax, WAIT_TIMEOUT)?;
            bit_if(a, eq, 3)?;
            elapsed(a)?;
            a.cmp(eax, 200)?;
            bit_if(a, |a, r| a.setae(r), 4)?;
            terminate(a)?;
            // E.EXE is a console program: WAIT_FAILED at once.
            create_child(a, l, f, 0x20)?;
            started(a)?;
            idle(a, l, f, 5000)?;
            a.cmp(eax, WAIT_FAILED)?;
            bit_if(a, eq, 5)?;
            elapsed(a)?;
            a.cmp(eax, 100)?;
            bit_if(a, |a, r| a.setb(r), 6)?;
            terminate(a)?;
            // A handle that isn't one: WAIT_FAILED.
            push_args(a, &[0x7FF0, 100])?;
            a.call(f("WaitForInputIdle"))?;
            a.cmp(eax, WAIT_FAILED)?;
            bit_if(a, eq, 7)?;
            a.push(ebx)?;
            a.call(f("ExitProcess"))?;
            a.int3()
        },
    );
    let code = run_family(
        "wait_for_input_idle",
        &[
            ("T.EXE", parent),
            ("A.EXE", works_then_waits_for_input("A.DAT")),
            ("B.EXE", never_waits_for_input(pe::SUBSYSTEM_GUI)),
            ("E.EXE", never_waits_for_input(pe::SUBSYSTEM_CONSOLE)),
        ],
    );
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

#[test]
fn wait_for_input_idle_handles_messages_sent_to_the_waiting_thread() {
    // S.EXE sends WM_CLOSE to the parent's window before it gets
    // messages of its own. The parent handles it while it waits, as on
    // Windows, and the window goes; else both would wait until the
    // time-out.
    let child = {
        let kernel32 = ["ExitProcess"];
        let user32 = ["FindWindowA", "SendMessageA", "SetTimer", "GetMessageA"];
        let data = child_data(&[(0, "Waiting")]);
        win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
            push_args(a, &[0, l.at(0) as i32])?;
            a.call(f("FindWindowA"))?;
            push_args(a, &[WM_CLOSE, 0, 0])?;
            a.push(eax)?;
            a.call(f("SendMessageA"))?;
            push_args(a, &[0, 0, 100, 0])?;
            a.call(f("SetTimer"))?;
            push_args(a, &[l.at(0x90) as i32, 0, 0, 0])?;
            a.call(f("GetMessageA"))?;
            a.push(0)?;
            a.call(f("ExitProcess"))?;
            a.int3()
        })
    };
    let kernel32 = [
        "CreateProcessA",
        "WaitForSingleObject",
        "GetTickCount",
        "ExitProcess",
    ];
    let user32 = ["WaitForInputIdle", "CreateWindowExA", "IsWindow"];
    // The time the wait started at 0xA0.
    let data = child_data(&[(0, "S.EXE"), (0x10, "Static"), (0x20, "Waiting")]);
    let parent = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let (class, title) = (l.at(0x10) as i32, l.at(0x20) as i32);
        push_args(a, &[0, class, title, WS_POPUP, 0, 0, 10, 10, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        a.xor(ebx, ebx)?;
        create_child(a, l, f, 0)?;
        a.call(f("GetTickCount"))?;
        a.mov(dword_ptr(l.at(0xA0)), eax)?;
        idle(a, l, f, 10000)?;
        a.test(eax, eax)?;
        bit_if(a, eq, 0)?;
        a.call(f("GetTickCount"))?;
        a.sub(eax, dword_ptr(l.at(0xA0)))?;
        a.cmp(eax, 5000)?;
        bit_if(a, |a, r| a.setb(r), 1)?;
        a.push(esi)?;
        a.call(f("IsWindow"))?;
        a.test(eax, eax)?;
        bit_if(a, eq, 2)?;
        a.push(INFINITE)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("WaitForSingleObject"))?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family(
        "wait_for_input_idle_sent",
        &[("T.EXE", parent), ("S.EXE", child)],
    );
    assert_eq!(code, 0x7, "the checks that failed: {:03b}", !code & 0x7);
}

/// GetWindowTextA of another thread's window waits for that thread's
/// reply and then runs again, and the text stays in the buffer. ACM 1918
/// counts its windows by title this way when it starts.
#[test]
fn get_window_text_of_another_threads_window_keeps_the_text() {
    let kernel32 = ["CreateThread", "Sleep", "ExitProcess"];
    let user32 = [
        "CreateWindowExA",
        "GetMessageA",
        "DispatchMessageA",
        "GetWindowTextA",
    ];
    // The window's handle at 0x20, the thread's id at 0x24, the text
    // read at 0x50 and a MSG at 0x80.
    let data = child_data(&[(0, "Title"), (0x10, "Static")]);
    let program = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let (hwnd, text) = (l.at(0x20), l.at(0x50));
        let mut over = a.create_label();
        let mut pump = a.create_label();
        let mut look = a.create_label();
        a.xor(ebx, ebx)?;
        push_args(a, &[0, 0, l.at(0x24) as i32])?;
        a.call(over)?;
        // The thread: its window, and its messages.
        let class = l.at(0x10) as i32;
        let title = l.at(0) as i32;
        push_args(a, &[0, class, title, WS_POPUP, 0, 0, 10, 10, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        a.mov(dword_ptr(hwnd), eax)?;
        a.set_label(&mut pump)?;
        push_args(a, &[l.at(0x80) as i32, 0, 0, 0])?;
        a.call(f("GetMessageA"))?;
        a.push(l.at(0x80) as i32)?;
        a.call(f("DispatchMessageA"))?;
        a.jmp(pump)?;
        a.set_label(&mut over)?;
        push_args(a, &[0, 0])?;
        a.call(f("CreateThread"))?;
        a.set_label(&mut look)?;
        a.push(1)?;
        a.call(f("Sleep"))?;
        a.cmp(dword_ptr(hwnd), 0)?;
        a.je(look)?;
        a.push(32)?;
        a.push(text as i32)?;
        a.push(dword_ptr(hwnd))?;
        a.call(f("GetWindowTextA"))?;
        a.cmp(eax, 5)?;
        bit_if(a, eq, 0)?;
        a.cmp(byte_ptr(text), b'T' as i32)?;
        bit_if(a, eq, 1)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family("get_window_text_other_thread", &[("T.EXE", program)]);
    assert_eq!(code, 3, "the checks that failed: {:02b}", !code & 3);
}

/// A RIFF chunk, padded to an even size.
fn avi_chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    out.resize(out.len().next_multiple_of(2), 0);
    out
}

/// A RIFF list of `parts`.
fn avi_list(id: &[u8; 4], kind: &[u8; 4], parts: &[Vec<u8>]) -> Vec<u8> {
    let mut data = kind.to_vec();
    for p in parts {
        data.extend_from_slice(p);
    }
    avi_chunk(id, &data)
}

/// An AVI file of two frames, 2 by 1 pixels of 24 bits, uncompressed.
fn small_avi() -> Vec<u8> {
    use {avi_chunk as chunk, avi_list as list};
    let le = |values: &[u32]| -> Vec<u8> { values.iter().flat_map(|v| v.to_le_bytes()).collect() };
    // Period, rates, flags, frames, initial, streams, buffer, size.
    let avih = le(&[100_000, 0, 0, 0, 2, 0, 1, 8, 2, 1, 0, 0, 0, 0]);
    // Type, handler, flags, priority, initial, scale, rate, start,
    // length, buffer, quality, sample size, rectangle.
    let mut strh = b"vidsDIB ".to_vec();
    strh.extend(le(&[0, 0, 0, 1, 10, 0, 2, 8, 0, 0, 0, 0]));
    let mut strf = le(&[40, 2, 1]);
    strf.extend_from_slice(&1u16.to_le_bytes());
    strf.extend_from_slice(&24u16.to_le_bytes());
    strf.extend(le(&[0, 8, 0, 0, 0, 0]));
    let strl = list(b"LIST", b"strl", &[chunk(b"strh", &strh), chunk(b"strf", &strf)]);
    let hdrl = list(b"LIST", b"hdrl", &[chunk(b"avih", &avih), strl]);
    let frames = [
        chunk(b"00db", &[1, 2, 3, 4, 5, 6, 0, 0]),
        chunk(b"00db", &[9, 8, 7, 6, 5, 4, 0, 0]),
    ];
    let movi = list(b"LIST", b"movi", &frames);
    list(b"RIFF", b"AVI ", &[hdrl, movi])
}

/// AVIStreamGetFrame gives a frame's DIB, its header first, by its
/// position: forward, back again, and nothing past the end.
#[test]
fn get_frame_gives_a_streams_frames_as_dibs() {
    let kernel32: &[&str] = &["ExitProcess"];
    let avifil32: &[&str] = &[
        "AVIFileInit",
        "AVIFileOpenA",
        "AVIFileGetStream",
        "AVIStreamGetFrameOpen",
        "AVIStreamGetFrame",
        "AVIStreamGetFrameClose",
        "AVIStreamRelease",
        "AVIFileRelease",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", kernel32), ("AVIFIL32.DLL", avifil32)];
    let mut data = vec![0; 0x100];
    data[..7].copy_from_slice(b"T.AVI\0\0");
    let program = program_with(Builder::exe(BASE), false, imports, &data, |a, l| {
        let f = |name: &str| {
            let index = avifil32.iter().position(|n| *n == name).unwrap();
            l.import(kernel32.len() + index)
        };
        let (file, stream) = (l.at(0x20), l.at(0x24));
        let frame = |a: &mut CodeAssembler, position: i32| {
            a.push(position)?;
            a.push(esi)?;
            a.call(f("AVIStreamGetFrame"))
        };
        a.xor(ebx, ebx)?;
        a.call(f("AVIFileInit"))?;
        push_args(a, &[file as i32, l.at(0) as i32, 0x20, 0])?;
        a.call(f("AVIFileOpenA"))?;
        a.push(0)?;
        a.push(0x7364_6976)?;
        a.push(stream as i32)?;
        a.push(dword_ptr(file))?;
        a.call(f("AVIFileGetStream"))?;
        a.push(0)?;
        a.push(dword_ptr(stream))?;
        a.call(f("AVIStreamGetFrameOpen"))?;
        a.mov(esi, eax)?;
        frame(a, 1)?;
        a.mov(edi, eax)?;
        a.cmp(byte_ptr(edi + 40), 9)?;
        bit_if_equal(a, 0)?;
        a.cmp(word_ptr(edi + 14), 24)?;
        bit_if_equal(a, 1)?;
        frame(a, 0)?;
        a.cmp(byte_ptr(eax + 40), 1)?;
        bit_if_equal(a, 2)?;
        frame(a, 2)?;
        a.test(eax, eax)?;
        bit_if_equal(a, 3)?;
        a.push(esi)?;
        a.call(f("AVIStreamGetFrameClose"))?;
        a.push(dword_ptr(stream))?;
        a.call(f("AVIStreamRelease"))?;
        a.push(dword_ptr(file))?;
        a.call(f("AVIFileRelease"))?;
        a.test(eax, eax)?;
        bit_if_equal(a, 4)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let code = run_family(
        "get_frame",
        &[("T.EXE", program), ("T.AVI", small_avi())],
    );
    assert_eq!(code, 0x1F, "the checks that failed: {:05b}", !code & 0x1F);
}

/// AVIStreamOpenFromFileA opens a file's stream in one call: the stream
/// reads as AVIFileGetStream's does, and its release closes the file,
/// whose only reference it holds. A file that isn't there gives
/// AVIERR_FILEOPEN and no stream; a type the file has no stream of gives
/// AVIERR_NODATA, no stream, and closes the file. Once both are done, a
/// handle that writes the file and shares nothing opens, so no handle of
/// it is left open. Outlaw Racers opens its films this way.
#[test]
fn avi_stream_open_from_file_gives_a_files_stream() {
    let kernel32: &[&str] = &["ExitProcess", "CreateFileA"];
    let avifil32: &[&str] = &[
        "AVIFileInit",
        "AVIStreamOpenFromFileA",
        "AVIStreamLength",
        "AVIStreamRelease",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", kernel32), ("AVIFIL32.DLL", avifil32)];
    let mut data = vec![0; 0x100];
    data[..6].copy_from_slice(b"T.AVI\0");
    data[0x10..0x16].copy_from_slice(b"N.AVI\0");
    data[0x28..0x30].copy_from_slice(&u64::MAX.to_le_bytes());
    let program = program_with(Builder::exe(BASE), false, imports, &data, |a, l| {
        let f = |name: &str| {
            let index = avifil32.iter().position(|n| *n == name).unwrap();
            l.import(kernel32.len() + index)
        };
        let (stream, missing, no_audio) = (l.at(0x20), l.at(0x28), l.at(0x2C));
        const VIDS: i32 = 0x7364_6976;
        const AUDS: i32 = 0x7364_7561;
        const GENERIC_WRITE: i32 = 0x4000_0000;
        const OPEN_EXISTING: i32 = 3;
        a.xor(ebx, ebx)?;
        a.call(f("AVIFileInit"))?;
        push_args(a, &[stream as i32, l.at(0) as i32, VIDS, 0, 0x20, 0])?;
        a.call(f("AVIStreamOpenFromFileA"))?;
        a.test(eax, eax)?;
        bit_if_equal(a, 0)?;
        a.push(dword_ptr(stream))?;
        a.call(f("AVIStreamLength"))?;
        a.cmp(eax, 2)?;
        bit_if_equal(a, 1)?;
        a.push(dword_ptr(stream))?;
        a.call(f("AVIStreamRelease"))?;
        a.test(eax, eax)?;
        bit_if_equal(a, 2)?;
        push_args(a, &[missing as i32, l.at(0x10) as i32, 0, 0, 0x20, 0])?;
        a.call(f("AVIStreamOpenFromFileA"))?;
        a.cmp(eax, 0x8004_406F_u32 as i32)?;
        bit_if_equal(a, 3)?;
        a.cmp(dword_ptr(missing), 0)?;
        bit_if_equal(a, 4)?;
        push_args(a, &[no_audio as i32, l.at(0) as i32, AUDS, 0, 0x20, 0])?;
        a.call(f("AVIStreamOpenFromFileA"))?;
        a.cmp(eax, 0x8004_4073_u32 as i32)?;
        bit_if_equal(a, 5)?;
        a.cmp(dword_ptr(no_audio), 0)?;
        bit_if_equal(a, 6)?;
        let write = [l.at(0) as i32, GENERIC_WRITE, 0, 0, OPEN_EXISTING, 0x80, 0];
        push_args(a, &write)?;
        a.call(l.import(1))?;
        a.cmp(eax, -1)?;
        bit_if(a, ne, 7)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let code = run_family(
        "stream_open_from_file",
        &[("T.EXE", program), ("T.AVI", small_avi())],
    );
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

/// "vids" and "auds", as AVIStreamOpenFromFile takes a stream's type.
const VIDS: u32 = 0x7364_6976;
const AUDS: u32 = 0x7364_7561;
/// AVIERR_NODATA, AVIERR_BUFFERTOOSMALL and AVISTREAMREAD_CONVENIENT.
const AVIERR_NODATA: i32 = 0x8004_4073_u32 as i32;
const AVIERR_BUFFERTOOSMALL: i32 = 0x8004_4074_u32 as i32;
const CONVENIENT: i32 = -1;

/// An AVI file of one stream of type `kind`. `header` has its dwStart,
/// dwSampleSize and dwLength. Its format is 16-bit PCM at 22050 Hz with
/// blocks of `align` bytes, and `sizes` are its chunks'. Each byte of the
/// data is its offset in it.
fn one_stream_avi(kind: u32, header: [u32; 3], align: u32, sizes: &[usize]) -> Vec<u8> {
    let le = |values: &[u32]| -> Vec<u8> { values.iter().flat_map(|v| v.to_le_bytes()).collect() };
    let [start, size, length] = header;
    let largest = sizes.iter().copied().max().unwrap_or(0) as u32;
    let count = sizes.len() as u32;
    let avih = le(&[66_667, 0, 0, 0, count, 0, 1, largest, 0, 0, 0, 0, 0, 0]);
    // The fields are in `small_avi`'s order: 15 samples a second.
    let strh = le(&[
        kind, 0, 0, 0, 0, 1, 15, start, length, largest, 0, size, 0, 0,
    ]);
    // PCM and its channels, the rate, the bytes a second, and the block
    // align with 16 bits.
    let strf = le(&[
        1 | ((align / 2) << 16),
        22_050,
        22_050 * align,
        align | (16 << 16),
    ]);
    let streams = [avi_chunk(b"strh", &strh), avi_chunk(b"strf", &strf)];
    let strl = avi_list(b"LIST", b"strl", &streams);
    let hdrl = avi_list(b"LIST", b"hdrl", &[avi_chunk(b"avih", &avih), strl]);
    let mut at = 0;
    let mut chunks = Vec::new();
    for &size in sizes {
        let data: Vec<u8> = (at..at + size).map(|offset| offset as u8).collect();
        chunks.push(avi_chunk(b"00wb", &data));
        at += size;
    }
    let movi = avi_list(b"LIST", b"movi", &chunks);
    avi_list(b"RIFF", b"AVI ", &[hdrl, movi])
}

/// Read from the stream of type `kind` in `avi` (`one_stream_avi`). Each
/// of `reads`, 7 at most, has AVIStreamRead's start, samples and buffer
/// size (0 for no buffer), and what it has to give: the result, the bytes
/// and the samples, and the offset of its data. What was read has to
/// start with the two bytes there and end with the right byte. Those
/// between them aren't checked. If no bytes were read, the buffer's first
/// two have to stay as they were. Panics with the reads that gave
/// anything else.
fn check_avi_reads(test: &str, kind: u32, avi: Vec<u8>, reads: &[[i32; 7]]) {
    assert!(reads.len() <= 7);
    let kernel32: &[&str] = &["ExitProcess"];
    let avifil32: &[&str] = &["AVIFileInit", "AVIStreamOpenFromFileA", "AVIStreamRead"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", kernel32), ("AVIFIL32.DLL", avifil32)];
    let mut data = vec![0; 0x100];
    data[..6].copy_from_slice(b"T.AVI\0");
    let program = program_with(Builder::exe(BASE), false, imports, &data, |a, l| {
        let f = |name: &str| {
            let index = avifil32.iter().position(|n| *n == name).unwrap();
            l.import(kernel32.len() + index)
        };
        let (stream, bytes_at, samples_at) = (l.at(0x20), l.at(0x24), l.at(0x28));
        let buffer = l.at(0x40);
        a.xor(ebx, ebx)?;
        a.call(f("AVIFileInit"))?;
        push_args(a, &[stream as i32, l.at(0) as i32, kind as i32, 0, 0x20, 0])?;
        a.call(f("AVIStreamOpenFromFileA"))?;
        a.test(eax, eax)?;
        bit_if_equal(a, 0)?;
        for (i, &[start, samples, size, result, bytes, read, offset]) in reads.iter().enumerate() {
            let to = if size == 0 { 0 } else { buffer as i32 };
            let word = if size == 0 || bytes == 0 {
                0xFFFF
            } else {
                ((offset + 1) << 8) | offset
            };
            let last = (size != 0 && bytes != 0).then(|| buffer + (bytes - 1) as u64);
            a.mov(dword_ptr(buffer), -1)?;
            if let Some(last) = last {
                // Not what an earlier read left there.
                a.mov(byte_ptr(last), -1)?;
            }
            let outs = [bytes_at as i32, samples_at as i32];
            push_args(a, &[start, samples, to, size, outs[0], outs[1]])?;
            a.push(dword_ptr(stream))?;
            a.call(f("AVIStreamRead"))?;
            // EAX becomes 0 if each value is the one it has to be.
            a.xor(eax, result)?;
            for (at, value) in [(bytes_at, bytes), (samples_at, read)] {
                a.mov(ecx, dword_ptr(at))?;
                a.xor(ecx, value)?;
                a.or(eax, ecx)?;
            }
            a.movzx(ecx, word_ptr(buffer))?;
            a.xor(ecx, word)?;
            a.or(eax, ecx)?;
            if let Some(last) = last {
                a.movzx(ecx, byte_ptr(last))?;
                a.xor(ecx, offset + bytes - 1)?;
                a.or(eax, ecx)?;
            }
            bit_if_equal(a, 1 + i as u32)?;
        }
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let code = run_family(test, &[("T.EXE", program), ("T.AVI", avi)]);
    assert_ne!(code & 1, 0, "{test}: the stream didn't open");
    let wrong = (0..reads.len()).filter(|i| code & (2 << i) == 0);
    let wrong: Vec<_> = wrong.map(|i| reads[i]).collect();
    assert!(wrong.is_empty(), "{test}: these reads failed: {wrong:?}");
}

/// AVIStreamRead reads blocks of a stream whose dwLength counts chunks
/// past that length, as Windows 11's AVIFIL32 does in files of that kind.
/// Windows 98's does too in `fixtures/probe-avi-read-win98`, in two
/// streams with an MP3 tag and a block align of 1 or 1152. That probe
/// doesn't read at the end of the data. Block 0 is before the length's
/// end, 8 at it and 20 past it. The others are across the length's end
/// and at the end of the chunks.
#[test]
fn avi_stream_read_goes_past_a_length_in_chunks() {
    let avi = one_stream_avi(AUDS, [0, 0, 8], 2, &[16; 8]);
    let reads = [
        [0, 1, 16, 0, 2, 1, 0],
        [8, 1, 16, 0, 2, 1, 16],
        [20, 1, 16, 0, 2, 1, 40],
        [7, 4, 16, 0, 8, 4, 14],
        [63, 1, 16, 0, 2, 1, 126],
    ];
    check_avi_reads("stream_read_length", AUDS, avi, &reads);
}

/// Chunks of 14 bytes have 3 blocks of 4, and 2 bytes left over. A read
/// starts at a block of its chunk and runs on through the bytes left
/// over, and part of a block at the end isn't counted. CONVENIENT is the
/// rest of the chunk's blocks. Windows 11's AVIFIL32 has these starts,
/// ends and counts for each dwSampleSize and dwLength tried there. Its
/// error past the end is another one. The Windows 98 probe's one stream
/// with bytes left over (a block align of 1152, a dwSampleSize of 0 and a
/// dwLength of 4) starts and runs on in the same way. It has no reads at
/// the end and none with CONVENIENT.
#[test]
fn avi_stream_read_starts_at_the_blocks_of_each_chunk() {
    for (size, samples) in [(0, 28), (4, 28), (1, 112)] {
        for length in [2, 8, samples] {
            let avi = one_stream_avi(AUDS, [0, size, length], 4, &[14; 8]);
            let reads = [
                [3, 1, 16, 0, 4, 1, 14],
                [0, 1000, 128, 0, 112, 28, 0],
                [3, 1000, 128, 0, 98, 24, 14],
                [1, CONVENIENT, 128, 0, 8, 2, 4],
                [3, CONVENIENT, 9, 0, 8, 2, 14],
                [23, 1, 16, 0, 4, 1, 106],
                [24, 1, 16, AVIERR_NODATA, 0, 0, 0],
            ];
            let test = format!("stream_read_blocks_{size}_{length}");
            check_avi_reads(&test, AUDS, avi, &reads);
        }
    }
}

/// A buffer takes whole blocks: one of 2 blocks and a byte takes 2, and
/// one smaller than a block none. With no buffer, the answer is what was
/// asked for, also near the end, and CONVENIENT's is the rest of the
/// chunk's blocks. As on Windows 11, except for the error past the end.
/// The Windows 98 probe has none of these reads: its buffer has room for
/// each whole read.
#[test]
fn avi_stream_read_gives_the_blocks_that_fit() {
    let avi = one_stream_avi(AUDS, [0, 0, 8], 4, &[14; 8]);
    let reads = [
        [0, 3, 9, 0, 8, 2, 0],
        [0, 1, 3, 0, 0, 0, 0],
        [4, CONVENIENT, 3, 0, 0, 0, 0],
        [23, 3, 0, 0, 12, 3, 0],
        [4, CONVENIENT, 0, 0, 8, 2, 0],
        [24, 3, 0, AVIERR_NODATA, 0, 0, 0],
    ];
    check_avi_reads("stream_read_buffers", AUDS, avi, &reads);
}

/// A last chunk smaller than a block is one sample, given whole or not at
/// all to a read that starts there. A read that runs on into it and takes
/// its last byte counts its part of a block too, and the next sample is
/// past the end. This rule is our own: Windows 11's AVIFIL32 never gives
/// that chunk, and the Windows 98 probe has no such chunk.
#[test]
fn avi_stream_read_gives_a_short_last_chunk() {
    let avi = one_stream_avi(AUDS, [0, 0, 4], 4, &[12, 12, 12, 3]);
    let reads = [
        [0, 1000, 128, 0, 39, 10, 0],
        [8, 2, 8, 0, 7, 2, 32],
        [6, CONVENIENT, 16, 0, 12, 3, 24],
        [9, CONVENIENT, 3, 0, 3, 1, 36],
        [9, 1, 2, AVIERR_BUFFERTOOSMALL, 0, 0, 0],
        [9, 5, 0, 0, 3, 1, 0],
        [10, 1, 16, AVIERR_NODATA, 0, 0, 0],
    ];
    check_avi_reads("stream_read_short_last", AUDS, avi, &reads);
}

/// A stream is read by its header if a chunk before the last one is
/// smaller than a block, if a chunk is empty, or if its only chunk is
/// smaller than a block: a chunk is a sample if dwSampleSize is 0, and
/// reads end at dwLength. Windows 11's AVIFIL32 gave no data where every
/// chunk was smaller than a block. In the two mixes of sizes tried there,
/// one for each block align, it gave none at the first sample after a
/// small chunk. Empty chunks weren't tried. The Windows 98 probe has no
/// empty chunks and none smaller than a block.
#[test]
fn avi_stream_read_keeps_to_the_header_with_small_chunks() {
    let small = one_stream_avi(AUDS, [0, 0, 6], 4, &[3; 6]);
    let reads = [
        [0, 1, 16, 0, 3, 1, 0],
        [5, CONVENIENT, 16, 0, 3, 1, 15],
        [5, 1, 2, AVIERR_BUFFERTOOSMALL, 0, 0, 0],
        [5, 1, 0, 0, 3, 1, 0],
        [6, 1, 16, 0, 0, 0, 0],
        [7, 1, 16, AVIERR_NODATA, 0, 0, 0],
    ];
    check_avi_reads("stream_read_small", AUDS, small, &reads);
    // Samples of 4 bytes, straight on across the chunks, 3 in dwLength.
    let sized = one_stream_avi(AUDS, [0, 4, 3], 4, &[3; 6]);
    let reads = [
        [1, 1, 16, 0, 4, 1, 4],
        [2, 4, 16, 0, 4, 1, 8],
        [0, 2, 7, AVIERR_BUFFERTOOSMALL, 7, 1, 0],
        [3, 1, 16, 0, 0, 0, 0],
        [4, 1, 16, AVIERR_NODATA, 0, 0, 0],
    ];
    check_avi_reads("stream_read_small_sized", AUDS, sized, &reads);
    let mixed = one_stream_avi(AUDS, [0, 0, 6], 4, &[3, 4, 14, 6, 2, 12]);
    let reads = [
        [0, 1, 16, 0, 3, 1, 0],
        [2, 1, 16, 0, 14, 1, 7],
        [5, 1, 16, 0, 12, 1, 29],
    ];
    check_avi_reads("stream_read_mixed", AUDS, mixed, &reads);
    let one = one_stream_avi(AUDS, [0, 0, 1], 4, &[3]);
    let reads = [[0, 1, 16, 0, 3, 1, 0]];
    check_avi_reads("stream_read_one_small", AUDS, one, &reads);
    let empty = one_stream_avi(AUDS, [0, 0, 3], 4, &[12, 0, 12]);
    let reads = [[2, 1, 16, 0, 12, 1, 12]];
    check_avi_reads("stream_read_empty", AUDS, empty, &reads);
}

/// A video stream with samples of fixed size ends at its dwLength.
#[test]
fn avi_stream_read_of_video_ends_at_the_length() {
    let avi = one_stream_avi(VIDS, [0, 2, 2], 2, &[16; 2]);
    let reads = [
        [1, 4, 16, 0, 2, 1, 2],
        [3, 1, 16, AVIERR_NODATA, 0, 0, 0],
    ];
    check_avi_reads("stream_read_video", VIDS, avi, &reads);
}

/// Reads count from dwStart, and those far outside the stream give no
/// data. A position is a LONG, and AVIStreamStart gives dwStart as one,
/// so a bad file's can be negative: the reads count from there too. No
/// result shows what Windows does there.
#[test]
fn avi_stream_read_counts_from_the_streams_start() {
    let avi = one_stream_avi(AUDS, [3, 0, 8], 2, &[16; 8]);
    let reads = [
        [2, 1, 16, AVIERR_NODATA, 0, 0, 0],
        [3, 1, 16, 0, 2, 1, 0],
        [23, 1, 16, 0, 2, 1, 40],
    ];
    check_avi_reads("stream_read_start", AUDS, avi, &reads);
    let first = -16i32 as u32;
    let avi = one_stream_avi(AUDS, [first, 0, 8], 2, &[16; 8]);
    let reads = [
        [-16, 1, 16, 0, 2, 1, 0],
        [0, 1, 16, 0, 2, 1, 32],
        [-17, 1, 16, AVIERR_NODATA, 0, 0, 0],
        [i32::MAX, 1, 16, AVIERR_NODATA, 0, 0, 0],
        [i32::MIN, 1, 16, AVIERR_NODATA, 0, 0, 0],
    ];
    check_avi_reads("stream_read_bad_start", AUDS, avi, &reads);
    // Read by its header: 0 is sample 16, past the length of 6.
    let avi = one_stream_avi(AUDS, [first, 0, 6], 4, &[3; 6]);
    let reads = [[-16, 1, 16, 0, 3, 1, 0], [0, 1, 16, 0, 0, 0, 0]];
    check_avi_reads("stream_read_bad_start_small", AUDS, avi, &reads);
}

/// AVIStreamInfo's dwSampleSize is the block align in a stream read by
/// blocks, whatever its header has, and its dwLength is the header's, as
/// on Windows 11. Windows 98's AVIFIL32 gives the same in its probe's
/// five streams, and none of them has a block align of 4. A stream with
/// small chunks keeps its header's dwSampleSize, as it's read by that.
/// Windows 11 gives the block align there too. The Windows 98 probe has
/// no such stream.
#[test]
fn avi_stream_info_gives_the_sample_size_of_the_reads() {
    let kernel32: &[&str] = &["ExitProcess"];
    let avifil32: &[&str] = &["AVIFileInit", "AVIStreamOpenFromFileA", "AVIStreamInfoA"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", kernel32), ("AVIFIL32.DLL", avifil32)];
    let mut data = vec![0; 0x100];
    data[..6].copy_from_slice(b"T.AVI\0");
    for (size, chunk, sample) in [(0, 14, 4), (4, 14, 4), (1, 14, 4), (0, 3, 0), (1, 3, 1)] {
        let program = program_with(Builder::exe(BASE), false, imports, &data, |a, l| {
            let f = |name: &str| {
                let index = avifil32.iter().position(|n| *n == name).unwrap();
                l.import(kernel32.len() + index)
            };
            let (stream, info) = (l.at(0x20), l.at(0x40));
            a.xor(ebx, ebx)?;
            a.call(f("AVIFileInit"))?;
            push_args(a, &[stream as i32, l.at(0) as i32, AUDS as i32, 0, 0x20, 0])?;
            a.call(f("AVIStreamOpenFromFileA"))?;
            // An AVISTREAMINFOA has 140 bytes.
            push_args(a, &[info as i32, 140])?;
            a.push(dword_ptr(stream))?;
            a.call(f("AVIStreamInfoA"))?;
            a.test(eax, eax)?;
            bit_if_equal(a, 0)?;
            // dwLength and dwSampleSize.
            a.cmp(dword_ptr(info + 32), 8)?;
            bit_if_equal(a, 1)?;
            a.cmp(dword_ptr(info + 48), sample)?;
            bit_if_equal(a, 2)?;
            a.push(ebx)?;
            a.call(l.import(0))?;
            a.int3()
        });
        let avi = one_stream_avi(AUDS, [0, size, 8], 4, &[chunk; 8]);
        let test = format!("stream_info_{size}_{chunk}");
        let code = run_family(&test, &[("T.EXE", program), ("T.AVI", avi)]);
        assert_eq!(code, 7, "{test}: the checks that failed: {:03b}", !code & 7);
    }
}

/// A BITMAPINFOHEADER of `bits` bits a pixel, its image size unset.
fn bitmap_info(width: u32, height: u32, bits: u16, compression: &[u8; 4]) -> Vec<u8> {
    let mut info = [40, width, height].map(u32::to_le_bytes).concat();
    info.extend_from_slice(&1u16.to_le_bytes());
    info.extend_from_slice(&bits.to_le_bytes());
    info.extend_from_slice(compression);
    info.resize(40, 0);
    info
}

/// DrawDibDraw reads a compressed frame's bytes only as far as the
/// program has memory there: a frame's biSizeImage may be 0, or say more
/// than its buffer holds. Here the buffer is the last 16 bytes of a page
/// with none after it.
#[test]
fn draw_dib_reads_no_further_than_a_frames_memory() {
    let kernel32: &[&str] = &["ExitProcess", "VirtualAlloc"];
    let msvfw32: &[&str] = &["DrawDibOpen", "DrawDibDraw", "DrawDibClose"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", kernel32), ("MSVFW32.DLL", msvfw32)];
    let data = bitmap_info(64, 64, 24, b"IV32");
    let program = program_with(Builder::exe(BASE), false, imports, &data, |a, l| {
        let f = |name: &str| {
            let index = msvfw32.iter().position(|n| *n == name).unwrap();
            l.import(kernel32.len() + index)
        };
        a.xor(ebx, ebx)?;
        push_args(a, &[0, 0x1000, 0x3000, 4])?;
        a.call(l.import(1))?;
        a.lea(edi, dword_ptr(eax + 0xFF0))?;
        a.call(f("DrawDibOpen"))?;
        a.mov(esi, eax)?;
        const DDF_DONTDRAW: i32 = 0x10;
        for arg in [DDF_DONTDRAW, -1, -1, 0, 0] {
            a.push(arg)?;
        }
        a.push(edi)?;
        a.push(l.at(0) as i32)?;
        push_args(a, &[0, 0, -1, -1])?;
        a.push(0)?;
        a.push(esi)?;
        a.call(f("DrawDibDraw"))?;
        a.cmp(eax, 1)?;
        bit_if_equal(a, 0)?;
        a.push(esi)?;
        a.call(f("DrawDibClose"))?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let code = run_family("draw_dib_memory", &[("T.EXE", program)]);
    assert_eq!(code, 1);
}

/// DrawDibDraw without bits takes the DIB as a packed one, which is what
/// AVIStreamGetFrame gives.
#[test]
fn draw_dib_draws_what_get_frame_gives_with_no_bits() {
    let kernel32: &[&str] = &["ExitProcess"];
    let avifil32: &[&str] = &[
        "AVIFileOpenA",
        "AVIFileGetStream",
        "AVIStreamGetFrameOpen",
        "AVIStreamGetFrame",
    ];
    let msvfw32: &[&str] = &["DrawDibOpen", "DrawDibDraw"];
    let gdi32: &[&str] = &["CreateCompatibleDC", "CreateDIBSection", "SelectObject"];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", kernel32),
        ("AVIFIL32.DLL", avifil32),
        ("MSVFW32.DLL", msvfw32),
        ("GDI32.DLL", gdi32),
    ];
    let names: Vec<&str> = imports.iter().flat_map(|(_, n)| n.iter().copied()).collect();
    let mut data = bitmap_info(2, 1, 24, &[0; 4]);
    data.resize(0x100, 0);
    data[0x40..0x46].copy_from_slice(b"T.AVI\0");
    let program = program_with(Builder::exe(BASE), false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let (file, stream, pixels) = (l.at(0x50), l.at(0x54), l.at(0x58));
        a.xor(ebx, ebx)?;
        push_args(a, &[file as i32, l.at(0x40) as i32, 0x20, 0])?;
        a.call(f("AVIFileOpenA"))?;
        a.push(0)?;
        a.push(0)?;
        a.push(stream as i32)?;
        a.push(dword_ptr(file))?;
        a.call(f("AVIFileGetStream"))?;
        a.push(0)?;
        a.push(dword_ptr(stream))?;
        a.call(f("AVIStreamGetFrameOpen"))?;
        a.push(1)?;
        a.push(eax)?;
        a.call(f("AVIStreamGetFrame"))?;
        a.mov(edi, eax)?;
        a.push(0)?;
        a.call(f("CreateCompatibleDC"))?;
        a.mov(esi, eax)?;
        push_args(a, &[l.at(0) as i32, 0, pixels as i32, 0, 0])?;
        a.push(esi)?;
        a.call(f("CreateDIBSection"))?;
        a.push(eax)?;
        a.push(esi)?;
        a.call(f("SelectObject"))?;
        a.call(f("DrawDibOpen"))?;
        for arg in [0, -1, -1, 0, 0, 0] {
            a.push(arg)?;
        }
        a.push(edi)?;
        push_args(a, &[0, 0, -1, -1])?;
        a.push(esi)?;
        a.push(eax)?;
        a.call(f("DrawDibDraw"))?;
        a.cmp(eax, 1)?;
        bit_if_equal(a, 0)?;
        a.mov(eax, dword_ptr(pixels))?;
        a.cmp(byte_ptr(eax), 9)?;
        bit_if_equal(a, 1)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let code = run_family(
        "draw_dib_packed",
        &[("T.EXE", program), ("T.AVI", small_avi())],
    );
    assert_eq!(code, 3, "the checks that failed: {:02b}", !code & 3);
}

const WS_VISIBLE: i32 = 0x1000_0000;
const PM_REMOVE: i32 = 1;

/// A GUI program that shows a popup of class Static titled `title`, at
/// (`x`, 0) and 50 pixels square, and then gets and dispatches messages
/// until it is ended.
fn shows_a_window(title: &str, x: i32) -> Vec<u8> {
    let user32 = ["CreateWindowExA", "GetMessageA", "DispatchMessageA"];
    // The title, the class at 0x10 and a MSG at 0x20.
    let data = child_data(&[(0, title), (0x10, "Static")]);
    win_program(pe::SUBSYSTEM_GUI, &[], &user32, &data, |a, l, f| {
        let (class, title) = (l.at(0x10) as i32, l.at(0) as i32);
        let style = WS_POPUP | WS_VISIBLE;
        push_args(a, &[0, class, title, style, x, 0, 50, 50, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        let mut next = a.create_label();
        a.set_label(&mut next)?;
        push_args(a, &[l.at(0x20) as i32, 0, 0, 0])?;
        a.call(f("GetMessageA"))?;
        a.push(l.at(0x20) as i32)?;
        a.call(f("DispatchMessageA"))?;
        a.jmp(next)
    })
}

/// Take and dispatch the running thread's messages, with the MSG at
/// `msg` of the data, until there are none.
fn pump(
    a: &mut CodeAssembler,
    l: &Layout,
    f: &dyn Fn(&str) -> AsmMemoryOperand,
    msg: u32,
) -> Result<(), IcedError> {
    let mut next = a.create_label();
    let mut done = a.create_label();
    a.set_label(&mut next)?;
    push_args(a, &[l.at(msg) as i32, 0, 0, 0, PM_REMOVE])?;
    a.call(f("PeekMessageA"))?;
    a.test(eax, eax)?;
    a.je(done)?;
    a.push(l.at(msg) as i32)?;
    a.call(f("DispatchMessageA"))?;
    a.jmp(next)?;
    a.set_label(&mut done)?;
    a.nop()
}

#[test]
fn a_program_started_from_the_foreground_comes_to_it_and_stays() {
    // T.EXE shows a window and starts C.EXE, whose window comes to the
    // foreground: on Windows 98 a program the foreground program starts
    // may take it. Once T.EXE has looked at its messages, its queue has
    // no active window. Its SetActiveWindow then makes its window its
    // queue's active one behind C.EXE's, not raised over it, and its
    // SetForegroundWindow fails. (MechCommander's setup hid DirectPlay's
    // license dialog behind its full-screen window this way,
    // kibertoad/rust-dos#352.)
    let kernel32 = ["CreateProcessA", "TerminateProcess", "ExitProcess"];
    let user32 = [
        "WaitForInputIdle",
        "CreateWindowExA",
        "PeekMessageA",
        "DispatchMessageA",
        "GetForegroundWindow",
        "GetActiveWindow",
        "SetActiveWindow",
        "SetForegroundWindow",
        "GetTopWindow",
    ];
    // A MSG at 0xC0.
    let data = child_data(&[(0, "C.EXE"), (0x10, "Static"), (0x20, "Parent")]);
    let parent = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let (class, title) = (l.at(0x10) as i32, l.at(0x20) as i32);
        let style = WS_POPUP | WS_VISIBLE;
        push_args(a, &[0, class, title, style, 100, 0, 50, 50, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        a.xor(ebx, ebx)?;
        a.call(f("GetForegroundWindow"))?;
        a.cmp(eax, esi)?;
        bit_if(a, eq, 0)?;
        create_child(a, l, f, 0)?;
        idle(a, l, f, 5000)?;
        pump(a, l, f, 0xC0)?;
        a.call(f("GetForegroundWindow"))?;
        a.mov(edi, eax)?;
        a.cmp(edi, esi)?;
        bit_if(a, ne, 1)?;
        a.call(f("GetActiveWindow"))?;
        a.test(eax, eax)?;
        bit_if(a, eq, 2)?;
        a.push(esi)?;
        a.call(f("SetActiveWindow"))?;
        a.call(f("GetActiveWindow"))?;
        a.cmp(eax, esi)?;
        bit_if(a, eq, 3)?;
        a.call(f("GetForegroundWindow"))?;
        a.cmp(eax, edi)?;
        bit_if(a, eq, 4)?;
        a.push(0)?;
        a.call(f("GetTopWindow"))?;
        a.cmp(eax, edi)?;
        bit_if(a, eq, 5)?;
        a.push(esi)?;
        a.call(f("SetForegroundWindow"))?;
        a.test(eax, eax)?;
        bit_if(a, eq, 6)?;
        a.call(f("GetForegroundWindow"))?;
        a.cmp(eax, edi)?;
        bit_if(a, eq, 7)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("TerminateProcess"))?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family(
        "foreground_from_parent",
        &[("T.EXE", parent), ("C.EXE", shows_a_window("Child", 0))],
    );
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

#[test]
fn a_program_started_by_the_one_that_took_the_last_input_comes_to_the_foreground() {
    // T.EXE shows a window and starts M.EXE, which comes to the
    // foreground and takes a key. M.EXE's window then goes, which gives
    // the foreground back to T.EXE's, and M.EXE starts G.EXE. On Windows
    // 98 a program started by the one that took the last input may take
    // the foreground: G.EXE's SetForegroundWindow brings its window in
    // front, and T.EXE, which waited for M.EXE without looking at its
    // messages, doesn't raise its own over it when it looks. (Demolition
    // Racer's setup covered DXSETUP's message box this way, and waited
    // for it for ever, #2150.)
    const VK_A: i32 = 0x41;
    const KEYEVENTF_KEYUP: i32 = 2;
    const WM_QUIT: i32 = 0x0012;
    let style = WS_POPUP | WS_VISIBLE;
    let kernel32 = ["CreateProcessA", "WaitForSingleObject", "ExitProcess"];
    let user32 = [
        "CreateWindowExA",
        "PeekMessageA",
        "DispatchMessageA",
        "GetForegroundWindow",
        "GetTopWindow",
        "FindWindowA",
        "PostMessageA",
    ];
    // A MSG at 0xC0.
    let texts = [(0, "M.EXE"), (0x10, "Static"), (0x20, "Setup"), (0x30, "Box")];
    let data = child_data(&texts);
    let setup = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let (class, title) = (l.at(0x10) as i32, l.at(0x20) as i32);
        push_args(a, &[0, class, title, style, 0, 0, 640, 480, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        a.xor(ebx, ebx)?;
        create_child(a, l, f, 0)?;
        // M.EXE ends once G.EXE waits for messages.
        a.push(INFINITE)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("WaitForSingleObject"))?;
        pump(a, l, f, 0xC0)?;
        a.call(f("GetForegroundWindow"))?;
        a.mov(edi, eax)?;
        a.test(edi, edi)?;
        bit_if(a, ne, 0)?;
        a.cmp(edi, esi)?;
        bit_if(a, ne, 1)?;
        a.push(0)?;
        a.call(f("GetTopWindow"))?;
        a.cmp(eax, edi)?;
        bit_if(a, eq, 2)?;
        push_args(a, &[class, l.at(0x30) as i32])?;
        a.call(f("FindWindowA"))?;
        a.mov(esi, eax)?;
        a.cmp(esi, edi)?;
        bit_if(a, eq, 3)?;
        push_args(a, &[WM_QUIT, 0, 0])?;
        a.push(esi)?;
        a.call(f("PostMessageA"))?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let kernel32 = ["CreateProcessA", "ExitProcess"];
    let user32 = [
        "WaitForInputIdle",
        "CreateWindowExA",
        "SetForegroundWindow",
        "PeekMessageA",
        "DispatchMessageA",
        "DestroyWindow",
        "keybd_event",
    ];
    let data = child_data(&[(0, "G.EXE"), (0x10, "Static"), (0x20, "Package")]);
    let package = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let (class, title) = (l.at(0x10) as i32, l.at(0x20) as i32);
        push_args(a, &[0, class, title, style, 100, 100, 200, 100, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        a.push(esi)?;
        a.call(f("SetForegroundWindow"))?;
        pump(a, l, f, 0xC0)?;
        // The user presses a key in its window.
        for flags in [0, KEYEVENTF_KEYUP] {
            push_args(a, &[VK_A, 0, flags, 0])?;
            a.call(f("keybd_event"))?;
        }
        pump(a, l, f, 0xC0)?;
        a.push(esi)?;
        a.call(f("DestroyWindow"))?;
        create_child(a, l, f, 0)?;
        idle(a, l, f, INFINITE)?;
        a.push(0)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "CreateWindowExA",
        "SetForegroundWindow",
        "GetMessageA",
        "DispatchMessageA",
    ];
    let data = child_data(&[(0x10, "Static"), (0x20, "Box")]);
    let message_box = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let (class, title) = (l.at(0x10) as i32, l.at(0x20) as i32);
        push_args(a, &[0, class, title, style, 200, 200, 100, 50, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        a.push(eax)?;
        a.call(f("SetForegroundWindow"))?;
        let mut next = a.create_label();
        let mut quit = a.create_label();
        a.set_label(&mut next)?;
        push_args(a, &[l.at(0xC0) as i32, 0, 0, 0])?;
        a.call(f("GetMessageA"))?;
        a.test(eax, eax)?;
        a.je(quit)?;
        a.push(l.at(0xC0) as i32)?;
        a.call(f("DispatchMessageA"))?;
        a.jmp(next)?;
        a.set_label(&mut quit)?;
        a.push(0)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family(
        "foreground_from_last_input",
        &[("T.EXE", setup), ("M.EXE", package), ("G.EXE", message_box)],
    );
    assert_eq!(code, 0xF, "the checks that failed: {:04b}", !code & 0xF);
}

/// SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOZORDER, SWP_NOMOVE, SWP_NOSIZE.
const SWP_HIDE_ONLY: i32 = 0x0097;
const SW_HIDE: i32 = 0;

#[test]
fn a_hidden_window_stays_active_until_it_goes_and_end_dialog_activates_the_owner() {
    // As Wine's test_SetActiveWindow and test_EndDialog check on
    // Windows: a popup hidden by SetWindowPos(SWP_HIDEWINDOW) stays the
    // active window, and its owner becomes active when it is destroyed.
    // EndDialog enables the owner, even one the program disabled itself,
    // and activates it; ShowWindow(SW_HIDE) of the last window leaves
    // none active. (Discworld Noir's setup, whose MFC dialog loop
    // disables the owner itself, had no active window after its Change
    // CD dialog, dividebysandwich/rust-dos#714.)
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "CreateWindowExA",
        "CreateDialogIndirectParamA",
        "SetWindowPos",
        "DestroyWindow",
        "EnableWindow",
        "IsWindowEnabled",
        "EndDialog",
        "ShowWindow",
        "GetActiveWindow",
    ];
    // The class at 0x10, and a DLGTEMPLATE at 0x100: a visible popup
    // with a caption, no controls, no menu, class or title.
    let mut data = child_data(&[(0x10, "Static")]);
    data.resize(0x120, 0);
    let style = WS_POPUP | WS_VISIBLE | 0x00C0_0000;
    data[0x100..0x104].copy_from_slice(&style.to_le_bytes());
    data[0x10E..0x110].copy_from_slice(&100u16.to_le_bytes());
    data[0x110..0x112].copy_from_slice(&50u16.to_le_bytes());
    let program = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let class = l.at(0x10) as i32;
        let style = WS_POPUP | WS_VISIBLE;
        a.xor(ebx, ebx)?;
        push_args(a, &[0, class, 0, style, 0, 0, 100, 100, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        a.call(f("GetActiveWindow"))?;
        a.cmp(eax, esi)?;
        bit_if(a, eq, 0)?;
        // A popup the first one owns, hidden and then destroyed.
        push_args(a, &[0, class, 0, style, 10, 10, 50, 50, 0, 0, 0, 0])?;
        a.mov(dword_ptr(esp + 32), esi)?;
        a.call(f("CreateWindowExA"))?;
        a.mov(edi, eax)?;
        push_args(a, &[0, 0, 0, 0, 0, 0, SWP_HIDE_ONLY])?;
        a.mov(dword_ptr(esp), edi)?;
        a.call(f("SetWindowPos"))?;
        a.call(f("GetActiveWindow"))?;
        a.cmp(eax, edi)?;
        bit_if(a, eq, 1)?;
        a.push(edi)?;
        a.call(f("DestroyWindow"))?;
        a.call(f("GetActiveWindow"))?;
        a.cmp(eax, esi)?;
        bit_if(a, eq, 2)?;
        // A dialog whose owner the program disabled, ended.
        a.push(0)?;
        a.push(esi)?;
        a.call(f("EnableWindow"))?;
        push_args(a, &[BASE as i32, l.at(0x100) as i32, 0, 0, 0])?;
        a.mov(dword_ptr(esp + 8), esi)?;
        a.call(f("CreateDialogIndirectParamA"))?;
        a.mov(edi, eax)?;
        a.test(edi, edi)?;
        bit_if(a, ne, 3)?;
        a.call(f("GetActiveWindow"))?;
        a.cmp(eax, edi)?;
        bit_if(a, eq, 4)?;
        a.push(0)?;
        a.push(edi)?;
        a.call(f("EndDialog"))?;
        a.push(esi)?;
        a.call(f("IsWindowEnabled"))?;
        a.test(eax, eax)?;
        bit_if(a, ne, 5)?;
        a.call(f("GetActiveWindow"))?;
        a.cmp(eax, esi)?;
        bit_if(a, eq, 6)?;
        // The last visible window hidden by ShowWindow: none is active.
        a.push(SW_HIDE)?;
        a.push(esi)?;
        a.call(f("ShowWindow"))?;
        a.call(f("GetActiveWindow"))?;
        a.test(eax, eax)?;
        bit_if(a, eq, 7)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family("hidden_stays_active", &[("T.EXE", program)]);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

#[test]
fn a_dialog_box_has_its_owner_enabled_by_end_dialog_only() {
    // As Wine's test_dialog_parent checks on Windows: EndDialog enables
    // the owner DialogBox disabled, and DialogBox doesn't enable it
    // again as it returns, so an owner the dialog procedure disabled
    // after EndDialog stays disabled. A WS_CHILD dialog whose owner is
    // a child window is made the child of the first ancestor that isn't
    // one, the window disabled and enabled.
    const WS_CHILD: i32 = 0x4000_0000;
    const WM_INITDIALOG: i32 = 0x0110;
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "CreateWindowExA",
        "DialogBoxIndirectParamA",
        "EndDialog",
        "EnableWindow",
        "IsWindowEnabled",
        "GetParent",
    ];
    // The class at 0x10; DLGTEMPLATEs at 0x100 (a popup) and 0x140 (a
    // child), no controls, menu, class or title; at 0x180 the owner the
    // procedure disables, at 0x184 whether it was enabled, at 0x188 the
    // dialog's parent.
    let mut data = child_data(&[(0x10, "Static")]);
    data.resize(0x190, 0);
    for (at, style) in [(0x100, WS_POPUP | 0x00C0_0000), (0x140, WS_CHILD)] {
        data[at..at + 4].copy_from_slice(&style.to_le_bytes());
        data[at + 0x0E..at + 0x10].copy_from_slice(&100u16.to_le_bytes());
        data[at + 0x10..at + 0x12].copy_from_slice(&50u16.to_le_bytes());
    }
    let program = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let (owner, was_enabled, parent) = (l.at(0x180), l.at(0x184), l.at(0x188));
        let mut start = a.create_label();
        let mut other = a.create_label();
        let mut done = a.create_label();
        a.call(start)?;
        // The dialog procedure: in WM_INITDIALOG, EndDialog with the
        // lParam as the result, then the owner's state, and the owner
        // disabled again.
        a.cmp(dword_ptr(esp + 8), WM_INITDIALOG)?;
        a.jne(other)?;
        a.push(dword_ptr(esp + 4))?;
        a.call(f("GetParent"))?;
        a.mov(dword_ptr(parent), eax)?;
        a.push(dword_ptr(esp + 16))?;
        a.push(dword_ptr(esp + 8))?;
        a.call(f("EndDialog"))?;
        a.mov(eax, dword_ptr(owner))?;
        a.test(eax, eax)?;
        a.jz(done)?;
        a.push(eax)?;
        a.call(f("IsWindowEnabled"))?;
        a.mov(dword_ptr(was_enabled), eax)?;
        a.push(0)?;
        a.push(dword_ptr(owner))?;
        a.call(f("EnableWindow"))?;
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(16)?;
        a.set_label(&mut other)?;
        a.xor(eax, eax)?;
        a.ret_1(16)?;
        a.set_label(&mut start)?;
        a.pop(edi)?;
        let class = l.at(0x10) as i32;
        a.xor(ebx, ebx)?;
        let popup = WS_POPUP | WS_VISIBLE;
        push_args(a, &[0, class, 0, popup, 0, 0, 100, 100, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        a.mov(dword_ptr(owner), esi)?;
        push_args(a, &[BASE as i32, l.at(0x100) as i32, 0, 0, 2])?;
        a.mov(dword_ptr(esp + 8), esi)?;
        a.mov(dword_ptr(esp + 12), edi)?;
        a.call(f("DialogBoxIndirectParamA"))?;
        a.cmp(eax, 2)?;
        bit_if(a, eq, 0)?;
        a.cmp(dword_ptr(was_enabled), 0)?;
        bit_if(a, ne, 1)?;
        a.push(esi)?;
        a.call(f("IsWindowEnabled"))?;
        a.test(eax, eax)?;
        bit_if(a, eq, 2)?;
        a.push(1)?;
        a.push(esi)?;
        a.call(f("EnableWindow"))?;
        // A child dialog with a child window of the first as its owner.
        a.mov(dword_ptr(owner), 0)?;
        let child = WS_CHILD | WS_VISIBLE;
        push_args(a, &[0, class, 0, child, 0, 0, 10, 10, 0, 0, 0, 0])?;
        a.mov(dword_ptr(esp + 32), esi)?;
        a.call(f("CreateWindowExA"))?;
        push_args(a, &[BASE as i32, l.at(0x140) as i32, 0, 0, 3])?;
        a.mov(dword_ptr(esp + 8), eax)?;
        a.mov(dword_ptr(esp + 12), edi)?;
        a.call(f("DialogBoxIndirectParamA"))?;
        a.cmp(eax, 3)?;
        bit_if(a, eq, 3)?;
        a.cmp(dword_ptr(parent), esi)?;
        bit_if(a, eq, 4)?;
        a.push(esi)?;
        a.call(f("IsWindowEnabled"))?;
        a.test(eax, eax)?;
        bit_if(a, ne, 5)?;
        a.or(ebx, 0xC0)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family("dialog_box_owner", &[("T.EXE", program)]);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

const WM_QUERYENDSESSION: i32 = 0x0011;
const WM_ENDSESSION: i32 = 0x0016;
const EWX_REBOOT: i32 = 2;
const EWX_FORCE: i32 = 4;

/// Data for `session_window`, with `texts` as `child_data` puts them, the
/// class's name at 0x10 of them and a WNDCLASSA at 0xE0.
fn session_data(texts: &[(usize, &str)]) -> Vec<u8> {
    let mut data = child_data(texts);
    data.resize(0x110, 0);
    data[0xF0..0xF4].copy_from_slice(&BASE.to_le_bytes());
    data
}

/// Register the class named at 0x10 of the data, with the window procedure
/// `proc` makes, which goes on to DefWindowProcA at its end.
fn session_class(
    a: &mut CodeAssembler,
    l: &Layout,
    f: &dyn Fn(&str) -> AsmMemoryOperand,
    proc: impl FnOnce(&mut CodeAssembler) -> Result<(), IcedError>,
) -> Result<(), IcedError> {
    let mut start = a.create_label();
    a.call(start)?;
    proc(a)?;
    a.jmp(f("DefWindowProcA"))?;
    a.set_label(&mut start)?;
    a.pop(eax)?;
    a.mov(dword_ptr(l.at(0xE4)), eax)?;
    a.mov(dword_ptr(l.at(0xE0 + 36)), l.at(0x10) as i32)?;
    a.push(l.at(0xE0) as i32)?;
    a.call(f("RegisterClassA"))
}

/// A top-level window of the class named at 0x10 of the data.
fn session_window(
    a: &mut CodeAssembler,
    l: &Layout,
    f: &dyn Fn(&str) -> AsmMemoryOperand,
) -> Result<(), IcedError> {
    let class = l.at(0x10) as i32;
    let style = WS_POPUP | WS_VISIBLE;
    let args = [0, class, class, style, 0, 0, 50, 50, 0, 0, BASE as i32, 0];
    push_args(a, &args)?;
    a.call(f("CreateWindowExA"))
}

/// A program that calls ExitWindowsEx(EWX_REBOOT, 0) and ends with 9 if
/// the call comes back.
fn restarts_windows() -> Vec<u8> {
    let (kernel32, user32) = (["ExitProcess"], ["ExitWindowsEx"]);
    win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &[0; 4], |a, _, f| {
        push_args(a, &[EWX_REBOOT, 0])?;
        a.call(f("ExitWindowsEx"))?;
        a.push(9)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    })
}

#[test]
fn a_popup_menu_has_its_owner_measure_and_draw_its_owner_drawn_items() {
    // A popup menu of two owner-drawn items, made with AppendMenuA as
    // CyberStorm 2 makes its in-game menu, tracked by TrackPopupMenu.
    // Before the popup shows, its owner gets WM_MEASUREITEM for each
    // item, and its answer (100 by 30) sizes the item; as the popup is
    // drawn, the owner gets WM_DRAWITEM for each, with ODT_MENU, the
    // item's id and data, the menu as hwndItem and the item's rectangle.
    // An Escape posted before the call closes the menu.
    const WM_KEYDOWN: i32 = 0x0100;
    const WM_DRAWITEM: i32 = 0x002B;
    const WM_MEASUREITEM: i32 = 0x002C;
    const VK_ESCAPE: i32 = 0x1B;
    const MF_OWNERDRAW: i32 = 0x0100;
    const TPM_RETURNCMD: i32 = 0x0100;
    fn ae(a: &mut CodeAssembler, r: AsmRegister8) -> Result<(), IcedError> {
        a.setae(r)
    }
    fn ge(a: &mut CodeAssembler, r: AsmRegister8) -> Result<(), IcedError> {
        a.setge(r)
    }
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "CreatePopupMenu",
        "AppendMenuA",
        "PostMessageA",
        "TrackPopupMenu",
    ];
    // What the window procedure saw: WM_MEASUREITEM's count at 0xA0,
    // WM_DRAWITEM's at 0xA4, and from the last DRAWITEMSTRUCT its
    // CtlType at 0xB0, itemID at 0xB4, hwndItem at 0xB8, itemData at
    // 0xBC and rcItem at 0xC0.
    let data = session_data(&[(0x10, "Owner")]);
    let exe = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        session_class(a, l, f, |a| {
            let mut other = a.create_label();
            a.cmp(dword_ptr(esp + 8), WM_MEASUREITEM)?;
            a.jne(other)?;
            a.inc(dword_ptr(l.at(0xA0)))?;
            a.mov(ecx, dword_ptr(esp + 16))?;
            a.mov(dword_ptr(ecx + 12), 100)?;
            a.mov(dword_ptr(ecx + 16), 30)?;
            a.mov(eax, 1)?;
            a.ret_1(16)?;
            a.set_label(&mut other)?;
            let mut other = a.create_label();
            a.cmp(dword_ptr(esp + 8), WM_DRAWITEM)?;
            a.jne(other)?;
            a.inc(dword_ptr(l.at(0xA4)))?;
            a.mov(ecx, dword_ptr(esp + 16))?;
            for (from, to) in [(0, 0xB0), (8, 0xB4), (20, 0xB8), (44, 0xBC)] {
                a.mov(eax, dword_ptr(ecx + from))?;
                a.mov(dword_ptr(l.at(to)), eax)?;
            }
            for k in 0..4 {
                a.mov(eax, dword_ptr(ecx + 28 + 4 * k))?;
                a.mov(dword_ptr(l.at(0xC0 + 4 * k as u32)), eax)?;
            }
            a.mov(eax, 1)?;
            a.ret_1(16)?;
            a.set_label(&mut other)?;
            a.nop()
        })?;
        session_window(a, l, f)?;
        a.mov(esi, eax)?;
        a.call(f("CreatePopupMenu"))?;
        a.mov(edi, eax)?;
        for (id, item) in [(0x1234, 0xCAFE), (0x1235, 0xBEEF)] {
            push_args(a, &[MF_OWNERDRAW, id, item])?;
            a.push(edi)?;
            a.call(f("AppendMenuA"))?;
        }
        push_args(a, &[WM_KEYDOWN, VK_ESCAPE, 0])?;
        a.push(esi)?;
        a.call(f("PostMessageA"))?;
        a.push(0)?;
        a.push(esi)?;
        push_args(a, &[TPM_RETURNCMD, 10, 10, 0])?;
        a.push(edi)?;
        a.call(f("TrackPopupMenu"))?;
        a.xor(ebx, ebx)?;
        a.cmp(dword_ptr(l.at(0xA0)), 2)?;
        bit_if(a, eq, 0)?;
        a.cmp(dword_ptr(l.at(0xA4)), 2)?;
        bit_if(a, ae, 1)?;
        a.cmp(dword_ptr(l.at(0xB0)), 1)?;
        bit_if(a, eq, 2)?;
        a.cmp(dword_ptr(l.at(0xB4)), 0x1235)?;
        bit_if(a, eq, 3)?;
        a.cmp(dword_ptr(l.at(0xB8)), edi)?;
        bit_if(a, eq, 4)?;
        a.cmp(dword_ptr(l.at(0xBC)), 0xBEEF)?;
        bit_if(a, eq, 5)?;
        // rcItem: 30 high, and at least the 100 asked for wide.
        a.mov(eax, dword_ptr(l.at(0xCC)))?;
        a.sub(eax, dword_ptr(l.at(0xC4)))?;
        a.cmp(eax, 30)?;
        bit_if(a, eq, 6)?;
        a.mov(eax, dword_ptr(l.at(0xC8)))?;
        a.sub(eax, dword_ptr(l.at(0xC0)))?;
        a.cmp(eax, 100)?;
        bit_if(a, ge, 7)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family("owner_drawn_menu", &[("T.EXE", exe)]);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

#[test]
fn owner_drawn_popup_items_are_measured_drawn_and_selected_as_on_windows_98() {
    // As Windows 98 SE does with a popup of owner-drawn items: the
    // MEASUREITEMSTRUCT's height starts as the menu font's (13), the item
    // is as wide as the owner asked plus two of the font's average
    // characters (6), and rcItem is in the popup's client area, inside
    // its 3-pixel edge, so the first item's starts at 0,0. A Down key
    // selects the first item: the owner draws that item alone again,
    // with ODA_SELECT and ODS_SELECTED.
    const WM_KEYDOWN: i32 = 0x0100;
    const WM_DRAWITEM: i32 = 0x002B;
    const WM_MEASUREITEM: i32 = 0x002C;
    const VK_DOWN: i32 = 0x28;
    const VK_ESCAPE: i32 = 0x1B;
    const MF_OWNERDRAW: i32 = 0x0100;
    const TPM_RETURNCMD: i32 = 0x0100;
    const ODA_SELECT: i32 = 2;
    fn ae(a: &mut CodeAssembler, r: AsmRegister8) -> Result<(), IcedError> {
        a.setae(r)
    }
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "CreatePopupMenu",
        "AppendMenuA",
        "PostMessageA",
        "TrackPopupMenu",
    ];
    // What the window procedure saw: WM_MEASUREITEM's count at 0xA0 and
    // the first one's itemHeight at 0xA8, WM_DRAWITEM's count at 0xA4
    // and the first one's rcItem left and right at 0xB0 and 0xB4, the
    // count of ODA_SELECT at 0xB8 and the first one's itemID and
    // itemState at 0xBC and 0xC0.
    let data = session_data(&[(0x10, "Owner")]);
    let exe = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        session_class(a, l, f, |a| {
            let mut other = a.create_label();
            a.cmp(dword_ptr(esp + 8), WM_MEASUREITEM)?;
            a.jne(other)?;
            a.inc(dword_ptr(l.at(0xA0)))?;
            a.mov(ecx, dword_ptr(esp + 16))?;
            let mut later = a.create_label();
            a.cmp(dword_ptr(l.at(0xA0)), 1)?;
            a.jne(later)?;
            a.mov(eax, dword_ptr(ecx + 16))?;
            a.mov(dword_ptr(l.at(0xA8)), eax)?;
            a.set_label(&mut later)?;
            a.mov(dword_ptr(ecx + 12), 100)?;
            a.mov(dword_ptr(ecx + 16), 30)?;
            a.mov(eax, 1)?;
            a.ret_1(16)?;
            a.set_label(&mut other)?;
            let mut other = a.create_label();
            a.cmp(dword_ptr(esp + 8), WM_DRAWITEM)?;
            a.jne(other)?;
            a.inc(dword_ptr(l.at(0xA4)))?;
            a.mov(ecx, dword_ptr(esp + 16))?;
            let mut later = a.create_label();
            a.cmp(dword_ptr(l.at(0xA4)), 1)?;
            a.jne(later)?;
            a.mov(eax, dword_ptr(ecx + 28))?;
            a.mov(dword_ptr(l.at(0xB0)), eax)?;
            a.mov(eax, dword_ptr(ecx + 36))?;
            a.mov(dword_ptr(l.at(0xB4)), eax)?;
            a.set_label(&mut later)?;
            let mut done = a.create_label();
            a.cmp(dword_ptr(ecx + 12), ODA_SELECT)?;
            a.jne(done)?;
            a.inc(dword_ptr(l.at(0xB8)))?;
            a.cmp(dword_ptr(l.at(0xB8)), 1)?;
            a.jne(done)?;
            a.mov(eax, dword_ptr(ecx + 8))?;
            a.mov(dword_ptr(l.at(0xBC)), eax)?;
            a.mov(eax, dword_ptr(ecx + 16))?;
            a.mov(dword_ptr(l.at(0xC0)), eax)?;
            a.set_label(&mut done)?;
            a.mov(eax, 1)?;
            a.ret_1(16)?;
            a.set_label(&mut other)?;
            a.nop()
        })?;
        session_window(a, l, f)?;
        a.mov(esi, eax)?;
        a.call(f("CreatePopupMenu"))?;
        a.mov(edi, eax)?;
        for (id, item) in [(0x1234, 0xCAFE), (0x1235, 0xBEEF)] {
            push_args(a, &[MF_OWNERDRAW, id, item])?;
            a.push(edi)?;
            a.call(f("AppendMenuA"))?;
        }
        for key in [VK_DOWN, VK_ESCAPE] {
            push_args(a, &[WM_KEYDOWN, key, 0])?;
            a.push(esi)?;
            a.call(f("PostMessageA"))?;
        }
        a.push(0)?;
        a.push(esi)?;
        push_args(a, &[TPM_RETURNCMD, 10, 10, 0])?;
        a.push(edi)?;
        a.call(f("TrackPopupMenu"))?;
        a.xor(ebx, ebx)?;
        a.cmp(dword_ptr(l.at(0xA8)), 13)?;
        bit_if(a, eq, 0)?;
        a.cmp(dword_ptr(l.at(0xB0)), 0)?;
        bit_if(a, eq, 1)?;
        a.mov(eax, dword_ptr(l.at(0xB4)))?;
        a.sub(eax, dword_ptr(l.at(0xB0)))?;
        a.cmp(eax, 112)?;
        bit_if(a, eq, 2)?;
        a.cmp(dword_ptr(l.at(0xB8)), 1)?;
        bit_if(a, ae, 3)?;
        a.cmp(dword_ptr(l.at(0xBC)), 0x1234)?;
        bit_if(a, eq, 4)?;
        a.cmp(dword_ptr(l.at(0xC0)), 1)?;
        bit_if(a, eq, 5)?;
        // Two whole draws when the popup shows, and the selection's
        // draws after them, never a whole draw again.
        a.mov(eax, dword_ptr(l.at(0xA4)))?;
        a.sub(eax, dword_ptr(l.at(0xB8)))?;
        a.cmp(eax, 2)?;
        bit_if(a, eq, 6)?;
        a.or(ebx, 0x80)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family("owner_drawn_select", &[("T.EXE", exe)]);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

#[test]
fn a_window_that_refuses_keeps_the_session_going() {
    // The second window asked refuses: ExitWindowsEx returns FALSE, the
    // first window learns that the session goes on, and the second isn't
    // told.
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "ExitWindowsEx",
    ];
    // WM_QUERYENDSESSION's count at 0xA0, WM_ENDSESSION's at 0xA4 and its
    // wParam at 0xA8, which starts at 1.
    let mut data = session_data(&[(0x10, "Frame")]);
    data[0xA8] = 1;
    let program = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        session_class(a, l, f, |a| {
            let mut ended = a.create_label();
            let mut other = a.create_label();
            a.cmp(dword_ptr(esp + 8), WM_QUERYENDSESSION)?;
            a.jne(ended)?;
            a.inc(dword_ptr(l.at(0xA0)))?;
            a.xor(eax, eax)?;
            a.cmp(dword_ptr(l.at(0xA0)), 2)?;
            a.setne(al)?;
            a.ret_1(16)?;
            a.set_label(&mut ended)?;
            a.cmp(dword_ptr(esp + 8), WM_ENDSESSION)?;
            a.jne(other)?;
            a.inc(dword_ptr(l.at(0xA4)))?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.mov(dword_ptr(l.at(0xA8)), eax)?;
            a.set_label(&mut other)?;
            a.nop()
        })?;
        session_window(a, l, f)?;
        session_window(a, l, f)?;
        a.xor(ebx, ebx)?;
        push_args(a, &[EWX_REBOOT, 0])?;
        a.call(f("ExitWindowsEx"))?;
        a.test(eax, eax)?;
        bit_if(a, eq, 0)?;
        a.cmp(dword_ptr(l.at(0xA0)), 2)?;
        bit_if(a, eq, 1)?;
        a.cmp(dword_ptr(l.at(0xA4)), 1)?;
        bit_if(a, eq, 2)?;
        a.cmp(dword_ptr(l.at(0xA8)), 0)?;
        bit_if(a, eq, 3)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family("session_refused", &[("T.EXE", program)]);
    assert_eq!(code, 0xF, "the checks that failed: {:04b}", !code & 0xF);
}

#[test]
fn ewx_force_asks_no_window() {
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "ExitWindowsEx",
    ];
    let data = session_data(&[(0x10, "Frame")]);
    let program = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        session_class(a, l, f, |a| {
            let mut other = a.create_label();
            a.cmp(dword_ptr(esp + 8), WM_QUERYENDSESSION)?;
            a.jne(other)?;
            a.xor(eax, eax)?;
            a.ret_1(16)?;
            a.set_label(&mut other)?;
            a.nop()
        })?;
        session_window(a, l, f)?;
        push_args(a, &[EWX_REBOOT | EWX_FORCE, 0])?;
        a.call(f("ExitWindowsEx"))?;
        a.push(9)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    assert_eq!(run_family("session_force", &[("T.EXE", program)]), 0);
}

#[test]
fn the_callers_window_learns_the_session_ends_after_the_others_have_gone() {
    // T.EXE's window ends T.EXE on WM_ENDSESSION, with what it saw: C.EXE
    // has ended (1), wParam is TRUE (2) and lParam isn't ENDSESSION_LOGOFF
    // (4).
    let kernel32 = ["CreateProcessA", "WaitForSingleObject", "ExitProcess"];
    let user32 = [
        "WaitForInputIdle",
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "ExitWindowsEx",
    ];
    let data = session_data(&[(0, "C.EXE"), (0x10, "Frame")]);
    let parent = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        session_class(a, l, f, |a| {
            let mut other = a.create_label();
            a.cmp(dword_ptr(esp + 8), WM_ENDSESSION)?;
            a.jne(other)?;
            a.mov(esi, dword_ptr(esp + 12))?;
            a.mov(edi, dword_ptr(esp + 16))?;
            a.xor(ebx, ebx)?;
            a.push(0)?;
            a.push(dword_ptr(l.at(0x90)))?;
            a.call(f("WaitForSingleObject"))?;
            a.test(eax, eax)?;
            bit_if(a, eq, 0)?;
            a.cmp(esi, 1)?;
            bit_if(a, eq, 1)?;
            a.test(edi, edi)?;
            bit_if(a, eq, 2)?;
            a.push(ebx)?;
            a.call(f("ExitProcess"))?;
            a.set_label(&mut other)?;
            a.nop()
        })?;
        session_window(a, l, f)?;
        create_child(a, l, f, 0)?;
        idle(a, l, f, 5000)?;
        push_args(a, &[EWX_REBOOT, 0])?;
        a.call(f("ExitWindowsEx"))?;
        a.push(9)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family(
        "session_order",
        &[("T.EXE", parent), ("C.EXE", shows_a_window("Child", 0))],
    );
    assert_eq!(code, 7, "the checks that failed: {:03b}", !code & 7);
}

#[test]
fn a_child_that_restarts_windows_tells_its_parents_window() {
    // C.EXE asks for the restart. T.EXE, which only gets messages, learns
    // of it through its window, and ends with 0x5A there.
    let kernel32 = ["CreateProcessA", "ExitProcess"];
    let user32 = [
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "GetMessageA",
        "DispatchMessageA",
    ];
    // A MSG at 0xC0.
    let data = session_data(&[(0, "C.EXE"), (0x10, "Frame")]);
    let parent = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        session_class(a, l, f, |a| {
            let mut other = a.create_label();
            a.cmp(dword_ptr(esp + 8), WM_ENDSESSION)?;
            a.jne(other)?;
            a.push(0x5A)?;
            a.call(f("ExitProcess"))?;
            a.set_label(&mut other)?;
            a.nop()
        })?;
        session_window(a, l, f)?;
        create_child(a, l, f, 0)?;
        let mut next = a.create_label();
        a.set_label(&mut next)?;
        push_args(a, &[l.at(0xC0) as i32, 0, 0, 0])?;
        a.call(f("GetMessageA"))?;
        a.push(l.at(0xC0) as i32)?;
        a.call(f("DispatchMessageA"))?;
        a.jmp(next)
    });
    let code = run_family(
        "session_from_child",
        &[("T.EXE", parent), ("C.EXE", restarts_windows())],
    );
    assert_eq!(code, 0x5A);
}

#[test]
fn a_window_that_doesnt_answer_doesnt_stop_the_session_from_ending() {
    // C.EXE shows a window and sleeps, so nobody takes the messages for
    // it. T.EXE's restart goes on without its answer, and C.EXE ends with
    // it: the run ends only when no process is left.
    let child = {
        let user32 = ["CreateWindowExA"];
        let data = child_data(&[(0x10, "Static")]);
        win_program(pe::SUBSYSTEM_GUI, &["Sleep"], &user32, &data, |a, l, f| {
            let class = l.at(0x10) as i32;
            let style = WS_POPUP | WS_VISIBLE;
            push_args(a, &[0, class, class, style, 0, 0, 50, 50, 0, 0, 0, 0])?;
            a.call(f("CreateWindowExA"))?;
            a.push(INFINITE)?;
            a.call(f("Sleep"))?;
            a.int3()
        })
    };
    let kernel32 = ["CreateProcessA", "Sleep", "ExitProcess"];
    let user32 = ["ExitWindowsEx"];
    let data = child_data(&[(0, "C.EXE")]);
    let parent = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        create_child(a, l, f, 0)?;
        a.push(300)?;
        a.call(f("Sleep"))?;
        push_args(a, &[EWX_REBOOT, 0])?;
        a.call(f("ExitWindowsEx"))?;
        a.push(9)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    // The window gets 5 seconds for each of the two messages.
    let files = [("T.EXE", parent), ("C.EXE", child)];
    assert_eq!(run_family_for("session_no_answer", &files, 4000), 0);
}

#[test]
fn keyboard_and_mouse_hooks_see_input_before_the_program() {
    // T.EXE hooks its thread's keyboard and mouse (WH_KEYBOARD,
    // WH_MOUSE), then presses and lets go of A and clicks its window.
    // As on Windows, each hook is called as the thread takes a message
    // of its device: the keyboard's with HC_NOREMOVE for a peek that
    // leaves the key in the queue and HC_ACTION for one that takes it,
    // and a keyboard hook that returns nonzero throws the key away; the
    // mouse's with the message and a MOUSEHOOKSTRUCT. (Stratosphere
    // reads its keys and clicks in play this way.)
    const WH_KEYBOARD: i32 = 2;
    const WH_MOUSE: i32 = 7;
    const HC_NOREMOVE: i32 = 3;
    const VK_A: i32 = 0x41;
    const KEYEVENTF_KEYUP: i32 = 2;
    const WM_KEYDOWN: i32 = 0x0100;
    const WM_KEYUP: i32 = 0x0101;
    const WM_LBUTTONDOWN: i32 = 0x0201;
    const MOUSEEVENTF_LEFTDOWN: i32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: i32 = 0x0004;
    const HTCLIENT: i32 = 1;
    const PM_NOREMOVE: i32 = 0;
    let kernel32 = ["GetCurrentThreadId", "ExitProcess"];
    let user32 = [
        "CreateWindowExA",
        "SetFocus",
        "SetWindowsHookExA",
        "PeekMessageA",
        "DispatchMessageA",
        "SetCursorPos",
        "keybd_event",
        "mouse_event",
    ];
    // What the hooks and the program saw: the keyboard hook's HC_ACTION
    // calls at 0xA0, the last key it got at 0xA4, its HC_NOREMOVE calls
    // at 0xA8; the keys the program got at 0xAC; the MOUSEHOOKSTRUCT of
    // WM_LBUTTONDOWN at 0xB0; the clicks the program got at 0x80. A MSG
    // at 0xC0.
    let data = child_data(&[(0x10, "Static")]);
    let parent = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let mut start = a.create_label();
        let mut keyboard = a.create_label();
        let mut mouse = a.create_label();
        a.jmp(start)?;

        // The keyboard hook: it throws every key away that is taken.
        a.set_label(&mut keyboard)?;
        let mut action = a.create_label();
        let mut out = a.create_label();
        a.cmp(dword_ptr(esp + 4), HC_NOREMOVE)?;
        a.jne(action)?;
        a.inc(dword_ptr(l.at(0xA8)))?;
        a.jmp(out)?;
        a.set_label(&mut action)?;
        a.cmp(dword_ptr(esp + 4), 0)?;
        a.jne(out)?;
        a.inc(dword_ptr(l.at(0xA0)))?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(l.at(0xA4)), eax)?;
        a.mov(eax, 1)?;
        a.ret_1(12)?;
        a.set_label(&mut out)?;
        a.xor(eax, eax)?;
        a.ret_1(12)?;

        // The mouse hook: it keeps WM_LBUTTONDOWN's MOUSEHOOKSTRUCT.
        a.set_label(&mut mouse)?;
        let mut pass = a.create_label();
        a.cmp(dword_ptr(esp + 4), 0)?;
        a.jne(pass)?;
        a.cmp(dword_ptr(esp + 8), WM_LBUTTONDOWN)?;
        a.jne(pass)?;
        a.mov(eax, dword_ptr(esp + 12))?;
        for k in 0..4i32 {
            a.mov(ecx, dword_ptr(eax + 4 * k))?;
            a.mov(dword_ptr(l.at((0xB0 + 4 * k) as u32)), ecx)?;
        }
        a.set_label(&mut pass)?;
        a.xor(eax, eax)?;
        a.ret_1(12)?;

        a.set_label(&mut start)?;
        a.xor(ebx, ebx)?;
        let class = l.at(0x10) as i32;
        let style = WS_POPUP | WS_VISIBLE;
        push_args(a, &[0, class, class, style, 0, 0, 200, 100, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        a.push(esi)?;
        a.call(f("SetFocus"))?;
        pump(a, l, f, 0xC0)?;
        a.call(f("GetCurrentThreadId"))?;
        a.mov(edi, eax)?;
        for (kind, proc) in [(WH_KEYBOARD, keyboard), (WH_MOUSE, mouse)] {
            a.push(edi)?;
            a.push(0)?;
            push_label(a, proc)?;
            a.push(kind)?;
            a.call(f("SetWindowsHookExA"))?;
        }
        for flags in [0, KEYEVENTF_KEYUP] {
            push_args(a, &[VK_A, 0, flags, 0])?;
            a.call(f("keybd_event"))?;
        }
        push_args(a, &[50, 25])?;
        a.call(f("SetCursorPos"))?;
        for flags in [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP] {
            push_args(a, &[flags, 0, 0, 0, 0])?;
            a.call(f("mouse_event"))?;
        }
        let msg = l.at(0xC0) as i32;
        push_args(a, &[msg, 0, 0, 0, PM_NOREMOVE])?;
        a.call(f("PeekMessageA"))?;
        let mut next = a.create_label();
        let mut key = a.create_label();
        let mut done = a.create_label();
        a.set_label(&mut next)?;
        push_args(a, &[msg, 0, 0, 0, PM_REMOVE])?;
        a.call(f("PeekMessageA"))?;
        a.test(eax, eax)?;
        a.je(done)?;
        a.mov(eax, dword_ptr(l.at(0xC4)))?;
        a.cmp(eax, WM_KEYDOWN)?;
        a.je(key)?;
        a.cmp(eax, WM_KEYUP)?;
        a.je(key)?;
        a.cmp(eax, WM_LBUTTONDOWN)?;
        a.jne(next)?;
        a.inc(dword_ptr(l.at(0x80)))?;
        a.jmp(next)?;
        a.set_label(&mut key)?;
        a.inc(dword_ptr(l.at(0xAC)))?;
        a.jmp(next)?;
        a.set_label(&mut done)?;
        // Both keys went to the hook and none to the program.
        a.cmp(dword_ptr(l.at(0xA0)), 2)?;
        bit_if(a, eq, 0)?;
        a.cmp(dword_ptr(l.at(0xA4)), VK_A)?;
        bit_if(a, eq, 1)?;
        a.cmp(dword_ptr(l.at(0xA8)), 0)?;
        bit_if(a, ne, 2)?;
        a.cmp(dword_ptr(l.at(0xAC)), 0)?;
        bit_if(a, eq, 3)?;
        // The click: its point on the screen, its window and HTCLIENT,
        // and the program got it.
        a.mov(eax, dword_ptr(l.at(0xB4)))?;
        a.shl(eax, 16)?;
        a.or(eax, dword_ptr(l.at(0xB0)))?;
        a.cmp(eax, 25 << 16 | 50)?;
        bit_if(a, eq, 4)?;
        a.cmp(dword_ptr(l.at(0xB8)), esi)?;
        bit_if(a, eq, 5)?;
        a.cmp(dword_ptr(l.at(0xBC)), HTCLIENT)?;
        bit_if(a, eq, 6)?;
        a.cmp(dword_ptr(l.at(0x80)), 1)?;
        bit_if(a, eq, 7)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family("input_hooks", &[("T.EXE", parent)]);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

#[test]
fn a_keyboard_hook_that_peeks_with_the_programs_msg_doesnt_change_its_key() {
    // T.EXE's keyboard hook peeks at the queue with the MSG the program
    // takes its messages with, as a hook that reads a global MSG may.
    // The program still gets A going down first: Windows fills the MSG
    // of GetMessageA or PeekMessageA once the hooks have let the message
    // through.
    const WH_KEYBOARD: i32 = 2;
    const VK_A: i32 = 0x41;
    const KEYEVENTF_KEYUP: i32 = 2;
    const WM_KEYDOWN: i32 = 0x0100;
    const WM_KEYUP: i32 = 0x0101;
    const PM_NOREMOVE: i32 = 0;
    let kernel32 = ["GetCurrentThreadId", "ExitProcess"];
    let user32 = [
        "CreateWindowExA",
        "SetFocus",
        "SetWindowsHookExA",
        "PeekMessageA",
        "DispatchMessageA",
        "keybd_event",
    ];
    // The first key message the program got at 0xA0, its wParam at
    // 0xA4. A MSG at 0xC0.
    let data = child_data(&[(0x10, "Static")]);
    let parent = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let msg = l.at(0xC0) as i32;
        let mut start = a.create_label();
        let mut keyboard = a.create_label();
        a.jmp(start)?;

        a.set_label(&mut keyboard)?;
        push_args(a, &[msg, 0, 0, 0, PM_NOREMOVE])?;
        a.call(f("PeekMessageA"))?;
        a.xor(eax, eax)?;
        a.ret_1(12)?;

        a.set_label(&mut start)?;
        a.xor(ebx, ebx)?;
        let class = l.at(0x10) as i32;
        let style = WS_POPUP | WS_VISIBLE;
        push_args(a, &[0, class, class, style, 0, 0, 200, 100, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        a.push(eax)?;
        a.call(f("SetFocus"))?;
        pump(a, l, f, 0xC0)?;
        a.call(f("GetCurrentThreadId"))?;
        a.push(eax)?;
        a.push(0)?;
        push_label(a, keyboard)?;
        a.push(WH_KEYBOARD)?;
        a.call(f("SetWindowsHookExA"))?;
        for flags in [0, KEYEVENTF_KEYUP] {
            push_args(a, &[VK_A, 0, flags, 0])?;
            a.call(f("keybd_event"))?;
        }
        let mut next = a.create_label();
        let mut key = a.create_label();
        let mut done = a.create_label();
        a.set_label(&mut next)?;
        push_args(a, &[msg, 0, 0, 0, PM_REMOVE])?;
        a.call(f("PeekMessageA"))?;
        a.test(eax, eax)?;
        a.je(done)?;
        a.mov(eax, dword_ptr(l.at(0xC4)))?;
        a.cmp(eax, WM_KEYDOWN)?;
        a.je(key)?;
        a.cmp(eax, WM_KEYUP)?;
        a.jne(next)?;
        a.set_label(&mut key)?;
        a.mov(dword_ptr(l.at(0xA0)), eax)?;
        a.mov(eax, dword_ptr(l.at(0xC8)))?;
        a.mov(dword_ptr(l.at(0xA4)), eax)?;
        a.set_label(&mut done)?;
        a.cmp(dword_ptr(l.at(0xA0)), WM_KEYDOWN)?;
        bit_if(a, eq, 0)?;
        a.cmp(dword_ptr(l.at(0xA4)), VK_A)?;
        bit_if(a, eq, 1)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family("input_hook_peeks", &[("T.EXE", parent)]);
    assert_eq!(code, 0x03, "the checks that failed: {:02b}", !code & 3);
}

#[test]
fn a_window_has_no_size_while_the_cbt_hook_sees_it_made() {
    // T.EXE's CBT hook changes the frame of a captioned popup at
    // HCBT_CREATEWND, as MFC's hook in Encarta 97 does, and then reads its
    // rectangles: both are empty, as Wine's NtUserCreateWindowEx leaves
    // them until after the hook, since the hook may still change the
    // CREATESTRUCT's place and size. A frame change of a 0 by 0 window
    // keeps its client area at 0 by 0, so the window's procedure gets its
    // first WM_SIZE after WM_CREATE. The window has its 200 by 100 at
    // (10, 20) once CreateWindowExA returns (#2006).
    const WH_CBT: i32 = 5;
    const HCBT_CREATEWND: i32 = 3;
    const WM_CREATE: i32 = 0x0001;
    const WM_SIZE: i32 = 0x0005;
    const WS_CAPTION: i32 = 0x00C0_0000;
    // SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE |
    // SWP_FRAMECHANGED.
    const FRAME_CHANGED: i32 = 0x37;
    let kernel32 = ["GetCurrentThreadId", "ExitProcess"];
    let user32 = [
        "CreateWindowExA",
        "DefWindowProcA",
        "RegisterClassA",
        "SetWindowsHookExA",
        "SetWindowPos",
        "GetWindowRect",
        "GetClientRect",
    ];
    // The hook's window RECT at 0xA0 and client RECT at 0xB0, the hook's
    // calls at 0x9C; the window's RECT after it is made at 0xC0. The
    // procedure counts WM_CREATE and the first WM_SIZE at 0x110 and keeps
    // the count of each at 0x114 and 0x118.
    let mut data = session_data(&[(0x10, "CbtRect")]);
    data.resize(0x120, 0);
    let exe = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let mut start = a.create_label();
        let mut cbt = a.create_label();
        let mut pass = a.create_label();
        a.jmp(start)?;

        a.set_label(&mut cbt)?;
        a.cmp(dword_ptr(esp + 4), HCBT_CREATEWND)?;
        a.jne(pass)?;
        a.inc(dword_ptr(l.at(0x9C)))?;
        a.mov(eax, dword_ptr(esp + 8))?;
        push_args(a, &[0, 0, 0, 0, 0, 0, FRAME_CHANGED])?;
        a.mov(dword_ptr(esp), eax)?;
        a.call(f("SetWindowPos"))?;
        a.mov(eax, dword_ptr(esp + 8))?;
        push_args(a, &[0, l.at(0xA0) as i32])?;
        a.mov(dword_ptr(esp), eax)?;
        a.call(f("GetWindowRect"))?;
        a.mov(eax, dword_ptr(esp + 8))?;
        push_args(a, &[0, l.at(0xB0) as i32])?;
        a.mov(dword_ptr(esp), eax)?;
        a.call(f("GetClientRect"))?;
        a.set_label(&mut pass)?;
        a.xor(eax, eax)?;
        a.ret_1(12)?;

        a.set_label(&mut start)?;
        a.xor(ebx, ebx)?;
        // Rectangles the hook must overwrite.
        for at in (0xA0..0xC0).step_by(4) {
            a.mov(dword_ptr(l.at(at)), 7)?;
        }
        a.call(f("GetCurrentThreadId"))?;
        a.push(eax)?;
        a.push(0)?;
        push_label(a, cbt)?;
        a.push(WH_CBT)?;
        a.call(f("SetWindowsHookExA"))?;
        session_class(a, l, f, |a| {
            let mut not_create = a.create_label();
            let mut done = a.create_label();
            a.cmp(dword_ptr(esp + 8), WM_CREATE)?;
            a.jne(not_create)?;
            a.inc(dword_ptr(l.at(0x110)))?;
            a.mov(eax, dword_ptr(l.at(0x110)))?;
            a.mov(dword_ptr(l.at(0x114)), eax)?;
            a.jmp(done)?;
            a.set_label(&mut not_create)?;
            a.cmp(dword_ptr(esp + 8), WM_SIZE)?;
            a.jne(done)?;
            a.cmp(dword_ptr(l.at(0x118)), 0)?;
            a.jne(done)?;
            a.inc(dword_ptr(l.at(0x110)))?;
            a.mov(eax, dword_ptr(l.at(0x110)))?;
            a.mov(dword_ptr(l.at(0x118)), eax)?;
            a.set_label(&mut done)
        })?;
        let class = l.at(0x10) as i32;
        let style = WS_POPUP | WS_CAPTION;
        push_args(a, &[0, class, class, style, 10, 20, 200, 100, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        push_args(a, &[0, l.at(0xC0) as i32])?;
        a.mov(dword_ptr(esp), eax)?;
        a.call(f("GetWindowRect"))?;
        a.cmp(dword_ptr(l.at(0x9C)), 1)?;
        bit_if(a, eq, 0)?;
        // Both rectangles all zeros.
        a.mov(eax, dword_ptr(l.at(0xA0)))?;
        for at in (0xA4..0xC0).step_by(4) {
            a.or(eax, dword_ptr(l.at(at)))?;
        }
        a.test(eax, eax)?;
        bit_if(a, eq, 1)?;
        a.cmp(dword_ptr(l.at(0xC8)), 210)?;
        bit_if(a, eq, 2)?;
        a.cmp(dword_ptr(l.at(0xCC)), 120)?;
        bit_if(a, eq, 3)?;
        a.cmp(dword_ptr(l.at(0xC0)), 10)?;
        bit_if(a, eq, 4)?;
        a.cmp(dword_ptr(l.at(0xC4)), 20)?;
        bit_if(a, eq, 5)?;
        // WM_CREATE came first, WM_SIZE second.
        a.cmp(dword_ptr(l.at(0x114)), 1)?;
        bit_if(a, eq, 6)?;
        a.cmp(dword_ptr(l.at(0x118)), 2)?;
        bit_if(a, eq, 7)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family("cbt_create_rect", &[("T.EXE", exe)]);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

#[test]
fn a_click_on_a_window_behind_activates_it_and_is_delivered() {
    // T.EXE's window, with a button, is behind C.EXE's, which it started.
    // A click on the button asks the window with WM_MOUSEACTIVATE, whose
    // DefWindowProcA answer, MA_ACTIVATE, activates it (WA_CLICKACTIVE)
    // and brings it to the foreground, and the button gets the click:
    // the first click presses it, as on Windows (kibertoad/rust-dos#355).
    const WM_ACTIVATE: i32 = 0x0006;
    const WM_MOUSEACTIVATE: i32 = 0x0021;
    const WM_TIMER: i32 = 0x0113;
    const WM_COMMAND: i32 = 0x0111;
    const WS_CHILD: i32 = 0x4000_0000;
    const MOUSEEVENTF_LEFTDOWN: i32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: i32 = 0x0004;
    let kernel32 = ["CreateProcessA", "TerminateProcess", "ExitProcess"];
    let user32 = [
        "WaitForInputIdle",
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "GetMessageA",
        "PeekMessageA",
        "DispatchMessageA",
        "GetForegroundWindow",
        "GetActiveWindow",
        "GetFocus",
        "SetCursorPos",
        "mouse_event",
        "SetTimer",
    ];
    // What the window procedure saw: WM_COMMAND's count at 0xA0,
    // WM_MOUSEACTIVATE's lParam at 0xA4 and wParam at 0xA8, the last
    // WM_ACTIVATE's wParam at 0xAC. A MSG at 0xC0 and a WNDCLASSA at
    // 0xE0, its procedure put in by the code.
    let mut data = child_data(&[
        (0, "C.EXE"),
        (0x10, "Frame"),
        (0x20, "Button"),
        (0x30, "OK"),
    ]);
    data.resize(0x110, 0);
    data[0xF0..0xF4].copy_from_slice(&BASE.to_le_bytes());
    let parent = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let mut start = a.create_label();
        a.call(start)?;
        // The window procedure.
        for (msg, at, arg) in [
            (WM_MOUSEACTIVATE, 0xA4, 16),
            (WM_MOUSEACTIVATE, 0xA8, 12),
            (WM_ACTIVATE, 0xAC, 12),
        ] {
            let mut other = a.create_label();
            a.cmp(dword_ptr(esp + 8), msg)?;
            a.jne(other)?;
            a.mov(eax, dword_ptr(esp + arg))?;
            a.mov(dword_ptr(l.at(at)), eax)?;
            a.set_label(&mut other)?;
        }
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), WM_COMMAND)?;
        a.jne(other)?;
        a.inc(dword_ptr(l.at(0xA0)))?;
        a.set_label(&mut other)?;
        a.jmp(f("DefWindowProcA"))?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(0xE4)), eax)?;
        a.mov(dword_ptr(l.at(0xE0 + 36)), l.at(0x10) as i32)?;
        a.push(l.at(0xE0) as i32)?;
        a.call(f("RegisterClassA"))?;
        let (class, button) = (l.at(0x10) as i32, l.at(0x20) as i32);
        let style = WS_POPUP | WS_VISIBLE;
        let instance = BASE as i32;
        push_args(
            a,
            &[0, class, class, style, 0, 0, 200, 100, 0, 0, instance, 0],
        )?;
        a.call(f("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        // The button, id 1, in the window: its last four arguments
        // first.
        push_args(a, &[1, 0, 0])?;
        a.push(esi)?;
        let ok = l.at(0x30) as i32;
        push_args(a, &[0, button, ok, WS_CHILD | WS_VISIBLE, 10, 10, 80, 30])?;
        a.call(f("CreateWindowExA"))?;
        a.mov(edi, eax)?;
        a.xor(ebx, ebx)?;
        create_child(a, l, f, 0)?;
        idle(a, l, f, 5000)?;
        pump(a, l, f, 0xC0)?;
        a.call(f("GetForegroundWindow"))?;
        a.cmp(eax, esi)?;
        bit_if(a, ne, 0)?;
        a.mov(dword_ptr(l.at(0xAC)), 0)?;
        push_args(a, &[50, 25])?;
        a.call(f("SetCursorPos"))?;
        for flags in [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP] {
            push_args(a, &[flags, 0, 0, 0, 0])?;
            a.call(f("mouse_event"))?;
        }
        push_args(a, &[0, 0, 2000, 0])?;
        a.call(f("SetTimer"))?;
        let mut next = a.create_label();
        let mut done = a.create_label();
        a.set_label(&mut next)?;
        push_args(a, &[l.at(0xC0) as i32, 0, 0, 0])?;
        a.call(f("GetMessageA"))?;
        a.cmp(dword_ptr(l.at(0xC4)), WM_TIMER)?;
        a.je(done)?;
        a.push(l.at(0xC0) as i32)?;
        a.call(f("DispatchMessageA"))?;
        a.cmp(dword_ptr(l.at(0xA0)), 0)?;
        a.je(next)?;
        a.set_label(&mut done)?;
        a.cmp(dword_ptr(l.at(0xA0)), 1)?;
        bit_if(a, eq, 1)?;
        a.call(f("GetForegroundWindow"))?;
        a.cmp(eax, esi)?;
        bit_if(a, eq, 2)?;
        a.call(f("GetActiveWindow"))?;
        a.cmp(eax, esi)?;
        bit_if(a, eq, 3)?;
        // HTCLIENT and WM_LBUTTONDOWN; the window to activate.
        a.cmp(dword_ptr(l.at(0xA4)), 0x0201_0001)?;
        bit_if(a, eq, 4)?;
        a.cmp(dword_ptr(l.at(0xA8)), esi)?;
        bit_if(a, eq, 5)?;
        a.cmp(word_ptr(l.at(0xAC)), 2)?;
        bit_if(a, eq, 6)?;
        a.call(f("GetFocus"))?;
        a.cmp(eax, edi)?;
        bit_if(a, eq, 7)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("TerminateProcess"))?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family(
        "click_activates_behind",
        &[("T.EXE", parent), ("C.EXE", shows_a_window("Child", 300))],
    );
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

#[test]
fn a_click_while_a_window_has_the_capture_activates_nothing() {
    // Window A has the capture and B, a popup shown after it, is active.
    // A click on B and then a click on A both go to A as WM_LBUTTONDOWN,
    // and B stays active: A gets no WM_MOUSEACTIVATE and no WM_ACTIVATE.
    // Once A lets the capture go, the same click on A asks it with
    // WM_MOUSEACTIVATE and activates it. This is what Windows 98 SE
    // does (a probe run there, #745); InstallShield 6's engine holds the
    // capture on its background window while its "Setup Needs the Next
    // Disk" box is up, and a click on the box mustn't activate the
    // background window and take the keyboard from the box.
    const WM_ACTIVATE: i32 = 0x0006;
    const WM_MOUSEACTIVATE: i32 = 0x0021;
    const WM_LBUTTONDOWN: i32 = 0x0201;
    const WM_TIMER: i32 = 0x0113;
    const MOUSEEVENTF_LEFTDOWN: i32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: i32 = 0x0004;
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "GetMessageA",
        "DispatchMessageA",
        "GetActiveWindow",
        "SetCapture",
        "ReleaseCapture",
        "SetCursorPos",
        "mouse_event",
        "SetTimer",
        "KillTimer",
    ];
    // What A's procedure saw: WM_LBUTTONDOWN's count at 0xA0, the count
    // of WM_ACTIVATE that activates it at 0xA4 and WM_MOUSEACTIVATE's at
    // 0xA8. The timer's id at 0xB4, a MSG at 0xC0 and a WNDCLASSA at 0xE0,
    // its procedure put in by the code.
    let mut data = child_data(&[(0x10, "Frame"), (0x20, "Static")]);
    data.resize(0x110, 0);
    data[0xF0..0xF4].copy_from_slice(&BASE.to_le_bytes());
    let program = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let mut start = a.create_label();
        a.call(start)?;
        // The window procedure.
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), WM_LBUTTONDOWN)?;
        a.jne(other)?;
        a.inc(dword_ptr(l.at(0xA0)))?;
        a.set_label(&mut other)?;
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), WM_ACTIVATE)?;
        a.jne(other)?;
        a.cmp(word_ptr(esp + 12), 0)?;
        a.je(other)?;
        a.inc(dword_ptr(l.at(0xA4)))?;
        a.set_label(&mut other)?;
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), WM_MOUSEACTIVATE)?;
        a.jne(other)?;
        a.inc(dword_ptr(l.at(0xA8)))?;
        a.set_label(&mut other)?;
        a.jmp(f("DefWindowProcA"))?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(0xE4)), eax)?;
        a.mov(dword_ptr(l.at(0xE0 + 36)), l.at(0x10) as i32)?;
        a.push(l.at(0xE0) as i32)?;
        a.call(f("RegisterClassA"))?;
        let (class, stat) = (l.at(0x10) as i32, l.at(0x20) as i32);
        let style = WS_POPUP | WS_VISIBLE;
        let instance = BASE as i32;
        push_args(
            a,
            &[0, class, class, style, 0, 0, 200, 100, 0, 0, instance, 0],
        )?;
        a.call(f("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        push_args(a, &[0, 0, instance, 0])?;
        push_args(a, &[0, stat, stat, style, 0, 150, 100, 50])?;
        a.call(f("CreateWindowExA"))?;
        a.mov(edi, eax)?;
        a.xor(ebx, ebx)?;
        a.call(f("GetActiveWindow"))?;
        a.cmp(eax, edi)?;
        bit_if(a, eq, 0)?;
        // A click at (x, y), then the messages until a timer's.
        let click = |a: &mut CodeAssembler, x: i32, y: i32| -> Result<(), IcedError> {
            push_args(a, &[x, y])?;
            a.call(f("SetCursorPos"))?;
            for flags in [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP] {
                push_args(a, &[flags, 0, 0, 0, 0])?;
                a.call(f("mouse_event"))?;
            }
            push_args(a, &[0, 0, 500, 0])?;
            a.call(f("SetTimer"))?;
            a.mov(dword_ptr(l.at(0xB4)), eax)?;
            let mut next = a.create_label();
            let mut done = a.create_label();
            a.set_label(&mut next)?;
            push_args(a, &[l.at(0xC0) as i32, 0, 0, 0])?;
            a.call(f("GetMessageA"))?;
            a.cmp(dword_ptr(l.at(0xC4)), WM_TIMER)?;
            a.je(done)?;
            a.push(l.at(0xC0) as i32)?;
            a.call(f("DispatchMessageA"))?;
            a.jmp(next)?;
            a.set_label(&mut done)?;
            a.push(dword_ptr(l.at(0xB4)))?;
            a.push(0)?;
            a.call(f("KillTimer"))
        };
        a.mov(dword_ptr(l.at(0xA4)), 0)?;
        a.mov(dword_ptr(l.at(0xA8)), 0)?;
        a.push(esi)?;
        a.call(f("SetCapture"))?;
        // A click on B: A gets it, B stays active.
        click(a, 50, 175)?;
        a.cmp(dword_ptr(l.at(0xA0)), 1)?;
        bit_if(a, eq, 1)?;
        a.call(f("GetActiveWindow"))?;
        a.cmp(eax, edi)?;
        bit_if(a, eq, 2)?;
        // A click on A itself: the same.
        click(a, 150, 50)?;
        a.cmp(dword_ptr(l.at(0xA0)), 2)?;
        bit_if(a, eq, 3)?;
        a.call(f("GetActiveWindow"))?;
        a.cmp(eax, edi)?;
        bit_if(a, eq, 4)?;
        a.mov(eax, dword_ptr(l.at(0xA4)))?;
        a.or(eax, dword_ptr(l.at(0xA8)))?;
        a.test(eax, eax)?;
        bit_if(a, eq, 5)?;
        // Without the capture, a click on A activates it.
        a.call(f("ReleaseCapture"))?;
        click(a, 150, 50)?;
        a.call(f("GetActiveWindow"))?;
        a.cmp(eax, esi)?;
        bit_if(a, eq, 6)?;
        // One WM_MOUSEACTIVATE and one WM_ACTIVATE.
        a.mov(eax, dword_ptr(l.at(0xA8)))?;
        a.shl(eax, 4)?;
        a.or(eax, dword_ptr(l.at(0xA4)))?;
        a.cmp(eax, 0x11)?;
        bit_if(a, eq, 7)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family("click_with_capture", &[("T.EXE", program)]);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

#[test]
fn a_window_made_active_behind_comes_to_the_foreground_when_shown() {
    // T.EXE shows a window, starts C.EXE and waits for it. C.EXE's first
    // window comes to the foreground; when C.EXE destroys it, the
    // foreground goes back to T.EXE's window. C.EXE then makes a hidden
    // window its queue's active one, behind the foreground, and shows
    // it: the activation that showing it asks for brings it to the
    // foreground, as T.EXE, which started C.EXE, is there. (This is how
    // MechCommander's setup shows DirectX setup's message box, whose
    // SetFocus on its button comes before its ShowWindow.)
    const SW_SHOWNORMAL: i32 = 1;
    let child = {
        let user32 = [
            "CreateWindowExA",
            "DestroyWindow",
            "SetActiveWindow",
            "ShowWindow",
            "GetForegroundWindow",
        ];
        let data = child_data(&[(0, "One"), (0x10, "Static")]);
        let kernel32 = ["ExitProcess"];
        win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
            let (class, title) = (l.at(0x10) as i32, l.at(0) as i32);
            a.xor(ebx, ebx)?;
            let style = WS_POPUP | WS_VISIBLE;
            push_args(a, &[0, class, title, style, 0, 0, 50, 50, 0, 0, 0, 0])?;
            a.call(f("CreateWindowExA"))?;
            a.mov(esi, eax)?;
            a.call(f("GetForegroundWindow"))?;
            a.cmp(eax, esi)?;
            bit_if(a, eq, 0)?;
            push_args(a, &[0, 0, 0, 0])?;
            push_args(a, &[0, class, title, WS_POPUP, 60, 0, 50, 50])?;
            a.call(f("CreateWindowExA"))?;
            a.mov(edi, eax)?;
            a.push(esi)?;
            a.call(f("DestroyWindow"))?;
            a.call(f("GetForegroundWindow"))?;
            a.cmp(eax, edi)?;
            bit_if(a, ne, 1)?;
            a.push(edi)?;
            a.call(f("SetActiveWindow"))?;
            a.push(SW_SHOWNORMAL)?;
            a.push(edi)?;
            a.call(f("ShowWindow"))?;
            a.call(f("GetForegroundWindow"))?;
            a.cmp(eax, edi)?;
            bit_if(a, eq, 2)?;
            a.push(ebx)?;
            a.call(f("ExitProcess"))?;
            a.int3()
        })
    };
    let kernel32 = [
        "CreateProcessA",
        "WaitForSingleObject",
        "GetExitCodeProcess",
        "ExitProcess",
    ];
    // The exit code at 0xC0.
    let data = child_data(&[(0, "C.EXE"), (0x10, "Static"), (0x20, "Parent")]);
    let user32 = ["CreateWindowExA"];
    let parent = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let (class, title) = (l.at(0x10) as i32, l.at(0x20) as i32);
        let style = WS_POPUP | WS_VISIBLE;
        push_args(a, &[0, class, title, style, 100, 0, 50, 50, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        create_child(a, l, f, 0)?;
        a.push(-1)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("WaitForSingleObject"))?;
        a.push(l.at(0xC0) as i32)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("GetExitCodeProcess"))?;
        a.push(dword_ptr(l.at(0xC0)))?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let code = run_family(
        "shown_after_activated_behind",
        &[("T.EXE", parent), ("C.EXE", child)],
    );
    assert_eq!(code, 0x7, "the checks that failed: {:03b}", !code & 0x7);
}

#[test]
fn set_window_pos_without_changing_still_sends_changed_with_the_new_place() {
    // SetWindowPos with SWP_NOSENDCHANGING sends no WM_WINDOWPOSCHANGING
    // but still sends WM_WINDOWPOSCHANGED, whose WINDOWPOS has the place
    // and size the call gave the window, also where SWP_NOMOVE kept the
    // place the call passed from being used, as Wine's win.c checks on
    // Windows. A call without the flag sends both, and its
    // WM_WINDOWPOSCHANGED has the window's place too. (Myth II's window
    // learns it is active only from this message.)
    const WM_WINDOWPOSCHANGING: i32 = 0x0046;
    const WM_WINDOWPOSCHANGED: i32 = 0x0047;
    const SWP_NOMOVE: i32 = 0x0002;
    const SWP_NOZORDER: i32 = 0x0004;
    const SWP_NOACTIVATE: i32 = 0x0010;
    const SWP_NOSENDCHANGING: i32 = 0x0400;
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "SetWindowPos",
    ];
    // What the window procedure saw: WM_WINDOWPOSCHANGING's count at
    // 0xA0, WM_WINDOWPOSCHANGED's at 0xA4 and the last one's x, y and cx
    // at 0xA8, 0xAC and 0xB0. A WNDCLASSA at 0xE0, its procedure put in
    // by the code.
    let mut data = child_data(&[(0x10, "Frame")]);
    data.resize(0x110, 0);
    data[0xF0..0xF4].copy_from_slice(&BASE.to_le_bytes());
    let program = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let mut start = a.create_label();
        a.call(start)?;
        // The window procedure.
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), WM_WINDOWPOSCHANGING)?;
        a.jne(other)?;
        a.inc(dword_ptr(l.at(0xA0)))?;
        a.set_label(&mut other)?;
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), WM_WINDOWPOSCHANGED)?;
        a.jne(other)?;
        a.inc(dword_ptr(l.at(0xA4)))?;
        a.mov(eax, dword_ptr(esp + 16))?;
        for (field, at) in [(8, 0xA8), (12, 0xAC), (16, 0xB0)] {
            a.mov(ecx, dword_ptr(eax + field))?;
            a.mov(dword_ptr(l.at(at)), ecx)?;
        }
        a.set_label(&mut other)?;
        a.jmp(f("DefWindowProcA"))?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(0xE4)), eax)?;
        a.mov(dword_ptr(l.at(0xE0 + 36)), l.at(0x10) as i32)?;
        a.push(l.at(0xE0) as i32)?;
        a.call(f("RegisterClassA"))?;
        let class = l.at(0x10) as i32;
        let style = WS_POPUP | WS_VISIBLE;
        let instance = BASE as i32;
        push_args(
            a,
            &[0, class, class, style, 0, 0, 50, 50, 0, 0, instance, 0],
        )?;
        a.call(f("CreateWindowExA"))?;
        a.mov(esi, eax)?;
        a.xor(ebx, ebx)?;
        a.mov(dword_ptr(l.at(0xA0)), 0)?;
        a.mov(dword_ptr(l.at(0xA4)), 0)?;
        // Moved and resized.
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSENDCHANGING;
        push_args(a, &[0, 10, 20, 60, 70, flags])?;
        a.push(esi)?;
        a.call(f("SetWindowPos"))?;
        let moved = [(0xA0, 0), (0xA4, 1), (0xA8, 10), (0xAC, 20), (0xB0, 60)];
        all_equal(a, l, &moved, 0)?;
        // Resized only: the place in the WINDOWPOS is the window's.
        push_args(a, &[0, 999, 999, 80, 90, flags | SWP_NOMOVE])?;
        a.push(esi)?;
        a.call(f("SetWindowPos"))?;
        all_equal(a, l, &[(0xA0, 0), (0xA4, 2)], 1)?;
        all_equal(a, l, &[(0xA8, 10), (0xAC, 20)], 2)?;
        all_equal(a, l, &[(0xB0, 80)], 3)?;
        // The same without SWP_NOSENDCHANGING: both messages, and the
        // place in WM_WINDOWPOSCHANGED's WINDOWPOS is the window's.
        let flags = flags & !SWP_NOSENDCHANGING;
        push_args(a, &[0, 999, 999, 100, 110, flags | SWP_NOMOVE])?;
        a.push(esi)?;
        a.call(f("SetWindowPos"))?;
        all_equal(a, l, &[(0xA0, 1), (0xA4, 3)], 4)?;
        all_equal(a, l, &[(0xA8, 10), (0xAC, 20)], 5)?;
        all_equal(a, l, &[(0xB0, 100)], 6)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let (code, _) = run("swp_nosendchanging", program);
    assert_eq!(code, 0x7F, "the checks that failed: {:07b}", !code & 0x7F);
}

#[test]
fn set_window_pos_to_where_a_window_already_is_sends_no_changed() {
    // SetWindowPos that puts a window where it already is among its
    // siblings adds SWP_NOZORDER after WM_WINDOWPOSCHANGING, so with
    // SWP_NOSIZE | SWP_NOMOVE nothing changes and no
    // WM_WINDOWPOSCHANGED comes: HWND_TOP for the first sibling,
    // HWND_BOTTOM for the last, the sibling it already comes after and
    // HWND_TOPMOST for a topmost first one (msg.c's
    // WmSwitchNotMaximizedChild, recorded on Windows; Wine's
    // fixup_swp_flags). A real move still sends it.
    const WM_WINDOWPOSCHANGING: i32 = 0x0046;
    const WM_WINDOWPOSCHANGED: i32 = 0x0047;
    const WS_CHILD: i32 = 0x4000_0000;
    const SWP_NOSIZE: i32 = 0x0001;
    const SWP_NOMOVE: i32 = 0x0002;
    const SWP_NOACTIVATE: i32 = 0x0010;
    const HWND_TOP: i32 = 0;
    const HWND_BOTTOM: i32 = 1;
    const HWND_TOPMOST: i32 = -1;
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "SetWindowPos",
    ];
    // What the window procedure saw: WM_WINDOWPOSCHANGING's count at
    // 0xA0 and WM_WINDOWPOSCHANGED's at 0xA4; the frame at 0xB8. A
    // WNDCLASSA at 0xE0, its procedure put in by the code.
    let mut data = child_data(&[(0x10, "Frame")]);
    data.resize(0x110, 0);
    data[0xF0..0xF4].copy_from_slice(&BASE.to_le_bytes());
    let program = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let mut start = a.create_label();
        a.call(start)?;
        // The window procedure.
        for (message, at) in [(WM_WINDOWPOSCHANGING, 0xA0), (WM_WINDOWPOSCHANGED, 0xA4)] {
            let mut other = a.create_label();
            a.cmp(dword_ptr(esp + 8), message)?;
            a.jne(other)?;
            a.inc(dword_ptr(l.at(at)))?;
            a.set_label(&mut other)?;
        }
        a.jmp(f("DefWindowProcA"))?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(0xE4)), eax)?;
        a.mov(dword_ptr(l.at(0xE0 + 36)), l.at(0x10) as i32)?;
        a.push(l.at(0xE0) as i32)?;
        a.call(f("RegisterClassA"))?;
        let class = l.at(0x10) as i32;
        let instance = BASE as i32;
        // The frame, then its children A (in ESI) and B (in EDI).
        let style = WS_POPUP | WS_VISIBLE;
        push_args(
            a,
            &[0, class, class, style, 0, 0, 200, 200, 0, 0, instance, 0],
        )?;
        a.call(f("CreateWindowExA"))?;
        a.mov(dword_ptr(l.at(0xB8)), eax)?;
        let style = WS_CHILD | WS_VISIBLE;
        for (id, reg) in [(1, esi), (2, edi)] {
            push_args(
                a,
                &[0, class, class, style, 0, 0, 50, 50, 0, id, instance, 0],
            )?;
            a.mov(eax, dword_ptr(l.at(0xB8)))?;
            a.mov(dword_ptr(esp + 32), eax)?;
            a.call(f("CreateWindowExA"))?;
            a.mov(reg, eax)?;
        }
        let flags = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE;
        // Calls of SetWindowPos(hwnd, after, 0, 0, 0, 0, flags).
        let swp = |a: &mut CodeAssembler, hwnd: AsmRegister32, after: Option<i32>| {
            push_args(a, &[0, 0, 0, 0, flags])?;
            match after {
                Some(after) => a.push(after)?,
                None => a.push(esi)?,
            }
            a.push(hwnd)?;
            a.call(f("SetWindowPos"))
        };
        // A first, B after it.
        swp(a, esi, Some(HWND_TOP))?;
        swp(a, edi, None)?;
        a.xor(ebx, ebx)?;
        a.mov(dword_ptr(l.at(0xA0)), 0)?;
        a.mov(dword_ptr(l.at(0xA4)), 0)?;
        // Each call where the window already is (None: after A):
        // WM_WINDOWPOSCHANGING only.
        let calls = [
            (esi, Some(HWND_TOP)),
            (edi, Some(HWND_BOTTOM)),
            (edi, None),
        ];
        for (bit, (hwnd, after)) in calls.into_iter().enumerate() {
            swp(a, hwnd, after)?;
            all_equal(a, l, &[(0xA0, bit as i32 + 1), (0xA4, 0)], bit as u32)?;
        }
        // B to the top moves it: both messages.
        swp(a, edi, Some(HWND_TOP))?;
        all_equal(a, l, &[(0xA0, 4), (0xA4, 1)], 3)?;
        // HWND_TOPMOST makes it topmost, a change; once more is none.
        for bit in [4, 5] {
            swp(a, edi, Some(HWND_TOPMOST))?;
            all_equal(a, l, &[(0xA0, bit + 1), (0xA4, 2)], bit as u32)?;
        }
        // A after B, which it already comes after: B is topmost and A
        // isn't, but children have no topmost band, so nothing changes.
        // (A top-level window placed so becomes topmost on Windows 98
        // SE, a change: win32_zorder_tests.rs.)
        a.push(flags)?;
        push_args(a, &[0, 0, 0, 0])?;
        a.push(edi)?;
        a.push(esi)?;
        a.call(f("SetWindowPos"))?;
        all_equal(a, l, &[(0xA0, 7), (0xA4, 2)], 6)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let (code, _) = run("swp_already_there", program);
    assert_eq!(code, 0x7F, "the checks that failed: {:07b}", !code & 0x7F);
}

/// Set bit `bit` of EBX if every dword at the data offsets in `checks`
/// holds its value.
fn all_equal(
    a: &mut CodeAssembler,
    l: &Layout,
    checks: &[(u32, i32)],
    bit: u32,
) -> Result<(), IcedError> {
    a.xor(edx, edx)?;
    for &(at, value) in checks {
        a.mov(eax, dword_ptr(l.at(at)))?;
        a.xor(eax, value)?;
        a.or(edx, eax)?;
    }
    a.test(edx, edx)?;
    bit_if(a, eq, bit)
}

/// A dialog template: an edit control (id 100) and an OK button, in that
/// order, both with WS_TABSTOP, in a visible popup dialog.
fn edit_dialog_template() -> Vec<u8> {
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_TABSTOP: u32 = 0x0001_0000;
    const WS_BORDER: u32 = 0x0080_0000;
    const WS_CAPTION: u32 = 0x00C0_0000;
    const DS_MODALFRAME: u32 = 0x80;
    const ES_AUTOHSCROLL: u32 = 0x80;
    const BS_DEFPUSHBUTTON: u32 = 1;
    let mut t = Vec::new();
    let style = WS_POPUP as u32 | WS_VISIBLE as u32 | WS_CAPTION | DS_MODALFRAME;
    t.extend(style.to_le_bytes());
    t.extend(0u32.to_le_bytes());
    // Two items at 20,20, 160 by 60; no menu, class or title.
    for word in [2u16, 20, 20, 160, 60, 0, 0, 0] {
        t.extend(word.to_le_bytes());
    }
    let items = [
        (ES_AUTOHSCROLL | WS_BORDER, [10, 10, 140, 12], 100, 0x81),
        (BS_DEFPUSHBUTTON, [50, 35, 50, 14], 1, 0x80),
    ];
    for (style, place, id, atom) in items {
        t.resize(t.len().next_multiple_of(4), 0);
        t.extend((style | WS_CHILD | WS_VISIBLE as u32 | WS_TABSTOP).to_le_bytes());
        t.extend(0u32.to_le_bytes());
        // Place, id, class atom, an empty title, no creation data.
        for word in place.into_iter().chain([id, 0xFFFF, atom, 0, 0]) {
            t.extend((word as u16).to_le_bytes());
        }
    }
    t
}

#[test]
fn a_dialog_selects_the_edit_text_it_gives_the_focus_as_windows_98_does() {
    // Windows 98 SE (measured on an 86Box machine): when WM_INITDIALOG
    // returns TRUE, the dialog manager sends EM_SETSEL(0, -2) to the edit
    // control it gives the focus, so text WM_INITDIALOG put there starts
    // selected; Rent-A-Hero's save dialog relies on it. A SetFocus of the
    // dialog procedure's own, which returns FALSE, selects nothing.
    // Activating the dialog again gives the saved control the focus with
    // its selection as it was, while WM_SETFOCUS on the dialog selects
    // the text again; activation with no control saved selects the first
    // one's text too.
    const WM_INITDIALOG: i32 = 0x0110;
    const EM_GETSEL: i32 = 0x00B0;
    const EM_SETSEL: i32 = 0x00B1;
    const GWL_WNDPROC: i32 = -4;
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "CreateDialogIndirectParamA",
        "CreateWindowExA",
        "DestroyWindow",
        "GetDlgItem",
        "SetDlgItemTextA",
        "SetFocus",
        "GetFocus",
        "SetActiveWindow",
        "SendMessageA",
        "SetWindowLongA",
        "CallWindowProcA",
    ];
    // The text at 0, the class "Static" at 0x10; the dialog procedure's
    // mode at 0x20 (0: TRUE, 1: SetFocus and FALSE, 2: FALSE), the edit
    // control's procedure at 0x24, and the count of EM_SETSELs it got at
    // 0x28 with the last one's wParam and lParam at 0x2C and 0x30. The
    // results at 0x40 on, the template at 0x100.
    let mut data = vec![0; 0x100];
    data[..8].copy_from_slice(b"Empty...");
    data[0x10..0x16].copy_from_slice(b"Static");
    data.extend(edit_dialog_template());
    // The results: selection and focus after each step.
    const SEL: u32 = 0x40;
    const FOCUS: u32 = 0x44;
    let program = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let mut dialog_proc = a.create_label();
        let mut edit_proc = a.create_label();
        let mut main = a.create_label();
        a.jmp(main)?;

        // The edit control's procedure: counts EM_SETSEL, then calls the
        // control's own.
        a.set_label(&mut edit_proc)?;
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), EM_SETSEL)?;
        a.jne(other)?;
        a.inc(dword_ptr(l.at(0x28)))?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(l.at(0x2C)), eax)?;
        a.mov(eax, dword_ptr(esp + 16))?;
        a.mov(dword_ptr(l.at(0x30)), eax)?;
        a.set_label(&mut other)?;
        a.pop(ecx)?;
        a.push(dword_ptr(l.at(0x24)))?;
        a.push(ecx)?;
        a.jmp(f("CallWindowProcA"))?;

        // The dialog procedure.
        a.set_label(&mut dialog_proc)?;
        let mut not_init = a.create_label();
        a.cmp(dword_ptr(esp + 8), WM_INITDIALOG)?;
        a.jne(not_init)?;
        a.push(esi)?;
        a.mov(esi, dword_ptr(esp + 8))?;
        a.push(100)?;
        a.push(esi)?;
        a.call(f("GetDlgItem"))?;
        a.push(eax)?;
        push_label(a, edit_proc)?;
        a.push(GWL_WNDPROC)?;
        a.push(eax)?;
        a.call(f("SetWindowLongA"))?;
        a.mov(dword_ptr(l.at(0x24)), eax)?;
        a.push(l.at(0) as i32)?;
        a.push(100)?;
        a.push(esi)?;
        a.call(f("SetDlgItemTextA"))?;
        // The edit control, pushed above.
        a.pop(eax)?;
        let mut no_focus = a.create_label();
        a.cmp(dword_ptr(l.at(0x20)), 1)?;
        a.jne(no_focus)?;
        a.push(eax)?;
        a.call(f("SetFocus"))?;
        a.set_label(&mut no_focus)?;
        a.pop(esi)?;
        a.xor(eax, eax)?;
        a.cmp(dword_ptr(l.at(0x20)), 0)?;
        a.sete(al)?;
        a.ret_1(16)?;
        a.set_label(&mut not_init)?;
        a.xor(eax, eax)?;
        a.ret_1(16)?;

        a.set_label(&mut main)?;
        a.xor(ebx, ebx)?;
        // The other window, which takes the activation from the dialogs.
        let class = l.at(0x10) as i32;
        let style = WS_POPUP | WS_VISIBLE;
        push_args(a, &[0, class, class, style, 300, 300, 50, 50, 0, 0, 0, 0])?;
        a.call(f("CreateWindowExA"))?;
        a.mov(ebp, eax)?;
        // A dialog in the mode at 0x20, in ESI, its edit control in EDI.
        let dialog = |a: &mut CodeAssembler, mode: i32| -> Result<(), IcedError> {
            a.mov(dword_ptr(l.at(0x20)), mode)?;
            a.mov(dword_ptr(l.at(0x28)), 0)?;
            a.mov(dword_ptr(l.at(0x30)), 0)?;
            a.push(0)?;
            push_label(a, dialog_proc)?;
            a.push(0)?;
            a.push(l.at(0x100) as i32)?;
            a.push(BASE as i32)?;
            a.call(f("CreateDialogIndirectParamA"))?;
            a.mov(esi, eax)?;
            a.push(100)?;
            a.push(esi)?;
            a.call(f("GetDlgItem"))?;
            a.mov(edi, eax)
        };
        // The edit control's selection at SEL, as EM_GETSEL returns it,
        // and whether it has the focus at FOCUS.
        let check = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            push_args(a, &[EM_GETSEL, 0, 0])?;
            a.push(edi)?;
            a.call(f("SendMessageA"))?;
            a.mov(dword_ptr(l.at(SEL)), eax)?;
            a.call(f("GetFocus"))?;
            a.cmp(eax, edi)?;
            a.sete(al)?;
            a.movzx(eax, al)?;
            a.mov(dword_ptr(l.at(FOCUS)), eax)
        };
        let set_sel = |a: &mut CodeAssembler, at: i32| -> Result<(), IcedError> {
            push_args(a, &[EM_SETSEL, at, at])?;
            a.push(edi)?;
            a.call(f("SendMessageA"))
        };
        // Deactivated and activated again.
        let reactivate = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.push(ebp)?;
            a.call(f("SetActiveWindow"))?;
            a.push(esi)?;
            a.call(f("SetActiveWindow"))
        };
        let all = 8 << 16;
        let none = 0;

        // TRUE: the text is selected, by one EM_SETSEL(0, -2).
        dialog(a, 0)?;
        check(a)?;
        all_equal(a, l, &[(SEL, all), (FOCUS, 1)], 0)?;
        all_equal(a, l, &[(0x28, 1), (0x2C, 0), (0x30, -2)], 1)?;
        // Activated again: the caret stays where it was put.
        set_sel(a, 2)?;
        reactivate(a)?;
        check(a)?;
        all_equal(a, l, &[(SEL, 2 << 16 | 2), (FOCUS, 1), (0x28, 2)], 2)?;
        // WM_SETFOCUS on the dialog selects the text again.
        set_sel(a, 2)?;
        a.push(esi)?;
        a.call(f("SetFocus"))?;
        check(a)?;
        all_equal(a, l, &[(SEL, all), (FOCUS, 1), (0x28, 4)], 3)?;
        a.push(esi)?;
        a.call(f("DestroyWindow"))?;

        // SetFocus in WM_INITDIALOG and FALSE: nothing is selected.
        dialog(a, 1)?;
        check(a)?;
        all_equal(a, l, &[(SEL, none), (FOCUS, 1), (0x28, 0)], 4)?;
        a.push(esi)?;
        a.call(f("DestroyWindow"))?;

        // FALSE alone: the activation gives the first control the focus,
        // with its text selected.
        dialog(a, 2)?;
        reactivate(a)?;
        check(a)?;
        all_equal(a, l, &[(SEL, all), (FOCUS, 1)], 5)?;
        a.push(esi)?;
        a.call(f("DestroyWindow"))?;

        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let (code, _) = run("dialog_edit_selection", program);
    assert_eq!(code, 0x3F, "the checks that failed: {:06b}", !code & 0x3F);
}

const WS_HSCROLL: i32 = 0x0010_0000;
const WS_VSCROLL: i32 = 0x0020_0000;
/// SM_CXVSCROLL and SM_CYHSCROLL.
const SCROLL_BAR: i32 = 16;

/// Run a 640x480 popup holding an MDI client of `style` that fills it,
/// with a child of size `first` at the client's corner.
/// WM_MDIICONARRANGE has the client set its scroll bars
/// (CalcChildScroll); then the child takes the size `then` and the
/// client sets them again. Checks that the three windows were made and
/// that the client's client area is `areas[0]` and then `areas[1]`.
fn check_mdi_scroll_bars(
    test: &str,
    style: i32,
    first: (i32, i32),
    then: (i32, i32),
    areas: [(i32, i32); 2],
) {
    const WS_CHILD: i32 = 0x4000_0000;
    const WM_MDIICONARRANGE: i32 = 0x0228;
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "CreateWindowExA",
        "SendMessageA",
        "GetClientRect",
        "MoveWindow",
    ];
    // The frame, the client and the child at 0, 4 and 8, the classes'
    // names at 0x10 and 0x20, a CLIENTCREATESTRUCT at 0x30 (no window
    // menu, the first child's id 1), and the client's client rectangle
    // at 0x40 and then at 0x50.
    let mut data = vec![0; 0x60];
    put(&mut data, 0x10, b"Static");
    put(&mut data, 0x20, b"MDICLIENT");
    put(&mut data, 0x34, &1u32.to_le_bytes());
    let program = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let at = |offset: u32| l.at(offset) as i32;
        a.xor(ebx, ebx)?;
        let client = WS_CHILD | WS_VISIBLE | style;
        let windows = [
            (0x10, WS_POPUP | WS_VISIBLE, (640, 480), None, 0),
            (0x20, client, (640, 480), Some(0), at(0x30)),
            (0x10, WS_CHILD | WS_VISIBLE, first, Some(4), 0),
        ];
        for (slot, (class, style, (w, h), parent, param)) in (0..).step_by(4).zip(windows) {
            let instance = BASE as i32;
            push_args(
                a,
                &[0, at(class), 0, style, 0, 0, w, h, 0, 0, instance, param],
            )?;
            if let Some(parent) = parent {
                a.mov(eax, dword_ptr(l.at(parent)))?;
                a.mov(dword_ptr(esp + 32), eax)?;
            }
            a.call(f("CreateWindowExA"))?;
            a.mov(dword_ptr(l.at(slot)), eax)?;
        }
        let mut missing = a.create_label();
        for slot in [0, 4, 8] {
            a.cmp(dword_ptr(l.at(slot)), 0)?;
            a.je(missing)?;
        }
        a.or(ebx, 1)?;
        a.set_label(&mut missing)?;
        // The client sets its bars, and its client rectangle goes to
        // `rect`.
        let arrange = |a: &mut CodeAssembler, rect: u32| -> Result<(), IcedError> {
            push_args(a, &[WM_MDIICONARRANGE, 0, 0])?;
            a.push(dword_ptr(l.at(4)))?;
            a.call(f("SendMessageA"))?;
            a.push(at(rect))?;
            a.push(dword_ptr(l.at(4)))?;
            a.call(f("GetClientRect"))
        };
        arrange(a, 0x40)?;
        let (w, h) = then;
        push_args(a, &[0, 0, w, h, 1])?;
        a.push(dword_ptr(l.at(8)))?;
        a.call(f("MoveWindow"))?;
        arrange(a, 0x50)?;
        for (bit, (rect, (w, h))) in (1..).zip([0x40, 0x50].into_iter().zip(areas)) {
            let checks = [(rect, 0), (rect + 4, 0), (rect + 8, w), (rect + 12, h)];
            all_equal(a, l, &checks, bit)?;
        }
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let (code, _) = run(test, program);
    assert_eq!(code, 7, "the checks that failed: {:03b}", !code & 7);
}

#[test]
fn an_mdi_client_without_scroll_styles_shows_no_scroll_bars() {
    // Windows sets only the bars a client was made with: Fields of
    // Fire's child is two pixels past its client, which has neither.
    let areas = [(640, 480), (640, 480)];
    check_mdi_scroll_bars("mdi_no_scroll", 0, (700, 500), (800, 600), areas);
}

#[test]
fn an_mdi_clients_scroll_bars_come_back_after_the_children_fit() {
    // The child fits at first, so both bars go, and their style bits
    // with them; the child past the edges brings them back.
    let style = WS_HSCROLL | WS_VSCROLL;
    let areas = [(640, 480), (640 - SCROLL_BAR, 480 - SCROLL_BAR)];
    check_mdi_scroll_bars("mdi_scroll", style, (100, 100), (700, 500), areas);
}

#[test]
fn an_mdi_client_with_only_a_vertical_bar_gets_no_horizontal_one() {
    // Windows keeps a flag for each bar the client was made with (Wine
    // sets both bars if the client has either style): the child past the
    // right edge brings no horizontal bar.
    let areas = [(640, 480), (640 - SCROLL_BAR, 480)];
    check_mdi_scroll_bars("mdi_vscroll", WS_VSCROLL, (100, 100), (700, 500), areas);
}

#[test]
fn an_mdi_child_brought_to_the_top_in_a_hidden_frame_is_the_active_one() {
    // As MFC's CMDIChildWnd makes a document's frame while the main
    // frame is still hidden (This Means War!): WM_MDICREATE of a hidden
    // child, ShowWindow(SW_SHOW), which with the frame hidden only sets
    // WS_VISIBLE, then BringWindowToTop. Its SetWindowPos sends the child
    // WM_CHILDACTIVATE, and DefMDIChildProc makes it the client's active
    // child, which WM_MDIGETACTIVE then returns.
    const WS_CHILD: i32 = 0x4000_0000;
    const WM_MDICREATE: i32 = 0x0220;
    const WM_MDIGETACTIVE: i32 = 0x0229;
    const SW_SHOW: i32 = 5;
    const CW_USEDEFAULT: u32 = 0x8000_0000;
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "RegisterClassA",
        "CreateWindowExA",
        "SendMessageA",
        "ShowWindow",
        "BringWindowToTop",
        "DefMDIChildProcA",
    ];
    // The frame, the client and the child at 0, 4 and 8, the active
    // child at 0x0C, the classes' names at 0x10, 0x20 and 0x88, a
    // CLIENTCREATESTRUCT at 0x30, an MDICREATESTRUCTA at 0x38 (its class
    // set by the code, no title, the instance, default places, no style)
    // and a WNDCLASSA at 0x60.
    let mut data = vec![0; 0x90];
    put(&mut data, 0x10, b"Static");
    put(&mut data, 0x20, b"MDICLIENT");
    put(&mut data, 0x88, b"Kid");
    put(&mut data, 0x34, &1u32.to_le_bytes());
    let mdi_create = [
        0,
        0,
        BASE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
    ];
    for (i, v) in mdi_create.iter().enumerate() {
        put(&mut data, 0x38 + 4 * i, &v.to_le_bytes());
    }
    put(&mut data, 0x60 + 16, &BASE.to_le_bytes());
    let program = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let at = |offset: u32| l.at(offset) as i32;
        let mut start = a.create_label();
        a.call(start)?;
        // The child's window procedure.
        a.jmp(f("DefMDIChildProcA"))?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(0x60 + 4)), eax)?;
        a.mov(dword_ptr(l.at(0x60 + 36)), at(0x88))?;
        a.mov(dword_ptr(l.at(0x38)), at(0x88))?;
        a.push(at(0x60))?;
        a.call(f("RegisterClassA"))?;
        a.xor(ebx, ebx)?;
        let instance = BASE as i32;
        // The frame, hidden, and the client in it.
        let frame = [0, at(0x10), 0, WS_POPUP, 0, 0, 640, 480, 0, 0, instance, 0];
        push_args(a, &frame)?;
        a.call(f("CreateWindowExA"))?;
        a.mov(dword_ptr(l.at(0)), eax)?;
        let client = WS_CHILD | WS_VISIBLE;
        let client = [
            0,
            at(0x20),
            0,
            client,
            0,
            0,
            640,
            480,
            0,
            0,
            instance,
            at(0x30),
        ];
        push_args(a, &client)?;
        a.mov(eax, dword_ptr(l.at(0)))?;
        a.mov(dword_ptr(esp + 32), eax)?;
        a.call(f("CreateWindowExA"))?;
        a.mov(dword_ptr(l.at(4)), eax)?;
        // The child, made hidden by the client.
        push_args(a, &[WM_MDICREATE, 0, at(0x38)])?;
        a.push(dword_ptr(l.at(4)))?;
        a.call(f("SendMessageA"))?;
        a.mov(dword_ptr(l.at(8)), eax)?;
        let mut missing = a.create_label();
        for slot in [0, 4, 8] {
            a.cmp(dword_ptr(l.at(slot)), 0)?;
            a.je(missing)?;
        }
        a.or(ebx, 1)?;
        a.push(SW_SHOW)?;
        a.push(dword_ptr(l.at(8)))?;
        a.call(f("ShowWindow"))?;
        a.push(dword_ptr(l.at(8)))?;
        a.call(f("BringWindowToTop"))?;
        push_args(a, &[WM_MDIGETACTIVE, 0, 0])?;
        a.push(dword_ptr(l.at(4)))?;
        a.call(f("SendMessageA"))?;
        a.mov(dword_ptr(l.at(0x0C)), eax)?;
        // Bit 2: the child is the active one.
        a.cmp(eax, dword_ptr(l.at(8)))?;
        a.jne(missing)?;
        a.or(ebx, 2)?;
        a.set_label(&mut missing)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let (code, _) = run("mdi_child_bring_to_top", program);
    assert_eq!(code, 3, "the checks that failed: {:02b}", !code & 3);
}

#[test]
fn wm_mdiactivate_makes_the_child_the_active_one() {
    // The MDI client answers WM_MDIACTIVATE with SetWindowPos(SWP_NOSIZE
    // | SWP_NOMOVE) of the child, whose WM_CHILDACTIVATE makes
    // DefMDIChildProc activate it (Wine's MDIClientWndProc; msg.c's
    // WmSwitchChild, recorded on Windows, has the WM_CHILDACTIVATE).
    const WS_CHILD: i32 = 0x4000_0000;
    const WM_MDICREATE: i32 = 0x0220;
    const WM_MDIACTIVATE: i32 = 0x0222;
    const WM_MDIGETACTIVE: i32 = 0x0229;
    const CW_USEDEFAULT: u32 = 0x8000_0000;
    let kernel32 = ["ExitProcess"];
    let user32 = [
        "RegisterClassA",
        "CreateWindowExA",
        "SendMessageA",
        "DefMDIChildProcA",
    ];
    // The frame, the client and the two children at 0, 4, 8 and 0x0C,
    // the classes' names at 0x10, 0x20 and 0x88, a CLIENTCREATESTRUCT at
    // 0x30, an MDICREATESTRUCTA at 0x38 (its class set by the code, no
    // title, the instance, default places, WS_VISIBLE) and a WNDCLASSA
    // at 0x60.
    let mut data = vec![0; 0x90];
    put(&mut data, 0x10, b"Static");
    put(&mut data, 0x20, b"MDICLIENT");
    put(&mut data, 0x88, b"Kid");
    put(&mut data, 0x34, &1u32.to_le_bytes());
    let mdi_create = [
        0,
        0,
        BASE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        WS_VISIBLE as u32,
    ];
    for (i, v) in mdi_create.iter().enumerate() {
        put(&mut data, 0x38 + 4 * i, &v.to_le_bytes());
    }
    put(&mut data, 0x60 + 16, &BASE.to_le_bytes());
    let program = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        let at = |offset: u32| l.at(offset) as i32;
        let mut start = a.create_label();
        a.call(start)?;
        // The children's window procedure.
        a.jmp(f("DefMDIChildProcA"))?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(0x60 + 4)), eax)?;
        a.mov(dword_ptr(l.at(0x60 + 36)), at(0x88))?;
        a.mov(dword_ptr(l.at(0x38)), at(0x88))?;
        a.push(at(0x60))?;
        a.call(f("RegisterClassA"))?;
        a.xor(ebx, ebx)?;
        let instance = BASE as i32;
        // The frame, shown, and the client in it.
        let frame = [
            0,
            at(0x10),
            0,
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            640,
            480,
            0,
            0,
            instance,
            0,
        ];
        push_args(a, &frame)?;
        a.call(f("CreateWindowExA"))?;
        a.mov(dword_ptr(l.at(0)), eax)?;
        let client = WS_CHILD | WS_VISIBLE;
        let client = [
            0,
            at(0x20),
            0,
            client,
            0,
            0,
            640,
            480,
            0,
            0,
            instance,
            at(0x30),
        ];
        push_args(a, &client)?;
        a.mov(eax, dword_ptr(l.at(0)))?;
        a.mov(dword_ptr(esp + 32), eax)?;
        a.call(f("CreateWindowExA"))?;
        a.mov(dword_ptr(l.at(4)), eax)?;
        // Two children, shown: the second is the active one.
        for slot in [8, 0x0C] {
            push_args(a, &[WM_MDICREATE, 0, at(0x38)])?;
            a.push(dword_ptr(l.at(4)))?;
            a.call(f("SendMessageA"))?;
            a.mov(dword_ptr(l.at(slot)), eax)?;
        }
        let mut missing = a.create_label();
        for slot in [0, 4, 8, 0x0C] {
            a.cmp(dword_ptr(l.at(slot)), 0)?;
            a.je(missing)?;
        }
        push_args(a, &[WM_MDIGETACTIVE, 0, 0])?;
        a.push(dword_ptr(l.at(4)))?;
        a.call(f("SendMessageA"))?;
        // Bit 1: the second child was the active one.
        a.cmp(eax, dword_ptr(l.at(0x0C)))?;
        a.jne(missing)?;
        a.or(ebx, 1)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(8)))?;
        a.push(WM_MDIACTIVATE)?;
        a.push(dword_ptr(l.at(4)))?;
        a.call(f("SendMessageA"))?;
        push_args(a, &[WM_MDIGETACTIVE, 0, 0])?;
        a.push(dword_ptr(l.at(4)))?;
        a.call(f("SendMessageA"))?;
        // Bit 2: WM_MDIACTIVATE made the first one the active one.
        a.cmp(eax, dword_ptr(l.at(8)))?;
        a.jne(missing)?;
        a.or(ebx, 2)?;
        a.set_label(&mut missing)?;
        a.push(ebx)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let (code, _) = run("mdi_activate", program);
    assert_eq!(code, 3, "the checks that failed: {:02b}", !code & 3);
}

#[test]
fn a_state_saved_while_win_exec_waits_resumes_the_wait() {
    // C.EXE writes C0.DAT, works for 300 ms, writes C.DAT and only then
    // gets messages. The state is saved once C0.DAT is there, while the
    // parent waits in WinExec; after a load, WinExec still returns only
    // once C.DAT is there.
    let kernel32 = ["Sleep", "CreateFileA", "CloseHandle", "ExitProcess"];
    let user32 = ["SetTimer", "GetMessageA"];
    // The files' names, then a MSG at 0x20.
    let mut data = b"C0.DAT".to_vec();
    data.resize(0x10, 0);
    data.extend_from_slice(b"C.DAT");
    data.resize(0x40, 0);
    let child = win_program(pe::SUBSYSTEM_GUI, &kernel32, &user32, &data, |a, l, f| {
        for (name, ms) in [(0, 300), (0x10, 0)] {
            push_args(
                a,
                &[l.at(name) as i32, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0],
            )?;
            a.call(f("CreateFileA"))?;
            a.push(eax)?;
            a.call(f("CloseHandle"))?;
            if ms > 0 {
                a.push(ms)?;
                a.call(f("Sleep"))?;
            }
        }
        push_args(a, &[0, 0, 100, 0])?;
        a.call(f("SetTimer"))?;
        push_args(a, &[l.at(0x20) as i32, 0, 0, 0])?;
        a.call(f("GetMessageA"))?;
        a.push(0)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let kernel32 = ["WinExec", "GetFileAttributesA", "Sleep", "ExitProcess"];
    let user32 = ["WaitForInputIdle"];
    let data = child_data(&[(0, "C.EXE"), (0x10, "C.DAT")]);
    let parent = win_program(
        pe::SUBSYSTEM_CONSOLE,
        &kernel32,
        &user32,
        &data,
        |a, l, f| {
            a.xor(ebx, ebx)?;
            push_args(a, &[l.at(0) as i32, 1])?;
            a.call(f("WinExec"))?;
            a.cmp(eax, 33)?;
            bit_if(a, eq, 0)?;
            a.push(l.at(0x10) as i32)?;
            a.call(f("GetFileAttributesA"))?;
            a.cmp(eax, -1)?;
            bit_if(a, ne, 1)?;
            // The child ends before the parent.
            a.push(1000)?;
            a.call(f("Sleep"))?;
            a.push(ebx)?;
            a.call(f("ExitProcess"))?;
            a.int3()
        },
    );
    let dir = scratch(
        "win_exec_idle_state",
        &[("T.EXE", parent), ("C.EXE", child)],
    );
    let mut cpu = Cpu::new(dir.clone());
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    let mut batches = 0;
    while !dir.join("C0.DAT").exists() {
        batches += 1;
        assert!(batches < 400_000, "C.EXE didn't start");
        cpu.bus.start_batch(cpu.bus.clock.icount + 1_000);
        run_batch(&mut cpu, &mut NoHook, false);
    }
    assert!(!dir.join("C.DAT").exists(), "saved too late");
    let state = rust_dos::savestate::machine::save(&cpu);
    assert!(run_to_exit(&mut cpu, 400), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0x3, "before the load");

    fs::remove_file(dir.join("C.DAT")).unwrap();
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    cpu.errorlevel = 0;
    assert!(run_to_exit(&mut cpu, 400), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0x3, "after the load");
}

/// GetLogicalDriveStringsA: asked with no buffer, and then with one a
/// byte too small, it writes nothing and gives the size it needs; asked
/// with exactly that size, it writes the list, which the program writes
/// out with its last NUL. Bit 0 of the exit code: the size was the list's
/// length and one; bit 1: the short buffer was left alone and the size
/// given again.
#[test]
fn get_logical_drive_strings_lists_the_drives_roots() {
    let names: &[&str] = &["GetLogicalDriveStringsA", "GetStdHandle", "WriteFile"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0u8; 0x100];
    data[0x10] = 0xAA;
    let exe = program(BASE, false, imports, &data, |a, l| {
        // The size needed, with no buffer.
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.mov(ebx, eax)?;
        // A buffer one byte short of it.
        a.lea(ecx, dword_ptr(ebx - 1))?;
        a.push(l.at(0x10) as i32)?;
        a.push(ecx)?;
        a.call(l.import(0))?;
        a.cmp(eax, ebx)?;
        a.sete(dl)?;
        a.cmp(byte_ptr(l.at(0x10)), 0xAA)?;
        a.sete(al)?;
        a.and(dl, al)?;
        a.movzx(edi, dl)?;
        // The list, in a buffer of exactly that size.
        a.push(l.at(0x10) as i32)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.mov(esi, eax)?;
        a.lea(ecx, dword_ptr(eax + 1))?;
        a.push(0)?;
        a.push(l.at(0) as i32)?;
        a.push(ecx)?;
        a.push(l.at(0x10) as i32)?;
        a.push(-11)?;
        a.call(l.import(1))?;
        a.push(eax)?;
        a.call(l.import(2))?;
        a.lea(ecx, dword_ptr(esi + 1))?;
        a.cmp(ebx, ecx)?;
        a.sete(al)?;
        a.movzx(eax, al)?;
        a.shl(edi, 1)?;
        a.or(eax, edi)?;
        a.ret()
    });
    let (code, text) = run("logical_drive_strings", exe);
    assert_eq!(code, 3, "{:?}", text);
    let list = text
        .strip_suffix("\0\0")
        .expect("the list ends in two NULs");
    let roots: Vec<&str> = list.split('\0').collect();
    assert!(roots.contains(&"C:\\"), "{:?}", roots);
    assert!(
        roots.iter().all(|r| r.len() == 3 && r.ends_with(":\\")),
        "{:?}",
        roots
    );
}

/// GetVolumeInformationA on C:\, a host folder: it gives "FAT" as the
/// file system, which the program writes out, and 255 as the longest
/// name; with a file system name buffer too small for "FAT" and its NUL
/// it fails with ERROR_INSUFFICIENT_BUFFER. Bit 0 of the exit code: the
/// first call worked; bit 1: the longest name was 255; bit 2: the second
/// call failed with error 122.
#[test]
fn get_volume_information_names_the_file_system() {
    let names: &[&str] = &[
        "GetVolumeInformationA",
        "GetLastError",
        "GetStdHandle",
        "WriteFile",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0u8; 0x100];
    data[0x80..0x83].copy_from_slice(b"C:\\");
    let exe = program(BASE, false, imports, &data, |a, l| {
        // Label (32 bytes), serial, longest name, flags, file system (16).
        let call = |a: &mut CodeAssembler, fs_size: i32| -> Result<(), IcedError> {
            a.push(fs_size)?;
            a.push(l.at(0x40) as i32)?;
            a.push(l.at(0x38) as i32)?;
            a.push(l.at(0x34) as i32)?;
            a.push(l.at(0x30) as i32)?;
            a.push(32)?;
            a.push(l.at(0x10) as i32)?;
            a.push(l.at(0x80) as i32)?;
            a.call(l.import(0))
        };
        call(a, 16)?;
        a.cmp(eax, 0)?;
        a.setne(bl)?;
        a.movzx(edi, bl)?;
        a.cmp(dword_ptr(l.at(0x34)), 255)?;
        a.sete(bl)?;
        a.movzx(ebx, bl)?;
        a.shl(ebx, 1)?;
        a.or(edi, ebx)?;
        // "FAT" to standard output.
        a.push(0)?;
        a.push(l.at(0x50) as i32)?;
        a.push(3)?;
        a.push(l.at(0x40) as i32)?;
        a.push(-11)?;
        a.call(l.import(2))?;
        a.push(eax)?;
        a.call(l.import(3))?;
        // Too small for "FAT" and its NUL.
        call(a, 3)?;
        a.mov(esi, eax)?;
        a.call(l.import(1))?;
        a.cmp(eax, 122)?;
        a.sete(bl)?;
        a.cmp(esi, 0)?;
        a.sete(cl)?;
        a.and(bl, cl)?;
        a.movzx(ebx, bl)?;
        a.shl(ebx, 2)?;
        a.or(edi, ebx)?;
        a.mov(eax, edi)?;
        a.ret()
    });
    let (code, text) = run("volume_information", exe);
    assert_eq!(code, 7, "{:?}", text);
    assert_eq!(text, "FAT");
}

/// GetVolumeInformationA's file system flags, which Storm's CD check in
/// Diablo hashes: Windows 98's CDFS gives FS_UNICODE_STORED_ON_DISK (4)
/// only for a disc with a Joliet tree, so a disc image with only ISO
/// 9660 names in D: has no flags; a folder mounted as a CD in E:, whose
/// long names are the host's, and C:, a host folder, keep theirs. Bit 0
/// of the exit code: D:'s flags are 0; bit 1: its file system is
/// "CDFS"; bit 2: E:'s flags are 4; bit 3: C:'s are 6.
#[test]
fn a_cd_without_joliet_names_has_no_unicode_flag() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetVolumeInformationA"])];
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0, b"C:\\\0");
    put(&mut data, 4, b"D:\\\0");
    put(&mut data, 8, b"E:\\\0");
    let exe = program(BASE, false, imports, &data, |a, l| {
        // The flags of `root` into 0x34, its file system's name into the
        // 16 bytes at 0x40; bit `bit` if the call worked and the flags
        // are `want`.
        let flags = |a: &mut CodeAssembler,
                     root: u32,
                     want: i32,
                     bit: u32|
         -> Result<(), IcedError> {
            a.mov(dword_ptr(l.at(0x34)), 0x7F)?;
            let (out, name) = (l.at(0x34) as i32, l.at(0x40) as i32);
            push_args(a, &[l.at(root) as i32, 0, 0, 0, 0, out, name, 16])?;
            a.call(l.import(0))?;
            a.mov(esi, eax)?;
            a.cmp(dword_ptr(l.at(0x34)), want)?;
            a.sete(al)?;
            a.cmp(esi, 0)?;
            a.setne(cl)?;
            a.and(al, cl)?;
            a.cmp(al, 1)?;
            bit_if_equal(a, bit)
        };
        a.xor(ebx, ebx)?;
        flags(a, 4, 0, 0)?;
        // "CDFS" and its NUL.
        a.cmp(dword_ptr(l.at(0x40)), 0x5346_4443)?;
        a.sete(al)?;
        a.cmp(byte_ptr(l.at(0x44)), 0)?;
        a.sete(cl)?;
        a.and(al, cl)?;
        a.cmp(al, 1)?;
        bit_if_equal(a, 1)?;
        flags(a, 8, 4, 2)?;
        flags(a, 0, 6, 3)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let dir = cdimage::scratch("cd_flags_image");
    let image = cdimage::iso("TESTDISC", &[cdimage::file("HELLO.TXT", b"hello")]);
    fs::write(dir.join("GAME.BIN"), cdimage::mode1_2352(&image)).unwrap();
    let cue = dir.join("GAME.CUE");
    let sheet = "FILE \"GAME.BIN\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n";
    fs::write(&cue, sheet).unwrap();
    let folder = cdimage::scratch("cd_flags_folder");
    fs::write(folder.join("A LONG NAME.TXT"), b"hello").unwrap();
    let mut cpu = Cpu::new(scratch("cd_flags", &[("T.EXE", exe)]));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    let options = rust_dos::disk::MountOptions::default();
    cpu.bus.mount_drive(3, &cue, options, false).unwrap();
    let cd = rust_dos::disk::MountOptions {
        kind: rust_dos::disk::DriveKind::CdRom,
        ..Default::default()
    };
    cpu.bus.mount_drive(4, &folder, cd, false).unwrap();
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0xF, "{:?}", printed(&cpu));
}

/// SetVolumeLabelA, as Diablo's installer checks with it that a drive has
/// a disk in it, the root directory as the label: on the CD in D: it
/// fails with ERROR_ACCESS_DENIED, and on C:, a host folder, with
/// ERROR_INVALID_NAME, since a label holds no "\" or ":". A good label
/// on C: is kept upper-cased, as GetVolumeInformationA then gives it,
/// and NULL takes it away. A bit each in the exit code.
#[test]
fn set_volume_label_fails_on_a_cd_and_labels_a_folder() {
    let names: &[&str] = &["SetVolumeLabelA", "GetLastError", "GetVolumeInformationA"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0, b"C:\\\0");
    put(&mut data, 8, b"D:\\\0");
    put(&mut data, 0x10, b"games\0");
    let exe = program(BASE, false, imports, &data, |a, l| {
        let set = |a: &mut CodeAssembler, root: u32, label: i32| -> Result<(), IcedError> {
            a.push(label)?;
            a.push(l.at(root) as i32)?;
            a.call(l.import(0))
        };
        // Fails with the error `error`: bit `bit`.
        let fails = |a: &mut CodeAssembler, error: i32, bit: u32| -> Result<(), IcedError> {
            a.mov(esi, eax)?;
            a.call(l.import(1))?;
            a.cmp(eax, error)?;
            a.sete(al)?;
            a.cmp(esi, 0)?;
            a.sete(cl)?;
            a.and(al, cl)?;
            a.cmp(al, 1)?;
            bit_if_equal(a, bit)
        };
        // C:'s label into the 32 bytes at 0x40.
        let label = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.mov(byte_ptr(l.at(0x40)), 0x7F)?;
            push_args(a, &[l.at(0) as i32, l.at(0x40) as i32, 32, 0, 0, 0, 0, 0])?;
            a.call(l.import(2))
        };
        a.xor(ebx, ebx)?;
        set(a, 8, l.at(8) as i32)?;
        fails(a, 5, 0)?;
        set(a, 0, l.at(0) as i32)?;
        fails(a, 123, 1)?;
        set(a, 0, l.at(0x10) as i32)?;
        a.cmp(eax, 1)?;
        bit_if_equal(a, 2)?;
        label(a)?;
        // "GAMES" and its NUL.
        a.mov(eax, dword_ptr(l.at(0x40)))?;
        a.xor(eax, 0x454D_4147)?;
        a.movzx(ecx, word_ptr(l.at(0x44)))?;
        a.xor(ecx, 0x53)?;
        a.or(eax, ecx)?;
        bit_if_equal(a, 3)?;
        set(a, 0, 0)?;
        a.cmp(eax, 1)?;
        bit_if_equal(a, 4)?;
        label(a)?;
        a.cmp(byte_ptr(l.at(0x40)), 0)?;
        bit_if_equal(a, 5)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let dir = cdimage::scratch("set_volume_label_cd");
    let image = cdimage::iso("TESTDISC", &[cdimage::file("HELLO.TXT", b"hello")]);
    fs::write(dir.join("GAME.BIN"), cdimage::mode1_2352(&image)).unwrap();
    let cue = dir.join("GAME.CUE");
    let sheet = "FILE \"GAME.BIN\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n";
    fs::write(&cue, sheet).unwrap();
    let mut cpu = Cpu::new(scratch("set_volume_label", &[("T.EXE", exe)]));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.bus
        .mount_drive(3, &cue, rust_dos::disk::MountOptions::default(), false)
        .unwrap();
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0x3F, "{:?}", printed(&cpu));
}

/// The global atom table, as Delphi's VCL uses it when a program
/// starts. Bit 0 of the exit code: a name's atom is a string atom; bit
/// 1: the name in other case gives the same atom; bit 2:
/// GlobalFindAtomA finds it; bit 3: GlobalGetAtomNameA gives the name
/// as it was first added; bit 4: after two deletes it is gone; bit 5:
/// "#123" and MAKEINTATOM(77) are integer atoms.
#[test]
fn global_atoms_count_their_adds_and_deletes() {
    let names: &[&str] = &[
        "GlobalAddAtomA",
        "GlobalFindAtomA",
        "GlobalDeleteAtom",
        "GlobalGetAtomNameA",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0, b"Delphi1234\0");
    put(&mut data, 0x10, b"DELPHI1234\0");
    put(&mut data, 0x20, b"delphi1234\0");
    put(&mut data, 0x30, b"#123\0");
    let exe = program(BASE, false, imports, &data, |a, l| {
        let at = |offset: u32| Arg::I(l.at(offset) as u32);
        a.xor(ebx, ebx)?;
        call_with(a, l.import(0), &[at(0)])?;
        a.mov(esi, eax)?;
        a.cmp(eax, 0xC000)?;
        a.setae(al)?;
        a.movzx(eax, al)?;
        a.or(ebx, eax)?;
        call_with(a, l.import(0), &[at(0x10)])?;
        a.cmp(eax, esi)?;
        check(a, false, 1)?;
        call_with(a, l.import(1), &[at(0x20)])?;
        a.cmp(eax, esi)?;
        check(a, false, 2)?;
        call_with(a, l.import(3), &[Arg::Esi, at(0x80), Arg::I(64)])?;
        a.cmp(eax, 10)?;
        check(a, false, 3)?;
        a.cmp(byte_ptr(l.at(0x84)), b'h' as i32)?;
        a.jne(0)?;
        // Once deleted it is still there, twice it is gone.
        call_with(a, l.import(2), &[Arg::Esi])?;
        call_with(a, l.import(1), &[at(0)])?;
        a.cmp(eax, esi)?;
        a.jne(0)?;
        call_with(a, l.import(2), &[Arg::Esi])?;
        call_with(a, l.import(1), &[at(0)])?;
        a.cmp(eax, 0)?;
        check(a, false, 4)?;
        call_with(a, l.import(0), &[at(0x30)])?;
        a.mov(esi, eax)?;
        call_with(a, l.import(0), &[Arg::I(77)])?;
        a.cmp(eax, 77)?;
        a.sete(al)?;
        a.cmp(esi, 123)?;
        a.sete(cl)?;
        a.and(al, cl)?;
        a.movzx(eax, al)?;
        a.shl(eax, 5)?;
        a.or(ebx, eax)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, text) = run("global_atoms", exe);
    assert_eq!(code, 0x3F, "{:?}", text);
}

/// Calls GetTickCount `n` times in a loop, then ends.
fn poll_loop(n: i32) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.dll", &["GetTickCount", "ExitProcess"])];
    program(BASE, false, imports, &[0; 16], |a, l| {
        let mut top = a.create_label();
        a.mov(esi, n)?;
        a.set_label(&mut top)?;
        a.call(l.import(0))?;
        a.dec(esi)?;
        a.jnz(top)?;
        a.push(0)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

/// The log's lines for the program's calls of GetTickCount, with the
/// trace at `level`.
fn poll_trace(test: &str, level: rust_dos::config::Win32Trace) -> Vec<String> {
    let mut cpu = machine(test, poll_loop(10_000));
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = lines.clone();
    cpu.bus.log_hook = Some(Box::new(move |line: &str| {
        if line.contains("KERNEL32.GetTickCount") {
            log.borrow_mut().push(line.to_string());
        }
    }));
    rust_dos::win32::trace::set_level(&mut cpu, level);
    assert!(run_to_exit(&mut cpu, 2000));
    lines.take()
}

#[test]
fn a_polling_loop_gets_its_first_calls_and_a_count_in_the_log() {
    let lines = poll_trace("trace_collapsed", rust_dos::config::Win32Trace::Collapsed);
    // A few lines in full, and the count of the rest, which the program's
    // end writes if its loop was shorter than a second.
    let (summaries, calls): (Vec<&String>, Vec<&String>) =
        lines.iter().partition(|l| l.contains(" more in "));
    assert!(calls.len() <= 12, "{lines:#?}");
    assert!(calls.iter().all(|l| l.contains("GetTickCount() = ")), "{calls:?}");
    let counted: usize = summaries
        .iter()
        .map(|l| {
            let count = l.split(" x").nth(1).unwrap();
            count.split(' ').next().unwrap().parse::<usize>().unwrap()
        })
        .sum();
    assert_eq!(calls.len() + counted, 10_000, "{lines:#?}");

    let all = poll_trace("trace_all", rust_dos::config::Win32Trace::All);
    assert_eq!(all.len(), 10_000);
    assert!(poll_trace("trace_off", rust_dos::config::Win32Trace::Off).is_empty());
}

/// The checksum both sides of the flat thunk test have.
const THUNK_CHECKSUM: u32 = 0x1234;

/// A 16-bit DLL, TEST16.DLL, as the thunk compiler's 16-bit side would
/// be: its 32-bit to 16-bit thunk data (exported as THK_THUNKDATA16), the
/// table of its two targets, and a DllEntryPoint that calls
/// ThunkConnect16 and keeps what it returned. Target 0 is READ(LPDWORD),
/// which returns the value there in DX:AX and adds 1 to it there; target
/// 1 is FLAG(), which returns what ThunkConnect16 returned.
fn thunk_dll16() -> Vec<u8> {
    use rust_dos_ne as ne;
    let mut b = ne::Builder::new("TEST16", ne::LIBMODULE | ne::SINGLEDATA | ne::PROTMODE);
    b.expected_version(0x0400);
    let kernel = b.import_module("KERNEL");
    let farptr = |offset: u16, target: ne::Target| ne::Relocation {
        source: ne::ADDR_FARPTR,
        additive: false,
        offset,
        target,
    };
    let mut code = vec![
        0x55, // push bp
        0x8B, 0xEC, // mov bp, sp
        0x1E, // push ds
        0x8B, 0x46, 0x0E, // mov ax, [bp+0Eh] (wDS)
        0x8E, 0xD8, // mov ds, ax
        0x1E, 0x6A, 0x30, // push ds:0030h, "TEST16.DLL"
        0x1E, 0x6A, 0x3C, // push ds:003Ch, "T.EXE"
        0xFF, 0x76, 0x10, // push word [bp+10h] (hInst)
        0x66, 0xFF, 0x76, 0x12, // push dword [bp+12h] (dwReason)
        0x1E, 0x6A, 0x00, // push ds:0000h, the thunk data
        0x1E, 0x6A, 0x44, // push ds:0044h, the 32-bit side's name
        0x0E, // push cs
        0x9A, 0xFF, 0xFF, 0x00, 0x00, // call far ThunkConnect16
        0xA3, 0x10, 0x00, // mov [0010h], ax
        0xB8, 0x01, 0x00, // mov ax, 1
        0x1F, // pop ds
        0x5D, // pop bp
        0xCA, 0x10, 0x00, // retf 10h
    ];
    code.resize(0x30, 0x90);
    // READ at 30h.
    code.extend_from_slice(&[
        0x55, 0x8B, 0xEC, // push bp; mov bp, sp
        0xC4, 0x5E, 0x06, // les bx, [bp+6]
        0x26, 0x8B, 0x07, // mov ax, es:[bx]
        0x26, 0x8B, 0x57, 0x02, // mov dx, es:[bx+2]
        0x26, 0xFF, 0x07, // inc word es:[bx]
        0x5D, // pop bp
        0xCA, 0x04, 0x00, // retf 4
    ]);
    code.resize(0x50, 0x90);
    // FLAG at 50h.
    code.extend_from_slice(&[
        0x1E, // push ds
        0xB8, 0xFF, 0xFF, // mov ax, DGROUP
        0x8E, 0xD8, // mov ds, ax
        0xA1, 0x10, 0x00, // mov ax, [0010h]
        0x31, 0xD2, // xor dx, dx
        0x1F, // pop ds
        0xCB, // retf
    ]);
    b.segment(ne::SegmentSpec {
        data: code,
        flags: 0,
        alloc: 0,
        relocations: vec![
            farptr(
                0x1E,
                ne::Target::Ordinal {
                    module: kernel,
                    ordinal: 651,
                },
            ),
            ne::Relocation {
                source: ne::ADDR_SELECTOR,
                additive: false,
                offset: 0x52,
                target: ne::Target::Internal {
                    segment: 2,
                    offset: 0,
                },
            },
        ],
    });
    let mut data = vec![0u8; 0x60];
    data[..4].copy_from_slice(b"LS01");
    data[4..8].copy_from_slice(&THUNK_CHECKSUM.to_le_bytes());
    // The table of targets' 16:16 address, and the table's two.
    for at in [0x08, 0x20, 0x24] {
        data[at..at + 2].copy_from_slice(&[0xFF, 0xFF]);
    }
    data[0x30..0x3B].copy_from_slice(b"TEST16.DLL\0");
    data[0x3C..0x42].copy_from_slice(b"T.EXE\0");
    data[0x44..0x54].copy_from_slice(b"THK_THUNKDATA32\0");
    let internal = |segment: u8, offset: u16| ne::Target::Internal { segment, offset };
    b.segment(ne::SegmentSpec {
        data,
        flags: ne::SEG_DATA,
        alloc: 0x100,
        relocations: vec![
            farptr(0x08, internal(2, 0x20)),
            farptr(0x20, internal(1, 0x30)),
            farptr(0x24, internal(1, 0x50)),
        ],
    });
    b.auto_data(2, 0, 0);
    for (ordinal, name, segment) in [(1, "THK_THUNKDATA16", 2), (2, "DLLENTRYPOINT", 1)] {
        b.entry(
            ordinal,
            ne::Entry::Code {
                segment,
                offset: 0,
                flags: ne::ENTRY_EXPORTED,
                moveable: false,
            },
        );
        b.export(name, ordinal, true);
    }
    b.build()
}

#[test]
fn a_flat_thunk_calls_a_16_bit_dll_with_a_mapped_pointer() {
    // The 32-bit thunk data, the names ThunkConnect32 takes, and a value
    // the 16-bit side reads and changes through a 16:16 pointer to it.
    let mut data = vec![0u8; 0x100];
    data[..4].copy_from_slice(b"LS01");
    data[4..8].copy_from_slice(&THUNK_CHECKSUM.to_le_bytes());
    data[0x0C..0x10].copy_from_slice(b"LB01");
    data[0x1C..0x20].copy_from_slice(&0x24u32.to_le_bytes());
    data[0x20..0x24].copy_from_slice(&0x44u32.to_le_bytes());
    data[0x24..0x64].fill(0xCC);
    data[0x80..0x90].copy_from_slice(b"THK_THUNKDATA16\0");
    data[0xA0..0xAB].copy_from_slice(b"TEST16.DLL\0");
    data[0xB0..0xB6].copy_from_slice(b"T.EXE\0");
    data[0xC0..0xC4].copy_from_slice(&0x1122_3344u32.to_le_bytes());
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &[
            "ThunkConnect32",
            "SMapLS_IP_EBP_8",
            "SUnMapLS_IP_EBP_8",
            "ExitProcess",
        ],
    )];
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut read = a.create_label();
        let mut flag = a.create_label();
        let mut fail = a.create_label();
        // The code ThunkConnect32 writes into the thunk data.
        let qt = l.at(0x24);
        // ThunkConnect32(data, "THK_THUNKDATA16", "TEST16.DLL", "T.EXE",
        // module, DLL_PROCESS_ATTACH).
        a.push(1)?;
        a.push(0)?;
        for at in [0xB0, 0xA0, 0x80, 0] {
            a.push(l.at(at) as i32)?;
        }
        a.call(l.import(0))?;
        a.mov(ebx, 1)?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.push(l.at(0xC0) as i32)?;
        a.call(read)?;
        a.mov(ebx, 2)?;
        a.cmp(eax, 0x1122_3344)?;
        a.jne(fail)?;
        a.mov(ebx, 3)?;
        a.cmp(dword_ptr(l.at(0xC0)), 0x1122_3345)?;
        a.jne(fail)?;
        a.call(flag)?;
        a.mov(ebx, 4)?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(3))?;
        a.int3()?;
        // The thunk compiler's thunks: the target's number in CL kept at
        // EBP - 4, 40h bytes of frame, the arguments pushed below.
        a.set_label(&mut read)?;
        a.mov(cl, 0)?;
        a.push(ebp)?;
        a.mov(ebp, esp)?;
        a.push(ecx)?;
        a.sub(esp, 0x3C)?;
        a.call(l.import(1))?;
        a.push(eax)?;
        a.mov(eax, qt as u32)?;
        a.call(eax)?;
        a.shl(eax, 16)?;
        a.shrd(eax, edx, 16)?;
        a.call(l.import(2))?;
        a.leave()?;
        a.ret_1(4)?;
        a.set_label(&mut flag)?;
        a.mov(cl, 1)?;
        a.push(ebp)?;
        a.mov(ebp, esp)?;
        a.push(ecx)?;
        a.sub(esp, 0x3C)?;
        a.mov(eax, qt as u32)?;
        a.call(eax)?;
        a.shl(eax, 16)?;
        a.shrd(eax, edx, 16)?;
        a.leave()?;
        a.ret()
    });
    let dir = scratch(
        "flat_thunk",
        &[("T.EXE", exe), ("TEST16.DLL", thunk_dll16())],
    );
    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(
        run_to_exit(&mut cpu, 400),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    // The Win16 process the thunks made ended with the program.
    assert!(!cpu.bus.win32.active());
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
}

/// The checksum both sides of the 16-bit to 32-bit thunk test have.
const SL_CHECKSUM: u32 = 0x5678;

/// A 16-bit DLL, TEST16.DLL, with thunk data for both directions, as
/// the thunk compiler would make it: an LS01 block (THK_THUNKDATA16) for
/// the 32-bit program's calls of its three functions, and an SL01 block
/// (THK_SLDATA16) for its own call of the program's target 0. Its
/// DllEntryPoint calls ThunkConnect16 for both. The LS01 targets:
/// 0 is CALLSL(DWORD), which calls SL01 target 0 with that DWORD and
/// returns what it returned; 1 is SELREAD(DWORD flat), which reads the
/// DWORD at `flat` through a selector it bases there (AllocSelector and
/// SetSelectorBase, as GeoSafari Animals' 16-bit add-on does); 2 is
/// DSBASE(), its data segment's base.
fn sl_thunk_dll16() -> Vec<u8> {
    use rust_dos_ne as ne;
    let mut b = ne::Builder::new("TEST16", ne::LIBMODULE | ne::SINGLEDATA | ne::PROTMODE);
    b.expected_version(0x0400);
    let kernel = b.import_module("KERNEL");
    let farptr = |offset: usize, target: ne::Target| ne::Relocation {
        source: ne::ADDR_FARPTR,
        additive: false,
        offset: offset as u16,
        target,
    };
    let internal = |segment: u8, offset: u16| ne::Target::Internal { segment, offset };
    let ordinal = |ordinal: u16| ne::Target::Ordinal {
        module: kernel,
        ordinal,
    };
    let mut code: Vec<u8> = Vec::new();
    let mut relocs = Vec::new();
    // A far address, fixed up when the DLL loads.
    let far = |code: &mut Vec<u8>, relocs: &mut Vec<ne::Relocation>, target: ne::Target| {
        relocs.push(farptr(code.len(), target));
        code.extend_from_slice(&[0xFF, 0xFF, 0x00, 0x00]);
    };
    // DllEntryPoint at 0: ThunkConnect16 for each block, its results at
    // E0h and E2h.
    code.extend_from_slice(&[
        0x55, // push bp
        0x8B, 0xEC, // mov bp, sp
        0x1E, // push ds
        0x8B, 0x46, 0x0E, // mov ax, [bp+0Eh] (wDS)
        0x8E, 0xD8, // mov ds, ax
    ]);
    for (block, name, result) in [(0x00u8, 0xB8u8, 0xE0u8), (0x50, 0xC8, 0xE2)] {
        code.extend_from_slice(&[
            0x1E, 0x68, 0xA0, 0x00, // push ds:00A0h, "TEST16.DLL"
            0x1E, 0x68, 0xB0, 0x00, // push ds:00B0h, "T.EXE"
            0xFF, 0x76, 0x10, // push word [bp+10h] (hInst)
            0x66, 0xFF, 0x76, 0x12, // push dword [bp+12h] (dwReason)
            0x1E, 0x68, block, 0x00, // push ds:block, the thunk data
            0x1E, 0x68, name, 0x00, // push ds:name, the 32-bit side's
            0x0E, // push cs
            0x9A, // call far ThunkConnect16
        ]);
        far(&mut code, &mut relocs, ordinal(651));
        code.extend_from_slice(&[0xA3, result, 0x00]); // mov [result], ax
    }
    code.extend_from_slice(&[
        0xB8, 0x01, 0x00, // mov ax, 1
        0x1F, // pop ds
        0x5D, // pop bp
        0xCA, 0x10, 0x00, // retf 10h
    ]);
    // CALLSL(v) at 60h: the SL01 call of target 0, which takes v off.
    code.resize(0x60, 0x90);
    code.extend_from_slice(&[
        0x55, // push bp
        0x8B, 0xEC, // mov bp, sp
        0x66, 0xFF, 0x76, 0x06, // push dword [bp+6]
        0x9A, // call far target 0's thunk
    ]);
    far(&mut code, &mut relocs, internal(1, 0x90));
    code.extend_from_slice(&[
        0x5D, // pop bp
        0xCA, 0x04, 0x00, // retf 4
    ]);
    // Target 0's thunk at 90h, and the code that goes on to C16ThkSL01
    // at A0h, which C16ThkSL01 may write over: EAX its own address, EDX
    // the thunk data.
    code.resize(0x90, 0x90);
    code.extend_from_slice(&[
        0xB9, 0x00, 0x00, // mov cx, 0 (target 0 times 4)
        0xE9, 0x0A, 0x00, // jmp 00A0h
    ]);
    code.resize(0xA0, 0x90);
    code.extend_from_slice(&[0x66, 0xB8]); // mov eax, 16:16 of 00A0h
    far(&mut code, &mut relocs, internal(1, 0xA0));
    code.extend_from_slice(&[0x66, 0xBA]); // mov edx, 16:16 of the SL01 block
    far(&mut code, &mut relocs, internal(2, 0x50));
    code.push(0xEA); // jmp far C16ThkSL01
    far(&mut code, &mut relocs, ordinal(631));
    // SELREAD(flat) at C0h.
    code.resize(0xC0, 0x90);
    code.extend_from_slice(&[
        0x55, // push bp
        0x8B, 0xEC, // mov bp, sp
        0x1E, // push ds
        0x8C, 0xD8, // mov ax, ds
        0x50, // push ax
        0x9A, // call far AllocSelector
    ]);
    far(&mut code, &mut relocs, ordinal(175));
    code.extend_from_slice(&[
        0x8B, 0xD8, // mov bx, ax
        0x53, // push bx
        0x66, 0xFF, 0x76, 0x06, // push dword [bp+6]
        0x9A, // call far SetSelectorBase
    ]);
    far(&mut code, &mut relocs, ordinal(187));
    code.extend_from_slice(&[
        0x8E, 0xC3, // mov es, bx
        0x26, 0x66, 0xA1, 0x00, 0x00, // mov eax, es:[0]
        0x66, 0x8B, 0xD0, // mov edx, eax
        0x66, 0xC1, 0xEA, 0x10, // shr edx, 16
        0x50, // push ax
        0x52, // push dx
        0x6A, 0x00, // push 0
        0x07, // pop es
        0x53, // push bx
        0x9A, // call far FreeSelector
    ]);
    far(&mut code, &mut relocs, ordinal(176));
    code.extend_from_slice(&[
        0x5A, // pop dx
        0x58, // pop ax
        0x1F, // pop ds
        0x5D, // pop bp
        0xCA, 0x04, 0x00, // retf 4
    ]);
    // DSBASE() at 100h.
    code.resize(0x100, 0x90);
    code.push(0xB8); // mov ax, the data segment's selector
    let selector = code.len();
    code.extend_from_slice(&[
        0xFF, 0xFF, // (fixed up)
        0x50, // push ax
        0x9A, // call far GetSelectorBase
    ]);
    far(&mut code, &mut relocs, ordinal(186));
    code.push(0xCB); // retf
    relocs.push(ne::Relocation {
        source: ne::ADDR_SELECTOR,
        additive: false,
        offset: selector as u16,
        target: internal(2, 0),
    });
    b.segment(ne::SegmentSpec {
        data: code,
        flags: 0,
        alloc: 0,
        relocations: relocs,
    });
    let mut data = vec![0u8; 0x100];
    data[..4].copy_from_slice(b"LS01");
    data[4..8].copy_from_slice(&THUNK_CHECKSUM.to_le_bytes());
    data[0x50..0x54].copy_from_slice(b"SL01");
    data[0x54..0x58].copy_from_slice(&SL_CHECKSUM.to_le_bytes());
    // Target 0's bytes of arguments and error value.
    data[0x90..0x94].copy_from_slice(&4u32.to_le_bytes());
    data[0x94..0x98].copy_from_slice(&0xE000_0001u32.to_le_bytes());
    for at in [0x08, 0x40, 0x44, 0x48, 0x78] {
        data[at..at + 2].copy_from_slice(&[0xFF, 0xFF]);
    }
    data[0xA0..0xAB].copy_from_slice(b"TEST16.DLL\0");
    data[0xB0..0xB6].copy_from_slice(b"T.EXE\0");
    data[0xB8..0xC8].copy_from_slice(b"THK_THUNKDATA32\0");
    data[0xC8..0xD5].copy_from_slice(b"THK_SLDATA32\0");
    b.segment(ne::SegmentSpec {
        data,
        flags: ne::SEG_DATA,
        alloc: 0x100,
        relocations: vec![
            // The LS01 block's table of targets, and the table's three.
            farptr(0x08, internal(2, 0x40)),
            farptr(0x40, internal(1, 0x60)),
            farptr(0x44, internal(1, 0xC0)),
            farptr(0x48, internal(1, 0x100)),
            // The SL01 block's API database.
            farptr(0x78, internal(2, 0x90)),
        ],
    });
    b.auto_data(2, 0, 0);
    for (ordinal, name, segment, offset) in [
        (1, "THK_THUNKDATA16", 2, 0),
        (2, "DLLENTRYPOINT", 1, 0),
        (3, "THK_SLDATA16", 2, 0x50),
    ] {
        b.entry(
            ordinal,
            ne::Entry::Code {
                segment,
                offset,
                flags: ne::ENTRY_EXPORTED,
                moveable: false,
            },
        );
        b.export(name, ordinal, true);
    }
    b.build()
}

/// Target 0 of the 16-bit to 32-bit thunk test, as Windows 98 calls a
/// 16-bit to 32-bit thunk's target: EBX at the copy of the 16-bit stack,
/// its argument at +16h. It returns the argument plus 1, or, given 0,
/// what SELREAD (`ls1`) reads at the program's value, a nested call. AX
/// and DX go back as DX:AX. It counts down first, so that a state can be
/// saved while it runs.
fn target0(a: &mut CodeAssembler, l: &Layout, ls1: CodeLabel) -> Result<(), IcedError> {
    let mut plain = a.create_label();
    let mut back = a.create_label();
    let mut count = a.create_label();
    a.mov(ecx, 20_000)?;
    a.set_label(&mut count)?;
    a.dec(ecx)?;
    a.jne(count)?;
    a.mov(eax, dword_ptr(ebx + 0x16))?;
    a.test(eax, eax)?;
    a.jne(plain)?;
    a.push(l.at(0xC0) as i32)?;
    a.call(ls1)?;
    a.jmp(back)?;
    a.set_label(&mut plain)?;
    a.inc(eax)?;
    a.set_label(&mut back)?;
    a.mov(edx, eax)?;
    a.shr(edx, 16)?;
    a.ret()
}

/// The 16-bit to 32-bit thunk test's machine, with its log, loaded with
/// the Win32 side: it joins both of TEST16.DLL's blocks, then calls its
/// three functions through the LS01 thunk, and exits with the number of
/// the first check that failed, or 0.
fn sl_thunk_machine(test: &str) -> (Box<Cpu>, std::rc::Rc<std::cell::RefCell<Vec<String>>>) {
    use std::cell::RefCell;
    use std::rc::Rc;
    // 0: the LS01 block, as in the LS01 test. 80h to C0h: the names and
    // a value the 16-bit side reads through its own selector. 100h: the
    // SL01 block, whose +20h leads from the name ThunkConnect32 gets
    // (150h) back to the table of targets (140h), where Windows 98
    // looks for them.
    let mut data = vec![0u8; 0x200];
    data[..4].copy_from_slice(b"LS01");
    data[4..8].copy_from_slice(&THUNK_CHECKSUM.to_le_bytes());
    data[0x0C..0x10].copy_from_slice(b"LB01");
    data[0x1C..0x20].copy_from_slice(&0x24u32.to_le_bytes());
    data[0x20..0x24].copy_from_slice(&0x44u32.to_le_bytes());
    data[0x24..0x64].fill(0xCC);
    data[0x80..0x90].copy_from_slice(b"THK_THUNKDATA16\0");
    data[0xA0..0xAB].copy_from_slice(b"TEST16.DLL\0");
    data[0xB0..0xB6].copy_from_slice(b"T.EXE\0");
    data[0xC0..0xC4].copy_from_slice(&0x1122_3344u32.to_le_bytes());
    data[0x100..0x104].copy_from_slice(b"SL01");
    data[0x104..0x108].copy_from_slice(&SL_CHECKSUM.to_le_bytes());
    data[0x110..0x114].copy_from_slice(b"LB01");
    data[0x120..0x124].copy_from_slice(&(-0x10i32).to_le_bytes());
    data[0x150..0x15D].copy_from_slice(b"THK_SLDATA16\0");
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &["ThunkConnect32", "VirtualAlloc", "ExitProcess"],
    )];
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut ls0 = a.create_label();
        let mut ls1 = a.create_label();
        let mut ls2 = a.create_label();
        let mut fail = a.create_label();
        let mut table = a.create_label();
        let qt = l.at(0x24);
        let connect = |a: &mut CodeAssembler, block: u32, name: u32| {
            // ThunkConnect32(data, name, "TEST16.DLL", "T.EXE", module,
            // DLL_PROCESS_ATTACH).
            a.push(1)?;
            a.push(0)?;
            for at in [0xB0, 0xA0, name, block] {
                a.push(l.at(at) as i32)?;
            }
            a.call(l.import(0))
        };
        connect(a, 0, 0x80)?;
        a.mov(ebx, 1)?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        // Target 0's address, which the CALL past it pushes, goes in the
        // table.
        a.call(table)?;
        target0(a, l, ls1)?;
        a.set_label(&mut table)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(0x140)), eax)?;
        connect(a, 0x100, 0x150)?;
        a.mov(ebx, 2)?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        // A 16-bit to 32-bit call: the target adds 1 to its argument.
        a.push(0x1122_3344)?;
        a.call(ls0)?;
        a.mov(ebx, 3)?;
        a.cmp(eax, 0x1122_3345)?;
        a.jne(fail)?;
        // The 16-bit side reads the program's memory through a selector
        // it bases there.
        a.push(l.at(0xC0) as i32)?;
        a.call(ls1)?;
        a.mov(ebx, 4)?;
        a.cmp(eax, 0x1122_3344)?;
        a.jne(fail)?;
        // Nested: the target, given 0, calls SELREAD itself.
        a.push(0)?;
        a.call(ls0)?;
        a.mov(ebx, 5)?;
        a.cmp(eax, 0x1122_3344)?;
        a.jne(fail)?;
        // An address that is both the Win16 side's and the program's:
        // the 16-bit side reads its own data there (the LS01 block), and
        // the emulator says that it chose it.
        a.call(ls2)?;
        a.mov(esi, eax)?;
        a.push(4)?; // PAGE_READWRITE
        a.push(0x3000)?; // MEM_COMMIT | MEM_RESERVE
        a.push(0x1000)?;
        a.mov(eax, esi)?;
        a.and(eax, !0xFFF)?;
        a.push(eax)?;
        a.call(l.import(1))?;
        a.mov(ebx, 6)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.mov(dword_ptr(esi), 0xDEAD_BEEFu32 as i32)?;
        a.push(esi)?;
        a.call(ls1)?;
        a.mov(ebx, 7)?;
        a.cmp(eax, 0x3130_534C)?;
        a.jne(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(2))?;
        a.int3()?;
        // The thunk compiler's thunks, as in the LS01 test.
        for (label, n, args) in [(&mut ls0, 0u32, 4u32), (&mut ls1, 1, 4), (&mut ls2, 2, 0)] {
            a.set_label(label)?;
            a.mov(cl, n as i32)?;
            a.push(ebp)?;
            a.mov(ebp, esp)?;
            a.push(ecx)?;
            a.sub(esp, 0x3C)?;
            if args != 0 {
                a.push(dword_ptr(ebp + 8))?;
            }
            a.mov(eax, qt as u32)?;
            a.call(eax)?;
            a.shl(eax, 16)?;
            a.shrd(eax, edx, 16)?;
            a.leave()?;
            if args != 0 {
                a.ret_1(args)?;
            } else {
                a.ret()?;
            }
        }
        Ok(())
    });
    let dir = scratch(test, &[("T.EXE", exe), ("TEST16.DLL", sl_thunk_dll16())]);
    let mut cpu = Cpu::new(dir);
    let log = Rc::new(RefCell::new(Vec::new()));
    let lines = log.clone();
    cpu.bus.log_hook = Some(Box::new(move |line: &str| {
        lines.borrow_mut().push(line.to_string())
    }));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    (cpu, log)
}

/// Run the 16-bit to 32-bit thunk test: its exit code, log and output.
fn run_sl_thunk_test(test: &str) -> (u8, Vec<String>, String) {
    let (mut cpu, log) = sl_thunk_machine(test);
    assert!(
        run_to_exit(&mut cpu, 400),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    let lines = log.borrow().clone();
    (cpu.errorlevel, lines, printed(&cpu))
}

#[test]
fn a_state_saved_while_16_bit_code_calls_32_bit_code_goes_on() {
    let (mut cpu, log) = sl_thunk_machine("flat_thunk_sl01_state");
    // Run until the first 32-bit target runs, with the client task
    // waiting for it.
    let mut steps = 0;
    while cpu.bus.win32.win16.backs.is_empty() {
        steps += 1;
        assert!(steps < 200_000, "{:#?}", log.borrow());
        cpu.bus.start_batch(cpu.bus.clock.icount + 100);
        assert_ne!(
            run_batch(&mut cpu, &mut NoHook, false),
            StopReason::ShellReloaded,
            "{:#?}",
            log.borrow()
        );
    }
    let state = rust_dos::savestate::machine::save(&cpu);
    assert!(run_to_exit(&mut cpu, 400), "{:#?}", log.borrow());
    assert_eq!(cpu.errorlevel, 0, "{:#?}", log.borrow());
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert_eq!(cpu.bus.win32.win16.backs.len(), 1);
    assert!(run_to_exit(&mut cpu, 400), "{:#?}", log.borrow());
    assert_eq!(cpu.errorlevel, 0, "{:#?}", log.borrow());
}

#[test]
fn a_flat_thunk_calls_32_bit_code_from_a_16_bit_dll() {
    let (exit, log, printed) = run_sl_thunk_test("flat_thunk_sl01");
    assert_eq!(exit, 0, "{printed}\n{log:#?}");
    // The address both sides have is read from the Win16 side, and the
    // emulator says so.
    assert!(
        log.iter().any(|l| l.contains("both the Win16 process's")),
        "{log:#?}"
    );
}

#[test]
fn ft_thunk_calls_a_16_bit_dll_with_the_pointers_its_mask_names_mapped() {
    // The thunk data as in the QT_Thunk test: ThunkConnect32 writes the
    // code that goes on to FT_Prolog at 44h. The value the 16-bit side
    // reads and changes is at C0h; the stack pointer is kept at D0h.
    let mut data = vec![0u8; 0x100];
    data[..4].copy_from_slice(b"LS01");
    data[4..8].copy_from_slice(&THUNK_CHECKSUM.to_le_bytes());
    data[0x0C..0x10].copy_from_slice(b"LB01");
    data[0x1C..0x20].copy_from_slice(&0x24u32.to_le_bytes());
    data[0x20..0x24].copy_from_slice(&0x44u32.to_le_bytes());
    data[0x24..0x64].fill(0xCC);
    data[0x80..0x90].copy_from_slice(b"THK_THUNKDATA16\0");
    data[0xA0..0xAB].copy_from_slice(b"TEST16.DLL\0");
    data[0xB0..0xB6].copy_from_slice(b"T.EXE\0");
    data[0xC0..0xC4].copy_from_slice(&0x1122_3344u32.to_le_bytes());
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &["ThunkConnect32", "FT_Thunk", "FT_Exit4", "ExitProcess"],
    )];
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut read = a.create_label();
        let mut fail = a.create_label();
        let ft = l.at(0x44);
        a.push(1)?;
        a.push(0)?;
        for at in [0xB0, 0xA0, 0x80, 0] {
            a.push(l.at(at) as i32)?;
        }
        a.call(l.import(0))?;
        a.mov(ebx, 1)?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        // READ(&value) through the thunk, with registers FT_ExitN is to
        // give back as they were.
        a.mov(ebx, 0x3131)?;
        a.mov(esi, 0x5151)?;
        a.mov(edi, 0x7171)?;
        a.mov(dword_ptr(l.at(0xD0)), esp)?;
        a.push(l.at(0xC0) as i32)?;
        a.call(read)?;
        a.mov(ecx, ebx)?;
        a.mov(ebx, 2)?;
        a.cmp(eax, 0x1122_3344)?;
        a.jne(fail)?;
        // The 16-bit side added 1 to the thunk's copy through the mapped
        // pointer, and the thunk copied it back.
        a.mov(ebx, 3)?;
        a.cmp(dword_ptr(l.at(0xC0)), 0x1122_3345)?;
        a.jne(fail)?;
        a.mov(ebx, 4)?;
        a.cmp(ecx, 0x3131)?;
        a.jne(fail)?;
        a.mov(ebx, 5)?;
        a.cmp(esi, 0x5151)?;
        a.jne(fail)?;
        a.mov(ebx, 6)?;
        a.cmp(edi, 0x7171)?;
        a.jne(fail)?;
        // FT_Exit4 took the argument off.
        a.mov(ebx, 7)?;
        a.cmp(esp, dword_ptr(l.at(0xD0)))?;
        a.jne(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(3))?;
        a.int3()?;
        // The thunk compiler's FT thunk for READ(LPDWORD): target 0 in CL,
        // one DWORD of arguments and the error value -1 in CH. Below the
        // frame FT_Prolog makes, a copy of the DWORD, then the pointer to
        // it, which bit 0 of the mask at EBP - 14h names.
        a.set_label(&mut read)?;
        a.mov(cx, 0x0700)?;
        a.mov(eax, ft as u32)?;
        a.call(eax)?;
        a.sub(esp, 4)?;
        a.mov(eax, dword_ptr(ebp + 8))?;
        a.mov(eax, dword_ptr(eax))?;
        a.mov(dword_ptr(esp), eax)?;
        a.push(esp)?;
        a.or(dword_ptr(ebp - 0x14), 1)?;
        a.call(l.import(1))?;
        a.shl(eax, 16)?;
        a.shrd(eax, edx, 16)?;
        a.mov(ebx, eax)?;
        // The function took the pointer off: the copy is at ESP.
        a.mov(eax, dword_ptr(esp))?;
        a.mov(ecx, dword_ptr(ebp + 8))?;
        a.mov(dword_ptr(ecx), eax)?;
        a.jmp(l.import(2))
    });
    let dir = scratch("ft_thunk", &[("T.EXE", exe), ("TEST16.DLL", thunk_dll16())]);
    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(
        run_to_exit(&mut cpu, 400),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
}

#[test]
fn an_exception_in_an_ft_thunk_returns_its_error_value() {
    // A thunk faults after FT_Prolog: its frame's handler unwinds and
    // returns the error value CH names to the thunk's caller, the
    // arguments taken off and the caller's registers back.
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["FT_Prolog", "ExitProcess"])];
    let data = vec![0u8; 0x20];
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut thunk = a.create_label();
        let mut fail = a.create_label();
        a.mov(ebx, 0x3131)?;
        a.mov(esi, 0x5151)?;
        a.mov(edi, 0x7171)?;
        a.mov(dword_ptr(l.at(0x10)), esp)?;
        // Two DWORDs of arguments; the caller's EAX as the error value.
        a.push(1)?;
        a.push(2)?;
        a.mov(eax, 0x2468)?;
        a.call(thunk)?;
        a.mov(ecx, ebx)?;
        a.mov(ebx, 1)?;
        a.cmp(eax, 0x2468)?;
        a.jne(fail)?;
        a.mov(ebx, 2)?;
        a.cmp(esp, dword_ptr(l.at(0x10)))?;
        a.jne(fail)?;
        a.mov(ebx, 3)?;
        a.cmp(ecx, 0x3131)?;
        a.jne(fail)?;
        a.mov(ebx, 4)?;
        a.cmp(esi, 0x5151)?;
        a.jne(fail)?;
        a.mov(ebx, 5)?;
        a.cmp(edi, 0x7171)?;
        a.jne(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()?;
        a.set_label(&mut thunk)?;
        a.mov(cx, 0x0A00)?;
        a.xor(edx, edx)?;
        a.call(l.import(0))?;
        a.xor(ebx, ebx)?;
        a.mov(esi, ebx)?;
        a.mov(edi, ebx)?;
        a.mov(eax, dword_ptr(ebx))?;
        a.int3()
    });
    let dir = scratch("ft_thunk_fault", &[("T.EXE", exe)]);
    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(
        run_to_exit(&mut cpu, 400),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
}

#[test]
fn kernel32_has_windows_98s_ordinals_and_loads_16_bit_dlls() {
    // KERNEL32's functions by Windows 98's ordinals: #35 LoadLibrary16,
    // #36 FreeLibrary16, #37 GetProcAddress16 and #1 VxDCall0, which have
    // no names there.
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &[
            "#35",
            "#36",
            "#37",
            "#1",
            "GetModuleHandleA",
            "GetProcAddress",
            "QT_Thunk",
            "ExitProcess",
        ],
    )];
    let mut data = vec![0u8; 0x100];
    data[..12].copy_from_slice(b"KRNL386.EXE\0");
    data[0x10..0x1B].copy_from_slice(b"GETVERSION\0");
    data[0x20..0x29].copy_from_slice(b"KERNEL32\0");
    data[0x30..0x3B].copy_from_slice(b"GetVersion\0");
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut fail = a.create_label();
        // GetProcAddress(KERNEL32, ordinal) is the function the program
        // imported by that ordinal, and ordinal 476 is GetVersion.
        a.push(l.at(0x20) as i32)?;
        a.call(l.import(4))?;
        a.mov(esi, eax)?;
        for (step, ordinal, slot) in [(1, 1, 3), (2, 35, 0), (3, 37, 2)] {
            a.push(ordinal)?;
            a.push(esi)?;
            a.call(l.import(5))?;
            a.mov(ebx, step)?;
            a.cmp(eax, l.import(slot))?;
            a.jne(fail)?;
        }
        a.push(l.at(0x30) as i32)?;
        a.push(esi)?;
        a.call(l.import(5))?;
        a.mov(edi, eax)?;
        a.push(476)?;
        a.push(esi)?;
        a.call(l.import(5))?;
        a.mov(ebx, 4)?;
        a.test(edi, edi)?;
        a.je(fail)?;
        a.cmp(eax, edi)?;
        a.jne(fail)?;
        // LoadLibrary16("KRNL386.EXE"), an instance (32 or more).
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.mov(ebx, 5)?;
        a.cmp(eax, 32)?;
        a.jb(fail)?;
        a.mov(esi, eax)?;
        // GetProcAddress16(it, "GETVERSION"), a 16:16 address.
        a.push(l.at(0x10) as i32)?;
        a.push(esi)?;
        a.call(l.import(2))?;
        a.mov(ebx, 6)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        // Called through QT_Thunk: Windows 95's version, 3.95, in AX.
        a.push(ebp)?;
        a.mov(ebp, esp)?;
        a.sub(esp, 0x40)?;
        a.mov(edx, eax)?;
        a.call(l.import(6))?;
        a.leave()?;
        a.mov(ebx, 7)?;
        a.cmp(ax, 0x5F03)?;
        a.jne(fail)?;
        a.push(esi)?;
        a.call(l.import(1))?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(7))?;
        a.int3()
    });
    let (code, text) = run("kernel32_ordinals", exe);
    assert_eq!(code, 0, "{}", text);
}

#[test]
fn built_in_dlls_export_windows_98_ses_ordinals() {
    // GetProcAddress by Windows 98 SE's ordinal finds the function it
    // finds by name: KERNEL32's GetStartupInfoA (441), GetStartupInfoW
    // (442), FT_Thunk (268) and FT_Exit8 (266, the FT_Exits go in the
    // order of their names), DirectX 6.1's DDRAW and DINPUT, and
    // SHELL32's #179, which Windows 98 exports by ordinal only. Imports
    // by ordinal bind to the same functions.
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.DLL",
            &["LoadLibraryA", "GetProcAddress", "ExitProcess", "#441", "#268"],
        ),
        ("DDRAW.DLL", &["#8"]),
    ];
    let strings: &[(u32, &[u8])] = &[
        (0x00, b"KERNEL32.DLL"),
        (0x10, b"DDRAW.DLL"),
        (0x20, b"DINPUT.DLL"),
        (0x30, b"SHELL32.DLL"),
        (0x40, b"GetStartupInfoA"),
        (0x60, b"GetStartupInfoW"),
        (0x80, b"DirectDrawCreate"),
        (0xA0, b"DirectDrawEnumerateA"),
        (0xC0, b"DllCanUnloadNow"),
        (0xE0, b"SHGetNewLinkInfoA"),
        (0x100, b"FT_Thunk"),
        (0x110, b"FT_Exit8"),
    ];
    let mut data = vec![0u8; 0x120];
    for (at, s) in strings {
        data[*at as usize..*at as usize + s.len()].copy_from_slice(s);
    }
    // The DLL, the ordinal and the name, and an import that is the same
    // function.
    let checks: &[(u32, i32, u32, Option<usize>)] = &[
        (0x00, 441, 0x40, Some(3)),
        (0x00, 442, 0x60, None),
        (0x00, 268, 0x100, Some(4)),
        (0x00, 266, 0x110, None),
        (0x10, 8, 0x80, Some(5)),
        (0x10, 10, 0xA0, None),
        (0x10, 14, 0xC0, None),
        (0x20, 3, 0xC0, None),
        (0x30, 179, 0xE0, None),
    ];
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut fail = a.create_label();
        for (step, &(dll, ordinal, name, import)) in checks.iter().enumerate() {
            a.push(l.at(dll) as i32)?;
            a.call(l.import(0))?;
            a.mov(esi, eax)?;
            a.push(ordinal)?;
            a.push(esi)?;
            a.call(l.import(1))?;
            a.mov(edi, eax)?;
            a.push(l.at(name) as i32)?;
            a.push(esi)?;
            a.call(l.import(1))?;
            a.mov(ebx, 2 * step as i32 + 1)?;
            a.test(edi, edi)?;
            a.je(fail)?;
            a.cmp(eax, edi)?;
            a.jne(fail)?;
            if let Some(slot) = import {
                a.mov(ebx, 2 * step as i32 + 2)?;
                a.cmp(eax, l.import(slot))?;
                a.jne(fail)?;
            }
        }
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(2))?;
        a.int3()
    });
    let (code, text) = run("win98_ordinals", exe);
    assert_eq!(code, 0, "{}", text);
}

#[test]
fn wow32_calls_16_bit_functions_and_maps_their_pointers() {
    // KRNL386's GetVersion, called with WOWCallback16 and
    // WOWCallback16Ex, as SafeDisc's loader calls into KRNL386, and its
    // lstrcmp, whose two arguments WOWCallback16Ex passes in order; and a
    // pointer MapLS made, which WOWGetVDMPointer takes back to memory of
    // the program's.
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["#35", "#37", "MapLS", "ExitProcess"]),
        (
            "WOW32.DLL",
            &["WOWCallback16", "WOWCallback16Ex", "WOWGetVDMPointer"],
        ),
    ];
    let mut data = vec![0u8; 0x100];
    data[..12].copy_from_slice(b"KRNL386.EXE\0");
    data[0x10..0x1B].copy_from_slice(b"GETVERSION\0");
    data[0x40..0x44].copy_from_slice(&0x1234_5678u32.to_le_bytes());
    data[0x60..0x64].copy_from_slice(b"a\0b\0");
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut fail = a.create_label();
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.mov(ebx, 1)?;
        a.cmp(eax, 32)?;
        a.jb(fail)?;
        a.mov(edi, eax)?;
        a.push(l.at(0x10) as i32)?;
        a.push(eax)?;
        a.call(l.import(1))?;
        a.mov(ebx, 2)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.mov(esi, eax)?;
        // WOWCallback16(GetVersion, 0): 3.95 in AX.
        a.push(0)?;
        a.push(esi)?;
        a.call(l.import(4))?;
        a.mov(ebx, 3)?;
        a.cmp(ax, 0x5F03)?;
        a.jne(fail)?;
        // WOWCallback16Ex(GetVersion, WCB16_PASCAL, 0, NULL, &result).
        a.push(l.at(0x30) as i32)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(l.import(5))?;
        a.mov(ebx, 4)?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.mov(ebx, 5)?;
        a.cmp(word_ptr(l.at(0x30)), 0x5F03)?;
        a.jne(fail)?;
        // WOWCallback16Ex(lstrcmp, WCB16_PASCAL, 8, arguments, &result)
        // with the arguments as they are on the 16-bit stack, the last
        // first: lstrcmp("a", "b") is -1, and 1 with them the other way.
        a.push(l.at(0x60) as i32)?;
        a.call(l.import(2))?;
        a.mov(dword_ptr(l.at(0x74)), eax)?;
        a.push(l.at(0x62) as i32)?;
        a.call(l.import(2))?;
        a.mov(dword_ptr(l.at(0x70)), eax)?;
        a.push(87)?;
        a.push(edi)?;
        a.call(l.import(1))?;
        a.mov(ebx, 7)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.push(l.at(0x30) as i32)?;
        a.push(l.at(0x70) as i32)?;
        a.push(8)?;
        a.push(0)?;
        a.push(eax)?;
        a.call(l.import(5))?;
        a.mov(ebx, 8)?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.cmp(word_ptr(l.at(0x30)), 0xFFFF)?;
        a.jne(fail)?;
        // WOWGetVDMPointer(MapLS(&value), 4, TRUE) sees the value.
        a.push(l.at(0x40) as i32)?;
        a.call(l.import(2))?;
        a.push(1)?;
        a.push(4)?;
        a.push(eax)?;
        a.call(l.import(6))?;
        a.mov(ebx, 6)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.cmp(dword_ptr(eax), 0x1234_5678)?;
        a.jne(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(3))?;
        a.int3()
    });
    let (code, text) = run("wow32", exe);
    assert_eq!(code, 0, "{}", text);
}

/// An SRB_ExecSCSICmd for WNASPI32: READ(10) of sector `lba` into a
/// 2048-byte buffer on adapter 0, target 0, with 14 bytes of sense data.
fn read10_srb(lba: u32) -> [u8; 0x50] {
    let mut srb = [0u8; 0x50];
    srb[0] = 0x02;
    srb[3] = 0x08;
    srb[12..16].copy_from_slice(&2048u32.to_le_bytes());
    srb[20] = 14;
    srb[21] = 10;
    srb[48] = 0x28;
    srb[50..54].copy_from_slice(&lba.to_be_bytes());
    srb[56] = 1;
    srb
}

#[test]
fn wnaspi32_runs_scsi_commands_on_the_cd_rom_drive() {
    // A disc whose sector after the file system is mastered as copy
    // protections do: an EDC that doesn't match its data.
    let dir = cdimage::scratch("wnaspi32_disc");
    let mut image = cdimage::iso("TESTDISC", &[cdimage::file("HELLO.TXT", b"hello")]);
    let bad = (image.len() / 2048) as u32;
    image.extend(vec![0x55; 2 * 2048]);
    let mut raw = cdimage::mode1_2352(&image);
    let at = bad as usize * 2352 + 2064;
    raw[at..at + 4].copy_from_slice(&[0x55; 4]);
    fs::write(dir.join("GAME.BIN"), raw).unwrap();
    let cue = dir.join("GAME.CUE");
    let sheet = "FILE \"GAME.BIN\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n";
    fs::write(&cue, sheet).unwrap();

    let imports: &[(&str, &[&str])] = &[
        (
            "WNASPI32.DLL",
            &["GetASPI32SupportInfo", "SendASPI32Command"],
        ),
        ("KERNEL32.DLL", &["ExitProcess"]),
    ];
    let mut data = vec![0u8; 0xA00];
    // SC_GET_DEV_TYPE of target 0, two READ(10)s, SC_HA_INQUIRY.
    data[0] = 0x01;
    data[0x40..0x90].copy_from_slice(&read10_srb(16));
    data[0x100..0x150].copy_from_slice(&read10_srb(bad));
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut fail = a.create_label();
        // One adapter, SS_COMP.
        a.call(l.import(0))?;
        a.mov(ebx, 1)?;
        a.cmp(eax, 0x0101)?;
        a.jne(fail)?;
        // Target 0 is a CD-ROM drive.
        a.push(l.at(0) as i32)?;
        a.call(l.import(1))?;
        a.add(esp, 4)?;
        a.mov(ebx, 2)?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.cmp(byte_ptr(l.at(10)), 5)?;
        a.jne(fail)?;
        // READ(10) of the primary volume descriptor: pending, as Windows
        // 98's WNASPI32 returns without an event, and done.
        a.mov(dword_ptr(l.at(0x50)), l.at(0x200) as i32)?;
        a.push(l.at(0x40) as i32)?;
        a.call(l.import(1))?;
        a.add(esp, 4)?;
        a.mov(ebx, 3)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.cmp(byte_ptr(l.at(0x41)), 1)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(0x201)), 0x3030_4443)?;
        a.jne(fail)?;
        // The unreadable sector: SS_ERR, CHECK CONDITION, and the drive's
        // MEDIUM ERROR, UNRECOVERED READ ERROR in the sense data.
        a.mov(dword_ptr(l.at(0x110)), l.at(0x200) as i32)?;
        a.push(l.at(0x100) as i32)?;
        a.call(l.import(1))?;
        a.add(esp, 4)?;
        a.mov(ebx, 4)?;
        a.cmp(byte_ptr(l.at(0x101)), 4)?;
        a.jne(fail)?;
        a.cmp(byte_ptr(l.at(0x100 + 23)), 2)?;
        a.jne(fail)?;
        a.cmp(byte_ptr(l.at(0x100 + 64 + 2)), 3)?;
        a.jne(fail)?;
        a.cmp(byte_ptr(l.at(0x100 + 64 + 12)), 0x11)?;
        a.jne(fail)?;
        // SC_HA_INQUIRY: one adapter, ASPI for WIN32.
        a.push(l.at(0x180) as i32)?;
        a.call(l.import(1))?;
        a.add(esp, 4)?;
        a.mov(ebx, 5)?;
        a.cmp(eax, 1)?;
        a.jne(fail)?;
        a.cmp(byte_ptr(l.at(0x188)), 1)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(0x18A)), 0x4950_5341)?;
        a.jne(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(2))?;
        a.int3()
    });
    let mut cpu = machine("wnaspi32", exe);
    cpu.bus
        .mount_drive(3, &cue, rust_dos::disk::MountOptions::default(), false)
        .unwrap();
    assert!(
        run_to_exit(&mut cpu, 200),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
}

#[test]
fn wnaspi32_completes_event_requests_for_accepted_and_rejected_targets() {
    // A READ(10) with SRB_EVENT_NOTIFY on the CD-ROM drive returns
    // SS_PENDING with its block still empty, as APIX does. The scheduler
    // finishes it later: the block is written, then its status, then the
    // event (in the PostProc field) is set, and a wait on that event ends.
    // A request to a target that isn't the drive is rejected the same way,
    // later, with its status (SS_NO_DEVICE) and its own event.
    let dir = cdimage::scratch("wnaspi32_event");
    let image = cdimage::iso("TESTDISC", &[cdimage::file("HELLO.TXT", b"hello")]);
    fs::write(dir.join("GAME.BIN"), cdimage::mode1_2352(&image)).unwrap();
    let cue = dir.join("GAME.CUE");
    let sheet = "FILE \"GAME.BIN\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n";
    fs::write(&cue, sheet).unwrap();

    let imports: &[(&str, &[&str])] = &[
        (
            "WNASPI32.DLL",
            &["GetASPI32SupportInfo", "SendASPI32Command"],
        ),
        (
            "KERNEL32.DLL",
            &["ExitProcess", "CreateEventA", "WaitForSingleObject"],
        ),
    ];
    let mut data = vec![0u8; 0xA00];
    // The event request: READ(10) of sector 16 with SRB_EVENT_NOTIFY.
    let mut accepted = read10_srb(16);
    accepted[3] |= 0x40;
    data[0x40..0x90].copy_from_slice(&accepted);
    // The rejected one: target 1, with its own event.
    let mut rejected = read10_srb(16);
    rejected[3] |= 0x40;
    rejected[8] = 1;
    data[0x100..0x150].copy_from_slice(&rejected);
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut fail = a.create_label();
        // Two manual-reset events, not signaled.
        for (srb, keep) in [(0x40, 0x180), (0x100, 0x184)] {
            a.push(0i32)?;
            a.push(0i32)?;
            a.push(1i32)?;
            a.push(0i32)?;
            a.call(l.import(3))?;
            a.mov(dword_ptr(l.at(srb + 24)), eax)?;
            a.mov(dword_ptr(l.at(keep)), eax)?;
        }
        a.mov(dword_ptr(l.at(0x50)), l.at(0x200) as i32)?;
        a.mov(dword_ptr(l.at(0x110)), l.at(0x200) as i32)?;
        // SendASPI32Command(accepted): SS_PENDING comes back and the block
        // says SS_PENDING. Once the wait on the event ends, it says SS_COMP.
        a.push(l.at(0x40) as i32)?;
        a.call(l.import(1))?;
        a.add(esp, 4)?;
        a.mov(ebx, 1)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.cmp(byte_ptr(l.at(0x41)), 0)?;
        a.jne(fail)?;
        a.mov(eax, dword_ptr(l.at(0x180)))?;
        a.push(-1i32)?;
        a.push(eax)?;
        a.call(l.import(4))?;
        a.mov(ebx, 2)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.mov(ebx, 5)?;
        a.cmp(byte_ptr(l.at(0x41)), 1)?;
        a.jne(fail)?;
        // SendASPI32Command(rejected): target 1 has no device. SS_PENDING
        // comes back too, and once the wait on its event ends, the block
        // says SS_NO_DEVICE.
        a.push(l.at(0x100) as i32)?;
        a.call(l.import(1))?;
        a.add(esp, 4)?;
        a.mov(ebx, 3)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.mov(eax, dword_ptr(l.at(0x184)))?;
        a.push(-1i32)?;
        a.push(eax)?;
        a.call(l.import(4))?;
        a.mov(ebx, 4)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.mov(ebx, 6)?;
        a.cmp(byte_ptr(l.at(0x101)), 0x82)?;
        a.jne(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(2))?;
        a.int3()
    });
    let mut cpu = machine("wnaspi32_event", exe);
    cpu.bus
        .mount_drive(3, &cue, rust_dos::disk::MountOptions::default(), false)
        .unwrap();
    // Two seconds: the drive spins up for one before its first read.
    assert!(
        run_to_exit(&mut cpu, 400),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
}

#[test]
fn wnaspi32_finishes_event_requests_in_the_order_they_came() {
    // An event READ(10), which waits a second for the drive to spin up,
    // then at once an event request to target 1, which has no device. One
    // thread takes the requests in turn, so when the second one's event
    // is set, the read before it is done.
    let dir = cdimage::scratch("wnaspi32_order");
    let image = cdimage::iso("TESTDISC", &[cdimage::file("HELLO.TXT", b"hello")]);
    fs::write(dir.join("GAME.BIN"), cdimage::mode1_2352(&image)).unwrap();
    let cue = dir.join("GAME.CUE");
    let sheet = "FILE \"GAME.BIN\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n";
    fs::write(&cue, sheet).unwrap();

    let imports: &[(&str, &[&str])] = &[
        (
            "WNASPI32.DLL",
            &["GetASPI32SupportInfo", "SendASPI32Command"],
        ),
        (
            "KERNEL32.DLL",
            &["ExitProcess", "CreateEventA", "WaitForSingleObject"],
        ),
    ];
    let mut data = vec![0u8; 0xA00];
    let mut read = read10_srb(16);
    read[3] |= 0x40;
    data[0x40..0x90].copy_from_slice(&read);
    let mut rejected = read10_srb(16);
    rejected[3] |= 0x40;
    rejected[8] = 1;
    data[0x100..0x150].copy_from_slice(&rejected);
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut fail = a.create_label();
        for (srb, keep) in [(0x40, 0x180), (0x100, 0x184)] {
            a.push(0i32)?;
            a.push(0i32)?;
            a.push(1i32)?;
            a.push(0i32)?;
            a.call(l.import(3))?;
            a.mov(dword_ptr(l.at(srb + 24)), eax)?;
            a.mov(dword_ptr(l.at(keep)), eax)?;
        }
        a.mov(dword_ptr(l.at(0x50)), l.at(0x200) as i32)?;
        a.mov(dword_ptr(l.at(0x110)), l.at(0x200) as i32)?;
        for srb in [0x40, 0x100] {
            a.push(l.at(srb) as i32)?;
            a.call(l.import(1))?;
            a.add(esp, 4)?;
            a.mov(ebx, 1)?;
            a.test(eax, eax)?;
            a.jne(fail)?;
        }
        // The rejected request's event: by then the read is done.
        a.mov(eax, dword_ptr(l.at(0x184)))?;
        a.push(-1i32)?;
        a.push(eax)?;
        a.call(l.import(4))?;
        a.mov(ebx, 2)?;
        a.cmp(byte_ptr(l.at(0x101)), 0x82)?;
        a.jne(fail)?;
        a.mov(ebx, 3)?;
        a.cmp(byte_ptr(l.at(0x41)), 1)?;
        a.jne(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(2))?;
        a.int3()
    });
    let mut cpu = machine("wnaspi32_order", exe);
    cpu.bus
        .mount_drive(3, &cue, rust_dos::disk::MountOptions::default(), false)
        .unwrap();
    // Two seconds: the drive spins up for one before its first read.
    assert!(
        run_to_exit(&mut cpu, 400),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
}

#[test]
fn wnaspi32_finishes_an_event_request_while_the_program_polls() {
    // A program that sends an event request and then watches the block's
    // status byte, calling nothing, sees it finished by the scheduler's
    // ticks, which run between its instructions rather than in a call of
    // its own: the data and status land in its memory, and the event is
    // set.
    let dir = cdimage::scratch("wnaspi32_poll");
    let image = cdimage::iso("TESTDISC", &[cdimage::file("HELLO.TXT", b"hello")]);
    fs::write(dir.join("GAME.BIN"), cdimage::mode1_2352(&image)).unwrap();
    let cue = dir.join("GAME.CUE");
    let sheet = "FILE \"GAME.BIN\" BINARY
  TRACK 01 MODE1/2352
    INDEX 01 00:00:00
";
    fs::write(&cue, sheet).unwrap();

    let imports: &[(&str, &[&str])] = &[
        ("WNASPI32.DLL", &["GetASPI32SupportInfo", "SendASPI32Command"]),
        ("KERNEL32.DLL", &["ExitProcess", "CreateEventA", "WaitForSingleObject"]),
    ];
    let mut data = vec![0u8; 0xA00];
    let mut srb = read10_srb(16);
    srb[3] |= 0x40;
    data[0x40..0x90].copy_from_slice(&srb);
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut fail = a.create_label();
        let mut spin = a.create_label();
        // A manual-reset event, not signaled, in the PostProc field.
        a.push(0i32)?;
        a.push(0i32)?;
        a.push(1i32)?;
        a.push(0i32)?;
        a.call(l.import(3))?;
        a.mov(dword_ptr(l.at(0x40 + 24)), eax)?;
        a.mov(dword_ptr(l.at(0x180)), eax)?;
        a.mov(dword_ptr(l.at(0x50)), l.at(0x200) as i32)?;
        a.push(l.at(0x40) as i32)?;
        a.call(l.import(1))?;
        a.add(esp, 4)?;
        a.mov(ebx, 1)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        // The status byte, until it isn't SS_PENDING.
        a.set_label(&mut spin)?;
        a.cmp(byte_ptr(l.at(0x41)), 0)?;
        a.je(spin)?;
        a.mov(ebx, 2)?;
        a.cmp(byte_ptr(l.at(0x41)), 1)?;
        a.jne(fail)?;
        a.mov(ebx, 3)?;
        a.cmp(dword_ptr(l.at(0x201)), 0x3030_4443)?;
        a.jne(fail)?;
        // The event is set: a wait that doesn't wait ends at once.
        a.mov(eax, dword_ptr(l.at(0x180)))?;
        a.push(0i32)?;
        a.push(eax)?;
        a.call(l.import(4))?;
        a.mov(ebx, 4)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(2))?;
        a.int3()
    });
    let mut cpu = machine("wnaspi32_poll", exe);
    cpu.bus
        .mount_drive(3, &cue, rust_dos::disk::MountOptions::default(), false)
        .unwrap();
    // Two seconds: the drive spins up for one before its first read.
    assert!(
        run_to_exit(&mut cpu, 400),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
}

#[test]
fn wnaspi32_reads_take_the_time_the_drive_takes_to_reach_their_sectors() {
    // Three event READ(10)s, each timed with QueryPerformanceCounter
    // around SendASPI32Command and the wait on its event: sector 16, then
    // 17, then 300. The drive has 17 in its buffer, read ahead as the disc
    // turned on from 16, and sends it in under 2 ms. 300 is past what it
    // reads ahead: it moves the head and waits for the sector to come
    // round, which takes more than the millisecond the head takes to
    // settle on its own.
    let dir = cdimage::scratch("wnaspi32_timing");
    let mut image = cdimage::iso("TESTDISC", &[cdimage::file("HELLO.TXT", b"hello")]);
    image.resize(400 * 2048, 0);
    fs::write(dir.join("GAME.BIN"), cdimage::mode1_2352(&image)).unwrap();
    let cue = dir.join("GAME.CUE");
    let sheet = "FILE \"GAME.BIN\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n";
    fs::write(&cue, sheet).unwrap();

    let imports: &[(&str, &[&str])] = &[
        ("WNASPI32.DLL", &["GetASPI32SupportInfo", "SendASPI32Command"]),
        (
            "KERNEL32.DLL",
            &[
                "ExitProcess",
                "CreateEventA",
                "WaitForSingleObject",
                "QueryPerformanceCounter",
            ],
        ),
    ];
    let mut data = vec![0u8; 0x1000];
    let srbs = [(0x40, 16), (0x100, 17), (0x1C0, 300)];
    for (at, lba) in srbs {
        let mut srb = read10_srb(lba);
        srb[3] |= 0x40;
        data[at..at + 0x50].copy_from_slice(&srb);
    }
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut fail = a.create_label();
        for (i, (at, _)) in srbs.into_iter().enumerate() {
            let at = at as u32;
            let times = 0x300 + i as u32 * 16;
            // A manual-reset event, not signaled, in the PostProc field;
            // the buffer.
            a.push(0i32)?;
            a.push(0i32)?;
            a.push(1i32)?;
            a.push(0i32)?;
            a.call(l.import(3))?;
            a.mov(dword_ptr(l.at(at + 24)), eax)?;
            a.mov(dword_ptr(l.at(at + 16)), l.at(0x800) as i32)?;
            a.push(l.at(times) as i32)?;
            a.call(l.import(5))?;
            a.push(l.at(at) as i32)?;
            a.call(l.import(1))?;
            a.add(esp, 4)?;
            a.mov(eax, dword_ptr(l.at(at + 24)))?;
            a.push(-1i32)?;
            a.push(eax)?;
            a.call(l.import(4))?;
            a.push(l.at(times + 8) as i32)?;
            a.call(l.import(5))?;
            a.mov(ebx, 1 + i as i32)?;
            a.cmp(byte_ptr(l.at(at + 1)), 1)?;
            a.jne(fail)?;
        }
        // The counts each read took: 17's in ecx, 300's in edx.
        a.mov(ecx, dword_ptr(l.at(0x318)))?;
        a.sub(ecx, dword_ptr(l.at(0x310)))?;
        a.mov(edx, dword_ptr(l.at(0x328)))?;
        a.sub(edx, dword_ptr(l.at(0x320)))?;
        // Sector 17 took time, but less than 2 ms (1193 counts of the
        // 1.193182 MHz counter a millisecond).
        a.mov(ebx, 4)?;
        a.cmp(ecx, 0)?;
        a.je(fail)?;
        a.mov(ebx, 5)?;
        a.cmp(ecx, 2 * 1193)?;
        a.jae(fail)?;
        // Sector 300 took more than a millisecond longer.
        a.mov(ebx, 6)?;
        a.sub(edx, ecx)?;
        a.cmp(edx, 1193)?;
        a.jbe(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(2))?;
        a.int3()
    });
    let mut cpu = machine("wnaspi32_timing", exe);
    cpu.bus
        .mount_drive(3, &cue, rust_dos::disk::MountOptions::default(), false)
        .unwrap();
    // Two seconds: the drive spins up for one before its first read.
    assert!(
        run_to_exit(&mut cpu, 400),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
}

#[test]
fn wnaspi32_plain_reads_leave_no_drive_time_for_the_event_read_after_them() {
    // An event READ(10) of sector 16, which waits for the drive to spin
    // up, then twenty plain ones of 17 to 36, finished inside
    // SendASPI32Command in no emulated time, then an event read of 37,
    // timed with QueryPerformanceCounter. The drive read 17 to 36 as it
    // got each request: 37 is the next sector to come round, and the
    // event read waits for it alone, not for the time of the twenty.
    let dir = cdimage::scratch("wnaspi32_plain_reads");
    let mut image = cdimage::iso("TESTDISC", &[cdimage::file("HELLO.TXT", b"hello")]);
    image.resize(100 * 2048, 0);
    fs::write(dir.join("GAME.BIN"), cdimage::mode1_2352(&image)).unwrap();
    let cue = dir.join("GAME.CUE");
    let sheet = "FILE \"GAME.BIN\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n";
    fs::write(&cue, sheet).unwrap();

    let imports: &[(&str, &[&str])] = &[
        (
            "WNASPI32.DLL",
            &["GetASPI32SupportInfo", "SendASPI32Command"],
        ),
        (
            "KERNEL32.DLL",
            &[
                "ExitProcess",
                "CreateEventA",
                "WaitForSingleObject",
                "QueryPerformanceCounter",
            ],
        ),
    ];
    let (first, last, times, buffer) = (0x40u32, 0x780u32, 0x900u32, 0xA00u32);
    let plain = |i: u32| 0x100 + i * 0x50;
    let mut data = vec![0u8; 0x1400];
    let mut put = |at: u32, srb: [u8; 0x50]| {
        data[at as usize..at as usize + 0x50].copy_from_slice(&srb);
    };
    for (at, lba) in [(first, 16), (last, 37)] {
        let mut srb = read10_srb(lba);
        srb[3] |= 0x40;
        put(at, srb);
    }
    for i in 0..20 {
        put(plain(i), read10_srb(17 + i));
    }
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut fail = a.create_label();
        // Each event request: a manual-reset event, not signaled, in its
        // PostProc field, sent, and waited for.
        let event_read = |a: &mut CodeAssembler, at: u32, timed: bool| {
            a.push(0i32)?;
            a.push(0i32)?;
            a.push(1i32)?;
            a.push(0i32)?;
            a.call(l.import(3))?;
            a.mov(dword_ptr(l.at(at + 24)), eax)?;
            a.mov(dword_ptr(l.at(at + 16)), l.at(buffer) as i32)?;
            if timed {
                a.push(l.at(times) as i32)?;
                a.call(l.import(5))?;
            }
            a.push(l.at(at) as i32)?;
            a.call(l.import(1))?;
            a.add(esp, 4)?;
            a.mov(eax, dword_ptr(l.at(at + 24)))?;
            a.push(-1i32)?;
            a.push(eax)?;
            a.call(l.import(4))?;
            if timed {
                a.push(l.at(times + 8) as i32)?;
                a.call(l.import(5))?;
            }
            a.mov(ebx, 1)?;
            a.cmp(byte_ptr(l.at(at + 1)), 1)?;
            a.jne(fail)
        };
        event_read(a, first, false)?;
        for i in 0..20 {
            a.mov(dword_ptr(l.at(plain(i) + 16)), l.at(buffer) as i32)?;
            a.push(l.at(plain(i)) as i32)?;
            a.call(l.import(1))?;
            a.add(esp, 4)?;
            a.mov(ebx, 2)?;
            a.cmp(byte_ptr(l.at(plain(i) + 1)), 1)?;
            a.jne(fail)?;
        }
        event_read(a, last, true)?;
        // Sector 37 took less than 2 ms (1193 counts of the 1.193182 MHz
        // counter a millisecond), where the twenty before it took about
        // 15 ms of the drive's time.
        a.mov(ecx, dword_ptr(l.at(times + 8)))?;
        a.sub(ecx, dword_ptr(l.at(times)))?;
        a.mov(ebx, 3)?;
        a.cmp(ecx, 2 * 1193)?;
        a.jae(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(2))?;
        a.int3()
    });
    let mut cpu = machine("wnaspi32_plain_reads", exe);
    cpu.bus
        .mount_drive(3, &cue, rust_dos::disk::MountOptions::default(), false)
        .unwrap();
    // Two seconds: the drive spins up for one before its first read.
    assert!(
        run_to_exit(&mut cpu, 400),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
}

/// CONTEXT's Eip and EFlags, and TF.
const CTX_EIP: i32 = 0xB8;
const CTX_EFLAGS: i32 = 0xC0;
const TF: u32 = 0x100;
const DF: u32 = 0x400;
const RF: u32 = 0x1_0000;
const SINGLE_STEP: u32 = 0x8000_0004;
const BREAKPOINT: u32 = 0x8000_0003;
const ACCESS_VIOLATION: u32 = 0xC000_0005;

/// `xor eax, eax`, then TF set with POPFD. What follows it is X.
const SET_TF: &[u8] = &[0x31, 0xC0, 0x9C, 0x81, 0x0C, 0x24, 0, 1, 0, 0, 0x9D];
/// Four `inc eax` and a RET.
const INCS: &[u8] = &[0x40, 0x40, 0x40, 0x40, 0xC3];
/// The arguments of RaiseException(RAISED, 0, 0, 0), and the call, with
/// the function's address in EBX.
const RAISE_ARGS: &[u8] = &[0x6A, 0, 0x6A, 0, 0x6A, 0, 0x68, 0x34, 0x12, 0, 0xE0];
const CALL_EBX: &[u8] = &[0xFF, 0xD3];
const RAISED: u32 = 0xE000_1234;
/// What a handler's context says it has: the control, integer, segment,
/// floating-point and debug register parts.
const CONTEXT_FLAGS: u32 = 0x1_001F;
/// The size of what `trace_program` notes of an exception, in words, and
/// how many it has room for.
const HIT_WORDS: usize = 6;
const MAX_HITS: usize = 8;

/// What one exception gave a handler.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct Hit {
    code: u32,
    address: u32,
    eip: u32,
    eflags: u32,
    /// The flags the handler itself ran with.
    live: u32,
    context_flags: u32,
}

/// A program that runs `code`, with an exception handler that notes each
/// exception and returns `answer`, or as the unhandled exception filter
/// with `filter`. `then` runs in the handler for each exception, with the
/// record at ECX, the context at EDX and the number of exceptions before
/// this one in ESI. `code` starts with RaiseException's address in EBX.
/// The program prints what it noted and EAX as `code` left it.
fn trace_program(
    code: &[u8],
    filter: bool,
    answer: i32,
    then: impl FnOnce(&mut CodeAssembler) -> Result<(), IcedError>,
) -> (Vec<u8>, u32) {
    const HITS: u32 = 0;
    const EAX: u32 = 4;
    const TABLE: u32 = 8;
    const WRITTEN: u32 = 0xF0;
    const CODE: u32 = 0x100;
    let hit_size = 4 * HIT_WORDS as i32;
    let mut data = vec![0u8; CODE as usize];
    data.extend_from_slice(code);
    let names: &[&str] = &[
        "SetUnhandledExceptionFilter",
        "GetStdHandle",
        "WriteFile",
        "ExitProcess",
        "RaiseException",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut at = 0;
    let exe = program(BASE, false, imports, &data, |a, l| {
        at = l.at(CODE) as u32;
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut note = a.create_label();
        let mut start = a.create_label();
        let mut over = a.create_label();
        a.jmp(start)?;
        a.set_label(&mut note)?;
        a.pushfd()?;
        a.pop(eax)?;
        a.mov(esi, dword_ptr(l.at(HITS)))?;
        a.imul_3(edi, esi, hit_size)?;
        a.add(edi, l.at(TABLE) as i32)?;
        a.mov(dword_ptr(edi + 16), eax)?;
        a.mov(eax, dword_ptr(ecx))?;
        a.mov(dword_ptr(edi), eax)?;
        a.mov(eax, dword_ptr(ecx + 12))?;
        a.mov(dword_ptr(edi + 4), eax)?;
        a.mov(eax, dword_ptr(edx + CTX_EIP))?;
        a.mov(dword_ptr(edi + 8), eax)?;
        a.mov(eax, dword_ptr(edx + CTX_EFLAGS))?;
        a.mov(dword_ptr(edi + 12), eax)?;
        a.mov(eax, dword_ptr(edx))?;
        a.mov(dword_ptr(edi + 20), eax)?;
        a.inc(dword_ptr(l.at(HITS)))?;
        then(a)?;
        a.ret()?;
        a.set_label(&mut start)?;
        // The handler's address, which the CALL over it pushes.
        a.call(over)?;
        a.pushad()?;
        if filter {
            a.mov(eax, dword_ptr(esp + 32 + 4))?;
            a.mov(ecx, dword_ptr(eax))?;
            a.mov(edx, dword_ptr(eax + 4))?;
        } else {
            a.mov(ecx, dword_ptr(esp + 32 + 4))?;
            a.mov(edx, dword_ptr(esp + 32 + 12))?;
        }
        a.call(note)?;
        a.popad()?;
        a.mov(eax, answer)?;
        if filter {
            a.ret_1(4)?;
        } else {
            a.ret()?;
        }
        a.set_label(&mut over)?;
        if filter {
            a.call(f("SetUnhandledExceptionFilter"))?;
        } else {
            a.push(dword_ptr(0).fs())?;
            a.mov(dword_ptr(0).fs(), esp)?;
        }
        a.mov(ebx, f("RaiseException"))?;
        a.mov(eax, l.at(CODE) as i32)?;
        a.call(eax)?;
        a.mov(dword_ptr(l.at(EAX)), eax)?;
        a.push(STD_OUTPUT_HANDLE)?;
        a.call(f("GetStdHandle"))?;
        a.push(0)?;
        a.push(l.at(WRITTEN) as i32)?;
        a.push(TABLE as i32 + MAX_HITS as i32 * hit_size)?;
        a.push(l.at(0) as i32)?;
        a.push(eax)?;
        a.call(f("WriteFile"))?;
        a.push(0)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    (exe, at)
}

/// Run `exe` to its end on the core `core`: EAX as the code left it and
/// the exceptions noted.
fn traced(test: &str, exe: Vec<u8>, core: CoreMode) -> (u32, Vec<Hit>) {
    let mut cpu = machine(test, exe);
    cpu.core = core;
    assert!(run_to_exit(&mut cpu, 400), "{:?}", printed(&cpu));
    let out = &cpu.host_console.as_ref().unwrap().stdout;
    assert_eq!(out.len(), 8 + 4 * MAX_HITS * HIT_WORDS, "{:?}", printed(&cpu));
    let word = |i: usize| u32::from_le_bytes(out[4 * i..4 * i + 4].try_into().unwrap());
    let hits = (0..word(0) as usize)
        .map(|i| {
            let at = 2 + HIT_WORDS * i;
            Hit {
                code: word(at),
                address: word(at + 1),
                eip: word(at + 2),
                eflags: word(at + 3),
                live: word(at + 4),
                context_flags: word(at + 5),
            }
        })
        .collect();
    (word(1), hits)
}

/// `SET_TF`, `next` at X, and `INCS`; and X's address.
fn after_tf(next: &[u8]) -> (Vec<u8>, u32) {
    ([SET_TF, next, INCS].concat(), SET_TF.len() as u32)
}

/// Check a single-step exception with the handler's flags.
fn assert_step(hit: &Hit, at: u32) {
    assert_eq!(hit.code, SINGLE_STEP, "{:X?}", hit);
    assert_eq!(hit.address, at, "{:X?}", hit);
    assert_eq!(hit.eip, at, "{:X?}", hit);
    assert_eq!(hit.eflags & TF, 0, "{:X?}", hit);
    assert_eq!(hit.live & TF, 0, "{:X?}", hit);
    assert_eq!(hit.context_flags, CONTEXT_FLAGS, "{:X?}", hit);
}

/// As Windows 98: the trap comes after the instruction after POPFD, with
/// TF clear in the handler and in the context, and the handler continuing
/// at the context runs on untraced.
#[test]
fn a_program_that_sets_tf_gets_one_single_step_exception() {
    for core in [CoreMode::Normal, CoreMode::Dynamic] {
        let (code, x) = after_tf(&[]);
        let (exe, at) = trace_program(&code, false, 0, |_| Ok(()));
        let (value, hits) = traced("single_step", exe, core);
        assert_eq!(value, 4);
        assert_eq!(hits.len(), 1, "{:X?}", hits);
        assert_step(&hits[0], at + x + 1);
    }
}

/// Sets TF in the context until there have been `count` exceptions.
fn keep_tf(a: &mut CodeAssembler, count: i32) -> Result<(), IcedError> {
    let mut done = a.create_label();
    a.cmp(esi, count - 1)?;
    a.jge(done)?;
    a.or(dword_ptr(edx + CTX_EFLAGS), TF as i32)?;
    a.set_label(&mut done)?;
    a.nop()
}

#[test]
fn a_handler_that_keeps_tf_in_the_context_steps_on() {
    let (code, x) = after_tf(&[]);
    let (exe, at) = trace_program(&code, false, 0, |a| keep_tf(a, 5));
    let (value, hits) = traced("step_on", exe, CoreMode::Normal);
    assert_eq!(value, 4);
    assert_eq!(hits.len(), 5, "{:X?}", hits);
    for (i, hit) in hits[..4].iter().enumerate() {
        assert_step(hit, at + x + 1 + i as u32);
    }
    // The RET's trap is past the RET, in the code that called it.
    assert_eq!(hits[4].code, SINGLE_STEP);
    assert_eq!(hits[4].eip, hits[4].address);
    let outside = !(at..at + code.len() as u32).contains(&hits[4].eip);
    assert!(outside, "{:X?}", hits[4]);
}

#[test]
fn the_unhandled_exception_filter_gets_the_single_step_exception() {
    let (code, x) = after_tf(&[]);
    let (exe, at) = trace_program(&code, true, -1, |a| keep_tf(a, 3));
    let (value, hits) = traced("step_filter", exe, CoreMode::Normal);
    assert_eq!(value, 4);
    assert_eq!(hits.len(), 3, "{:X?}", hits);
    for (i, hit) in hits.iter().enumerate() {
        assert_step(hit, at + x + 1 + i as u32);
    }
}

/// A single-step exception no handler takes ends the program as any
/// exception does.
#[test]
fn a_single_step_exception_nobody_takes_ends_the_program() {
    let (code, _) = after_tf(&[]);
    let (exe, _) = trace_program(&code, false, 1, |_| Ok(()));
    let (exit, text) = run("step_unhandled", exe);
    assert_eq!(exit, 0xFF);
    assert!(text.contains("debug exception"), "{}", text);
    assert!(!text.contains("its stack is gone"), "{}", text);
}

/// Another exception with TF set leaves TF in its context, though not in
/// the handler, so going on at the context raises the trap after the
/// next instruction, whose context has TF clear.
#[test]
fn a_fault_with_tf_set_keeps_it_in_the_context() {
    // MOV EAX, [0]; the handler goes past it.
    let (code, x) = after_tf(&[0xA1, 0, 0, 0, 0]);
    let (exe, at) = trace_program(&code, false, 0, |a| {
        let mut done = a.create_label();
        a.cmp(dword_ptr(ecx), ACCESS_VIOLATION as i32)?;
        a.jne(done)?;
        a.add(dword_ptr(edx + CTX_EIP), 5)?;
        a.set_label(&mut done)?;
        a.nop()
    });
    let (value, hits) = traced("step_fault", exe, CoreMode::Normal);
    assert_eq!(value, 4);
    assert_eq!(hits.len(), 2, "{:X?}", hits);
    assert_eq!(hits[0].code, ACCESS_VIOLATION);
    assert_eq!(hits[0].eip, at + x);
    assert_eq!(hits[0].eflags & TF, TF, "{:X?}", hits[0]);
    assert_eq!(hits[0].live & TF, 0, "{:X?}", hits[0]);
    assert_step(&hits[1], at + x + 6);
}

#[test]
fn an_int3_with_tf_set_keeps_it_in_the_context() {
    let (code, x) = after_tf(&[0xCC]);
    let (exe, at) = trace_program(&code, false, 0, |_| Ok(()));
    let (value, hits) = traced("step_int3", exe, CoreMode::Normal);
    assert_eq!(value, 4);
    assert_eq!(hits.len(), 2, "{:X?}", hits);
    assert_eq!(hits[0].code, BREAKPOINT);
    assert_eq!(hits[0].eip, at + x + 1);
    assert_eq!(hits[0].eflags & TF, TF, "{:X?}", hits[0]);
    assert_eq!(hits[0].live & TF, 0, "{:X?}", hits[0]);
    assert_step(&hits[1], at + x + 2);
}

/// A handler can start the stepping: TF set in the context of a
/// breakpoint, the trap follows the next instruction.
#[test]
fn a_handler_sets_tf_in_a_breakpoints_context() {
    let code = [&[0x31, 0xC0, 0xCC], INCS].concat();
    let (exe, at) = trace_program(&code, false, 0, |a| keep_tf(a, 2));
    let (value, hits) = traced("step_from_int3", exe, CoreMode::Normal);
    assert_eq!(value, 4);
    assert_eq!(hits.len(), 2, "{:X?}", hits);
    assert_eq!(hits[0].code, BREAKPOINT);
    assert_eq!(hits[0].eflags & TF, 0);
    assert_step(&hits[1], at + 4);
}

/// `xor eax, eax`, INT3 and `INCS`, with a handler that answers the INT3
/// with an instruction breakpoint in its context: Dr0 `offset` bytes past
/// the INT3, L0 in Dr7, and with `tf` TF too. The handler of the next
/// exception adds to EAX Dr6's B0-B3 times 100h and its BS bit (4000h)
/// divided by 4, and clears Dr7, or with `rf` leaves it and sets RF in
/// the context. EAX at the end, the exceptions and the address of the
/// code.
fn dr7_breakpoint(
    test: &str,
    core: CoreMode,
    offset: i32,
    tf: bool,
    rf: bool,
) -> (u32, Vec<Hit>, u32) {
    const CTX_DR0: i32 = 0x04;
    const CTX_DR6: i32 = 0x14;
    const CTX_DR7: i32 = 0x18;
    const CTX_EAX: i32 = 0xB0;
    let code = [&[0x31, 0xC0, 0xCC], INCS].concat();
    let (exe, at) = trace_program(&code, false, 0, |a| {
        let mut second = a.create_label();
        let mut done = a.create_label();
        a.test(esi, esi)?;
        a.jnz(second)?;
        a.mov(eax, dword_ptr(edx + CTX_EIP))?;
        a.add(eax, offset)?;
        a.mov(dword_ptr(edx + CTX_DR0), eax)?;
        a.mov(dword_ptr(edx + CTX_DR7), 1)?;
        if tf {
            a.or(dword_ptr(edx + CTX_EFLAGS), TF as i32)?;
        }
        a.jmp(done)?;
        a.set_label(&mut second)?;
        a.mov(eax, dword_ptr(edx + CTX_DR6))?;
        a.mov(ecx, eax)?;
        a.and(eax, 0xF)?;
        a.shl(eax, 8)?;
        a.and(ecx, 0x4000)?;
        a.shr(ecx, 2)?;
        a.add(eax, ecx)?;
        a.add(dword_ptr(edx + CTX_EAX), eax)?;
        if rf {
            a.or(dword_ptr(edx + CTX_EFLAGS), RF as i32)?;
        } else {
            a.mov(dword_ptr(edx + CTX_DR7), 0)?;
        }
        a.set_label(&mut done)?;
        a.nop()
    });
    let (value, hits) = traced(test, exe, core);
    (value, hits, at)
}

/// A handler sets an instruction breakpoint in a context, on the third
/// INC. Going on, that INC raises a single-step exception before it runs,
/// with B0 in Dr6 and BS clear. SecuROM resumes its single-step tracing
/// after a call this way.
#[test]
fn a_breakpoint_a_handler_sets_in_dr7_raises_a_single_step_exception() {
    for core in [CoreMode::Normal, CoreMode::Dynamic] {
        let (value, hits, at) = dr7_breakpoint("dr7_breakpoint", core, 2, false, false);
        assert_eq!(value, 0x104, "{:X?}", hits);
        assert_eq!(hits.len(), 2, "{:X?}", hits);
        assert_eq!(hits[0].code, BREAKPOINT);
        assert_eq!(hits[1].code, SINGLE_STEP, "{:X?}", hits[1]);
        assert_eq!(hits[1].eip, at + 5, "{:X?}", hits[1]);
        assert_eq!(hits[1].address, at + 5, "{:X?}", hits[1]);
    }
}

/// With TF set as well and the breakpoint on the second INC, the trap
/// after the first INC and the breakpoint come as one exception, with BS
/// and B0 in Dr6: the processor reports a breakpoint on the next
/// instruction with the trap. Its handler clears Dr7, so nothing more
/// comes, and SecuROM's tracer counts each instruction once.
#[test]
fn a_breakpoint_after_a_traced_instruction_comes_with_its_trap() {
    let (value, hits, at) = dr7_breakpoint("dr7_with_trap", CoreMode::Normal, 1, true, false);
    assert_eq!(value, 0x1104, "{:X?}", hits);
    assert_eq!(hits.len(), 2, "{:X?}", hits);
    assert_eq!(hits[1].code, SINGLE_STEP, "{:X?}", hits[1]);
    assert_eq!(hits[1].eip, at + 4, "{:X?}", hits[1]);
}

/// A handler that goes on at the instruction breakpoint it was called
/// for with RF set in the context, the breakpoint left in Dr7, runs that
/// instruction: RF skips the breakpoint once, as when an IRET loads it.
/// Debuggers go on past an instruction breakpoint this way.
#[test]
fn rf_in_a_context_goes_on_past_its_instruction_breakpoint() {
    let (value, hits, at) = dr7_breakpoint("dr7_rf", CoreMode::Normal, 2, false, true);
    assert_eq!(value, 0x104, "{:X?}", hits);
    assert_eq!(hits.len(), 2, "{:X?}", hits);
    assert_eq!(hits[1].code, SINGLE_STEP, "{:X?}", hits[1]);
    assert_eq!(hits[1].eip, at + 5, "{:X?}", hits[1]);
}

/// RaiseException called with TF set. Its entry traps, and the exception
/// comes next, with TF in its context: the handler it enters runs with TF
/// clear, so no trap comes from the first instruction of the handler.
#[test]
fn raise_exception_with_tf_set_does_not_trap_in_the_handler() {
    let code = [RAISE_ARGS, SET_TF, CALL_EBX, INCS].concat();
    let x = (RAISE_ARGS.len() + SET_TF.len()) as u32;
    let (exe, at) = trace_program(&code, false, 0, |a| keep_tf(a, 2));
    let (value, hits) = traced("step_raise", exe, CoreMode::Normal);
    assert_eq!(value, 4);
    assert_eq!(hits.len(), 3, "{:X?}", hits);
    assert_eq!(hits[0].code, SINGLE_STEP, "{:X?}", hits[0]);
    assert_eq!(hits[0].eip, hits[0].address);
    let outside = !(at..at + code.len() as u32).contains(&hits[0].eip);
    assert!(outside, "{:X?}", hits[0]);
    assert_eq!(hits[1].code, RAISED, "{:X?}", hits[1]);
    assert_eq!(hits[1].eip, at + x + 2, "{:X?}", hits[1]);
    assert_eq!(hits[1].eflags & TF, TF, "{:X?}", hits[1]);
    assert_eq!(hits[1].live & TF, 0, "{:X?}", hits[1]);
    assert_step(&hits[2], at + x + 3);
}

/// `pushfd; pop eax; cld; ret`: the flags the code goes on with, in EAX.
const FLAGS_IN_EAX: &[u8] = &[0x9C, 0x58, 0xFC, 0xC3];
/// `std; mov eax, [0]`, five bytes to go past from the MOV.
const STD_FAULT: &[u8] = &[0xFD, 0xA1, 0, 0, 0, 0];
const FAULT: &[u8] = &[0xA1, 0, 0, 0, 0];

/// In a handler: go past the MOV of `FAULT`.
fn skip_fault(a: &mut CodeAssembler) -> Result<(), IcedError> {
    let mut done = a.create_label();
    a.cmp(dword_ptr(ecx), ACCESS_VIOLATION as i32)?;
    a.jne(done)?;
    a.add(dword_ptr(edx + CTX_EIP), 5)?;
    a.set_label(&mut done)?;
    a.nop()
}

/// As Windows 98: DF in a handler and in a filter is clear whatever the
/// program had, the context keeps it, and continuing puts it back.
#[test]
fn an_exception_clears_df_for_the_handler_and_continuing_restores_it() {
    // PUSHFD; OR DWORD [ESP], TF | DF; POPFD; NOP.
    let step: &[u8] = &[0x9C, 0x81, 0x0C, 0x24, 0, 5, 0, 0, 0x9D, 0x90];
    let cases: [(&[&[u8]], bool, i32, u32); 5] = [
        (&[STD_FAULT], false, 0, ACCESS_VIOLATION),
        (&[&[0xFD, 0xCC]], false, 0, BREAKPOINT),
        (&[step], false, 0, SINGLE_STEP),
        (&[RAISE_ARGS, &[0xFD], CALL_EBX], false, 0, RAISED),
        (&[STD_FAULT], true, -1, ACCESS_VIOLATION),
    ];
    for core in [CoreMode::Normal, CoreMode::Dynamic] {
        for (parts, filter, answer, exception) in cases {
            let code = [parts.concat().as_slice(), FLAGS_IN_EAX].concat();
            let (exe, _) = trace_program(&code, filter, answer, skip_fault);
            let (value, hits) = traced("df_clear", exe, core);
            assert_eq!(hits.len(), 1, "{:X?}", hits);
            assert_eq!(hits[0].code, exception, "{:X?}", hits);
            assert_eq!(hits[0].live & DF, 0, "{:X?}", hits);
            assert_eq!(hits[0].eflags & DF, DF, "{:X?}", hits);
            assert_eq!(value & DF, DF, "{:X}", value);
        }
    }
}

/// Continuing takes DF from the context: what a handler changes there,
/// and not what it left in its own flags.
#[test]
fn continuing_takes_df_from_the_context() {
    let code = [FAULT, FLAGS_IN_EAX].concat();
    let (exe, _) = trace_program(&code, false, 0, |a| {
        skip_fault(a)?;
        a.or(dword_ptr(edx + CTX_EFLAGS), DF as i32)
    });
    let (value, _) = traced("df_set", exe, CoreMode::Normal);
    assert_eq!(value & DF, DF, "{:X}", value);
    let code = [STD_FAULT, FLAGS_IN_EAX].concat();
    let (exe, _) = trace_program(&code, false, 0, |a| {
        skip_fault(a)?;
        a.and(dword_ptr(edx + CTX_EFLAGS), !(DF as i32))
    });
    let (value, _) = traced("df_cleared", exe, CoreMode::Normal);
    assert_eq!(value & DF, 0, "{:X}", value);
    let code = [FAULT, FLAGS_IN_EAX].concat();
    let (exe, _) = trace_program(&code, false, 0, |a| {
        skip_fault(a)?;
        a.std()
    });
    let (value, _) = traced("df_left", exe, CoreMode::Normal);
    assert_eq!(value & DF, 0, "{:X}", value);
}

/// A handler that sets DF and searches on: the next handler starts with
/// DF set and the unhandled exception filter with it clear, as on
/// Windows 98, and the context stays as the fault left it.
#[test]
fn df_a_handler_leaves_reaches_the_next_handler_and_not_the_filter() {
    // A frame of its own, whose handler is `std; mov eax, 1; ret`, around
    // the fault, and its removal.
    let frame_on: &[u8] = &[
        0xE8, 7, 0, 0, 0, 0xFD, 0xB8, 1, 0, 0, 0, 0xC3, 0x64, 0xFF, 0x35, 0, 0, 0, 0, 0x64, 0x89,
        0x25, 0, 0, 0, 0,
    ];
    let frame_off: &[u8] = &[0x64, 0x8F, 0x05, 0, 0, 0, 0, 0x83, 0xC4, 0x04];
    let code = [frame_on, FAULT, frame_off, FLAGS_IN_EAX].concat();
    for (filter, answer, live) in [(false, 0, DF), (true, -1, 0)] {
        let (exe, _) = trace_program(&code, filter, answer, skip_fault);
        let (value, hits) = traced("df_search", exe, CoreMode::Normal);
        assert_eq!(hits.len(), 1, "{:X?}", hits);
        assert_eq!(hits[0].live & DF, live, "{:X?}", hits);
        assert_eq!(hits[0].eflags & DF, 0, "{:X?}", hits);
        assert_eq!(value & DF, 0, "{:X}", value);
    }
}

/// Windows 98's exit code for a process an unhandled exception ends,
/// whatever the exception, with a filter that says so or with none.
#[test]
fn an_unhandled_exception_gives_the_exit_code_ffffffff() {
    let names: &[&str] = &[
        "CreateProcessA",
        "WaitForSingleObject",
        "GetExitCodeProcess",
        "ExitProcess",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    // The command line, STARTUPINFO at 0x40, PROCESS_INFORMATION at 0x90,
    // the exit code at 0xA0.
    let mut data = b"C.EXE".to_vec();
    data.resize(0xB0, 0);
    data[0x40] = 68;
    let parent = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        a.push(l.at(0x90) as i32)?;
        a.push(l.at(0x40) as i32)?;
        for _ in 0..6 {
            a.push(0)?;
        }
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.call(f("CreateProcessA"))?;
        a.push(-1)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("WaitForSingleObject"))?;
        a.push(l.at(0xA0) as i32)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(f("GetExitCodeProcess"))?;
        a.xor(eax, eax)?;
        a.cmp(dword_ptr(l.at(0xA0)), -1)?;
        a.sete(al)?;
        a.push(eax)?;
        a.call(f("ExitProcess"))?;
        a.int3()
    });
    let (step, _) = after_tf(&[]);
    let fault = [&[0xA1, 0, 0, 0, 0], INCS].concat();
    let raised = [RAISE_ARGS, CALL_EBX, INCS].concat();
    // ESP on a page that isn't there: no handler can run.
    let no_stack = [&[0xBC, 0x10, 0, 0, 0, 0xA1, 0, 0, 0, 0], INCS].concat();
    for code in [&step, &fault, &raised, &no_stack] {
        for filter in [false, true] {
            let (child, _) = trace_program(code, filter, 1, |_| Ok(()));
            let files = [("T.EXE", parent.clone()), ("C.EXE", child)];
            let mut cpu = machine_with("unhandled_exit_code", &files);
            assert!(run_to_exit(&mut cpu, 400), "{:?}", printed(&cpu));
            assert_eq!(cpu.errorlevel, 1, "{}", printed(&cpu));
        }
    }
}

/// The UTF-16 string `s` with its zero.
fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// Call the method `index` of the interface whose pointer is at `this`
/// in the data, with `args` after it.
fn com_call(
    a: &mut CodeAssembler,
    l: &Layout,
    this: u32,
    index: u32,
    args: &[i32],
) -> Result<(), IcedError> {
    push_args(a, args)?;
    a.mov(eax, dword_ptr(l.at(this)))?;
    a.push(eax)?;
    a.mov(ecx, dword_ptr(eax))?;
    a.call(dword_ptr(ecx + 4 * index as i32))
}

/// Set bit `bit` of EBX when EAX is 0.
fn bit_if_zero(a: &mut CodeAssembler, bit: u32) -> Result<(), IcedError> {
    a.test(eax, eax)?;
    bit_if_equal(a, bit)
}

/// The type library fixtures of src/win32/oleaut32/testdata: the SLTG one
/// loaded, registered, and its interface's names looked up; LoadRegTypeLib
/// finds the same library by the registry; and the MSFT one's dual
/// interface shows its dispinterface side, and through
/// GetRefTypeOfImplType(-1) its interface side. A bit each in the exit
/// code; and the keys RegisterTypeLib wrote, as Windows writes them.
#[test]
fn a_type_library_loads_registers_and_names_its_members() {
    let names: &[&str] = &[
        "LoadTypeLib",
        "RegisterTypeLib",
        "DispGetIDsOfNames",
        "LoadRegTypeLib",
        "LoadTypeLibEx",
    ];
    let imports: &[(&str, &[&str])] = &[("OLEAUT32.DLL", names)];
    let mut data = vec![0u8; 0x110];
    put(&mut data, 0, &wide("C:\\RDSLTG.TLB"));
    put(&mut data, 0x40, &wide("C:\\RDMSFT.TLB"));
    // IShape's IID and the library's GUID.
    let iid = [0x11, 0x11, 0x11, 0x11, 0x22, 0x22, 0x33, 0x33, 0x44, 0x44, 0, 0, 0, 0, 0, 1];
    put(&mut data, 0x80, &iid);
    put(&mut data, 0x90, &[0x11, 0x11, 0x11, 0x11, 0x22, 0x22, 0x33, 0x33]);
    put(&mut data, 0x98, &[0x44, 0x44, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55]);
    put(&mut data, 0xA0, &wide("move"));
    put(&mut data, 0xB0, &wide("DY"));
    put(&mut data, 0xB8, &wide("dx"));
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| l.at(offset) as i32;
        a.xor(ebx, ebx)?;
        push_args(a, &[at(0), at(0xE0)])?;
        a.call(f("LoadTypeLib"))?;
        bit_if_zero(a, 0)?;
        push_args(a, &[at(0), 0])?;
        a.push(dword_ptr(l.at(0xE0)))?;
        a.call(f("RegisterTypeLib"))?;
        bit_if_zero(a, 1)?;
        // GetTypeInfoOfGuid, then DispGetIDsOfNames of move, DY and dx.
        com_call(a, l, 0xE0, 6, &[at(0x80), at(0xE4)])?;
        a.mov(esi, eax)?;
        a.mov(dword_ptr(l.at(0xC0)), at(0xA0))?;
        a.mov(dword_ptr(l.at(0xC4)), at(0xB0))?;
        a.mov(dword_ptr(l.at(0xC8)), at(0xB8))?;
        push_args(a, &[at(0xC0), 3, at(0xD0)])?;
        a.push(dword_ptr(l.at(0xE4)))?;
        a.call(f("DispGetIDsOfNames"))?;
        a.or(eax, esi)?;
        bit_if_zero(a, 2)?;
        let mut ids = a.create_label();
        a.cmp(dword_ptr(l.at(0xD0)), 2)?;
        a.jne(ids)?;
        a.cmp(dword_ptr(l.at(0xD4)), 1)?;
        a.jne(ids)?;
        a.cmp(dword_ptr(l.at(0xD8)), 0)?;
        a.jne(ids)?;
        a.or(ebx, 1 << 3)?;
        a.set_label(&mut ids)?;
        a.nop()?;
        // Version 1.2 of the library, from the registry: the same object.
        push_args(a, &[at(0x90), 1, 2, 0, at(0xE8)])?;
        a.call(f("LoadRegTypeLib"))?;
        a.mov(esi, eax)?;
        a.mov(eax, dword_ptr(l.at(0xE8)))?;
        a.xor(eax, dword_ptr(l.at(0xE0)))?;
        a.or(eax, esi)?;
        bit_if_zero(a, 4)?;
        // REGKIND_NONE.
        push_args(a, &[at(0x40), 2, at(0xEC)])?;
        a.call(f("LoadTypeLibEx"))?;
        a.mov(esi, eax)?;
        com_call(a, l, 0xEC, 6, &[at(0x80), at(0xF0)])?;
        a.or(eax, esi)?;
        bit_if_zero(a, 5)?;
        // GetTypeAttr: a dispinterface with IUnknown's, IDispatch's and
        // its own 4 methods.
        com_call(a, l, 0xF0, 3, &[at(0xF4)])?;
        let mut dispatch = a.create_label();
        a.mov(eax, dword_ptr(l.at(0xF4)))?;
        a.cmp(dword_ptr(eax + 40), 4)?;
        a.jne(dispatch)?;
        a.cmp(word_ptr(eax + 44), 11)?;
        a.jne(dispatch)?;
        a.or(ebx, 1 << 6)?;
        a.set_label(&mut dispatch)?;
        // GetRefTypeOfImplType(-1), GetRefTypeInfo, GetTypeAttr: the
        // interface with its 4.
        com_call(a, l, 0xF0, 8, &[-1, at(0xF8)])?;
        a.push(at(0xFC))?;
        a.push(dword_ptr(l.at(0xF8)))?;
        a.mov(eax, dword_ptr(l.at(0xF0)))?;
        a.push(eax)?;
        a.mov(ecx, dword_ptr(eax))?;
        a.call(dword_ptr(ecx + 4 * 14))?;
        com_call(a, l, 0xFC, 3, &[at(0x100)])?;
        let mut interface = a.create_label();
        a.mov(eax, dword_ptr(l.at(0x100)))?;
        a.cmp(dword_ptr(eax + 40), 3)?;
        a.jne(interface)?;
        a.cmp(word_ptr(eax + 44), 4)?;
        a.jne(interface)?;
        a.or(ebx, 1 << 7)?;
        a.set_label(&mut interface)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let dir = scratch(
        "typelib",
        &[
            ("T.EXE", exe),
            (
                "RDSLTG.TLB",
                include_bytes!("../../src/win32/oleaut32/testdata/rdtest-sltg.tlb").to_vec(),
            ),
            (
                "RDMSFT.TLB",
                include_bytes!("../../src/win32/oleaut32/testdata/rdtest-msft.tlb").to_vec(),
            ),
        ],
    );
    let mut cpu = Cpu::new(dir.clone());
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(run_to_exit(&mut cpu, 400), "{:?}", printed(&cpu));
    let code = cpu.errorlevel;
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
    let saved = fs::read_to_string(dir.join("REGISTRY.REG")).unwrap();
    let classes = "[HKEY_LOCAL_MACHINE\\Software\\Classes\\";
    let lib = format!("{classes}TypeLib\\{{11111111-2222-3333-4444-555555555555}}\\1.2");
    for want in [
        format!("{lib}]\r\n@=\"rust-dos type library test\"\r\n"),
        format!("{lib}\\0\\win32]\r\n@=\"C:\\\\RDSLTG.TLB\"\r\n"),
        format!("{lib}\\FLAGS]\r\n@=\"0\"\r\n"),
        format!("{lib}\\HELPDIR]\r\n@=\"C:\"\r\n"),
        format!(
            "{classes}Interface\\{{11111111-2222-3333-4444-000000000001}}]\r\n@=\"IShape\"\r\n"
        ),
        format!(
            "{classes}Interface\\{{11111111-2222-3333-4444-000000000001}}\\ProxyStubClsid32]\r\n\
             @=\"{{00020424-0000-0000-C000-000000000046}}\"\r\n"
        ),
        format!(
            "{classes}Interface\\{{11111111-2222-3333-4444-000000000001}}\\TypeLib]\r\n\
             @=\"{{11111111-2222-3333-4444-555555555555}}\"\r\n\"Version\"=\"1.2\"\r\n"
        ),
        format!(
            "{classes}Interface\\{{11111111-2222-3333-4444-000000000002}}\\ProxyStubClsid32]\r\n\
             @=\"{{00020420-0000-0000-C000-000000000046}}\"\r\n"
        ),
    ] {
        assert!(saved.contains(&want), "{want} isn't in {saved}");
    }
    // The class is no interface; IPlain, an [oleautomation] one, is.
    assert!(!saved.contains("Interface\\{11111111-2222-3333-4444-000000000004}"), "{saved}");
    assert!(saved.contains("Interface\\{11111111-2222-3333-4444-000000000003}]"), "{saved}");
}

/// An error object made, filled, set as the thread's and taken back,
/// once; and a VT_I4 changed to a VT_BSTR. A bit each in the exit code.
#[test]
fn an_error_object_goes_through_the_thread_and_a_variant_changes_type() {
    let names: &[&str] = &[
        "CreateErrorInfo",
        "SetErrorInfo",
        "GetErrorInfo",
        "VariantChangeType",
    ];
    let imports: &[(&str, &[&str])] = &[("OLEAUT32.DLL", names)];
    let mut data = vec![0u8; 0x60];
    put(&mut data, 0, &wide("x9"));
    // IID_IErrorInfo.
    put(
        &mut data,
        0x10,
        &[
            0x20, 0xB1, 0xF2, 0x1C, 0x7D, 0x54, 0x1B, 0x10, 0x8E, 0x65, 0x08, 0x00, 0x2B, 0x2B, 0xD1,
            0x19,
        ],
    );
    // A VT_I4 of 1234.
    put(&mut data, 0x30, &3u16.to_le_bytes());
    put(&mut data, 0x38, &1234u32.to_le_bytes());
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| l.at(offset) as i32;
        a.xor(ebx, ebx)?;
        a.push(at(0x20))?;
        a.call(f("CreateErrorInfo"))?;
        bit_if_zero(a, 0)?;
        // SetDescription, QueryInterface for IErrorInfo.
        com_call(a, l, 0x20, 5, &[at(0)])?;
        bit_if_zero(a, 1)?;
        com_call(a, l, 0x20, 0, &[at(0x10), at(0x24)])?;
        bit_if_zero(a, 2)?;
        a.push(dword_ptr(l.at(0x24)))?;
        a.push(0)?;
        a.call(f("SetErrorInfo"))?;
        bit_if_zero(a, 3)?;
        com_call(a, l, 0x24, 2, &[])?;
        com_call(a, l, 0x20, 2, &[])?;
        push_args(a, &[0, at(0x28)])?;
        a.call(f("GetErrorInfo"))?;
        a.mov(esi, eax)?;
        a.mov(eax, dword_ptr(l.at(0x28)))?;
        a.xor(eax, dword_ptr(l.at(0x24)))?;
        a.or(eax, esi)?;
        bit_if_zero(a, 4)?;
        // GetDescription: "x9".
        com_call(a, l, 0x28, 5, &[at(0x2C)])?;
        a.mov(esi, eax)?;
        a.mov(eax, dword_ptr(l.at(0x2C)))?;
        a.mov(eax, dword_ptr(eax))?;
        a.xor(eax, 0x0039_0078)?;
        a.or(eax, esi)?;
        bit_if_zero(a, 5)?;
        // The thread has none now: S_FALSE.
        push_args(a, &[0, at(0x28)])?;
        a.call(f("GetErrorInfo"))?;
        a.cmp(eax, 1)?;
        bit_if_equal(a, 6)?;
        // VT_BSTR: "1234".
        push_args(a, &[at(0x40), at(0x30), 0, 8])?;
        a.call(f("VariantChangeType"))?;
        let mut text = a.create_label();
        a.test(eax, eax)?;
        a.jne(text)?;
        a.cmp(word_ptr(l.at(0x40)), 8)?;
        a.jne(text)?;
        a.mov(eax, dword_ptr(l.at(0x48)))?;
        a.cmp(dword_ptr(eax), 0x0032_0031)?;
        a.jne(text)?;
        a.cmp(dword_ptr(eax + 4), 0x0034_0033)?;
        a.jne(text)?;
        a.cmp(dword_ptr(eax - 4), 8)?;
        a.jne(text)?;
        a.or(ebx, 1 << 7)?;
        a.set_label(&mut text)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, out) = run("errorinfo", exe);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b} {out}", !code);
}

/// An OPENGL32.DLL of the program's own, as 3dfx's Voodoo2 OpenGL
/// driver is: its wgl functions return 101h to 105h, and CallGdi calls
/// GDI32's GetPixelFormat itself and returns what it gave.
fn guest_opengl32() -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[("GDI32.DLL", &["GetPixelFormat"])];
    let returns = |value: i32, bytes: u16| {
        move |a: &mut CodeAssembler, _: &Layout| {
            a.mov(eax, value)?;
            a.ret_1(bytes as i32)
        }
    };
    let main = returns(1, 12);
    let choose = returns(0x101, 8);
    let set = returns(0x102, 12);
    let get = returns(0x103, 4);
    let describe = returns(0x104, 16);
    let swap = returns(0x105, 4);
    let call_gdi = |a: &mut CodeAssembler, l: &Layout| {
        a.push(0)?;
        a.call(l.import(0))?;
        a.ret()
    };
    module_image(
        DLL_BASE,
        Some("OPENGL32.DLL"),
        imports,
        &[0; 0x10],
        &[
            ("", &main),
            ("wglChoosePixelFormat", &choose),
            ("wglSetPixelFormat", &set),
            ("wglGetPixelFormat", &get),
            ("wglDescribePixelFormat", &describe),
            ("wglSwapBuffers", &swap),
            ("CallGdi", &call_gdi),
        ],
        &[],
    )
}

/// GDI32's pixel format functions and SwapBuffers go to the wgl
/// functions of an OPENGL32.DLL that replaces the built-in one
/// (`win32_dlls_replace`), as Windows' GDI32 calls the loaded
/// OpenGL32's, with the caller's arguments and stack. A call from that
/// DLL itself gets GDI32's own answer (no format on a DC of no window),
/// not its own function again.
#[test]
fn gdi32s_pixel_formats_go_to_a_guest_opengl32() {
    let imports: &[(&str, &[&str])] = &[
        ("OPENGL32.DLL", &["CallGdi"]),
        (
            "GDI32.DLL",
            &[
                "ChoosePixelFormat",
                "SetPixelFormat",
                "GetPixelFormat",
                "DescribePixelFormat",
                "SwapBuffers",
            ],
        ),
    ];
    let main = |a: &mut CodeAssembler, l: &Layout| {
        a.xor(ebx, ebx)?;
        a.mov(esi, esp)?;
        // The functions with their arguments, each with what the
        // DLL's function returns.
        let calls: [(usize, u32, i32); 5] = [
            (1, 2, 0x101),
            (2, 3, 0x102),
            (3, 1, 0x103),
            (4, 4, 0x104),
            (5, 1, 0x105),
        ];
        for (bit, (import, args, want)) in calls.into_iter().enumerate() {
            for _ in 0..args {
                a.push(0)?;
            }
            a.call(l.import(import))?;
            a.cmp(eax, want)?;
            check(a, false, bit as u32)?;
        }
        a.call(l.import(0))?;
        a.test(eax, eax)?;
        check(a, false, 5)?;
        // Each popped its own arguments.
        a.cmp(esp, esi)?;
        check(a, false, 6)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, &[0; 0x200], &[("", &main)], &[]);
    let (code, out) = run_with_guest_opengl32("gdi_guest_wgl", exe);
    assert_eq!(code, 0x7F, "the checks that failed: {:07b} {out}", !code & 0x7F);
}

/// Run `exe` with `guest_opengl32` as the `win32_dlls` folder's
/// OPENGL32.DLL, which replaces the built-in one: its exit code and what
/// it printed.
fn run_with_guest_opengl32(name: &str, exe: Vec<u8>) -> (u8, String) {
    run_with_guest_dll(name, exe, "OPENGL32.DLL", guest_opengl32(), true)
}

/// Run `exe` with `dll` as the `win32_dlls` folder's DLL `file`, which
/// with `replace` replaces the built-in one of its name: its exit code
/// and what it printed.
fn run_with_guest_dll(
    name: &str,
    exe: Vec<u8>,
    file: &str,
    dll: Vec<u8>,
    replace: bool,
) -> (u8, String) {
    let dir = scratch(name, &[("T.EXE", exe)]);
    let dlls = dir.join("DLLS");
    fs::create_dir_all(&dlls).unwrap();
    fs::write(dlls.join(file), dll).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.guest_dlls = Some(dlls);
    if replace {
        let stem = file.trim_end_matches(".DLL").to_ascii_lowercase();
        cpu.bus.win32.guest_replace = vec![stem];
    }
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    assert!(
        run_to_exit(&mut cpu, 400),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    (cpu.errorlevel, printed(&cpu))
}

/// An OPENGL32.DLL mapped as data (LOAD_LIBRARY_AS_DATAFILE) isn't the
/// loaded OpenGL32: GDI32 answers GetPixelFormat itself rather than
/// jumping into an image that was neither relocated nor bound.
#[test]
fn gdi32_doesnt_call_an_opengl32_mapped_as_data() {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["LoadLibraryExA"]),
        ("GDI32.DLL", &["GetPixelFormat"]),
    ];
    let main = |a: &mut CodeAssembler, l: &Layout| {
        a.xor(ebx, ebx)?;
        // LOAD_LIBRARY_AS_DATAFILE.
        a.push(2)?;
        a.push(0)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.test(eax, eax)?;
        check(a, true, 0)?;
        a.push(0)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        check(a, false, 1)?;
        a.mov(eax, ebx)?;
        a.ret()
    };
    let exe = module_image(BASE, None, imports, b"OPENGL32.DLL\0", &[("", &main)], &[]);
    let (code, out) = run_with_guest_opengl32("gdi_datafile_wgl", exe);
    assert_eq!(code, 3, "the checks that failed: {:02b} {out}", !code & 3);
}

/// An argument of `call_byte`: the address of the program's data, 1024
/// bytes of CCh.
const CALL_DATA: u32 = 0xDA7A_0000;
/// An argument of `call_byte`: the address of the function called, in
/// its DLL's code, which the program can read and not write.
const CALL_CODE: u32 = 0xC0DE_0000;

/// A program calls `function` of `dll` with `args`, pushed last first,
/// where `CALL_DATA` and `CALL_CODE` stand for the addresses they name,
/// and ends with the low byte of the result, or with the byte at `byte`
/// in the data when it is given.
fn call_byte(test: &str, dll: &str, function: &str, args: &[u32], byte: Option<u32>) -> u8 {
    let imports: &[(&str, &[&str])] = &[(dll, &[function])];
    let exe = program(BASE, false, imports, &[0xCC; 1024], |a, l| {
        for &arg in args.iter().rev() {
            match arg {
                CALL_DATA => a.push(l.at(0) as i32)?,
                CALL_CODE => {
                    a.mov(eax, l.import(0))?;
                    a.push(eax)?;
                }
                _ => a.push(arg as i32)?,
            }
        }
        a.call(l.import(0))?;
        if let Some(at) = byte {
            a.movzx(eax, byte_ptr(l.at(at)))?;
        }
        a.ret()
    });
    run(test, exe).0
}

/// What a TAPI32 function gives back on a machine with no modem: the
/// low byte of the result of `call_byte`, or the first byte of the data
/// when `byte` is set.
fn tapi(test: &str, function: &str, args: &[u32], byte: bool) -> u8 {
    call_byte(test, "TAPI32.DLL", function, args, byte.then_some(0))
}

/// IsTextUnicode is a stub on Windows 98: it says no text is Unicode.
#[test]
fn is_text_unicode_says_no_as_windows_98_does() {
    let args = [CALL_DATA, 4, 0];
    let answer = call_byte(
        "is_text_unicode",
        "ADVAPI32.DLL",
        "IsTextUnicode",
        &args,
        None,
    );
    assert_eq!(answer, 0);
}

/// Windows 98 has the file security and service functions only as stubs
/// that fail with ERROR_CALL_NOT_IMPLEMENTED. The setup library of
/// DirectX 8.1 calls GetFileSecurityA before it replaces a file.
#[test]
fn file_security_and_services_fail_as_on_windows_98() {
    let advapi =
        |test, function, args: &[u32]| call_byte(test, "ADVAPI32.DLL", function, args, None);
    let file = [CALL_DATA, 4, CALL_DATA, 64, CALL_DATA];
    assert_eq!(advapi("file_security", "GetFileSecurityA", &file), 0);
    let service = [0x1234, CALL_DATA, 0xF01FF];
    assert_eq!(advapi("open_service", "OpenServiceA", &service), 0);
}

/// An argument of `stub_answer`: the handle of standard output, from
/// GetStdHandle.
const CALL_STDOUT: u32 = 0x57D0_0000;

/// What `function` of `dll`, which Windows 9x has as a stub, answers. A
/// program sets the last error to 1234h and calls it with `args`, pushed
/// last first, where `CALL_DATA` stands for the address of the program's
/// data, 64 bytes of CCh, and `CALL_STDOUT` for the handle of standard
/// output. It ends with bit 0 set if the result is nonzero, bit 1 if the
/// last error is ERROR_CALL_NOT_IMPLEMENTED (120), and bit 2 if the
/// data's first dword still holds CCCCCCCCh.
fn stub_answer(test: &str, dll: &str, function: &str, args: &[u32]) -> u8 {
    let names = [function, "SetLastError", "GetLastError", "GetStdHandle"];
    let imports: Vec<(&str, &[&str])> = if dll == "KERNEL32.DLL" {
        vec![(dll, &names[..])]
    } else {
        vec![(dll, &names[..1]), ("KERNEL32.DLL", &names[1..])]
    };
    let exe = program(BASE, false, &imports, &[0xCC; 64], |a, l| {
        a.push(0x1234)?;
        a.call(l.import(1))?;
        for &arg in args.iter().rev() {
            match arg {
                CALL_DATA => a.push(l.at(0) as i32)?,
                CALL_STDOUT => {
                    a.push(-11)?;
                    a.call(l.import(3))?;
                    a.push(eax)?;
                }
                _ => a.push(arg as i32)?,
            }
        }
        a.call(l.import(0))?;
        a.xor(ebx, ebx)?;
        a.test(eax, eax)?;
        a.setne(bl)?;
        a.call(l.import(2))?;
        a.cmp(eax, 120)?;
        a.sete(al)?;
        a.movzx(eax, al)?;
        a.shl(eax, 1)?;
        a.or(ebx, eax)?;
        a.cmp(dword_ptr(l.at(0)), 0xCCCC_CCCCu32 as i32)?;
        a.sete(al)?;
        a.movzx(eax, al)?;
        a.shl(eax, 2)?;
        a.or(eax, ebx)?;
        a.ret()
    });
    run(test, exe).0
}

/// Windows 9x's IsValidSecurityDescriptor is a stub that sets
/// ERROR_CALL_NOT_IMPLEMENTED and says every descriptor is valid, NULL
/// included; IsValidSid, IsValidAcl, GetSecurityDescriptorLength and
/// GetLengthSid set it and return 0, as a probe on Windows 95 showed
/// (tests/win32/data/win95-security-stubs.c). Devastation's copy
/// protection calls IsValidSecurityDescriptor as the game starts. The
/// probe didn't look at the data, so neither does the test (bit 2).
#[test]
fn security_checks_answer_as_windows_9x_stubs_do() {
    let advapi = |test, function, arg| stub_answer(test, "ADVAPI32.DLL", function, &[arg]) & 3;
    let valid = "IsValidSecurityDescriptor";
    assert_eq!(advapi("valid_sd", valid, CALL_DATA), 3);
    assert_eq!(advapi("valid_sd_null", valid, 0), 3);
    assert_eq!(advapi("valid_sid", "IsValidSid", CALL_DATA), 2);
    assert_eq!(advapi("valid_acl", "IsValidAcl", CALL_DATA), 2);
    let length = "GetSecurityDescriptorLength";
    assert_eq!(advapi("sd_length", length, CALL_DATA), 2);
    assert_eq!(advapi("sid_length", "GetLengthSid", CALL_DATA), 2);
}

/// Windows 9x's GetHandleInformation and SetHandleInformation are stubs
/// that fail with ERROR_CALL_NOT_IMPLEMENTED for any handle and leave
/// the flags as they were, as a probe on Windows 95 showed
/// (tests/win32/data/win95-handle-information.c). Devastation's copy
/// protection asks the first as it unloads.
#[test]
fn handle_information_fails_as_windows_9x_stubs_do() {
    let kernel = |test, function, args: &[u32]| stub_answer(test, "KERNEL32.DLL", function, args);
    let get = "GetHandleInformation";
    assert_eq!(kernel("handle_info_stdout", get, &[CALL_STDOUT, CALL_DATA]), 6);
    assert_eq!(kernel("handle_info_bad", get, &[0x5678, CALL_DATA]), 6);
    assert_eq!(kernel("handle_info_null", get, &[CALL_STDOUT, 0]), 6);
    let set = "SetHandleInformation";
    assert_eq!(kernel("set_handle_info", set, &[CALL_STDOUT, 1, 1]), 6);
}

#[test]
fn tapi_has_no_line_device() {
    let init = [CALL_DATA, 0, 0x40_1000, 0, CALL_DATA];
    // LINEERR_NODEVICE, and no handle written.
    assert_eq!(tapi("tapi_init", "lineInitialize", &init, false), 0x42);
    assert_eq!(tapi("tapi_init_handle", "lineInitialize", &init, true), 0xCC);
    // LINEERR_INVALPOINTER without a callback or a place for the count.
    let no_callback = [CALL_DATA, 0, 0, 0, CALL_DATA];
    assert_eq!(tapi("tapi_init_cb", "lineInitialize", &no_callback, false), 0x35);
    let no_count = [CALL_DATA, 0, 0x40_1000, 0, 0];
    assert_eq!(tapi("tapi_init_count", "lineInitialize", &no_count, false), 0x35);
    // LINEERR_INVALPOINTER for a handle or a count the program can't
    // write, as IsBadWritePtr sees it, with no page fault in the program.
    let read_only_handle = [CALL_CODE, 0, 0x40_1000, 0, CALL_DATA];
    assert_eq!(tapi("tapi_init_ro_app", "lineInitialize", &read_only_handle, false), 0x35);
    let read_only_count = [CALL_DATA, 0, 0x40_1000, 0, CALL_CODE];
    assert_eq!(tapi("tapi_init_ro_count", "lineInitialize", &read_only_count, false), 0x35);
    // LINEERR_INVALAPPHANDLE, LINEERR_BADDEVICEID, LINEERR_INVALLINEHANDLE
    // and LINEERR_INVALCALLHANDLE.
    assert_eq!(tapi("tapi_shutdown", "lineShutdown", &[1], false), 0x14);
    let config = [0, CALL_DATA, 0];
    assert_eq!(tapi("tapi_devconfig", "lineGetDevConfig", &config, false), 0x02);
    let open = [1, 0, CALL_DATA, 0x10004, 0, 0, 1, 0x10, 0];
    assert_eq!(tapi("tapi_open", "lineOpen", &open, false), 0x14);
    let call_id = [0, 0, 1, 4, CALL_DATA, 0];
    assert_eq!(tapi("tapi_id_call", "lineGetID", &call_id, false), 0x18);
    let line_id = [1, 0, 0, 1, CALL_DATA, 0];
    assert_eq!(tapi("tapi_id_line", "lineGetID", &line_id, false), 0x2B);
    // LINEERR_INIFILECORRUPT: no dialing location was set up.
    let caps = [0, 0x10004, CALL_DATA];
    assert_eq!(tapi("tapi_caps", "lineGetTranslateCaps", &caps, false), 0x0E);
}

/// IMM32 is Windows 98's outside East Asia, with no input method: no
/// context, IMM_ERROR_GENERAL for a composition string and VK_PROCESSKEY
/// for a virtual key, as its stub code returns.
#[test]
fn imm32_has_no_input_method() {
    let context = call_byte("imm_context", "IMM32.DLL", "ImmGetContext", &[0x404], None);
    assert_eq!(context, 0);
    let associate = [0x404, 0];
    let old = call_byte("imm_assoc", "IMM32.DLL", "ImmAssociateContext", &associate, None);
    assert_eq!(old, 0);
    let composition = [0, 8, CALL_DATA, 16];
    let string = "ImmGetCompositionStringA";
    assert_eq!(call_byte("imm_comp", "IMM32.DLL", string, &composition, None), 0xFF);
    assert_eq!(call_byte("imm_comp_buf", "IMM32.DLL", string, &composition, Some(0)), 0xCC);
    let key = call_byte("imm_vkey", "IMM32.DLL", "ImmGetVirtualKey", &[0x404], None);
    assert_eq!(key, 0xE5);
}

/// ICInfo finds the codecs Windows 98 SE installs, by FourCC in either
/// case or by index, and fills ICINFO with the type, the handler and the
/// driver's file; it finds no other codec and no other type.
#[test]
fn icinfo_lists_the_installed_codecs() {
    let vidc = u32::from_le_bytes(*b"vidc");
    let iv41 = u32::from_le_bytes(*b"iv41");
    let info = |test, kind, handler, byte| {
        call_byte(test, "MSVFW32.DLL", "ICInfo", &[kind, handler, CALL_DATA], byte)
    };
    assert_eq!(info("icinfo_iv41", vidc, iv41, None), 1);
    // dwSize, 568, fccHandler 'iv41', and szDriver "ir41_32.ax".
    assert_eq!(info("icinfo_size", vidc, iv41, Some(1)), 0x02);
    assert_eq!(info("icinfo_handler", vidc, iv41, Some(8)), b'i');
    assert_eq!(info("icinfo_driver", vidc, iv41, Some(312)), b'i');
    assert_eq!(info("icinfo_driver_end", vidc, iv41, Some(312 + 20)), 0);
    let upper = u32::from_le_bytes(*b"CVID");
    assert_eq!(info("icinfo_cvid", vidc, upper, None), 1);
    assert_eq!(info("icinfo_index", vidc, 0, Some(8)), b'c');
    assert_eq!(info("icinfo_last", vidc, 5, Some(8)), b'm');
    assert_eq!(info("icinfo_past", vidc, 6, None), 0);
    assert_eq!(info("icinfo_msvc", vidc, u32::from_le_bytes(*b"MSVC"), None), 1);
    assert_eq!(info("icinfo_mrle", vidc, u32::from_le_bytes(*b"mrle"), None), 0);
    assert_eq!(info("icinfo_vids", u32::from_le_bytes(*b"vids"), iv41, None), 0);
}

/// What `ICOpen(kind, handler, mode)` and two ICCloses of its handle give
/// back: 0xEE for no handle, else the low byte of the two results added,
/// ICERR_OK for the first and ICERR_BADHANDLE (-8) for the second.
fn ic_open(test: &str, kind: &[u8; 4], handler: &[u8; 4], mode: i32) -> u8 {
    let imports: &[(&str, &[&str])] = &[("MSVFW32.DLL", &["ICOpen", "ICClose"])];
    let exe = program(BASE, false, imports, &[0xCC; 16], |a, l| {
        let mut none = a.create_label();
        a.push(mode)?;
        a.push(i32::from_le_bytes(*handler))?;
        a.push(i32::from_le_bytes(*kind))?;
        a.call(l.import(0))?;
        a.test(eax, eax)?;
        a.jz(none)?;
        a.mov(ebx, eax)?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.mov(edi, eax)?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.add(eax, edi)?;
        a.ret()?;
        a.set_label(&mut none)?;
        a.mov(eax, 0xEE)?;
        a.ret()
    });
    run(test, exe).0
}

/// ICOpen opens an installed codec to decompress, by its type and FourCC
/// in either case, as Rent-A-Hero opens Indeo 5 before it starts; ICClose
/// closes the handle once. A codec that isn't installed, a type other than
/// `vidc`, and a mode that compresses or draws, which no codec here does,
/// give no handle.
#[test]
fn icopen_opens_installed_decompressors() {
    const ICMODE_COMPRESS: i32 = 1;
    const ICMODE_DECOMPRESS: i32 = 2;
    const ICMODE_FASTDECOMPRESS: i32 = 3;
    const ICMODE_QUERY: i32 = 4;
    const ICMODE_DRAW: i32 = 8;
    let vidc = b"vidc";
    assert_eq!(ic_open("icopen_iv50", vidc, b"IV50", ICMODE_DECOMPRESS), 0xF8);
    assert_eq!(ic_open("icopen_cvid", vidc, b"cvid", ICMODE_QUERY), 0xF8);
    assert_eq!(ic_open("icopen_vidc_upper", b"VIDC", b"iv41", ICMODE_FASTDECOMPRESS), 0xF8);
    assert_eq!(ic_open("icopen_msvc", vidc, b"MSVC", ICMODE_DECOMPRESS), 0xF8);
    assert_eq!(ic_open("icopen_mrle", vidc, b"MRLE", ICMODE_DECOMPRESS), 0xEE);
    assert_eq!(ic_open("icopen_vids", b"vids", b"IV50", ICMODE_DECOMPRESS), 0xEE);
    assert_eq!(ic_open("icopen_compress", vidc, b"IV50", ICMODE_COMPRESS), 0xEE);
    assert_eq!(ic_open("icopen_draw", vidc, b"IV50", ICMODE_DRAW), 0xEE);
}

/// ICGetInfo describes an open codec, as Actua Soccer 2 asks for its
/// film's Microsoft Video 1 decoder: ICINFO's size back, and the type,
/// handler, versions, name, description and driver's file in the
/// ICINFO. A buffer smaller than an ICINFO gets 0, no ICINFO
/// MMSYSERR_INVALPARAM, and a closed handle ICERR_BADHANDLE. The
/// driver's own ICM_GETINFO, sent with ICSendMessage, answers the same
/// but leaves szDriver as it was, and gives ICINFO's size for no ICINFO.
/// The program ends with 0, or the number of the first check that
/// failed.
#[test]
fn icgetinfo_describes_an_open_codec() {
    const ICINFO: i32 = 568;
    let imports: &[(&str, &[&str])] = &[(
        "MSVFW32.DLL",
        &["ICOpen", "ICGetInfo", "ICClose", "ICSendMessage"],
    )];
    let exe = program(BASE, false, imports, &[0xCC; 0x300], |a, l| {
        let mut fail = a.create_label();
        let get_info = |a: &mut CodeAssembler, size: i32| {
            a.push(size)?;
            a.push(l.at(0) as i32)?;
            a.push(ebx)?;
            a.call(l.import(1))
        };
        a.push(2)?; // ICMODE_DECOMPRESS
        a.push(i32::from_le_bytes(*b"MSVC"))?;
        a.push(i32::from_le_bytes(*b"vidc"))?;
        a.call(l.import(0))?;
        a.mov(ebx, eax)?;
        get_info(a, ICINFO)?;
        // The result, dwSize, fccType, fccHandler, dwVersion,
        // dwVersionICM, and the first characters of szName ("MS-CRAM"),
        // szDescription ("Microsoft Video 1") and szDriver
        // ("msvidc32.dll").
        let checks: [(Option<u32>, u32); 9] = [
            (None, ICINFO as u32),
            (Some(0), ICINFO as u32),
            (Some(4), u32::from_le_bytes(*b"vidc")),
            (Some(8), u32::from_le_bytes(*b"msvc")),
            (Some(16), 0x0104),
            (Some(20), 0x0104),
            (Some(24), u32::from(b'M') | u32::from(b'S') << 16),
            (Some(24 + 32), u32::from(b'M') | u32::from(b'i') << 16),
            (Some(24 + 288), u32::from(b'm') | u32::from(b's') << 16),
        ];
        for (n, (at, value)) in checks.into_iter().enumerate() {
            a.mov(esi, n as u32 + 1)?;
            match at {
                None => a.cmp(eax, value as i32)?,
                Some(at) => a.cmp(dword_ptr(l.at(at)), value as i32)?,
            }
            a.jne(fail)?;
        }
        get_info(a, ICINFO - 1)?;
        a.mov(esi, 10)?;
        a.test(eax, eax)?;
        a.jne(fail)?;
        // ICM_GETINFO: the ICINFO filled but for szDriver.
        let send_get_info = |a: &mut CodeAssembler, info: i32| {
            a.push(ICINFO)?;
            a.push(info)?;
            a.push(0x5002)?; // ICM_GETINFO
            a.push(ebx)?;
            a.call(l.import(3))
        };
        a.mov(dword_ptr(l.at(8)), 0)?;
        a.mov(dword_ptr(l.at(24 + 288)), 0)?;
        send_get_info(a, l.at(0) as i32)?;
        a.mov(esi, 11)?;
        a.cmp(eax, ICINFO)?;
        a.jne(fail)?;
        a.mov(esi, 12)?;
        a.cmp(dword_ptr(l.at(8)), u32::from_le_bytes(*b"msvc") as i32)?;
        a.jne(fail)?;
        a.mov(esi, 13)?;
        a.cmp(dword_ptr(l.at(24 + 288)), 0)?;
        a.jne(fail)?;
        send_get_info(a, 0)?;
        a.mov(esi, 14)?;
        a.cmp(eax, ICINFO)?;
        a.jne(fail)?;
        // ICGetInfo with no ICINFO.
        a.push(ICINFO)?;
        a.push(0)?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.mov(esi, 15)?;
        a.cmp(eax, 11)?; // MMSYSERR_INVALPARAM
        a.jne(fail)?;
        a.push(ebx)?;
        a.call(l.import(2))?;
        get_info(a, ICINFO)?;
        a.mov(esi, 16)?;
        a.cmp(eax, -8)?; // ICERR_BADHANDLE
        a.jne(fail)?;
        a.xor(esi, esi)?;
        a.set_label(&mut fail)?;
        a.mov(eax, esi)?;
        a.ret()
    });
    assert_eq!(run("icgetinfo", exe).0, 0);
}

/// A BITMAPINFOHEADER of a Microsoft Video 1 stream of 8 by 4 pixels and
/// `bits` bits, with an 8-bit one's two colours: blue and red.
fn cram_info(bits: u16) -> Vec<u8> {
    let mut info = bitmap_info(8, 4, bits, b"CRAM");
    if bits == 8 {
        info[32] = 2;
        info.extend_from_slice(&[0xFF, 0, 0, 0, 0, 0, 0xFF, 0]);
    }
    info
}

/// What `ICLocate(kind, handler, input, output, mode)` gives for a
/// stream of `input` and an output of `output` (none for None): 1 for a
/// handle, which ICClose then closes with ICERR_OK, 0 for none.
fn ic_locate(
    test: &str,
    kind: &[u8; 4],
    handler: u32,
    input: &[u8],
    output: Option<&[u8]>,
    mode: i32,
) -> u8 {
    let imports: &[(&str, &[&str])] = &[("MSVFW32.DLL", &["ICLocate", "ICClose"])];
    let mut data = input.to_vec();
    data.resize(0x100, 0);
    data.extend_from_slice(output.unwrap_or_default());
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut none = a.create_label();
        a.push(mode)?;
        a.push(if output.is_some() { l.at(0x100) as i32 } else { 0 })?;
        a.push(l.at(0) as i32)?;
        a.push(handler as i32)?;
        a.push(i32::from_le_bytes(*kind))?;
        a.call(l.import(0))?;
        a.test(eax, eax)?;
        a.jz(none)?;
        a.push(eax)?;
        a.call(l.import(1))?;
        a.cmp(eax, 0)?;
        a.mov(eax, 1)?;
        a.jz(none)?;
        a.mov(eax, 0xEE)?;
        a.set_label(&mut none)?;
        a.ret()
    });
    run(test, exe).0
}

/// ICLocate finds Microsoft Video 1 for a CRAM stream as Windows 98
/// SE's MSVFW32 finds msvidc32.dll, as Biosys looks for the decoder of
/// its films: by the stream's handler, or by its biCompression when the
/// handler names no codec that takes it, with or without an output
/// format. It finds none for an output the codec doesn't give (a 16-bit
/// stream as 8 bits, another size), for a mode that compresses, and for
/// a type other than `vidc`.
#[test]
fn iclocate_finds_microsoft_video_1_for_cram_streams() {
    const ICMODE_COMPRESS: i32 = 1;
    const ICMODE_DECOMPRESS: i32 = 2;
    let (vidc, msvc) = (b"vidc", u32::from_le_bytes(*b"msvc"));
    let (cram8, cram16) = (cram_info(8), cram_info(16));
    let rgb = |w, h, bits| bitmap_info(w, h, bits, &[0; 4]);
    let locate = |test, handler, input: &[u8], output: Option<&[u8]>, mode| {
        ic_locate(test, vidc, handler, input, output, mode)
    };
    let out8 = rgb(8, 4, 8);
    assert_eq!(locate("iclocate_msvc", msvc, &cram8, Some(&out8), ICMODE_DECOMPRESS), 1);
    let cvid = u32::from_le_bytes(*b"cvid");
    assert_eq!(locate("iclocate_by_bi", cvid, &cram8, Some(&out8), ICMODE_DECOMPRESS), 1);
    assert_eq!(locate("iclocate_any", 0, &cram16, None, ICMODE_DECOMPRESS), 1);
    let out24 = rgb(8, 4, 24);
    assert_eq!(locate("iclocate_24", msvc, &cram8, Some(&out24), ICMODE_DECOMPRESS), 1);
    let top_down16 = bitmap_info(8, -4i32 as u32, 16, &[0; 4]);
    let to16 = Some(&top_down16[..]);
    assert_eq!(locate("iclocate_16", msvc, &cram16, to16, ICMODE_DECOMPRESS), 1);
    assert_eq!(locate("iclocate_16_to_8", msvc, &cram16, Some(&out8), ICMODE_DECOMPRESS), 0);
    let large = rgb(16, 4, 8);
    assert_eq!(locate("iclocate_size", msvc, &cram8, Some(&large), ICMODE_DECOMPRESS), 0);
    assert_eq!(locate("iclocate_compress", msvc, &cram8, None, ICMODE_COMPRESS), 0);
    let vids = ic_locate("iclocate_vids", b"vids", msvc, &cram8, None, ICMODE_DECOMPRESS);
    assert_eq!(vids, 0);
}

/// What Windows 98 SE's MSVFW32.DLL (4.10.0.1998) returned for ordinal 2,
/// VideoForWindowsVersion, from the log of the probe
/// `data/win98se-vfw-version.c`. It ran twice on Windows 98 SE in
/// rust-dos, and each run called the function by its ordinal and by its
/// name. The probe is built with Open Watcom: `wcl386 -q -wx -bt=nt
/// -l=nt_win -s -fe=VFWPRB.EXE win98se-vfw-version.c version.lib`.
fn vfw_version_98_se() -> u32 {
    let log = include_str!("data/win98se-vfw-version.txt");
    let values: Vec<u32> = log
        .lines()
        .filter_map(|line| line.split_once(" returned "))
        .map(|(_, rest)| u32::from_str_radix(&rest[..8], 16).unwrap())
        .collect();
    assert_eq!(values.len(), 4, "two runs with two calls each");
    assert!(values.iter().all(|v| *v == values[0]), "{values:08X?}");
    values[0]
}

/// `machine`, as Windows 98 SE.
fn machine_98_se(test: &str, program: Vec<u8>) -> Box<Cpu> {
    let mut cpu = Cpu::new(scratch(test, &[("T.EXE", program)]));
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.version = rust_dos::config::WindowsVersion::Win98Se;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

/// End the program through `exit`, ExitProcess's slot, with the number of
/// the check, unless the flags say equal (`equal`) or not equal.
fn require(
    a: &mut CodeAssembler,
    exit: AsmMemoryOperand,
    equal: bool,
    number: i32,
) -> Result<(), IcedError> {
    let mut held = a.create_label();
    if equal {
        a.je(held)?;
    } else {
        a.jne(held)?;
    }
    a.push(number)?;
    a.call(exit)?;
    a.set_label(&mut held)?;
    a.nop()
}

/// A program that imports MSVFW32's VideoForWindowsVersion by its ordinal
/// only, as GeoSafari Animals does (#2523), gets Windows 98 SE's version
/// from each of two calls, and the calls leave ESP as it was. ICClose,
/// imported by name and by ordinal, is one function. The program ends
/// with the number of the first check that failed.
#[test]
fn video_for_windows_version_is_called_by_its_ordinal() {
    let version = vfw_version_98_se();
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["ExitProcess"]),
        ("MSVFW32.DLL", &["#2", "#22", "ICClose"]),
    ];
    let exe = program(BASE, false, imports, &[0], |a, l| {
        let exit = l.import(0);
        a.mov(eax, l.import(2))?;
        a.cmp(eax, l.import(3))?;
        require(a, exit, true, 1)?;
        for call in 0..2 {
            a.mov(esi, esp)?;
            a.call(l.import(1))?;
            a.cmp(esp, esi)?;
            require(a, exit, true, 2 + 2 * call)?;
            a.cmp(eax, version as i32)?;
            require(a, exit, true, 3 + 2 * call)?;
        }
        a.push(0)?;
        a.call(exit)?;
        a.int3()
    });
    let mut cpu = machine_98_se("vfw_version_ordinal", exe);
    assert!(run_to_exit(&mut cpu, 200), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
}

/// GetProcAddress finds VideoForWindowsVersion by ordinal 2 and by its
/// name at one address, and a call returns Windows 98 SE's version with
/// ESP as it was, as the probe found (`vfw_version_98_se`). First come
/// the probe's controls: ICClose is ordinal 22, and neither ordinal 999
/// nor an invented name is found (ERROR_PROC_NOT_FOUND). The program ends
/// with the number of the first check that failed.
#[test]
fn get_proc_address_finds_video_for_windows_version() {
    const ERROR_PROC_NOT_FOUND: i32 = 127;
    const VERSION: u32 = 0x10;
    const CLOSE: u32 = 0x30;
    const INVENTED: u32 = 0x40;
    let version = vfw_version_98_se();
    let names: &[&str] = &[
        "ExitProcess",
        "LoadLibraryA",
        "GetProcAddress",
        "SetLastError",
        "GetLastError",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0u8; 0x60];
    put(&mut data, 0, b"MSVFW32.DLL");
    put(&mut data, VERSION as usize, b"VideoForWindowsVersion");
    put(&mut data, CLOSE as usize, b"ICClose");
    put(&mut data, INVENTED as usize, b"NoFunctionHasThisName");
    let exe = program(BASE, false, imports, &data, |a, l| {
        let exit = l.import(0);
        // GetProcAddress of `what` in the DLL at ESI.
        let find = |a: &mut CodeAssembler, what: i32| {
            a.push(what)?;
            a.push(esi)?;
            a.call(l.import(2))
        };
        a.push(l.at(0) as i32)?;
        a.call(l.import(1))?;
        a.mov(esi, eax)?;
        a.test(esi, esi)?;
        require(a, exit, false, 1)?;
        find(a, l.at(CLOSE) as i32)?;
        a.mov(edi, eax)?;
        a.test(edi, edi)?;
        require(a, exit, false, 2)?;
        find(a, 22)?;
        a.cmp(eax, edi)?;
        require(a, exit, true, 3)?;
        for (i, what) in [999, l.at(INVENTED) as i32].into_iter().enumerate() {
            a.push(0x1234)?;
            a.call(l.import(3))?;
            find(a, what)?;
            a.test(eax, eax)?;
            require(a, exit, true, 4 + 2 * i as i32)?;
            a.call(l.import(4))?;
            a.cmp(eax, ERROR_PROC_NOT_FOUND)?;
            require(a, exit, true, 5 + 2 * i as i32)?;
        }
        find(a, 2)?;
        a.mov(edi, eax)?;
        a.test(edi, edi)?;
        require(a, exit, false, 8)?;
        find(a, l.at(VERSION) as i32)?;
        a.cmp(eax, edi)?;
        require(a, exit, true, 9)?;
        a.mov(esi, esp)?;
        a.call(edi)?;
        a.cmp(esp, esi)?;
        require(a, exit, true, 10)?;
        a.cmp(eax, version as i32)?;
        require(a, exit, true, 11)?;
        a.push(0)?;
        a.call(exit)?;
        a.int3()
    });
    let mut cpu = machine_98_se("vfw_version_found", exe);
    assert!(run_to_exit(&mut cpu, 200), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
}

/// A call of an ordinal MSVFW32 doesn't have still ends the program, and
/// the message has the ordinal.
#[test]
fn a_call_of_an_msvfw32_ordinal_that_is_missing_ends_the_program() {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["ExitProcess"]),
        ("MSVFW32.DLL", &["#999"]),
    ];
    let exe = program(BASE, false, imports, &[0], |a, l| {
        a.call(l.import(1))?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let mut cpu = machine_98_se("vfw_missing_ordinal", exe);
    assert!(run_to_exit(&mut cpu, 200), "{}", printed(&cpu));
    let text = printed(&cpu);
    assert_eq!(cpu.errorlevel, 0xFF, "{text}");
    assert!(text.contains("MSVFW32.DLL's function #999 "), "{text}");
}

/// ICDecompress decodes Microsoft Video 1 frames onto the program's
/// buffer, as Biosys plays its films: the codec ICLocate found draws an
/// 8-bit frame's palette indexes as they are, and the blocks a frame
/// skips keep the pixels the buffer had. Through ICSendMessage,
/// ICM_DECOMPRESS_QUERY takes the pair and ICM_DECOMPRESS_GET_FORMAT
/// gives the 8-bit format with the stream's colours. The program ends
/// with a bit set for each check that held.
#[test]
fn icdecompress_draws_microsoft_video_1_frames_in_place() {
    let kernel32: &[&str] = &["ExitProcess"];
    let msvfw32: &[&str] = &["ICLocate", "ICDecompress", "ICSendMessage", "ICClose"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", kernel32), ("MSVFW32.DLL", msvfw32)];
    const OUT: usize = 0x100;
    const FRAMES: usize = 0x200;
    const BITS: usize = 0x300;
    const FORMAT: usize = 0x400;
    let mut data = cram_info(8);
    data.resize(OUT, 0);
    data.extend(bitmap_info(8, 4, 8, &[0; 4]));
    data.resize(FRAMES, 0);
    // A key frame: the left block colour 1, the right one two colours,
    // 7 for the set bits of 0x0F21 and 9 for the others.
    data.extend_from_slice(&[1, 0x80, 0x21, 0x0F, 7, 9]);
    data.resize(FRAMES + 0x10, 0);
    // The next: the left block skipped, the right one colour 0x33.
    data.extend_from_slice(&[1, 0x84, 0x33, 0x80]);
    data.resize(BITS, 0);
    data.extend_from_slice(&[0xCC; 32]);
    data.resize(FORMAT + 0x500, 0);
    const ICM_DECOMPRESS_GET_FORMAT: i32 = 0x400A;
    const ICM_DECOMPRESS_QUERY: i32 = 0x400B;
    let program = program_with(Builder::exe(BASE), false, imports, &data, |a, l| {
        let f = |name: &str| {
            let index = msvfw32.iter().position(|n| *n == name).unwrap();
            l.import(kernel32.len() + index)
        };
        let at = |offset: usize| l.at(offset as u32) as i32;
        a.xor(ebx, ebx)?;
        push_args(a, &[i32::from_le_bytes(*b"vidc"), 0, at(0), at(OUT), 2])?;
        a.call(f("ICLocate"))?;
        a.mov(esi, eax)?;
        a.test(eax, eax)?;
        a.setnz(bl)?;
        let decompress = |a: &mut CodeAssembler, frame: usize| {
            push_args(a, &[0, 0, at(0), at(frame), at(OUT), at(BITS)])?;
            a.mov(dword_ptr(esp), esi)?;
            a.call(f("ICDecompress"))?;
            a.add(esp, 24)?;
            a.cmp(eax, 0)
        };
        let row = |y: u32, x: u32| dword_ptr(l.at(BITS as u32 + 8 * y + x));
        decompress(a, FRAMES)?;
        bit_if_equal(a, 1)?;
        // The bottom row: 1 four times, then 7, 9, 9, 9.
        a.cmp(row(0, 0), 0x0101_0101)?;
        bit_if_equal(a, 2)?;
        a.cmp(row(0, 4), 0x0909_0907)?;
        bit_if_equal(a, 3)?;
        // The top row after the next frame: 1s kept, then 0x33s.
        decompress(a, FRAMES + 0x10)?;
        a.cmp(row(3, 0), 0x0101_0101)?;
        bit_if_equal(a, 4)?;
        a.cmp(row(3, 4), 0x3333_3333)?;
        bit_if_equal(a, 5)?;
        push_args(a, &[0, ICM_DECOMPRESS_QUERY, at(0), at(OUT)])?;
        a.mov(dword_ptr(esp), esi)?;
        a.call(f("ICSendMessage"))?;
        a.cmp(eax, 0)?;
        bit_if_equal(a, 6)?;
        // The format with the stream's colours: the second is red.
        push_args(a, &[0, ICM_DECOMPRESS_GET_FORMAT, at(0), at(FORMAT)])?;
        a.mov(dword_ptr(esp), esi)?;
        a.call(f("ICSendMessage"))?;
        a.cmp(dword_ptr(l.at(FORMAT as u32 + 44)), 0xFF_0000)?;
        bit_if_equal(a, 7)?;
        a.push(esi)?;
        a.call(f("ICClose"))?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let code = run_family("icdecompress_cram", &[("T.EXE", program)]);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

/// A Cinepak chunk, strip or frame: `id`, its size in 24 bits with the
/// 4 bytes of `id` and size, then `header` and `body`.
fn cinepak_part(id: u8, header: &[u8], body: &[u8]) -> Vec<u8> {
    let size = (4 + header.len() + body.len()) as u32;
    let mut out = vec![id];
    out.extend_from_slice(&size.to_be_bytes()[1..]);
    out.extend_from_slice(header);
    out.extend_from_slice(body);
    out
}

/// A Cinepak frame of 8 by 4 pixels, of one strip of `chunks`, with the
/// frame's flags `flags`.
fn cinepak_frame(flags: u8, chunks: &[Vec<u8>]) -> Vec<u8> {
    let strip_header: Vec<u8> = [0u16, 0, 4, 8].iter().flat_map(|v| v.to_be_bytes()).collect();
    let strip = cinepak_part(0x11, &strip_header, &chunks.concat());
    let header: Vec<u8> = [8u16, 4, 1].iter().flat_map(|v| v.to_be_bytes()).collect();
    cinepak_part(flags, &header, &strip)
}

/// ICDecompress decodes Cinepak frames to the program's 16-bit buffer,
/// as Outlaw Racers plays its films: ICLocate finds iccvid.dll for a
/// `cvid` stream and an RGB555 output, and the decoder keeps its picture
/// and codebooks from frame to frame, so a frame that skips a block
/// gives the block it had. A null frame (ICDECOMPRESS_NULLFRAME) keeps
/// the picture whatever its lpInput holds: here the key frame, which
/// would undo the second. ICM_DECOMPRESS_GET_FORMAT gives 24 bits.
/// ICLocate finds iccvid.dll for an 8-bit output too
/// (`icdecompress_maps_frames_to_an_8_bit_dibs_colours`). The program
/// ends with a bit set for each check that held.
#[test]
fn icdecompress_decodes_cinepak_frames_to_16_bits() {
    let kernel32: &[&str] = &["ExitProcess"];
    let msvfw32: &[&str] = &["ICLocate", "ICDecompress", "ICSendMessage", "ICClose"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", kernel32), ("MSVFW32.DLL", msvfw32)];
    const OUT: usize = 0x100;
    const OUT8: usize = 0x180;
    const FRAMES: usize = 0x200;
    const BITS: usize = 0x300;
    const FORMAT: usize = 0x400;
    let mut data = bitmap_info(8, 4, 24, b"cvid");
    data.resize(OUT, 0);
    data.extend(bitmap_info(8, 4, 16, &[0; 4]));
    data.resize(OUT8, 0);
    data.extend(bitmap_info(8, 4, 8, &[0; 4]));
    data.resize(FRAMES, 0);
    // A key frame: a grey V1 codebook of one entry, level 200, and both
    // blocks V1 of it.
    let books = cinepak_part(0x26, &[], &[200; 4]);
    data.extend(cinepak_frame(0, &[books, cinepak_part(0x32, &[], &[0, 0])]));
    data.resize(FRAMES + 0x40, 0);
    // The next keeps the codebook but for entry 0, now level 90, skips
    // the left block and gives the right one entry 0: flags 0, 1 0.
    let update = cinepak_part(0x27, &[], &[0x80, 0, 0, 0, 90, 90, 90, 90]);
    let blocks = cinepak_part(0x31, &[], &[0x40, 0, 0, 0, 0]);
    data.extend(cinepak_frame(1, &[update, blocks]));
    data.resize(BITS, 0);
    data.extend_from_slice(&[0xCC; 64]);
    data.resize(FORMAT + 0x100, 0);
    const ICM_DECOMPRESS_GET_FORMAT: i32 = 0x400A;
    const ICDECOMPRESS_NULLFRAME: i32 = 0x1000_0000;
    // RGB555 of grey 200 and of grey 90.
    const GREY_200: u32 = 0x6739_6739;
    const GREY_90: u32 = 0x2D6B_2D6B;
    let program = program_with(Builder::exe(BASE), false, imports, &data, |a, l| {
        let f = |name: &str| {
            let index = msvfw32.iter().position(|n| *n == name).unwrap();
            l.import(kernel32.len() + index)
        };
        let at = |offset: usize| l.at(offset as u32) as i32;
        let vidc = i32::from_le_bytes(*b"vidc");
        a.xor(ebx, ebx)?;
        push_args(a, &[vidc, 0, at(0), at(OUT8), 2])?;
        a.call(f("ICLocate"))?;
        a.test(eax, eax)?;
        a.setnz(bl)?;
        push_args(a, &[vidc, 0, at(0), at(OUT), 2])?;
        a.call(f("ICLocate"))?;
        a.mov(esi, eax)?;
        a.test(eax, eax)?;
        a.setnz(al)?;
        a.shl(al, 1)?;
        a.or(bl, al)?;
        let decompress = |a: &mut CodeAssembler, flags: i32, frame: usize| {
            push_args(a, &[0, flags, at(0), at(frame), at(OUT), at(BITS)])?;
            a.mov(dword_ptr(esp), esi)?;
            a.call(f("ICDecompress"))?;
            a.add(esp, 24)?;
            a.cmp(eax, 0)
        };
        // Rows of 8 pixels of 2 bytes; the left block's first two
        // pixels, then the right block's.
        let pixels = |y: u32, x: u32| dword_ptr(l.at(BITS as u32 + 16 * y + 2 * x));
        decompress(a, 0, FRAMES)?;
        bit_if_equal(a, 2)?;
        a.cmp(pixels(0, 0), GREY_200 as i32)?;
        bit_if_equal(a, 3)?;
        a.cmp(pixels(3, 4), GREY_200 as i32)?;
        bit_if_equal(a, 4)?;
        decompress(a, 0, FRAMES + 0x40)?;
        a.cmp(pixels(3, 0), GREY_200 as i32)?;
        bit_if_equal(a, 5)?;
        // The right block is grey 90 after the second frame, and stays
        // so through a null frame that points at the key frame.
        decompress(a, ICDECOMPRESS_NULLFRAME, FRAMES)?;
        a.cmp(pixels(0, 4), GREY_90 as i32)?;
        bit_if_equal(a, 6)?;
        push_args(a, &[0, ICM_DECOMPRESS_GET_FORMAT, at(0), at(FORMAT)])?;
        a.mov(dword_ptr(esp), esi)?;
        a.call(f("ICSendMessage"))?;
        a.cmp(word_ptr(l.at(FORMAT as u32 + 14)), 24)?;
        bit_if_equal(a, 7)?;
        a.push(esi)?;
        a.call(f("ICClose"))?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let code = run_family("icdecompress_cvid", &[("T.EXE", program)]);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

/// ICDecompress decodes Cinepak to an 8-bit DIB in the colours of its
/// table: each pixel is the index of the nearest colour. The table here
/// has black, grey 90 and grey 200, so the key frame's grey 200 is index
/// 2 and the next frame's grey 90 index 1. Windows's Cinepak codec
/// dithers to a palette of its own (#2202); Indeo 4's gives indexes of
/// its own palette, which `icm_decompress_get_palette_gives_indeo_4s`
/// checks. The program ends with a bit set for each check that held.
#[test]
fn icdecompress_maps_frames_to_an_8_bit_dibs_colours() {
    let kernel32: &[&str] = &["ExitProcess"];
    let msvfw32: &[&str] = &["ICLocate", "ICDecompress", "ICClose"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", kernel32), ("MSVFW32.DLL", msvfw32)];
    const OUT8: usize = 0x100;
    const FRAMES: usize = 0x200;
    const BITS: usize = 0x300;
    let mut data = bitmap_info(8, 4, 24, b"cvid");
    data.resize(OUT8, 0);
    let mut out8 = bitmap_info(8, 4, 8, &[0; 4]);
    out8[32..36].copy_from_slice(&3u32.to_le_bytes()); // biClrUsed
    data.extend(out8);
    data.extend_from_slice(&[0, 0, 0, 0, 90, 90, 90, 0, 200, 200, 200, 0]);
    data.resize(FRAMES, 0);
    let books = cinepak_part(0x26, &[], &[200; 4]);
    data.extend(cinepak_frame(0, &[books, cinepak_part(0x32, &[], &[0, 0])]));
    data.resize(FRAMES + 0x40, 0);
    let update = cinepak_part(0x27, &[], &[0x80, 0, 0, 0, 90, 90, 90, 90]);
    let blocks = cinepak_part(0x31, &[], &[0x40, 0, 0, 0, 0]);
    data.extend(cinepak_frame(1, &[update, blocks]));
    data.resize(BITS, 0);
    data.extend_from_slice(&[0xCC; 32]);
    let program = program_with(Builder::exe(BASE), false, imports, &data, |a, l| {
        let f = |name: &str| {
            let index = msvfw32.iter().position(|n| *n == name).unwrap();
            l.import(kernel32.len() + index)
        };
        let at = |offset: usize| l.at(offset as u32) as i32;
        a.xor(ebx, ebx)?;
        push_args(a, &[i32::from_le_bytes(*b"vidc"), 0, at(0), at(OUT8), 2])?;
        a.call(f("ICLocate"))?;
        a.mov(esi, eax)?;
        a.test(eax, eax)?;
        a.setnz(bl)?;
        let decompress = |a: &mut CodeAssembler, frame: usize| {
            push_args(a, &[0, 0, at(0), at(frame), at(OUT8), at(BITS)])?;
            a.mov(dword_ptr(esp), esi)?;
            a.call(f("ICDecompress"))?;
            a.add(esp, 24)?;
            a.cmp(eax, 0)
        };
        // Rows of 8 one-byte pixels: the left block's four, then the
        // right block's.
        let pixels = |y: u32, x: u32| dword_ptr(l.at(BITS as u32 + 8 * y + x));
        decompress(a, FRAMES)?;
        bit_if_equal(a, 1)?;
        a.cmp(pixels(0, 0), 0x0202_0202)?;
        bit_if_equal(a, 2)?;
        a.cmp(pixels(3, 4), 0x0202_0202)?;
        bit_if_equal(a, 3)?;
        decompress(a, FRAMES + 0x40)?;
        bit_if_equal(a, 4)?;
        a.cmp(pixels(0, 0), 0x0202_0202)?;
        bit_if_equal(a, 5)?;
        a.cmp(pixels(0, 4), 0x0101_0101)?;
        bit_if_equal(a, 6)?;
        // Nothing written past the 32 bytes of the picture.
        a.cmp(byte_ptr(l.at(BITS as u32 + 32)), 0)?;
        bit_if_equal(a, 7)?;
        a.push(esi)?;
        a.call(f("ICClose"))?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let code = run_family("icdecompress_8_bits", &[("T.EXE", program)]);
    assert_eq!(code, 0xFF, "the checks that failed: {:08b}", !code);
}

/// ICM_DECOMPRESS_GET_PALETTE, which Civilization II sends Indeo 4
/// before it plays its intro into an 8-bit WinG DIB, gives the codec's
/// palette after the output's BITMAPINFOHEADER and sets biClrUsed to
/// 256, as Video for Windows 1.1e's IR41.DLL does on Windows 95: the
/// static colours at 0 to 9 and 246 to 255, the codec's 234 colours at
/// 10, the darkest a grey of 25, and two blacks at 244 and 245, all 236
/// with PC_NOCOLLAPSE (4) in rgbReserved. ICM_DECOMPRESS_SET_PALETTE
/// takes that palette back, and 0 for the codec's own. Cinepak answers
/// ICERR_UNSUPPORTED to GET_PALETTE (#2202). The program ends with the
/// number of the first check that failed, or 0.
#[test]
fn icm_decompress_get_palette_gives_indeo_4s() {
    let kernel32: &[&str] = &["ExitProcess"];
    let msvfw32: &[&str] = &["ICOpen", "ICSendMessage", "ICClose"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", kernel32), ("MSVFW32.DLL", msvfw32)];
    const OUT: usize = 0x100;
    const CINEPAK: usize = 0x600;
    let mut data = bitmap_info(320, 120, 24, b"IV41");
    data.resize(OUT, 0);
    data.extend(bitmap_info(320, 120, 8, &[0; 4]));
    data.extend_from_slice(&[0xCC; 1024]);
    data.resize(CINEPAK, 0);
    data.extend(bitmap_info(8, 4, 24, b"cvid"));
    const ICM_DECOMPRESS_SET_PALETTE: i32 = 0x401D;
    const ICM_DECOMPRESS_GET_PALETTE: i32 = 0x401E;
    const ICERR_UNSUPPORTED: i32 = -1;
    let program = program_with(Builder::exe(BASE), false, imports, &data, |a, l| {
        let f = |name: &str| {
            let index = msvfw32.iter().position(|n| *n == name).unwrap();
            l.import(kernel32.len() + index)
        };
        let at = |offset: usize| l.at(offset as u32) as i32;
        let vidc = i32::from_le_bytes(*b"vidc");
        let send = |a: &mut CodeAssembler, msg: i32, dw1: i32, dw2: i32| {
            push_args(a, &[0, msg, dw1, dw2])?;
            a.mov(dword_ptr(esp), esi)?;
            a.call(f("ICSendMessage"))
        };
        // The number of the first check that failed, in ebx.
        let check = |a: &mut CodeAssembler, n: i32| {
            let mut held = a.create_label();
            a.je(held)?;
            a.test(ebx, ebx)?;
            a.jnz(held)?;
            a.mov(ebx, n)?;
            a.set_label(&mut held)?;
            a.nop()
        };
        let quad = |n: usize| dword_ptr(l.at((OUT + 40 + 4 * n) as u32));
        a.xor(ebx, ebx)?;
        push_args(a, &[vidc, i32::from_le_bytes(*b"iv41"), 2])?;
        a.call(f("ICOpen"))?;
        a.mov(esi, eax)?;
        a.test(eax, eax)?;
        a.setz(al)?;
        a.cmp(al, 0)?;
        check(a, 1)?;
        send(a, ICM_DECOMPRESS_GET_PALETTE, at(0), at(OUT))?;
        a.cmp(eax, 0)?;
        check(a, 2)?;
        a.cmp(dword_ptr(l.at((OUT + 32) as u32)), 256)?;
        check(a, 3)?;
        a.cmp(quad(0), 0)?;
        check(a, 4)?;
        a.cmp(quad(10), 0x0419_1919)?;
        check(a, 5)?;
        // The last of the codec's colours, (183, 236, 255).
        a.cmp(quad(243), 0x04B7_ECFF)?;
        check(a, 6)?;
        a.cmp(quad(245), 0x0400_0000)?;
        check(a, 7)?;
        a.cmp(quad(255), 0x00FF_FFFF)?;
        check(a, 8)?;
        send(a, ICM_DECOMPRESS_SET_PALETTE, at(OUT), 0)?;
        a.cmp(eax, 0)?;
        check(a, 9)?;
        send(a, ICM_DECOMPRESS_SET_PALETTE, 0, 0)?;
        a.cmp(eax, 0)?;
        check(a, 10)?;
        a.push(esi)?;
        a.call(f("ICClose"))?;
        push_args(a, &[vidc, i32::from_le_bytes(*b"cvid"), 2])?;
        a.call(f("ICOpen"))?;
        a.mov(esi, eax)?;
        send(a, ICM_DECOMPRESS_GET_PALETTE, at(CINEPAK), at(OUT))?;
        a.cmp(eax, ICERR_UNSUPPORTED)?;
        check(a, 11)?;
        a.push(esi)?;
        a.call(f("ICClose"))?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let code = run_family("icm_get_palette", &[("T.EXE", program)]);
    assert_eq!(code, 0, "the first check that failed");
}

/// ICSendMessage's ICM_SETSTATE (5001h) to Indeo 4, with the two
/// structures Civilization II: Multiplayer Gold Edition sends before its
/// heralds' movies, answered as Intel's ir41_32.dll (4.11.15.86)
/// answers them. Each starts with its size, `IV41`, 00010002h, a kind and
/// 2. One of 2Ch bytes, of kind 4, with the flags 80000004h in its sixth
/// dword, which leave transparent pixels alone, gets ICERR_OK, and with
/// flags of 0 ICERR_BADFLAGS (-5). One of 70h bytes, of kind 2, with
/// 80000008h there, gets ICERR_OK. A structure of another codec's, and
/// Cinepak, get ICERR_UNSUPPORTED (-1). The program ends with the number
/// of the first check that failed, or 0.
#[test]
fn icm_setstate_takes_indeo_4s_transparency_structure() {
    let kernel32: &[&str] = &["ExitProcess"];
    let msvfw32: &[&str] = &["ICOpen", "ICSendMessage", "ICClose"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", kernel32), ("MSVFW32.DLL", msvfw32)];
    const LEAVE: usize = 0x00;
    const ZERO: usize = 0x40;
    const OTHER: usize = 0x80;
    const LONG: usize = 0x100;
    let state = |size: u32, fourcc: &[u8; 4], kind: u32, flags: u32| {
        let fourcc = u32::from_le_bytes(*fourcc);
        let mut words = vec![size, fourcc, 0x0001_0002, kind, 2, flags];
        words.resize(size as usize / 4, 0);
        words
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .collect::<Vec<u8>>()
    };
    let mut data = state(0x2C, b"IV41", 4, 0x8000_0004);
    data.resize(ZERO, 0);
    data.extend(state(0x2C, b"IV41", 4, 0));
    data.resize(OTHER, 0);
    data.extend(state(0x2C, b"IV50", 4, 0x8000_0004));
    data.resize(LONG, 0);
    data.extend(state(0x70, b"IV41", 2, 0x8000_0008));
    const ICM_SETSTATE: i32 = 0x5001;
    const ICERR_UNSUPPORTED: i32 = -1;
    const ICERR_BADFLAGS: i32 = -5;
    let program = program_with(Builder::exe(BASE), false, imports, &data, |a, l| {
        let f = |name: &str| {
            let index = msvfw32.iter().position(|n| *n == name).unwrap();
            l.import(kernel32.len() + index)
        };
        let at = |offset: usize| l.at(offset as u32) as i32;
        let vidc = i32::from_le_bytes(*b"vidc");
        let send = |a: &mut CodeAssembler, dw1: i32, dw2: i32| {
            push_args(a, &[0, ICM_SETSTATE, dw1, dw2])?;
            a.mov(dword_ptr(esp), esi)?;
            a.call(f("ICSendMessage"))
        };
        // The number of the first check that failed, in ebx.
        let check = |a: &mut CodeAssembler, n: i32| {
            let mut held = a.create_label();
            a.je(held)?;
            a.test(ebx, ebx)?;
            a.jnz(held)?;
            a.mov(ebx, n)?;
            a.set_label(&mut held)?;
            a.nop()
        };
        a.xor(ebx, ebx)?;
        push_args(a, &[vidc, i32::from_le_bytes(*b"iv41"), 2])?;
        a.call(f("ICOpen"))?;
        a.mov(esi, eax)?;
        send(a, at(LEAVE), 0x2C)?;
        a.cmp(eax, 0)?;
        check(a, 1)?;
        send(a, at(ZERO), 0x2C)?;
        a.cmp(eax, ICERR_BADFLAGS)?;
        check(a, 2)?;
        send(a, at(LONG), 0x70)?;
        a.cmp(eax, 0)?;
        check(a, 3)?;
        send(a, at(OTHER), 0x2C)?;
        a.cmp(eax, ICERR_UNSUPPORTED)?;
        check(a, 4)?;
        a.push(esi)?;
        a.call(f("ICClose"))?;
        push_args(a, &[vidc, i32::from_le_bytes(*b"cvid"), 2])?;
        a.call(f("ICOpen"))?;
        a.mov(esi, eax)?;
        send(a, at(LEAVE), 0x2C)?;
        a.cmp(eax, ICERR_UNSUPPORTED)?;
        check(a, 5)?;
        a.push(esi)?;
        a.call(f("ICClose"))?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let code = run_family("icm_setstate", &[("T.EXE", program)]);
    assert_eq!(code, 0, "the first check that failed");
}

/// ICSendMessage's ICDecompressEx messages, as Leadfoot plays its Indeo
/// 5 films: ICM_DECOMPRESSEX_QUERY and _BEGIN take an ICDECOMPRESSEX
/// whose source rectangle is the whole frame and whose destination one
/// is of the frame's size, or twice it, inside a larger output, and
/// refuse another stretch (ICERR_BADFORMAT). ICM_DECOMPRESSEX writes the
/// frame there and leaves the rest of the output as it was: an 8 by 4
/// Cinepak frame at left 8 and top 4 of a bottom-up RGB555 DIB of 16 by
/// 8, so in its first four rows in memory, from byte 16. Zoomed by two
/// it fills the DIB. _END answers ICERR_OK. At the same place of a
/// top-down RGB565 DIB of 16 by 8, as Leadfoot's surface is, the frame
/// goes to its last four rows in memory. The program ends with the
/// number of the first check that failed, or 0.
#[test]
fn icdecompressex_places_the_frame_in_a_larger_output() {
    let kernel32: &[&str] = &["ExitProcess"];
    let msvfw32: &[&str] = &["ICLocate", "ICSendMessage", "ICClose"];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", kernel32), ("MSVFW32.DLL", msvfw32)];
    const OUT: usize = 0x100;
    const BIG: usize = 0x180;
    const TOP_DOWN: usize = 0x1C0;
    const FRAMES: usize = 0x200;
    const EX: usize = 0x280;
    const BITS: usize = 0x300;
    let mut data = bitmap_info(8, 4, 24, b"cvid");
    data.resize(OUT, 0);
    data.extend(bitmap_info(8, 4, 16, &[0; 4]));
    data.resize(BIG, 0);
    data.extend(bitmap_info(16, 8, 16, &[0; 4]));
    data.resize(TOP_DOWN, 0);
    // BI_BITFIELDS, with RGB565's masks after the header.
    data.extend(bitmap_info(16, -8i32 as u32, 16, &3u32.to_le_bytes()));
    for mask in [0xF800u32, 0x07E0, 0x001F] {
        data.extend_from_slice(&mask.to_le_bytes());
    }
    data.resize(FRAMES, 0);
    // A key frame: a grey V1 codebook of one entry, level 200, and both
    // blocks V1 of it.
    let books = cinepak_part(0x26, &[], &[200; 4]);
    data.extend(cinepak_frame(0, &[books, cinepak_part(0x32, &[], &[0, 0])]));
    data.resize(BITS, 0);
    data.extend_from_slice(&[0xCC; 256]);
    const ICM_DECOMPRESSEX_BEGIN: i32 = 0x403C;
    const ICM_DECOMPRESSEX_QUERY: i32 = 0x403D;
    const ICM_DECOMPRESSEX: i32 = 0x403E;
    const ICM_DECOMPRESSEX_END: i32 = 0x403F;
    const ICERR_BADFORMAT: i32 = -2;
    // RGB555 of grey 200, two pixels, and RGB565 of it.
    const GREY_200: u32 = 0x6739_6739;
    const GREY_200_565: u32 = 0xCE59_CE59;
    let program = program_with(Builder::exe(BASE), false, imports, &data, |a, l| {
        let f = |name: &str| {
            let index = msvfw32.iter().position(|n| *n == name).unwrap();
            l.import(kernel32.len() + index)
        };
        let at = |offset: usize| l.at(offset as u32) as i32;
        let vidc = i32::from_le_bytes(*b"vidc");
        // The ICDECOMPRESSEX: flags, lpbiSrc, lpSrc, lpbiDst, lpDst,
        // the destination rectangle, then the source's.
        let ex = [0, at(0), at(FRAMES), at(BIG), at(BITS), 8, 4, 8, 4, 0, 0, 8, 4];
        for (n, v) in ex.into_iter().enumerate() {
            a.mov(dword_ptr(l.at((EX + 4 * n) as u32)), v)?;
        }
        let send = |a: &mut CodeAssembler, msg: i32| {
            push_args(a, &[0, msg, at(EX), 52])?;
            a.mov(dword_ptr(esp), esi)?;
            a.call(f("ICSendMessage"))
        };
        // The number of the first check that failed, in ebx.
        let check = |a: &mut CodeAssembler, n: i32| {
            let mut held = a.create_label();
            a.je(held)?;
            a.test(ebx, ebx)?;
            a.jnz(held)?;
            a.mov(ebx, n)?;
            a.set_label(&mut held)?;
            a.nop()
        };
        a.xor(ebx, ebx)?;
        push_args(a, &[vidc, 0, at(0), at(OUT), 2])?;
        a.call(f("ICLocate"))?;
        a.mov(esi, eax)?;
        a.test(eax, eax)?;
        a.setz(al)?;
        a.cmp(al, 0)?;
        check(a, 1)?;
        send(a, ICM_DECOMPRESSEX_QUERY)?;
        a.cmp(eax, 0)?;
        check(a, 2)?;
        // A destination of 12 by 8 would stretch the frame.
        a.mov(dword_ptr(l.at((EX + 4 * 7) as u32)), 12)?;
        a.mov(dword_ptr(l.at((EX + 4 * 8) as u32)), 8)?;
        send(a, ICM_DECOMPRESSEX_QUERY)?;
        a.cmp(eax, ICERR_BADFORMAT)?;
        check(a, 3)?;
        a.mov(dword_ptr(l.at((EX + 4 * 7) as u32)), 8)?;
        a.mov(dword_ptr(l.at((EX + 4 * 8) as u32)), 4)?;
        send(a, ICM_DECOMPRESSEX_BEGIN)?;
        a.cmp(eax, 0)?;
        check(a, 4)?;
        send(a, ICM_DECOMPRESSEX)?;
        a.cmp(eax, 0)?;
        check(a, 5)?;
        // Rows of 16 pixels of 2 bytes, the bottom one first.
        let pixels = |y: u32, x: u32| dword_ptr(l.at(BITS as u32 + 32 * y + 2 * x));
        a.cmp(pixels(0, 8), GREY_200 as i32)?;
        check(a, 6)?;
        a.cmp(pixels(3, 14), GREY_200 as i32)?;
        check(a, 7)?;
        // Left of the frame and above it, the output is as it was.
        a.cmp(pixels(0, 6), 0xCCCC_CCCCu32 as i32)?;
        check(a, 8)?;
        a.cmp(pixels(4, 8), 0xCCCC_CCCCu32 as i32)?;
        check(a, 9)?;
        send(a, ICM_DECOMPRESSEX_END)?;
        a.cmp(eax, 0)?;
        check(a, 10)?;
        // Twice the frame's size, at 0, 0: the whole DIB.
        for (n, v) in [(5, 0), (6, 0), (7, 16), (8, 8)] {
            a.mov(dword_ptr(l.at((EX + 4 * n) as u32)), v)?;
        }
        send(a, ICM_DECOMPRESSEX)?;
        a.cmp(eax, 0)?;
        check(a, 11)?;
        a.cmp(pixels(7, 0), GREY_200 as i32)?;
        check(a, 12)?;
        // The two corners the frame at its own size wouldn't reach.
        a.cmp(pixels(0, 0), GREY_200 as i32)?;
        check(a, 13)?;
        a.cmp(pixels(4, 14), GREY_200 as i32)?;
        check(a, 14)?;
        // At 8, 4 of the top-down DIB: rows 4 to 7 in memory.
        let place = [(3, at(TOP_DOWN)), (5, 8), (6, 4), (7, 8), (8, 4)];
        for (n, v) in place {
            a.mov(dword_ptr(l.at((EX + 4 * n) as u32)), v)?;
        }
        send(a, ICM_DECOMPRESSEX)?;
        a.cmp(eax, 0)?;
        check(a, 15)?;
        a.cmp(pixels(4, 8), GREY_200_565 as i32)?;
        check(a, 16)?;
        a.cmp(pixels(7, 14), GREY_200_565 as i32)?;
        check(a, 17)?;
        a.cmp(pixels(3, 8), GREY_200 as i32)?;
        check(a, 18)?;
        a.cmp(pixels(4, 6), GREY_200 as i32)?;
        check(a, 19)?;
        a.push(esi)?;
        a.call(f("ICClose"))?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let code = run_family("icdecompressex_cvid", &[("T.EXE", program)]);
    assert_eq!(code, 0, "the first check that failed");
}

/// A program linked with MFC's OLE support imports OLEDLG.DLL's
/// OleUIBusyA and OLEPRO32.DLL's OleCreateFontIndirect by ordinal (8 and
/// 253), as Discworld Noir's setup does. It loads, and OleTranslateColor,
/// OLEPRO32's and OLEAUT32's, translates: an RGB colour to itself, or to
/// its PALETTERGB with a palette; a palette index to itself, if the
/// palette has the entry; a PALETTERGB to itself; a system colour to
/// GetSysColor's; and a system colour past the last or an unknown kind to
/// E_INVALIDARG, writing nothing. It takes a NULL for the result's
/// address. The program ends with the number of the first check that
/// went wrong, or 0.
#[test]
fn mfc_ole_imports_load_and_ole_translate_color_translates() {
    const OUT: u32 = 0;
    const E_INVALIDARG: u32 = 0x8007_0057;
    let imports: &[(&str, &[&str])] = &[
        ("OLEDLG.DLL", &["#8"]),
        ("OLEPRO32.DLL", &["#253", "OleTranslateColor"]),
        ("OLEAUT32.DLL", &["OleTranslateColor"]),
        ("GDI32.DLL", &["GetStockObject"]),
    ];
    // (colour, with DEFAULT_PALETTE, the result wanted, the colour
    // written or None). DEFAULT_PALETTE has 20 entries.
    let checks: [(u32, bool, u32, Option<u32>); 9] = [
        (0x0012_3456, false, 0, Some(0x0012_3456)),
        (0x0012_3456, true, 0, Some(0x0212_3456)),
        (0x0100_0013, true, 0, Some(0x0100_0013)),
        (0x0100_0014, true, E_INVALIDARG, None),
        (0x0100_0014, false, 0, Some(0x0100_0014)),
        (0x0212_3456, false, 0, Some(0x0212_3456)),
        // COLOR_WINDOW, which is white.
        (0x8000_0005, false, 0, Some(0x00FF_FFFF)),
        (0x8000_0020, false, E_INVALIDARG, None),
        (0x0300_0000, false, E_INVALIDARG, None),
    ];
    let exe = program(BASE, false, imports, &[0; 8], |a, l| {
        let mut wrong = a.create_label();
        // DEFAULT_PALETTE.
        a.push(15)?;
        a.call(l.import(4))?;
        a.mov(esi, eax)?;
        let mut number = 0;
        for function in [2, 3] {
            for (color, palette, result, written) in checks {
                number += 1;
                a.mov(ebx, number)?;
                a.mov(dword_ptr(l.at(OUT)), 0xCCCC_CCCCu32 as i32)?;
                a.push(l.at(OUT) as i32)?;
                if palette {
                    a.push(esi)?;
                } else {
                    a.push(0)?;
                }
                a.push(color as i32)?;
                a.call(l.import(function))?;
                a.cmp(eax, result as i32)?;
                a.jne(wrong)?;
                let written = written.unwrap_or(0xCCCC_CCCC);
                a.cmp(dword_ptr(l.at(OUT)), written as i32)?;
                a.jne(wrong)?;
            }
        }
        // No address for the result.
        a.mov(ebx, number + 1)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0x8000_0005u32 as i32)?;
        a.call(l.import(2))?;
        a.test(eax, eax)?;
        a.jne(wrong)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut wrong)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, out) = run("ole_translate_color", exe);
    assert_eq!(code, 0, "check {code} went wrong (OLEAUT32's from 10) {out}");
}

/// A function of OLEDLG.DLL that isn't written yet ends the program that
/// calls it, saying which it was, as a missing function does.
#[test]
fn an_oledlg_function_not_written_ends_the_program_naming_it() {
    let imports: &[(&str, &[&str])] = &[("OLEDLG.DLL", &["#8"])];
    let exe = program(BASE, false, imports, &[0; 4], |a, l| {
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.xor(eax, eax)?;
        a.ret()
    });
    let (code, out) = run("oledlg_not_written", exe);
    assert_eq!(code, 0xFF, "{out}");
    assert!(out.contains("OLEDLG.DLL's function OleUIBusyA"), "{out}");
}

/// A function of OLEPRO32.DLL that isn't written yet and returns an
/// HRESULT fails with E_NOTIMPL when guest code (a DLL of the
/// `win32_dlls` folder) calls it, popping its arguments: 0 would be
/// S_OK, and the caller would use the class object it didn't get.
#[test]
fn an_olepro32_function_not_written_fails_guest_code_with_e_notimpl() {
    let call_font = |a: &mut CodeAssembler, l: &Layout| {
        for _ in 0..3 {
            a.push(0)?;
        }
        a.call(l.import(0))?;
        a.ret()
    };
    let main = |a: &mut CodeAssembler, _: &Layout| {
        a.mov(eax, 1)?;
        a.ret_1(12)
    };
    let dll = module_image(
        DLL_BASE,
        Some("OLEUSER.DLL"),
        &[("OLEPRO32.DLL", &["#256"])],
        &[0; 0x10],
        &[("", &main), ("CallFont", &call_font)],
        &[],
    );
    let imports: &[(&str, &[&str])] = &[("OLEUSER.DLL", &["CallFont"])];
    let exe = program(BASE, false, imports, &[0; 4], |a, l| {
        a.xor(ebx, ebx)?;
        a.mov(esi, esp)?;
        a.call(l.import(0))?;
        a.cmp(eax, 0x8000_4001u32 as i32)?;
        check(a, false, 0)?;
        a.cmp(esp, esi)?;
        check(a, false, 1)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, out) = run_with_guest_dll("olepro32_guest", exe, "OLEUSER.DLL", dll, false);
    assert_eq!(code, 3, "the checks that failed: {:02b} {out}", !code & 3);
}

/// A version 3.0 FNT raster font of the face `face`, `height` pixels
/// high, with the characters 20h to 22h: a blank 3 pixels wide, a bar 2
/// wide and a glyph 9 wide, as a .FON file's RT_FONT resource holds it.
fn fnt(face: &str, height: u16) -> Vec<u8> {
    let mut d = vec![0u8; 0x94];
    d[0..2].copy_from_slice(&0x300u16.to_le_bytes());
    d[0x4A..0x4C].copy_from_slice(&(height - 2).to_le_bytes());
    d[0x4C..0x4E].copy_from_slice(&1u16.to_le_bytes());
    d[0x53..0x55].copy_from_slice(&700u16.to_le_bytes());
    d[0x58..0x5A].copy_from_slice(&height.to_le_bytes());
    d[0x5A] = 0x21; // FF_SWISS, variable pitch
    d[0x5B..0x5D].copy_from_slice(&4u16.to_le_bytes());
    d[0x5F] = 0x20;
    d[0x60] = 0x22;
    // Each character's width and where its bits are, and the sentinel.
    let widths = [3u16, 2, 9, 0];
    let columns = [1usize, 1, 2, 1];
    let start = d.len() + 6 * widths.len();
    let mut bits = Vec::new();
    for (&w, &c) in widths.iter().zip(&columns) {
        d.extend(w.to_le_bytes());
        d.extend(((start + bits.len()) as u32).to_le_bytes());
        bits.extend(vec![0xC0u8; c * height as usize]);
    }
    d.extend(bits);
    let face_at = d.len() as u32;
    d[0x69..0x6D].copy_from_slice(&face_at.to_le_bytes());
    d.extend(face.as_bytes());
    d.push(0);
    let size = d.len() as u32;
    d[2..6].copy_from_slice(&size.to_le_bytes());
    d
}

/// A .FON file: a 16-bit NE module whose RT_FONT resources are `fonts`.
fn fon(fonts: &[Vec<u8>]) -> Vec<u8> {
    let ne = 0x40;
    let mut d = vec![0u8; ne + 0x40];
    d[0..2].copy_from_slice(b"MZ");
    d[0x3C..0x40].copy_from_slice(&(ne as u32).to_le_bytes());
    d[ne..ne + 2].copy_from_slice(b"NE");
    d[ne + 0x24..ne + 0x26].copy_from_slice(&0x40u16.to_le_bytes());
    // The resource table: an alignment shift of 4, one type (RT_FONT)
    // with an entry for each font, and the zero type that ends it.
    d.extend(4u16.to_le_bytes());
    d.extend(0x8008u16.to_le_bytes());
    d.extend((fonts.len() as u16).to_le_bytes());
    d.extend([0; 4]);
    let entries = d.len();
    d.resize(entries + 12 * fonts.len() + 2, 0);
    for (i, f) in fonts.iter().enumerate() {
        let at = d.len().next_multiple_of(16);
        let e = entries + 12 * i;
        d[e..e + 2].copy_from_slice(&((at >> 4) as u16).to_le_bytes());
        d[e + 2..e + 4].copy_from_slice(&(f.len().div_ceil(16) as u16).to_le_bytes());
        d.resize(at, 0);
        d.extend(f);
    }
    d
}

/// DeleteObject of a memory DC deletes it as DeleteDC does, and the
/// bitmap selected into it can go into another DC; DeleteObject of
/// GetDC's DC returns TRUE and leaves it until ReleaseDC. A probe on
/// Windows 98 SE gives the same (#2161), and Beetle Crazy Cup's CD
/// launcher frees the memory DC of every paint so. Its exit code: one
/// bit each for DeleteObject's TRUE on the memory DC, the bitmap's
/// SelectObject into a second DC, the first DC gone (GetObjectType 0),
/// DeleteObject's TRUE on the screen DC, and that DC still a DC
/// (GetObjectType OBJ_DC).
#[test]
fn deleteobject_deletes_a_memory_dc_and_keeps_a_window_dc() {
    let names: &[&str] = &[
        "CreateCompatibleDC",
        "CreateCompatibleBitmap",
        "SelectObject",
        "DeleteObject",
        "GetObjectType",
    ];
    let imports: &[(&str, &[&str])] = &[("GDI32.DLL", names), ("USER32.DLL", &["GetDC"])];
    let exe = program(BASE, false, imports, &[0; 4], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let (object_type, get_dc) = (f("GetObjectType"), l.import(names.len()));
        let bit = |a: &mut CodeAssembler, n: u32| -> Result<(), IcedError> {
            a.neg(eax)?;
            a.sbb(eax, eax)?;
            a.and(eax, 1 << n)?;
            a.or(ebx, eax)
        };
        a.xor(ebx, ebx)?;
        a.push(0)?;
        a.call(f("CreateCompatibleDC"))?;
        a.mov(esi, eax)?;
        a.push(8)?;
        a.push(8)?;
        a.push(esi)?;
        a.call(f("CreateCompatibleBitmap"))?;
        a.mov(edi, eax)?;
        a.push(edi)?;
        a.push(esi)?;
        a.call(f("SelectObject"))?;
        a.push(esi)?;
        a.call(f("DeleteObject"))?;
        bit(a, 0)?;
        a.push(0)?;
        a.call(f("CreateCompatibleDC"))?;
        a.push(edi)?;
        a.push(eax)?;
        a.call(f("SelectObject"))?;
        bit(a, 1)?;
        a.push(esi)?;
        a.call(object_type)?;
        a.cmp(eax, 0)?;
        a.sete(al)?;
        a.movzx(eax, al)?;
        bit(a, 2)?;
        a.push(0)?;
        a.call(get_dc)?;
        a.mov(esi, eax)?;
        a.push(esi)?;
        a.call(f("DeleteObject"))?;
        bit(a, 3)?;
        a.push(esi)?;
        a.call(object_type)?;
        a.cmp(eax, 3)?;
        a.sete(al)?;
        a.movzx(eax, al)?;
        bit(a, 4)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let mut cpu = machine_with("deleteobject_dc", &[("T.EXE", exe)]);
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0x1F);
}

/// The stock 1x1 bitmap a memory DC starts with goes back into two DCs
/// at once, as it does when a program puts each DC's old bitmap back to
/// free its own: Windows keeps a program's bitmap to one DC, but not
/// that one. Civilization II's Civilopedia stops with "Internal Error"
/// when the second SelectObject fails. A program selects a bitmap of
/// its own into each of two memory DCs, tries the first DC's into the
/// second, and then selects the bitmap each replaced back. Its exit
/// code: one bit each for the two old bitmaps being one, the first
/// SelectObject of it back, the second, DeleteObject of each of its own
/// bitmaps, and the first DC's bitmap refused by the second DC.
#[test]
fn the_default_bitmap_goes_back_into_two_dcs() {
    let names: &[&str] = &[
        "CreateCompatibleDC",
        "CreateCompatibleBitmap",
        "SelectObject",
        "DeleteObject",
    ];
    let imports: &[(&str, &[&str])] = &[("GDI32.DLL", names)];
    let exe = program(BASE, false, imports, &[0; 4], |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let bit = |a: &mut CodeAssembler, n: u32| -> Result<(), IcedError> {
            a.neg(eax)?;
            a.sbb(eax, eax)?;
            a.and(eax, 1 << n)?;
            a.or(ebx, eax)
        };
        a.xor(ebx, ebx)?;
        // esi, edi: the DCs; [esp+0], [esp+4]: their bitmaps; [esp+8],
        // [esp+12]: the bitmaps those replaced.
        a.sub(esp, 16)?;
        a.push(0)?;
        a.call(f("CreateCompatibleDC"))?;
        a.mov(esi, eax)?;
        a.push(0)?;
        a.call(f("CreateCompatibleDC"))?;
        a.mov(edi, eax)?;
        for (dc, at) in [(esi, 0), (edi, 4)] {
            a.push(8)?;
            a.push(8)?;
            a.push(dc)?;
            a.call(f("CreateCompatibleBitmap"))?;
            a.mov(dword_ptr(esp + at), eax)?;
            a.push(eax)?;
            a.push(dc)?;
            a.call(f("SelectObject"))?;
            a.mov(dword_ptr(esp + at + 8), eax)?;
        }
        a.mov(eax, dword_ptr(esp + 8))?;
        a.cmp(eax, dword_ptr(esp + 12))?;
        a.sete(al)?;
        a.movzx(eax, al)?;
        bit(a, 0)?;
        a.push(dword_ptr(esp))?;
        a.push(edi)?;
        a.call(f("SelectObject"))?;
        a.cmp(eax, 0)?;
        a.sete(al)?;
        a.movzx(eax, al)?;
        bit(a, 5)?;
        for (dc, at, n) in [(esi, 8, 1), (edi, 12, 2)] {
            a.push(dword_ptr(esp + at))?;
            a.push(dc)?;
            a.call(f("SelectObject"))?;
            bit(a, n)?;
        }
        for (at, n) in [(0, 3), (4, 4)] {
            a.push(dword_ptr(esp + at))?;
            a.call(f("DeleteObject"))?;
            bit(a, n)?;
        }
        a.add(esp, 16)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let mut cpu = machine_with("default_bitmap_two_dcs", &[("T.EXE", exe)]);
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0x3F);
}

/// A program adds F.FON, a file of two sizes of the face "Test Face",
/// with AddFontResourceA, measures two characters in a font of the face
/// 12 pixels high and counts the sizes EnumFontsA lists of the face. Its
/// exit code: the width in the low 4 bits, the sizes listed in the next
/// 2, and the fonts AddFontResourceA added in the 2 above them.
#[test]
fn a_font_file_a_program_adds_is_listed_and_drawn() {
    let names: &[&str] = &[
        "AddFontResourceA",
        "CreateCompatibleDC",
        "CreateFontIndirectA",
        "SelectObject",
        "GetTextExtentPoint32A",
        "EnumFontsA",
    ];
    let imports: &[(&str, &[&str])] = &[("GDI32.DLL", names)];
    // The file's name at 0, a LOGFONTA at 0x10, the text at 0x50, a SIZE
    // at 0x58, the count of sizes listed at 0x60 and the face at 0x64.
    let mut data = b"F.FON\0".to_vec();
    data.resize(0x10, 0);
    data.extend(12i32.to_le_bytes());
    data.resize(0x10 + 28, 0);
    data.extend(b"Test Face");
    data.resize(0x50, 0);
    data.extend(b"!\"");
    data.resize(0x64, 0);
    data.extend(b"Test Face\0");
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut proc = a.create_label();
        a.xor(ebx, ebx)?;
        a.push(l.at(0) as i32)?;
        a.call(f("AddFontResourceA"))?;
        a.shl(eax, 6)?;
        a.or(ebx, eax)?;
        a.push(0)?;
        a.call(f("CreateCompatibleDC"))?;
        a.mov(esi, eax)?;
        a.push(l.at(0x10) as i32)?;
        a.call(f("CreateFontIndirectA"))?;
        a.push(eax)?;
        a.push(esi)?;
        a.call(f("SelectObject"))?;
        a.push(l.at(0x58) as i32)?;
        a.push(2)?;
        a.push(l.at(0x50) as i32)?;
        a.push(esi)?;
        a.call(f("GetTextExtentPoint32A"))?;
        a.or(ebx, dword_ptr(l.at(0x58)))?;
        a.push(0)?;
        push_label(a, proc)?;
        a.push(l.at(0x64) as i32)?;
        a.push(esi)?;
        a.call(f("EnumFontsA"))?;
        a.mov(eax, dword_ptr(l.at(0x60)))?;
        a.shl(eax, 4)?;
        a.or(eax, ebx)?;
        a.ret()?;
        // The callback: count the font, go on.
        a.set_label(&mut proc)?;
        a.inc(dword_ptr(l.at(0x60)))?;
        a.mov(eax, 1)?;
        a.ret_1(16)
    });
    let file = fon(&[fnt("Test Face", 12), fnt("Test Face", 24)]);
    let mut cpu = machine_with("font_file", &[("T.EXE", exe), ("F.FON", file)]);
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    // Two fonts added, both sizes listed, and "!\"" 2 + 9 pixels wide.
    assert_eq!(cpu.errorlevel, 2 << 6 | 2 << 4 | 11);
}

/// Windows 95 and 98 load the installed fonts as they start: the files
/// the registry's `CurrentVersion\Fonts` key lists and those of WIN.INI's
/// `[Fonts]`. A setup that installed one added it with AddFontResourceA,
/// which lasts until Windows ends, so a later start finds the font only
/// this way (Encarta 97's "MS Reference 1", issue #1989). The registry
/// names a TrueType file in the system folder by its full path, as
/// Encarta's setup does, and WIN.INI a raster font by a bare name, which
/// is looked for in the fonts, Windows and system folders, and the
/// TrueType file again by a bare name. A file that isn't there is left
/// out. A program that never added a font then gets the faces it asks
/// for. It then adds the TrueType file itself by a name relative to its
/// folder, which is the same file, and EnumFontFamiliesA lists the
/// TrueType face once. Its exit code: the TrueType face matched in bit
/// 0, the raster face in bit 1, AddFontResourceA's success in bit 2, and
/// the count of fonts listed of the TrueType face above them.
#[test]
fn installed_fonts_are_loaded_as_windows_starts() {
    let names: &[&str] = &[
        "AddFontResourceA",
        "CreateCompatibleDC",
        "CreateFontIndirectA",
        "SelectObject",
        "GetTextFaceA",
        "EnumFontFamiliesA",
    ];
    let imports: &[(&str, &[&str])] = &[("GDI32.DLL", names), ("KERNEL32.DLL", &["lstrcmpA"])];
    // LOGFONTAs at 0 and 0x40, GetTextFaceA's buffer at 0x80, the faces
    // asked for at 0xA0 and 0xB0, the count of fonts listed at 0xC0 and
    // the TrueType file's name relative to the program's folder at 0xD0.
    let mut data = vec![0u8; 0xF0];
    data[0..4].copy_from_slice(&(-16i32).to_le_bytes());
    data[28..36].copy_from_slice(b"Reg Face");
    data[0x40..0x44].copy_from_slice(&12i32.to_le_bytes());
    data[0x40 + 28..0x40 + 36].copy_from_slice(b"Ini Face");
    data[0xA0..0xA8].copy_from_slice(b"Reg Face");
    data[0xB0..0xB8].copy_from_slice(b"Ini Face");
    data[0xD0..0xEA].copy_from_slice(b"WINDOWS\\SYSTEM\\REGFACE.TTF");
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut proc = a.create_label();
        a.xor(ebx, ebx)?;
        a.push(0)?;
        a.call(f("CreateCompatibleDC"))?;
        a.mov(esi, eax)?;
        for (bit, log, face) in [(0, 0, 0xA0), (1, 0x40, 0xB0)] {
            a.push(l.at(log) as i32)?;
            a.call(f("CreateFontIndirectA"))?;
            a.push(eax)?;
            a.push(esi)?;
            a.call(f("SelectObject"))?;
            a.push(l.at(0x80) as i32)?;
            a.push(32)?;
            a.push(esi)?;
            a.call(f("GetTextFaceA"))?;
            a.push(l.at(face) as i32)?;
            a.push(l.at(0x80) as i32)?;
            a.call(l.import(names.len()))?;
            a.test(eax, eax)?;
            check(a, false, bit)?;
        }
        a.push(l.at(0xD0) as i32)?;
        a.call(f("AddFontResourceA"))?;
        a.test(eax, eax)?;
        check(a, true, 2)?;
        a.push(0)?;
        push_label(a, proc)?;
        a.push(l.at(0xA0) as i32)?;
        a.push(esi)?;
        a.call(f("EnumFontFamiliesA"))?;
        a.mov(eax, dword_ptr(l.at(0xC0)))?;
        a.shl(eax, 3)?;
        a.or(eax, ebx)?;
        a.ret()?;
        // The callback: count the font, go on.
        a.set_label(&mut proc)?;
        a.inc(dword_ptr(l.at(0xC0)))?;
        a.mov(eax, 1)?;
        a.ret_1(16)
    });
    let test = "installed_fonts";
    let mut cpu = machine_with(test, &[("T.EXE", exe)]);
    let base = PathBuf::from("target/test_win32").join(test);
    let system = base.join("WINDOWS").join("SYSTEM");
    fs::create_dir_all(&system).unwrap();
    let ttf = rust_dos::win32::gdi32::sample_truetype("Reg Face");
    fs::write(system.join("REGFACE.TTF"), ttf).unwrap();
    fs::write(system.join("INIFACE.FON"), fon(&[fnt("Ini Face", 12)])).unwrap();
    let registry = "REGEDIT4\r\n\r\n\
        [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\Fonts]\r\n\
        \"Reg Face (TrueType)\"=\"C:\\\\WINDOWS\\\\SYSTEM\\\\REGFACE.TTF\"\r\n\
        \"Gone (TrueType)\"=\"GONE.TTF\"\r\n";
    fs::write(base.join("REGISTRY.REG"), registry).unwrap();
    let win_ini = "[Fonts]\r\nIni Face 12=INIFACE.FON\r\n\
                   Reg Face (TrueType)=REGFACE.TTF\r\nGone=GONE.FON\r\n";
    fs::write(base.join("WINDOWS").join("WIN.INI"), win_ini).unwrap();
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 1 << 3 | 0b111);
}

/// A Windows 3.1 WIN.INI lists in `[Fonts]` files of faces GDI has
/// built in: `SSERIFE.FON` for MS Sans Serif, and Arial's TrueType file
/// through its `ARIAL.FOT`, which the registry lists again as
/// `ARIAL.TTF`, as a setup such as Encarta 97's writes it. Windows has
/// each face once, from the file, so EnumFontFamiliesA lists MS Sans
/// Serif's one size once and Arial once: the built-in face is left out
/// where a file has it, and the .FOT and the TrueType file it names are
/// one font. A line that starts with ';' is a comment, whose file isn't
/// loaded. EnumFontFamiliesExA lists Arial in the one character set the
/// file has, Latin 1, and not the built-in face in the others, as a font
/// asking for Arial in any of them is realized from the file. The exit
/// code is the count of fonts listed for each face, two bits each: MS
/// Sans Serif's, Arial's above, the comment's face's above, and
/// EnumFontFamiliesExA's of Arial at the top.
#[test]
fn installed_fonts_list_each_face_once() {
    let names: &[&str] = &[
        "CreateCompatibleDC",
        "EnumFontFamiliesA",
        "EnumFontFamiliesExA",
    ];
    let imports: &[(&str, &[&str])] = &[("GDI32.DLL", names)];
    // The faces at 0, 0x20 and 0x40, their counts at 0x60, 0x64, 0x68,
    // EnumFontFamiliesExA's LOGFONTA (Arial, DEFAULT_CHARSET) at 0x70
    // and its count at 0xAC.
    let mut data = vec![0u8; 0xB0];
    data[0..13].copy_from_slice(b"MS Sans Serif");
    data[0x20..0x25].copy_from_slice(b"Arial");
    data[0x40..0x4C].copy_from_slice(b"Comment Face");
    data[0x70 + 23] = 1;
    data[0x70 + 28..0x70 + 33].copy_from_slice(b"Arial");
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut proc = a.create_label();
        a.push(0)?;
        a.call(l.import(0))?;
        a.mov(esi, eax)?;
        for (face, count) in [(0, 0x60), (0x20, 0x64), (0x40, 0x68)] {
            a.push(l.at(count) as i32)?;
            push_label(a, proc)?;
            a.push(l.at(face) as i32)?;
            a.push(esi)?;
            a.call(l.import(1))?;
        }
        a.push(0)?;
        a.push(l.at(0xAC) as i32)?;
        push_label(a, proc)?;
        a.push(l.at(0x70) as i32)?;
        a.push(esi)?;
        a.call(l.import(2))?;
        a.mov(eax, dword_ptr(l.at(0xAC)))?;
        a.shl(eax, 2)?;
        a.or(eax, dword_ptr(l.at(0x68)))?;
        a.shl(eax, 2)?;
        a.or(eax, dword_ptr(l.at(0x64)))?;
        a.shl(eax, 2)?;
        a.or(eax, dword_ptr(l.at(0x60)))?;
        a.ret()?;
        // The callback: count the font in the dword its lParam points
        // at, go on.
        a.set_label(&mut proc)?;
        a.mov(eax, dword_ptr(esp + 16))?;
        a.inc(dword_ptr(eax))?;
        a.mov(eax, 1)?;
        a.ret_1(16)
    });
    let test = "installed_fonts_once";
    let mut cpu = machine_with(test, &[("T.EXE", exe)]);
    let base = PathBuf::from("target/test_win32").join(test);
    let system = base.join("WINDOWS").join("SYSTEM");
    fs::create_dir_all(&system).unwrap();
    let ttf = rust_dos::win32::gdi32::sample_truetype("Arial");
    let fot = rust_dos::win32::gdi32::sample_fot("ARIAL.TTF", &ttf);
    fs::write(system.join("ARIAL.TTF"), ttf).unwrap();
    fs::write(system.join("ARIAL.FOT"), fot).unwrap();
    fs::write(system.join("SSERIFE.FON"), fon(&[fnt("MS Sans Serif", 13)])).unwrap();
    fs::write(system.join("COMMENT.FON"), fon(&[fnt("Comment Face", 12)])).unwrap();
    let registry = "REGEDIT4\r\n\r\n\
        [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\Fonts]\r\n\
        \"Arial (TrueType)\"=\"ARIAL.TTF\"\r\n";
    fs::write(base.join("REGISTRY.REG"), registry).unwrap();
    let win_ini = "[Fonts]\r\nMS Sans Serif 8,10,12,14,18,24 (VGA res)=SSERIFE.FON\r\n\
                   Arial (TrueType)=ARIAL.FOT\r\n;Comment Face=COMMENT.FON\r\n";
    fs::write(base.join("WINDOWS").join("WIN.INI"), win_ini).unwrap();
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 1 << 6 | 1 << 2 | 1);
}

/// A program asks CreateScalableFontResourceA for a .FOT of `ttf`, with
/// the last error set to 55h before, and ends with the result in bit 7
/// and the last error after it below that.
fn scalable_font_resource(test: &str, ttf: &[u8]) -> u8 {
    let imports: &[(&str, &[&str])] = &[
        ("GDI32.DLL", &["CreateScalableFontResourceA"]),
        ("KERNEL32.DLL", &["GetLastError", "SetLastError"]),
    ];
    let mut data = b"Q.FOT\0".to_vec();
    data.resize(0x10, 0);
    data.extend(ttf);
    data.push(0);
    let exe = program(BASE, false, imports, &data, |a, l| {
        a.push(0x55)?;
        a.call(l.import(2))?;
        a.push(0)?;
        a.push(l.at(0x10) as i32)?;
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.shl(eax, 7)?;
        a.mov(ebx, eax)?;
        a.call(l.import(1))?;
        a.or(eax, ebx)?;
        a.ret()
    });
    let file = fon(&[fnt("Test Face", 12)]);
    let mut cpu = machine_with(test, &[("T.EXE", exe), ("F.FON", file)]);
    assert!(run_to_exit(&mut cpu, 200), "{:?}", printed(&cpu));
    cpu.errorlevel
}

/// Windows 98 SE's CreateScalableFontResourceA fails for a file that
/// isn't TrueType (a .FON here) without setting an error, and for a file
/// that isn't there with ERROR_FILE_NOT_FOUND (2). It writes no .FOT
/// either way.
#[test]
fn create_scalable_font_resource_takes_only_truetype() {
    assert_eq!(scalable_font_resource("scalable_font", b"F.FON"), 0x55);
    assert_eq!(scalable_font_resource("scalable_missing", b"NONE.TTF"), 2);
}

/// An argument for `call_pushing`: a number or a register's value.
#[derive(Clone, Copy)]
enum Pushed {
    Imm(i32),
    Reg(AsmRegister32),
}

/// Call `function` with `args`, pushed last first, as stdcall takes them.
fn call_pushing(
    a: &mut CodeAssembler,
    function: AsmMemoryOperand,
    args: &[Pushed],
) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        match arg {
            Pushed::Imm(v) => a.push(v)?,
            Pushed::Reg(r) => a.push(r)?,
        }
    }
    a.call(function)
}

/// WinG's WING32.DLL, which 32-bit games of 1995 import and their setups
/// installed: WinGRecommendDIBFormat gives an 8-bit bottom-up format;
/// WinGCreateBitmap makes a DIB section of a BITMAPINFO and writes its
/// bits' address, which WinGGetDIBPointer gives with the header;
/// WinGBitBlt and WinGStretchBlt copy between two WinG DCs; the colour
/// table functions read and write the selected bitmap's table; and the
/// halftone palette and brush are made. The program ends with the
/// number of the first check that went wrong, or 0.
#[test]
fn wing32_makes_dib_bitmaps_and_blits_between_them() {
    use Pushed::{Imm, Reg};
    let wing: &[&str] = &[
        "WinGRecommendDIBFormat",
        "WinGCreateDC",
        "WinGCreateBitmap",
        "WinGGetDIBPointer",
        "WinGBitBlt",
        "WinGStretchBlt",
        "WinGGetDIBColorTable",
        "WinGSetDIBColorTable",
        "WinGCreateHalftonePalette",
        "WinGCreateHalftoneBrush",
    ];
    let imports: &[(&str, &[&str])] = &[("WING32.DLL", wing), ("GDI32.DLL", &["SelectObject"])];
    let names: Vec<&str> = imports.iter().flat_map(|(_, n)| n.iter().copied()).collect();
    // The BITMAPINFO at 0 with two colours at 0x28, the bits' addresses
    // at 0x80 and 0x84, colours read at 0x90, a header at 0x100.
    let (info, bits1, bits2, read, header) = (0u32, 0x80, 0x84, 0x90, 0x100);
    let mut data = vec![0; 0x140];
    data[0x28..0x30].copy_from_slice(&[0x33, 0x22, 0x11, 0, 0x66, 0x55, 0x44, 0]);
    let exe = program(BASE, false, imports, &data, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let at = |offset: u32| Imm(l.at(offset) as i32);
        let mut wrong = a.create_label();
        let mut number = 0;
        // Check that the doubleword at `offset` of the data is `value`.
        let mut expect = |a: &mut CodeAssembler, offset: u32, value: i32| {
            number += 1;
            a.mov(ebx, number)?;
            a.cmp(dword_ptr(l.at(offset)), value)?;
            a.jne(wrong)
        };
        // EAX kept at 0x130 to check it.
        let keep = |a: &mut CodeAssembler| a.mov(dword_ptr(l.at(0x130)), eax);

        call_pushing(a, f("WinGRecommendDIBFormat"), &[at(info)])?;
        keep(a)?;
        expect(a, 0x130, 1)?;
        expect(a, info, 40)?;
        expect(a, info + 8, 1)?;
        expect(a, info + 4, 1)?;
        expect(a, info + 12, 0x0008_0001)?;
        // 4 by 4 pixels, top-down, two colours.
        a.mov(dword_ptr(l.at(info + 4)), 4)?;
        a.mov(dword_ptr(l.at(info + 8)), -4)?;
        a.mov(dword_ptr(l.at(info + 32)), 2)?;
        // A DC in ESI and one in EDI, each with a bitmap selected; the
        // second bitmap's handle stays in EBP.
        for (dc, out) in [(esi, bits1), (edi, bits2)] {
            call_pushing(a, f("WinGCreateDC"), &[])?;
            a.mov(dc, eax)?;
            call_pushing(a, f("WinGCreateBitmap"), &[Reg(dc), at(info), at(out)])?;
            a.mov(ebp, eax)?;
            call_pushing(a, f("SelectObject"), &[Reg(dc), Reg(ebp)])?;
        }
        call_pushing(a, f("WinGGetDIBPointer"), &[Reg(ebp), at(header)])?;
        keep(a)?;
        a.mov(eax, dword_ptr(l.at(bits2)))?;
        a.mov(ebx, 100)?;
        a.test(eax, eax)?;
        a.je(wrong)?;
        a.cmp(eax, dword_ptr(l.at(0x130)))?;
        a.jne(wrong)?;
        expect(a, header + 4, 4)?;
        expect(a, header + 8, -4)?;
        // Index 1 in the first row of the first bitmap, copied to the
        // second's first row, then stretched to its rows 1 and 2.
        a.mov(eax, dword_ptr(l.at(bits1)))?;
        a.mov(dword_ptr(eax), 0x0101_0101)?;
        let blt = [Reg(edi), Imm(0), Imm(0), Imm(4), Imm(1), Reg(esi), Imm(0), Imm(0)];
        call_pushing(a, f("WinGBitBlt"), &blt)?;
        keep(a)?;
        expect(a, 0x130, 1)?;
        let stretch = [
            Reg(edi),
            Imm(0),
            Imm(1),
            Imm(4),
            Imm(2),
            Reg(esi),
            Imm(0),
            Imm(0),
            Imm(4),
            Imm(1),
        ];
        call_pushing(a, f("WinGStretchBlt"), &stretch)?;
        keep(a)?;
        expect(a, 0x130, 1)?;
        for (row, value) in [(0, 0x0101_0101), (1, 0x0101_0101), (2, 0x0101_0101), (3, 0)] {
            a.mov(eax, dword_ptr(l.at(bits2)))?;
            a.mov(eax, dword_ptr(eax + 4 * row))?;
            keep(a)?;
            expect(a, 0x130, value)?;
        }
        // The colour table: entry 1 read, then entry 0 set to entry 1's
        // colour and read back.
        let get = [Reg(esi), Imm(1), Imm(1), at(read)];
        call_pushing(a, f("WinGGetDIBColorTable"), &get)?;
        keep(a)?;
        expect(a, 0x130, 1)?;
        expect(a, read, 0x0044_5566)?;
        let set = [Reg(esi), Imm(0), Imm(1), at(0x2C)];
        call_pushing(a, f("WinGSetDIBColorTable"), &set)?;
        keep(a)?;
        expect(a, 0x130, 1)?;
        let get = [Reg(esi), Imm(0), Imm(1), at(read + 4)];
        call_pushing(a, f("WinGGetDIBColorTable"), &get)?;
        expect(a, read + 4, 0x0044_5566)?;
        call_pushing(a, f("WinGCreateHalftonePalette"), &[])?;
        a.mov(ebx, 200)?;
        a.test(eax, eax)?;
        a.je(wrong)?;
        let brush = [Reg(esi), Imm(0xFF), Imm(0)];
        call_pushing(a, f("WinGCreateHalftoneBrush"), &brush)?;
        a.mov(ebx, 201)?;
        a.test(eax, eax)?;
        a.je(wrong)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut wrong)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, out) = run("wing32", exe);
    assert_eq!(code, 0, "check {code} went wrong {out}");
}

/// Where GDI32's image is, and where its stubs start in it.
const GDI32_BASE: u32 = 0xBFF3_0000;
const STUBS_RVA: u32 = 0x1000;

/// The running process's memory at `lin`, through its page tables.
fn peek(cpu: &mut Cpu, lin: u32, data: &mut [u8]) {
    for (i, byte) in data.iter_mut().enumerate() {
        let phys = cpu.lin_to_phys(lin + i as u32, false, false).unwrap();
        *byte = cpu.bus.read_8(phys as usize);
    }
}

fn peek_32(cpu: &mut Cpu, lin: u32) -> u32 {
    let mut bytes = [0; 4];
    peek(cpu, lin, &mut bytes);
    u32::from_le_bytes(bytes)
}

fn poke(cpu: &mut Cpu, lin: u32, data: &[u8]) {
    for (i, &byte) in data.iter().enumerate() {
        let phys = cpu.lin_to_phys(lin + i as u32, false, false).unwrap();
        cpu.bus.write_8(phys as usize, byte);
    }
}

/// GDI32's export directory in the running process: its function count,
/// and where its function, name and name ordinal tables are.
fn gdi32_exports(cpu: &mut Cpu) -> (u32, u32, u32, u32, u32) {
    exports_at(cpu, GDI32_BASE)
}

/// `gdi32_exports` of the image at `base`.
fn exports_at(cpu: &mut Cpu, base: u32) -> (u32, u32, u32, u32, u32) {
    let pe = base + peek_32(cpu, base + 0x3C);
    let dir = base + peek_32(cpu, pe + 0x78);
    let functions = peek_32(cpu, dir + 20);
    let names = peek_32(cpu, dir + 24);
    let tables = [28, 32, 36].map(|at| base + peek_32(cpu, dir + at));
    (functions, names, tables[0], tables[1], tables[2])
}

/// Where GDI32's export directory has the address of its export `name`.
fn gdi32_export(cpu: &mut Cpu, name: &str) -> u32 {
    let (_, names, function_table, name_table, ordinal_table) = gdi32_exports(cpu);
    let wanted = [name.as_bytes(), &[0]].concat();
    let index = (0..names)
        .find(|&i| {
            let at = GDI32_BASE + peek_32(cpu, name_table + 4 * i);
            let mut text = vec![0u8; wanted.len()];
            peek(cpu, at, &mut text);
            text == wanted
        })
        .map(|i| {
            let mut ordinal = [0u8; 2];
            peek(cpu, ordinal_table + 2 * i, &mut ordinal);
            u16::from_le_bytes(ordinal) as u32
        })
        .unwrap_or_else(|| panic!("GDI32 exports {name}"));
    function_table + 4 * index
}

/// Turn the running process's GDI32 image into what a build from before
/// CreateScalableFontResourceA went into the middle of GDI32's table
/// (#1583) made, and its imports into what that build bound: the stubs
/// after the entry's place one place earlier, each trapping with its
/// place, the slot after them empty, and the exports and the import
/// table slots `iat` that point at them 8 bytes earlier.
fn without_create_scalable_font_resource(cpu: &mut Cpu, iat: &[u32]) {
    let (functions, _, function_table, _, _) = gdi32_exports(cpu);
    let entry = gdi32_export(cpu, "CreateScalableFontResourceA");
    let inserted = peek_32(cpu, entry);
    let k = (inserted - STUBS_RVA) / 8;
    let mut stubs = Vec::new();
    loop {
        let mut stub = [0u8; 8];
        peek(cpu, GDI32_BASE + STUBS_RVA + 8 * stubs.len() as u32, &mut stub);
        if stub[..2] != [0xFE, 0x3E] {
            break;
        }
        stubs.push(stub);
    }
    let n = stubs.len() as u32;
    let end = STUBS_RVA + 8 * n;
    let dll = u16::from_le_bytes([stubs[0][2], stubs[0][3]]) >> 10;
    for slot in 0..n {
        let mut stub = [0u8; 8];
        if slot + 1 < n {
            stub = stubs[(if slot < k { slot } else { slot + 1 }) as usize];
            stub[2..4].copy_from_slice(&(dll << 10 | slot as u16).to_le_bytes());
        }
        poke(cpu, GDI32_BASE + STUBS_RVA + 8 * slot, &stub);
    }
    for i in 0..functions {
        let rva = peek_32(cpu, function_table + 4 * i);
        if rva == inserted {
            poke(cpu, function_table + 4 * i, &0u32.to_le_bytes());
        } else if rva > inserted && rva < end {
            poke(cpu, function_table + 4 * i, &(rva - 8).to_le_bytes());
        }
    }
    for &slot in iat {
        let address = peek_32(cpu, slot);
        if address > GDI32_BASE + inserted && address < GDI32_BASE + end {
            poke(cpu, slot, &(address - 8).to_le_bytes());
        }
    }
}

/// Run until the program runs on in its wait, past its start.
fn run_into_the_wait(cpu: &mut Cpu) {
    while !cpu.bus.win32.active() {
        cpu.bus.start_batch(cpu.bus.clock.icount + 10_000);
        run_batch(cpu, &mut NoHook, false);
    }
    for _ in 0..20 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 10_000);
        run_batch(cpu, &mut NoHook, false);
    }
    assert!(cpu.bus.win32.active() && cpu.pe());
}

/// A state saved by a build from before CreateScalableFontResourceA went
/// into the middle of GDI32's table (#1583) calls the GDI32 functions its
/// program was bound to after a load. GetRasterizerCaps is after the
/// insertion: without the mending its old stub calls EnumFontFamiliesExW,
/// the function before it in the table now.
#[test]
fn a_state_from_before_a_gdi32_insertion_calls_what_it_was_bound_to() {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["GetTickCount"]),
        ("GDI32.DLL", &["GetRasterizerCaps"]),
    ];
    let mut iat = Vec::new();
    let image = program(BASE, false, imports, &[0xEE; 8], |a, l| {
        iat = l.iat.clone();
        let mut wait = a.create_label();
        a.call(l.import(0))?;
        a.lea(ebx, dword_ptr(eax + 300))?;
        a.set_label(&mut wait)?;
        a.call(l.import(0))?;
        a.cmp(eax, ebx)?;
        a.jb(wait)?;
        a.push(6)?;
        a.push(l.data as i32)?;
        a.call(l.import(1))?;
        // The size it wrote, and TRUE in the high nibble: 16h.
        a.shl(eax, 4)?;
        a.movzx(ecx, byte_ptr(l.at(0)))?;
        a.add(eax, ecx)?;
        a.ret()
    });
    let mut cpu = machine("stub_tables_gdi32", image);
    run_into_the_wait(&mut cpu);
    without_create_scalable_font_resource(&mut cpu, &iat);
    let state = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    // A state the mended machine saves loads again as it was: the stubs
    // already trap with their ids of now, and the load works out the
    // image's order again.
    let mut stubs = vec![0u8; 0x1000];
    peek(&mut cpu, GDI32_BASE + STUBS_RVA, &mut stubs);
    let mended = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &mended).unwrap();
    let mut again = vec![0u8; 0x1000];
    peek(&mut cpu, GDI32_BASE + STUBS_RVA, &mut again);
    assert!(stubs == again, "a second load changed GDI32's stubs");
    assert!(run_to_exit(&mut cpu, 2000), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0x16, "{}", printed(&cpu));
}

/// A program that hooked a GDI32 function by rewriting its export, so
/// that the export points into the program, has its state load as it
/// is: the export says nothing of the order of GDI32's stubs.
#[test]
fn a_state_with_a_hooked_gdi32_export_loads() {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["GetTickCount"]),
        ("GDI32.DLL", &["GetRasterizerCaps"]),
    ];
    let mut iat = Vec::new();
    let image = program(BASE, false, imports, &[0xEE; 8], |a, l| {
        iat = l.iat.clone();
        let mut wait = a.create_label();
        a.call(l.import(0))?;
        a.lea(ebx, dword_ptr(eax + 300))?;
        a.set_label(&mut wait)?;
        a.call(l.import(0))?;
        a.cmp(eax, ebx)?;
        a.jb(wait)?;
        a.push(6)?;
        a.push(l.data as i32)?;
        a.call(l.import(1))?;
        a.shl(eax, 4)?;
        a.movzx(ecx, byte_ptr(l.at(0)))?;
        a.add(eax, ecx)?;
        a.ret()
    });
    let mut cpu = machine("stub_tables_hooked", image);
    run_into_the_wait(&mut cpu);
    // RemoveFontResourceA, the first export after the inserted entry,
    // which `mend` looks at, points into the program.
    let entry = gdi32_export(&mut cpu, "RemoveFontResourceA");
    poke(&mut cpu, entry, &BASE.wrapping_sub(GDI32_BASE).to_le_bytes());
    let state = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert!(run_to_exit(&mut cpu, 2000), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0x16, "{}", printed(&cpu));
}

/// The 16-bit GDI's GetRasterizerCaps goes on to GDI32's at the address
/// Rust works out: in a state from before the insertion, that is where
/// the older image has it.
#[test]
fn a_win16_call_into_an_older_gdi32_image_reaches_its_function() {
    let mut code = win16::Code::new();
    code.call("USER", 13); // GetTickCount
    code.emit(&[0x89, 0xC6]); // mov si, ax
    let wait = code.here();
    code.call("USER", 13);
    code.emit(&[0x29, 0xF0]); // sub ax, si
    code.emit(&[0x3D, 0x2C, 0x01]); // cmp ax, 300
    let back = wait.wrapping_sub(code.here() + 2) as u8;
    code.emit(&[0x72, back]); // jb wait
    code.emit(&[0x83, 0xEC, 0x06]); // sub sp, 6
    code.emit(&[0x89, 0xE5]); // mov bp, sp
    code.emit(&[0xC6, 0x46, 0x00, 0xEE]); // mov byte [bp], 0EEh
    code.emit(&[0x16, 0x55]); // push ss, push bp
    code.push(6);
    code.call("GDI", 313); // GetRasterizerCaps
    code.emit(&[0xC0, 0xE0, 0x04]); // shl al, 4
    code.emit(&[0x02, 0x46, 0x00]); // add al, [bp]
    code.exit_al();
    let mut cpu = machine(
        "stub_tables_win16",
        win16::program(&code, win16::CODE),
    );
    run_into_the_wait(&mut cpu);
    without_create_scalable_font_resource(&mut cpu, &[]);
    let state = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert!(run_to_exit(&mut cpu, 2000), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0x16, "{}", printed(&cpu));
}

/// A state whose GDI32 stubs are where no table put them doesn't load:
/// its stubs would call other functions than the program's.
#[test]
fn a_state_with_gdi32_stubs_no_table_had_is_refused() {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", &["GetTickCount"]),
        ("GDI32.DLL", &["GetRasterizerCaps"]),
    ];
    let image = program(BASE, false, imports, &[0], |a, l| {
        let mut wait = a.create_label();
        a.call(l.import(0))?;
        a.lea(ebx, dword_ptr(eax + 300))?;
        a.set_label(&mut wait)?;
        a.call(l.import(0))?;
        a.cmp(eax, ebx)?;
        a.jb(wait)?;
        a.xor(eax, eax)?;
        a.ret()
    });
    let mut cpu = machine("stub_tables_refused", image);
    run_into_the_wait(&mut cpu);
    let good = rust_dos::savestate::machine::save(&cpu);
    // Every export of a GDI32 stub 16 bytes on: two places later, which
    // no table had.
    let (functions, _, function_table, _, _) = gdi32_exports(&mut cpu);
    for i in 0..functions {
        let rva = peek_32(&mut cpu, function_table + 4 * i);
        if (STUBS_RVA..0x2000).contains(&rva) {
            poke(&mut cpu, function_table + 4 * i, &(rva + 16).to_le_bytes());
        }
    }
    let bad = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &good).unwrap();
    let refused = rust_dos::savestate::machine::load(&mut cpu, &bad).unwrap_err();
    assert!(refused.to_string().contains("GDI32.DLL"), "{refused}");
    // The machine is as it was, and goes on.
    assert!(run_to_exit(&mut cpu, 2000));
    assert_eq!(cpu.errorlevel, 0);
}

const KERNEL32_BASE: u32 = 0xBFF7_0000;
const USER32_BASE: u32 = 0xBFF5_0000;

/// The entries put into the middle of USER32's table since the W32
/// section's version 71, a group per change, in the order main merged
/// them (#1613).
const USER32_INSERTED: [&[&str]; 4] = [
    // 565d1c81 (#1237).
    &[
        "DlgDirListW",
        "DlgDirSelectExW",
        "DlgDirListComboBoxW",
        "DlgDirSelectComboBoxExW",
    ],
    // d34ee52d (#1231).
    &["DdeQueryConvInfo", "DdemlWndProc"],
    // 236f17e3 (#1497).
    &[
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
        "GetUserObjectInformationW",
        "GetUserObjectSecurity",
        "LockWindowStation",
        "OpenDesktopA",
        "OpenDesktopW",
        "OpenInputDesktop",
        "OpenWindowStationA",
        "OpenWindowStationW",
        "SetProcessWindowStation",
        "SetThreadDesktop",
        "SetUserObjectInformationA",
        "SetUserObjectInformationW",
        "SetUserObjectSecurity",
        "SwitchDesktop",
        "UnlockWindowStation",
    ],
    // 73150cd8 (#1498).
    &["ChangeDisplaySettingsExA"],
];

/// Turn the running process's image of the built-in DLL `dll`, at `base`,
/// into the one a build whose table lacked `lacking` and ended after
/// `len` entries made, and the import table slots `iat` into what that
/// build bound. Each function's stub goes to its place in that table: a
/// trap with the place's id, or a jump to the function's code, which
/// follows the stubs, as the image builder lays it out. The rest of the
/// section is empty. The exports and slots that point at stubs or code
/// move with them, and the exports of the functions it lacks become 0.
fn make_older(cpu: &mut Cpu, dll: &str, base: u32, lacking: &[&str], len: usize, iat: &[u32]) {
    let names = rust_dos::win32::builtin_functions(dll).unwrap();
    let n = names.len();
    let order: Vec<usize> = (0..n)
        .filter(|&api| !lacking.contains(&names[api]))
        .take(len)
        .collect();
    assert_eq!(order.len(), len, "{dll} has fewer entries");
    let mut place = vec![None; n];
    // The first section, with the stubs and then the code of the
    // functions given as code: it moves up by `shift`.
    let pe = base + peek_32(cpu, base + 0x3C);
    let section = pe + 24 + (peek_32(cpu, pe + 20) & 0xFFFF);
    let end = base + peek_32(cpu, section + 12) + peek_32(cpu, section + 8);
    let code = base + STUBS_RVA + 8 * n as u32;
    let shift = 8 * (n - len) as u32;
    let mut now = vec![0u8; (end - base - STUBS_RVA) as usize];
    peek(cpu, base + STUBS_RVA, &mut now);
    let mut older = vec![0u8; now.len()];
    older[8 * len..now.len() - shift as usize].copy_from_slice(&now[8 * n..]);
    for (q, &api) in order.iter().enumerate() {
        place[api] = Some(q as u32);
        let stub = &mut older[8 * q..8 * q + 8];
        stub.copy_from_slice(&now[8 * api..8 * api + 8]);
        match stub[0] {
            0xFE => {
                let id = u16::from_le_bytes([stub[2], stub[3]]) & !0x3FF | q as u16;
                stub[2..4].copy_from_slice(&id.to_le_bytes());
            }
            0xE9 => {
                let rel = i32::from_le_bytes(stub[1..5].try_into().unwrap());
                let rel = rel + 8 * (api as i32 - q as i32) - shift as i32;
                stub[1..5].copy_from_slice(&rel.to_le_bytes());
            }
            other => panic!("{dll}'s stub {api} starts with {other:02X}"),
        }
    }
    poke(cpu, base + STUBS_RVA, &older);
    // Where an address of a stub went: None for one that isn't a stub's.
    let stubs = base + STUBS_RVA..base + STUBS_RVA + 8 * n as u32;
    let moved = |address: u32| {
        if (code..end).contains(&address) {
            return Some(address - shift);
        }
        let api = (address.wrapping_sub(base + STUBS_RVA) / 8) as usize;
        (stubs.contains(&address) && address.is_multiple_of(8))
            .then(|| place[api].map_or(0, |q| base + STUBS_RVA + 8 * q))
    };
    let (functions, _, function_table, _, _) = exports_at(cpu, base);
    for i in 0..functions {
        let rva = peek_32(cpu, function_table + 4 * i);
        if let Some(address) = moved(base.wrapping_add(rva)) {
            let rva = if address == 0 { 0 } else { address - base };
            poke(cpu, function_table + 4 * i, &rva.to_le_bytes());
        }
    }
    for &slot in iat {
        if let Some(address) = moved(peek_32(cpu, slot)) {
            assert_ne!(address, 0, "the program imports a function {dll} lacks");
            poke(cpu, slot, &address.to_le_bytes());
        }
    }
}

/// Save the machine and load the state, then save what the load made and
/// load that: the second load leaves the stubs of the DLLs at `bases` as
/// the first left them.
fn load_twice(cpu: &mut Cpu, bases: &[u32]) {
    let state = rust_dos::savestate::machine::save(cpu);
    rust_dos::savestate::machine::load(cpu, &state).unwrap();
    let stubs = |cpu: &mut Cpu| {
        let mut all = Vec::new();
        for &base in bases {
            let mut stubs = vec![0u8; 0x2000];
            peek(cpu, base + STUBS_RVA, &mut stubs);
            all.push(stubs);
        }
        all
    };
    let first = stubs(cpu);
    let mended = rust_dos::savestate::machine::save(cpu);
    rust_dos::savestate::machine::load(cpu, &mended).unwrap();
    assert!(first == stubs(cpu), "a second load changed the stubs");
}

/// A program with an MSVFW32 from before VideoForWindowsVersion went at
/// the end of its table (#2523), loaded with LoadLibrary, doesn't find
/// the function after a load of its state. It frees the DLL, whose pages
/// stay mapped, and the state is saved and loaded again. When the program
/// then loads the DLL, the image of now goes over the older one: the
/// function is found by ordinal and by name and returns the version, and
/// ICClose is where it was. Both images take three pages.
///
/// The older image is made from the one of now (`make_older`), so it
/// keeps that one's export tables with the function's address set to 0.
/// In a real one the first ordinal is 3, and the name isn't there. The
/// program ends with the number of the first check that failed.
#[test]
fn a_freed_older_msvfw32_comes_back_with_video_for_windows_version() {
    const MSVFW32_BASE: u32 = 0xBF6C_0000;
    const IMAGE_SIZE: u32 = 0x3000;
    const OLDER_LEN: usize = 21;
    const FUNCTION: &str = "VideoForWindowsVersion";
    const NAME: u32 = 0x10;
    const CLOSE: u32 = 0x30;
    // Which wait the program is in, and ICClose's address.
    const WAIT: u32 = 0x40;
    const CLOSE_AT: u32 = 0x44;
    let version = vfw_version_98_se();
    let names: &[&str] = &[
        "ExitProcess",
        "LoadLibraryA",
        "FreeLibrary",
        "GetProcAddress",
        "GetTickCount",
    ];
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", names)];
    let mut data = vec![0u8; 0x50];
    put(&mut data, 0, b"MSVFW32.DLL");
    put(&mut data, NAME as usize, FUNCTION.as_bytes());
    put(&mut data, CLOSE as usize, b"ICClose");
    let mut wait_at = 0;
    let exe = program(BASE, false, imports, &data, |a, l| {
        wait_at = l.data + WAIT;
        let exit = l.import(0);
        let load = |a: &mut CodeAssembler, number: i32| {
            a.push(l.at(0) as i32)?;
            a.call(l.import(1))?;
            a.mov(esi, eax)?;
            a.cmp(esi, MSVFW32_BASE as i32)?;
            require(a, exit, true, number)
        };
        // GetProcAddress of `what` in the DLL at ESI.
        let find = |a: &mut CodeAssembler, what: i32| {
            a.push(what)?;
            a.push(esi)?;
            a.call(l.import(3))
        };
        let wait = |a: &mut CodeAssembler, number: i32| {
            let mut again = a.create_label();
            a.mov(dword_ptr(l.at(WAIT)), number)?;
            a.call(l.import(4))?;
            a.lea(edi, dword_ptr(eax + 300))?;
            a.set_label(&mut again)?;
            a.call(l.import(4))?;
            a.cmp(eax, edi)?;
            a.jb(again)
        };
        load(a, 1)?;
        find(a, 22)?;
        a.mov(dword_ptr(l.at(CLOSE_AT)), eax)?;
        wait(a, 1)?;
        for (i, what) in [2, l.at(NAME) as i32].into_iter().enumerate() {
            find(a, what)?;
            a.test(eax, eax)?;
            require(a, exit, true, 2 + i as i32)?;
        }
        for (i, what) in [22, l.at(CLOSE) as i32].into_iter().enumerate() {
            find(a, what)?;
            a.cmp(eax, dword_ptr(l.at(CLOSE_AT)))?;
            require(a, exit, true, 4 + i as i32)?;
        }
        a.push(esi)?;
        a.call(l.import(2))?;
        a.test(eax, eax)?;
        require(a, exit, false, 6)?;
        wait(a, 2)?;
        load(a, 7)?;
        find(a, 22)?;
        a.cmp(eax, dword_ptr(l.at(CLOSE_AT)))?;
        require(a, exit, true, 8)?;
        find(a, 2)?;
        a.mov(edi, eax)?;
        a.test(edi, edi)?;
        require(a, exit, false, 9)?;
        find(a, l.at(NAME) as i32)?;
        a.cmp(eax, edi)?;
        require(a, exit, true, 10)?;
        a.mov(esi, esp)?;
        a.call(edi)?;
        a.cmp(esp, esi)?;
        require(a, exit, true, 11)?;
        a.cmp(eax, version as i32)?;
        require(a, exit, true, 12)?;
        a.push(0)?;
        a.call(exit)?;
        a.int3()
    });
    let mut cpu = machine_98_se("vfw_version_older", exe);
    let run_to_wait = |cpu: &mut Cpu, number: u32| {
        for _ in 0..100_000 {
            let at = rust_dos::win32::process_bytes(cpu, wait_at, 4);
            if cpu.pe() && at.as_deref() == Some(&number.to_le_bytes()[..]) {
                return;
            }
            cpu.bus.start_batch(cpu.bus.clock.icount + 1_000);
            let stopped = run_batch(cpu, &mut NoHook, false);
            assert!(stopped != StopReason::ShellReloaded, "{}", printed(cpu));
        }
        panic!("the program never came to wait {number}");
    };
    let size = |cpu: &Cpu| {
        let modules = cpu.bus.win32.modules();
        let module = modules.iter().find(|(name, ..)| name == "MSVFW32.DLL");
        module.map(|&(_, _, size)| size)
    };
    let mapped = |cpu: &Cpu| {
        (0..IMAGE_SIZE)
            .step_by(0x1000)
            .all(|at| rust_dos::win32::process_bytes(cpu, MSVFW32_BASE + at, 1).is_some())
    };

    run_to_wait(&mut cpu, 1);
    assert_eq!(size(&cpu), Some(IMAGE_SIZE));
    // A build without the function makes the older image itself.
    let functions = rust_dos::win32::builtin_functions("MSVFW32.DLL").unwrap();
    if functions.contains(&FUNCTION) {
        make_older(
            &mut cpu,
            "MSVFW32.DLL",
            MSVFW32_BASE,
            &[FUNCTION],
            OLDER_LEN,
            &[],
        );
    }
    let state = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert_eq!(size(&cpu), Some(IMAGE_SIZE));

    run_to_wait(&mut cpu, 2);
    assert_eq!(size(&cpu), None, "the DLL is still loaded");
    let state = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert_eq!(size(&cpu), None, "the DLL came back with the state");
    assert!(mapped(&cpu), "the freed image's pages are gone");

    assert!(run_to_exit(&mut cpu, 2000), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
}

/// A state saved by a build from before entries went into the middle of
/// USER32's and KERNEL32's tables (#1613), with each older image main
/// had, calls what its program was bound to after a load, and the
/// addresses Rust works out are those of its images. GetKBCodePage,
/// IsCharUpperW and AreFileApisANSI are after the insertions, and a
/// WH_GETMESSAGE hook runs through USER32's CallHooks, whose address Rust
/// gives the hook's task. GDI32's image is an older one too, so the state
/// has three older images at once.
#[test]
fn a_state_from_before_the_user32_and_kernel32_insertions_calls_what_it_was_bound_to() {
    const WH_GETMESSAGE: i32 = 3;
    const WM_USER: i32 = 0x0400;
    const PM_REMOVE: i32 = 1;
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.DLL",
            &["GetTickCount", "GetCurrentThreadId", "AreFileApisANSI"],
        ),
        (
            "USER32.DLL",
            &[
                "GetKBCodePage",
                "IsCharUpperW",
                "SetWindowsHookExA",
                "PostThreadMessageA",
                "PeekMessageA",
            ],
        ),
        ("GDI32.DLL", &["GetRasterizerCaps"]),
    ];
    // Each image: the USER32 groups it has, and how many entries its
    // USER32 and KERNEL32 tables have.
    for (groups, user32_len, kernel32_len) in
        [(0, 524, 483), (1, 528, 484), (2, 530, 490), (3, 557, 502)]
    {
        let mut iat = Vec::new();
        // The hook notes its call at 0, a MSG is at 0x10, GetRasterizerCaps
        // writes at 0x40.
        let image = program(BASE, false, imports, &[0; 0x50], |a, l| {
            iat = l.iat.clone();
            let mut hook = a.create_label();
            let mut start = a.create_label();
            a.jmp(start)?;
            a.set_label(&mut hook)?;
            a.mov(dword_ptr(l.at(0)), 1)?;
            a.xor(eax, eax)?;
            a.ret_1(12)?;
            a.set_label(&mut start)?;
            let mut wait = a.create_label();
            a.call(l.import(0))?;
            a.lea(ebx, dword_ptr(eax + 300))?;
            a.set_label(&mut wait)?;
            a.call(l.import(0))?;
            a.cmp(eax, ebx)?;
            a.jb(wait)?;
            a.xor(ebx, ebx)?;
            a.call(l.import(3))?;
            a.cmp(eax, 437)?;
            bit_if(a, eq, 0)?;
            a.push(b'A' as i32)?;
            a.call(l.import(4))?;
            a.cmp(eax, 1)?;
            bit_if(a, eq, 1)?;
            a.call(l.import(2))?;
            a.cmp(eax, 1)?;
            bit_if(a, eq, 2)?;
            a.call(l.import(1))?;
            a.mov(esi, eax)?;
            a.push(esi)?;
            a.push(0)?;
            push_label(a, hook)?;
            a.push(WH_GETMESSAGE)?;
            a.call(l.import(5))?;
            push_args(a, &[0, WM_USER, 0, 0])?;
            a.mov(dword_ptr(esp), esi)?;
            a.call(l.import(6))?;
            push_args(a, &[l.at(0x10) as i32, 0, 0, 0, PM_REMOVE])?;
            a.call(l.import(7))?;
            a.cmp(dword_ptr(l.at(0)), 1)?;
            bit_if(a, eq, 3)?;
            a.push(6)?;
            a.push(l.at(0x40) as i32)?;
            a.call(l.import(8))?;
            a.cmp(byte_ptr(l.at(0x40)), 6)?;
            bit_if(a, eq, 4)?;
            a.mov(eax, ebx)?;
            a.ret()
        });
        let mut cpu = machine(&format!("stub_tables_user32_{groups}"), image);
        run_into_the_wait(&mut cpu);
        let lacking: Vec<&str> = USER32_INSERTED[groups..].concat();
        make_older(
            &mut cpu,
            "USER32.DLL",
            USER32_BASE,
            &lacking,
            user32_len,
            &iat,
        );
        let lacking: &[&str] = if groups == 0 { &["LoadModule"] } else { &[] };
        make_older(
            &mut cpu,
            "KERNEL32.DLL",
            KERNEL32_BASE,
            lacking,
            kernel32_len,
            &iat,
        );
        without_create_scalable_font_resource(&mut cpu, &iat);
        load_twice(&mut cpu, &[USER32_BASE, KERNEL32_BASE, GDI32_BASE]);
        assert!(run_to_exit(&mut cpu, 2000), "{}", printed(&cpu));
        assert_eq!(cpu.errorlevel, 0x1F, "image {groups}: {}", printed(&cpu));
    }
}

/// A program started after the load of a state from before the USER32
/// insertions gets the state's older image of USER32 (#1613): the
/// system's windows hold addresses in it. GetProcAddress gives
/// GetKBCodePage's stub at its older place. SetThreadDesktop, which the
/// older image lacks and doesn't export, is bound and found at the stub
/// the load gave it, and runs. The parent hooked
/// GetKBCodePage by writing over its stub before the save, and the child
/// calls the stub as the image builder made it, as a process on main
/// gets an image of its own. A bit each in the child's exit code.
#[test]
fn a_program_started_after_an_older_user32_state_loads_gets_its_image() {
    let names = rust_dos::win32::builtin_functions("USER32.DLL").unwrap();
    let lacking: Vec<&str> = USER32_INSERTED.concat();
    let older: Vec<&str> = names
        .iter()
        .copied()
        .filter(|n| !lacking.contains(n))
        .take(524)
        .collect();
    let place = older.iter().position(|&n| n == "GetKBCodePage").unwrap();
    let kb_code_page = USER32_BASE + STUBS_RVA + 8 * place as u32;
    let child = {
        let imports: &[(&str, &[&str])] = &[
            ("KERNEL32.DLL", &["GetModuleHandleA", "GetProcAddress"]),
            ("USER32.DLL", &["GetKBCodePage", "SetThreadDesktop"]),
        ];
        // GetKBCodePage's older address at 0, the names from 0x10.
        let mut data = vec![0u8; 0x60];
        data[..4].copy_from_slice(&kb_code_page.to_le_bytes());
        data[0x10..0x1B].copy_from_slice(b"USER32.DLL\0");
        data[0x20..0x2E].copy_from_slice(b"GetKBCodePage\0");
        data[0x30..0x41].copy_from_slice(b"SetThreadDesktop\0");
        program(BASE, false, imports, &data, |a, l| {
            a.xor(ebx, ebx)?;
            a.call(l.import(2))?;
            a.cmp(eax, 437)?;
            bit_if(a, eq, 0)?;
            a.push(l.at(0x10) as i32)?;
            a.call(l.import(0))?;
            a.mov(esi, eax)?;
            a.push(l.at(0x20) as i32)?;
            a.push(esi)?;
            a.call(l.import(1))?;
            a.cmp(eax, dword_ptr(l.at(0)))?;
            bit_if(a, eq, 1)?;
            a.push(l.at(0x30) as i32)?;
            a.push(esi)?;
            a.call(l.import(1))?;
            a.mov(edi, eax)?;
            a.test(edi, edi)?;
            bit_if(a, ne, 2)?;
            a.cmp(edi, dword_ptr(l.iat[3] as u64))?;
            bit_if(a, eq, 3)?;
            a.push(0)?;
            a.call(l.import(3))?;
            a.test(eax, eax)?;
            bit_if(a, ne, 4)?;
            a.mov(eax, ebx)?;
            a.ret()
        })
    };
    let names_p: &[&str] = &[
        "GetTickCount",
        "CreateProcessA",
        "WaitForSingleObject",
        "GetExitCodeProcess",
    ];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.DLL", names_p),
        ("USER32.DLL", &["GetKBCodePage"]),
    ];
    // The command line, STARTUPINFO at 0x40, PROCESS_INFORMATION at 0x90,
    // the exit code at 0xA0.
    let mut data = b"C.EXE".to_vec();
    data.resize(0xB0, 0);
    data[0x40] = 68;
    let mut iat = Vec::new();
    let parent = program(BASE, false, imports, &data, |a, l| {
        iat = l.iat.clone();
        let mut wait = a.create_label();
        a.call(l.import(0))?;
        a.lea(ebx, dword_ptr(eax + 300))?;
        a.set_label(&mut wait)?;
        a.call(l.import(0))?;
        a.cmp(eax, ebx)?;
        a.jb(wait)?;
        a.push(l.at(0x90) as i32)?;
        a.push(l.at(0x40) as i32)?;
        for _ in 0..6 {
            a.push(0)?;
        }
        a.push(l.at(0) as i32)?;
        a.push(0)?;
        a.call(l.import(1))?;
        // 0EEh when CreateProcessA fails.
        let mut started = a.create_label();
        a.test(eax, eax)?;
        a.jnz(started)?;
        a.mov(eax, 0xEE)?;
        a.ret()?;
        a.set_label(&mut started)?;
        a.push(-1)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(l.import(2))?;
        a.push(l.at(0xA0) as i32)?;
        a.push(dword_ptr(l.at(0x90)))?;
        a.call(l.import(3))?;
        a.mov(eax, dword_ptr(l.at(0xA0)))?;
        a.ret()
    });
    let mut cpu = machine_with(
        "stub_tables_user32_new_process",
        &[("T.EXE", parent), ("C.EXE", child)],
    );
    run_into_the_wait(&mut cpu);
    make_older(&mut cpu, "USER32.DLL", USER32_BASE, &lacking, 524, &iat);
    // mov eax, 1234; ret: a hook the parent wrote over the stub.
    poke(&mut cpu, kb_code_page, &[0xB8, 0xD2, 0x04, 0, 0, 0xC3, 0x90, 0x90]);
    load_twice(&mut cpu, &[USER32_BASE]);
    assert!(run_to_exit(&mut cpu, 2000), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0x1F, "{}", printed(&cpu));
}

/// An exception raised in a handler, in a state from before LoadModule
/// went into the middle of KERNEL32's table (#1173): the system's frame
/// around the handler has the address Rust works out for KERNEL32's
/// NestedExceptionHandler, which is after the insertion, so it must be
/// that function's in the older image for the dispatch to see the frame
/// as the system's. As `an_exception_in_a_handler_is_nested_until_its_frame`.
#[test]
fn an_exception_in_a_handler_of_a_state_from_before_load_module_is_nested() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["GetTickCount"])];
    let mut iat = Vec::new();
    let image = program(BASE, false, imports, &[0; 12], |a, l| {
        iat = l.iat.clone();
        let mut outer = a.create_label();
        let mut inner = a.create_label();
        let mut again = a.create_label();
        let mut start = a.create_label();
        let mut once = a.create_label();
        a.jmp(start)?;
        a.set_label(&mut outer)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(eax, dword_ptr(eax + 4))?;
        a.mov(dword_ptr(l.at(8)), eax)?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.add(dword_ptr(eax + 0xB8), 5)?;
        a.xor(eax, eax)?;
        a.ret()?;
        a.set_label(&mut inner)?;
        a.inc(dword_ptr(l.at(0)))?;
        a.cmp(dword_ptr(l.at(0)), 1)?;
        a.jne(again)?;
        a.mov(eax, dword_ptr(0))?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.add(dword_ptr(eax + 0xB8), 2)?;
        a.xor(eax, eax)?;
        a.ret()?;
        a.set_label(&mut again)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(eax, dword_ptr(eax + 4))?;
        a.mov(dword_ptr(l.at(4)), eax)?;
        a.mov(eax, 1)?;
        a.ret()?;
        a.set_label(&mut start)?;
        let mut wait = a.create_label();
        a.call(l.import(0))?;
        a.lea(ebx, dword_ptr(eax + 300))?;
        a.set_label(&mut wait)?;
        a.call(l.import(0))?;
        a.cmp(eax, ebx)?;
        a.jb(wait)?;
        push_label(a, outer)?;
        a.push(dword_ptr(0).fs())?;
        a.mov(dword_ptr(0).fs(), esp)?;
        push_label(a, inner)?;
        a.push(dword_ptr(0).fs())?;
        a.mov(dword_ptr(0).fs(), esp)?;
        a.xor(edx, edx)?;
        a.xor(ecx, ecx)?;
        a.mov(eax, 1)?;
        a.div(ecx)?;
        a.pop(dword_ptr(0).fs())?;
        a.add(esp, 4)?;
        a.pop(dword_ptr(0).fs())?;
        a.add(esp, 4)?;
        // 1 for the inner handler's NESTED_CALL, 2 for none at the outer
        // one's, 4 for the inner handler called twice.
        a.xor(eax, eax)?;
        a.mov(ecx, dword_ptr(l.at(4)))?;
        a.shr(ecx, 4)?;
        a.and(ecx, 1)?;
        a.or(eax, ecx)?;
        a.mov(ecx, dword_ptr(l.at(8)))?;
        a.not(ecx)?;
        a.shr(ecx, 3)?;
        a.and(ecx, 2)?;
        a.or(eax, ecx)?;
        a.cmp(dword_ptr(l.at(0)), 2)?;
        a.jne(once)?;
        a.or(eax, 4)?;
        a.set_label(&mut once)?;
        a.ret()
    });
    let mut cpu = machine("stub_tables_nested", image);
    run_into_the_wait(&mut cpu);
    make_older(
        &mut cpu,
        "KERNEL32.DLL",
        KERNEL32_BASE,
        &["LoadModule"],
        483,
        &iat,
    );
    load_twice(&mut cpu, &[KERNEL32_BASE]);
    assert!(run_to_exit(&mut cpu, 2000), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 7, "{}", printed(&cpu));
}

/// `peek`, of the running process's memory whether its pages are in
/// memory or in the page file, as the 16-bit global heap's may be.
fn process_peek(cpu: &Cpu, lin: u32, len: usize) -> Vec<u8> {
    rust_dos::win32::process_bytes(cpu, lin, len).unwrap()
}

/// `poke`, as `process_peek` reads.
fn process_poke(cpu: &mut Cpu, lin: u32, data: &[u8]) {
    rust_dos::win32::write_process_bytes(cpu, lin, data).unwrap();
}

/// The linear address of the 16-bit selector `selector`'s block.
fn block_base(cpu: &Cpu, selector: u16) -> u32 {
    cpu.bus.win32.win16.arena[&(selector >> 3)].base
}

/// Turn the 16-bit USER's code segment and entry table into those of a
/// build from before DlgDirSelectComboBox (ordinal 194) went into the
/// middle of its table (#1237), and the far calls into USER that the
/// program's code segment has into what that build relocated: the stubs
/// after its place one place earlier, each trapping with its place, the
/// last place empty, its entry pointing at no stub, as the older table had
/// none for it, and the entries and calls of the stubs after it 8 bytes
/// earlier.
fn without_dlg_dir_select_combo_box(cpu: &mut Cpu) {
    let modules = &cpu.bus.win32.win16.modules;
    let user = modules.iter().find(|m| m.name == "USER").unwrap();
    let (db, selector, size) = (
        user.handle,
        user.segments[0].selector,
        user.segments[0].size,
    );
    let program = modules.iter().find(|m| m.builtin.is_none()).unwrap();
    let program = (program.segments[0].selector, program.segments[0].size);
    let (db, code) = (block_base(cpu, db), block_base(cpu, selector));
    let word = |cpu: &Cpu, at: u32| {
        let bytes = process_peek(cpu, at, 2);
        u16::from_le_bytes([bytes[0], bytes[1]])
    };
    let table = db + word(cpu, db + 4) as u32;
    // Where each entry's offset is, by ordinal from 1: the moveable and
    // the fixed bundles of the entry table.
    let mut offsets = Vec::new();
    let mut at = table;
    loop {
        let head = process_peek(cpu, at, 2);
        let (count, kind) = (head[0] as u32, head[1]);
        at += 2;
        match (count, kind) {
            (0, _) => break,
            (_, 0) => offsets.extend((0..count).map(|_| None)),
            (_, 0xFE) => {
                offsets.extend((0..count).map(|_| None));
                at += 3 * count;
            }
            (_, 0xFF) => {
                offsets.extend((0..count).map(|i| Some(at + 6 * i + 4)));
                at += 6 * count;
            }
            _ => {
                offsets.extend((0..count).map(|i| Some(at + 3 * i + 1)));
                at += 3 * count;
            }
        }
    }
    let inserted = word(cpu, offsets[193].unwrap());
    let stubs = process_peek(cpu, code, size as usize);
    let n = stubs
        .chunks(8)
        .take_while(|s| s[..2] == [0xFE, 0x3E])
        .count();
    let k = inserted as usize / 8;
    let module = u16::from_le_bytes([stubs[2], stubs[3]]) >> 10;
    let mut older = vec![0u8; 8 * n];
    for slot in 0..n - 1 {
        let from = if slot < k { slot } else { slot + 1 };
        older[8 * slot..8 * slot + 8].copy_from_slice(&stubs[8 * from..8 * from + 8]);
        let id = module << 10 | slot as u16;
        older[8 * slot + 2..8 * slot + 4].copy_from_slice(&id.to_le_bytes());
    }
    process_poke(cpu, code, &older);
    let end = 8 * n as u16;
    for at in offsets.into_iter().flatten() {
        let offset = word(cpu, at);
        if offset == inserted {
            process_poke(cpu, at, &1u16.to_le_bytes());
        } else if offset > inserted && offset < end {
            process_poke(cpu, at, &(offset - 8).to_le_bytes());
        }
    }
    let base = block_base(cpu, program.0);
    let bytes = process_peek(cpu, base, program.1 as usize);
    for i in 0..bytes.len().saturating_sub(4) {
        let offset = u16::from_le_bytes([bytes[i + 1], bytes[i + 2]]);
        let target = u16::from_le_bytes([bytes[i + 3], bytes[i + 4]]);
        if bytes[i] == 0x9A && target == selector && offset > inserted && offset < end {
            process_poke(cpu, base + i as u32 + 1, &(offset - 8).to_le_bytes());
        }
    }
}

/// A 16-bit program in a state from before DlgDirSelectComboBox went into
/// the middle of the 16-bit USER's table (#1237) calls the functions it
/// was relocated to after a load, and GetProcAddress gives the address of
/// a USER function in the older segment. GetDesktopHwnd (278) and
/// GetDesktopWindow (286) are after the insertion.
#[test]
fn a_win16_state_from_before_a_user_insertion_calls_what_it_was_bound_to() {
    let mut code = win16::Code::new();
    code.call("USER", 13); // GetTickCount
    code.emit(&[0x89, 0xC6]); // mov si, ax
    let wait = code.here();
    code.call("USER", 13);
    code.emit(&[0x29, 0xF0]); // sub ax, si
    code.emit(&[0x3D, 0x2C, 0x01]); // cmp ax, 300
    let back = wait.wrapping_sub(code.here() + 2) as u8;
    code.emit(&[0x72, back]); // jb wait
    code.emit(&[0x31, 0xF6]); // xor si, si
    code.call("USER", 278); // GetDesktopHwnd
    code.emit(&[0x89, 0xC7]); // mov di, ax
    code.emit(&[0x85, 0xC0, 0x74, 0x03]); // test ax, ax; jz +3
    code.emit(&[0x83, 0xCE, 0x01]); // or si, 1
    code.call("USER", 286); // GetDesktopWindow
    code.emit(&[0x39, 0xF8, 0x75, 0x03]); // cmp ax, di; jne +3
    code.emit(&[0x83, 0xCE, 0x02]); // or si, 2
    let name = code.here() + 2;
    code.push_far(0);
    code.call("KERNEL", 47); // GetModuleHandle
    code.emit(&[0x50]); // push ax
    code.push(0);
    code.push(278);
    code.call("KERNEL", 50); // GetProcAddress
    code.emit(&[0x52, 0x50]); // push dx, push ax
    code.emit(&[0x89, 0xE5]); // mov bp, sp
    code.emit(&[0xFF, 0x5E, 0x00]); // call far [bp]
    code.emit(&[0x83, 0xC4, 0x04]); // add sp, 4
    code.emit(&[0x39, 0xF8, 0x75, 0x03]); // cmp ax, di; jne +3
    code.emit(&[0x83, 0xCE, 0x04]); // or si, 4
    code.emit(&[0x89, 0xF0]); // mov ax, si
    code.exit_al();
    let at = code.here();
    code.patch(name, at);
    code.emit(b"USER\0");
    let mut cpu = machine("stub_tables_win16_user", win16::program(&code, win16::CODE));
    run_into_the_wait(&mut cpu);
    without_dlg_dir_select_combo_box(&mut cpu);
    let state = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    let mended = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &mended).unwrap();
    assert!(run_to_exit(&mut cpu, 2000), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 7, "{}", printed(&cpu));
}

/// KERNEL's stubs for imports nothing has: the first one's id and its
/// place in KERNEL's code segment (`win16::builtin::FIRST_MISSING`), and
/// how many there are.
const FIRST_MISSING16: u32 = 0x3C0;
const MISSING16: u32 = 64;

/// How many functions the 16-bit KERNEL's table has.
fn kernel16_functions() -> u32 {
    (0..0x400)
        .take_while(|&i| rust_dos::win16::function_name(i).is_some())
        .count() as u32
}

/// The Win16 KERNEL's place in the module list, and where its code
/// segment is: its selector and linear address.
fn kernel16(cpu: &Cpu) -> (usize, u16, u32) {
    let modules = &cpu.bus.win32.win16.modules;
    let i = modules.iter().position(|m| m.builtin == Some(0)).unwrap();
    let sel = modules[i].segments[0].selector;
    (i, sel, rust_dos::win16::linear(cpu, (sel as u32) << 16))
}

/// A stub for an import nothing has, with the trap id `id`.
fn missing_stub16(id: u32) -> [u8; 8] {
    let [lo, hi] = (id as u16).to_le_bytes();
    [0xFE, 0x3E, lo, hi, 0xCB, 0x90, 0x90, 0x90]
}

/// Turn the running Win16 process's KERNEL into what a build from before
/// #1599 made with a KERNEL table of `functions` entries, and the
/// program's calls of missing stubs into what that build bound: the
/// missing stubs right after KERNEL's own, each trapping with its place,
/// and the code segment ending after them.
fn kernel16_from_before_1599(cpu: &mut Cpu, functions: u32) {
    let (i, sel, base) = kernel16(cpu);
    for k in 0..MISSING16 {
        let at = base + 8 * (functions + k);
        poke(cpu, at, &missing_stub16(functions + k));
    }
    let end = 8 * (functions + MISSING16);
    poke(cpu, base + end, &vec![0; (0x2000 - end) as usize]);
    cpu.bus.win32.win16.modules[i].segments[0].size = end;
    // The program's far calls of missing stubs.
    let program = &cpu.bus.win32.win16.modules;
    let t = program.iter().find(|m| m.name == "T").unwrap();
    let (code_sel, size) = (t.segments[0].selector, t.segments[0].size);
    let code = rust_dos::win16::linear(cpu, (code_sel as u32) << 16);
    let mut bytes = vec![0u8; size as usize];
    peek(cpu, code, &mut bytes);
    for at in 0..bytes.len().saturating_sub(3) {
        let offset = u16::from_le_bytes([bytes[at], bytes[at + 1]]) as u32;
        let selector = u16::from_le_bytes([bytes[at + 2], bytes[at + 3]]);
        let missing = 8 * FIRST_MISSING16..8 * (FIRST_MISSING16 + MISSING16);
        if selector == sel && missing.contains(&offset) {
            let then = (offset - 8 * FIRST_MISSING16 + 8 * functions) as u16;
            poke(cpu, code + at as u32, &then.to_le_bytes());
        }
    }
}

/// A Win16 program that waits 300 ms, then calls USER's #9999, which
/// USER doesn't have.
fn calls_a_missing_import16() -> Vec<u8> {
    let mut code = win16::Code::new();
    code.call("USER", 13); // GetTickCount
    code.emit(&[0x89, 0xC6]); // mov si, ax
    let wait = code.here();
    code.call("USER", 13);
    code.emit(&[0x29, 0xF0]); // sub ax, si
    code.emit(&[0x3D, 0x2C, 0x01]); // cmp ax, 300
    let back = wait.wrapping_sub(code.here() + 2) as u8;
    code.emit(&[0x72, back]); // jb wait
    code.call("USER", 9999);
    code.emit(&[0xB0, 0x00]); // mov al, 0
    code.exit_al();
    win16::program(&code, win16::CODE)
}

const MISSING_CALL16: &str = "a call of USER.#9999, which the built-in Windows doesn't have yet";

/// A state saved by a build from before #1599, whose KERNEL table then
/// grew by an append: its call of a missing import still reaches the
/// missing-import stub, named. Without the mending, the stub traps with
/// the id KERNEL's last function, the one appended since, has now.
#[test]
fn a_win16_state_from_before_a_kernel_append_still_calls_its_missing_import() {
    let mut cpu = machine("missing16_older", calls_a_missing_import16());
    run_into_the_wait(&mut cpu);
    kernel16_from_before_1599(&mut cpu, kernel16_functions() - 1);
    let state = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    // A state the mended machine saves loads again as it was.
    let (_, _, base) = kernel16(&cpu);
    let mut stubs = vec![0u8; 0x2000];
    peek(&mut cpu, base, &mut stubs);
    let mended = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &mended).unwrap();
    let mut again = vec![0u8; 0x2000];
    peek(&mut cpu, base, &mut again);
    assert!(stubs == again, "a second load changed KERNEL's stubs");
    assert!(run_to_exit(&mut cpu, 2000), "{}", printed(&cpu));
    assert!(printed(&cpu).contains(MISSING_CALL16), "{}", printed(&cpu));
}

/// In a state from before #1599 whose KERNEL table grew since, the
/// function appended has no stub in the state's KERNEL: GetProcAddress
/// finds none, where it would give the first missing stub's address.
#[test]
fn a_win16_state_from_before_a_kernel_append_has_no_address_for_it() {
    let mut code = win16::Code::new();
    code.call("USER", 13); // GetTickCount
    code.emit(&[0x89, 0xC6]); // mov si, ax
    let wait = code.here();
    code.call("USER", 13);
    code.emit(&[0x29, 0xF0]); // sub ax, si
    code.emit(&[0x3D, 0x2C, 0x01]); // cmp ax, 300
    let back = wait.wrapping_sub(code.here() + 2) as u8;
    code.emit(&[0x72, back]); // jb wait
    let name = code.here() + 1;
    code.push_far(0); // "KERNEL"
    code.call("KERNEL", 47); // GetModuleHandle
    code.emit(&[0x50]); // push ax
    // KERNEL's last function, by its name, which stays right when
    // another function is appended to the table.
    let last = code.here() + 1;
    code.push_far(0);
    code.call("KERNEL", 50); // GetProcAddress
    code.emit(&[0x09, 0xD0]); // or ax, dx
    code.emit(&[0x74, 0x02]); // jz +2
    code.emit(&[0xB0, 0x01]); // mov al, 1
    code.exit_al();
    let text = code.here();
    code.emit(b"KERNEL\0");
    code.patch(name + 1, text);
    let function = rust_dos::win16::function_name(kernel16_functions() as u16 - 1).unwrap();
    let function = function.strip_prefix("KERNEL.").unwrap();
    let text = code.here();
    code.emit(function.as_bytes()).emit(&[0]);
    code.patch(last + 1, text);
    let mut cpu = machine("missing16_address", win16::program(&code, win16::CODE));
    run_into_the_wait(&mut cpu);
    kernel16_from_before_1599(&mut cpu, kernel16_functions() - 1);
    let state = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert!(run_to_exit(&mut cpu, 2000), "{}", printed(&cpu));
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
}

/// A state of now calls its missing import after a load. Its KERNEL has
/// the missing stubs at their fixed place, and a function appended to
/// KERNEL's table after the state was saved gets its stub in the zeros
/// before them.
#[test]
fn a_win16_state_of_now_calls_its_missing_import() {
    let mut cpu = machine("missing16_now", calls_a_missing_import16());
    run_into_the_wait(&mut cpu);
    let (i, _, base) = kernel16(&cpu);
    assert_eq!(cpu.bus.win32.win16.modules[i].segments[0].size, 0x2000);
    let mut first = [0u8; 8];
    peek(&mut cpu, base + 8 * FIRST_MISSING16, &mut first);
    assert_eq!(first, missing_stub16(FIRST_MISSING16));
    // KERNEL's last function, as if appended after the state was saved.
    let last = base + 8 * (kernel16_functions() - 1);
    let mut stub = [0u8; 8];
    peek(&mut cpu, last, &mut stub);
    poke(&mut cpu, last, &[0; 8]);
    let state = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    let mut mended = [0u8; 8];
    peek(&mut cpu, last, &mut mended);
    assert_eq!(mended, stub);
    assert!(run_to_exit(&mut cpu, 2000), "{}", printed(&cpu));
    assert!(printed(&cpu).contains(MISSING_CALL16), "{}", printed(&cpu));
}

/// VWIN32's services that need no real mode, called with VxDCall0 as
/// Win32 programs call them: its version (GetVersion's, major in the
/// high byte), VMCPD's version for one argument (4.05), and the debugger
/// dispatch, which gives back the whole dword it is passed. The services
/// pop their arguments and no more, so the stack is as it was before
/// they were pushed, also when the program calls VxDCall2, which on
/// Windows 98 is the same function as VxDCall0. The exit code is the
/// step that failed.
#[test]
fn vwin32_gives_its_version_and_pops_its_arguments() {
    let imports: &[(&str, &[&str])] =
        &[("KERNEL32.DLL", &["#1", "GetVersion", "ExitProcess", "#3"])];
    let exe = program(BASE, false, imports, &[0; 0x10], |a, l| {
        let mut fail = a.create_label();
        a.call(l.import(1))?;
        a.mov(ecx, eax)?;
        a.xchg(cl, ch)?;
        a.movzx(ecx, cx)?;
        // Room above the stack pointer: VxDCall2's stub reads its two
        // dwords whether the program pushed them or not.
        a.sub(esp, 0x20)?;
        a.mov(esi, esp)?;
        a.push(0x002A_0000)?;
        a.call(l.import(0))?;
        a.mov(ebx, 1)?;
        a.cmp(eax, ecx)?;
        a.jne(fail)?;
        a.cmp(esp, esi)?;
        a.jne(fail)?;
        a.push(0)?;
        a.push(0x002A_0020)?;
        a.call(l.import(0))?;
        a.mov(ebx, 2)?;
        a.cmp(eax, 0x0405)?;
        a.jne(fail)?;
        a.cmp(esp, esi)?;
        a.jne(fail)?;
        a.push(0x0001_004F)?;
        a.push(0x002A_002A)?;
        a.call(l.import(0))?;
        a.mov(ebx, 3)?;
        a.cmp(eax, 0x0001_004F)?;
        a.jne(fail)?;
        a.cmp(esp, esi)?;
        a.jne(fail)?;
        // The same services through VxDCall2, whose stub pops two dwords
        // after the service: one more than VMCPD's version takes and two
        // more than VWIN32's, which stay the program's.
        a.push(0)?;
        a.push(0x002A_0020)?;
        a.call(l.import(3))?;
        a.mov(ebx, 4)?;
        a.cmp(eax, 0x0405)?;
        a.jne(fail)?;
        a.cmp(esp, esi)?;
        a.jne(fail)?;
        a.push(0x002A_0000)?;
        a.call(l.import(3))?;
        a.mov(ebx, 5)?;
        a.cmp(eax, ecx)?;
        a.jne(fail)?;
        a.cmp(esp, esi)?;
        a.jne(fail)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut fail)?;
        a.push(ebx)?;
        a.call(l.import(2))?;
        a.int3()
    });
    let (code, text) = run("vwin32_version", exe);
    assert_eq!(code, 0, "{}", text);
}

/// A real mode call structure for INT 2Fh's MSCDEX function `function`
/// on drive D:, with SI:DI `sector` and DX `count` (an absolute read's)
/// and its buffer at 9000:0000.
fn mscdex_structure(function: u16, sector: u32, count: u16) -> [u8; 0x32] {
    let mut s = [0u8; 0x32];
    s[0x00..0x02].copy_from_slice(&(sector as u16).to_le_bytes());
    s[0x04..0x06].copy_from_slice(&((sector >> 16) as u16).to_le_bytes());
    s[0x14..0x16].copy_from_slice(&count.to_le_bytes());
    s[0x18] = 3;
    s[0x1C..0x1E].copy_from_slice(&function.to_le_bytes());
    s[0x20] = 0x02;
    s[0x22..0x24].copy_from_slice(&0x9000u16.to_le_bytes());
    s
}

/// VWIN32's Int31Dispatch (VxDCall0 of 002A0029h with the DPMI function
/// and ECX pushed), as CopyLok calls it: DPMI 0300h runs INT 2Fh in real
/// mode, MSCDEX answers, and the call structure at EDI gets the
/// registers and flags it left. The program goes on with AX the
/// function, CF clear, its other registers as they were and the two
/// arguments popped. On a disc with a band of sectors the drive can't
/// read, MSCDEX's absolute read of one fails with a data error (CF and
/// AX=17h in the structure), and the sector after the band reads. A
/// function VWIN32 doesn't give fails with CF and 8001h; 0400h gives the
/// DPMI version, 0.90. The exit code is the step that failed.
#[test]
fn vwin32_int31_dispatch_calls_mscdex_in_real_mode() {
    let dir = cdimage::scratch("vwin32_mscdex");
    let mut image = cdimage::iso("TESTDISC", &[cdimage::file("HELLO.TXT", b"hello")]);
    let band = (image.len() / 2048) as u32;
    image.extend(vec![0x77; 4 * 2048]);
    let mut raw = cdimage::mode1_2352(&image);
    for lba in band..band + 2 {
        let at = lba as usize * 2352;
        raw[at + 16..at + 2352].fill(0x55);
    }
    fs::write(dir.join("GAME.BIN"), raw).unwrap();
    let cue = dir.join("GAME.CUE");
    let sheet = "FILE \"GAME.BIN\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n";
    fs::write(&cue, sheet).unwrap();

    const CHECK: u32 = 0x00;
    const READ: u32 = 0x40;
    let mut data = vec![0u8; 0x80];
    let check = mscdex_structure(0x150B, 0, 0);
    data[CHECK as usize..CHECK as usize + 0x32].copy_from_slice(&check);
    let read = mscdex_structure(0x1508, band, 1);
    data[READ as usize..READ as usize + 0x32].copy_from_slice(&read);
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["#1", "ExitProcess"])];
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut fail = a.create_label();
        // Int31Dispatch(function, ECX) with BL the interrupt and EDI the
        // structure. EBP keeps the step, ESI the stack.
        let dispatch = |a: &mut CodeAssembler, function: i32, structure: u32| {
            a.mov(esi, esp)?;
            a.mov(ebx, 0x2F)?;
            a.mov(edi, l.at(structure) as i32)?;
            a.push(0)?;
            a.push(function)?;
            a.push(0x002A_0029)?;
            a.call(l.import(0))
        };
        // The drive check, 150Bh: D: is a CD-ROM drive, and BX=ADADh.
        dispatch(a, 0x0300, CHECK)?;
        a.mov(ebp, 1)?;
        a.jc(fail)?;
        a.cmp(eax, 0x0300)?;
        a.jne(fail)?;
        a.mov(ebp, 2)?;
        a.cmp(esp, esi)?;
        a.jne(fail)?;
        a.cmp(ebx, 0x2F)?;
        a.jne(fail)?;
        a.cmp(edi, l.at(CHECK) as i32)?;
        a.jne(fail)?;
        a.mov(ebp, 3)?;
        a.cmp(word_ptr(l.at(CHECK + 0x1C)), 0x5AD8)?;
        a.jne(fail)?;
        a.cmp(word_ptr(l.at(CHECK + 0x10)), 0xADAD)?;
        a.jne(fail)?;
        // An absolute read (1508h) of the band's first sector: a data
        // error.
        dispatch(a, 0x0300, READ)?;
        a.mov(ebp, 4)?;
        a.jc(fail)?;
        a.cmp(esp, esi)?;
        a.jne(fail)?;
        a.test(byte_ptr(l.at(READ + 0x20)), 1)?;
        a.je(fail)?;
        a.cmp(word_ptr(l.at(READ + 0x1C)), 0x17)?;
        a.jne(fail)?;
        // Then of the sector after the band: read.
        a.mov(word_ptr(l.at(READ)), (band + 2) as i32)?;
        a.mov(word_ptr(l.at(READ + 0x1C)), 0x1508)?;
        dispatch(a, 0x0300, READ)?;
        a.mov(ebp, 5)?;
        a.jc(fail)?;
        a.test(byte_ptr(l.at(READ + 0x20)), 1)?;
        a.jne(fail)?;
        // A function VWIN32 doesn't give.
        dispatch(a, 0x0500, CHECK)?;
        a.mov(ebp, 6)?;
        a.jnc(fail)?;
        a.cmp(eax, 0x8001)?;
        a.jne(fail)?;
        a.cmp(esp, esi)?;
        a.jne(fail)?;
        // The DPMI version.
        dispatch(a, 0x0400, CHECK)?;
        a.mov(ebp, 7)?;
        a.jc(fail)?;
        a.cmp(eax, 0x005A)?;
        a.jne(fail)?;
        a.xor(ebp, ebp)?;
        a.set_label(&mut fail)?;
        a.push(ebp)?;
        a.call(l.import(1))?;
        a.int3()
    });
    let mut cpu = machine("vwin32_mscdex", exe);
    cpu.bus
        .mount_drive(3, &cue, rust_dos::disk::MountOptions::default(), false)
        .unwrap();
    assert!(
        run_to_exit(&mut cpu, 400),
        "the program didn't end: {:?}",
        printed(&cpu)
    );
    assert_eq!(cpu.errorlevel, 0, "{}", printed(&cpu));
    // The sector after the band went to 9000:0000.
    assert_eq!(cpu.bus.read_8(0x9_0000), 0x77);
}

/// KERNEL32 exports DebugBreak, as Windows 98's does: games import it,
/// and CopyLok's loader refuses to start a game with an import it can't
/// find.
#[test]
fn kernel32_exports_debug_break() {
    let mut data = vec![0u8; 0x40];
    data[..9].copy_from_slice(b"KERNEL32\0");
    data[0x10..0x1B].copy_from_slice(b"DebugBreak\0");
    let imports: &[(&str, &[&str])] = &[(
        "KERNEL32.DLL",
        &["GetModuleHandleA", "GetProcAddress", "ExitProcess"],
    )];
    let exe = program(BASE, false, imports, &data, |a, l| {
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.push(l.at(0x10) as i32)?;
        a.push(eax)?;
        a.call(l.import(1))?;
        a.test(eax, eax)?;
        a.setne(al)?;
        a.movzx(eax, al)?;
        a.push(eax)?;
        a.call(l.import(2))?;
        a.int3()
    });
    let (code, text) = run("debug_break_export", exe);
    assert_eq!(code, 1, "{}", text);
}

/// DebugBreak raises a breakpoint, as the INT 3 of Windows 98's does: the
/// program's handler gets the exception with the one parameter the
/// processor's breakpoint gives, and when it goes on the call returns,
/// here with the EAX it put in the context. The exit code is 7 when the
/// record was right, 1 when it wasn't.
#[test]
fn debug_break_raises_a_breakpoint_the_handler_goes_on_from() {
    let imports: &[(&str, &[&str])] = &[("KERNEL32.DLL", &["DebugBreak", "ExitProcess"])];
    let exe = program(BASE, false, imports, &[0; 4], |a, l| {
        let mut over = a.create_label();
        let mut bad = a.create_label();
        a.call(over)?;
        // The handler: EDX 7 if the record (its first argument) is a
        // breakpoint with one parameter, else 1, into the context's Eax
        // (B0h).
        a.mov(edx, 1)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.cmp(dword_ptr(eax), 0x8000_0003u32 as i32)?;
        a.jne(bad)?;
        a.cmp(dword_ptr(eax + 16), 1)?;
        a.jne(bad)?;
        a.mov(edx, 7)?;
        a.set_label(&mut bad)?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(eax + 0xB0), edx)?;
        a.xor(eax, eax)?;
        a.ret()?;
        a.set_label(&mut over)?;
        a.push(dword_ptr(0).fs())?;
        a.mov(dword_ptr(0).fs(), esp)?;
        a.xor(eax, eax)?;
        a.call(l.import(0))?;
        a.pop(dword_ptr(0).fs())?;
        a.add(esp, 4)?;
        a.push(eax)?;
        a.call(l.import(1))?;
        a.int3()
    });
    let (code, text) = run("debug_break_seh", exe);
    assert_eq!(code, 7, "{}", text);
}

/// D3DRM.DLL's math helpers compute what native D3DRM does, on values
/// whose results are exact in single precision: normalizing (in place,
/// a zero vector to (1, 0, 0)), the cross and dot products, the modulus,
/// colors from components (clamped, cut to 255ths) and back, a
/// quaternion from a rotation (normalizing the axis in place), the
/// product of quaternions, the matrix of one, a reflection, a rotation,
/// a slerp between equal quaternions, the sum, the difference, a scaled
/// vector, and a random vector from the C runtime's series. The program
/// ends with the number of the first check that went wrong, or 0.
#[test]
fn d3drm_math_helpers_compute_as_native_d3drm() {
    const ONE: u32 = 0x3F80_0000;
    const TWO: u32 = 0x4000_0000;
    const HALF: u32 = 0x3F00_0000;
    const MINUS_ONE: u32 = 0xBF80_0000;
    let functions = [
        "D3DRMVectorNormalize",
        "D3DRMVectorCrossProduct",
        "D3DRMVectorDotProduct",
        "D3DRMVectorModulus",
        "D3DRMCreateColorRGBA",
        "D3DRMCreateColorRGB",
        "D3DRMColorGetGreen",
        "D3DRMColorGetAlpha",
        "D3DRMQuaternionFromRotation",
        "D3DRMQuaternionMultiply",
        "D3DRMMatrixFromQuaternion",
        "D3DRMVectorReflect",
        "D3DRMVectorRotate",
        "D3DRMQuaternionSlerp",
        "D3DRMVectorAdd",
        "D3DRMVectorSubtract",
        "D3DRMVectorScale",
        "D3DRMColorGetRed",
        "D3DRMColorGetBlue",
        "D3DRMVectorRandom",
    ];
    let imports: &[(&str, &[&str])] = &[("D3DRM.DLL", &functions)];
    let index = |name: &str| functions.iter().position(|n| *n == name).unwrap();
    let float = |v: f32| v.to_bits();
    // Each operand and result has a block of 16 bytes of the data, by
    // number. Quaternions have the scalar first.
    let operands: &[(u32, [f32; 4])] = &[
        (1, [0.0, 0.0, 2.0, 0.0]),
        (2, [0.0, 0.0, 0.0, 0.0]),
        (3, [1.0, 0.0, 0.0, 0.0]),
        (4, [0.0, 1.0, 0.0, 0.0]),
        (5, [1.0, 2.0, 3.0, 0.0]),
        (6, [4.0, 5.0, 6.0, 0.0]),
        (7, [3.0, 4.0, 0.0, 0.0]),
        (8, [0.0, 0.0, 2.0, 0.0]),
        (9, [0.0, 1.0, 0.0, 0.0]),
        (10, [0.0, 0.0, 1.0, 0.0]),
        (11, [1.0, 1.0, 0.0, 0.0]),
        (12, [0.0, 0.0, 1.0, 0.0]),
        (13, [1.0, 0.0, 0.0, 0.0]),
    ];
    let mut data = vec![0u8; 64 * 16];
    for (n, values) in operands {
        for (i, v) in values.iter().enumerate() {
            let at = (*n * 16) as usize + 4 * i;
            data[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    // What a function returns: in EAX, a D3DVALUE in ST(0), or nothing.
    enum Ret {
        Eax(u32),
        Float,
        Nothing,
    }
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut wrong = a.create_label();
        let p = |n: u32| l.at(n * 16) as u32;
        let mut step = 0;
        // Call `name` with `args`; what it returns must be `ret`, then
        // each (block, word, value) must hold. Block 30 gets a D3DVALUE
        // the function returns in ST(0).
        let mut check = |a: &mut CodeAssembler,
                         name: &str,
                         args: &[u32],
                         ret: Ret,
                         words: &[(u32, u32, u32)]|
         -> Result<(), IcedError> {
            step += 1;
            a.mov(ebx, step)?;
            for &arg in args.iter().rev() {
                a.push(arg as i32)?;
            }
            a.call(l.import(index(name)))?;
            match ret {
                Ret::Eax(ret) => {
                    a.cmp(eax, ret as i32)?;
                    a.jne(wrong)?;
                }
                Ret::Float => a.fstp(dword_ptr(l.at(30 * 16)))?,
                Ret::Nothing => {}
            }
            for &(block, word, value) in words {
                a.cmp(dword_ptr(l.at(block * 16 + 4 * word)), value as i32)?;
                a.jne(wrong)?;
            }
            Ok(())
        };
        let normalized = [(1, 0, 0), (1, 1, 0), (1, 2, ONE)];
        check(
            a,
            "D3DRMVectorNormalize",
            &[p(1)],
            Ret::Eax(p(1)),
            &normalized,
        )?;
        let zero = [(2, 0, ONE), (2, 1, 0), (2, 2, 0)];
        check(a, "D3DRMVectorNormalize", &[p(2)], Ret::Eax(p(2)), &zero)?;
        let cross = [(20, 0, 0), (20, 1, 0), (20, 2, ONE)];
        check(
            a,
            "D3DRMVectorCrossProduct",
            &[p(20), p(3), p(4)],
            Ret::Eax(p(20)),
            &cross,
        )?;
        let dot = [(30, 0, float(32.0))];
        check(a, "D3DRMVectorDotProduct", &[p(5), p(6)], Ret::Float, &dot)?;
        check(
            a,
            "D3DRMVectorModulus",
            &[p(7)],
            Ret::Float,
            &[(30, 0, float(5.0))],
        )?;
        check(
            a,
            "D3DRMColorGetGreen",
            &[0x0000_FF00],
            Ret::Float,
            &[(30, 0, ONE)],
        )?;
        check(
            a,
            "D3DRMColorGetAlpha",
            &[0x00FF_FFFF],
            Ret::Float,
            &[(30, 0, 0)],
        )?;
        let rgba = [ONE, HALF, 0, TWO];
        check(a, "D3DRMCreateColorRGBA", &rgba, Ret::Eax(0xFFFF_7F00), &[])?;
        let rgb = [MINUS_ONE, 0, ONE];
        check(a, "D3DRMCreateColorRGB", &rgb, Ret::Eax(0xFF00_00FF), &[])?;
        let rotation = [
            (21, 0, ONE),
            (21, 1, 0),
            (21, 2, 0),
            (21, 3, 0),
            (8, 2, ONE),
        ];
        let args = [p(21), p(8), 0];
        check(
            a,
            "D3DRMQuaternionFromRotation",
            &args,
            Ret::Eax(p(21)),
            &rotation,
        )?;
        let product = [(22, 0, 0), (22, 1, 0), (22, 2, 0), (22, 3, ONE)];
        let args = [p(22), p(9), p(10)];
        check(
            a,
            "D3DRMQuaternionMultiply",
            &args,
            Ret::Eax(p(22)),
            &product,
        )?;
        // Half a turn about x: the diagonal 1, -1, -1, 1, the rest 0.
        let matrix: Vec<(u32, u32, u32)> = (0..16u32)
            .map(|i| {
                let value = match i {
                    0 | 15 => ONE,
                    5 | 10 => MINUS_ONE,
                    _ => 0,
                };
                (24 + i / 4, i % 4, value)
            })
            .collect();
        check(
            a,
            "D3DRMMatrixFromQuaternion",
            &[p(24), p(9)],
            Ret::Nothing,
            &matrix,
        )?;
        let reflected = [(28, 0, MINUS_ONE), (28, 1, ONE), (28, 2, 0)];
        let args = [p(28), p(11), p(4)];
        check(a, "D3DRMVectorReflect", &args, Ret::Eax(p(28)), &reflected)?;
        let rotated = [(29, 0, ONE), (29, 1, 0), (29, 2, 0)];
        let args = [p(29), p(3), p(12), 0];
        check(a, "D3DRMVectorRotate", &args, Ret::Eax(p(29)), &rotated)?;
        let slerp = [(31, 0, ONE), (31, 1, 0), (31, 2, 0), (31, 3, 0)];
        let args = [p(31), p(13), p(13), HALF];
        check(a, "D3DRMQuaternionSlerp", &args, Ret::Eax(p(31)), &slerp)?;
        let sum = [
            (32, 0, float(5.0)),
            (32, 1, float(7.0)),
            (32, 2, float(9.0)),
        ];
        check(
            a,
            "D3DRMVectorAdd",
            &[p(32), p(5), p(6)],
            Ret::Eax(p(32)),
            &sum,
        )?;
        let difference = [
            (33, 0, float(3.0)),
            (33, 1, float(3.0)),
            (33, 2, float(3.0)),
        ];
        let args = [p(33), p(6), p(5)];
        check(
            a,
            "D3DRMVectorSubtract",
            &args,
            Ret::Eax(p(33)),
            &difference,
        )?;
        let scaled = [(34, 0, TWO), (34, 1, float(4.0)), (34, 2, float(6.0))];
        check(
            a,
            "D3DRMVectorScale",
            &[p(34), p(5), TWO],
            Ret::Eax(p(34)),
            &scaled,
        )?;
        check(
            a,
            "D3DRMColorGetRed",
            &[0x00FF_0000],
            Ret::Float,
            &[(30, 0, ONE)],
        )?;
        check(
            a,
            "D3DRMColorGetBlue",
            &[0x00FF_0000],
            Ret::Float,
            &[(30, 0, 0)],
        )?;
        // The C runtime's first three numbers, its seed 1: 41, 18467 and
        // 6334, made length 1.
        let v = [41.0f32, 18467.0, 6334.0];
        let reciprocal = 1.0 / (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let random: Vec<(u32, u32, u32)> = (0..3u32)
            .map(|i| (35, i, float(v[i as usize] * reciprocal)))
            .collect();
        check(a, "D3DRMVectorRandom", &[p(35)], Ret::Eax(p(35)), &random)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut wrong)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, out) = run("d3drm_math", exe);
    assert_eq!(code, 0, "check {code} went wrong {out}");
}

/// A program that imports D3DRM.DLL's Direct3DRMCreate alone, as
/// Warhammer: Dark Omen's CD release does, starts and gets a Direct3DRM
/// object: QueryInterface gives the same interface for IUnknown and for
/// IDirect3DRM and counts a reference, and Release counts them down. The
/// program ends with the number of the first check that went wrong, or
/// 0.
#[test]
fn direct3drm_create_makes_an_object_that_counts_its_references() {
    let imports: &[(&str, &[&str])] = &[("D3DRM.DLL", &["Direct3DRMCreate"])];
    let mut data = vec![0u8; 64];
    // IID_IUnknown at 16, IID_IDirect3DRM at 32.
    data[16 + 8] = 0xC0;
    data[16 + 15] = 0x46;
    data[32..48].copy_from_slice(&[
        0x61, 0x93, 0xC4, 0x2B, 0x27, 0x83, 0xCF, 0x11, 0xAC, 0x4A, 0x00, 0x00, 0xC0, 0x38, 0x25,
        0xA1,
    ]);
    let exe = program(BASE, false, imports, &data, |a, l| {
        let mut wrong = a.create_label();
        a.mov(ebx, 1)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(0))?;
        a.test(eax, eax)?;
        a.jne(wrong)?;
        a.mov(esi, dword_ptr(l.at(0)))?;
        a.test(esi, esi)?;
        a.je(wrong)?;
        // QueryInterface of each IID: S_OK and the same pointer.
        for (step, iid) in [(2, 16), (3, 32)] {
            a.mov(ebx, step)?;
            a.push(l.at(4) as i32)?;
            a.push(l.at(iid) as i32)?;
            a.push(esi)?;
            a.mov(eax, dword_ptr(esi))?;
            a.call(dword_ptr(eax))?;
            a.test(eax, eax)?;
            a.jne(wrong)?;
            a.cmp(dword_ptr(l.at(4)), esi)?;
            a.jne(wrong)?;
        }
        // Three references, released one by one.
        for (step, left) in [(4, 2), (5, 1), (6, 0)] {
            a.mov(ebx, step)?;
            a.push(esi)?;
            a.mov(eax, dword_ptr(esi))?;
            a.call(dword_ptr(eax + 8))?;
            a.cmp(eax, left)?;
            a.jne(wrong)?;
        }
        a.xor(ebx, ebx)?;
        a.set_label(&mut wrong)?;
        a.mov(eax, ebx)?;
        a.ret()
    });
    let (code, out) = run("direct3drm_create", exe);
    assert_eq!(code, 0, "check {code} went wrong {out}");
}

/// A GUI program made for the Windows `major`.`minor` (its subsystem
/// version) with a visible edit control of the style `style` in a popup
/// of its own class. The popup's procedure notes the WM_CTLCOLOR*
/// messages it gets, 1 for WM_CTLCOLOREDIT and 2 for WM_CTLCOLORSTATIC,
/// and passes them on to DefWindowProcA. The program paints the edit
/// with UpdateWindow and ends with what was noted.
fn edit_colors_program(style: i32, (major, minor): (u16, u16)) -> Vec<u8> {
    const WM_CTLCOLOREDIT: i32 = 0x0133;
    const WM_CTLCOLORSTATIC: i32 = 0x0138;
    const WS_CHILD_VISIBLE: i32 = 0x5000_0000;
    let names: &[&str] = &[
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "UpdateWindow",
    ];
    let kernel: &[&str] = &["ExitProcess"];
    let imports: &[(&str, &[&str])] = &[("USER32.dll", names), ("KERNEL32.dll", kernel)];
    let mut d = Data::default();
    let name = d.text("EditColors");
    let edit = d.text("Edit");
    let text = d.text("WWWW");
    let asked = d.add(&[0; 4]);
    let mut wndclass = [0; 40];
    wndclass[16..20].copy_from_slice(&BASE.to_le_bytes());
    let class = d.add(&wndclass);
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_GUI)
        .subsystem_version(major, minor);
    program_with(b, false, imports, &d.0, |a, l| {
        let f = |name: &str| l.import(names.iter().position(|n| *n == name).unwrap());
        let mut start = a.create_label();
        a.call(start)?;
        // The window procedure.
        let mut not_edit = a.create_label();
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), WM_CTLCOLOREDIT)?;
        a.jne(not_edit)?;
        a.or(dword_ptr(l.at(asked)), 1)?;
        a.set_label(&mut not_edit)?;
        a.cmp(dword_ptr(esp + 8), WM_CTLCOLORSTATIC)?;
        a.jne(other)?;
        a.or(dword_ptr(l.at(asked)), 2)?;
        a.set_label(&mut other)?;
        a.jmp(f("DefWindowProcA"))?;
        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(class + 4)), eax)?;
        a.mov(dword_ptr(l.at(class + 36)), l.at(name) as i32)?;
        a.push(l.at(class) as i32)?;
        a.call(f("RegisterClassA"))?;
        for value in [0, BASE as i32, 0, 0, 100, 200, 0, 0, POPUP] {
            a.push(value)?;
        }
        a.push(l.at(name) as i32)?;
        a.push(l.at(name) as i32)?;
        a.push(0)?;
        a.call(f("CreateWindowExA"))?;
        a.push(0)?;
        a.push(BASE as i32)?;
        a.push(5)?;
        a.push(eax)?;
        for value in [40, 100, 0, 0, WS_CHILD_VISIBLE | style] {
            a.push(value)?;
        }
        a.push(l.at(text) as i32)?;
        a.push(l.at(edit) as i32)?;
        a.push(0)?;
        a.call(f("CreateWindowExA"))?;
        a.push(eax)?;
        a.call(f("UpdateWindow"))?;
        a.push(dword_ptr(l.at(asked)))?;
        a.call(l.import(names.len()))
    })
}

#[test]
fn a_win32_program_for_windows_3_gets_edit_colors_for_a_read_only_edit() {
    // Windows 98's USER checks the version the program was made for,
    // which for a Win32 program is its header's subsystem version: one
    // made for 3.10 gets WM_CTLCOLOREDIT for a read-only edit, one made
    // for 4.0 WM_CTLCOLORSTATIC.
    const ES_MULTILINE: i32 = 0x0004;
    const ES_READONLY: i32 = 0x0800;
    const WS_DISABLED: i32 = 0x0800_0000;
    for (style, what) in [
        (ES_MULTILINE | ES_READONLY, "read-only"),
        (ES_MULTILINE | WS_DISABLED, "disabled"),
        (WS_DISABLED, "disabled single-line"),
    ] {
        let exe = edit_colors_program(style, (3, 10));
        let (code, out) = run("edit_colors_win32_3", exe);
        assert_eq!(code, 1, "a {what} edit of a 3.10 program: {out}");
        let exe = edit_colors_program(style, (4, 0));
        let (code, out) = run("edit_colors_win32_4", exe);
        assert_eq!(code, 2, "a {what} edit of a 4.0 program: {out}");
    }
    let exe = edit_colors_program(ES_MULTILINE, (4, 0));
    let (code, out) = run("edit_colors_win32_plain", exe);
    assert_eq!(code, 1, "an edit that takes input: {out}");
}
