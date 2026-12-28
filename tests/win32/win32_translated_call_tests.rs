//! Calls of the built-in Windows from translated code, whose blocks hold
//! the stubs' traps (`dynrec::helpers::win32_call`): a program that calls
//! functions which switch threads, call it back, change its pages, wait,
//! read the clock, change the FPU and write over the stub that runs, on
//! the interpreter and the recompiler side by side. After every batch
//! everything the program can see is the same. Another program has reads
//! off one register before and after a trap that takes their page away.

use crate::dyndiff;
use chrono::NaiveDate;
use iced_x86::code_asm::*;
use rust_dos::cpu::{CoreMode, Cpu, HostConsole};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;

const BASE: u32 = 0x40_0000;
/// Rounds of the program's loop.
const ROUNDS: i32 = 300;
/// Where its variables are in the block VirtualAlloc gave it, from EBX.
const EVENTS: [i32; 2] = [0, 4];
const COUNTER: i32 = 8;
const ARRAY: i32 = 0x20;
const SUM: i32 = 0x40;
const CRITICAL: i32 = 0x60;

/// The program. It ends with 2Ah.
fn program() -> Result<Vec<u8>, IcedError> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    const KERNEL: [&str; 17] = [
        "ExitProcess",
        "VirtualAlloc",
        "VirtualFree",
        "CreateThread",
        "CreateEventA",
        "SetEvent",
        "WaitForSingleObject",
        "Sleep",
        "GetTickCount",
        "QueryPerformanceCounter",
        "InitializeCriticalSection",
        "EnterCriticalSection",
        "LeaveCriticalSection",
        "GetCurrentProcess",
        "WriteProcessMemory",
        "GetLastError",
        "SetLastError",
    ];
    const CRT: [&str; 3] = ["qsort", "sin", "_controlfp"];
    let iat = b.imports(&[
        ("KERNEL32.DLL", &KERNEL.map(Imp::Name)),
        ("MSVCRT.DLL", &CRT.map(Imp::Name)),
    ]);
    let slot = |name: &str| {
        let at = |dll: usize, names: &[&str]| {
            let i = names.iter().position(|n| *n == name)?;
            Some(iat[dll][i])
        };
        at(0, &KERNEL).or_else(|| at(1, &CRT)).unwrap()
    };
    let f = |name: &str| dword_ptr(slot(name) as u64);
    let rva = b.next_rva();

    // The other thread: gives the turn back each time it gets it.
    let mut a = CodeAssembler::new(32)?;
    let mut again = a.create_label();
    a.mov(ebx, dword_ptr(esp + 4))?;
    a.set_label(&mut again)?;
    a.push(-1)?;
    a.push(dword_ptr(ebx + EVENTS[0]))?;
    a.call(f("WaitForSingleObject"))?;
    a.add(dword_ptr(ebx + SUM), 7)?;
    a.push(dword_ptr(ebx + EVENTS[1]))?;
    a.call(f("SetEvent"))?;
    a.push(0)?;
    a.call(f("Sleep"))?;
    a.jmp(again)?;
    let other = BASE + rva;
    let mut code = a.assemble(other as u64)?;

    // qsort's comparison, which calls Windows too.
    let mut a = CodeAssembler::new(32)?;
    a.call(f("GetLastError"))?;
    a.mov(ecx, dword_ptr(esp + 4))?;
    a.mov(edx, dword_ptr(esp + 8))?;
    a.mov(eax, dword_ptr(ecx))?;
    a.sub(eax, dword_ptr(edx))?;
    a.ret()?;
    let compare = other + code.len() as u32;
    code.extend(a.assemble(compare as u64)?);

    let entry = rva + code.len() as u32;
    let mut a = CodeAssembler::new(32)?;
    let mut round = a.create_label();

    // The variables, two events that reset themselves, a critical section
    // and the other thread.
    a.push(4)?;
    a.push(0x3000)?;
    a.push(0x1000)?;
    a.push(0)?;
    a.call(f("VirtualAlloc"))?;
    a.mov(ebx, eax)?;
    for event in EVENTS {
        for _ in 0..4 {
            a.push(0)?;
        }
        a.call(f("CreateEventA"))?;
        a.mov(dword_ptr(ebx + event), eax)?;
    }
    a.lea(eax, dword_ptr(ebx + CRITICAL))?;
    a.push(eax)?;
    a.call(f("InitializeCriticalSection"))?;
    a.push(0)?;
    a.push(0)?;
    a.push(ebx)?;
    a.push(other)?;
    a.push(0)?;
    a.push(0)?;
    a.call(f("CreateThread"))?;
    a.mov(esi, ROUNDS)?;

    a.set_label(&mut round)?;
    // Clocks, read at the instruction they are called at.
    a.call(f("GetTickCount"))?;
    a.add(dword_ptr(ebx + SUM), eax)?;
    a.lea(eax, dword_ptr(ebx + COUNTER))?;
    a.push(eax)?;
    a.call(f("QueryPerformanceCounter"))?;
    a.mov(eax, dword_ptr(ebx + COUNTER))?;
    a.xor(dword_ptr(ebx + SUM), eax)?;
    // The other thread's turn, and back.
    a.push(dword_ptr(ebx + EVENTS[0]))?;
    a.call(f("SetEvent"))?;
    a.push(-1)?;
    a.push(dword_ptr(ebx + EVENTS[1]))?;
    a.call(f("WaitForSingleObject"))?;
    // A call that calls the program back.
    for i in 0..5 {
        a.mov(eax, esi)?;
        a.imul_3(eax, eax, 0x4321 + 0x1357 * i)?;
        a.and(eax, 0xFFF)?;
        a.mov(dword_ptr(ebx + ARRAY + 4 * i), eax)?;
    }
    a.push(compare)?;
    a.push(4)?;
    a.push(5)?;
    a.lea(eax, dword_ptr(ebx + ARRAY))?;
    a.push(eax)?;
    a.call(f("qsort"))?;
    a.add(esp, 16)?;
    a.mov(eax, dword_ptr(ebx + ARRAY + 8))?;
    a.add(dword_ptr(ebx + SUM), eax)?;
    // The FPU's registers and control word around calls that change them.
    a.fild(dword_ptr(ebx + ARRAY + 4))?;
    a.fld1()?;
    a.push(0x3_0000)?;
    a.push(0x1_0000)?;
    a.call(f("_controlfp"))?;
    a.add(esp, 8)?;
    a.faddp(st1, st0)?;
    a.sub(esp, 8)?;
    a.fstp(qword_ptr(esp))?;
    a.call(f("sin"))?;
    a.add(esp, 8)?;
    a.fadd_2(st0, st0)?;
    a.fstp(dword_ptr(ebx + SUM + 4))?;
    // Pages that come and go under the same addresses.
    a.push(4)?;
    a.push(0x3000)?;
    a.push(0x2000)?;
    a.push(0)?;
    a.call(f("VirtualAlloc"))?;
    a.mov(edi, eax)?;
    a.add(dword_ptr(edi + 0x1004), esi)?;
    a.mov(eax, dword_ptr(edi + 0x1004))?;
    a.add(dword_ptr(ebx + SUM), eax)?;
    a.push(0x8000)?;
    a.push(0)?;
    a.push(edi)?;
    a.call(f("VirtualFree"))?;
    // Calls that do little.
    a.push(esi)?;
    a.call(f("SetLastError"))?;
    a.call(f("GetLastError"))?;
    a.add(dword_ptr(ebx + SUM), eax)?;
    a.lea(eax, dword_ptr(ebx + CRITICAL))?;
    a.push(eax)?;
    a.push(eax)?;
    a.call(f("EnterCriticalSection"))?;
    a.call(f("LeaveCriticalSection"))?;
    // Now and then a wait.
    a.test(esi, 31)?;
    let mut no_wait = a.create_label();
    a.jnz(no_wait)?;
    a.push(1)?;
    a.call(f("Sleep"))?;
    a.set_label(&mut no_wait)?;
    a.dec(esi)?;
    a.jnz(round)?;

    // WriteProcessMemory over the RET 20 of its own stub, which the block
    // that runs holds: a RET leaves the arguments to the program.
    a.mov(dword_ptr(ebx + SUM + 8), 0x90_90C3)?;
    a.push(0)?;
    a.push(3)?;
    a.lea(eax, dword_ptr(ebx + SUM + 8))?;
    a.push(eax)?;
    a.mov(eax, f("WriteProcessMemory"))?;
    a.add(eax, 5)?;
    a.push(eax)?;
    a.call(f("GetCurrentProcess"))?;
    a.push(eax)?;
    a.mov(edi, esp)?;
    a.call(f("WriteProcessMemory"))?;
    a.mov(esp, edi)?;
    a.add(esp, 20)?;
    a.push(0x2A)?;
    a.call(f("ExitProcess"))?;

    code.extend(a.assemble((BASE + entry) as u64)?);
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(entry);
    Ok(b.build())
}

