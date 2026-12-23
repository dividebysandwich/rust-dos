//! Raw DDE messages and their data on the built-in Windows, between two
//! processes and in one. Global memory is private to a process on
//! Windows 98 SE, with and without GMEM_DDESHARE. USER gives the process
//! that reads an EXECUTE, POKE, ADVISE or DATA a block of its own with
//! the data's bytes, and neither process sees what the other writes to
//! its block, or loses its block when the other frees its own.
//! PackDDElParam gives two words for an ACK. The text of WM_GETTEXT
//! and SetWindowTextA crosses between the processes too.
//!
//! In one process both ends have the same handle here. On Windows 98 SE
//! only EXECUTE has that, and the others are copied.
//!
//! The programs are PE files made with rust-dos-pe's builder, their code
//! assembled with iced. Their windows are of the system's STATIC class
//! and aren't shown, and the messages are taken without being
//! dispatched. T.EXE starts C.EXE and ends with both programs' checks as
//! the bits of its exit code. A program whose check fails still sends
//! what the other one waits for.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

const BASE: u32 = 0x40_0000;

const WM_DDE_ADVISE: i32 = 0x3E2;
const WM_DDE_ACK: i32 = 0x3E4;
const WM_DDE_DATA: i32 = 0x3E5;
const WM_DDE_REQUEST: i32 = 0x3E6;
const WM_DDE_POKE: i32 = 0x3E7;
const WM_DDE_EXECUTE: i32 = 0x3E8;
/// C.EXE to T.EXE: its window, in wParam.
const WM_READY: i32 = 0x8000;
/// C.EXE to T.EXE: it is done with the data.
const WM_DONE: i32 = 0x8001;
/// T.EXE to C.EXE: go on, with what the test needs in lParam.
const WM_GO: i32 = 0x8002;

const GMEM_MOVEABLE: i32 = 0x0002;
const GMEM_ZEROINIT: i32 = 0x0040;
const GMEM_DDESHARE: i32 = 0x2000;

/// The data's size, and the dword it is filled with: at first, by a
/// later write of its sender, and by its reader.
const SIZE: i32 = 64;
const FIRST: i32 = 0x1122_3344;
const LATER: i32 = 0x5566_7788;
const MARK: i32 = 0x0BAD_F00D;

/// What the outputs of UnpackDDElParam hold before the call.
const UNTOUCHED: i32 = 0xDEAD;

// The data's layout.

const CHILD: u32 = 0x00;
const STATIC: u32 = 0x10;
const PARENT_TITLE: u32 = 0x18;
const CHILD_TITLE: u32 = 0x20;
const ITEM: u32 = 0x28;
const STARTUP: u32 = 0x40;
const PROCESS: u32 = 0x90;
const EXIT_CODE: u32 = 0xA0;
const MSG: u32 = 0xB0;
const MSG_WPARAM: u32 = MSG + 8;
const MSG_LPARAM: u32 = MSG + 12;
/// This program's window, and the other program's.
const WINDOW: u32 = 0xD0;
const PEER: u32 = 0xD4;
const ATOM: u32 = 0xD8;
/// The sender's block, and the lParam it goes with.
const BLOCK: u32 = 0xDC;
const PACKED: u32 = 0xE0;
/// UnpackDDElParam's outputs.
const LOW: u32 = 0xE4;
const HIGH: u32 = 0xE8;
/// The lParam of a message looked at but not taken, or taken first.
const PEEKED: u32 = 0xEC;
/// The high word of an ACK's lParam.
const WORD: u32 = 0xF0;
/// Not 0 once a check failed in a loop, and the loop's counters.
const BAD: u32 = 0xF4;
const LEFT: u32 = 0xF8;
const BATCHES: u32 = 0xFC;
/// The handles of two EXECUTEs: T.EXE's own, or in C.EXE the second one.
const COMMANDS_1: u32 = 0x100;
const COMMANDS_2: u32 = 0x104;
/// What T.EXE logs when the messages wait, and before it goes on.
const WAITS: u32 = 0x110;
const GOES_ON: u32 = 0x120;
/// Text the other process's window gives or gets
/// (`text_crosses_processes`).
const GOT_TEXT: u32 = 0x130;
const NEW_TEXT: u32 = 0x140;

const KERNEL32: &[&str] = &[
    "ExitProcess",
    "CreateProcessA",
    "WaitForSingleObject",
    "GetExitCodeProcess",
    "Sleep",
    "GlobalAddAtomA",
    "GlobalAlloc",
    "GlobalFree",
    "GlobalLock",
    "GlobalSize",
    "GlobalUnlock",
    "OutputDebugStringA",
];
const USER32: &[&str] = &[
    "CreateWindowExA",
    "DestroyWindow",
    "FindWindowA",
    "FreeDDElParam",
    "GetMessageA",
    "PeekMessageA",
    "PostMessageA",
    "PackDDElParam",
    "ReuseDDElParam",
    "UnpackDDElParam",
    "SendMessageA",
    "SetWindowTextA",
    "GetWindowTextA",
];

/// Where a program's data and imports are, for its code.
struct Layout {
    data: u32,
    names: Vec<&'static str>,
    iat: Vec<u32>,
}

impl Layout {
    /// The address of byte `offset` of the data.
    fn at(&self, offset: u32) -> u64 {
        (self.data + offset) as u64
    }

    /// The import address table slot of the function `name`.
    fn f(&self, name: &str) -> AsmMemoryOperand {
        let i = self.names.iter().position(|n| *n == name).unwrap();
        dword_ptr(self.iat[i] as u64)
    }
}

/// An argument of `call`.
#[derive(Clone, Copy)]
enum Arg {
    /// A value.
    I(i32),
    /// The address of a place in the data.
    At(u32),
    /// The dword at a place in the data.
    Val(u32),
}

/// Call the function `name` with `args`, the first one first.
fn call(a: &mut CodeAssembler, l: &Layout, name: &str, args: &[Arg]) -> Result<(), IcedError> {
    for arg in args.iter().rev() {
        match *arg {
            Arg::I(v) => a.push(v)?,
            Arg::At(at) => a.push(l.at(at) as i32)?,
            Arg::Val(at) => a.push(dword_ptr(l.at(at)))?,
        }
    }
    a.call(l.f(name))
}

/// A program with the imports above and the code `f` makes. EBX is 0 at
/// the start, and the code keeps its checks' bits there.
fn program(f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>) -> Vec<u8> {
    let mut data = vec![0u8; 0x150];
    let texts: [(u32, &[u8]); 7] = [
        (CHILD, b"C.EXE"),
        (STATIC, b"STATIC"),
        (PARENT_TITLE, b"DdeT"),
        (CHILD_TITLE, b"DdeC"),
        (ITEM, b"DdeItem"),
        (WAITS, b"DdeWaits"),
        (GOES_ON, b"DdeGoesOn"),
    ];
    for (at, text) in texts {
        data[at as usize..at as usize + text.len()].copy_from_slice(text);
    }
    data[STARTUP as usize] = 68;
    let mut b = Builder::exe(BASE);
    let lists: Vec<Vec<Imp>> = [KERNEL32, USER32]
        .iter()
        .map(|names| names.iter().map(|n| Imp::Name(n)).collect())
        .collect();
    let dlls: Vec<(&str, &[Imp])> = ["KERNEL32.DLL", "USER32.DLL"]
        .into_iter()
        .zip(&lists)
        .map(|(dll, list)| (dll, list.as_slice()))
        .collect();
    let iat = b.imports(&dlls).concat();
    let data_rva = b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let layout = Layout {
        data: BASE + data_rva,
        names: [KERNEL32, USER32].concat(),
        iat,
    };
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    a.xor(ebx, ebx).unwrap();
    f(&mut a, &layout).unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    b.section(".text", &code, flags);
    b.entry(code_rva);
    b.build()
}

