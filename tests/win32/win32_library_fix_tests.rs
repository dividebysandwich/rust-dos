//! Game fixes for the DLLs that come with a game
//! (`game_fixes::Kind::Win32ProgramAtLoad`): the built-in Windows patches
//! the DLL's file as it loads it, and leaves another version of the DLL
//! as it is. Each test's program calls the function that its DLL exports
//! and ends with what that returns.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos::game_fixes::{CodePatch, Kind, by_name};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const PROGRAM: u32 = 0x40_0000;
const LIBRARY: u32 = 0x1000_0000;
const TEXT: usize = 0x1000;

/// The file name, size and code of the fix `name`.
fn fix(name: &str) -> (&'static str, usize, &'static CodePatch) {
    match by_name(name).unwrap().kind {
        Kind::Win32ProgramAtLoad {
            program,
            size,
            code,
        } => (program, size, code),
        _ => panic!("{name} patches a file as it loads"),
    }
}

/// A DLL made of the pieces of the fix `name`, at their RVAs in a file of
/// the size the fix wants, with the function `f`, which it exports, and
/// `more`, the code around the pieces, by RVA.
fn library(
    name: &str,
    f: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>,
    more: &[(usize, &[u8])],
) -> Vec<u8> {
    let (file_name, size, code) = fix(name);
    let mut a = CodeAssembler::new(32).unwrap();
    f(&mut a).unwrap();
    let function = a.assemble(u64::from(LIBRARY) + TEXT as u64).unwrap();
    let shipped = code
        .checks
        .iter()
        .chain(code.patches.iter().map(|(old, _)| old))
        .map(|b| (b.at, b.bytes));
    let pieces: Vec<(usize, &[u8])> = [(TEXT, function.as_slice())]
        .into_iter()
        .chain(more.iter().copied())
        .chain(shipped)
        .collect();
    let end = pieces.iter().map(|(at, b)| at + b.len()).max().unwrap();
    let mut text = vec![0u8; end - TEXT];
    for (at, bytes) in pieces {
        text[at - TEXT..][..bytes.len()].copy_from_slice(bytes);
    }
    let mut b = Builder::dll(LIBRARY, file_name);
    let rva = b.section(
        ".text",
        &text,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    assert_eq!(rva as usize, TEXT);
    b.export(Some("Probe"), 1, rva);
    let mut file = b.build();
    assert!(file.len() <= size);
    file.resize(size, 0);
    file
}

/// Run a program that calls the DLL `file`, named `name`, with
/// `game_fixes` at `fixes`: its exit code, and the log's game fix lines.
fn run(test: &str, name: &str, file: Vec<u8>, fixes: bool) -> (u8, Vec<String>) {
    let call = |a: &mut CodeAssembler, iat: &[u32], _: u32| {
        a.call(dword_ptr(u64::from(iat[0])))?;
        a.ret()
    };
    run_program(test, (name, "Probe"), call, (name, file), fixes)
}

/// Run a program that imports a function of a DLL, `import`, with the code
/// `f` makes from the import's slot and the address of the name of the DLL
/// beside it, `library` (its name and file): as `run` does.
fn run_program(
    test: &str,
    import: (&str, &str),
    f: impl Fn(&mut CodeAssembler, &[u32], u32) -> Result<(), IcedError>,
    (name, file): (&str, Vec<u8>),
    fixes: bool,
) -> (u8, Vec<String>) {
    let mut b = Builder::exe(PROGRAM);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let iat = b.imports(&[(import.0, &[Imp::Name(import.1)])]).concat();
    let text = format!("{name}\0");
    let data = b.section(
        ".data",
        text.as_bytes(),
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ,
    );
    let rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    f(&mut a, &iat, PROGRAM + data).unwrap();
    let code = a.assemble(u64::from(PROGRAM + rva)).unwrap();
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(rva);

    let dir = PathBuf::from("target/test_win32").join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("T.EXE"), b.build()).unwrap();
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
    assert!(cpu.load_executable("T.EXE", None));
    let ended = (0..200).any(|_| {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded
    });
    assert!(ended, "T.EXE didn't end");
    crate::assert_ended_by_itself(&cpu);
    let lines = lines.lock().unwrap().clone();
    (cpu.errorlevel, lines)
}

/// Where the first patch of `code` first changes a byte: the byte's RVA,
/// what it was and what it becomes.
fn first_change(code: &CodePatch) -> (usize, u8, u8) {
    let (old, new) = &code.patches[0];
    let i = (0..new.len()).find(|&i| old.bytes[i] != new[i]).unwrap();
    (old.at + i, old.bytes[i], new[i])
}