fn machine(test: &str, program: &[u8], core: CoreMode) -> (Box<Cpu>, std::path::PathBuf) {
    let name = format!("rust-dos-call-{test}-{core:?}-{}", std::process::id());
    let path = std::env::temp_dir().join(name);
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("CALLS.EXE"), program).unwrap();
    let mut cpu = Cpu::new(path.clone());
    cpu.core = core;
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.bus.set_cycles_per_ms(20_000);
    cpu.load_shell();
    assert!(cpu.load_executable("CALLS.EXE", None));
    (cpu, path)
}

/// Both machines charged each thread the same time and instructions, which
/// `lockstep` doesn't compare: a switch in a call from a block counts the
/// block's instructions before it (`dynrec::helpers::win32_call`).
fn assert_same_thread_times(a: &mut Cpu, b: &mut Cpu) {
    let times = [a, b].map(rust_dos::win32::thread_times);
    assert_eq!(times[0], times[1], "the threads' times");
}

/// Batches of a length that isn't a round one end at every place of the
/// calls sooner or later.
#[test]
fn calls_from_translated_code_do_what_they_do_from_the_interpreter() {
    let noon = NaiveDate::from_ymd_opt(1999, 4, 11).and_then(|d| d.and_hms_opt(12, 0, 0));
    rust_dos::hosttime::fix(noon);
    let program = program().unwrap();
    let (mut a, a_path) = machine("lockstep", &program, CoreMode::Normal);
    let (mut b, b_path) = machine("lockstep", &program, CoreMode::Dynamic);
    let mut ended = false;
    for _ in 0..400 {
        dyndiff::lockstep(&mut a, &mut b, 1, 1_237, |_, _| {}).unwrap_or_else(|e| panic!("{e}"));
        assert_same_thread_times(&mut a, &mut b);
        ended = a.at_shell_prompt();
        if ended {
            break;
        }
    }
    while !ended {
        dyndiff::lockstep(&mut a, &mut b, 10, 50_021, |_, _| {}).unwrap_or_else(|e| panic!("{e}"));
        assert_same_thread_times(&mut a, &mut b);
        ended = a.at_shell_prompt();
        assert!(
            a.bus.clock.now_ns() < 60_000_000_000,
            "the program doesn't end"
        );
    }
    crate::assert_ended_by_itself(&a);
    assert_eq!((a.errorlevel, b.errorlevel), (0x2A, 0x2A));
    let calls = b.dynrec.calls().expect("translated code ran").clone();
    // Nearly all of them were made from translated code, some of them left
    // it (the thread switches, the callbacks) and most didn't.
    let all = b.bus.win32.calls;
    assert!(calls.win32 * 10 > all * 8, "{} of {all}", calls.win32);
    assert!(calls.win32_left > ROUNDS as u64, "{}", calls.win32_left);
    assert!(
        calls.win32_left * 4 < calls.win32 * 3,
        "{} of {}",
        calls.win32_left,
        calls.win32
    );
    drop((a, b));
    fs::remove_dir_all(a_path).unwrap();
    fs::remove_dir_all(b_path).unwrap();
}

