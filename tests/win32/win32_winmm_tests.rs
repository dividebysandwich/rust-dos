//! The built-in Windows' WINMM: a periodic timer counted over emulated
//! time, MIDI out reaching the MPU-401's synthesizer, MCI playing a CD
//! image's audio track, and RIFF files read and written with the mmio
//! functions. Each runs on the interpreter and on the dynamic
//! recompiler. The programs are PE files made with rust-dos-pe's
//! builder, their code assembled with iced.

use crate::cdimage;

use iced_x86::code_asm::*;
use rust_dos::cdrom::audio::PlayState;
use rust_dos::cpu::{CoreMode, Cpu, HostConsole};
use rust_dos::disk::MountOptions;
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;
const STD_OUTPUT_HANDLE: i32 = -11;
const CORES: [CoreMode; 2] = [CoreMode::Normal, CoreMode::Dynamic];

/// Where a test program's data and imports are, for its code.
struct Layout {
    data: u32,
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
    program_with(imports, data, |_| {}, f)
}

/// `program`, with what `extra` adds to the image (its resources).
fn program_with(
    imports: &[(&str, &[&str])],
    data: &[u8],
    extra: impl FnOnce(&mut Builder),
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    extra(&mut b);
    let lists: Vec<Vec<Imp>> = imports
        .iter()
        .map(|(_, names)| names.iter().map(|n| Imp::Name(n)).collect())
        .collect();
    let dlls: Vec<(&str, &[Imp])> = imports
        .iter()
        .zip(&lists)
        .map(|((dll, _), list)| (*dll, list.as_slice()))
        .collect();
    let iat = b.imports(&dlls).concat();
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
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.entry(code_rva);
    b.build()
}

/// The folder of a test's drive C:.
fn scratch_path(name: &str) -> PathBuf {
    PathBuf::from("target/test_win32_winmm").join(name)
}

/// A fresh folder for a test's drive C:, with `files` in it.
fn scratch(name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let base = scratch_path(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        let path = base.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    base
}

/// A DLL named `name` that exports the function of the code `f` makes as
/// `export`. `f` gets the address of 16 bytes of data that it can write.
fn driver_dll(
    name: &str,
    export: &str,
    f: impl FnOnce(&mut CodeAssembler, u64) -> Result<(), IcedError>,
) -> Vec<u8> {
    const DLL_BASE: u32 = 0x1000_0000;
    let mut b = Builder::dll(DLL_BASE, name);
    let data_rva = b.section(
        ".data",
        &[0; 16],
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let code_rva = b.next_rva();
    let ip = (DLL_BASE + code_rva) as u64;
    let mut a = CodeAssembler::new(32).unwrap();
    f(&mut a, (DLL_BASE + data_rva) as u64).unwrap();
    // DllMain.
    let mut main = a.create_label();
    a.set_label(&mut main).unwrap();
    a.mov(eax, 1).unwrap();
    a.ret_1(12).unwrap();
    let offsets = iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
    let assembled = a.assemble_options(ip, offsets).unwrap();
    let main = (assembled.label_ip(&main).unwrap() - ip) as u32;
    let code = assembled.inner.code_buffer;
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.export(Some(export), 1, code_rva);
    b.entry(code_rva + main);
    b.build()
}

/// `text` as the wide string a function takes, with its NUL.
fn wide(text: &str) -> Vec<u8> {
    let units = text.encode_utf16().chain([0]);
    units.flat_map(|unit| unit.to_le_bytes()).collect()
}

/// A machine on `core` with the built-in Windows on, `program` loaded
/// from the shell as T.EXE, and what it prints kept. `prepare` runs
/// before the program is loaded.
fn machine(
    test: &str,
    core: CoreMode,
    files: &[(&str, Vec<u8>)],
    prepare: impl FnOnce(&mut Cpu),
) -> Box<Cpu> {
    let mut cpu = Cpu::new(scratch(test, files));
    cpu.core = core;
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    prepare(&mut cpu);
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

/// Run one batch; whether the program ended and the shell is back.
fn batch(cpu: &mut Cpu) -> bool {
    cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
    run_batch(cpu, &mut NoHook, false) == StopReason::ShellReloaded
}

/// Run the machine until the program ends, for at most `batches`
/// batches, calling `watch` after each.
fn run_to_exit(cpu: &mut Cpu, batches: usize, mut watch: impl FnMut(&Cpu)) {
    for _ in 0..batches {
        let ended = batch(cpu);
        watch(cpu);
        if ended {
            crate::assert_ended_by_itself(cpu);
            return;
        }
    }
    panic!("the program didn't end: {:?}", printed(cpu));
}

/// What the program printed, to standard output and error.
fn printed(cpu: &Cpu) -> String {
    let console = cpu.host_console.as_ref().unwrap();
    let mut text = console.stdout.clone();
    text.extend(&console.stderr);
    String::from_utf8_lossy(&text).into_owned()
}

/// Put `bytes` at `offset` of `data`.
fn put(data: &mut [u8], offset: usize, bytes: &[u8]) {
    data[offset..offset + bytes.len()].copy_from_slice(bytes);
}

/// Call the import `slot` with `args`, pushed last first.
fn call(a: &mut CodeAssembler, slot: AsmMemoryOperand, args: &[i32]) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg)?;
    }
    a.call(slot)
}

/// Set bit `bit` of EBX when EAX is `value`.
fn check_eax(a: &mut CodeAssembler, value: i32, bit: u32) -> Result<(), IcedError> {
    let mut skip = a.create_label();
    a.cmp(eax, value)?;
    a.jne(skip)?;
    a.or(ebx, 1 << bit)?;
    a.set_label(&mut skip)?;
    a.nop()
}

const TIMER_COUNT: u32 = 0x00;
const TIMER_START: u32 = 0x04;

/// A periodic timer of 10 ms counted by its callback over Sleep(105),
/// then killed. The exit code is the count, with bit 4 set if the
/// callback ran in the 50 ms after the kill, and bits 5 and 6 if
/// timeGetTime saw less than 105 ms or more than 120 ms pass over the
/// Sleep.
fn timer_program() -> Vec<u8> {
    const TIME_PERIODIC: i32 = 1;
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["Sleep", "ExitProcess"]),
        (
            "WINMM.dll",
            &["timeSetEvent", "timeKillEvent", "timeGetTime"],
        ),
    ];
    program(imports, &[0; 0x20], |a, l| {
        // The callback's address in EBP, which the CALL over it pushes.
        let mut start = a.create_label();
        a.call(start)?;
        // void CALLBACK TimeProc(UINT id, UINT msg, DWORD_PTR user,
        // DWORD_PTR dw1, DWORD_PTR dw2)
        a.inc(dword_ptr(l.at(TIMER_COUNT)))?;
        a.ret_1(20)?;
        a.set_label(&mut start)?;
        a.pop(ebp)?;
        a.call(l.import(4))?;
        a.mov(dword_ptr(l.at(TIMER_START)), eax)?;
        a.push(TIME_PERIODIC)?;
        a.push(0)?;
        a.push(ebp)?;
        a.push(1)?;
        a.push(10)?;
        a.call(l.import(2))?;
        a.mov(esi, eax)?;
        call(a, l.import(0), &[105])?;
        a.push(esi)?;
        a.call(l.import(3))?;
        a.call(l.import(4))?;
        a.sub(eax, dword_ptr(l.at(TIMER_START)))?;
        a.mov(edi, eax)?;
        a.mov(ebx, dword_ptr(l.at(TIMER_COUNT)))?;
        call(a, l.import(0), &[50])?;
        let mut quiet = a.create_label();
        a.cmp(ebx, dword_ptr(l.at(TIMER_COUNT)))?;
        a.je(quiet)?;
        a.or(ebx, 1 << 4)?;
        a.set_label(&mut quiet)?;
        let mut long_enough = a.create_label();
        a.cmp(edi, 105)?;
        a.jae(long_enough)?;
        a.or(ebx, 1 << 5)?;
        a.set_label(&mut long_enough)?;
        let mut short_enough = a.create_label();
        a.cmp(edi, 120)?;
        a.jbe(short_enough)?;
        a.or(ebx, 1 << 6)?;
        a.set_label(&mut short_enough)?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

#[test]
fn a_periodic_timer_fires_once_a_period_of_emulated_time() {
    for core in CORES {
        let mut cpu = machine("timer", core, &[("T.EXE", timer_program())], |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        // Sleep(105) holds 10 periods of 10 ms, and one more may come
        // due as the thread wakes.
        let code = cpu.errorlevel;
        assert!((10..=11).contains(&code), "{core:?}: exit code {code:#x}");
        assert!(printed(&cpu).is_empty(), "{:?}", printed(&cpu));
    }
}

const PLACE_START: u32 = 0x00;
const PLACE_CALLED: u32 = 0x08;
const PLACE_NOW: u32 = 0x10;

/// A one-shot timer of 10 ms set half a millisecond after timeGetTime
/// moved on. The exit code is the time from there to its call, in units
/// of 119 counts of QueryPerformanceCounter's 1193180 a second, 0.1 ms.
fn timer_place_program() -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["QueryPerformanceCounter", "Sleep", "ExitProcess"]),
        ("WINMM.dll", &["timeSetEvent", "timeGetTime"]),
    ];
    program(imports, &[0; 0x20], |a, l| {
        // The callback's address in EBP, which the CALL over it pushes.
        let mut start = a.create_label();
        a.call(start)?;
        a.push(l.at(PLACE_CALLED) as i32)?;
        a.call(l.import(0))?;
        a.ret_1(20)?;
        a.set_label(&mut start)?;
        a.pop(ebp)?;
        a.call(l.import(4))?;
        a.mov(esi, eax)?;
        let mut same = a.create_label();
        a.set_label(&mut same)?;
        a.call(l.import(4))?;
        a.cmp(eax, esi)?;
        a.je(same)?;
        a.push(l.at(PLACE_START) as i32)?;
        a.call(l.import(0))?;
        let mut early = a.create_label();
        a.set_label(&mut early)?;
        a.push(l.at(PLACE_NOW) as i32)?;
        a.call(l.import(0))?;
        a.mov(eax, dword_ptr(l.at(PLACE_NOW)))?;
        a.sub(eax, dword_ptr(l.at(PLACE_START)))?;
        a.cmp(eax, 597)?;
        a.jb(early)?;
        a.push(0)?;
        a.push(0)?;
        a.push(ebp)?;
        a.push(1)?;
        a.push(10)?;
        a.call(l.import(3))?;
        call(a, l.import(1), &[50])?;
        a.mov(eax, dword_ptr(l.at(PLACE_CALLED)))?;
        a.sub(eax, dword_ptr(l.at(PLACE_START)))?;
        a.xor(edx, edx)?;
        a.mov(ecx, 119)?;
        a.div(ecx)?;
        a.push(eax)?;
        a.call(l.import(2))?;
        a.int3()
    })
}

