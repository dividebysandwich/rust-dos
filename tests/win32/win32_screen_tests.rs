//! The built-in Windows' screen on a Voodoo3, whose own memory and
//! modes the desktop, GDI and DirectDraw use: the desktop at 16 bits a
//! pixel in the card's extended mode, GDI drawing on it, DirectDraw's
//! full-screen modes set through the card's registers and flipped by its
//! display start, Lock giving the card's memory, and the desktop back
//! after. The programs are PE files made with rust-dos-pe's builder,
//! their code assembled with iced, as in win32_ddraw_tests.rs; each
//! leaves its results in its data and spins, and the test looks at them
//! and at the card while the program is still there.
//!
//! The 3dfx device of a Voodoo Graphics or Voodoo2 add-on card, beside
//! the machine's own display adapter, is DirectDraw's second device:
//! listed with 3dfx's GUID, set to the card's modes, its buffers locked,
//! filled, copied and flipped, and the VGA's picture back after.

use iced_x86::code_asm::*;
use rust_dos::config::WindowsVersion;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, run_batch};
use rust_dos::toadforce::{pci as toad_pci, regs as toad_regs};
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::video::{self, Frame, bios};
use rust_dos::voodoo::Board;
use rust_dos::voodoo::banshee::{
    VID_DESKTOP_OVERLAY_STRIDE, VID_DESKTOP_START_ADDR, VID_PROC_CFG, VIDPROC_HALF_MODE,
};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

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

/// The import `name` says: "#2" is ordinal 2, any other a name.
fn import(name: &str) -> Imp<'_> {
    match name.strip_prefix('#').and_then(|n| n.parse().ok()) {
        Some(ordinal) => Imp::Ordinal(ordinal),
        None => Imp::Name(name),
    }
}

/// A program importing `imports` (see `import`), with `data` and the
/// code `f` makes, and where its data is.
fn program(
    imports: &[(&str, &[&str])],
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> (Vec<u8>, u32) {
    let mut b = Builder::exe(BASE);
    let lists: Vec<Vec<Imp>> = imports
        .iter()
        .map(|(_, names)| names.iter().map(|n| import(n)).collect())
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
    assert_eq!(
        b.section(
            ".text",
            &code,
            pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ
        ),
        code_rva
    );
    b.entry(code_rva);
    (b.build(), layout.data)
}

/// A Voodoo3 machine with the built-in Windows on and `program` loaded
/// from the shell as T.EXE.
fn machine(test: &str, program: Vec<u8>) -> Box<Cpu> {
    machine_with(test, &[("T.EXE", program)])
}

/// `machine` with the files `files` on C:, T.EXE among them.
fn machine_with(test: &str, files: &[(&str, Vec<u8>)]) -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_screen").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (name, file) in files {
        fs::write(base.join(name), file).unwrap();
    }
    let mut cpu = Cpu::new(base);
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
    cpu
}

/// What the program printed.
fn printed(cpu: &Cpu) -> String {
    let console = cpu.host_console.as_ref().unwrap();
    String::from_utf8_lossy(&console.stdout).into_owned()
}

/// The physical address of the program's `lin`, through its page tables.
fn physical(cpu: &Cpu, lin: u32) -> usize {
    let pde = cpu
        .bus
        .read_32((cpu.cr3 & !0xFFF) as usize + 4 * (lin >> 22) as usize);
    assert!(pde & 1 != 0, "no page table for {lin:X}");
    let pte = cpu
        .bus
        .read_32((pde & !0xFFF) as usize + 4 * ((lin >> 12) & 0x3FF) as usize);
    assert!(pte & 1 != 0, "no page at {lin:X}");
    (pte & !0xFFF) as usize + (lin & 0xFFF) as usize
}

/// The program's dword at `lin`.
fn peek(cpu: &Cpu, lin: u32) -> u32 {
    cpu.bus.read_32(physical(cpu, lin))
}

/// Run the program until DONE in its data is `step`.
fn run_until(cpu: &mut Cpu, data: u32, step: u32) {
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(cpu, &mut NoHook, false);
        // The program's memory is there while its code runs, with paging.
        let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
        if paged && peek(cpu, data + DONE) == step {
            return;
        }
    }
    panic!(
        "the program didn't get to step {step}: {:?}, at {:X}",
        printed(cpu),
        cpu.eip()
    );
}

/// Let the program waiting for its next step (`wait`) go on.
fn go_on(cpu: &mut Cpu, data: u32) {
    let at = physical(cpu, data + GO);
    let next = cpu.bus.read_32(at) + 1;
    cpu.bus.write_32(at, next);
}

// The data's layout.

const HWND: u32 = 0x00;
const DD: u32 = 0x04;
const FRONT: u32 = 0x08;
const BACK: u32 = 0x0C;
const PALETTE: u32 = 0x10;
const HDC: u32 = 0x14;
const TARGET: u32 = 0x18;
const ZBUF: u32 = 0x1C;
/// The results of the calls, in order.
const RESULTS: u32 = 0x40;
const DONE: u32 = 0xC0;
const GO: u32 = 0xC4;
/// Values the program copied for the test: pointers and pitches.
const SEEN: u32 = 0xD0;
const DESC: u32 = 0x100;
const CAPS: u32 = 0x180;
const LOCKED: u32 = 0x200;
const MODE: u32 = 0x280;
const CLASS: u32 = 0x320;
const ENTRIES: u32 = 0x400;
const DATA_SIZE: usize = 0x1000;

/// The data the programs start with: the window class's name.
fn data() -> Vec<u8> {
    let mut data = vec![0u8; DATA_SIZE];
    put(&mut data, CLASS, b"Static\0");
    data
}

fn put(data: &mut [u8], offset: u32, bytes: &[u8]) {
    data[offset as usize..offset as usize + bytes.len()].copy_from_slice(bytes);
}

fn put32(data: &mut [u8], offset: u32, value: u32) {
    put(data, offset, &value.to_le_bytes());
}

/// An argument a program passes.
#[derive(Clone, Copy)]
enum Arg {
    /// A value.
    I(u32),
    /// The address of the data's byte at an offset.
    At(u32),
    /// The value in the data at an offset.
    Val(u32),
}

fn push(a: &mut CodeAssembler, l: &Layout, args: &[Arg]) -> Result<(), IcedError> {
    for arg in args.iter().rev() {
        match *arg {
            Arg::I(v) => a.push(v as i32)?,
            Arg::At(o) => a.push(l.at(o) as i32)?,
            Arg::Val(o) => a.push(dword_ptr(l.at(o)))?,
        }
    }
    Ok(())
}

/// The program's call results, one after another in RESULTS.
struct Calls {
    next: u32,
}

impl Calls {
    fn keep(&mut self, a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
        a.mov(dword_ptr(l.at(RESULTS + 4 * self.next)), eax)?;
        self.next += 1;
        Ok(())
    }

    /// Call the import `index` with `args`.
    fn api(
        &mut self,
        a: &mut CodeAssembler,
        l: &Layout,
        index: usize,
        args: &[Arg],
    ) -> Result<(), IcedError> {
        push(a, l, args)?;
        a.call(l.import(index))?;
        self.keep(a, l)
    }

    /// Call method `method` of the interface whose pointer is at data
    /// offset `object`, with `args` after `this`.
    fn com(
        &mut self,
        a: &mut CodeAssembler,
        l: &Layout,
        object: u32,
        method: u32,
        args: &[Arg],
    ) -> Result<(), IcedError> {
        push(a, l, args)?;
        a.mov(eax, dword_ptr(l.at(object)))?;
        a.push(eax)?;
        a.mov(eax, dword_ptr(eax))?;
        a.call(dword_ptr(eax + 4 * method))?;
        self.keep(a, l)
    }
}

/// Copy the dword at data offset `from` to SEEN's slot `slot`.
fn see(a: &mut CodeAssembler, l: &Layout, from: u32, slot: u32) -> Result<(), IcedError> {
    a.mov(eax, dword_ptr(l.at(from)))?;
    a.mov(dword_ptr(l.at(SEEN + 4 * slot)), eax)
}

/// Step `step` done: DONE says so, and the program waits until the test
/// lets it go on (GO counts up to `step`).
fn wait(a: &mut CodeAssembler, l: &Layout, step: u32) -> Result<(), IcedError> {
    a.mov(dword_ptr(l.at(DONE)), step)?;
    let mut again = a.create_label();
    a.set_label(&mut again)?;
    a.cmp(dword_ptr(l.at(GO)), step as i32)?;
    a.jb(again)
}

/// The end of a program: DONE set to `step`, and it spins, its memory
/// there to look at.
fn finish(a: &mut CodeAssembler, l: &Layout, step: u32) -> Result<(), IcedError> {
    a.mov(dword_ptr(l.at(DONE)), step)?;
    let mut again = a.create_label();
    a.set_label(&mut again)?;
    a.jmp(again)
}

/// The results of the first `n` calls, read from the program's data.
fn results(cpu: &Cpu, data: u32, n: u32) -> Vec<u32> {
    (0..n).map(|i| peek(cpu, data + RESULTS + 4 * i)).collect()
}

fn seen(cpu: &Cpu, data: u32, slot: u32) -> u32 {
    peek(cpu, data + SEEN + 4 * slot)
}

// Methods' places in their vtables.
const DD_CREATE_PALETTE: u32 = 5;
const DD_CREATE_SURFACE: u32 = 6;
const DD_GET_DISPLAY_MODE: u32 = 12;
const DD_RESTORE_DISPLAY_MODE: u32 = 19;
const DD_SET_COOPERATIVE_LEVEL: u32 = 20;
const DD_SET_DISPLAY_MODE: u32 = 21;
const S_FLIP: u32 = 11;
const S_GET_ATTACHED_SURFACE: u32 = 12;
const S_LOCK: u32 = 25;
const S_SET_PALETTE: u32 = 31;
const S_UNLOCK: u32 = 32;

const DDSD_CAPS: u32 = 0x1;
const DDSD_HEIGHT: u32 = 0x2;
const DDSD_WIDTH: u32 = 0x4;
const DDSD_BACKBUFFERCOUNT: u32 = 0x20;
const DDSD_ZBUFFERBITDEPTH: u32 = 0x40;
const DDSD_PIXELFORMAT: u32 = 0x1000;
const DDSCAPS_BACKBUFFER: u32 = 0x4;
const DDSCAPS_COMPLEX: u32 = 0x8;
const DDSCAPS_FLIP: u32 = 0x10;
const DDSCAPS_OFFSCREENPLAIN: u32 = 0x40;
const DDSCAPS_PRIMARYSURFACE: u32 = 0x200;
const DDSCAPS_3DDEVICE: u32 = 0x2000;
const DDSCAPS_VIDEOMEMORY: u32 = 0x4000;
const DDSCAPS_TEXTURE: u32 = 0x1000;
const DDSCAPS_LOCALVIDMEM: u32 = 0x1000_0000;
const DDSCAPS_ZBUFFER: u32 = 0x2_0000;
const DDSCL_FULLSCREEN: u32 = 0x1;
const DDSCL_NORMAL: u32 = 0x8;
const DDSCL_EXCLUSIVE: u32 = 0x10;
const DDPCAPS_8BIT: u32 = 0x4;
const DDPCAPS_ALLOW256: u32 = 0x40;
const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const BITSPIXEL: u32 = 12;

/// A DDSURFACEDESC at `offset` with `flags`, `caps` and the rest given.
fn desc(data: &mut [u8], offset: u32, flags: u32, caps: u32, w: u32, h: u32, backbuffers: u32) {
    put32(data, offset, 108);
    put32(data, offset + 0x04, flags);
    put32(data, offset + 0x08, h);
    put32(data, offset + 0x0C, w);
    put32(data, offset + 0x14, backbuffers);
    put32(data, offset + 0x68, caps);
}

const USER32: (&str, &[&str]) = ("USER32.DLL", &["CreateWindowExA", "GetDC"]);
const GDI32: (&str, &[&str]) = ("GDI32.DLL", &["GetDeviceCaps", "SetPixel", "GetPixel"]);
const DDRAW: (&str, &[&str]) = ("DDRAW.DLL", &["DirectDrawCreate"]);
const CREATE_WINDOW: usize = 0;
const GET_DC: usize = 1;
const GET_DEVICE_CAPS: usize = 2;
const SET_PIXEL: usize = 3;
const GET_PIXEL: usize = 4;
const DIRECT_DRAW_CREATE: usize = 5;

/// Make a window, as CreateWindowExA's arguments say, and a DirectDraw
/// object.
fn start(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    rect: (u32, u32, u32, u32),
) -> Result<(), IcedError> {
    let (x, y, w, h) = rect;
    c.api(
        a,
        l,
        CREATE_WINDOW,
        &[
            Arg::I(0),
            Arg::At(CLASS),
            Arg::At(CLASS),
            Arg::I(WS_POPUP | WS_VISIBLE),
            Arg::I(x),
            Arg::I(y),
            Arg::I(w),
            Arg::I(h),
            Arg::I(0),
            Arg::I(0),
            Arg::I(BASE),
            Arg::I(0),
        ],
    )?;
    a.mov(dword_ptr(l.at(HWND)), eax)?;
    c.api(
        a,
        l,
        DIRECT_DRAW_CREATE,
        &[Arg::I(0), Arg::At(DD), Arg::I(0)],
    )
}

/// The card's pixel at (`x`, `y`) as the emulator's display shows it.
fn shown(cpu: &mut Cpu, x: usize, y: usize) -> [u8; 3] {
    let (width, height) = video::frame_size(&cpu.bus);
    let mut frame = Frame::new(width, height);
    video::render_screen(&mut frame, &cpu.bus);
    let at = (y * width as usize + x) * 4;
    [frame.rgba[at], frame.rgba[at + 1], frame.rgba[at + 2]]
}

fn card_reg(cpu: &Cpu, offset: u32) -> u32 {
    cpu.bus
        .voodoo
        .as_ref()
        .unwrap()
        .banshee()
        .unwrap()
        .reg(offset)
}

/// A word of the card's memory at byte `addr`.
fn card_word(cpu: &Cpu, addr: u32) -> u16 {
    cpu.bus
        .voodoo
        .as_ref()
        .unwrap()
        .frame_buffer()
        .get(addr as usize / 2)
}

/// The card's desktop size, pixel format (vidProcCfg bits 18-20) and
/// stride.
fn card_mode(cpu: &Cpu) -> (u32, u32, u32, u32) {
    let b = cpu.bus.voodoo.as_ref().unwrap().banshee().unwrap();
    assert!(b.extended(), "the card shows its own mode");
    let (w, h) = b.desktop_size();
    let cfg = b.reg(VID_PROC_CFG);
    let h = if cfg & VIDPROC_HALF_MODE != 0 {
        h / 2
    } else {
        h
    };
    (
        w,
        h,
        (cfg >> 18) & 7,
        b.reg(VID_DESKTOP_OVERLAY_STRIDE) & 0x3FFF,
    )
}

/// On the desktop: GDI's depth, a pixel set through GDI and read back,
/// and DirectDraw's display mode.
fn desktop_program() -> (Vec<u8>, u32) {
    let mut d = data();
    put32(&mut d, MODE, 108);
    program(&[USER32, GDI32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        c.api(a, l, GET_DC, &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(HDC)), eax)?;
        c.api(a, l, GET_DEVICE_CAPS, &[Arg::Val(HDC), Arg::I(BITSPIXEL)])?;
        // Red at (300, 200) and a gray at (301, 200).
        c.api(
            a,
            l,
            SET_PIXEL,
            &[Arg::Val(HDC), Arg::I(300), Arg::I(200), Arg::I(0x0000_00FF)],
        )?;
        c.api(
            a,
            l,
            SET_PIXEL,
            &[Arg::Val(HDC), Arg::I(301), Arg::I(200), Arg::I(0x0012_3456)],
        )?;
        c.api(a, l, GET_PIXEL, &[Arg::Val(HDC), Arg::I(301), Arg::I(200)])?;
        c.com(a, l, DD, DD_GET_DISPLAY_MODE, &[Arg::At(MODE)])?;
        finish(a, l, 1)
    })
}

#[test]
fn the_desktop_is_16_bits_in_the_cards_memory() {
    let (program, data) = desktop_program();
    let mut cpu = machine("desktop", program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 8);
    assert_eq!(r[1], 0, "DirectDrawCreate");
    assert_eq!(r[3], 16, "GetDeviceCaps(BITSPIXEL)");
    assert_eq!(r[4], 0x0000_00FF, "SetPixel");
    // The screen has the color in 5-6-5, half a step taken off first, and
    // GetPixel gives the step after it (fixtures/probe-dib-to-16bit).
    assert_eq!(r[6], 0x0010_3458, "GetPixel");
    assert_eq!(r[7], 0, "GetDisplayMode");
    // The card's mode: 640x480, 5-6-5, 1280 bytes a row, from 0.
    assert_eq!(card_mode(&cpu), (640, 480, 1, 1280));
    assert_eq!(card_reg(&cpu, VID_DESKTOP_START_ADDR), 0);
    assert_eq!(card_word(&cpu, 200 * 1280 + 300 * 2), 0xF800);
    assert_eq!(card_word(&cpu, 200 * 1280 + 301 * 2), 0x5181);
    assert_eq!(shown(&mut cpu, 300, 200), [0xFF, 0, 0]);
    // DirectDraw's mode is the desktop's: 16 bits, 5-6-5.
    let mode = |o: u32| peek(&cpu, data + MODE + o);
    assert_eq!((mode(0x0C), mode(0x08), mode(0x10)), (640, 480, 1280));
    assert_eq!(mode(0x48 + 12), 16);
    assert_eq!(
        (mode(0x48 + 16), mode(0x48 + 20), mode(0x48 + 24)),
        (0xF800, 0x07E0, 0x001F)
    );
}

/// Full screen at 640x480x16, after the desktop showed (step 1): a flip
/// chain, a pixel written to the back buffer through Lock and a flip
/// that shows it (step 2); then the mode given back (step 3).
fn fullscreen_program() -> (Vec<u8>, u32) {
    flipping_program(0, 0)
}

/// `fullscreen_program` that makes `more` flips one after the other
/// after step 2, each waiting for the last to show, and stops at step 3
/// after them. The chain has `caps` as well.
fn flipping_program(more: u32, caps: u32) -> (Vec<u8>, u32) {
    let mut d = data();
    desc(
        &mut d,
        DESC,
        DDSD_CAPS | DDSD_BACKBUFFERCOUNT,
        DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX | caps,
        0,
        0,
        1,
    );
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, LOCKED, 108);
    program(&[USER32, GDI32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 320, 240))?;
        wait(a, l, 1)?;
        c.com(
            a,
            l,
            DD,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_SET_DISPLAY_MODE,
            &[Arg::I(640), Arg::I(480), Arg::I(16)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(DESC), Arg::At(FRONT), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            FRONT,
            S_GET_ATTACHED_SURFACE,
            &[Arg::At(CAPS), Arg::At(BACK)],
        )?;
        c.com(
            a,
            l,
            BACK,
            S_LOCK,
            &[Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)],
        )?;
        see(a, l, LOCKED + 0x24, 0)?;
        see(a, l, LOCKED + 0x10, 1)?;
        // Red and green at the start of the first row, blue on the
        // second.
        a.mov(edi, dword_ptr(l.at(LOCKED + 0x24)))?;
        a.mov(dword_ptr(edi), 0x07E0_F800)?;
        a.add(edi, dword_ptr(l.at(LOCKED + 0x10)))?;
        a.mov(word_ptr(edi), 0x001F)?;
        c.com(a, l, BACK, S_UNLOCK, &[Arg::I(0)])?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(1)])?;
        wait(a, l, 2)?;
        for _ in 0..more {
            c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(1)])?;
        }
        if more > 0 {
            wait(a, l, 3)?;
        }
        c.com(a, l, DD, DD_RESTORE_DISPLAY_MODE, &[])?;
        c.com(
            a,
            l,
            DD,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::Val(HWND), Arg::I(DDSCL_NORMAL)],
        )?;
        finish(a, l, 3)
    })
}

#[test]
fn a_full_screen_mode_flips_in_the_cards_memory_and_the_desktop_comes_back() {
    let (program, data) = fullscreen_program();
    let mut cpu = machine("fullscreen", program);
    run_until(&mut cpu, data, 1);
    // The desktop, with the window at its top left.
    let desktop = |cpu: &Cpu| {
        let b = cpu.bus.voodoo.as_ref().unwrap().frame_buffer();
        (0..640 * 480).map(|i| b.get(i)).collect::<Vec<_>>()
    };
    let before = desktop(&cpu);
    assert_eq!(card_mode(&cpu), (640, 480, 1, 1280));
    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 2);
    assert_eq!(results(&cpu, data, 9)[1..], [0; 8]);
    assert_eq!(card_mode(&cpu), (640, 480, 1, 1280));
    // The back buffer was after the screen's 614400 bytes; the flip shows
    // it, and its pixels are the program's.
    let start = card_reg(&cpu, VID_DESKTOP_START_ADDR);
    assert_eq!(start, 640 * 480 * 2);
    assert_eq!(seen(&cpu, data, 1), 1280);
    assert_eq!(card_word(&cpu, start), 0xF800);
    assert_eq!(card_word(&cpu, start + 2), 0x07E0);
    assert_eq!(card_word(&cpu, start + 1280), 0x001F);
    assert_eq!(shown(&mut cpu, 0, 0), [0xFF, 0, 0]);
    assert_eq!(shown(&mut cpu, 1, 0), [0, 0xFF, 0]);
    assert_eq!(shown(&mut cpu, 0, 1), [0, 0, 0xFF]);
    // The pointer Lock gave is in the program's view of the card's
    // memory, which is its BAR1.
    let pointer = seen(&cpu, data, 0);
    let bar1 = cpu.bus.voodoo.as_ref().unwrap().banshee().unwrap().pci.bar1;
    assert_eq!(physical(&cpu, pointer) as u32, bar1 + start);

    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 3);
    assert_eq!(results(&cpu, data, 11)[9..], [0; 2]);
    // The desktop's mode again, from the start of memory, repainted.
    // The window, which the mode changes made cover the screen, as
    // DirectDraw does on Windows 98, is over all of it. The program
    // takes no messages, so the window never paints: before, it showed
    // the background the desktop painted as it came up, and now the
    // background shows nowhere.
    assert_eq!(card_mode(&cpu), (640, 480, 1, 1280));
    assert_eq!(card_reg(&cpu, VID_DESKTOP_START_ADDR), 0);
    let after = desktop(&cpu);
    let at = |x: usize, y: usize| y * 640 + x;
    let background = before[at(639, 479)];
    assert!(before[at(0, 0)] == background, "the window showed it");
    for (x, y) in [(0, 0), (319, 239), (639, 479)] {
        assert!(after[at(x, y)] != background, "covered at {x},{y}");
    }
}

/// Let the next retrace come, as the frontend does before it draws.
fn next_retrace(cpu: &mut Cpu) {
    cpu.bus.clock.icount += cpu.bus.clock.cycles_per_ms() as u64 * 20;
    cpu.bus.sync_display();
}

#[test]
fn a_flip_on_the_card_counts_as_a_frame() {
    let (program, data) = fullscreen_program();
    let mut cpu = machine("flip_frames", program);
    run_until(&mut cpu, data, 1);
    let flips = cpu.bus.activity.flips;
    go_on(&mut cpu, data);
    // The program stops right after its flip.
    run_until(&mut cpu, data, 2);
    assert_eq!(results(&cpu, data, 9)[1..], [0; 8]);
    // `cycles=auto` sees it as a flip, a change of the display start,
    // as it sees the VESA BIOS's.
    assert_eq!(cpu.bus.activity.flips - flips, 1);
    // The flip is one frame, at the retrace after it, and nothing after
    // it is another.
    let before = cpu.bus.frames_drawn;
    for _ in 0..3 {
        next_retrace(&mut cpu);
    }
    assert_eq!(cpu.bus.frames_drawn - before, 1);
}

/// A flip made as the retrace has begun shows from the picture's first
/// line, a millisecond later. The next flip of a 16-bit 3D chain waits only
/// for that, on the Voodoo3, and of any chain on the ToadForce: two frames
/// in one refresh, which counted as one.
#[test]
fn two_flips_before_one_retrace_count_as_two_frames() {
    let (program, data) = flipping_program(2, DDSCAPS_3DDEVICE);
    assert_eq!(
        frames_of_two_flips(machine("two_flips", program), data),
        (2, true)
    );
    let (program, data) = flipping_program(2, 0);
    let cpu = vesa_machine("two_flips_toadforce", Adapter::ToadForce, program);
    assert_eq!(frames_of_two_flips(cpu, data), (2, true));
}

/// On an S3 a second flip waits until the last is a frame old
/// (`fixtures/probe-flip-pending`), so that one made as a retrace has begun
/// shows as well. On the Voodoo3 one of a chain without DDSCAPS_3DDEVICE
/// waits for the retrace after it (`fixtures/probe-flip-chains`).
#[test]
fn a_flip_waits_a_frame_for_one_made_in_the_retrace() {
    let (program, data) = flipping_program(2, 0);
    let cpu = vesa_machine("two_flips_s3", Adapter::S3, program.clone());
    assert_eq!(frames_of_two_flips(cpu, data), (2, false));
    let cpu = machine("two_flips_2d", program);
    assert_eq!(frames_of_two_flips(cpu, data), (2, false));
}

/// The frames counted for the last two flips of `flipping_program(2, _)`,
/// the first made as a retrace begins, and whether the second was made
/// before the next one.
fn frames_of_two_flips(mut cpu: Box<Cpu>, data: u32) -> (u64, bool) {
    run_until(&mut cpu, data, 1);
    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 2);
    frames_over_retraces(&mut cpu);
    // On to the start of a retrace.
    let next_retrace_ns = |cpu: &Cpu| {
        let timing = cpu.bus.vga.peek_timing();
        timing.next_retrace(cpu.bus.clock.now_ns())
    };
    let at = next_retrace_ns(&cpu);
    while cpu.bus.clock.now_ns() < at {
        cpu.bus.clock.icount += cpu.bus.clock.cycles_per_ms() as u64 / 20;
        cpu.bus.sync_display();
    }
    let next = next_retrace_ns(&cpu);
    let before = cpu.bus.frames_drawn;
    go_on(&mut cpu, data);
    // In short batches, for the display to see the retrace in between, as
    // it does in play (`Pacer::retrace_batch_end`).
    while peek(&cpu, data + DONE) < 3 {
        assert!(cpu.bus.clock.now_ns() < next + (next - at), "the flips");
        cpu.bus.start_batch(cpu.bus.clock.icount + 200);
        run_batch(&mut cpu, &mut NoHook, false);
        cpu.bus.sync_display();
    }
    let one_refresh = cpu.bus.clock.now_ns() < next;
    frames_over_retraces(&mut cpu);
    (cpu.bus.frames_drawn - before, one_refresh)
}

/// On the desktop, through GDI: a pixel drawn red (step 1), the same
/// pixel blue (step 2), and blue again (step 3).
fn gdi_frames_program() -> (Vec<u8>, u32) {
    program(&[USER32, GDI32, DDRAW], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        c.api(a, l, GET_DC, &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(HDC)), eax)?;
        for (step, color) in [(1, 0x0000_00FF), (2, 0x00FF_0000)] {
            c.api(
                a,
                l,
                SET_PIXEL,
                &[Arg::Val(HDC), Arg::I(300), Arg::I(200), Arg::I(color)],
            )?;
            wait(a, l, step)?;
        }
        c.api(
            a,
            l,
            SET_PIXEL,
            &[Arg::Val(HDC), Arg::I(300), Arg::I(200), Arg::I(0x00FF_0000)],
        )?;
        finish(a, l, 3)
    })
}

/// The frames counted over the next few retraces.
fn frames_over_retraces(cpu: &mut Cpu) -> u64 {
    let before = cpu.bus.frames_drawn;
    for _ in 0..3 {
        next_retrace(cpu);
    }
    cpu.bus.frames_drawn - before
}

#[test]
fn gdi_drawing_that_changes_the_cards_desktop_counts_as_a_frame() {
    let (program, data) = gdi_frames_program();
    let mut cpu = machine("gdi_frames", program);
    run_until(&mut cpu, data, 1);
    frames_over_retraces(&mut cpu);
    // The card shows the desktop from its own memory, which the VGA's
    // rows know nothing of.
    assert!(cpu.bus.voodoo_output());
    // The pixel changes: one frame.
    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 2);
    assert_eq!(shown(&mut cpu, 300, 200), [0, 0, 0xFF]);
    assert_eq!(frames_over_retraces(&mut cpu), 1);
    // Drawn again the same: nothing changed, no frame.
    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 3);
    assert_eq!(frames_over_retraces(&mut cpu), 0);
}

#[test]
fn the_status_names_the_cards_desktop_not_the_vgas_mode() {
    let (program, data) = desktop_program();
    let mut cpu = machine("scanout", program);
    let vga = cpu.bus.scanout();
    assert_eq!(
        (vga.device, vga.name.as_str(), vga.bpp),
        ("vga", "Text80x25Color", None)
    );
    run_until(&mut cpu, data, 1);
    // The VGA keeps the BIOS's text mode under the card's desktop.
    assert!(cpu.bus.video_mode.is_text());
    let shown = cpu.bus.scanout();
    assert_eq!(
        (shown.device, shown.name.as_str(), shown.bpp),
        ("banshee", "Banshee 640x480x16", Some(16))
    );
}

/// A program for `subsystem` that makes no window: it sleeps `ms`, sets
/// DONE to 1 and spins, as a game does while it builds its data before
/// its first window.
fn windowless_program(subsystem: u16, ms: u32) -> (Vec<u8>, u32) {
    let kernel32: (&str, &[&str]) = ("KERNEL32.DLL", &["Sleep"]);
    let (mut image, data) = program(&[kernel32], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        c.api(a, l, 0, &[Arg::I(ms)])?;
        finish(a, l, 1)
    });
    // The optional header's Subsystem, after the PE signature that
    // e_lfanew points to (4 bytes) and the file header (20 bytes):
    // `Builder::exe` makes a console program.
    let pe_offset = u32::from_le_bytes(image[0x3C..0x40].try_into().unwrap()) as usize;
    let at = pe_offset + 24 + 68;
    assert_eq!(image[at..at + 2], pe::SUBSYSTEM_CONSOLE.to_le_bytes());
    image[at..at + 2].copy_from_slice(&subsystem.to_le_bytes());
    (image, data)
}

/// The desktop is on the screen while a program for the GUI subsystem
/// runs, before it has made a window, as on Windows 98 (#4117:
/// Etherlords II builds its maps for a minute before its first window,
/// and the DOS prompt stayed on the screen). A console program keeps the
/// prompt, and so does a GUI one in its first second: a tool that ends
/// by then, such as REGEDIT /s, would clear the prompt's text for
/// nothing.
#[test]
fn a_gui_program_without_a_window_has_the_desktop_on_the_screen() {
    let text = ("vga", "Text80x25Color");
    for (subsystem, ms, shown) in [
        (pe::SUBSYSTEM_GUI, 1500, ("banshee", "Banshee 640x480x16")),
        (pe::SUBSYSTEM_GUI, 500, text),
        (pe::SUBSYSTEM_CONSOLE, 1500, text),
    ] {
        let (program, data) = windowless_program(subsystem, ms);
        let mut cpu = machine(&format!("windowless_{subsystem}_{ms}"), program);
        run_until(&mut cpu, data, 1);
        let scanout = cpu.bus.scanout();
        let has = (scanout.device, scanout.name.as_str());
        assert_eq!(has, shown, "{subsystem}, {ms} ms");
    }
}