/// Run T.EXE, with `child` as C.EXE if there is one, to its end: its
/// exit code.
fn run(test: &str, parent: Vec<u8>, child: Option<Vec<u8>>) -> u8 {
    run_to_end(test, &mut machine(test, parent, child))
}

/// A machine that starts T.EXE, with `child` as C.EXE if there is one.
fn machine(test: &str, parent: Vec<u8>, child: Option<Vec<u8>>) -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_dde").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), parent).unwrap();
    if let Some(child) = child {
        fs::write(base.join("C.EXE"), child).unwrap();
    }
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

/// Run T.EXE to its end, for at most 100 million instructions: its exit
/// code.
fn run_to_end(test: &str, cpu: &mut Cpu) -> u8 {
    for _ in 0..1000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            crate::assert_ended_by_itself(cpu);
            return cpu.errorlevel;
        }
    }
    let console = cpu.host_console.as_ref().unwrap();
    panic!(
        "{test}: T.EXE didn't end: {}",
        String::from_utf8_lossy(&console.stdout)
    );
}

/// A window with the title at `title`, not shown, kept at WINDOW.
fn create_window(a: &mut CodeAssembler, l: &Layout, title: u32) -> Result<(), IcedError> {
    let mut args = [Arg::I(0); 12];
    args[1] = Arg::At(STATIC);
    args[2] = Arg::At(title);
    args[10] = Arg::I(BASE as i32);
    call(a, l, "CreateWindowExA", &args)?;
    a.mov(dword_ptr(l.at(WINDOW)), eax)
}

/// Post `msg` to the window at PEER, with this program's window and
/// `lparam`.
fn post(a: &mut CodeAssembler, l: &Layout, msg: i32, lparam: Arg) -> Result<(), IcedError> {
    let args = [Arg::Val(PEER), Arg::I(msg), Arg::Val(WINDOW), lparam];
    call(a, l, "PostMessageA", &args)
}

/// Wait for a message `msg` and take it, leaving the others.
fn take(a: &mut CodeAssembler, l: &Layout, msg: i32) -> Result<(), IcedError> {
    let args = [Arg::At(MSG), Arg::I(0), Arg::I(msg), Arg::I(msg)];
    call(a, l, "GetMessageA", &args)
}

/// The item's atom, kept at ATOM.
fn add_item(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    call(a, l, "GlobalAddAtomA", &[Arg::At(ITEM)])?;
    a.movzx(eax, ax)?;
    a.mov(dword_ptr(l.at(ATOM)), eax)
}

/// Fill the SIZE bytes at EDI with `value`.
fn fill(a: &mut CodeAssembler, value: i32) -> Result<(), IcedError> {
    let mut next = a.create_label();
    a.mov(ecx, SIZE / 4)?;
    a.set_label(&mut next)?;
    a.mov(dword_ptr(edi + ecx * 4 - 4), value)?;
    a.dec(ecx)?;
    a.jnz(next)
}

/// Fill this program's block, at BLOCK, with `value`.
fn write_block(a: &mut CodeAssembler, l: &Layout, value: i32) -> Result<(), IcedError> {
    call(a, l, "GlobalLock", &[Arg::Val(BLOCK)])?;
    a.mov(edi, eax)?;
    fill(a, value)?;
    call(a, l, "GlobalUnlock", &[Arg::Val(BLOCK)])
}

/// A block allocated with `flags` and filled with FIRST, kept at BLOCK.
fn make_block(a: &mut CodeAssembler, l: &Layout, flags: i32) -> Result<(), IcedError> {
    call(a, l, "GlobalAlloc", &[Arg::I(flags), Arg::I(SIZE)])?;
    a.mov(dword_ptr(l.at(BLOCK)), eax)?;
    write_block(a, l, FIRST)
}

/// Go to `failed` unless the handle at `handle` is a block of this
/// process, of SIZE bytes or more, filled with `value`. GlobalSize comes
/// first: GlobalLock gives any other value that could be a fixed block's
/// handle back as its address. EDI is the block's address after this,
/// and the block is still locked.
fn check_block(
    a: &mut CodeAssembler,
    l: &Layout,
    handle: u32,
    value: i32,
    failed: CodeLabel,
) -> Result<(), IcedError> {
    call(a, l, "GlobalSize", &[Arg::Val(handle)])?;
    a.cmp(eax, SIZE)?;
    a.jb(failed)?;
    call(a, l, "GlobalLock", &[Arg::Val(handle)])?;
    a.test(eax, eax)?;
    a.jz(failed)?;
    a.mov(edi, eax)?;
    let mut next = a.create_label();
    a.mov(ecx, SIZE / 4)?;
    a.set_label(&mut next)?;
    a.cmp(dword_ptr(edi + ecx * 4 - 4), value)?;
    a.jne(failed)?;
    a.dec(ecx)?;
    a.jnz(next)
}

/// Unlock the handle at `handle` and free it: go to `failed` unless
/// GlobalFree gives 0.
fn free_block(
    a: &mut CodeAssembler,
    l: &Layout,
    handle: u32,
    failed: CodeLabel,
) -> Result<(), IcedError> {
    call(a, l, "GlobalUnlock", &[Arg::Val(handle)])?;
    call(a, l, "GlobalFree", &[Arg::Val(handle)])?;
    a.test(eax, eax)?;
    a.jnz(failed)
}

/// Go to `failed` unless EAX is `value`.
fn check_eax(
    a: &mut CodeAssembler,
    l: &Layout,
    value: Arg,
    failed: CodeLabel,
) -> Result<(), IcedError> {
    match value {
        Arg::I(v) => a.cmp(eax, v)?,
        Arg::At(at) => a.cmp(eax, l.at(at) as i32)?,
        Arg::Val(at) => a.cmp(eax, dword_ptr(l.at(at)))?,
    }
    a.jne(failed)
}

/// UnpackDDElParam of `lparam`, with UNTOUCHED in both outputs before the
/// call: go to `failed` unless it gives `result` and the outputs are
/// `low` and `high` after it.
fn check_unpack(
    a: &mut CodeAssembler,
    l: &Layout,
    (msg, lparam): (i32, Arg),
    (result, low, high): (i32, Arg, Arg),
    failed: CodeLabel,
) -> Result<(), IcedError> {
    a.mov(dword_ptr(l.at(LOW)), UNTOUCHED)?;
    a.mov(dword_ptr(l.at(HIGH)), UNTOUCHED)?;
    let args = [Arg::I(msg), lparam, Arg::At(LOW), Arg::At(HIGH)];
    call(a, l, "UnpackDDElParam", &args)?;
    check_eax(a, l, Arg::I(result), failed)?;
    a.mov(eax, dword_ptr(l.at(LOW)))?;
    check_eax(a, l, low, failed)?;
    a.mov(eax, dword_ptr(l.at(HIGH)))?;
    check_eax(a, l, high, failed)
}

/// Set `bit` in EBX if the checks before it passed, and make the place
/// `failed` the code after it.
fn passed(a: &mut CodeAssembler, bit: i32, mut failed: CodeLabel) -> Result<(), IcedError> {
    a.or(ebx, bit)?;
    a.set_label(&mut failed)?;
    a.nop()
}