/// timeSetEvent's first call comes just before timeGetTime's step that
/// ends the delay, as on Windows 98 SE after timeBeginPeriod(1)
/// (fixtures/probe-timer-phase), and not the delay after the moment the
/// timer was set, which is 10.5 ms here.
#[test]
fn a_multimedia_timer_comes_as_a_millisecond_ends() {
    for core in CORES {
        let mut cpu = machine("timer_place", core, &[("T.EXE", timer_place_program())], |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        // The spin that sees the first millisecond start and the switch to
        // the timer's thread take some of the time: 0.2 ms at most.
        let code = cpu.errorlevel;
        assert!((107..=110).contains(&code), "{core:?}: {code} tenths of a millisecond");
    }
}

const SPIN_FLAG: u32 = 0x00;
const SPIN_START: u32 = 0x04;
const SPIN_TICKS: u32 = 0x08;

/// A thread started, then a periodic timer of 5 ms, whose thread is of a
/// higher priority and preempts the main one every period, and the main
/// thread spinning until the thread sets a flag, for at most 2 seconds.
/// The exit code is 1 if the flag came, 2 if it didn't, with bit 4 set if
/// the timer never ran.
fn preempted_spin_program() -> Vec<u8> {
    const TIME_PERIODIC: i32 = 1;
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["CreateThread", "ExitProcess"]),
        ("WINMM.dll", &["timeSetEvent", "timeGetTime"]),
    ];
    program(imports, &[0; 0x20], |a, l| {
        // CreateThread's last three arguments, then its start address,
        // which the call pushes: the code after it, the thread's, which
        // sets the flag and ends.
        let mut start = a.create_label();
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(start)?;
        a.mov(dword_ptr(l.at(SPIN_FLAG)), 1)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        // The timer's callback (id, msg, user, dw1, dw2), whose address
        // the call before it pushes: count.
        let mut main = a.create_label();
        a.set_label(&mut start)?;
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.call(main)?;
        a.inc(dword_ptr(l.at(SPIN_TICKS)))?;
        a.ret_1(20)?;
        a.set_label(&mut main)?;
        a.pop(ebp)?;
        a.push(TIME_PERIODIC)?;
        a.push(0)?;
        a.push(ebp)?;
        a.push(1)?;
        a.push(5)?;
        a.call(l.import(2))?;
        a.call(l.import(3))?;
        a.mov(dword_ptr(l.at(SPIN_START)), eax)?;
        let (mut spin, mut done) = (a.create_label(), a.create_label());
        a.mov(ebx, 1)?;
        a.set_label(&mut spin)?;
        a.cmp(dword_ptr(l.at(SPIN_FLAG)), 0)?;
        a.jne(done)?;
        a.call(l.import(3))?;
        a.sub(eax, dword_ptr(l.at(SPIN_START)))?;
        a.cmp(eax, 2000)?;
        a.jb(spin)?;
        a.mov(ebx, 2)?;
        a.set_label(&mut done)?;
        let mut ticked = a.create_label();
        a.cmp(dword_ptr(l.at(SPIN_TICKS)), 0)?;
        a.jne(ticked)?;
        a.or(ebx, 1 << 4)?;
        a.set_label(&mut ticked)?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

/// A thread that a multimedia timer's thread preempts goes on with the
/// rest of its turn, so another thread of its priority gets the
/// processor when that turn is over, as on Windows. The timer used to
/// start the spinning thread's turn over every period, and the other
/// thread, started before the timer, never ran.
#[test]
fn a_thread_a_timer_preempts_still_gives_way_at_the_end_of_its_turn() {
    for core in CORES {
        let files = [("T.EXE", preempted_spin_program())];
        let mut cpu = machine("preempted_spin", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        let code = cpu.errorlevel;
        assert_eq!(code, 1, "{core:?}: exit code {code:#x}");
        assert!(printed(&cpu).is_empty(), "{:?}", printed(&cpu));
    }
}

const NEST_DONE: u32 = 0x00;
const NEST_BUSY: u32 = 0x04;
const NEST_TICKS: u32 = 0x08;
const NEST_SEEN: u32 = 0x0C;
const NEST_OVERLAP: u32 = 0x10;
const NEST_MAIN_BUSY: u32 = 0x14;
const NEST_START: u32 = 0x18;

/// A thread that ten times sleeps 1 ms and then is busy for 8 ms, with a
/// flag set, a periodic timer of 5 ms, and the main thread, of the
/// thread's priority, spinning until the thread is done, for at most 2
/// seconds, counting the passes it makes while the flag is set. The
/// thread whose sleep ends preempts the main one, and the timer's thread
/// preempts it while it is busy. The exit code has bit 0 set if the
/// thread never finished, bit 1 if the main thread ran while the other
/// was busy, and bit 2 if the timer never ran while it was.
fn nested_preemption_program() -> Vec<u8> {
    const TIME_PERIODIC: i32 = 1;
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["CreateThread", "ExitProcess", "Sleep"]),
        ("WINMM.dll", &["timeSetEvent", "timeGetTime"]),
    ];
    program(imports, &[0; 0x20], |a, l| {
        // CreateThread's last three arguments, then its start address,
        // which the call pushes: the code after it, the thread's.
        let mut create = a.create_label();
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(create)?;
        let (mut round, mut spin, mut quiet) =
            (a.create_label(), a.create_label(), a.create_label());
        a.mov(esi, 10)?;
        a.set_label(&mut round)?;
        a.push(1)?;
        a.call(l.import(2))?;
        a.mov(dword_ptr(l.at(NEST_BUSY)), 1)?;
        a.mov(eax, dword_ptr(l.at(NEST_TICKS)))?;
        a.mov(dword_ptr(l.at(NEST_SEEN)), eax)?;
        a.call(l.import(4))?;
        a.mov(edi, eax)?;
        a.set_label(&mut spin)?;
        a.call(l.import(4))?;
        a.sub(eax, edi)?;
        a.cmp(eax, 8)?;
        a.jb(spin)?;
        a.mov(eax, dword_ptr(l.at(NEST_TICKS)))?;
        a.cmp(eax, dword_ptr(l.at(NEST_SEEN)))?;
        a.je(quiet)?;
        a.mov(dword_ptr(l.at(NEST_OVERLAP)), 1)?;
        a.set_label(&mut quiet)?;
        a.mov(dword_ptr(l.at(NEST_BUSY)), 0)?;
        a.dec(esi)?;
        a.jnz(round)?;
        a.mov(dword_ptr(l.at(NEST_DONE)), 1)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        // The timer's callback (id, msg, user, dw1, dw2), whose address
        // the call before it pushes: count.
        let mut main = a.create_label();
        a.set_label(&mut create)?;
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.call(main)?;
        a.inc(dword_ptr(l.at(NEST_TICKS)))?;
        a.ret_1(20)?;
        a.set_label(&mut main)?;
        a.pop(ebp)?;
        a.push(TIME_PERIODIC)?;
        a.push(0)?;
        a.push(ebp)?;
        a.push(1)?;
        a.push(5)?;
        a.call(l.import(3))?;
        a.call(l.import(4))?;
        a.mov(dword_ptr(l.at(NEST_START)), eax)?;
        let (mut wait, mut free, mut finish) =
            (a.create_label(), a.create_label(), a.create_label());
        a.set_label(&mut wait)?;
        a.cmp(dword_ptr(l.at(NEST_DONE)), 0)?;
        a.jne(finish)?;
        a.cmp(dword_ptr(l.at(NEST_BUSY)), 0)?;
        a.je(free)?;
        a.inc(dword_ptr(l.at(NEST_MAIN_BUSY)))?;
        a.set_label(&mut free)?;
        a.call(l.import(4))?;
        a.sub(eax, dword_ptr(l.at(NEST_START)))?;
        a.cmp(eax, 2000)?;
        a.jb(wait)?;
        a.set_label(&mut finish)?;
        let (mut finished, mut alone, mut overlapped) =
            (a.create_label(), a.create_label(), a.create_label());
        a.xor(ebx, ebx)?;
        a.cmp(dword_ptr(l.at(NEST_DONE)), 0)?;
        a.jne(finished)?;
        a.or(ebx, 1)?;
        a.set_label(&mut finished)?;
        a.cmp(dword_ptr(l.at(NEST_MAIN_BUSY)), 0)?;
        a.je(alone)?;
        a.or(ebx, 2)?;
        a.set_label(&mut alone)?;
        a.cmp(dword_ptr(l.at(NEST_OVERLAP)), 0)?;
        a.jne(overlapped)?;
        a.or(ebx, 4)?;
        a.set_label(&mut overlapped)?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

/// A thread that preempted another and is preempted in turn goes on
/// first when the thread that preempted it stops, as Windows puts each
/// preempted thread back at the head of its priority's queue. The main
/// thread, preempted first, used to go on instead, while the other was in
/// the middle of its work.
#[test]
fn a_thread_preempted_while_it_preempts_another_goes_on_first() {
    for core in CORES {
        let files = [("T.EXE", nested_preemption_program())];
        let mut cpu = machine("nested_preemption", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        let code = cpu.errorlevel;
        assert_eq!(code, 0, "{core:?}: exit code {code:#x}");
        assert!(printed(&cpu).is_empty(), "{:?}", printed(&cpu));
    }
}

const SET_EVENT: u32 = 0x00;
const SET_FLAG: u32 = 0x04;
const SET_START: u32 = 0x08;

/// A thread that gives up its turn with Sleep(0) until a flag is set, and
/// the main thread, five times over, waiting for an event that a one-shot
/// timer of 10 ms sets (TIME_CALLBACK_EVENT_SET). The exit code is the
/// longest of the five waits by timeGetTime, in milliseconds.
fn timer_event_wait_program() -> Vec<u8> {
    const TIME_CALLBACK_EVENT_SET: i32 = 0x10;
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &[
                "CreateThread",
                "ExitProcess",
                "Sleep",
                "CreateEventA",
                "WaitForSingleObject",
            ],
        ),
        ("WINMM.dll", &["timeSetEvent", "timeGetTime"]),
    ];
    program(imports, &[0; 0x10], |a, l| {
        // CreateThread's last three arguments, then its start address,
        // which the call pushes: the code after it, the thread's.
        let mut create = a.create_label();
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(create)?;
        let mut spin = a.create_label();
        a.set_label(&mut spin)?;
        a.push(0)?;
        a.call(l.import(2))?;
        a.cmp(dword_ptr(l.at(SET_FLAG)), 0)?;
        a.je(spin)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut create)?;
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(0))?;
        // An auto-reset event, not set.
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(3))?;
        a.mov(dword_ptr(l.at(SET_EVENT)), eax)?;
        a.xor(edi, edi)?;
        a.mov(esi, 5)?;
        let mut round = a.create_label();
        a.set_label(&mut round)?;
        a.call(l.import(6))?;
        a.mov(dword_ptr(l.at(SET_START)), eax)?;
        a.push(TIME_CALLBACK_EVENT_SET)?;
        a.push(0)?;
        a.push(dword_ptr(l.at(SET_EVENT)))?;
        a.push(1)?;
        a.push(10)?;
        a.call(l.import(5))?;
        a.push(-1)?;
        a.push(dword_ptr(l.at(SET_EVENT)))?;
        a.call(l.import(4))?;
        a.call(l.import(6))?;
        a.sub(eax, dword_ptr(l.at(SET_START)))?;
        let mut shorter = a.create_label();
        a.cmp(eax, edi)?;
        a.jbe(shorter)?;
        a.mov(edi, eax)?;
        a.set_label(&mut shorter)?;
        a.dec(esi)?;
        a.jnz(round)?;
        a.mov(dword_ptr(l.at(SET_FLAG)), 1)?;
        a.push(edi)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

/// A wait for an event a multimedia timer sets ends when the timer sets
/// it, as SetEvent ends it on Windows, while another thread of the
/// program gives up its turns with Sleep(0). The timer's thread used to
/// set the event and leave the wait for the next look at all the waits
/// (`thread::wake`), and Sleep(0), which doesn't look, found no other
/// thread ready: the wait ended at a later timer event, up to the BIOS
/// timer's next interrupt.
#[test]
fn a_wait_for_an_event_a_timer_sets_ends_when_it_is_set() {
    for core in CORES {
        let files = [("T.EXE", timer_event_wait_program())];
        let mut cpu = machine("timer_event_wait", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        let code = cpu.errorlevel;
        assert!((10..=11).contains(&code), "{core:?}: waited {code} ms");
        assert!(printed(&cpu).is_empty(), "{:?}", printed(&cpu));
    }
}

/// MIDI out device 0 opened, a note played on channel 1 for 100 ms and
/// stopped, a second one on channel 2 left for midiOutReset, and the
/// device closed. A bit in the exit code for each call that worked.
fn midi_program() -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["Sleep", "ExitProcess"]),
        (
            "WINMM.dll",
            &[
                "midiOutOpen",
                "midiOutShortMsg",
                "midiOutReset",
                "midiOutClose",
            ],
        ),
    ];
    program(imports, &[0; 0x10], |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(2), &[l.at(0) as i32, 0, 0, 0, 0])?;
        check_eax(a, 0, 0)?;
        a.mov(esi, dword_ptr(l.at(0)))?;
        // Note on: key 60 at velocity 127, and key 64 at 100.
        a.push(0x7F_3C_90)?;
        a.push(esi)?;
        a.call(l.import(3))?;
        check_eax(a, 0, 1)?;
        a.push(0x64_40_91)?;
        a.push(esi)?;
        a.call(l.import(3))?;
        check_eax(a, 0, 2)?;
        call(a, l.import(0), &[100])?;
        // Note off for the first: a note on at velocity 0, in running
        // status after a status byte of its own.
        a.push(0x00_3C_90)?;
        a.push(esi)?;
        a.call(l.import(3))?;
        check_eax(a, 0, 3)?;
        call(a, l.import(0), &[100])?;
        a.push(esi)?;
        a.call(l.import(4))?;
        check_eax(a, 0, 4)?;
        a.push(esi)?;
        a.call(l.import(5))?;
        check_eax(a, 0, 5)?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

#[test]
fn midi_out_messages_reach_the_mpu_401s_synthesizer() {
    for core in CORES {
        let mut cpu = machine("midi", core, &[("T.EXE", midi_program())], |_| {});
        // What the synthesizer holds on channels 1 and 2, as it changes.
        let mut seen = vec![(0, 0)];
        run_to_exit(&mut cpu, 20_000, |cpu| {
            let held = cpu.bus.mpu.held_notes();
            let now = (held[0][60], held[1][64]);
            if seen.last() != Some(&now) {
                seen.push(now);
            }
        });
        assert_eq!(cpu.errorlevel, 0x3F, "{core:?}: {:?}", printed(&cpu));
        assert_eq!(seen, [(0, 0), (127, 100), (0, 100), (0, 0)], "{core:?}");
    }
}

/// Set bit `bit` of EBX when the callback was called `count` times.
fn check_calls(a: &mut CodeAssembler, l: &Layout, count: i32, bit: u32) -> Result<(), IcedError> {
    a.mov(eax, dword_ptr(l.at(0)))?;
    check_eax(a, count, bit)
}

/// A WAVEFORMATEX: PCM, mono, 22050 Hz, 16 bits.
const PCM: [u32; 5] = [0x1_0001, 22050, 44100, 0x10_0002, 0];

/// What a program's function does before it counts its call.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Function {
    Counts,
    /// Longer than its thread's turn.
    Spins,
    Sleeps,
}

/// Calls that give the program's function CALLBACK_FUNCTION's messages,
/// with how often it was called counted right after each returns. A bit
/// in the exit code for each count that is right. With `critical` the
/// caller is time-critical, and bit 3 is midiOutOpen's in place of
/// midiStreamOpen's.
fn callbacks_program(function: Function, critical: bool) -> Vec<u8> {
    const HANDLE: u32 = 0x04;
    const DEVICE: u32 = 0x08;
    const FORMAT: u32 = 0x10;
    const HEADERS: u32 = 0x40;
    const MIDI_HEADERS: u32 = 0x100;
    const EVENTS: u32 = 0x200;
    const SYSEX: u32 = 0x210;
    const SAMPLES: u32 = 0x400;
    const FUNCTION: i32 = 0x3_0000;
    let mut data = vec![0u8; SAMPLES as usize + 44100];
    let words = |data: &mut [u8], at: u32, words: &[u32]| {
        for (i, w) in words.iter().enumerate() {
            put(data, at as usize + 4 * i, &w.to_le_bytes());
        }
    };
    words(&mut data, FORMAT, &PCM);
    // A note's event in 24 ticks.
    words(&mut data, EVENTS, &[24, 0, 0x40_3C90]);
    words(&mut data, SYSEX, &[0x097F_7EF0, 0xF701]);
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["Sleep", "ExitProcess"]),
        (
            "WINMM.dll",
            &[
                "waveOutOpen",
                "waveOutPrepareHeader",
                "waveOutWrite",
                "waveOutReset",
                "waveOutClose",
                "midiStreamOpen",
                "midiOutPrepareHeader",
                "midiStreamOut",
                "midiOutReset",
                "midiStreamStop",
                "midiStreamClose",
                "midiOutOpen",
                "midiOutLongMsg",
                "midiOutClose",
            ],
        ),
        ("KERNEL32.dll", &["GetTickCount", "SetThreadPriority"]),
    ];
    program(imports, &data, |a, l| {
        let handle = dword_ptr(l.at(HANDLE));
        if critical {
            // GetCurrentThread's handle, THREAD_PRIORITY_TIME_CRITICAL.
            call(a, l.import(17), &[-2, 15])?;
        }
        let mut start = a.create_label();
        a.xor(ebx, ebx)?;
        // The function's address: what the call after it pushes.
        a.call(start)?;
        match function {
            Function::Counts => {}
            Function::Spins => {
                a.push(edi)?;
                a.call(l.import(16))?;
                a.lea(edi, dword_ptr(eax + 40))?;
                let mut again = a.create_label();
                a.set_label(&mut again)?;
                a.call(l.import(16))?;
                a.cmp(eax, edi)?;
                a.jb(again)?;
                a.pop(edi)?;
            }
            Function::Sleeps => call(a, l.import(0), &[20])?,
        }
        a.lock().inc(dword_ptr(l.at(0)))?;
        a.ret_1(20)?;
        a.set_label(&mut start)?;
        a.pop(esi)?;
        a.push(FUNCTION)?;
        a.push(0)?;
        a.push(esi)?;
        call(
            a,
            l.import(2),
            &[l.at(HANDLE) as i32, -1, l.at(FORMAT) as i32],
        )?;
        check_calls(a, l, 1, 0)?;
        for i in 0..3 {
            let header = HEADERS + 32 * i;
            a.mov(dword_ptr(l.at(header)), l.at(SAMPLES) as i32)?;
            a.mov(dword_ptr(l.at(header + 4)), 44100)?;
            for import in [3, 4] {
                a.push(32)?;
                a.push(l.at(header) as i32)?;
                a.push(handle)?;
                a.call(l.import(import))?;
            }
        }
        a.push(handle)?;
        a.call(l.import(5))?;
        check_calls(a, l, 4, 1)?;
        a.push(handle)?;
        a.call(l.import(6))?;
        check_calls(a, l, 5, 2)?;
        a.push(FUNCTION)?;
        a.push(0)?;
        a.push(esi)?;
        call(
            a,
            l.import(7),
            &[l.at(HANDLE) as i32, l.at(DEVICE) as i32, 1],
        )?;
        if !critical {
            check_calls(a, l, 6, 3)?;
        }
        // Two buffers each time that the reset, the stop and the close
        // give back.
        for (end, count, bit) in [(10, 8, 4), (11, 10, 5), (12, 13, 6)] {
            for i in 0..2 {
                let header = MIDI_HEADERS + 64 * i;
                a.mov(dword_ptr(l.at(header)), l.at(EVENTS) as i32)?;
                a.mov(dword_ptr(l.at(header + 4)), 12)?;
                a.mov(dword_ptr(l.at(header + 8)), 12)?;
                for import in [8, 9] {
                    a.push(64)?;
                    a.push(l.at(header) as i32)?;
                    a.push(handle)?;
                    a.call(l.import(import))?;
                }
            }
            a.push(handle)?;
            a.call(l.import(end))?;
            check_calls(a, l, count, bit)?;
        }
        a.push(FUNCTION)?;
        a.push(0)?;
        a.push(esi)?;
        call(a, l.import(13), &[l.at(HANDLE) as i32, 0])?;
        if critical {
            check_calls(a, l, 14, 3)?;
        }
        a.mov(dword_ptr(l.at(MIDI_HEADERS)), l.at(SYSEX) as i32)?;
        a.mov(dword_ptr(l.at(MIDI_HEADERS + 4)), 6)?;
        for import in [8, 14] {
            a.push(64)?;
            a.push(l.at(MIDI_HEADERS) as i32)?;
            a.push(handle)?;
            a.call(l.import(import))?;
        }
        a.push(handle)?;
        a.call(l.import(15))?;
        check_calls(a, l, 16, 7)?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

/// WinMM's calls return after the program's function got their messages,
/// as on Windows 98 SE (fixtures/probe-winmm-callbacks). Disney's Math
/// Quest with Aladdin ended with "Too many sound buffers playing" when
/// WOM_DONE came after waveOutReset, and DX-Ball crashed when MOM_DONE
/// came after midiStreamClose. A slow function is waited for by the resets
/// and the closes (bits 1, 2, 4, 6 and 7), and with a time-critical caller
/// by waveOutOpen and midiOutOpen too (bits 0 and 3), but not by
/// midiStreamStop (bit 5).
#[test]
fn calls_return_after_the_function_got_their_messages() {
    let functions = [
        // The bits that count, and what they are.
        (Function::Counts, false, 0xFF, 0xFF),
        (Function::Spins, false, 0xD6, 0xD6),
        (Function::Sleeps, false, 0xD6, 0xD6),
        (Function::Spins, true, 0xFF, 0xDF),
        (Function::Sleeps, true, 0xFF, 0xDF),
    ];
    for core in CORES {
        for (function, critical, count, bits) in functions {
            let files = [("T.EXE", callbacks_program(function, critical))];
            let mut cpu = machine("callbacks", core, &files, |_| {});
            run_to_exit(&mut cpu, 20_000, |_| {});
            let log = printed(&cpu);
            let got = cpu.errorlevel & count;
            assert_eq!(got, bits, "{core:?} {function:?} {critical}: {log:?}");
        }
    }
}

/// A block written after waveOutPause and waveOutReset plays (bit 0), and
/// one written after waveOutReset and waveOutPause doesn't (bit 1), by
/// waveOutGetPosition 100 ms later.
fn reset_paused_program() -> Vec<u8> {
    const HANDLE: u32 = 0x00;
    const TIME: u32 = 0x04;
    const FORMAT: u32 = 0x10;
    const HEADER: u32 = 0x40;
    const SAMPLES: u32 = 0x100;
    let mut data = vec![0u8; SAMPLES as usize + 44100];
    for (i, w) in PCM.iter().enumerate() {
        put(&mut data, FORMAT as usize + 4 * i, &w.to_le_bytes());
    }
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["Sleep", "ExitProcess"]),
        (
            "WINMM.dll",
            &[
                "waveOutOpen",
                "waveOutPrepareHeader",
                "waveOutWrite",
                "waveOutPause",
                "waveOutReset",
                "waveOutGetPosition",
            ],
        ),
    ];
    program(imports, &data, |a, l| {
        let handle = dword_ptr(l.at(HANDLE));
        a.xor(ebx, ebx)?;
        let open = [l.at(HANDLE) as i32, -1, l.at(FORMAT) as i32, 0, 0, 0];
        call(a, l.import(2), &open)?;
        a.mov(dword_ptr(l.at(HEADER)), l.at(SAMPLES) as i32)?;
        a.mov(dword_ptr(l.at(HEADER + 4)), 44100)?;
        a.push(32)?;
        a.push(l.at(HEADER) as i32)?;
        a.push(handle)?;
        a.call(l.import(3))?;
        for (bit, calls) in [[5, 6], [6, 5]].into_iter().enumerate() {
            for import in calls {
                a.push(handle)?;
                a.call(l.import(import))?;
            }
            a.push(32)?;
            a.push(l.at(HEADER) as i32)?;
            a.push(handle)?;
            a.call(l.import(4))?;
            a.mov(esi, eax)?;
            call(a, l.import(0), &[100])?;
            // An MMTIME in bytes.
            a.mov(dword_ptr(l.at(TIME)), 4)?;
            a.push(12)?;
            a.push(l.at(TIME) as i32)?;
            a.push(handle)?;
            a.call(l.import(7))?;
            // Whether it is past the start. A failed write is neither.
            a.xor(eax, eax)?;
            a.cmp(dword_ptr(l.at(TIME + 4)), 0)?;
            a.setne(al)?;
            a.or(eax, esi)?;
            check_eax(a, 1 - bit as i32, bit as u32)?;
        }
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

/// waveOutReset ends a pause, as on Windows 98 SE
/// (fixtures/probe-waveout-reset). Betrayal in Antara pauses its device,
/// resets it and writes; its films stood still when the pause went on.
#[test]
fn a_wave_device_plays_after_a_reset_while_paused() {
    for core in CORES {
        let files = [("T.EXE", reset_paused_program())];
        let mut cpu = machine("resetpaused", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 0b11, "{core:?}: {:?}", printed(&cpu));
    }
}

/// waveOutReset with three blocks, whose function calls waveOutReset
/// itself at its first WOM_DONE. The exit code has bit 0 if the inner
/// reset returned after the calls for the other two, and bit 1 if the
/// outer one returned after the function did.
fn reset_in_function_program() -> Vec<u8> {
    const HANDLE: u32 = 0x04;
    const DONE: u32 = 0x08;
    const LEFT: u32 = 0x0C;
    const FORMAT: u32 = 0x10;
    const HEADERS: u32 = 0x40;
    const SAMPLES: u32 = 0x100;
    let mut data = vec![0u8; SAMPLES as usize + 44100];
    for (i, w) in PCM.iter().enumerate() {
        put(&mut data, FORMAT as usize + 4 * i, &w.to_le_bytes());
    }
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["Sleep", "ExitProcess"]),
        (
            "WINMM.dll",
            &[
                "waveOutOpen",
                "waveOutPrepareHeader",
                "waveOutWrite",
                "waveOutReset",
            ],
        ),
    ];
    program(imports, &data, |a, l| {
        let mut start = a.create_label();
        let mut end = a.create_label();
        a.xor(ebx, ebx)?;
        a.call(start)?;
        // WOM_DONE.
        a.cmp(dword_ptr(esp + 8), 0x3BD)?;
        a.jne(end)?;
        a.inc(dword_ptr(l.at(DONE)))?;
        a.cmp(dword_ptr(l.at(DONE)), 1)?;
        a.jne(end)?;
        a.push(dword_ptr(l.at(HANDLE)))?;
        a.call(l.import(5))?;
        a.mov(eax, dword_ptr(l.at(DONE)))?;
        a.mov(dword_ptr(l.at(LEFT)), eax)?;
        a.set_label(&mut end)?;
        a.ret_1(20)?;
        a.set_label(&mut start)?;
        a.pop(esi)?;
        a.push(0x3_0000)?;
        a.push(0)?;
        a.push(esi)?;
        let format = l.at(FORMAT) as i32;
        call(a, l.import(2), &[l.at(HANDLE) as i32, -1, format])?;
        for i in 0..3 {
            let header = HEADERS + 32 * i;
            a.mov(dword_ptr(l.at(header)), l.at(SAMPLES) as i32)?;
            a.mov(dword_ptr(l.at(header + 4)), 44100)?;
            for import in [3, 4] {
                a.push(32)?;
                a.push(l.at(header) as i32)?;
                a.push(dword_ptr(l.at(HANDLE)))?;
                a.call(l.import(import))?;
            }
        }
        a.push(dword_ptr(l.at(HANDLE)))?;
        a.call(l.import(5))?;
        a.mov(eax, dword_ptr(l.at(LEFT)))?;
        check_eax(a, 3, 0)?;
        a.mov(eax, dword_ptr(l.at(DONE)))?;
        check_eax(a, 3, 1)?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

/// A reset in the function makes the calls for the other blocks before it
/// returns, as on Windows 98 SE (fixtures/probe-winmm-callbacks).
#[test]
fn a_reset_in_the_function_makes_the_calls_that_are_left() {
    for core in CORES {
        let files = [("T.EXE", reset_in_function_program())];
        let mut cpu = machine("reset_in_function", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 3, "{core:?}: {:?}", printed(&cpu));
    }
}

/// waveOutReset while a timer's function waits for an event that the
/// caller sets after the reset. The exit code has bit 0 if the function
/// was still waiting then, bit 1 if the reset gave no error, and bit 2 if
/// the timer's function went on after the event.
fn reset_in_timer_program() -> Vec<u8> {
    const HANDLE: u32 = 0x04;
    const EVENT: u32 = 0x08;
    const IN_TIMER: u32 = 0x0C;
    const FORMAT: u32 = 0x10;
    const HEADER: u32 = 0x40;
    const SAMPLES: u32 = 0x100;
    let mut data = vec![0u8; SAMPLES as usize + 44100];
    for (i, w) in PCM.iter().enumerate() {
        put(&mut data, FORMAT as usize + 4 * i, &w.to_le_bytes());
    }
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &[
                "Sleep",
                "ExitProcess",
                "CreateEventA",
                "SetEvent",
                "WaitForSingleObject",
            ],
        ),
        (
            "WINMM.dll",
            &[
                "waveOutOpen",
                "waveOutPrepareHeader",
                "waveOutWrite",
                "waveOutReset",
                "timeSetEvent",
            ],
        ),
    ];
    program(imports, &data, |a, l| {
        let mut start = a.create_label();
        let mut timer = a.create_label();
        a.xor(ebx, ebx)?;
        a.call(start)?;
        a.ret_1(20)?;
        a.set_label(&mut start)?;
        a.pop(esi)?;
        a.call(timer)?;
        a.inc(dword_ptr(l.at(IN_TIMER)))?;
        a.push(-1)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(l.import(4))?;
        a.inc(dword_ptr(l.at(IN_TIMER)))?;
        a.ret_1(20)?;
        a.set_label(&mut timer)?;
        a.pop(edi)?;
        call(a, l.import(2), &[0, 0, 0, 0])?;
        a.mov(dword_ptr(l.at(EVENT)), eax)?;
        a.push(0x3_0000)?;
        a.push(0)?;
        a.push(esi)?;
        let format = l.at(FORMAT) as i32;
        call(a, l.import(5), &[l.at(HANDLE) as i32, -1, format])?;
        a.mov(dword_ptr(l.at(HEADER)), l.at(SAMPLES) as i32)?;
        a.mov(dword_ptr(l.at(HEADER + 4)), 44100)?;
        for import in [6, 7] {
            a.push(32)?;
            a.push(l.at(HEADER) as i32)?;
            a.push(dword_ptr(l.at(HANDLE)))?;
            a.call(l.import(import))?;
        }
        a.push(0)?;
        a.push(0)?;
        a.push(edi)?;
        call(a, l.import(9), &[5, 1])?;
        call(a, l.import(0), &[50])?;
        a.push(dword_ptr(l.at(HANDLE)))?;
        a.call(l.import(8))?;
        check_eax(a, 0, 1)?;
        a.mov(eax, dword_ptr(l.at(IN_TIMER)))?;
        check_eax(a, 1, 0)?;
        a.push(dword_ptr(l.at(EVENT)))?;
        a.call(l.import(3))?;
        call(a, l.import(0), &[50])?;
        a.mov(eax, dword_ptr(l.at(IN_TIMER)))?;
        check_eax(a, 2, 2)?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

/// A reset doesn't wait for a timer's function that waits: on Windows 98
/// SE that one runs on another thread than the device's
/// (fixtures/probe-winmm-callbacks), so the two can't wait for each
/// other.
#[test]
fn a_reset_does_not_wait_for_a_timers_function() {
    for core in CORES {
        let files = [("T.EXE", reset_in_timer_program())];
        let mut cpu = machine("reset_in_timer", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 7, "{core:?}: {:?}", printed(&cpu));
    }
}

/// waveOutReset and waveOutClose return when the thread of the functions
/// has ended, as it has while the DLLs' entry points run at the process's
/// end. Here the function ends it, at WOM_OPEN or at the WOM_DONE that
/// waveOutReset waits for. The exit code is 2 after both calls.
#[test]
fn a_reset_does_not_wait_for_a_thread_that_ended() {
    const WOM_OPEN: i32 = 0x3BB;
    const WOM_DONE: i32 = 0x3BD;
    for core in CORES {
        for message in [WOM_OPEN, WOM_DONE] {
            let files = [("T.EXE", ends_its_thread_program(message))];
            let mut cpu = machine("reset_thread_ended", core, &files, |_| {});
            run_to_exit(&mut cpu, 20_000, |_| {});
            let log = printed(&cpu);
            assert_eq!(cpu.errorlevel, 2, "{core:?} {message:#x}: {log:?}");
        }
    }
}

/// The program of the test above, whose function ends its thread at
/// `message`.
fn ends_its_thread_program(message: i32) -> Vec<u8> {
    const HANDLE: u32 = 0x04;
    const FORMAT: u32 = 0x10;
    const HEADER: u32 = 0x40;
    const SAMPLES: u32 = 0x100;
    let mut data = vec![0u8; SAMPLES as usize + 44100];
    for (i, w) in PCM.iter().enumerate() {
        put(&mut data, FORMAT as usize + 4 * i, &w.to_le_bytes());
    }
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["Sleep", "ExitProcess", "ExitThread"]),
        (
            "WINMM.dll",
            &[
                "waveOutOpen",
                "waveOutReset",
                "waveOutClose",
                "waveOutPrepareHeader",
                "waveOutWrite",
            ],
        ),
    ];
    program(imports, &data, |a, l| {
        let mut start = a.create_label();
        a.xor(ebx, ebx)?;
        a.call(start)?;
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), message)?;
        a.jne(other)?;
        a.push(0)?;
        a.call(l.import(2))?;
        a.set_label(&mut other)?;
        a.ret_1(20)?;
        a.set_label(&mut start)?;
        a.pop(esi)?;
        a.push(0x3_0000)?;
        a.push(0)?;
        a.push(esi)?;
        let format = l.at(FORMAT) as i32;
        call(a, l.import(3), &[l.at(HANDLE) as i32, -1, format])?;
        a.mov(dword_ptr(l.at(HEADER)), l.at(SAMPLES) as i32)?;
        a.mov(dword_ptr(l.at(HEADER + 4)), 44100)?;
        for import in [6, 7] {
            a.push(32)?;
            a.push(l.at(HEADER) as i32)?;
            a.push(dword_ptr(l.at(HANDLE)))?;
            a.call(l.import(import))?;
        }
        call(a, l.import(0), &[50])?;
        for import in [4, 5] {
            a.push(dword_ptr(l.at(HANDLE)))?;
            a.call(l.import(import))?;
            a.inc(ebx)?;
        }
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

const CD_COMMANDS: [&str; 8] = [
    "open cdaudio alias cd",
    "set cd time format tmsf",
    "play cd from 2",
    "status cd mode",
    "status cd position",
    "stop cd",
    "status cd mode",
    "close cd",
];

/// The MCI strings `commands` sent in turn, with 200 ms before a status
/// of the position. What each status returns is printed on a line of its
/// own; the exit code has a bit for each string that worked.
fn cd_program(commands: &[&str]) -> Vec<u8> {
    const RET: u32 = 0x300;
    const CRLF: u32 = 0x340;
    const WRITTEN: u32 = 0x348;
    let mut data = vec![0u8; 0x350];
    assert!(
        commands.len() <= 12,
        "the strings would reach the return buffer"
    );
    for (i, command) in commands.iter().enumerate() {
        put(&mut data, i * 0x40, command.as_bytes());
    }
    put(&mut data, CRLF as usize, b"\r\n");
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &[
                "Sleep",
                "ExitProcess",
                "GetStdHandle",
                "WriteFile",
                "lstrlenA",
            ],
        ),
        ("WINMM.dll", &["mciSendStringA"]),
    ];
    program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(2), &[STD_OUTPUT_HANDLE])?;
        a.mov(edi, eax)?;
        for (i, command) in commands.iter().enumerate() {
            if command.starts_with("status cd position") {
                call(a, l.import(0), &[200])?;
            }
            let args = [l.at(i as u32 * 0x40) as i32, l.at(RET) as i32, 64, 0];
            call(a, l.import(5), &args)?;
            check_eax(a, 0, i as u32)?;
            if command.starts_with("status") {
                call(a, l.import(4), &[l.at(RET) as i32])?;
                a.push(0)?;
                a.push(l.at(WRITTEN) as i32)?;
                a.push(eax)?;
                a.push(l.at(RET) as i32)?;
                a.push(edi)?;
                a.call(l.import(3))?;
                a.push(0)?;
                a.push(l.at(WRITTEN) as i32)?;
                a.push(2)?;
                a.push(l.at(CRLF) as i32)?;
                a.push(edi)?;
                a.call(l.import(3))?;
            }
        }
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

#[test]
fn mci_plays_an_audio_track_of_a_cd_image() {
    for core in CORES {
        let dir = cdimage::scratch("winmm_cd");
        let iso = cdimage::iso("TESTDISC", &[cdimage::file("A.TXT", b"a")]);
        // Five seconds of audio in track 2.
        let cue = cdimage::mixed_disc(&dir, &iso, 375);
        let mut cpu = machine("cd", core, &[("T.EXE", cd_program(&CD_COMMANDS))], |cpu| {
            let options = MountOptions::default();
            cpu.bus.mount_drive(3, &cue, options, false).unwrap();
        });
        let mut played = false;
        run_to_exit(&mut cpu, 20_000, |cpu| {
            let player = &cpu.bus.cdaudio;
            played |= player.state() == PlayState::Playing && player.track() == Some(2);
        });
        let text = printed(&cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {text:?}");
        assert!(played, "{core:?}: the drive didn't play track 2");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{core:?}: {text:?}");
        assert_eq!(lines[0], "playing");
        // 200 ms is 15 of the 75 frames a second.
        assert_eq!(lines[1], "02:00:00:15");
        assert_eq!(lines[2], "stopped");
        assert_eq!(cpu.bus.cdaudio.state(), PlayState::Stopped, "{core:?}");
    }
}

/// mciExecute shows a command's error in a message box named after the
/// command's device, and returns FALSE once it is closed; a command that
/// works shows none (fixtures/probe-mciexecute). A timer's callback notes
/// the box's caption and text, and ends it.
#[test]
fn mci_execute_shows_the_error_in_a_box() {
    const BAD: u32 = 0x00;
    const GOOD: u32 = 0x20;
    const CAPTION: u32 = 0x40;
    const TEXT: u32 = 0x80;
    let mut data = vec![0u8; 0x100];
    put(&mut data, BAD as usize, b"play \"no music\" from 5");
    put(&mut data, GOOD as usize, b"close all");
    let imports: &[(&str, &[&str])] = &[
        (
            "USER32.dll",
            &[
                "SetTimer",
                "KillTimer",
                "GetActiveWindow",
                "GetWindowTextA",
                "GetDlgItemTextA",
                "EndDialog",
            ],
        ),
        ("WINMM.dll", &["mciExecute"]),
        (
            "KERNEL32.dll",
            &["GetStdHandle", "WriteFile", "ExitProcess"],
        ),
    ];
    let image = program(imports, &data, |a, l| {
        let mut boxed = a.create_label();
        a.call(boxed)?;
        // The timer's callback, whose address the call pushes.
        a.push(ebx)?;
        a.push(dword_ptr(esp + 16))?;
        a.push(0)?;
        a.call(l.import(1))?;
        a.call(l.import(2))?;
        a.mov(ebx, eax)?;
        a.push(0x40)?;
        a.push(l.at(CAPTION) as i32)?;
        a.push(ebx)?;
        a.call(l.import(3))?;
        a.push(0x80)?;
        a.push(l.at(TEXT) as i32)?;
        a.push(0xFFFF)?;
        a.push(ebx)?;
        a.call(l.import(4))?;
        a.push(1)?;
        a.push(ebx)?;
        a.call(l.import(5))?;
        a.pop(ebx)?;
        a.ret_1(16)?;
        a.set_label(&mut boxed)?;
        a.pop(eax)?;
        a.push(eax)?;
        a.push(100)?;
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(0))?;
        call(a, l.import(6), &[l.at(BAD) as i32])?;
        a.mov(esi, eax)?;
        call(a, l.import(6), &[l.at(GOOD) as i32])?;
        // 1 for the good command, and 2 if the bad one gave anything.
        a.lea(esi, dword_ptr(eax + esi * 2))?;
        call(a, l.import(7), &[STD_OUTPUT_HANDLE])?;
        a.push(0)?;
        a.push(l.at(0xFC) as i32)?;
        a.push(0xC0)?;
        a.push(l.at(CAPTION) as i32)?;
        a.push(eax)?;
        a.call(l.import(8))?;
        a.push(esi)?;
        a.call(l.import(9))?;
        a.int3()
    });
    let mut cpu = machine("mci_execute", CORES[0], &[("T.EXE", image)], |_| {});
    run_to_exit(&mut cpu, 5_000, |_| {});
    let text = printed(&cpu);
    assert_eq!(cpu.errorlevel, 1, "{text:?}");
    assert!(text.starts_with("no music"), "{text:?}");
    let error = "MMSYSTEM263 This is not a registered MCI device.";
    assert!(text.contains(error), "{text:?}");
}

/// mciExecute returns TRUE for a play it waited for, as for any command
/// that works: it gave the 0 that mciSendStringA returns after the wait.
#[test]
fn mci_execute_returns_true_after_a_play_it_waits_for() {
    // A tenth of a second of silence, in IN.WAV's format.
    let mut wave = riff_in();
    wave.truncate(40);
    wave.extend(1102u32.to_le_bytes());
    wave.resize(44 + 1102, 0x80);
    put(&mut wave, 4, &(36 + 1102u32).to_le_bytes());
    let mut data = vec![0u8; 0x20];
    put(&mut data, 0, b"play s.wav wait");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("WINMM.dll", &["mciExecute"]),
    ];
    let image = program(imports, &data, |a, l| {
        call(a, l.import(1), &[l.at(0) as i32])?;
        a.push(eax)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let files = [("T.EXE", image), ("S.WAV", wave)];
    let mut cpu = machine("mci_execute_wait", CORES[0], &files, |_| {});
    run_to_exit(&mut cpu, 5_000, |_| {});
    assert_eq!(cpu.errorlevel, 1);
}

/// mciExecute's box comes up in a program that doesn't import USER32, as
/// Windows' WINMM imports it: the call of MessageBoxA faulted. Another
/// thread ends the program with 5 while the box is open; it would end
/// with 6 if mciExecute returned.
#[test]
fn mci_execute_shows_its_box_without_user32() {
    let mut data = vec![0u8; 0x20];
    put(&mut data, 0, b"frobnicate cdaudio");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["CreateThread", "Sleep", "ExitProcess"]),
        ("WINMM.dll", &["mciExecute"]),
    ];
    let image = program(imports, &data, |a, l| {
        // CreateThread's last three arguments, then its start address,
        // which the call pushes: the code after it, the thread's.
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        let mut start = a.create_label();
        a.call(start)?;
        call(a, l.import(1), &[200])?;
        call(a, l.import(2), &[5])?;
        a.int3()?;
        a.set_label(&mut start)?;
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(0))?;
        call(a, l.import(3), &[l.at(0) as i32])?;
        call(a, l.import(2), &[6])?;
        a.int3()
    });
    let files = [("T.EXE", image)];
    let mut cpu = machine("mci_execute_no_user32", CORES[0], &files, |_| {});
    run_to_exit(&mut cpu, 5_000, |_| {});
    assert_eq!(cpu.errorlevel, 5);
}

/// A play from the data track plays from the next audio track, one with
/// no audio before its end plays nothing and leaves the position at its
/// end, and a play or a seek from before 00:02:00 is out of range, as
/// Windows 98 SE's MCICDA does with Test Drive: Off-Road 3's disc
/// (#3564's probe). The game picks its menu song from every track, the
/// data track included.
#[test]
fn mci_plays_skip_the_data_track() {
    const COMMANDS: [&str; 12] = [
        "open cdaudio alias cd",
        "set cd time format msf",
        "play cd from 00:00:00 to 00:02:01",
        "seek cd to 00:00:00",
        "set cd time format tmsf",
        "play cd from 1 to 2",
        "status cd mode",
        "status cd position",
        "play cd from 1",
        "status cd mode",
        "status cd position",
        "close cd",
    ];
    for core in CORES {
        let dir = cdimage::scratch("winmm_cd_data");
        let iso = cdimage::iso("TESTDISC", &[cdimage::file("A.TXT", b"a")]);
        let cue = cdimage::mixed_disc(&dir, &iso, 375);
        let program = cd_program(&COMMANDS);
        let mut cpu = machine("cd_data", core, &[("T.EXE", program)], |cpu| {
            let options = MountOptions::default();
            cpu.bus.mount_drive(3, &cue, options, false).unwrap();
        });
        let mut data_played = false;
        run_to_exit(&mut cpu, 20_000, |cpu| {
            let player = &cpu.bus.cdaudio;
            data_played |= player.state() == PlayState::Playing && player.track() == Some(1);
        });
        let text = printed(&cpu);
        // The exit code's low byte: the two calls from 00:00:00 failed.
        assert_eq!(cpu.errorlevel, 0xF3, "{core:?}: {text:?}");
        assert!(!data_played, "{core:?}: the drive played the data track");
        let lines: Vec<&str> = text.lines().collect();
        // 200 ms is 15 of the 75 frames a second.
        let want = ["stopped", "02:00:00:00", "playing", "02:00:00:15"];
        assert_eq!(lines, want, "{core:?}");
    }
}

/// A track's length runs to the next track's start, the pregap between
/// them included, and the last track's and the disc's stop a frame short
/// of the lead-out, as Windows 98 SE gives them from the table of
/// contents. Drakan's CD check compares them with the disc's. A seek to
/// the end goes to the last frame of that length, two before the
/// lead-out, as Windows 98 SE reports the position after it.
#[test]
fn mci_track_lengths_are_windows_98s() {
    const COMMANDS: [&str; 8] = [
        "open cdaudio alias cd",
        "set cd time format msf",
        "status cd length track 1",
        "status cd length track 2",
        "status cd length",
        "seek cd to end",
        "status cd position",
        "close cd",
    ];
    for core in CORES {
        let dir = cdimage::scratch("winmm_cd_length");
        let iso = cdimage::iso("TESTDISC", &[cdimage::file("A.TXT", b"a")]);
        let data = (iso.len() / 2048) as u32;
        // Five seconds of audio in track 2, after a 2-second pregap.
        let cue = cdimage::mixed_disc(&dir, &iso, 375);
        let mut cpu = machine(
            "cd_length",
            core,
            &[("T.EXE", cd_program(&COMMANDS))],
            |cpu| {
                let options = MountOptions::default();
                cpu.bus.mount_drive(3, &cue, options, false).unwrap();
            },
        );
        run_to_exit(&mut cpu, 20_000, |_| {});
        let text = printed(&cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {text:?}");
        let msf = |s: u32| format!("{:02}:{:02}:{:02}", s / 4500, s / 75 % 60, s % 75);
        let lines: Vec<&str> = text.lines().collect();
        // The lead-out is at data + 150 + 375; positions count 150 more.
        let want = [
            msf(data + 150),
            msf(374),
            msf(data + 150 + 374),
            msf(data + 150 + 373 + 150),
        ];
        assert_eq!(
            lines,
            want.iter().map(String::as_str).collect::<Vec<_>>(),
            "{core:?}"
        );
    }
}

/// A data track after an audio track is left out, with the tracks after
/// it, as Windows 98 SE leaves out a CD-Extra disc's second session: the
/// disc has the tracks before it, and ends at its start. A play from the
/// left-out track, named in TMSF, is out of range, where a listed data
/// track with no audio after it would play nothing and return 0.
#[test]
fn mci_leaves_out_a_data_track_after_audio() {
    const COMMANDS: [&str; 7] = [
        "open cdaudio alias cd",
        "set cd time format msf",
        "status cd number of tracks",
        "status cd length",
        "set cd time format tmsf",
        "play cd from 3",
        "close cd",
    ];
    for core in CORES {
        let dir = cdimage::scratch("winmm_cd_extra");
        let iso = cdimage::iso("TESTDISC", &[cdimage::file("A.TXT", b"a")]);
        let data = (iso.len() / 2048) as u32;
        // Five seconds of audio in track 2, then a data track after a
        // 2-second pregap.
        let cue = cdimage::mixed_disc(&dir, &iso, 375);
        fs::write(dir.join("TRACK3.BIN"), cdimage::mode1_2352(&iso)).unwrap();
        let mut sheet = fs::read_to_string(&cue).unwrap();
        sheet.push_str(
            "FILE \"TRACK3.BIN\" BINARY\r\n  TRACK 03 MODE1/2352\r\n    PREGAP 00:02:00\r\n    INDEX 01 00:00:00\r\n",
        );
        fs::write(&cue, sheet).unwrap();
        let mut cpu = machine("cd_extra", core, &[("T.EXE", cd_program(&COMMANDS))], |cpu| {
            let options = MountOptions::default();
            cpu.bus.mount_drive(3, &cue, options, false).unwrap();
        });
        run_to_exit(&mut cpu, 20_000, |_| {});
        let text = printed(&cpu);
        // Every string but the play works.
        assert_eq!(cpu.errorlevel, 0x5F, "{core:?}: {text:?}");
        let msf = |s: u32| format!("{:02}:{:02}:{:02}", s / 4500, s / 75 % 60, s % 75);
        let lines: Vec<&str> = text.lines().collect();
        // Track 3 starts at data + 150 + 375 + 150; the disc runs to a
        // frame before it.
        let length = msf(data + 150 + 375 + 150 - 1);
        assert_eq!(lines, ["2", length.as_str()], "{core:?}");
    }
}

/// A play or a seek whose flags name no parameter runs without the
/// parameter block, as on Windows 98 SE: Drakan seeks to the end of its
/// disc so. One that names one still needs the block.
#[test]
fn mci_seeks_and_plays_a_cd_without_parameters() {
    const MCI_PLAY: i32 = 0x806;
    const MCI_SEEK: i32 = 0x807;
    const MCI_STOP: i32 = 0x808;
    const MCI_TO: i32 = 0x8;
    const MCI_SEEK_TO_START: i32 = 0x100;
    const MCI_SEEK_TO_END: i32 = 0x200;
    const MCIERR_NULL_PARAMETER_BLOCK: i32 = 297;
    let mut data = vec![0u8; 0x40];
    put(&mut data, 0x00, b"open cdaudio alias cd");
    put(&mut data, 0x20, b"cd");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "WINMM.dll",
            &["mciSendStringA", "mciGetDeviceIDA", "mciSendCommandA"],
        ),
    ];
    let exe = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(0) as i32, 0, 0, 0])?;
        check_eax(a, 0, 0)?;
        call(a, l.import(2), &[l.at(0x20) as i32])?;
        a.mov(esi, eax)?;
        let commands = [
            (MCI_SEEK, MCI_SEEK_TO_END, 0),
            (MCI_SEEK, MCI_SEEK_TO_START, 0),
            (MCI_PLAY, 0, 0),
            (MCI_STOP, 0, 0),
            (MCI_SEEK, MCI_TO, MCIERR_NULL_PARAMETER_BLOCK),
        ];
        for (bit, (msg, flags, result)) in commands.into_iter().enumerate() {
            for arg in [0, flags, msg] {
                a.push(arg)?;
            }
            a.push(esi)?;
            a.call(l.import(3))?;
            check_eax(a, result, bit as u32 + 1)?;
        }
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    for core in CORES {
        let dir = cdimage::scratch("winmm_cd_null");
        let iso = cdimage::iso("TESTDISC", &[cdimage::file("A.TXT", b"a")]);
        let cue = cdimage::mixed_disc(&dir, &iso, 375);
        let mut cpu = machine("cd_null", core, &[("T.EXE", exe.clone())], |cpu| {
            let options = MountOptions::default();
            cpu.bus.mount_drive(3, &cue, options, false).unwrap();
        });
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 0x3F, "{core:?}: {:?}", printed(&cpu));
    }
}

