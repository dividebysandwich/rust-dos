//! Raw DDE messages and their data on the built-in Windows, between two
//! processes and in one. Global memory is private to a process on
//! Windows 98 SE, with and without GMEM_DDESHARE. USER gives the process
//! that reads an EXECUTE, POKE, ADVISE or DATA a block of its own with
//! the data's bytes, and neither process sees what the other writes to
//! its block, or loses its block when the other frees its own.
//! PackDDElParam gives two words for an ACK.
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
use std::fs;
use std::path::PathBuf;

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
/// The lParam of a message looked at but not taken.
const PEEKED: u32 = 0xEC;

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
];
const USER32: &[&str] = &[
    "CreateWindowExA",
    "FindWindowA",
    "GetMessageA",
    "PeekMessageA",
    "PostMessageA",
    "PackDDElParam",
    "ReuseDDElParam",
    "UnpackDDElParam",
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
    let mut data = vec![0u8; 0x100];
    let texts: [(u32, &[u8]); 5] = [
        (CHILD, b"C.EXE"),
        (STATIC, b"STATIC"),
        (PARENT_TITLE, b"DdeT"),
        (CHILD_TITLE, b"DdeC"),
        (ITEM, b"DdeItem"),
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
    for _ in 0..1000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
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

/// Wait until C.EXE ends.
fn wait_for_child(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    call(a, l, "WaitForSingleObject", &[Arg::Val(PROCESS), Arg::I(-1)])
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
    // C.EXE posts its data and ends before T.EXE takes the message.
    let parent = program(|a, l| {
        start_child(a, l)?;
        wait_for_child(a, l)?;
        read_data(a, l, WM_DDE_POKE, FIRST)?;
        finish(a, l)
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
        // one handle.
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