/// T.EXE's start with C.EXE: its window made, then C.EXE started, with
/// its process handle kept at PROCESS.
fn start_child(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    create_window(a, l, PARENT_TITLE)?;
    let mut args = [Arg::I(0); 10];
    args[1] = Arg::At(CHILD);
    args[8] = Arg::At(STARTUP);
    args[9] = Arg::At(PROCESS);
    call(a, l, "CreateProcessA", &args)
}

/// Wait for C.EXE's window, and keep it at PEER.
fn meet_child(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    take(a, l, WM_READY)?;
    a.mov(eax, dword_ptr(l.at(MSG_WPARAM)))?;
    a.mov(dword_ptr(l.at(PEER)), eax)
}

/// T.EXE's window, for C.EXE, kept at PEER.
fn find_parent(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    call(a, l, "FindWindowA", &[Arg::I(0), Arg::At(PARENT_TITLE)])?;
    a.mov(dword_ptr(l.at(PEER)), eax)
}

/// C.EXE's start: its window, sent to T.EXE.
fn meet_parent(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    create_window(a, l, CHILD_TITLE)?;
    find_parent(a, l)?;
    post(a, l, WM_READY, Arg::I(0))
}

/// Wait until C.EXE ends. Bit 7 is set if the wait gives something else
/// than 0, so nothing shows that C.EXE ended. Without that bit, a C.EXE
/// that still runs could pass a test that expects 3: the low byte of its
/// exit code is 3 then (STILL_ACTIVE, 103h).
fn wait_for_child(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    let args = [Arg::Val(PROCESS), Arg::I(-1)];
    call(a, l, "WaitForSingleObject", &args)?;
    let mut ended = a.create_label();
    a.test(eax, eax)?;
    a.jz(ended)?;
    a.or(ebx, 0x80)?;
    a.set_label(&mut ended)?;
    a.nop()
}

/// T.EXE's end: both programs' bits, once C.EXE ended.
fn finish_with_child(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    wait_for_child(a, l)?;
    let args = [Arg::Val(PROCESS), Arg::At(EXIT_CODE)];
    call(a, l, "GetExitCodeProcess", &args)?;
    a.or(ebx, dword_ptr(l.at(EXIT_CODE)))?;
    finish(a, l)
}

/// The end, with the checks' bits.
fn finish(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    a.push(ebx)?;
    a.call(l.f("ExitProcess"))?;
    a.int3()
}

/// PackDDElParam(msg, BLOCK, ATOM), kept at PACKED.
fn pack_block(a: &mut CodeAssembler, l: &Layout, msg: i32) -> Result<(), IcedError> {
    let args = [Arg::I(msg), Arg::Val(BLOCK), Arg::Val(ATOM)];
    call(a, l, "PackDDElParam", &args)?;
    a.mov(dword_ptr(l.at(PACKED)), eax)
}

/// Pack an ACK with the status 8000h and the handle at `handle`, and
/// post it.
fn post_ack(a: &mut CodeAssembler, l: &Layout, handle: u32) -> Result<(), IcedError> {
    let pack = [Arg::I(WM_DDE_ACK), Arg::I(0x8000), Arg::Val(handle)];
    call(a, l, "PackDDElParam", &pack)?;
    a.mov(dword_ptr(l.at(PACKED)), eax)?;
    post(a, l, WM_DDE_ACK, Arg::Val(PACKED))
}

/// Copy the dword at `from` to `to`.
fn copy(a: &mut CodeAssembler, l: &Layout, from: u32, to: u32) -> Result<(), IcedError> {
    a.mov(eax, dword_ptr(l.at(from)))?;
    a.mov(dword_ptr(l.at(to)), eax)
}

/// Allocate `size` zeroed bytes, for the reason read_data gives.
fn make_room(a: &mut CodeAssembler, l: &Layout, size: i32) -> Result<(), IcedError> {
    let room = [Arg::I(GMEM_ZEROINIT), Arg::I(size)];
    call(a, l, "GlobalAlloc", &room)
}

/// Take `msg` and unpack it, with the item's atom and a block filled
/// with `value`: bit 0. Then write to the block and free it: bit 1. The
/// zeroed block made first is there so that an address in the sender's
/// heap is expected to be memory of this process too, with other bytes,
/// as it was on Windows 98 SE. Reading the sender's address as if it
/// were this process's then fails a check, instead of ending the
/// program with a page fault.
fn read_data(a: &mut CodeAssembler, l: &Layout, msg: i32, value: i32) -> Result<(), IcedError> {
    let own = [Arg::I(GMEM_ZEROINIT), Arg::I(0x1_0000)];
    call(a, l, "GlobalAlloc", &own)?;
    add_item(a, l)?;
    take(a, l, msg)?;
    let failed = a.create_label();
    let args = [
        Arg::I(msg),
        Arg::Val(MSG_LPARAM),
        Arg::At(LOW),
        Arg::At(HIGH),
    ];
    call(a, l, "UnpackDDElParam", &args)?;
    check_eax(a, l, Arg::I(1), failed)?;
    a.mov(eax, dword_ptr(l.at(HIGH)))?;
    check_eax(a, l, Arg::Val(ATOM), failed)?;
    check_block(a, l, LOW, value, failed)?;
    a.or(ebx, 1)?;
    fill(a, MARK)?;
    free_block(a, l, LOW, failed)?;
    passed(a, 2, failed)
}

/// T.EXE sends `msg` with a block allocated with `flags`, which C.EXE
/// reads, writes to and frees. With `write_after_pack` it also writes to
/// the block after PackDDElParam. Bit 2: T.EXE's block still has T.EXE's
/// bytes after that, and T.EXE can free it.
fn send_data(test: &str, msg: i32, flags: i32, write_after_pack: bool) -> u8 {
    let value = if write_after_pack { LATER } else { FIRST };
    let parent = program(|a, l| {
        add_item(a, l)?;
        start_child(a, l)?;
        meet_child(a, l)?;
        make_block(a, l, flags)?;
        pack_block(a, l, msg)?;
        if write_after_pack {
            write_block(a, l, LATER)?;
        }
        post(a, l, msg, Arg::Val(PACKED))?;
        take(a, l, WM_DONE)?;
        let failed = a.create_label();
        check_block(a, l, BLOCK, value, failed)?;
        free_block(a, l, BLOCK, failed)?;
        passed(a, 4, failed)?;
        finish_with_child(a, l)
    });
    let child = program(|a, l| {
        meet_parent(a, l)?;
        read_data(a, l, msg, value)?;
        post(a, l, WM_DONE, Arg::I(0))?;
        finish(a, l)
    });
    run(test, parent, Some(child))
}

#[test]
fn dde_data_reaches_another_process_as_a_block_of_its_own() {
    // ADVISE and DATA weren't measured without GMEM_DDESHARE, only POKE:
    // that they arrive the same way is our own rule.
    let mut results = Vec::new();
    for (name, msg) in [
        ("poke", WM_DDE_POKE),
        ("advise", WM_DDE_ADVISE),
        ("data", WM_DDE_DATA),
    ] {
        for (kind, flags) in [
            ("shared", GMEM_MOVEABLE | GMEM_DDESHARE),
            ("private", GMEM_MOVEABLE),
        ] {
            let test = format!("{name}_{kind}");
            let bits = send_data(&test, msg, flags, false);
            results.push((test, bits));
        }
    }
    assert!(results.iter().all(|(_, bits)| *bits == 7), "{results:?}");
}

#[test]
fn dde_data_written_after_it_is_packed_reaches_another_process() {
    // The data's bytes are copied when the message is posted, so what
    // its sender writes between PackDDElParam and PostMessage arrives.
    // When Windows copies them wasn't measured: this is our own rule.
    let flags = GMEM_MOVEABLE | GMEM_DDESHARE;
    assert_eq!(send_data("after_pack", WM_DDE_POKE, flags, true), 7);
}