/// What MCIAVI's "info" answers, as Windows 98 SE's did in
/// fixtures/probe-mciavi-info-version, with the error each command
/// gives and the text it returns (None: not checked). The Magic School
/// Bus Explores Inside the Earth stops with "Use Video for Windows 1.1
/// or greater" unless "info avivideo version" answers. With a file
/// open, "window text" gives the window's caption (Microsoft's MCI
/// reference), and MPEGVideo keeps the other devices' keywords.
#[test]
fn avivideo_info_answers_as_windows_98s() {
    const COMMANDS: [(&str, i32, Option<&str>); 18] = [
        ("info avivideo version", 0, Some("4.03.1998")),
        ("info avivideo product", 0, Some("Video for Windows")),
        ("open avivideo alias v", 0, None),
        ("info v version", 0, Some("4.03.1998")),
        ("info v file", 274, Some("")),
        ("info v window text", 274, Some("")),
        ("info v usage", 274, Some("")),
        ("info v upc", 290, Some("")),
        ("info v identity", 290, Some("")),
        ("close v", 0, Some("")),
        ("info waveaudio version", 259, Some("")),
        ("info waveaudio upc version", 259, Some("")),
        ("open C:\\CLIP.AVI alias c", 0, None),
        ("info c file", 0, Some("C:\\CLIP.AVI")),
        ("info c window text", 0, Some("CLIP.AVI")),
        ("close c", 0, Some("")),
        ("info mpegvideo version", 259, Some("")),
        ("info mpegvideo window text", 259, Some("")),
    ];
    const RET: u32 = 0x480;
    const CRLF: u32 = 0x4C0;
    const BANG: u32 = 0x4C4;
    const WRITTEN: u32 = 0x4C8;
    let mut data = vec![0u8; 0x4D0];
    for (i, (command, _, _)) in COMMANDS.iter().enumerate() {
        put(&mut data, i * 0x40, command.as_bytes());
    }
    put(&mut data, CRLF as usize, b"\r\n");
    put(&mut data, BANG as usize, b"!");
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &["ExitProcess", "GetStdHandle", "WriteFile", "lstrlenA"],
        ),
        ("WINMM.dll", &["mciSendStringA"]),
        // MCIAVI opens with USER32's and GDI32's help.
        ("USER32.dll", &["GetDesktopWindow"]),
        ("GDI32.dll", &["GetPixel"]),
    ];
    let exe = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[STD_OUTPUT_HANDLE])?;
        a.mov(edi, eax)?;
        for (i, &(_, error, _)) in COMMANDS.iter().enumerate() {
            let args = [l.at(i as u32 * 0x40) as i32, l.at(RET) as i32, 64, 0];
            call(a, l.import(4), &args)?;
            // A wrong error counts, and its line starts with '!'.
            let mut right = a.create_label();
            a.cmp(eax, error)?;
            a.je(right)?;
            a.inc(ebx)?;
            a.push(0)?;
            a.push(l.at(WRITTEN) as i32)?;
            a.push(1)?;
            a.push(l.at(BANG) as i32)?;
            a.push(edi)?;
            a.call(l.import(2))?;
            a.set_label(&mut right)?;
            call(a, l.import(3), &[l.at(RET) as i32])?;
            for (text, len) in [(l.at(RET) as i32, None), (l.at(CRLF) as i32, Some(2))] {
                a.push(0)?;
                a.push(l.at(WRITTEN) as i32)?;
                match len {
                    Some(n) => a.push(n)?,
                    None => a.push(eax)?,
                }
                a.push(text)?;
                a.push(edi)?;
                a.call(l.import(2))?;
            }
        }
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let files = [("T.EXE", exe), ("CLIP.AVI", avi_clip())];
    let mut cpu = machine("avinfo", CoreMode::Normal, &files, |_| {});
    run_to_exit(&mut cpu, 20_000, |_| {});
    let text = printed(&cpu);
    assert_eq!(cpu.errorlevel, 0, "{text:?}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), COMMANDS.len(), "{text:?}");
    for (line, (command, _, answer)) in lines.iter().zip(COMMANDS) {
        if let Some(answer) = answer {
            assert_eq!(*line, answer, "{command}: {text:?}");
        }
    }
}

/// Where "put ... window at" moves AVIVideo's window, as Windows 98 SE's
/// MCIAVI did in fixtures/probe-mciavi-put-window: a width or height of 0
/// keeps the window's own, "where ... window" gives the window's place
/// on the screen, also for a child, and the put shows the window. Close
/// Combat puts its films' window "at 237 158 0 0" and showed nothing.
#[test]
fn avivideo_put_window_keeps_a_size_of_0() {
    put_commands(
        "aviput",
        "child",
        &[
            ("where c window", 0, "10 20 32 32"),
            ("put c window at 237 158 0 0", 0, ""),
            ("where c window", 0, "247 178 32 32"),
            ("put c window at 20 30 0 50", 0, ""),
            ("where c window", 0, "30 50 32 50"),
            ("put c window at 40 50 60 0", 0, ""),
            ("where c window", 0, "50 70 60 50"),
        ],
    );
}

/// "put ... window client" gives AVIVideo's client area the place and
/// size, and without a rectangle the picture's size where the window is;
/// "put ... client" alone does nothing. Mayday: Conflict Earth puts its
/// intro's films with "client". The window is a child with a caption,
/// whose frame is 3 pixels wide and 22 high at the top, as in the second
/// group of fixtures/probe-mciavi-put-window's
/// results-client-win98se-86box.txt.
#[test]
fn avivideo_put_window_client_places_the_client_area() {
    put_commands(
        "aviputclient",
        "1086324736",
        &[
            ("put c window client at 100 50 64 48", 0, ""),
            ("where c window", 0, "107 48 70 73"),
            ("put c window at 20 30 64 48", 0, ""),
            ("where c window", 0, "30 50 64 48"),
            ("put c window client at 30 40 0 0", 0, ""),
            ("where c window", 0, "37 38 64 48"),
            ("put c client window at 50 60 70 40", 0, ""),
            ("where c window", 0, "57 58 76 65"),
            ("put c window client", 0, ""),
            ("where c window", 0, "57 58 38 57"),
            ("put c client at 60 70 72 44", 273, ""),
            ("where c window", 0, "57 58 38 57"),
        ],
    );
}

/// Opens an AVI file of 32 by 32 as `c`, in a window of `style`, and
/// sends MCI the `commands`, which have to give the errors and answers
/// beside them. The window's parent is a popup at (10, 20) with no
/// frame, so its client area starts there. The exit code is the number
/// of wrong errors, and 100 more if the window isn't visible at the end.
fn put_commands(test: &str, style: &str, commands: &[(&str, i32, &str)]) {
    const OPEN_FORMAT: u32 = 0x400;
    const STATIC: u32 = 0x440;
    const RET: u32 = 0x480;
    const CRLF: u32 = 0x4C0;
    const BANG: u32 = 0x4C4;
    const WRITTEN: u32 = 0x4C8;
    const WS_POPUP_VISIBLE: i32 = 0x9000_0000_u32 as i32;
    const GW_CHILD: i32 = 5;
    // Each command has 0x40 bytes, the open command the first.
    assert!(commands.len() < 16 && commands.iter().all(|c| c.0.len() < 0x40));
    let mut data = vec![0u8; 0x4D0];
    for (i, (command, _, _)) in commands.iter().enumerate() {
        put(&mut data, (i + 1) * 0x40, command.as_bytes());
    }
    let open = format!("open C:\\CLIP.AVI alias c parent %lu style {style}\0");
    put(&mut data, OPEN_FORMAT as usize, open.as_bytes());
    put(&mut data, STATIC as usize, b"Static\0");
    put(&mut data, CRLF as usize, b"\r\n");
    put(&mut data, BANG as usize, b"!");
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &["ExitProcess", "GetStdHandle", "WriteFile", "lstrlenA"],
        ),
        ("WINMM.dll", &["mciSendStringA"]),
        (
            "USER32.dll",
            &["CreateWindowExA", "wsprintfA", "GetWindow", "IsWindowVisible"],
        ),
        ("GDI32.dll", &["GetPixel"]),
    ];
    let exe = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[STD_OUTPUT_HANDLE])?;
        a.mov(edi, eax)?;
        let parent = [0, l.at(STATIC) as i32, 0, WS_POPUP_VISIBLE, 10, 20, 200, 150, 0, 0, 0, 0];
        call(a, l.import(5), &parent)?;
        a.mov(esi, eax)?;
        // The open command, with the parent's handle.
        a.push(esi)?;
        a.push(l.at(OPEN_FORMAT) as i32)?;
        a.push(l.at(0) as i32)?;
        a.call(l.import(6))?;
        a.add(esp, 12)?;
        let errors = [0].into_iter().chain(commands.iter().map(|c| c.1));
        for (i, error) in errors.enumerate() {
            let args = [l.at(i as u32 * 0x40) as i32, l.at(RET) as i32, 64, 0];
            call(a, l.import(4), &args)?;
            // A wrong error counts, and its line starts with '!'.
            let mut right = a.create_label();
            a.cmp(eax, error)?;
            a.je(right)?;
            a.inc(ebx)?;
            a.push(0)?;
            a.push(l.at(WRITTEN) as i32)?;
            a.push(1)?;
            a.push(l.at(BANG) as i32)?;
            a.push(edi)?;
            a.call(l.import(2))?;
            a.set_label(&mut right)?;
            call(a, l.import(3), &[l.at(RET) as i32])?;
            for (text, len) in [(l.at(RET) as i32, None), (l.at(CRLF) as i32, Some(2))] {
                a.push(0)?;
                a.push(l.at(WRITTEN) as i32)?;
                match len {
                    Some(n) => a.push(n)?,
                    None => a.push(eax)?,
                }
                a.push(text)?;
                a.push(edi)?;
                a.call(l.import(2))?;
            }
        }
        // The device's window, the parent's child, is visible.
        a.push(GW_CHILD)?;
        a.push(esi)?;
        a.call(l.import(7))?;
        a.push(eax)?;
        a.call(l.import(8))?;
        let mut visible = a.create_label();
        a.test(eax, eax)?;
        a.jnz(visible)?;
        a.add(ebx, 100)?;
        a.set_label(&mut visible)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let files = [("T.EXE", exe), ("CLIP.AVI", avi_clip())];
    let mut cpu = machine(test, CoreMode::Normal, &files, |_| {});
    run_to_exit(&mut cpu, 20_000, |_| {});
    let text = printed(&cpu);
    assert_eq!(cpu.errorlevel, 0, "{text:?}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), commands.len() + 1, "{text:?}");
    for (line, (command, _, answer)) in lines[1..].iter().zip(commands) {
        assert_eq!(line, answer, "{command}: {text:?}");
    }
}

/// An AVI opens with "nostatic", with its device after "type" and as
/// "avivideo!FILE", which is how Dark Seed II opens its movies. waveaudio
/// and sequencer know none of digitalvideo's words, cdaudio finds no drive
/// before it looks at them, and the errors are those of Windows 98 SE
/// (fixtures/probe-mciavi-keywords). An alias can be a keyword's name,
/// which isn't probed.
#[test]
fn an_avi_opens_with_nostatic() {
    const COMMANDS: [(&str, i32); 23] = [
        ("open C:\\CLIP.AVI type avivideo alias v nostatic", 0),
        ("close v", 0),
        ("open avivideo!C:\\CLIP.AVI nostatic alias v", 0),
        ("play v from 0 to 1 wait", 0),
        ("close v", 0),
        ("open new type waveaudio alias w nostatic", 259),
        ("close w", 263),
        ("open new type waveaudio alias w style child", 259),
        ("open new type waveaudio alias w parent 5", 259),
        ("open new type waveaudio nostatic", 299),
        ("open new alias w nostatic", 263),
        ("open C:\\NONE.WAV alias w nostatic", 259),
        ("open C:\\NONE.XYZ alias w nostatic", 263),
        ("open C:\\NONE.WAV alias w nostatic style", 259),
        ("open x type nodevice alias w nostatic", 263),
        ("open sequencer alias w style child", 259),
        ("open C:\\CLIP.AVI alias w style child", 347),
        ("open C:\\CLIP.AVI alias w nostatic nostatic", 295),
        ("open new type waveaudio alias w nostatic nostatic", 259),
        ("open cdaudio alias w nostatic", 266),
        ("open cdaudio alias w style child", 266),
        ("open C:\\CLIP.AVI alias type nostatic", 0),
        ("close type", 0),
    ];
    let mut data = vec![0u8; 0x40 * COMMANDS.len()];
    for (i, (command, _)) in COMMANDS.iter().enumerate() {
        put(&mut data, i * 0x40, command.as_bytes());
    }
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("WINMM.dll", &["mciSendStringA"]),
        // MCIAVI opens with USER32's and GDI32's help.
        ("USER32.dll", &["GetDesktopWindow"]),
        ("GDI32.dll", &["GetPixel"]),
    ];
    let exe = program(imports, &data, |a, l| {
        // The exit code is the first command that gives another error,
        // counted from 1.
        for (i, &(_, error)) in COMMANDS.iter().enumerate() {
            call(a, l.import(1), &[l.at(i as u32 * 0x40) as i32, 0, 0, 0])?;
            let mut right = a.create_label();
            a.cmp(eax, error)?;
            a.je(right)?;
            a.push(i as i32 + 1)?;
            a.call(l.import(0))?;
            a.set_label(&mut right)?;
        }
        a.push(0)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let files = [("T.EXE", exe), ("CLIP.AVI", avi_clip())];
    let mut cpu = machine("avistatic", CoreMode::Normal, &files, |_| {});
    run_to_exit(&mut cpu, 20_000, |_| {});
    let wrong = (cpu.errorlevel as usize).checked_sub(1);
    assert_eq!(wrong.map(|i| COMMANDS[i]), None);
}

/// What "sysinfo ... installname" answers, as Windows 98 SE's MCI did in
/// fixtures/probe-mci-sysinfo: an open device's driver name, "all"
/// refused, and a device type that isn't open refused.
#[test]
fn sysinfo_installname_answers_as_windows_98s() {
    const COMMANDS: [(&str, i32, Option<&str>); 6] = [
        ("open sequencer", 0, None),
        ("sysinfo sequencer installname", 0, Some("sequencer")),
        ("sysinfo all installname", 279, Some("")),
        ("sysinfo cdaudio installname", 263, Some("")),
        ("sysinfo sequencer name 1", 0, Some("sequencer")),
        ("close sequencer", 0, Some("")),
    ];
    const RET: u32 = 0x200;
    const CRLF: u32 = 0x240;
    const WRITTEN: u32 = 0x248;
    let mut data = vec![0u8; 0x250];
    for (i, (command, _, _)) in COMMANDS.iter().enumerate() {
        put(&mut data, i * 0x40, command.as_bytes());
    }
    put(&mut data, CRLF as usize, b"\r\n");
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &["ExitProcess", "GetStdHandle", "WriteFile", "lstrlenA"],
        ),
        ("WINMM.dll", &["mciSendStringA"]),
    ];
    let exe = program(imports, &data, |a, l| {
        // EBX gets a bit for each command that gives its error.
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[STD_OUTPUT_HANDLE])?;
        a.mov(edi, eax)?;
        for (i, &(_, error, _)) in COMMANDS.iter().enumerate() {
            // An empty answer for each command, then its own.
            a.mov(dword_ptr(l.at(RET)), 0)?;
            let args = [l.at(i as u32 * 0x40) as i32, l.at(RET) as i32, 64, 0];
            call(a, l.import(4), &args)?;
            check_eax(a, error, i as u32)?;
            call(a, l.import(3), &[l.at(RET) as i32])?;
            for (text, len) in [(l.at(RET) as i32, None), (l.at(CRLF) as i32, Some(2))] {
                a.push(0)?;
                a.push(l.at(WRITTEN) as i32)?;
                match len {
                    Some(n) => a.push(n)?,
                    None => a.push(eax)?,
                }
                a.push(text)?;
                a.push(edi)?;
                a.call(l.import(2))?;
            }
        }
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let mut cpu = machine("sysinfo", CoreMode::Normal, &[("T.EXE", exe)], |_| {});
    run_to_exit(&mut cpu, 20_000, |_| {});
    let text = printed(&cpu);
    assert_eq!(cpu.errorlevel, (1 << COMMANDS.len()) - 1, "{text:?}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), COMMANDS.len(), "{text:?}");
    for (line, (command, _, answer)) in lines.iter().zip(COMMANDS) {
        if let Some(answer) = answer {
            assert_eq!(*line, answer, "{command}: {text:?}");
        }
    }
}

/// What mciSendCommandA's MCI_SYSINFO_INSTALLNAME answers, as Windows 98
/// SE's MCI did in fixtures/probe-mci-sysinfo: an open device's driver
/// name whatever dwNumber holds, with dwNumber left as it was, a buffer
/// too small refused, and MCI_ALL_DEVICE_ID and an ID that isn't open
/// refused. F1 Racing Simulation plays no CD music when the
/// MCI_SYSINFO_INSTALLNAME of its open cdaudio device fails.
#[test]
fn sysinfo_installname_command_answers_as_windows_98s() {
    const MCI_SYSINFO: i32 = 0x810;
    const MCI_SYSINFO_INSTALLNAME: i32 = 0x800;
    // The device ID (None: the open sequencer's), dwNumber, dwRetSize,
    // the error and the answer.
    const CALLS: [(Option<i32>, i32, i32, i32, &str); 6] = [
        (None, 0, 64, 0, "sequencer"),
        (None, 1, 64, 0, "sequencer"),
        (None, 5, 64, 0, "sequencer"),
        (None, 0, 2, 268, ""),
        (Some(-1), 1, 64, 279, ""),
        (Some(77), 1, 64, 263, ""),
    ];
    const OPEN: u32 = 0x00;
    const NAME: u32 = 0x20;
    const PARMS: u32 = 0x40;
    const RET: u32 = 0x60;
    const CRLF: u32 = 0xA0;
    const WRITTEN: u32 = 0xA4;
    let mut data = vec![0u8; 0xB0];
    put(&mut data, OPEN as usize, b"open sequencer");
    put(&mut data, NAME as usize, b"sequencer");
    put(&mut data, CRLF as usize, b"\r\n");
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &["ExitProcess", "GetStdHandle", "WriteFile", "lstrlenA"],
        ),
        (
            "WINMM.dll",
            &["mciSendStringA", "mciGetDeviceIDA", "mciSendCommandA"],
        ),
    ];
    let exe = program(imports, &data, |a, l| {
        // EBX counts what goes wrong: the open, a wrong error, a
        // dwNumber changed.
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[STD_OUTPUT_HANDLE])?;
        a.mov(edi, eax)?;
        call(a, l.import(4), &[l.at(OPEN) as i32, 0, 0, 0])?;
        let mut opened = a.create_label();
        a.test(eax, eax)?;
        a.je(opened)?;
        a.inc(ebx)?;
        a.set_label(&mut opened)?;
        call(a, l.import(5), &[l.at(NAME) as i32])?;
        a.mov(esi, eax)?;
        for &(id, number, size, error, _) in &CALLS {
            // An empty answer, and MCI_SYSINFO_PARMSA's dwCallback,
            // lpstrReturn, dwRetSize, dwNumber and wDeviceType.
            a.mov(dword_ptr(l.at(RET)), 0)?;
            a.mov(dword_ptr(l.at(PARMS)), 0)?;
            a.mov(dword_ptr(l.at(PARMS + 4)), l.at(RET) as i32)?;
            a.mov(dword_ptr(l.at(PARMS + 8)), size)?;
            a.mov(dword_ptr(l.at(PARMS + 12)), number)?;
            a.mov(dword_ptr(l.at(PARMS + 16)), 0)?;
            a.push(l.at(PARMS) as i32)?;
            a.push(MCI_SYSINFO_INSTALLNAME)?;
            a.push(MCI_SYSINFO)?;
            match id {
                Some(id) => a.push(id)?,
                None => a.push(esi)?,
            }
            a.call(l.import(6))?;
            let mut right = a.create_label();
            a.cmp(eax, error)?;
            a.je(right)?;
            a.inc(ebx)?;
            a.set_label(&mut right)?;
            let mut kept = a.create_label();
            a.cmp(dword_ptr(l.at(PARMS + 12)), number)?;
            a.je(kept)?;
            a.inc(ebx)?;
            a.set_label(&mut kept)?;
            call(a, l.import(3), &[l.at(RET) as i32])?;
            for (text, len) in [(l.at(RET) as i32, None), (l.at(CRLF) as i32, Some(2))] {
                a.push(0)?;
                a.push(l.at(WRITTEN) as i32)?;
                match len {
                    Some(n) => a.push(n)?,
                    None => a.push(eax)?,
                }
                a.push(text)?;
                a.push(edi)?;
                a.call(l.import(2))?;
            }
        }
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let mut cpu = machine("sysinfo_cmd", CoreMode::Normal, &[("T.EXE", exe)], |_| {});
    run_to_exit(&mut cpu, 20_000, |_| {});
    let text = printed(&cpu);
    assert_eq!(cpu.errorlevel, 0, "{text:?}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), CALLS.len(), "{text:?}");
    for (line, expected) in lines.iter().zip(CALLS) {
        assert_eq!(*line, expected.4, "{expected:?}: {text:?}");
    }
}

// The program's data for the mmio test: two file names, and the
// MMCKINFOs (ckid, cksize, fccType, dwDataOffset, dwFlags) it reads and
// writes the chunks with.
const IN_NAME: u32 = 0x00;
const OUT_NAME: u32 = 0x10;
const READ_RIFF: u32 = 0x40;
const READ_CHUNK: u32 = 0x60;
const BUFFER: u32 = 0x80;
const TEXT: u32 = 0xA0;
const WRITE_RIFF: u32 = 0xC0;
const WRITE_CHUNK: u32 = 0xE0;

/// IN.WAV: a RIFF WAVE file of a 'fmt ' chunk and an 8-byte 'data' one.
fn riff_in() -> Vec<u8> {
    let mut file = b"RIFF".to_vec();
    file.extend(44u32.to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend([1, 0, 1, 0, 0x11, 0x2B, 0, 0, 0x11, 0x2B, 0, 0, 1, 0, 8, 0]);
    file.extend(b"data");
    file.extend(8u32.to_le_bytes());
    file.extend(b"12345678");
    file
}

/// IN.WAV's 'data' chunk found and read with mmioDescend and mmioRead,
/// and a search for its 'fmt ' chunk past it, which fails; then
/// OUT.WAV made with a RIFF WAVE chunk holding a 'data' chunk of three
/// bytes. Bits 0 to 6 of the exit code are the steps of the reading
/// that worked, and bit 7 is set if each of the writing's calls did.
fn mmio_program() -> Vec<u8> {
    const MMIO_WRITE: i32 = 1;
    const MMIO_CREATE: i32 = 0x1000;
    const MMIO_FINDCHUNK: i32 = 0x10;
    const MMIO_FINDRIFF: i32 = 0x20;
    const MMIO_CREATERIFF: i32 = 0x20;
    const MMIOERR_CHUNKNOTFOUND: i32 = 265;
    let fourcc = |s: &[u8; 4]| u32::from_le_bytes(*s) as i32;
    let mut data = vec![0u8; 0x100];
    put(&mut data, IN_NAME as usize, b"IN.WAV");
    put(&mut data, OUT_NAME as usize, b"OUT.WAV");
    put(&mut data, (READ_RIFF + 8) as usize, b"WAVE");
    put(&mut data, READ_CHUNK as usize, b"data");
    put(&mut data, TEXT as usize, b"abc");
    put(&mut data, (WRITE_RIFF + 8) as usize, b"WAVE");
    put(&mut data, WRITE_CHUNK as usize, b"data");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "WINMM.dll",
            &[
                "mmioOpenA",
                "mmioDescend",
                "mmioRead",
                "mmioAscend",
                "mmioCreateChunk",
                "mmioWrite",
                "mmioClose",
            ],
        ),
    ];
    program(imports, &data, |a, l| {
        let at = |offset: u32| l.at(offset) as i32;
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[at(IN_NAME), 0, 0])?;
        a.mov(esi, eax)?;
        a.test(eax, eax)?;
        a.setne(bl)?;
        a.push(MMIO_FINDRIFF)?;
        a.push(0)?;
        a.push(at(READ_RIFF))?;
        a.push(esi)?;
        a.call(l.import(2))?;
        check_eax(a, 0, 1)?;
        let find_chunk = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.push(MMIO_FINDCHUNK)?;
            a.push(at(READ_RIFF))?;
            a.push(at(READ_CHUNK))?;
            a.push(esi)?;
            a.call(l.import(2))
        };
        find_chunk(a)?;
        check_eax(a, 0, 2)?;
        a.mov(eax, dword_ptr(l.at(READ_CHUNK + 4)))?;
        check_eax(a, 8, 3)?;
        a.push(8)?;
        a.push(at(BUFFER))?;
        a.push(esi)?;
        a.call(l.import(3))?;
        a.mov(eax, dword_ptr(l.at(BUFFER + 4)))?;
        check_eax(a, fourcc(b"5678"), 4)?;
        a.push(0)?;
        a.push(at(READ_CHUNK))?;
        a.push(esi)?;
        a.call(l.import(4))?;
        check_eax(a, 0, 5)?;
        a.mov(dword_ptr(l.at(READ_CHUNK)), fourcc(b"fmt "))?;
        find_chunk(a)?;
        check_eax(a, MMIOERR_CHUNKNOTFOUND, 6)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(l.import(7))?;

        // Each call of the writing jumps to `failed` if it fails.
        let mut failed = a.create_label();
        call(a, l.import(1), &[at(OUT_NAME), 0, MMIO_CREATE | MMIO_WRITE])?;
        a.mov(esi, eax)?;
        a.test(eax, eax)?;
        a.jz(failed)?;
        let steps: [(usize, [i32; 3], i32); 6] = [
            (5, [at(WRITE_RIFF), MMIO_CREATERIFF, 0], 0),
            (5, [at(WRITE_CHUNK), 0, 0], 0),
            (6, [at(TEXT), 3, 0], 3),
            (4, [at(WRITE_CHUNK), 0, 0], 0),
            (4, [at(WRITE_RIFF), 0, 0], 0),
            (7, [0, 0, 0], 0),
        ];
        for (import, args, ok) in steps {
            // mmioClose takes two arguments, the others three.
            let count = if import == 7 { 1 } else { 2 };
            for &arg in args[..count].iter().rev() {
                a.push(arg)?;
            }
            a.push(esi)?;
            a.call(l.import(import))?;
            a.cmp(eax, ok)?;
            a.jne(failed)?;
        }
        a.or(ebx, 1 << 7)?;
        a.set_label(&mut failed)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    })
}

