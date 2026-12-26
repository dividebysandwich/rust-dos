//! WSOCK32's gethostbyname without a network: the machine's own name,
//! "localhost" and dotted addresses resolve, as Winsock resolves them
//! without a name server, and other names don't. Command & Conquer:
//! Renegade looks up the name gethostname gives as it starts and reads
//! the HOSTENT it gets without checking it for NULL. inet_ntoa gives
//! the text of an address, as programs show the one they looked up.
//! Each program starts Winsock first, as Windows refuses the lookups
//! before WSAStartup.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

const IMPORTS: &[(&str, &[&str])] = &[
    (
        "WSOCK32.DLL",
        &["gethostname", "gethostbyname", "inet_ntoa", "WSAStartup"],
    ),
    ("KERNEL32.DLL", &["ExitProcess"]),
];

/// Where the program's data is, and its imports' slots, for its code.
struct Layout {
    data: u32,
    iat: Vec<u32>,
}

impl Layout {
    fn at(&self, offset: u32) -> i32 {
        (self.data + offset) as i32
    }

    fn f(&self, name: &str) -> AsmMemoryOperand {
        let i = IMPORTS
            .iter()
            .flat_map(|(_, names)| names.iter())
            .position(|n| *n == name)
            .unwrap();
        dword_ptr(self.iat[i] as u64)
    }
}

/// "localhost" at 0, "10.1.2.3" at 10h, "www.example.com" at 20h, a
/// buffer for gethostname at 40h and the WSADATA at 100h.
fn data() -> Vec<u8> {
    let mut data = vec![0u8; 0x300];
    for (at, name) in [
        (0, &b"localhost"[..]),
        (0x10, b"10.1.2.3"),
        (0x20, b"www.example.com"),
    ] {
        data[at..at + name.len()].copy_from_slice(name);
    }
    data
}

/// A console program importing `IMPORTS`, with the code `f` makes.
fn program(f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let names: Vec<Vec<Imp>> = IMPORTS
        .iter()
        .map(|(_, names)| names.iter().map(|n| Imp::Name(n)).collect())
        .collect();
    let dlls: Vec<(&str, &[Imp])> = IMPORTS
        .iter()
        .zip(&names)
        .map(|((dll, _), names)| (*dll, &names[..]))
        .collect();
    let iat = b.imports(&dlls).concat();
    let data_rva = b.section(
        ".data",
        &data(),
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

/// Sets bit `bit` of EBX when the last comparison found them equal.
fn bit_if_equal(a: &mut CodeAssembler, bit: u32) -> Result<(), IcedError> {
    a.sete(al)?;
    a.movzx(eax, al)?;
    a.shl(eax, bit)?;
    a.or(ebx, eax)
}

/// WSAStartup(1.1).
fn start(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    a.push(l.at(0x100))?;
    a.push(0x0101)?;
    a.call(l.f("WSAStartup"))
}

/// gethostbyname(`name`), then bit `bit` of EBX when the HOSTENT's
/// first address is `address` (in memory order). A NULL HOSTENT leaves
/// the bit clear.
fn first_address(
    a: &mut CodeAssembler,
    l: &Layout,
    name: i32,
    address: [u8; 4],
    bit: u32,
) -> Result<(), IcedError> {
    let mut done = a.create_label();
    a.push(name)?;
    a.call(l.f("gethostbyname"))?;
    a.test(eax, eax)?;
    a.jz(done)?;
    a.mov(eax, dword_ptr(eax + 12))?; // h_addr_list
    a.mov(eax, dword_ptr(eax))?;
    a.cmp(dword_ptr(eax), u32::from_le_bytes(address) as i32)?;
    bit_if_equal(a, bit)?;
    a.set_label(&mut done)?;
    Ok(())
}

fn scratch(name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let base = PathBuf::from("target/test_win32_winsock").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        fs::write(base.join(file), bytes).unwrap();
    }
    base
}

/// Runs T.EXE of `files` with the built-in Windows to its end: its exit
/// code.
fn run(test: &str, files: &[(&str, Vec<u8>)]) -> u8 {
    let mut cpu = Cpu::new(scratch(test, files));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..300 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            assert!(!cpu.bus.win32.active());
            crate::assert_ended_by_itself(&cpu);
            return cpu.errorlevel;
        }
    }
    panic!("T.EXE didn't end");
}