#[test]
fn dde_data_outlives_the_process_that_posted_it() {
    // C.EXE posts its data and ends before T.EXE takes the message: the
    // first wait shows that it had ended. Its exit code is 0, and a page
    // fault in it makes T.EXE's FFh.
    let parent = program(|a, l| {
        start_child(a, l)?;
        wait_for_child(a, l)?;
        read_data(a, l, WM_DDE_POKE, FIRST)?;
        finish_with_child(a, l)
    });
    let child = program(|a, l| {
        find_parent(a, l)?;
        add_item(a, l)?;
        make_block(a, l, GMEM_MOVEABLE | GMEM_DDESHARE)?;
        pack_block(a, l, WM_DDE_POKE)?;
        post(a, l, WM_DDE_POKE, Arg::Val(PACKED))?;
        finish(a, l)
    });
    assert_eq!(run("poster_ends", parent, Some(child)), 3);
}

#[test]
fn dde_commands_reach_another_process_and_their_handle_comes_back() {
    let parent = program(|a, l| {
        start_child(a, l)?;
        meet_child(a, l)?;
        make_block(a, l, GMEM_MOVEABLE | GMEM_DDESHARE)?;
        post(a, l, WM_DDE_EXECUTE, Arg::Val(BLOCK))?;
        take(a, l, WM_DDE_ACK)?;
        // Bit 2: the ACK gives the handle T.EXE posted, which Microsoft's
        // documentation has it free. Windows 98 SE gave a 16-bit value
        // here: this difference is on purpose.
        let failed = a.create_label();
        let ack = (WM_DDE_ACK, Arg::Val(MSG_LPARAM));
        let gives = (1, Arg::I(0x8000), Arg::Val(BLOCK));
        check_unpack(a, l, ack, gives, failed)?;
        passed(a, 4, failed)?;
        // Bit 3: T.EXE's block doesn't have what C.EXE wrote to its own.
        let failed = a.create_label();
        check_block(a, l, BLOCK, FIRST, failed)?;
        free_block(a, l, BLOCK, failed)?;
        passed(a, 8, failed)?;
        finish_with_child(a, l)
    });
    let child = program(|a, l| {
        meet_parent(a, l)?;
        // Bit 0: looking at the message twice and then taking it gives
        // one handle. This wasn't measured: it's our own rule.
        let mut wait = a.create_label();
        let mut there = a.create_label();
        let peek = [
            Arg::At(MSG),
            Arg::I(0),
            Arg::I(WM_DDE_EXECUTE),
            Arg::I(WM_DDE_EXECUTE),
            Arg::I(0),
        ];
        a.set_label(&mut wait)?;
        call(a, l, "PeekMessageA", &peek)?;
        a.test(eax, eax)?;
        a.jnz(there)?;
        call(a, l, "Sleep", &[Arg::I(10)])?;
        a.jmp(wait)?;
        a.set_label(&mut there)?;
        a.mov(eax, dword_ptr(l.at(MSG_LPARAM)))?;
        a.mov(dword_ptr(l.at(PEEKED)), eax)?;
        call(a, l, "PeekMessageA", &peek)?;
        // Kept in ESI, as the take below writes to the same MSG.
        a.mov(esi, dword_ptr(l.at(MSG_LPARAM)))?;
        take(a, l, WM_DDE_EXECUTE)?;
        let failed = a.create_label();
        a.mov(eax, esi)?;
        check_eax(a, l, Arg::Val(PEEKED), failed)?;
        a.mov(eax, dword_ptr(l.at(MSG_LPARAM)))?;
        check_eax(a, l, Arg::Val(PEEKED), failed)?;
        passed(a, 1, failed)?;
        // Bit 1: it is a block of C.EXE's with the commands. C.EXE then
        // writes to it.
        let failed = a.create_label();
        check_block(a, l, MSG_LPARAM, FIRST, failed)?;
        fill(a, MARK)?;
        call(a, l, "GlobalUnlock", &[Arg::Val(MSG_LPARAM)])?;
        passed(a, 2, failed)?;
        let pack = [Arg::I(WM_DDE_ACK), Arg::I(0x8000), Arg::Val(MSG_LPARAM)];
        call(a, l, "PackDDElParam", &pack)?;
        a.mov(dword_ptr(l.at(PACKED)), eax)?;
        post(a, l, WM_DDE_ACK, Arg::Val(PACKED))?;
        finish(a, l)
    });
    assert_eq!(run("execute", parent, Some(child)), 0xF);
}

#[test]
fn dde_data_keeps_its_handle_in_one_process() {
    // Bits 0 to 2: POKE, ADVISE and DATA. Windows 98 SE copies their
    // data in one process too: this difference is on purpose. Bit 3:
    // EXECUTE, and bit 4: the handle in its ACK. On Windows 98 SE too,
    // EXECUTE keeps its handle in one process. Its ACK gave a 16-bit
    // value.
    let code = program(|a, l| {
        create_window(a, l, PARENT_TITLE)?;
        a.mov(dword_ptr(l.at(PEER)), eax)?;
        add_item(a, l)?;
        make_block(a, l, GMEM_MOVEABLE | GMEM_DDESHARE)?;
        for (i, msg) in [WM_DDE_POKE, WM_DDE_ADVISE, WM_DDE_DATA]
            .into_iter()
            .enumerate()
        {
            pack_block(a, l, msg)?;
            post(a, l, msg, Arg::Val(PACKED))?;
            take(a, l, msg)?;
            let failed = a.create_label();
            let message = (msg, Arg::Val(MSG_LPARAM));
            let gives = (1, Arg::Val(BLOCK), Arg::Val(ATOM));
            check_unpack(a, l, message, gives, failed)?;
            passed(a, 1 << i, failed)?;
        }
        post(a, l, WM_DDE_EXECUTE, Arg::Val(BLOCK))?;
        take(a, l, WM_DDE_EXECUTE)?;
        let failed = a.create_label();
        a.mov(eax, dword_ptr(l.at(MSG_LPARAM)))?;
        check_eax(a, l, Arg::Val(BLOCK), failed)?;
        passed(a, 8, failed)?;
        let pack = [Arg::I(WM_DDE_ACK), Arg::I(0x8000), Arg::Val(MSG_LPARAM)];
        call(a, l, "PackDDElParam", &pack)?;
        a.mov(dword_ptr(l.at(PACKED)), eax)?;
        post(a, l, WM_DDE_ACK, Arg::Val(PACKED))?;
        take(a, l, WM_DDE_ACK)?;
        let failed = a.create_label();
        let ack = (WM_DDE_ACK, Arg::Val(MSG_LPARAM));
        let gives = (1, Arg::I(0x8000), Arg::Val(BLOCK));
        check_unpack(a, l, ack, gives, failed)?;
        passed(a, 16, failed)?;
        finish(a, l)
    });
    assert_eq!(run("one_process", code, None), 0x1F);
}