#[test]
fn mmio_reads_and_writes_riff_chunks() {
    for core in CORES {
        let files = [("T.EXE", mmio_program()), ("IN.WAV", riff_in())];
        let mut cpu = machine("mmio", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {:?}", printed(&cpu));
        let out = fs::read(scratch_path("mmio").join("OUT.WAV")).unwrap();
        // The 'data' chunk's odd size is padded to a word.
        let mut expected = b"RIFF".to_vec();
        expected.extend(16u32.to_le_bytes());
        expected.extend(b"WAVEdata");
        expected.extend(3u32.to_le_bytes());
        expected.extend(b"abc\0");
        assert_eq!(out, expected, "{core:?}");
    }
}

/// A program that installs an I/O procedure of its own for 'DOS ', as
/// Stratosphere does to read its files from its archives, and opens
/// two files that aren't on the disk: NONE.WAV, and PACK.ZZZ+NONE.WAV,
/// whose extension has no procedure of its own. The procedure reads
/// "PROC" for every file. Bits 0 and 2 of the exit code are set if the
/// files opened, bits 1 and 3 if they read "PROC".
fn mmio_dos_proc_program() -> Vec<u8> {
    const MMIO_INSTALLPROC: i32 = 0x10000;
    const MMIOM_READ: i32 = 0;
    const MMIOM_SEEK: i32 = 2;
    // MMIOINFO's lDiskOffset, where the procedure keeps its place.
    const DISK_OFFSET: i32 = 44;
    const NAME: u32 = 0x00;
    const PACKED: u32 = 0x10;
    const BUF: u32 = 0x30;
    let fourcc = |s: &[u8; 4]| u32::from_le_bytes(*s) as i32;
    let mut data = vec![0u8; 0x40];
    put(&mut data, NAME as usize, b"NONE.WAV");
    put(&mut data, PACKED as usize, b"PACK.ZZZ+NONE.WAV");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "WINMM.dll",
            &["mmioInstallIOProcA", "mmioOpenA", "mmioRead", "mmioClose"],
        ),
    ];
    program(imports, &data, |a, l| {
        let at = |offset: u32| l.at(offset) as i32;
        // The procedure's address in EBP, which the CALL over it
        // pushes.
        let mut start = a.create_label();
        a.call(start)?;
        // LRESULT CALLBACK IOProc(LPSTR info, UINT msg, LPARAM l1,
        // LPARAM l2)
        let mut read = a.create_label();
        let mut seek = a.create_label();
        let mut done = a.create_label();
        a.mov(eax, dword_ptr(esp + 8))?;
        a.cmp(eax, MMIOM_READ)?;
        a.je(read)?;
        a.cmp(eax, MMIOM_SEEK)?;
        a.je(seek)?;
        a.xor(eax, eax)?;
        a.ret_1(16)?;
        // Four bytes the first time, then the end of the file.
        a.set_label(&mut read)?;
        a.mov(ecx, dword_ptr(esp + 4))?;
        a.xor(eax, eax)?;
        a.cmp(dword_ptr(ecx + DISK_OFFSET), 0)?;
        a.jne(done)?;
        a.mov(edx, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(edx), fourcc(b"PROC"))?;
        a.mov(dword_ptr(ecx + DISK_OFFSET), 4)?;
        a.mov(eax, 4)?;
        a.set_label(&mut done)?;
        a.ret_1(16)?;
        a.set_label(&mut seek)?;
        a.mov(ecx, dword_ptr(esp + 4))?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(ecx + DISK_OFFSET), eax)?;
        a.ret_1(16)?;

        a.set_label(&mut start)?;
        a.pop(ebp)?;
        a.xor(ebx, ebx)?;
        a.push(MMIO_INSTALLPROC)?;
        a.push(ebp)?;
        a.push(fourcc(b"DOS "))?;
        a.call(l.import(1))?;
        for (name, bit) in [(NAME, 0), (PACKED, 2)] {
            let mut next = a.create_label();
            a.mov(dword_ptr(l.at(BUF)), 0)?;
            call(a, l.import(2), &[at(name), 0, 0])?;
            a.mov(esi, eax)?;
            a.test(eax, eax)?;
            a.jz(next)?;
            a.or(ebx, 1 << bit)?;
            a.push(4)?;
            a.push(at(BUF))?;
            a.push(esi)?;
            a.call(l.import(3))?;
            a.mov(eax, dword_ptr(l.at(BUF)))?;
            check_eax(a, fourcc(b"PROC"), bit + 1)?;
            a.push(0)?;
            a.push(esi)?;
            a.call(l.import(4))?;
            a.set_label(&mut next)?;
            a.nop()?;
        }
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    })
}

#[test]
fn mmio_uses_the_dos_procedure_the_program_installed() {
    for core in CORES {
        let files = [("T.EXE", mmio_dos_proc_program())];
        let mut cpu = machine("mmio_dos_proc", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        // NONE.WAV is read through the program's procedure. The packed
        // name goes to the built-in DOS procedure, which finds no such
        // file: Wine's test_mmioOpen_fourcc gets MMIOERR_FILENOTFOUND
        // on Windows for a name like it.
        assert_eq!(cpu.errorlevel, 0x03, "{core:?}: {:?}", printed(&cpu));
    }
}

const MMIO_WRITE: i32 = 1;
const MMIO_READWRITE: i32 = 2;
const MMIO_CREATE: i32 = 0x1000;
const MMIO_ALLOCBUF: i32 = 0x10000;

/// The mmio functions `mmio_calls_program` imports, by their place in
/// its list of imports.
const MMIO_OPEN: usize = 1;
const MMIO_ASCEND: usize = 2;
const MMIO_CREATE_CHUNK: usize = 3;
const MMIO_WRITE_FN: usize = 4;
const MMIO_CLOSE: usize = 5;
const MMIO_SEEK: usize = 6;

/// A call of `mmio_calls_program`: the import, its arguments after the
/// file's handle, and what it returns.
type MmioCall = (usize, Vec<i32>, i32);

/// A program that opens the file named at the start of `data` with
/// `flags` and makes `calls` on it, which get the address of an offset
/// in `data`. Exit code 1 if every call returned what it should.
fn mmio_calls_program(
    data: &[u8],
    flags: i32,
    calls: impl FnOnce(&dyn Fn(u32) -> i32) -> Vec<MmioCall>,
) -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "WINMM.dll",
            &[
                "mmioOpenA",
                "mmioAscend",
                "mmioCreateChunk",
                "mmioWrite",
                "mmioClose",
                "mmioSeek",
            ],
        ),
    ];
    program(imports, data, |a, l| {
        let at = |offset: u32| l.at(offset) as i32;
        a.xor(ebx, ebx)?;
        let mut failed = a.create_label();
        call(a, l.import(MMIO_OPEN), &[at(0), 0, flags])?;
        a.mov(esi, eax)?;
        a.test(eax, eax)?;
        a.jz(failed)?;
        for (import, args, ok) in calls(&at) {
            for &arg in args.iter().rev() {
                a.push(arg)?;
            }
            a.push(esi)?;
            a.call(l.import(import))?;
            a.cmp(eax, ok)?;
            a.jne(failed)?;
        }
        a.mov(ebx, 1)?;
        a.set_label(&mut failed)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    })
}

/// The bytes the mmio tests write: byte `k` is `k * 7 + 1`.
fn pattern(k: usize) -> u8 {
    (k * 7 + 1) as u8
}

/// BIG.DAT made through mmio's own buffer, open for writing only, as
/// Shadow of the Horned Rat writes its saves: a RIFF chunk holding a
/// 'big ' chunk of 9000 bytes, more than the 8 KB buffer, then a 'tail'
/// chunk of 3. Each mmioAscend goes back to write a size before the
/// buffer's place.
fn mmio_big_program() -> Vec<u8> {
    const MMIO_CREATERIFF: i32 = 0x20;
    const RIFF: u32 = 0x20;
    const BIG: u32 = 0x40;
    const TAIL: u32 = 0x60;
    const BYTES: u32 = 0x100;
    let mut data = vec![0u8; BYTES as usize + 9000];
    put(&mut data, 0, b"BIG.DAT");
    put(&mut data, (RIFF + 8) as usize, b"SAVE");
    put(&mut data, BIG as usize, b"big ");
    put(&mut data, TAIL as usize, b"tail");
    for k in 0..9000 {
        data[BYTES as usize + k] = pattern(k);
    }
    let flags = MMIO_CREATE | MMIO_WRITE | MMIO_ALLOCBUF;
    mmio_calls_program(&data, flags, |at| {
        vec![
            (MMIO_CREATE_CHUNK, vec![at(RIFF), MMIO_CREATERIFF], 0),
            (MMIO_CREATE_CHUNK, vec![at(BIG), 0], 0),
            (MMIO_WRITE_FN, vec![at(BYTES), 5000], 5000),
            (MMIO_WRITE_FN, vec![at(BYTES + 5000), 4000], 4000),
            (MMIO_ASCEND, vec![at(BIG), 0], 0),
            (MMIO_CREATE_CHUNK, vec![at(TAIL), 0], 0),
            (MMIO_WRITE_FN, vec![at(BYTES), 3], 3),
            (MMIO_ASCEND, vec![at(TAIL), 0], 0),
            (MMIO_ASCEND, vec![at(RIFF), 0], 0),
            (MMIO_CLOSE, vec![0], 0),
        ]
    })
}

/// SEEK.DAT made through mmio's own buffer with `mode`: 12000 bytes of
/// the pattern, which the end is after while the buffer still holds the
/// last 3808, then from 0 the 8202 bytes from the pattern's byte 1 on,
/// which fill the buffer and go on into the next 8 KB, then a seek on
/// to 8300, in that buffer, and the pattern's first 4 bytes there. The
/// buffer still holds bytes it took before it went on.
fn mmio_seek_on_program(mode: i32) -> Vec<u8> {
    const BYTES: u32 = 0x100;
    let mut data = vec![0u8; BYTES as usize + 12000];
    put(&mut data, 0, b"SEEK.DAT");
    for k in 0..12000 {
        data[BYTES as usize + k] = pattern(k);
    }
    let flags = MMIO_CREATE | mode | MMIO_ALLOCBUF;
    mmio_calls_program(&data, flags, |at| {
        vec![
            (MMIO_WRITE_FN, vec![at(BYTES), 12000], 12000),
            (MMIO_SEEK, vec![0, 2], 12000),
            (MMIO_SEEK, vec![0, 0], 0),
            (MMIO_WRITE_FN, vec![at(BYTES + 1), 8202], 8202),
            (MMIO_SEEK, vec![8300, 0], 8300),
            (MMIO_WRITE_FN, vec![at(BYTES), 4], 4),
            (MMIO_CLOSE, vec![0], 0),
        ]
    })
}

/// A size written back before the buffer's place leaves the rest of the
/// file as it was. Without the fix the buffer, which can't be read from
/// a file open for writing only, went out from the start of its 8 KB
/// with the end of the 'big ' chunk's data still in it, over the RIFF
/// header and the start of the data.
#[test]
fn mmio_writes_chunks_larger_than_its_buffer_to_a_write_only_file() {
    for core in CORES {
        let files = [("T.EXE", mmio_big_program())];
        let mut cpu = machine("mmio-big", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 1, "{core:?}: {:?}", printed(&cpu));
        let out = fs::read(scratch_path("mmio-big").join("BIG.DAT")).unwrap();
        let mut expected = b"RIFF".to_vec();
        expected.extend((4 + 8 + 9000 + 8 + 4u32).to_le_bytes());
        expected.extend(b"SAVEbig ");
        expected.extend(9000u32.to_le_bytes());
        expected.extend((0..9000).map(pattern));
        expected.extend(b"tail");
        expected.extend(3u32.to_le_bytes());
        expected.extend([1, 8, 15, 0]);
        assert_eq!(out.len(), expected.len(), "{core:?}");
        assert!(out == expected, "{core:?}: {:02X?}", &out[..24]);
    }
}

/// A seek on inside the buffer that writes went on into, over bytes the
/// file has, leaves those bytes as they were, open for writing only or
/// for reading and writing. A seek to the end counts the bytes still in
/// the buffer. Without the fix the buffer counted as holding the file
/// there, and the flush at the close wrote what it still held from the
/// first 8 KB over the bytes from 8202 to 8300; the seek to the end
/// gave 8192.
#[test]
fn mmio_seeks_on_in_a_buffer_writes_went_on_into() {
    let mut expected: Vec<u8> = (0..12000).map(pattern).collect();
    for (k, byte) in expected[..8202].iter_mut().enumerate() {
        *byte = pattern(k + 1);
    }
    for (k, byte) in expected[8300..8304].iter_mut().enumerate() {
        *byte = pattern(k);
    }
    for mode in [MMIO_WRITE, MMIO_READWRITE] {
        for core in CORES {
            let files = [("T.EXE", mmio_seek_on_program(mode))];
            let mut cpu = machine("mmio-seek-on", core, &files, |_| {});
            run_to_exit(&mut cpu, 20_000, |_| {});
            assert_eq!(cpu.errorlevel, 1, "{mode} {core:?}: {:?}", printed(&cpu));
            let out = fs::read(scratch_path("mmio-seek-on").join("SEEK.DAT")).unwrap();
            assert_eq!(out.len(), expected.len(), "{mode} {core:?}");
            let wrong = (0..out.len()).find(|&k| out[k] != expected[k]);
            assert_eq!(wrong, None, "{mode} {core:?}");
        }
    }
}

// The sequencer test's data: its two MCI strings, the alias, an
// MCI_SEQ_SET_PARMS (dwCallback, dwTimeFormat, dwAudio, dwTempo, dwPort,
// dwSlave, dwMaster, dwOffset) and an MCI_STATUS_PARMS (dwCallback,
// dwReturn, dwItem, dwTrack).
const SEQ_OPEN: u32 = 0x00;
const SEQ_CLOSE: u32 = 0x40;
const SEQ_ALIAS: u32 = 0x60;
const SEQ_PARMS: u32 = 0x80;
const SEQ_PORT: u32 = SEQ_PARMS + 16;
const SEQ_STATUS: u32 = 0xA0;
const SEQ_RETURN: u32 = SEQ_STATUS + 4;
const SEQ_ITEM: u32 = SEQ_STATUS + 8;

/// A Standard MIDI File of one empty track.
fn empty_midi() -> Vec<u8> {
    let mut file = b"MThd".to_vec();
    file.extend(6u32.to_be_bytes());
    file.extend([0, 0, 0, 1, 0, 96]);
    file.extend(b"MTrk");
    file.extend(4u32.to_be_bytes());
    file.extend([0x00, 0xFF, 0x2F, 0x00]);
    file
}

/// M.MID opened on the sequencer, its port set to Win32's MIDI_MAPPER,
/// (UINT)-1, then to port 0, then to port 2, which doesn't exist, and
/// closed, with MCI_STATUS of the port after each set. Bits of the exit
/// code: 0, the open worked; 1 and 2, the mapper was taken and reported
/// as 65535, the 16-bit driver's word; 3 and 4, port 0 was taken and
/// reported; 5 and 6, port 2 was out of range and port 0 stayed; 7, the
/// close worked.
fn sequencer_program() -> Vec<u8> {
    let mut data = vec![0u8; 0xC0];
    put(
        &mut data,
        SEQ_OPEN as usize,
        b"open M.MID type sequencer alias m",
    );
    put(&mut data, SEQ_CLOSE as usize, b"close m");
    put(&mut data, SEQ_ALIAS as usize, b"m");
    const MCI_SEQ_STATUS_PORT: u32 = 0x4003;
    put(
        &mut data,
        SEQ_ITEM as usize,
        &MCI_SEQ_STATUS_PORT.to_le_bytes(),
    );
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "WINMM.dll",
            &["mciSendStringA", "mciGetDeviceIDA", "mciSendCommandA"],
        ),
    ];
    const MCI_SET: i32 = 0x80D;
    const MCI_STATUS: i32 = 0x814;
    const MCI_SEQ_SET_PORT: i32 = 0x0002_0000;
    const MCI_STATUS_ITEM: i32 = 0x100;
    const MCIERR_OUTOFRANGE: i32 = 282;
    let sets = [
        (-1, 0, 65535, 1),
        (0, 0, 0, 3),
        (2, MCIERR_OUTOFRANGE, 0, 5),
    ];
    program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(SEQ_OPEN) as i32, 0, 0, 0])?;
        check_eax(a, 0, 0)?;
        call(a, l.import(2), &[l.at(SEQ_ALIAS) as i32])?;
        a.mov(esi, eax)?;
        for (port, result, reported, bit) in sets {
            a.mov(dword_ptr(l.at(SEQ_PORT)), port)?;
            a.push(l.at(SEQ_PARMS) as i32)?;
            a.push(MCI_SEQ_SET_PORT)?;
            a.push(MCI_SET)?;
            a.push(esi)?;
            a.call(l.import(3))?;
            check_eax(a, result, bit)?;
            a.mov(dword_ptr(l.at(SEQ_RETURN)), -2)?;
            a.push(l.at(SEQ_STATUS) as i32)?;
            a.push(MCI_STATUS_ITEM)?;
            a.push(MCI_STATUS)?;
            a.push(esi)?;
            a.call(l.import(3))?;
            a.test(eax, eax)?;
            let mut failed = a.create_label();
            a.jne(failed)?;
            a.mov(eax, dword_ptr(l.at(SEQ_RETURN)))?;
            check_eax(a, reported, bit + 1)?;
            a.set_label(&mut failed)?;
            a.nop()?;
        }
        call(a, l.import(1), &[l.at(SEQ_CLOSE) as i32, 0, 0, 0])?;
        check_eax(a, 0, 7)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    })
}

#[test]
fn the_sequencer_takes_win32s_midi_mapper_as_its_port() {
    for core in CORES {
        let files = [("T.EXE", sequencer_program()), ("M.MID", empty_midi())];
        let mut cpu = machine("sequencer", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {:?}", printed(&cpu));
    }
}

/// MCI_OPEN with an empty element, as JumpStart Typing opens the sequencer
/// on a screen without music, gives each device's answer on Windows 98 SE
/// (fixtures/probe-mci-empty-element). When the sequencer opened, that
/// game played nothing over and over and took no input.
#[test]
fn mci_open_answers_an_empty_element_as_windows_98s() {
    const MCI_OPEN: i32 = 0x803;
    const MCI_WAIT: i32 = 2;
    const MCI_OPEN_ELEMENT: i32 = 0x200;
    const MCI_OPEN_TYPE: i32 = 0x2000;
    const NOT_WRITTEN: i32 = 0x7777;
    // The device type, the element, the error and the ID left in
    // wDeviceID.
    const OPENS: [(&str, &str, i32, i32); 13] = [
        ("sequencer", "", 304, 1),
        ("avivideo", "", 274, 1),
        ("mpegvideo", "", 277, 1),
        ("cdaudio", "", 266, NOT_WRITTEN),
        ("cdaudio", "C:\\X.MID", 266, NOT_WRITTEN),
        ("sequencer", "NOFILE.MID", 275, 1),
        ("", "", 281, NOT_WRITTEN),
        ("", "sequencer", 281, NOT_WRITTEN),
        ("", "sequencer!", 281, NOT_WRITTEN),
        ("", "waveaudio!TONE.WAV", 281, NOT_WRITTEN),
        ("", "TO!NE.WAV", 281, NOT_WRITTEN),
        ("", "nodevice!TONE.WAV", 281, NOT_WRITTEN),
        // The last, as it stays open.
        ("waveaudio", "", 0, 1),
    ];
    const STRINGS: [(&str, i32); 18] = [
        // Its name is "", so its type doesn't name it.
        ("close waveaudio", 263),
        ("status \"\" ready", 292),
        ("sound \"\"", 0),
        ("close all", 0),
        ("open \"\" type sequencer alias a", 292),
        ("open \"\" type waveaudio alias a", 292),
        ("open new type sequencer alias a", 304),
        ("open new type avivideo alias a", 274),
        ("open new type mpegvideo alias a", 277),
        ("open new type waveaudio alias a", 0),
        ("close a", 0),
        ("open sequencer! alias a", 263),
        ("open TO!NE.WAV alias a", 263),
        ("open waveaudio!TO!NE.WAV alias a", 0),
        ("close a", 0),
        ("open C:\\TO!NE.WAV alias a", 0),
        // Without an element, each device opens.
        ("open sequencer alias b", 0),
        ("open avivideo alias c", 0),
    ];
    const PARMS: u32 = 0x00;
    const TYPES: u32 = 0x20;
    const ELEMENTS: u32 = 0x100;
    const COMMANDS: u32 = 0x300;
    let mut data = vec![0u8; 0x800];
    for (i, (name, element, _, _)) in OPENS.iter().enumerate() {
        put(&mut data, TYPES as usize + i * 16, name.as_bytes());
        put(&mut data, ELEMENTS as usize + i * 32, element.as_bytes());
    }
    for (i, (command, _)) in STRINGS.iter().enumerate() {
        put(&mut data, COMMANDS as usize + i * 0x40, command.as_bytes());
    }
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("WINMM.dll", &["mciSendCommandA", "mciSendStringA"]),
    ];
    // EBX, the exit code, gets the number of the first wrong answer: two
    // for each of OPENS, its error and its ID, then one for each of
    // STRINGS.
    let expect = |a: &mut CodeAssembler, value: i32, number: usize| {
        let mut right = a.create_label();
        a.cmp(eax, value)?;
        a.je(right)?;
        a.test(ebx, ebx)?;
        a.jne(right)?;
        a.mov(ebx, number as i32)?;
        a.set_label(&mut right)?;
        a.nop()
    };
    let exe = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        for (i, &(name, _, error, id)) in OPENS.iter().enumerate() {
            // MCI_OPEN_PARMSA's dwCallback, wDeviceID, lpstrDeviceType,
            // lpstrElementName and lpstrAlias.
            a.mov(dword_ptr(l.at(PARMS + 4)), NOT_WRITTEN)?;
            a.mov(dword_ptr(l.at(PARMS + 8)), l.at(TYPES + i as u32 * 16) as i32)?;
            a.mov(dword_ptr(l.at(PARMS + 12)), l.at(ELEMENTS + i as u32 * 32) as i32)?;
            let kind = if name.is_empty() { 0 } else { MCI_OPEN_TYPE };
            let flags = MCI_OPEN_ELEMENT | MCI_WAIT | kind;
            call(a, l.import(1), &[0, MCI_OPEN, flags, l.at(PARMS) as i32])?;
            expect(a, error, 2 * i + 1)?;
            a.mov(eax, dword_ptr(l.at(PARMS + 4)))?;
            expect(a, id, 2 * i + 2)?;
        }
        for (i, &(_, error)) in STRINGS.iter().enumerate() {
            let command = l.at(COMMANDS + i as u32 * 0x40) as i32;
            call(a, l.import(2), &[command, 0, 0, 0])?;
            expect(a, error, 2 * OPENS.len() + i + 1)?;
        }
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let files = [("T.EXE", exe), ("TO!NE.WAV", short_wav())];
    let mut cpu = machine("mciempty", CoreMode::Normal, &files, |_| {});
    run_to_exit(&mut cpu, 20_000, |_| {});
    assert_eq!(cpu.errorlevel, 0, "the first wrong answer's number");
}

const AUX_CAPS: u32 = 0x00;
const AUX_VOLUME: u32 = 0x40;

/// The auxiliary devices as Test Drive 4 uses them: auxSetVolume on
/// device 1 with no auxGetNumDevs first, then the CD's device and the
/// microphone's, which is mono. A bit in the exit code for each call
/// that returned what Windows 95's Sound Blaster 16 driver does.
fn aux_program() -> Vec<u8> {
    const MMSYSERR_BADDEVICEID: i32 = 2;
    const AUXCAPS_CDAUDIO: i32 = 1;
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["Sleep", "ExitProcess"]),
        (
            "WINMM.dll",
            &[
                "auxGetNumDevs",
                "auxGetDevCapsA",
                "auxGetVolume",
                "auxSetVolume",
            ],
        ),
    ];
    program(imports, &[0; 0x50], |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(5), &[1, 0x1FFF_1FFF])?;
        check_eax(a, 0, 0)?;
        a.call(l.import(2))?;
        check_eax(a, 7, 1)?;
        call(a, l.import(5), &[2, 0x4000_2000])?;
        check_eax(a, 0, 2)?;
        call(a, l.import(5), &[7, 0])?;
        check_eax(a, MMSYSERR_BADDEVICEID, 3)?;
        // Device 2 is the CD's: AUXCAPS' wTechnology, at 40, says so.
        call(a, l.import(3), &[2, l.at(AUX_CAPS) as i32, 48])?;
        check_eax(a, 0, 4)?;
        a.movzx(eax, word_ptr(l.at(AUX_CAPS + 40)))?;
        check_eax(a, AUXCAPS_CDAUDIO, 5)?;
        // There is no aux mapper.
        call(a, l.import(3), &[-1, l.at(AUX_CAPS) as i32, 48])?;
        check_eax(a, MMSYSERR_BADDEVICEID, 6)?;
        // The microphone keeps the volume it is given.
        call(a, l.import(5), &[4, 0x4000_2000])?;
        call(a, l.import(4), &[4, l.at(AUX_VOLUME) as i32])?;
        a.mov(eax, dword_ptr(l.at(AUX_VOLUME)))?;
        check_eax(a, 0x4000_2000, 7)?;
        // A while for the test to see the volumes before the exit.
        call(a, l.import(0), &[100])?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

/// Device 1 is the MIDI synthesizer's volume, as on a Sound Blaster 16,
/// and device 2 the CD's: what they are set to scales what each plays.
#[test]
fn aux_devices_are_the_sound_blaster_16s_lines() {
    for core in CORES {
        let mut cpu = machine("aux", core, &[("T.EXE", aux_program())], |_| {});
        let mut seen = Vec::new();
        run_to_exit(&mut cpu, 20_000, |cpu| {
            let now = (cpu.bus.win32.midi_gain(), cpu.bus.win32.cd_gain());
            if seen.last() != Some(&now) {
                seen.push(now);
            }
        });
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {:?}", printed(&cpu));
        let level = |v: u32| v as f32 / 65535.0;
        let set = (
            (level(0x1FFF), level(0x1FFF)),
            (level(0x2000), level(0x4000)),
        );
        assert!(seen.contains(&set), "{core:?}: {seen:?}");
    }
}

/// 12 frames of 32 by 32 at 25 a second, 6 red and 6 blue: a video
/// elementary stream, as an .MPG file may be. The DirectShow tests
/// play it too.
pub(super) fn clip() -> Vec<u8> {
    use oxideav_mpeg12video::frame_assembly::FrameBuffer;
    use oxideav_mpeg12video::mpeg1_encoder::encode_mpeg1_display_order_sequence;
    use oxideav_mpeg12video::mpeg1_stream_writer::Mpeg1SequenceParams;
    use oxideav_mpeg12video::sequence_extension::ChromaFormat;
    let frame = |(y, cb, cr): (u8, u8, u8)| {
        let mut f = FrameBuffer::new(32, 32, ChromaFormat::Yuv420);
        for (plane, v) in [(&mut f.y, y), (&mut f.cb, cb), (&mut f.cr, cr)] {
            for row in 0..plane.height() {
                for col in 0..plane.width() {
                    plane.put_sample(col, row, v);
                }
            }
        }
        f
    };
    let frames: Vec<FrameBuffer> = (0..12)
        .map(|n| frame(if n < 6 { (81, 90, 240) } else { (41, 240, 110) }))
        .collect();
    let seq = Mpeg1SequenceParams::default()
        .with_horizontal_size(32)
        .with_vertical_size(32)
        .with_picture_rate_code(3);
    encode_mpeg1_display_order_sequence(&frames, 2, 2, &seq, 4, 1, 1).unwrap()
}

// The program's data for the MPEGVideo test.
const CLIP_NAME: u32 = 0x00;
const STATIC: u32 = 0x20;
const OPEN_PARMS: u32 = 0x40;
const STATUS_PARMS: u32 = 0x60;
const WHERE_PARMS: u32 = 0x80;
const PLAY_PARMS: u32 = 0xA0;
const CLOSE_PARMS: u32 = 0xC0;

