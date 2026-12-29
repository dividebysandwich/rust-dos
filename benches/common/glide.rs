//! A Win32 program on a Voodoo3 that draws small Gouraud-shaded,
//! depth-tested triangles through the built-in Glide (GLIDE2X.DLL)
//! forever, run a slice of emulated time at a time: what
//! `benches/icount.rs` counts of a triangle's way from `grDrawTriangle`
//! to the card's registers.

use super::scratch;
use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{self, NoHook, StopReason};
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::video::bios;
use rust_dos::voodoo::gpu::GpuLink;
use rust_dos::voodoo::mirror::Command;
use rust_dos::voodoo::{Board, Now};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::hint::black_box;

/// Guest instructions a slice runs. The loop takes a few a triangle, and
/// the trap into Glide counts as one, so a slice draws a few thousand.
pub const SLICE: u64 = 20_000;

const BASE: u32 = 0x40_0000;

const GLIDE: &[&str] = &[
    "_grGlideInit@0",
    "_grSstQueryHardware@4",
    "_grSstSelect@4",
    "_grSstWinOpen@28",
    "_guColorCombineFunction@4",
    "_grDepthBufferMode@4",
    "_grDepthBufferFunction@4",
    "_grDrawTriangle@12",
    "_grConstantColorValue@4",
];

// The data's layout: the hardware description grSstQueryHardware fills
// in, a flag set once Glide is open, the count of triangles asked for,
// and the vertices.
const HWCONFIG: u32 = 0x100;
const READY: u32 = 0x40;
const COUNT: u32 = 0x44;
const VERTICES: u32 = 0x400;
const DATA_SIZE: usize = 0x1000;

/// A GrVertex is 15 floats: x, y, z, r, g, b, ooz, a, oow, then each
/// texture unit's sow, tow and oow.
const VERTEX: u32 = 60;

/// A machine with the built-in Windows and a Voodoo3 running the
/// program, past opening Glide and some triangles, with the card drawing
/// on the emulator's thread.
pub fn drawing(name: &str) -> Box<Cpu> {
    drawing_with(name, false)
}