#[test]
fn the_ddelparam_functions_give_what_windows_98_gives() {
    // 1234h isn't a block's handle. Every value was measured on Windows
    // 98 SE, most of them with 1234h and 5678h.
    const WORDS: i32 = 0x5678_1234;
    let data_messages = [WM_DDE_ADVISE, WM_DDE_DATA, WM_DDE_POKE];
    let code = program(|a, l| {
        let pack = |msg| [Arg::I(msg), Arg::I(0x1234), Arg::I(0x5678)];
        // Bit 0: an ACK is packed as two words.
        let failed = a.create_label();
        call(a, l, "PackDDElParam", &pack(WM_DDE_ACK))?;
        check_eax(a, l, Arg::I(WORDS), failed)?;
        passed(a, 1, failed)?;
        // Bit 1: and unpacked as two words.
        let failed = a.create_label();
        let gives = (1, Arg::I(0x1234), Arg::I(0x5678));
        check_unpack(a, l, (WM_DDE_ACK, Arg::I(WORDS)), gives, failed)?;
        passed(a, 2, failed)?;
        // Bit 2: the messages with data can't be packed without a block.
        let failed = a.create_label();
        for msg in data_messages {
            call(a, l, "PackDDElParam", &pack(msg))?;
            check_eax(a, l, Arg::I(0), failed)?;
        }
        passed(a, 4, failed)?;
        // Bit 3: the 0 those calls give can't be unpacked, and the
        // outputs stay as they were.
        let failed = a.create_label();
        for msg in data_messages {
            let left = (0, Arg::I(UNTOUCHED), Arg::I(UNTOUCHED));
            check_unpack(a, l, (msg, Arg::I(0)), left, failed)?;
        }
        passed(a, 8, failed)?;
        // Bit 4: a REQUEST's lParam used again for an ACK.
        let failed = a.create_label();
        let reuse = [
            Arg::I(WORDS),
            Arg::I(WM_DDE_REQUEST),
            Arg::I(WM_DDE_ACK),
            Arg::I(0x8000),
            Arg::I(0x4321),
        ];
        call(a, l, "ReuseDDElParam", &reuse)?;
        check_eax(a, l, Arg::I(0x4321_8000), failed)?;
        passed(a, 16, failed)?;
        // Bit 5: a REQUEST has two words, and an EXECUTE its second
        // value.
        let failed = a.create_label();
        call(a, l, "PackDDElParam", &pack(WM_DDE_REQUEST))?;
        check_eax(a, l, Arg::I(WORDS), failed)?;
        check_unpack(a, l, (WM_DDE_REQUEST, Arg::I(WORDS)), gives, failed)?;
        call(a, l, "PackDDElParam", &pack(WM_DDE_EXECUTE))?;
        check_eax(a, l, Arg::I(0x5678), failed)?;
        let execute = (WM_DDE_EXECUTE, Arg::I(0x5678));
        let gives = (1, Arg::I(0), Arg::I(0x5678));
        check_unpack(a, l, execute, gives, failed)?;
        passed(a, 32, failed)?;
        finish(a, l)
    });
    assert_eq!(run("lparam", code, None), 0x3F);
}

#[test]
fn dde_data_can_be_packed_with_no_block() {
    // Our own rule: Microsoft's documentation allows a DATA with no
    // data, and packing one wasn't measured. It gives the item's atom
    // and no ID. With no atom either it gives 0, as when it fails.
    let code = program(|a, l| {
        add_item(a, l)?;
        a.mov(esi, eax)?;
        a.shl(esi, 16)?;
        // Bit 0: the atom in the high word, and 0 in the low one.
        let failed = a.create_label();
        let pack = [Arg::I(WM_DDE_DATA), Arg::I(0), Arg::Val(ATOM)];
        call(a, l, "PackDDElParam", &pack)?;
        a.mov(dword_ptr(l.at(PACKED)), eax)?;
        a.cmp(eax, esi)?;
        a.jne(failed)?;
        passed(a, 1, failed)?;
        // Bit 1: what it gave, unpacked: no block and the atom.
        let failed = a.create_label();
        let message = (WM_DDE_DATA, Arg::Val(PACKED));
        let gives = (1, Arg::I(0), Arg::Val(ATOM));
        check_unpack(a, l, message, gives, failed)?;
        passed(a, 2, failed)?;
        // Bit 2: with no atom.
        let failed = a.create_label();
        let pack = [Arg::I(WM_DDE_DATA), Arg::I(0), Arg::I(0)];
        call(a, l, "PackDDElParam", &pack)?;
        check_eax(a, l, Arg::I(0), failed)?;
        passed(a, 4, failed)?;
        finish(a, l)
    });
    assert_eq!(run("no_block", code, None), 7);
}

/// Unpack the message `msg` taken last: go to `failed` unless it has the
/// item's atom. Its handle is at LOW.
fn unpack_data(
    a: &mut CodeAssembler,
    l: &Layout,
    msg: i32,
    failed: CodeLabel,
) -> Result<(), IcedError> {
    let args = [
        Arg::I(msg),
        Arg::Val(MSG_LPARAM),
        Arg::At(LOW),
        Arg::At(HIGH),
    ];
    call(a, l, "UnpackDDElParam", &args)?;
    check_eax(a, l, Arg::I(1), failed)?;
    a.mov(eax, dword_ptr(l.at(HIGH)))?;
    check_eax(a, l, Arg::Val(ATOM), failed)
}

#[test]
fn dde_data_freed_before_it_is_posted_is_not_read() {
    // Our own rule, as this wasn't measured: if the sender frees its
    // block between PackDDElParam and PostMessage, the message has no
    // data. Bit 0: C.EXE can't unpack it. Bit 1: T.EXE could free its
    // block and post the message.
    let parent = program(|a, l| {
        add_item(a, l)?;
        start_child(a, l)?;
        meet_child(a, l)?;
        make_block(a, l, GMEM_MOVEABLE | GMEM_DDESHARE)?;
        pack_block(a, l, WM_DDE_POKE)?;
        call(a, l, "GlobalFree", &[Arg::Val(BLOCK)])?;
        a.mov(esi, eax)?;
        post(a, l, WM_DDE_POKE, Arg::Val(PACKED))?;
        let failed = a.create_label();
        check_eax(a, l, Arg::I(1), failed)?;
        a.test(esi, esi)?;
        a.jnz(failed)?;
        passed(a, 2, failed)?;
        finish_with_child(a, l)
    });
    let child = program(|a, l| {
        meet_parent(a, l)?;
        make_room(a, l, 0x1_0000)?;
        take(a, l, WM_DDE_POKE)?;
        let failed = a.create_label();
        let args = [
            Arg::I(WM_DDE_POKE),
            Arg::Val(MSG_LPARAM),
            Arg::At(LOW),
            Arg::At(HIGH),
        ];
        call(a, l, "UnpackDDElParam", &args)?;
        check_eax(a, l, Arg::I(0), failed)?;
        passed(a, 1, failed)?;
        finish(a, l)
    });
    assert_eq!(run("freed", parent, Some(child)), 3);
}