/// The program: a popup window, and the file `name` on C: opened in a
/// child of it with MCI_DGV_OPEN_PARMSA, whose window (MCI_STATUS) is
/// that child and whose source rectangle (MCI_WHERE) is the picture, 32
/// by 32. A play draws a red frame 100 ms in and a blue one at its end,
/// which GetPixel sees in the window, and the device then stops. With
/// `exact`, GetPixel gives the two colors as they are. The exit code has
/// a bit for each.
fn video_program(name: &str, exact: Option<[u32; 2]>) -> Vec<u8> {
    const WS_POPUP_VISIBLE: i32 = 0x9000_0000_u32 as i32;
    const WS_CHILD_VISIBLE: i32 = 0x5000_0000;
    const MCI_OPEN: i32 = 0x803;
    const MCI_CLOSE: i32 = 0x804;
    const MCI_PLAY: i32 = 0x806;
    const MCI_STATUS: i32 = 0x814;
    const MCI_WHERE: i32 = 0x843;
    const OPEN_FLAGS: i32 = 0x0200 | 0x1_0000 | 0x2_0000;
    let mut data = vec![0u8; 0xE0];
    put(&mut data, CLIP_NAME as usize, format!("C:\\{name}\0").as_bytes());
    put(&mut data, STATIC as usize, b"Static\0");
    let open = OPEN_PARMS as usize;
    put(&mut data, open + 20, &(WS_CHILD_VISIBLE as u32).to_le_bytes());
    put(&mut data, STATUS_PARMS as usize + 8, &0x4001u32.to_le_bytes());
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["Sleep", "ExitProcess"]),
        ("WINMM.dll", &["mciSendCommandA"]),
        (
            "USER32.dll",
            &["CreateWindowExA", "GetParent", "GetDC"],
        ),
        ("GDI32.dll", &["GetPixel"]),
    ];
    program(imports, &data, |a, l| {
        let send = |a: &mut CodeAssembler, msg: i32, flags: i32, parms: u32| {
            a.push(l.at(parms) as i32)?;
            a.push(flags)?;
            a.push(msg)?;
            a.push(edi)?;
            a.call(l.import(2))
        };
        a.xor(ebx, ebx)?;
        a.xor(edi, edi)?;
        a.mov(dword_ptr(l.at(OPEN_PARMS + 12)), l.at(CLIP_NAME) as i32)?;
        let args = [
            0,
            l.at(STATIC) as i32,
            0,
            WS_POPUP_VISIBLE,
            0,
            0,
            64,
            64,
            0,
            0,
            0,
            0,
        ];
        call(a, l.import(3), &args)?;
        a.mov(esi, eax)?;
        a.mov(dword_ptr(l.at(OPEN_PARMS + 24)), eax)?;
        send(a, MCI_OPEN, OPEN_FLAGS, OPEN_PARMS)?;
        check_eax(a, 0, 0)?;
        a.mov(edi, dword_ptr(l.at(OPEN_PARMS + 4)))?;
        send(a, MCI_STATUS, 0x100, STATUS_PARMS)?;
        check_eax(a, 0, 1)?;
        a.push(dword_ptr(l.at(STATUS_PARMS + 4)))?;
        a.call(l.import(4))?;
        a.cmp(eax, esi)?;
        let mut not_child = a.create_label();
        a.jne(not_child)?;
        a.or(ebx, 1 << 2)?;
        a.set_label(&mut not_child)?;
        a.nop()?;
        send(a, MCI_WHERE, 0x2_0000, WHERE_PARMS)?;
        check_eax(a, 0, 3)?;
        a.mov(eax, dword_ptr(l.at(WHERE_PARMS + 12)))?;
        a.add(eax, dword_ptr(l.at(WHERE_PARMS + 16)))?;
        check_eax(a, 64, 4)?;
        send(a, MCI_PLAY, 0, PLAY_PARMS)?;
        check_eax(a, 0, 5)?;
        for (n, (sleep, bit, red)) in [(100, 6, true), (500, 7, false)].into_iter().enumerate() {
            call(a, l.import(0), &[sleep])?;
            // GetPixel(GetDC(the device's window), 16, 16).
            a.push(16)?;
            a.push(16)?;
            a.push(dword_ptr(l.at(STATUS_PARMS + 4)))?;
            a.call(l.import(5))?;
            a.push(eax)?;
            a.call(l.import(6))?;
            let mut skip = a.create_label();
            if let Some(colors) = exact {
                a.cmp(eax, colors[n] as i32)?;
                a.jne(skip)?;
                a.or(ebx, 1 << bit)?;
                a.set_label(&mut skip)?;
                a.nop()?;
                continue;
            }
            // Red is 0x0000FF-ish, blue 0xFF0000-ish.
            let (hi, lo) = if red { (0, 16) } else { (16, 0) };
            a.mov(ecx, eax)?;
            a.shr(ecx, hi)?;
            a.and(ecx, 0xFF)?;
            a.cmp(ecx, 0xC0)?;
            a.jb(skip)?;
            a.mov(ecx, eax)?;
            a.shr(ecx, lo)?;
            a.and(ecx, 0xFF)?;
            a.cmp(ecx, 0x40)?;
            a.jae(skip)?;
            a.or(ebx, 1 << bit)?;
            a.set_label(&mut skip)?;
            a.nop()?;
        }
        send(a, MCI_CLOSE, 0, CLOSE_PARMS)?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

/// MPEGVideo plays an MPEG-1 file in a child window of the program's,
/// as Windows 98's MCIQTZ does: the frames come at their times.
#[test]
fn mpegvideo_draws_its_frames_in_a_child_window() {
    for core in CORES {
        let files = [
            ("T.EXE", video_program("CLIP.MPG", None)),
            ("CLIP.MPG", clip()),
        ];
        let mut cpu = machine("mpeg", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {:?}", printed(&cpu));
    }
}

/// The frames of `clip` in an AVI file: uncompressed 24-bit pictures,
/// with an index.
fn avi_clip() -> Vec<u8> {
    avi_clip_of(&[[0, 0, 255], [255, 0, 0]], &[])
}

/// An AVI file of 12 frames of 32 by 32, the first 6 of color 0 and
/// the others of color 1, with an index. `colors` are blue, green and
/// red; with a `palette` (of the same order) the pictures are 8-bit and
/// the colors their indexes.
fn avi_clip_of(colors: &[[u8; 3]; 2], palette: &[[u8; 3]]) -> Vec<u8> {
    fn chunk(out: &mut Vec<u8>, id: &[u8], data: &[u8]) {
        out.extend_from_slice(id);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
    }
    let le = |v: u32| v.to_le_bytes();
    let mut strh = vec![0; 56];
    strh[..4].copy_from_slice(b"vids");
    strh[20..24].copy_from_slice(&le(1));
    strh[24..28].copy_from_slice(&le(25));
    strh[32..36].copy_from_slice(&le(12));
    let mut bih = vec![0; 40];
    bih[..4].copy_from_slice(&le(40));
    bih[4..8].copy_from_slice(&le(32));
    bih[8..12].copy_from_slice(&le(32));
    let bits = if palette.is_empty() { 24 } else { 8 };
    bih[12..16].copy_from_slice(&[1, 0, bits, 0]);
    bih[32..36].copy_from_slice(&le(palette.len() as u32));
    for q in palette {
        bih.extend_from_slice(&[q[0], q[1], q[2], 0]);
    }
    let mut strl = b"strl".to_vec();
    chunk(&mut strl, b"strh", &strh);
    chunk(&mut strl, b"strf", &bih);
    let mut hdrl = b"hdrl".to_vec();
    chunk(&mut hdrl, b"avih", &[0; 56]);
    chunk(&mut hdrl, b"LIST", &strl);
    let mut movi = b"movi".to_vec();
    let mut idx1 = Vec::new();
    for n in 0..12 {
        let px: &[u8] = match (palette.is_empty(), n < 6) {
            (true, first) => &colors[usize::from(!first)],
            (false, true) => &[0],
            (false, false) => &[1],
        };
        let frame = px.repeat(32 * 32);
        idx1.extend_from_slice(b"00db");
        idx1.extend_from_slice(&le(0x10));
        idx1.extend_from_slice(&le(movi.len() as u32));
        idx1.extend_from_slice(&le(frame.len() as u32));
        chunk(&mut movi, b"00db", &frame);
    }
    let mut body = b"AVI ".to_vec();
    chunk(&mut body, b"LIST", &hdrl);
    chunk(&mut body, b"LIST", &movi);
    chunk(&mut body, b"idx1", &idx1);
    let mut out = Vec::new();
    chunk(&mut out, b"RIFF", &body);
    out
}

/// An indexed AVI of one 8-by-4 Video 1 frame, red on the left and
/// green on the right, with one solid block of each RGB555 color.
fn rgb555_avi() -> Vec<u8> {
    fn chunk(tag: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
        let mut out = tag.to_vec();
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(bytes);
        out
    }

    let mut avih = [0; 56];
    put(&mut avih, 0, &100_000u32.to_le_bytes());
    put(&mut avih, 12, &16u32.to_le_bytes());
    put(&mut avih, 16, &1u32.to_le_bytes());
    put(&mut avih, 24, &1u32.to_le_bytes());
    put(&mut avih, 32, &8u32.to_le_bytes());
    put(&mut avih, 36, &4u32.to_le_bytes());
    let mut strh = [0; 56];
    put(&mut strh, 0, b"vidsMSVC");
    put(&mut strh, 20, &1u32.to_le_bytes());
    put(&mut strh, 24, &10u32.to_le_bytes());
    put(&mut strh, 32, &1u32.to_le_bytes());
    let mut format = [0; 40];
    put(&mut format, 0, &40u32.to_le_bytes());
    put(&mut format, 4, &8u32.to_le_bytes());
    put(&mut format, 8, &4u32.to_le_bytes());
    put(&mut format, 12, &[1, 0, 16, 0]);
    put(&mut format, 16, b"CRAM");
    put(&mut format, 20, &64u32.to_le_bytes());
    let mut strl = b"strl".to_vec();
    strl.extend(chunk(b"strh", &strh));
    strl.extend(chunk(b"strf", &format));
    let mut hdrl = b"hdrl".to_vec();
    hdrl.extend(chunk(b"avih", &avih));
    hdrl.extend(chunk(b"LIST", &strl));
    let mut movi = b"movi".to_vec();
    movi.extend(chunk(b"00dc", &[0x00, 0xFC, 0xE0, 0x83, 0, 0]));
    let idx = *b"00dc\x10\0\0\0\x04\0\0\0\x06\0\0\0";
    let mut body = b"AVI ".to_vec();
    body.extend(chunk(b"LIST", &hdrl));
    body.extend(chunk(b"LIST", &movi));
    body.extend(chunk(b"idx1", &idx));
    chunk(b"RIFF", &body)
}

/// Windows 98 SE's AVIFile gives 16-bit CRAM as RGB555 when the format
/// pointer is null. An explicit 24-bit request still converts it.
#[test]
fn avifile_defaults_to_rgb555_for_16_bit_video_one() {
    const STREAM: u32 = 12;
    const WANTED: u32 = 16;
    let mut data = [0; 56];
    put(&mut data, 0, b"CLIP.AVI\0");
    put(&mut data, WANTED as usize, &40u32.to_le_bytes());
    put(&mut data, 20, &8u32.to_le_bytes());
    put(&mut data, 24, &4u32.to_le_bytes());
    put(&mut data, 28, &[1, 0, 24, 0]);
    let exe = program(
        &[
            ("KERNEL32.dll", &["ExitProcess"]),
            (
                "AVIFIL32.dll",
                &[
                    "AVIFileInit",
                    "AVIStreamOpenFromFileA",
                    "AVIStreamGetFrameOpen",
                    "AVIStreamGetFrame",
                    "AVIStreamGetFrameClose",
                    "AVIStreamRelease",
                    "AVIFileExit",
                ],
            ),
        ],
        &data,
        |a, l| {
            let open_failed = a.create_label();
            let wrong_default = a.create_label();
            let wrong_explicit = a.create_label();
            a.call(l.import(1))?;
            call(
                a,
                l.import(2),
                &[l.at(STREAM) as i32, l.at(0) as i32, 0x7364_6976, 0, 0, 0],
            )?;
            a.test(eax, eax)?;
            a.jne(open_failed)?;
            for (wanted, depth, failed) in [
                (0, 16, wrong_default),
                (l.at(WANTED) as i32, 24, wrong_explicit),
            ] {
                a.push(wanted)?;
                a.push(dword_ptr(l.at(STREAM)))?;
                a.call(l.import(3))?;
                a.test(eax, eax)?;
                a.je(failed)?;
                a.mov(esi, eax)?;
                a.push(0)?;
                a.push(eax)?;
                a.call(l.import(4))?;
                a.test(eax, eax)?;
                a.je(failed)?;
                a.cmp(word_ptr(eax + 14), depth)?;
                a.jne(failed)?;
                a.cmp(dword_ptr(eax + 16), 0)?;
                a.jne(failed)?;
                if depth == 16 {
                    a.cmp(word_ptr(eax + 40), 0x7C00)?;
                    a.jne(failed)?;
                    a.cmp(word_ptr(eax + 48), 0x03E0)?;
                    a.jne(failed)?;
                } else {
                    // The RGB555 colors occupy the top five bits of
                    // each channel in the explicit 24-bit output.
                    a.mov(ecx, dword_ptr(eax + 40))?;
                    a.and(ecx, 0x00F8_F8F8)?;
                    a.cmp(ecx, 0x00F8_0000)?;
                    a.jne(failed)?;
                    a.mov(ecx, dword_ptr(eax + 52))?;
                    a.and(ecx, 0x00F8_F8F8)?;
                    a.cmp(ecx, 0x0000_F800)?;
                    a.jne(failed)?;
                }
                a.push(esi)?;
                a.call(l.import(5))?;
            }
            a.push(dword_ptr(l.at(STREAM)))?;
            a.call(l.import(6))?;
            a.call(l.import(7))?;
            call(a, l.import(0), &[0])?;
            for (mut label, exit) in [(open_failed, 1), (wrong_default, 2), (wrong_explicit, 3)] {
                a.set_label(&mut label)?;
                call(a, l.import(0), &[exit])?;
            }
            a.int3()
        },
    );
    for core in CORES {
        let files = [("T.EXE", exe.clone()), ("CLIP.AVI", rgb555_avi())];
        let mut cpu = machine("avi-rgb555", core, &files, |_| {});
        run_to_exit(&mut cpu, 1_000, |_| {});
        assert_eq!(cpu.errorlevel, 0, "{core:?}: {:?}", printed(&cpu));
    }
}

/// A file with the .AVI extension opens on AVIVideo, which plays it as
/// MPEGVideo plays an MPEG-1 file.
#[test]
fn avivideo_draws_its_frames_in_a_child_window() {
    for core in CORES {
        let files = [
            ("T.EXE", video_program("CLIP.AVI", None)),
            ("CLIP.AVI", avi_clip()),
        ];
        let mut cpu = machine("avi", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {:?}", printed(&cpu));
    }
}

/// A video codec for `TEST`, whose frames are 32 by 32 pixels of 24 bits,
/// uncompressed. It opens in ICMODE_DECOMPRESS alone, prefers to give
/// pictures of another size with the rows from the top, and takes the
/// film's own size as well.
fn film_codec_dll() -> Vec<u8> {
    driver_dll("TESTVID.DRV", "DriverProc", |a, _| {
        let [mut open, mut format, mut query, mut decompress] = [(); 4].map(|_| a.create_label());
        let [mut one, mut zero, mut refuse] = [(); 3].map(|_| a.create_label());
        // DriverProc(id, driver, message, p1, p2).
        let p1 = dword_ptr(esp + 16);
        let p2 = dword_ptr(esp + 20);
        a.mov(eax, dword_ptr(esp + 12))?;
        a.cmp(eax, 3)?;
        a.je(open)?;
        a.cmp(eax, 6)?;
        a.jbe(one)?;
        for (message, code) in [
            (0x400A, format),
            (0x400B, query),
            (0x400C, zero),
            (0x400D, decompress),
            (0x400E, zero),
        ] {
            a.cmp(eax, message)?;
            a.je(code)?;
        }
        a.set_label(&mut refuse)?;
        a.mov(eax, -1)?;
        a.ret_1(20)?;
        a.set_label(&mut one)?;
        a.mov(eax, 1)?;
        a.ret_1(20)?;
        a.set_label(&mut zero)?;
        a.xor(eax, eax)?;
        a.ret_1(20)?;
        // DRV_OPEN: with an ICOPEN, its mode has to be ICMODE_DECOMPRESS.
        a.set_label(&mut open)?;
        a.mov(ecx, p2)?;
        a.jecxz(one)?;
        a.cmp(dword_ptr(ecx + 16), 2)?;
        a.jne(zero)?;
        a.jmp(one)?;
        // ICM_DECOMPRESS_GET_FORMAT.
        a.set_label(&mut format)?;
        a.mov(ecx, p2)?;
        a.jecxz(zero)?;
        a.mov(dword_ptr(ecx + 4), 64)?;
        a.mov(dword_ptr(ecx + 8), -64)?;
        a.jmp(zero)?;
        // ICM_DECOMPRESS_QUERY, with or without a format for the picture.
        a.set_label(&mut query)?;
        a.mov(ecx, p1)?;
        a.cmp(dword_ptr(ecx + 16), u32::from_le_bytes(*b"TEST") as i32)?;
        a.jne(refuse)?;
        a.mov(ecx, p2)?;
        a.jecxz(zero)?;
        for (at, value) in [(4i32, 32), (8, 32), (16, 0)] {
            a.cmp(dword_ptr(ecx + at), value)?;
            a.jne(refuse)?;
        }
        a.cmp(word_ptr(ecx + 14), 24)?;
        a.jne(refuse)?;
        a.jmp(zero)?;
        // ICM_DECOMPRESS: the ICDECOMPRESS has the frame and the picture.
        a.set_label(&mut decompress)?;
        a.mov(edx, p1)?;
        a.push(esi)?;
        a.push(edi)?;
        a.mov(esi, dword_ptr(edx + 8))?;
        a.mov(edi, dword_ptr(edx + 16))?;
        a.mov(ecx, 32 * 32 * 3)?;
        a.rep().movsb()?;
        a.pop(edi)?;
        a.pop(esi)?;
        a.jmp(zero)
    })
}

/// AVIVideo plays a film of a codec that SYSTEM.INI names, as Mayday:
/// Conflict Earth's intro needs of pvez32.drv: it asks the codecs in
/// ICMODE_DECOMPRESS when none takes the film in ICMODE_FASTDECOMPRESS,
/// as Windows 98 SE's MCIAVI does (fixtures/probe-vfw-installed-codec),
/// and asks for the pictures in the film's size.
#[test]
fn avivideo_plays_a_film_of_an_installed_codec() {
    let ini = b"[drivers32]\r\nvidc.test=testvid.drv\r\n";
    let mut film = avi_clip();
    // The stream header's fccHandler, and the format's biCompression.
    for (chunk, at) in [(b"strh", 12), (b"strf", 24)] {
        let start = film.windows(4).position(|w| w == chunk).unwrap();
        put(&mut film, start + at, b"TEST");
    }
    for core in CORES {
        let files = [
            ("T.EXE", video_program("CLIP.AVI", None)),
            ("CLIP.AVI", film.clone()),
            ("TESTVID.DRV", film_codec_dll()),
            ("WINDOWS/SYSTEM.INI", ini.to_vec()),
        ];
        let mut cpu = machine("avicodec", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {:?}", printed(&cpu));
    }
}

/// OpenDriver tells a DLL whose DriverProc refuses DRV_OPEN that it is
/// disabled and freed, both with the id 0, before the DLL goes, as
/// Windows 98 SE does (fixtures/probe-vfw-installed-codec). REFUSE.DRV
/// writes the messages from DRV_OPEN on, each with its id, to where
/// DRV_OPEN's second parameter points.
#[test]
fn open_driver_frees_a_dll_that_refuses_to_open() {
    const NAME: u32 = 0x00;
    const ANSI_NAME: u32 = 0x20;
    const LOG: u32 = 0x40;
    let dll = driver_dll("REFUSE.DRV", "DriverProc", |a, log| {
        let [mut message, mut done] = [(); 2].map(|_| a.create_label());
        a.mov(eax, dword_ptr(esp + 12))?;
        a.cmp(eax, 3)?;
        a.jne(message)?;
        a.mov(ecx, dword_ptr(esp + 20))?;
        a.mov(dword_ptr(log), ecx)?;
        a.set_label(&mut message)?;
        a.mov(ecx, dword_ptr(log))?;
        a.jecxz(done)?;
        a.mov(dword_ptr(ecx), eax)?;
        a.mov(edx, dword_ptr(esp + 4))?;
        a.mov(dword_ptr(ecx + 4), edx)?;
        a.add(dword_ptr(log), 8)?;
        a.set_label(&mut done)?;
        // 0 to DRV_OPEN, and 1 to the others.
        a.xor(edx, edx)?;
        a.cmp(eax, 3)?;
        a.setne(dl)?;
        a.mov(eax, edx)?;
        a.ret_1(20)
    });
    let mut data = vec![0u8; 0x80];
    put(&mut data, NAME as usize, &wide("REFUSE.DRV"));
    put(&mut data, ANSI_NAME as usize, b"REFUSE.DRV\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess", "GetModuleHandleA"]),
        ("WINMM.dll", &["OpenDriver"]),
    ];
    let exe = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(2), &[l.at(NAME) as i32, 0, l.at(LOG) as i32])?;
        check_eax(a, 0, 0)?;
        // DRV_OPEN, DRV_DISABLE and DRV_FREE, and nothing after them.
        let words = [(0, 3), (8, 5), (12, 0), (16, 6), (20, 0), (24, 0)];
        for (bit, (at, value)) in words.into_iter().enumerate() {
            a.mov(eax, dword_ptr(l.at(LOG + at)))?;
            check_eax(a, value, bit as u32 + 1)?;
        }
        call(a, l.import(1), &[l.at(ANSI_NAME) as i32])?;
        check_eax(a, 0, 7)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    for core in CORES {
        let files = [("T.EXE", exe.clone()), ("REFUSE.DRV", dll.clone())];
        let mut cpu = machine("refuse", core, &files, |_| {});
        run_to_exit(&mut cpu, 1_000, |_| {});
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {:?}", printed(&cpu));
    }
}

/// The last error of a driver that can't be opened, as Windows 98 SE
/// leaves it (fixtures/probe-vfw-installed-codec): 2 when its file isn't
/// there, 127 when the DLL has no DriverProc, and as it was when the
/// DriverProc refuses. IDS.DRV takes DRV_OPEN with the id 3, which the
/// first driver a program opens has there, and refuses the second one's 4.
#[test]
fn open_driver_leaves_why_it_failed() {
    const GONE: u32 = 0x00;
    const NO_PROC: u32 = 0x20;
    let dll = driver_dll("NOPROC.DRV", "Other", |a, _| a.ret());
    const IDS: u32 = 0x40;
    let ids = driver_dll("IDS.DRV", "DriverProc", |a, _| {
        let mut done = a.create_label();
        a.mov(eax, 1)?;
        a.cmp(dword_ptr(esp + 12), 3)?;
        a.jne(done)?;
        a.cmp(dword_ptr(esp + 4), 3)?;
        a.sete(al)?;
        a.set_label(&mut done)?;
        a.ret_1(20)
    });
    let mut data = vec![0u8; 0x60];
    put(&mut data, IDS as usize, &wide("IDS.DRV"));
    put(&mut data, GONE as usize, &wide("GONE.DRV"));
    put(&mut data, NO_PROC as usize, &wide("NOPROC.DRV"));
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &["ExitProcess", "GetLastError", "SetLastError"],
        ),
        ("WINMM.dll", &["OpenDriver"]),
    ];
    let exe = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        for (name, error, bit) in [(GONE, 2, 0), (NO_PROC, 127, 2)] {
            call(a, l.import(2), &[0])?;
            call(a, l.import(3), &[l.at(name) as i32, 0, 0])?;
            check_eax(a, 0, bit)?;
            a.call(l.import(1))?;
            check_eax(a, error, bit + 1)?;
        }
        call(a, l.import(3), &[l.at(IDS) as i32, 0, 0])?;
        // 0 for a handle.
        a.cmp(eax, 1)?;
        a.sbb(eax, eax)?;
        check_eax(a, 0, 4)?;
        call(a, l.import(2), &[0])?;
        call(a, l.import(3), &[l.at(IDS) as i32, 0, 0])?;
        check_eax(a, 0, 5)?;
        a.call(l.import(1))?;
        check_eax(a, 0, 6)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let files = [("T.EXE", exe), ("NOPROC.DRV", dll), ("IDS.DRV", ids)];
    let mut cpu = machine("driver_errors", CoreMode::Normal, &files, |_| {});
    run_to_exit(&mut cpu, 1_000, |_| {});
    assert_eq!(cpu.errorlevel, 0x7F, "{:?}", printed(&cpu));
}

/// A short AVI with a mark at its end, as Sting opens one. The guest
/// checks the native time format, the posted message, and whether an
/// existing mark can be replaced, cancelled or fired again.
fn avi_signal_program() -> Vec<u8> {
    const SIGNAL: u32 = 0xE0;
    const MESSAGE: u32 = 0xF0;
    const WINDOW: u32 = 0x110;
    const ID: u32 = 0x114;
    const MCI_SEEK: i32 = 0x807;
    const MCI_SEEK_TO_START: i32 = 0x100;
    const MCI_STATUS_POSITION: i32 = 2;
    const MCI_STATUS_MODE: i32 = 4;
    const MCI_MODE_PLAY: i32 = 0x20E;
    const MCI_SIGNAL: i32 = 0x875;
    const MM_MCISIGNAL: i32 = 0x3CB;
    let mut data = vec![0u8; 0x118];
    put(&mut data, CLIP_NAME as usize, b"C:\\CLIP.AVI\0");
    put(&mut data, STATIC as usize, b"Static\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["Sleep", "ExitProcess"]),
        ("WINMM.dll", &["mciSendCommandA"]),
        ("USER32.dll", &["CreateWindowExA", "PeekMessageA", "GetMessageA"]),
    ];
    program(imports, &data, |a, l| {
        let send = |a: &mut CodeAssembler, msg, flags, parms| {
            a.push(l.at(parms) as i32)?;
            a.push(flags)?;
            a.push(msg)?;
            a.push(dword_ptr(l.at(ID)))?;
            a.call(l.import(2))
        };
        let status = |a: &mut CodeAssembler, item| {
            a.mov(dword_ptr(l.at(STATUS_PARMS + 8)), item)?;
            send(a, 0x814, 0x100, STATUS_PARMS)?;
            a.mov(eax, dword_ptr(l.at(STATUS_PARMS + 4)))
        };
        let expect = |a: &mut CodeAssembler, value, code| {
            let mut ok = a.create_label();
            a.cmp(eax, value)?;
            a.je(ok)?;
            call(a, l.import(1), &[code])?;
            a.set_label(&mut ok)?;
            a.nop()
        };
        let mark = |a: &mut CodeAssembler, flags, position, user| {
            a.mov(dword_ptr(l.at(SIGNAL + 4)), position)?;
            a.mov(dword_ptr(l.at(SIGNAL + 12)), user)?;
            send(a, MCI_SIGNAL, flags, SIGNAL)
        };
        let peek_signal = |a: &mut CodeAssembler| {
            a.push(1)?;
            a.push(MM_MCISIGNAL)?;
            a.push(MM_MCISIGNAL)?;
            a.push(dword_ptr(l.at(WINDOW)))?;
            a.push(l.at(MESSAGE) as i32)?;
            a.call(l.import(4))
        };
        let play = |a: &mut CodeAssembler, code| {
            send(a, 0x806, 2, PLAY_PARMS)?;
            expect(a, 0, code)?;
            call(a, l.import(0), &[60])?;
            peek_signal(a)
        };
        call(
            a,
            l.import(3),
            &[0, l.at(STATIC) as i32, 0, i32::MIN, 0, 0, 1, 1, 0, 0, 0, 0],
        )?;
        a.mov(dword_ptr(l.at(WINDOW)), eax)?;
        a.mov(dword_ptr(l.at(SIGNAL)), eax)?;
        a.mov(dword_ptr(l.at(OPEN_PARMS + 12)), l.at(CLIP_NAME) as i32)?;
        send(a, 0x803, 0x200, OPEN_PARMS)?;
        expect(a, 0, 1)?;
        a.mov(eax, dword_ptr(l.at(OPEN_PARMS + 4)))?;
        a.mov(dword_ptr(l.at(ID)), eax)?;
        status(a, 6)?;
        expect(a, 3, 2)?;
        status(a, 1)?;
        expect(a, 12, 3)?;
        mark(a, 0x5_0000, 12, 0xCAFE)?;
        expect(a, 0, 4)?;
        play(a, 5)?;
        expect(a, 1, 6)?;
        a.mov(eax, dword_ptr(l.at(MESSAGE + 8)))?;
        a.sub(eax, dword_ptr(l.at(ID)))?;
        expect(a, 0, 7)?;
        a.mov(eax, dword_ptr(l.at(MESSAGE + 12)))?;
        expect(a, 0xCAFE, 8)?;

        // Seeking back before a delivered mark makes it fire again.
        // The user value still owns the slot until cancellation.
        send(a, MCI_SEEK, MCI_SEEK_TO_START, CLOSE_PARMS)?;
        expect(a, 0, 9)?;
        play(a, 10)?;
        expect(a, 1, 11)?;
        a.mov(eax, dword_ptr(l.at(MESSAGE + 12)))?;
        expect(a, 0xCAFE, 44)?;
        mark(a, 0x5_0000, 6, 0x1234)?;
        expect(a, 0x1_0200, 12)?;
        mark(a, 0xC_0000, 0, 0x1234)?;
        expect(a, 302, 13)?;
        mark(a, 0xC_0000, 0, 0xCAFE)?;
        expect(a, 0, 14)?;

        // A mark can be expressed in milliseconds and can return its
        // position rather than the application-supplied value.
        send(a, MCI_SEEK, MCI_SEEK_TO_START, CLOSE_PARMS)?;
        expect(a, 0, 15)?;
        a.mov(dword_ptr(l.at(STATUS_PARMS + 4)), 0)?;
        send(a, 0x80D, 0x400, STATUS_PARMS)?;
        expect(a, 0, 16)?;
        mark(a, 0x11_0000, 200, 0)?;
        expect(a, 0, 17)?;
        play(a, 18)?;
        expect(a, 1, 19)?;
        a.mov(eax, dword_ptr(l.at(MESSAGE + 12)))?;
        expect(a, 200, 20)?;

        // Replacing a mark with the same user value is allowed. Cancel
        // it before play and verify no message is posted.
        send(a, MCI_SEEK, MCI_SEEK_TO_START, CLOSE_PARMS)?;
        expect(a, 0, 21)?;
        mark(a, 0x11_0000, 400, 0)?;
        expect(a, 0, 22)?;
        mark(a, 0x8_0000, 0, 0)?;
        expect(a, 0, 23)?;
        play(a, 24)?;
        expect(a, 0, 25)?;

        // Let the pending playback deadline pass while paused. The
        // silent AVI cannot rely on audio callbacks to wake it up, and
        // the untimed message wait cannot supply another deadline.
        send(a, MCI_SEEK, MCI_SEEK_TO_START, CLOSE_PARMS)?;
        expect(a, 0, 26)?;
        mark(a, 0x5_0000, 400, 0xBEEF)?;
        expect(a, 0, 27)?;
        send(a, 0x806, 0, PLAY_PARMS)?;
        expect(a, 0, 28)?;
        call(a, l.import(0), &[60])?;
        send(a, 0x809, 0, CLOSE_PARMS)?;
        expect(a, 0, 29)?;
        call(a, l.import(0), &[600])?;
        send(a, 0x855, 0, CLOSE_PARMS)?;
        expect(a, 0, 30)?;
        a.push(MM_MCISIGNAL)?;
        a.push(MM_MCISIGNAL)?;
        a.push(dword_ptr(l.at(WINDOW)))?;
        a.push(l.at(MESSAGE) as i32)?;
        a.call(l.import(5))?;
        expect(a, 1, 31)?;
        a.mov(eax, dword_ptr(l.at(MESSAGE + 12)))?;
        expect(a, 0xBEEF, 32)?;

        // Registration behind the active playhead skips this pass.
        // It still delivers after seeking back before the mark.
        mark(a, 0xC_0000, 0, 0xBEEF)?;
        expect(a, 0, 33)?;
        send(a, MCI_SEEK, MCI_SEEK_TO_START, CLOSE_PARMS)?;
        expect(a, 0, 34)?;
        send(a, 0x806, 0, PLAY_PARMS)?;
        expect(a, 0, 35)?;
        call(a, l.import(0), &[220])?;
        status(a, MCI_STATUS_MODE)?;
        expect(a, MCI_MODE_PLAY, 42)?;
        status(a, MCI_STATUS_POSITION)?;
        let mut past_mark = a.create_label();
        a.cmp(eax, 100)?;
        a.ja(past_mark)?;
        call(a, l.import(1), &[43])?;
        a.set_label(&mut past_mark)?;
        a.nop()?;
        mark(a, 0x5_0000, 100, 0xCAFE)?;
        expect(a, 0, 36)?;
        call(a, l.import(0), &[400])?;
        peek_signal(a)?;
        expect(a, 0, 37)?;
        send(a, MCI_SEEK, MCI_SEEK_TO_START, CLOSE_PARMS)?;
        expect(a, 0, 38)?;
        play(a, 39)?;
        expect(a, 1, 40)?;
        a.mov(eax, dword_ptr(l.at(MESSAGE + 12)))?;
        expect(a, 0xCAFE, 45)?;

        send(a, 0x804, 0, CLOSE_PARMS)?;
        expect(a, 0, 41)?;
        call(a, l.import(1), &[0])?;
        a.int3()
    })
}