/// The name gethostname gives finds a HOSTENT of the loopback address
/// (bit 0), of AF_INET with 4-byte addresses (bit 1) and no aliases
/// (bit 2), named as gethostname names the host (bit 3); "localhost"
/// is the loopback address too (bit 4), and a dotted address is its
/// own (bit 5); a name only a name server knows gives NULL (bit 6); a
/// NULL name is the local host (bit 7).
#[test]
fn gethostbyname_finds_the_local_host_and_dotted_addresses() {
    let exe = program(|a, l| {
        let mut checked = a.create_label();
        start(a, l)?;
        a.xor(ebx, ebx)?;
        a.push(64)?;
        a.push(l.at(0x40))?;
        a.call(l.f("gethostname"))?;
        first_address(a, l, l.at(0x40), [127, 0, 0, 1], 0)?;
        a.push(l.at(0x40))?;
        a.call(l.f("gethostbyname"))?;
        a.test(eax, eax)?;
        a.jz(checked)?;
        a.mov(esi, eax)?;
        a.cmp(dword_ptr(esi + 8), 0x0004_0002)?; // h_addrtype, h_length
        bit_if_equal(a, 1)?;
        a.mov(eax, dword_ptr(esi + 4))?; // h_aliases
        a.cmp(dword_ptr(eax), 0)?;
        bit_if_equal(a, 2)?;
        a.mov(eax, dword_ptr(esi))?; // h_name
        a.mov(eax, dword_ptr(eax))?;
        a.cmp(eax, dword_ptr(l.at(0x40) as u64))?;
        bit_if_equal(a, 3)?;
        a.set_label(&mut checked)?;
        first_address(a, l, l.at(0), [127, 0, 0, 1], 4)?;
        first_address(a, l, l.at(0x10), [10, 1, 2, 3], 5)?;
        a.push(l.at(0x20))?;
        a.call(l.f("gethostbyname"))?;
        a.test(eax, eax)?;
        bit_if_equal(a, 6)?;
        first_address(a, l, 0, [127, 0, 0, 1], 7)?;
        a.push(ebx)?;
        a.call(l.f("ExitProcess"))?;
        a.int3()
    });
    assert_eq!(run("gethostbyname", &[("T.EXE", exe)]), 0xFF);
}

/// inet_ntoa gives the text of 10.1.2.3 (bits 0 to 2, its 0 included)
/// and leaves the HOSTENT of the lookup before it as it was (bit 3).
#[test]
fn inet_ntoa_gives_the_dotted_text() {
    let exe = program(|a, l| {
        let mut text_checked = a.create_label();
        let mut checked = a.create_label();
        start(a, l)?;
        a.xor(ebx, ebx)?;
        a.push(l.at(0))?;
        a.call(l.f("gethostbyname"))?;
        a.mov(esi, eax)?;
        a.push(u32::from_le_bytes([10, 1, 2, 3]) as i32)?;
        a.call(l.f("inet_ntoa"))?;
        a.mov(edi, eax)?;
        a.test(edi, edi)?;
        a.jz(text_checked)?;
        a.cmp(dword_ptr(edi), u32::from_le_bytes(*b"10.1") as i32)?;
        bit_if_equal(a, 0)?;
        a.cmp(dword_ptr(edi + 4), u32::from_le_bytes(*b".2.3") as i32)?;
        bit_if_equal(a, 1)?;
        a.cmp(byte_ptr(edi + 8), 0)?;
        bit_if_equal(a, 2)?;
        a.set_label(&mut text_checked)?;
        a.test(esi, esi)?;
        a.jz(checked)?;
        a.mov(eax, dword_ptr(esi + 12))?; // h_addr_list
        a.mov(eax, dword_ptr(eax))?;
        a.cmp(dword_ptr(eax), u32::from_le_bytes([127, 0, 0, 1]) as i32)?;
        bit_if_equal(a, 3)?;
        a.set_label(&mut checked)?;
        a.push(ebx)?;
        a.call(l.f("ExitProcess"))?;
        a.int3()
    });
    assert_eq!(run("inet_ntoa", &[("T.EXE", exe)]), 0x0F);
}