#[test]
fn an_ack_that_answers_no_dde_command_gives_a_word() {
    // C.EXE answers the EXECUTE from another window than the one it was
    // posted to. Our own rule is that the ACK then doesn't match the
    // EXECUTE and gives its high word. Windows 98 SE gave a 16-bit value
    // for an ACK that did answer one; this case wasn't measured.
    let parent = program(|a, l| {
        start_child(a, l)?;
        meet_child(a, l)?;
        make_block(a, l, GMEM_MOVEABLE | GMEM_DDESHARE)?;
        post(a, l, WM_DDE_EXECUTE, Arg::Val(BLOCK))?;
        take(a, l, WM_DDE_ACK)?;
        // Bit 0: its lParam is the status and an ID, 1 to BFFFh, which
        // UnpackDDElParam gives.
        let failed = a.create_label();
        a.movzx(eax, word_ptr(l.at(MSG_LPARAM)))?;
        check_eax(a, l, Arg::I(0x8000), failed)?;
        a.movzx(eax, word_ptr(l.at(MSG_LPARAM + 2)))?;
        a.mov(dword_ptr(l.at(WORD)), eax)?;
        a.test(eax, eax)?;
        a.jz(failed)?;
        a.cmp(eax, 0xC000)?;
        a.jae(failed)?;
        let ack = (WM_DDE_ACK, Arg::Val(MSG_LPARAM));
        let gives = (1, Arg::I(0x8000), Arg::Val(WORD));
        check_unpack(a, l, ack, gives, failed)?;
        passed(a, 1, failed)?;
        // Bit 1: T.EXE still has its block.
        let failed = a.create_label();
        check_block(a, l, BLOCK, FIRST, failed)?;
        free_block(a, l, BLOCK, failed)?;
        passed(a, 2, failed)?;
        finish_with_child(a, l)
    });
    let child = program(|a, l| {
        meet_parent(a, l)?;
        create_window(a, l, CHILD_TITLE)?;
        take(a, l, WM_DDE_EXECUTE)?;
        post_ack(a, l, MSG_LPARAM)?;
        finish(a, l)
    });
    assert_eq!(run("no_command", parent, Some(child)), 3);
}

#[test]
fn acks_with_the_same_lparam_take_the_meaning_of_the_last_one_taken() {
    // T.EXE posts itself an ACK with its block, and C.EXE posts it one
    // whose two plain words are the same 32 bits. Both have the same
    // lParam, all UnpackDDElParam gets, so one taken after the other
    // changes what it gives for both. These are our own rules, with the
    // cases that lose the handle or the plain item.
    //
    // The status has 4 in its low byte, the program's own value. Without
    // the IDs, the plain values look like handles of moveable blocks
    // that aren't there, so the functions fail and don't read them as
    // addresses.
    const STATUS: i32 = 0x8004;
    /// T.EXE's ACK packed, and its high word kept at WORD.
    fn pack(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
        let args = [Arg::I(WM_DDE_ACK), Arg::I(STATUS), Arg::Val(BLOCK)];
        call(a, l, "PackDDElParam", &args)?;
        a.mov(dword_ptr(l.at(PACKED)), eax)?;
        a.shr(eax, 16)?;
        a.mov(dword_ptr(l.at(WORD)), eax)
    }
    /// T.EXE's ACK posted to itself.
    fn post_own(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
        let window = Arg::Val(WINDOW);
        let args = [window, Arg::I(WM_DDE_ACK), window, Arg::Val(PACKED)];
        call(a, l, "PostMessageA", &args)
    }
    /// The plain ACK, posted by C.EXE before this ends.
    fn post_plain(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
        post(a, l, WM_GO, Arg::Val(PACKED))?;
        take(a, l, WM_DONE)
    }
    let parent = program(|a, l| {
        start_child(a, l)?;
        meet_child(a, l)?;
        make_block(a, l, GMEM_MOVEABLE | GMEM_DDESHARE)?;
        let last = (WM_DDE_ACK, Arg::Val(MSG_LPARAM));
        let first = (WM_DDE_ACK, Arg::Val(PEEKED));
        let handle = (1, Arg::I(STATUS), Arg::Val(BLOCK));
        let plain = (1, Arg::I(STATUS), Arg::Val(WORD));
        // Bits 0 and 1: T.EXE's own first, each one unpacked before the
        // next is taken.
        pack(a, l)?;
        post_own(a, l)?;
        post_plain(a, l)?;
        for (bit, gives) in [(1, handle), (2, plain)] {
            take(a, l, WM_DDE_ACK)?;
            let failed = a.create_label();
            check_unpack(a, l, last, gives, failed)?;
            passed(a, bit, failed)?;
        }
        // Bit 2: both taken before they're unpacked, which loses the
        // handle.
        pack(a, l)?;
        post_own(a, l)?;
        post_plain(a, l)?;
        take(a, l, WM_DDE_ACK)?;
        copy(a, l, MSG_LPARAM, PEEKED)?;
        take(a, l, WM_DDE_ACK)?;
        let failed = a.create_label();
        check_unpack(a, l, first, plain, failed)?;
        check_unpack(a, l, last, plain, failed)?;
        passed(a, 4, failed)?;
        // Bits 3 and 4: the plain one first, each one unpacked before
        // the next is taken.
        pack(a, l)?;
        post_plain(a, l)?;
        post_own(a, l)?;
        for (bit, gives) in [(8, plain), (16, handle)] {
            take(a, l, WM_DDE_ACK)?;
            let failed = a.create_label();
            check_unpack(a, l, last, gives, failed)?;
            passed(a, bit, failed)?;
        }
        // Bit 5: both taken before they're unpacked, which loses the
        // plain item.
        pack(a, l)?;
        post_plain(a, l)?;
        post_own(a, l)?;
        take(a, l, WM_DDE_ACK)?;
        copy(a, l, MSG_LPARAM, PEEKED)?;
        take(a, l, WM_DDE_ACK)?;
        let failed = a.create_label();
        check_unpack(a, l, first, handle, failed)?;
        check_unpack(a, l, last, handle, failed)?;
        passed(a, 32, failed)?;
        // Bit 6: a string atom, 0 and a value that no ACK has as its ID.
        let failed = a.create_label();
        for word in [0xC123_u32, 0, 0x7777] {
            let lparam = (word << 16) as i32 | STATUS;
            let ack = (WM_DDE_ACK, Arg::I(lparam));
            let gives = (1, Arg::I(STATUS), Arg::I(word as i32));
            check_unpack(a, l, ack, gives, failed)?;
        }
        passed(a, 64, failed)?;
        finish_with_child(a, l)
    });
    let child = program(|a, l| {
        meet_parent(a, l)?;
        for _ in 0..4 {
            take(a, l, WM_GO)?;
            post(a, l, WM_DDE_ACK, Arg::Val(MSG_LPARAM))?;
            post(a, l, WM_DONE, Arg::I(0))?;
        }
        finish(a, l)
    });
    assert_eq!(run("same_lparam", parent, Some(child)), 0x7F);
}