#[test]
fn avivideo_posts_and_cancels_position_marks() {
    for core in CORES {
        let files = [("T.EXE", avi_signal_program()), ("CLIP.AVI", avi_clip())];
        let mut cpu = machine("avi-signal", core, &files, |_| {});
        run_to_exit(&mut cpu, 80_000, |_| {});
        assert_eq!(cpu.errorlevel, 0, "{core:?}: {:?}", printed(&cpu));
    }
}

/// On a desktop of 256 colours, AVIVideo realizes a palette for the
/// movie in the window before it draws, as MCIAVI's DrawDib does: an
/// 8-bit movie's own colors, and the halftone palette for one of more
/// bits. The program's window is the foreground one, so the colors go
/// into the system palette and GetPixel gives them as they are, though
/// none of them is a static color. Without the palette each pixel would
/// be the nearest static color.
#[test]
fn avivideo_realizes_the_movies_palette_on_a_256_colour_desktop() {
    // Blue, green and red: (200, 100, 50) and (30, 160, 90) in RGB.
    let own = [[50, 100, 200], [90, 160, 30]];
    // Colors of the halftone palette's cube, which has steps of 51.
    let cube = [[51, 102, 204], [204, 153, 0]];
    let colorref = |q: [u8; 3]| u32::from_le_bytes([q[2], q[1], q[0], 0]);
    let movies = [
        ("eight", avi_clip_of(&[[0; 3]; 2], &own), own),
        ("true", avi_clip_of(&cube, &[]), cube),
    ];
    for (test, avi, colors) in movies {
        let exact = Some(colors.map(colorref));
        let files = [
            ("T.EXE", video_program("CLIP.AVI", exact)),
            ("CLIP.AVI", avi),
        ];
        let mut cpu = machine(test, CoreMode::Normal, &files, |cpu| {
            cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
        });
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 0xFF, "{test}: {:?}", printed(&cpu));
    }
}

/// On a desktop of 256 colours, AVIVideo draws a movie of more than 8
/// bits as MCIAVI's DrawDib does: dithered to the halftone palette. A
/// grey of 128, between the halftone cube's greys of 102 and 153, comes
/// out as a pattern of both in the four pixels from (16, 16). Drawn by
/// StretchDIBits, which doesn't dither, every pixel would be one grey
/// of the palette. The program exits with bit 0 set for a pixel of 102,
/// bit 1 for one of 153 and bit 2 for one of another colour.
#[test]
fn avivideo_dithers_a_true_colour_movie_on_a_256_colour_desktop() {
    const WS_POPUP_VISIBLE: i32 = 0x9000_0000_u32 as i32;
    const WS_CHILD_VISIBLE: i32 = 0x5000_0000;
    const MCI_OPEN: i32 = 0x803;
    const MCI_PLAY: i32 = 0x806;
    const MCI_STATUS: i32 = 0x814;
    const MCI_STATUS_ITEM: i32 = 0x100;
    const OPEN_FLAGS: i32 = 0x0200 | 0x1_0000 | 0x2_0000;
    let mut data = vec![0u8; 0xE0];
    put(&mut data, CLIP_NAME as usize, b"C:\\CLIP.AVI\0");
    put(&mut data, STATIC as usize, b"Static\0");
    let open = OPEN_PARMS as usize;
    put(
        &mut data,
        open + 20,
        &(WS_CHILD_VISIBLE as u32).to_le_bytes(),
    );
    put(
        &mut data,
        STATUS_PARMS as usize + 8,
        &0x4001u32.to_le_bytes(),
    );
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["Sleep", "ExitProcess"]),
        ("WINMM.dll", &["mciSendCommandA"]),
        ("USER32.dll", &["CreateWindowExA", "GetDC"]),
        ("GDI32.dll", &["GetPixel"]),
    ];
    let exe = program(imports, &data, |a, l| {
        let send = |a: &mut CodeAssembler, msg: i32, flags: i32, parms: u32| {
            a.push(l.at(parms) as i32)?;
            a.push(flags)?;
            a.push(msg)?;
            a.push(edi)?;
            a.call(l.import(2))
        };
        a.xor(ebx, ebx)?;
        a.xor(edi, edi)?;
        a.mov(dword_ptr(l.at(OPEN_PARMS + 12)), l.at(CLIP_NAME) as i32)?;
        let args = [
            0,
            l.at(STATIC) as i32,
            0,
            WS_POPUP_VISIBLE,
            0,
            0,
            64,
            64,
            0,
            0,
            0,
            0,
        ];
        call(a, l.import(3), &args)?;
        a.mov(dword_ptr(l.at(OPEN_PARMS + 24)), eax)?;
        send(a, MCI_OPEN, OPEN_FLAGS, OPEN_PARMS)?;
        a.mov(edi, dword_ptr(l.at(OPEN_PARMS + 4)))?;
        send(a, MCI_PLAY, 0, PLAY_PARMS)?;
        call(a, l.import(0), &[100])?;
        send(a, MCI_STATUS, MCI_STATUS_ITEM, STATUS_PARMS)?;
        a.push(dword_ptr(l.at(STATUS_PARMS + 4)))?;
        a.call(l.import(4))?;
        a.mov(ebp, eax)?;
        for (x, y) in [(16, 16), (17, 16), (16, 17), (17, 17)] {
            a.push(y)?;
            a.push(x)?;
            a.push(ebp)?;
            a.call(l.import(5))?;
            let mut other = a.create_label();
            let mut high = a.create_label();
            let mut next = a.create_label();
            a.cmp(eax, 0x66_6666)?;
            a.jne(high)?;
            a.or(ebx, 1)?;
            a.jmp(next)?;
            a.set_label(&mut high)?;
            a.cmp(eax, 0x99_9999)?;
            a.jne(other)?;
            a.or(ebx, 2)?;
            a.jmp(next)?;
            a.set_label(&mut other)?;
            a.or(ebx, 4)?;
            a.set_label(&mut next)?;
            a.nop()?;
        }
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    });
    let files = [
        ("T.EXE", exe),
        ("CLIP.AVI", avi_clip_of(&[[128; 3]; 2], &[])),
    ];
    let mut cpu = machine("dither", CoreMode::Normal, &files, |cpu| {
        cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    });
    run_to_exit(&mut cpu, 20_000, |_| {});
    assert_eq!(cpu.errorlevel, 0b011, "{:?}", printed(&cpu));
}

/// On a desktop of 256 colours, MCI_REALIZE realizes the movie's palette
/// in its window at once, before a frame is drawn. The program realizes
/// a palette of its own first, which takes every free entry of the
/// system palette. A normal MCI_REALIZE makes the movie's palette the
/// foreground one, which takes them back, so the system palette's entry
/// 10 is the movie's first color. MCI_DGV_REALIZE_BKGD realizes it in
/// the background, where no entry is free, and the entry keeps the
/// program's color. A full-screen play (MCI_PLAY with
/// MCI_MCIAVI_PLAY_FULLSCREEN, waited for) takes them back as the normal
/// MCI_REALIZE does: it has the screen to itself, though the window it
/// covers the screen with isn't the foreground window. The program then
/// ends without MCI_CLOSE, and its device closes after its GDI objects
/// went.
#[test]
fn avivideo_realize_takes_the_foreground_or_the_background() {
    const WS_POPUP_VISIBLE: i32 = 0x9000_0000_u32 as i32;
    const MCI_OPEN: i32 = 0x803;
    const MCI_PLAY: i32 = 0x806;
    const MCI_REALIZE: i32 = 0x840;
    const MCI_WAIT: i32 = 0x2;
    const MCI_MCIAVI_PLAY_FULLSCREEN: i32 = 0x0200_0000;
    const OPEN_FLAGS: i32 = 0x0200 | 0x1_0000 | 0x2_0000;
    const GENERIC_PARMS: u32 = 0xC0;
    const ENTRY: u32 = 0xD0;
    const LOGPALETTE: u32 = 0x100;
    // Blue, green and red: (200, 100, 50) in RGB first.
    let own = [[50, 100, 200], [90, 160, 30]];
    let mut data = vec![0u8; LOGPALETTE as usize + 4 + 236 * 4];
    put(&mut data, CLIP_NAME as usize, b"C:\\CLIP.AVI\0");
    put(&mut data, STATIC as usize, b"Static\0");
    put(
        &mut data,
        OPEN_PARMS as usize + 20,
        &0x5000_0000u32.to_le_bytes(),
    );
    // The program's palette: 236 colors of red 1, green 2 and blue 0 to
    // 235, none of them a static color.
    put(&mut data, LOGPALETTE as usize, &[0, 3, 236, 0]);
    for i in 0..236 {
        put(
            &mut data,
            LOGPALETTE as usize + 4 + i * 4,
            &[1, 2, i as u8, 0],
        );
    }
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("WINMM.dll", &["mciSendCommandA"]),
        ("USER32.dll", &["CreateWindowExA", "GetDC"]),
        (
            "GDI32.dll",
            &[
                "CreatePalette",
                "SelectPalette",
                "RealizePalette",
                "GetSystemPaletteEntries",
            ],
        ),
    ];
    let movie = 200 | 100 << 8 | 50 << 16;
    let full_screen = MCI_MCIAVI_PLAY_FULLSCREEN | MCI_WAIT;
    let cases = [
        ("realize_normal", MCI_REALIZE, 0x1_0000, movie),
        ("realize_background", MCI_REALIZE, 0x2_0000, 0x0201),
        ("full_screen_play", MCI_PLAY, full_screen, movie),
    ];
    for (test, msg, flags, entry) in cases {
        let exe = program(imports, &data, |a, l| {
            a.xor(ebx, ebx)?;
            a.mov(dword_ptr(l.at(OPEN_PARMS + 12)), l.at(CLIP_NAME) as i32)?;
            let args = [
                0,
                l.at(STATIC) as i32,
                0,
                WS_POPUP_VISIBLE,
                0,
                0,
                64,
                64,
                0,
                0,
                0,
                0,
            ];
            call(a, l.import(2), &args)?;
            a.mov(dword_ptr(l.at(OPEN_PARMS + 24)), eax)?;
            a.push(eax)?;
            a.call(l.import(3))?;
            a.mov(ebp, eax)?;
            call(a, l.import(4), &[l.at(LOGPALETTE) as i32])?;
            a.push(0)?;
            a.push(eax)?;
            a.push(ebp)?;
            a.call(l.import(5))?;
            a.push(ebp)?;
            a.call(l.import(6))?;
            let open = [0, MCI_OPEN, OPEN_FLAGS, l.at(OPEN_PARMS) as i32];
            call(a, l.import(1), &open)?;
            check_eax(a, 0, 0)?;
            a.push(l.at(GENERIC_PARMS) as i32)?;
            a.push(flags)?;
            a.push(msg)?;
            a.push(dword_ptr(l.at(OPEN_PARMS + 4)))?;
            a.call(l.import(1))?;
            check_eax(a, 0, 1)?;
            a.push(l.at(ENTRY) as i32)?;
            a.push(1)?;
            a.push(10)?;
            a.push(ebp)?;
            a.call(l.import(7))?;
            a.mov(eax, dword_ptr(l.at(ENTRY)))?;
            check_eax(a, entry, 2)?;
            a.push(ebx)?;
            a.call(l.import(0))?;
            a.int3()
        });
        let files = [
            ("T.EXE", exe),
            ("CLIP.AVI", avi_clip_of(&[[0; 3]; 2], &own)),
        ];
        let mut cpu = machine(test, CoreMode::Normal, &files, |cpu| {
            cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
        });
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 0b111, "{test}: {:?}", printed(&cpu));
    }
}

/// The program of `video_plays_in_its_window_or_over_the_screen`: the
/// command strings Nocturne sends for its opening movie, then plays
/// that cover the screen, through mciSendStringA and mciSendCommandA. It
/// exits with 0, or with the number of the first check that failed.
fn full_screen_program(name: &str) -> Vec<u8> {
    const WS_POPUP_VISIBLE: i32 = 0x9000_0000_u32 as i32;
    const MCI_PLAY: i32 = 0x806;
    const MCI_STATUS: i32 = 0x814;
    const MCI_FROM: i32 = 0x4;
    const MCI_STATUS_ITEM: i32 = 0x100;
    const MCI_MCIAVI_PLAY_FULLSCREEN: i32 = 0x0200_0000;
    // The variables: half the screen's width and height, the program's
    // window, the device's id and window, the window that covers the
    // screen, MCI_STATUS_PARMS, MCI_PLAY_PARMS (from 0), the answer of a
    // command string, and the open command.
    const CX: u32 = 0x00;
    const CY: u32 = 0x04;
    const POPUP: u32 = 0x08;
    const ID: u32 = 0x0C;
    const CHILD: u32 = 0x10;
    const COVER: u32 = 0x14;
    const STATUS_PARMS: u32 = 0x40;
    const PLAY_PARMS: u32 = 0x60;
    const ANSWER: u32 = 0x80;
    const OPEN: u32 = 0xC0;
    let mut data = vec![0u8; 0x140];
    put(
        &mut data,
        STATUS_PARMS as usize + 8,
        &0x4001u32.to_le_bytes(),
    );
    let mut text = |s: &str| {
        let at = data.len() as u32;
        data.extend_from_slice(s.as_bytes());
        data.push(0);
        at
    };
    let open = text(&format!("open C:\\{name} alias mov style child parent %d"));
    let static_class = text("Static");
    let alias = text("mov");
    let commands = [
        "play mov window",
        "play mov from 0 fullscreen",
        "stop mov",
        "play mov from 0 fullscreen by 2",
        "play mov window fullscreen",
        "status mov window visible",
        "close mov",
        "open C:\\S.WAV alias snd",
        "play snd window",
        "close snd",
    ]
    .map(&mut text);
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["Sleep", "ExitProcess"]),
        (
            "WINMM.dll",
            &["mciSendStringA", "mciSendCommandA", "mciGetDeviceIDA"],
        ),
        (
            "USER32.dll",
            &[
                "CreateWindowExA",
                "GetDC",
                "GetSystemMetrics",
                "wsprintfA",
                "WindowFromPoint",
                "IsWindow",
            ],
        ),
        ("GDI32.dll", &["GetPixel"]),
    ];
    let (sleep, exit) = (0, 1);
    let (send_string, send_command, device_id) = (2, 3, 4);
    let (create, get_dc, metrics, wsprintf) = (5, 6, 7, 8);
    let (from_point, is_window, get_pixel) = (9, 10, 11);
    program(imports, &data, |a, l| {
        // Exit with `code` unless EAX is `value`.
        let check = |a: &mut CodeAssembler, value: i32, code: i32| {
            let mut ok = a.create_label();
            a.cmp(eax, value)?;
            a.je(ok)?;
            call(a, l.import(exit), &[code])?;
            a.set_label(&mut ok)?;
            a.nop()
        };
        // mciSendStringA(the command `k`, the answer, its size, 0).
        let send = |a: &mut CodeAssembler, k: usize| {
            let at = l.at(commands[k]) as i32;
            call(a, l.import(send_string), &[at, l.at(ANSWER) as i32, 64, 0])
        };
        // GetPixel(the screen's DC, x, y), where each is a number or
        // a variable with an offset.
        let pixel = |a: &mut CodeAssembler, x: (Option<u32>, i32), y: (Option<u32>, i32)| {
            for (var, n) in [y, x] {
                match var {
                    Some(v) => {
                        a.mov(eax, dword_ptr(l.at(v)))?;
                        a.add(eax, n)?;
                        a.push(eax)?;
                    }
                    None => a.push(n)?,
                }
            }
            call(a, l.import(get_dc), &[0])?;
            a.push(eax)?;
            a.call(l.import(get_pixel))
        };
        // Exit with `code` unless EAX is a red.
        let red = |a: &mut CodeAssembler, code: i32| {
            let mut fail = a.create_label();
            let mut ok = a.create_label();
            a.mov(ecx, eax)?;
            a.and(ecx, 0xFF)?;
            a.cmp(ecx, 0xC0)?;
            a.jb(fail)?;
            a.mov(ecx, eax)?;
            a.shr(ecx, 16)?;
            a.and(ecx, 0xFF)?;
            a.cmp(ecx, 0x40)?;
            a.jb(ok)?;
            a.set_label(&mut fail)?;
            call(a, l.import(exit), &[code])?;
            a.set_label(&mut ok)?;
            a.nop()
        };
        // The window at the screen's top left corner, kept in COVER.
        let corner = |a: &mut CodeAssembler| {
            call(a, l.import(from_point), &[2, 2])?;
            a.mov(dword_ptr(l.at(COVER)), eax)
        };
        // Exit with `code` unless COVER is a window no more: it goes
        // with the play, though the program takes no messages.
        let gone = |a: &mut CodeAssembler, code: i32| {
            a.push(dword_ptr(l.at(COVER)))?;
            a.call(l.import(is_window))?;
            check(a, 0, code)
        };
        for (k, var) in [(0, CX), (1, CY)] {
            call(a, l.import(metrics), &[k])?;
            a.shr(eax, 1)?;
            a.mov(dword_ptr(l.at(var)), eax)?;
        }
        let args = [
            0,
            l.at(static_class) as i32,
            0,
            WS_POPUP_VISIBLE,
            0,
            0,
            64,
            64,
            0,
            0,
            0,
            0,
        ];
        call(a, l.import(create), &args)?;
        a.mov(dword_ptr(l.at(POPUP)), eax)?;
        // Nocturne's open, with its window's handle in decimal.
        a.push(eax)?;
        a.push(l.at(open) as i32)?;
        a.push(l.at(OPEN) as i32)?;
        a.call(l.import(wsprintf))?;
        a.add(esp, 12)?;
        call(a, l.import(send_string), &[l.at(OPEN) as i32, 0, 0, 0])?;
        check(a, 0, 1)?;
        call(a, l.import(device_id), &[l.at(alias) as i32])?;
        a.mov(dword_ptr(l.at(ID)), eax)?;
        let status = [l.at(STATUS_PARMS) as i32, MCI_STATUS_ITEM, MCI_STATUS];
        for arg in status {
            a.push(arg)?;
        }
        a.push(dword_ptr(l.at(ID)))?;
        a.call(l.import(send_command))?;
        check(a, 0, 2)?;
        a.mov(eax, dword_ptr(l.at(STATUS_PARMS + 4)))?;
        a.mov(dword_ptr(l.at(CHILD)), eax)?;
        // "play mov window": the frames show in the device's window, a
        // child of the program's at the screen's top left corner.
        send(a, 0)?;
        check(a, 0, 3)?;
        call(a, l.import(sleep), &[100])?;
        pixel(a, (None, 16), (None, 16))?;
        red(a, 4)?;
        // "fullscreen": the picture at the middle of the screen, at its
        // size in a 320 by 240 mode, black around it, in a window that
        // isn't the device's.
        send(a, 1)?;
        check(a, 0, 5)?;
        call(a, l.import(sleep), &[100])?;
        pixel(a, (Some(CX), 0), (Some(CY), 0))?;
        red(a, 6)?;
        pixel(a, (None, 2), (None, 2))?;
        check(a, 0, 7)?;
        pixel(a, (Some(CX), -60), (Some(CY), -60))?;
        check(a, 0, 8)?;
        corner(a)?;
        a.cmp(eax, dword_ptr(l.at(CHILD)))?;
        let mut covered = a.create_label();
        a.jne(covered)?;
        call(a, l.import(exit), &[9])?;
        a.set_label(&mut covered)?;
        // A stop gives the screen back.
        send(a, 2)?;
        check(a, 0, 10)?;
        gone(a, 11)?;
        // "fullscreen by 2": the picture twice that size; the screen
        // comes back when the play ends.
        send(a, 3)?;
        check(a, 0, 12)?;
        call(a, l.import(sleep), &[100])?;
        pixel(a, (Some(CX), -60), (Some(CY), -60))?;
        red(a, 13)?;
        corner(a)?;
        call(a, l.import(sleep), &[600])?;
        gone(a, 14)?;
        // Not both.
        send(a, 4)?;
        check(a, 284, 15)?;
        send(a, 5)?;
        check(a, 0, 16)?;
        a.movzx(eax, byte_ptr(l.at(ANSWER)))?;
        check(a, b't' as i32, 17)?;
        // MCI_PLAY with MCI_MCIAVI_PLAY_FULLSCREEN; a close gives the
        // screen back.
        let play = [
            l.at(PLAY_PARMS) as i32,
            MCI_FROM | MCI_MCIAVI_PLAY_FULLSCREEN,
            MCI_PLAY,
        ];
        for arg in play {
            a.push(arg)?;
        }
        a.push(dword_ptr(l.at(ID)))?;
        a.call(l.import(send_command))?;
        check(a, 0, 18)?;
        corner(a)?;
        a.cmp(eax, dword_ptr(l.at(CHILD)))?;
        let mut covered = a.create_label();
        a.jne(covered)?;
        call(a, l.import(exit), &[19])?;
        a.set_label(&mut covered)?;
        send(a, 6)?;
        check(a, 0, 20)?;
        gone(a, 21)?;
        // waveaudio's play has no "window".
        send(a, 7)?;
        check(a, 0, 22)?;
        send(a, 8)?;
        check(a, 259, 23)?;
        send(a, 9)?;
        call(a, l.import(exit), &[0])?;
        a.int3()
    })
}

/// A digitalvideo device's play takes MCIAVI's "window" and "fullscreen"
/// (Nocturne's "play mov window notify"). "window" plays in the device's
/// window. "fullscreen" covers the screen while it plays, the picture as
/// MCIAVI shows it in a 320 by 240 mode, twice its size with "fullscreen
/// by 2", and the screen comes back when the play stops or ends, or the
/// device closes. "window" and "fullscreen" together are refused
/// (MCIERR_FLAGS_NOT_COMPATIBLE), as is "window" for waveaudio
/// (MCIERR_UNRECOGNIZED_KEYWORD). Both MPEGVideo and AVIVideo.
#[test]
fn video_plays_in_its_window_or_over_the_screen() {
    let movies = [
        ("CLIP.AVI", avi_clip(), CoreMode::Normal),
        ("CLIP.AVI", avi_clip(), CoreMode::Dynamic),
        ("CLIP.MPG", clip(), CoreMode::Normal),
    ];
    for (name, movie, core) in movies {
        let files = [
            ("T.EXE", full_screen_program(name)),
            (name, movie),
            ("S.WAV", short_wav()),
        ];
        let mut cpu = machine("full_screen", core, &files, |_| {});
        run_to_exit(&mut cpu, 40_000, |_| {});
        assert_eq!(cpu.errorlevel, 0, "{name} {core:?}: {:?}", printed(&cpu));
    }
}
/// A WAV file of 100 ms of 8-bit mono silence at 11025 Hz.
fn short_wav() -> Vec<u8> {
    let samples = vec![0x80u8; 1102];
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + samples.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    // PCM, mono, 11025 Hz, 11025 bytes a second, 1-byte blocks, 8 bits.
    wav.extend([1, 0, 1, 0]);
    wav.extend(11025u32.to_le_bytes());
    wav.extend(11025u32.to_le_bytes());
    wav.extend([1, 0, 8, 0]);
    wav.extend(b"data");
    wav.extend((samples.len() as u32).to_le_bytes());
    wav.extend(samples);
    wav
}

const SND_ASYNC: i32 = 0x1;
const SND_MEMORY: i32 = 0x4;
const SND_LOOP: i32 = 0x8;
const SND_PURGE: i32 = 0x40;
const SND_RESOURCE: i32 = 0x4_0004;
const SND_ALIAS_ID: i32 = 0x11_0000;
/// SND_ALIAS_SYSTEMASTERISK, sndAlias('S', '*').
const ASTERISK: i32 = 0x2A53;

/// sndPlaySoundA as an autorun program calls it, the way Windows 98's
/// passes it to PlaySoundA with the program's module: a click that is
/// WAVE resource 89h of the program, after a call that stops the sound.
/// Also PlaySoundA with the module, a resource the program hasn't, and
/// a "WAV in memory" that is a number. A bit in the exit code for each
/// call that returned what Windows 98's does.
fn sound_resource_program() -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess", "GetModuleHandleA"]),
        ("WINMM.dll", &["sndPlaySoundA", "PlaySoundA"]),
    ];
    let wav = short_wav();
    program_with(
        imports,
        &[0; 0x10],
        |b| {
            b.named_resource("WAVE", 0x89, 0x409, &wav);
        },
        |a, l| {
            a.xor(ebx, ebx)?;
            call(a, l.import(2), &[0, SND_PURGE])?;
            check_eax(a, 1, 0)?;
            call(a, l.import(2), &[0x89, SND_RESOURCE | SND_ASYNC])?;
            check_eax(a, 1, 1)?;
            call(a, l.import(1), &[0])?;
            a.push(SND_RESOURCE | SND_ASYNC)?;
            a.push(eax)?;
            a.push(0x89)?;
            a.call(l.import(3))?;
            check_eax(a, 1, 2)?;
            call(a, l.import(2), &[0x8A, SND_RESOURCE | SND_ASYNC])?;
            check_eax(a, 0, 3)?;
            // IsBadReadPtr fails it before it reads.
            call(a, l.import(2), &[0x89, SND_MEMORY | SND_ASYNC])?;
            check_eax(a, 0, 4)?;
            a.push(ebx)?;
            a.call(l.import(0))?;
            a.int3()
        },
    )
}

/// A program's own WAVE resources play through sndPlaySoundA and
/// PlaySoundA with SND_RESOURCE, as on Windows 98, and a bad pointer
/// fails the call instead of faulting.
#[test]
fn sounds_play_from_the_programs_wave_resources() {
    for core in CORES {
        let mut cpu = machine(
            "sound_resource",
            core,
            &[("T.EXE", sound_resource_program())],
            |_| {},
        );
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 0x1F, "{core:?}: {:?}", printed(&cpu));
    }
}

/// An address no page of the program is at.
const UNMAPPED: i32 = 0x7FF0_0000;

/// Names that aren't strings to read: a pointer to no page, which
/// IsBadStringPtrA fails, and a number with and without SND_ALIAS_ID.
/// Then a system sound's number in a loop that isn't asynchronous and
/// with a flag PlaySoundA doesn't know, which both fail. A bit in the
/// exit code for each call that returned what Windows 98's does; bit 0
/// says that the address is a bad one.
fn sound_name_program() -> Vec<u8> {
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess", "IsBadReadPtr"]),
        ("WINMM.dll", &["sndPlaySoundA", "PlaySoundA"]),
    ];
    program(imports, &[0; 0x10], |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[UNMAPPED, 1])?;
        check_eax(a, 1, 0)?;
        call(a, l.import(2), &[UNMAPPED, SND_ASYNC])?;
        check_eax(a, 0, 1)?;
        call(a, l.import(3), &[ASTERISK, 0, SND_ALIAS_ID | SND_ASYNC])?;
        check_eax(a, 1, 2)?;
        call(a, l.import(2), &[0x89, SND_ASYNC])?;
        check_eax(a, 0, 3)?;
        call(a, l.import(3), &[ASTERISK, 0, SND_ALIAS_ID | SND_LOOP])?;
        check_eax(a, 0, 4)?;
        call(a, l.import(3), &[ASTERISK, 0, SND_ALIAS_ID | SND_ASYNC | 0x100])?;
        check_eax(a, 0, 5)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    })
}

/// PlaySoundA and sndPlaySoundA fail for a name they can't read, or a
/// number that names no sound, without a page fault, and play a system
/// sound by its SND_ALIAS_ID number, as on Windows 98.
#[test]
fn sound_names_that_are_not_strings_fail_without_a_fault() {
    for core in CORES {
        let mut cpu = machine("sound_name", core, &[("T.EXE", sound_name_program())], |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 0x3F, "{core:?}: {:?}", printed(&cpu));
    }
}