/// Rounds of `decommitting_program`'s loop.
const FREES: i32 = 50;

/// A program that has a read off EBX before the trap of VirtualFree and one
/// off it after the trap, in one block: it writes both over the stubs around
/// it. The call takes the page they read away, so the second read faults,
/// and the program's handler commits a new page for it, of zeros. It ends
/// with the number of faults, plus all that the second reads found.
fn decommitting_program() -> Result<Vec<u8>, IcedError> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    const KERNEL: [&str; 5] = [
        "ExitProcess",
        "VirtualAlloc",
        "VirtualFree",
        "GetCurrentProcess",
        "WriteProcessMemory",
    ];
    let iat = b.imports(&[("KERNEL32.DLL", &KERNEL.map(Imp::Name))]);
    let f = |name: &str| {
        let i = KERNEL.iter().position(|n| *n == name).unwrap();
        dword_ptr(iat[0][i] as u64)
    };
    let rva = b.next_rva();

    // The handler: CONTEXT has EBX at A4h, and EBP, the count, at B4h.
    let mut a = CodeAssembler::new(32)?;
    a.mov(eax, dword_ptr(esp + 12))?;
    a.inc(dword_ptr(eax + 0xB4))?;
    a.push(4)?;
    a.push(0x1000)?;
    a.push(0x1000)?;
    a.push(dword_ptr(eax + 0xA4))?;
    a.call(f("VirtualAlloc"))?;
    a.xor(eax, eax)?;
    a.ret()?;
    let handler = BASE + rva;
    let mut code = a.assemble(handler as u64)?;

    let entry = rva + code.len() as u32;
    let mut a = CodeAssembler::new(32)?;
    let mut round = a.create_label();
    a.push(handler)?;
    a.push(dword_ptr(0).fs())?;
    a.mov(dword_ptr(0).fs(), esp)?;
    // MOV EAX, [EBX] and NOPs up to the trap, and after its 5 bytes
    // MOV ECX, [EBX+4] and RET 12.
    let patches: [(i32, [u32; 2], i32); 2] = [
        (-8, [0x9090_038B, 0x9090_9090], 8),
        (5, [0xC204_4B8B, 0x0000_000C], 6),
    ];
    for (at, bytes, len) in patches {
        a.push(bytes[1])?;
        a.push(bytes[0])?;
        a.mov(eax, esp)?;
        a.push(0)?;
        a.push(len)?;
        a.push(eax)?;
        a.mov(eax, f("VirtualFree"))?;
        a.add(eax, at)?;
        a.push(eax)?;
        a.call(f("GetCurrentProcess"))?;
        a.push(eax)?;
        a.call(f("WriteProcessMemory"))?;
        a.add(esp, 8)?;
    }
    a.push(4)?;
    a.push(0x2000)?;
    a.push(0x1000)?;
    a.push(0)?;
    a.call(f("VirtualAlloc"))?;
    a.mov(ebx, eax)?;
    a.xor(ebp, ebp)?;
    a.xor(edi, edi)?;
    a.mov(esi, FREES)?;
    a.set_label(&mut round)?;
    a.push(4)?;
    a.push(0x1000)?;
    a.push(0x1000)?;
    a.push(ebx)?;
    a.call(f("VirtualAlloc"))?;
    // (These put the page into the TLB for the read before the call.)
    a.mov(dword_ptr(ebx), esi)?;
    a.mov(dword_ptr(ebx + 4), 0x100)?;
    a.push(0x4000)?;
    a.push(0x1000)?;
    a.push(ebx)?;
    a.mov(eax, f("VirtualFree"))?;
    a.sub(eax, 8)?;
    a.call(eax)?;
    a.add(edi, ecx)?;
    a.dec(esi)?;
    a.jnz(round)?;
    // (DOS gets the low byte.)
    a.test(edi, edi)?;
    let mut end = a.create_label();
    a.jz(end)?;
    a.mov(ebp, 0xEE)?;
    a.set_label(&mut end)?;
    a.push(ebp)?;
    a.call(f("ExitProcess"))?;
    code.extend(a.assemble((BASE + entry) as u64)?);
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(entry);
    Ok(b.build())
}