#[test]
fn more_dde_messages_than_there_are_ids_arrive_and_one_can_wait() {
    // 50,000 POKEs, more than the 49,151 IDs, with no FreeDDElParam. A
    // DATA posted before them waits until they have all been taken. The
    // IDs and how they are used again are our own rules, and so many
    // messages weren't measured.
    const BATCH: i32 = 250;
    const COUNT: i32 = 50_000;
    let parent = program(|a, l| {
        add_item(a, l)?;
        start_child(a, l)?;
        meet_child(a, l)?;
        make_block(a, l, GMEM_MOVEABLE | GMEM_DDESHARE)?;
        pack_block(a, l, WM_DDE_DATA)?;
        post(a, l, WM_DDE_DATA, Arg::Val(PACKED))?;
        // The POKEs use one other block, filled with each one's number.
        make_block(a, l, GMEM_MOVEABLE | GMEM_DDESHARE)?;
        let mut batch = a.create_label();
        let mut next = a.create_label();
        let mut write = a.create_label();
        let mut packed = a.create_label();
        let mut posted = a.create_label();
        a.xor(esi, esi)?;
        a.mov(dword_ptr(l.at(BATCHES)), COUNT / BATCH)?;
        a.set_label(&mut batch)?;
        a.mov(dword_ptr(l.at(LEFT)), BATCH)?;
        a.set_label(&mut next)?;
        call(a, l, "GlobalLock", &[Arg::Val(BLOCK)])?;
        a.mov(ecx, SIZE / 4)?;
        a.set_label(&mut write)?;
        a.mov(dword_ptr(eax + ecx * 4 - 4), esi)?;
        a.dec(ecx)?;
        a.jnz(write)?;
        call(a, l, "GlobalUnlock", &[Arg::Val(BLOCK)])?;
        pack_block(a, l, WM_DDE_POKE)?;
        a.test(eax, eax)?;
        a.jnz(packed)?;
        a.mov(dword_ptr(l.at(BAD)), 1)?;
        a.set_label(&mut packed)?;
        post(a, l, WM_DDE_POKE, Arg::Val(PACKED))?;
        a.test(eax, eax)?;
        a.jnz(posted)?;
        a.mov(dword_ptr(l.at(BAD)), 1)?;
        a.set_label(&mut posted)?;
        a.inc(esi)?;
        a.dec(dword_ptr(l.at(LEFT)))?;
        a.jnz(next)?;
        take(a, l, WM_DONE)?;
        a.dec(dword_ptr(l.at(BATCHES)))?;
        a.jnz(batch)?;
        // Bit 2: every POKE was packed and posted.
        let failed = a.create_label();
        a.mov(eax, dword_ptr(l.at(BAD)))?;
        check_eax(a, l, Arg::I(0), failed)?;
        passed(a, 4, failed)?;
        finish_with_child(a, l)
    });
    let child = program(|a, l| {
        meet_parent(a, l)?;
        make_room(a, l, 0x1_0000)?;
        add_item(a, l)?;
        let mut batch = a.create_label();
        let mut next = a.create_label();
        let mut compare = a.create_label();
        let mut bad = a.create_label();
        let mut done = a.create_label();
        a.xor(esi, esi)?;
        a.mov(dword_ptr(l.at(BATCHES)), COUNT / BATCH)?;
        a.set_label(&mut batch)?;
        a.mov(dword_ptr(l.at(LEFT)), BATCH)?;
        a.set_label(&mut next)?;
        // After one is wrong, the others are only taken.
        take(a, l, WM_DDE_POKE)?;
        a.cmp(dword_ptr(l.at(BAD)), 0)?;
        a.jne(done)?;
        unpack_data(a, l, WM_DDE_POKE, bad)?;
        call(a, l, "GlobalSize", &[Arg::Val(LOW)])?;
        a.cmp(eax, SIZE)?;
        a.jb(bad)?;
        call(a, l, "GlobalLock", &[Arg::Val(LOW)])?;
        a.test(eax, eax)?;
        a.jz(bad)?;
        a.mov(ecx, SIZE / 4)?;
        a.set_label(&mut compare)?;
        a.cmp(dword_ptr(eax + ecx * 4 - 4), esi)?;
        a.jne(bad)?;
        a.dec(ecx)?;
        a.jnz(compare)?;
        free_block(a, l, LOW, bad)?;
        a.jmp(done)?;
        a.set_label(&mut bad)?;
        a.mov(dword_ptr(l.at(BAD)), 1)?;
        a.set_label(&mut done)?;
        a.inc(esi)?;
        a.dec(dword_ptr(l.at(LEFT)))?;
        a.jnz(next)?;
        post(a, l, WM_DONE, Arg::I(0))?;
        a.dec(dword_ptr(l.at(BATCHES)))?;
        a.jnz(batch)?;
        // Bit 0: each POKE arrived with its own number, in order.
        let failed = a.create_label();
        a.mov(eax, dword_ptr(l.at(BAD)))?;
        check_eax(a, l, Arg::I(0), failed)?;
        passed(a, 1, failed)?;
        // Bit 1: and so did the DATA that waited.
        take(a, l, WM_DDE_DATA)?;
        let failed = a.create_label();
        unpack_data(a, l, WM_DDE_DATA, failed)?;
        check_block(a, l, LOW, FIRST, failed)?;
        free_block(a, l, LOW, failed)?;
        passed(a, 2, failed)?;
        finish(a, l)
    });
    assert_eq!(run("many", parent, Some(child)), 7);
}

#[test]
fn dde_data_unpacks_to_the_same_block_until_it_is_freed() {
    // Unpacking a message twice and FreeDDElParam of one with data weren't
    // measured: all three bits are our own rules.
    let parent = program(|a, l| {
        add_item(a, l)?;
        start_child(a, l)?;
        meet_child(a, l)?;
        make_block(a, l, GMEM_MOVEABLE | GMEM_DDESHARE)?;
        pack_block(a, l, WM_DDE_POKE)?;
        post(a, l, WM_DDE_POKE, Arg::Val(PACKED))?;
        // T.EXE can't drop what it has posted to C.EXE.
        let free = [Arg::I(WM_DDE_POKE), Arg::Val(PACKED)];
        call(a, l, "FreeDDElParam", &free)?;
        post(a, l, WM_GO, Arg::I(0))?;
        take(a, l, WM_DONE)?;
        // Bit 2: T.EXE still has its block.
        let failed = a.create_label();
        check_block(a, l, BLOCK, FIRST, failed)?;
        free_block(a, l, BLOCK, failed)?;
        passed(a, 4, failed)?;
        finish_with_child(a, l)
    });
    let child = program(|a, l| {
        meet_parent(a, l)?;
        make_room(a, l, 0x1_0000)?;
        add_item(a, l)?;
        take(a, l, WM_GO)?;
        take(a, l, WM_DDE_POKE)?;
        // Bit 0: unpacking it twice gives one block.
        let failed = a.create_label();
        unpack_data(a, l, WM_DDE_POKE, failed)?;
        check_block(a, l, LOW, FIRST, failed)?;
        copy(a, l, LOW, PEEKED)?;
        unpack_data(a, l, WM_DDE_POKE, failed)?;
        a.mov(eax, dword_ptr(l.at(LOW)))?;
        check_eax(a, l, Arg::Val(PEEKED), failed)?;
        a.or(ebx, 1)?;
        // Bit 1: FreeDDElParam leaves the block, and the lParam can't be
        // unpacked after it.
        let free = [Arg::I(WM_DDE_POKE), Arg::Val(MSG_LPARAM)];
        call(a, l, "FreeDDElParam", &free)?;
        a.test(eax, eax)?;
        a.jz(failed)?;
        check_block(a, l, PEEKED, FIRST, failed)?;
        let message = (WM_DDE_POKE, Arg::Val(MSG_LPARAM));
        let left = (0, Arg::I(UNTOUCHED), Arg::I(UNTOUCHED));
        check_unpack(a, l, message, left, failed)?;
        passed(a, 2, failed)?;
        post(a, l, WM_DONE, Arg::I(0))?;
        finish(a, l)
    });
    assert_eq!(run("twice", parent, Some(child)), 7);
}

/// T.EXE posts a POKE that C.EXE never takes: C.EXE ends, and with
/// `destroy` it destroys its window first. Bit 0, with `destroy`: the
/// POKE isn't in C.EXE's queue after that. Bit 1: T.EXE still has its
/// block once C.EXE has ended. Neither case was measured, so both bits
/// are our own rules.
fn leave_unread(test: &str, destroy: bool) -> u8 {
    let parent = program(|a, l| {
        add_item(a, l)?;
        start_child(a, l)?;
        meet_child(a, l)?;
        make_block(a, l, GMEM_MOVEABLE | GMEM_DDESHARE)?;
        pack_block(a, l, WM_DDE_POKE)?;
        post(a, l, WM_DDE_POKE, Arg::Val(PACKED))?;
        post(a, l, WM_GO, Arg::I(0))?;
        wait_for_child(a, l)?;
        let failed = a.create_label();
        check_block(a, l, BLOCK, FIRST, failed)?;
        free_block(a, l, BLOCK, failed)?;
        passed(a, 2, failed)?;
        finish_with_child(a, l)
    });
    let child = program(|a, l| {
        meet_parent(a, l)?;
        // The POKE was posted first, so it's in the queue too.
        take(a, l, WM_GO)?;
        if destroy {
            call(a, l, "DestroyWindow", &[Arg::Val(WINDOW)])?;
            let peek = [
                Arg::At(MSG),
                Arg::I(0),
                Arg::I(WM_DDE_POKE),
                Arg::I(WM_DDE_POKE),
                Arg::I(0),
            ];
            call(a, l, "PeekMessageA", &peek)?;
            let failed = a.create_label();
            check_eax(a, l, Arg::I(0), failed)?;
            passed(a, 1, failed)?;
        }
        finish(a, l)
    });
    run(test, parent, Some(child))
}