/// A program that installs an I/O procedure for 'PAK ', which serves
/// `file` from the program's data for any name, as Encarta 97's does
/// for its archives (#1991), and sends the MCI command `open`, then
/// `format` and "status c length". The exit code is the error of `open`
/// or `format` if one fails, with bit 7 set, which no success sets: the
/// low byte of MCIERR_UNRECOGNIZED_KEYWORD (103h) alone would read as a
/// success. Else bit 0 is set, and bit 1 if the length reads `length`.
fn mci_procedure_program(file: &[u8], open: &str, format: &str, length: &str) -> Vec<u8> {
    const MMIO_INSTALLPROC: i32 = 0x10000;
    const MMIOM_READ: i32 = 0;
    const MMIOM_SEEK: i32 = 2;
    // MMIOINFO's lDiskOffset, where the procedure keeps its place.
    const DISK_OFFSET: i32 = 44;
    const OPEN: u32 = 0x00;
    const FORMAT: u32 = 0x40;
    const STATUS: u32 = 0x60;
    const REPLY: u32 = 0x80;
    const LENGTH: u32 = 0xC0;
    const FILE: u32 = 0x100;
    let len = file.len() as i32;
    let fourcc = |s: &[u8; 4]| u32::from_le_bytes(*s) as i32;
    let mut data = vec![0u8; FILE as usize + file.len()];
    put(&mut data, OPEN as usize, open.as_bytes());
    put(&mut data, FORMAT as usize, format.as_bytes());
    put(&mut data, STATUS as usize, b"status c length");
    put(&mut data, LENGTH as usize, length.as_bytes());
    put(&mut data, FILE as usize, file);
    // USER32 is loaded, as it is with WINMM on Windows: AVIVideo makes
    // its window with it.
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("WINMM.dll", &["mmioInstallIOProcA", "mciSendStringA"]),
        ("USER32.dll", &["GetDesktopWindow"]),
    ];
    program(imports, &data, |a, l| {
        let at = |offset: u32| l.at(offset) as i32;
        let mut start = a.create_label();
        a.call(start)?;
        // LRESULT CALLBACK IOProc(LPSTR info, UINT msg, LPARAM l1,
        // LPARAM l2): MMIOM_OPEN and MMIOM_CLOSE do nothing.
        let mut read = a.create_label();
        let mut seek = a.create_label();
        let mut short = a.create_label();
        a.mov(eax, dword_ptr(esp + 8))?;
        a.cmp(eax, MMIOM_READ)?;
        a.je(read)?;
        a.cmp(eax, MMIOM_SEEK)?;
        a.je(seek)?;
        a.xor(eax, eax)?;
        a.ret_1(16)?;
        // As many bytes as are asked for and left, from the offset on.
        a.set_label(&mut read)?;
        a.push(esi)?;
        a.push(edi)?;
        a.mov(edx, dword_ptr(esp + 12))?;
        a.mov(eax, len)?;
        a.sub(eax, dword_ptr(edx + DISK_OFFSET))?;
        a.mov(ecx, dword_ptr(esp + 24))?;
        a.cmp(ecx, eax)?;
        a.jbe(short)?;
        a.mov(ecx, eax)?;
        a.set_label(&mut short)?;
        a.mov(esi, at(FILE))?;
        a.add(esi, dword_ptr(edx + DISK_OFFSET))?;
        a.mov(edi, dword_ptr(esp + 20))?;
        a.mov(eax, ecx)?;
        a.add(dword_ptr(edx + DISK_OFFSET), ecx)?;
        a.cld()?;
        a.rep().movsb()?;
        a.pop(edi)?;
        a.pop(esi)?;
        a.ret_1(16)?;
        a.set_label(&mut seek)?;
        a.mov(ecx, dword_ptr(esp + 4))?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(ecx + DISK_OFFSET), eax)?;
        a.ret_1(16)?;

        a.set_label(&mut start)?;
        a.pop(ebp)?;
        a.xor(ebx, ebx)?;
        a.push(MMIO_INSTALLPROC)?;
        a.push(ebp)?;
        a.push(fourcc(b"PAK "))?;
        a.call(l.import(1))?;
        let mut done = a.create_label();
        call(a, l.import(2), &[at(OPEN), 0, 0, 0])?;
        a.mov(ebx, eax)?;
        a.or(ebx, 0x80)?;
        a.test(eax, eax)?;
        a.jnz(done)?;
        a.mov(ebx, 1)?;
        call(a, l.import(2), &[at(FORMAT), 0, 0, 0])?;
        let mut formatted = a.create_label();
        a.test(eax, eax)?;
        a.jz(formatted)?;
        a.mov(ebx, eax)?;
        a.or(ebx, 0x80)?;
        a.jmp(done)?;
        a.set_label(&mut formatted)?;
        call(a, l.import(2), &[at(STATUS), at(REPLY), 32, 0])?;
        a.test(eax, eax)?;
        a.jnz(done)?;
        a.mov(esi, at(REPLY))?;
        a.mov(edi, at(LENGTH))?;
        a.mov(ecx, length.len() as i32 + 1)?;
        a.cld()?;
        a.repe().cmpsb()?;
        a.jne(done)?;
        a.or(ebx, 2)?;
        a.set_label(&mut done)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    })
}

/// MCIWAVE and MCIAVI open their files with mmioOpen, so a name of an
/// archive reads through the procedure the program installed for it.
/// MPEGVideo, ActiveMovie's MCIQTZ, opens its file with DirectShow,
/// whose file source doesn't use mmio, so the same name isn't found:
/// the exit code is MCIERR_FILE_NOT_FOUND (275) in its low byte, with
/// bit 7 set.
#[test]
fn mci_opens_a_file_through_the_programs_io_procedure() {
    let wav = short_wav();
    let avi = avi_clip();
    // The device, its file, the open, the time format, the length the
    // status reads, and the exit code.
    type Case<'a> = (&'a str, &'a [u8], &'a str, &'a str, &'a str, u8);
    let cases: [Case; 3] = [
        (
            "waveaudio",
            &wav,
            "open SND.PAK+CLIP.WAV type waveaudio alias c",
            "set c time format bytes",
            "1102",
            0x03,
        ),
        (
            "AVIVideo",
            &avi,
            "open SND.PAK+CLIP.AVI type AVIVideo alias c",
            "set c time format frames",
            "12",
            0x03,
        ),
        (
            "MPEGVideo",
            &avi,
            "open SND.PAK+CLIP.AVI type MPEGVideo alias c",
            "set c time format frames",
            "12",
            (275 & 0xFF) as u8 | 0x80,
        ),
    ];
    for (name, file, open, format, length, want) in cases {
        for core in CORES {
            let files = [("T.EXE", mci_procedure_program(file, open, format, length))];
            let mut cpu = machine("mci_procedure", core, &files, |_| {});
            run_to_exit(&mut cpu, 20_000, |_| {});
            assert_eq!(cpu.errorlevel, want, "{name} {core:?}: {:?}", printed(&cpu));
        }
    }
}


/// A mono MS ADPCM WAV at 22050 Hz of two 16-byte blocks, 20 samples
/// each: a 7-byte header and 9 bytes of codes.
fn ms_adpcm_wav() -> Vec<u8> {
    const COEFFICIENTS: [(i16, i16); 7] = [
        (256, 0),
        (512, -256),
        (0, 0),
        (192, 64),
        (240, 0),
        (460, -208),
        (392, -232),
    ];
    let mut fmt = vec![2, 0, 1, 0];
    fmt.extend(22050u32.to_le_bytes());
    // nAvgBytesPerSec: 22050 samples a second in 16-byte blocks of 20.
    fmt.extend((22050u32 * 16 / 20).to_le_bytes());
    for v in [16u16, 4, 32, 20, 7] {
        fmt.extend(v.to_le_bytes());
    }
    for (a, b) in COEFFICIENTS {
        fmt.extend(a.to_le_bytes());
        fmt.extend(b.to_le_bytes());
    }
    let mut block = vec![0, 16, 0];
    block.extend(1000i16.to_le_bytes());
    block.extend(500i16.to_le_bytes());
    block.extend([0; 9]);
    let data = [block.clone(), block].concat();
    let mut wav = b"RIFF".to_vec();
    wav.extend((4 + 8 + fmt.len() as u32 + 8 + data.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend((fmt.len() as u32).to_le_bytes());
    wav.extend(fmt);
    wav.extend(b"data");
    wav.extend((data.len() as u32).to_le_bytes());
    wav.extend(data);
    wav
}

/// Encarta 97's sounds are MS ADPCM WAVs in its archives (#1991). MCIWAVE
/// plays them through the wave mapper's ACM conversion, and counts their
/// length in the file's own bytes (32) and in samples (40), not in the
/// bytes of the 16-bit PCM it plays (80).
#[test]
fn mci_waveaudio_plays_ms_adpcm_and_counts_the_files_bytes() {
    let wav = ms_adpcm_wav();
    let open = "open SND.PAK+CLIP.WAV type waveaudio alias c";
    let cases = [
        ("set c time format bytes", "32"),
        ("set c time format samples", "40"),
    ];
    for (format, length) in cases {
        for core in CORES {
            let files = [("T.EXE", mci_procedure_program(&wav, open, format, length))];
            let mut cpu = machine("mci_adpcm", core, &files, |_| {});
            run_to_exit(&mut cpu, 20_000, |_| {});
            assert_eq!(cpu.errorlevel, 0x03, "{format} {core:?}: {:?}", printed(&cpu));
        }
    }
}

/// WINMM keeps the break key itself and doesn't pass MCI_BREAK to the
/// driver (Microsoft's "MCI_BREAK command"), so MCIWAVE's device takes
/// it too. Encarta 97 sends it after every open, and Gunman Chronicles
/// sets a key with "on" at every start (#4207); "off" takes it away. The
/// clip is 1102 bytes at 11025 bytes a second, 99 milliseconds.
#[test]
fn mci_break_works_for_every_device() {
    let open = "open SND.PAK+CLIP.WAV type waveaudio alias c";
    for command in ["break c", "break c on 27", "break c off"] {
        for core in CORES {
            let files = [("T.EXE", mci_procedure_program(&short_wav(), open, command, "99"))];
            let mut cpu = machine("mci_break", core, &files, |_| {});
            run_to_exit(&mut cpu, 20_000, |_| {});
            assert_eq!(cpu.errorlevel, 0x03, "{command} {core:?}: {:?}", printed(&cpu));
        }
    }
}

const MCIWND_CLIP: u32 = 0x00;
const MCIWND_STATIC: u32 = 0x20;
const MCIWND_RECT: u32 = 0x30;

/// A program that plays CLIP.AVI (32 by 32, red then blue, 480 ms) in
/// an MCIWnd window that MCIWndCreateA makes as a child of a window of
/// its own, and drives it with messages, as Men in Black does. It exits
/// with a bit for each check: bit 0 for a child of its window, bit 1
/// for a device id, bit 2 for a client area of 208 by 64 after
/// MCIWNDM_SETZOOM's 200 (104-px minimum width floor before zoom),
/// bit 3 for MCIWNDM_GETMODEA's MCI_MODE_PLAY
/// after MCI_PLAY, bit 4 for a red pixel at (16, 16) 100 ms into the
/// play, bit 5 for MCI_MODE_STOP once the play has ended, and bit 6 for
/// the window gone after WM_CLOSE.
fn mciwnd_program() -> Vec<u8> {
    const WS_POPUP_VISIBLE: i32 = 0x9000_0000_u32 as i32;
    // MCIWNDF_NOPLAYBAR, NOMENU, NOERRORDLG and NOOPEN: Men in Black's.
    const STYLE: i32 = 0xC00A;
    const WM_CLOSE: i32 = 0x10;
    const MCI_PLAY: i32 = 0x806;
    const MCIWNDM_GETDEVICEID: i32 = 0x464;
    const MCIWNDM_GETMODEA: i32 = 0x46A;
    const MCIWNDM_SETZOOM: i32 = 0x46C;
    const MCI_MODE_STOP: i32 = 525;
    const MCI_MODE_PLAY: i32 = 526;
    let mut data = vec![0u8; 0x40];
    put(&mut data, MCIWND_CLIP as usize, b"C:\\CLIP.AVI\0");
    put(&mut data, MCIWND_STATIC as usize, b"Static\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["Sleep", "ExitProcess"]),
        ("MSVFW32.dll", &["MCIWndCreateA"]),
        (
            "USER32.dll",
            &[
                "CreateWindowExA",
                "GetParent",
                "GetDC",
                "SendMessageA",
                "GetClientRect",
                "IsWindow",
            ],
        ),
        ("GDI32.dll", &["GetPixel"]),
    ];
    program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        let args = [
            0,
            l.at(MCIWND_STATIC) as i32,
            0,
            WS_POPUP_VISIBLE,
            0,
            0,
            100,
            100,
            0,
            0,
            0,
            0,
        ];
        call(a, l.import(3), &args)?;
        a.mov(esi, eax)?;
        // MCIWndCreateA(esi, 0, STYLE, "C:\CLIP.AVI"), which is cdecl.
        a.push(l.at(MCIWND_CLIP) as i32)?;
        a.push(STYLE)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(l.import(2))?;
        a.add(esp, 16)?;
        a.mov(edi, eax)?;
        a.push(edi)?;
        a.call(l.import(4))?;
        a.test(edi, edi)?;
        let mut no_window = a.create_label();
        a.je(no_window)?;
        a.cmp(eax, esi)?;
        a.jne(no_window)?;
        a.or(ebx, 1)?;
        a.set_label(&mut no_window)?;
        a.nop()?;
        // SendMessageA(edi, msg, wparam, lparam): the window goes in
        // the first slot pushed last.
        let send_to = |a: &mut CodeAssembler, msg: i32, wparam: i32, lparam: i32| {
            a.push(lparam)?;
            a.push(wparam)?;
            a.push(msg)?;
            a.push(edi)?;
            a.call(l.import(6))
        };
        send_to(a, MCIWNDM_GETDEVICEID, 0, 0)?;
        let mut no_device = a.create_label();
        a.test(eax, eax)?;
        a.je(no_device)?;
        a.or(ebx, 2)?;
        a.set_label(&mut no_device)?;
        a.nop()?;
        send_to(a, MCIWNDM_SETZOOM, 0, 200)?;
        a.push(l.at(MCIWND_RECT) as i32)?;
        a.push(edi)?;
        a.call(l.import(7))?;
        a.mov(eax, dword_ptr(l.at(MCIWND_RECT + 8)))?;
        // The client area is 208 by 64 (Windows 98 SE applies a 104-px
        // minimum width floor before zoom, fixtures/probe-mciwnd-create).
        a.shl(eax, 16)?;
        a.or(eax, dword_ptr(l.at(MCIWND_RECT + 12)))?;
        check_eax(a, 208 << 16 | 64, 2)?;
        send_to(a, MCI_PLAY, 0, 0)?;
        send_to(a, MCIWNDM_GETMODEA, 0, 0)?;
        check_eax(a, MCI_MODE_PLAY, 3)?;
        call(a, l.import(0), &[100])?;
        // GetPixel(GetDC(the MCIWnd window), 16, 16): red.
        a.push(16)?;
        a.push(16)?;
        a.push(edi)?;
        a.call(l.import(5))?;
        a.push(eax)?;
        a.call(l.import(9))?;
        // Red is 0x0000FF-ish.
        let mut not_red = a.create_label();
        a.mov(ecx, eax)?;
        a.and(ecx, 0xFF)?;
        a.cmp(ecx, 0xC0)?;
        a.jb(not_red)?;
        a.shr(eax, 16)?;
        a.and(eax, 0xFF)?;
        a.cmp(eax, 0x40)?;
        a.jae(not_red)?;
        a.or(ebx, 1 << 4)?;
        a.set_label(&mut not_red)?;
        a.nop()?;
        call(a, l.import(0), &[600])?;
        send_to(a, MCIWNDM_GETMODEA, 0, 0)?;
        check_eax(a, MCI_MODE_STOP, 5)?;
        send_to(a, WM_CLOSE, 0, 0)?;
        a.push(edi)?;
        a.call(l.import(8))?;
        check_eax(a, 0, 6)?;
        a.push(ebx)?;
        a.call(l.import(1))?;
        a.int3()
    })
}

/// MCIWndCreateA makes an MCIWnd window that plays a file through MCI,
/// as MSVFW32's does: a child of the parent it is given, which the
/// program drives with the messages of vfw.h's MCIWnd macros (#2559).
#[test]
fn mciwnd_plays_an_avi_file_in_a_child_window() {
    for core in CORES {
        let files = [("T.EXE", mciwnd_program()), ("CLIP.AVI", avi_clip())];
        let mut cpu = machine("mciwnd", core, &files, |_| {});
        run_to_exit(&mut cpu, 20_000, |_| {});
        assert_eq!(cpu.errorlevel, 0x7F, "{core:?}: {:?}", printed(&cpu));
    }
}

/// MCIWnd's palette messages on a desktop of 256 colours, with a movie
/// that has a palette, as Windows 98 SE answers them
/// (fixtures/probe-mciwnd-palette). The program has its own palette in
/// front first. It exits with a bit for each check: MCIWNDM_REALIZE of 1
/// leaves the system palette to the program (bit 0) and MCIWNDM_REALIZE of
/// 0 takes it for the movie (bit 1), which leaves the window to paint (bit
/// 2). MCIWNDM_SETPALETTE returns 0 (bit 3), and MCIWNDM_GETPALETTE gives
/// another palette (bit 4) until MCI_PLAY, and then the program's (bit 5).
/// A number that is no handle gives MCIAVI's error 620 with the device's
/// id, 1, in the high word (bit 6). MCIWNDM_SETPALETTE of 0 and a seek give
/// the movie its own palette again (bit 7): the seek is to the last frame,
/// which is shown already, and draws it again with that palette.
#[test]
fn mciwnd_gives_and_realizes_a_palette() {
    const WS_POPUP_VISIBLE: i32 = 0x9000_0000_u32 as i32;
    const STYLE: i32 = 0xC00A;
    const MCI_PLAY: i32 = 0x806;
    const MCI_SEEK: i32 = 0x807;
    const MCIWND_END: i32 = -2;
    const MCIWNDM_REALIZE: i32 = 0x476;
    const MCIWNDM_GETPALETTE: i32 = 0x47E;
    const MCIWNDM_SETPALETTE: i32 = 0x47F;
    const ENTRY: u32 = 0x30;
    const LOGPALETTE: u32 = 0x40;
    let own = [[50, 100, 200], [90, 160, 30]];
    let movie = 200 | 100 << 8 | 50 << 16;
    let mut data = vec![0u8; LOGPALETTE as usize + 4 + 236 * 4];
    put(&mut data, MCIWND_CLIP as usize, b"C:\\CLIP.AVI\0");
    put(&mut data, MCIWND_STATIC as usize, b"Static\0");
    put(&mut data, LOGPALETTE as usize, &[0, 3, 236, 0]);
    for i in 0..236 {
        let at = LOGPALETTE as usize + 4 + i * 4;
        put(&mut data, at, &[1, 2, i as u8, 0]);
    }
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("MSVFW32.dll", &["MCIWndCreateA"]),
        (
            "USER32.dll",
            &[
                "CreateWindowExA",
                "GetDC",
                "SendMessageA",
                "GetUpdateRect",
                "ValidateRect",
            ],
        ),
        (
            "GDI32.dll",
            &[
                "CreatePalette",
                "SelectPalette",
                "RealizePalette",
                "GetSystemPaletteEntries",
            ],
        ),
        ("KERNEL32.DLL", &["Sleep"]),
    ];
    let exe = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        let name = l.at(MCIWND_STATIC) as i32;
        let args = [0, name, 0, WS_POPUP_VISIBLE, 0, 0, 100, 100, 0, 0, 0, 0];
        call(a, l.import(2), &args)?;
        a.mov(esi, eax)?;
        a.push(l.at(MCIWND_CLIP) as i32)?;
        a.push(STYLE)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(l.import(1))?;
        a.add(esp, 16)?;
        a.mov(edi, eax)?;
        // The program's palette in front, in its own window.
        call(a, l.import(7), &[l.at(LOGPALETTE) as i32])?;
        a.mov(ebp, eax)?;
        a.push(esi)?;
        a.call(l.import(3))?;
        a.mov(esi, eax)?;
        a.push(0)?;
        a.push(ebp)?;
        a.push(esi)?;
        a.call(l.import(8))?;
        a.push(esi)?;
        a.call(l.import(9))?;
        a.push(0)?;
        a.push(edi)?;
        a.call(l.import(6))?;
        let send = |a: &mut CodeAssembler, msg: i32, wparam: Option<i32>| {
            a.push(0)?;
            match wparam {
                Some(v) => a.push(v)?,
                None => a.push(ebp)?,
            }
            a.push(msg)?;
            a.push(edi)?;
            a.call(l.import(4))
        };
        for (background, entry, bit) in [(1, 0x0201, 0), (0, movie, 1)] {
            send(a, MCIWNDM_REALIZE, Some(background))?;
            a.push(l.at(ENTRY) as i32)?;
            a.push(1)?;
            a.push(10)?;
            a.push(esi)?;
            a.call(l.import(10))?;
            a.mov(eax, dword_ptr(l.at(ENTRY)))?;
            check_eax(a, entry, bit)?;
        }
        a.push(0)?;
        a.push(0)?;
        a.push(edi)?;
        a.call(l.import(5))?;
        check_eax(a, 1, 2)?;
        send(a, MCIWNDM_SETPALETTE, None)?;
        check_eax(a, 0, 3)?;
        // Whether the device's palette is the program's: 0 or 1.
        let is_own = |a: &mut CodeAssembler| {
            send(a, MCIWNDM_GETPALETTE, Some(0))?;
            a.xor(ecx, ecx)?;
            a.cmp(eax, ebp)?;
            a.sete(cl)?;
            a.mov(eax, ecx)
        };
        is_own(a)?;
        check_eax(a, 0, 4)?;
        send(a, MCI_PLAY, Some(0))?;
        is_own(a)?;
        check_eax(a, 1, 5)?;
        send(a, MCIWNDM_SETPALETTE, Some(0x1234))?;
        check_eax(a, 1 << 16 | 620, 6)?;
        // The whole movie plays with the program's palette in front.
        call(a, l.import(11), &[1000])?;
        let entry = |a: &mut CodeAssembler| {
            a.push(l.at(ENTRY) as i32)?;
            a.push(1)?;
            a.push(10)?;
            a.push(esi)?;
            a.call(l.import(10))?;
            a.mov(eax, dword_ptr(l.at(ENTRY)))
        };
        entry(a)?;
        a.push(eax)?;
        send(a, MCIWNDM_SETPALETTE, Some(0))?;
        a.push(MCIWND_END)?;
        a.push(0)?;
        a.push(MCI_SEEK)?;
        a.push(edi)?;
        a.call(l.import(4))?;
        is_own(a)?;
        a.mov(ebp, eax)?;
        entry(a)?;
        a.pop(ecx)?;
        // Zero if the entry was the program's, and is the movie's, and the
        // device's palette isn't the program's.
        a.xor(ecx, 0x0201)?;
        a.xor(eax, movie)?;
        a.or(eax, ecx)?;
        a.or(eax, ebp)?;
        check_eax(a, 0, 7)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let files = [
        ("T.EXE", exe),
        ("CLIP.AVI", avi_clip_of(&[[0; 3]; 2], &own)),
    ];
    let mut cpu = machine("mciwnd_palette", CoreMode::Normal, &files, |cpu| {
        cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    });
    run_to_exit(&mut cpu, 20_000, |_| {});
    assert_eq!(cpu.errorlevel, 0xFF, "{:?}", printed(&cpu));
}