/// What a program without a window does, one after another
/// (`steps_program`).
enum Step {
    /// Sleep for so many milliseconds.
    Sleep(u32),
    /// Start the program of this name with CreateProcess, and wait until
    /// it has ended.
    Run(&'static str),
    /// `Run`, with SW_HIDE for its window.
    RunHidden(&'static str),
    AllocConsole,
    FreeConsole,
    /// Write TOOL_TEXT to the standard output.
    Print,
    /// Show a window.
    Window,
    /// Show a window and set a full-screen DirectDraw mode for it.
    FullScreen,
    /// Make a DirectDraw surface in video memory, without a window.
    Surface,
    /// Load a 16-bit DLL through the flat thunks' LoadLibrary16, which
    /// gives the program a task in the Win16 process.
    LoadLibrary16,
    /// Run an invalid instruction, for which the program is ended.
    Fail,
}

/// What a tool prints (`Step::Print`).
const TOOL_TEXT: &str = "TOOL RAN";

/// A program for `subsystem` that does `steps` and ends.
fn steps_program(subsystem: u16, steps: &[Step]) -> Vec<u8> {
    // The name at CLASS, a STARTUPINFOA at LOCKED, and the
    // PROCESS_INFORMATION at SEEN.
    let mut d = data();
    // A second one, at MODE, has STARTF_USESHOWWINDOW and SW_HIDE.
    put32(&mut d, LOCKED, 68);
    put32(&mut d, MODE, 68);
    put32(&mut d, MODE + 0x2C, 1);
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    let caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY;
    desc(&mut d, DESC, flags, caps, 64, 64, 0);
    let at = |i: usize| CLASS + 16 * i as u32;
    for (i, step) in steps.iter().enumerate() {
        let text = match step {
            Step::Run(name) | Step::RunHidden(name) => name,
            Step::Print => TOOL_TEXT,
            Step::Window | Step::FullScreen => "STATIC",
            Step::LoadLibrary16 => "KEYBOARD",
            _ => continue,
        };
        put(&mut d, at(i), format!("{text}\0").as_bytes());
    }
    let kernel32: (&str, &[&str]) = (
        "KERNEL32.DLL",
        &[
            "Sleep",
            "CreateProcessA",
            "WaitForSingleObject",
            "AllocConsole",
            "FreeConsole",
            "ExitProcess",
            "GetStdHandle",
            "WriteFile",
            "#35",
        ],
    );
    // Only for the steps that need them, as USER32 changes how Windows
    // treats a program.
    let mut dlls = vec![kernel32];
    let needs = |s: &Step| matches!(s, Step::Window | Step::FullScreen | Step::Surface);
    if steps.iter().any(needs) {
        dlls.extend([("USER32.DLL", &["CreateWindowExA"][..]), DDRAW]);
    }
    let (mut image, _) = program(&dlls, &d, |a, l| {
        for (i, step) in steps.iter().enumerate() {
            let mut c = Calls { next: 0 };
            match step {
                Step::Sleep(ms) => c.api(a, l, 0, &[Arg::I(*ms)])?,
                Step::Run(_) | Step::RunHidden(_) => {
                    let hidden = matches!(step, Step::RunHidden(_));
                    let mut args = [Arg::I(0); 10];
                    args[1] = Arg::At(at(i));
                    args[8] = Arg::At(if hidden { MODE } else { LOCKED });
                    args[9] = Arg::At(SEEN);
                    c.api(a, l, 1, &args)?;
                    c.api(a, l, 2, &[Arg::Val(SEEN), Arg::I(u32::MAX)])?;
                }
                Step::AllocConsole => c.api(a, l, 3, &[])?,
                Step::FreeConsole => c.api(a, l, 4, &[])?,
                Step::Print => {
                    c.api(a, l, 6, &[Arg::I(-11i32 as u32)])?;
                    a.mov(dword_ptr(l.at(HWND)), eax)?;
                    let len = Arg::I(TOOL_TEXT.len() as u32);
                    let written = Arg::At(TARGET);
                    let args = [Arg::Val(HWND), Arg::At(at(i)), len, written, Arg::I(0)];
                    c.api(a, l, 7, &args)?;
                }
                Step::LoadLibrary16 => c.api(a, l, 8, &[Arg::At(at(i))])?,
                Step::Window | Step::FullScreen => {
                    let mut args = [Arg::I(0); 12];
                    args[1] = Arg::At(at(i));
                    args[3] = Arg::I(WS_POPUP | WS_VISIBLE);
                    (args[6], args[7], args[10]) = (Arg::I(64), Arg::I(64), Arg::I(BASE));
                    c.api(a, l, 9, &args)?;
                    if matches!(step, Step::FullScreen) {
                        a.mov(dword_ptr(l.at(HWND)), eax)?;
                        c.api(a, l, 10, &[Arg::I(0), Arg::At(DD), Arg::I(0)])?;
                        let level = Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
                        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
                        let mode = [Arg::I(640), Arg::I(480), Arg::I(16)];
                        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
                    }
                }
                Step::Surface => {
                    c.api(a, l, 10, &[Arg::I(0), Arg::At(DD), Arg::I(0)])?;
                    let level = [Arg::I(0), Arg::I(DDSCL_NORMAL)];
                    c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
                    let create = [Arg::At(DESC), Arg::At(BACK), Arg::I(0)];
                    c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
                }
                Step::Fail => a.ud2()?,
            }
        }
        Calls { next: 0 }.api(a, l, 5, &[Arg::I(0)])
    });
    let pe_offset = u32::from_le_bytes(image[0x3C..0x40].try_into().unwrap()) as usize;
    let at = pe_offset + 24 + 68;
    image[at..at + 2].copy_from_slice(&subsystem.to_le_bytes());
    image
}

/// Which device showed the screen, one after another, while T.EXE ran to
/// its end.
fn screens(cpu: &mut Cpu) -> Vec<&'static str> {
    let mut seen = vec![cpu.bus.scanout().device];
    for _ in 0..8000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 20_000);
        run_batch(cpu, &mut NoHook, false);
        if !cpu.bus.win32.active() && cpu.programs.processes_ended > 0 {
            return seen;
        }
        let device = cpu.bus.scanout().device;
        if seen.last() != Some(&device) {
            seen.push(device);
        }
    }
    panic!("T.EXE didn't end: {:?}", printed(cpu));
}

/// The desktop's second counts from each GUI program's own start. It
/// waits while a console or a DOS program has the DOS screen, and starts
/// again when that has gone, so the text a tool leaves is still there if
/// the program that ran it ends at once. Without windows, the desktop
/// stays only for a GUI program that no console was opened after, or for
/// a surface in video memory, and it leaves for a failing program's
/// message, also when that has a task in the Win16 process. If windows or
/// a full-screen mode come on the screen later, or are there already, the
/// message is there again once the session has ended.
#[test]
fn the_desktop_waits_for_consoles_and_dos_programs() {
    use Step::*;
    const CONSOLE: u16 = pe::SUBSYSTEM_CONSOLE;
    const GUI: u16 = pe::SUBSYSTEM_GUI;
    // Prints TOOL_TEXT and waits for 27 timer ticks, 1.5 s:
    //     mov ah,9 / mov dx,text / int 21h
    //     mov ax,40h / mov es,ax / mov bx,es:[6Ch]
    // L:  mov ax,es:[6Ch] / sub ax,bx / cmp ax,27 / jb L / int 20h
    let mut dos = vec![
        0xB4, 0x09, 0xBA, 0x1E, 0x01, 0xCD, 0x21, 0xB8, 0x40, 0x00, 0x8E, 0xC0, 0x26, 0x8B, 0x1E,
        0x6C, 0x00, 0x26, 0xA1, 0x6C, 0x00, 0x29, 0xD8, 0x83, 0xF8, 0x1B, 0x72, 0xF5, 0xCD, 0x20,
    ];
    dos.extend(format!("{TOOL_TEXT}$").bytes());
    let installer = [Run("WINDOW.EXE"), Sleep(1500)];
    let files = [
        ("SHORT.EXE", steps_program(GUI, &[Sleep(600)])),
        ("LONG.EXE", steps_program(GUI, &[Sleep(1500)])),
        ("FAIL.EXE", steps_program(GUI, &[Fail])),
        ("WINDOW.EXE", steps_program(GUI, &[Window, Sleep(300)])),
        (
            "HELPER.EXE",
            steps_program(GUI, &[AllocConsole, Sleep(500), FreeConsole]),
        ),
        ("PARENT.EXE", steps_program(CONSOLE, &[Run("TOOL.EXE")])),
        ("TOOL.EXE", steps_program(CONSOLE, &[Sleep(300)])),
        ("SLOW.EXE", steps_program(CONSOLE, &[Print, Sleep(1500)])),
        ("INSTALL.EXE", steps_program(CONSOLE, &installer)),
        ("DOS.COM", dos),
    ];
    // What the program is, the screens it shows, and text that is on the
    // screen when it has ended.
    type Case<'a> = (&'a str, u16, &'a [Step], &'a [&'a str], &'a str);
    let (text, desktop) = ("vga", "banshee");
    let cases: [Case; 24] = [
        (
            "long_child",
            CONSOLE,
            &[Run("LONG.EXE"), Sleep(100)],
            &[text, desktop, text],
            "",
        ),
        (
            "short_children",
            CONSOLE,
            &[Run("SHORT.EXE"), Run("SHORT.EXE")],
            &[text],
            "",
        ),
        ("short_gui_parent", GUI, &[Sleep(500)], &[text], ""),
        (
            "own_console",
            GUI,
            &[AllocConsole, Sleep(1500), FreeConsole, Sleep(1200)],
            &[text, desktop],
            "",
        ),
        (
            "own_console_then_end",
            GUI,
            &[AllocConsole, Print, Sleep(1500), FreeConsole, Sleep(100)],
            &[text],
            TOOL_TEXT,
        ),
        (
            "dos_child",
            GUI,
            &[Run("DOS.COM"), Sleep(1200)],
            &[text, desktop],
            "",
        ),
        (
            "dos_child_then_end",
            GUI,
            &[Run("DOS.COM"), Sleep(100)],
            &[text],
            TOOL_TEXT,
        ),
        (
            "console_child",
            GUI,
            &[Run("SLOW.EXE"), Sleep(1200)],
            &[text, desktop],
            "",
        ),
        (
            "console_child_then_end",
            GUI,
            &[Run("SLOW.EXE"), Sleep(100)],
            &[text],
            TOOL_TEXT,
        ),
        (
            "late_console_child",
            GUI,
            &[Sleep(1200), Run("TOOL.EXE"), Sleep(1200)],
            &[text, desktop, text, desktop],
            "",
        ),
        (
            "hidden_console_child",
            GUI,
            &[Sleep(1200), RunHidden("TOOL.EXE"), Sleep(100)],
            &[text, desktop],
            "",
        ),
        (
            "hidden_installer",
            GUI,
            &[Sleep(1200), RunHidden("INSTALL.EXE"), Sleep(100)],
            &[text, desktop],
            "",
        ),
        (
            "hidden_console_at_start",
            GUI,
            &[RunHidden("SLOW.EXE"), Sleep(100)],
            &[text, desktop],
            "",
        ),
        (
            "hidden_helper_with_own_console",
            GUI,
            &[Sleep(1200), RunHidden("HELPER.EXE"), Sleep(100)],
            &[text, desktop],
            "",
        ),
        (
            "hidden_console_shared",
            GUI,
            &[Sleep(1200), RunHidden("PARENT.EXE"), Sleep(100)],
            &[text, desktop],
            "",
        ),
        (
            "console_with_win16_task",
            CONSOLE,
            &[LoadLibrary16, Run("DOS.COM"), Sleep(1200)],
            &[text],
            TOOL_TEXT,
        ),
        (
            "window_over_own_console",
            GUI,
            &[AllocConsole, Run("WINDOW.EXE"), Sleep(1500)],
            &[text, desktop, text],
            "",
        ),
        (
            "window_over_childs_console",
            GUI,
            &[Run("INSTALL.EXE"), Sleep(100)],
            &[text, desktop, text],
            "",
        ),
        (
            "surface",
            CONSOLE,
            &[Surface, Run("TOOL.EXE"), Run("WINDOW.EXE"), Sleep(100)],
            &[text, desktop],
            "",
        ),
        (
            "failing_child",
            GUI,
            &[Sleep(1200), Run("FAIL.EXE"), Sleep(100)],
            &[text, desktop],
            "FAIL.EXE ended",
        ),
        (
            "failing_child_before_the_desktop",
            GUI,
            &[Run("FAIL.EXE"), Sleep(1200)],
            &[text, desktop],
            "FAIL.EXE ended",
        ),
        (
            "failing_with_window",
            GUI,
            &[Window, Sleep(100), Fail],
            &[text, desktop],
            "T.EXE ended",
        ),
        (
            "failing_full_screen",
            GUI,
            &[FullScreen, Sleep(100), Fail],
            &[text, desktop],
            "T.EXE ended",
        ),
        (
            "failing_with_win16_task",
            GUI,
            &[LoadLibrary16, Sleep(1200), Fail],
            &[text, desktop],
            "T.EXE ended",
        ),
    ];
    let mut wrong = Vec::new();
    for (name, subsystem, steps, expected, left) in cases {
        let mut files = files.to_vec();
        files.push(("T.EXE", steps_program(subsystem, steps)));
        let mut cpu = machine_with(&format!("desktop_{name}"), &files);
        let seen = screens(&mut cpu);
        if seen != expected {
            wrong.push(format!("{name}: {seen:?}, {:?}", printed(&cpu)));
        }
        let shown: String = (0..80 * 25)
            .map(|i| cpu.bus.read_8(0xB8000 + 2 * i) as char)
            .collect();
        if !shown.contains(left) {
            wrong.push(format!("{name}: no {left:?} in {:?}", shown.trim()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A program whose second thread makes a visible window and ends, which
/// takes the window with it, while the main thread goes on: it sleeps,
/// and ends at step 1.
fn thread_window_program() -> (Vec<u8>, u32) {
    let kernel32: (&str, &[&str]) = ("KERNEL32.DLL", &["CreateThread", "Sleep"]);
    let user32: (&str, &[&str]) = ("USER32.DLL", &["CreateWindowExA"]);
    let (create_thread, sleep, create_window) = (0, 1, 2);
    let (mut image, data) = program(&[kernel32, user32], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        // The call leaves the address of the thread's code, which follows
        // it, on the stack.
        let mut past = a.create_label();
        a.call(past)?;
        c.api(
            a,
            l,
            create_window,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_POPUP | WS_VISIBLE),
                Arg::I(0),
                Arg::I(0),
                Arg::I(64),
                Arg::I(64),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        a.set_label(&mut past)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(SEEN)), eax)?;
        c.api(
            a,
            l,
            create_thread,
            &[
                Arg::I(0),
                Arg::I(0),
                Arg::Val(SEEN),
                Arg::I(0),
                Arg::I(0),
                Arg::I(0),
            ],
        )?;
        // The thread made its window; it ends meanwhile.
        let mut made = a.create_label();
        a.set_label(&mut made)?;
        a.cmp(dword_ptr(l.at(HWND)), 0)?;
        a.je(made)?;
        c.api(a, l, sleep, &[Arg::I(500)])?;
        finish(a, l, 1)
    });
    let pe_offset = u32::from_le_bytes(image[0x3C..0x40].try_into().unwrap()) as usize;
    let at = pe_offset + 24 + 68;
    image[at..at + 2].copy_from_slice(&pe::SUBSYSTEM_GUI.to_le_bytes());
    (image, data)
}

/// The desktop stays on the screen while a GUI program runs after its
/// last window went with the thread that made it, as Windows' desktop is
/// there whatever windows there are.
#[test]
fn the_desktop_stays_while_a_gui_program_runs_without_windows() {
    let (program, data) = thread_window_program();
    let mut cpu = machine("thread_window", program);
    run_until(&mut cpu, data, 1);
    assert_ne!(peek(&cpu, data + HWND), 0, "CreateWindowExA");
    let scanout = cpu.bus.scanout();
    assert_eq!(scanout.device, "banshee", "{}", scanout.name);
}

/// A GUI program that the built-in Windows ends before it has a window,
/// here for an invalid instruction, leaves its message on the text
/// screen, also once the desktop has come up for it: the desktop's end
/// would clear it.
#[test]
fn a_gui_program_that_fails_without_a_window_leaves_its_message() {
    for ms in [0, 1500] {
        let kernel32: (&str, &[&str]) = ("KERNEL32.DLL", &["Sleep"]);
        let (mut image, _) = program(&[kernel32], &data(), |a, l| {
            let mut c = Calls { next: 0 };
            c.api(a, l, 0, &[Arg::I(ms)])?;
            a.ud2()
        });
        let pe_offset = u32::from_le_bytes(image[0x3C..0x40].try_into().unwrap()) as usize;
        let at = pe_offset + 24 + 68;
        image[at..at + 2].copy_from_slice(&pe::SUBSYSTEM_GUI.to_le_bytes());
        let mut cpu = machine(&format!("fails_without_window_{ms}"), image);
        let mut desktop = false;
        for _ in 0..4000 {
            cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
            run_batch(&mut cpu, &mut NoHook, false);
            desktop |= cpu.bus.scanout().device == "banshee";
            if cpu.programs.processes_ended > 0 {
                break;
            }
        }
        assert!(cpu.programs.processes_ended > 0, "{:?}", printed(&cpu));
        assert_eq!(desktop, ms > 1000, "{ms} ms");
        let scanout = cpu.bus.scanout();
        assert_eq!(scanout.device, "vga", "{}", scanout.name);
        let screen: String = (0..80 * 25)
            .map(|i| cpu.bus.read_8(0xB8000 + 2 * i) as char)
            .collect();
        assert!(screen.contains("T.EXE ended"), "{screen}");
    }
}

/// Other modes: 320x200 at 8 bits with a palette, then 800x600 at 32.
fn modes_program() -> (Vec<u8>, u32) {
    let mut d = data();
    desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    for i in 0..256u32 {
        put(&mut d, ENTRIES + 4 * i, &[i as u8, 0x40, 255 - i as u8, 0]);
    }
    put32(&mut d, LOCKED, 108);
    program(&[USER32, GDI32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 640, 480))?;
        c.com(
            a,
            l,
            DD,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_SET_DISPLAY_MODE,
            &[Arg::I(320), Arg::I(200), Arg::I(8)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(DESC), Arg::At(FRONT), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_PALETTE,
            &[
                Arg::I(DDPCAPS_8BIT | DDPCAPS_ALLOW256),
                Arg::At(ENTRIES),
                Arg::At(PALETTE),
                Arg::I(0),
            ],
        )?;
        c.com(a, l, FRONT, S_SET_PALETTE, &[Arg::Val(PALETTE)])?;
        c.com(
            a,
            l,
            FRONT,
            S_LOCK,
            &[Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)],
        )?;
        a.mov(edi, dword_ptr(l.at(LOCKED + 0x24)))?;
        a.mov(byte_ptr(edi + 5), 7)?;
        c.com(a, l, FRONT, S_UNLOCK, &[Arg::I(0)])?;
        wait(a, l, 1)?;
        c.com(
            a,
            l,
            DD,
            DD_SET_DISPLAY_MODE,
            &[Arg::I(800), Arg::I(600), Arg::I(32)],
        )?;
        finish(a, l, 2)
    })
}

#[test]
fn eight_and_32_bit_modes_are_the_cards() {
    let (program, data) = modes_program();
    let mut cpu = machine("modes", program);
    run_until(&mut cpu, data, 1);
    assert_eq!(results(&cpu, data, 9)[1..], [0; 8]);
    // 320x200 shown with its lines doubled, 8 bits through the CLUT.
    assert_eq!(card_mode(&cpu), (320, 200, 0, 320));
    assert_ne!(card_reg(&cpu, VID_PROC_CFG) & VIDPROC_HALF_MODE, 0);
    let clut = cpu.bus.voodoo.as_ref().unwrap().banshee().unwrap().clut;
    assert_eq!(clut[7], 0x07_40F8);
    assert_eq!(clut[200], 0xC8_4037);
    // The card runs it at half the pixel clock, so the monitor shows each
    // pixel twice as wide as well as twice as high: the picture spans
    // the screen as a 640x400 one does, as mode 13h's does.
    assert_eq!(video::frame_size(&cpu.bus), (640, 400));
    for (x, y) in [(10, 0), (11, 0), (10, 1), (11, 1)] {
        assert_eq!(shown(&mut cpu, x, y), [7, 0x40, 0xF8], "({x}, {y})");
    }
    assert_eq!(shown(&mut cpu, 9, 0), [0, 0x40, 0xFF]);
    assert_eq!(shown(&mut cpu, 12, 0), [0, 0x40, 0xFF]);
    let timing = cpu.bus.vga.timing();
    assert_eq!(timing.display, 400);
    assert!((timing.hz() - 70.0).abs() < 1.0, "{}", timing.hz());

    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 2);
    assert_eq!(results(&cpu, data, 10)[9], 0);
    assert_eq!(card_mode(&cpu), (800, 600, 3, 3200));
    let timing = cpu.bus.vga.timing();
    assert_eq!(timing.display, 600);
    assert!((timing.hz() - 60.3).abs() < 1.0, "{}", timing.hz());
}

/// A 16-bit render target and a 16-bit z-buffer in video memory, each
/// locked and written.
fn buffers_program() -> (Vec<u8>, u32) {
    let mut d = data();
    desc(
        &mut d,
        DESC,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT,
        DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | DDSCAPS_VIDEOMEMORY,
        256,
        128,
        0,
    );
    let pf = DESC + 0x48;
    for (i, v) in [32, 0x40, 0, 16, 0xF800, 0x07E0, 0x001F].iter().enumerate() {
        put32(&mut d, pf + 4 * i as u32, *v);
    }
    desc(
        &mut d,
        CAPS,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_ZBUFFERBITDEPTH,
        DDSCAPS_ZBUFFER | DDSCAPS_VIDEOMEMORY,
        256,
        128,
        0,
    );
    put32(&mut d, CAPS + 0x18, 16);
    put32(&mut d, LOCKED, 108);
    put32(&mut d, MODE, 108);
    program(&[USER32, GDI32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        c.com(
            a,
            l,
            DD,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::Val(HWND), Arg::I(DDSCL_NORMAL)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(DESC), Arg::At(TARGET), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(CAPS), Arg::At(ZBUF), Arg::I(0)],
        )?;
        for (surface, desc_at, slot, value) in
            [(TARGET, LOCKED, 0, 0x1234u32), (ZBUF, MODE, 2, 0xFFFF)]
        {
            c.com(
                a,
                l,
                surface,
                S_LOCK,
                &[Arg::I(0), Arg::At(desc_at), Arg::I(1), Arg::I(0)],
            )?;
            see(a, l, desc_at + 0x24, slot)?;
            see(a, l, desc_at + 0x10, slot + 1)?;
            a.mov(edi, dword_ptr(l.at(desc_at + 0x24)))?;
            a.mov(word_ptr(edi + 2), value)?;
            c.com(a, l, surface, S_UNLOCK, &[Arg::I(0)])?;
        }
        finish(a, l, 1)
    })
}

#[test]
fn render_targets_and_z_buffers_are_in_the_cards_memory() {
    let (program, data) = buffers_program();
    let mut cpu = machine("buffers", program);
    run_until(&mut cpu, data, 1);
    assert_eq!(results(&cpu, data, 9)[1..], [0; 8]);
    let bar1 = cpu.bus.voodoo.as_ref().unwrap().banshee().unwrap().pci.bar1;
    let mut offsets = Vec::new();
    for (slot, value) in [(0, 0x1234), (2, 0xFFFF)] {
        let pointer = seen(&cpu, data, slot);
        assert_eq!(seen(&cpu, data, slot + 1), 512, "the pitch");
        let offset = physical(&cpu, pointer) as u32 - bar1;
        // After the desktop, aligned for the 3D engine.
        assert!(offset >= 640 * 480 * 2, "{offset:X}");
        assert_eq!(offset % 16, 0);
        assert_eq!(card_word(&cpu, offset + 2), value);
        offsets.push(offset);
    }
    assert!(offsets[1] >= offsets[0] + 512 * 128);
}

const S_SET_COLOR_KEY: u32 = 29;
const DDCKEY_SRCBLT: u32 = 8;
const DDBLT_KEYDESTOVERRIDE: u32 = 0x4000;
const DDBLT_KEYSRC: u32 = 0x8000;
/// The destination rectangles of the blits, 16 bytes each.
const BLT_RECTS: u32 = 0x800;
/// The source's color key.
const KEY: u32 = 0x880;
/// The source's middle two columns, a rectangle not at its corner.
const SRC_RECT: u32 = 0x890;
/// The source's key color, magenta.
const MAGENTA: u16 = 0xF81F;
/// The 4x2 source's pixels, row by row: the key and colors.
const SOURCE: [[u16; 4]; 2] = [
    [MAGENTA, 0x1234, MAGENTA, 0x5678],
    [0x9ABC, MAGENTA, 0xDEF0, MAGENTA],
];
/// The color the back buffer is filled with first.
const FILL: u16 = 0x0841;
/// The boxes of the back buffer the test looks at, (x, y, w, h).
const LOOKED_AT: [(u32, u32, u32, u32); 5] = [
    (100, 49, 6, 4),
    (200, 10, 4, 2),
    (299, 100, 10, 4),
    (400, 20, 2, 2),
    (500, 20, 4, 4),
];
/// Where the program copies those boxes' pixels, one box after another,
/// row by row.
const READBACK: u32 = 0xA00;

/// Full screen at 640x480x16 with a back buffer, which is filled, then
/// gets a 16-bit system memory surface blitted onto it: through the
/// source's color key at (101, 50), copied as it is at (200, 10),
/// stretched twice as wide and high through the key at (300, 100), its
/// middle two columns through the key at (400, 20) and stretched twice
/// as wide and high at (500, 20), and at (101, 50) again through a
/// destination key of the fill's color. The back buffer is then locked
/// and LOOKED_AT's boxes copied to READBACK. With `card`, the DirectDraw
/// object is the 3dfx device's, of a Voodoo Graphics or Voodoo2.
fn keyed_blit_program(card: bool) -> (Vec<u8>, u32) {
    let mut d = data();
    put32(&mut d, LOCKED, 108);
    desc(
        &mut d,
        DESC,
        DDSD_CAPS | DDSD_BACKBUFFERCOUNT,
        DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX,
        0,
        0,
        1,
    );
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    desc(
        &mut d,
        SYSDESC,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT,
        DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY,
        4,
        2,
        0,
    );
    let pf = SYSDESC + 0x48;
    for (i, v) in [32, 0x40, 0, 16, 0xF800, 0x07E0, 0x001F].iter().enumerate() {
        put32(&mut d, pf + 4 * i as u32, *v);
    }
    put32(&mut d, LOCK2, 108);
    put32(&mut d, FX, 100);
    put32(&mut d, FX + 0x50, FILL as u32);
    // The destination key: the fill's color.
    put32(&mut d, FX + 0x54, FILL as u32);
    put32(&mut d, FX + 0x58, FILL as u32);
    put32(&mut d, KEY, MAGENTA as u32);
    put32(&mut d, KEY + 4, MAGENTA as u32);
    let rects = [
        [101, 50, 105, 52],
        [200, 10, 204, 12],
        [300, 100, 308, 104],
        [400, 20, 402, 22],
        [500, 20, 504, 24],
    ];
    for (i, r) in rects.iter().enumerate() {
        for (j, v) in r.iter().enumerate() {
            put32(&mut d, BLT_RECTS + 16 * i as u32 + 4 * j as u32, *v);
        }
    }
    for (j, v) in [1, 0, 3, 2].iter().enumerate() {
        put32(&mut d, SRC_RECT + 4 * j as u32, *v);
    }
    let ddraw = if card { DDRAW_CARD } else { DDRAW };
    program(&[USER32, GDI32, ddraw], &d, |a, l| {
        let mut c = Calls { next: 0 };
        if card {
            device_callback(a, l)?;
        }
        start(a, l, &mut c, (0, 0, 64, 64))?;
        if card {
            // The 3dfx device's object in DD's place.
            c.api(
                a,
                l,
                DIRECT_DRAW_ENUMERATE,
                &[Arg::Val(CALLBACKS), Arg::I(0)],
            )?;
            c.api(
                a,
                l,
                DIRECT_DRAW_CREATE,
                &[Arg::At(DEVICE_GUID), Arg::At(DD), Arg::I(0)],
            )?;
        }
        c.com(
            a,
            l,
            DD,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_SET_DISPLAY_MODE,
            &[Arg::I(640), Arg::I(480), Arg::I(16)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(DESC), Arg::At(FRONT), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            FRONT,
            S_GET_ATTACHED_SURFACE,
            &[Arg::At(CAPS), Arg::At(BACK)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(SYSDESC), Arg::At(SYS), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            SYS,
            S_LOCK,
            &[Arg::I(0), Arg::At(LOCK2), Arg::I(1), Arg::I(0)],
        )?;
        a.mov(edi, dword_ptr(l.at(LOCK2 + 0x24)))?;
        for row in SOURCE {
            for (i, &pixel) in row.iter().enumerate() {
                a.mov(word_ptr(edi + 2 * i as i32), pixel as u32)?;
            }
            a.add(edi, dword_ptr(l.at(LOCK2 + 0x10)))?;
        }
        c.com(a, l, SYS, S_UNLOCK, &[Arg::I(0)])?;
        c.com(
            a,
            l,
            SYS,
            S_SET_COLOR_KEY,
            &[Arg::I(DDCKEY_SRCBLT), Arg::At(KEY)],
        )?;
        c.com(
            a,
            l,
            BACK,
            S_BLT,
            &[
                Arg::I(0),
                Arg::I(0),
                Arg::I(0),
                Arg::I(DDBLT_COLORFILL | DDBLT_WAIT),
                Arg::At(FX),
            ],
        )?;
        let blits = [
            (DDBLT_KEYSRC, Arg::I(0)),
            (0, Arg::I(0)),
            (DDBLT_KEYSRC, Arg::I(0)),
            (DDBLT_KEYSRC, Arg::At(SRC_RECT)),
            (0, Arg::At(SRC_RECT)),
        ];
        for (i, (flags, src_rect)) in blits.into_iter().enumerate() {
            c.com(
                a,
                l,
                BACK,
                S_BLT,
                &[
                    Arg::At(BLT_RECTS + 16 * i as u32),
                    Arg::Val(SYS),
                    src_rect,
                    Arg::I(flags | DDBLT_WAIT),
                    Arg::I(0),
                ],
            )?;
        }
        c.com(
            a,
            l,
            BACK,
            S_BLT,
            &[
                Arg::At(BLT_RECTS),
                Arg::Val(SYS),
                Arg::I(0),
                Arg::I(DDBLT_KEYDESTOVERRIDE | DDBLT_WAIT),
                Arg::At(FX),
            ],
        )?;
        c.com(
            a,
            l,
            BACK,
            S_LOCK,
            &[Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)],
        )?;
        a.mov(edx, dword_ptr(l.at(LOCKED + 0x24)))?;
        a.mov(ebx, dword_ptr(l.at(LOCKED + 0x10)))?;
        a.cld()?;
        let mut to = READBACK;
        for (x, y, w, h) in LOOKED_AT {
            for row in y..y + h {
                a.imul_3(eax, ebx, row as i32)?;
                a.lea(esi, edx + eax + 2 * x as i32)?;
                a.mov(edi, l.at(to) as u32)?;
                a.mov(ecx, w)?;
                a.rep().movsw()?;
                to += 2 * w;
            }
        }
        c.com(a, l, BACK, S_UNLOCK, &[Arg::I(0)])?;
        finish(a, l, 1)
    })
}

/// The back buffer's pixel at (`x`, `y`) as the keyed blits' program
/// copied it, from one of LOOKED_AT's boxes.
fn looked_at(cpu: &Cpu, data: u32, x: u32, y: u32) -> u16 {
    let mut at = READBACK;
    for (left, top, w, h) in LOOKED_AT {
        if (left..left + w).contains(&x) && (top..top + h).contains(&y) {
            return peek(cpu, data + at + 2 * ((y - top) * w + x - left)) as u16;
        }
        at += 2 * w * h;
    }
    panic!("({x}, {y}) isn't in a box the program copied");
}

/// The keyed blits' program run on `cpu` to its end, its `calls` calls
/// all fine, and the pixels the color keys say kept and only those.
fn keyed_blits_keep_what_the_keys_say(cpu: &mut Cpu, data: u32, calls: u32) {
    run_until(cpu, data, 1);
    let r = results(cpu, data, calls);
    assert!(r[1..].iter().all(|&v| v == 0), "{r:X?}");
    let cpu = &*cpu;
    let pixel = |cpu: &Cpu, x: u32, y: u32| looked_at(cpu, data, x, y);
    let rows = |cpu: &Cpu, x: u32, y: u32, w: u32, h: u32| {
        (y..y + h)
            .map(|y| (x..x + w).map(|x| pixel(cpu, x, y)).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    };
    let [[k, a, _, b], [c, _, e, _]] = SOURCE;
    // Through the source's key, then the key's pixels through the
    // destination's: the source as it is, framed by the fill.
    assert_eq!(
        rows(cpu, 100, 49, 6, 4),
        [
            [FILL; 6].to_vec(),
            vec![FILL, k, a, k, b, FILL],
            vec![FILL, c, k, e, k, FILL],
            [FILL; 6].to_vec(),
        ]
    );
    // Copied as it is, the key's pixels too.
    assert_eq!(rows(cpu, 200, 10, 4, 2), SOURCE.map(|r| r.to_vec()));
    // Each pixel twice across and down; the fill where the key was.
    let stretched: Vec<Vec<u16>> = SOURCE
        .iter()
        .flat_map(|row| {
            let wide: Vec<u16> = row
                .iter()
                .flat_map(|&p| [if p == MAGENTA { FILL } else { p }; 2])
                .collect();
            [wide.clone(), wide]
        })
        .collect();
    assert_eq!(rows(cpu, 300, 100, 8, 4), stretched);
    assert_eq!(pixel(cpu, 299, 100), FILL);
    assert_eq!(pixel(cpu, 308, 103), FILL);
    // The middle columns, from the source's second on: through the key,
    // and stretched with the key's pixels copied.
    assert_eq!(rows(cpu, 400, 20, 2, 2), [[a, FILL], [FILL, e]]);
    assert_eq!(
        rows(cpu, 500, 20, 4, 4),
        [[a, a, k, k], [a, a, k, k], [k, k, e, e], [k, k, e, e]]
    );
}

/// Blits from system memory into the card's memory, a 16-bit back
/// buffer, keep the pixels the color keys say and only those.
#[test]
fn keyed_blits_into_the_cards_memory_keep_what_the_keys_say() {
    let (program, data) = keyed_blit_program(false);
    let mut cpu = machine("keyed_blit", program);
    keyed_blits_keep_what_the_keys_say(&mut cpu, data, 19);
}

/// The same blits into the back buffer of a Voodoo Graphics' 3dfx
/// device, whose pixels go through the card's linear frame buffer, rows
/// starting at odd columns among them.
#[test]
fn keyed_blits_on_a_voodoo_graphics_keep_what_the_keys_say() {
    let (program, data) = keyed_blit_program(true);
    let mut cpu = card_machine("keyed_blit_v1", Some(Board::Standard), program);
    keyed_blits_keep_what_the_keys_say(&mut cpu, data, 21);
}

// The 3dfx device of a Voodoo Graphics or Voodoo2 add-on card.

/// A machine with its usual display adapter, the add-on card `board`
/// (or none), the built-in Windows on and `program` loaded as T.EXE.
fn card_machine(test: &str, board: Option<Board>, program: Vec<u8>) -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_screen").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.bus.configure_voodoo(board);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

const USER32_SAVER: (&str, &[&str]) = (
    "USER32.DLL",
    &[
        "CreateWindowExA",
        "GetMessageA",
        "DispatchMessageA",
        "SystemParametersInfoA",
        "SetTimer",
    ],
);
const SAVER_GET_MESSAGE: usize = 1;
const SAVER_DISPATCH_MESSAGE: usize = 2;
const SAVER_SYSTEM_PARAMETERS_INFO: usize = 3;
const SAVER_SET_TIMER: usize = 4;
/// The MSG GetMessageA fills.
const SAVER_MSG: u32 = 0x340;
/// What SystemParametersInfoA's GET actions write.
const SAVER_TIMEOUT: u32 = 0x360;
const SAVER_ACTIVE: u32 = 0x364;
const SAVER_ACTIVE_AFTER: u32 = 0x368;
const WM_SYSCOMMAND: u32 = 0x112;
const WM_TIMER: u32 = 0x113;
const SC_SCREENSAVE: u32 = 0xF140;
const SPI_GETSCREENSAVETIMEOUT: u32 = 14;
const SPI_GETSCREENSAVEACTIVE: u32 = 16;
const SPI_SETSCREENSAVEACTIVE: u32 = 17;

/// A Win32 program whose entry point returns `code`, its exit code.
fn exit_program(code: u8) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_GUI);
    let text = [0xB8, code, 0x00, 0x00, 0x00, 0xC3]; // mov eax,code; ret
    let rva = b.section(".text", &text, pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ);
    b.entry(rva);
    b.build()
}