/// `drawing`, and with `colour_changes` the program sets the constant
/// colour (grConstantColorValue, which writes color0 and color1) before
/// each triangle: a mode register written between every two triangles,
/// which the triangles drawn with iterated colour don't show.
fn drawing_with(name: &str, colour_changes: bool) -> Box<Cpu> {
    // The workers' threads aren't counted, and when they run is up to
    // the host: without them the count repeats exactly.
    // SAFETY: the benchmark's process is single-threaded here.
    unsafe { std::env::set_var("RUST_DOS_VOODOO_THREADS", "0") };
    let dir = scratch(name);
    let (program, data) = program(colour_changes);
    std::fs::write(dir.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(dir);
    bios::install(
        &mut cpu.bus,
        VideoSetup {
            adapter: Adapter::Voodoo3,
            ..Default::default()
        },
    );
    cpu.bus.configure_voodoo(Some(Board::Voodoo3));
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
    assert_eq!(peek(&cpu, data + READY), 1, "Glide didn't open");
    for _ in 0..20 {
        slice(&mut cpu);
    }
    let before = peek(&cpu, data + COUNT);
    slice(&mut cpu);
    assert!(
        peek(&cpu, data + COUNT) > before + 100,
        "no triangles drawn"
    );
    cpu
}

/// An OpenGL renderer that takes every job the card leaves to it and
/// drops the recording: the card's own work for triangles the renderer
/// draws, without the renderer's.
struct TakesAll;

impl GpuLink for TakesAll {
    fn ready(&self) -> bool {
        true
    }

    fn run(&mut self, commands: Vec<Command>) {
        black_box(commands);
    }

    fn read(&mut self, _at: u32, _out: &mut [u8]) -> bool {
        false
    }
}

/// The jobs the card left to the renderer so far.
fn gpu_only_jobs(cpu: &Cpu) -> u64 {
    let card = cpu.bus.voodoo.as_ref().unwrap();
    card.describe(Now::default())["gpu_only_jobs"].as_u64().unwrap()
}

/// `drawing`, with the card recording its drawing for an OpenGL renderer
/// that takes every triangle (`TakesAll`), as on a Voodoo3 with
/// `voodoo_renderer=opengl`. The recording is emptied before the slice
/// counted, as the display empties it each frame.
pub fn drawing_recorded(name: &str) -> Box<Cpu> {
    recorded(drawing(name))
}

/// `drawing_recorded`, with the constant colour set before each
/// triangle (`drawing_with`).
pub fn drawing_recorded_colour_changes(name: &str) -> Box<Cpu> {
    recorded(drawing_with(name, true))
}

fn recorded(mut cpu: Box<Cpu>) -> Box<Cpu> {
    let card = cpu.bus.voodoo.as_mut().unwrap();
    card.set_mirror(true);
    card.set_software_picture(false);
    card.set_gpu_link(Some(Box::new(TakesAll)));
    card.set_gpu_reads(true);
    for _ in 0..5 {
        slice(&mut cpu);
        black_box(cpu.bus.voodoo.as_mut().unwrap().take_mirror());
    }
    let before = gpu_only_jobs(&cpu);
    slice(&mut cpu);
    black_box(cpu.bus.voodoo.as_mut().unwrap().take_mirror());
    assert!(
        gpu_only_jobs(&cpu) > before + 100,
        "the renderer took no triangles"
    );
    cpu
}

/// One slice of the program.
pub fn slice(cpu: &mut Cpu) {
    let end = cpu.bus.clock.icount + SLICE;
    cpu.bus.start_batch(end);
    while cpu.bus.clock.icount < end {
        match exec::run_batch(cpu, &mut NoHook, false) {
            StopReason::BatchEnd => break,
            StopReason::Exit | StopReason::ShellReloaded => panic!("the program ended"),
            _ => cpu.bus.start_batch(end),
        }
    }
    black_box(cpu.eip());
}

pub fn paged(cpu: &Cpu) -> bool {
    cpu.cr0 & 0x8000_0001 == 0x8000_0001
}

/// The program's dword at `lin`, through its page tables.
pub fn peek(cpu: &Cpu, lin: u32) -> u32 {
    let table = |base: u32, index: u32| {
        cpu.bus
            .read_32((base & !0xFFF) as usize + 4 * index as usize)
    };
    let pde = table(cpu.cr3, lin >> 22);
    assert!(pde & 1 != 0, "no page table for {lin:X}");
    let pte = table(pde, (lin >> 12) & 0x3FF);
    assert!(pte & 1 != 0, "no page at {lin:X}");
    cpu.bus
        .read_32((pte & !0xFFF) as usize + (lin & 0xFFF) as usize)
}

/// The program and where its data is: Glide opened at 640x480, iterated
/// colour, a depth buffer with the less-than test, then a triangle of 8
/// pixels a side drawn over and over, with `colour_changes` each after
/// setting the constant colour to one of two values in turn.
fn program(colour_changes: bool) -> (Vec<u8>, u32) {
    let mut data = vec![0u8; DATA_SIZE];
    let corners = [(100.0, 100.0), (108.0, 100.0), (100.0, 108.0)];
    for (i, &(x, y)) in corners.iter().enumerate() {
        let c = 60.0 * i as f32;
        let floats = [
            x,
            y,
            0.0,
            255.0 - c,
            c,
            128.0,
            1000.0,
            255.0,
            1.0,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            1.0,
        ];
        for (j, f) in floats.iter().enumerate() {
            let at = (VERTICES + VERTEX * i as u32) as usize + 4 * j;
            data[at..at + 4].copy_from_slice(&f.to_bits().to_le_bytes());
        }
    }
    let mut b = Builder::exe(BASE);
    let glide: Vec<Imp> = GLIDE.iter().map(|n| Imp::Name(n)).collect();
    let kernel = [Imp::Name("ExitProcess")];
    let iat = b
        .imports(&[("GLIDE2X.DLL", &glide), ("KERNEL32.DLL", &kernel)])
        .concat();
    let data_rva = b.section(
        ".data",
        &data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let at = |offset: u32| (BASE + data_rva + offset) as u64;
    let import = |name: &str| iat[GLIDE.iter().position(|n| *n == name).unwrap()] as u64;
    let code_rva = b.next_rva();
    let assemble = || -> Result<Vec<u8>, IcedError> {
        let mut a = CodeAssembler::new(32)?;
        let call = |a: &mut CodeAssembler, name: &str, args: &[u32]| {
            for &arg in args.iter().rev() {
                a.push(arg as i32)?;
            }
            a.call(dword_ptr(import(name)))
        };
        call(&mut a, "_grGlideInit@0", &[])?;
        call(&mut a, "_grSstQueryHardware@4", &[at(HWCONFIG) as u32])?;
        call(&mut a, "_grSstSelect@4", &[0])?;
        // Resolution 640x480, 60 Hz, ARGB, origin upper left, two colour
        // buffers and one auxiliary buffer.
        call(&mut a, "_grSstWinOpen@28", &[0, 7, 0, 0, 0, 2, 1])?;
        // GR_COLORCOMBINE_ITRGB.
        call(&mut a, "_guColorCombineFunction@4", &[2])?;
        // GR_DEPTHBUFFER_ZBUFFER, GR_CMP_LESS.
        call(&mut a, "_grDepthBufferMode@4", &[1])?;
        call(&mut a, "_grDepthBufferFunction@4", &[1])?;
        a.mov(dword_ptr(at(READY)), 1)?;
        let mut again = a.create_label();
        a.set_label(&mut again)?;
        let vertex = |i: u32| at(VERTICES + VERTEX * i) as u32;
        if colour_changes {
            // The count's low bit picks the colour: 0 or FF000000h.
            a.mov(eax, dword_ptr(at(COUNT)))?;
            a.and(eax, 1)?;
            a.neg(eax)?;
            a.and(eax, 0xFF00_0000u32 as i32)?;
            a.push(eax)?;
            a.call(dword_ptr(import("_grConstantColorValue@4")))?;
        }
        call(
            &mut a,
            "_grDrawTriangle@12",
            &[vertex(0), vertex(1), vertex(2)],
        )?;
        a.inc(dword_ptr(at(COUNT)))?;
        a.jmp(again)?;
        a.assemble((BASE + code_rva) as u64)
    };
    let code = assemble().unwrap();
    assert_eq!(
        b.section(
            ".text",
            &code,
            pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ
        ),
        code_rva
    );
    b.entry(code_rva);
    (b.build(), BASE + data_rva)
}