#[test]
fn dde_data_that_is_never_read_stays_its_senders() {
    let destroyed = leave_unread("window_gone", true);
    let ended = leave_unread("reader_ends", false);
    assert_eq!((destroyed, ended), (3, 2));
}

#[test]
fn a_state_keeps_the_dde_messages_and_commands_that_wait() {
    // When the state is saved, these wait: in T.EXE's queue, the ACK for
    // its first EXECUTE; in C.EXE's, a POKE and a third EXECUTE. C.EXE
    // has taken the second EXECUTE and not answered it.
    let parent = program(|a, l| {
        add_item(a, l)?;
        start_child(a, l)?;
        meet_child(a, l)?;
        for commands in [COMMANDS_1, COMMANDS_2] {
            make_block(a, l, GMEM_MOVEABLE | GMEM_DDESHARE)?;
            copy(a, l, BLOCK, commands)?;
            post(a, l, WM_DDE_EXECUTE, Arg::Val(BLOCK))?;
        }
        take(a, l, WM_DONE)?;
        make_block(a, l, GMEM_MOVEABLE | GMEM_DDESHARE)?;
        write_block(a, l, LATER)?;
        pack_block(a, l, WM_DDE_POKE)?;
        post(a, l, WM_DDE_POKE, Arg::Val(PACKED))?;
        make_block(a, l, GMEM_MOVEABLE | GMEM_DDESHARE)?;
        post(a, l, WM_DDE_EXECUTE, Arg::Val(BLOCK))?;
        // Room for both of C.EXE's ACKs: it packs the second one after
        // its own room.
        make_room(a, l, 0x2_0000)?;
        call(a, l, "OutputDebugStringA", &[Arg::At(WAITS)])?;
        call(a, l, "Sleep", &[Arg::I(50)])?;
        call(a, l, "OutputDebugStringA", &[Arg::At(GOES_ON)])?;
        post(a, l, WM_GO, Arg::I(0))?;
        // Bits 3 and 4: each ACK gives the handle of its own EXECUTE.
        for (bit, commands) in [(8, COMMANDS_1), (16, COMMANDS_2)] {
            take(a, l, WM_DDE_ACK)?;
            let failed = a.create_label();
            let ack = (WM_DDE_ACK, Arg::Val(MSG_LPARAM));
            let gives = (1, Arg::I(0x8000), Arg::Val(commands));
            check_unpack(a, l, ack, gives, failed)?;
            passed(a, bit, failed)?;
        }
        finish_with_child(a, l)
    });
    let child = program(|a, l| {
        meet_parent(a, l)?;
        take(a, l, WM_DDE_EXECUTE)?;
        post_ack(a, l, MSG_LPARAM)?;
        take(a, l, WM_DDE_EXECUTE)?;
        copy(a, l, MSG_LPARAM, COMMANDS_2)?;
        post(a, l, WM_DONE, Arg::I(0))?;
        take(a, l, WM_GO)?;
        // Bits 0 and 1: the POKE, as in read_data.
        read_data(a, l, WM_DDE_POKE, LATER)?;
        // Bit 2: the third EXECUTE's block.
        take(a, l, WM_DDE_EXECUTE)?;
        let failed = a.create_label();
        check_block(a, l, MSG_LPARAM, FIRST, failed)?;
        passed(a, 4, failed)?;
        post_ack(a, l, COMMANDS_2)?;
        finish(a, l)
    });
    let test = "state";
    let mut cpu = machine(test, parent, Some(child));
    let seen = Rc::new(Cell::new((false, false)));
    let hook = seen.clone();
    cpu.bus.log_hook = Some(Box::new(move |line: &str| {
        let (waits, goes_on) = hook.get();
        hook.set((
            waits || line.contains("debug: DdeWaits"),
            goes_on || line.contains("debug: DdeGoesOn"),
        ));
    }));
    for _ in 0..100_000 {
        if seen.get().0 {
            break;
        }
        cpu.bus.start_batch(cpu.bus.clock.icount + 1_000);
        run_batch(&mut cpu, &mut NoHook, false);
    }
    assert_eq!(seen.get(), (true, false), "saved while the messages wait");
    let state = rust_dos::savestate::machine::save(&cpu);
    let before = run_to_end(test, &mut cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    cpu.errorlevel = 0;
    let after = run_to_end(test, &mut cpu);
    assert_eq!((before, after), (0x1F, 0x1F));
}

#[test]
fn text_crosses_processes() {
    // T.EXE sends WM_GETTEXT to C.EXE's window, with a buffer in its own
    // memory: bit 0 if the window's title, "DdeC", comes back there and
    // the result is its length. Then it writes "Zz" at NEW_TEXT, which
    // C.EXE's copy of the data doesn't have, and gives C.EXE's window
    // that title: bit 1 if GetWindowTextA gives it back. Windows 98 SE
    // copies the data of the system messages that point to it between
    // processes, and changes the title of another process's window
    // without WM_SETTEXT (fixtures/probe-cross-process-messages).
    const WM_GETTEXT: i32 = 0x0D;
    let parent = program(|a, l| {
        start_child(a, l)?;
        meet_child(a, l)?;
        let failed = a.create_label();
        let args = [Arg::Val(PEER), Arg::I(WM_GETTEXT), Arg::I(16), Arg::At(GOT_TEXT)];
        call(a, l, "SendMessageA", &args)?;
        check_eax(a, l, Arg::I(4), failed)?;
        a.mov(eax, dword_ptr(l.at(GOT_TEXT)))?;
        check_eax(a, l, Arg::I(i32::from_le_bytes(*b"DdeC")), failed)?;
        passed(a, 1, failed)?;
        let failed = a.create_label();
        a.mov(dword_ptr(l.at(NEW_TEXT)), i32::from_le_bytes(*b"Zz\0\0"))?;
        call(a, l, "SetWindowTextA", &[Arg::Val(PEER), Arg::At(NEW_TEXT)])?;
        let args = [Arg::Val(PEER), Arg::At(GOT_TEXT), Arg::I(16)];
        call(a, l, "GetWindowTextA", &args)?;
        check_eax(a, l, Arg::I(2), failed)?;
        // "Zz" and its NUL, over the "DdeC" of the first part.
        a.mov(eax, dword_ptr(l.at(GOT_TEXT)))?;
        a.and(eax, 0x00FF_FFFF)?;
        check_eax(a, l, Arg::I(i32::from_le_bytes(*b"Zz\0\0")), failed)?;
        passed(a, 2, failed)?;
        post(a, l, WM_GO, Arg::I(0))?;
        finish_with_child(a, l)
    });
    let child = program(|a, l| {
        meet_parent(a, l)?;
        take(a, l, WM_GO)?;
        finish(a, l)
    });
    assert_eq!(run("text", parent, Some(child)), 3);
}