/// The lines the machine logs, as they come.
type Log = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

/// `card_machine` for `program`, with WIN.INI's ScreenSaveActive=1 and
/// ScreenSaveTimeOut=1, and SYSTEM.INI's SCRNSAVE.EXE a saver that ends
/// with exit code 9.
fn saver_machine(test: &str, program: Vec<u8>) -> (Box<Cpu>, Log) {
    let mut cpu = card_machine(test, None, program);
    let base = PathBuf::from("target/test_win32_screen").join(test);
    fs::create_dir_all(base.join("WINDOWS")).unwrap();
    let win_ini = "[windows]\r\nScreenSaveActive=1\r\nScreenSaveTimeOut=1\r\n";
    fs::write(base.join("WINDOWS").join("WIN.INI"), win_ini).unwrap();
    let system_ini = "[boot]\r\nSCRNSAVE.EXE=C:\\SAVER.SCR\r\n";
    fs::write(base.join("WINDOWS").join("SYSTEM.INI"), system_ini).unwrap();
    fs::write(base.join("SAVER.SCR"), exit_program(9)).unwrap();
    let lines = Log::default();
    let sink = lines.clone();
    cpu.bus.log_hook = Some(Box::new(move |line: &str| {
        sink.lock().unwrap().push(line.to_string())
    }));
    (cpu, lines)
}

/// With WIN.INI's ScreenSaveActive=1 and ScreenSaveTimeOut=1, a second
/// without input sends the active window WM_SYSCOMMAND SC_SCREENSAVE,
/// and DefWindowProc starts SYSTEM.INI's SCRNSAVE.EXE with /s, as
/// Windows 3.1 and 95 do. The program waits in GetMessageA, with no
/// timer of its own, and dispatches what it gets until that message.
#[test]
fn a_second_without_input_starts_the_screen_saver() {
    let (program, data) = program(&[USER32_SAVER], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        popup_window(&mut c, a, l)?;
        let mut again = a.create_label();
        a.set_label(&mut again)?;
        push(a, l, &[Arg::At(SAVER_MSG), Arg::I(0), Arg::I(0), Arg::I(0)])?;
        a.call(l.import(SAVER_GET_MESSAGE))?;
        push(a, l, &[Arg::At(SAVER_MSG)])?;
        a.call(l.import(SAVER_DISPATCH_MESSAGE))?;
        a.cmp(dword_ptr(l.at(SAVER_MSG + 4)), WM_SYSCOMMAND as i32)?;
        a.jne(again)?;
        a.cmp(dword_ptr(l.at(SAVER_MSG + 8)), SC_SCREENSAVE as i32)?;
        a.jne(again)?;
        finish(a, l, 1)
    });
    let (mut cpu, lines) = saver_machine("screen_saver_timer", program);
    run_until(&mut cpu, data, 1);
    assert!(cpu.bus.clock.now_micros() >= 1_000_000, "the message came before a second");
    let ended = |lines: &[String]| {
        lines
            .iter()
            .any(|l| l.contains("SAVER.SCR ended with exit code 9"))
    };
    for _ in 0..100 {
        if ended(&lines.lock().unwrap()) {
            break;
        }
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
    }
    let log = lines.lock().unwrap().join("\n");
    assert!(ended(&lines.lock().unwrap()), "{log}");
}

/// SystemParametersInfoA reads the saver's settings USER took from
/// WIN.INI, and SPI_SETSCREENSAVEACTIVE turns it off, as games do while
/// they run: the program waits in GetMessageA for longer than the
/// timeout, and gets its own WM_TIMER, never SC_SCREENSAVE.
#[test]
fn system_parameters_info_turns_the_screen_saver_off() {
    let (program, data) = program(&[USER32_SAVER], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        popup_window(&mut c, a, l)?;
        let spi = SAVER_SYSTEM_PARAMETERS_INFO;
        let get = |action: u32, at: u32| [Arg::I(action), Arg::I(0), Arg::At(at), Arg::I(0)];
        c.api(a, l, spi, &get(SPI_GETSCREENSAVETIMEOUT, SAVER_TIMEOUT))?;
        c.api(a, l, spi, &get(SPI_GETSCREENSAVEACTIVE, SAVER_ACTIVE))?;
        let off = [Arg::I(SPI_SETSCREENSAVEACTIVE), Arg::I(0), Arg::I(0), Arg::I(0)];
        c.api(a, l, spi, &off)?;
        c.api(a, l, spi, &get(SPI_GETSCREENSAVEACTIVE, SAVER_ACTIVE_AFTER))?;
        let timer = [Arg::Val(RESULTS), Arg::I(1), Arg::I(2500), Arg::I(0)];
        c.api(a, l, SAVER_SET_TIMER, &timer)?;
        let mut again = a.create_label();
        let mut saver = a.create_label();
        let mut timed = a.create_label();
        a.set_label(&mut again)?;
        push(a, l, &[Arg::At(SAVER_MSG), Arg::I(0), Arg::I(0), Arg::I(0)])?;
        a.call(l.import(SAVER_GET_MESSAGE))?;
        a.cmp(dword_ptr(l.at(SAVER_MSG + 4)), WM_TIMER as i32)?;
        a.je(timed)?;
        a.cmp(dword_ptr(l.at(SAVER_MSG + 4)), WM_SYSCOMMAND as i32)?;
        a.je(saver)?;
        push(a, l, &[Arg::At(SAVER_MSG)])?;
        a.call(l.import(SAVER_DISPATCH_MESSAGE))?;
        a.jmp(again)?;
        a.set_label(&mut saver)?;
        finish(a, l, 2)?;
        a.set_label(&mut timed)?;
        finish(a, l, 1)
    });
    let (mut cpu, lines) = saver_machine("screen_saver_off", program);
    // Step 1 is the program's own timer, step 2 the saver's message.
    for _ in 0..2000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
        let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
        if paged && peek(&cpu, data + DONE) != 0 {
            break;
        }
    }
    let log = lines.lock().unwrap().join("\n");
    let when = cpu.bus.clock.now_micros();
    let results = results(&cpu, data, 6);
    assert_eq!(peek(&cpu, data + DONE), 1, "at {when} us, {results:x?}: {log}");
    assert!(cpu.bus.clock.now_micros() >= 2_500_000, "{log}");
    assert_eq!(results[1..5], [1, 1, 1, 1], "{log}");
    assert_eq!(peek(&cpu, data + SAVER_TIMEOUT), 1, "{log}");
    assert_eq!(peek(&cpu, data + SAVER_ACTIVE), 1, "{log}");
    assert_eq!(peek(&cpu, data + SAVER_ACTIVE_AFTER), 0, "{log}");
    assert!(!log.contains("Screen saver due"), "{log}");
}

const DDRAW_CARD: (&str, &[&str]) = ("DDRAW.DLL", &["DirectDrawCreate", "DirectDrawEnumerateA"]);
const DIRECT_DRAW_ENUMERATE: usize = 6;

// More of the data's layout.
const SYS: u32 = 0x20;
const DD2: u32 = 0x24;
/// The devices' count, then the 3dfx device's GUID, description and
/// driver name as DirectDrawEnumerate gave them.
const DEVICES: u32 = 0x400;
const DEVICE_GUID: u32 = 0x404;
const DEVICE_DESCRIPTION: u32 = 0x420;
const DEVICE_NAME: u32 = 0x440;
/// The callbacks' addresses.
const CALLBACKS: u32 = 0x460;
/// The modes' count, widths and heights.
const MODES: u32 = 0x500;
const ZDESC: u32 = 0x500;
const FX: u32 = 0x600;
const RECT_FILL: u32 = 0x680;
const RECT_SRC: u32 = 0x690;
const SYSDESC: u32 = 0x700;
const LOCK2: u32 = 0x780;

const DD_ENUM_DISPLAY_MODES: u32 = 8;
const DD_GET_MONITOR_FREQUENCY: u32 = 15;
const DD_GET_SCAN_LINE: u32 = 16;
const DDERR_VERTICALBLANKINPROGRESS: u32 = 0x8876_0219;
const S_BLT: u32 = 5;
const S_BLT_FAST: u32 = 7;
const S_IS_LOST: u32 = 24;
const S_GET_SURFACE_DESC: u32 = 22;
const DDSCAPS_SYSTEMMEMORY: u32 = 0x800;
const DDBLT_COLORFILL: u32 = 0x400;
const DDBLT_WAIT: u32 = 0x100_0000;
const DDFLIP_WAIT: u32 = 1;
const DDERR_SURFACELOST: u32 = 0x8876_01C2;

/// A callback's code, whose address goes in CALLBACKS' slot `slot`:
/// `body` makes it.
fn callback(
    a: &mut CodeAssembler,
    l: &Layout,
    slot: u32,
    body: impl FnOnce(&mut CodeAssembler) -> Result<(), IcedError>,
) -> Result<(), IcedError> {
    let mut over = a.create_label();
    a.call(over)?;
    body(a)?;
    a.set_label(&mut over)?;
    a.pop(eax)?;
    a.mov(dword_ptr(l.at(CALLBACKS + 4 * slot)), eax)
}

/// DirectDrawEnumerateA's callback (guid, description, name, context):
/// it counts the devices and keeps the GUID and the first bytes of the
/// strings of one with a GUID.
fn device_callback(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    callback(a, l, 0, |a| {
        a.add(dword_ptr(l.at(DEVICES)), 1)?;
        let mut done = a.create_label();
        a.mov(eax, dword_ptr(esp + 4))?;
        a.test(eax, eax)?;
        a.jz(done)?;
        for (arg, to, dwords) in [
            (4, DEVICE_GUID, 4),
            (8, DEVICE_DESCRIPTION, 8),
            (12, DEVICE_NAME, 4),
        ] {
            a.mov(eax, dword_ptr(esp + arg))?;
            for i in 0..dwords {
                a.mov(ecx, dword_ptr(eax + 4 * i))?;
                a.mov(dword_ptr(l.at(to + 4 * i as u32)), ecx)?;
            }
        }
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        a.ret_1(16)
    })
}

/// The program that lists the devices, makes the 3dfx device's
/// DirectDraw object and asks for its modes and its mode, and then the
/// display's object.
fn devices_program() -> (Vec<u8>, u32) {
    let mut d = data();
    put32(&mut d, MODE, 108);
    put32(&mut d, LOCKED, 108);
    program(&[USER32, GDI32, DDRAW_CARD], &d, |a, l| {
        let mut c = Calls { next: 0 };
        device_callback(a, l)?;
        // EnumDisplayModes' callback (desc, context): widths and heights.
        callback(a, l, 1, |a| {
            a.mov(ecx, dword_ptr(l.at(MODES)))?;
            a.mov(edx, dword_ptr(esp + 4))?;
            a.mov(eax, dword_ptr(edx + 0x0C))?;
            a.mov(dword_ptr(ecx * 4 + l.at(MODES + 4) as i32), eax)?;
            a.mov(eax, dword_ptr(edx + 0x08))?;
            a.mov(dword_ptr(ecx * 4 + l.at(MODES + 0x84) as i32), eax)?;
            a.add(dword_ptr(l.at(MODES)), 1)?;
            a.mov(eax, 1)?;
            a.ret_1(8)
        })?;
        c.api(
            a,
            l,
            DIRECT_DRAW_ENUMERATE,
            &[Arg::Val(CALLBACKS), Arg::I(0)],
        )?;
        c.api(
            a,
            l,
            DIRECT_DRAW_CREATE,
            &[Arg::At(DEVICE_GUID), Arg::At(DD), Arg::I(0)],
        )?;
        let mut display = a.create_label();
        a.test(eax, eax)?;
        a.jnz(display)?;
        c.com(
            a,
            l,
            DD,
            DD_ENUM_DISPLAY_MODES,
            &[Arg::I(0), Arg::I(0), Arg::I(0), Arg::Val(CALLBACKS + 4)],
        )?;
        c.com(a, l, DD, DD_GET_DISPLAY_MODE, &[Arg::At(MODE)])?;
        a.set_label(&mut display)?;
        c.api(
            a,
            l,
            DIRECT_DRAW_CREATE,
            &[Arg::I(0), Arg::At(DD2), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            DD2,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::I(0), Arg::I(DDSCL_NORMAL)],
        )?;
        c.com(a, l, DD2, DD_GET_DISPLAY_MODE, &[Arg::At(LOCKED)])?;
        finish(a, l, 1)
    })
}

/// The string at `offset` of the program's data, up to its NUL or
/// `len` bytes.
fn text(cpu: &Cpu, data: u32, offset: u32, len: u32) -> String {
    let bytes: Vec<u8> = (0..len)
        .map(|i| peek(cpu, data + offset + i) as u8)
        .take_while(|&b| b != 0)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The program's 16 bytes at `offset`.
fn guid(cpu: &Cpu, data: u32, offset: u32) -> Vec<u8> {
    (0..16)
        .map(|i| peek(cpu, data + offset + i) as u8)
        .collect()
}

fn devices(test: &str, board: Board) -> (Box<Cpu>, u32) {
    let (program, data) = devices_program();
    let mut cpu = card_machine(test, Some(board), program);
    run_until(&mut cpu, data, 1);
    assert_eq!(peek(&cpu, data + DEVICES), 2, "the display and the card");
    assert_eq!(results(&cpu, data, 7)[1..], [0; 6]);
    // The card's mode before one is set, and the display's own.
    assert_eq!(peek(&cpu, data + MODE + 0x0C), 640);
    assert_eq!(peek(&cpu, data + MODE + 0x10), 2048);
    assert_eq!(peek(&cpu, data + MODE + 0x48 + 12), 16);
    assert_ne!(peek(&cpu, data + LOCKED + 0x0C), 0);
    assert_eq!(fbi_init0(&cpu) & 1, 0, "the VGA has the monitor");
    (cpu, data)
}

/// The modes EnumDisplayModes listed.
fn modes_listed(cpu: &Cpu, data: u32) -> Vec<(u32, u32)> {
    let n = peek(cpu, data + MODES);
    (0..n)
        .map(|i| {
            (
                peek(cpu, data + MODES + 4 + 4 * i),
                peek(cpu, data + MODES + 0x84 + 4 * i),
            )
        })
        .collect()
}

/// The card's fbiInit0: bit 0 takes the monitor from the VGA.
fn fbi_init0(cpu: &Cpu) -> u32 {
    cpu.bus.voodoo.as_ref().unwrap().reg[0x210 / 4]
}

#[test]
fn a_voodoo_graphics_is_a_second_directdraw_device() {
    let (cpu, data) = devices("devices_v1", Board::Standard);
    assert_eq!(
        guid(&cpu, data, DEVICE_GUID),
        [
            0x01, 0xFD, 0x0C, 0x3A, 0x20, 0x93, 0xCF, 0x11, 0xAC, 0xA1, 0x00, 0xA0, 0x24, 0x13,
            0xC2, 0xE2
        ]
    );
    assert_eq!(
        text(&cpu, data, DEVICE_DESCRIPTION, 32),
        "3dfx DirectX Driver"
    );
    assert_eq!(text(&cpu, data, DEVICE_NAME, 16), "mm3dfx");
    // Two buffers of 800 x 600 fit in its 2 MB.
    assert_eq!(
        modes_listed(&cpu, data),
        [(512, 384), (640, 400), (640, 480), (800, 600)]
    );
}

#[test]
fn a_voodoo2_is_a_second_directdraw_device() {
    let (cpu, data) = devices("devices_v2", Board::Voodoo2);
    assert_eq!(
        guid(&cpu, data, DEVICE_GUID),
        [
            0x00, 0xEA, 0x2B, 0x47, 0xDF, 0x40, 0xD1, 0x11, 0xA9, 0xDF, 0x00, 0x60, 0x97, 0xC2,
            0xED, 0xB2
        ]
    );
    assert_eq!(
        text(&cpu, data, DEVICE_DESCRIPTION, 32),
        "Voodoo2 DirectX 6 Driver"
    );
    assert_eq!(text(&cpu, data, DEVICE_NAME, 16), "3dfxV2");
    assert_eq!(
        modes_listed(&cpu, data),
        [(512, 384), (640, 400), (640, 480), (800, 600), (1024, 768)]
    );
}

#[test]
fn without_an_add_on_card_the_display_is_the_only_device() {
    let (program, data) = devices_program();
    let mut cpu = card_machine("devices_none", None, program);
    run_until(&mut cpu, data, 1);
    assert_eq!(peek(&cpu, data + DEVICES), 1);
    let r = results(&cpu, data, 7);
    // A GUID of zeros, GUID_NULL, is the display.
    assert_eq!(r[1..], [0; 6], "{r:X?}");
}

/// The program that sets a mode on the card, draws through Lock, Blt
/// and BltFast, flips, reads back, and gives the display back.
fn card_program() -> (Vec<u8>, u32) {
    let mut d = data();
    desc(
        &mut d,
        DESC,
        DDSD_CAPS | DDSD_BACKBUFFERCOUNT,
        DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX,
        0,
        0,
        1,
    );
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    desc(
        &mut d,
        ZDESC,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_ZBUFFERBITDEPTH,
        DDSCAPS_ZBUFFER | DDSCAPS_VIDEOMEMORY,
        640,
        480,
        0,
    );
    put32(&mut d, ZDESC + 0x18, 16);
    desc(
        &mut d,
        SYSDESC,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT,
        DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY,
        4,
        2,
        0,
    );
    let pf = SYSDESC + 0x48;
    for (i, v) in [32, 0x40, 0, 16, 0xF800, 0x07E0, 0x001F].iter().enumerate() {
        put32(&mut d, pf + 4 * i as u32, *v);
    }
    put32(&mut d, LOCKED, 108);
    put32(&mut d, MODE, 108);
    put32(&mut d, LOCK2, 108);
    put32(&mut d, FX, 100);
    put32(&mut d, FX + 0x50, 0x001F);
    for (i, v) in [10, 10, 20, 20].iter().enumerate() {
        put32(&mut d, RECT_FILL + 4 * i as u32, *v);
    }
    for (i, v) in [0, 0, 4, 2].iter().enumerate() {
        put32(&mut d, RECT_SRC + 4 * i as u32, *v);
    }
    program(&[USER32, GDI32, DDRAW_CARD], &d, |a, l| {
        let mut c = Calls { next: 0 };
        device_callback(a, l)?;
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_POPUP | WS_VISIBLE),
                Arg::I(0),
                Arg::I(0),
                Arg::I(64),
                Arg::I(64),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        c.api(
            a,
            l,
            DIRECT_DRAW_ENUMERATE,
            &[Arg::Val(CALLBACKS), Arg::I(0)],
        )?;
        c.api(
            a,
            l,
            DIRECT_DRAW_CREATE,
            &[Arg::At(DEVICE_GUID), Arg::At(DD), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_SET_DISPLAY_MODE,
            &[Arg::I(640), Arg::I(480), Arg::I(16)],
        )?;
        for (desc_at, out) in [(DESC, FRONT), (ZDESC, ZBUF), (SYSDESC, SYS)] {
            c.com(
                a,
                l,
                DD,
                DD_CREATE_SURFACE,
                &[Arg::At(desc_at), Arg::At(out), Arg::I(0)],
            )?;
        }
        c.com(
            a,
            l,
            FRONT,
            S_GET_ATTACHED_SURFACE,
            &[Arg::At(CAPS), Arg::At(BACK)],
        )?;
        let lock = |a: &mut CodeAssembler, c: &mut Calls, surface, desc_at| {
            c.com(
                a,
                l,
                surface,
                S_LOCK,
                &[Arg::I(0), Arg::At(desc_at), Arg::I(1), Arg::I(0)],
            )?;
            a.mov(edi, dword_ptr(l.at(desc_at + 0x24)))?;
            a.mov(esi, dword_ptr(l.at(desc_at + 0x10)))
        };
        // The back buffer: red and green at the start of the first row,
        // blue on the second, read back.
        lock(a, &mut c, BACK, LOCKED)?;
        see(a, l, LOCKED + 0x10, 1)?;
        a.mov(dword_ptr(edi), 0x07E0_F800)?;
        a.mov(word_ptr(edi + esi), 0x001F)?;
        a.mov(eax, dword_ptr(edi))?;
        a.mov(dword_ptr(l.at(SEEN + 8)), eax)?;
        c.com(a, l, BACK, S_UNLOCK, &[Arg::I(0)])?;
        // A depth in the Z buffer, read back.
        lock(a, &mut c, ZBUF, MODE)?;
        see(a, l, MODE + 0x10, 4)?;
        a.mov(word_ptr(edi + 4), 0x1234)?;
        a.mov(eax, dword_ptr(edi + 4))?;
        a.mov(dword_ptr(l.at(SEEN + 12)), eax)?;
        c.com(a, l, ZBUF, S_UNLOCK, &[Arg::I(0)])?;
        // Pixels in system memory, copied to the back buffer at
        // (100, 100), and a blue square filled at (10, 10).
        lock(a, &mut c, SYS, LOCK2)?;
        a.mov(dword_ptr(edi), 0xAAAA_5555u32)?;
        c.com(a, l, SYS, S_UNLOCK, &[Arg::I(0)])?;
        c.com(
            a,
            l,
            BACK,
            S_BLT_FAST,
            &[
                Arg::I(100),
                Arg::I(100),
                Arg::Val(SYS),
                Arg::I(0),
                Arg::I(0),
            ],
        )?;
        c.com(
            a,
            l,
            BACK,
            S_BLT,
            &[
                Arg::At(RECT_FILL),
                Arg::I(0),
                Arg::I(0),
                Arg::I(DDBLT_COLORFILL | DDBLT_WAIT),
                Arg::At(FX),
            ],
        )?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(DDFLIP_WAIT)])?;
        // The front buffer now.
        lock(a, &mut c, FRONT, LOCKED)?;
        a.mov(eax, dword_ptr(edi))?;
        a.mov(dword_ptr(l.at(SEEN + 20)), eax)?;
        a.imul_3(eax, esi, 15)?;
        a.mov(eax, dword_ptr(edi + eax + 30))?;
        a.mov(dword_ptr(l.at(SEEN + 24)), eax)?;
        a.imul_3(eax, esi, 100)?;
        a.mov(eax, dword_ptr(edi + eax + 200))?;
        a.mov(dword_ptr(l.at(SEEN + 28)), eax)?;
        a.mov(eax, dword_ptr(edi + esi))?;
        a.mov(dword_ptr(l.at(SEEN + 32)), eax)?;
        c.com(a, l, FRONT, S_UNLOCK, &[Arg::I(0)])?;
        // Its corner copied to system memory.
        c.com(
            a,
            l,
            SYS,
            S_BLT,
            &[
                Arg::I(0),
                Arg::Val(FRONT),
                Arg::At(RECT_SRC),
                Arg::I(DDBLT_WAIT),
                Arg::I(0),
            ],
        )?;
        lock(a, &mut c, SYS, LOCK2)?;
        a.mov(eax, dword_ptr(edi))?;
        a.mov(dword_ptr(l.at(SEEN + 36)), eax)?;
        a.mov(eax, dword_ptr(edi + esi))?;
        a.mov(dword_ptr(l.at(SEEN + 40)), eax)?;
        c.com(a, l, SYS, S_UNLOCK, &[Arg::I(0)])?;
        // The card's own video timing.
        c.com(a, l, DD, DD_GET_MONITOR_FREQUENCY, &[Arg::At(SEEN + 44)])?;
        c.com(a, l, DD, DD_GET_SCAN_LINE, &[Arg::At(SEEN + 48)])?;
        // A texture, which asks for no memory, and its caps.
        a.mov(dword_ptr(l.at(SYSDESC + 0x68)), DDSCAPS_TEXTURE)?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(SYSDESC), Arg::At(DD2), Arg::I(0)],
        )?;
        c.com(a, l, DD2, S_GET_SURFACE_DESC, &[Arg::At(LOCK2)])?;
        see(a, l, LOCK2 + 0x68, 13)?;
        wait(a, l, 1)?;
        c.com(a, l, DD, DD_RESTORE_DISPLAY_MODE, &[])?;
        c.com(a, l, FRONT, S_IS_LOST, &[])?;
        finish(a, l, 2)
    })
}

fn draws_on_the_card(test: &str, board: Board) {
    let (program, data) = card_program();
    let mut cpu = card_machine(test, Some(board), program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 27);
    assert_eq!(r[1..24], [0; 23], "{r:X?}");
    assert!([0, DDERR_VERTICALBLANKINPROGRESS].contains(&r[24]));
    assert_eq!(fbi_init0(&cpu) & 1, 1, "the card has the monitor");
    let s = |slot| seen(&cpu, data, slot);
    assert_eq!(s(1), 2048, "the linear frame buffer's pitch");
    assert_eq!(s(2), 0x07E0_F800, "the back buffer read back");
    assert_eq!(s(3) & 0xFFFF, 0x1234, "the Z buffer read back");
    assert_eq!(s(4), 2048, "the Z buffer's pitch");
    assert_eq!(s(5), 0x07E0_F800, "the back buffer's pixels shown");
    assert_eq!(s(6), 0x001F_001F, "the fill");
    assert_eq!(s(7), 0xAAAA_5555, "the copy from system memory");
    assert_eq!(s(8) & 0xFFFF, 0x001F, "the second row");
    assert_eq!(s(9), 0x07E0_F800, "the copy to system memory");
    assert_eq!(s(10) & 0xFFFF, 0x001F);
    // The card's frame: 60 Hz, 480 lines and the blanking after them.
    assert_eq!(s(11), 60, "the card's refresh rate");
    assert!(s(12) < 480 + 24, "the card's line: {}", s(12));
    // Textures are in the card's memory.
    assert_eq!(r[25..27], [0, 0]);
    let texture = DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY | DDSCAPS_LOCALVIDMEM;
    assert_eq!(s(13), texture, "the texture's caps");
    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 2);
    let r = results(&cpu, data, 29);
    assert_eq!(r[27..], [0, DDERR_SURFACELOST]);
    assert_eq!(fbi_init0(&cpu) & 1, 0, "the VGA has the monitor back");
}

#[test]
fn directdraw_draws_and_flips_on_a_voodoo_graphics() {
    draws_on_the_card("card_v1", Board::Standard);
}

#[test]
fn directdraw_draws_and_flips_on_a_voodoo2() {
    draws_on_the_card("card_v2", Board::Voodoo2);
}

const S_ADD_ATTACHED_SURFACE: u32 = 3;

/// The program that sets a mode on the card, makes a plain primary
/// surface and a back buffer on its own (as Glover does), attaches the
/// back buffer to the primary, fills a square of it with the card,
/// reads the square back and writes a pixel through Lock, and flips.
fn card_attached_back_buffer_program() -> (Vec<u8>, u32) {
    let mut d = data();
    desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    desc(
        &mut d,
        ZDESC,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT,
        DDSCAPS_BACKBUFFER | DDSCAPS_3DDEVICE,
        640,
        480,
        0,
    );
    put32(&mut d, LOCKED, 108);
    put32(&mut d, LOCK2, 108);
    put32(&mut d, FX, 100);
    put32(&mut d, FX + 0x50, 0x001F);
    for (i, v) in [10, 10, 20, 20].iter().enumerate() {
        put32(&mut d, RECT_FILL + 4 * i as u32, *v);
    }
    program(&[USER32, GDI32, DDRAW_CARD], &d, |a, l| {
        let mut c = Calls { next: 0 };
        device_callback(a, l)?;
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_POPUP | WS_VISIBLE),
                Arg::I(0),
                Arg::I(0),
                Arg::I(64),
                Arg::I(64),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        c.api(
            a,
            l,
            DIRECT_DRAW_ENUMERATE,
            &[Arg::Val(CALLBACKS), Arg::I(0)],
        )?;
        c.api(
            a,
            l,
            DIRECT_DRAW_CREATE,
            &[Arg::At(DEVICE_GUID), Arg::At(DD), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_SET_DISPLAY_MODE,
            &[Arg::I(640), Arg::I(480), Arg::I(16)],
        )?;
        for (desc_at, out) in [(DESC, FRONT), (ZDESC, BACK)] {
            c.com(
                a,
                l,
                DD,
                DD_CREATE_SURFACE,
                &[Arg::At(desc_at), Arg::At(out), Arg::I(0)],
            )?;
        }
        c.com(a, l, FRONT, S_ADD_ATTACHED_SURFACE, &[Arg::Val(BACK)])?;
        c.com(
            a,
            l,
            BACK,
            S_BLT,
            &[
                Arg::At(RECT_FILL),
                Arg::I(0),
                Arg::I(0),
                Arg::I(DDBLT_COLORFILL | DDBLT_WAIT),
                Arg::At(FX),
            ],
        )?;
        let lock = |a: &mut CodeAssembler, c: &mut Calls, surface, desc_at| {
            c.com(
                a,
                l,
                surface,
                S_LOCK,
                &[Arg::I(0), Arg::At(desc_at), Arg::I(1), Arg::I(0)],
            )?;
            a.mov(edi, dword_ptr(l.at(desc_at + 0x24)))?;
            a.mov(esi, dword_ptr(l.at(desc_at + 0x10)))
        };
        // The square at (15, 15) through the pitch Lock gave, then red
        // at the start of the second row.
        lock(a, &mut c, BACK, LOCKED)?;
        see(a, l, LOCKED + 0x10, 1)?;
        a.imul_3(eax, esi, 15)?;
        a.mov(eax, dword_ptr(edi + eax + 30))?;
        a.mov(dword_ptr(l.at(SEEN + 8)), eax)?;
        a.mov(word_ptr(edi + esi), 0xF800)?;
        c.com(a, l, BACK, S_UNLOCK, &[Arg::I(0)])?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(DDFLIP_WAIT)])?;
        // The front buffer now, and what GetSurfaceDesc says of the
        // back buffer.
        lock(a, &mut c, FRONT, LOCKED)?;
        a.mov(eax, dword_ptr(edi + esi))?;
        a.mov(dword_ptr(l.at(SEEN + 12)), eax)?;
        a.imul_3(eax, esi, 15)?;
        a.mov(eax, dword_ptr(edi + eax + 30))?;
        a.mov(dword_ptr(l.at(SEEN + 16)), eax)?;
        c.com(a, l, FRONT, S_UNLOCK, &[Arg::I(0)])?;
        c.com(a, l, BACK, S_GET_SURFACE_DESC, &[Arg::At(LOCK2)])?;
        see(a, l, LOCK2 + 0x10, 5)?;
        finish(a, l, 1)
    })
}

/// Glover's loading screen on a Voodoo2: a back buffer made on its own
/// and attached to the primary surface is the card's back buffer, so
/// its rows are the linear frame buffer's, 2048 bytes apart, as the
/// primary's and the Z buffer's are. With the 1280 bytes of a 640-pixel
/// surface in memory, the picture Glover wrote row by row came out
/// squeezed into the top 300 lines.
#[test]
fn a_back_buffer_attached_on_a_voodoo2_has_the_cards_pitch() {
    let (program, data) = card_attached_back_buffer_program();
    let mut cpu = card_machine("card_attached_back", Some(Board::Voodoo2), program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 15);
    assert_eq!(r[1..15], [0; 14], "{r:X?}");
    let s = |slot| seen(&cpu, data, slot);
    assert_eq!(s(1), 2048, "the pitch Lock gives");
    assert_eq!(s(2), 0x001F_001F, "the card's fill read back");
    assert_eq!(s(3) & 0xFFFF, 0xF800, "the second row shown");
    assert_eq!(s(4), 0x001F_001F, "the fill shown");
    assert_eq!(s(5), 2048, "the pitch GetSurfaceDesc gives");
}

/// A machine with the VESA adapter `adapter`, the program loaded.
fn vesa_machine(test: &str, adapter: Adapter, program: Vec<u8>) -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_screen").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    let setup = VideoSetup {
        adapter,
        ..Default::default()
    };
    bios::install(&mut cpu.bus, setup);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

#[test]
fn the_desktop_is_packed_24_bits_on_a_virge() {
    let (program, data) = desktop_program();
    let mut cpu = vesa_machine("desktop_virge", Adapter::S3Virge, program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 8);
    assert_eq!(r[1], 0, "DirectDrawCreate");
    assert_eq!(r[3], 24, "GetDeviceCaps(BITSPIXEL)");
    assert_eq!(r[6], 0x0012_3456, "GetPixel");
    assert_eq!(r[7], 0, "GetDisplayMode");
    // Three bytes a pixel, blue first, 1920 a row.
    let at = 200 * 1920 + 300 * 3;
    assert_eq!(cpu.bus.vbe.vram[at..at + 6], [0, 0, 0xFF, 0x12, 0x34, 0x56]);
    assert_eq!(shown(&mut cpu, 300, 200), [0xFF, 0, 0]);
    let mode = |o: u32| peek(&cpu, data + MODE + o);
    assert_eq!((mode(0x0C), mode(0x08), mode(0x10)), (640, 480, 1920));
    assert_eq!(mode(0x48 + 12), 24);
}