/// A block goes on after a call of the built-in Windows only with the page
/// tables as they were, and no operand after it takes the page an operand
/// before it found (`group::Plan`, x86-64): else the second read would find
/// the page that the call took away.
#[test]
fn a_read_after_a_call_that_takes_its_page_away_faults() {
    let noon = NaiveDate::from_ymd_opt(1999, 4, 11).and_then(|d| d.and_hms_opt(12, 0, 0));
    rust_dos::hosttime::fix(noon);
    let program = decommitting_program().unwrap();
    let (mut a, a_path) = machine("decommit", &program, CoreMode::Normal);
    let (mut b, b_path) = machine("decommit", &program, CoreMode::Dynamic);
    for _ in 0..200 {
        dyndiff::lockstep(&mut a, &mut b, 1, 12_347, |_, _| {}).unwrap_or_else(|e| panic!("{e}"));
        if a.at_shell_prompt() {
            break;
        }
    }
    crate::assert_ended_by_itself(&a);
    assert_eq!((a.errorlevel, b.errorlevel), (FREES as u8, FREES as u8));
    let calls = b.dynrec.calls().expect("translated code ran").clone();
    assert!(calls.win32_left >= FREES as u64, "{}", calls.win32_left);
    drop((a, b));
    fs::remove_dir_all(a_path).unwrap();
    fs::remove_dir_all(b_path).unwrap();
}