/// A DLL with a fix's code that returns the first byte the fix changes.
fn byte_library(name: &str) -> Vec<u8> {
    let (at, ..) = first_change(fix(name).2);
    let byte = |a: &mut CodeAssembler| {
        a.movzx(eax, byte_ptr(u64::from(LIBRARY) + at as u64))?;
        a.ret()
    };
    library(name, byte, &[])
}

// Any fix for a file that Windows loads will do here: its pieces in a DLL
// of the file's name and size.
const ANY: &str = "td4-intro-camera";

#[test]
fn a_dll_is_patched_as_it_loads() {
    let (name, _, code) = fix(ANY);
    let (_, old, new) = first_change(code);
    let (got, lines) = run("library_fix_on", name, byte_library(ANY), true);
    assert_eq!(got, new);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("patched as it loads"), "{lines:?}");
    let (got, lines) = run("library_fix_off", name, byte_library(ANY), false);
    assert_eq!((got, lines), (old, Vec::new()));
}

/// Another version of the DLL, one byte of a check or of the size away,
/// runs as it is, and the log says so.
#[test]
fn another_version_of_a_dll_is_left_as_it_is() {
    let (name, _, code) = fix(ANY);
    let (_, old, _) = first_change(code);
    let mut other = byte_library(ANY);
    let check = &code.checks[0];
    let headers = pe::Headers::parse(&other).unwrap();
    let width = check.bytes.len() as u32;
    let at = pe::file_offset(&headers, check.at as u32, width, other.len()).unwrap();
    other[at] ^= 0xFF;
    let mut longer = byte_library(ANY);
    longer.push(0);
    for (test, file) in [("library_other_code", other), ("library_longer", longer)] {
        let (got, lines) = run(test, name, file, true);
        assert_eq!(got, old, "{test}");
        assert_eq!(lines.len(), 1, "{test}: {lines:?}");
        assert!(lines[0].contains(ANY), "{lines:?}");
        assert!(lines[0].contains("isn't the version"), "{lines:?}");
    }
}

/// A DLL loaded as data (LOAD_LIBRARY_AS_DATAFILE), whose code doesn't
/// run, keeps the bytes of its file.
#[test]
fn a_dll_loaded_as_data_is_left_as_it_is() {
    const LOAD_LIBRARY_AS_DATAFILE: u32 = 2;
    let (name, _, code) = fix(ANY);
    let (at, old, _) = first_change(code);
    let byte = |a: &mut CodeAssembler, iat: &[u32], text: u32| {
        a.push(LOAD_LIBRARY_AS_DATAFILE)?;
        a.push(0)?;
        a.push(text)?;
        a.call(dword_ptr(u64::from(iat[0])))?;
        // The handle of a data mapping can have its low bit set.
        a.and(eax, !1i32)?;
        a.movzx(eax, byte_ptr(eax + at as u32))?;
        a.ret()
    };
    let load = ("KERNEL32.DLL", "LoadLibraryExA");
    let library = (name, byte_library(ANY));
    let (got, lines) = run_program("library_as_data", load, byte, library, true);
    assert_eq!((got, lines), (old, Vec::new()));
}

/// LEGO Island's reading thread, from the second lock of its list on,
/// with the list empty: 1 when it still deletes the read it looked at
/// under the first, 0 when it goes on without. Another code says that the
/// program crashed.
fn lego_island_deletes_the_read(fixes: bool) -> u8 {
    const NAME: &str = "lego-island-read-twice";
    let (name, ..) = fix(NAME);
    // The function's frame: the thread's object at EBP-10h, whose count
    // of reads at +5Ch is 0, and the read at EBP-14h.
    let take = |a: &mut CodeAssembler| {
        a.push(ebp)?;
        a.mov(ebp, esp)?;
        a.sub(esp, 0xA0)?;
        a.lea(eax, dword_ptr(ebp - 0x90))?;
        a.mov(dword_ptr(eax + 0x5C), 0)?;
        a.mov(dword_ptr(ebp - 0x10), eax)?;
        a.mov(dword_ptr(ebp - 0x14), 1)?;
        a.jmp(u64::from(LIBRARY) + 0xD_1439)
    };
    let more: &[(usize, &[u8])] = &[
        // With a read in the list: hlt.
        (0xD_1450, &[0xF4]),
        // The delete: mov eax,1 / leave / ret.
        (0xD_153E, &[0xB8, 0x01, 0x00, 0x00, 0x00, 0xC9, 0xC3]),
        // After what follows it: xor eax,eax / leave / ret.
        (0xD_1552, &[0x31, 0xC0, 0xC9, 0xC3]),
        // Unlock: ret.
        (0xD_155C, &[0xC3]),
    ];
    let test = format!("lego_island_read_twice_{fixes}");
    run(&test, name, library(NAME, take, more), fixes).0
}

