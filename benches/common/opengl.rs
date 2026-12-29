//! A Win32 program on a ToadForce that draws small coloured triangles
//! through the built-in OPENGL32.DLL forever, each with a glBegin and a
//! glEnd of its own, as Oni draws many of its own: what
//! `benches/icount.rs` counts of the calls' way from translated code to
//! the draws that wait for the card.

use super::glide::{SLICE, paged, peek, slice};
use super::scratch;
use iced_x86::code_asm::*;
use rust_dos::cpu::{CoreMode, Cpu, HostConsole};
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::video::bios;
use rust_dos_pe::{self as pe, Builder, Imp};

const BASE: u32 = 0x40_0000;

const DLLS: &[(&str, &[&str])] = &[
    ("USER32.DLL", &["CreateWindowExA", "GetDC"]),
    ("GDI32.DLL", &["ChoosePixelFormat", "SetPixelFormat"]),
    (
        "OPENGL32.DLL",
        &[
            "wglCreateContext",
            "wglMakeCurrent",
            "glBegin",
            "glColor3f",
            "glVertex3f",
            "glEnd",
            "glDepthMask",
        ],
    ),
];

// The data's layout: the window's DC, a flag set once OpenGL is ready,
// the count of rounds, the window's class and the pixel format asked for.
const HDC: u32 = 0;
const READY: u32 = 0x40;
const COUNT: u32 = 0x44;
const CLASS: u32 = 0x80;
const PFD: u32 = 0x100;
const DATA_SIZE: usize = 0x1000;

/// The triangles of a round, between two changes of the state.
const TRIANGLES: u32 = 32;

/// A machine with the built-in Windows and a ToadForce running the
/// program with the recompiler, past its start and some rounds, with the
/// card drawing on the emulator's thread.
pub fn drawing(name: &str) -> Box<Cpu> {
    // As in `glide::drawing`: the workers' threads aren't counted.
    // SAFETY: the benchmark's process is single-threaded here.
    unsafe { std::env::set_var("RUST_DOS_TOADFORCE_THREADS", "0") };
    let dir = scratch(name);
    let (program, data) = program();
    std::fs::write(dir.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.core = CoreMode::Dynamic;
    bios::install(
        &mut cpu.bus,
        VideoSetup {
            adapter: Adapter::ToadForce,
            ..Default::default()
        },
    );
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..600 {
        slice(&mut cpu);
        if paged(&cpu) && peek(&cpu, data + READY) == 1 {
            break;
        }
    }
    assert_eq!(peek(&cpu, data + READY), 1, "OpenGL didn't start");
    for _ in 0..20 {
        slice(&mut cpu);
    }
    let before = peek(&cpu, data + COUNT);
    slice(&mut cpu);
    let rounds = peek(&cpu, data + COUNT) - before;
    let each = (SLICE / (TRIANGLES as u64 * 40)) as u32;
    assert!(rounds > each / 2, "{rounds} rounds in a slice");
    cpu
}

/// The program and where its data is: a 64x64 window with a context, then
/// rounds of `TRIANGLES` triangles 8 pixels a side and a change of the
/// state.
fn program() -> (Vec<u8>, u32) {
    let mut data = vec![0u8; DATA_SIZE];
    let class = CLASS as usize;
    data[class..class + 7].copy_from_slice(b"STATIC\0");
    // Size 40, version 1; draw to a window, OpenGL and double-buffered;
    // RGBA with 16 bits of colour and 16 of depth.
    let pfd = PFD as usize;
    data[pfd..pfd + 10].copy_from_slice(&[40, 0, 1, 0, 0x25, 0, 0, 0, 0, 16]);
    data[pfd + 23] = 16;
    let mut b = Builder::exe(BASE);
    let names: Vec<Vec<Imp>> = DLLS
        .iter()
        .map(|(_, names)| names.iter().map(|n| Imp::Name(n)).collect())
        .collect();
    let imports: Vec<_> = DLLS
        .iter()
        .zip(&names)
        .map(|((dll, _), n)| (*dll, &n[..]))
        .collect();
    let iat = b.imports(&imports).concat();
    let all: Vec<&str> = DLLS.iter().flat_map(|(_, names)| *names).copied().collect();
    let data_rva = b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let at = |offset: u32| (BASE + data_rva + offset) as u64;
    let code_rva = b.next_rva();
    let assemble = || -> Result<Vec<u8>, IcedError> {
        let mut a = CodeAssembler::new(32)?;
        let call = |a: &mut CodeAssembler, name: &str, args: &[u32]| {
            for &arg in args.iter().rev() {
                a.push(arg as i32)?;
            }
            let place = all.iter().position(|n| *n == name).unwrap();
            a.call(dword_ptr(iat[place] as u64))
        };
        let class = at(CLASS) as u32;
        // A visible popup window.
        let window = [0, class, class, 0x9000_0000, 0, 0, 64, 64, 0, 0, BASE, 0];
        call(&mut a, "CreateWindowExA", &window)?;
        a.push(eax)?;
        call(&mut a, "GetDC", &[])?;
        a.mov(dword_ptr(at(HDC)), eax)?;
        a.push(at(PFD) as i32)?;
        a.push(eax)?;
        call(&mut a, "ChoosePixelFormat", &[])?;
        a.push(at(PFD) as i32)?;
        a.push(eax)?;
        a.push(dword_ptr(at(HDC)))?;
        call(&mut a, "SetPixelFormat", &[])?;
        a.push(dword_ptr(at(HDC)))?;
        call(&mut a, "wglCreateContext", &[])?;
        a.push(eax)?;
        a.push(dword_ptr(at(HDC)))?;
        call(&mut a, "wglMakeCurrent", &[])?;
        a.mov(dword_ptr(at(READY)), eax)?;
        let mut again = a.create_label();
        a.set_label(&mut again)?;
        for k in 0..TRIANGLES {
            let f = f32::to_bits;
            let x = (k % 8) as f32 / 4.0 - 1.0;
            let y = (k / 8) as f32 / 4.0 - 1.0;
            call(&mut a, "glBegin", &[4])?;
            call(&mut a, "glColor3f", &[f(1.0), f(0.5), f(0.25)])?;
            call(&mut a, "glVertex3f", &[f(x), f(y), f(0.0)])?;
            call(&mut a, "glVertex3f", &[f(x + 0.25), f(y), f(0.0)])?;
            call(&mut a, "glVertex3f", &[f(x), f(y + 0.25), f(0.0)])?;
            call(&mut a, "glEnd", &[])?;
        }
        // The depth mask's other value: the next triangles can't join.
        a.mov(eax, dword_ptr(at(COUNT)))?;
        a.and(eax, 1)?;
        a.push(eax)?;
        call(&mut a, "glDepthMask", &[])?;
        a.inc(dword_ptr(at(COUNT)))?;
        a.jmp(again)?;
        a.assemble((BASE + code_rva) as u64)
    };
    let code = assemble().unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.entry(code_rva);
    (b.build(), BASE + data_rva)
}