/// With windows_color_depth=16 the desktop on an S3 Trio is High Color,
/// 5-6-5, as a program that asks for 16 bits, such as Moto Racer, needs.
#[test]
fn a_high_color_desktop_on_an_s3_has_16_bits() {
    let (program, data) = desktop_program();
    let mut cpu = vesa_machine("desktop_16", Adapter::S3, program);
    cpu.bus.win32.depth = rust_dos::config::DesktopDepth::HighColor;
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 8);
    assert_eq!(r[1], 0, "DirectDrawCreate");
    assert_eq!(r[3], 16, "GetDeviceCaps(BITSPIXEL)");
    assert_eq!(r[6], 0x0010_3458, "GetPixel, 5-6-5");
    assert_eq!(r[7], 0, "GetDisplayMode");
    let at = 200 * 1280 + 301 * 2;
    assert_eq!(cpu.bus.vbe.vram[at..at + 2], [0x81, 0x51]);
    assert_eq!(shown(&mut cpu, 300, 200), [0xFF, 0, 0]);
    let mode = |o: u32| peek(&cpu, data + MODE + o);
    assert_eq!((mode(0x0C), mode(0x08), mode(0x10)), (640, 480, 1280));
    assert_eq!(mode(0x48 + 12), 16);
    assert_eq!(
        (mode(0x48 + 16), mode(0x48 + 20), mode(0x48 + 24)),
        (0xF800, 0x07E0, 0x001F)
    );
}

// DirectPlay, its service providers and sessions; and its lobby, with
// no lobby.

const DPERR_INVALIDPARAMS: u32 = 0x8007_0057;
const DPERR_ALREADYINITIALIZED: u32 = 0x8877_0005;
const DPERR_BUFFERTOOSMALL: u32 = 0x8877_001E;
const DPERR_INVALIDFLAGS: u32 = 0x8877_0078;
const DPERR_INVALIDOBJECT: u32 = 0x8877_0082;
const DPERR_NOMESSAGES: u32 = 0x8877_00BE;
const DPERR_UNAVAILABLE: u32 = 0x8877_00FA;
const DPERR_UNINITIALIZED: u32 = 0x8877_0140;
const DPERR_NOTLOBBIED: u32 = 0x8877_042E;
const E_NOINTERFACE: u32 = 0x8000_4002;
const CLASS_E_NOAGGREGATION: u32 = 0x8004_0110;
// Methods' places in IDirectPlay2 to 4's vtables, in IDirectPlay's and
// in the lobby's.
const DP_QUERY_INTERFACE: u32 = 0;
const DP_ADD_REF: u32 = 1;
const DP_RELEASE: u32 = 2;
const DP_CLOSE: u32 = 4;
const DP_CREATE_PLAYER: u32 = 6;
const DP_ENUM_SESSIONS: u32 = 13;
const DP_GET_CAPS: u32 = 14;
const DP_OPEN: u32 = 24;
const DP_RECEIVE: u32 = 25;
const DP_SEND: u32 = 26;
const DP_ENUM_CONNECTIONS: u32 = 35;
const DP_INITIALIZE_CONNECTION: u32 = 38;
const DP1_ENUM_SESSIONS: u32 = 14;
const DP1_INITIALIZE: u32 = 19;
const DPL_CREATE_ADDRESS: u32 = 4;
const DPL_ENUM_ADDRESS: u32 = 5;
const DPL_ENUM_ADDRESS_TYPES: u32 = 6;
const DPL_ENUM_LOCAL_APPLICATIONS: u32 = 7;
const DPL_GET_CONNECTION_SETTINGS: u32 = 8;
/// The data's GUIDs.
const DP_CLSID: u32 = 0x500;
const DP_IID3A: u32 = 0x510;
const DP_IID4A: u32 = 0x520;
const DP_GUID_NULL: u32 = 0x530;
const DP_IUNKNOWN: u32 = 0x540;
const DP_IID4: u32 = 0x550;
const DP_IID2A: u32 = 0x560;
const DPL_CLSID: u32 = 0x570;
const DPL_IID3A: u32 = 0x580;
const DP_TCPIP: u32 = 0x590;
const DP_INET: u32 = 0x5A0;
const DP_SERIAL: u32 = 0x5B0;
/// A host's name, a DPSESSIONDESC2 and a DPCAPS.
const DP_HOST: u32 = 0x5C0;
const DP_SESSION: u32 = 0x5D0;
const DP_CAPS: u32 = 0x620;
/// What the callbacks counted, Receive's player IDs and size, an
/// address's size, a vtable kept, the sizes of an address's chunks, and
/// the address.
const DP_CALLED: u32 = 0x650;
const DP_TYPES: u32 = 0x654;
const DP_FROM: u32 = 0x658;
const DP_TO: u32 = 0x65C;
const DP_SIZE: u32 = 0x660;
const DP_ADDRESS_SIZE: u32 = 0x664;
const DP_VTABLE: u32 = 0x668;
const DP_APPS: u32 = 0x66C;
const DP_SIZES: u32 = 0x670;
const DP_ADDRESS: u32 = 0x6A0;
/// Interfaces' pointers, past the ones the data's layout has.
const DP_UNKNOWN1: u32 = 0x740;
const DP_UNKNOWN2: u32 = 0x744;
const DP_PLAY4: u32 = 0x748;
const DP_PLAY2A: u32 = 0x74C;
const DP_NONE: u32 = 0x750;
const DP_LOBBY: u32 = 0x754;
const DP_LOBBY3A: u32 = 0x758;
/// The IPX provider's GUID, two players' ids, and a message's buffer.
const DP_IPX: u32 = 0x760;
const DP_ID1: u32 = 0x770;
const DP_ID2: u32 = 0x774;
const DP_MESSAGE: u32 = 0x780;

/// A GUID's bytes as dplay.h writes it.
fn guid_bytes(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> Vec<u8> {
    [
        &d1.to_le_bytes()[..],
        &d2.to_le_bytes(),
        &d3.to_le_bytes(),
        &d4,
    ]
    .concat()
}

/// The data of the DirectPlay tests: their GUIDs and structures, and
/// the pointers the calls give filled with something else.
fn directplay_data() -> Vec<u8> {
    let mut d = data();
    let guids = [
        (
            DP_CLSID,
            guid_bytes(
                0xD1EB_6D20,
                0x8923,
                0x11D0,
                [0x9D, 0x97, 0, 0xA0, 0xC9, 0x0A, 0x43, 0xCB],
            ),
        ),
        (
            DP_IID3A,
            guid_bytes(
                0x133E_FE41,
                0x32DC,
                0x11D0,
                [0x9C, 0xFB, 0, 0xA0, 0xC9, 0x0A, 0x43, 0xCB],
            ),
        ),
        (
            DP_IID4A,
            guid_bytes(
                0x0AB1_C531,
                0x4745,
                0x11D1,
                [0xA7, 0xA1, 0, 0, 0xF8, 0x03, 0xAB, 0xFC],
            ),
        ),
        (
            DP_IUNKNOWN,
            guid_bytes(0, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]),
        ),
        (
            DP_IID4,
            guid_bytes(
                0x0AB1_C530,
                0x4745,
                0x11D1,
                [0xA7, 0xA1, 0, 0, 0xF8, 0x03, 0xAB, 0xFC],
            ),
        ),
        (
            DP_IID2A,
            guid_bytes(
                0x9D46_0580,
                0xA822,
                0x11CF,
                [0x96, 0x0C, 0, 0x80, 0xC7, 0x53, 0x4E, 0x82],
            ),
        ),
        (
            DPL_CLSID,
            guid_bytes(
                0x2FE8_F810,
                0xB2A5,
                0x11D0,
                [0xA7, 0x87, 0, 0, 0xF8, 0x03, 0xAB, 0xFC],
            ),
        ),
        (
            DPL_IID3A,
            guid_bytes(
                0x2DB7_2491,
                0x652C,
                0x11D1,
                [0xA7, 0xA8, 0, 0, 0xF8, 0x03, 0xAB, 0xFC],
            ),
        ),
        (
            DP_TCPIP,
            guid_bytes(
                0x36E9_5EE0,
                0x8577,
                0x11CF,
                [0x96, 0x0C, 0, 0x80, 0xC7, 0x53, 0x4E, 0x82],
            ),
        ),
        (
            DP_INET,
            guid_bytes(
                0xC4A5_4DA0,
                0xE0AF,
                0x11CF,
                [0x9C, 0x4E, 0, 0xA0, 0xC9, 0x05, 0x42, 0x5E],
            ),
        ),
        (
            DP_SERIAL,
            guid_bytes(
                0x0F1D_6860,
                0x88D9,
                0x11CF,
                [0x9C, 0x4E, 0, 0xA0, 0xC9, 0x05, 0x42, 0x5E],
            ),
        ),
        (
            DP_IPX,
            guid_bytes(
                0x685B_C400,
                0x9D2C,
                0x11CF,
                [0xA9, 0xCD, 0, 0xAA, 0x00, 0x68, 0x86, 0xE3],
            ),
        ),
    ];
    for (at, guid) in guids {
        put(&mut d, at, &guid);
    }
    put(&mut d, DP_HOST, b"10.0.2.2\0");
    put32(&mut d, DP_SESSION, 80);
    put32(&mut d, DP_CAPS, 40);
    for out in [DD, FRONT, BACK, TARGET, DP_NONE] {
        put32(&mut d, out, 0x1234_5678);
    }
    d
}

/// A callback taking `args` arguments that counts its calls in the
/// data's dword `counter` and asks for more, in CALLBACKS' slot `slot`.
fn counting_callback(
    a: &mut CodeAssembler,
    l: &Layout,
    slot: u32,
    args: u32,
    counter: u32,
) -> Result<(), IcedError> {
    callback(a, l, slot, |a| {
        a.inc(dword_ptr(l.at(counter)))?;
        a.mov(eax, 1)?;
        a.ret_1(4 * args)
    })
}

/// EnumAddress's callback (type, size, data, context), in CALLBACKS'
/// slot `slot`: it counts the chunks in DP_CALLED and keeps their sizes
/// in DP_SIZES.
fn chunk_callback(a: &mut CodeAssembler, l: &Layout, slot: u32) -> Result<(), IcedError> {
    callback(a, l, slot, |a| {
        a.mov(eax, dword_ptr(l.at(DP_CALLED)))?;
        a.inc(dword_ptr(l.at(DP_CALLED)))?;
        a.shl(eax, 2)?;
        a.add(eax, l.at(DP_SIZES) as i32)?;
        a.mov(ecx, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(eax), ecx)?;
        a.mov(eax, 1)?;
        a.ret_1(16)
    })
}

/// Keep the vtable of the interface at data offset `object` in
/// DP_VTABLE, to call it after the interface is gone.
fn keep_vtable(a: &mut CodeAssembler, l: &Layout, object: u32) -> Result<(), IcedError> {
    a.mov(eax, dword_ptr(l.at(object)))?;
    a.mov(eax, dword_ptr(eax))?;
    a.mov(dword_ptr(l.at(DP_VTABLE)), eax)
}

/// Call method `method` of the vtable kept in DP_VTABLE, with the
/// interface pointer at data offset `object` and no other arguments.
fn call_kept(
    c: &mut Calls,
    a: &mut CodeAssembler,
    l: &Layout,
    object: u32,
    method: u32,
) -> Result<(), IcedError> {
    a.push(dword_ptr(l.at(object)))?;
    a.mov(eax, dword_ptr(l.at(DP_VTABLE)))?;
    a.call(dword_ptr(eax + 4 * method))?;
    c.keep(a, l)
}

/// The program's dword at its data's offset `offset`.
fn data_word(cpu: &Cpu, data: u32, offset: u32) -> u32 {
    peek(cpu, data + offset)
}

/// CoCreateInstance makes a DirectPlay object with no connection yet.
/// Each IID is an interface of its own with its own count, IUnknown is
/// the same pointer whichever interface it is asked of, and an IID it
/// hasn't gives E_NOINTERFACE. It lists two connections, IPX's and
/// TCP/IP's, can't be given one the program made up, and the methods
/// that need one say it has none yet. A call through an interface of an
/// object that is gone gives DPERR_INVALIDOBJECT.
#[test]
fn cocreateinstance_makes_a_directplay_that_lists_its_connections() {
    let ole32: (&str, &[&str]) = ("OLE32.DLL", &["CoInitialize", "CoCreateInstance"]);
    let (program, data) = program(&[ole32], &directplay_data(), |a, l| {
        counting_callback(a, l, 0, 6, DP_CALLED)?;
        counting_callback(a, l, 1, 4, DP_CALLED)?;
        let mut c = Calls { next: 0 };
        let none = Arg::I(0);
        c.api(a, l, 0, &[none])?;
        let create = [
            Arg::At(DP_CLSID),
            none,
            Arg::I(1),
            Arg::At(DP_IID3A),
            Arg::At(DD),
        ];
        c.api(a, l, 1, &create)?;
        let query = |iid, out| [Arg::At(iid), Arg::At(out)];
        c.com(a, l, DD, DP_QUERY_INTERFACE, &query(DP_IID4A, FRONT))?;
        c.com(
            a,
            l,
            DD,
            DP_QUERY_INTERFACE,
            &query(DP_IUNKNOWN, DP_UNKNOWN1),
        )?;
        c.com(
            a,
            l,
            FRONT,
            DP_QUERY_INTERFACE,
            &query(DP_IUNKNOWN, DP_UNKNOWN2),
        )?;
        c.com(a, l, FRONT, DP_QUERY_INTERFACE, &query(DP_IID4, DP_PLAY4))?;
        c.com(
            a,
            l,
            DP_PLAY4,
            DP_QUERY_INTERFACE,
            &query(DP_IID2A, DP_PLAY2A),
        )?;
        c.com(a, l, FRONT, DP_QUERY_INTERFACE, &query(DP_CLSID, DP_NONE))?;
        let enum_connections = [none, Arg::Val(CALLBACKS), none, none];
        c.com(a, l, FRONT, DP_ENUM_CONNECTIONS, &enum_connections)?;
        c.com(a, l, FRONT, DP_ENUM_CONNECTIONS, &[none, none, none, none])?;
        let session = Arg::At(DP_SESSION);
        let enum_sessions = [session, none, Arg::Val(CALLBACKS + 4), none, none];
        c.com(a, l, DP_PLAY4, DP_ENUM_SESSIONS, &enum_sessions)?;
        c.com(a, l, DP_PLAY2A, DP_OPEN, &[session, Arg::I(1)])?;
        // A connection the program made up: CLSID_DirectPlay's bytes.
        let made_up = [Arg::At(DP_CLSID), none];
        c.com(a, l, FRONT, DP_INITIALIZE_CONNECTION, &made_up)?;
        // No caps, whatever the arguments.
        c.com(a, l, FRONT, DP_GET_CAPS, &[none, none])?;
        let receive = |flags| {
            [
                Arg::At(DP_FROM),
                Arg::At(DP_TO),
                Arg::I(flags),
                none,
                Arg::At(DP_SIZE),
            ]
        };
        c.com(a, l, FRONT, DP_RECEIVE, &receive(0))?;
        c.com(a, l, FRONT, DP_RECEIVE, &receive(0x10))?;
        c.com(a, l, FRONT, DP_CLOSE, &[])?;
        for object in [FRONT, DP_PLAY2A, DP_PLAY4, DP_UNKNOWN2, DP_UNKNOWN1] {
            c.com(a, l, object, DP_RELEASE, &[])?;
        }
        keep_vtable(a, l, DD)?;
        c.com(a, l, DD, DP_RELEASE, &[])?;
        call_kept(&mut c, a, l, DD, DP_CLOSE)?;
        finish(a, l, 1)
    });
    let mut cpu = card_machine("directplay_cocreate", None, program);
    run_until(&mut cpu, data, 1);
    assert_eq!(
        results(&cpu, data, 24),
        [
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            E_NOINTERFACE,
            0,
            DPERR_INVALIDPARAMS,
            DPERR_UNINITIALIZED,
            DPERR_UNINITIALIZED,
            DPERR_UNAVAILABLE,
            DPERR_UNINITIALIZED,
            DPERR_NOMESSAGES,
            DPERR_INVALIDFLAGS,
            0,
            0,
            0,
            0,
            1,
            0,
            0,
            DPERR_INVALIDOBJECT
        ]
    );
    let word = |offset| data_word(&cpu, data, offset);
    let interfaces = [DD, FRONT, DP_PLAY4, DP_PLAY2A, DP_UNKNOWN1];
    for (i, &one) in interfaces.iter().enumerate() {
        assert!(
            word(one) != 0 && word(one) != 0x1234_5678,
            "{:X}",
            word(one)
        );
        for &other in &interfaces[i + 1..] {
            assert_ne!(word(one), word(other), "{one:X} and {other:X}");
        }
    }
    assert_eq!(word(DP_UNKNOWN1), word(DP_UNKNOWN2), "COM identity");
    assert_eq!(word(DP_NONE), 0);
    assert_eq!(word(DP_CALLED), 2, "the connections listed");
}

/// DirectPlayCreate with GUID_NULL makes an IDirectPlay with no service
/// provider, which has IDirectPlay3A too and keeps its interfaces'
/// counts apart. With a provider that isn't there it fails, and an outer
/// object is refused before the arguments are looked at.
/// DirectPlayEnumerateA lists the two providers.
#[test]
fn directplaycreate_makes_a_directplay_with_no_service_provider() {
    let dplayx: (&str, &[&str]) = ("DPLAYX.DLL", &["DirectPlayCreate", "DirectPlayEnumerateA"]);
    let (program, data) = program(&[dplayx], &directplay_data(), |a, l| {
        counting_callback(a, l, 0, 5, DP_CALLED)?;
        let mut c = Calls { next: 0 };
        let none = Arg::I(0);
        let null = Arg::At(DP_GUID_NULL);
        c.api(a, l, 0, &[null, Arg::At(DD), none])?;
        c.api(a, l, 0, &[Arg::At(DP_CLSID), Arg::At(FRONT), none])?;
        c.api(a, l, 0, &[none, Arg::At(BACK), none])?;
        c.api(a, l, 0, &[none, Arg::At(BACK), Arg::I(1)])?;
        let query = [Arg::At(DP_IID3A), Arg::At(TARGET)];
        c.com(a, l, DD, DP_QUERY_INTERFACE, &query)?;
        // A callback that isn't code, which mustn't be called.
        let session = Arg::At(DP_SESSION);
        let enum_sessions = [session, none, Arg::I(BASE), none, none];
        c.com(a, l, TARGET, DP_ENUM_SESSIONS, &enum_sessions)?;
        c.com(a, l, DD, DP1_ENUM_SESSIONS, &enum_sessions)?;
        c.com(a, l, DD, DP1_INITIALIZE, &[null])?;
        c.com(a, l, TARGET, DP_RELEASE, &[])?;
        // The IDirectPlay is still there.
        c.com(a, l, DD, DP_CLOSE, &[])?;
        c.com(a, l, DD, DP_RELEASE, &[])?;
        c.api(a, l, 1, &[Arg::Val(CALLBACKS), none])?;
        finish(a, l, 1)
    });
    let mut cpu = card_machine("directplay_create", None, program);
    run_until(&mut cpu, data, 1);
    assert_eq!(
        results(&cpu, data, 12),
        [
            0,
            DPERR_UNAVAILABLE,
            DPERR_INVALIDPARAMS,
            CLASS_E_NOAGGREGATION,
            0,
            DPERR_UNINITIALIZED,
            DPERR_UNINITIALIZED,
            DPERR_ALREADYINITIALIZED,
            0,
            0,
            0,
            0
        ]
    );
    let this = peek(&cpu, data + DD);
    assert!(this != 0 && this != 0x1234_5678, "{this:X}");
    assert_ne!(peek(&cpu, data + TARGET), this);
    assert_eq!(peek(&cpu, data + FRONT), 0);
    assert_eq!(peek(&cpu, data + BACK), 0x1234_5678, "BACK written");
    assert_eq!(peek(&cpu, data + DP_CALLED), 2, "the providers listed");
}

/// The GUID pointers DirectPlayEnumerateA's callback gets stay valid
/// after the enumeration, one place for each provider: Sorry! keeps the
/// one of the connection the player picks and passes it to
/// DirectPlayCreate later.
#[test]
fn directplayenumerate_guids_outlive_the_enumeration() {
    let dplayx: (&str, &[&str]) = ("DPLAYX.DLL", &["DirectPlayCreate", "DirectPlayEnumerateA"]);
    let (program, data) = program(&[dplayx], &directplay_data(), |a, l| {
        // (GUID, name, major, minor, context): the GUID's pointer goes
        // to DP_SIZES, one dword for each call.
        callback(a, l, 0, |a| {
            a.mov(eax, dword_ptr(l.at(DP_CALLED)))?;
            a.inc(dword_ptr(l.at(DP_CALLED)))?;
            a.shl(eax, 2)?;
            a.add(eax, l.at(DP_SIZES) as i32)?;
            a.mov(ecx, dword_ptr(esp + 4))?;
            a.mov(dword_ptr(eax), ecx)?;
            a.mov(eax, 1)?;
            a.ret_1(20)
        })?;
        let mut c = Calls { next: 0 };
        let none = Arg::I(0);
        c.api(a, l, 1, &[Arg::Val(CALLBACKS), none])?;
        c.api(a, l, 0, &[Arg::Val(DP_SIZES), Arg::At(DD), none])?;
        c.api(a, l, 0, &[Arg::Val(DP_SIZES + 4), Arg::At(FRONT), none])?;
        c.com(a, l, DD, DP_RELEASE, &[])?;
        c.com(a, l, FRONT, DP_RELEASE, &[])?;
        finish(a, l, 1)
    });
    let mut cpu = card_machine("directplay_guids", None, program);
    run_until(&mut cpu, data, 1);
    assert_eq!(results(&cpu, data, 5), [0, 0, 0, 0, 0]);
    assert_eq!(peek(&cpu, data + DP_CALLED), 2, "the providers listed");
    let guid = |at: u32| -> Vec<u32> { (0..4).map(|i| peek(&cpu, at + 4 * i)).collect() };
    let (ipx, tcpip) = (peek(&cpu, data + DP_SIZES), peek(&cpu, data + DP_SIZES + 4));
    assert_ne!(ipx, tcpip, "each provider's GUID has its own place");
    assert_eq!(guid(ipx), guid(data + DP_IPX), "IPX's GUID, after the call");
    assert_eq!(guid(tcpip), guid(data + DP_TCPIP), "TCP/IP's GUID");
}

/// DPLAY.DLL, DirectX 3's, which Bedlam imports by ordinal: 1 is
/// DirectPlayCreate and 2 DirectPlayEnumerate, and they make and list
/// what DPLAYX's do, though the program doesn't import DPLAYX.
#[test]
fn dplay_dlls_ordinals_are_directplays_create_and_enumerate() {
    let dplay: (&str, &[&str]) = ("DPLAY.DLL", &["#1", "#2"]);
    let (program, data) = program(&[dplay], &directplay_data(), |a, l| {
        counting_callback(a, l, 0, 5, DP_CALLED)?;
        let mut c = Calls { next: 0 };
        let none = Arg::I(0);
        c.api(a, l, 0, &[Arg::At(DP_GUID_NULL), Arg::At(DD), none])?;
        c.com(a, l, DD, DP_CLOSE, &[])?;
        c.com(a, l, DD, DP_RELEASE, &[])?;
        c.api(a, l, 1, &[Arg::Val(CALLBACKS), none])?;
        finish(a, l, 1)
    });
    let mut cpu = card_machine("dplay_ordinals", None, program);
    run_until(&mut cpu, data, 1);
    assert_eq!(results(&cpu, data, 4), [0, 0, 0, 0]);
    let this = peek(&cpu, data + DD);
    assert!(this != 0 && this != 0x1234_5678, "{this:X}");
    assert_eq!(peek(&cpu, data + DP_CALLED), 2, "the providers listed");
}

/// One program hosts a session over IPX and joins it with a second
/// DirectPlay object over TCP/IP, which is the same LAN underneath: the
/// packets come back through the built-in IPX driver. EnumSessions finds
/// the session, Open joins it, and the host's player is told of the
/// joiner's player and then gets its message, as one machine's two
/// DirectPlay objects would on Windows 98.
#[test]
fn a_directplay_session_is_found_joined_and_played_in() {
    let dplayx: (&str, &[&str]) = ("DPLAYX.DLL", &["DirectPlayCreate"]);
    let mut d = directplay_data();
    // A session of the application DP_IID2A's bytes name, for 4.
    let application = d[DP_IID2A as usize..DP_IID2A as usize + 16].to_vec();
    put(&mut d, DP_SESSION + 24, &application);
    put32(&mut d, DP_SESSION + 40, 4);
    let (program, data) = program(&[dplayx], &d, |a, l| {
        // EnumSessions' callback (desc, timeout, flags, context): the
        // first session's instance GUID goes to DP_SESSION, and it stops.
        callback(a, l, 0, |a| {
            let mut done = a.create_label();
            a.mov(eax, dword_ptr(esp + 4))?;
            a.test(eax, eax)?;
            a.jz(done)?;
            a.inc(dword_ptr(l.at(DP_CALLED)))?;
            for i in 0..4 {
                a.mov(ecx, dword_ptr(eax + 8 + 4 * i))?;
                a.mov(dword_ptr(l.at(DP_SESSION + 8 + 4 * i as u32)), ecx)?;
            }
            a.set_label(&mut done)?;
            a.xor(eax, eax)?;
            a.ret_1(16)
        })?;
        let mut c = Calls { next: 0 };
        let none = Arg::I(0);
        let session = Arg::At(DP_SESSION);
        c.api(a, l, 0, &[Arg::At(DP_IPX), Arg::At(DD), none])?;
        c.api(a, l, 0, &[Arg::At(DP_TCPIP), Arg::At(FRONT), none])?;
        c.com(
            a,
            l,
            DD,
            DP_QUERY_INTERFACE,
            &[Arg::At(DP_IID4A), Arg::At(BACK)],
        )?;
        c.com(
            a,
            l,
            FRONT,
            DP_QUERY_INTERFACE,
            &[Arg::At(DP_IID4A), Arg::At(TARGET)],
        )?;
        c.com(a, l, BACK, DP_OPEN, &[session, Arg::I(2)])?;
        let player = |id| [Arg::At(id), none, none, none, none, none];
        c.com(a, l, BACK, DP_CREATE_PLAYER, &player(DP_ID1))?;
        let enum_sessions = [session, Arg::I(100), Arg::Val(CALLBACKS), none, none];
        c.com(a, l, TARGET, DP_ENUM_SESSIONS, &enum_sessions)?;
        c.com(a, l, TARGET, DP_OPEN, &[session, Arg::I(1)])?;
        c.com(a, l, TARGET, DP_CREATE_PLAYER, &player(DP_ID2))?;
        let message = [
            Arg::Val(DP_ID2),
            Arg::Val(DP_ID1),
            none,
            Arg::At(DP_HOST),
            Arg::I(4),
        ];
        c.com(a, l, TARGET, DP_SEND, &message)?;
        let receive = [
            Arg::At(DP_FROM),
            Arg::At(DP_TO),
            none,
            Arg::At(DP_MESSAGE),
            Arg::At(DP_SIZE),
        ];
        for slot in [0, 3] {
            a.mov(dword_ptr(l.at(DP_SIZE)), 0x100)?;
            c.com(a, l, BACK, DP_RECEIVE, &receive)?;
            see(a, l, DP_SIZE, slot)?;
            see(a, l, DP_FROM, slot + 1)?;
            see(a, l, DP_MESSAGE, slot + 2)?;
        }
        c.com(a, l, BACK, DP_RECEIVE, &receive)?;
        c.com(a, l, TARGET, DP_CLOSE, &[])?;
        c.com(a, l, BACK, DP_CLOSE, &[])?;
        for object in [TARGET, BACK, FRONT, DD] {
            c.com(a, l, object, DP_RELEASE, &[])?;
        }
        finish(a, l, 1)
    });
    let mut cpu = card_machine("directplay_session", None, program);
    run_until(&mut cpu, data, 1);
    let mut expected = [0; 19];
    expected[12] = DPERR_NOMESSAGES;
    assert_eq!(results(&cpu, data, 19), expected);
    let word = |offset| data_word(&cpu, data, offset);
    assert_eq!(word(DP_CALLED), 1, "the session found");
    let (host, guest) = (word(DP_ID1), word(DP_ID2));
    assert!(![0, 1, host].contains(&guest), "{host:X} {guest:X}");
    // DPSYS_CREATEPLAYERORGROUP, from the system, then the message.
    let seen = |slot| seen(&cpu, data, slot);
    assert_eq!([seen(0), seen(1), seen(2)], [48, 0, 3]);
    let text = u32::from_le_bytes(*b"10.0");
    assert_eq!([seen(3), seen(4), seen(5)], [4, guest, text]);
}

/// A DirectPlay object is in the save state: loaded, the program goes
/// on with its interfaces and their counts.
#[test]
fn a_directplay_object_is_kept_in_a_saved_state() {
    let dplayx: (&str, &[&str]) = ("DPLAYX.DLL", &["DirectPlayCreate"]);
    let (program, data) = program(&[dplayx], &directplay_data(), |a, l| {
        let mut c = Calls { next: 0 };
        let none = Arg::I(0);
        c.api(a, l, 0, &[Arg::At(DP_GUID_NULL), Arg::At(DD), none])?;
        let query = [Arg::At(DP_IID4A), Arg::At(FRONT)];
        c.com(a, l, DD, DP_QUERY_INTERFACE, &query)?;
        wait(a, l, 1)?;
        c.com(a, l, FRONT, DP_ADD_REF, &[])?;
        let enum_sessions = [Arg::At(DP_SESSION), none, Arg::I(BASE), none, none];
        c.com(a, l, FRONT, DP_ENUM_SESSIONS, &enum_sessions)?;
        c.com(a, l, FRONT, DP_RELEASE, &[])?;
        c.com(a, l, FRONT, DP_RELEASE, &[])?;
        c.com(a, l, DD, DP_RELEASE, &[])?;
        finish(a, l, 2)
    });
    let mut cpu = card_machine("directplay_state", None, program);
    run_until(&mut cpu, data, 1);
    assert_eq!(results(&cpu, data, 2), [0, 0]);
    let state = rust_dos::savestate::machine::save(&cpu);
    let after = [2, DPERR_UNINITIALIZED, 1, 0, 0];
    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 2);
    assert_eq!(results(&cpu, data, 7)[2..], after, "before the load");
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert_eq!(results(&cpu, data, 7)[2..], [0; 5]);
    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 2);
    assert_eq!(results(&cpu, data, 7)[2..], after, "after the load");
}

/// The lobby, made both ways: no lobby launched the program, so it has
/// no connection settings, and no application is registered. It builds
/// an address, the size first, enumerates it back chunk by chunk, and
/// lists the address types of the serial and TCP/IP providers.
#[test]
fn the_lobby_builds_addresses_and_is_not_lobbied() {
    let dplayx: (&str, &[&str]) = ("DPLAYX.DLL", &["DirectPlayLobbyCreateA"]);
    let ole32: (&str, &[&str]) = ("OLE32.DLL", &["CoInitialize", "CoCreateInstance"]);
    let (program, data) = program(&[dplayx, ole32], &directplay_data(), |a, l| {
        chunk_callback(a, l, 0)?;
        counting_callback(a, l, 1, 3, DP_TYPES)?;
        counting_callback(a, l, 2, 3, DP_APPS)?;
        let mut c = Calls { next: 0 };
        let none = Arg::I(0);
        c.api(a, l, 0, &[none, Arg::At(DP_LOBBY), none, none, none])?;
        c.api(a, l, 0, &[none, Arg::At(DP_NONE), Arg::I(1), none, none])?;
        c.api(a, l, 1, &[none])?;
        let create = [
            Arg::At(DPL_CLSID),
            none,
            Arg::I(1),
            Arg::At(DPL_IID3A),
            Arg::At(DP_LOBBY3A),
        ];
        c.api(a, l, 2, &create)?;
        let settings = [none, none, Arg::At(DP_SIZE)];
        c.com(a, l, DP_LOBBY, DPL_GET_CONNECTION_SETTINGS, &settings)?;
        c.com(a, l, DP_LOBBY3A, DPL_GET_CONNECTION_SETTINGS, &settings)?;
        let address = |buffer| {
            [
                Arg::At(DP_TCPIP),
                Arg::At(DP_INET),
                Arg::At(DP_HOST),
                Arg::I(9),
                buffer,
                Arg::At(DP_ADDRESS_SIZE),
            ]
        };
        c.com(a, l, DP_LOBBY3A, DPL_CREATE_ADDRESS, &address(none))?;
        let buffer = Arg::At(DP_ADDRESS);
        c.com(a, l, DP_LOBBY3A, DPL_CREATE_ADDRESS, &address(buffer))?;
        let chunks = [Arg::Val(CALLBACKS), buffer, Arg::Val(DP_ADDRESS_SIZE), none];
        c.com(a, l, DP_LOBBY3A, DPL_ENUM_ADDRESS, &chunks)?;
        let types = |provider| [Arg::Val(CALLBACKS + 4), Arg::At(provider), none, none];
        c.com(a, l, DP_LOBBY3A, DPL_ENUM_ADDRESS_TYPES, &types(DP_SERIAL))?;
        c.com(a, l, DP_LOBBY3A, DPL_ENUM_ADDRESS_TYPES, &types(DP_TCPIP))?;
        let apps = [Arg::Val(CALLBACKS + 8), none, none];
        c.com(a, l, DP_LOBBY, DPL_ENUM_LOCAL_APPLICATIONS, &apps)?;
        c.com(a, l, DP_LOBBY3A, DP_RELEASE, &[])?;
        c.com(a, l, DP_LOBBY, DP_RELEASE, &[])?;
        finish(a, l, 1)
    });
    let mut cpu = card_machine("directplay_lobby", None, program);
    run_until(&mut cpu, data, 1);
    assert_eq!(
        results(&cpu, data, 14),
        [
            0,
            CLASS_E_NOAGGREGATION,
            0,
            0,
            DPERR_NOTLOBBIED,
            DPERR_NOTLOBBIED,
            DPERR_BUFFERTOOSMALL,
            0,
            0,
            0,
            0,
            0,
            0,
            0
        ]
    );
    let word = |offset| data_word(&cpu, data, offset);
    assert_eq!(word(DP_NONE), 0);
    // DPAID_TotalSize, 4 bytes: 89; DPAID_ServiceProvider, 16 bytes:
    // TCP/IP's GUID; DPAID_INet, 9 bytes: the host.
    let size = 24 + 36 + 29;
    assert_eq!(word(DP_ADDRESS_SIZE), size);
    let address = [
        (0, 0x1318_F560),
        (16, 4),
        (20, size),
        (24, 0x07D9_16C0),
        (40, 16),
        (44, 0x36E9_5EE0),
        (60, 0xC4A5_4DA0),
        (76, 9),
        (80, u32::from_le_bytes(*b"10.0")),
    ];
    for (offset, value) in address {
        assert_eq!(word(DP_ADDRESS + offset), value, "the address at {offset}");
    }
    assert_eq!(word(DP_CALLED), 3, "chunks");
    let sizes: Vec<u32> = (0..3).map(|i| word(DP_SIZES + 4 * i)).collect();
    assert_eq!(sizes, [4, 16, 9]);
    // DPAID_ComPort; DPAID_INet, INetW and INetPort.
    assert_eq!(word(DP_TYPES), 4, "address types");
    assert_eq!(word(DP_APPS), 0, "applications");
}