#[test]
fn lego_island_s_reader_leaves_a_read_it_no_longer_has() {
    assert_eq!(lego_island_deletes_the_read(false), 1);
    assert_eq!(lego_island_deletes_the_read(true), 0);
}

/// Hugo: Wild River's code that starts a streamed sound, with a slot whose
/// last sound looped: its two flags after it, the loop flag in the low
/// four bits and the streaming flag in the high ones. 80h more when ECX
/// doesn't point to the slots, as the game's code after it needs.
fn hugo_starts_a_stream(fixes: bool) -> u8 {
    const NAME: &str = "hugo-stream-loop";
    let (name, ..) = fix(NAME);
    let start = |a: &mut CodeAssembler| {
        a.push(ebx)?;
        a.push(esi)?;
        a.push(edi)?;
        a.sub(esp, 0x500)?;
        // The slots are at ESP+400h, and the second one is taken.
        a.mov(esi, esp)?;
        a.lea(ebx, dword_ptr(esp + 0x400))?;
        a.mov(dword_ptr(esi + 0x478), ebx)?;
        a.mov(edi, 0x50)?;
        a.mov(byte_ptr(ebx + 0x50 + 0x19), 1)?;
        a.mov(byte_ptr(ebx + 0x50 + 0x1A), 0)?;
        a.jmp(u64::from(LIBRARY) + 0x1B31)
    };
    let mut a = CodeAssembler::new(32).unwrap();
    let mut end = || {
        a.xor(edx, edx)?;
        a.cmp(ecx, ebx)?;
        a.setne(dl)?;
        a.shl(edx, 7)?;
        a.movzx(eax, byte_ptr(ebx + 0x50 + 0x1A))?;
        a.shl(eax, 4)?;
        a.or(al, byte_ptr(ebx + 0x50 + 0x19))?;
        a.or(eax, edx)?;
        a.add(esp, 0x500)?;
        a.pop(edi)?;
        a.pop(esi)?;
        a.pop(ebx)?;
        a.ret()
    };
    end().unwrap();
    let end = a.assemble(u64::from(LIBRARY) + 0x1B42).unwrap();
    let test = format!("hugo_stream_loop_{fixes}");
    let file = library(NAME, start, &[(0x1B42, &end)]);
    run(&test, name, file, fixes).0
}

#[test]
fn a_sound_hugo_streams_starts_without_the_last_ones_loop_flag() {
    assert_eq!(hugo_starts_a_stream(false), 0x11);
    assert_eq!(hugo_starts_a_stream(true), 0x10);
}

/// QuickTime's `rpza` decoder after a run of `blocks` blocks, with its
/// pointer 8 bytes under a multiple of 64 KB: the 64 KB the pointer is in
/// then, counted from the one before the multiple. `patch` is which copy
/// of the code.
fn rpza_goes_on_in(patch: usize, blocks: u32, fixes: bool) -> u8 {
    const NAME: &str = "quicktime-rpza-bars";
    let (name, _, code) = fix(NAME);
    let at = code.patches[patch].0.at;
    let run_ends = |a: &mut CodeAssembler| {
        // What the code pops: the pointer, and the blocks left in the row.
        a.push(edi)?;
        a.push(9)?;
        a.push(0x0100_FFF8)?;
        a.mov(eax, blocks)?;
        a.jmp(u64::from(LIBRARY) + at as u64)
    };
    let mut a = CodeAssembler::new(32).unwrap();
    let mut end = || {
        a.mov(eax, edi)?;
        a.shr(eax, 16)?;
        a.sub(eax, 0x100)?;
        a.pop(edi)?;
        a.ret()
    };
    end().unwrap();
    let end = a.assemble(0).unwrap();
    let test = format!("quicktime_rpza_{patch}_{blocks}_{fixes}");
    let file = library(NAME, run_ends, &[(at + 8, &end)]);
    run(&test, name, file, fixes).0
}

#[test]
fn a_quicktime_film_s_row_goes_on_over_a_multiple_of_64_kb() {
    for patch in 0..fix("quicktime-rpza-bars").2.patches.len() {
        // In the same 64 KB: no block.
        assert_eq!(rpza_goes_on_in(patch, 0, false), 0, "copy {patch}");
        assert_eq!(rpza_goes_on_in(patch, 0, true), 0, "copy {patch}");
        // Past them: the shipped code starts the same 64 KB again.
        assert_eq!(rpza_goes_on_in(patch, 2, false), 0, "copy {patch}");
        assert_eq!(rpza_goes_on_in(patch, 2, true), 1, "copy {patch}");
    }
}