/// MCIWnd's palette messages where the window has no palette to give, and
/// the two that windows send, as Windows 98 SE answers them
/// (fixtures/probe-mciwnd-palette). The exit code has a bit for each check:
/// with no device MCI_PLAY (bit 0) and MCIWNDM_SETPALETTE (bit 1) return 0.
/// With a sound MCIWNDM_SETPALETTE is MCIERR_UNRECOGNIZED_COMMAND (bit 2)
/// and MCIWNDM_GETPALETTE 0 (bit 3). With a movie WM_PALETTECHANGED from
/// the window itself leaves nothing to paint (bit 4), one from another
/// window does (bit 5), and WM_QUERYNEWPALETTE takes the system palette for
/// a movie that MCIWNDM_REALIZE of 1 had put behind the program's (bit 6).
#[test]
fn mciwnd_answers_palette_messages_without_a_palette() {
    const WS_POPUP_VISIBLE: i32 = 0x9000_0000_u32 as i32;
    const STYLE: i32 = 0xC00A;
    const MCI_PLAY: i32 = 0x806;
    const WM_QUERYNEWPALETTE: i32 = 0x30F;
    const WM_PALETTECHANGED: i32 = 0x311;
    const MCIWNDM_REALIZE: i32 = 0x476;
    const MCIWNDM_GETPALETTE: i32 = 0x47E;
    const MCIWNDM_SETPALETTE: i32 = 0x47F;
    const SOUND: u32 = 0x10;
    const ENTRY: u32 = 0x30;
    const LOGPALETTE: u32 = 0x40;
    let own = [[50, 100, 200], [90, 160, 30]];
    let movie = 200 | 100 << 8 | 50 << 16;
    let mut data = vec![0u8; LOGPALETTE as usize + 4 + 236 * 4];
    put(&mut data, MCIWND_CLIP as usize, b"C:\\CLIP.AVI\0");
    put(&mut data, SOUND as usize, b"C:\\S.WAV\0");
    put(&mut data, MCIWND_STATIC as usize, b"Static\0");
    put(&mut data, LOGPALETTE as usize, &[0, 3, 236, 0]);
    for i in 0..236 {
        let at = LOGPALETTE as usize + 4 + i * 4;
        put(&mut data, at, &[1, 2, i as u8, 0]);
    }
    let user = [
        "CreateWindowExA",
        "GetDC",
        "SendMessageA",
        "GetUpdateRect",
        "UpdateWindow",
    ];
    let gdi = [
        "CreatePalette",
        "SelectPalette",
        "RealizePalette",
        "GetSystemPaletteEntries",
    ];
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("MSVFW32.dll", &["MCIWndCreateA"]),
        ("USER32.dll", &user),
        ("GDI32.dll", &gdi),
    ];
    let exe = program(imports, &data, |a, l| {
        // MCIWndCreateA(esi, 0, STYLE, file), into edi.
        let create = |a: &mut CodeAssembler, file: i32| {
            a.push(file)?;
            a.push(STYLE)?;
            a.push(0)?;
            a.push(esi)?;
            a.call(l.import(1))?;
            a.add(esp, 16)?;
            a.mov(edi, eax)
        };
        let send = |a: &mut CodeAssembler, msg: i32, wparam: i32| {
            a.push(0)?;
            a.push(wparam)?;
            a.push(msg)?;
            a.push(edi)?;
            a.call(l.import(4))
        };
        // Whether the window is to paint, after it was painted, frame too.
        let changed = |a: &mut CodeAssembler, own: bool, answer: i32, bit: u32| {
            a.push(edi)?;
            a.call(l.import(6))?;
            a.push(0)?;
            a.push(if own { edi } else { esi })?;
            a.push(WM_PALETTECHANGED)?;
            a.push(edi)?;
            a.call(l.import(4))?;
            a.push(0)?;
            a.push(0)?;
            a.push(edi)?;
            a.call(l.import(5))?;
            check_eax(a, answer, bit)
        };
        a.xor(ebx, ebx)?;
        let name = l.at(MCIWND_STATIC) as i32;
        let args = [0, name, 0, WS_POPUP_VISIBLE, 0, 0, 100, 100, 0, 0, 0, 0];
        call(a, l.import(2), &args)?;
        a.mov(esi, eax)?;
        call(a, l.import(7), &[l.at(LOGPALETTE) as i32])?;
        a.mov(ebp, eax)?;
        create(a, 0)?;
        send(a, MCI_PLAY, 0)?;
        check_eax(a, 0, 0)?;
        send(a, MCIWNDM_SETPALETTE, 0)?;
        check_eax(a, 0, 1)?;
        create(a, l.at(SOUND) as i32)?;
        send(a, MCIWNDM_SETPALETTE, 0)?;
        check_eax(a, 261, 2)?;
        send(a, MCIWNDM_GETPALETTE, 0)?;
        check_eax(a, 0, 3)?;
        create(a, l.at(MCIWND_CLIP) as i32)?;
        send(a, MCIWNDM_REALIZE, 1)?;
        // The program's palette in front, in its own window.
        a.push(esi)?;
        a.call(l.import(3))?;
        a.mov(esi, eax)?;
        a.push(0)?;
        a.push(ebp)?;
        a.push(esi)?;
        a.call(l.import(8))?;
        a.push(esi)?;
        a.call(l.import(9))?;
        send(a, WM_QUERYNEWPALETTE, 0)?;
        a.push(l.at(ENTRY) as i32)?;
        a.push(1)?;
        a.push(10)?;
        a.push(esi)?;
        a.call(l.import(10))?;
        a.mov(eax, dword_ptr(l.at(ENTRY)))?;
        check_eax(a, movie, 6)?;
        // Another window is any value but this one's handle: the DC's here.
        changed(a, true, 0, 4)?;
        changed(a, false, 1, 5)?;
        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let files = [
        ("T.EXE", exe),
        ("CLIP.AVI", avi_clip_of(&[[0; 3]; 2], &own)),
        ("S.WAV", riff_in()),
    ];
    let mut cpu = machine("mciwnd_no_palette", CoreMode::Normal, &files, |cpu| {
        cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    });
    run_to_exit(&mut cpu, 20_000, |_| {});
    assert_eq!(cpu.errorlevel, 0x7F, "{:?}", printed(&cpu));
}

/// Direct CreateWindowExA("MCIWndClass", ..., lpParam = filename) opens the
/// file on WM_CREATE (keeping the window when a file is missing), and the
/// window answers MCIWNDM_GET_SOURCE/PUT_SOURCE, GET_DEST/PUT_DEST, and
/// active/inactive timer messages as Windows 98 SE does
/// (`fixtures/probe-mciwnd-create`).
#[test]
fn mciwnd_create_window_opens_lp_param_and_answers_rects_and_timers() {
    const WS_POPUP_VISIBLE: i32 = 0x9000_0000_u32 as i32;
    const CHILD_STYLE: i32 = 0x4400_400A; // WS_CHILD | WS_CLIPSIBLINGS | NOPLAYBAR | NOMENU | NOERRORDLG
    const MCIWNDM_GETDEVICEID: i32 = 0x0464;
    const MCIWNDM_SETZOOM: i32 = 0x046C;
    const MCIWNDM_SETTIMERS: i32 = 0x0481;
    const MCIWNDM_SETACTIVETIMER: i32 = 0x0482;
    const MCIWNDM_SETINACTIVETIMER: i32 = 0x0483;
    const MCIWNDM_GETACTIVETIMER: i32 = 0x0484;
    const MCIWNDM_GETINACTIVETIMER: i32 = 0x0485;
    const MCIWNDM_GET_SOURCE: i32 = 0x048C;
    const MCIWNDM_PUT_SOURCE: i32 = 0x048D;
    const MCIWNDM_GET_DEST: i32 = 0x048E;
    const MCIWNDM_PUT_DEST: i32 = 0x048F;
    const CLIP: u32 = 0x00;
    const NOPE: u32 = 0x10;
    const STATIC: u32 = 0x20;
    const CLASS: u32 = 0x30;
    const RECT_BUF: u32 = 0x40;

    let mut data = vec![0u8; 0x60];
    put(&mut data, CLIP as usize, b"C:\\CLIP.AVI\0");
    put(&mut data, NOPE as usize, b"C:\\NOPE.AVI\0");
    put(&mut data, STATIC as usize, b"Static\0");
    put(&mut data, CLASS as usize, b"MCIWndClass\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("MSVFW32.dll", &["MCIWndRegisterClass"]),
        ("USER32.dll", &["CreateWindowExA", "SendMessageA", "DestroyWindow"]),
    ];
    let exe = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        // Register MCIWndClass (cdecl, 0 args).
        a.call(l.import(1))?;
        // Parent Static window -> ESI.
        let parent_args = [
            0,
            l.at(STATIC) as i32,
            0,
            WS_POPUP_VISIBLE,
            0,
            0,
            200,
            200,
            0,
            0,
            0,
            0,
        ];
        call(a, l.import(2), &parent_args)?;
        a.mov(esi, eax)?;

        // CreateWindowExA("MCIWndClass", ..., lpParam = "C:\\CLIP.AVI") -> EDI.
        let wnd_args = [
            0,
            l.at(CLASS) as i32,
            0,
            CHILD_STYLE,
            0,
            0,
            0,
            0,
            0, // parent patched via register below
            0,
            0,
            l.at(CLIP) as i32,
        ];
        a.push(wnd_args[11])?;
        a.push(0)?;
        a.push(0)?;
        a.push(esi)?;
        for &v in wnd_args[0..8].iter().rev() {
            a.push(v)?;
        }
        a.call(l.import(2))?;
        a.mov(edi, eax)?;

        let send = |a: &mut CodeAssembler, msg: i32, wp: i32, lp: i32| -> Result<(), IcedError> {
            a.push(lp)?;
            a.push(wp)?;
            a.push(msg)?;
            a.push(edi)?;
            a.call(l.import(3))
        };

        // Bit 0: WM_CREATE opened C:\CLIP.AVI (device ID non-zero).
        send(a, MCIWNDM_GETDEVICEID, 0, 0)?;
        let mut no_dev = a.create_label();
        a.test(eax, eax)?;
        a.je(no_dev)?;
        a.or(ebx, 1 << 0)?;
        a.set_label(&mut no_dev)?;
        a.nop()?;

        // Helper: fill RECT_BUF with non-zero sentinels before GET_* calls.
        let poison_rect = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.mov(dword_ptr(l.at(RECT_BUF)), 0x1111_1111)?;
            a.mov(dword_ptr(l.at(RECT_BUF + 4)), 0x2222_2222)?;
            a.mov(dword_ptr(l.at(RECT_BUF + 8)), 0x3333_3333)?;
            a.mov(dword_ptr(l.at(RECT_BUF + 12)), 0x4444_4444)
        };
        // Helper: check eax == 0 and RECT_BUF == [left, top, right, bottom]; set `bit` in ebx.
        let check_rect = |a: &mut CodeAssembler,
                          rect: [i32; 4],
                          bit: u32|
         -> Result<(), IcedError> {
            let mut bad = a.create_label();
            a.test(eax, eax)?;
            a.jne(bad)?;
            for (i, &val) in rect.iter().enumerate() {
                a.cmp(dword_ptr(l.at(RECT_BUF + 4 * i as u32)), val)?;
                a.jne(bad)?;
            }
            a.or(ebx, 1 << bit)?;
            a.set_label(&mut bad)?;
            a.nop()
        };

        // Bit 1: MCIWNDM_GET_SOURCE writes (0, 0, 32, 32) and returns 0.
        poison_rect(a)?;
        send(a, MCIWNDM_GET_SOURCE, 0, l.at(RECT_BUF) as i32)?;
        check_rect(a, [0, 0, 32, 32], 1)?;

        // Bit 2: MCIWNDM_GET_DEST writes (0, 0, 104, 32) (104-px minimum autosize width) and returns 0.
        poison_rect(a)?;
        send(a, MCIWNDM_GET_DEST, 0, l.at(RECT_BUF) as i32)?;
        check_rect(a, [0, 0, 104, 32], 2)?;

        // Bit 3: MCIWNDM_PUT_DEST(1, 2, 17, 14) then GET_DEST returns (1, 2, 17, 14).
        a.mov(dword_ptr(l.at(RECT_BUF)), 1)?;
        a.mov(dword_ptr(l.at(RECT_BUF + 4)), 2)?;
        a.mov(dword_ptr(l.at(RECT_BUF + 8)), 17)?;
        a.mov(dword_ptr(l.at(RECT_BUF + 12)), 14)?;
        send(a, MCIWNDM_PUT_DEST, 0, l.at(RECT_BUF) as i32)?;
        let mut put_dest_bad = a.create_label();
        a.test(eax, eax)?;
        a.jne(put_dest_bad)?;
        poison_rect(a)?;
        send(a, MCIWNDM_GET_DEST, 0, l.at(RECT_BUF) as i32)?;
        check_rect(a, [1, 2, 17, 14], 3)?;
        a.set_label(&mut put_dest_bad)?;
        a.nop()?;

        // Bit 4: MCIWNDM_PUT_SOURCE(2, 2, 10, 8) then GET_SOURCE returns (2, 2, 10, 8).
        a.mov(dword_ptr(l.at(RECT_BUF)), 2)?;
        a.mov(dword_ptr(l.at(RECT_BUF + 4)), 2)?;
        a.mov(dword_ptr(l.at(RECT_BUF + 8)), 10)?;
        a.mov(dword_ptr(l.at(RECT_BUF + 12)), 8)?;
        send(a, MCIWNDM_PUT_SOURCE, 0, l.at(RECT_BUF) as i32)?;
        let mut put_src_bad = a.create_label();
        a.test(eax, eax)?;
        a.jne(put_src_bad)?;
        // Zoom uses the whole 32x32 AVI, even after cropping it.
        for (zoom, width, height) in [(200, 208, 64), (100, 104, 32)] {
            send(a, MCIWNDM_SETZOOM, 0, zoom)?;
            send(a, MCIWNDM_GET_DEST, 0, l.at(RECT_BUF) as i32)?;
            a.test(eax, eax)?;
            a.jne(put_src_bad)?;
            for (offset, expected) in [(0, 0), (4, 0), (8, width), (12, height)] {
                a.cmp(dword_ptr(l.at(RECT_BUF + offset)), expected)?;
                a.jne(put_src_bad)?;
            }
        }
        poison_rect(a)?;
        send(a, MCIWNDM_GET_SOURCE, 0, l.at(RECT_BUF) as i32)?;
        check_rect(a, [2, 2, 10, 8], 4)?;
        a.set_label(&mut put_src_bad)?;
        a.nop()?;

        // Bit 5: default timers are active=500, inactive=2000.
        send(a, MCIWNDM_GETACTIVETIMER, 0, 0)?;
        a.shl(eax, 16)?;
        a.push(eax)?;
        send(a, MCIWNDM_GETINACTIVETIMER, 0, 0)?;
        a.pop(ecx)?;
        a.or(eax, ecx)?;
        check_eax(a, (500 << 16) | 2000, 5)?;

        // Bit 6: SETACTIVETIMER/SETINACTIVETIMER/SETTIMERS update non-zero intervals
        // and leave 0 arguments unchanged (fixtures/probe-mciwnd-create).
        send(a, MCIWNDM_SETACTIVETIMER, 123, 0)?;
        send(a, MCIWNDM_SETINACTIVETIMER, 456, 0)?;
        send(a, MCIWNDM_SETACTIVETIMER, 0, 0)?;
        send(a, MCIWNDM_SETINACTIVETIMER, 0, 0)?;
        send(a, MCIWNDM_SETTIMERS, 0, 3000)?;
        send(a, MCIWNDM_SETTIMERS, 222, 0)?;
        send(a, MCIWNDM_GETACTIVETIMER, 0, 0)?;
        a.shl(eax, 16)?;
        a.push(eax)?;
        send(a, MCIWNDM_GETINACTIVETIMER, 0, 0)?;
        a.pop(ecx)?;
        a.or(eax, ecx)?;
        check_eax(a, (222 << 16) | 3000, 6)?;

        a.push(edi)?;
        a.call(l.import(4))?;

        // Bit 7: CreateWindowExA with missing file still returns valid HWND with dev=0,
        // and GET_SOURCE / GET_DEST return an empty rectangle.
        a.push(l.at(NOPE) as i32)?;
        a.push(0)?;
        a.push(0)?;
        a.push(esi)?;
        for &v in wnd_args[0..8].iter().rev() {
            a.push(v)?;
        }
        a.call(l.import(2))?;
        a.mov(edi, eax)?;
        let mut no_hwnd = a.create_label();
        a.test(edi, edi)?;
        a.je(no_hwnd)?;
        send(a, MCIWNDM_GETDEVICEID, 0, 0)?;
        a.test(eax, eax)?;
        a.jne(no_hwnd)?;
        poison_rect(a)?;
        send(a, MCIWNDM_GET_SOURCE, 0, l.at(RECT_BUF) as i32)?;
        a.test(eax, eax)?;
        a.jne(no_hwnd)?;
        for offset in [0, 4, 8, 12] {
            a.cmp(dword_ptr(l.at(RECT_BUF + offset)), 0)?;
            a.jne(no_hwnd)?;
        }
        poison_rect(a)?;
        send(a, MCIWNDM_GET_DEST, 0, l.at(RECT_BUF) as i32)?;
        a.test(eax, eax)?;
        a.jne(no_hwnd)?;
        for offset in [0, 4, 8, 12] {
            a.cmp(dword_ptr(l.at(RECT_BUF + offset)), 0)?;
            a.jne(no_hwnd)?;
        }
        a.or(ebx, 1 << 7)?;
        a.set_label(&mut no_hwnd)?;
        a.nop()?;

        a.push(ebx)?;
        a.call(l.import(0))?;
        a.int3()
    });
    let files = [("T.EXE", exe), ("CLIP.AVI", avi_clip())];
    let mut cpu = machine("mciwnd_create_open", CORES[0], &files, |_| {});
    run_to_exit(&mut cpu, 20_000, |_| {});
    assert_eq!(cpu.errorlevel, 0xFF, "{:?}", printed(&cpu));
}

/// MCIWndCreateA notifies the parent while creating its control. That
/// handler can open another MCIWnd on the same thread.
#[test]
fn nested_mciwnd_create_keeps_the_outer_movie_opening() {
    const CLASS: u32 = 0x00;
    const STATIC: u32 = 0x10;
    const CLIP: u32 = 0x20;
    const NESTED_CLIP: u32 = 0x30;
    const COUNT: u32 = 0x40;
    const INNER: u32 = 0x44;
    const OUTER: u32 = 0x48;
    const CLASS_BUF: u32 = 0x50;
    const VIDEO_NOTIFIES: u32 = 0x4C;
    const WM_PARENTNOTIFY: i32 = 0x0210;
    const WM_CREATE: i32 = 1;
    const MCIWNDM_GETDEVICEID: i32 = 0x0464;
    const WS_POPUP: i32 = 0x8000_0000_u32 as i32;
    const WS_CHILD: i32 = 0x4000_0000;
    const STYLE: i32 = 0x400A;

    let mut data = vec![0; 0x70];
    put(&mut data, CLASS as usize, b"MCIWndClass\0");
    put(&mut data, STATIC as usize, b"Static\0");
    put(&mut data, CLIP as usize, b"C:\\CLIP.AVI\0");
    put(&mut data, NESTED_CLIP as usize, b"C:\\NESTED.AVI\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("MSVFW32.dll", &["MCIWndRegisterClass", "MCIWndCreateA"]),
        (
            "USER32.dll",
            &["CreateWindowExA", "SetWindowLongA", "SendMessageA", "GetClassNameA"],
        ),
    ];
    let exe = program(imports, &data, |a, l| {
        let open_nested = |a: &mut CodeAssembler| {
            a.push(l.at(NESTED_CLIP) as i32)?;
            a.push(0)?;
            a.push(0)?;
            a.push(0)?;
            for value in [32, 32, 0, 0, WS_POPUP | STYLE, 0, l.at(CLASS) as i32, 0] {
                a.push(value)?;
            }
            a.call(l.import(3))
        };
        let mut after_proc = a.create_label();
        let mut return_zero = a.create_label();
        let mut video_notification = a.create_label();
        a.call(after_proc)?;
        // The call above pushes the address of this stdcall WndProc.
        a.cmp(dword_ptr(esp + 8), WM_PARENTNOTIFY)?;
        a.jne(return_zero)?;
        a.cmp(dword_ptr(esp + 12), WM_CREATE)?;
        a.jne(return_zero)?;
        // Count any notification from a class other than MCIWnd.
        a.mov(eax, dword_ptr(esp + 16))?;
        a.push(32)?;
        a.push(l.at(CLASS_BUF) as i32)?;
        a.push(eax)?;
        a.call(l.import(6))?;
        a.cmp(dword_ptr(l.at(CLASS_BUF)), i32::from_le_bytes(*b"MCIW"))?;
        a.jne(video_notification)?;
        a.inc(dword_ptr(l.at(COUNT)))?;
        a.cmp(dword_ptr(l.at(COUNT)), 1)?;
        a.jne(return_zero)?;
        open_nested(a)?;
        a.mov(dword_ptr(l.at(INNER)), eax)?;
        a.jmp(return_zero)?;
        a.set_label(&mut video_notification)?;
        a.inc(dword_ptr(l.at(VIDEO_NOTIFIES)))?;
        a.set_label(&mut return_zero)?;
        a.xor(eax, eax)?;
        a.ret_1(16)?;

        a.set_label(&mut after_proc)?;
        a.pop(ebx)?;
        a.call(l.import(1))?;
        call(
            a,
            l.import(3),
            &[0, l.at(STATIC) as i32, 0, WS_POPUP, 0, 0, 320, 240, 0, 0, 0, 0],
        )?;
        let mut fail = a.create_label();
        a.test(eax, eax)?;
        a.je(fail)?;
        a.mov(esi, eax)?;
        a.push(ebx)?;
        a.push(-4)?;
        a.push(esi)?;
        a.call(l.import(4))?;
        // MCIWndCreateA is cdecl, unlike USER's window creation API.
        a.push(l.at(CLIP) as i32)?;
        a.push(WS_CHILD | STYLE)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(l.import(2))?;
        a.add(esp, 16)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        a.mov(dword_ptr(l.at(OUTER)), eax)?;
        a.cmp(dword_ptr(l.at(COUNT)), 1)?;
        a.jne(fail)?;
        a.cmp(dword_ptr(l.at(VIDEO_NOTIFIES)), 0)?;
        a.jne(fail)?;
        for window in [INNER, OUTER] {
            a.mov(ecx, dword_ptr(l.at(window)))?;
            a.test(ecx, ecx)?;
            a.je(fail)?;
            a.push(0)?;
            a.push(0)?;
            a.push(MCIWNDM_GETDEVICEID)?;
            a.push(ecx)?;
            a.call(l.import(5))?;
            a.test(eax, eax)?;
            a.je(fail)?;
        }
        call(a, l.import(0), &[0])?;
        a.set_label(&mut fail)?;
        call(a, l.import(0), &[1])?;
        a.int3()
    });
    let files = [
        ("T.EXE", exe),
        ("CLIP.AVI", avi_clip()),
        ("NESTED.AVI", avi_clip()),
    ];
    let mut cpu = machine("mciwnd_nested_create", CORES[0], &files, |_| {});
    run_to_exit(&mut cpu, 20_000, |_| {});
    assert_eq!(cpu.errorlevel, 0, "{:?}", printed(&cpu));
}

/// Magic: The Gathering's intro (MTGSHELL) plays a movie in its window
/// and waits for it in a loop that asks mciSendStringA("status m mode")
/// and compares the answer with "stopped", with no message pump. The
/// mode stays "playing" until the multimedia thread finds the play's end
/// at its time. One machine skips the passes and the other runs them all;
/// they come out the same after every batch, and leave the loop with the
/// same answer: "stopped" ('s', 73h). An open or a play that fails ends
/// the program with 1 or 2.
#[test]
fn a_loop_that_polls_a_movies_mode_by_string_is_skipped_until_the_play_ends() {
    const WS_POPUP_VISIBLE: i32 = 0x9000_0000_u32 as i32;
    const ANSWER: u32 = 0x80;
    const OPEN: u32 = 0xC0;
    let mut data = vec![0u8; 0x100];
    put(
        &mut data,
        0x00,
        b"open C:\\M.AVI alias m style child parent %d\0",
    );
    put(&mut data, 0x40, b"play m\0");
    put(&mut data, 0x60, b"status m mode\0");
    put(&mut data, 0xA0, b"Static\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("WINMM.dll", &["mciSendStringA"]),
        ("USER32.dll", &["CreateWindowExA", "wsprintfA"]),
    ];
    let exe = program(imports, &data, |a, l| {
        let answer = l.at(ANSWER) as i32;
        let class = l.at(0xA0) as i32;
        let window = [0, class, 0, WS_POPUP_VISIBLE, 0, 0, 64, 64, 0, 0, 0, 0];
        call(a, l.import(2), &window)?;
        // wsprintfA(OPEN, the command, the window), which is cdecl: the
        // caller takes its arguments back.
        a.push(eax)?;
        call(a, l.import(3), &[l.at(OPEN) as i32, l.at(0x00) as i32])?;
        a.add(esp, 12)?;
        let mut failed = a.create_label();
        a.mov(ebx, 1)?;
        call(a, l.import(1), &[l.at(OPEN) as i32, 0, 0, 0])?;
        a.test(eax, eax)?;
        a.jnz(failed)?;
        a.mov(ebx, 2)?;
        call(a, l.import(1), &[l.at(0x40) as i32, 0, 0, 0])?;
        a.test(eax, eax)?;
        a.jnz(failed)?;
        let mut top = a.create_label();
        a.set_label(&mut top)?;
        call(a, l.import(1), &[l.at(0x60) as i32, answer, 32, 0])?;
        a.cmp(byte_ptr(l.at(ANSWER)), b'p' as i32)?;
        a.je(top)?;
        a.movzx(ebx, byte_ptr(l.at(ANSWER)))?;
        a.set_label(&mut failed)?;
        a.push(ebx)?;
        a.call(l.import(0))
    });
    let files = [("T.EXE", exe), ("M.AVI", avi_clip())];
    // Each machine takes its BIOS tick count at 46Ch from the host's time,
    // in whole seconds, as it is made. When a second ends between the two,
    // the second machine starts 18 ticks later, so the time is fixed.
    let at = chrono::NaiveDate::from_ymd_opt(1995, 4, 11)
        .unwrap()
        .and_hms_opt(12, 34, 56);
    rust_dos::hosttime::fix(at);
    let start = |name: &str, core: CoreMode, skip: bool| {
        machine(name, core, &files, |cpu| cpu.bus.observe.enabled = skip)
    };
    let mut plain = start("movie_mode_plain", CoreMode::Normal, false);
    let mut skipping = start("movie_mode_skipping", CoreMode::Dynamic, true);
    let run = crate::dyndiff::lockstep(&mut plain, &mut skipping, 3000, 100_000, |_, _| {});
    if let Err(e) = run {
        panic!("{e}\n  {:?}", skipping.bus.observe.stats);
    }
    let stats = skipping.bus.observe.stats;
    println!("movie_mode: {stats:?}");
    assert_eq!(
        (plain.errorlevel, skipping.errorlevel),
        (b's', b's'),
        "the play ended"
    );
    assert!(stats.proofs >= 10 && stats.skipped > 200_000, "{stats:?}");
}

/// The AVIFIL32 functions a player's video code binds with the rest
/// though it never calls them (Age of Wonders' video package stops when
/// one is missing): GetProcAddress finds each, counted in the low bits
/// of the exit code. AVIFileReadData of something that isn't one of
/// AVIFIL32's files fails with AVIERR_BADHANDLE, as the other AVIFile
/// functions do, and leaves the size alone: bit 7.
#[test]
fn avifil32_has_the_functions_video_code_binds() {
    const NAMES: [&str; 14] = [
        "AVIFileReadData",
        "AVIFileWriteData",
        "AVIFileEndRecord",
        "AVIStreamReadData",
        "AVIStreamWriteData",
        "AVIStreamCreate",
        "AVIMakeFileFromStreams",
        "AVIMakeCompressedStream",
        "AVISaveOptions",
        "AVISaveOptionsFree",
        "AVISaveVA",
        "AVISave",
        "AVISaveA",
        "CreateEditableStream",
    ];
    const SLOT: u32 = 0x1F0;
    const AVIERR_BADHANDLE: u32 = 0x8004_406C;
    let mut data = [0; 0x200];
    put(&mut data, 0, b"AVIFIL32.DLL\0");
    let mut at = 0x10;
    let mut offsets = Vec::new();
    for name in NAMES {
        put(&mut data, at, name.as_bytes());
        offsets.push(at as u32);
        at += name.len() + 1;
    }
    let exe = program(
        &[(
            "KERNEL32.dll",
            &["ExitProcess", "LoadLibraryA", "GetProcAddress"],
        )],
        &data,
        |a, l| {
            let mut done = a.create_label();
            a.xor(ebx, ebx)?;
            call(a, l.import(1), &[l.at(0) as i32])?;
            a.mov(esi, eax)?;
            for &offset in &offsets {
                a.push(l.at(offset) as i32)?;
                a.push(esi)?;
                a.call(l.import(2))?;
                a.test(eax, eax)?;
                a.setne(cl)?;
                a.movzx(ecx, cl)?;
                a.add(ebx, ecx)?;
            }
            a.mov(dword_ptr(l.at(SLOT)), 0x1234)?;
            a.push(l.at(offsets[0]) as i32)?;
            a.push(esi)?;
            a.call(l.import(2))?;
            a.test(eax, eax)?;
            a.je(done)?;
            for arg in [l.at(SLOT) as i32, 0, 0, 0] {
                a.push(arg)?;
            }
            a.call(eax)?;
            a.cmp(eax, AVIERR_BADHANDLE as i32)?;
            a.jne(done)?;
            a.cmp(dword_ptr(l.at(SLOT)), 0x1234)?;
            a.jne(done)?;
            a.or(ebx, 0x80)?;
            a.set_label(&mut done)?;
            a.push(ebx)?;
            a.call(l.import(0))?;
            a.int3()
        },
    );
    for core in CORES {
        let mut cpu = machine("avifil32-binds", core, &[("T.EXE", exe.clone())], |_| {});
        run_to_exit(&mut cpu, 1_000, |_| {});
        assert_eq!(cpu.errorlevel, 0x8E, "{core:?}: {:?}", printed(&cpu));
    }
}

#[test]
fn avifile_open_w_reads_utf16_and_checks_handler_and_sharing() {
    let log = include_str!("data/avi-open-win98.txt");
    let wide = log.split_once("\nW\n").unwrap().1;
    let error_after = |label: &str| {
        let suffix = wide.split_once(label).unwrap().1;
        let (code, result) = suffix.lines().next().unwrap().split_once(' ').unwrap();
        assert_eq!(result, "null");
        u32::from_str_radix(code, 16).unwrap() as i32
    };
    let unknown = error_after("unknown create ");
    let denied = error_after("first mode 00000010 object\nopen 00000000 object\nsecond ");
    // File pointer, second pointer, and an unregistered CLSID.
    let mut data = vec![0; 24];
    data[8] = 1;
    for unit in "C:\\café.avi\0".encode_utf16() {
        data.extend(unit.to_le_bytes());
    }
    let empty = data.len() as u32;
    for unit in "C:\\OUTW.AVI\0".encode_utf16() {
        data.extend(unit.to_le_bytes());
    }
    let exe = program(
        &[
            ("KERNEL32.dll", &["ExitProcess"]),
            (
                "AVIFIL32.dll",
                &[
                    "AVIFileInit",
                    "AVIFileOpenW",
                    "AVIFileRelease",
                    "AVIFileExit",
                ],
            ),
        ],
        &data,
        |a, l| {
            let mut failed = a.create_label();
            a.call(l.import(1))?;
            let out = l.at(0) as i32;
            let name = l.at(24) as i32;
            // Opening an existing clip for writing must not truncate it.
            for mode in [1, 2] {
                call(a, l.import(2), &[out, name, mode, 0])?;
                a.test(eax, eax)?;
                a.jne(failed)?;
                a.push(dword_ptr(l.at(0)))?;
                a.call(l.import(3))?;
            }
            // A failed create must leave the clip readable.
            call(a, l.import(2), &[out, name, 0x1001, l.at(8) as i32])?;
            a.cmp(eax, unknown)?;
            a.jne(failed)?;
            call(a, l.import(2), &[out, name, 0x10, 0])?;
            a.test(eax, eax)?;
            a.jne(failed)?;
            a.cmp(dword_ptr(l.at(0)), 0)?;
            a.je(failed)?;
            call(a, l.import(2), &[l.at(4) as i32, name, 0x40, 0])?;
            a.cmp(eax, denied)?;
            a.jne(failed)?;
            a.push(dword_ptr(l.at(0)))?;
            a.call(l.import(3))?;
            call(a, l.import(2), &[out, l.at(empty) as i32, 0x1011, 0])?;
            a.test(eax, eax)?;
            a.jne(failed)?;
            a.push(dword_ptr(l.at(0)))?;
            a.call(l.import(3))?;
            a.call(l.import(4))?;
            call(a, l.import(0), &[0])?;
            a.set_label(&mut failed)?;
            call(a, l.import(0), &[1])?;
            a.int3()
        },
    );
    for core in CORES {
        let files = [("T.EXE", exe.clone()), ("café.avi", rgb555_avi())];
        let mut cpu = machine("avi-wide", core, &files, |_| {});
        run_to_exit(&mut cpu, 1_000, |_| {});
        assert_eq!(cpu.errorlevel, 0, "{core:?}: {:?}", printed(&cpu));
        let written = scratch_path("avi-wide").join("OUTW.AVI");
        assert_eq!(fs::metadata(written).unwrap().len(), 0);
    }
}

#[test]
fn avifile_open_follows_win98_on_existing_files_and_names() {
    let log = include_str!("data/avi-open-win98.txt");
    let more = log.split_once("\nX\n").unwrap().1;
    let code_after = |label: &str| {
        let suffix = more.split_once(label).unwrap().1;
        let code = suffix.split(' ').next().unwrap();
        u32::from_str_radix(code, 16).unwrap() as i32
    };
    let unsupported = code_after("\ncreate stream ");
    let missing = code_after("\nstream missing ");
    // Output pointers, then an AVISTREAMINFOA for a video stream.
    let mut data = vec![0; 8];
    data.extend(0x7364_6976u32.to_le_bytes());
    data.resize(8 + 140, 0);
    let cafe = data.len() as u32;
    data.extend(b"C:\\caf\xe9.avi\0");
    let don = data.len() as u32;
    data.extend(b"C:\\DON\x92T.AVI\0");
    let wide_don = data.len() as u32;
    for unit in "C:\\DON\u{2019}T.AVI\0".encode_utf16() {
        data.extend(unit.to_le_bytes());
    }
    let absent = data.len() as u32;
    data.extend(b"C:\\ABSENT.AVI\0");
    let exe = program(
        &[
            ("KERNEL32.dll", &["ExitProcess", "CopyFileA"]),
            (
                "AVIFIL32.dll",
                &[
                    "AVIFileInit",
                    "AVIFileOpenW",
                    "AVIFileOpenA",
                    "AVIFileRelease",
                    "AVIFileCreateStreamA",
                    "AVIStreamOpenFromFileA",
                    "AVIFileExit",
                ],
            ),
        ],
        &data,
        |a, l| {
            let out = l.at(0) as i32;
            let other = l.at(4) as i32;
            a.xor(ebx, ebx)?;
            a.call(l.import(2))?;
            // A W name goes through code page 1252: U+2019 is byte 92h.
            call(a, l.import(1), &[l.at(cafe) as i32, l.at(don) as i32, 0])?;
            call(a, l.import(3), &[out, l.at(wide_don) as i32, 0, 0])?;
            check_eax(a, 0, 0)?;
            a.push(dword_ptr(l.at(0)))?;
            a.call(l.import(5))?;
            // A file that was there, opened to write, takes no new stream.
            call(a, l.import(4), &[out, l.at(cafe) as i32, 2, 0])?;
            check_eax(a, 0, 1)?;
            a.push(l.at(8) as i32)?;
            a.push(other)?;
            a.push(dword_ptr(l.at(0)))?;
            a.call(l.import(6))?;
            check_eax(a, unsupported, 2)?;
            a.push(dword_ptr(l.at(0)))?;
            a.call(l.import(5))?;
            // A create over it, released with no stream, leaves it alone.
            call(a, l.import(4), &[out, l.at(cafe) as i32, 0x1001, 0])?;
            check_eax(a, 0, 3)?;
            a.push(dword_ptr(l.at(0)))?;
            a.call(l.import(5))?;
            // The stream wrapper leaves its output alone for a missing file.
            a.mov(dword_ptr(l.at(4)), 1)?;
            call(a, l.import(7), &[other, l.at(absent) as i32, 0x7364_6976, 0, 0, 0])?;
            check_eax(a, missing, 4)?;
            a.cmp(dword_ptr(l.at(4)), 1)?;
            let mut changed = a.create_label();
            a.jne(changed)?;
            a.or(ebx, 1 << 5)?;
            a.set_label(&mut changed)?;
            a.call(l.import(8))?;
            a.push(ebx)?;
            a.call(l.import(0))?;
            a.int3()
        },
    );
    for core in CORES {
        let files = [("T.EXE", exe.clone()), ("café.avi", rgb555_avi())];
        let mut cpu = machine("avi-existing", core, &files, |_| {});
        run_to_exit(&mut cpu, 1_000, |_| {});
        assert_eq!(cpu.errorlevel, 0x3F, "{core:?}: {:?}", printed(&cpu));
        let clip = scratch_path("avi-existing").join("café.avi");
        assert_eq!(fs::read(clip).unwrap(), rgb555_avi());
    }
}