/// Where `caps_program` has GetCaps put the emulation's caps.
const HEL_CAPS: u32 = ENTRIES;
/// DDBD_16 and DDBD_32, depths in dwZBufferBitDepths.
const DDBD_16: u32 = 0x400;
const DDBD_32: u32 = 0x100;

/// A program that makes DirectDraw with GUID_NULL, as programs that keep
/// the display's NULL GUID in a structure pass it, and asks for its
/// caps: the driver's at CAPS, the emulation's at HEL_CAPS, both
/// DDCAPS of DirectX 6's size.
fn caps_program() -> (Vec<u8>, u32) {
    const DD_GET_CAPS: u32 = 11;
    let mut d = data();
    put32(&mut d, CAPS, 380);
    put32(&mut d, HEL_CAPS, 380);
    program(&[DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.api(a, l, 0, &[Arg::At(DESC), Arg::At(DD), Arg::I(0)])?;
        let caps = [Arg::At(CAPS), Arg::At(HEL_CAPS)];
        c.com(a, l, DD, DD_GET_CAPS, &caps)?;
        finish(a, l, 1)
    })
}

/// The 3D the caps `caps_program` got say: DDCAPS_3D in the driver's
/// and the emulation's dwCaps, the driver's surface caps of a 3D
/// device (textures, mipmaps, 3D devices, Z buffers), and the driver's
/// dwZBufferBitDepths.
fn caps_3d(cpu: &Cpu, data: u32) -> (bool, bool, bool, u32) {
    const DDSCAPS_MIPMAP: u32 = 0x40_0000;
    assert_eq!(results(cpu, data, 2), [0, 0]);
    let three_d = |at| peek(cpu, data + at + 4) & 1 != 0;
    let surface = DDSCAPS_TEXTURE | DDSCAPS_MIPMAP | DDSCAPS_3DDEVICE | DDSCAPS_ZBUFFER;
    let surface_caps = peek(cpu, data + CAPS + 0x84);
    assert_eq!(
        surface_caps & surface,
        peek(cpu, data + CAPS + 0x16C) & surface,
        "ddsOldCaps and ddsCaps"
    );
    let all = surface_caps & surface == surface;
    assert!(all || surface_caps & surface == 0, "{surface_caps:X}");
    (
        three_d(CAPS),
        three_d(HEL_CAPS),
        all,
        peek(cpu, data + CAPS + 0x38),
    )
}

/// On a Voodoo3, DirectDraw made with GUID_NULL, and its caps: the
/// driver's say 3D with 16-bit Z buffers, as 3dfx's driver does.
#[test]
fn the_voodoo3_display_has_3d_and_takes_guid_null() {
    let (program, data) = caps_program();
    let mut cpu = machine("voodoo3_caps", program);
    run_until(&mut cpu, data, 1);
    assert_eq!(caps_3d(&cpu, data), (true, false, true, DDBD_16));
}

/// A ToadForce's driver has a Direct3D HAL, so its caps say 3D, with
/// 16- and 32-bit Z buffers, as its device description does.
/// Nocturne's renderers look for 3D hardware by DDCAPS_3D alone and
/// say there is none without it.
#[test]
fn a_toadforce_display_has_3d_in_its_caps() {
    let (program, data) = caps_program();
    let mut cpu = vesa_machine("toadforce_caps", Adapter::ToadForce, program);
    run_until(&mut cpu, data, 1);
    assert_eq!(caps_3d(&cpu, data), (true, false, true, DDBD_16 | DDBD_32));
}

/// A display with no Direct3D HAL, an S3 Trio64, has no 3D in its
/// caps.
#[test]
fn a_display_without_3d_has_none_in_its_caps() {
    let (program, data) = caps_program();
    let mut cpu = vesa_machine("trio64_caps", Adapter::S3, program);
    run_until(&mut cpu, data, 1);
    assert_eq!(caps_3d(&cpu, data), (false, false, false, 0));
}

// IDirectDraw4: its ID, and the DirectDraw object's memory and
// identity.

const QUERY_INTERFACE: u32 = 0;
const DD4_GET_AVAILABLE_VID_MEM: u32 = 23;
const DD4_GET_DEVICE_IDENTIFIER: u32 = 27;
const DDERR_OUTOFVIDEOMEMORY: u32 = 0x8876_017C;
/// A DDDEVICEIDENTIFIER, 1072 bytes.
const IDENTIFIER: u32 = 0x900;
/// A 256x256 texture's DDSURFACEDESC, a DDSCAPS2 of textures, the
/// IDirectDraw4, the textures' interface and count, IDirectDraw4's ID
/// and a surface's description.
const TEX_DESC: u32 = 0xD40;
const TEX_CAPS: u32 = 0xDB0;
const DD4: u32 = 0xDC0;
const FILLED: u32 = 0xDC4;
const COUNT: u32 = 0xDC8;
const IID_DD4: u32 = 0xDD0;
const GOT_DESC: u32 = 0xE00;

/// The data with IDirectDraw4's ID.
fn data4() -> Vec<u8> {
    let mut d = data();
    put(
        &mut d,
        IID_DD4,
        &[
            0x9A, 0x50, 0x59, 0x9C, 0xBD, 0x39, 0xD1, 0x11, 0x8C, 0x4A, 0x00, 0xC0, 0x4F, 0xD9,
            0x30, 0xC5,
        ],
    );
    d
}

#[test]
fn display_mode_accepts_both_description_sizes() {
    let mut d = data4();
    put32(&mut d, MODE, 108);
    put(&mut d, MODE + 108, &[0xcc; 16]);
    put32(&mut d, DESC, 124);
    put(&mut d, DESC + 108, &[0xcc; 20]);
    put(&mut d, CAPS, &[0xcc; 124]);
    put32(&mut d, CAPS, 109);
    let (program, data) = program(&[DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.api(a, l, 0, &[Arg::I(0), Arg::At(DD), Arg::I(0)])?;
        c.com(a, l, DD, QUERY_INTERFACE, &[Arg::At(IID_DD4), Arg::At(DD4)])?;
        c.com(a, l, DD4, DD_GET_DISPLAY_MODE, &[Arg::At(MODE)])?;
        c.com(a, l, DD, DD_GET_DISPLAY_MODE, &[Arg::At(DESC)])?;
        c.com(a, l, DD4, DD_GET_DISPLAY_MODE, &[Arg::At(CAPS)])?;
        finish(a, l, 1)
    });
    let mut cpu = machine("display_mode_description_sizes", program);
    run_until(&mut cpu, data, 1);
    assert_eq!(results(&cpu, data, 5), [0, 0, 0, 0, 0x8007_0057]);
    assert_eq!(peek(&cpu, data + MODE), 124, "IDirectDraw4 reports DDSURFACEDESC2");
    assert_eq!(peek(&cpu, data + MODE + 0x0c), 640, "the current mode's width");
    assert_eq!(peek(&cpu, data + DESC), 108, "IDirectDraw reports DDSURFACEDESC");
    assert_eq!(peek(&cpu, data + DESC + 0x0c), 640, "the current mode's width");
    for offset in (108..124).step_by(4) {
        assert_eq!(peek(&cpu, data + MODE + offset), 0xcccc_cccc);
        assert_eq!(peek(&cpu, data + DESC + offset), 0);
    }
    assert_eq!(peek(&cpu, data + DESC + 124), 0xcccc_cccc);
    assert_eq!(peek(&cpu, data + CAPS), 109);
    for offset in (4..124).step_by(4) {
        assert_eq!(peek(&cpu, data + CAPS + offset), 0xcccc_cccc);
    }
}

/// A Voodoo3 display's DirectDraw says what card it is, as Unreal's
/// Direct3D renderer reads it to pick its settings.
#[test]
fn the_voodoo3_display_identifies_itself() {
    let (program, data) = program(&[DDRAW], &data4(), |a, l| {
        let mut c = Calls { next: 0 };
        c.api(a, l, 0, &[Arg::I(0), Arg::At(DD), Arg::I(0)])?;
        c.com(a, l, DD, QUERY_INTERFACE, &[Arg::At(IID_DD4), Arg::At(DD4)])?;
        c.com(
            a,
            l,
            DD4,
            DD4_GET_DEVICE_IDENTIFIER,
            &[Arg::At(IDENTIFIER), Arg::I(0)],
        )?;
        finish(a, l, 1)
    });
    let mut cpu = machine("voodoo3_identifier", program);
    run_until(&mut cpu, data, 1);
    assert_eq!(results(&cpu, data, 3), [0, 0, 0]);
    assert_eq!(text(&cpu, data, IDENTIFIER + 512, 32), "3dfx Voodoo3");
    assert_eq!(peek(&cpu, data + IDENTIFIER + 1032), 0x121A, "the vendor");
    assert_eq!(peek(&cpu, data + IDENTIFIER + 1036), 5, "the device");
}

/// The program that makes 256x256 textures on the 3dfx device in video
/// memory until there is no more room, asking how much there is before
/// and after, and then one that asks for no memory in particular.
fn textures_program() -> (Vec<u8>, u32) {
    let mut d = data4();
    desc(
        &mut d,
        TEX_DESC,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT,
        DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY,
        256,
        256,
        0,
    );
    let pf = TEX_DESC + 0x48;
    for (i, v) in [32, 0x40, 0, 16, 0xF800, 0x07E0, 0x001F].iter().enumerate() {
        put32(&mut d, pf + 4 * i as u32, *v);
    }
    put32(&mut d, TEX_CAPS, DDSCAPS_TEXTURE);
    put32(&mut d, GOT_DESC, 108);
    program(&[USER32, GDI32, DDRAW_CARD], &d, |a, l| {
        let mut c = Calls { next: 0 };
        device_callback(a, l)?;
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_POPUP | WS_VISIBLE),
                Arg::I(0),
                Arg::I(0),
                Arg::I(64),
                Arg::I(64),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        c.api(
            a,
            l,
            DIRECT_DRAW_ENUMERATE,
            &[Arg::Val(CALLBACKS), Arg::I(0)],
        )?;
        c.api(
            a,
            l,
            DIRECT_DRAW_CREATE,
            &[Arg::At(DEVICE_GUID), Arg::At(DD), Arg::I(0)],
        )?;
        c.com(a, l, DD, QUERY_INTERFACE, &[Arg::At(IID_DD4), Arg::At(DD4)])?;
        c.com(
            a,
            l,
            DD,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_SET_DISPLAY_MODE,
            &[Arg::I(640), Arg::I(480), Arg::I(16)],
        )?;
        let vid_mem = |a: &mut CodeAssembler, c: &mut Calls, slot: u32| {
            c.com(
                a,
                l,
                DD4,
                DD4_GET_AVAILABLE_VID_MEM,
                &[
                    Arg::At(TEX_CAPS),
                    Arg::At(SEEN + 4 * slot),
                    Arg::At(SEEN + 4 * slot + 4),
                ],
            )
        };
        vid_mem(a, &mut c, 0)?;
        // Textures until one can't be made: its error in SEEN's slot 2.
        let mut again = a.create_label();
        let mut full = a.create_label();
        a.set_label(&mut again)?;
        push(a, l, &[Arg::At(TEX_DESC), Arg::At(FILLED), Arg::I(0)])?;
        a.mov(eax, dword_ptr(l.at(DD)))?;
        a.push(eax)?;
        a.mov(eax, dword_ptr(eax))?;
        a.call(dword_ptr(eax + 4 * DD_CREATE_SURFACE))?;
        a.test(eax, eax)?;
        a.jnz(full)?;
        a.add(dword_ptr(l.at(COUNT)), 1)?;
        a.cmp(dword_ptr(l.at(COUNT)), 100)?;
        a.jb(again)?;
        a.set_label(&mut full)?;
        a.mov(dword_ptr(l.at(SEEN + 8)), eax)?;
        vid_mem(a, &mut c, 3)?;
        // One more, which may be in system memory.
        a.mov(dword_ptr(l.at(TEX_DESC + 0x68)), DDSCAPS_TEXTURE)?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(TEX_DESC), Arg::At(FILLED), Arg::I(0)],
        )?;
        c.com(a, l, FILLED, S_GET_SURFACE_DESC, &[Arg::At(GOT_DESC)])?;
        see(a, l, GOT_DESC + 0x68, 5)?;
        finish(a, l, 1)
    })
}

/// The 3dfx device's textures take the card's texture memory, its two
/// units' 4 MB on a Voodoo2: when it is full, one that asks for video
/// memory fails, and one that doesn't is in system memory.
#[test]
fn textures_fill_a_voodoo2s_texture_memory() {
    let (program, data) = textures_program();
    let mut cpu = card_machine("card_textures", Some(Board::Voodoo2), program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 9);
    assert_eq!(r[1..], [0; 8], "{r:X?}");
    let s = |slot| seen(&cpu, data, slot);
    assert_eq!((s(0), s(1)), (4 << 20, 4 << 20), "total and free before");
    assert_eq!(peek(&cpu, data + COUNT), 32, "128 KB textures in 4 MB");
    assert_eq!(s(2), DDERR_OUTOFVIDEOMEMORY);
    assert_eq!((s(3), s(4)), (4 << 20, 0), "total and free after");
    assert_eq!(s(5) & DDSCAPS_SYSTEMMEMORY, DDSCAPS_SYSTEMMEMORY);
}

const USER32_PAL: (&str, &[&str]) = ("USER32.DLL", &["CreateWindowExA", "GetDC"]);
const GDI32_PAL: (&str, &[&str]) = (
    "GDI32.DLL",
    &[
        "GetDeviceCaps",
        "SetPixel",
        "CreatePalette",
        "SelectPalette",
        "RealizePalette",
        "AnimatePalette",
        "GetSystemPaletteEntries",
        "GetNearestColor",
        "GetNearestPaletteIndex",
        "SetDIBitsToDevice",
    ],
);
const P_SET_PIXEL: usize = 3;
const CREATE_PALETTE: usize = 4;
const SELECT_PALETTE: usize = 5;
const REALIZE_PALETTE: usize = 6;
const ANIMATE_PALETTE: usize = 7;
const GET_SYSTEM_PALETTE_ENTRIES: usize = 8;
const GET_NEAREST_COLOR: usize = 9;
const GET_NEAREST_PALETTE_INDEX: usize = 10;
const SET_DI_BITS_TO_DEVICE: usize = 11;

// The palette program's data.
const LOGPALETTE: u32 = 0x400;
const ANIMATED: u32 = 0x480;
const SYSTEM: u32 = 0x500;
const BMI: u32 = 0x600;
const BITS: u32 = 0x700;

const PC_RESERVED: u32 = 0x01;
const PC_NOCOLLAPSE: u32 = 0x04;

/// On a desktop of 256 colours: GetDeviceCaps, a palette of four entries
/// realized, pixels set through it, one of its entries animated, the
/// system palette read back, the nearest colors, and a DIB_PAL_COLORS
/// bitmap drawn.
fn palette_program() -> (Vec<u8>, u32) {
    let mut d = data();
    put32(&mut d, LOGPALETTE, 0x300 | 4 << 16);
    put32(&mut d, LOGPALETTE + 4, 0x1E140A);
    put32(&mut d, LOGPALETTE + 8, 0x3C3228 | PC_RESERVED << 24);
    put32(&mut d, LOGPALETTE + 12, 0x800000);
    put32(&mut d, LOGPALETTE + 16, 0x1E140A | PC_NOCOLLAPSE << 24);
    put32(&mut d, ANIMATED, 0xC08040 | PC_RESERVED << 24);
    // A BITMAPINFOHEADER of 2x1 at 8 bits, and its four indices into the
    // DC's palette.
    put32(&mut d, BMI, 40);
    put32(&mut d, BMI + 4, 2);
    put32(&mut d, BMI + 8, 1);
    put32(&mut d, BMI + 12, 1 | 8 << 16);
    put32(&mut d, BMI + 32, 4);
    put(&mut d, BMI + 40, &[0, 0, 1, 0, 2, 0, 3, 0]);
    put(&mut d, BITS, &[3, 2, 0, 0]);
    program(&[USER32_PAL, GDI32_PAL], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let (x, y, w, h) = (0, 0, 64, 64);
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_POPUP | WS_VISIBLE),
                Arg::I(x),
                Arg::I(y),
                Arg::I(w),
                Arg::I(h),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        c.api(a, l, GET_DC, &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(HDC)), eax)?;
        // BITSPIXEL, RASTERCAPS, SIZEPALETTE, NUMRESERVED, NUMCOLORS and
        // COLORRES.
        for index in [12, 38, 104, 106, 24, 108] {
            c.api(a, l, GET_DEVICE_CAPS, &[Arg::Val(HDC), Arg::I(index)])?;
        }
        c.api(a, l, CREATE_PALETTE, &[Arg::At(LOGPALETTE)])?;
        a.mov(dword_ptr(l.at(PALETTE)), eax)?;
        c.api(
            a,
            l,
            SELECT_PALETTE,
            &[Arg::Val(HDC), Arg::Val(PALETTE), Arg::I(0)],
        )?;
        c.api(a, l, REALIZE_PALETTE, &[Arg::Val(HDC)])?;
        c.api(a, l, REALIZE_PALETTE, &[Arg::Val(HDC)])?;
        // PALETTEINDEX(1), a plain RGB and PALETTERGB.
        for (x, color) in [(0, 0x0100_0001), (1, 0x1E140A), (2, 0x0200_0000 | 0x3C3228)] {
            c.api(
                a,
                l,
                P_SET_PIXEL,
                &[Arg::Val(HDC), Arg::I(x), Arg::I(0), Arg::I(color)],
            )?;
        }
        c.api(
            a,
            l,
            ANIMATE_PALETTE,
            &[Arg::Val(PALETTE), Arg::I(1), Arg::I(1), Arg::At(ANIMATED)],
        )?;
        c.api(
            a,
            l,
            GET_SYSTEM_PALETTE_ENTRIES,
            &[Arg::Val(HDC), Arg::I(10), Arg::I(3), Arg::At(SYSTEM)],
        )?;
        c.api(a, l, GET_NEAREST_COLOR, &[Arg::Val(HDC), Arg::I(0x1E140B)])?;
        c.api(
            a,
            l,
            GET_NEAREST_COLOR,
            &[Arg::Val(HDC), Arg::I(0x0100_0002)],
        )?;
        c.api(
            a,
            l,
            GET_NEAREST_PALETTE_INDEX,
            &[Arg::Val(PALETTE), Arg::I(0x3C3228)],
        )?;
        c.api(
            a,
            l,
            SET_DI_BITS_TO_DEVICE,
            &[
                Arg::Val(HDC),
                Arg::I(10),
                Arg::I(10),
                Arg::I(2),
                Arg::I(1),
                Arg::I(0),
                Arg::I(0),
                Arg::I(0),
                Arg::I(1),
                Arg::At(BITS),
                Arg::At(BMI),
                Arg::I(1),
            ],
        )?;
        finish(a, l, 1)
    })
}

/// With windows_color_depth=8 the desktop is 640x480 at 8 bits a pixel, its
/// DAC the system palette: a logical palette's entries take free system
/// entries (or match a static color), pixels are their indices, and
/// AnimatePalette changes the DAC.
#[test]
fn a_256_colour_desktop_has_a_system_palette() {
    let (program, data) = palette_program();
    let mut cpu = card_machine("palette", None, program);
    cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 21);
    assert_eq!((r[2], r[3] & 0x100), (8, 0x100), "BITSPIXEL, RC_PALETTE");
    assert_eq!(r[4..8], [256, 20, 20, 18], "{r:X?}");
    assert_ne!(r[8], 0, "CreatePalette");
    assert_eq!(r[10], 4, "the first RealizePalette maps the four entries");
    assert_eq!(r[11], 0, "the second has nothing to do");
    assert_eq!(r[15], 1, "AnimatePalette");
    assert_eq!(r[16], 3, "GetSystemPaletteEntries");
    let system: Vec<u32> = (0..3)
        .map(|i| peek(&cpu, data + SYSTEM + 4 * i) & 0xFF_FFFF)
        .collect();
    assert_eq!(system, [0x1E140A, 0xC08040, 0x1E140A]);
    assert_eq!(r[17], 0, "a plain color's nearest is a static one, black");
    assert_eq!(r[18], 0x80_0000, "PALETTEINDEX(2) is static dark blue");
    // Entry 1 is animated to (0x40, 0x80, 0xC0) by now.
    assert_eq!(r[19], 0, "GetNearestPaletteIndex");
    assert_eq!(r[20], 1, "SetDIBitsToDevice's lines");
    let vbe = &cpu.bus.vbe;
    let pixel = |x: usize, y: usize| vbe.vram[y * 640 + x];
    assert_eq!((pixel(0, 0), pixel(1, 0), pixel(2, 0)), (11, 0, 11));
    assert_eq!((pixel(10, 10), pixel(11, 10)), (12, 4));
    let shift = if cpu.bus.vga.dac_8bit { 0 } else { 2 };
    let dac = &cpu.bus.vga.palette;
    assert_eq!(dac[11 * 3..12 * 3], [0x40 >> shift, 0x80 >> shift, 0xC0 >> shift]);
    assert_eq!(dac[10 * 3..11 * 3], [10 >> shift, 20 >> shift, 30 >> shift]);
}

// The background palette program's data: two palettes of 236 entries.
const PALETTE_A: u32 = 0x400;
const PALETTE_B: u32 = 0x800;
const SYSTEM_10: u32 = 0xC00;
const SCREEN_DC: u32 = 0x18;
const HPAL_B: u32 = 0x1C;
const ONE_PIXEL_BMI: u32 = 0xD00;
const ONE_PIXEL: u32 = 0xE00;

/// A palette of 236 colors that the static ones don't have, for one
/// whose colors are `color(i)`.
fn put_palette(d: &mut [u8], at: u32, color: impl Fn(u32) -> u32) {
    put32(d, at, 0x300 | 236 << 16);
    for i in 0..236 {
        put32(d, at + 4 + 4 * i, color(i));
    }
}

fn a_color(i: u32) -> u32 {
    (i + 10) | (245 - i) << 8 | 100 << 16
}

fn b_color(i: u32) -> u32 {
    (245 - i) | 37 << 8 | (i + 10) << 16
}

/// A window's palette A realized, taking every free entry; then B
/// realized in GetDC(NULL)'s DC, in the background, and two of its
/// entries set as pixels of the screen, and system palette entry 10
/// read back; then a DIB_RGB_COLORS pixel of one of A's colors set.
fn background_palette_program() -> (Vec<u8>, u32) {
    let mut d = data();
    put_palette(&mut d, PALETTE_A, a_color);
    put_palette(&mut d, PALETTE_B, b_color);
    // A DIB of one pixel, of A's color 100, in its color table.
    put32(&mut d, ONE_PIXEL_BMI, 40);
    put32(&mut d, ONE_PIXEL_BMI + 4, 1);
    put32(&mut d, ONE_PIXEL_BMI + 8, 1);
    put32(&mut d, ONE_PIXEL_BMI + 12, 1 | 8 << 16);
    put32(&mut d, ONE_PIXEL_BMI + 32, 1);
    let c = a_color(100);
    put32(
        &mut d,
        ONE_PIXEL_BMI + 40,
        (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16) & 0xFF,
    );
    program(&[USER32_PAL, GDI32_PAL], &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_POPUP | WS_VISIBLE),
                Arg::I(0),
                Arg::I(0),
                Arg::I(64),
                Arg::I(64),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        c.api(a, l, GET_DC, &[Arg::Val(HWND)])?;
        a.mov(dword_ptr(l.at(HDC)), eax)?;
        c.api(a, l, CREATE_PALETTE, &[Arg::At(PALETTE_A)])?;
        a.mov(dword_ptr(l.at(PALETTE)), eax)?;
        c.api(
            a,
            l,
            SELECT_PALETTE,
            &[Arg::Val(HDC), Arg::Val(PALETTE), Arg::I(0)],
        )?;
        c.api(a, l, REALIZE_PALETTE, &[Arg::Val(HDC)])?;
        c.api(a, l, GET_DC, &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(SCREEN_DC)), eax)?;
        c.api(a, l, CREATE_PALETTE, &[Arg::At(PALETTE_B)])?;
        a.mov(dword_ptr(l.at(HPAL_B)), eax)?;
        c.api(
            a,
            l,
            SELECT_PALETTE,
            &[Arg::Val(SCREEN_DC), Arg::Val(HPAL_B), Arg::I(0)],
        )?;
        c.api(a, l, REALIZE_PALETTE, &[Arg::Val(SCREEN_DC)])?;
        // PALETTEINDEX(0) and PALETTEINDEX(235), outside the window.
        for (x, color) in [(100, 0x0100_0000), (101, 0x0100_00EB)] {
            c.api(
                a,
                l,
                P_SET_PIXEL,
                &[Arg::Val(SCREEN_DC), Arg::I(x), Arg::I(100), Arg::I(color)],
            )?;
        }
        c.api(
            a,
            l,
            GET_SYSTEM_PALETTE_ENTRIES,
            &[
                Arg::Val(SCREEN_DC),
                Arg::I(10),
                Arg::I(1),
                Arg::At(SYSTEM_10),
            ],
        )?;
        c.api(
            a,
            l,
            SET_DI_BITS_TO_DEVICE,
            &[
                Arg::Val(SCREEN_DC),
                Arg::I(102),
                Arg::I(100),
                Arg::I(1),
                Arg::I(1),
                Arg::I(0),
                Arg::I(0),
                Arg::I(0),
                Arg::I(1),
                Arg::At(ONE_PIXEL),
                Arg::At(ONE_PIXEL_BMI),
                Arg::I(0),
            ],
        )?;
        finish(a, l, 1)
    })
}

/// A palette realized in the background, with no free entry left, maps
/// its entries to the system palette's entries from 10 up, those a
/// realization in the foreground will give it, and leaves their colors
/// as they are: Windows 95 OSR2.5 at 256 colours does, and a DDB or a
/// pixel drawn through it then shows the palette's colors once it is
/// realized in the foreground. Memphis Math makes its pictures so. A
/// DIB's color drawn on the screen takes the nearest of B's own colors,
/// and the entry that one got on the screen, as on Windows 98 SE
/// (fixtures/probe-background-palette, "diboff").
#[test]
fn a_background_palette_maps_to_its_foreground_entries() {
    let (program, data) = background_palette_program();
    let mut cpu = card_machine("background_palette", None, program);
    cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 13);
    assert_eq!(r[4], 236, "A's RealizePalette");
    assert_eq!(r[8], 236, "B's RealizePalette");
    assert_eq!(r[11], 1, "GetSystemPaletteEntries");
    let pixel = |x: usize, y: usize| cpu.bus.vbe.vram[y * 640 + x];
    assert_eq!((pixel(100, 100), pixel(101, 100)), (10, 245));
    let system = peek(&cpu, data + SYSTEM_10) & 0xFF_FFFF;
    assert_eq!(system, a_color(0), "entry 10 keeps A's color");
    assert_eq!(r[12], 1, "SetDIBitsToDevice's lines");
    // A's color 100 is nearest to B's color 112, (133, 37, 122), which the
    // screen shows as the static (128, 0, 128).
    assert_eq!(pixel(102, 100), 5, "A's color 100 through B");
}

const USER32_DITHER: (&str, &[&str]) = ("USER32.DLL", &["CreateWindowExA", "GetDC", "FillRect"]);
const GDI32_DITHER: (&str, &[&str]) = ("GDI32.DLL", &["CreateSolidBrush"]);
const FILL_RECT: usize = 2;
const CREATE_SOLID_BRUSH: usize = 3;
const BRUSH: u32 = 0x20;
const RECTS: u32 = 0x400;

/// The colors the dither program fills its four cells with: (0,0,200),
/// (200,100,50), the static (128,0,0), and PALETTERGB(0,0,200).
const DITHER_COLORS: [u32; 4] = [0xC8_0000, 0x32_64C8, 0x00_0080, 0x02C8_0000];

/// On a desktop of 256 colours, a window at (3, 5) and four 16x16 cells
/// of it filled by FillRect with solid brushes of `DITHER_COLORS`.
fn dither_program() -> (Vec<u8>, u32) {
    let mut d = data();
    for i in 0..4 {
        let rect = RECTS + 16 * i;
        put32(&mut d, rect, 16 * i);
        put32(&mut d, rect + 4, 0);
        put32(&mut d, rect + 8, 16 * i + 16);
        put32(&mut d, rect + 12, 16);
    }
    program(&[USER32_DITHER, GDI32_DITHER], &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_POPUP | WS_VISIBLE),
                Arg::I(3),
                Arg::I(5),
                Arg::I(64),
                Arg::I(16),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        c.api(a, l, GET_DC, &[Arg::Val(HWND)])?;
        a.mov(dword_ptr(l.at(HDC)), eax)?;
        for (i, color) in DITHER_COLORS.into_iter().enumerate() {
            c.api(a, l, CREATE_SOLID_BRUSH, &[Arg::I(color)])?;
            a.mov(dword_ptr(l.at(BRUSH)), eax)?;
            let rect = Arg::At(RECTS + 16 * i as u32);
            c.api(a, l, FILL_RECT, &[Arg::Val(HDC), rect, Arg::Val(BRUSH)])?;
        }
        finish(a, l, 1)
    })
}

/// On a desktop of 256 colours a solid brush of a color that isn't a
/// static one fills with the 8x8 pattern Windows 95's display drivers
/// draw, aligned to the window; a static color and a PALETTERGB one
/// fill solid. The patterns were read back from Windows 95 OSR2 with a
/// Voodoo 3's driver at 640x480 in 256 colours.
#[test]
fn a_256_colour_desktop_dithers_solid_brushes() {
    let (program, data) = dither_program();
    let mut cpu = card_machine("dither", None, program);
    cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 10);
    assert!(r.iter().all(|&v| v != 0), "{r:X?}");
    // The system palette's indices, rows from the window's top.
    let blue: [[u8; 8]; 4] = [
        [4, 252, 4, 252, 4, 252, 4, 252],
        [252, 4, 252, 4, 252, 4, 252, 4],
        [4, 252, 4, 252, 4, 252, 4, 252],
        [252, 252, 252, 4, 252, 252, 252, 4],
    ];
    let brown: [[u8; 8]; 8] = [
        [3, 249, 248, 249, 3, 249, 248, 249],
        [249, 248, 251, 248, 249, 248, 251, 248],
        [248, 249, 248, 249, 248, 249, 248, 249],
        [251, 249, 249, 248, 251, 249, 251, 248],
        [3, 249, 248, 249, 3, 249, 248, 249],
        [249, 248, 251, 248, 249, 248, 251, 248],
        [248, 249, 248, 249, 248, 249, 248, 249],
        [251, 249, 251, 248, 251, 249, 251, 248],
    ];
    let vram = &cpu.bus.vbe.vram;
    for y in 0..16 {
        for x in 0..64 {
            let want = match x / 16 {
                0 => blue[y % 4][x % 8],
                1 => brown[y % 8][x % 8],
                2 => 1,
                _ => 252,
            };
            let got = vram[(5 + y) * 640 + 3 + x];
            assert_eq!(got, want, "cell {} at ({x}, {y})", x / 16);
        }
    }
}

const GDI32_DIB: (&str, &[&str]) = (
    "GDI32.DLL",
    &[
        "CreateHalftonePalette",
        "GetPaletteEntries",
        "CreatePalette",
        "SelectPalette",
        "RealizePalette",
        "StretchDIBits",
        "SetDIBitsToDevice",
    ],
);
const D_CREATE_HALFTONE_PALETTE: usize = 2;
const D_GET_PALETTE_ENTRIES: usize = 3;
const D_CREATE_PALETTE: usize = 4;
const D_SELECT_PALETTE: usize = 5;
const D_REALIZE_PALETTE: usize = 6;
const D_STRETCH_DI_BITS: usize = 7;
const D_SET_DI_BITS_TO_DEVICE: usize = 8;

// The DIB colour program's data.
const D_LOGPALETTE: u32 = 0x400;
const D_ENTRIES: u32 = 0x600;
const D_BMI: u32 = 0xA00;
const D_BITS: u32 = 0x1000;
const D_SIZE: usize = 0x1000 + 256 * 128 * 3;
const SRCCOPY: u32 = 0x00CC_0020;

/// What Windows 98 SE drew on a desktop of 256 colours (640x480 on a
/// Voodoo 3 in 86Box) from 24-bit DIBs holding every cell of 5 bits a
/// channel of the RGB cube, read back with BitBlt into a 24-bit DIB
/// section; the probe is `data/win98-dib-colors.c`. The file is gzipped
/// and holds the 256 colours of CreateHalftonePalette's palette
/// (GetPaletteEntries), 3 bytes each, and the 64 colours of the probe's
/// own palette; then for each of the 32768 cells (red, green and blue
/// `n >> 10`, `n >> 5 & 31` and `n & 31`) the colour drawn, as an index:
/// into the halftone palette with it selected, into `VGA` with the
/// default palette, and into the probe's palette with that. These are
/// the probe's pictures 1, 0 and 2 in its `C:\DD2.BIN` (StretchDIBits
/// of the colours 8 c), each pixel written as its colour's index.
struct Win98DibColors {
    halftone: Vec<[u8; 3]>,
    custom: Vec<[u8; 3]>,
    with_halftone: Vec<u8>,
    with_default: Vec<u8>,
    with_custom: Vec<u8>,
}

/// The 16 VGA colours, in the order of `Win98DibColors::with_default`.
const VGA: [[u8; 3]; 16] = [
    [0, 0, 0],
    [128, 0, 0],
    [0, 128, 0],
    [128, 128, 0],
    [0, 0, 128],
    [128, 0, 128],
    [0, 128, 128],
    [192, 192, 192],
    [128, 128, 128],
    [255, 0, 0],
    [0, 255, 0],
    [255, 255, 0],
    [0, 0, 255],
    [255, 0, 255],
    [0, 255, 255],
    [255, 255, 255],
];

fn win98_dib_colors() -> Win98DibColors {
    use std::io::Read;
    let gz: &[u8] = include_bytes!("data/win98-dib-colors.bin.gz");
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(gz)
        .read_to_end(&mut raw)
        .unwrap();
    let rgb = |b: &[u8]| b.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
    let (halftone, rest) = raw.split_at(256 * 3);
    let (custom, rest) = rest.split_at(64 * 3);
    let (with_halftone, rest) = rest.split_at(32768);
    let (with_default, with_custom) = rest.split_at(32768);
    Win98DibColors {
        halftone: rgb(halftone),
        custom: rgb(custom),
        with_halftone: with_halftone.to_vec(),
        with_default: with_default.to_vec(),
        with_custom: with_custom.to_vec(),
    }
}

/// On a desktop of 256 colours, a window of 256x128 at (0, 0) and a
/// 24-bit DIB of that size whose pixel `n` (from the top left) is the
/// colour 8 c + 5 of each channel c of the cell `n` of 5 bits a channel,
/// drawn with StretchDIBits with the default palette (step 1), with
/// SetDIBitsToDevice with the halftone palette, whose entries are read
/// back (step 2), and with StretchDIBits with a palette of `custom`
/// (step 3).
fn dib_colors_program(custom: &[[u8; 3]]) -> (Vec<u8>, u32) {
    let mut d = data();
    d.resize(D_SIZE, 0);
    put32(&mut d, D_LOGPALETTE, 0x300 | (custom.len() as u32) << 16);
    for (i, c) in custom.iter().enumerate() {
        put(
            &mut d,
            D_LOGPALETTE + 4 + 4 * i as u32,
            &[c[0], c[1], c[2], 0],
        );
    }
    // A bottom-up BITMAPINFOHEADER of 256x128 at 24 bits.
    put32(&mut d, D_BMI, 40);
    put32(&mut d, D_BMI + 4, 256);
    put32(&mut d, D_BMI + 8, 128);
    put32(&mut d, D_BMI + 12, 1 | 24 << 16);
    for n in 0..32768u32 {
        let (x, y) = (n % 256, n / 256);
        let v = |c: u32| (8 * c + 5) as u8;
        let at = D_BITS + ((127 - y) * 256 + x) * 3;
        put(&mut d, at, &[v(n & 31), v(n >> 5 & 31), v(n >> 10)]);
    }
    program(&[USER32, GDI32_DIB], &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_POPUP | WS_VISIBLE),
                Arg::I(0),
                Arg::I(0),
                Arg::I(256),
                Arg::I(128),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        c.api(a, l, GET_DC, &[Arg::Val(HWND)])?;
        a.mov(dword_ptr(l.at(HDC)), eax)?;
        let stretch = [
            Arg::Val(HDC),
            Arg::I(0),
            Arg::I(0),
            Arg::I(256),
            Arg::I(128),
            Arg::I(0),
            Arg::I(0),
            Arg::I(256),
            Arg::I(128),
            Arg::At(D_BITS),
            Arg::At(D_BMI),
            Arg::I(0),
            Arg::I(SRCCOPY),
        ];
        c.api(a, l, D_STRETCH_DI_BITS, &stretch)?;
        wait(a, l, 1)?;
        c.api(a, l, D_CREATE_HALFTONE_PALETTE, &[Arg::Val(HDC)])?;
        a.mov(dword_ptr(l.at(PALETTE)), eax)?;
        c.api(
            a,
            l,
            D_GET_PALETTE_ENTRIES,
            &[
                Arg::Val(PALETTE),
                Arg::I(0),
                Arg::I(256),
                Arg::At(D_ENTRIES),
            ],
        )?;
        let select = [Arg::Val(HDC), Arg::Val(PALETTE), Arg::I(0)];
        c.api(a, l, D_SELECT_PALETTE, &select)?;
        c.api(a, l, D_REALIZE_PALETTE, &[Arg::Val(HDC)])?;
        c.api(
            a,
            l,
            D_SET_DI_BITS_TO_DEVICE,
            &[
                Arg::Val(HDC),
                Arg::I(0),
                Arg::I(0),
                Arg::I(256),
                Arg::I(128),
                Arg::I(0),
                Arg::I(0),
                Arg::I(0),
                Arg::I(128),
                Arg::At(D_BITS),
                Arg::At(D_BMI),
                Arg::I(0),
            ],
        )?;
        wait(a, l, 2)?;
        c.api(a, l, D_CREATE_PALETTE, &[Arg::At(D_LOGPALETTE)])?;
        a.mov(dword_ptr(l.at(PALETTE)), eax)?;
        c.api(a, l, D_SELECT_PALETTE, &select)?;
        c.api(a, l, D_REALIZE_PALETTE, &[Arg::Val(HDC)])?;
        c.api(a, l, D_STRETCH_DI_BITS, &stretch)?;
        finish(a, l, 3)
    })
}

/// How many of the 256x128 pixels at the screen's top left, as the DAC
/// shows them, differ from Windows 98's colours `want`, and the first
/// few of them.
fn differing_cells(cpu: &Cpu, want: impl Iterator<Item = [u8; 3]>) -> (usize, String) {
    let shift = if cpu.bus.vga.dac_8bit { 0 } else { 2 };
    let dac = &cpu.bus.vga.palette;
    let mut first = String::new();
    let mut count = 0;
    for (n, want) in want.enumerate() {
        let i = cpu.bus.vbe.vram[(n / 256) * 640 + n % 256] as usize;
        let got = [dac[3 * i], dac[3 * i + 1], dac[3 * i + 2]];
        if got != want.map(|v| v >> shift) {
            if count < 5 {
                let cell = (n >> 10, n >> 5 & 31, n & 31);
                first += &format!(" cell {cell:?}: {got:?} for {want:?};");
            }
            count += 1;
        }
    }
    (count, first)
}

/// On a desktop of 256 colours CreateHalftonePalette gives Windows 98's
/// palette, and a 24-bit DIB's pixels take the colours Windows 98 SE
/// draws through its inverse colour table, in every one of the 32768
/// cells of 5 bits a channel: with the default palette only the 16 VGA
/// colours, with the halftone palette and a palette of 64 colours only
/// their own.
#[test]
fn a_256_colour_desktop_maps_deep_dibs_as_windows_98() {
    let want = win98_dib_colors();
    let (program, data) = dib_colors_program(&want.custom);
    let mut cpu = card_machine("dib_colors", None, program);
    cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    run_until(&mut cpu, data, 1);
    let default = want.with_default.iter().map(|&i| VGA[i as usize]);
    assert_eq!(differing_cells(&cpu, default), (0, String::new()));
    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 2);
    let entries: Vec<[u8; 3]> = (0..256)
        .map(|i| {
            let [r, g, b, _] = peek(&cpu, data + D_ENTRIES + 4 * i).to_le_bytes();
            [r, g, b]
        })
        .collect();
    assert_eq!(entries, want.halftone, "CreateHalftonePalette's entries");
    let halftone = want
        .with_halftone
        .iter()
        .map(|&i| want.halftone[i as usize]);
    assert_eq!(differing_cells(&cpu, halftone), (0, String::new()));
    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 3);
    let custom = want.with_custom.iter().map(|&i| want.custom[i as usize]);
    assert_eq!(differing_cells(&cpu, custom), (0, String::new()));
}

const USER32_CURSOR: (&str, &[&str]) = (
    "USER32.DLL",
    &["CreateWindowExA", "LoadCursorA", "SetCursor", "SetCursorPos", "ShowCursor"],
);
const LOAD_CURSOR: usize = 1;
const SET_CURSOR: usize = 2;
const SET_CURSOR_POS: usize = 3;
const SHOW_CURSOR: usize = 4;
const IDC_ARROW: u32 = 32512;

/// A window on the desktop, the arrow set as the cursor and the cursor
/// put at (100, 100) (step 1); then the cursor hidden (step 2).
fn cursor_program() -> (Vec<u8>, u32) {
    program(&[USER32_CURSOR], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_POPUP | WS_VISIBLE),
                Arg::I(0),
                Arg::I(0),
                Arg::I(200),
                Arg::I(200),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        c.api(a, l, LOAD_CURSOR, &[Arg::I(0), Arg::I(IDC_ARROW)])?;
        a.push(eax)?;
        a.call(l.import(SET_CURSOR))?;
        c.keep(a, l)?;
        c.api(a, l, SET_CURSOR_POS, &[Arg::I(100), Arg::I(100)])?;
        wait(a, l, 1)?;
        c.api(a, l, SHOW_CURSOR, &[Arg::I(0)])?;
        finish(a, l, 2)
    })
}

/// The pixels (`x`, `y`) of the screen with the cursors drawn over it,
/// as the front ends and /api/screenshot show it.
fn with_cursors(cpu: &Cpu, at: &[(usize, usize)]) -> Vec<[u8; 3]> {
    let (width, height) = video::frame_size(&cpu.bus);
    let mut frame = Frame::new(width, height);
    video::render_screen(&mut frame, &cpu.bus);
    video::overlay::draw_cursors(&mut frame, &cpu.bus, false);
    at.iter()
        .map(|&(x, y)| {
            let i = (y * width as usize + x) * 4;
            [frame.rgba[i], frame.rgba[i + 1], frame.rgba[i + 2]]
        })
        .collect()
}

/// The pixels of the screen that drawing the cursors marks as drawn over
/// the picture, and those that Windows' cursor set, by their index. The
/// frame has marks of an earlier cursor, which go.
fn cursor_marks(cpu: &Cpu) -> (Vec<usize>, Vec<usize>) {
    let (width, height) = video::frame_size(&cpu.bus);
    let mut frame = Frame::new(width, height);
    frame.track_overlays(true);
    frame.cursor_pixels = vec![7];
    video::overlay::draw_cursors(&mut frame, &cpu.bus, false);
    let mask = frame.overlay_mask().unwrap();
    let marked = (0..mask.len()).filter(|&at| mask[at] != 0).collect();
    let set = frame.cursor_pixels.iter().map(|&at| at as usize).collect();
    (marked, set)
}

/// The built-in Windows draws the cursor SetCursor set where the mouse
/// is, on a desktop of 256 colours: the arrow's tip at the cursor's place
/// is black and its inside white. ShowCursor(FALSE) takes it away.
fn the_cursor_shows(test: &str, board: Option<Board>) {
    let (program, data) = cursor_program();
    let mut cpu = if board == Some(Board::Voodoo3) {
        machine(test, program)
    } else {
        card_machine(test, board, program)
    };
    cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 4);
    assert_ne!(r[0], 0, "CreateWindowExA");
    assert_ne!(r[1], 0, "LoadCursorA(IDC_ARROW)");
    assert_eq!(r[3], 1, "SetCursorPos");
    let points = [(100, 100), (101, 102), (150, 150)];
    let shown = with_cursors(&cpu, &points);
    assert_eq!(shown[0], [0, 0, 0], "the arrow's tip");
    assert_eq!(shown[1], [0xFF, 0xFF, 0xFF], "the arrow's inside");
    let background = shown[2];
    assert_ne!(background, [0xFF, 0xFF, 0xFF], "the background isn't white");
    // The black pixels count as drawn over the picture like the white
    // ones: a card's compositor and the upscalers go by that.
    let (marked, set) = cursor_marks(&cpu);
    let width = video::frame_size(&cpu.bus).0 as usize;
    for (x, y) in [(100, 100), (101, 102)] {
        assert!(marked.contains(&(y * width + x)), "({x}, {y}) is marked");
        assert!(set.contains(&(y * width + x)), "({x}, {y}) is noted");
    }
    assert_eq!(marked, set, "the arrow inverts nothing");
    assert!(!marked.contains(&(150 * width + 150)), "nothing beside it");
    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 2);
    assert_eq!(results(&cpu, data, 5)[4], u32::MAX, "ShowCursor(FALSE)");
    let hidden = with_cursors(&cpu, &points);
    assert_eq!(hidden[1], background, "no cursor over the window");
    assert_eq!(cursor_marks(&cpu), (Vec::new(), Vec::new()), "nothing marked");
}

#[test]
fn the_cursor_shows_on_a_vesa_desktop() {
    the_cursor_shows("cursor_vesa", None);
}

/// A Voodoo3 shows the desktop in its extended mode, the 3dfx card's own
/// picture, and Windows' cursor is drawn over it.
#[test]
fn the_cursor_shows_on_a_voodoo3_desktop() {
    the_cursor_shows("cursor_voodoo3", Some(Board::Voodoo3));
}

const USER32_SYSTEM_CURSOR: (&str, &[&str]) = (
    "USER32.DLL",
    &[
        "CreateWindowExA",
        "LoadCursorA",
        "SetCursor",
        "SetCursorPos",
        "CopyImage",
        "SetSystemCursor",
    ],
);
const SYSTEM_LOAD_CURSOR: usize = 1;
const SYSTEM_SET_CURSOR: usize = 2;
const SYSTEM_SET_CURSOR_POS: usize = 3;
const SYSTEM_COPY_IMAGE: usize = 4;
const SYSTEM_SET_SYSTEM_CURSOR: usize = 5;
const IMAGE_CURSOR: u32 = 2;
const OCR_NORMAL: u32 = 32512;

/// What a program that set the arrow does next.
#[derive(Clone, Copy, PartialEq)]
enum Then {
    /// Nothing: the arrow shows.
    Nothing,
    /// SetCursor of the I-beam.
    SetCursor,
    /// SetSystemCursor of a copy of the I-beam as the arrow.
    SetSystemCursor,
}

/// The screen around the cursor at (100, 100) after the arrow is set and
/// `then`, and the program's results: CreateWindowExA, LoadCursorA of
/// the arrow, SetCursor, LoadCursorA of the I-beam, CopyImage of it, the
/// call of `then`, SetCursorPos and LoadCursorA of the arrow again.
fn system_cursor_run(test: &str, then: Then) -> (Vec<[u8; 3]>, Vec<u32>) {
    let (program, data) = program(&[USER32_SYSTEM_CURSOR], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        popup_window(&mut c, a, l)?;
        c.api(a, l, SYSTEM_LOAD_CURSOR, &[Arg::I(0), Arg::I(IDC_ARROW)])?;
        c.api(a, l, SYSTEM_SET_CURSOR, &[Arg::Val(RESULTS + 4)])?;
        c.api(a, l, SYSTEM_LOAD_CURSOR, &[Arg::I(0), Arg::I(IDC_IBEAM)])?;
        let ibeam = Arg::Val(RESULTS + 12);
        let copy = [ibeam, Arg::I(IMAGE_CURSOR), Arg::I(0), Arg::I(0), Arg::I(0)];
        c.api(a, l, SYSTEM_COPY_IMAGE, &copy)?;
        match then {
            Then::Nothing => c.keep(a, l)?,
            Then::SetCursor => c.api(a, l, SYSTEM_SET_CURSOR, &[ibeam])?,
            Then::SetSystemCursor => c.api(
                a,
                l,
                SYSTEM_SET_SYSTEM_CURSOR,
                &[Arg::Val(RESULTS + 16), Arg::I(OCR_NORMAL)],
            )?,
        }
        c.api(a, l, SYSTEM_SET_CURSOR_POS, &[Arg::I(100), Arg::I(100)])?;
        c.api(a, l, SYSTEM_LOAD_CURSOR, &[Arg::I(0), Arg::I(IDC_ARROW)])?;
        finish(a, l, 1)
    });
    let mut cpu = card_machine(test, None, program);
    cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    run_until(&mut cpu, data, 1);
    let points: Vec<_> = (84..116)
        .flat_map(|y| (84..116).map(move |x| (x, y)))
        .collect();
    (with_cursors(&cpu, &points), results(&cpu, data, 8))
}

/// SetSystemCursor(cursor, OCR_NORMAL) gives the arrow the picture of
/// `cursor`, as Windows 98 does: the arrow set as the cursor shows the
/// I-beam copied, pixel for pixel as SetCursor of the I-beam shows it,
/// and LoadCursorA(IDC_ARROW) still gives the arrow's handle.
#[test]
fn set_system_cursor_gives_the_arrow_another_picture() {
    let (arrow, _) = system_cursor_run("system_cursor_arrow", Then::Nothing);
    let (ibeam, _) = system_cursor_run("system_cursor_ibeam", Then::SetCursor);
    let (system, r) = system_cursor_run("system_cursor_set", Then::SetSystemCursor);
    assert_ne!(r[1], 0, "LoadCursorA(IDC_ARROW)");
    assert_ne!(r[4], 0, "CopyImage of the I-beam");
    assert_eq!(r[5], 1, "SetSystemCursor");
    assert_eq!(r[7], r[1], "LoadCursorA(IDC_ARROW) after SetSystemCursor");
    assert_ne!(arrow, ibeam, "the arrow and the I-beam look different");
    assert!(system == ibeam, "the arrow shows the I-beam's picture");
}

const USER32_CURSOR_FILE: (&str, &[&str]) = (
    "USER32.DLL",
    &[
        "CreateWindowExA",
        "LoadCursorFromFileA",
        "GetDC",
        "DrawIconEx",
        "DestroyCursor",
        "SetCursor",
        "SetCursorPos",
    ],
);
const FILE_LOAD: usize = 1;
const FILE_GET_DC: usize = 2;
const FILE_DRAW_ICON_EX: usize = 3;
const FILE_DESTROY_CURSOR: usize = 4;
const FILE_SET_CURSOR: usize = 5;
const FILE_SET_CURSOR_POS: usize = 6;
/// The files' names in the data.
const CUR_NAME: u32 = 0x380;
const ANI_NAME: u32 = 0x3A0;
const MISSING_NAME: u32 = 0x3C0;
const DI_NORMAL: u32 = 3;

/// A .CUR file of one 32 x 32 monochrome cursor whose hot spot is `hot`:
/// a 16 x 16 square at its top left, white or black, and the rest
/// transparent.
fn cur_file(hot: (u16, u16), white: bool) -> Vec<u8> {
    let mut f = Vec::new();
    for w in [0u16, 2, 1] {
        f.extend(w.to_le_bytes());
    }
    f.extend([32, 32, 2, 0]);
    f.extend(hot.0.to_le_bytes());
    f.extend(hot.1.to_le_bytes());
    f.extend((40u32 + 8 + 2 * 128).to_le_bytes());
    f.extend(22u32.to_le_bytes());
    for w in [40u32, 32, 64] {
        f.extend(w.to_le_bytes());
    }
    f.extend(1u16.to_le_bytes());
    f.extend(1u16.to_le_bytes());
    f.extend([0u8; 24]);
    f.extend([0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0]);
    // The XOR mask, then the AND mask, rows from the bottom up: the
    // square is the first 16 pixels of the top 16 rows.
    for xor in [true, false] {
        for row in (0..32).rev() {
            let bits = match (xor, row < 16) {
                (true, true) if white => [0xFF, 0xFF, 0, 0],
                (true, _) => [0; 4],
                (false, true) => [0, 0, 0xFF, 0xFF],
                (false, false) => [0xFF; 4],
            };
            f.extend(bits);
        }
    }
    f
}

/// A RIFF chunk: its id, its length and its data, padded to an even
/// length.
fn riff_chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut c = id.to_vec();
    c.extend((body.len() as u32).to_le_bytes());
    c.extend(body);
    if body.len() % 2 == 1 {
        c.push(0);
    }
    c
}

fn dwords(list: &[u32]) -> Vec<u8> {
    list.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// An .ANI file of two frames, the black square (0) and the white one
/// (1), both with their hot spot at the top left, in three steps: frame
/// 1 for 6 jiffies, frame 0 for 12 and frame 1 for 3, which a "seq " and
/// a "rate" chunk give.
fn ani_file() -> Vec<u8> {
    const AF_ICON: u32 = 1;
    const AF_SEQUENCE: u32 = 2;
    let header = dwords(&[36, 2, 3, 0, 0, 0, 0, 10, AF_ICON | AF_SEQUENCE]);
    let mut frames = b"fram".to_vec();
    frames.extend(riff_chunk(b"icon", &cur_file((0, 0), false)));
    frames.extend(riff_chunk(b"icon", &cur_file((0, 0), true)));
    let mut acon = b"ACON".to_vec();
    acon.extend(riff_chunk(b"LIST", b"INFOINAM\x05\0\0\0Spin\0\0"));
    acon.extend(riff_chunk(b"anih", &header));
    acon.extend(riff_chunk(b"rate", &dwords(&[6, 12, 3])));
    acon.extend(riff_chunk(b"seq ", &dwords(&[1, 0, 1])));
    acon.extend(riff_chunk(b"LIST", &frames));
    riff_chunk(b"RIFF", &acon)
}

/// LoadCursorFromFileA loads a .CUR file and an .ANI one, as Windows 98
/// does, and fails for a file that isn't there. The .CUR's picture shows
/// at its hot spot. The .ANI's steps show one after another in emulated
/// time from when SetCursor set it, each for its rate in jiffies, in the
/// order its "seq " chunk gives: white for 100 ms, black for 200 ms,
/// white for 50 ms, and again. Setting it again goes on with its steps,
/// and setting another cursor and then it starts them over. DrawIconEx
/// draws a step the animated cursor has and fails past its last, and
/// DestroyCursor destroys one. Warhammer: Dark Omen loads its cursors
/// this way and showed none in its 3D battles.
#[test]
fn cursors_load_from_cur_and_ani_files_and_animate() {
    let mut data = data();
    put(&mut data, CUR_NAME, b"C:\\ARROW.CUR\0");
    put(&mut data, ANI_NAME, b"C:\\SPIN.ANI\0");
    put(&mut data, MISSING_NAME, b"C:\\NONE.CUR\0");
    let (program, data) = program(&[USER32_CURSOR_FILE], &data, |a, l| {
        let mut c = Calls { next: 0 };
        popup_window(&mut c, a, l)?;
        c.api(a, l, FILE_LOAD, &[Arg::At(CUR_NAME)])?;
        c.api(a, l, FILE_LOAD, &[Arg::At(ANI_NAME)])?;
        c.api(a, l, FILE_LOAD, &[Arg::At(MISSING_NAME)])?;
        c.api(a, l, FILE_GET_DC, &[Arg::Val(RESULTS)])?;
        let hdc = Arg::Val(RESULTS + 16);
        let ani = Arg::Val(RESULTS + 8);
        for step in [2, 3] {
            let at = [hdc, Arg::I(0), Arg::I(0), ani, Arg::I(0), Arg::I(0)];
            let rest = [Arg::I(step), Arg::I(0), Arg::I(DI_NORMAL)];
            c.api(a, l, FILE_DRAW_ICON_EX, &[&at[..], &rest[..]].concat())?;
        }
        c.api(a, l, FILE_LOAD, &[Arg::At(ANI_NAME)])?;
        c.api(a, l, FILE_DESTROY_CURSOR, &[Arg::Val(RESULTS + 28)])?;
        c.api(a, l, FILE_SET_CURSOR, &[Arg::Val(RESULTS + 4)])?;
        c.api(a, l, FILE_SET_CURSOR_POS, &[Arg::I(100), Arg::I(100)])?;
        wait(a, l, 1)?;
        c.api(a, l, FILE_SET_CURSOR, &[ani])?;
        wait(a, l, 2)?;
        c.api(a, l, FILE_SET_CURSOR, &[ani])?;
        wait(a, l, 3)?;
        c.api(a, l, FILE_SET_CURSOR, &[Arg::Val(RESULTS + 4)])?;
        c.api(a, l, FILE_SET_CURSOR, &[ani])?;
        finish(a, l, 4)
    });
    let test = "cursor_files";
    let mut cpu = card_machine(test, None, program);
    let dir = PathBuf::from("target/test_win32_screen").join(test);
    fs::write(dir.join("ARROW.CUR"), cur_file((8, 8), true)).unwrap();
    fs::write(dir.join("SPIN.ANI"), ani_file()).unwrap();
    cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 11);
    assert_ne!(r[0], 0, "CreateWindowExA");
    assert_ne!(r[1], 0, "LoadCursorFromFileA of the .CUR");
    assert_ne!(r[2], 0, "LoadCursorFromFileA of the .ANI");
    assert_eq!(r[3], 0, "LoadCursorFromFileA of a file that isn't there");
    assert_ne!(r[4], 0, "GetDC");
    assert_eq!(r[5], 1, "DrawIconEx of the .ANI's step 2");
    assert_eq!(r[6], 0, "DrawIconEx of the .ANI's step 3, which it hasn't");
    assert_ne!(r[7], 0, "LoadCursorFromFileA of the .ANI again");
    assert_eq!(r[8], 1, "DestroyCursor of it");
    assert_eq!(r[10], 1, "SetCursorPos");
    const WHITE: [u8; 3] = [0xFF, 0xFF, 0xFF];
    const BLACK: [u8; 3] = [0, 0, 0];
    // The .CUR's white square, 16 x 16 around its hot spot (8, 8).
    let shown = with_cursors(&cpu, &[(92, 92), (107, 107), (108, 108)]);
    assert_eq!(shown[0], WHITE, "the .CUR's square's top left");
    assert_eq!(shown[1], WHITE, "the .CUR's square's bottom right");
    assert_ne!(shown[2], WHITE, "past the .CUR's square");
    // The .ANI's square at the cursor's place, through at least one
    // round of its 350 ms: each look shows the step of its moment after
    // SetCursor, which ran between the times `set` gives. A look too
    // near a step's end to tell which step it is at isn't counted.
    let step_at = |t: u64| match t % 350_000 {
        t if t < 100_000 => WHITE,
        t if t < 300_000 => BLACK,
        _ => WHITE,
    };
    let want = |cpu: &Cpu, set: (u64, u64)| {
        let now = cpu.bus.clock.now_micros();
        let (a, b) = (step_at(now - set.0), step_at(now - set.1));
        (a == b).then_some(a)
    };
    let look = |cpu: &Cpu| {
        let shown = with_cursors(cpu, &[(100, 100), (115, 115)]);
        assert_eq!(shown[0], shown[1], "the square is one color");
        shown[0]
    };
    let run = |cpu: &mut Cpu, n: u64| {
        cpu.bus.start_batch(cpu.bus.clock.icount + n);
        run_batch(cpu, &mut NoHook, false);
    };
    go_on(&mut cpu, data);
    let set = run_to(&mut cpu, data, 2);
    let start = cpu.bus.clock.now_micros();
    let (mut whites, mut blacks) = (0, 0);
    while cpu.bus.clock.now_micros() <= start + 400_000 {
        let now = cpu.bus.clock.now_micros();
        if let Some(want) = want(&cpu, set) {
            assert_eq!(look(&cpu), want, "the step at {now} us");
            if want == WHITE {
                whites += 1;
            } else {
                blacks += 1;
            }
        }
        run(&mut cpu, 5_000);
    }
    assert!(whites > 0 && blacks > 0, "both frames showed");
    // SetCursor of it again while its black step has 100 ms to go: it
    // goes on with that step rather than starting over with white.
    let in_black = |cpu: &Cpu| {
        let now = cpu.bus.clock.now_micros();
        (110_000..200_000).contains(&((now - set.0) % 350_000))
            && (110_000..200_000).contains(&((now - set.1) % 350_000))
    };
    while !in_black(&cpu) {
        run(&mut cpu, 5_000);
    }
    go_on(&mut cpu, data);
    run_to(&mut cpu, data, 3);
    assert!(in_black(&cpu), "still in the black step");
    assert_eq!(look(&cpu), BLACK, "the same cursor set again");
    // The .CUR and then the .ANI again: it starts over, white, while it
    // would still be black had it gone on.
    go_on(&mut cpu, data);
    let again = run_to(&mut cpu, data, 4);
    assert!(in_black(&cpu), "still in the black step");
    assert_eq!(want(&cpu, again), Some(WHITE));
    assert_eq!(look(&cpu), WHITE, "the .ANI set after another cursor");
}

/// Run the program in small batches until it is at `step`: the emulated
/// times between which its last call ran, from before the batch ahead
/// of the one it got there in to after that one.
fn run_to(cpu: &mut Cpu, data: u32, step: u32) -> (u64, u64) {
    let mut before = cpu.bus.clock.now_micros();
    for _ in 0..1_000_000 {
        let batch = cpu.bus.clock.now_micros();
        cpu.bus.start_batch(cpu.bus.clock.icount + 1_000);
        run_batch(cpu, &mut NoHook, false);
        // The program's memory is there while its code runs, with paging.
        let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
        if paged && peek(cpu, data + DONE) == step {
            let after = cpu.bus.clock.now_micros();
            assert!(after - before < 10_000, "the call's time is known");
            return (before, after);
        }
        before = batch;
    }
    panic!("the program didn't get to step {step}");
}

const USER32_FIRST_CURSOR: (&str, &[&str]) = (
    "USER32.DLL",
    &[
        "CreateWindowExA",
        "GetCursor",
        "LoadCursorA",
        "SetCursor",
        "SetCursorPos",
    ],
);
const FIRST_GET_CURSOR: usize = 1;
const FIRST_LOAD_CURSOR: usize = 2;
const FIRST_SET_CURSOR: usize = 3;
const FIRST_SET_CURSOR_POS: usize = 4;

/// CreateWindowExA of a visible 64 x 64 popup at the screen's corner.
fn popup_window(c: &mut Calls, a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    c.api(
        a,
        l,
        CREATE_WINDOW,
        &[
            Arg::I(0),
            Arg::At(CLASS),
            Arg::At(CLASS),
            Arg::I(WS_POPUP | WS_VISIBLE),
            Arg::I(0),
            Arg::I(0),
            Arg::I(64),
            Arg::I(64),
            Arg::I(0),
            Arg::I(0),
            Arg::I(BASE),
            Arg::I(0),
        ],
    )
}

/// Windows starts with the arrow as the cursor: a program that never
/// calls SetCursor gets the arrow's handle from GetCursor, its first
/// call, and the arrow shows where the mouse is.
#[test]
fn the_arrow_is_the_cursor_from_the_start() {
    let (program, data) = program(&[USER32_FIRST_CURSOR], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        c.api(a, l, FIRST_GET_CURSOR, &[])?;
        popup_window(&mut c, a, l)?;
        c.api(a, l, FIRST_LOAD_CURSOR, &[Arg::I(0), Arg::I(IDC_ARROW)])?;
        c.api(a, l, FIRST_SET_CURSOR_POS, &[Arg::I(100), Arg::I(100)])?;
        finish(a, l, 1)
    });
    let mut cpu = card_machine("cursor_first", None, program);
    cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 4);
    assert_ne!(r[0], 0, "GetCursor");
    assert_ne!(r[1], 0, "CreateWindowExA");
    assert_eq!(
        r[0], r[2],
        "GetCursor gives LoadCursorA(IDC_ARROW)'s cursor"
    );
    assert_eq!(r[3], 1, "SetCursorPos");
    let shown = with_cursors(&cpu, &[(100, 100), (101, 102)]);
    assert_eq!(shown[0], [0, 0, 0], "the arrow's tip");
    assert_eq!(shown[1], [0xFF, 0xFF, 0xFF], "the arrow's inside");
}

/// SetCursor(NULL) as a program's first call replaces the arrow USER
/// starts with: it returns the arrow, and the windows made after it
/// don't bring the arrow back.
#[test]
fn set_cursor_null_first_hides_the_arrow() {
    let (program, data) = program(&[USER32_FIRST_CURSOR], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        c.api(a, l, FIRST_SET_CURSOR, &[Arg::I(0)])?;
        popup_window(&mut c, a, l)?;
        c.api(a, l, FIRST_GET_CURSOR, &[])?;
        c.api(a, l, FIRST_LOAD_CURSOR, &[Arg::I(0), Arg::I(IDC_ARROW)])?;
        c.api(a, l, FIRST_SET_CURSOR_POS, &[Arg::I(100), Arg::I(100)])?;
        finish(a, l, 1)
    });
    let mut cpu = card_machine("cursor_null_first", None, program);
    cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 5);
    assert_eq!(r[0], r[3], "SetCursor(NULL) gives the arrow it replaced");
    assert_ne!(r[0], 0, "SetCursor(NULL)");
    assert_ne!(r[1], 0, "CreateWindowExA");
    assert_eq!(r[2], 0, "GetCursor after SetCursor(NULL)");
    assert_eq!(r[4], 1, "SetCursorPos");
    let shown = with_cursors(&cpu, &[(101, 102)]);
    assert_ne!(shown[0], [0xFF, 0xFF, 0xFF], "no arrow over the desktop");
}

const USER32_CLASS_CURSOR: (&str, &[&str]) = (
    "USER32.DLL",
    &[
        "CreateWindowExA",
        "GetCursor",
        "LoadCursorA",
        "SetCursorPos",
        "PeekMessageA",
    ],
);
const CLASS_GET_CURSOR: usize = 1;
const CLASS_LOAD_CURSOR: usize = 2;
const CLASS_SET_CURSOR_POS: usize = 3;
const CLASS_PEEK_MESSAGE: usize = 4;
const IDC_IBEAM: u32 = 32513;
const WM_MOUSEMOVE: u32 = 0x200;
const PM_REMOVE: u32 = 1;
/// The MSG PeekMessageA fills.
const CURSOR_MSG: u32 = 0xF00;

/// As the thread takes a mouse message, Windows sends the window under
/// the mouse WM_SETCURSOR, and DefWindowProc sets its class's cursor: an
/// Edit control's I-beam, which replaces the arrow.
#[test]
fn a_mouse_message_sets_the_class_cursor() {
    let mut d = data();
    put(&mut d, CLASS, b"Edit\0");
    let (program, data) = program(&[USER32_CLASS_CURSOR], &d, |a, l| {
        let mut c = Calls { next: 0 };
        popup_window(&mut c, a, l)?;
        c.api(a, l, CLASS_SET_CURSOR_POS, &[Arg::I(20), Arg::I(20)])?;
        c.api(a, l, CLASS_GET_CURSOR, &[])?;
        let mv = Arg::I(WM_MOUSEMOVE);
        let peek = [Arg::At(CURSOR_MSG), Arg::I(0), mv, mv, Arg::I(PM_REMOVE)];
        c.api(a, l, CLASS_PEEK_MESSAGE, &peek)?;
        c.api(a, l, CLASS_GET_CURSOR, &[])?;
        c.api(a, l, CLASS_LOAD_CURSOR, &[Arg::I(0), Arg::I(IDC_IBEAM)])?;
        c.api(a, l, CLASS_LOAD_CURSOR, &[Arg::I(0), Arg::I(IDC_ARROW)])?;
        finish(a, l, 1)
    });
    let mut cpu = card_machine("cursor_class", None, program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 7);
    assert_ne!(r[0], 0, "CreateWindowExA");
    assert_eq!(r[1], 1, "SetCursorPos");
    assert_eq!(r[2], r[6], "the arrow before the message");
    assert_eq!(r[3], 1, "PeekMessageA finds the WM_MOUSEMOVE");
    assert_eq!(r[4], r[5], "the I-beam after it");
    assert_ne!(r[4], r[6]);
}

const USER32_FIRST_MOVE: (&str, &[&str]) = (
    "USER32.DLL",
    &[
        "CreateWindowExA",
        "GetCursor",
        "LoadCursorA",
        "GetCursorPos",
        "PeekMessageA",
    ],
);
const MOVE_GET_CURSOR_POS: usize = 3;
/// The POINT GetCursorPos fills.
const CURSOR_POINT: u32 = 0xF40;

/// A program's first window, shown full screen, brings the desktop on
/// the screen with the cursor in its middle, over the window: Windows
/// marks the mouse moved as SetWindowPos shows it, so with the mouse
/// standing still the window gets a WM_MOUSEMOVE where the cursor is,
/// and the WM_SETCURSOR that comes with it sets the class's cursor. A
/// screen saver started from the prompt hides the cursor this way. The
/// cursor was there before the desktop came, so a saver that kept its
/// place before showing its window doesn't take the move for the mouse
/// moving.
#[test]
fn the_first_window_shown_under_the_cursor_gets_a_mouse_move() {
    let mut d = data();
    put(&mut d, CLASS, b"Edit\0");
    let (program, data) = program(&[USER32_FIRST_MOVE], &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.api(a, l, MOVE_GET_CURSOR_POS, &[Arg::At(CURSOR_POINT)])?;
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_POPUP | WS_VISIBLE),
                Arg::I(0),
                Arg::I(0),
                Arg::I(640),
                Arg::I(480),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        c.api(a, l, CLASS_GET_CURSOR, &[])?;
        let mv = Arg::I(WM_MOUSEMOVE);
        let peek = [Arg::At(CURSOR_MSG), Arg::I(0), mv, mv, Arg::I(PM_REMOVE)];
        c.api(a, l, CLASS_PEEK_MESSAGE, &peek)?;
        c.api(a, l, CLASS_GET_CURSOR, &[])?;
        c.api(a, l, CLASS_LOAD_CURSOR, &[Arg::I(0), Arg::I(IDC_IBEAM)])?;
        c.api(a, l, CLASS_LOAD_CURSOR, &[Arg::I(0), Arg::I(IDC_ARROW)])?;
        finish(a, l, 1)
    });
    let mut cpu = card_machine("cursor_first_window_move", None, program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 7);
    assert_eq!(r[0], 1, "GetCursorPos");
    assert_ne!(r[1], 0, "CreateWindowExA");
    assert_eq!(r[2], r[6], "the arrow before the message");
    assert_eq!(r[3], 1, "PeekMessageA finds a WM_MOUSEMOVE");
    let msg = data + CURSOR_MSG;
    assert_eq!(peek(&cpu, msg), r[1], "for the window");
    let (x, y) = (cpu.bus.mouse.x as u32, cpu.bus.mouse.y as u32);
    assert_eq!(peek(&cpu, msg + 12), y << 16 | x, "where the cursor is");
    let point = data + CURSOR_POINT;
    let before = (peek(&cpu, point), peek(&cpu, point + 4));
    assert_eq!(before, (x, y), "where it was before the desktop");
    assert_eq!(r[4], r[5], "the I-beam after it");
    assert_ne!(r[4], r[6]);
}

const USER32_EARLY_SET_CURSOR_POS: (&str, &[&str]) = (
    "USER32.DLL",
    &["CreateWindowExA", "SetCursorPos", "GetCursorPos"],
);
const EARLY_SET_CURSOR_POS: usize = 1;
const EARLY_GET_CURSOR_POS: usize = 2;
/// The POINT GetCursorPos fills after the window shows.
const CURSOR_POINT_AFTER: u32 = 0xF48;

/// SetCursorPos before the program's first window puts the cursor where
/// the desktop then has it: the desktop doesn't take it back to the
/// middle of the screen as it comes, so GetCursorPos gives the place the
/// program set.
#[test]
fn the_desktop_keeps_the_cursor_set_before_it() {
    let mut d = data();
    put(&mut d, CLASS, b"Edit\0");
    let (program, data) = program(&[USER32_EARLY_SET_CURSOR_POS], &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.api(a, l, EARLY_SET_CURSOR_POS, &[Arg::I(100), Arg::I(120)])?;
        c.api(a, l, EARLY_GET_CURSOR_POS, &[Arg::At(CURSOR_POINT)])?;
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_POPUP | WS_VISIBLE),
                Arg::I(0),
                Arg::I(0),
                Arg::I(640),
                Arg::I(480),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        c.api(a, l, EARLY_GET_CURSOR_POS, &[Arg::At(CURSOR_POINT_AFTER)])?;
        finish(a, l, 1)
    });
    let mut cpu = card_machine("cursor_set_before_desktop", None, program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 4);
    assert_eq!(r[0], 1, "SetCursorPos");
    assert_eq!(r[1], 1, "GetCursorPos");
    assert_ne!(r[2], 0, "CreateWindowExA");
    assert_eq!(r[3], 1, "GetCursorPos");
    let point = |at: u32| (peek(&cpu, data + at), peek(&cpu, data + at + 4));
    assert_eq!(point(CURSOR_POINT), (100, 120), "before the desktop");
    assert_eq!(point(CURSOR_POINT_AFTER), (100, 120), "after it");
    assert_eq!((cpu.bus.mouse.x, cpu.bus.mouse.y), (100, 120), "the mouse");
}

const USER32_SET_POS_MOVE: (&str, &[&str]) = (
    "USER32.DLL",
    &["CreateWindowExA", "SetWindowPos", "PeekMessageA"],
);
const SET_POS_SET_WINDOW_POS: usize = 1;
const SET_POS_PEEK_MESSAGE: usize = 2;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const PM_NOREMOVE: u32 = 0;

/// A popup created at the signed boundary gets an empty client area:
/// DefWindowProc sees its wrapped far edges in WM_NCCALCSIZE, just
/// as GetWindowRect does (fixtures/probe-window-position/calc.c).
#[test]
fn creation_uses_signed_screen_edges_to_calculate_the_client() {
    const APIS: (&str, &[&str]) = ("USER32.DLL", &["CreateWindowExA", "GetClientRect"]);
    let mut d = data();
    put(&mut d, CLASS, b"Static\0");
    let (program, data) = program(&[APIS], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let i = Arg::I;
        for (x, y, result, rect) in [
            (10, 20, 0, 0),
            (32767, 32767, 8, 16),
            (32767, 20, 16, 32),
            (10, 32767, 24, 48),
        ] {
            c.api(
                a,
                l,
                CREATE_WINDOW,
                &[
                    i(0),
                    Arg::At(CLASS),
                    i(0),
                    i(WS_POPUP),
                    i(x),
                    i(y),
                    i(200),
                    i(100),
                    i(0),
                    i(0),
                    i(BASE),
                    i(0),
                ],
            )?;
            c.api(a, l, 1, &[Arg::Val(RESULTS + result), Arg::At(SEEN + rect)])?;
        }
        // A child of the first popup, whose origin is (10, 20).
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                i(0),
                Arg::At(CLASS),
                i(0),
                i(0x4000_0000),
                i(32767),
                i(32767),
                i(200),
                i(100),
                Arg::Val(RESULTS),
                i(0),
                i(BASE),
                i(0),
            ],
        )?;
        finish(a, l, 1)
    });
    let mut cpu = machine_98("signed_calc", program);
    run_until(&mut cpu, data, 1);
    assert!(results(&cpu, data, 8).iter().all(|&ok| ok != 0));
    let size = |at: u32| (seen(&cpu, data, at + 2), seen(&cpu, data, at + 3));
    assert_eq!(size(0), (200, 100));
    assert_eq!(size(4), (0, 0));
    assert_eq!(size(8), (0, 100));
    assert_eq!(size(12), (200, 0));

    // Checking only the signed API results would miss a displacement
    // of exactly 65536 pixels in the stored coordinates.
    let child = results(&cpu, data, 9)[8];
    assert_ne!(child, 0);
    let state = rust_dos::win32::user32::user(&mut cpu);
    let client = state.window(child).unwrap().client;
    assert_eq!((client.left, client.top), (32767, 32767));
    assert_eq!((client.width(), client.height()), (200, 100));
    assert_eq!(state.client_origin(child), (32777, 32787));
}

/// Silent Thunder passes the low word of -5 when centering its menu.
/// Windows 98 SE uses signed words for both coordinates, including
/// later moves (fixtures/probe-window-position).
#[test]
fn window_positions_dont_put_silent_thunder_65531_pixels_to_the_right() {
    const APIS: (&str, &[&str]) = (
        "USER32.DLL",
        &[
            "CreateWindowExA",
            "GetWindowRect",
            "SetWindowPos",
            "MoveWindow",
        ],
    );
    let mut d = data();
    put(&mut d, CLASS, b"Static\0");
    let (program, data) = program(&[APIS], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let hwnd = Arg::Val(RESULTS);
        let i = Arg::I;
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                i(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                i(0x00ce_0000),
                i(65531),
                i((-21i32) as u32),
                i(648),
                i(506),
                i(0),
                i(0),
                i(BASE),
                i(0),
            ],
        )?;
        c.api(a, l, 1, &[hwnd, Arg::At(SEEN)])?;
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        for (x, y, extra, offset) in [(75, 47, 0, 16), (65531, 65515, 2, 32), (25, 65515, 0, 48)] {
            c.api(
                a,
                l,
                2,
                &[hwnd, i(0), i(x), i(y), i(648), i(506), i(flags | extra)],
            )?;
            c.api(a, l, 1, &[hwnd, Arg::At(SEEN + offset)])?;
        }
        c.api(a, l, 3, &[hwnd, i(65540), i(65545), i(648), i(506), i(0)])?;
        c.api(a, l, 1, &[hwnd, Arg::At(SEEN + 64)])?;
        c.api(a, l, 3, &[hwnd, i(32767), i(32767), i(200), i(100), i(0)])?;
        c.api(a, l, 1, &[hwnd, Arg::At(SEEN + 80)])?;
        finish(a, l, 1)
    });
    let mut cpu = machine_98("window_positions", program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 12);
    assert_ne!(r[0], 0);
    assert!(r[1..].iter().all(|&ok| ok != 0));
    let pos = |at| (seen(&cpu, data, at) as i32, seen(&cpu, data, at + 1) as i32);
    assert_eq!(pos(0), (-5, -21), "creation");
    assert_eq!(pos(4), (75, 47), "ordinary move");
    assert_eq!(pos(8), (75, 47), "SWP_NOMOVE");
    assert_eq!(pos(12), (25, -21), "SetWindowPos");
    assert_eq!(pos(16), (4, 9), "MoveWindow");
    assert_eq!(pos(20), (32767, 32767), "edge position");
    assert_eq!(pos(22), (-32569, -32669), "signed right and bottom");
}

/// In Windows 98 SE a child's default x is still visible to both
/// creation messages. Its rectangle starts at the parent's origin.
#[test]
fn child_default_position_keeps_the_creation_sentinel() {
    const APIS: (&str, &[&str]) = (
        "USER32.DLL",
        &[
            "CreateWindowExA",
            "RegisterClassA",
            "DefWindowProcA",
            "GetWindowRect",
        ],
    );
    let mut d = data();
    put(&mut d, CLASS + 16, b"ChildPlace\0");
    put32(&mut d, DESC + 16, BASE);
    let (program, data) = program(&[APIS], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let i = Arg::I;
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                i(0),
                Arg::At(CLASS),
                i(0),
                i(WS_POPUP),
                i(40),
                i(50),
                i(400),
                i(300),
                i(0),
                i(0),
                i(BASE),
                i(0),
            ],
        )?;
        // The return address of this call is the window procedure.
        let mut register = a.create_label();
        a.call(register)?;
        for (msg, at) in [(0x81, SEEN), (1, SEEN + 8)] {
            let mut next = a.create_label();
            a.cmp(dword_ptr(esp + 8), msg)?;
            a.jne(next)?;
            a.mov(edx, dword_ptr(esp + 16))?;
            a.mov(eax, dword_ptr(edx + 28))?;
            a.mov(dword_ptr(l.at(at)), eax)?;
            a.mov(eax, dword_ptr(edx + 24))?;
            a.mov(dword_ptr(l.at(at + 4)), eax)?;
            a.set_label(&mut next)?;
        }
        a.jmp(l.import(2))?;
        a.set_label(&mut register)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(DESC + 4)), eax)?;
        a.mov(dword_ptr(l.at(DESC + 36)), l.at(CLASS + 16) as u32)?;
        c.api(a, l, 1, &[Arg::At(DESC)])?;
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                i(0),
                Arg::At(CLASS + 16),
                i(0),
                i(0x4000_0000),
                i(0x8000),
                i(47),
                i(648),
                i(506),
                Arg::Val(RESULTS),
                i(0),
                i(BASE),
                i(0),
            ],
        )?;
        c.api(a, l, 3, &[Arg::Val(RESULTS + 8), Arg::At(SEEN + 16)])?;
        finish(a, l, 1)
    });
    let mut cpu = machine_98("child_default_position", program);
    run_until(&mut cpu, data, 1);
    assert!(results(&cpu, data, 4).iter().all(|&ok| ok != 0));
    let pos = |at| (seen(&cpu, data, at), seen(&cpu, data, at + 1));
    assert_eq!(pos(0), (0x8000_0000, 0), "WM_NCCREATE");
    assert_eq!(pos(2), (0x8000_0000, 0), "WM_CREATE");
    assert_eq!(pos(4), (40, 50), "GetWindowRect");
}

/// SetWindowPos gives the window under the cursor a WM_MOUSEMOVE when the
/// window's place changes, and none when it keeps its place. A program
/// that answers a move by setting its window where it is would otherwise
/// get moves forever.
#[test]
fn set_window_pos_gives_a_mouse_move_only_when_the_window_moves() {
    let mut d = data();
    put(&mut d, CLASS, b"Edit\0");
    let (program, data) = program(&[USER32_SET_POS_MOVE], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let mv = Arg::I(WM_MOUSEMOVE);
        let peek_moves = |flags: u32| [Arg::At(CURSOR_MSG), Arg::I(0), mv, mv, Arg::I(flags)];
        let set_at = |x: u32, y: u32| {
            [
                Arg::Val(RESULTS),
                Arg::I(0),
                Arg::I(x),
                Arg::I(y),
                Arg::I(640),
                Arg::I(480),
                Arg::I(SWP_NOZORDER | SWP_NOACTIVATE),
            ]
        };
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_POPUP | WS_VISIBLE),
                Arg::I(0),
                Arg::I(0),
                Arg::I(640),
                Arg::I(480),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        // The move that showing the window queued.
        c.api(a, l, SET_POS_PEEK_MESSAGE, &peek_moves(PM_REMOVE))?;
        // In place: no move.
        c.api(a, l, SET_POS_SET_WINDOW_POS, &set_at(0, 0))?;
        c.api(a, l, SET_POS_PEEK_MESSAGE, &peek_moves(PM_NOREMOVE))?;
        // Moved, and still under the cursor: a move.
        c.api(a, l, SET_POS_SET_WINDOW_POS, &set_at(50, 60))?;
        c.api(a, l, SET_POS_PEEK_MESSAGE, &peek_moves(PM_REMOVE))?;
        finish(a, l, 1)
    });
    let mut cpu = card_machine("set_window_pos_mouse_move", None, program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 6);
    assert_ne!(r[0], 0, "CreateWindowExA");
    assert_eq!(r[1], 1, "the move the showing queued");
    assert_eq!(r[2], 1, "SetWindowPos in place");
    assert_eq!(r[3], 0, "no move for a window that keeps its place");
    assert_eq!(r[4], 1, "SetWindowPos moved");
    assert_eq!(r[5], 1, "a move for the window that moved");
    assert_eq!(peek(&cpu, data + CURSOR_MSG), r[0], "for the window");
}

/// `card_machine` under Windows 98 SE, whose USER32 has TrackMouseEvent.
fn machine_98(test: &str, program: Vec<u8>) -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_screen").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.bus.configure_voodoo(None);
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.version = WindowsVersion::Win98Se;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

const USER32_TRACK: (&str, &[&str]) = (
    "USER32.DLL",
    &[
        "CreateWindowExA",
        "SetCursorPos",
        "TrackMouseEvent",
        "GetMessageA",
        "PeekMessageA",
        "SystemParametersInfoA",
        "DispatchMessageA",
    ],
);
const KERNEL32_TRACK: (&str, &[&str]) = (
    "KERNEL32.DLL",
    &[
        "GetTickCount",
        "Sleep",
        "LoadLibraryA",
        "GetProcAddress",
        "GetLastError",
    ],
);
const TRACK_SET_CURSOR_POS: usize = 1;
const TRACK_MOUSE_EVENT: usize = 2;
const TRACK_GET_MESSAGE: usize = 3;
const TRACK_PEEK_MESSAGE: usize = 4;
const TRACK_SPI: usize = 5;
const TRACK_DISPATCH_MESSAGE: usize = 6;
const TRACK_GET_TICK_COUNT: usize = 7;
const TRACK_SLEEP: usize = 8;
const TRACK_LOAD_LIBRARY: usize = 9;
const TRACK_GET_PROC_ADDRESS: usize = 10;
const TRACK_GET_LAST_ERROR: usize = 11;
/// The TRACKMOUSEEVENT of the requests, the one of TME_QUERY, the MSG
/// GetMessageA fills and what it returned, what SystemParametersInfoA
/// writes, and names.
const TME: u32 = 0xE00;
const TME_QUERIED: u32 = 0xE20;
const TRACK_MSG: u32 = 0xE40;
const TRACK_GOT: u32 = 0xE5C;
const SPI_VALUE: u32 = 0xE60;
const COMCTL32_NAME: u32 = 0xE80;
const TRACK_NAME: u32 = 0xEA0;
const TME_HOVER: u32 = 1;
const TME_LEAVE: u32 = 2;
const TME_NONCLIENT: u32 = 0x10;
const TME_QUERY: u32 = 0x4000_0000;
const TME_CANCEL: u32 = 0x8000_0000;
const HOVER_DEFAULT: u32 = 0xFFFF_FFFF;
const WM_NCMOUSEHOVER: u32 = 0x2A0;
const WM_MOUSEHOVER: u32 = 0x2A1;
const WM_NCMOUSELEAVE: u32 = 0x2A2;
const WM_MOUSELEAVE: u32 = 0x2A3;
const SPI_GETMOUSEHOVERWIDTH: u32 = 0x62;
const SPI_GETMOUSEHOVERTIME: u32 = 0x66;
const SPI_SETMOUSEHOVERTIME: u32 = 0x67;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const HTCAPTION: u32 = 2;

/// The data of the tracking programs: TME a request of `flags` with the
/// hover time `hover`, its window set by `request`.
fn track_data(flags: u32, hover: u32) -> Vec<u8> {
    let mut d = data();
    for (i, v) in [16, flags, 0, hover].into_iter().enumerate() {
        put32(&mut d, TME + 4 * i as u32, v);
    }
    put32(&mut d, TME_QUERIED, 16);
    put(&mut d, COMCTL32_NAME, b"COMCTL32.DLL\0");
    put(&mut d, TRACK_NAME, b"_TrackMouseEvent\0");
    d
}

/// TrackMouseEvent with TME, for the window CreateWindowExA made, with
/// `flags`.
fn request(c: &mut Calls, a: &mut CodeAssembler, l: &Layout, flags: u32) -> Result<(), IcedError> {
    request_for(c, a, l, 0, flags)
}

/// TrackMouseEvent with TME, for the window in the result `slot`, with
/// `flags`.
fn request_for(
    c: &mut Calls,
    a: &mut CodeAssembler,
    l: &Layout,
    slot: u32,
    flags: u32,
) -> Result<(), IcedError> {
    a.mov(eax, dword_ptr(l.at(RESULTS + 4 * slot)))?;
    a.mov(dword_ptr(l.at(TME + 8)), eax)?;
    a.mov(dword_ptr(l.at(TME + 4)), flags)?;
    c.api(a, l, TRACK_MOUSE_EVENT, &[Arg::At(TME)])
}

/// TrackMouseEvent with TME_QUERY; the flags, window and hover time it
/// gives go to SEEN's slots from `slot` on.
fn query(c: &mut Calls, a: &mut CodeAssembler, l: &Layout, slot: u32) -> Result<(), IcedError> {
    a.mov(dword_ptr(l.at(TME_QUERIED + 4)), TME_QUERY)?;
    c.api(a, l, TRACK_MOUSE_EVENT, &[Arg::At(TME_QUERIED)])?;
    for i in 0..3 {
        see(a, l, TME_QUERIED + 4 + 4 * i, slot + i)?;
    }
    Ok(())
}

/// GetMessageA and DispatchMessageA until `message` comes, as a
/// program's message loop takes and dispatches them: the hover comes
/// from a WM_SYSTIMER that DispatchMessageA runs. GetMessageA's result
/// for `message` goes to the next result.
fn wait_for(
    c: &mut Calls,
    a: &mut CodeAssembler,
    l: &Layout,
    message: u32,
) -> Result<(), IcedError> {
    let mut next = a.create_label();
    a.set_label(&mut next)?;
    push(a, l, &[Arg::At(TRACK_MSG), Arg::I(0), Arg::I(0), Arg::I(0)])?;
    a.call(l.import(TRACK_GET_MESSAGE))?;
    a.mov(dword_ptr(l.at(TRACK_GOT)), eax)?;
    push(a, l, &[Arg::At(TRACK_MSG)])?;
    a.call(l.import(TRACK_DISPATCH_MESSAGE))?;
    a.cmp(dword_ptr(l.at(TRACK_MSG + 4)), message as i32)?;
    a.jne(next)?;
    a.mov(eax, dword_ptr(l.at(TRACK_GOT)))?;
    c.keep(a, l)
}

/// PeekMessageA for `message` alone, taking it.
fn peek_for(
    c: &mut Calls,
    a: &mut CodeAssembler,
    l: &Layout,
    message: u32,
) -> Result<(), IcedError> {
    let m = Arg::I(message);
    let args = [Arg::At(TRACK_MSG), Arg::I(0), m, m, Arg::I(PM_REMOVE)];
    c.api(a, l, TRACK_PEEK_MESSAGE, &args)
}

fn cursor_to(
    c: &mut Calls,
    a: &mut CodeAssembler,
    l: &Layout,
    x: u32,
    y: u32,
) -> Result<(), IcedError> {
    c.api(a, l, TRACK_SET_CURSOR_POS, &[Arg::I(x), Arg::I(y)])
}

/// TrackMouseEvent, as Windows 98's USER32 has it. With the cursor
/// still in the window's client area for the hover time (400 ms by
/// default), the window gets WM_MOUSEHOVER with the keys and the place
/// in the client area, and the hover request ends while the leave one
/// goes on; TME_QUERY gives what is tracked. When the cursor leaves, the
/// window gets WM_MOUSELEAVE and nothing is tracked. A request to track
/// the leaving of a window the cursor isn't on posts WM_MOUSELEAVE at
/// once, and TME_CANCEL ends a request.
#[test]
fn track_mouse_event_posts_hover_and_leave() {
    let d = track_data(0, HOVER_DEFAULT);
    let (program, data) = program(&[USER32_TRACK, KERNEL32_TRACK], &d, |a, l| {
        let mut c = Calls { next: 0 };
        popup_window(&mut c, a, l)?;
        cursor_to(&mut c, a, l, 20, 20)?;
        c.api(a, l, TRACK_GET_TICK_COUNT, &[])?;
        request(&mut c, a, l, TME_HOVER | TME_LEAVE)?;
        query(&mut c, a, l, 0)?;
        wait_for(&mut c, a, l, WM_MOUSEHOVER)?;
        for (i, field) in [8, 12, 16].into_iter().enumerate() {
            see(a, l, TRACK_MSG + field, 3 + i as u32)?;
        }
        query(&mut c, a, l, 6)?;
        cursor_to(&mut c, a, l, 200, 200)?;
        wait_for(&mut c, a, l, WM_MOUSELEAVE)?;
        see(a, l, TRACK_MSG, 9)?;
        query(&mut c, a, l, 10)?;
        // The cursor is off the window.
        request(&mut c, a, l, TME_LEAVE)?;
        peek_for(&mut c, a, l, WM_MOUSELEAVE)?;
        // Back on it: tracked, then canceled.
        cursor_to(&mut c, a, l, 30, 30)?;
        request(&mut c, a, l, TME_LEAVE)?;
        request(&mut c, a, l, TME_CANCEL | TME_LEAVE)?;
        cursor_to(&mut c, a, l, 300, 300)?;
        peek_for(&mut c, a, l, WM_MOUSELEAVE)?;
        finish(a, l, 1)
    });
    let mut cpu = machine_98("track_hover_leave", program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 17);
    let s: Vec<u32> = (0..12).map(|i| seen(&cpu, data, i)).collect();
    let hwnd = r[0];
    assert_ne!(hwnd, 0, "CreateWindowExA");
    assert_eq!(r[3], 1, "TrackMouseEvent");
    assert_eq!(r[4], 1, "TME_QUERY");
    assert_eq!(
        s[0..3],
        [TME_HOVER | TME_LEAVE, hwnd, 400],
        "what is tracked"
    );
    assert_eq!(r[5], 1, "WM_MOUSEHOVER");
    assert_eq!(s[3], 0, "no keys or buttons down");
    assert_eq!(
        s[4],
        20 << 16 | 20,
        "where the cursor is in the client area"
    );
    assert!(
        s[5].wrapping_sub(r[2]) >= 400,
        "after the hover time: {s:?} {r:?}"
    );
    // The hover time only with TME_HOVER, as ReactOS's
    // IntQueryTrackMouseEvent fills it.
    assert_eq!(
        s[6..9],
        [TME_LEAVE, hwnd, 0],
        "the leave tracked after the hover"
    );
    assert_eq!(r[7], 1, "SetCursorPos");
    assert_eq!(r[8], 1, "WM_MOUSELEAVE");
    assert_eq!(s[9], hwnd, "for the window");
    assert_eq!(s[10..12], [0, 0], "nothing tracked after the leave");
    assert_eq!(r[10], 1, "TrackMouseEvent off the window");
    assert_eq!(r[11], 1, "WM_MOUSELEAVE at once");
    assert_eq!(r[13..15], [1, 1], "tracked and canceled");
    assert_eq!(r[16], 0, "no WM_MOUSELEAVE after TME_CANCEL");
}

/// The hover rectangle and time: SPI_SETMOUSEHOVERTIME sets the time
/// HOVER_DEFAULT stands for, and SPI_GETMOUSEHOVERWIDTH gives the 4
/// pixels of the rectangle. A move of a pixel stays in the rectangle and
/// the hover comes at its time; a move out of it starts the time again
/// at the new place.
#[test]
fn the_hover_time_starts_again_when_the_cursor_leaves_its_rectangle() {
    let d = track_data(TME_HOVER, HOVER_DEFAULT);
    let (program, data) = program(&[USER32_TRACK, KERNEL32_TRACK], &d, |a, l| {
        let mut c = Calls { next: 0 };
        popup_window(&mut c, a, l)?;
        let set = [
            Arg::I(SPI_SETMOUSEHOVERTIME),
            Arg::I(100),
            Arg::I(0),
            Arg::I(0),
        ];
        c.api(a, l, TRACK_SPI, &set)?;
        let get = |action| [Arg::I(action), Arg::I(0), Arg::At(SPI_VALUE), Arg::I(0)];
        c.api(a, l, TRACK_SPI, &get(SPI_GETMOUSEHOVERTIME))?;
        see(a, l, SPI_VALUE, 0)?;
        c.api(a, l, TRACK_SPI, &get(SPI_GETMOUSEHOVERWIDTH))?;
        see(a, l, SPI_VALUE, 1)?;
        cursor_to(&mut c, a, l, 20, 20)?;
        c.api(a, l, TRACK_GET_TICK_COUNT, &[])?;
        request(&mut c, a, l, TME_HOVER)?;
        c.api(a, l, TRACK_SLEEP, &[Arg::I(60)])?;
        cursor_to(&mut c, a, l, 21, 21)?;
        wait_for(&mut c, a, l, WM_MOUSEHOVER)?;
        see(a, l, TRACK_MSG + 16, 2)?;
        see(a, l, TRACK_MSG + 12, 3)?;
        c.api(a, l, TRACK_GET_TICK_COUNT, &[])?;
        request(&mut c, a, l, TME_HOVER)?;
        c.api(a, l, TRACK_SLEEP, &[Arg::I(60)])?;
        cursor_to(&mut c, a, l, 30, 30)?;
        wait_for(&mut c, a, l, WM_MOUSEHOVER)?;
        see(a, l, TRACK_MSG + 16, 4)?;
        see(a, l, TRACK_MSG + 12, 5)?;
        finish(a, l, 1)
    });
    let mut cpu = machine_98("track_hover_rectangle", program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 16);
    let s: Vec<u32> = (0..6).map(|i| seen(&cpu, data, i)).collect();
    assert_eq!(r[1..4], [1, 1, 1], "SystemParametersInfoA");
    assert_eq!(s[0..2], [100, 4], "the hover time and width");
    let first = s[2].wrapping_sub(r[5]);
    assert!(
        (100..160).contains(&first),
        "a pixel's move keeps the time: {first}"
    );
    assert_eq!(s[3], 21 << 16 | 21);
    let second = s[4].wrapping_sub(r[10]);
    assert!(second >= 160, "a move out starts it again: {second}");
    assert_eq!(s[5], 30 << 16 | 30);
}

/// TME_NONCLIENT tracks the window's frame and caption: the cursor on
/// the caption hovers with WM_NCMOUSEHOVER, its hit test value and the
/// place on the screen, and the move into the client area gives
/// WM_NCMOUSELEAVE. A request for the client area while the cursor is
/// on the caption gives WM_MOUSELEAVE at once.
#[test]
fn track_mouse_event_tracks_the_non_client_area() {
    let d = track_data(0, 50);
    let (program, data) = program(&[USER32_TRACK, KERNEL32_TRACK], &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_OVERLAPPEDWINDOW | WS_VISIBLE),
                Arg::I(0),
                Arg::I(0),
                Arg::I(200),
                Arg::I(200),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        cursor_to(&mut c, a, l, 100, 10)?;
        request(&mut c, a, l, TME_LEAVE)?;
        peek_for(&mut c, a, l, WM_MOUSELEAVE)?;
        request(&mut c, a, l, TME_NONCLIENT | TME_HOVER | TME_LEAVE)?;
        wait_for(&mut c, a, l, WM_NCMOUSEHOVER)?;
        see(a, l, TRACK_MSG + 8, 0)?;
        see(a, l, TRACK_MSG + 12, 1)?;
        cursor_to(&mut c, a, l, 100, 100)?;
        wait_for(&mut c, a, l, WM_NCMOUSELEAVE)?;
        see(a, l, TRACK_MSG, 2)?;
        finish(a, l, 1)
    });
    let mut cpu = machine_98("track_non_client", program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 8);
    let s: Vec<u32> = (0..3).map(|i| seen(&cpu, data, i)).collect();
    assert_ne!(r[0], 0, "CreateWindowExA");
    assert_eq!(r[2..4], [1, 1], "WM_MOUSELEAVE at once off the client area");
    assert_eq!(r[4..6], [1, 1], "WM_NCMOUSEHOVER");
    assert_eq!(s[0], HTCAPTION, "on the caption");
    assert_eq!(s[1], 10 << 16 | 100, "where the cursor is on the screen");
    assert_eq!(r[7], 1, "WM_NCMOUSELEAVE");
    assert_eq!(s[2], r[0], "for the window");
}

/// The desktop has one request, for the window under the cursor, as
/// ReactOS's IntTrackMouseEvent keeps it with the desktop's spwndTrack: a
/// request for the parent of the child the cursor is on gets the
/// parent's WM_MOUSELEAVE at once and leaves the child's request as it
/// was, and the child gets its WM_MOUSELEAVE when the cursor leaves it.
#[test]
fn a_request_for_a_window_under_another_leaves_the_request_alone() {
    const WS_CHILD: u32 = 0x4000_0000;
    // An edit control for the child: a static one is HTTRANSPARENT, and
    // the cursor would be on the parent.
    const EDIT: u32 = 0xEC0;
    let mut d = track_data(0, 0);
    put(&mut d, EDIT, b"Edit\0");
    let (program, data) = program(&[USER32_TRACK, KERNEL32_TRACK], &d, |a, l| {
        let mut c = Calls { next: 0 };
        popup_window(&mut c, a, l)?;
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(EDIT),
                Arg::At(EDIT),
                Arg::I(WS_CHILD | WS_VISIBLE),
                Arg::I(0),
                Arg::I(0),
                Arg::I(32),
                Arg::I(32),
                Arg::Val(RESULTS),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        cursor_to(&mut c, a, l, 10, 10)?;
        request_for(&mut c, a, l, 1, TME_LEAVE)?;
        request_for(&mut c, a, l, 0, TME_LEAVE)?;
        peek_for(&mut c, a, l, WM_MOUSELEAVE)?;
        see(a, l, TRACK_MSG, 0)?;
        query(&mut c, a, l, 1)?;
        cursor_to(&mut c, a, l, 300, 300)?;
        wait_for(&mut c, a, l, WM_MOUSELEAVE)?;
        see(a, l, TRACK_MSG, 4)?;
        peek_for(&mut c, a, l, WM_MOUSELEAVE)?;
        finish(a, l, 1)
    });
    let mut cpu = machine_98("track_parent_child", program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 10);
    let s: Vec<u32> = (0..5).map(|i| seen(&cpu, data, i)).collect();
    let (parent, child) = (r[0], r[1]);
    assert_ne!(parent, 0, "the parent");
    assert_ne!(child, 0, "the child");
    assert_eq!(r[3..6], [1, 1, 1], "the requests and the parent's leave");
    assert_eq!(s[0], parent, "the parent's leave at once");
    assert_eq!(
        s[1..4],
        [TME_LEAVE, child, 0],
        "the child's request goes on"
    );
    assert_eq!(r[8], 1, "the child's leave");
    assert_eq!(s[4], child, "for the child");
    assert_eq!(r[9], 0, "one leave each");
}

/// TrackMouseEvent fails for a size other than TRACKMOUSEEVENT's with
/// ERROR_INVALID_PARAMETER, and for a flag it doesn't know with
/// ERROR_INVALID_FLAGS, as NT's NtUserTrackMouseEvent does (ReactOS's
/// has the same checks).
#[test]
fn track_mouse_event_checks_its_size_and_flags() {
    const ERROR_INVALID_FLAGS: u32 = 1004;
    const ERROR_INVALID_PARAMETER: u32 = 87;
    let d = track_data(0, 0);
    let (program, data) = program(&[USER32_TRACK, KERNEL32_TRACK], &d, |a, l| {
        let mut c = Calls { next: 0 };
        popup_window(&mut c, a, l)?;
        cursor_to(&mut c, a, l, 10, 10)?;
        request(&mut c, a, l, TME_LEAVE | 0x100)?;
        c.api(a, l, TRACK_GET_LAST_ERROR, &[])?;
        a.mov(dword_ptr(l.at(TME)), 12)?;
        request(&mut c, a, l, TME_LEAVE)?;
        c.api(a, l, TRACK_GET_LAST_ERROR, &[])?;
        finish(a, l, 1)
    });
    let mut cpu = machine_98("track_checks", program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 6);
    assert_eq!(r[2..4], [0, ERROR_INVALID_FLAGS], "an unknown flag");
    assert_eq!(r[4..6], [0, ERROR_INVALID_PARAMETER], "a wrong size");
}

/// COMCTL32's _TrackMouseEvent, which a program finds with
/// GetProcAddress as Black & White does, is USER32's TrackMouseEvent: a
/// request to track the leaving gives WM_MOUSELEAVE when the cursor
/// leaves the window.
#[test]
fn comctl32_track_mouse_event_is_user32s() {
    let d = track_data(TME_LEAVE, 0);
    let (program, data) = program(&[USER32_TRACK, KERNEL32_TRACK], &d, |a, l| {
        let mut c = Calls { next: 0 };
        popup_window(&mut c, a, l)?;
        c.api(a, l, TRACK_LOAD_LIBRARY, &[Arg::At(COMCTL32_NAME)])?;
        let find = [Arg::Val(RESULTS + 4), Arg::At(TRACK_NAME)];
        c.api(a, l, TRACK_GET_PROC_ADDRESS, &find)?;
        cursor_to(&mut c, a, l, 20, 20)?;
        a.mov(eax, dword_ptr(l.at(RESULTS)))?;
        a.mov(dword_ptr(l.at(TME + 8)), eax)?;
        let mut missing = a.create_label();
        a.mov(eax, dword_ptr(l.at(RESULTS + 8)))?;
        a.test(eax, eax)?;
        a.je(missing)?;
        a.push(l.at(TME) as i32)?;
        a.call(eax)?;
        c.keep(a, l)?;
        cursor_to(&mut c, a, l, 300, 300)?;
        wait_for(&mut c, a, l, WM_MOUSELEAVE)?;
        see(a, l, TRACK_MSG, 0)?;
        finish(a, l, 1)?;
        a.set_label(&mut missing)?;
        finish(a, l, 2)
    });
    let mut cpu = machine_98("track_comctl32", program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 7);
    assert_ne!(r[1], 0, "LoadLibraryA");
    assert_ne!(r[2], 0, "GetProcAddress");
    assert_eq!(r[4], 1, "_TrackMouseEvent");
    assert_eq!(r[6], 1, "WM_MOUSELEAVE");
    assert_eq!(seen(&cpu, data, 0), r[0], "for the window");
}

/// A full-screen DirectDraw mode of `w` x `h` at 8 bits, the arrow set
/// as the cursor and the cursor put at (100, 100) (step 1).
fn mode_cursor_program(w: u32, h: u32) -> (Vec<u8>, u32) {
    program(&[USER32_CURSOR, DDRAW], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        c.com(
            a,
            l,
            DD,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)],
        )?;
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &[Arg::I(w), Arg::I(h), Arg::I(8)])?;
        c.api(a, l, LOAD_CURSOR, &[Arg::I(0), Arg::I(IDC_ARROW)])?;
        a.push(eax)?;
        a.call(l.import(SET_CURSOR))?;
        c.keep(a, l)?;
        c.api(a, l, SET_CURSOR_POS, &[Arg::I(100), Arg::I(100)])?;
        finish(a, l, 1)
    })
}

/// `mode_cursor_program(w, h)` run to its step 1 on `board`, the mode
/// set: a Voodoo3 shows it on the card, the others on the VGA.
fn small_mode_machine(test: &str, board: Option<Board>, (w, h): (u32, u32)) -> (Box<Cpu>, u32) {
    let (program, data) = mode_cursor_program(w, h);
    let mut cpu = if board == Some(Board::Voodoo3) {
        machine(test, program)
    } else {
        card_machine(test, board, program)
    };
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 4);
    assert_eq!(r[2..4], [0, 0], "SetCooperativeLevel, SetDisplayMode");
    (cpu, data)
}

/// Over a DirectDraw mode of 320 pixels across, the cursor is in the
/// mode's pixels, as large as they show: the arrow's inside, one pixel
/// right of the tip and two down, covers that pixel of the mode on the
/// frame, however much larger the frame shows it.
fn the_cursor_shows_in_a_small_mode(test: &str, board: Option<Board>, (w, h): (u32, u32)) {
    let (cpu, data) = small_mode_machine(test, board, (w, h));
    let r = results(&cpu, data, 7);
    assert_ne!(r[4], 0, "LoadCursorA(IDC_ARROW)");
    assert_eq!(r[6], 1, "SetCursorPos");
    let (frame_w, frame_h) = video::frame_size(&cpu.bus);
    let (sx, sy) = ((frame_w / w) as usize, (frame_h / h) as usize);
    let inside = (101 * sx, 102 * sy);
    let corners = [inside, (inside.0 + sx - 1, inside.1 + sy - 1)];
    for (i, pixel) in with_cursors(&cpu, &corners).into_iter().enumerate() {
        assert_eq!(pixel, [0xFF, 0xFF, 0xFF], "the arrow's inside, corner {i}");
    }
    let beside = with_cursors(&cpu, &[(120 * sx, 102 * sy)])[0];
    assert_ne!(beside, [0xFF, 0xFF, 0xFF], "beside the arrow");
}

/// The VESA kind shows 320x240 at twice its size both ways.
#[test]
fn the_cursor_shows_in_a_320_by_240_vesa_mode() {
    the_cursor_shows_in_a_small_mode("cursor_vesa_320", None, (320, 240));
}

/// A Voodoo3 shows 320x200 at twice its size both ways: its lines
/// doubled, and its pixels at half the pixel clock.
#[test]
fn the_cursor_shows_in_a_320_by_200_voodoo3_mode() {
    the_cursor_shows_in_a_small_mode("cursor_voodoo3_320", Some(Board::Voodoo3), (320, 200));
}

/// Over a DirectDraw mode of 320 pixels across, the host's pointer
/// spans the mode's pixels, whatever size the frame shows them at: the
/// middle of the picture is the middle of the screen, its bottom-right
/// corner the screen's, and a captured mouse moves the cursor as far as
/// the picture moves under it.
fn the_pointer_spans_a_small_mode(test: &str, board: Option<Board>, (w, h): (u32, u32)) {
    let (cpu, _) = small_mode_machine(test, board, (w, h));
    let (frame_w, frame_h) = video::frame_size(&cpu.bus);
    let frame = Frame::new(frame_w, frame_h);
    let (fw, fh) = (frame_w as i32, frame_h as i32);
    let (w, h) = (w as i32, h as i32);
    let to_mouse = |at| video::overlay::frame_to_mouse(&cpu.bus, &frame, at);
    assert_eq!(to_mouse((fw / 2, fh / 2)), (w / 2, h / 2), "the middle");
    assert_eq!(
        to_mouse((fw - 1, fh - 1)),
        (w - 1, h - 1),
        "the bottom-right corner"
    );
    let (sx, sy) = ((frame_w / w as u32) as f64, (frame_h / h as u32) as f64);
    let motion = video::overlay::frame_motion_to_mouse(&cpu.bus, &frame, (sx * 10.0, sy * 10.0));
    assert_eq!(motion, (10.0, 10.0), "ten of the mode's pixels");
}

#[test]
fn the_pointer_spans_a_320_by_240_vesa_mode() {
    the_pointer_spans_a_small_mode("pointer_vesa_320", None, (320, 240));
}

#[test]
fn the_pointer_spans_a_320_by_200_voodoo3_mode() {
    the_pointer_spans_a_small_mode("pointer_voodoo3_320", Some(Board::Voodoo3), (320, 200));
}

const DESKTOP_CURSOR_USER32: (&str, &[&str]) = ("USER32.DLL", &["CreateWindowExA", "GetCursorPos"]);
const DESKTOP_CURSOR_DDRAW: (&str, &[&str]) = ("DDRAW.DLL", &["DirectDrawCreate"]);
const DESKTOP_CURSOR_POINTS: u32 = 0x800;

/// GetCursorPos before any window, optionally a full-screen DirectDraw
/// mode set first, then the first window (which starts the desktop),
/// then GetCursorPos again. The points are at DESKTOP_CURSOR_POINTS.
fn desktop_cursor_program(directdraw: bool) -> (Vec<u8>, u32) {
    let d = data();
    program(&[DESKTOP_CURSOR_USER32, DESKTOP_CURSOR_DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let point = |k: u32| Arg::At(DESKTOP_CURSOR_POINTS + 8 * k);
        c.api(a, l, 1, &[point(0)])?;
        if directdraw {
            c.api(a, l, 2, &[Arg::I(0), Arg::At(DD), Arg::I(0)])?;
            c.com(
                a,
                l,
                DD,
                DD_SET_DISPLAY_MODE,
                &[Arg::I(640), Arg::I(480), Arg::I(16)],
            )?;
        }
        c.api(
            a,
            l,
            0,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(WS_POPUP | WS_VISIBLE),
                Arg::I(0),
                Arg::I(0),
                Arg::I(320),
                Arg::I(240),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        c.api(a, l, 1, &[point(1)])?;
        finish(a, l, 1)
    })
}

/// The cursor GetCursorPos gave before the desktop and after it started,
/// with the host's pointer at (50, 40) when the program starts.
fn desktop_cursor_before_and_after(test: &str, directdraw: bool) -> ((i32, i32), (i32, i32)) {
    let (program, data) = desktop_cursor_program(directdraw);
    let mut cpu = machine(test, program);
    cpu.bus.mouse.warp(50, 40);
    run_until(&mut cpu, data, 1);
    let at = |k: u32| {
        (
            peek(&cpu, data + DESKTOP_CURSOR_POINTS + 8 * k) as i32,
            peek(&cpu, data + DESKTOP_CURSOR_POINTS + 8 * k + 4) as i32,
        )
    };
    (at(0), at(1))
}

#[test]
fn the_desktop_starts_the_cursor_where_user_had_it() {
    let (_, after) = desktop_cursor_before_and_after("cursor-desktop", false);
    assert_eq!(after, (320, 240));
}

#[test]
fn under_directdraw_the_desktop_keeps_the_host_pointer() {
    let (_, after) = desktop_cursor_before_and_after("cursor-directdraw", true);
    assert_eq!(after, (50, 40));
}

// The ToadForce (`rust_dos::toadforce`): the screen in the card's own
// modes, set through its registers, and DirectDraw's fills and copies
// in its memory done by its commands.

/// A ToadForce's register.
fn toad(cpu: &Cpu, register: u32) -> u32 {
    cpu.bus.toadforce_register(register)
}

/// The mode a ToadForce shows: whether it shows one, its width, height,
/// format, bytes a row and refresh rate.
fn toad_mode(cpu: &Cpu) -> (u32, u32, u32, u32, u32, u32) {
    (
        toad(cpu, toad_regs::MODE_ENABLE),
        toad(cpu, toad_regs::MODE_WIDTH),
        toad(cpu, toad_regs::MODE_HEIGHT),
        toad(cpu, toad_regs::MODE_FORMAT),
        toad(cpu, toad_regs::MODE_PITCH),
        toad(cpu, toad_regs::MODE_REFRESH),
    )
}

/// The word of video memory at byte `at`.
fn vram_word(cpu: &Cpu, at: u32) -> u16 {
    let v = &cpu.bus.vbe.vram[at as usize..];
    u16::from_le_bytes([v[0], v[1]])
}

#[test]
fn the_desktop_is_32_bits_in_a_toadforce_mode() {
    let (program, data) = desktop_program();
    let mut cpu = vesa_machine("desktop_toadforce", Adapter::ToadForce, program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 8);
    assert_eq!(r[1], 0, "DirectDrawCreate");
    assert_eq!(r[3], 32, "GetDeviceCaps(BITSPIXEL)");
    assert_eq!(r[6], 0x0012_3456, "GetPixel");
    assert_eq!(r[7], 0, "GetDisplayMode");
    // The card's own mode, X8R8G8B8 at 60 Hz, from the start of its
    // 64 MB.
    assert_eq!(toad_mode(&cpu), (1, 640, 480, 3, 2560, 60));
    assert_eq!(toad(&cpu, toad_regs::MODE_START), 0);
    assert_eq!(toad(&cpu, toad_regs::MEMORY), 64 << 20);
    assert_eq!(cpu.bus.vbe.vram.len(), 64 << 20);
    assert_eq!(toad(&cpu, toad_regs::ERROR), 0);
    let at = 200 * 2560 + 300 * 4;
    assert_eq!(
        cpu.bus.vbe.vram[at..at + 8],
        [0, 0, 0xFF, 0, 0x12, 0x34, 0x56, 0]
    );
    assert_eq!(shown(&mut cpu, 300, 200), [0xFF, 0, 0]);
    let mode = |o: u32| peek(&cpu, data + MODE + o);
    assert_eq!((mode(0x0C), mode(0x08), mode(0x10)), (640, 480, 2560));
    assert_eq!(mode(0x48 + 12), 32);
}

#[test]
fn a_full_screen_mode_flips_in_a_toadforces_memory_and_the_desktop_comes_back() {
    let (program, data) = fullscreen_program();
    let mut cpu = vesa_machine("fullscreen_toadforce", Adapter::ToadForce, program);
    run_until(&mut cpu, data, 1);
    assert_eq!(toad_mode(&cpu), (1, 640, 480, 3, 2560, 60));
    let before = cpu.bus.vbe.vram[..640 * 480 * 4].to_vec();
    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 2);
    assert_eq!(results(&cpu, data, 9)[1..], [0; 8]);
    // R5G6B5, and the flip showed the back buffer, which was after the
    // screen's 614400 bytes.
    assert_eq!(toad_mode(&cpu), (1, 640, 480, 2, 1280, 60));
    let start = toad(&cpu, toad_regs::MODE_START);
    assert_eq!(start, 640 * 480 * 2);
    assert_eq!(seen(&cpu, data, 1), 1280);
    assert_eq!(vram_word(&cpu, start), 0xF800);
    assert_eq!(vram_word(&cpu, start + 2), 0x07E0);
    assert_eq!(vram_word(&cpu, start + 1280), 0x001F);
    // The display takes the new start at its next retrace.
    next_retrace(&mut cpu);
    assert_eq!(shown(&mut cpu, 0, 0), [0xFF, 0, 0]);
    assert_eq!(shown(&mut cpu, 1, 0), [0, 0xFF, 0]);
    assert_eq!(shown(&mut cpu, 0, 1), [0, 0, 0xFF]);
    // The pointer Lock gave is in the program's view of card memory,
    // which is the card's BAR 1.
    let pointer = seen(&cpu, data, 0);
    let card = cpu.bus.toadforce.as_ref().unwrap();
    let bar1 = card.pci.window(toad_pci::Bar::Memory).unwrap().0;
    assert_eq!(physical(&cpu, pointer) as u32, bar1 + start);
    assert_eq!(toad(&cpu, toad_regs::ERROR), 0);

    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 3);
    assert_eq!(results(&cpu, data, 11)[9..], [0; 2]);
    // The desktop's mode again, from the start of memory, repainted,
    // the window over all of it (as on the other adapters): the
    // background it showed before, as it never paints, shows nowhere.
    assert_eq!(toad_mode(&cpu), (1, 640, 480, 3, 2560, 60));
    assert_eq!(toad(&cpu, toad_regs::MODE_START), 0);
    let after = &cpu.bus.vbe.vram[..640 * 480 * 4];
    let pixel = |b: &[u8], x: usize, y: usize| b[(y * 640 + x) * 4..][..4].to_vec();
    let background = pixel(&before, 639, 479);
    assert_eq!(pixel(&before, 0, 0), background, "the window showed it");
    for (x, y) in [(0, 0), (319, 239), (639, 479)] {
        assert_ne!(pixel(after, x, y), background, "covered at {x},{y}");
    }
    assert_eq!(toad(&cpu, toad_regs::ERROR), 0);
}

/// Blits from system memory, which the card has no part in, come out as
/// on the other adapters.
#[test]
fn keyed_blits_into_a_toadforces_memory_keep_what_the_keys_say() {
    let (program, data) = keyed_blit_program(false);
    let mut cpu = vesa_machine("keyed_blit_toadforce", Adapter::ToadForce, program);
    keyed_blits_keep_what_the_keys_say(&mut cpu, data, 19);
    assert_eq!(toad(&cpu, toad_regs::ERROR), 0);
    // The card copied the three blits of the source's own size from the
    // surface in system memory, out of a block of its memory the
    // driver wrote them to: through the key, as it is, and the middle
    // columns through the key. The stretched ones and the one through
    // a destination key are the processor's.
    let card = cpu.bus.toadforce.as_ref().unwrap();
    assert_eq!(card.counts().blt, 3);
}

/// The pixels a texture streamed through system memory has at each of
/// its three uploads (`streamed_program`).
const STREAMED: [u16; 3] = [0x1111, 0x2222, 0x3333];

/// Full screen at 640x480x16 with a back buffer, filled, and a 16-bit
/// surface of 4x2 in system memory; a Lock and Unlock of the back
/// buffer (step 1). Then a texture streamed as Nocturne streams its
/// own: three times over, the system memory surface locked, written
/// whole with the next of `STREAMED`, unlocked, and blitted to the back
/// buffer at (10 + 20 i, 10) (step 2).
fn streamed_program() -> (Vec<u8>, u32) {
    let mut d = data();
    put32(&mut d, LOCKED, 108);
    desc(
        &mut d,
        DESC,
        DDSD_CAPS | DDSD_BACKBUFFERCOUNT,
        DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX,
        0,
        0,
        1,
    );
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    desc(
        &mut d,
        SYSDESC,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT,
        DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY,
        4,
        2,
        0,
    );
    let pf = SYSDESC + 0x48;
    for (i, v) in [32, 0x40, 0, 16, 0xF800, 0x07E0, 0x001F].iter().enumerate() {
        put32(&mut d, pf + 4 * i as u32, *v);
    }
    put32(&mut d, LOCK2, 108);
    put32(&mut d, FX, 100);
    put32(&mut d, FX + 0x50, FILL as u32);
    for i in 0..3 {
        let r = [10 + 20 * i, 10, 14 + 20 * i, 12];
        for (j, v) in r.iter().enumerate() {
            put32(&mut d, BLT_RECTS + 16 * i + 4 * j as u32, *v);
        }
    }
    program(&[USER32, GDI32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        c.com(
            a,
            l,
            DD,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_SET_DISPLAY_MODE,
            &[Arg::I(640), Arg::I(480), Arg::I(16)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(DESC), Arg::At(FRONT), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            FRONT,
            S_GET_ATTACHED_SURFACE,
            &[Arg::At(CAPS), Arg::At(BACK)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(SYSDESC), Arg::At(SYS), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            BACK,
            S_BLT,
            &[
                Arg::I(0),
                Arg::I(0),
                Arg::I(0),
                Arg::I(DDBLT_COLORFILL | DDBLT_WAIT),
                Arg::At(FX),
            ],
        )?;
        // A lock of the back buffer has the fill done.
        c.com(
            a,
            l,
            BACK,
            S_LOCK,
            &[Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)],
        )?;
        c.com(a, l, BACK, S_UNLOCK, &[Arg::I(0)])?;
        wait(a, l, 1)?;
        for (i, &pixel) in STREAMED.iter().enumerate() {
            c.com(
                a,
                l,
                SYS,
                S_LOCK,
                &[Arg::I(0), Arg::At(LOCK2), Arg::I(1), Arg::I(0)],
            )?;
            a.mov(edi, dword_ptr(l.at(LOCK2 + 0x24)))?;
            for x in 0..4 {
                a.mov(word_ptr(edi + 2 * x), pixel as u32)?;
            }
            a.add(edi, dword_ptr(l.at(LOCK2 + 0x10)))?;
            for x in 0..4 {
                a.mov(word_ptr(edi + 2 * x), pixel as u32)?;
            }
            c.com(a, l, SYS, S_UNLOCK, &[Arg::I(0)])?;
            c.com(
                a,
                l,
                BACK,
                S_BLT,
                &[
                    Arg::At(BLT_RECTS + 16 * i as u32),
                    Arg::Val(SYS),
                    Arg::I(0),
                    Arg::I(DDBLT_WAIT),
                    Arg::I(0),
                ],
            )?;
        }
        finish(a, l, 2)
    })
}

/// A ToadForce's commands read and draw its own memory only, so a lock
/// of a surface in system memory has nothing to wait for: the copies of
/// a texture streamed through one wait in the queue behind each other,
/// each from a block of card memory of its own, and each copies the
/// pixels the surface had at its blit.
#[test]
fn a_texture_streamed_through_system_memory_waits_in_a_toadforces_queue() {
    let (program, data) = streamed_program();
    let mut cpu = vesa_machine("streamed_toadforce", Adapter::ToadForce, program);
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 10);
    assert!(r[1..].iter().all(|&v| v == 0), "{r:X?}");
    let runs = |cpu: &Cpu| cpu.bus.toadforce.as_ref().unwrap().queue_runs();
    let before = runs(&cpu);
    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 2);
    let r = results(&cpu, data, 19);
    assert!(r[10..].iter().all(|&v| v == 0), "{r:X?}");
    // Nothing ran the queue: the three copies wait in it.
    assert_eq!(runs(&cpu), before);
    assert!(cpu.bus.toadforce_queued());
    let card = cpu.bus.toadforce.as_ref().unwrap();
    let blts = card.counts().blt;
    cpu.bus.toadforce_flush();
    assert_eq!(cpu.bus.toadforce.as_ref().unwrap().counts().blt, blts + 3);
    assert_eq!(toad(&cpu, toad_regs::ERROR), 0);
    // The back buffer is the one not shown.
    let back = if cpu.bus.vbe.start == 0 {
        640 * 480 * 2
    } else {
        0
    };
    let pixel = |x: u32, y: u32| vram_word(&cpu, back + (y * 640 + x) * 2);
    for (i, &value) in STREAMED.iter().enumerate() {
        let x = 10 + 20 * i as u32;
        for (across, down) in [(0, 0), (3, 0), (0, 1), (3, 1)] {
            let at = (x + across, 10 + down);
            assert_eq!(pixel(at.0, at.1), value, "copy {i} at {at:?}");
        }
        assert_eq!(pixel(x + 4, 10), FILL);
        assert_eq!(pixel(x, 12), FILL);
    }
}

// The data of the program that blits inside video memory.
const VID_FX_FILL: u32 = 0xE00;
const VID_FX_GREEN: u32 = 0xE70;
const VID_FX_MAGENTA: u32 = 0xEE0;
const VID_RECTS: u32 = 0xF50;
const GREEN: u16 = 0x07E0;
const DDBLTFAST_SRCCOLORKEY: u32 = 1;
const DDBLTFAST_WAIT: u32 = 0x10;

/// Full screen at 640x480x16 with a flip chain and a surface of 64x32
/// in video memory (step 1). Then fills and copies between them, none
/// stretched: the back buffer filled, the small surface magenta with a
/// green box, copied to the back buffer whole, through its key twice,
/// and a part of the back buffer copied over itself; then a flip
/// (step 2).
fn vidmem_blit_program() -> (Vec<u8>, u32) {
    let mut d = data();
    desc(
        &mut d,
        DESC,
        DDSD_CAPS | DDSD_BACKBUFFERCOUNT,
        DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX,
        0,
        0,
        1,
    );
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    desc(
        &mut d,
        SYSDESC,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT,
        DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY,
        64,
        32,
        0,
    );
    for (fx, colour) in [
        (VID_FX_FILL, FILL),
        (VID_FX_GREEN, GREEN),
        (VID_FX_MAGENTA, MAGENTA),
    ] {
        put32(&mut d, fx, 100);
        put32(&mut d, fx + 0x50, colour as u32);
    }
    put32(&mut d, KEY, MAGENTA as u32);
    put32(&mut d, KEY + 4, MAGENTA as u32);
    let rects = [
        [8, 8, 24, 16],        // the green box in the small surface
        [400, 100, 464, 132],  // where Blt puts it through its key
        [110, 60, 174, 92],    // the back buffer's copy over itself: to
        [100, 50, 164, 82],    // and from
    ];
    for (i, r) in rects.iter().enumerate() {
        for (j, v) in r.iter().enumerate() {
            put32(&mut d, VID_RECTS + 16 * i as u32 + 4 * j as u32, *v);
        }
    }
    program(&[USER32, GDI32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        c.com(
            a,
            l,
            DD,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_SET_DISPLAY_MODE,
            &[Arg::I(640), Arg::I(480), Arg::I(16)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(DESC), Arg::At(FRONT), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            FRONT,
            S_GET_ATTACHED_SURFACE,
            &[Arg::At(CAPS), Arg::At(BACK)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(SYSDESC), Arg::At(SYS), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            SYS,
            S_SET_COLOR_KEY,
            &[Arg::I(DDCKEY_SRCBLT), Arg::At(KEY)],
        )?;
        wait(a, l, 1)?;
        let fill = |c: &mut Calls, a: &mut CodeAssembler, to: u32, rect: Arg, fx: u32| {
            let flags = Arg::I(DDBLT_COLORFILL | DDBLT_WAIT);
            c.com(
                a,
                l,
                to,
                S_BLT,
                &[rect, Arg::I(0), Arg::I(0), flags, Arg::At(fx)],
            )
        };
        fill(&mut c, a, BACK, Arg::I(0), VID_FX_FILL)?;
        fill(&mut c, a, SYS, Arg::I(0), VID_FX_MAGENTA)?;
        fill(&mut c, a, SYS, Arg::At(VID_RECTS), VID_FX_GREEN)?;
        for (x, y, flags) in [(100, 50, 0), (300, 200, DDBLTFAST_SRCCOLORKEY)] {
            c.com(
                a,
                l,
                BACK,
                S_BLT_FAST,
                &[
                    Arg::I(x),
                    Arg::I(y),
                    Arg::Val(SYS),
                    Arg::I(0),
                    Arg::I(flags | DDBLTFAST_WAIT),
                ],
            )?;
        }
        c.com(
            a,
            l,
            BACK,
            S_BLT,
            &[
                Arg::At(VID_RECTS + 16),
                Arg::Val(SYS),
                Arg::I(0),
                Arg::I(DDBLT_KEYSRC | DDBLT_WAIT),
                Arg::I(0),
            ],
        )?;
        c.com(
            a,
            l,
            BACK,
            S_BLT,
            &[
                Arg::At(VID_RECTS + 32),
                Arg::Val(BACK),
                Arg::At(VID_RECTS + 48),
                Arg::I(DDBLT_WAIT),
                Arg::I(0),
            ],
        )?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(1)])?;
        finish(a, l, 2)
    })
}

/// The program's picture on `adapter`: the bytes of the surface shown
/// after its flip, and how many `FILL` and `BLT` commands a ToadForce
/// carried out for its blits.
fn vidmem_blits(test: &str, adapter: Adapter) -> (Vec<u8>, u64) {
    let (program, data) = vidmem_blit_program();
    let mut cpu = vesa_machine(test, adapter, program);
    let drawn = |cpu: &Cpu| cpu.bus.toadforce.as_ref().map_or(0, |c| c.drawn());
    run_until(&mut cpu, data, 1);
    let r = results(&cpu, data, 8);
    assert!(r[1..].iter().all(|&v| v == 0), "{r:X?}");
    let before = drawn(&cpu);
    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 2);
    let r = results(&cpu, data, 16);
    assert!(r[8..].iter().all(|&v| v == 0), "{r:X?}");
    let start = cpu.bus.vbe.start as usize;
    assert_eq!(start, 640 * 480 * 2, "the back buffer shows");
    let picture = cpu.bus.vbe.vram[start..start + 640 * 480 * 2].to_vec();
    if adapter == Adapter::ToadForce {
        assert_eq!(toad(&cpu, toad_regs::ERROR), 0);
        assert_eq!(toad(&cpu, toad_regs::MODE_START), start as u32);
    }
    (picture, drawn(&cpu) - before)
}

#[test]
fn a_toadforce_fills_and_copies_in_its_memory_as_directdraw_does() {
    let (picture, drawn) = vidmem_blits("vidmem_blit_toadforce", Adapter::ToadForce);
    // Three fills and four copies, each one command of the card's.
    assert_eq!(drawn, 7);
    let pixel = |x: usize, y: usize| {
        let at = (y * 640 + x) * 2;
        u16::from_le_bytes([picture[at], picture[at + 1]])
    };
    assert_eq!(pixel(0, 0), FILL);
    assert_eq!(pixel(639, 479), FILL);
    // Copied whole at (100, 50), then (100, 50)-(164, 82) of that over
    // itself 10 across and down.
    assert_eq!(pixel(100, 50), MAGENTA);
    assert_eq!(pixel(108, 58), GREEN);
    assert_eq!(pixel(109, 59), GREEN);
    assert_eq!(pixel(110, 60), MAGENTA);
    assert_eq!(pixel(118, 68), GREEN);
    assert_eq!(pixel(133, 75), GREEN);
    assert_eq!(pixel(134, 76), MAGENTA);
    assert_eq!(pixel(173, 91), MAGENTA);
    assert_eq!(pixel(174, 92), FILL);
    // Through the key, only the green box came.
    for (x, y) in [(300, 200), (400, 100)] {
        assert_eq!(pixel(x, y), FILL);
        assert_eq!(pixel(x + 7, y + 8), FILL);
        assert_eq!(pixel(x + 8, y + 8), GREEN);
        assert_eq!(pixel(x + 23, y + 15), GREEN);
        assert_eq!(pixel(x + 24, y + 15), FILL);
        assert_eq!(pixel(x + 23, y + 16), FILL);
    }
    // The Super VGA, where DirectDraw's own code drew it all, has the
    // same picture.
    let (svga, none) = vidmem_blits("vidmem_blit_svga", Adapter::Svga);
    assert_eq!(none, 0);
    assert!(picture == svga, "the pictures differ");
}

/// Other modes on a ToadForce: 320x200 at 8 bits, its colours in the
/// card's palette, then 800x600 at 32.
#[test]
fn eight_and_32_bit_modes_are_a_toadforces() {
    let (program, data) = modes_program();
    let mut cpu = vesa_machine("modes_toadforce", Adapter::ToadForce, program);
    run_until(&mut cpu, data, 1);
    assert_eq!(results(&cpu, data, 9)[1..], [0; 8]);
    assert_eq!(toad_mode(&cpu), (1, 320, 200, 1, 320, 60));
    assert_eq!(toad(&cpu, toad_regs::PALETTE + 4 * 7), 0x07_40F8);
    assert_eq!(toad(&cpu, toad_regs::PALETTE + 4 * 200), 0xC8_4037);
    // The display shows a mode this narrow with each pixel doubled.
    assert_eq!(video::frame_size(&cpu.bus), (640, 400));
    for (x, y) in [(10, 0), (11, 0), (10, 1), (11, 1)] {
        assert_eq!(shown(&mut cpu, x, y), [7, 0x40, 0xF8], "({x}, {y})");
    }
    assert_eq!(shown(&mut cpu, 9, 0), [0, 0x40, 0xFF]);
    assert_eq!(shown(&mut cpu, 12, 0), [0, 0x40, 0xFF]);
    // The card's timing is the machine's: 200 lines and 13 of blank,
    // 60 times a second.
    let timing = cpu.bus.vga.timing();
    assert_eq!((timing.display, timing.total), (200, 213));
    assert!((timing.hz() - 60.0).abs() < 0.1, "{}", timing.hz());

    go_on(&mut cpu, data);
    run_until(&mut cpu, data, 2);
    assert_eq!(results(&cpu, data, 10)[9], 0);
    assert_eq!(toad_mode(&cpu), (1, 800, 600, 3, 3200, 60));
    let timing = cpu.bus.vga.timing();
    assert_eq!(timing.display, 600);
    assert!((timing.hz() - 60.0).abs() < 0.1, "{}", timing.hz());
    assert_eq!(toad(&cpu, toad_regs::ERROR), 0);
}
