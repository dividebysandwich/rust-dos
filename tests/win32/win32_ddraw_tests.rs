//! The built-in Windows' DirectDraw (DDRAW.DLL): Win32 programs that set
//! a display mode and draw on surfaces, in full screen and in a window on
//! the desktop. The programs are PE files made with rust-dos-pe's
//! builder, their code assembled with iced, as in win32_tests.rs. Each
//! leaves its results in its data and spins, and the test looks at them
//! and at the display while the program is still there.

use iced_x86::code_asm::*;
use rust_dos::config::{DesktopSize, WindowsVersion};
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, run_batch};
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

/// A program importing `imports`, with `data` and the code `f` makes,
/// and where its data is.
fn program(
    imports: &[(&str, &[&str])],
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> (Vec<u8>, u32) {
    let mut b = Builder::exe(BASE);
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

/// A machine with the built-in Windows on and `program` loaded from the
/// shell as T.EXE.
fn machine(test: &str, program: Vec<u8>) -> Box<Cpu> {
    machine_made(test, program, Cpu::new)
}

/// `machine` on the machine that `make` makes for its folder.
fn machine_made(
    test: &str,
    program: Vec<u8>,
    make: impl FnOnce(PathBuf) -> Box<Cpu>,
) -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_ddraw").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = make(base);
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

/// The program's dword at `lin`, through its page tables.
fn peek(cpu: &Cpu, lin: u32) -> u32 {
    let pde = cpu
        .bus
        .read_32((cpu.cr3 & !0xFFF) as usize + 4 * (lin >> 22) as usize);
    assert!(pde & 1 != 0, "no page table for {lin:X}");
    let pte = cpu
        .bus
        .read_32((pde & !0xFFF) as usize + 4 * ((lin >> 12) & 0x3FF) as usize);
    // A committed page the program hasn't touched is in the page file,
    // all zeros: not present, bit 7 set and no place there.
    if pte & 1 == 0 && pte & 0x80 != 0 && pte >> 12 == 0 {
        return 0;
    }
    assert!(pte & 1 != 0, "no page at {lin:X}");
    cpu.bus
        .read_32((pte & !0xFFF) as usize + (lin & 0xFFF) as usize)
}

/// Run the program until it says it is done (DONE in its data), with
/// its results there.
fn run_until_done(cpu: &mut Cpu, layout_data: u32) {
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(cpu, &mut NoHook, false);
        // The program's memory is there while its code runs, with paging.
        let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
        if paged && peek(cpu, layout_data + DONE) == 1 {
            return;
        }
    }
    panic!(
        "the program didn't finish: {:?}, at {:X}",
        printed(cpu),
        cpu.eip()
    );
}

// The data's layout.

const HWND: u32 = 0x00;
const DD: u32 = 0x04;
const FRONT: u32 = 0x08;
const BACK: u32 = 0x0C;
const PALETTE: u32 = 0x10;
const CLIPPER: u32 = 0x14;
const OFFSCREEN: u32 = 0x18;
const SOURCE: u32 = 0x1C;
/// FRONT's other interface, from QueryInterface.
const QUERIED: u32 = 0x20;
/// The HRESULTs of the calls, in order.
const RESULTS: u32 = 0x40;
const DONE: u32 = 0xC0;
const DESC: u32 = 0x100;
const CAPS: u32 = 0x180;
const LOCKED: u32 = 0x200;
const FX: u32 = 0x280;
const RECT: u32 = 0x300;
const KEY: u32 = 0x310;
const CLASS: u32 = 0x320;
const ENTRIES: u32 = 0x400;
const PIXELS: u32 = 0x800;
/// Where the polling program counts its calls of Flip (or of
/// GetFlipStatus), keeps the first one's result and the last one's, and
/// has GetScanLine put the line.
const POLLS: u32 = 0x880;
const LAST: u32 = 0x884;
const LINE: u32 = 0x888;
const FIRST: u32 = 0x88C;
/// Where GetDC puts the surface's DC.
const SURFACE_DC: u32 = 0x890;
const DATA_SIZE: usize = 0x900;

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

/// The end of a program: DONE set, and it spins, its memory there to
/// look at.
fn finish(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    a.mov(dword_ptr(l.at(DONE)), 1)?;
    let mut again = a.create_label();
    a.set_label(&mut again)?;
    a.jmp(again)
}

/// The results of the first `n` calls, read from the program's data.
fn results(cpu: &mut Cpu, data: u32, n: u32) -> Vec<u32> {
    (0..n).map(|i| peek(cpu, data + RESULTS + 4 * i)).collect()
}

// Methods' places in their vtables.
const DD_CREATE_PALETTE: u32 = 5;
const DD_CREATE_SURFACE: u32 = 6;
const DD_GET_SCAN_LINE: u32 = 16;
const DD_SET_COOPERATIVE_LEVEL: u32 = 20;
const DD_SET_DISPLAY_MODE: u32 = 21;
const DD_WAIT_FOR_VERTICAL_BLANK: u32 = 22;
const S_QUERY_INTERFACE: u32 = 0;
const S_ADD_ATTACHED_SURFACE: u32 = 3;
const S_BLT: u32 = 5;
const S_DELETE_ATTACHED_SURFACE: u32 = 8;
const S_FLIP: u32 = 11;
const S_GET_ATTACHED_SURFACE: u32 = 12;
const S_GET_CAPS: u32 = 14;
const S_GET_DC: u32 = 17;
const S_GET_FLIP_STATUS: u32 = 18;
const S_LOCK: u32 = 25;
const S_RELEASE_DC: u32 = 26;
const S_SET_CLIPPER: u32 = 28;
const S_SET_COLOR_KEY: u32 = 29;
const S_SET_PALETTE: u32 = 31;
const S_UNLOCK: u32 = 32;
const PAL_SET_ENTRIES: u32 = 6;
const CLIP_GET_CLIP_LIST: u32 = 3;
const CLIP_SET_HWND: u32 = 8;

const DDSD_CAPS: u32 = 0x1;
const DDSD_HEIGHT: u32 = 0x2;
const DDSD_WIDTH: u32 = 0x4;
const DDSD_BACKBUFFERCOUNT: u32 = 0x20;
const DDSD_PIXELFORMAT: u32 = 0x1000;
const DDSCAPS_BACKBUFFER: u32 = 0x4;
const DDSCAPS_COMPLEX: u32 = 0x8;
const DDSCAPS_FLIP: u32 = 0x10;
const DDSCAPS_FRONTBUFFER: u32 = 0x20;
const DDSCAPS_OFFSCREENPLAIN: u32 = 0x40;
const DDSCAPS_PRIMARYSURFACE: u32 = 0x200;
const DDSCAPS_SYSTEMMEMORY: u32 = 0x800;
const DDSCL_FULLSCREEN: u32 = 0x1;
const DDSCL_NORMAL: u32 = 0x8;
const DDSCL_EXCLUSIVE: u32 = 0x10;
const DDBLT_COLORFILL: u32 = 0x400;
const DDBLT_KEYSRC: u32 = 0x8000;
const DDBLT_WAIT: u32 = 0x100_0000;
const DDWAITVB_BLOCKBEGIN: u32 = 1;
const DDWAITVB_BLOCKEND: u32 = 0x4;
const DDCKEY_SRCBLT: u32 = 0x8;
const DDPCAPS_8BIT: u32 = 0x4;
const DDPCAPS_ALLOW256: u32 = 0x40;
const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_EX_TOPMOST: u32 = 0x8;

/// A DDSURFACEDESC at `offset` with `flags`, `caps` and the rest given.
fn desc(data: &mut [u8], offset: u32, flags: u32, caps: u32, w: u32, h: u32, backbuffers: u32) {
    put32(data, offset, 108);
    put32(data, offset + 0x04, flags);
    put32(data, offset + 0x08, h);
    put32(data, offset + 0x0C, w);
    put32(data, offset + 0x14, backbuffers);
    put32(data, offset + 0x68, caps);
}

/// A 32-bit RGB pixel format in the DDSURFACEDESC at `offset`.
fn rgb32(data: &mut [u8], offset: u32) {
    let pf = offset + 0x48;
    put32(data, pf, 32);
    put32(data, pf + 4, 0x40);
    put32(data, pf + 12, 32);
    put32(data, pf + 16, 0xFF_0000);
    put32(data, pf + 20, 0xFF00);
    put32(data, pf + 24, 0xFF);
}

const USER32: (&str, &[&str]) = ("USER32.DLL", &["CreateWindowExA"]);
const DDRAW: (&str, &[&str]) = (
    "DDRAW.DLL",
    &["DirectDrawCreate", "DirectDrawCreateClipper"],
);
const CREATE_WINDOW: usize = 0;
const DIRECT_DRAW_CREATE: usize = 1;
const DIRECT_DRAW_CREATE_CLIPPER: usize = 2;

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

/// The color depth of the mode that `start_flip_chain` sets.
const CHAIN_BITS: u32 = 0x8B0;

/// The flip chains that the Voodoo3's driver tells apart, by the mode's
/// color depth and whether they are made with DDSCAPS_3DDEVICE.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Chain {
    Plain8,
    Plain16,
    Device8,
    Device16,
    /// 8 bits, in system memory: a flip copies the back buffer to the
    /// screen.
    Copied,
}

impl Chain {
    /// The chains whose flips it doesn't queue.
    const UNQUEUED: [Chain; 3] = [Chain::Plain8, Chain::Plain16, Chain::Device8];
}

/// `flip_chain_data`, for a chain of the kind `chain`.
fn chain_data(chain: Chain) -> Vec<u8> {
    let mut d = flip_chain_data();
    if matches!(chain, Chain::Plain16 | Chain::Device16) {
        put32(&mut d, CHAIN_BITS, 16);
    }
    if matches!(chain, Chain::Device8 | Chain::Device16) {
        let caps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
        put32(&mut d, DESC + 0x68, caps | DDSCAPS_3DDEVICE);
    }
    if chain == Chain::Copied {
        let caps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
        put32(&mut d, DESC + 0x68, caps | DDSCAPS_SYSTEMMEMORY);
    }
    d
}

/// The data of a program that makes a flip chain: its description at
/// DESC.
fn flip_chain_data() -> Vec<u8> {
    let mut d = data();
    put32(&mut d, CHAIN_BITS, 8);
    desc(
        &mut d,
        DESC,
        DDSD_CAPS | DDSD_BACKBUFFERCOUNT,
        DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX,
        0,
        0,
        1,
    );
    d
}

/// A window, a DirectDraw object, a 320x200 mode, at 8 bits unless
/// `chain_data` says 16, and the flip chain of the data, its front buffer
/// at FRONT.
fn start_flip_chain(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    start(a, l, c, (0, 0, 320, 200))?;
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
        &[Arg::I(320), Arg::I(200), Arg::Val(CHAIN_BITS)],
    )?;
    c.com(
        a,
        l,
        DD,
        DD_CREATE_SURFACE,
        &[Arg::At(DESC), Arg::At(FRONT), Arg::I(0)],
    )
}

/// Full screen: a 320x200 8-bit mode, a flip chain, a pixel written to
/// the back buffer through Lock and a flip that shows it.
fn fullscreen_program() -> (Vec<u8>, u32) {
    let mut d = flip_chain_data();
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, LOCKED, 108);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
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
        // Four pixels at the start of the first row and of the second.
        a.mov(edi, dword_ptr(l.at(LOCKED + 0x24)))?;
        a.mov(dword_ptr(edi), 0x4433_2211)?;
        a.add(edi, dword_ptr(l.at(LOCKED + 0x10)))?;
        a.mov(dword_ptr(edi), 0x8877_6655u32 as i32)?;
        c.com(a, l, BACK, S_UNLOCK, &[Arg::I(0)])?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(1)])?;
        finish(a, l)
    })
}

const IID_IDIRECTDRAWSURFACE4: [u8; 16] = [
    0x30, 0x86, 0x2B, 0x0B, 0x35, 0xAD, 0xD0, 0x11, 0x8E, 0xA6, 0x00, 0x60, 0x97, 0x97, 0xEA, 0x5B,
];

const IID_IDIRECTDRAWSURFACE7: [u8; 16] = [
    0x80, 0x5A, 0x67, 0x06, 0x9B, 0x3B, 0xD2, 0x11, 0xB9, 0x2F, 0x00, 0x60, 0x97, 0x97, 0xEA, 0x5B,
];

/// DDSCAPS2's last three words as a program that fills in dwCaps alone
/// leaves them: the first two are what Omikron's stack holds there.
const CAPS_GARBAGE: [u32; 3] = [0x1E0, 0x0090_E18C, 0x0012_FF80];
/// A second DDSCAPS2, after the one at CAPS.
const ZBUFFER_CAPS: u32 = CAPS + 0x10;
const DDSCAPS_ZBUFFER: u32 = 0x2_0000;
const DDERR_NOTFOUND: u32 = 0x8876_00FF;

/// A flip chain whose primary surface is asked through the interface
/// `iid` for its back buffer and then for a Z-buffer it doesn't have,
/// each with `after_caps` as the DDSCAPS2's last three words.
fn attached_caps_program(iid: &[u8; 16], after_caps: [u32; 3]) -> (Vec<u8>, u32) {
    let mut d = flip_chain_data();
    put(&mut d, IID, iid);
    for (at, caps) in [(CAPS, DDSCAPS_BACKBUFFER), (ZBUFFER_CAPS, DDSCAPS_ZBUFFER)] {
        put32(&mut d, at, caps);
        for (i, word) in after_caps.iter().enumerate() {
            put32(&mut d, at + 4 + 4 * i as u32, *word);
        }
    }
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        c.com(
            a,
            l,
            FRONT,
            S_QUERY_INTERFACE,
            &[Arg::At(IID), Arg::At(QUERIED)],
        )?;
        c.com(
            a,
            l,
            QUERIED,
            S_GET_ATTACHED_SURFACE,
            &[Arg::At(CAPS), Arg::At(BACK)],
        )?;
        c.com(
            a,
            l,
            QUERIED,
            S_GET_ATTACHED_SURFACE,
            &[Arg::At(ZBUFFER_CAPS), Arg::At(OFFSCREEN)],
        )?;
        finish(a, l)
    })
}

/// The results of attached_caps_program's calls after the window's, and
/// the pointer to the back buffer that it got.
fn attached_caps_results(test: &str, iid: &[u8; 16], after_caps: [u32; 3]) -> (Vec<u32>, u32) {
    let (program, data) = attached_caps_program(iid, after_caps);
    let mut cpu = machine(test, program);
    run_until_done(&mut cpu, data);
    let results = results(&mut cpu, data, 8)[1..].to_vec();
    (results, peek(&cpu, data + BACK))
}

/// IDirectDrawSurface4 compares dwCaps and doesn't look at the rest.
#[test]
fn surface4_looks_at_the_first_word_of_the_caps_for_an_attached_surface() {
    let (results, back) =
        attached_caps_results("attached_caps4", &IID_IDIRECTDRAWSURFACE4, CAPS_GARBAGE);
    assert_eq!(results, [0, 0, 0, 0, 0, 0, DDERR_NOTFOUND]);
    assert_ne!(back, 0);
}

/// IDirectDrawSurface7 compares all four words: with the last three
/// clear it finds the back buffer, and garbage in any one of them finds
/// nothing.
#[test]
fn surface7_looks_at_all_the_words_of_the_caps_for_an_attached_surface() {
    let (results, back) =
        attached_caps_results("attached_caps7_clear", &IID_IDIRECTDRAWSURFACE7, [0; 3]);
    assert_eq!(results, [0, 0, 0, 0, 0, 0, DDERR_NOTFOUND]);
    assert_ne!(back, 0);
    for (i, word) in CAPS_GARBAGE.into_iter().enumerate() {
        let mut after_caps = [0; 3];
        after_caps[i] = word;
        let test = format!("attached_caps7_word{i}");
        let (results, back) = attached_caps_results(&test, &IID_IDIRECTDRAWSURFACE7, after_caps);
        let expected = [0, 0, 0, 0, 0, DDERR_NOTFOUND, DDERR_NOTFOUND];
        assert_eq!(results, expected, "garbage in word {i} after dwCaps");
        assert_eq!(back, 0);
    }
}

#[test]
fn a_full_screen_program_draws_on_its_back_buffer_and_flips() {
    let (program, data) = fullscreen_program();
    let mut cpu = machine("fullscreen", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 9)[1..], [0; 8]);
    let mode = cpu.bus.vbe.mode.expect("a VBE mode");
    assert_eq!((mode.width, mode.height, mode.bpp), (320, 200, 8));
    // The back buffer was after the screen's 64000 bytes; the flip shows
    // it, and its pixels are the program's.
    let start = cpu.bus.vbe.start as usize;
    assert_eq!(start, 64000);
    let pitch = cpu.bus.vbe.pitch as usize;
    assert_eq!(pitch, 320);
    assert_eq!(cpu.bus.vbe.vram[start..start + 4], [0x11, 0x22, 0x33, 0x44]);
    let row = start + pitch;
    assert_eq!(cpu.bus.vbe.vram[row..row + 4], [0x55, 0x66, 0x77, 0x88]);
    // The pointer Lock gave is in the program's view of video memory.
    let pointer = peek(&cpu, data + LOCKED + 0x24);
    assert_eq!(pointer & 0x3F_FFFF, 64000);
}

const S_RELEASE: u32 = 2;

/// As Adrenix's software build opens its menu in a mission: a flip chain
/// flipped an odd number of times, so that the back buffer's memory is
/// on the screen, released, and a primary surface of its own made in
/// its place.
#[test]
fn a_released_flip_chain_gives_the_screen_back_to_the_primary_surface() {
    let mut d = flip_chain_data();
    // The new primary surface's description, where LOCKED is unused.
    desc(&mut d, LOCKED, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(1)])?;
        c.com(a, l, FRONT, S_RELEASE, &[])?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(LOCKED), Arg::At(OFFSCREEN), Arg::I(0)],
        )?;
        finish(a, l)
    });
    let mut cpu = machine("released_flip_chain", program);
    run_until_done(&mut cpu, data);
    let results = results(&mut cpu, data, 8);
    // The flip and the new surface succeed (Release gives the count left).
    assert_eq!((results[5], results[7]), (0, 0), "{results:X?}");
    // The new primary surface is at the start of video memory, and the
    // screen shows it there.
    assert_eq!(cpu.bus.vbe.start, 0);
}

const DDERR_WASSTILLDRAWING: u32 = 0x8876_021C;

/// What the polling program does between two calls of Flip.
enum Between {
    /// Nothing, as Enemy Infestation waits for its frames.
    Nothing,
    /// A loop of so many passes.
    Work(u32),
    /// A call of another built-in function, GetScanLine.
    Call,
}

/// What the polling program calls until it succeeds.
#[derive(Clone, Copy)]
enum Poll {
    /// Flip without DDFLIP_WAIT.
    Flip,
    /// GetFlipStatus with these flags, of the back buffer.
    FlipStatus(u32),
}

const DDGFS_CANFLIP: u32 = 1;
const DDGFS_ISFLIPDONE: u32 = 2;

/// Full screen with a flip chain: a flip at the start of a frame, so
/// that it shows a whole frame later, then Flip without DDFLIP_WAIT
/// called again and again until it succeeds, with `between` in between.
fn flip_polling_program(between: Between) -> (Vec<u8>, u32) {
    polling_program(Poll::Flip, between)
}

/// The same, with `poll` called again and again until it succeeds.
fn polling_program(poll: Poll, between: Between) -> (Vec<u8>, u32) {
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
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 320, 200))?;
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
        if let Poll::FlipStatus(_) = poll {
            c.com(
                a,
                l,
                FRONT,
                S_GET_ATTACHED_SURFACE,
                &[Arg::At(CAPS), Arg::At(BACK)],
            )?;
        }
        c.com(
            a,
            l,
            DD,
            DD_WAIT_FOR_VERTICAL_BLANK,
            &[Arg::I(DDWAITVB_BLOCKEND), Arg::I(0)],
        )?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(1)])?;
        let mut again = a.create_label();
        a.set_label(&mut again)?;
        a.inc(dword_ptr(l.at(POLLS)))?;
        match between {
            Between::Nothing => {}
            Between::Work(passes) => {
                a.mov(ecx, passes)?;
                let mut busy = a.create_label();
                a.set_label(&mut busy)?;
                a.dec(ecx)?;
                a.jnz(busy)?;
            }
            Between::Call => {
                push(a, l, &[Arg::At(LINE)])?;
                a.mov(eax, dword_ptr(l.at(DD)))?;
                a.push(eax)?;
                a.mov(eax, dword_ptr(eax))?;
                a.call(dword_ptr(eax + 4 * DD_GET_SCAN_LINE))?;
            }
        }
        match poll {
            Poll::Flip => {
                push(a, l, &[Arg::I(0), Arg::I(0)])?;
                a.mov(eax, dword_ptr(l.at(FRONT)))?;
                a.push(eax)?;
                a.mov(eax, dword_ptr(eax))?;
                a.call(dword_ptr(eax + 4 * S_FLIP))?;
            }
            Poll::FlipStatus(flags) => {
                push(a, l, &[Arg::I(flags)])?;
                a.mov(eax, dword_ptr(l.at(BACK)))?;
                a.push(eax)?;
                a.mov(eax, dword_ptr(eax))?;
                a.call(dword_ptr(eax + 4 * S_GET_FLIP_STATUS))?;
            }
        }
        // The first call's result, kept.
        let mut kept = a.create_label();
        a.cmp(dword_ptr(l.at(POLLS)), 1)?;
        a.jne(kept)?;
        a.mov(dword_ptr(l.at(FIRST)), eax)?;
        a.set_label(&mut kept)?;
        a.cmp(eax, DDERR_WASSTILLDRAWING as i32)?;
        a.je(again)?;
        a.mov(dword_ptr(l.at(LAST)), eax)?;
        finish(a, l)
    })
}

#[test]
fn flip_polled_with_nothing_in_between_waits_for_the_frame() {
    let (program, data) = flip_polling_program(Between::Nothing);
    let mut cpu = machine("flip_polling", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 7)[1..], [0; 6]);
    // The flip came at the next frame, after 15 calls that failed and a
    // 16th that waited for the frame and flipped, instead of one call
    // for each pass of the loop until then.
    assert_eq!(peek(&cpu, data + LAST), 0);
    assert_eq!(peek(&cpu, data + POLLS), 16, "calls of Flip");
}

#[test]
fn flip_polled_with_work_in_between_runs_every_call() {
    // 3000 instructions between two calls: the program has more to do
    // than poll, and each call runs, failing until the frame.
    let (program, data) = flip_polling_program(Between::Work(1500));
    let mut cpu = machine("flip_polling_work", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 7)[1..], [0; 6]);
    assert_eq!(peek(&cpu, data + LAST), 0);
    let polls = peek(&cpu, data + POLLS);
    assert!(polls > 50, "{polls} calls of Flip");
}

#[test]
fn flip_polled_with_other_calls_in_between_runs_every_call() {
    // Another function called between two calls, as a loop that keeps
    // its sound buffer filled or its messages read while it waits: each
    // call of Flip runs, however few instructions the loop takes.
    let (program, data) = flip_polling_program(Between::Call);
    let mut cpu = machine("flip_polling_call", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 7)[1..], [0; 6]);
    assert_eq!(peek(&cpu, data + LAST), 0);
    let polls = peek(&cpu, data + POLLS);
    assert!(polls > 50, "{polls} calls of Flip");
}

/// A flip chain, a flip at the start of a frame, so that it shows a
/// whole frame later, then a second Flip right after it, with `flags`,
/// through the front buffer's interface `via` (queried), else through
/// the IDirectDrawSurface it was made with.
fn second_flip_program(via: Option<&[u8; 16]>, flags: u32) -> (Vec<u8>, u32) {
    let mut d = flip_chain_data();
    put(&mut d, IID, via.unwrap_or(&IID_IDIRECTDRAWSURFACE7));
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        c.com(
            a,
            l,
            FRONT,
            S_QUERY_INTERFACE,
            &[Arg::At(IID), Arg::At(QUERIED)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_WAIT_FOR_VERTICAL_BLANK,
            &[Arg::I(DDWAITVB_BLOCKEND), Arg::I(0)],
        )?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(1)])?;
        let object = if via.is_some() { QUERIED } else { FRONT };
        c.com(a, l, object, S_FLIP, &[Arg::I(0), Arg::I(flags)])?;
        finish(a, l)
    })
}

/// The result of second_flip_program's second flip, the calls before it
/// having succeeded.
fn second_flip(test: &str, via: Option<&[u8; 16]>, flags: u32) -> u32 {
    let (program, data) = second_flip_program(via, flags);
    let mut cpu = machine(test, program);
    run_until_done(&mut cpu, data);
    let results = results(&mut cpu, data, 9);
    assert_eq!(results[1..8], [0; 7]);
    results[8]
}

/// DirectX 7's ddraw.h, at DDFLIP_DONOTWAIT: through IDirectDrawSurface7
/// and later interfaces Flip waits by default, and DDFLIP_DONOTWAIT
/// makes it fail with DDERR_WASSTILLDRAWING instead. Through the older
/// interfaces it waits only with DDFLIP_WAIT.
#[test]
fn surface7_flip_waits_for_the_last_flip_unless_told_not_to() {
    let (v4, v7) = (Some(&IID_IDIRECTDRAWSURFACE4), Some(&IID_IDIRECTDRAWSURFACE7));
    let cases = [
        ("flip7_default", v7, 0, 0),
        ("flip7_wait", v7, DDFLIP_WAIT, 0),
        ("flip7_donotwait", v7, DDFLIP_DONOTWAIT, DDERR_WASSTILLDRAWING),
        ("flip4_default", v4, 0, DDERR_WASSTILLDRAWING),
        ("flip4_wait", v4, DDFLIP_WAIT, 0),
        ("flip1_default", None, 0, DDERR_WASSTILLDRAWING),
        ("flip1_wait", None, DDFLIP_WAIT, 0),
    ];
    for (test, via, flags, result) in cases {
        assert_eq!(second_flip(test, via, flags), result, "{test}");
    }
}

/// The display cards of the flip queue's tests: a plain SVGA, for those
/// that refuse the second flip and hold nothing, the two S3s, and those
/// that queue flips.
#[derive(Clone, Copy, Debug, PartialEq)]
enum FlipCard {
    Svga,
    S3,
    Virge,
    Voodoo3,
    ToadForce,
}

fn machine_with_card(test: &str, program: Vec<u8>, card: FlipCard) -> Box<Cpu> {
    use rust_dos::video::adapter::{Adapter, VideoSetup};
    machine_made(&format!("{test}_{card:?}"), program, |base| {
        let mut cpu = Cpu::new(base);
        let adapter = match card {
            FlipCard::Svga => return cpu,
            FlipCard::S3 => Adapter::S3,
            FlipCard::Virge => Adapter::S3Virge,
            FlipCard::Voodoo3 => Adapter::Voodoo3,
            FlipCard::ToadForce => Adapter::ToadForce,
        };
        let setup = VideoSetup {
            adapter,
            mono_monitor: false,
        };
        rust_dos::video::bios::install(&mut cpu.bus, setup);
        if card == FlipCard::Voodoo3 {
            cpu.bus
                .configure_voodoo(Some(rust_dos::voodoo::Board::Voodoo3));
        }
        cpu
    })
}

/// The calls of `flip_queue_program` that flip.
const QUEUED: usize = 5;

/// From a frame's start, five calls of Flip that don't wait, then
/// GetFlipStatus, Lock of the back buffer that doesn't wait, and one that
/// does. All through the first IDirectDrawSurface, where a flag of 0
/// doesn't wait. POLLS counts the calls that have returned.
fn flip_queue_program(chain: Chain) -> (Vec<u8>, u32) {
    let mut d = chain_data(chain);
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, LOCKED, 108);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        let get_back = [Arg::At(CAPS), Arg::At(BACK)];
        c.com(a, l, FRONT, S_GET_ATTACHED_SURFACE, &get_back)?;
        let frame = [Arg::I(DDWAITVB_BLOCKEND), Arg::I(0)];
        c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &frame)?;
        a.inc(dword_ptr(l.at(POLLS)))?;
        for _ in 0..QUEUED {
            c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(0)])?;
            a.inc(dword_ptr(l.at(POLLS)))?;
        }
        c.com(a, l, FRONT, S_GET_FLIP_STATUS, &[Arg::I(DDGFS_ISFLIPDONE)])?;
        a.inc(dword_ptr(l.at(POLLS)))?;
        for flags in [0, 1] {
            let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(flags), Arg::I(0)];
            c.com(a, l, BACK, S_LOCK, &lock)?;
            a.inc(dword_ptr(l.at(POLLS)))?;
        }
        finish(a, l)
    })
}

/// Run the program until `calls` of the calls it counts have returned, and
/// add when each did, by the clock's nanoseconds, to `times`.
fn run_flip_queue(cpu: &mut Cpu, data: u32, calls: usize, times: &mut Vec<u64>) {
    for _ in 0..400_000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 200);
        run_batch(cpu, &mut NoHook, false);
        if cpu.cr0 & 0x8000_0001 != 0x8000_0001 {
            continue;
        }
        let returned = peek(cpu, data + POLLS) as usize;
        times.resize(returned.max(times.len()), cpu.bus.clock.now_ns());
        if returned >= calls {
            return;
        }
    }
    panic!("{} of {calls} calls returned", times.len());
}

/// `times` in frames since the first call returned, rounded down with a
/// quarter of a frame to spare for the calls themselves.
fn in_frames(cpu: &mut Cpu, times: &[u64]) -> Vec<u64> {
    let frame = cpu.bus.vga.timing().frame_ns();
    let since = |&t: &u64| (t - times[0] + frame / 4) / frame;
    times[1..].iter().map(since).collect()
}

/// The Voodoo3's driver refuses no flip of a 16-bit chain made with
/// DDSCAPS_3DDEVICE, whatever its flags, and GetFlipStatus says they are
/// done, while Lock of the back buffer is refused, or waits until the last
/// has shown (`fixtures/probe-flip-pending`). It takes three flips ahead.
/// Here each waits until the one before it has shown, so that the screen
/// shows every picture. The ToadForce doesn't hold the back buffer, which
/// its display no longer reads: Lock takes it at once, and the one after it
/// finds it locked (`held_by_flip`).
#[test]
fn a_card_that_flips_always_wait_refuses_none() {
    for card in [FlipCard::Voodoo3, FlipCard::ToadForce] {
        let (program, data) = flip_queue_program(Chain::Device16);
        let mut cpu = machine_with_card("flip_queue", program, card);
        let mut times = Vec::new();
        run_flip_queue(&mut cpu, data, 9, &mut times);
        let got = results(&mut cpu, data, 15)[7..].to_vec();
        let (locks, last) = match card {
            FlipCard::ToadForce => ([0, DDERR_SURFACEBUSY], 4),
            _ => ([DDERR_WASSTILLDRAWING, 0], 5),
        };
        assert_eq!(got[..6], [0; 6], "{card:?}");
        assert_eq!(got[6..], locks, "{card:?}");
        let frames = in_frames(&mut cpu, &times);
        assert_eq!(frames, [0, 1, 2, 3, 4, 4, 4, last], "{card:?}");
    }
}

/// Of any other chain it refuses the second flip until the first has
/// shown, as the ViRGE's driver does, and GetFlipStatus says that one is
/// still to show (`fixtures/probe-flip-chains`). The ToadForce refuses none
/// there either.
#[test]
fn a_voodoo3_queues_the_flips_of_16_bit_3d_chains_alone() {
    let refused = DDERR_WASSTILLDRAWING;
    for chain in Chain::UNQUEUED {
        let (program, data) = flip_queue_program(chain);
        for card in [FlipCard::Voodoo3, FlipCard::ToadForce] {
            let test = format!("flip_queue_{chain:?}");
            let mut cpu = machine_with_card(&test, program.clone(), card);
            let mut times = Vec::new();
            run_flip_queue(&mut cpu, data, 9, &mut times);
            let got = results(&mut cpu, data, 15)[7..].to_vec();
            let frames = in_frames(&mut cpu, &times);
            if card == FlipCard::ToadForce {
                assert_eq!(got, [0, 0, 0, 0, 0, 0, 0, DDERR_SURFACEBUSY], "{chain:?}");
                assert_eq!(frames, [0, 1, 2, 3, 4, 4, 4, 4], "{chain:?}");
                continue;
            }
            let r = refused;
            assert_eq!(got, [0, r, r, r, r, r, r, 0], "{chain:?}");
            assert_eq!(frames, [0, 0, 0, 0, 0, 0, 0, 1], "{chain:?}");
        }
    }
}

/// A flip of a chain in system memory copies the back buffer to the
/// screen, and is done on the Voodoo3 when it returns: the next flip isn't
/// refused (`fixtures/probe-flip-chains`). Here it still waits until the
/// display has shown the copy.
#[test]
fn a_flip_that_copies_leaves_nothing_to_show_on_the_voodoo3() {
    let (program, data) = flip_queue_program(Chain::Copied);
    let mut cpu = machine_with_card("flip_queue_system", program, FlipCard::Voodoo3);
    let mut times = Vec::new();
    run_flip_queue(&mut cpu, data, 9, &mut times);
    let got = results(&mut cpu, data, 15)[7..].to_vec();
    assert_eq!(got, [0, 0, 0, 0, 0, 0, 0, DDERR_SURFACEBUSY]);
    assert_eq!(in_frames(&mut cpu, &times), [0, 1, 2, 3, 4, 4, 4, 4]);
}

/// A flip that waited for the last one goes ahead once the display has
/// taken its picture of the frame, which it does just after the frame's
/// start (`Pacer::retrace_batch_end`), so no picture is missed.
#[test]
fn a_flip_that_waited_leaves_the_display_time_to_take_the_picture() {
    use rust_dos::timer::PICTURE_TAKEN_NS;
    let (program, data) = flip_queue_program(Chain::Device16);
    let mut cpu = machine_with_card("flip_and_picture", program, FlipCard::Voodoo3);
    run_flip_queue(&mut cpu, data, 2, &mut Vec::new());
    let frame = cpu.bus.vga.timing().frame_ns();
    let end = cpu.bus.clock.now_ns() + 2 * QUEUED as u64 * frame;
    for calls in 3..=QUEUED as u32 + 1 {
        while peek(&cpu, data + POLLS) < calls {
            assert!(cpu.bus.clock.now_ns() < end, "call {calls} didn't return");
            cpu.bus.start_batch(cpu.bus.clock.icount + 1);
            run_batch(&mut cpu, &mut NoHook, false);
        }
        let past = cpu.bus.clock.now_ns() % frame;
        assert!(past >= PICTURE_TAKEN_NS, "call {calls}: {past} ns");
        assert!(past < frame / 4, "call {calls}: {past} ns");
    }
}

/// After WaitForVerticalBlank(DDWAITVB_BLOCKEND) a flip made before that
/// retrace has shown on a Voodoo3 and a ToadForce, with no call after it
/// refused or held, though the display has yet to take its picture
/// (`display::picture_pending`). The Voodoo3's driver lets go of the
/// surfaces when the retrace has begun or up to 0.5 ms later. The ViRGE's
/// still refuses them then, until a frame after the flip was made, and so
/// do the S3s here, also if the program asked for the flip before the wait
/// (`fixtures/probe-flip-pending`).
#[test]
fn a_flip_has_shown_when_the_wait_for_its_frame_ends() {
    use FlipCard::{S3, Svga, ToadForce, Virge, Voodoo3};
    let (held, busy) = (DDERR_WASSTILLDRAWING, DDERR_NOTLOCKED);
    for until in [DDWAITVB_BLOCKEND, DDWAITVB_BLOCKBEGIN] {
        for chain in [Chain::Plain8, Chain::Device16] {
            shown_after(until, ToadForce, chain, [0; 7]);
        }
        shown_after(until, Voodoo3, Chain::Device16, [0; 7]);
        shown_after(until, Voodoo3, Chain::Plain8, [0, held, 0, 0, 0, 0, 0]);
        shown_after(until, S3, Chain::Plain8, [0, held, 0, held, held, busy, held]);
        shown_after(until, Virge, Chain::Plain8, [0, held, 0, held, held, busy, held]);
    }
    shown_after(DDWAITVB_BLOCKEND, Svga, Chain::Plain8, [0, held, 0, 0, 0, 0, 0]);
}

fn shown_after(until: u32, card: FlipCard, chain: Chain, answers: [u32; 7]) {
    let mut d = chain_data(chain);
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, LOCKED, 108);
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        let get_back = [Arg::At(CAPS), Arg::At(BACK)];
        c.com(a, l, FRONT, S_GET_ATTACHED_SURFACE, &get_back)?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(0)])?;
        c.com(a, l, FRONT, S_GET_FLIP_STATUS, &[Arg::I(DDGFS_ISFLIPDONE)])?;
        let wait = [Arg::I(until), Arg::I(0)];
        c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &wait)?;
        c.com(a, l, FRONT, S_GET_FLIP_STATUS, &[Arg::I(DDGFS_ISFLIPDONE)])?;
        let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(0), Arg::I(0)];
        c.com(a, l, BACK, S_LOCK, &lock)?;
        c.com(a, l, BACK, S_UNLOCK, &[Arg::I(0)])?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(0)])?;
        finish(a, l)
    });
    let mut cpu = machine_with_card("flip_and_frame", program, card);
    run_until_done(&mut cpu, data);
    let got = results(&mut cpu, data, 13);
    assert_eq!(got[6..], answers, "{card:?}, {chain:?}, waited for {until}");
}

/// On the Voodoo3 a flip made as a retrace begins is still to show until
/// the next one, 13.3 ms later at 75 Hz. A Lock refused for it leaves 0 as
/// the surface's address (`fixtures/probe-flip-pending`). The ToadForce,
/// whose card wasn't probed, holds only the front buffer, until this retrace
/// ends.
#[test]
fn a_flip_made_in_the_retrace_holds_lock_for_a_frame_on_the_voodoo3() {
    const DDLOCK_WAIT: u32 = 1;
    const ADDRESS: u32 = LOCKED + 0x24;
    let mut d = flip_chain_data();
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, LOCKED, 108);
    put32(&mut d, ADDRESS, 0xA5A5_A5A5);
    // How long Lock waits, in hundredths of a frame.
    let cards = [
        (FlipCard::Voodoo3, BACK, 90..=100),
        (FlipCard::ToadForce, FRONT, 1..=10),
    ];
    for (card, held, wait) in cards {
        let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
            let mut c = Calls { next: 0 };
            start_flip_chain(a, l, &mut c)?;
            let get_back = [Arg::At(CAPS), Arg::At(BACK)];
            c.com(a, l, FRONT, S_GET_ATTACHED_SURFACE, &get_back)?;
            let wait = [Arg::I(DDWAITVB_BLOCKBEGIN), Arg::I(0)];
            c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &wait)?;
            c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(0)])?;
            for flags in [0, DDLOCK_WAIT] {
                let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(flags), Arg::I(0)];
                c.com(a, l, held, S_LOCK, &lock)?;
                a.inc(dword_ptr(l.at(POLLS)))?;
            }
            finish(a, l)
        });
        let mut cpu = machine_with_card("flip_in_retrace", program, card);
        let mut times = Vec::new();
        for calls in 1..=2 {
            run_flip_queue(&mut cpu, data, calls, &mut times);
            let refused = peek(&cpu, data + ADDRESS) == 0;
            assert_eq!(refused, calls == 1, "{card:?}: Lock {calls}");
        }
        let got = results(&mut cpu, data, 10);
        assert_eq!(got[6..], [0, 0, DDERR_WASSTILLDRAWING, 0], "{card:?}");
        let frame = cpu.bus.vga.timing().frame_ns();
        let held = times[1] - times[0];
        assert!(wait.contains(&(held * 100 / frame)), "{card:?}: {held} ns");
    }
}

/// The ViRGE's driver takes one flip and refuses the next until it has
/// shown. It holds Lock of the buffer still on the screen as well, here
/// the back buffer. The plain SVGA doesn't: no such card was probed.
#[test]
fn a_card_without_a_queue_refuses_the_second_flip() {
    let refused = DDERR_WASSTILLDRAWING;
    let cards = [
        (FlipCard::S3, [refused, 0], 1),
        (FlipCard::Svga, [0, DDERR_SURFACEBUSY], 0),
    ];
    for (card, locks, last) in cards {
        let (program, data) = flip_queue_program(Chain::Plain8);
        let mut cpu = machine_with_card("flip_queue", program, card);
        let mut times = Vec::new();
        run_flip_queue(&mut cpu, data, 9, &mut times);
        let got = results(&mut cpu, data, 15)[7..].to_vec();
        assert_eq!(got[..6], [0, refused, refused, refused, refused, refused]);
        assert_eq!(got[6..], locks, "{card:?}");
        let frames = [0, 0, 0, 0, 0, 0, 0, last];
        assert_eq!(in_frames(&mut cpu, &times), frames, "{card:?}");
    }
}

/// The ViRGE's driver lets a call that waits go on as the next retrace
/// ends, sooner than a frame after the flip, and so does one made over and
/// over with work in between (`fixtures/probe-flip-pending`). Here the flip
/// is made in the middle of a frame.
#[test]
fn a_call_that_waits_for_a_flip_goes_on_after_the_retrace_on_the_s3() {
    lock_after_a_flip_in_mid_frame(true);
    lock_after_a_flip_in_mid_frame(false);
}

fn lock_after_a_flip_in_mid_frame(waits: bool) {
    const SLEEP: usize = 3;
    let mut d = flip_chain_data();
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, LOCKED, 108);
    let kernel32: (&str, &[&str]) = ("KERNEL32.dll", &["Sleep"]);
    let (program, data) = program(&[USER32, DDRAW, kernel32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        let get_back = [Arg::At(CAPS), Arg::At(BACK)];
        c.com(a, l, FRONT, S_GET_ATTACHED_SURFACE, &get_back)?;
        let frame = [Arg::I(DDWAITVB_BLOCKEND), Arg::I(0)];
        c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &frame)?;
        a.inc(dword_ptr(l.at(POLLS)))?;
        a.push(7)?;
        a.call(l.import(SLEEP))?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(0)])?;
        a.inc(dword_ptr(l.at(POLLS)))?;
        let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(waits.into()), Arg::I(0)];
        let mut again = a.create_label();
        a.set_label(&mut again)?;
        a.mov(ecx, 1500)?;
        let mut busy = a.create_label();
        a.set_label(&mut busy)?;
        a.dec(ecx)?;
        a.jnz(busy)?;
        // Its last result is the one kept.
        c.com(a, l, BACK, S_LOCK, &lock)?;
        a.cmp(eax, DDERR_WASSTILLDRAWING as i32)?;
        a.je(again)?;
        a.inc(dword_ptr(l.at(POLLS)))?;
        finish(a, l)
    });
    let mut cpu = machine_with_card("flip_asked", program, FlipCard::S3);
    let mut times = Vec::new();
    run_flip_queue(&mut cpu, data, 3, &mut times);
    assert_eq!(results(&mut cpu, data, 9)[7..], [0; 2]);
    let frame = cpu.bus.vga.timing().frame_ns();
    let at = |i: usize| (times[i] - times[0]) * 100 / frame;
    assert!(
        (40..80).contains(&at(1)),
        "the flip after {}% of a frame",
        at(1)
    );
    assert!(
        (95..105).contains(&at(2)),
        "Lock ({waits}) after {}% of a frame",
        at(2)
    );
}

/// What the S3 holds of the calls that draw while a flip is still to show,
/// as the ViRGE's driver does (`fixtures/probe-flip-pending`): those on
/// the buffer still on the screen, here the back buffer. One that doesn't
/// wait is refused and one that does waits for the retrace, and so does a
/// copy from system memory whatever its flags. A copy out of that buffer
/// and a fill of the front one go ahead, as every call does on the other
/// cards. GetBltStatus says of that buffer what a blit would. The second
/// flip has DDFLIP_NOVSYNC, which changes nothing there. FlipToGDISurface
/// waits for the third and is a flip itself, which holds the back buffer
/// again.
#[test]
fn the_s3_holds_blits_to_the_buffer_still_on_the_screen() {
    const DDBLTFAST_WAIT: u32 = 0x10;
    const DD_FLIP_TO_GDI_SURFACE: u32 = 10;
    const S_GET_BLT_STATUS: u32 = 13;
    const DDGBS_CANBLT: u32 = 1;
    const DDGBS_ISBLTDONE: u32 = 2;
    let mut d = flip_chain_data();
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, FX, 100);
    let surfaces = [
        (OFFSCREEN, DDSCAPS_VIDEOMEMORY),
        (SOURCE, DDSCAPS_SYSTEMMEMORY),
    ];
    let sized = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    for (at, (_, memory)) in DESCS.into_iter().zip(surfaces) {
        desc(
            &mut d,
            at,
            sized,
            DDSCAPS_OFFSCREENPLAIN | memory,
            320,
            200,
            0,
        );
    }
    let fill = |on, flags| {
        let flags = Arg::I(DDBLT_COLORFILL | flags);
        (
            on,
            S_BLT,
            vec![Arg::I(0), Arg::I(0), Arg::I(0), flags, Arg::At(FX)],
        )
    };
    let copy = |from, to, flags| {
        let args = [
            Arg::I(0),
            Arg::I(0),
            Arg::Val(from),
            Arg::I(0),
            Arg::I(flags),
        ];
        (to, S_BLT_FAST, args.to_vec())
    };
    let flip = |flags| (FRONT, S_FLIP, vec![Arg::I(0), Arg::I(flags)]);
    let calls = [
        flip(0),
        copy(BACK, OFFSCREEN, 0),
        fill(FRONT, 0),
        (BACK, S_GET_BLT_STATUS, vec![Arg::I(DDGBS_CANBLT)]),
        (BACK, S_GET_BLT_STATUS, vec![Arg::I(DDGBS_ISBLTDONE)]),
        fill(BACK, 0),
        copy(OFFSCREEN, BACK, 0),
        fill(BACK, DDBLT_WAIT),
        flip(DDFLIP_NOVSYNC),
        copy(OFFSCREEN, BACK, DDBLTFAST_WAIT),
        flip(0),
        (DD, DD_FLIP_TO_GDI_SURFACE, vec![]),
        fill(FRONT, 0),
        fill(BACK, 0),
        copy(SOURCE, BACK, 0),
    ];
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        let get_back = [Arg::At(CAPS), Arg::At(BACK)];
        c.com(a, l, FRONT, S_GET_ATTACHED_SURFACE, &get_back)?;
        for (at, (slot, _)) in DESCS.into_iter().zip(surfaces) {
            let create = [Arg::At(at), Arg::At(slot), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        }
        let frame = [Arg::I(DDWAITVB_BLOCKEND), Arg::I(0)];
        c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &frame)?;
        for (on, method, args) in &calls {
            c.com(a, l, *on, *method, args)?;
            a.inc(dword_ptr(l.at(POLLS)))?;
        }
        finish(a, l)
    });
    let no = DDERR_WASSTILLDRAWING;
    let s3 = [0, 0, 0, no, 0, no, no, 0, 0, 0, 0, 0, 0, no, 0];
    let frames = [0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 3, 4];
    // The second flip shows at once, and the third is refused for the first.
    // On the Voodoo3 the second is refused too, as the chain isn't a 3D one
    // (`fixtures/probe-flip-chains`).
    let svga = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, no, 0, 0, 0, 0];
    let voodoo3 = [0, 0, 0, 0, 0, 0, 0, 0, no, 0, no, 0, 0, 0, 0];
    let cards = [
        (FlipCard::S3, s3, Some(frames)),
        (FlipCard::Virge, s3, Some(frames)),
        (FlipCard::Svga, svga, Some([0; 14])),
        (FlipCard::Voodoo3, voodoo3, None),
        (FlipCard::ToadForce, [0; 15], None),
    ];
    for (card, answers, frames) in cards {
        let mut cpu = machine_with_card("flip_and_blits", program.clone(), card);
        let mut times = Vec::new();
        run_flip_queue(&mut cpu, data, calls.len(), &mut times);
        let got = results(&mut cpu, data, 24);
        assert_eq!(got[6..9], [0; 3], "{card:?}: the surfaces are made");
        assert_eq!(got[9..], answers, "{card:?}");
        if let Some(frames) = frames {
            assert_eq!(in_frames(&mut cpu, &times), frames, "{card:?}");
        }
    }
}

/// The slot of the texture in `beside_the_chain_program`.
const TEXTURE: u32 = PALETTE;

/// From a frame's start, a flip, then Lock with a flag of 0 of a plain
/// surface in video memory, of one in system memory and of a texture; a
/// second flip, and GetDC of the back buffer. POLLS counts the calls.
fn beside_the_chain_program(chain: Chain) -> (Vec<u8>, u32) {
    let mut d = chain_data(chain);
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, LOCKED, 108);
    let surfaces = [
        (OFFSCREEN, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY),
        (SOURCE, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY),
        (TEXTURE, DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY),
    ];
    for (at, (_, caps)) in DESCS.into_iter().zip(surfaces) {
        plain_desc(&mut d, at, (64, 64, 16));
        put32(&mut d, at + 0x68, caps);
    }
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        let get_back = [Arg::At(CAPS), Arg::At(BACK)];
        c.com(a, l, FRONT, S_GET_ATTACHED_SURFACE, &get_back)?;
        for (at, (slot, _)) in DESCS.into_iter().zip(surfaces) {
            let create = [Arg::At(at), Arg::At(slot), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        }
        let frame = [Arg::I(DDWAITVB_BLOCKEND), Arg::I(0)];
        c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &frame)?;
        a.inc(dword_ptr(l.at(POLLS)))?;
        let flip = [Arg::I(0), Arg::I(0)];
        c.com(a, l, FRONT, S_FLIP, &flip)?;
        a.inc(dword_ptr(l.at(POLLS)))?;
        for (slot, _) in surfaces {
            let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(0), Arg::I(0)];
            c.com(a, l, slot, S_LOCK, &lock)?;
            a.inc(dword_ptr(l.at(POLLS)))?;
        }
        c.com(a, l, FRONT, S_FLIP, &flip)?;
        a.inc(dword_ptr(l.at(POLLS)))?;
        c.com(a, l, BACK, S_GET_DC, &[Arg::At(SURFACE_DC)])?;
        a.inc(dword_ptr(l.at(POLLS)))?;
        finish(a, l)
    })
}

/// While a flip of a 16-bit 3D chain is still to show, the Voodoo3's driver
/// holds the surfaces in video memory beside the chain as well: Lock of a
/// plain one is refused, and of a texture waits, without DDLOCK_WAIT too.
/// GetDC of the back buffer waits as well (`fixtures/probe-flip-pending`).
/// Beside other chains it holds the texture alone, and the second flip goes
/// ahead after that wait (`fixtures/probe-flip-chains`). After a flip that
/// copied it holds nothing. The S3 holds only the back buffer, which is the
/// one still on the screen. The ToadForce holds none of these, only the
/// front buffer, and the plain SVGA none at all (`held_by_flip`).
#[test]
fn a_flip_still_to_show_holds_the_surfaces_each_card_does() {
    let refused = DDERR_WASSTILLDRAWING;
    let texture = ([0; 6], [0, 0, 0, 1, 1, 2]);
    let all = ([0, refused, 0, 0, 0, 0], [0, 0, 0, 1, 1, 2]);
    let none = ([0; 6], [0, 0, 0, 0, 1, 1]);
    let one = ([0, 0, 0, 0, refused, 0], [0; 6]);
    let cards = [
        (FlipCard::Svga, Chain::Plain8, one),
        (FlipCard::S3, Chain::Plain8, (one.0, [0, 0, 0, 0, 0, 1])),
        (FlipCard::Voodoo3, Chain::Device16, all),
        (FlipCard::Voodoo3, Chain::Plain16, texture),
        (FlipCard::Voodoo3, Chain::Plain8, texture),
        (FlipCard::Voodoo3, Chain::Copied, ([0; 6], [0, 0, 0, 0, 1, 1])),
        (FlipCard::ToadForce, Chain::Device16, none),
        (FlipCard::ToadForce, Chain::Plain8, none),
    ];
    for (card, chain, (answers, frames)) in cards {
        let (program, data) = beside_the_chain_program(chain);
        let mut cpu = machine_with_card("flip_holds", program, card);
        let mut times = Vec::new();
        run_flip_queue(&mut cpu, data, 7, &mut times);
        let got = results(&mut cpu, data, 16);
        assert_eq!(got[6..9], [0; 3], "{card:?}: the surfaces are made");
        assert_eq!(got[10..], answers, "{card:?} {chain:?}");
        let returned = in_frames(&mut cpu, &times);
        assert_eq!(returned, frames, "{card:?} {chain:?}");
    }
}

/// The ToadForce holds the front buffer of a chain, and not every primary
/// surface: with a flip still to show, Lock with a flag of 0 takes the one
/// that a second DirectDraw object has without back buffers, and is refused
/// for the chain's front buffer. That is the emulator's choice: no probe has
/// two such objects. After a flip that copied, the front buffer is free too,
/// as on the ViRGE (`fixtures/probe-flip-pending`) and on the Voodoo3
/// (`fixtures/probe-flip-chains`).
#[test]
fn a_flip_on_the_toadforce_leaves_another_objects_primary_surface_free() {
    const OTHER_DD: u32 = SOURCE;
    const OTHER_PRIMARY: u32 = OFFSCREEN;
    let chains = [(Chain::Plain8, DDERR_WASSTILLDRAWING), (Chain::Copied, 0)];
    for (chain, front) in chains {
        let mut d = chain_data(chain);
        put32(&mut d, LOCKED, 108);
        let caps = DDSCAPS_PRIMARYSURFACE;
        desc(&mut d, DESCS[0], DDSD_CAPS, caps, 0, 0, 0);
        let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
            let mut c = Calls { next: 0 };
            start_flip_chain(a, l, &mut c)?;
            let other = [Arg::I(0), Arg::At(OTHER_DD), Arg::I(0)];
            c.api(a, l, DIRECT_DRAW_CREATE, &other)?;
            let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
            c.com(a, l, OTHER_DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
            let create = [Arg::At(DESCS[0]), Arg::At(OTHER_PRIMARY), Arg::I(0)];
            c.com(a, l, OTHER_DD, DD_CREATE_SURFACE, &create)?;
            let frame = [Arg::I(DDWAITVB_BLOCKEND), Arg::I(0)];
            c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &frame)?;
            c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(0)])?;
            for slot in [OTHER_PRIMARY, FRONT] {
                let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(0), Arg::I(0)];
                c.com(a, l, slot, S_LOCK, &lock)?;
            }
            finish(a, l)
        });
        let mut cpu = machine_with_card("two_primaries", program, FlipCard::ToadForce);
        run_until_done(&mut cpu, data);
        let got = results(&mut cpu, data, 12);
        assert_eq!(got[5..10], [0; 5], "{chain:?}: the objects");
        assert_eq!(got[10..], [0, front], "{chain:?}");
    }
}

/// The texture's description in the programs that make no other surface
/// beside the chain.
const TEXTURE_DESC: u32 = DESCS[0];

/// The data of a program that makes a flip chain and a texture in video
/// memory, which it locks.
fn chain_and_texture_data(chain: Chain) -> Vec<u8> {
    let mut d = chain_data(chain);
    put32(&mut d, LOCKED, 108);
    plain_desc(&mut d, TEXTURE_DESC, (64, 64, 16));
    let caps = DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY;
    put32(&mut d, TEXTURE_DESC + 0x68, caps);
    d
}

/// What the second thread of `call_beside_flips_program` calls.
#[derive(Clone, Copy, Debug)]
enum Beside {
    Lock,
    GetDc,
    /// Lock and Unlock of the back buffer.
    LockBack,
}

/// Where the first thread of `call_beside_flips_program` gathers what its
/// later flips returned.
const FLIP_ERRORS: u32 = 0x8A8;

/// Three flips, then a second thread that locks a texture in video memory
/// or the back buffer, or takes the texture's DC, and counts in WORKER once
/// it has, while the first goes on flipping without end and counts those
/// flips in FRAMES.
fn call_beside_flips_program(call: Beside, chain: Chain) -> (Vec<u8>, u32) {
    const CREATE_THREAD: usize = 3;
    let kernel32: (&str, &[&str]) = ("KERNEL32.dll", &["CreateThread"]);
    let imports = [USER32, DDRAW, kernel32];
    let mut d = chain_and_texture_data(chain);
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    program(&imports, &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        let get_back = [Arg::At(CAPS), Arg::At(BACK)];
        c.com(a, l, FRONT, S_GET_ATTACHED_SURFACE, &get_back)?;
        let create = [Arg::At(TEXTURE_DESC), Arg::At(TEXTURE), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        let flip = [Arg::I(0), Arg::I(DDFLIP_WAIT)];
        for _ in 0..3 {
            c.com(a, l, FRONT, S_FLIP, &flip)?;
        }
        start_worker_after(a, l, CREATE_THREAD, |a| {
            let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)];
            match call {
                Beside::Lock => c.com(a, l, TEXTURE, S_LOCK, &lock),
                Beside::GetDc => c.com(a, l, TEXTURE, S_GET_DC, &[Arg::At(SURFACE_DC)]),
                Beside::LockBack => {
                    c.com(a, l, BACK, S_LOCK, &lock)?;
                    c.com(a, l, BACK, S_UNLOCK, &[Arg::I(0)])
                }
            }
        })?;
        let mut again = a.create_label();
        a.set_label(&mut again)?;
        c.com(a, l, FRONT, S_FLIP, &flip)?;
        a.or(dword_ptr(l.at(FLIP_ERRORS)), eax)?;
        a.inc(dword_ptr(l.at(FRAMES)))?;
        a.jmp(again)
    })
}

/// Lock and GetDC return while another thread flips without end, which
/// always has a flip to show. Its flips don't fail with DDERR_SURFACEBUSY
/// for a Lock of the back buffer that still waits
/// (`fixtures/probe-flip-pending`, two threads).
#[test]
fn calls_return_while_another_thread_goes_on_flipping() {
    for call in [Beside::Lock, Beside::GetDc, Beside::LockBack] {
        for chain in [Chain::Plain8, Chain::Device16] {
            returns_beside_flips(call, chain);
        }
    }
}

fn returns_beside_flips(call: Beside, chain: Chain) {
    let (program, data) = call_beside_flips_program(call, chain);
    let test = format!("{call:?}_beside_flips_{chain:?}");
    let mut cpu = machine_with_card(&test, program, FlipCard::Voodoo3);
    for _ in 0..400_000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 200);
        run_batch(&mut cpu, &mut NoHook, false);
        if cpu.cr0 & 0x8000_0001 != 0x8000_0001 {
            continue;
        }
        let flips = peek(&cpu, data + FRAMES);
        assert!(flips <= 10, "{call:?} waits after {flips} more flips");
        if peek(&cpu, data + WORKER) > 0 {
            // The buffer, the texture, the three flips and the second
            // thread's call.
            let got = results(&mut cpu, data, 11);
            assert_eq!(got[5..], [0; 6]);
            assert_eq!(peek(&cpu, data + FLIP_ERRORS), 0, "{call:?}");
            return;
        }
    }
    panic!("{call:?} didn't return");
}

/// The slots of the chain's two back buffers, as GetAttachedSurface gives
/// them, in `chain_of_two_program`.
const BACKS: [u32; 2] = [BACK, OFFSCREEN];

/// From a frame's start, a flip in a chain with two back buffers for each
/// of `flips`, with those flags, to the second one if it says so, then Lock
/// with a flag of 0 of the first back buffer, of the second and of the
/// front buffer. POLLS is 2 once it has flipped, a few thousand
/// instructions before the first Lock.
fn chain_of_two_program(flips: &[(bool, u32)], chain: Chain) -> (Vec<u8>, u32) {
    let mut d = chain_data(chain);
    put32(&mut d, DESC + 0x14, 2);
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, NEXT_CAPS, DDSCAPS_FLIP);
    put32(&mut d, LOCKED, 108);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        let after = [(FRONT, CAPS, BACKS[0]), (BACKS[0], NEXT_CAPS, BACKS[1])];
        for (of, caps, to) in after {
            let get = [Arg::At(caps), Arg::At(to)];
            c.com(a, l, of, S_GET_ATTACHED_SURFACE, &get)?;
        }
        let frame = [Arg::I(DDWAITVB_BLOCKEND), Arg::I(0)];
        c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &frame)?;
        for &(named, flags) in flips {
            let target = if named { Arg::Val(BACKS[1]) } else { Arg::I(0) };
            c.com(a, l, FRONT, S_FLIP, &[target, Arg::I(flags)])?;
        }
        a.mov(dword_ptr(l.at(POLLS)), 2)?;
        a.mov(ecx, 2_000)?;
        let mut pause = a.create_label();
        a.set_label(&mut pause)?;
        a.dec(ecx)?;
        a.jnz(pause)?;
        for slot in [BACKS[0], BACKS[1], FRONT] {
            let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(0), Arg::I(0)];
            c.com(a, l, slot, S_LOCK, &lock)?;
        }
        finish(a, l)
    })
}

/// With two back buffers, only the one that took the picture still on the
/// screen is held: the last after a plain flip, and the target of a flip
/// that names one, as with the ViRGE's driver
/// (`fixtures/probe-flip-pending`). The Voodoo3 holds the front buffer as
/// well, which has the picture still to show, and the first back buffer too
/// if it has DDSCAPS_3DDEVICE (`fixtures/probe-flip-chains`). The ToadForce
/// holds the front buffer alone: its display no longer reads the others. A
/// machine loaded from a state saved after the flip holds the same.
#[test]
fn a_flip_holds_the_buffer_it_takes_off_the_screen() {
    use rust_dos::savestate::machine as snapshot;
    let refused = DDERR_WASSTILLDRAWING;
    let cases = [
        (FlipCard::ToadForce, Chain::Plain8, 0),
        (FlipCard::ToadForce, Chain::Device16, 0),
        (FlipCard::Voodoo3, Chain::Plain8, 0),
        (FlipCard::Voodoo3, Chain::Plain16, 0),
        (FlipCard::Voodoo3, Chain::Device8, refused),
        (FlipCard::Voodoo3, Chain::Device16, refused),
    ];
    let cases = cases.iter().flat_map(|c| [(c, false), (c, true)]);
    for (&(card, chain, first), named) in cases {
        let (program, data) = chain_of_two_program(&[(named, 0)], chain);
        let mut cpu = machine_with_card("chain_of_two", program.clone(), card);
        run_flip_queue(&mut cpu, data, 2, &mut Vec::new());
        assert_eq!(
            peek(&cpu, data + RESULTS + 4 * 10),
            0,
            "no Lock has failed yet"
        );
        let state = snapshot::save(&cpu);
        let mut loaded = machine_with_card("chain_of_two_loaded", program, card);
        snapshot::load(&mut loaded, &state).unwrap();
        for cpu in [&mut cpu, &mut loaded] {
            run_until_done(cpu, data);
            let got = results(cpu, data, 12);
            let case = format!("{card:?} {chain:?} named {named}");
            assert_eq!(got[5..9], [0; 4], "{case}");
            let taken = if card == FlipCard::ToadForce { 0 } else { refused };
            assert_eq!(got[9..], [first, taken, refused], "{case}");
        }
    }
}

/// With a flip still to show, the Voodoo3's driver refuses one with
/// DDFLIP_NOVSYNC as any other, but for a 16-bit 3D chain. From a refused
/// flip on, it holds the buffer that was to be shown and lets go of the one
/// still on the screen (`fixtures/probe-flip-chains`).
#[test]
fn a_refused_flip_holds_the_buffer_it_was_to_show_on_the_voodoo3() {
    let no = DDERR_WASSTILLDRAWING;
    let cases = [
        (Chain::Plain8, false, [no, no, 0, no]),
        (Chain::Plain8, true, [no, 0, no, no]),
        (Chain::Plain16, false, [no, no, 0, no]),
        (Chain::Device8, false, [no, no, no, no]),
        (Chain::Device16, false, [0, no, no, no]),
    ];
    for flags in [0, DDFLIP_NOVSYNC] {
        for (chain, named, answers) in cases {
            let (program, data) = chain_of_two_program(&[(false, 0), (named, flags)], chain);
            if chain == Chain::Device16 && flags == 0 {
                // The second flip waits here, for a queue of one.
                continue;
            }
            let mut cpu = machine_with_card("refused_flip", program, FlipCard::Voodoo3);
            run_until_done(&mut cpu, data);
            let got = results(&mut cpu, data, 13);
            let case = format!("{chain:?} named {named}, flags {flags:X}");
            assert_eq!(got[5..9], [0; 4], "{case}");
            assert_eq!(got[9..], answers, "{case}");
        }
    }
}

/// The flips still to show go with the mode they were made in: Lock of a
/// surface made after a mode change isn't refused for them.
#[test]
fn a_mode_change_ends_the_flips_still_to_show() {
    for card in [FlipCard::Voodoo3, FlipCard::ToadForce] {
        let mut d = chain_and_texture_data(Chain::Device16);
        // A plain surface: Lock of a texture would wait instead.
        let caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY;
        put32(&mut d, TEXTURE_DESC + 0x68, caps);
        let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
            let mut c = Calls { next: 0 };
            start_flip_chain(a, l, &mut c)?;
            let frame = [Arg::I(DDWAITVB_BLOCKEND), Arg::I(0)];
            c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &frame)?;
            for _ in 0..3 {
                c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(0)])?;
            }
            let mode = [Arg::I(640), Arg::I(480), Arg::I(16)];
            c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
            let create = [Arg::At(TEXTURE_DESC), Arg::At(OFFSCREEN), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
            let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(0), Arg::I(0)];
            c.com(a, l, OFFSCREEN, S_LOCK, &lock)?;
            finish(a, l)
        });
        let mut cpu = machine_with_card("flips_and_a_mode_change", program, card);
        run_until_done(&mut cpu, data);
        assert_eq!(results(&mut cpu, data, 12)[5..], [0; 7], "{card:?}");
    }
}

/// A state saved with a flip still to show goes on as the machine did: each
/// later call returns with the same result at the same emulated time.
#[test]
fn queued_flips_survive_a_save_state() {
    use rust_dos::savestate::machine as snapshot;
    for card in [FlipCard::Voodoo3, FlipCard::ToadForce] {
        let (program, data) = flip_queue_program(Chain::Device16);
        let mut cpu = machine_with_card("flip_queue_state", program.clone(), card);
        let mut times = Vec::new();
        run_flip_queue(&mut cpu, data, 4, &mut times);
        let state = snapshot::save(&cpu);
        let mut other = machine_with_card("flip_queue_state_loaded", program, card);
        snapshot::load(&mut other, &state).unwrap();
        let mut loaded = times.clone();
        run_flip_queue(&mut cpu, data, 9, &mut times);
        run_flip_queue(&mut other, data, 9, &mut loaded);
        assert_eq!(loaded, times, "{card:?}");
        assert_eq!(results(&mut other, data, 15), results(&mut cpu, data, 15));
    }
}

#[test]
fn flip_status_polled_with_nothing_in_between_waits_for_the_frame() {
    // GetFlipStatus of the back buffer right after a flip: the flip is
    // still to show, as on Windows. A loop that only asks waits for the
    // frame at its 16th call, which then finds the flip done.
    let (program, data) = polling_program(Poll::FlipStatus(DDGFS_ISFLIPDONE), Between::Nothing);
    let mut cpu = machine("flip_status_polling", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 8)[1..], [0; 7]);
    assert_eq!(peek(&cpu, data + FIRST), DDERR_WASSTILLDRAWING);
    assert_eq!(peek(&cpu, data + LAST), 0);
    assert_eq!(peek(&cpu, data + POLLS), 16, "calls of GetFlipStatus");
}

#[test]
fn flip_status_polled_with_work_in_between_runs_every_call() {
    // DDGFS_CANFLIP the same: a flip would fail until the frame. With
    // more to do between two calls, each call runs.
    let (program, data) = polling_program(Poll::FlipStatus(DDGFS_CANFLIP), Between::Work(1500));
    let mut cpu = machine("flip_status_polling_work", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 8)[1..], [0; 7]);
    assert_eq!(peek(&cpu, data + FIRST), DDERR_WASSTILLDRAWING);
    assert_eq!(peek(&cpu, data + LAST), 0);
    let polls = peek(&cpu, data + POLLS);
    assert!(polls > 50, "{polls} calls of GetFlipStatus");
}

const DDERR_SURFACEBUSY: u32 = 0x8876_01AE;
const DDERR_NOTLOCKED: u32 = 0x8876_0248;

#[test]
fn flip_status_says_a_locked_chain_cant_flip() {
    // With the back buffer locked, Flip would fail with
    // DDERR_SURFACEBUSY, and DDGFS_CANFLIP says so; DDGFS_ISFLIPDONE
    // doesn't, since no flip is pending. Once unlocked, it can flip.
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
    put32(&mut d, LOCKED, 108);
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 320, 200))?;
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
        c.com(a, l, BACK, S_GET_FLIP_STATUS, &[Arg::I(DDGFS_CANFLIP)])?;
        c.com(a, l, BACK, S_GET_FLIP_STATUS, &[Arg::I(DDGFS_ISFLIPDONE)])?;
        c.com(a, l, BACK, S_UNLOCK, &[Arg::I(0)])?;
        c.com(a, l, FRONT, S_GET_FLIP_STATUS, &[Arg::I(DDGFS_CANFLIP)])?;
        finish(a, l)
    });
    let mut cpu = machine("flip_status_locked", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 11);
    assert_eq!(r[1..7], [0; 6]);
    assert_eq!(r[7..], [DDERR_SURFACEBUSY, 0, 0, 0]);
}

/// Windows 98 SE rounds the rows of a system-memory offscreen surface
/// up to 8 bytes (fixtures/probe-ddraw-sysmem-pitch): 350 pixels of 16
/// bits take 704 bytes, 3 of 8 bits take 8.
#[test]
fn a_system_memory_surface_has_rows_of_a_multiple_of_8_bytes() {
    check_system_memory_pitches(DDSCAPS_OFFSCREENPLAIN, 8);
    check_system_memory_pitches(DDSCAPS_TEXTURE, 8);
    // They also take a format that isn't the screen's.
    for (width, format) in [(3, 8), (3, 24)] {
        check_system_memory_pitch(DDSCAPS_OFFSCREENPLAIN, 8, 16, width, format);
        check_system_memory_pitch(DDSCAPS_TEXTURE, 8, 16, width, format);
    }
}

/// With DDSCAPS_SYSTEMMEMORY alone the rows are rounded up to 4 bytes
/// (fixtures/probe-ddraw-text-surface): 350 pixels of 16 bits take 700.
/// Midtown Madness reads its race's texts from such a surface with rows
/// of the width times two bytes, so padding slants them.
#[test]
fn a_system_memory_surface_without_a_use_has_rows_of_a_multiple_of_4_bytes() {
    check_system_memory_pitches(0, 4);
    check_system_memory_pitches(DDSCAPS_3DDEVICE, 4);
    check_system_memory_pitches(DDSCAPS_OWNDC, 4);
    check_system_memory_pitches(DDSCAPS_3DDEVICE | DDSCAPS_OWNDC, 4);
    check_system_memory_pitches(DDSCAPS_BACKBUFFER, 4);
}

/// Check the rows of system memory surfaces with the caps `kind` added,
/// in full-screen modes of 8, 16 and 32 bits.
fn check_system_memory_pitches(kind: u32, align: u32) {
    for (mode, width, format) in [(8, 3, 0), (16, 58, 0), (16, 350, 0), (16, 350, 16), (32, 3, 0)] {
        check_system_memory_pitch(kind, align, mode, width, format);
    }
}

/// Make a system memory surface with the caps `kind` added in a mode of
/// `mode` bits, with a pixel format of `format` bits unless that is 0,
/// and check that Lock gives rows of the width rounded up to `align`
/// bytes.
fn check_system_memory_pitch(kind: u32, align: u32, mode: u32, width: u32, format: u32) {
    let mut d = data();
    let mut flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    if format != 0 {
        flags |= DDSD_PIXELFORMAT;
    }
    desc(&mut d, DESC, flags, kind | DDSCAPS_SYSTEMMEMORY, width, 4, 0);
    if format != 0 {
        let masks = match format {
            8 => [0; 3],
            16 => [0xF800, 0x07E0, 0x001F],
            _ => [0xFF_0000, 0xFF00, 0xFF],
        };
        let pf = DESC + 0x48;
        put32(&mut d, pf, 32);
        put32(&mut d, pf + 4, if format == 8 { 0x60 } else { 0x40 });
        put32(&mut d, pf + 12, format);
        for (i, m) in masks.iter().enumerate() {
            put32(&mut d, pf + 16 + 4 * i as u32, *m);
        }
    }
    put32(&mut d, LOCKED, 108);
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 320, 200))?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        let size = [Arg::I(640), Arg::I(480), Arg::I(mode)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &size)?;
        let create = [Arg::At(DESC), Arg::At(OFFSCREEN), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)];
        c.com(a, l, OFFSCREEN, S_LOCK, &lock)?;
        c.com(a, l, OFFSCREEN, S_UNLOCK, &[Arg::I(0)])?;
        finish(a, l)
    });
    let mut cpu = machine(&format!("sysmem_pitch_{kind}_{mode}_{width}_{format}"), program);
    run_until_done(&mut cpu, data);
    let what = format!("caps {kind:X}, mode of {mode} bits, {width} pixels, format {format}");
    assert_eq!(results(&mut cpu, data, 7)[1..], [0; 6], "{what}");
    // DDSURFACEDESC: lPitch at 10h, the format's dwRGBBitCount at 54h.
    let bits = peek(&cpu, data + LOCKED + 0x54);
    assert_eq!(bits, if format == 0 { mode } else { format }, "{what}");
    let row = (width * bits).div_ceil(8);
    let pitch = peek(&cpu, data + LOCKED + 0x10);
    assert_eq!(pitch, row.next_multiple_of(align), "{what}");
}

/// GetFlipStatus of a surface that doesn't flip gives DD_OK for both
/// flags on Windows 98 SE (DDMIP6.EXE in
/// fixtures/probe-ddraw-attach-mipmap/), where it used to give
/// DDERR_NOTFLIPPABLE.
#[test]
fn get_flip_status_of_a_surface_that_doesnt_flip_succeeds() {
    let mut d = data();
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    let caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    desc(&mut d, DESC, flags, caps, 8, 4, 0);
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 320, 200))?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        let create = [Arg::At(DESC), Arg::At(OFFSCREEN), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        for flags in [DDGFS_CANFLIP, DDGFS_ISFLIPDONE] {
            c.com(a, l, OFFSCREEN, S_GET_FLIP_STATUS, &[Arg::I(flags)])?;
        }
        finish(a, l)
    });
    let mut cpu = machine("flip_status_not_flipping", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 5)[1..], [0; 4]);
}

const DDERR_NODC: u32 = 0x8876_024A;

#[test]
fn release_dc_lets_go_of_the_dc_whatever_handle_it_is_given() {
    // Adrenix gives ReleaseDC the address of its HDC variable instead of
    // the HDC (issue 916). Windows 98 releases the DC all the same, so
    // the surface can be locked after; a second ReleaseDC has no DC to
    // release. The usual call, with the HDC itself, releases it too.
    let mut d = data();
    desc(
        &mut d,
        DESC,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT,
        DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY,
        8,
        8,
        0,
    );
    put32(&mut d, LOCKED, 108);
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 320, 200))?;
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
            &[Arg::At(DESC), Arg::At(OFFSCREEN), Arg::I(0)],
        )?;
        c.com(a, l, OFFSCREEN, S_GET_DC, &[Arg::At(SURFACE_DC)])?;
        c.com(a, l, OFFSCREEN, S_RELEASE_DC, &[Arg::At(SURFACE_DC)])?;
        c.com(
            a,
            l,
            OFFSCREEN,
            S_LOCK,
            &[Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)],
        )?;
        c.com(a, l, OFFSCREEN, S_UNLOCK, &[Arg::I(0)])?;
        c.com(a, l, OFFSCREEN, S_RELEASE_DC, &[Arg::At(SURFACE_DC)])?;
        c.com(a, l, OFFSCREEN, S_GET_DC, &[Arg::At(SURFACE_DC)])?;
        c.com(a, l, OFFSCREEN, S_RELEASE_DC, &[Arg::Val(SURFACE_DC)])?;
        c.com(
            a,
            l,
            OFFSCREEN,
            S_LOCK,
            &[Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)],
        )?;
        c.com(a, l, OFFSCREEN, S_UNLOCK, &[Arg::I(0)])?;
        finish(a, l)
    });
    let mut cpu = machine("release_dc_any_handle", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 13);
    assert_ne!(peek(&cpu, data + SURFACE_DC), 0, "GetDC gave no DC");
    assert_eq!(r[1..8], [0; 7]);
    assert_eq!(r[8..], [DDERR_NODC, 0, 0, 0, 0]);
}

/// GetDC's DC of a 4x1 system memory surface with the caps `caps`
/// (DDSCAPS_TEXTURE or DDSCAPS_OFFSCREENPLAIN), `bits` bits a pixel and
/// the masks `rgba` (DDPF_RGB, with DDPF_ALPHAPIXELS when there is an
/// alpha mask): the compression and bit fields that GetObject gives for
/// the DIB section the DC has selected, and, after SetPixelV of white,
/// red, green and blue there, the surface's first 8 bytes as four
/// 16-bit words, read through Lock.
fn get_dc_pixels(caps: u32, bits: u32, rgba: [u32; 4]) -> (u32, [u32; 3], [u16; 4]) {
    // The DIBSECTION, where other tests keep palette entries.
    const SECTION: u32 = ENTRIES;
    const SET_PIXEL_V: usize = 3;
    const GET_CURRENT_OBJECT: usize = 4;
    const GET_OBJECT_A: usize = 5;
    const OBJ_BITMAP: u32 = 7;
    let mut d = data();
    desc(
        &mut d,
        DESC,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT,
        caps | DDSCAPS_SYSTEMMEMORY,
        4,
        1,
        0,
    );
    let pf = DESC + 0x48;
    put32(&mut d, pf, 32);
    put32(&mut d, pf + 4, if rgba[3] != 0 { 0x41 } else { 0x40 });
    put32(&mut d, pf + 12, bits);
    for (i, m) in rgba.iter().enumerate() {
        put32(&mut d, pf + 16 + 4 * i as u32, *m);
    }
    put32(&mut d, LOCKED, 108);
    let gdi = ["SetPixelV", "GetCurrentObject", "GetObjectA"];
    let dlls = [USER32, DDRAW, ("GDI32.DLL", &gdi[..])];
    let (program, data) = program(&dlls, &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        let create = [Arg::At(DESC), Arg::At(OFFSCREEN), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        c.com(a, l, OFFSCREEN, S_GET_DC, &[Arg::At(SURFACE_DC)])?;
        let current = [Arg::Val(SURFACE_DC), Arg::I(OBJ_BITMAP)];
        c.api(a, l, GET_CURRENT_OBJECT, &current)?;
        // GetObjectA of the bitmap that GetCurrentObject gave (r[5]).
        let object = [Arg::Val(RESULTS + 4 * 5), Arg::I(84), Arg::At(SECTION)];
        c.api(a, l, GET_OBJECT_A, &object)?;
        for (x, color) in [0xFF_FFFF, 0xFF, 0xFF00, 0xFF_0000].into_iter().enumerate() {
            let set = [Arg::Val(SURFACE_DC), Arg::I(x as u32), Arg::I(0), Arg::I(color)];
            c.api(a, l, SET_PIXEL_V, &set)?;
        }
        c.com(a, l, OFFSCREEN, S_RELEASE_DC, &[Arg::Val(SURFACE_DC)])?;
        let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)];
        c.com(a, l, OFFSCREEN, S_LOCK, &lock)?;
        a.mov(esi, dword_ptr(l.at(LOCKED + 0x24)))?;
        a.mov(eax, dword_ptr(esi))?;
        a.mov(dword_ptr(l.at(PIXELS)), eax)?;
        a.mov(eax, dword_ptr(esi + 4))?;
        a.mov(dword_ptr(l.at(PIXELS + 4)), eax)?;
        c.com(a, l, OFFSCREEN, S_UNLOCK, &[Arg::I(0)])?;
        finish(a, l)
    });
    // A folder of its own for each surface, as tests run at once.
    let name = format!("get_dc_pixels_{caps:X}_{bits}_{:X}_{:X}", rgba[0], rgba[3]);
    let mut cpu = machine(&name, program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 14);
    // DirectDrawCreate to GetDC, then the DC's bitmap (r[5]) and the 84
    // bytes of its DIBSECTION, the four SetPixelV, then ReleaseDC, Lock
    // and Unlock.
    assert_eq!(r[1..5], [0, 0, 0, 0]);
    assert_ne!(r[5], 0);
    assert_eq!(r[6..14], [84, 1, 1, 1, 1, 0, 0, 0]);
    let compression = peek(&cpu, data + SECTION + 40);
    let fields = [64, 68, 72].map(|at| peek(&cpu, data + SECTION + at));
    let (a, b) = (peek(&cpu, data + PIXELS), peek(&cpu, data + PIXELS + 4));
    let pixels = [a as u16, (a >> 16) as u16, b as u16, (b >> 16) as u16];
    (compression, fields, pixels)
}

#[test]
fn gdi_draws_5_5_5_on_a_16_bit_surface_that_is_not_5_6_5() {
    // Windows 98 SE gives the DC of a 16-bit surface in system memory
    // that isn't 5-6-5 a BI_RGB DIB section, whose bit fields GetObject
    // gives as 0, and GDI draws on it as 5-5-5, whatever the surface's
    // masks. A 5-6-5 surface's is BI_BITFIELDS with its masks. Windows
    // makes no A4R4G4B4 plain surface, and B5G6R5 and A8R3G3B2 ones
    // only as textures (fixtures/probe-getdc-16-bit). Lemmings
    // Revolution fills its A4R4G4B4 textures through GetDC and converts
    // them from 5-5-5.
    const TEXTURE: u32 = DDSCAPS_TEXTURE;
    const PLAIN: u32 = DDSCAPS_OFFSCREENPLAIN;
    let x555 = (0, [0; 3], [0x7FFF, 0x7C00, 0x03E0, 0x001F]);
    let a4r4g4b4 = [0x0F00, 0x00F0, 0x000F, 0xF000];
    let a1r5g5b5 = [0x7C00, 0x03E0, 0x001F, 0x8000];
    let x1r5g5b5 = [0x7C00, 0x03E0, 0x001F, 0];
    let b5g6r5 = [0x001F, 0x07E0, 0xF800, 0];
    let a8r3g3b2 = [0x00E0, 0x001C, 0x0003, 0xFF00];
    for rgba in [a4r4g4b4, a1r5g5b5, x1r5g5b5, b5g6r5, a8r3g3b2] {
        assert_eq!(get_dc_pixels(TEXTURE, 16, rgba), x555, "texture {rgba:04X?}");
    }
    for rgba in [a1r5g5b5, x1r5g5b5] {
        assert_eq!(get_dc_pixels(PLAIN, 16, rgba), x555, "plain {rgba:04X?}");
    }
    let r5g6b5 = [0xF800, 0x07E0, 0x001F, 0];
    let rgb565 = (3, [0xF800, 0x07E0, 0x001F], [0xFFFF, 0xF800, 0x07E0, 0x001F]);
    assert_eq!(get_dc_pixels(TEXTURE, 16, r5g6b5), rgb565);
    assert_eq!(get_dc_pixels(PLAIN, 16, r5g6b5), rgb565);
}

#[test]
fn a_32_bit_surfaces_dc_has_a_bi_rgb_section_with_no_bit_fields() {
    // Windows 98 SE gives a 32-bit surface's DC a BI_RGB DIB section,
    // whose bit fields GetObject gives as 0 (fixtures/probe-getdc-16-bit).
    // The first two pixels, white and red, as 16-bit words.
    let rgba = [0xFF_0000, 0xFF00, 0xFF, 0];
    let x8r8g8b8 = (0, [0; 3], [0xFFFF, 0x00FF, 0x0000, 0x00FF]);
    assert_eq!(get_dc_pixels(DDSCAPS_OFFSCREENPLAIN, 32, rgba), x8r8g8b8);
}

/// Full screen with a back buffer made on its own (DDSCAPS_BACKBUFFER
/// with a size) and attached to a plain primary surface, as Glover makes
/// its flip chain: a pixel written to the back buffer and a flip of the
/// primary that shows it. The back buffer has `back_caps` besides
/// DDSCAPS_BACKBUFFER. The two surfaces' caps go to CAPS after the
/// attach. With `again` the back buffer was detached before and is
/// attached for the second time.
fn attached_back_buffer_program(back_caps: u32, again: bool) -> (Vec<u8>, u32) {
    let mut d = data();
    desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    let back_desc = DESC + 0x70;
    desc(
        &mut d,
        back_desc,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT,
        DDSCAPS_BACKBUFFER | back_caps,
        320,
        200,
        0,
    );
    put32(&mut d, LOCKED, 108);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 320, 200))?;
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
            DD_CREATE_SURFACE,
            &[Arg::At(back_desc), Arg::At(BACK), Arg::I(0)],
        )?;
        c.com(a, l, FRONT, S_ADD_ATTACHED_SURFACE, &[Arg::Val(BACK)])?;
        if again {
            let detach = [Arg::I(0), Arg::Val(BACK)];
            c.com(a, l, FRONT, S_DELETE_ATTACHED_SURFACE, &detach)?;
            c.com(a, l, FRONT, S_ADD_ATTACHED_SURFACE, &[Arg::Val(BACK)])?;
        }
        c.com(a, l, FRONT, S_GET_CAPS, &[Arg::At(CAPS)])?;
        c.com(a, l, BACK, S_GET_CAPS, &[Arg::At(CAPS + 4)])?;
        c.com(
            a,
            l,
            BACK,
            S_LOCK,
            &[Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)],
        )?;
        a.mov(edi, dword_ptr(l.at(LOCKED + 0x24)))?;
        a.mov(dword_ptr(edi), 0x4433_2211)?;
        c.com(a, l, BACK, S_UNLOCK, &[Arg::I(0)])?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(1)])?;
        finish(a, l)
    })
}

#[test]
fn a_back_buffer_attached_to_the_primary_surface_flips_with_it() {
    let (program, data) = attached_back_buffer_program(0, false);
    let mut cpu = machine("attached_back_buffer", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 12)[1..], [0; 11]);
    // Windows 98 makes them a flip chain: both flip, and the primary is
    // its front buffer.
    let front = peek(&cpu, data + CAPS);
    let back = peek(&cpu, data + CAPS + 4);
    let flip_front = DDSCAPS_FLIP | DDSCAPS_FRONTBUFFER | DDSCAPS_PRIMARYSURFACE;
    assert_eq!(front & flip_front, flip_front);
    let flip_back = DDSCAPS_FLIP | DDSCAPS_BACKBUFFER;
    assert_eq!(back & flip_back, flip_back);
    // The flip shows the back buffer's pixels, away from the screen's
    // first 64000 bytes.
    let start = cpu.bus.vbe.start as usize;
    assert_ne!(start, 0);
    assert_eq!(cpu.bus.vbe.vram[start..start + 4], [0x11, 0x22, 0x33, 0x44]);
}

/// A back buffer that is detached stays one, which a primary surface
/// flips with when it is attached again.
#[test]
fn a_detached_back_buffer_flips_when_it_is_attached_again() {
    let (program, data) = attached_back_buffer_program(0, true);
    let mut cpu = machine("attached_again", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 14)[1..], [0; 13]);
    let start = cpu.bus.vbe.start as usize;
    assert_eq!(cpu.bus.vbe.vram[start..start + 4], [0x11, 0x22, 0x33, 0x44]);
}

#[test]
fn a_back_buffer_in_system_memory_doesnt_flip_with_the_primary_surface() {
    let (program, data) = attached_back_buffer_program(DDSCAPS_SYSTEMMEMORY, false);
    let mut cpu = machine("attached_system_back_buffer", program);
    run_until_done(&mut cpu, data);
    // A surface in system memory doesn't attach to one in video memory,
    // the primary surface included, on Windows 98 SE
    // (fixtures/probe-ddraw-attach-mipmap/), so the primary has no back
    // buffer to flip with.
    const DDERR_NOTFLIPPABLE: u32 = 0x8876_0246;
    let mut expected = [0; 11];
    expected[5] = DDERR_CANNOTATTACHSURFACE;
    expected[10] = DDERR_NOTFLIPPABLE;
    assert_eq!(results(&mut cpu, data, 12)[1..], expected);
    let front = peek(&cpu, data + CAPS);
    let back = peek(&cpu, data + CAPS + 4);
    assert_eq!(front & (DDSCAPS_FLIP | DDSCAPS_FRONTBUFFER), 0);
    assert_eq!(back & DDSCAPS_FLIP, 0);
}

/// Where the second back buffer's DDSCAPS is, after the first's at CAPS.
const NEXT_CAPS: u32 = CAPS + 0x10;
/// Where Lock describes the front buffer: the palette's entries' place,
/// which the programs that use it don't need.
const FRONT_LOCKED: u32 = ENTRIES;

/// The data of a program that makes a flip chain in system memory, as
/// G-Police's software renderer does: the primary surface and
/// `backbuffers` back buffers asked for with DDSCAPS_SYSTEMMEMORY.
fn system_flip_chain_data(backbuffers: u32) -> Vec<u8> {
    let mut d = data();
    put32(&mut d, CHAIN_BITS, 8);
    let caps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX | DDSCAPS_SYSTEMMEMORY;
    desc(
        &mut d,
        DESC,
        DDSD_CAPS | DDSD_BACKBUFFERCOUNT,
        caps,
        0,
        0,
        backbuffers,
    );
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, NEXT_CAPS, DDSCAPS_FLIP);
    put32(&mut d, LOCKED, 108);
    put32(&mut d, FRONT_LOCKED, 108);
    d
}

/// Write `value` at the start of the first row of the surface at data
/// offset `slot`, through Lock (described at LOCKED) and Unlock.
fn draw_first_pixels(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    slot: u32,
    value: u32,
) -> Result<(), IcedError> {
    c.com(
        a,
        l,
        slot,
        S_LOCK,
        &[Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)],
    )?;
    a.mov(edi, dword_ptr(l.at(LOCKED + 0x24)))?;
    a.mov(dword_ptr(edi), value as i32)?;
    c.com(a, l, slot, S_UNLOCK, &[Arg::I(0)])
}

/// The frames the program of the system memory flip chain draws in its
/// back buffer, one a flip: an odd number of them, so that a flip that
/// swapped the front buffer's memory with the back buffer's would leave
/// the system memory on the screen.
const SYSTEM_FRAMES: [u32; 3] = [0x4433_2211, 0x8877_6655, 0xCCBB_AA99];

/// Full screen with a flip chain in system memory with one back buffer:
/// each of SYSTEM_FRAMES drawn in the back buffer and flipped, then the
/// front buffer locked (described at FRONT_LOCKED) and unlocked. No flag
/// asks a call to wait.
fn system_flip_chain_program() -> (Vec<u8>, u32) {
    let d = system_flip_chain_data(1);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        c.com(
            a,
            l,
            FRONT,
            S_GET_ATTACHED_SURFACE,
            &[Arg::At(CAPS), Arg::At(BACK)],
        )?;
        for value in SYSTEM_FRAMES {
            draw_first_pixels(a, l, &mut c, BACK, value)?;
            c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(0)])?;
        }
        c.com(a, l, FRONT, S_GET_FLIP_STATUS, &[Arg::I(DDGFS_ISFLIPDONE)])?;
        c.com(
            a,
            l,
            FRONT,
            S_LOCK,
            &[Arg::I(0), Arg::At(FRONT_LOCKED), Arg::I(0), Arg::I(0)],
        )?;
        c.com(a, l, FRONT, S_UNLOCK, &[Arg::I(0)])?;
        finish(a, l)
    })
}

/// G-Police's software renderer (#1830): the display shows video memory
/// only, so a flip of a primary surface whose back buffer is in system
/// memory copies the back buffer's pixels to the screen. Every flip
/// shows the frame just drawn, the screen stays at the start of video
/// memory, the back buffer in system memory, and the primary surface's
/// Lock still gives the screen. Each flip is done when it returns, so none
/// is refused, as with the ViRGE's driver (`fixtures/probe-flip-pending`).
#[test]
fn a_flip_chain_in_system_memory_shows_every_frame() {
    let (program, data) = system_flip_chain_program();
    let mut cpu = machine_with_card("system_flip_chain", program, FlipCard::S3);
    run_until_done(&mut cpu, data);
    // The calls after CreateWindowExA's all succeed: 5 to make the chain
    // and find the back buffer, 3 a frame, GetFlipStatus, and the front
    // buffer's Lock and Unlock.
    assert_eq!(results(&mut cpu, data, 18)[1..], [0; 17]);
    assert_eq!(cpu.bus.vbe.start, 0);
    let last = SYSTEM_FRAMES[SYSTEM_FRAMES.len() - 1];
    assert_eq!(cpu.bus.vbe.vram[..4], last.to_le_bytes());
    // The front buffer is the screen, in the program's view of video
    // memory; the back buffer is elsewhere, and keeps the frame it had.
    let front = peek(&cpu, data + FRONT_LOCKED + 0x24);
    let back = peek(&cpu, data + LOCKED + 0x24);
    assert_eq!(front & 0x3F_FFFF, 0);
    assert_ne!(back, front);
    assert_eq!(peek(&cpu, back), last);
}

/// Full screen with a flip chain in system memory with two back buffers:
/// a frame drawn in each, then two flips.
fn system_flip_chain_of_two_program() -> (Vec<u8>, u32) {
    let d = system_flip_chain_data(2);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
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
            S_GET_ATTACHED_SURFACE,
            &[Arg::At(NEXT_CAPS), Arg::At(OFFSCREEN)],
        )?;
        draw_first_pixels(a, l, &mut c, BACK, SYSTEM_FRAMES[0])?;
        draw_first_pixels(a, l, &mut c, OFFSCREEN, SYSTEM_FRAMES[1])?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(1)])?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(1)])?;
        finish(a, l)
    })
}

/// The back buffers of a flip chain in system memory go round as a page
/// flip's do: the second flip shows the frame drawn in the second back
/// buffer.
#[test]
fn a_flip_chain_in_system_memory_shows_its_back_buffers_in_turn() {
    let (program, data) = system_flip_chain_of_two_program();
    let mut cpu = machine("system_flip_chain_of_two", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 13)[1..], [0; 12]);
    assert_eq!(cpu.bus.vbe.start, 0);
    assert_eq!(cpu.bus.vbe.vram[..4], SYSTEM_FRAMES[1].to_le_bytes());
}

/// A primary surface that says it is a back buffer.
fn primary_back_buffer_program() -> (Vec<u8>, u32) {
    let mut d = data();
    desc(
        &mut d,
        DESC,
        DDSD_CAPS,
        DDSCAPS_PRIMARYSURFACE | DDSCAPS_BACKBUFFER,
        0,
        0,
        0,
    );
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 320, 200))?;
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
            DD_CREATE_SURFACE,
            &[Arg::At(DESC), Arg::At(FRONT), Arg::I(0)],
        )?;
        finish(a, l)
    })
}

#[test]
fn a_primary_surface_cant_be_a_back_buffer() {
    let (program, data) = primary_back_buffer_program();
    let mut cpu = machine("primary_back_buffer", program);
    run_until_done(&mut cpu, data);
    const DDERR_INVALIDCAPS: u32 = 0x8876_0064;
    assert_eq!(results(&mut cpu, data, 4)[1..], [0, 0, DDERR_INVALIDCAPS]);
}

/// Where caps_without_flag_program puts its descriptions, after the
/// first at DESC: the palette's entries' place, which it doesn't use.
const DESCS: [u32; 4] = [ENTRIES, ENTRIES + 0x70, ENTRIES + 0xE0, ENTRIES + 0x150];

/// A program in a window that asks for surfaces with ddsCaps set and
/// DDSD_CAPS left out of dwFlags, as Intel RDX's DMIX.DLL asks for its
/// primary surface: the primary surface (no flags), a 64x32 surface in
/// system memory, the primary surface with a size, nothing, and a
/// surface in both memories.
fn caps_without_flag_program() -> (Vec<u8>, u32) {
    let mut d = data();
    let sized = DDSD_WIDTH | DDSD_HEIGHT;
    desc(&mut d, DESC, 0, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    desc(&mut d, DESCS[0], sized, DDSCAPS_SYSTEMMEMORY, 64, 32, 0);
    desc(&mut d, DESCS[1], sized, DDSCAPS_PRIMARYSURFACE, 64, 32, 0);
    desc(&mut d, DESCS[2], 0, 0, 0, 0, 0);
    let both = DDSCAPS_SYSTEMMEMORY | DDSCAPS_VIDEOMEMORY;
    desc(&mut d, DESCS[3], sized, both, 64, 32, 0);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 320, 200))?;
        c.com(
            a,
            l,
            DD,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::Val(HWND), Arg::I(DDSCL_NORMAL)],
        )?;
        let create = |c: &mut Calls, a: &mut CodeAssembler, desc: u32, out: u32| {
            c.com(
                a,
                l,
                DD,
                DD_CREATE_SURFACE,
                &[Arg::At(desc), Arg::At(out), Arg::I(0)],
            )
        };
        create(&mut c, a, DESC, FRONT)?;
        c.com(a, l, FRONT, S_GET_CAPS, &[Arg::At(CAPS)])?;
        create(&mut c, a, DESCS[0], OFFSCREEN)?;
        c.com(a, l, OFFSCREEN, S_GET_CAPS, &[Arg::At(CAPS + 4)])?;
        for at in &DESCS[1..] {
            create(&mut c, a, *at, SOURCE)?;
        }
        finish(a, l)
    })
}

/// DirectDraw on Windows 98 SE reads ddsCaps whether dwFlags has
/// DDSD_CAPS or not. A probe on Windows 98 SE (DirectX 6.1, an S3 Trio64
/// in 86Box) got these results through IDirectDraw and IDirectDraw4:
/// flags 0 with DDSCAPS_PRIMARYSURFACE made the primary surface, a sized
/// surface with DDSCAPS_SYSTEMMEMORY was in system memory, the primary
/// surface with a size failed with DDERR_INVALIDPARAMS, as did flags 0
/// and caps 0, and both memories failed with DDERR_INVALIDCAPS.
#[test]
fn surface_caps_count_without_ddsd_caps() {
    let (program, data) = caps_without_flag_program();
    let mut cpu = machine("caps_without_flag", program);
    run_until_done(&mut cpu, data);
    const DDERR_INVALIDCAPS: u32 = 0x8876_0064;
    assert_eq!(
        results(&mut cpu, data, 10)[1..],
        [
            0,
            0,
            0,
            0,
            0,
            0,
            DDERR_INVALIDPARAMS,
            DDERR_INVALIDPARAMS,
            DDERR_INVALIDCAPS
        ]
    );
    let primary = peek(&cpu, data + CAPS);
    assert_ne!(primary & DDSCAPS_PRIMARYSURFACE, 0, "{primary:08X}");
    let system = peek(&cpu, data + CAPS + 4);
    assert_ne!(system & DDSCAPS_SYSTEMMEMORY, 0, "{system:08X}");
}

/// Where dx1_caps_program has GetCaps put the driver's caps and the
/// emulation's, each a DDCAPS of DirectX 1's 172 bytes with a word
/// after it that is left alone, and a DDCAPS of a size no DirectX has.
const DX1_HAL: u32 = ENTRIES;
const DX1_HEL: u32 = ENTRIES + 0xC0;
const ODD_CAPS: u32 = ENTRIES + 0x180;
const DX1_CAPS_SIZE: u32 = 172;
const PAST_CAPS: u32 = 0x5AA5_C33C;

/// A program that asks DirectDraw for its caps in DDCAPS of DirectX 1's
/// size, as Intel RDX's DMIX.DLL does, then in one of 256 bytes.
fn dx1_caps_program() -> (Vec<u8>, u32) {
    const DD_GET_CAPS: u32 = 11;
    let mut d = data();
    for at in [DX1_HAL, DX1_HEL] {
        put32(&mut d, at, DX1_CAPS_SIZE);
        put32(&mut d, at + DX1_CAPS_SIZE, PAST_CAPS);
    }
    put32(&mut d, ODD_CAPS, 0x100);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 320, 200))?;
        let caps = [Arg::At(DX1_HAL), Arg::At(DX1_HEL)];
        c.com(a, l, DD, DD_GET_CAPS, &caps)?;
        c.com(a, l, DD, DD_GET_CAPS, &[Arg::At(ODD_CAPS), Arg::I(0)])?;
        finish(a, l)
    })
}

/// DirectDraw on Windows 98 SE fills a DDCAPS of DirectX 1's 172 bytes,
/// as it does DirectX 3's, 5's and 6's, and refuses one of 256 bytes
/// with DDERR_INVALIDPARAMS: a probe there (DirectX 6.1, an S3 Trio64 in
/// 86Box) got DD_OK and the same dwCaps for all four sizes.
#[test]
fn get_caps_fills_directx_1s_ddcaps() {
    let (program, data) = dx1_caps_program();
    let mut cpu = machine("dx1_caps", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 4)[1..], [0, 0, DDERR_INVALIDPARAMS]);
    const DDCAPS_BLT: u32 = 0x40;
    for at in [DX1_HAL, DX1_HEL] {
        let caps = peek(&cpu, data + at + 4);
        assert_ne!(caps & DDCAPS_BLT, 0, "{at:X}: {caps:08X}");
        // ddsCaps at 0x84, the last field GetCaps fills at this size.
        let surface_caps = peek(&cpu, data + at + 0x84);
        assert_ne!(surface_caps & DDSCAPS_PRIMARYSURFACE, 0, "{at:X}");
        let past = peek(&cpu, data + at + DX1_CAPS_SIZE);
        assert_eq!(past, PAST_CAPS, "{at:X}");
    }
}

/// A program in a window: an offscreen surface filled with a color and
/// blitted to the primary surface (the desktop), clipped to the window.
fn windowed_program() -> (Vec<u8>, u32) {
    let mut d = data();
    desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    desc(
        &mut d,
        LOCKED,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT,
        DDSCAPS_OFFSCREENPLAIN,
        16,
        16,
        0,
    );
    put32(&mut d, FX, 100);
    put32(&mut d, FX + 0x50, 0x00FF_0000);
    // Half the blit is left of the window, which starts at (100, 50).
    for (i, v) in [92u32, 50, 108, 66].iter().enumerate() {
        put32(&mut d, RECT + 4 * i as u32, *v);
    }
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (100, 50, 200, 100))?;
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
            &[Arg::At(DESC), Arg::At(FRONT), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(LOCKED), Arg::At(OFFSCREEN), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            OFFSCREEN,
            S_BLT,
            &[
                Arg::I(0),
                Arg::I(0),
                Arg::I(0),
                Arg::I(DDBLT_COLORFILL | DDBLT_WAIT),
                Arg::At(FX),
            ],
        )?;
        c.api(
            a,
            l,
            DIRECT_DRAW_CREATE_CLIPPER,
            &[Arg::I(0), Arg::At(CLIPPER), Arg::I(0)],
        )?;
        c.com(a, l, CLIPPER, CLIP_SET_HWND, &[Arg::I(0), Arg::Val(HWND)])?;
        c.com(a, l, FRONT, S_SET_CLIPPER, &[Arg::Val(CLIPPER)])?;
        c.com(
            a,
            l,
            FRONT,
            S_BLT,
            &[
                Arg::At(RECT),
                Arg::Val(OFFSCREEN),
                Arg::I(0),
                Arg::I(DDBLT_WAIT),
                Arg::I(0),
            ],
        )?;
        finish(a, l)
    })
}

#[test]
fn a_windowed_program_blits_to_the_desktop_inside_its_window() {
    let (program, data) = windowed_program();
    let mut cpu = machine("windowed", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 10)[1..], [0; 9]);
    let pitch = cpu.bus.vbe.pitch as usize;
    let pixel = |cpu: &Cpu, x: usize, y: usize| {
        let at = y * pitch + x * 4;
        u32::from_le_bytes(cpu.bus.vbe.vram[at..at + 4].try_into().unwrap())
    };
    // In the window, red; left of it, the desktop as it was.
    for y in [50, 65] {
        for x in [100, 107] {
            assert_eq!(pixel(&cpu, x, y), 0x00FF_0000, "({x}, {y})");
        }
        assert_ne!(pixel(&cpu, 99, y), 0x00FF_0000);
        assert_ne!(pixel(&cpu, 92, y), 0x00FF_0000);
    }
    assert_ne!(pixel(&cpu, 100, 66), 0x00FF_0000);
}

/// A program that blits to its offscreen surface from source pointers
/// that aren't surfaces: a small number, as Jane's F/A-18 Simulator
/// passes from a field it never set, zeroed memory, and an address with
/// no memory. Then a colour fill, to show it goes on.
fn bad_source_program() -> (Vec<u8>, u32) {
    let mut d = data();
    desc(
        &mut d,
        LOCKED,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT,
        DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY,
        16,
        16,
        0,
    );
    put32(&mut d, FX, 100);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        let create = [Arg::At(LOCKED), Arg::At(OFFSCREEN), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        for source in [Arg::I(0x8D), Arg::At(RECT), Arg::I(0x7FFE_0000)] {
            let args = [Arg::I(0), source, Arg::I(0), Arg::I(DDBLT_WAIT), Arg::I(0)];
            c.com(a, l, OFFSCREEN, S_BLT, &args)?;
        }
        let fill = [
            Arg::I(0),
            Arg::I(0),
            Arg::I(0),
            Arg::I(DDBLT_COLORFILL | DDBLT_WAIT),
            Arg::At(FX),
        ];
        c.com(a, l, OFFSCREEN, S_BLT, &fill)?;
        finish(a, l)
    })
}

/// DirectDraw on Windows 98 SE fails a Blt whose source isn't a surface
/// with DDERR_INVALIDPARAMS, as it does NULL, and raises no exception in
/// the program, whether the pointer can be read or not
/// (`fixtures/probe-ddraw-bad-surface`).
#[test]
fn blt_from_a_source_that_is_no_surface_fails_without_a_fault() {
    let (program, data) = bad_source_program();
    let mut cpu = machine("bad_source", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 8);
    let bad = DDERR_INVALIDPARAMS;
    assert_eq!(r[1..], [0, 0, 0, bad, bad, bad, 0], "{r:X?}");
}

fn alpha_blit_program(flags: u32, fx_size: Option<u32>) -> (Vec<u8>, u32) {
    let mut d = data();
    rgb_desc(&mut d, LOCKED, X1R5G5B5, 2, 1);
    put32(
        &mut d,
        LOCKED + 0x68,
        DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY,
    );
    put32(&mut d, DESC, 108);
    let fx = if let Some(size) = fx_size {
        put32(&mut d, FX, size);
        put32(&mut d, FX + 0x34, 8);
        put32(&mut d, FX + 0x38, 128);
        Arg::At(FX)
    } else {
        Arg::I(0)
    };
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        c.com(
            a,
            l,
            DD,
            DD_SET_COOPERATIVE_LEVEL,
            &[Arg::Val(HWND), Arg::I(DDSCL_NORMAL)],
        )?;
        let lock = [Arg::I(0), Arg::At(DESC), Arg::I(1), Arg::I(0)];
        for (slot, pixels) in [(SOURCE, 0x07E0_F81F), (OFFSCREEN, 0x001F_001F)] {
            c.com(
                a,
                l,
                DD,
                DD_CREATE_SURFACE,
                &[Arg::At(LOCKED), Arg::At(slot), Arg::I(0)],
            )?;
            c.com(a, l, slot, S_LOCK, &lock)?;
            a.mov(edi, dword_ptr(l.at(DESC + 0x24)))?;
            a.mov(dword_ptr(edi), pixels)?;
            c.com(a, l, slot, S_UNLOCK, &[Arg::I(0)])?;
        }
        c.com(
            a,
            l,
            OFFSCREEN,
            S_BLT,
            &[Arg::I(0), Arg::Val(SOURCE), Arg::I(0), Arg::I(flags), fx],
        )?;
        c.com(a, l, OFFSCREEN, S_LOCK, &lock)?;
        a.mov(edi, dword_ptr(l.at(DESC + 0x24)))?;
        a.mov(eax, dword_ptr(edi))?;
        a.mov(dword_ptr(l.at(PIXELS)), eax)?;
        c.com(a, l, OFFSCREEN, S_UNLOCK, &[Arg::I(0)])?;
        finish(a, l)
    })
}

/// The Win98 SE probe copies with alpha flags after validating DDBLTFX.
/// A validation error leaves the destination's two words untouched.
#[test]
fn alpha_blit_copies_after_checking_the_effect_structure() {
    let cases = [
        (0x10, None, 0),
        (0x10 | DDBLT_WAIT, None, 0),
        (0x10, Some(100), 0),
        (0x30, None, 0),
        (0x02, None, DDERR_INVALIDPARAMS),
        (0x08, None, DDERR_INVALIDPARAMS),
        (0x40, None, DDERR_INVALIDPARAMS),
        (0x100, None, DDERR_INVALIDPARAMS),
        (0x1FF, Some(100), 0),
        (0x1FF, Some(0), DDERR_INVALIDPARAMS),
        (DDBLT_WAIT, Some(0), DDERR_INVALIDPARAMS),
    ];
    for (flags, fx_size, hr) in cases {
        let (program, data) = alpha_blit_program(flags, fx_size);
        let mut cpu = machine("alpha_blit", program);
        run_until_done(&mut cpu, data);
        let r = results(&mut cpu, data, 12);
        assert_eq!(r[1..9], [0; 8], "{r:X?}");
        assert_eq!(r[9], hr, "flags {flags:#x}, FX size {fx_size:?}");
        assert_eq!(r[10..], [0; 2], "{r:X?}");
        let pixels = if hr == 0 { 0x07E0_F81F } else { 0x001F_001F };
        assert_eq!(
            peek(&cpu, data + PIXELS),
            pixels,
            "flags {flags:#x}, FX size {fx_size:?}"
        );
    }
}

/// A window with a frame and a caption, as Actua Soccer 2's setup
/// screen has, its left edge at `x`, and the clip list of a clipper set
/// to it. With `child`, the window has WS_CLIPCHILDREN and a child that
/// covers the top 20 rows of its client area.
fn framed_clip_list_program(x: i32, child: bool) -> (Vec<u8>, u32) {
    let mut d = data();
    put32(&mut d, RECT, 0x100);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        // WS_CAPTION, WS_SYSMENU, WS_THICKFRAME and WS_MINIMIZEBOX, at
        // the place and size the game gives its window.
        let clip_children = if child { WS_CLIPCHILDREN } else { 0 };
        c.api(
            a,
            l,
            CREATE_WINDOW,
            &[
                Arg::I(0),
                Arg::At(CLASS),
                Arg::At(CLASS),
                Arg::I(0x00CE_0000 | WS_VISIBLE | clip_children),
                Arg::I(x as u32),
                Arg::I(94),
                Arg::I(328),
                Arg::I(227),
                Arg::I(0),
                Arg::I(0),
                Arg::I(BASE),
                Arg::I(0),
            ],
        )?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        if child {
            c.api(
                a,
                l,
                CREATE_WINDOW,
                &[
                    Arg::I(0),
                    Arg::At(CLASS),
                    Arg::At(CLASS),
                    Arg::I(WS_CHILD | WS_VISIBLE),
                    Arg::I(0),
                    Arg::I(0),
                    Arg::I(320),
                    Arg::I(20),
                    Arg::Val(HWND),
                    Arg::I(0),
                    Arg::I(BASE),
                    Arg::I(0),
                ],
            )?;
        }
        c.api(
            a,
            l,
            DIRECT_DRAW_CREATE_CLIPPER,
            &[Arg::I(0), Arg::At(CLIPPER), Arg::I(0)],
        )?;
        c.com(a, l, CLIPPER, CLIP_SET_HWND, &[Arg::I(0), Arg::Val(HWND)])?;
        c.com(
            a,
            l,
            CLIPPER,
            CLIP_GET_CLIP_LIST,
            &[Arg::I(0), Arg::At(ENTRIES), Arg::At(RECT)],
        )?;
        finish(a, l)
    })
}

/// The clip list `framed_clip_list_program` gets: its header, bounds
/// and rectangle, as dwords.
fn framed_clip_list(test: &str, x: i32, child: bool) -> Vec<u32> {
    let (program, data) = framed_clip_list_program(x, child);
    let mut cpu = machine(test, program);
    run_until_done(&mut cpu, data);
    let windows = 1 + usize::from(child);
    let results = results(&mut cpu, data, windows as u32 + 3);
    assert!(results[..windows].iter().all(|&hwnd| hwnd != 0));
    assert_eq!(results[windows..], [0; 3]);
    (0..12)
        .map(|i| peek(&cpu, data + ENTRIES + 4 * i))
        .collect()
}

#[test]
fn a_windows_clip_list_is_its_client_area() {
    let list = framed_clip_list("framed_clip_list", 152, false);
    // One rectangle: the window less its 4-pixel frame and its 19-pixel
    // caption bar, the client area the game's AdjustWindowRectEx put at
    // (156, 117) to (476, 317). The game copies its picture into the
    // primary surface by these rectangles, from its 320x200 buffer at
    // their place in the client area.
    let client = [156, 117, 476, 317];
    assert_eq!(list[..4], [32, 1, 1, 16]);
    assert_eq!(list[4..8], client, "bounds");
    assert_eq!(list[8..12], client, "rectangle");
}

/// The clip list is the region GetDC's DC of the window has: a window
/// with WS_CLIPCHILDREN leaves its children out.
#[test]
fn a_windows_clip_list_leaves_out_its_children_with_clipchildren() {
    let list = framed_clip_list("framed_clip_list_child", 152, true);
    // The client area less the child's 20 rows at its top.
    let below = [156, 137, 476, 317];
    assert_eq!(list[..4], [32, 1, 1, 16]);
    assert_eq!(list[4..8], below, "bounds");
    assert_eq!(list[8..12], below, "rectangle");
}

/// What of a window lies off the screen isn't in its clip list, as on
/// Windows, where a window's visible region is cut to the screen.
#[test]
fn a_windows_clip_list_is_cut_to_the_screen() {
    let list = framed_clip_list("framed_clip_list_left", -52, false);
    // The client area, (-48, 117) to (272, 317), from the screen's left
    // edge on.
    let shown = [0, 117, 272, 317];
    assert_eq!(list[..4], [32, 1, 1, 16]);
    assert_eq!(list[4..8], shown, "bounds");
    assert_eq!(list[8..12], shown, "rectangle");
}

/// A palette on the primary surface of an 8-bit mode, and an entry
/// changed after.
fn palette_program() -> (Vec<u8>, u32) {
    let mut d = data();
    desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    for i in 0..256u32 {
        put(&mut d, ENTRIES + 4 * i, &[i as u8, 0x40, 255 - i as u8, 0]);
    }
    put(&mut d, KEY, &[0x80, 0xC0, 0x10, 0]);
    program(&[USER32, DDRAW], &d, |a, l| {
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
            &[Arg::I(640), Arg::I(480), Arg::I(8)],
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
            PALETTE,
            PAL_SET_ENTRIES,
            &[Arg::I(0), Arg::I(7), Arg::I(1), Arg::At(KEY)],
        )?;
        finish(a, l)
    })
}

#[test]
fn a_palette_on_the_primary_surface_is_the_dacs() {
    let (program, data) = palette_program();
    let mut cpu = machine("palette", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 7)[1..], [0; 6]);
    let dac = |cpu: &Cpu, i: usize| cpu.bus.vga.palette[i * 3..i * 3 + 3].to_vec();
    // 6 bits a color, as the DAC has them.
    assert_eq!(dac(&cpu, 0), [0, 0x10, 0x3F]);
    assert_eq!(dac(&cpu, 200), [200 >> 2, 0x10, 55 >> 2]);
    assert_eq!(dac(&cpu, 7), [0x20, 0x30, 0x04]);
}

/// A blit through the source's color key, between system memory
/// surfaces, its result copied to PIXELS. Optionally ask to clear a key
/// without naming one before the blit.
fn color_key_program(clear_no_key: bool) -> (Vec<u8>, u32) {
    let mut d = data();
    for offset in [DESC, LOCKED] {
        desc(
            &mut d,
            offset,
            DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT,
            DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY,
            4,
            1,
            0,
        );
        rgb32(&mut d, offset);
    }
    put32(&mut d, FX, 100);
    put32(&mut d, FX + 0x50, 0x0012_3456);
    put32(&mut d, KEY, 0x00FF_00FF);
    put32(&mut d, KEY + 4, 0x00FF_00FF);
    program(&[USER32, DDRAW], &d, |a, l| {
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
            &[Arg::At(DESC), Arg::At(OFFSCREEN), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(LOCKED), Arg::At(SOURCE), Arg::I(0)],
        )?;
        // The source: the key, a color, the key, another.
        c.com(
            a,
            l,
            SOURCE,
            S_LOCK,
            &[Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)],
        )?;
        a.mov(edi, dword_ptr(l.at(LOCKED + 0x24)))?;
        a.mov(dword_ptr(edi), 0x00FF_00FF)?;
        a.mov(dword_ptr(edi + 4), 0x0000_00AA)?;
        a.mov(dword_ptr(edi + 8), 0x00FF_00FF)?;
        a.mov(dword_ptr(edi + 12), 0x0000_BB00)?;
        c.com(a, l, SOURCE, S_UNLOCK, &[Arg::I(0)])?;
        c.com(
            a,
            l,
            SOURCE,
            S_SET_COLOR_KEY,
            &[Arg::I(DDCKEY_SRCBLT), Arg::At(KEY)],
        )?;
        if clear_no_key {
            c.com(a, l, SOURCE, S_SET_COLOR_KEY, &[Arg::I(0), Arg::I(0)])?;
        }
        c.com(
            a,
            l,
            OFFSCREEN,
            S_BLT,
            &[
                Arg::I(0),
                Arg::I(0),
                Arg::I(0),
                Arg::I(DDBLT_COLORFILL | DDBLT_WAIT),
                Arg::At(FX),
            ],
        )?;
        c.com(
            a,
            l,
            OFFSCREEN,
            S_BLT,
            &[
                Arg::I(0),
                Arg::Val(SOURCE),
                Arg::I(0),
                Arg::I(DDBLT_KEYSRC | DDBLT_WAIT),
                Arg::I(0),
            ],
        )?;
        c.com(
            a,
            l,
            OFFSCREEN,
            S_LOCK,
            &[Arg::I(0), Arg::At(DESC), Arg::I(1), Arg::I(0)],
        )?;
        a.mov(esi, dword_ptr(l.at(DESC + 0x24)))?;
        for i in 0..4 {
            a.mov(eax, dword_ptr(esi + 4 * i))?;
            a.mov(dword_ptr(l.at(PIXELS + 4 * i as u32)), eax)?;
        }
        c.com(a, l, OFFSCREEN, S_UNLOCK, &[Arg::I(0)])?;
        finish(a, l)
    })
}

#[test]
fn a_blit_through_a_color_key_leaves_the_keyed_pixels() {
    let (program, data) = color_key_program(false);
    let mut cpu = machine("color_key", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 12)[1..], [0; 11]);
    let pixels: Vec<u32> = (0..4).map(|i| peek(&cpu, data + PIXELS + 4 * i)).collect();
    assert_eq!(pixels, [0x0012_3456, 0xAA, 0x0012_3456, 0xBB00]);
}

#[test]
fn set_color_key_without_flags_or_key_succeeds_without_clearing_it() {
    let (program, data) = color_key_program(true);
    let mut cpu = machine("color_key_empty_clear", program);
    run_until_done(&mut cpu, data);
    let statuses = results(&mut cpu, data, 13);
    assert_eq!(statuses[8], 0, "SetColorKey(0, NULL)");
    assert_eq!(statuses[1..], [0; 12]);
    let pixels: Vec<u32> = (0..4).map(|i| peek(&cpu, data + PIXELS + 4 * i)).collect();
    assert_eq!(pixels, [0x0012_3456, 0xAA, 0x0012_3456, 0xBB00]);
}

#[test]
fn a_debugger_sees_the_surfaces_their_keys_and_their_pixels() {
    use rust_dos::win32::snapshot;
    let (program, data) = color_key_program(false);
    let mut cpu = machine("debug_surfaces", program);
    run_until_done(&mut cpu, data);
    let dd = snapshot::ddraw(&cpu);
    let keyed: Vec<_> = dd.surfaces.iter().filter(|s| !s.keys.is_empty()).collect();
    assert_eq!(keyed.len(), 1, "only the source has a key");
    let source = keyed[0];
    assert_eq!(
        (source.width, source.height, source.memory),
        (4, 1, "system")
    );
    assert_eq!(source.keys, [("src_blt", 0x00FF_00FF, 0x00FF_00FF)]);
    assert_eq!(source.interfaces, [peek(&cpu, data + SOURCE)]);
    let (w, h, rgba) = snapshot::surface_image(&cpu, source.id, true).unwrap();
    assert_eq!((w, h), (4, 1));
    let expected = [
        [255, 0, 255, 0],
        [0, 0, 0xAA, 255],
        [255, 0, 255, 0],
        [0, 0xBB, 0, 255],
    ];
    assert_eq!(rgba, expected.concat(), "the keyed pixels are transparent");
    let (_, _, plain) = snapshot::surface_image(&cpu, source.id, false).unwrap();
    assert_eq!(plain[3], 255, "without keyed, every pixel shows");
    let offscreen = dd
        .surfaces
        .iter()
        .find(|s| s.interfaces == [peek(&cpu, data + OFFSCREEN)])
        .unwrap();
    let (_, _, rgba) = snapshot::surface_image(&cpu, offscreen.id, false).unwrap();
    assert_eq!(
        rgba[..4],
        [0x12, 0x34, 0x56, 255],
        "the color fill the key left"
    );
    assert!(snapshot::surface_image(&cpu, 999, false).is_err());
}

// The screen's size, which follows the display mode.

const SCREEN_USER32: (&str, &[&str]) = (
    "USER32.DLL",
    &[
        "CreateWindowExA",
        "GetSystemMetrics",
        "SetCursorPos",
        "GetCursorPos",
        "PeekMessageA",
        "ChangeDisplaySettingsA",
        "EnumDisplaySettingsA",
        "GetDesktopWindow",
        "GetWindowRect",
        "IsWindowVisible",
        "GetWindowLongA",
        "SetWindowLongA",
        "SendNotifyMessageA",
        "PostMessageA",
        "SendMessageA",
    ],
);
const S_CREATE_WINDOW: usize = 0;
const S_GET_SYSTEM_METRICS: usize = 1;
const S_SET_CURSOR_POS: usize = 2;
const S_GET_CURSOR_POS: usize = 3;
const S_PEEK_MESSAGE: usize = 4;
const S_CHANGE_DISPLAY_SETTINGS: usize = 5;
const S_ENUM_DISPLAY_SETTINGS: usize = 6;
const S_GET_DESKTOP_WINDOW: usize = 7;
const S_GET_WINDOW_RECT: usize = 8;
const S_IS_WINDOW_VISIBLE: usize = 9;
const S_GET_WINDOW_LONG: usize = 10;
const S_SET_WINDOW_LONG: usize = 11;
const S_SEND_NOTIFY_MESSAGE: usize = 12;
const S_POST_MESSAGE: usize = 13;
const S_SEND_MESSAGE: usize = 14;
/// DirectDrawCreate, after SCREEN_USER32's.
const S_DIRECT_DRAW_CREATE: usize = 15;

const DD_RESTORE_DISPLAY_MODE: u32 = 19;
const WM_DISPLAYCHANGE: u32 = 0x7E;
const PM_REMOVE: u32 = 1;
const GWL_WNDPROC: i32 = -4;
const WM_USER: u32 = 0x400;
const HWND_BROADCAST: u32 = 0xFFFF;
const ENUM_CURRENT_SETTINGS: u32 = 0xFFFF_FFFF;
const DISP_CHANGE_BADMODE: u32 = -2i32 as u32;

// The screen programs' data, after the others'.
const POINT: u32 = 0x900;
const POINT2: u32 = 0x908;
const MSG: u32 = 0x910;
const MODE: u32 = 0x940;
const MODE2: u32 = 0x9C0;
/// What `log_display_changes`'s window procedure keeps: the number of
/// WM_DISPLAYCHANGE messages, then for each of the first four its
/// wParam, its lParam and PHASE then.
const SEEN: u32 = 0xA40;
/// Where the program counts the calls it made, for SEEN: odd within a
/// call, even after it.
const PHASE: u32 = 0xA80;
const OLD_PROC: u32 = 0xA84;
const SCREEN_DATA_SIZE: usize = 0xA90;

/// The data of the screen programs: `data`'s, and room for their own.
fn screen_data() -> Vec<u8> {
    let mut d = data();
    d.resize(SCREEN_DATA_SIZE, 0);
    d
}

/// A visible popup window of `w` x `h` at the screen's corner.
fn screen_window(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    size: (u32, u32),
) -> Result<(), IcedError> {
    styled_window(a, l, c, size, WS_POPUP | WS_VISIBLE)
}

/// A window of `style`, `w` x `h` at the screen's corner.
fn styled_window(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    (w, h): (u32, u32),
    style: u32,
) -> Result<(), IcedError> {
    c.api(
        a,
        l,
        S_CREATE_WINDOW,
        &[
            Arg::I(0),
            Arg::At(CLASS),
            Arg::At(CLASS),
            Arg::I(style),
            Arg::I(0),
            Arg::I(0),
            Arg::I(w),
            Arg::I(h),
            Arg::I(0),
            Arg::I(0),
            Arg::I(BASE),
            Arg::I(0),
        ],
    )?;
    a.mov(dword_ptr(l.at(HWND)), eax)
}

/// GetSystemMetrics of SM_CXSCREEN and SM_CYSCREEN.
fn screen_metrics(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    c.api(a, l, S_GET_SYSTEM_METRICS, &[Arg::I(0)])?;
    c.api(a, l, S_GET_SYSTEM_METRICS, &[Arg::I(1)])
}

/// The first WM_DISPLAYCHANGE in the queue, taken out of it into MSG.
fn display_change(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    let filter = Arg::I(WM_DISPLAYCHANGE);
    let args = [Arg::At(MSG), Arg::I(0), filter, filter, Arg::I(PM_REMOVE)];
    c.api(a, l, S_PEEK_MESSAGE, &args)
}

/// Put a procedure in front of HWND's that keeps the WM_DISPLAYCHANGE
/// messages it gets in SEEN, with PHASE, and passes every message on.
/// Messages from WM_USER on it keeps there as well, with the message in
/// place of the wParam. Its SetWindowLongA keeps no result.
fn log_display_changes(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    let (mut start, mut pass) = (a.create_label(), a.create_label());
    let (mut display, mut kept) = (a.create_label(), a.create_label());
    a.call(start)?;
    a.cmp(dword_ptr(esp + 8), WM_DISPLAYCHANGE)?;
    a.je(display)?;
    a.cmp(dword_ptr(esp + 8), WM_USER)?;
    a.jb(pass)?;
    a.set_label(&mut display)?;
    a.mov(eax, dword_ptr(l.at(SEEN)))?;
    a.cmp(eax, 4)?;
    a.jae(pass)?;
    a.inc(dword_ptr(l.at(SEEN)))?;
    a.imul_3(eax, eax, 12)?;
    a.mov(ecx, dword_ptr(esp + 12))?;
    a.cmp(dword_ptr(esp + 8), WM_DISPLAYCHANGE)?;
    a.je(kept)?;
    a.mov(ecx, dword_ptr(esp + 8))?;
    a.set_label(&mut kept)?;
    a.mov(dword_ptr(eax + l.at(SEEN + 4) as i32), ecx)?;
    a.mov(ecx, dword_ptr(esp + 16))?;
    a.mov(dword_ptr(eax + l.at(SEEN + 8) as i32), ecx)?;
    a.mov(ecx, dword_ptr(l.at(PHASE)))?;
    a.mov(dword_ptr(eax + l.at(SEEN + 12) as i32), ecx)?;
    a.set_label(&mut pass)?;
    a.jmp(dword_ptr(l.at(OLD_PROC)))?;
    a.set_label(&mut start)?;
    a.pop(eax)?;
    a.push(eax)?;
    a.push(GWL_WNDPROC)?;
    a.push(dword_ptr(l.at(HWND)))?;
    a.call(l.import(S_SET_WINDOW_LONG))?;
    a.mov(dword_ptr(l.at(OLD_PROC)), eax)
}

/// Make the call that `f` makes within the next two values of PHASE.
fn in_phase(
    a: &mut CodeAssembler,
    l: &Layout,
    f: impl FnOnce(&mut CodeAssembler) -> Result<(), IcedError>,
) -> Result<(), IcedError> {
    a.inc(dword_ptr(l.at(PHASE)))?;
    f(a)?;
    a.inc(dword_ptr(l.at(PHASE)))
}

/// The WM_DISPLAYCHANGE `n` that `log_display_changes` kept: its wParam,
/// lParam and PHASE.
fn seen(cpu: &Cpu, data: u32, n: u32) -> [u32; 3] {
    let at = data + SEEN + 4 + 12 * n;
    [peek(cpu, at), peek(cpu, at + 4), peek(cpu, at + 8)]
}

/// Full screen at 800x600 from a 640x480 window, as Enemy Infestation
/// sets it: the screen's size, the cursor put at the bottom right, the
/// window's rectangle, a WM_DISPLAYCHANGE left in the queue, and the
/// size and the cursor after RestoreDisplayMode. The window's procedure
/// keeps the WM_DISPLAYCHANGE messages it gets (`log_display_changes`),
/// SetDisplayMode being PHASE 1 and RestoreDisplayMode 3.
fn mode_screen_program() -> (Vec<u8>, u32) {
    program(
        &[SCREEN_USER32, ("DDRAW.DLL", &["DirectDrawCreate"])],
        &screen_data(),
        |a, l| {
            let mut c = Calls { next: 0 };
            screen_window(a, l, &mut c, (640, 480))?;
            log_display_changes(a, l)?;
            let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
            c.api(a, l, S_DIRECT_DRAW_CREATE, &create)?;
            let level = Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
            c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
            let mode = [Arg::I(800), Arg::I(600), Arg::I(8)];
            in_phase(a, l, |a| c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode))?;
            screen_metrics(a, l, &mut c)?;
            c.api(a, l, S_SET_CURSOR_POS, &[Arg::I(760), Arg::I(580)])?;
            c.api(a, l, S_GET_CURSOR_POS, &[Arg::At(POINT)])?;
            let rect = [Arg::Val(HWND), Arg::At(RECT)];
            c.api(a, l, S_GET_WINDOW_RECT, &rect)?;
            display_change(a, l, &mut c)?;
            in_phase(a, l, |a| c.com(a, l, DD, DD_RESTORE_DISPLAY_MODE, &[]))?;
            screen_metrics(a, l, &mut c)?;
            c.api(a, l, S_GET_CURSOR_POS, &[Arg::At(POINT2)])?;
            finish(a, l)
        },
    )
}

#[test]
fn the_screen_takes_the_size_of_the_mode_directdraw_sets() {
    let (program, data) = mode_screen_program();
    let mut cpu = machine("mode_screen", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 14);
    assert_eq!(r[1..4], [0; 3]);
    // GetSystemMetrics gives the mode's size, and the cursor goes to
    // its bottom right.
    assert_eq!(r[4..6], [800, 600]);
    assert_eq!(r[6..8], [1, 1]);
    let point = (peek(&cpu, data + POINT), peek(&cpu, data + POINT + 4));
    assert_eq!(point, (760, 580));
    // The window of exclusive mode covers the screen, where the cursor
    // reaches it.
    assert_eq!(r[8], 1);
    let rect: Vec<u32> = (0..4).map(|i| peek(&cpu, data + RECT + 4 * i)).collect();
    assert_eq!(rect, [0, 0, 800, 600]);
    // The window is told within SetDisplayMode, as on Windows 98 SE
    // (fixtures/probe-display-change-sent): 8 bits a pixel, 800x600.
    // Nothing waits in the queue.
    assert_eq!(seen(&cpu, data, 0), [8, 600 << 16 | 800, 1]);
    assert_eq!(r[9], 0);
    // RestoreDisplayMode gives the desktop's size back, and the cursor
    // and the mouse stay on it.
    assert_eq!(r[10], 0);
    assert_eq!(r[11..13], [640, 480]);
    let point = (peek(&cpu, data + POINT2), peek(&cpu, data + POINT2 + 4));
    assert_eq!(point, (639, 479));
    let mouse = &cpu.bus.mouse;
    assert_eq!((mouse.max_x, mouse.max_y), (639, 479));
    // RestoreDisplayMode tells the window too before it returns.
    assert_eq!(peek(&cpu, data + SEEN), 2);
    assert_eq!(seen(&cpu, data, 1)[1..], [480 << 16 | 640, 3]);
}

/// Full screen at 640x480 from a hidden popup window of that size that
/// the program never shows, as WarGames makes it: whether the window is
/// visible after SetDisplayMode, and its extended style then and after
/// SetCooperativeLevel with DDSCL_NORMAL.
fn hidden_window_program() -> (Vec<u8>, u32) {
    program(
        &[SCREEN_USER32, ("DDRAW.DLL", &["DirectDrawCreate"])],
        &screen_data(),
        |a, l| {
            let mut c = Calls { next: 0 };
            styled_window(a, l, &mut c, (640, 480), WS_POPUP)?;
            let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
            c.api(a, l, S_DIRECT_DRAW_CREATE, &create)?;
            let level = Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
            c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
            let mode = [Arg::I(640), Arg::I(480), Arg::I(8)];
            c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
            c.api(a, l, S_IS_WINDOW_VISIBLE, &[Arg::Val(HWND)])?;
            let gwl_exstyle = -20i32 as u32;
            let ex_style = [Arg::Val(HWND), Arg::I(gwl_exstyle)];
            c.api(a, l, S_GET_WINDOW_LONG, &ex_style)?;
            let normal = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
            c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &normal)?;
            c.api(a, l, S_GET_WINDOW_LONG, &ex_style)?;
            finish(a, l)
        },
    )
}

#[test]
fn the_hidden_window_of_exclusive_mode_is_shown_and_topmost() {
    let (program, data) = hidden_window_program();
    let mut cpu = machine("hidden_window", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 8);
    assert_eq!(r[1..4], [0; 3]);
    // Windows 98's DirectDraw shows the window of exclusive mode when the
    // mode is set, and makes it topmost, while it is the foreground
    // window: the mouse's clicks then reach it.
    assert_eq!(r[4], 1);
    assert_eq!(r[5] & WS_EX_TOPMOST, WS_EX_TOPMOST);
    // Leaving exclusive mode, SetCooperativeLevel makes it a plain
    // window again (SetWindowPos with HWND_NOTOPMOST).
    assert_eq!(r[6], 0);
    assert_eq!(r[7] & WS_EX_TOPMOST, 0);
}

/// Exclusive mode set twice without a mode change, as Black & White sets
/// it: a visible 200x100 popup window, SetCooperativeLevel with
/// DDSCL_EXCLUSIVE and DDSCL_FULLSCREEN, the window's rectangle; then
/// SetWindowLongA puts in a style without WS_VISIBLE, which hides the
/// window, and SetCooperativeLevel sets the same level again: whether
/// the window is visible after each and its extended style.
fn level_again_program() -> (Vec<u8>, u32) {
    program(
        &[SCREEN_USER32, ("DDRAW.DLL", &["DirectDrawCreate"])],
        &screen_data(),
        |a, l| {
            let mut c = Calls { next: 0 };
            screen_window(a, l, &mut c, (200, 100))?;
            let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
            c.api(a, l, S_DIRECT_DRAW_CREATE, &create)?;
            let level = [Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)];
            c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
            let rect = [Arg::Val(HWND), Arg::At(RECT)];
            c.api(a, l, S_GET_WINDOW_RECT, &rect)?;
            let gwl_style = -16i32 as u32;
            let style = [Arg::Val(HWND), Arg::I(gwl_style), Arg::I(WS_POPUP)];
            c.api(a, l, S_SET_WINDOW_LONG, &style)?;
            c.api(a, l, S_IS_WINDOW_VISIBLE, &[Arg::Val(HWND)])?;
            c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
            c.api(a, l, S_IS_WINDOW_VISIBLE, &[Arg::Val(HWND)])?;
            let gwl_exstyle = -20i32 as u32;
            let ex_style = [Arg::Val(HWND), Arg::I(gwl_exstyle)];
            c.api(a, l, S_GET_WINDOW_LONG, &ex_style)?;
            finish(a, l)
        },
    )
}

#[test]
fn setting_exclusive_mode_again_shows_the_window_the_program_hid() {
    let (program, data) = level_again_program();
    let mut cpu = machine("level_again", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 9);
    assert_eq!(r[1..3], [0; 2]);
    // SetCooperativeLevel makes the window of exclusive full-screen mode
    // cover the screen, without a mode change (Wine's ddraw tests,
    // test_window_style, check the rectangle on Windows).
    assert_eq!(r[3], 1);
    let rect: Vec<u32> = (0..4).map(|i| peek(&cpu, data + RECT + 4 * i)).collect();
    assert_eq!(rect, [0, 0, 640, 480]);
    // A style without WS_VISIBLE hides the window.
    assert_eq!(r[4] & WS_VISIBLE, WS_VISIBLE);
    assert_eq!(r[5], 0);
    // The level set again shows it and makes it topmost while it is the
    // foreground window, as test_window_style finds on Windows.
    assert_eq!(r[6], 0);
    assert_eq!(r[7], 1);
    assert_eq!(r[8] & WS_EX_TOPMOST, WS_EX_TOPMOST);
}

/// SetCooperativeLevel with DDSCL_NORMAL among the flags: with
/// DDSCL_EXCLUSIVE alone, then with DDSCL_FULLSCREEN and DDSCL_EXCLUSIVE
/// for no window and for a visible 200x100 popup window, the window's
/// rectangle and extended style, then with DDSCL_FULLSCREEN and no
/// DDSCL_EXCLUSIVE, and the window's extended style after it.
fn normal_with_exclusive_program() -> (Vec<u8>, u32) {
    program(
        &[SCREEN_USER32, ("DDRAW.DLL", &["DirectDrawCreate"])],
        &screen_data(),
        |a, l| {
            let mut c = Calls { next: 0 };
            screen_window(a, l, &mut c, (200, 100))?;
            let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
            c.api(a, l, S_DIRECT_DRAW_CREATE, &create)?;
            let all = DDSCL_FULLSCREEN | DDSCL_EXCLUSIVE | DDSCL_NORMAL;
            let levels = [
                [Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_NORMAL)],
                [Arg::I(0), Arg::I(all)],
                [Arg::Val(HWND), Arg::I(all)],
            ];
            for level in &levels {
                c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, level)?;
            }
            let rect = [Arg::Val(HWND), Arg::At(RECT)];
            c.api(a, l, S_GET_WINDOW_RECT, &rect)?;
            let gwl_exstyle = -20i32 as u32;
            let ex_style = [Arg::Val(HWND), Arg::I(gwl_exstyle)];
            c.api(a, l, S_GET_WINDOW_LONG, &ex_style)?;
            let normal = [Arg::Val(HWND), Arg::I(DDSCL_FULLSCREEN | DDSCL_NORMAL)];
            c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &normal)?;
            c.api(a, l, S_GET_WINDOW_LONG, &ex_style)?;
            finish(a, l)
        },
    )
}

/// Current Wine's ddrawmodes test (testcooperativelevels_normal) checks
/// this on Windows (the 1.2.3 copy in `tests/conformance` predates those
/// checks): DDSCL_NORMAL with DDSCL_EXCLUSIVE fails without
/// DDSCL_FULLSCREEN or a window, and with both sets exclusive mode;
/// DDSCL_FULLSCREEN with DDSCL_NORMAL sets normal mode. Need for Speed:
/// Porsche Unleashed's DirectX 7 driver sets all three flags.
#[test]
fn normal_with_fullscreen_and_exclusive_sets_exclusive_mode() {
    let (program, data) = normal_with_exclusive_program();
    let mut cpu = machine("normal_with_exclusive", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 9);
    assert_eq!(r[1], 0);
    assert_eq!(r[2..5], [DDERR_INVALIDPARAMS, DDERR_INVALIDPARAMS, 0]);
    // Exclusive mode: the window, the foreground one, covers the screen
    // and is topmost.
    assert_eq!(r[5], 1);
    let rect: Vec<u32> = (0..4).map(|i| peek(&cpu, data + RECT + 4 * i)).collect();
    assert_eq!(rect, [0, 0, 640, 480]);
    assert_eq!(r[6] & WS_EX_TOPMOST, WS_EX_TOPMOST);
    // Normal mode: leaving exclusive mode takes the window out of the
    // topmost ones.
    assert_eq!(r[7], 0);
    assert_eq!(r[8] & WS_EX_TOPMOST, 0);
}

/// Exclusive mode set on a hidden 200x100 popup window, which isn't the
/// foreground window: whether the window is visible afterwards, its
/// rectangle and its extended style.
fn hidden_level_program() -> (Vec<u8>, u32) {
    program(
        &[SCREEN_USER32, ("DDRAW.DLL", &["DirectDrawCreate"])],
        &screen_data(),
        |a, l| {
            let mut c = Calls { next: 0 };
            styled_window(a, l, &mut c, (200, 100), WS_POPUP)?;
            let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
            c.api(a, l, S_DIRECT_DRAW_CREATE, &create)?;
            let level = [Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)];
            c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
            c.api(a, l, S_IS_WINDOW_VISIBLE, &[Arg::Val(HWND)])?;
            let rect = [Arg::Val(HWND), Arg::At(RECT)];
            c.api(a, l, S_GET_WINDOW_RECT, &rect)?;
            let gwl_exstyle = -20i32 as u32;
            let ex_style = [Arg::Val(HWND), Arg::I(gwl_exstyle)];
            c.api(a, l, S_GET_WINDOW_LONG, &ex_style)?;
            finish(a, l)
        },
    )
}

#[test]
fn exclusive_mode_covers_the_screen_with_a_hidden_window_it_leaves_hidden() {
    let (program, data) = hidden_level_program();
    let mut cpu = machine("hidden_level", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 6);
    assert_eq!(r[1..3], [0; 2]);
    // Wine's test_window_style finds this on Windows: the window covers
    // the screen, and as it wasn't the foreground window, its style and
    // extended style stay as they were. DirectDraw places the window
    // before it activates it.
    assert_eq!(r[3], 0);
    assert_eq!(r[4], 1);
    let rect: Vec<u32> = (0..4).map(|i| peek(&cpu, data + RECT + 4 * i)).collect();
    assert_eq!(rect, [0, 0, 640, 480]);
    assert_eq!(r[5] & WS_EX_TOPMOST, 0);
}

/// A DEVMODEA at `offset` with `fields` and the size and depth given.
fn devmode(data: &mut [u8], offset: u32, fields: u32, (w, h, bpp): (u32, u32, u32)) {
    put32(data, offset + 36, 124);
    put32(data, offset + 40, fields);
    put32(data, offset + 104, bpp);
    put32(data, offset + 108, w);
    put32(data, offset + 112, h);
}

/// ChangeDisplaySettingsA: a size EnumDisplaySettingsA doesn't list,
/// then 800x600 with the depth left out, the screen's size, a
/// WM_DISPLAYCHANGE left in the queue, the desktop window's rectangle
/// and EnumDisplaySettingsA's mode now; with `restore`, then the
/// desktop's own mode again. The window's procedure keeps the
/// WM_DISPLAYCHANGE messages it gets (`log_display_changes`), the change
/// to 800x600 being PHASE 1 and the one back 3.
fn change_settings_program(restore: bool) -> (Vec<u8>, u32) {
    // DM_PELSWIDTH and DM_PELSHEIGHT.
    const SIZE: u32 = 0x18_0000;
    let mut d = screen_data();
    devmode(&mut d, MODE, SIZE, (1000, 700, 0));
    devmode(&mut d, MODE2, SIZE, (800, 600, 0));
    program(&[SCREEN_USER32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        screen_window(a, l, &mut c, (200, 100))?;
        log_display_changes(a, l)?;
        c.api(a, l, S_CHANGE_DISPLAY_SETTINGS, &[Arg::At(MODE), Arg::I(0)])?;
        let change = [Arg::At(MODE2), Arg::I(0)];
        in_phase(a, l, |a| c.api(a, l, S_CHANGE_DISPLAY_SETTINGS, &change))?;
        screen_metrics(a, l, &mut c)?;
        display_change(a, l, &mut c)?;
        c.api(a, l, S_GET_DESKTOP_WINDOW, &[])?;
        a.push(l.at(RECT) as i32)?;
        a.push(eax)?;
        a.call(l.import(S_GET_WINDOW_RECT))?;
        c.keep(a, l)?;
        let current = [Arg::I(0), Arg::I(ENUM_CURRENT_SETTINGS), Arg::At(MODE)];
        c.api(a, l, S_ENUM_DISPLAY_SETTINGS, &current)?;
        if restore {
            let back = [Arg::I(0), Arg::I(0)];
            in_phase(a, l, |a| c.api(a, l, S_CHANGE_DISPLAY_SETTINGS, &back))?;
            screen_metrics(a, l, &mut c)?;
        }
        finish(a, l)
    })
}

#[test]
fn change_display_settings_sets_the_desktops_size() {
    let (program, data) = change_settings_program(false);
    let mut cpu = machine("change_settings", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 9);
    assert_eq!(r[1..3], [DISP_CHANGE_BADMODE, 0]);
    assert_eq!(r[3..5], [800, 600]);
    // The window is told within the call that changed the mode, as on
    // Windows 98 SE (fixtures/probe-display-change-sent), and the one
    // that failed tells nothing. Nothing waits in the queue.
    assert_eq!(peek(&cpu, data + SEEN), 1);
    assert_eq!(seen(&cpu, data, 0)[1..], [600 << 16 | 800, 1]);
    assert_eq!(r[5], 0);
    let rect: Vec<u32> = (0..4).map(|i| peek(&cpu, data + RECT + 4 * i)).collect();
    assert_eq!(rect, [0, 0, 800, 600]);
    assert_eq!(r[7..9], [1, 1]);
    let size = (peek(&cpu, data + MODE + 108), peek(&cpu, data + MODE + 112));
    assert_eq!(size, (800, 600));
    // The display shows the desktop at 800x600.
    let mode = cpu.bus.vbe.mode.expect("a VBE mode");
    assert_eq!((mode.width, mode.height), (800, 600));
}

#[test]
fn change_display_settings_without_a_mode_gives_the_desktops_back() {
    let (program, data) = change_settings_program(true);
    let mut cpu = machine("change_settings_back", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 12);
    assert_eq!(r[3..5], [800, 600]);
    assert_eq!(r[9..12], [0, 640, 480]);
    let mode = cpu.bus.vbe.mode.expect("a VBE mode");
    assert_eq!((mode.width, mode.height), (640, 480));
    assert_eq!(peek(&cpu, data + SEEN), 2);
    assert_eq!(seen(&cpu, data, 1)[1..], [480 << 16 | 640, 3]);
}

/// SendNotifyMessageA to the broadcast address with WM_USER + 1, then
/// with WM_DISPLAYCHANGE, PostMessageA with WM_USER + 2, SendMessageA
/// with WM_USER + 3, each in its PHASE, and a message from WM_USER on
/// left in the queue. The window's procedure keeps the messages it gets
/// (`log_display_changes`).
fn broadcast_program() -> (Vec<u8>, u32) {
    program(&[SCREEN_USER32], &screen_data(), |a, l| {
        let mut c = Calls { next: 0 };
        screen_window(a, l, &mut c, (200, 100))?;
        log_display_changes(a, l)?;
        let to = Arg::I(HWND_BROADCAST);
        let user = [to, Arg::I(WM_USER + 1), Arg::I(1), Arg::I(2)];
        in_phase(a, l, |a| c.api(a, l, S_SEND_NOTIFY_MESSAGE, &user))?;
        let display = [to, Arg::I(WM_DISPLAYCHANGE), Arg::I(16), Arg::I(3)];
        in_phase(a, l, |a| c.api(a, l, S_SEND_NOTIFY_MESSAGE, &display))?;
        let post = [to, Arg::I(WM_USER + 2), Arg::I(4), Arg::I(5)];
        in_phase(a, l, |a| c.api(a, l, S_POST_MESSAGE, &post))?;
        let send = [to, Arg::I(WM_USER + 3), Arg::I(6), Arg::I(7)];
        in_phase(a, l, |a| c.api(a, l, S_SEND_MESSAGE, &send))?;
        let (from, to) = (Arg::I(WM_USER), Arg::I(0xBFFF));
        let peek = [Arg::At(MSG), Arg::I(0), from, to, Arg::I(PM_REMOVE)];
        c.api(a, l, S_PEEK_MESSAGE, &peek)?;
        finish(a, l)
    })
}

/// On Windows 98 SE SendNotifyMessageA to the broadcast address sends
/// the message to the calling thread's windows before it returns, and a
/// broadcast of a message from WM_USER to 0xBFFF reaches no window,
/// though it returns TRUE (fixtures/probe-display-change-sent).
#[test]
fn broadcasts_send_to_the_threads_windows_and_skip_private_messages() {
    let (program, data) = broadcast_program();
    let mut cpu = machine("broadcasts", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 6);
    assert_eq!(r[1..5], [1; 4], "the broadcasts return TRUE");
    assert_eq!(peek(&cpu, data + SEEN), 1, "only WM_DISPLAYCHANGE came");
    assert_eq!(seen(&cpu, data, 0), [16, 3, 3], "within its call");
    assert_eq!(r[5], 0, "nothing in the queue");
}

/// A window minimized at 640x480, then moved 38 pixels down with
/// MoveWindow, as Thrillride moves it, then to 100,100: its rectangle
/// after each move.
fn minimized_moved_program() -> (Vec<u8>, u32) {
    const SW_MINIMIZE: u32 = 6;
    const M_SHOW_WINDOW: usize = 1;
    const M_MOVE_WINDOW: usize = 2;
    const M_GET_WINDOW_RECT: usize = 3;
    let user32: (&str, &[&str]) = (
        "USER32.DLL",
        &[
            "CreateWindowExA",
            "ShowWindow",
            "MoveWindow",
            "GetWindowRect",
        ],
    );
    program(&[user32], &screen_data(), |a, l| {
        let mut c = Calls { next: 0 };
        screen_window(a, l, &mut c, (200, 100))?;
        let minimize = [Arg::Val(HWND), Arg::I(SW_MINIMIZE)];
        c.api(a, l, M_SHOW_WINDOW, &minimize)?;
        for (n, (x, y)) in [(0, 456 + 38), (100, 100)].into_iter().enumerate() {
            let to = [x, y, 160, 24, 0].map(Arg::I);
            c.api(a, l, M_MOVE_WINDOW, &[&[Arg::Val(HWND)], &to[..]].concat())?;
            let rect = [Arg::Val(HWND), Arg::At(RECT + 0x10 * n as u32)];
            c.api(a, l, M_GET_WINDOW_RECT, &rect)?;
        }
        finish(a, l)
    })
}

#[test]
fn a_minimized_window_stays_where_it_is_when_moved() {
    // Windows 98 SE leaves a minimized top-level window at 3000,3000,
    // where the taskbar's button stands for it, whatever MoveWindow asks
    // (fixtures/probe-minimized-move). The built-in Windows leaves its
    // caption at the bottom left of the screen. Thrillride moves its
    // minimized window down by its caption and menu bar, as it hides
    // them above the screen when it isn't minimized (#3248).
    let (program, data) = minimized_moved_program();
    let mut cpu = machine("minimized_moved", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 6);
    // MoveWindow and GetWindowRect give nonzero.
    assert!(r[2..].iter().all(|&v| v != 0), "{r:?}");
    let rect = |at: u32| -> Vec<i32> {
        (0..4)
            .map(|i| peek(&cpu, data + at + 4 * i) as i32)
            .collect()
    };
    assert_eq!(rect(RECT), [0, 456, 160, 480], "moved down");
    assert_eq!(rect(RECT + 0x10), [0, 456, 160, 480], "moved to 100,100");
}

/// A window minimized at 800x600 and the desktop's 640x480 given back:
/// its rectangle after each. A popup's minimized caption is 160x24 at
/// the bottom left of the screen.
fn minimized_mode_program() -> (Vec<u8>, u32) {
    // DM_PELSWIDTH and DM_PELSHEIGHT.
    const SIZE: u32 = 0x18_0000;
    const SW_MINIMIZE: u32 = 6;
    const M_CHANGE_DISPLAY_SETTINGS: usize = 1;
    const M_SHOW_WINDOW: usize = 2;
    const M_GET_WINDOW_RECT: usize = 3;
    let user32: (&str, &[&str]) = (
        "USER32.DLL",
        &[
            "CreateWindowExA",
            "ChangeDisplaySettingsA",
            "ShowWindow",
            "GetWindowRect",
        ],
    );
    let mut d = screen_data();
    devmode(&mut d, MODE2, SIZE, (800, 600, 0));
    program(&[user32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        screen_window(a, l, &mut c, (200, 100))?;
        let mode = [Arg::At(MODE2), Arg::I(0)];
        c.api(a, l, M_CHANGE_DISPLAY_SETTINGS, &mode)?;
        let minimize = [Arg::Val(HWND), Arg::I(SW_MINIMIZE)];
        c.api(a, l, M_SHOW_WINDOW, &minimize)?;
        let rect = [Arg::Val(HWND), Arg::At(RECT)];
        c.api(a, l, M_GET_WINDOW_RECT, &rect)?;
        let desktop = [Arg::I(0), Arg::I(0)];
        c.api(a, l, M_CHANGE_DISPLAY_SETTINGS, &desktop)?;
        let rect = [Arg::Val(HWND), Arg::At(RECT + 0x10)];
        c.api(a, l, M_GET_WINDOW_RECT, &rect)?;
        finish(a, l)
    })
}

#[test]
fn a_minimized_window_stays_on_the_screen_when_the_mode_shrinks() {
    // The built-in Windows has no taskbar: the minimized caption stands
    // in for the taskbar's button, which stays on the screen in any
    // mode. 3D Ultra Pinball: Thrillride minimizes its window at 800x600
    // and the desktop's 640x480 comes back (#3248).
    let (program, data) = minimized_mode_program();
    let mut cpu = machine("minimized_mode", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 6);
    // ChangeDisplaySettingsA succeeds both times; ShowWindow and
    // GetWindowRect give nonzero.
    assert_eq!([r[1], r[4]], [0, 0]);
    assert!(r[2] != 0 && r[3] != 0 && r[5] != 0, "{r:?}");
    let rect = |at: u32| -> Vec<i32> {
        (0..4)
            .map(|i| peek(&cpu, data + at + 4 * i) as i32)
            .collect()
    };
    assert_eq!(rect(RECT), [0, 576, 160, 600], "at 800x600");
    assert_eq!(rect(RECT + 0x10), [0, 456, 160, 480], "at 640x480");
}

/// A popup of no size, as Iron Helix makes its window, maximized and
/// minimized. Then, with IsZoomed after each: SW_RESTORE, which
/// maximizes it again (its rectangle and GetWindowPlacement before it are
/// kept), SW_RESTORE again, which gives it its normal size, and after it
/// is maximized and minimized once more, SW_SHOWNORMAL.
fn restore_maximized_program() -> (Vec<u8>, u32) {
    const SW_SHOWNORMAL: u32 = 1;
    const SW_MAXIMIZE: u32 = 3;
    const SW_MINIMIZE: u32 = 6;
    const SW_RESTORE: u32 = 9;
    const M_SHOW_WINDOW: usize = 1;
    const M_GET_WINDOW_RECT: usize = 2;
    const M_IS_ZOOMED: usize = 3;
    const M_GET_WINDOW_PLACEMENT: usize = 4;
    let user32: (&str, &[&str]) = (
        "USER32.DLL",
        &[
            "CreateWindowExA",
            "ShowWindow",
            "GetWindowRect",
            "IsZoomed",
            "GetWindowPlacement",
        ],
    );
    let mut d = screen_data();
    put32(&mut d, MODE, 44);
    program(&[user32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        screen_window(a, l, &mut c, (0, 0))?;
        let show = |cmd| [Arg::Val(HWND), Arg::I(cmd)];
        let hwnd = [Arg::Val(HWND)];
        c.api(a, l, M_SHOW_WINDOW, &show(SW_MAXIMIZE))?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_MINIMIZE))?;
        let placement = [Arg::Val(HWND), Arg::At(MODE)];
        c.api(a, l, M_GET_WINDOW_PLACEMENT, &placement)?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_RESTORE))?;
        c.api(a, l, M_IS_ZOOMED, &hwnd)?;
        let rect = [Arg::Val(HWND), Arg::At(RECT)];
        c.api(a, l, M_GET_WINDOW_RECT, &rect)?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_RESTORE))?;
        c.api(a, l, M_IS_ZOOMED, &hwnd)?;
        let rect = [Arg::Val(HWND), Arg::At(RECT + 0x10)];
        c.api(a, l, M_GET_WINDOW_RECT, &rect)?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_MAXIMIZE))?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_MINIMIZE))?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_SHOWNORMAL))?;
        c.api(a, l, M_IS_ZOOMED, &hwnd)?;
        finish(a, l)
    })
}

#[test]
fn a_window_minimized_from_maximized_is_restored_maximized() {
    // Windows 98 SE restores a window that was maximized when it was
    // minimized to maximized with SW_RESTORE (and SC_RESTORE and a double
    // click on its caption, which give SW_RESTORE), and says so with
    // WPF_RESTORETOMAXIMIZED; SW_SHOWNORMAL gives it its normal size
    // (fixtures/probe-restore-maximized). Iron Helix's Pause minimizes
    // its maximized window of no size, which came back at 0x0 (#3789).
    let (program, data) = restore_maximized_program();
    let mut cpu = machine("restore_maximized", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 14);
    assert!(r[0] != 0 && r[3] != 0, "{r:?}");
    // GetWindowPlacement's flags and showCmd while minimized.
    let placement = |at: u32| peek(&cpu, data + MODE + at);
    assert_eq!([placement(4), placement(8)], [2, 2], "WPF_RESTORETOMAXIMIZED, minimized");
    assert_eq!(r[5], 1, "maximized by SW_RESTORE");
    let rect = |at: u32| -> Vec<i32> {
        (0..4)
            .map(|i| peek(&cpu, data + at + 4 * i) as i32)
            .collect()
    };
    assert_eq!(rect(RECT), [0, 0, 640, 480], "the whole screen");
    assert_eq!(r[8], 0, "SW_RESTORE again gives the normal size");
    assert_eq!(rect(RECT + 0x10), [0, 0, 0, 0], "the normal size");
    assert_eq!(r[13], 0, "SW_SHOWNORMAL gives the normal size");
}

/// `restore_maximized_program`'s popup of no size, minimized by
/// SetWindowPlacement with WPF_RESTORETOMAXIMIZED and restored with
/// SW_RESTORE; minimized from maximized, given SetWindowPlacement's
/// SW_SHOWMINIMIZED with no flags and restored with SW_RESTORE;
/// maximized, minimized and restored with SW_SHOWNOACTIVATE. IsZoomed
/// after each restore. Then, back at its normal size, maximized by
/// SetWindowPlacement with another normal rectangle and no flags, and
/// restored with SW_RESTORE: its rectangle, and GetWindowPlacement before
/// and after, to MODE and MODE + 0x40.
fn placement_restore_program() -> (Vec<u8>, u32) {
    const SW_SHOWMINIMIZED: u32 = 2;
    const SW_MAXIMIZE: u32 = 3;
    const SW_SHOWNOACTIVATE: u32 = 4;
    const SW_MINIMIZE: u32 = 6;
    const SW_RESTORE: u32 = 9;
    const WPF_RESTORETOMAXIMIZED: u32 = 2;
    const M_SHOW_WINDOW: usize = 1;
    const M_IS_ZOOMED: usize = 2;
    const M_SET_WINDOW_PLACEMENT: usize = 3;
    const M_GET_WINDOW_RECT: usize = 4;
    const M_GET_WINDOW_PLACEMENT: usize = 5;
    let user32: (&str, &[&str]) = (
        "USER32.DLL",
        &[
            "CreateWindowExA",
            "ShowWindow",
            "IsZoomed",
            "SetWindowPlacement",
            "GetWindowRect",
            "GetWindowPlacement",
        ],
    );
    let mut d = screen_data();
    // WINDOWPLACEMENTs: minimized at the default place with a normal
    // rectangle of no size, with WPF_RESTORETOMAXIMIZED and without, and
    // maximized with the normal rectangle 10,20 to 110,70.
    let placements = [
        (MODE, WPF_RESTORETOMAXIMIZED, SW_SHOWMINIMIZED, [0; 4]),
        (MODE + 0x40, 0, SW_SHOWMINIMIZED, [0; 4]),
        (MODE2, 0, SW_MAXIMIZE, [10, 20, 110, 70]),
    ];
    for (at, flags, cmd, normal) in placements {
        let words = [44, flags, cmd, !0, !0, !0, !0];
        for (i, v) in (0..).zip(words.into_iter().chain(normal)) {
            put32(&mut d, at + 4 * i, v);
        }
    }
    program(&[user32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        screen_window(a, l, &mut c, (0, 0))?;
        let show = |cmd| [Arg::Val(HWND), Arg::I(cmd)];
        let hwnd = [Arg::Val(HWND)];
        let place = |at| [Arg::Val(HWND), Arg::At(at)];
        c.api(a, l, M_SET_WINDOW_PLACEMENT, &place(MODE))?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_RESTORE))?;
        c.api(a, l, M_IS_ZOOMED, &hwnd)?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_MINIMIZE))?;
        c.api(a, l, M_SET_WINDOW_PLACEMENT, &place(MODE + 0x40))?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_RESTORE))?;
        c.api(a, l, M_IS_ZOOMED, &hwnd)?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_MAXIMIZE))?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_MINIMIZE))?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_SHOWNOACTIVATE))?;
        c.api(a, l, M_IS_ZOOMED, &hwnd)?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_RESTORE))?;
        c.api(a, l, M_SET_WINDOW_PLACEMENT, &place(MODE2))?;
        c.api(a, l, M_GET_WINDOW_PLACEMENT, &place(MODE))?;
        c.api(a, l, M_SHOW_WINDOW, &show(SW_RESTORE))?;
        let rect = [Arg::Val(HWND), Arg::At(RECT)];
        c.api(a, l, M_GET_WINDOW_RECT, &rect)?;
        c.api(a, l, M_GET_WINDOW_PLACEMENT, &place(MODE + 0x40))?;
        finish(a, l)
    })
}

#[test]
fn set_window_placement_says_whether_a_restore_maximizes() {
    // Windows 98 SE takes WPF_RESTORETOMAXIMIZED, and its absence, from
    // SetWindowPlacement's flags for a window it minimizes, and
    // SW_SHOWNOACTIVATE restores a window minimized from maximized to
    // maximized, as SW_RESTORE does (fixtures/probe-restore-maximized).
    // A window that SetWindowPlacement maximizes is restored to the
    // placement's rcNormalPosition, which WINDOWPLACEMENT's
    // documentation defines as its restored position. GetWindowPlacement
    // gives WPF_RESTORETOMAXIMIZED while it is maximized, and not after
    // that, as SetWindowPlacement's flags didn't have it
    // (fixtures/probe-set-window-placement).
    let (program, data) = placement_restore_program();
    let mut cpu = machine("placement_restore", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 18);
    assert!(r[0] != 0 && r[14] != 0 && r[17] != 0, "{r:?}");
    assert_eq!([r[1], r[5], r[13]], [1, 1, 1], "SetWindowPlacement succeeds");
    assert_eq!(r[3], 1, "WPF_RESTORETOMAXIMIZED: maximized by SW_RESTORE");
    assert_eq!(r[7], 0, "no flags: SW_RESTORE gives the normal size");
    assert_eq!(r[11], 1, "maximized by SW_SHOWNOACTIVATE");
    let rect: Vec<i32> = (0..4)
        .map(|i| peek(&cpu, data + RECT + 4 * i) as i32)
        .collect();
    assert_eq!(rect, [10, 20, 110, 70], "the placement's normal rectangle");
    // GetWindowPlacement's flags and showCmd.
    let placement = |at: u32| [4, 8].map(|i| peek(&cpu, data + at + i));
    assert_eq!(placement(MODE), [2, 3], "maximized");
    assert_eq!(placement(MODE + 0x40), [0, 1], "restored");
}

/// `screen_window`'s window, given up to four WINDOWPLACEMENTs (length,
/// show command and normal rectangle) by SetWindowPlacement, each followed
/// by GetWindowRect to `PIXELS` on.
fn placement_moves_program(placements: &[(u32, u32, [u32; 4])]) -> (Vec<u8>, u32) {
    const M_SET_WINDOW_PLACEMENT: usize = 1;
    const M_GET_WINDOW_RECT: usize = 2;
    let user32: (&str, &[&str]) = (
        "USER32.DLL",
        &["CreateWindowExA", "SetWindowPlacement", "GetWindowRect"],
    );
    assert!(placements.len() <= 4, "SEEN comes after the fourth");
    let mut d = screen_data();
    for (n, &(length, cmd, normal)) in (0..).zip(placements) {
        let words = [length, 0, cmd, !0, !0, !0, !0];
        for (i, v) in (0..).zip(words.into_iter().chain(normal)) {
            put32(&mut d, MODE + 0x40 * n + 4 * i, v);
        }
    }
    program(&[user32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        screen_window(a, l, &mut c, (200, 100))?;
        for i in 0..placements.len() as u32 {
            let place = [Arg::Val(HWND), Arg::At(MODE + 0x40 * i)];
            c.api(a, l, M_SET_WINDOW_PLACEMENT, &place)?;
            let rect = [Arg::Val(HWND), Arg::At(PIXELS + 16 * i)];
            c.api(a, l, M_GET_WINDOW_RECT, &rect)?;
        }
        finish(a, l)
    })
}

#[test]
fn set_window_placement_moves_the_window_with_any_show_command() {
    // Windows 98 SE moves the window with SW_SHOWDEFAULT too, brings one
    // that is wholly off the work area back onto it, and refuses a
    // structure of another length (fixtures/probe-set-window-placement).
    // Flight Simulator 2000 places its window with SW_SHOWDEFAULT.
    const SW_SHOWNORMAL: u32 = 1;
    const SW_SHOWDEFAULT: u32 = 10;
    let (program, data) = placement_moves_program(&[
        (44, SW_SHOWDEFAULT, [10, 20, 110, 70]),
        (44, SW_SHOWNORMAL, [20000, 20000, 20100, 20050]),
        (0, SW_SHOWNORMAL, [30, 40, 130, 90]),
    ]);
    let mut cpu = machine("placement_moves", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 7);
    assert!(r[0] != 0, "{r:?}");
    assert_eq!([r[1], r[3], r[5]], [1, 1, 0], "what it returns");
    let rect = |n: u32| -> Vec<i32> {
        (0..4)
            .map(|i| peek(&cpu, data + PIXELS + 16 * n + 4 * i) as i32)
            .collect()
    };
    assert_eq!(rect(0), [10, 20, 110, 70], "SW_SHOWDEFAULT");
    let (w, h) = (640, 480);
    assert_eq!(rect(1), [w - 100, h - 50, w, h], "back on the screen");
    assert_eq!(rect(2), rect(1), "a refused structure moves nothing");
}

#[test]
fn set_window_placement_takes_signed_words_and_only_known_show_commands() {
    // Windows 98 SE takes each edge of 65531, 65515, 95, 29 by its signed
    // low word, so the window isn't one to bring back onto the work area.
    // With the show commands 11 and 12 it only moves a
    // window (fixtures/probe-set-window-placement); ShowWindow's 11 would
    // minimize this one.
    const SW_SHOWNORMAL: u32 = 1;
    let (program, data) = placement_moves_program(&[
        (44, SW_SHOWNORMAL, [65531, 65515, 95, 29]),
        (44, 11, [30, 40, 130, 90]),
        (44, 12, [50, 60, 150, 110]),
    ]);
    let mut cpu = machine_made("placement_signed", program, |base| {
        let mut cpu = Cpu::new(base);
        cpu.bus.win32.version = WindowsVersion::Win98Se;
        cpu
    });
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 7);
    assert!(r.iter().all(|&v| v != 0), "{r:?}");
    let rect = |n: u32| -> Vec<i32> {
        (0..4)
            .map(|i| peek(&cpu, data + PIXELS + 16 * n + 4 * i) as i32)
            .collect()
    };
    assert_eq!(rect(0), [-5, -21, 95, 29], "signed words");
    assert_eq!(rect(1), [30, 40, 130, 90], "show command 11");
    assert_eq!(rect(2), [50, 60, 150, 110], "show command 12");
}

/// A child window, minimized by SetWindowPlacement with a ptMinPosition
/// but without WPF_SETMINPOSITION and then with it, and its top-level
/// parent, with one below the screen and the flag. Each call is followed
/// by GetWindowRect to `PIXELS` on, the child restored between its. Last,
/// GetWindowPlacement of the parent, to MODE2.
fn minimized_place_program() -> (Vec<u8>, u32) {
    const SW_SHOWMINIMIZED: u32 = 2;
    const M_SET_WINDOW_PLACEMENT: usize = 1;
    const M_GET_WINDOW_RECT: usize = 2;
    const M_GET_WINDOW_PLACEMENT: usize = 3;
    const M_SHOW_WINDOW: usize = 4;
    const SW_SHOWNORMAL: u32 = 1;
    // The second call's result.
    const CHILD: u32 = RESULTS + 4;
    let user32: (&str, &[&str]) = (
        "USER32.DLL",
        &[
            "CreateWindowExA",
            "SetWindowPlacement",
            "GetWindowRect",
            "GetWindowPlacement",
            "ShowWindow",
        ],
    );
    let mut d = screen_data();
    let placements = [
        (MODE, 0, [30, 40], [5, 6, 55, 46]),
        (MODE + 0x40, 1, [30, 40], [5, 6, 55, 46]),
        (MODE + 0x80, 1, [0, 600], [0, 0, 400, 300]),
    ];
    for (at, flags, [x, y], normal) in placements {
        let words = [44, flags, SW_SHOWMINIMIZED, x, y, !0, !0];
        for (i, v) in (0..).zip(words.into_iter().chain(normal)) {
            put32(&mut d, at + 4 * i, v);
        }
    }
    put32(&mut d, MODE2, 44);
    program(&[user32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        screen_window(a, l, &mut c, (400, 300))?;
        let i = Arg::I;
        let (class, style) = (Arg::At(CLASS), i(WS_CHILD | WS_VISIBLE));
        let place = [i(5), i(6), i(50), i(40)];
        let owner = [Arg::Val(HWND), i(0), i(BASE), i(0)];
        let child = [&[i(0), class, class, style], &place[..], &owner[..]].concat();
        c.api(a, l, S_CREATE_WINDOW, &child)?;
        for (n, hwnd) in [(0, CHILD), (1, CHILD), (2, HWND)] {
            let place = [Arg::Val(hwnd), Arg::At(MODE + 0x40 * n)];
            c.api(a, l, M_SET_WINDOW_PLACEMENT, &place)?;
            let rect = [Arg::Val(hwnd), Arg::At(PIXELS + 16 * n)];
            c.api(a, l, M_GET_WINDOW_RECT, &rect)?;
            c.api(a, l, M_SHOW_WINDOW, &[Arg::Val(CHILD), i(SW_SHOWNORMAL)])?;
        }
        let placement = [Arg::Val(HWND), Arg::At(MODE2)];
        c.api(a, l, M_GET_WINDOW_PLACEMENT, &placement)?;
        finish(a, l)
    })
}

#[test]
fn a_minimum_position_places_a_minimized_child_and_no_top_level_window() {
    // Windows 98 SE minimizes a window with a taskbar button to its own
    // place whatever ptMinPosition says, and GetWindowPlacement gives that
    // place (fixtures/probe-set-window-placement). The built-in Windows
    // shows the caption there, so a program can't put it below the screen
    // (#3257). A child goes where its ptMinPosition says, in its parent,
    // but only with WPF_SETMINPOSITION, else to the bottom of the parent.
    let (program, data) = minimized_place_program();
    let mut cpu = machine("minimized_place", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 12);
    for i in [0, 1, 2, 3, 5, 6, 8, 9, 11] {
        assert!(r[i] != 0, "{r:?}");
    }
    let words = |at: u32, n: u32| -> Vec<i32> {
        (0..n)
            .map(|i| peek(&cpu, data + at + 4 * i) as i32)
            .collect()
    };
    assert_eq!(words(PIXELS, 4), [0, 276, 160, 300], "the child");
    assert_eq!(words(PIXELS + 16, 4), [30, 40, 190, 64], "with the flag");
    assert_eq!(words(PIXELS + 32, 4), [0, 456, 160, 480], "the parent");
    assert_eq!(words(MODE2 + 12, 2), [0, 456], "ptMinPosition");
}

/// `minimized_mode_program` with DirectDraw's mode, as Thrillride sets
/// it: full screen at 800x600 from the window, which is minimized, then
/// the DirectDraw object released, which gives the desktop's mode back;
/// the window's rectangle after each.
fn minimized_ddraw_mode_program() -> (Vec<u8>, u32) {
    const SW_MINIMIZE: u32 = 6;
    const M_SHOW_WINDOW: usize = 1;
    const M_GET_WINDOW_RECT: usize = 2;
    const M_DIRECT_DRAW_CREATE: usize = 3;
    let user32: (&str, &[&str]) = (
        "USER32.DLL",
        &["CreateWindowExA", "ShowWindow", "GetWindowRect"],
    );
    let ddraw: (&str, &[&str]) = ("DDRAW.DLL", &["DirectDrawCreate"]);
    program(&[user32, ddraw], &screen_data(), |a, l| {
        let mut c = Calls { next: 0 };
        screen_window(a, l, &mut c, (200, 100))?;
        let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
        c.api(a, l, M_DIRECT_DRAW_CREATE, &create)?;
        let level = Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
        let mode = [Arg::I(800), Arg::I(600), Arg::I(8)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        let minimize = [Arg::Val(HWND), Arg::I(SW_MINIMIZE)];
        c.api(a, l, M_SHOW_WINDOW, &minimize)?;
        let rect = [Arg::Val(HWND), Arg::At(RECT)];
        c.api(a, l, M_GET_WINDOW_RECT, &rect)?;
        c.com(a, l, DD, DD_RELEASE, &[])?;
        let rect = [Arg::Val(HWND), Arg::At(RECT + 0x10)];
        c.api(a, l, M_GET_WINDOW_RECT, &rect)?;
        finish(a, l)
    })
}

#[test]
fn a_minimized_window_stays_on_the_screen_when_directdraw_gives_the_mode_back() {
    // As `a_minimized_window_stays_on_the_screen_when_the_mode_shrinks`,
    // with the mode DirectDraw sets, as Thrillride does. SW_MINIMIZE of
    // the foreground window gives the activation away once the window
    // is minimized (fixtures/probe-showwindow-minmax), and DirectDraw
    // gives the desktop's mode back as its window is deactivated
    // (fixtures/probe-ddraw-deactivate): the caption, put at the bottom
    // of the 800x600 screen, moves up onto the 640x480 one before
    // ShowWindow returns, and stays there as the object is released.
    let (program, data) = minimized_ddraw_mode_program();
    let mut cpu = machine("minimized_ddraw_mode", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 8);
    // DirectDraw's calls succeed, the last reference goes; GetWindowRect
    // gives nonzero.
    assert_eq!([r[1], r[2], r[3], r[6]], [0; 4], "{r:?}");
    assert!(r[5] != 0 && r[7] != 0, "{r:?}");
    let rect = |at: u32| -> Vec<i32> {
        (0..4)
            .map(|i| peek(&cpu, data + at + 4 * i) as i32)
            .collect()
    };
    assert_eq!(rect(RECT), [0, 456, 160, 480], "minimized, deactivated");
    assert_eq!(rect(RECT + 0x10), [0, 456, 160, 480], "released");
}

/// A game's window in exclusive mode with a primary surface, at 800x600
/// if it `sets` a mode, minimized and restored: the screen's size at each
/// step, and whether the surface is lost at the end. With `gives_back` it
/// calls RestoreDisplayMode while it is minimized.
fn restored_ddraw_mode_program(sets: bool, gives_back: bool, flags: u32) -> (Vec<u8>, u32) {
    const S_SHOW_WINDOW: usize = 16;
    const S_DISPATCH_MESSAGE: usize = 17;
    const SW_MINIMIZE: u32 = 6;
    const SW_RESTORE: u32 = 9;
    let mut d = screen_data();
    desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    let dlls = [
        SCREEN_USER32,
        ("DDRAW.DLL", &["DirectDrawCreate"][..]),
        ("USER32.DLL", &["ShowWindow", "DispatchMessageA"][..]),
    ];
    program(&dlls, &d, |a, l| {
        let mut c = Calls { next: 0 };
        screen_window(a, l, &mut c, (640, 480))?;
        let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
        c.api(a, l, S_DIRECT_DRAW_CREATE, &create)?;
        let level = Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN | flags);
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
        let mode = [Arg::I(800), Arg::I(600), Arg::I(16)];
        if sets {
            c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        } else {
            c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
        }
        let primary = [Arg::At(DESC), Arg::At(FRONT), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &primary)?;
        screen_metrics(a, l, &mut c)?;
        for show in [SW_MINIMIZE, SW_RESTORE] {
            c.api(a, l, S_SHOW_WINDOW, &[Arg::Val(HWND), Arg::I(show)])?;
            // Every message in the queue.
            let any = Arg::I(0);
            let peek = [Arg::At(MSG), any, any, any, Arg::I(PM_REMOVE)];
            let (mut next, mut empty) = (a.create_label(), a.create_label());
            a.set_label(&mut next)?;
            c.api(a, l, S_PEEK_MESSAGE, &peek)?;
            a.test(eax, eax)?;
            a.jz(empty)?;
            c.api(a, l, S_DISPATCH_MESSAGE, &[Arg::At(MSG)])?;
            a.jmp(next)?;
            a.set_label(&mut empty)?;
            screen_metrics(a, l, &mut c)?;
            if show == SW_MINIMIZE && gives_back {
                c.com(a, l, DD, DD_RESTORE_DISPLAY_MODE, &[])?;
            } else {
                c.com(a, l, FRONT, S_IS_LOST, &[])?;
            }
        }
        finish(a, l)
    })
}

/// A game's window that is restored has the game's mode again, and its
/// surface is lost, as on Windows 98 SE with S3's and 3dfx's drivers
/// (`fixtures/probe-ddraw-deactivate`). On main the desktop's mode stayed,
/// and Hopkins FBI, which sets its mode only once, drew stripes across the
/// desktop. RestoreDisplayMode meanwhile doesn't change that. A game in
/// the desktop's mode keeps its surface.
#[test]
fn a_restored_window_has_its_mode_again() {
    const DDSCL_NOWINDOWCHANGES: u32 = 0x4;
    const DDERR_SURFACELOST: u32 = 0x8876_01C2;
    for (card, sets, gives_back, flags) in [
        (FlipCard::S3, true, false, 0),
        (FlipCard::Virge, true, false, 0),
        (FlipCard::Voodoo3, true, false, 0),
        (FlipCard::Voodoo3, true, false, DDSCL_NOWINDOWCHANGES),
        (FlipCard::Virge, true, true, 0),
        (FlipCard::Virge, false, false, 0),
    ] {
        let (program, data) = restored_ddraw_mode_program(sets, gives_back, flags);
        let mut cpu = machine_with_card(&format!("restored_{sets}_{gives_back}_{flags}"), program, card);
        run_until_done(&mut cpu, data);
        let r = results(&mut cpu, data, 19);
        let own = if sets { [800, 600] } else { [640, 480] };
        assert_eq!(r[1..5], [0; 4], "{card:?}: {r:?}");
        assert_eq!(r[5..7], own, "{card:?}: the game's");
        assert_eq!(r[10..12], [640, 480], "{card:?}: minimized");
        assert_eq!(r[16..18], own, "{card:?}: restored");
        let lost = if sets { DDERR_SURFACELOST } else { 0 };
        assert_eq!(r[18], lost, "{card:?}: the surface");
    }
}

/// A window on the desktop, the screen's size, the desktop's own mode
/// (EnumDisplaySettingsA's ENUM_REGISTRY_SETTINGS), then
/// ChangeDisplaySettingsA to 1024x768 and the screen's size, then the
/// desktop's own mode again and its size.
fn own_size_program() -> (Vec<u8>, u32) {
    // DM_PELSWIDTH and DM_PELSHEIGHT.
    const SIZE: u32 = 0x18_0000;
    const ENUM_REGISTRY_SETTINGS: u32 = 0xFFFF_FFFE;
    let mut d = screen_data();
    devmode(&mut d, MODE2, SIZE, (1024, 768, 0));
    program(&[SCREEN_USER32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        screen_window(a, l, &mut c, (200, 100))?;
        screen_metrics(a, l, &mut c)?;
        let own = [Arg::I(0), Arg::I(ENUM_REGISTRY_SETTINGS), Arg::At(MODE)];
        c.api(a, l, S_ENUM_DISPLAY_SETTINGS, &own)?;
        c.api(a, l, S_CHANGE_DISPLAY_SETTINGS, &[Arg::At(MODE2), Arg::I(0)])?;
        screen_metrics(a, l, &mut c)?;
        c.api(a, l, S_CHANGE_DISPLAY_SETTINGS, &[Arg::I(0), Arg::I(0)])?;
        screen_metrics(a, l, &mut c)?;
        finish(a, l)
    })
}

#[test]
fn the_desktop_has_the_size_the_setting_gives_it() {
    let (program, data) = own_size_program();
    let base = PathBuf::from("target/test_win32_ddraw/own_size");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    // windows_resolution=800x600, as Display Properties set it on Windows.
    cpu.bus.win32.desktop = DesktopSize::Svga;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 10);
    assert_eq!(r[1..3], [800, 600]);
    assert_eq!(r[3], 1);
    let own = (peek(&cpu, data + MODE + 108), peek(&cpu, data + MODE + 112));
    assert_eq!(own, (800, 600));
    assert_eq!(r[4..7], [0, 1024, 768]);
    // ChangeDisplaySettings without a mode gives the setting's size back.
    assert_eq!(r[7..10], [0, 800, 600]);
    let mode = cpu.bus.vbe.mode.expect("a VBE mode");
    assert_eq!((mode.width, mode.height), (800, 600));
}

// GDI on the screen in a mode DirectDraw set.

const GDI_USER32: (&str, &[&str]) = ("USER32.DLL", &["CreateWindowExA", "GetDC", "FillRect"]);
const GDI_GDI32: (&str, &[&str]) = (
    "GDI32.DLL",
    &[
        "CreatePalette",
        "SelectPalette",
        "RealizePalette",
        "CreateSolidBrush",
    ],
);
const G_CREATE_WINDOW: usize = 0;
const G_GET_DC: usize = 1;
const G_FILL_RECT: usize = 2;
const G_DIRECT_DRAW_CREATE: usize = 3;
const G_CREATE_PALETTE: usize = 4;
const G_SELECT_PALETTE: usize = 5;
const G_REALIZE_PALETTE: usize = 6;
const G_CREATE_SOLID_BRUSH: usize = 7;

// The GDI program's data, after the others'.
const G_HDC: u32 = 0xA00;
const G_HPAL: u32 = 0xA04;
const G_BRUSH: u32 = 0xA08;
const G_RECT: u32 = 0xA10;
const G_LOGPAL: u32 = 0xA20;

/// The color the GDI program's palette has.
const G_COLOR: [u8; 3] = [0x40, 0x80, 0xC0];

/// Full screen at 640x480x8, then GDI on the window's DC, as Smacker
/// draws Myth's movies: a palette of one color realized, and a
/// rectangle filled with it from 10,10 to 20,20.
fn gdi_in_mode_program() -> (Vec<u8>, u32) {
    let mut d = screen_data();
    put32(&mut d, G_RECT, 10);
    put32(&mut d, G_RECT + 4, 10);
    put32(&mut d, G_RECT + 8, 20);
    put32(&mut d, G_RECT + 12, 20);
    // LOGPALETTE: version 0x300, one entry, PC_NOCOLLAPSE.
    put32(&mut d, G_LOGPAL, 0x0001_0300);
    put(
        &mut d,
        G_LOGPAL + 4,
        &[G_COLOR[0], G_COLOR[1], G_COLOR[2], 4],
    );
    let dlls = [
        GDI_USER32,
        ("DDRAW.DLL", &["DirectDrawCreate"][..]),
        GDI_GDI32,
    ];
    program(&dlls, &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.api(
            a,
            l,
            G_CREATE_WINDOW,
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
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
        c.api(a, l, G_DIRECT_DRAW_CREATE, &create)?;
        let level = Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
        let mode = [Arg::I(640), Arg::I(480), Arg::I(8)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        c.api(a, l, G_GET_DC, &[Arg::Val(HWND)])?;
        a.mov(dword_ptr(l.at(G_HDC)), eax)?;
        c.api(a, l, G_CREATE_PALETTE, &[Arg::At(G_LOGPAL)])?;
        a.mov(dword_ptr(l.at(G_HPAL)), eax)?;
        let select = [Arg::Val(G_HDC), Arg::Val(G_HPAL), Arg::I(0)];
        c.api(a, l, G_SELECT_PALETTE, &select)?;
        c.api(a, l, G_REALIZE_PALETTE, &[Arg::Val(G_HDC)])?;
        // PALETTEINDEX(0).
        c.api(a, l, G_CREATE_SOLID_BRUSH, &[Arg::I(0x0100_0000)])?;
        a.mov(dword_ptr(l.at(G_BRUSH)), eax)?;
        let fill = [Arg::Val(G_HDC), Arg::At(G_RECT), Arg::Val(G_BRUSH)];
        c.api(a, l, G_FILL_RECT, &fill)?;
        finish(a, l)
    })
}

#[test]
fn gdi_draws_on_the_screen_in_the_mode_directdraw_set() {
    let (program, data) = gdi_in_mode_program();
    let mut cpu = machine("gdi_in_mode", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 10);
    assert_eq!(r[1..4], [0; 3]);
    // The palette's color takes the first entry after the static ones,
    // in the DAC too, and the rectangle is that entry.
    assert_eq!(r[7], 1);
    assert_eq!(r[9], 1);
    let shift = if cpu.bus.vga.dac_8bit { 0 } else { 2 };
    let dac = &cpu.bus.vga.palette[10 * 3..11 * 3];
    assert_eq!(dac, G_COLOR.map(|v| v >> shift));
    let vram = &cpu.bus.vbe.vram;
    assert_eq!(vram[10 * 640 + 10..10 * 640 + 20], [10; 10]);
    assert_eq!(vram[19 * 640 + 19], 10);
    assert_eq!(vram[20 * 640 + 20], 0);
}

const DEEP_GDI32: (&str, &[&str]) = (
    "GDI32.DLL",
    &[
        "CreatePalette",
        "SelectPalette",
        "RealizePalette",
        "CreateCompatibleDC",
        "CreateSolidBrush",
    ],
);
const D_CREATE_DC: usize = 7;
const D_CREATE_SOLID_BRUSH: usize = 8;

// The palette selected before the mode: B's LOGPALETTE, the memory DC
// and B.
const D_LOGPAL: u32 = 0xA28;
const D_MEMORY_DC: u32 = 0xA30;
const D_HPAL: u32 = 0xA34;

/// The color of B, the palette realized in the background.
const D_COLOR: [u8; 3] = [0x20, 0x60, 0xA0];

/// On the desktop, of 32 bits: palette A selected into the window's DC
/// without bForceBackground and realized. Then full screen at 640x480x8,
/// palette B selected into a memory DC with bForceBackground and
/// realized, and A realized again in the window's DC, which then fills
/// a rectangle from 10,10 to 20,20 with A's entry.
fn palette_before_mode_program() -> (Vec<u8>, u32) {
    let mut d = screen_data();
    put32(&mut d, G_RECT, 10);
    put32(&mut d, G_RECT + 4, 10);
    put32(&mut d, G_RECT + 8, 20);
    put32(&mut d, G_RECT + 12, 20);
    // LOGPALETTEs: version 0x300, one entry, PC_NOCOLLAPSE.
    let entry = |c: [u8; 3]| [c[0], c[1], c[2], 4];
    put32(&mut d, G_LOGPAL, 0x0001_0300);
    put(&mut d, G_LOGPAL + 4, &entry(G_COLOR));
    put32(&mut d, D_LOGPAL, 0x0001_0300);
    put(&mut d, D_LOGPAL + 4, &entry(D_COLOR));
    let dlls = [
        GDI_USER32,
        ("DDRAW.DLL", &["DirectDrawCreate"][..]),
        DEEP_GDI32,
    ];
    program(&dlls, &d, |a, l| {
        let mut c = Calls { next: 0 };
        let window = [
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
        ];
        c.api(a, l, G_CREATE_WINDOW, &window)?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        c.api(a, l, G_GET_DC, &[Arg::Val(HWND)])?;
        a.mov(dword_ptr(l.at(G_HDC)), eax)?;
        c.api(a, l, G_CREATE_PALETTE, &[Arg::At(G_LOGPAL)])?;
        a.mov(dword_ptr(l.at(G_HPAL)), eax)?;
        let select = [Arg::Val(G_HDC), Arg::Val(G_HPAL), Arg::I(0)];
        c.api(a, l, G_SELECT_PALETTE, &select)?;
        c.api(a, l, G_REALIZE_PALETTE, &[Arg::Val(G_HDC)])?;
        let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
        c.api(a, l, G_DIRECT_DRAW_CREATE, &create)?;
        let level = Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
        let mode = [Arg::I(640), Arg::I(480), Arg::I(8)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        c.api(a, l, D_CREATE_DC, &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(D_MEMORY_DC)), eax)?;
        c.api(a, l, G_CREATE_PALETTE, &[Arg::At(D_LOGPAL)])?;
        a.mov(dword_ptr(l.at(D_HPAL)), eax)?;
        let select = [Arg::Val(D_MEMORY_DC), Arg::Val(D_HPAL), Arg::I(1)];
        c.api(a, l, G_SELECT_PALETTE, &select)?;
        c.api(a, l, G_REALIZE_PALETTE, &[Arg::Val(D_MEMORY_DC)])?;
        c.api(a, l, G_REALIZE_PALETTE, &[Arg::Val(G_HDC)])?;
        // PALETTEINDEX(0).
        c.api(a, l, D_CREATE_SOLID_BRUSH, &[Arg::I(0x0100_0000)])?;
        a.mov(dword_ptr(l.at(G_BRUSH)), eax)?;
        let fill = [Arg::Val(G_HDC), Arg::At(G_RECT), Arg::Val(G_BRUSH)];
        c.api(a, l, G_FILL_RECT, &fill)?;
        finish(a, l)
    })
}

#[test]
fn a_palette_selected_on_a_deep_desktop_realizes_in_the_background_in_an_8_bit_mode() {
    // Windows 98's USER selects a palette in the foreground only on a
    // palette device, so A, selected on the desktop of 32 bits, isn't
    // the foreground palette in the 8-bit mode. Realized there in the
    // background, it leaves B's color in the first entry after the static
    // ones and puts its own in the next, which is free (`gdi32::palette`).
    // In the foreground it would put its color in B's entry.
    let (program, data) = palette_before_mode_program();
    let mut cpu = machine("palette_before_mode", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 15);
    // RealizePalette on the desktop of 32 bits maps nothing.
    assert_eq!(r[4], 0);
    assert_eq!(r[5..8], [0; 3]);
    // B takes the first entry after the static ones, and A the next.
    assert_eq!(r[11..13], [1, 1]);
    assert_ne!(r[13], 0, "CreateSolidBrush");
    assert_eq!(r[14], 1, "FillRect");
    let (dac, b) = dac_entry(&cpu, 10, D_COLOR);
    assert_eq!(dac, b, "B's entry");
    let (dac, a) = dac_entry(&cpu, 11, G_COLOR);
    assert_eq!(dac, a, "the entry after B's");
    // The rectangle has A's color, which entry 11 shows.
    let vram = &cpu.bus.vbe.vram;
    assert_eq!(vram[10 * 640 + 10..10 * 640 + 20], [11; 10]);
    assert_eq!(vram[19 * 640 + 19], 11);
}

/// A palette's entry.
fn entry([r, g, b]: [u8; 3], flags: u8) -> [u8; 4] {
    [r, g, b, flags]
}

/// Full screen at 640x480x8. With `second`, a palette of G_COLOR
/// realized in the window's DC, a DirectDraw palette on the primary
/// surface, and then another palette, whose entries are `second` (red,
/// green, blue and flags), realized in the foreground in the window's
/// DC, or with `background` in a memory DC.
fn palettes_in_mode_program(second: Option<&[[u8; 4]]>, background: bool) -> (Vec<u8>, u32) {
    const LOGPAL: u32 = 0xA40;
    let mut d = screen_data();
    desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    for i in 0..256u32 {
        put(&mut d, ENTRIES + 4 * i, &[i as u8, 0x40, 255 - i as u8, 0]);
    }
    // LOGPALETTEs: version 0x300, and the count.
    let first = [entry(G_COLOR, PC_NOCOLLAPSE)];
    for (at, entries) in [(G_LOGPAL, &first[..]), (LOGPAL, second.unwrap_or(&first))] {
        put32(&mut d, at, (entries.len() as u32) << 16 | 0x300);
        put(&mut d, at + 4, entries.as_flattened());
    }
    let dlls = [
        GDI_USER32,
        ("DDRAW.DLL", &["DirectDrawCreate"][..]),
        DEEP_GDI32,
    ];
    program(&dlls, &d, |a, l| {
        let mut c = Calls { next: 0 };
        let mut window = vec![Arg::I(0), Arg::At(CLASS), Arg::At(CLASS)];
        window.extend([WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0, BASE, 0].map(Arg::I));
        c.api(a, l, G_CREATE_WINDOW, &window)?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
        c.api(a, l, G_DIRECT_DRAW_CREATE, &create)?;
        let level = Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
        let mode = [Arg::I(640), Arg::I(480), Arg::I(8)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        if second.is_none() {
            return finish(a, l);
        }
        c.api(a, l, G_GET_DC, &[Arg::Val(HWND)])?;
        a.mov(dword_ptr(l.at(G_HDC)), eax)?;
        c.api(a, l, D_CREATE_DC, &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(D_MEMORY_DC)), eax)?;
        for (logical, handle) in [(G_LOGPAL, G_HPAL), (LOGPAL, D_HPAL)] {
            c.api(a, l, G_CREATE_PALETTE, &[Arg::At(logical)])?;
            a.mov(dword_ptr(l.at(handle)), eax)?;
        }
        let select = [Arg::Val(G_HDC), Arg::Val(G_HPAL), Arg::I(0)];
        c.api(a, l, G_SELECT_PALETTE, &select)?;
        c.api(a, l, G_REALIZE_PALETTE, &[Arg::Val(G_HDC)])?;
        let primary = [Arg::At(DESC), Arg::At(FRONT), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &primary)?;
        let caps = Arg::I(DDPCAPS_8BIT | DDPCAPS_ALLOW256);
        let palette = [caps, Arg::At(ENTRIES), Arg::At(PALETTE), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_PALETTE, &palette)?;
        c.com(a, l, FRONT, S_SET_PALETTE, &[Arg::Val(PALETTE)])?;
        let dc = if background { D_MEMORY_DC } else { G_HDC };
        let select = [Arg::Val(dc), Arg::Val(D_HPAL), Arg::I(background as u32)];
        c.api(a, l, G_SELECT_PALETTE, &select)?;
        c.api(a, l, G_REALIZE_PALETTE, &[Arg::Val(dc)])?;
        finish(a, l)
    })
}

/// What Windows 98 SE has in the DAC in DirectDraw's 8-bit mode
/// (fixtures/probe-ddraw-exclusive-palette, #2120).
#[test]
fn the_dac_has_gdis_colors_once_the_system_palette_changes() {
    const PURPLE: [u8; 3] = [0x80, 0, 0x80];
    let run = |second: Option<&[[u8; 4]]>, background| {
        let (program, data) = palettes_in_mode_program(second, background);
        let mut cpu = machine("palettes_in_mode", program);
        run_until_done(&mut cpu, data);
        cpu
    };
    // The mode set: the system palette, with its static purple, and not
    // the VGA's colors.
    let cpu = run(None, false);
    let (dac, purple) = dac_entry(&cpu, 5, PURPLE);
    assert_eq!(dac, purple, "after SetDisplayMode");
    // A palette in the background that only shares an entry leaves
    // DirectDraw's colors. It is Montezuma's Return's launcher, which
    // paints behind the game.
    let shared = entry(G_COLOR, 0);
    let cpu = run(Some(&[shared]), true);
    for i in [5, 10, 100] {
        let own = [i as u8, 0x40, 255 - i as u8];
        let (dac, own) = dac_entry(&cpu, i, own);
        assert_eq!(dac, own, "entry {i} after the background's");
    }
    // One that changes a color puts all of the system palette there, and
    // so does a new one in the foreground of the color there was.
    for second in [D_COLOR, G_COLOR] {
        let cpu = run(Some(&[entry(second, PC_NOCOLLAPSE)]), false);
        let (dac, color) = dac_entry(&cpu, 10, second);
        assert_eq!(dac, color, "the game's own color");
        let (dac, purple) = dac_entry(&cpu, 5, PURPLE);
        assert_eq!(dac, purple, "an entry that kept its color");
    }
    // So does one in the background that takes a free entry, even with
    // the color the entry had: black, as no palette has had it yet.
    let cpu = run(Some(&[shared, entry([0; 3], PC_NOCOLLAPSE)]), true);
    for (i, color) in [(5, PURPLE), (10, G_COLOR), (11, [0; 3])] {
        let (dac, color) = dac_entry(&cpu, i, color);
        assert_eq!(dac, color, "entry {i} after a free entry was taken");
    }
}

/// What a program does to its primary surface that has a palette.
#[derive(Clone, Copy, Debug)]
enum Primary {
    /// Sets another 8-bit mode, so the surface is lost, with its palette
    /// still set.
    Lost,
    /// Sets another 8-bit mode and releases the lost surface.
    LostAndReleased,
    /// Sets another 8-bit mode and the first one again, and releases the
    /// lost surface, whose size is the mode's.
    BackAndReleased,
    /// Sets a mode of 16 bits a pixel, and the 8-bit one again.
    Deep,
    /// RestoreDisplayMode, to a desktop of more colours, and the 8-bit
    /// mode again.
    Restored,
    /// SetPalette(NULL).
    Bare,
    Released,
}

/// Full screen at 640x480x8 with a DirectDraw palette on the primary
/// surface, and then what `then` says.
fn primary_palette_program(then: Primary) -> (Vec<u8>, u32) {
    let mut d = data();
    desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    for i in 0..256u32 {
        put(&mut d, ENTRIES + 4 * i, &[i as u8, 0x40, 255 - i as u8, 0]);
    }
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 640, 480))?;
        let level = Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
        let mode = [Arg::I(640), Arg::I(480), Arg::I(8)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        let primary = [Arg::At(DESC), Arg::At(FRONT), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &primary)?;
        let caps = Arg::I(DDPCAPS_8BIT | DDPCAPS_ALLOW256);
        let palette = [caps, Arg::At(ENTRIES), Arg::At(PALETTE), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_PALETTE, &palette)?;
        c.com(a, l, FRONT, S_SET_PALETTE, &[Arg::Val(PALETTE)])?;
        let another = [Arg::I(800), Arg::I(600), Arg::I(8)];
        match then {
            Primary::Lost => c.com(a, l, DD, DD_SET_DISPLAY_MODE, &another)?,
            Primary::LostAndReleased => {
                c.com(a, l, DD, DD_SET_DISPLAY_MODE, &another)?;
                c.com(a, l, FRONT, S_RELEASE, &[])?;
            }
            Primary::BackAndReleased => {
                c.com(a, l, DD, DD_SET_DISPLAY_MODE, &another)?;
                c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
                c.com(a, l, FRONT, S_RELEASE, &[])?;
            }
            Primary::Deep => {
                let deep = [Arg::I(640), Arg::I(480), Arg::I(16)];
                c.com(a, l, DD, DD_SET_DISPLAY_MODE, &deep)?;
                c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
            }
            Primary::Restored => {
                c.com(a, l, DD, DD_RESTORE_DISPLAY_MODE, &[])?;
                c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
            }
            Primary::Bare => c.com(a, l, FRONT, S_SET_PALETTE, &[Arg::I(0)])?,
            Primary::Released => c.com(a, l, FRONT, S_RELEASE, &[])?,
        }
        finish(a, l)
    })
}

/// The DAC has the palette of the primary surface as long as the surface
/// has it, and then the system palette's colors, on Windows 98 SE
/// (fixtures/probe-ddraw-exclusive-palette). Another 8-bit mode leaves
/// the DAC alone, and so does the release of the surface it lost; one
/// set from a mode of more colors has the system palette's.
#[test]
fn the_dac_has_the_primarys_palette_while_it_has_one() {
    let own = |i: usize| [i as u8, 0x40, 255 - i as u8];
    for (then, dac_5, dac_249) in [
        (Primary::Lost, own(5), own(249)),
        (Primary::LostAndReleased, own(5), own(249)),
        (Primary::BackAndReleased, own(5), own(249)),
        (Primary::Deep, [0x80, 0, 0x80], [0xFF, 0, 0]),
        (Primary::Restored, [0x80, 0, 0x80], [0xFF, 0, 0]),
        (Primary::Bare, [0x80, 0, 0x80], [0xFF, 0, 0]),
        (Primary::Released, [0x80, 0, 0x80], [0xFF, 0, 0]),
    ] {
        let (program, data) = primary_palette_program(then);
        let mut cpu = machine("primary_palette", program);
        run_until_done(&mut cpu, data);
        assert_eq!(results(&mut cpu, data, 8)[1..], [0; 7], "{then:?}");
        for (i, color) in [(5, dac_5), (249, dac_249)] {
            let (dac, want) = dac_entry(&cpu, i, color);
            assert_eq!(dac, want, "{then:?}, entry {i}");
        }
    }
}

/// A program without a window sets an 8-bit mode on a desktop of 256
/// colours that isn't on the screen yet: the DAC gets the system palette,
/// and doesn't keep the text screen's colours. What Windows does there
/// hasn't been probed.
#[test]
fn the_dac_doesnt_keep_the_text_screens_colors_in_an_8_bit_mode() {
    let (program, data) = program(&[USER32, DDRAW], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
        c.api(a, l, DIRECT_DRAW_CREATE, &create)?;
        let mode = [Arg::I(640), Arg::I(480), Arg::I(8)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        finish(a, l)
    });
    let mut cpu = machine("mode_from_text_screen", program);
    cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    // Marks the text screen's colors.
    cpu.bus.vga.palette[5 * 3..6 * 3].copy_from_slice(&[1, 2, 3]);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 2), [0; 2]);
    let (dac, purple) = dac_entry(&cpu, 5, [0x80, 0, 0x80]);
    assert_eq!(dac, purple);
}

const DD_QUERY_INTERFACE: u32 = 0;
/// Where the program that leaves exclusive mode keeps the IDirectDraw2
/// it asks for, and IID_IDirectDraw2.
const DD2: u32 = 0x20;
const IID: u32 = 0x330;
const IID_IDIRECTDRAW2: [u8; 16] = [
    0xE0, 0xF3, 0xA6, 0xB3, 0x43, 0x2B, 0xCF, 0x11, 0xA2, 0xDE, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56,
];

/// Full screen at 640x480 in 8 bits, a palette of its own on the primary
/// surface, and back to DDSCL_NORMAL with the object kept, as The Tone
/// Rebellion's windowed mode and MechCommander's assert dialog do: all
/// through IDirectDraw2 with `v2`, else through IDirectDraw. With
/// `again`, back to exclusive mode after it.
fn leave_exclusive_program(v2: bool, again: bool) -> (Vec<u8>, u32) {
    let mut d = data();
    desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    for i in 0..256u32 {
        put(&mut d, ENTRIES + 4 * i, &[i as u8, 0x40, 255 - i as u8, 0]);
    }
    put(&mut d, IID, &IID_IDIRECTDRAW2);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 640, 480))?;
        let dd = if v2 {
            let query = [Arg::At(IID), Arg::At(DD2)];
            c.com(a, l, DD, DD_QUERY_INTERFACE, &query)?;
            DD2
        } else {
            DD
        };
        let level = Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        c.com(a, l, dd, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
        let mut mode = vec![Arg::I(640), Arg::I(480), Arg::I(8)];
        if v2 {
            mode.extend([Arg::I(0), Arg::I(0)]);
        }
        c.com(a, l, dd, DD_SET_DISPLAY_MODE, &mode)?;
        let primary = [Arg::At(DESC), Arg::At(FRONT), Arg::I(0)];
        c.com(a, l, dd, DD_CREATE_SURFACE, &primary)?;
        let caps = Arg::I(DDPCAPS_8BIT | DDPCAPS_ALLOW256);
        let palette = [caps, Arg::At(ENTRIES), Arg::At(PALETTE), Arg::I(0)];
        c.com(a, l, dd, DD_CREATE_PALETTE, &palette)?;
        c.com(a, l, FRONT, S_SET_PALETTE, &[Arg::Val(PALETTE)])?;
        let normal = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, dd, DD_SET_COOPERATIVE_LEVEL, &normal)?;
        if again {
            c.com(a, l, dd, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
        }
        finish(a, l)
    })
}

/// The DAC's entry `i`, as the DAC has it, and `color` as it has it.
fn dac_entry(cpu: &Cpu, i: usize, color: [u8; 3]) -> ([u8; 3], [u8; 3]) {
    let shift = if cpu.bus.vga.dac_8bit { 0 } else { 2 };
    let dac = &cpu.bus.vga.palette[i * 3..i * 3 + 3];
    ([dac[0], dac[1], dac[2]], color.map(|v| v >> shift))
}

#[test]
fn leaving_exclusive_mode_through_idirectdraw2_gives_the_desktop_back() {
    let (program, data) = leave_exclusive_program(true, false);
    let mut cpu = machine("leave_exclusive_v2", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 9)[1..], [0; 8]);
    // The desktop's mode is back, not the program's 8 bits.
    let bpp = cpu.bus.vbe.mode.map(|m| m.bpp);
    assert!(bpp.is_some_and(|b| b > 8), "{bpp:?}");
}

#[test]
fn leaving_exclusive_mode_through_idirectdraw_keeps_the_mode_with_gdis_palette() {
    let (program, data) = leave_exclusive_program(false, false);
    let mut cpu = machine("leave_exclusive_v1", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 8)[1..], [0; 7]);
    // Windows keeps the mode for a program that set its level through
    // IDirectDraw, but GDI's system palette is in the DAC again in place
    // of the program's, so what GDI draws has its colors: the static
    // ones at both ends.
    assert_eq!(cpu.bus.vbe.mode.map(|m| m.bpp), Some(8));
    for (i, color) in [(0, [0, 0, 0]), (1, [0x80, 0, 0]), (3, [0x80, 0x80, 0])] {
        let (dac, expected) = dac_entry(&cpu, i, color);
        assert_eq!(dac, expected, "entry {i}");
    }
    let (dac, expected) = dac_entry(&cpu, 255, [0xFF; 3]);
    assert_eq!(dac, expected, "entry 255");
}

#[test]
fn back_in_exclusive_mode_the_primary_surfaces_palette_is_the_dacs_again() {
    let (program, data) = leave_exclusive_program(false, true);
    let mut cpu = machine("leave_exclusive_again", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 9)[1..], [0; 8]);
    // GDI's static colors went in the DAC when exclusive mode ended, and
    // the program's palette is back in their place.
    for i in [0, 1, 255] {
        let (dac, expected) = dac_entry(&cpu, i, [i as u8, 0x40, 255 - i as u8]);
        assert_eq!(dac, expected, "entry {i}");
    }
}

// A palette on the primary surface in a window on a desktop of 256
// colours.

const W_CREATE_WINDOW: usize = 0;
const W_GET_DC: usize = 1;
const W_DIRECT_DRAW_CREATE: usize = 2;
const W_SET_SYSTEM_PALETTE_USE: usize = 3;
const SYSPAL_NOSTATIC: u32 = 2;
const PC_RESERVED: u8 = 1;
const PC_NOCOLLAPSE: u8 = 4;

/// The entry `changed` sets: its index and its color and flags.
type Changed = (u32, [u8; 4]);

/// In a window with DDSCL_NORMAL on a desktop of 256 colours, a palette
/// of all 256 entries (DDPCAPS_ALLOW256) on the primary surface, its
/// entries `entries`, and the entry `changed` names set after with
/// SetEntries. With `nostatic`, SetSystemPaletteUse(SYSPAL_NOSTATIC)
/// first. Bedlam's windowed mode does both, its entries PC_RESERVED
/// (#2113).
fn windowed_palette_program(
    nostatic: bool,
    entries: &[[u8; 4]; 256],
    changed: Changed,
) -> (Vec<u8>, u32) {
    let mut d = data();
    desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    for (i, e) in entries.iter().enumerate() {
        put(&mut d, ENTRIES + 4 * i as u32, e);
    }
    put(&mut d, KEY, &changed.1);
    let dlls = [
        ("USER32.DLL", &["CreateWindowExA", "GetDC"][..]),
        ("DDRAW.DLL", &["DirectDrawCreate"][..]),
        ("GDI32.DLL", &["SetSystemPaletteUse"][..]),
    ];
    program(&dlls, &d, |a, l| {
        let mut c = Calls { next: 0 };
        let window = [
            Arg::I(0),
            Arg::At(CLASS),
            Arg::At(CLASS),
            Arg::I(WS_POPUP | WS_VISIBLE),
            Arg::I(100),
            Arg::I(50),
            Arg::I(200),
            Arg::I(100),
            Arg::I(0),
            Arg::I(0),
            Arg::I(BASE),
            Arg::I(0),
        ];
        c.api(a, l, W_CREATE_WINDOW, &window)?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        if nostatic {
            c.api(a, l, W_GET_DC, &[Arg::I(0)])?;
            a.push(SYSPAL_NOSTATIC as i32)?;
            a.push(eax)?;
            a.call(l.import(W_SET_SYSTEM_PALETTE_USE))?;
        }
        let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
        c.api(a, l, W_DIRECT_DRAW_CREATE, &create)?;
        let normal = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &normal)?;
        let primary = [Arg::At(DESC), Arg::At(FRONT), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &primary)?;
        let caps = Arg::I(DDPCAPS_8BIT | DDPCAPS_ALLOW256);
        let palette = [caps, Arg::At(ENTRIES), Arg::At(PALETTE), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_PALETTE, &palette)?;
        c.com(a, l, FRONT, S_SET_PALETTE, &[Arg::Val(PALETTE)])?;
        let entry = [Arg::I(0), Arg::I(changed.0), Arg::I(1), Arg::At(KEY)];
        c.com(a, l, PALETTE, PAL_SET_ENTRIES, &entry)?;
        finish(a, l)
    })
}

/// Run `windowed_palette_program` on a desktop of 256 colours, and check
/// that its DirectDraw calls succeeded.
fn run_windowed_palette(
    test: &str,
    nostatic: bool,
    entries: &[[u8; 4]; 256],
    changed: Changed,
) -> Box<Cpu> {
    let (program, data) = windowed_palette_program(nostatic, entries, changed);
    let base = PathBuf::from("target/test_win32_ddraw").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    run_until_done(&mut cpu, data);
    // The window, GetDC with `nostatic`, then DirectDraw's calls.
    let first = if nostatic { 2 } else { 1 };
    let r = results(&mut cpu, data, first + 6);
    assert_eq!(r[first as usize..], [0; 6]);
    cpu
}

/// The palette's entry `i`, as the test programs make it.
fn program_color(i: usize) -> [u8; 3] {
    [i as u8, 0x40, 255 - i as u8]
}

/// A palette of `program_color`s, each with the flags `flags`.
fn program_entries(flags: u8) -> [[u8; 4]; 256] {
    std::array::from_fn(|i| {
        let [r, g, b] = program_color(i);
        [r, g, b, flags]
    })
}

/// Entry 7 changed to a color none of the others has, without flags.
const CHANGED_7: Changed = (7, [0x80, 0xC0, 0x10, 0]);

/// The system palette's static colors as red, green and blue: entries 0
/// to 9, then 246 to 255.
const STATIC_RGB: [[u8; 3]; 20] = [
    [0, 0, 0],
    [0x80, 0, 0],
    [0, 0x80, 0],
    [0x80, 0x80, 0],
    [0, 0, 0x80],
    [0x80, 0, 0x80],
    [0, 0x80, 0x80],
    [0xC0, 0xC0, 0xC0],
    [0xC0, 0xDC, 0xC0],
    [0xA6, 0xCA, 0xF0],
    [0xFF, 0xFB, 0xF0],
    [0xA0, 0xA0, 0xA4],
    [0x80, 0x80, 0x80],
    [0xFF, 0, 0],
    [0, 0xFF, 0],
    [0xFF, 0xFF, 0],
    [0, 0, 0xFF],
    [0xFF, 0, 0xFF],
    [0, 0xFF, 0xFF],
    [0xFF, 0xFF, 0xFF],
];

#[test]
fn a_windowed_primary_surfaces_palette_is_realized_in_the_foreground() {
    let entries = program_entries(0);
    let cpu = run_windowed_palette("windowed_palette", false, &entries, CHANGED_7);
    // Through GDI, as a logical palette realized in the foreground: the
    // 20 static colors stay, and the entries, of colors none of them
    // has, take the entries between them from the bottom up.
    for (i, color) in [(0, [0, 0, 0]), (9, [0xA6, 0xCA, 0xF0]), (255, [0xFF; 3])] {
        let (dac, expected) = dac_entry(&cpu, i, color);
        assert_eq!(dac, expected, "entry {i}");
    }
    for k in [0, 100, 235] {
        let (dac, expected) = dac_entry(&cpu, 10 + k, program_color(k));
        assert_eq!(dac, expected, "entry {}", 10 + k);
    }
    // SetEntries realizes it again with the entries it mapped to: entry
    // 7 keeps its own, with its new color.
    let (dac, expected) = dac_entry(&cpu, 17, [0x80, 0xC0, 0x10]);
    assert_eq!(dac, expected, "entry 17");
}

#[test]
fn a_windowed_palette_of_reserved_entries_starts_above_black_with_syspal_nostatic() {
    // Bedlam's case: with SYSPAL_NOSTATIC only black (0) and white (255)
    // are static, and PC_RESERVED entries never share one, so entry k
    // takes the system palette's k + 1, as Bedlam's window shows on
    // Windows 98 SE.
    let entries = program_entries(PC_RESERVED);
    let cpu = run_windowed_palette("windowed_palette_nostatic", true, &entries, CHANGED_7);
    for (i, color) in [(0, [0, 0, 0]), (255, [0xFF; 3])] {
        let (dac, expected) = dac_entry(&cpu, i, color);
        assert_eq!(dac, expected, "entry {i}");
    }
    for k in [0, 8, 199, 253] {
        let (dac, expected) = dac_entry(&cpu, k + 1, program_color(k));
        assert_eq!(dac, expected, "entry {}", k + 1);
    }
    let (dac, expected) = dac_entry(&cpu, 8, [0x80, 0xC0, 0x10]);
    assert_eq!(dac, expected, "entry 8");
}

#[test]
fn a_windowed_identity_palette_keeps_its_indices_when_its_entries_change() {
    // The static colors without flags at the ends, PC_NOCOLLAPSE colors
    // between, one of them white. Each SetEntries realizes the palette
    // with the entries it mapped to first, so the static white at the
    // end doesn't move to the entry the white between them took.
    let mut entries = program_entries(PC_NOCOLLAPSE);
    for (n, &[r, g, b]) in STATIC_RGB.iter().enumerate() {
        let i = if n < 10 { n } else { 236 + n };
        entries[i] = [r, g, b, 0];
    }
    entries[100] = [0xFF, 0xFF, 0xFF, PC_NOCOLLAPSE];
    let changed = (50, [0x80, 0xC0, 0x10, PC_NOCOLLAPSE]);
    let cpu = run_windowed_palette("windowed_palette_identity", false, &entries, changed);
    entries[50] = changed.1;
    for (i, &[r, g, b, _]) in entries.iter().enumerate() {
        let (dac, expected) = dac_entry(&cpu, i, [r, g, b]);
        assert_eq!(dac, expected, "entry {i}");
    }
}

const S_RESTORE: u32 = 27;
const DDSD_MIPMAPCOUNT: u32 = 0x2_0000;
const DDSCAPS_TEXTURE: u32 = 0x1000;
const DDSCAPS_3DDEVICE: u32 = 0x2000;
const DDSCAPS_OWNDC: u32 = 0x4_0000;
const DDSCAPS_VIDEOMEMORY: u32 = 0x4000;
const DDSCAPS_MIPMAP: u32 = 0x40_0000;
const MIPMAP_TOP: u32 = PALETTE;
const MIPMAP_SECOND: u32 = CLIPPER;
const MIPMAP_THIRD: u32 = SOURCE;
const LEVEL_CAPS: u32 = CAPS;

/// A mipmap of `size` by `size` 5-6-5 texels and `levels` levels described
/// at FX, and the caps that find its levels.
fn mipmap_desc(d: &mut [u8], caps: u32, size: u32, levels: u32) {
    desc(
        d,
        FX,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT | DDSD_MIPMAPCOUNT,
        DDSCAPS_TEXTURE | DDSCAPS_MIPMAP | DDSCAPS_COMPLEX | caps,
        size,
        size,
        0,
    );
    put32(d, FX + 0x18, levels);
    let pf = FX + 0x48;
    put32(d, pf, 32);
    put32(d, pf + 4, 0x40);
    put32(d, pf + 12, 16);
    put32(d, pf + 16, 0xF800);
    put32(d, pf + 20, 0x7E0);
    put32(d, pf + 24, 0x1F);
    put32(d, LEVEL_CAPS, DDSCAPS_TEXTURE | DDSCAPS_MIPMAP);
}

/// The program's start for a mipmap test: full screen in 320x200.
fn mipmap_start(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    start(a, l, c, (0, 0, 320, 200))?;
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
    )
}

/// Make the mipmap FX describes, and get its second and third levels.
fn make_mipmap(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    c.com(
        a,
        l,
        DD,
        DD_CREATE_SURFACE,
        &[Arg::At(FX), Arg::At(MIPMAP_TOP), Arg::I(0)],
    )?;
    for (from, to) in [(MIPMAP_TOP, MIPMAP_SECOND), (MIPMAP_SECOND, MIPMAP_THIRD)] {
        c.com(
            a,
            l,
            from,
            S_GET_ATTACHED_SURFACE,
            &[Arg::At(LEVEL_CAPS), Arg::At(to)],
        )?;
    }
    Ok(())
}

/// A program that leaves a hole in video memory a level of the mipmap it
/// makes next fits in, and locks the mipmap's top three levels. With
/// `restored` it loses the mipmap to a mode change first, and restores
/// its second level before its top level.
fn mipmap_program(restored: bool) -> (Vec<u8>, u32) {
    const S_RELEASE: u32 = 2;
    const TOP: u32 = MIPMAP_TOP;
    const SECOND: u32 = MIPMAP_SECOND;
    const THIRD: u32 = MIPMAP_THIRD;
    let mut d = data();
    let plain = |d: &mut [u8], offset, size| {
        desc(
            d,
            offset,
            DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT,
            DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY,
            size,
            size,
            0,
        );
    };
    // The hole is between two blocks. At 8 bits a pixel it has 1024
    // bytes: the third level's 512 fit, the second's 2048 don't.
    plain(&mut d, DESC, 32);
    plain(&mut d, DESC + 0x70, 32);
    mipmap_desc(&mut d, DDSCAPS_VIDEOMEMORY, 64, 3);
    put32(&mut d, LOCKED, 108);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        mipmap_start(a, l, &mut c)?;
        for (desc, out) in [(DESC, FRONT), (DESC + 0x70, BACK), (DESC, OFFSCREEN)] {
            c.com(
                a,
                l,
                DD,
                DD_CREATE_SURFACE,
                &[Arg::At(desc), Arg::At(out), Arg::I(0)],
            )?;
        }
        c.com(a, l, BACK, S_RELEASE, &[])?;
        make_mipmap(a, l, &mut c)?;
        if restored {
            c.com(
                a,
                l,
                DD,
                DD_SET_DISPLAY_MODE,
                &[Arg::I(640), Arg::I(480), Arg::I(8)],
            )?;
            c.com(a, l, SECOND, S_RESTORE, &[])?;
            c.com(a, l, TOP, S_RESTORE, &[])?;
        }
        for (level, kept) in [(TOP, POLLS), (SECOND, LAST), (THIRD, LINE)] {
            c.com(
                a,
                l,
                level,
                S_LOCK,
                &[Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)],
            )?;
            a.mov(eax, dword_ptr(l.at(LOCKED + 0x24)))?;
            a.mov(dword_ptr(l.at(kept)), eax)?;
            c.com(a, l, level, S_UNLOCK, &[Arg::I(0)])?;
        }
        finish(a, l)
    })
}

/// A mipmap's levels in video memory lie one after the other whatever
/// holes there are: a Banshee's or Voodoo3's texture unit has one base
/// address for all of them, and a level left elsewhere cuts the texture
/// off from its smaller levels.
#[test]
fn a_mipmaps_levels_lie_together_in_video_memory() {
    let (program, data) = mipmap_program(false);
    let mut cpu = machine("mipmap", program);
    run_until_done(&mut cpu, data);
    let results = results(&mut cpu, data, 17);
    assert_eq!(results[1..], [0; 16], "the calls' results");
    let (top, second, third) = (
        peek(&cpu, data + POLLS),
        peek(&cpu, data + LAST),
        peek(&cpu, data + LINE),
    );
    assert_eq!(second as i64 - top as i64, 64 * 64 * 2);
    assert_eq!(third as i64 - second as i64, 32 * 32 * 2);
}

/// Restoring a level before its top level brings the whole mipmap back
/// together: left to itself the level would take a block of its own, and
/// the texture would be cut off from it for good.
#[test]
fn a_mipmap_restored_from_a_level_keeps_its_levels_together() {
    let (program, data) = mipmap_program(true);
    let mut cpu = machine("mipmap_restored", program);
    run_until_done(&mut cpu, data);
    let results = results(&mut cpu, data, 20);
    assert_eq!(results[1..], [0; 19], "the calls' results");
    let (top, second, third) = (
        peek(&cpu, data + POLLS),
        peek(&cpu, data + LAST),
        peek(&cpu, data + LINE),
    );
    assert_eq!(second as i64 - top as i64, 64 * 64 * 2);
    assert_eq!(third as i64 - second as i64, 32 * 32 * 2);
}

/// A mipmap whose block doesn't fit in video memory is in system memory
/// with all its levels, though the second level would fit on its own.
#[test]
fn a_mipmap_too_big_for_video_memory_is_in_system_memory_with_its_levels() {
    let mut d = data();
    // 8 MB and 2 MB of the adapter's 4 MB.
    mipmap_desc(&mut d, 0, 2048, 3);
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        mipmap_start(a, l, &mut c)?;
        make_mipmap(a, l, &mut c)?;
        for (level, kept) in [
            (MIPMAP_TOP, POLLS),
            (MIPMAP_SECOND, LAST),
            (MIPMAP_THIRD, LINE),
        ] {
            c.com(a, l, level, S_GET_CAPS, &[Arg::At(kept)])?;
        }
        finish(a, l)
    });
    let mut cpu = machine("mipmap_system", program);
    run_until_done(&mut cpu, data);
    let results = results(&mut cpu, data, 10);
    assert_eq!(results[1..], [0; 9], "the calls' results");
    for at in [POLLS, LAST, LINE] {
        let caps = peek(&cpu, data + at);
        assert_eq!(
            caps & DDSCAPS_SYSTEMMEMORY,
            DDSCAPS_SYSTEMMEMORY,
            "{caps:#x}"
        );
        assert_eq!(caps & DDSCAPS_VIDEOMEMORY, 0, "{caps:#x}");
    }
}

// The frames `cycles=auto` sees (#524).

/// A loop of 40,000 instructions: more than end a burst of writes to
/// video memory (`autospeed::BURST_GAP`), as a game's work on its next
/// frame does.
fn work(a: &mut CodeAssembler) -> Result<(), IcedError> {
    work_for(a, 20_000)
}

/// A loop of `passes` passes, two instructions each.
fn work_for(a: &mut CodeAssembler, passes: u32) -> Result<(), IcedError> {
    a.mov(ecx, passes)?;
    let mut again = a.create_label();
    a.set_label(&mut again)?;
    a.dec(ecx)?;
    a.jnz(again)
}

/// `run_until_done`, with the display brought up to date after each
/// batch as the frontend does once a frame: at its retraces the frame
/// counts learn the size of the screen (`Activity::set_screen`).
fn run_displayed_until_done(cpu: &mut Cpu, layout_data: u32) {
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(cpu, &mut NoHook, false);
        cpu.bus.sync_display();
        let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
        if paged && peek(cpu, layout_data + DONE) == 1 {
            return;
        }
    }
    panic!("the program didn't finish: {:?}", printed(cpu));
}

/// The frames `cycles=auto` counted: those the built-in Windows showed,
/// and the program's own bursts and copies. Then the pictures it showed
/// again unchanged, which are no frames.
fn activity(cpu: &Cpu) -> [u64; 4] {
    let a = &cpu.bus.activity;
    [a.presents, a.bursts, a.copies, a.repeats]
}

const SHOWN_FRAMES: u32 = 5;

/// Full screen in a 320x200 8-bit mode, as Magic & Mayhem draws: each
/// frame made in system memory (filled with a colour of its own),
/// copied to a surface in video memory out of sight and then blitted to
/// the primary surface, `SHOWN_FRAMES` times. Then a pixel filled on the
/// primary surface ends the last frame's burst of writes.
fn blitting_program() -> (Vec<u8>, u32) {
    let mut d = data();
    desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    let plain = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    let system = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    desc(&mut d, LOCKED, plain, system, 320, 200, 0);
    desc(&mut d, ENTRIES, plain, DDSCAPS_OFFSCREENPLAIN, 320, 200, 0);
    put32(&mut d, FX, 100);
    put32(&mut d, FX + 0x50, 7);
    for (i, v) in [0u32, 0, 1, 1].iter().enumerate() {
        put32(&mut d, RECT + 4 * i as u32, *v);
    }
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 320, 200))?;
        let exclusive = DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN;
        let level = [Arg::Val(HWND), Arg::I(exclusive)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        let mode = [Arg::I(320), Arg::I(200), Arg::I(8)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        for (desc, at) in [(DESC, FRONT), (LOCKED, SOURCE), (ENTRIES, OFFSCREEN)] {
            let args = [Arg::At(desc), Arg::At(at), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        }
        for frame in 0..SHOWN_FRAMES {
            a.mov(dword_ptr(l.at(FX + 0x50)), frame as i32 + 1)?;
            let fill = [
                Arg::I(0),
                Arg::I(0),
                Arg::I(0),
                Arg::I(DDBLT_COLORFILL | DDBLT_WAIT),
                Arg::At(FX),
            ];
            c.com(a, l, SOURCE, S_BLT, &fill)?;
            for to in [OFFSCREEN, FRONT] {
                let args = [
                    Arg::I(0),
                    Arg::Val(SOURCE),
                    Arg::I(0),
                    Arg::I(DDBLT_WAIT),
                    Arg::I(0),
                ];
                c.com(a, l, to, S_BLT, &args)?;
                work(a)?;
            }
        }
        let fill = [
            Arg::At(RECT),
            Arg::I(0),
            Arg::I(0),
            Arg::I(DDBLT_COLORFILL | DDBLT_WAIT),
            Arg::At(FX),
        ];
        c.com(a, l, FRONT, S_BLT, &fill)?;
        finish(a, l)
    })
}

#[test]
fn a_frame_blitted_to_the_primary_surface_counts_and_one_out_of_sight_doesnt() {
    let (program, data) = blitting_program();
    let mut cpu = machine("blitted_frames", program);
    let before = activity(&cpu);
    run_displayed_until_done(&mut cpu, data);
    let calls = 8 + 3 * SHOWN_FRAMES as usize;
    assert_eq!(
        results(&mut cpu, data, calls as u32)[1..],
        vec![0; calls - 1]
    );
    // Each blit to the primary surface is a frame shown; the copies to
    // the surface out of sight, in the same video memory, are none, and
    // the pixel filled is too small to be one. The program itself wrote
    // nothing to video memory.
    let after = activity(&cpu);
    let counted: Vec<u64> = after.iter().zip(before).map(|(a, b)| a - b).collect();
    assert_eq!(counted, [SHOWN_FRAMES as u64, 0, 0, 0]);
}

const GDI_FRAMES: u32 = 3;

const WHITENESS: u32 = 0x00FF_0062;
const BLACKNESS: u32 = 0x0000_0042;

/// GDI's drawing on the screen's DC, after some work: `GDI_FRAMES`
/// rectangles as big as the desktop, in the raster operations given,
/// then as many of 8x8 pixels, and a last one of those to end the
/// bursts.
fn gdi_program(rops: [u32; GDI_FRAMES as usize]) -> (Vec<u8>, u32) {
    let imports: &[(&str, &[&str])] = &[("USER32.DLL", &["GetDC"]), ("GDI32.DLL", &["PatBlt"])];
    const GET_DC: usize = 0;
    const PAT_BLT: usize = 1;
    program(imports, &data(), |a, l| {
        let mut c = Calls { next: 0 };
        c.api(a, l, GET_DC, &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        // Starting up for a few batches, as the desktop shows for frames
        // before a program draws on it.
        work_for(a, 200_000)?;
        let (w, h) = (640, 480);
        for size in [(w, h), (8, 8)] {
            for rop in rops {
                let args = [
                    Arg::Val(HWND),
                    Arg::I(0),
                    Arg::I(0),
                    Arg::I(size.0),
                    Arg::I(size.1),
                    Arg::I(rop),
                ];
                c.api(a, l, PAT_BLT, &args)?;
                work(a)?;
            }
        }
        let args = [
            Arg::Val(HWND),
            Arg::I(0),
            Arg::I(0),
            Arg::I(8),
            Arg::I(8),
            Arg::I(WHITENESS),
        ];
        c.api(a, l, PAT_BLT, &args)?;
        finish(a, l)
    })
}

#[test]
fn gdis_drawing_of_the_whole_screen_counts_as_frames_and_small_drawing_doesnt() {
    let counted = gdi_frames("gdi_frames", [WHITENESS, BLACKNESS, WHITENESS]);
    assert_eq!(counted, [GDI_FRAMES as u64, 0, 0, 0]);
}

#[test]
fn the_screen_drawn_again_unchanged_is_a_repeat_and_no_frame() {
    // The first rectangle turns the desktop white; the next two change
    // nothing on the screen (#2796).
    let counted = gdi_frames("gdi_repeats", [WHITENESS; 3]);
    assert_eq!(counted, [1, 0, 0, GDI_FRAMES as u64 - 1]);
}

/// Runs `gdi_program` with `rops` and answers what `activity` counted.
fn gdi_frames(name: &str, rops: [u32; GDI_FRAMES as usize]) -> Vec<u64> {
    let (program, data) = gdi_program(rops);
    let mut cpu = machine(name, program);
    let before = activity(&cpu);
    run_displayed_until_done(&mut cpu, data);
    let calls = 2 + 2 * GDI_FRAMES as usize;
    let results = results(&mut cpu, data, calls as u32);
    assert!(results[1..].iter().all(|&r| r == 1), "{results:X?}");
    let after = activity(&cpu);
    after.iter().zip(before).map(|(a, b)| a - b).collect()
}

const DD_ENUM_SURFACES: u32 = 9;
const DDENUMSURFACES_ALL: u32 = 0x1;
const DDENUMSURFACES_MATCH: u32 = 0x2;
const DDENUMSURFACES_CANBECREATED: u32 = 0x8;
const DDENUMSURFACES_DOESEXIST: u32 = 0x10;
/// What the EnumSurfaces callback saw: how often it was called, its
/// surface and the description's flags, height, width, pitch, bits per
/// pixel and caps; and the callback's address.
const E_COUNT: u32 = 0x890;
const E_SURFACE: u32 = 0x894;
const E_DESC: u32 = 0x898;
const E_CALLBACK: u32 = 0x8B0;

/// EnumSurfaces asked for a system memory surface that could be made,
/// with no size; then for one with DDENUMSURFACES_ALL, which can't go
/// with DDENUMSURFACES_CANBECREATED; then for the surfaces that exist.
fn can_be_created_program() -> (Vec<u8>, u32) {
    let mut d = data();
    let caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    desc(&mut d, DESC, DDSD_CAPS, caps, 0, 0, 0);
    program(&[USER32, DDRAW], &d, |a, l| {
        // The call over the callback pushes the callback's address.
        let mut code = a.create_label();
        a.call(code)?;
        // The callback (surface, desc, context): it keeps what it got
        // and goes on (DDENUMRET_OK).
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(dword_ptr(l.at(E_SURFACE)), eax)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        for (i, field) in [0x04, 0x08, 0x0C, 0x10, 0x54, 0x68].iter().enumerate() {
            a.mov(ecx, dword_ptr(eax + *field))?;
            a.mov(dword_ptr(l.at(E_DESC + 4 * i as u32)), ecx)?;
        }
        a.inc(dword_ptr(l.at(E_COUNT)))?;
        a.mov(eax, 1)?;
        a.ret_1(12)?;
        a.set_label(&mut code)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(E_CALLBACK)), eax)?;
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        for flags in [
            DDENUMSURFACES_CANBECREATED | DDENUMSURFACES_MATCH,
            DDENUMSURFACES_CANBECREATED | DDENUMSURFACES_ALL,
            DDENUMSURFACES_DOESEXIST | DDENUMSURFACES_ALL,
        ] {
            let args = [
                Arg::I(flags),
                Arg::At(DESC),
                Arg::I(0),
                Arg::Val(E_CALLBACK),
            ];
            c.com(a, l, DD, DD_ENUM_SURFACES, &args)?;
        }
        finish(a, l)
    })
}

#[test]
fn enum_surfaces_describes_a_surface_that_can_be_created() {
    let (program, data) = can_be_created_program();
    let mut cpu = machine("can_be_created", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 6);
    assert_eq!(r[1..], [0, 0, 0, 0x8007_0057, 0], "{r:X?}");
    // One call, for the surface that could be made, with no surface:
    // the one made for it went, so the surfaces that exist are none.
    assert_eq!(peek(&cpu, data + E_COUNT), 1);
    assert_eq!(peek(&cpu, data + E_SURFACE), 0);
    let field = |i: u32| peek(&cpu, data + E_DESC + 4 * i);
    let flags = DDSD_CAPS | DDSD_HEIGHT | DDSD_WIDTH | DDSD_PIXELFORMAT;
    assert_eq!(field(0) & flags, flags);
    // Without a size in the description, it is 512 by 512.
    assert_eq!((field(1), field(2)), (512, 512));
    let bits = field(4);
    assert!(matches!(bits, 8 | 16 | 24 | 32), "{bits}");
    assert!(field(3) >= 512 * bits / 8, "pitch {}", field(3));
    let caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    assert_eq!(field(5) & caps, caps);
}

// Blits from DXT surfaces. The expected pixels are what DirectX 7's
// DirectDraw wrote on Windows 98 SE for the same blocks and blits, read
// back by a probe program run there.

const S_BLT_FAST: u32 = 7;
const DDBLT_DDFX: u32 = 0x800;
const DDBLTFAST_SRCCOLORKEY: u32 = 0x1;
const DDBLTFAST_DESTCOLORKEY: u32 = 0x2;
const DDBLTFAST_WAIT: u32 = 0x10;
const DDBLTFX_MIRRORLEFTRIGHT: u32 = 0x2;
const DDPF_FOURCC: u32 = 0x4;
const DDPF_ALPHAPIXELS: u32 = 0x1;
const DDPF_RGB: u32 = 0x40;
const DDERR_INVALIDPARAMS: u32 = 0x8007_0057;
const E_NOTIMPL: u32 = 0x8000_4001;

/// The probe's DXT1 to DXT5 blocks: a four-colour block (0xFFE0 and
/// 0x0843) and a three-colour one (0x001F and 0xF800), codes 0 to 3 in
/// each row; DXT2 and DXT3 alpha 0 to 15; DXT4 and DXT5 the eight
/// values between 200 and 40, or the six between 40 and 200, codes 0 to
/// 7 twice.
fn probe_block(fourcc: &[u8; 4], i: usize) -> Vec<u8> {
    let colour: [u8; 8] = if i.is_multiple_of(2) {
        [0xE0, 0xFF, 0x43, 0x08, 0xE4, 0xE4, 0xE4, 0xE4]
    } else {
        [0x1F, 0x00, 0x00, 0xF8, 0xE4, 0xE4, 0xE4, 0xE4]
    };
    let codes = [0x88, 0xC6, 0xFA, 0x88, 0xC6, 0xFA];
    let alpha: Vec<u8> = match fourcc {
        b"DXT1" => vec![],
        b"DXT2" | b"DXT3" => vec![0x10, 0x32, 0x54, 0x76, 0x98, 0xBA, 0xDC, 0xFE],
        _ if i.is_multiple_of(2) => [&[200, 40][..], &codes].concat(),
        _ => [&[40, 200][..], &codes].concat(),
    };
    [alpha, colour.to_vec()].concat()
}

/// The 8x8 surface of four blocks the probe made: the four-colour block
/// top left and bottom right.
fn probe_blocks(fourcc: &[u8; 4]) -> Vec<u8> {
    [0, 1, 1, 0]
        .iter()
        .flat_map(|&i| probe_block(fourcc, i))
        .collect()
}

/// A DDSURFACEDESC at `offset` for an 8x8 system memory texture of the
/// DXT format `fourcc`.
fn dxt_desc(data: &mut [u8], offset: u32, fourcc: &[u8; 4], w: u32, h: u32) {
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    desc(
        data,
        offset,
        flags,
        DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY,
        w,
        h,
        0,
    );
    put32(data, offset + 0x48, 32);
    put32(data, offset + 0x4C, DDPF_FOURCC);
    put(data, offset + 0x50, fourcc);
}

/// An RGB pixel format: bits, then the red, green, blue and alpha masks.
type Rgb = (u32, u32, u32, u32, u32);

/// A DDSURFACEDESC at `offset` for a system memory texture of `w` by
/// `h` pixels of the format `f`.
fn rgb_desc(data: &mut [u8], offset: u32, f: Rgb, w: u32, h: u32) {
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    desc(
        data,
        offset,
        flags,
        DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY,
        w,
        h,
        0,
    );
    let pf = offset + 0x48;
    let alpha = if f.4 != 0 { DDPF_ALPHAPIXELS } else { 0 };
    put32(data, pf, 32);
    put32(data, pf + 4, DDPF_RGB | alpha);
    put32(data, pf + 12, f.0);
    put32(data, pf + 16, f.1);
    put32(data, pf + 20, f.2);
    put32(data, pf + 24, f.3);
    put32(data, pf + 28, f.4);
}

const R5G6B5: Rgb = (16, 0xF800, 0x07E0, 0x001F, 0);
const X1R5G5B5: Rgb = (16, 0x7C00, 0x03E0, 0x001F, 0);
const A1R5G5B5: Rgb = (16, 0x7C00, 0x03E0, 0x001F, 0x8000);
const A4R4G4B4: Rgb = (16, 0x0F00, 0x00F0, 0x000F, 0xF000);
const R8G8B8: Rgb = (24, 0xFF_0000, 0xFF00, 0xFF, 0);
const A8R8G8B8: Rgb = (32, 0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000);
const X8R8G8B8: Rgb = (32, 0xFF_0000, 0xFF00, 0xFF, 0);

/// Where the DXT programs keep their blocks, more surface descriptions
/// and rectangles.
const BLOCKS: u32 = 0x900;
const DESC3: u32 = 0x980;
const DESC4: u32 = 0xA00;
const RECTS: u32 = 0xA80;
const DXT_DATA_SIZE: usize = 0xB00;

/// Copy `n` dwords from the data at `from` to the surface the
/// description at `desc` locked.
fn copy_in(
    a: &mut CodeAssembler,
    l: &Layout,
    from: u32,
    desc: u32,
    n: u32,
) -> Result<(), IcedError> {
    a.mov(edi, dword_ptr(l.at(desc + 0x24)))?;
    a.mov(esi, l.at(from) as u32)?;
    a.mov(ecx, n)?;
    a.cld()?;
    a.rep().movsd()
}

/// A window, a DirectDraw object and the normal cooperative level, then
/// the source of DESC at SOURCE, filled with BLOCKS, and the surfaces of
/// the other descriptions given.
fn dxt_start(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    block_bytes: u32,
    others: &[(u32, u32)],
) -> Result<(), IcedError> {
    start(a, l, c, (0, 0, 64, 64))?;
    let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
    c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
    let args = [Arg::At(DESC), Arg::At(SOURCE), Arg::I(0)];
    c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
    for &(desc, out) in others {
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(desc), Arg::At(out), Arg::I(0)],
        )?;
    }
    let lock = [Arg::I(0), Arg::At(DESC), Arg::I(1), Arg::I(0)];
    c.com(a, l, SOURCE, S_LOCK, &lock)?;
    copy_in(a, l, BLOCKS, DESC, block_bytes / 4)?;
    c.com(a, l, SOURCE, S_UNLOCK, &[Arg::I(0)])
}

/// Lock and unlock the surface at `object` with the description at
/// `desc`, which then says where its pixels are.
fn find_pixels(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    object: u32,
    desc: u32,
) -> Result<(), IcedError> {
    c.com(
        a,
        l,
        object,
        S_LOCK,
        &[Arg::I(0), Arg::At(desc), Arg::I(1), Arg::I(0)],
    )?;
    c.com(a, l, object, S_UNLOCK, &[Arg::I(0)])
}

/// The pixels of `w` by `h` of `bytes` each of the surface a lock
/// described at `desc`, row by row.
fn locked_pixels(cpu: &Cpu, data: u32, desc: u32, (w, h): (u32, u32), bytes: u32) -> Vec<u32> {
    let pitch = peek(cpu, data + desc + 0x10);
    let bits = peek(cpu, data + desc + 0x24);
    let mut out = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let at = bits + y * pitch + x * bytes;
            // A pixel's bytes, read a byte at a time: a dword read could
            // run off the end of the surface's pages.
            let value = (0..bytes).fold(0, |v, i| {
                let b = peek(cpu, (at + i) & !3) >> (8 * ((at + i) & 3)) & 0xFF;
                v | b << (8 * i)
            });
            out.push(value);
        }
    }
    out
}

/// With DirectX 7 on Windows 95, a solid fill accepts a source
/// rotation flag, but a rotated copy is rejected. See
/// data/win95-ddraw-fill-fx.c.
#[test]
fn color_fill_ignores_source_rotation() {
    const DDBLTFX_ROTATE90: u32 = 0x40;
    const DDERR_NOROTATIONHW: u32 = 0x8876_0122;
    const COLOR: u32 = 0x0000_001F;
    let mut d = data();
    desc(
        &mut d,
        DESC,
        DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT,
        DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY,
        4,
        4,
        0,
    );
    rgb32(&mut d, DESC);
    put32(&mut d, LOCKED, 108);
    put32(&mut d, FX, 100);
    put32(&mut d, FX + 4, DDBLTFX_ROTATE90);
    put32(&mut d, FX + 0x50, COLOR);
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        for surface in [OFFSCREEN, SOURCE] {
            let create = [Arg::At(DESC), Arg::At(surface), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        }
        let fill = [
            Arg::I(0),
            Arg::I(0),
            Arg::I(0),
            Arg::I(DDBLT_COLORFILL | DDBLT_DDFX | DDBLT_WAIT),
            Arg::At(FX),
        ];
        c.com(a, l, OFFSCREEN, S_BLT, &fill)?;
        let copy = [
            Arg::I(0),
            Arg::Val(SOURCE),
            Arg::I(0),
            Arg::I(DDBLT_DDFX | DDBLT_WAIT),
            Arg::At(FX),
        ];
        c.com(a, l, OFFSCREEN, S_BLT, &copy)?;
        find_pixels(a, l, &mut c, OFFSCREEN, LOCKED)?;
        finish(a, l)
    });
    let mut cpu = machine("color_fill_ignores_source_rotation", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 9);
    assert_eq!(r[1..6], [0; 5], "DirectDraw creation through color fill");
    assert_eq!(r[6], DDERR_NOROTATIONHW, "rotated source copy");
    assert_eq!(r[7..], [0; 2], "lock and unlock");
    assert_eq!(locked_pixels(&cpu, data, LOCKED, (4, 4), 4), [COLOR; 16]);
}

/// The probe's output: rows of hexadecimal pixels.
fn probe_pixels(text: &str) -> Vec<u32> {
    text.split_whitespace()
        .map(|v| u32::from_str_radix(v, 16).unwrap())
        .collect()
}

/// A program that BltFasts the probe's 8x8 surface of `fourcc` into an
/// 8x8 surface of the format `f`.
fn dxt_decode_program(fourcc: &[u8; 4], f: Rgb) -> (Vec<u8>, u32) {
    let mut d = data();
    d.resize(DXT_DATA_SIZE, 0);
    dxt_desc(&mut d, DESC, fourcc, 8, 8);
    rgb_desc(&mut d, LOCKED, f, 8, 8);
    let blocks = probe_blocks(fourcc);
    put(&mut d, BLOCKS, &blocks);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        dxt_start(a, l, &mut c, blocks.len() as u32, &[(LOCKED, OFFSCREEN)])?;
        let args = [
            Arg::I(0),
            Arg::I(0),
            Arg::Val(SOURCE),
            Arg::I(0),
            Arg::I(DDBLTFAST_WAIT),
        ];
        c.com(a, l, OFFSCREEN, S_BLT_FAST, &args)?;
        find_pixels(a, l, &mut c, OFFSCREEN, LOCKED)?;
        finish(a, l)
    })
}

/// The pixels a BltFast of the probe's surface of `fourcc` into an 8x8
/// surface of the format `f` leaves, and its result.
fn dxt_decoded(test: &str, fourcc: &[u8; 4], f: Rgb) -> (u32, Vec<u32>) {
    let (program, data) = dxt_decode_program(fourcc, f);
    let mut cpu = machine(test, program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 10);
    assert_eq!(r[1..7], [0; 6], "{r:X?}");
    let pixels = locked_pixels(&cpu, data, LOCKED, (8, 8), f.0 / 8);
    (r[7], pixels)
}

fn assert_decodes_as_windows(test: &str, fourcc: &[u8; 4], f: Rgb, windows: &str) {
    let (hr, pixels) = dxt_decoded(test, fourcc, f);
    assert_eq!(hr, 0);
    let expected = probe_pixels(windows);
    let hex = |p: &[u32]| p.iter().map(|v| format!("{v:X}")).collect::<Vec<_>>();
    assert_eq!(hex(&pixels), hex(&expected));
}

#[test]
fn bltfast_decodes_dxt1_into_a1r5g5b5_as_windows() {
    let windows = "
        ffe0 8423 d6a1 ad62 801f fc00 bc0f 0000
        ffe0 8423 d6a1 ad62 801f fc00 bc0f 0000
        ffe0 8423 d6a1 ad62 801f fc00 bc0f 0000
        ffe0 8423 d6a1 ad62 801f fc00 bc0f 0000
        801f fc00 bc0f 0000 ffe0 8423 d6a1 ad62
        801f fc00 bc0f 0000 ffe0 8423 d6a1 ad62
        801f fc00 bc0f 0000 ffe0 8423 d6a1 ad62
        801f fc00 bc0f 0000 ffe0 8423 d6a1 ad62";
    assert_decodes_as_windows("dxt1_a1r5g5b5", b"DXT1", A1R5G5B5, windows);
}

#[test]
fn bltfast_decodes_dxt1_into_r8g8b8_as_windows() {
    let windows = "
        ffff00 080818 adad08 5a5a10 0000ff ff0000 7f007f 000000
        ffff00 080818 adad08 5a5a10 0000ff ff0000 7f007f 000000
        ffff00 080818 adad08 5a5a10 0000ff ff0000 7f007f 000000
        ffff00 080818 adad08 5a5a10 0000ff ff0000 7f007f 000000
        0000ff ff0000 7f007f 000000 ffff00 080818 adad08 5a5a10
        0000ff ff0000 7f007f 000000 ffff00 080818 adad08 5a5a10
        0000ff ff0000 7f007f 000000 ffff00 080818 adad08 5a5a10
        0000ff ff0000 7f007f 000000 ffff00 080818 adad08 5a5a10";
    assert_decodes_as_windows("dxt1_r8g8b8", b"DXT1", R8G8B8, windows);
}

/// DXT2's colours stay at most their alpha, which an X1R5G5B5 surface
/// drops.
#[test]
fn bltfast_decodes_dxt2_into_x1r5g5b5_as_windows() {
    let windows = "
        0000 0422 1081 18c2 0000 0800 1004 0000
        2100 0423 3181 2d62 0008 2800 300c 0000
        4620 0423 56a1 2d62 0011 4c00 3c0f 0000
        6720 0423 56a1 2d62 0019 6c00 3c0f 0000
        0000 0800 1004 0000 0000 0422 1081 18c2
        0008 2800 300c 0000 2100 0423 3181 2d62
        0011 4c00 3c0f 0000 4620 0423 56a1 2d62
        0019 6c00 3c0f 0000 6720 0423 56a1 2d62";
    assert_decodes_as_windows("dxt2_x1r5g5b5", b"DXT2", X1R5G5B5, windows);
}

#[test]
fn bltfast_decodes_dxt3_into_a4r4g4b4_as_windows() {
    let windows = "
        0ff0 1001 2aa0 3551 000f 1f00 2707 3000
        4ff0 5001 6aa0 7551 400f 5f00 6707 7000
        8ff0 9001 aaa0 b551 800f 9f00 a707 b000
        cff0 d001 eaa0 f551 c00f df00 e707 f000
        000f 1f00 2707 3000 0ff0 1001 2aa0 3551
        400f 5f00 6707 7000 4ff0 5001 6aa0 7551
        800f 9f00 a707 b000 8ff0 9001 aaa0 b551
        c00f df00 e707 f000 cff0 d001 eaa0 f551";
    assert_decodes_as_windows("dxt3_a4r4g4b4", b"DXT3", A4R4G4B4, windows);
}

/// An X8R8G8B8 surface gets the alpha in its top byte.
#[test]
fn bltfast_decodes_dxt4_into_x8r8g8b8_as_windows() {
    let windows = "
        c8c8c800 28080818 3f3f3f08 56565610 28000028 c8c80000 a87f007f 88000000
        6d6d6d00 83080818 9a9a9a08 b15a5a10 68000068 48480000 00000000 ff000000
        c8c8c800 28080818 3f3f3f08 56565610 28000028 c8c80000 a87f007f 88000000
        6d6d6d00 83080818 9a9a9a08 b15a5a10 68000068 48480000 00000000 ff000000
        28000028 c8c80000 a87f007f 88000000 c8c8c800 28080818 3f3f3f08 56565610
        68000068 48480000 00000000 ff000000 6d6d6d00 83080818 9a9a9a08 b15a5a10
        28000028 c8c80000 a87f007f 88000000 c8c8c800 28080818 3f3f3f08 56565610
        68000068 48480000 00000000 ff000000 6d6d6d00 83080818 9a9a9a08 b15a5a10";
    assert_decodes_as_windows("dxt4_x8r8g8b8", b"DXT4", X8R8G8B8, windows);
}

#[test]
fn bltfast_decodes_dxt5_into_a8r8g8b8_as_windows() {
    let windows = "
        c8ffff00 28080818 3fadad08 565a5a10 280000ff c8ff0000 a87f007f 88000000
        6dffff00 83080818 9aadad08 b15a5a10 680000ff 48ff0000 007f007f ff000000
        c8ffff00 28080818 3fadad08 565a5a10 280000ff c8ff0000 a87f007f 88000000
        6dffff00 83080818 9aadad08 b15a5a10 680000ff 48ff0000 007f007f ff000000
        280000ff c8ff0000 a87f007f 88000000 c8ffff00 28080818 3fadad08 565a5a10
        680000ff 48ff0000 007f007f ff000000 6dffff00 83080818 9aadad08 b15a5a10
        280000ff c8ff0000 a87f007f 88000000 c8ffff00 28080818 3fadad08 565a5a10
        680000ff 48ff0000 007f007f ff000000 6dffff00 83080818 9aadad08 b15a5a10";
    assert_decodes_as_windows("dxt5_a8r8g8b8", b"DXT5", A8R8G8B8, windows);
}

/// What The Operative: No One Lives Forever does with its DXT textures.
#[test]
fn bltfast_decodes_dxt5_into_a1r5g5b5_as_windows() {
    let windows = "
        ffe0 0423 56a1 2d62 001f fc00 bc0f 8000
        7fe0 8423 d6a1 ad62 001f 7c00 3c0f 8000
        ffe0 0423 56a1 2d62 001f fc00 bc0f 8000
        7fe0 8423 d6a1 ad62 001f 7c00 3c0f 8000
        001f fc00 bc0f 8000 ffe0 0423 56a1 2d62
        001f 7c00 3c0f 8000 7fe0 8423 d6a1 ad62
        001f fc00 bc0f 8000 ffe0 0423 56a1 2d62
        001f 7c00 3c0f 8000 7fe0 8423 d6a1 ad62";
    assert_decodes_as_windows("dxt5_a1r5g5b5", b"DXT5", A1R5G5B5, windows);
}

/// DXT2's and DXT4's premultiplied colours don't go to a format with
/// alpha.
#[test]
fn premultiplied_dxt_doesnt_go_to_a_format_with_alpha() {
    for (test, fourcc) in [("dxt2_alpha", b"DXT2"), ("dxt4_alpha", b"DXT4")] {
        let (hr, pixels) = dxt_decoded(test, fourcc, A8R8G8B8);
        assert_eq!(hr, E_NOTIMPL);
        assert!(pixels.iter().all(|&p| p == 0), "{pixels:X?}");
    }
}

/// Four DXT1 blocks of 8x8 pixels: red, green, blue, and white and
/// black and the two greys between in a pattern.
const FOUR_BLOCKS: [u8; 32] = [
    0x00, 0xF8, 0x1F, 0x00, 0x00, 0x00, 0x00, 0x00, //
    0xE0, 0x07, 0x1F, 0x00, 0x00, 0x00, 0x00, 0x00, //
    0x1F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, //
    0xFF, 0xFF, 0x00, 0x00, 0x1B, 0x6C, 0xB1, 0xC6, //
];

/// FOUR_BLOCKS stretched, cut and mirrored into a 16x16 R5G6B5
/// surface, copied block by block into another DXT1 surface, and the
/// blits that fail.
fn dxt_blits_program() -> (Vec<u8>, u32) {
    let mut d = data();
    d.resize(DXT_DATA_SIZE, 0);
    dxt_desc(&mut d, DESC, b"DXT1", 8, 8);
    rgb_desc(&mut d, LOCKED, R5G6B5, 16, 16);
    dxt_desc(&mut d, DESC3, b"DXT1", 8, 8);
    dxt_desc(&mut d, DESC4, b"DXT3", 8, 8);
    put(&mut d, BLOCKS, &FOUR_BLOCKS);
    let rects: [[i32; 4]; 6] = [
        [0, 0, 4, 4],
        [8, 0, 16, 8],
        [2, 1, 7, 6],
        [4, 0, 8, 4],
        [2, 2, 6, 6],
        [0, 0, 16, 16],
    ];
    for (i, r) in rects.iter().enumerate() {
        for (j, v) in r.iter().enumerate() {
            put32(&mut d, RECTS + 16 * i as u32 + 4 * j as u32, *v as u32);
        }
    }
    put32(&mut d, FX, 100);
    put32(&mut d, FX + 4, DDBLTFX_MIRRORLEFTRIGHT);
    put32(&mut d, KEY, 0xFFE0);
    put32(&mut d, KEY + 4, 0xFFE0);
    let rect = |i: u32| Arg::At(RECTS + 16 * i);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let others = [(LOCKED, OFFSCREEN), (DESC3, FRONT), (DESC4, BACK)];
        dxt_start(a, l, &mut c, 32, &others)?;
        let src = Arg::Val(SOURCE);
        let wait = Arg::I(DDBLT_WAIT);
        let fast = |x: u32, y: u32, r: Arg, flags: u32| {
            [Arg::I(x), Arg::I(y), src, r, Arg::I(DDBLTFAST_WAIT | flags)]
        };
        // 9: shrunk to 4x4; 10: mirrored at (8, 0); 11: a rectangle
        // within blocks to (0, 8).
        c.com(
            a,
            l,
            OFFSCREEN,
            S_BLT,
            &[rect(0), src, Arg::I(0), wait, Arg::I(0)],
        )?;
        let mirror = [
            rect(1),
            src,
            Arg::I(0),
            Arg::I(DDBLT_WAIT | DDBLT_DDFX),
            Arg::At(FX),
        ];
        c.com(a, l, OFFSCREEN, S_BLT, &mirror)?;
        c.com(a, l, OFFSCREEN, S_BLT_FAST, &fast(0, 8, rect(2), 0))?;
        // 12: the second block to the third place of a DXT1 surface; 13:
        // a rectangle within blocks; 14: into DXT3; 15: from R5G6B5.
        c.com(a, l, FRONT, S_BLT_FAST, &fast(0, 4, rect(3), 0))?;
        c.com(a, l, FRONT, S_BLT_FAST, &fast(0, 0, rect(4), 0))?;
        c.com(a, l, BACK, S_BLT_FAST, &fast(0, 0, Arg::I(0), 0))?;
        let rgb = [
            Arg::I(0),
            Arg::I(0),
            Arg::Val(OFFSCREEN),
            rect(0),
            Arg::I(DDBLTFAST_WAIT),
        ];
        c.com(a, l, FRONT, S_BLT_FAST, &rgb)?;
        // 16: a fill of a DXT surface.
        let fill = [
            Arg::I(0),
            Arg::I(0),
            Arg::I(0),
            Arg::I(DDBLT_COLORFILL | DDBLT_WAIT),
            Arg::At(FX),
        ];
        c.com(a, l, FRONT, S_BLT, &fill)?;
        // 17: a source key the source hasn't got; 18, 19, 20: one it
        // has; 21: a destination key.
        let all = rect(5);
        c.com(
            a,
            l,
            OFFSCREEN,
            S_BLT_FAST,
            &fast(0, 0, Arg::I(0), DDBLTFAST_SRCCOLORKEY),
        )?;
        c.com(
            a,
            l,
            SOURCE,
            S_SET_COLOR_KEY,
            &[Arg::I(DDCKEY_SRCBLT), Arg::At(KEY)],
        )?;
        c.com(
            a,
            l,
            OFFSCREEN,
            S_BLT_FAST,
            &fast(0, 0, Arg::I(0), DDBLTFAST_SRCCOLORKEY),
        )?;
        let keyed = [
            all,
            src,
            Arg::I(0),
            Arg::I(DDBLT_KEYSRC | DDBLT_WAIT),
            Arg::I(0),
        ];
        c.com(a, l, OFFSCREEN, S_BLT, &keyed)?;
        c.com(
            a,
            l,
            OFFSCREEN,
            S_BLT_FAST,
            &fast(0, 0, Arg::I(0), DDBLTFAST_DESTCOLORKEY),
        )?;
        // 22 to 25.
        find_pixels(a, l, &mut c, OFFSCREEN, LOCKED)?;
        find_pixels(a, l, &mut c, FRONT, DESC3)?;
        finish(a, l)
    })
}

#[test]
fn blits_from_dxt_stretch_cut_blocks_and_mirror_as_windows() {
    let (program, data) = dxt_blits_program();
    let mut cpu = machine("dxt_blits", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 26);
    assert_eq!(r[1..13], [0; 12], "{r:X?}");
    let pixels = locked_pixels(&cpu, data, LOCKED, (16, 16), 2);
    let at = |x: usize, y: usize, w: usize, h: usize| -> Vec<u32> {
        (y..y + h)
            .flat_map(|y| pixels[y * 16 + x..][..w].to_vec())
            .collect()
    };
    // Windows 98 SE's pixels: the shrink samples the odd pixels.
    let shrunk = "
        f800 f800 07e0 07e0
        f800 f800 07e0 07e0
        001f 001f 52aa 0000
        001f 001f 0000 52aa";
    assert_eq!(at(0, 0, 4, 4), probe_pixels(shrunk));
    let mirrored = "
        07e0 07e0 07e0 07e0 f800 f800 f800 f800
        07e0 07e0 07e0 07e0 f800 f800 f800 f800
        07e0 07e0 07e0 07e0 f800 f800 f800 f800
        07e0 07e0 07e0 07e0 f800 f800 f800 f800
        ffff 0000 ad55 52aa 001f 001f 001f 001f
        0000 ad55 52aa ffff 001f 001f 001f 001f
        ad55 52aa ffff 0000 001f 001f 001f 001f
        52aa ffff 0000 ad55 001f 001f 001f 001f";
    assert_eq!(at(8, 0, 8, 8), probe_pixels(mirrored));
    let cut = "
        f800 f800 07e0 07e0 07e0
        f800 f800 07e0 07e0 07e0
        f800 f800 07e0 07e0 07e0
        001f 001f 52aa ad55 0000
        001f 001f ffff 52aa ad55";
    assert_eq!(at(0, 8, 5, 5), probe_pixels(cut));
}

#[test]
fn a_dxt_surface_copies_whole_blocks_and_compresses_the_rest() {
    let (program, data) = dxt_blits_program();
    let mut cpu = machine("dxt_to_dxt", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 26);
    assert_eq!(r[12], 0, "{r:X?}");
    // A rectangle within blocks, DXT1 to DXT3 and R5G6B5 to DXT1 are
    // compressed, as on Windows.
    assert_eq!(r[13..16], [0; 3], "{r:X?}");
    // A fill of a DXT surface fails on Windows too.
    assert_eq!(r[16], E_NOTIMPL);
    assert_eq!(r[22..26], [0; 4], "{r:X?}");
    let blocks = locked_pixels(&cpu, data, DESC3, (8, 1), 4);
    let green = [0x001F_07E0, 0];
    // The first block took the compressed pixels; the copied block is
    // the third, and the second and fourth weren't written.
    assert_ne!(blocks[..2], [0; 2], "{blocks:X?}");
    assert_eq!(blocks[2..4], [0; 2], "{blocks:X?}");
    assert_eq!(blocks[4..6], green, "{blocks:X?}");
    assert_eq!(blocks[6..], [0; 2], "{blocks:X?}");
}

const DDBLTFX_MIRRORUPDOWN: u32 = 0x4;

/// An 8x4 A8R8G8B8 surface: its left 4x4 a pattern of two 5-6-5
/// colours (0xFFE0 and 0x0843), its right red with alpha 0 to 255 in
/// steps of 17, row by row.
fn compress_source() -> Vec<u32> {
    let mut pixels = Vec::new();
    for y in 0..4u32 {
        for x in 0..8u32 {
            pixels.push(if x < 4 {
                if (x + y) % 2 == 0 {
                    0xFFFF_FF00
                } else {
                    0xFF08_0818
                }
            } else {
                ((y * 4 + x - 4) * 17) << 24 | 0xFF_0000
            });
        }
    }
    pixels
}

/// `compress_source` BltFast into an 8x4 DXT1 surface, Blt into an 8x4
/// DXT3 one mirrored up and down, as Rage Rally loads its textures, and
/// BltFast into an 8x4 DXT2 one.
fn dxt_compress_program() -> (Vec<u8>, u32) {
    let mut d = data();
    d.resize(DXT_DATA_SIZE, 0);
    rgb_desc(&mut d, DESC, A8R8G8B8, 8, 4);
    dxt_desc(&mut d, DESC3, b"DXT1", 8, 4);
    dxt_desc(&mut d, DESC4, b"DXT3", 8, 4);
    dxt_desc(&mut d, LOCKED, b"DXT2", 8, 4);
    let pixels: Vec<u8> = compress_source()
        .iter()
        .flat_map(|p| p.to_le_bytes())
        .collect();
    put(&mut d, BLOCKS, &pixels);
    put32(&mut d, FX, 100);
    put32(&mut d, FX + 4, DDBLTFX_MIRRORUPDOWN);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let others = [(DESC3, FRONT), (DESC4, BACK), (LOCKED, OFFSCREEN)];
        dxt_start(a, l, &mut c, pixels.len() as u32, &others)?;
        // 9: into DXT1; 10: into DXT3, mirrored; 11: into DXT2.
        let fast = [
            Arg::I(0),
            Arg::I(0),
            Arg::Val(SOURCE),
            Arg::I(0),
            Arg::I(DDBLTFAST_WAIT),
        ];
        c.com(a, l, FRONT, S_BLT_FAST, &fast)?;
        let mirrored = [
            Arg::I(0),
            Arg::Val(SOURCE),
            Arg::I(0),
            Arg::I(DDBLT_WAIT | DDBLT_DDFX),
            Arg::At(FX),
        ];
        c.com(a, l, BACK, S_BLT, &mirrored)?;
        c.com(a, l, OFFSCREEN, S_BLT_FAST, &fast)?;
        // 12 to 17.
        find_pixels(a, l, &mut c, FRONT, DESC3)?;
        find_pixels(a, l, &mut c, BACK, DESC4)?;
        find_pixels(a, l, &mut c, OFFSCREEN, LOCKED)?;
        finish(a, l)
    })
}

/// The pixels of a row of DXT blocks `blocks` (dwords) of `format`, 4
/// rows of 8, as a card decodes them.
fn decode_blocks(format: rust_dos::video::dxt::Format, blocks: &[u32]) -> Vec<[u8; 4]> {
    use rust_dos::video::dxt::{Rules, decode_block};
    let bytes: Vec<u8> = blocks.iter().flat_map(|v| v.to_le_bytes()).collect();
    let decoded: Vec<[[u8; 4]; 16]> = bytes
        .chunks(format.block_bytes())
        .map(|b| decode_block(format, Rules::S3tc, b))
        .collect();
    (0..32)
        .map(|i| {
            let (x, y) = (i % 8, i / 8);
            decoded[x / 4][y * 4 + x % 4]
        })
        .collect()
}

/// An A8R8G8B8 pixel as red, green, blue and alpha.
fn rgba(p: u32) -> [u8; 4] {
    let [b, g, r, a] = p.to_le_bytes();
    [r, g, b, a]
}

#[test]
fn blits_into_dxt_compress_the_pixels() {
    use rust_dos::video::dxt::Format;
    let (program, data) = dxt_compress_program();
    let mut cpu = machine("dxt_compress", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 18);
    assert_eq!(r[1..18], [0; 17], "{r:X?}");
    let source = compress_source();
    // DXT1: the two colours exactly, and the red with alpha under 128
    // transparent black.
    let blocks = locked_pixels(&cpu, data, DESC3, (4, 1), 4);
    let dxt1 = decode_blocks(Format::Dxt1, &blocks);
    for (i, (&p, q)) in source.iter().zip(&dxt1).enumerate() {
        let expected = match rgba(p) {
            [_, _, _, a] if a < 128 => [0, 0, 0, 0],
            [r, g, b, _] => [r, g, b, 255],
        };
        assert_eq!(*q, expected, "pixel {i}");
    }
    // DXT3, mirrored: the rows the other way up, the alpha exact.
    let blocks = locked_pixels(&cpu, data, DESC4, (8, 1), 4);
    let dxt3 = decode_blocks(Format::Dxt3, &blocks);
    for (i, q) in dxt3.iter().enumerate() {
        let (x, y) = (i % 8, i / 8);
        assert_eq!(*q, rgba(source[(3 - y) * 8 + x]), "pixel {i}");
    }
    // DXT2: the colours multiplied by their alpha, the red ramp's within
    // half a step of its four codes.
    let blocks = locked_pixels(&cpu, data, LOCKED, (8, 1), 4);
    let dxt2 = decode_blocks(Format::Dxt2, &blocks);
    for (i, (&p, q)) in source.iter().zip(&dxt2).enumerate() {
        let [r, g, b, a] = rgba(p);
        if i % 8 < 4 {
            assert_eq!(*q, [r, g, b, a], "pixel {i}");
        } else {
            assert_eq!((q[1], q[2], q[3]), (0, 0, a), "pixel {i}");
            assert!((q[0] as i32 - a as i32).abs() <= 43, "pixel {i}: {q:?}");
        }
    }
}

#[test]
fn colour_keys_on_a_blit_from_dxt_fail_as_on_windows() {
    let (program, data) = dxt_blits_program();
    let mut cpu = machine("dxt_keys", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 22);
    assert_eq!(
        r[17..22],
        [
            DDERR_INVALIDPARAMS,
            0,
            E_NOTIMPL,
            E_NOTIMPL,
            DDERR_INVALIDPARAMS
        ],
        "{r:X?}"
    );
}

/// A 6x6 DXT1 texture, an 8x8 one asked for without a memory, locked,
/// and one asked for in video memory.
fn dxt_create_program() -> (Vec<u8>, u32) {
    let mut d = data();
    d.resize(DXT_DATA_SIZE, 0);
    dxt_desc(&mut d, DESC, b"DXT1", 6, 6);
    dxt_desc(&mut d, DESC3, b"DXT1", 8, 8);
    put32(&mut d, DESC3 + 0x68, DDSCAPS_TEXTURE);
    dxt_desc(&mut d, DESC4, b"DXT1", 8, 8);
    put32(&mut d, DESC4 + 0x68, DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        for (desc, out) in [(DESC, SOURCE), (DESC3, FRONT), (DESC4, BACK)] {
            let args = [Arg::At(desc), Arg::At(out), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        }
        find_pixels(a, l, &mut c, FRONT, DESC3)?;
        finish(a, l)
    })
}

/// DirectX 7 on Windows 98 SE makes DXT surfaces of whole blocks only,
/// puts one asked for without a memory in system memory, its pitch the
/// size of its blocks, and fails one in video memory on a card without
/// compressed textures with DDERR_NOTEXTUREHW.
#[test]
fn dxt_surfaces_are_whole_blocks_in_system_memory() {
    let (program, data) = dxt_create_program();
    let mut cpu = machine("dxt_create", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 8);
    let no_texture_hw = 0x8876_014A;
    assert_eq!(
        r[3..8],
        [DDERR_INVALIDPARAMS, 0, no_texture_hw, 0, 0],
        "{r:X?}"
    );
    let caps = peek(&cpu, data + DESC3 + 0x68);
    assert_eq!(caps & DDSCAPS_SYSTEMMEMORY, DDSCAPS_SYSTEMMEMORY);
    assert_eq!(peek(&cpu, data + DESC3 + 0x10), 32);
}

const IID_IDIRECT3DTEXTURE2: [u8; 16] = [
    0x02, 0x15, 0x28, 0x93, 0xF8, 0x8C, 0xD0, 0x11, 0x89, 0xAB, 0x00, 0xA0, 0xC9, 0x05, 0x41, 0x29,
];
/// IDirect3DTexture2::Load.
const TEX2_LOAD: u32 = 5;
/// The IDirect3DTexture2 interfaces of SOURCE and FRONT.
const TEX_SOURCE: u32 = 0x24;
const TEX_FRONT: u32 = 0x28;

/// FOUR_BLOCKS in an 8x8 DXT1 texture, loaded (IDirect3DTexture2's
/// Load) into another DXT1 texture.
fn dxt_load_program() -> (Vec<u8>, u32) {
    let mut d = data();
    d.resize(DXT_DATA_SIZE, 0);
    dxt_desc(&mut d, DESC, b"DXT1", 8, 8);
    dxt_desc(&mut d, DESC3, b"DXT1", 8, 8);
    put(&mut d, BLOCKS, &FOUR_BLOCKS);
    put(&mut d, IID, &IID_IDIRECT3DTEXTURE2);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        dxt_start(a, l, &mut c, 32, &[(DESC3, FRONT)])?;
        for (surface, texture) in [(SOURCE, TEX_SOURCE), (FRONT, TEX_FRONT)] {
            let args = [Arg::At(IID), Arg::At(texture)];
            c.com(a, l, surface, S_QUERY_INTERFACE, &args)?;
        }
        c.com(a, l, TEX_FRONT, TEX2_LOAD, &[Arg::Val(TEX_SOURCE)])?;
        find_pixels(a, l, &mut c, FRONT, DESC3)?;
        finish(a, l)
    })
}

/// Load copies a DXT texture's blocks into a texture of its format, as
/// DirectX 7 does: games fill a DXT texture in system memory and load
/// it into a managed or video memory one, which they draw with.
#[test]
fn load_copies_the_blocks_of_a_dxt_texture() {
    let (program, data) = dxt_load_program();
    let mut cpu = machine("dxt_load", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 16);
    assert_eq!(r[1..16], [0; 15], "{r:X?}");
    let blocks: Vec<u8> = locked_pixels(&cpu, data, DESC3, (8, 1), 4)
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    assert_eq!(blocks, FOUR_BLOCKS);
}

/// The levels below the top of the DXT mipmaps of
/// `dxt_mipmap_load_program`: the source's, then the destination's.
const SOURCE_LEVELS: [u32; 2] = [BACK, PALETTE];
const FRONT_LEVELS: [u32; 2] = [CLIPPER, OFFSCREEN];
/// The descriptions those levels are locked with.
const LEVEL_DESCS: [u32; 2] = [0xB00, 0xB80];

/// A DDSURFACEDESC at `offset` for a 4x4 DXT1 mipmap of 4x4, 2x2 and
/// 1x1 levels in system memory.
fn dxt_mipmap_desc(d: &mut [u8], offset: u32) {
    dxt_desc(d, offset, b"DXT1", 4, 4);
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT | DDSD_MIPMAPCOUNT;
    put32(d, offset + 0x04, flags);
    put32(d, offset + 0x18, 3);
    let caps = DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY | DDSCAPS_MIPMAP | DDSCAPS_COMPLEX;
    put32(d, offset + 0x68, caps);
}

/// Two DXT1 mipmaps of three levels, each level of the source a block
/// of FOUR_BLOCKS of its own, loaded (IDirect3DTexture2's Load) into
/// the other, whose levels are then locked.
fn dxt_mipmap_load_program() -> (Vec<u8>, u32) {
    let mut d = data();
    d.resize(0xC00, 0);
    dxt_mipmap_desc(&mut d, DESC);
    dxt_mipmap_desc(&mut d, DESC3);
    put(&mut d, BLOCKS, &FOUR_BLOCKS);
    put(&mut d, IID, &IID_IDIRECT3DTEXTURE2);
    put32(&mut d, LEVEL_CAPS, DDSCAPS_TEXTURE | DDSCAPS_MIPMAP);
    for desc in LEVEL_DESCS {
        put32(&mut d, desc, 108);
    }
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        dxt_start(a, l, &mut c, 8, &[(DESC3, FRONT)])?;
        for (top, levels) in [(SOURCE, SOURCE_LEVELS), (FRONT, FRONT_LEVELS)] {
            let mut from = top;
            for to in levels {
                let args = [Arg::At(LEVEL_CAPS), Arg::At(to)];
                c.com(a, l, from, S_GET_ATTACHED_SURFACE, &args)?;
                from = to;
            }
        }
        for ((level, desc), i) in SOURCE_LEVELS.into_iter().zip(LEVEL_DESCS).zip(1..) {
            let args = [Arg::I(0), Arg::At(desc), Arg::I(1), Arg::I(0)];
            c.com(a, l, level, S_LOCK, &args)?;
            copy_in(a, l, BLOCKS + 8 * i, desc, 2)?;
            c.com(a, l, level, S_UNLOCK, &[Arg::I(0)])?;
        }
        for (surface, texture) in [(SOURCE, TEX_SOURCE), (FRONT, TEX_FRONT)] {
            let args = [Arg::At(IID), Arg::At(texture)];
            c.com(a, l, surface, S_QUERY_INTERFACE, &args)?;
        }
        c.com(a, l, TEX_FRONT, TEX2_LOAD, &[Arg::Val(TEX_SOURCE)])?;
        find_pixels(a, l, &mut c, FRONT, DESC3)?;
        for (level, desc) in FRONT_LEVELS.into_iter().zip(LEVEL_DESCS) {
            find_pixels(a, l, &mut c, level, desc)?;
        }
        finish(a, l)
    })
}

/// Load copies every level of a DXT mipmap, the 2x2 and 1x1 ones too:
/// a level smaller than a block is one block, which the copy takes
/// whole.
#[test]
fn load_copies_every_level_of_a_dxt_mipmap() {
    let (program, data) = dxt_mipmap_load_program();
    let mut cpu = machine("dxt_mipmap_load", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 24);
    assert_eq!(r[1..24], [0; 23], "{r:X?}");
    for (desc, i) in [DESC3].into_iter().chain(LEVEL_DESCS).zip(0..) {
        let block: Vec<u8> = locked_pixels(&cpu, data, desc, (2, 1), 4)
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        assert_eq!(block, FOUR_BLOCKS[8 * i..][..8], "level {i}");
    }
}

/// An A1R5G5B5 texture of `size` by `size` pixels whose pixel at (x, y)
/// is 8000 | y << 5 | x, row by row, as `pattern_load_program`'s source
/// holds it.
fn load_pattern(size: u32) -> Vec<u32> {
    (0..size * size)
        .map(|i| 0x8000 | ((i / size) << 5) | (i % size))
        .collect()
}

/// An A1R5G5B5 texture of `source` by `source` pixels in system memory,
/// a mipmap of `levels` levels if `levels` is above 1, its top level
/// filled with `load_pattern`, loaded (IDirect3DTexture2's Load) into
/// one of `dest` pixels and the format `to`, which is then locked.
/// Load's result is the 10th.
fn pattern_load_program(source: u32, levels: u32, dest: (u32, u32), to: Rgb) -> (Vec<u8>, u32) {
    let mut d = data();
    d.resize(DXT_DATA_SIZE, 0);
    rgb_desc(&mut d, DESC, A1R5G5B5, source, source);
    if levels > 1 {
        let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT | DDSD_MIPMAPCOUNT;
        put32(&mut d, DESC + 0x04, flags);
        put32(&mut d, DESC + 0x18, levels);
        let caps = DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY | DDSCAPS_MIPMAP | DDSCAPS_COMPLEX;
        put32(&mut d, DESC + 0x68, caps);
    }
    rgb_desc(&mut d, DESC3, to, dest.0, dest.1);
    let pixels: Vec<u8> = load_pattern(source)
        .iter()
        .flat_map(|&p| (p as u16).to_le_bytes())
        .collect();
    put(&mut d, BLOCKS, &pixels);
    put(&mut d, IID, &IID_IDIRECT3DTEXTURE2);
    program(&[USER32, DDRAW], &d, move |a, l| {
        let mut c = Calls { next: 0 };
        dxt_start(a, l, &mut c, source * source * 2, &[(DESC3, FRONT)])?;
        for (surface, texture) in [(SOURCE, TEX_SOURCE), (FRONT, TEX_FRONT)] {
            let args = [Arg::At(IID), Arg::At(texture)];
            c.com(a, l, surface, S_QUERY_INTERFACE, &args)?;
        }
        c.com(a, l, TEX_FRONT, TEX2_LOAD, &[Arg::Val(TEX_SOURCE)])?;
        find_pixels(a, l, &mut c, FRONT, DESC3)?;
        finish(a, l)
    })
}

/// The destination's pixels after `pattern_load_program`, and Load's
/// result.
fn run_pattern_load(test: &str, source: u32, levels: u32, dest: (u32, u32)) -> (u32, Vec<u32>) {
    let (program, data) = pattern_load_program(source, levels, dest, A1R5G5B5);
    let mut cpu = machine(test, program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 12);
    assert_eq!(r[1..9], [0; 8], "{r:X?}");
    assert_eq!(r[10..12], [0; 2], "{r:X?}");
    (r[9], locked_pixels(&cpu, data, DESC3, dest, 2))
}

/// What Windows 98 SE's Load puts at each pixel of a `dest` texture
/// from a `source` by `source` one of `load_pattern`: the source's pixel
/// under the middle of the destination's, so a texture of half the size
/// is doubled and one of twice the size gives every second pixel from
/// the second on. `tests/win32/data/win98-texture-load.c` measured it.
fn stretched_pattern(source: u32, dest: (u32, u32)) -> Vec<u32> {
    let under = |x: u32, to: u32| (2 * x + 1) * source / (2 * to);
    let pattern = load_pattern(source);
    (0..dest.1)
        .flat_map(|y| (0..dest.0).map(move |x| (x, y)))
        .map(|(x, y)| pattern[(under(y, dest.1) * source + under(x, dest.0)) as usize])
        .collect()
}

/// Load of a smaller texture into a larger one stretches it, as on
/// Windows 98 SE. Leadfoot's menus load the 32x32 level of their icons
/// into a 64x64 texture, which was left empty when Load refused it.
#[test]
fn load_stretches_a_smaller_texture_over_a_larger_one() {
    let (hr, pixels) = run_pattern_load("load_stretch_up", 4, 1, (8, 8));
    assert_eq!(hr, 0);
    // As the probe read them: (0, 0), (1, 0) and (2, 2) of a doubled
    // texture.
    assert_eq!([pixels[0], pixels[1], pixels[2 * 8 + 2]], [0x8000, 0x8000, 0x8021]);
    assert_eq!(pixels, stretched_pattern(4, (8, 8)));
    let (hr, pixels) = run_pattern_load("load_stretch_wide", 4, 1, (8, 4));
    assert_eq!(hr, 0);
    assert_eq!(pixels, stretched_pattern(4, (8, 4)));
}

/// Load of a larger texture into a smaller one takes the pixel under
/// the middle of each of the destination's, as on Windows 98 SE.
#[test]
fn load_shrinks_a_larger_texture_into_a_smaller_one() {
    let (hr, pixels) = run_pattern_load("load_stretch_down", 8, 1, (4, 4));
    assert_eq!(hr, 0);
    // As the probe read them: (0, 0), (1, 0) and (0, 1) of a halved
    // texture are the source's (1, 1), (3, 1) and (1, 3).
    assert_eq!([pixels[0], pixels[1], pixels[4]], [0x8021, 0x8023, 0x8061]);
    assert_eq!(pixels, stretched_pattern(8, (4, 4)));
}

/// Load of a mipmap into a texture of fewer levels copies the levels
/// the destination has and fails with DDERR_NOTFOUND, as on Windows 98
/// SE. The probe's destination was a mipmap of one level; this one is a
/// texture with no mipmap, which has no level after its first either.
#[test]
fn load_into_fewer_levels_copies_them_and_fails() {
    let (hr, pixels) = run_pattern_load("load_fewer_levels", 8, 2, (8, 8));
    assert_eq!(hr, DDERR_NOTFOUND);
    assert_eq!(pixels, load_pattern(8));
}

/// Load fails and copies nothing where the two formats differ in their
/// alpha bits alone, as on Windows 98 SE
/// (`fixtures/probe-ddraw-attach-mipmap/`).
#[test]
fn load_fails_where_the_alpha_bits_alone_differ() {
    const E_NOTIMPL: u32 = 0x8000_4001;
    let (program, data) = pattern_load_program(4, 1, (4, 4), X1R5G5B5);
    let mut cpu = machine("load_other_alpha", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 12)[9], E_NOTIMPL);
    assert_eq!(locked_pixels(&cpu, data, DESC3, (4, 4), 2), [0; 16]);
}

/// Load of an 8x4 texture of the format `from` in system memory into a
/// 5-6-5 one of `to` in video memory: the source's bytes as 16-bit words,
/// and the destination's pixels.
fn load_into_video(test: &str, from: Rgb, to: (u32, u32)) -> (Vec<u32>, Vec<u32>) {
    const DDPF_PALETTEINDEXED8: u32 = 0x20;
    // 8 pixels take as many bytes as one has bits. At 32 bits the four
    // rows are the 128 bytes that BLOCKS has room for.
    let pitch = from.0;
    let source: Vec<u8> = (0..4 * pitch).map(|i| (3 * i) as u8).collect();
    let mut d = data();
    d.resize(DXT_DATA_SIZE, 0);
    rgb_desc(&mut d, DESC, from, 8, 4);
    if from.0 == 8 {
        put32(&mut d, DESC + 0x4C, DDPF_RGB | DDPF_PALETTEINDEXED8);
    }
    rgb_desc(&mut d, DESC3, R5G6B5, to.0, to.1);
    put32(&mut d, DESC3 + 0x68, DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY);
    put(&mut d, BLOCKS, &source);
    put(&mut d, IID, &IID_IDIRECT3DTEXTURE2);
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        // The card's memory is there in a graphics mode alone.
        mipmap_start(a, l, &mut c)?;
        for (desc, out) in [(DESC, SOURCE), (DESC3, FRONT)] {
            let args = [Arg::At(desc), Arg::At(out), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        }
        let lock = [Arg::I(0), Arg::At(DESC), Arg::I(1), Arg::I(0)];
        c.com(a, l, SOURCE, S_LOCK, &lock)?;
        copy_in(a, l, BLOCKS, DESC, pitch)?;
        c.com(a, l, SOURCE, S_UNLOCK, &[Arg::I(0)])?;
        for (surface, texture) in [(SOURCE, TEX_SOURCE), (FRONT, TEX_FRONT)] {
            let args = [Arg::At(IID), Arg::At(texture)];
            c.com(a, l, surface, S_QUERY_INTERFACE, &args)?;
        }
        c.com(a, l, TEX_FRONT, TEX2_LOAD, &[Arg::Val(TEX_SOURCE)])?;
        find_pixels(a, l, &mut c, FRONT, DESC3)?;
        finish(a, l)
    });
    let mut cpu = machine(test, program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 13)[1..], [0; 12], "{test}");
    assert_eq!(
        peek(&cpu, data + DESC + 0x10),
        pitch,
        "{test}: the source's pitch"
    );
    let (words, _) = source.as_chunks::<2>();
    let words = words.iter().map(|&w| u32::from(u16::from_le_bytes(w)));
    (words.collect(), locked_pixels(&cpu, data, DESC3, to, 2))
}

/// Load into video memory copies a level of another format too, byte for
/// byte, each row from the start of the source's: on into the source's
/// next row where its own is shorter, as 3dfx's driver does on Windows
/// 98 SE (`fixtures/probe-ddraw-attach-mipmap/`, DDMIP5). Past the
/// source's last byte, which the 8-bit one has in the middle of the last
/// row, the destination is 0.
#[test]
fn load_into_video_memory_copies_the_bytes_of_another_format() {
    const P8: Rgb = (8, 0, 0, 0, 0);
    for (test, from) in [
        ("load_4444", A4R4G4B4),
        ("load_p8", P8),
        ("load_8888", A8R8G8B8),
    ] {
        let (source, loaded) = load_into_video(test, from, (8, 4));
        // The source's row in 16-bit words.
        let row = from.0 as usize / 2;
        for (i, pixel) in loaded.into_iter().enumerate() {
            let (x, y) = (i % 8, i / 8);
            let expected = source.get(y * row + x).copied().unwrap_or(0);
            assert_eq!(pixel, expected, "{test}: {x}, {y}");
        }
    }
}

/// A level of another format and another size is stretched into video
/// memory without conversion where both have as many bits a pixel: each
/// pixel takes the source's under its middle.
#[test]
fn load_into_video_memory_stretches_another_format_of_as_many_bits() {
    let (source, loaded) = load_into_video("load_stretch_1555", A1R5G5B5, (4, 2));
    let under = |x: usize, y: usize| source[(2 * y + 1) * 8 + 2 * x + 1];
    let expected: Vec<u32> = (0..8).map(|i| under(i % 4, i / 4)).collect();
    assert_eq!(loaded, expected);
}

// AddAttachedSurface of surfaces made one by one. The expected values
// are what Windows 98 SE gave, with DirectX 6.1 and with 8.0a:
// fixtures/probe-ddraw-attach-mipmap/.

const S_GET_SURFACE_DESC: u32 = 22;
const DDERR_CANNOTATTACHSURFACE: u32 = 0x8876_000A;
const DDERR_SURFACEALREADYATTACHED: u32 = 0x8876_019A;
const DDERR_SURFACENOTATTACHED: u32 = 0x8876_01CC;

const SYSTEM_PLAIN: u32 = DDSCAPS_SYSTEMMEMORY | DDSCAPS_OFFSCREENPLAIN;
const SYSTEM_TEXTURE: u32 = DDSCAPS_SYSTEMMEMORY | DDSCAPS_TEXTURE;
const SYSTEM_MIPMAP: u32 = SYSTEM_TEXTURE | DDSCAPS_MIPMAP;
const DDERR_CANNOTDETACHSURFACE: u32 = 0x8876_0014;

/// A surface to make: its caps, width, height and format.
type Made = (u32, u32, u32, Rgb);

/// AddAttachedSurface of a surface as `b` describes to one as `a` does:
/// its result, and the caps and the mipmap count that GetSurfaceDesc
/// gives of `a` and then of `b`.
fn attach(test: &str, a: Made, b: Made) -> (u32, [u32; 2], [u32; 2]) {
    let mut d = data();
    d.resize(DXT_DATA_SIZE, 0);
    for (at, (caps, w, h, format)) in [(DESC, a), (DESC3, b)] {
        rgb_desc(&mut d, at, format, w, h);
        put32(&mut d, at + 0x68, caps);
    }
    put32(&mut d, DESC4, 108);
    put32(&mut d, LOCKED, 108);
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        for (desc, out) in [(DESC, FRONT), (DESC3, BACK)] {
            let args = [Arg::At(desc), Arg::At(out), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        }
        c.com(a, l, FRONT, S_GET_SURFACE_DESC, &[Arg::At(DESC4)])?;
        c.com(a, l, FRONT, S_ADD_ATTACHED_SURFACE, &[Arg::Val(BACK)])?;
        c.com(a, l, FRONT, S_GET_SURFACE_DESC, &[Arg::At(DESC4)])?;
        c.com(a, l, BACK, S_GET_SURFACE_DESC, &[Arg::At(LOCKED)])?;
        finish(a, l)
    });
    let mut cpu = machine(test, program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 9);
    assert_eq!([&r[1..6], &r[7..9]].concat(), [0; 7], "{r:X?}");
    let says = |desc: u32| [0x68, 0x18].map(|field| peek(&cpu, data + desc + field));
    (r[6], says(DESC4), says(LOCKED))
}

/// Levels of a mipmap made one by one attach, each under the larger one,
/// which then counts one level more. Panzer Commander makes its ground's
/// textures so, and drew the ground black past the first level while
/// AddAttachedSurface refused every size but the surface's own.
#[test]
fn a_smaller_mipmap_attaches_to_a_larger_one() {
    let mip = |w, h, format| (SYSTEM_MIPMAP, w, h, format);
    for (a, b) in [
        (mip(128, 128, R5G6B5), mip(64, 64, R5G6B5)),
        (mip(128, 128, R5G6B5), mip(32, 32, R5G6B5)),
        (mip(128, 128, R5G6B5), mip(64, 32, R5G6B5)),
        (mip(128, 128, R5G6B5), mip(128, 128, R5G6B5)),
        (mip(8, 1, R5G6B5), mip(4, 1, R5G6B5)),
        (mip(128, 128, R5G6B5), mip(64, 64, A4R4G4B4)),
    ] {
        let (hr, above, level) = attach("attach_mipmap", a, b);
        assert_eq!(hr, 0, "{a:?} {b:?}");
        assert_eq!(above, [SYSTEM_MIPMAP, 2], "{a:?} {b:?}");
        assert_eq!(level, [SYSTEM_MIPMAP, 1], "{a:?} {b:?}");
    }
    // A larger one doesn't, nor one larger in one direction only.
    for (w, h) in [(128, 128), (32, 128), (128, 32)] {
        let (hr, above, level) = attach("attach_larger", mip(64, 64, R5G6B5), mip(w, h, R5G6B5));
        assert_eq!(hr, DDERR_CANNOTATTACHSURFACE, "{w}x{h}");
        assert_eq!([above[1], level[1]], [1, 1], "{w}x{h}");
    }
}

/// A call on the surfaces of `attach_calls`, each named by its place in
/// the list.
#[derive(Clone, Copy)]
enum On {
    /// AddAttachedSurface of the second surface to the first.
    Attach(u32, u32),
    /// DeleteAttachedSurface of the second surface from the first.
    Detach(u32, u32),
    /// The same two by the second surface's IDirectDrawSurface4, whose
    /// QueryInterface comes first in the results.
    AttachBy4(u32, u32),
    DetachBy4(u32, u32),
    Flip(u32),
    /// GetAttachedSurface with no caps to look for.
    Find(u32),
    /// Release, after which the surface isn't described any more.
    Release(u32),
    /// IDirectDrawSurface4, whose result comes first, and its
    /// SetSurfaceDesc, with the program's memory 4 pixels wide.
    Narrow(u32),
}

/// Make the surfaces `made`, at most four, and call `calls` on them: the
/// result of each call, and the caps and the mipmap count that
/// GetSurfaceDesc gives of each surface after them.
fn attach_calls(test: &str, made: &[Made], calls: &[On]) -> (Vec<u32>, Vec<[u32; 2]>) {
    const MADE: u32 = 0x900;
    const SAYS: u32 = 0xB00;
    const MEMORY: u32 = 0xD00;
    const NO_CAPS: u32 = 0xD80;
    let slot = |i: u32| FRONT + 4 * i;
    let count = made.len() as u32;
    let released = |i: u32| calls.iter().any(|c| matches!(c, On::Release(s) if *s == i));
    let left = || (0..count).filter(|&i| !released(i));
    let mut d = data();
    d.resize(0xD90, 0);
    for (i, &(caps, w, h, format)) in (0..).zip(made) {
        rgb_desc(&mut d, MADE + 0x80 * i, format, w, h);
        put32(&mut d, MADE + 0x80 * i + 0x68, caps);
        if caps & DDSCAPS_PRIMARYSURFACE != 0 {
            put32(&mut d, MADE + 0x80 * i + 0x04, DDSD_CAPS);
        }
        if caps & DDSCAPS_FLIP != 0 {
            let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
            put32(&mut d, MADE + 0x80 * i + 0x04, flags | DDSD_BACKBUFFERCOUNT);
            put32(&mut d, MADE + 0x80 * i + 0x14, 1);
        }
        put32(&mut d, SAYS + 0x80 * i, 108);
    }
    put32(&mut d, MEMORY, 124);
    let flags = DDSD_LPSURFACE | DDSD_WIDTH | DDSD_PITCH;
    put32(&mut d, MEMORY + 0x04, flags);
    put32(&mut d, MEMORY + 0x0C, 4);
    put32(&mut d, MEMORY + 0x10, 8);
    put(&mut d, IID, &IID_IDIRECTDRAWSURFACE4);
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        a.mov(dword_ptr(l.at(MEMORY + 0x24)), l.at(PIXELS) as u32)?;
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        for i in 0..count {
            let args = [Arg::At(MADE + 0x80 * i), Arg::At(slot(i)), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        }
        for &call in calls {
            match call {
                On::Attach(to, other) => {
                    let args = [Arg::Val(slot(other))];
                    c.com(a, l, slot(to), S_ADD_ATTACHED_SURFACE, &args)?;
                }
                On::Detach(from, other) => {
                    let args = [Arg::I(0), Arg::Val(slot(other))];
                    c.com(a, l, slot(from), S_DELETE_ATTACHED_SURFACE, &args)?;
                }
                On::AttachBy4(to, other) => {
                    let query = [Arg::At(IID), Arg::At(QUERIED)];
                    c.com(a, l, slot(other), S_QUERY_INTERFACE, &query)?;
                    let args = [Arg::Val(QUERIED)];
                    c.com(a, l, slot(to), S_ADD_ATTACHED_SURFACE, &args)?;
                }
                On::DetachBy4(from, other) => {
                    let query = [Arg::At(IID), Arg::At(QUERIED)];
                    c.com(a, l, slot(other), S_QUERY_INTERFACE, &query)?;
                    let args = [Arg::I(0), Arg::Val(QUERIED)];
                    c.com(a, l, slot(from), S_DELETE_ATTACHED_SURFACE, &args)?;
                }
                On::Flip(front) => {
                    c.com(a, l, slot(front), S_FLIP, &[Arg::I(0), Arg::I(1)])?;
                }
                On::Find(surface) => {
                    let find = [Arg::At(NO_CAPS), Arg::At(QUERIED)];
                    c.com(a, l, slot(surface), S_GET_ATTACHED_SURFACE, &find)?;
                }
                On::Release(surface) => c.com(a, l, slot(surface), S_RELEASE, &[])?,
                On::Narrow(surface) => {
                    let query = [Arg::At(IID), Arg::At(QUERIED)];
                    c.com(a, l, slot(surface), S_QUERY_INTERFACE, &query)?;
                    let set = [Arg::At(MEMORY), Arg::I(0)];
                    c.com(a, l, QUERIED, S4_SET_SURFACE_DESC, &set)?;
                }
            }
        }
        for i in left() {
            let args = [Arg::At(SAYS + 0x80 * i)];
            c.com(a, l, slot(i), S_GET_SURFACE_DESC, &args)?;
        }
        finish(a, l)
    });
    let mut cpu = machine(test, program);
    run_until_done(&mut cpu, data);
    let made_by = 3 + count;
    let queried = |c: &&On| matches!(c, On::AttachBy4(..) | On::DetachBy4(..) | On::Narrow(_));
    let called = (calls.len() + calls.iter().filter(queried).count()) as u32;
    let r = results(&mut cpu, data, made_by + called + left().count() as u32);
    let (before, r) = r.split_at(made_by as usize);
    let (called, after) = r.split_at(called as usize);
    let others = [&before[1..], after].concat();
    assert!(others.iter().all(|&hr| hr == 0), "{before:X?} {after:X?}");
    let says = |i: u32| [0x68, 0x18].map(|field| peek(&cpu, data + SAYS + 0x80 * i + field));
    (called.to_vec(), (0..count).map(says).collect())
}

/// Each mipmap counts the levels from itself down, however far below it
/// one is attached or detached. One takes a single level under it.
#[test]
fn attached_levels_are_counted_up_to_the_top() {
    let made = [64, 32, 16, 8].map(|size| (SYSTEM_MIPMAP, size, size, R5G6B5));
    let levels = [On::Attach(0, 1), On::Attach(1, 2), On::Attach(2, 3)];
    let (r, says) = attach_calls("attach_levels", &made, &levels);
    assert_eq!(r, [0; 3]);
    assert_eq!(says, [4, 3, 2, 1].map(|count| [SYSTEM_MIPMAP, count]));
    // The second surface isn't under the first one in the first of these
    // detaches, and isn't any more in the last.
    let more = [On::Attach(0, 3), On::Attach(3, 0)];
    let apart = [On::Detach(1, 0), On::Detach(1, 2), On::Detach(1, 2)];
    let calls = [&levels[..], &more, &apart].concat();
    let (r, says) = attach_calls("detach_levels", &made, &calls);
    let refused = DDERR_CANNOTATTACHSURFACE;
    let not_attached = DDERR_SURFACENOTATTACHED;
    assert_eq!(
        r,
        [0, 0, 0, refused, refused, not_attached, 0, not_attached]
    );
    assert_eq!(says, [2, 1, 2, 1].map(|count| [SYSTEM_MIPMAP, count]));
}

/// Windows knows an attached level by the interface that it was attached
/// with: by another one of the same level it is refused as any second
/// level, and can't be detached.
#[test]
fn an_attached_level_is_known_by_its_interface() {
    let made = [
        (SYSTEM_MIPMAP, 64, 64, R5G6B5),
        (SYSTEM_MIPMAP, 32, 32, R5G6B5),
    ];
    let attached = DDERR_SURFACEALREADYATTACHED;
    let refused = DDERR_CANNOTATTACHSURFACE;
    let not_there = DDERR_SURFACENOTATTACHED;
    let calls = [
        On::Attach(0, 1),
        On::AttachBy4(0, 1),
        On::DetachBy4(0, 1),
        On::Detach(0, 1),
        On::AttachBy4(0, 1),
        On::AttachBy4(0, 1),
        On::Attach(0, 1),
        On::Detach(0, 1),
    ];
    let (r, _) = attach_calls("attached_interface", &made, &calls);
    let first = [0, 0, refused, 0, not_there, 0];
    let fourth = [0, 0, 0, attached, refused, not_there];
    assert_eq!(r, [&first[..], &fourth].concat());
}

/// A texture and a plain surface attach whatever their sizes, and two of
/// one kind only at one size, which makes them a flipping chain. Both
/// are in system memory or neither.
#[test]
fn surfaces_attach_by_their_kind_size_and_memory() {
    const FRONT_OF_CHAIN: u32 = DDSCAPS_FLIP | DDSCAPS_FRONTBUFFER;
    const BACK_OF_CHAIN: u32 = DDSCAPS_FLIP | DDSCAPS_BACKBUFFER;
    let made = |caps, size| (caps, size, size, R5G6B5);
    for (a, size_a, b, size_b, flips) in [
        (SYSTEM_PLAIN, 64, SYSTEM_PLAIN, 64, true),
        (SYSTEM_TEXTURE, 64, SYSTEM_TEXTURE, 64, true),
        (SYSTEM_MIPMAP, 64, SYSTEM_TEXTURE, 64, true),
        (SYSTEM_TEXTURE, 64, SYSTEM_MIPMAP, 64, true),
        (SYSTEM_MIPMAP, 128, SYSTEM_PLAIN, 64, false),
        (SYSTEM_PLAIN, 64, SYSTEM_MIPMAP, 128, false),
        (SYSTEM_TEXTURE, 64, SYSTEM_PLAIN, 64, false),
    ] {
        let (hr, front, back) = attach("attach_kinds", made(a, size_a), made(b, size_b));
        let chained = |caps, role| if flips { caps | role } else { caps };
        assert_eq!(hr, 0, "{a:X} {b:X}");
        assert_eq!(front[0], chained(a, FRONT_OF_CHAIN), "{a:X} {b:X}");
        assert_eq!(back[0], chained(b, BACK_OF_CHAIN), "{a:X} {b:X}");
    }
    for (a, size_a, b, size_b) in [
        (SYSTEM_PLAIN, 128, SYSTEM_PLAIN, 64),
        (SYSTEM_TEXTURE, 128, SYSTEM_TEXTURE, 64),
        (SYSTEM_MIPMAP, 128, SYSTEM_TEXTURE, 64),
        (SYSTEM_TEXTURE, 128, SYSTEM_MIPMAP, 64),
    ] {
        let (hr, ..) = attach("attach_refused", made(a, size_a), made(b, size_b));
        assert_eq!(hr, DDERR_CANNOTATTACHSURFACE, "{a:X} {b:X}");
    }
}

/// Two plain surfaces of one size flip while one is attached to the
/// other, and are plain surfaces again after it. Neither takes the
/// program's memory meanwhile, and each has the other attached, but only
/// the front one can let go.
#[test]
fn attached_surfaces_flip_until_they_are_detached() {
    const DDERR_NOTFLIPPABLE: u32 = 0x8876_0246;
    let made = [(SYSTEM_PLAIN, 64, 64, R5G6B5); 2];
    let calls = [
        On::Attach(0, 1),
        On::Flip(0),
        On::Narrow(1),
        On::Attach(1, 0),
        On::Detach(1, 0),
        On::Detach(0, 1),
        On::Detach(0, 1),
        On::Flip(0),
    ];
    let (r, says) = attach_calls("attach_flip", &made, &calls);
    assert_eq!(r[..4], [0, 0, 0, DDERR_INVALIDCAPS]);
    let refused = [DDERR_SURFACEALREADYATTACHED, DDERR_CANNOTDETACHSURFACE];
    assert_eq!(r[4..6], refused);
    assert_eq!(r[6..], [0, DDERR_SURFACENOTATTACHED, DDERR_NOTFLIPPABLE]);
    assert_eq!([says[0][0], says[1][0]], [SYSTEM_PLAIN; 2]);
}

/// A complex primary surface flips to itself, and shows what it did.
#[test]
fn a_primary_surface_flips_to_itself() {
    let (program, data) = program(&[USER32, DDRAW], &flip_chain_data(), |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::Val(FRONT), Arg::I(1)])?;
        finish(a, l)
    });
    let mut cpu = machine("flip_to_itself", program);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&mut cpu, data, 5)[1..], [0; 4]);
    assert_eq!(cpu.bus.vbe.start, 0);
}

/// A primary surface behind a plain one can't let that one go: it is the
/// last of the two, which has the front one attached. Wine's dsurface.c
/// checks this call. The probe has it with two plain surfaces and with
/// two textures.
#[test]
fn a_primary_surface_cant_detach_the_one_in_front_of_it() {
    let plain = DDSCAPS_VIDEOMEMORY | DDSCAPS_OFFSCREENPLAIN;
    let made = [
        (plain, 640, 480, R5G6B5),
        (DDSCAPS_PRIMARYSURFACE, 0, 0, R5G6B5),
    ];
    let calls = [On::Attach(0, 1), On::Detach(1, 0), On::Detach(0, 1)];
    let (r, _) = attach_calls("detach_reversed", &made, &calls);
    assert_eq!(r, [0, DDERR_CANNOTDETACHSURFACE, 0]);
    // Two depths, which attach without flipping here.
    let made = [(SYSTEM_PLAIN, 64, 64, R5G6B5), (SYSTEM_PLAIN, 64, 64, X8R8G8B8)];
    let (r, _) = attach_calls("detach_reversed", &made, &calls);
    assert_eq!(r, [0, DDERR_CANNOTDETACHSURFACE, 0]);
}

/// GetAttachedSurface finds nothing when it isn't told what to look for.
#[test]
fn no_attached_surface_matches_no_caps() {
    let made = [(SYSTEM_PLAIN, 64, 64, R5G6B5); 2];
    let (r, _) = attach_calls("find_no_caps", &made, &[On::Attach(0, 1), On::Find(0)]);
    assert_eq!(r, [0, DDERR_NOTFOUND]);
}

/// A primary surface takes no other one in a window.
#[test]
fn nothing_attaches_to_a_primary_surface_in_a_window() {
    const DDERR_NOEXCLUSIVEMODE: u32 = 0x8876_00E1;
    let made = [
        (DDSCAPS_PRIMARYSURFACE, 0, 0, R5G6B5),
        (SYSTEM_PLAIN, 64, 64, R5G6B5),
    ];
    let (r, says) = attach_calls("attach_in_window", &made, &[On::Attach(0, 1)]);
    assert_eq!(r, [DDERR_NOEXCLUSIVEMODE]);
    assert_eq!(says[1][0], SYSTEM_PLAIN);
}

/// The other buffers of a chain of three flip no more once one of them is
/// gone, and attach again.
#[test]
fn a_chain_ends_with_any_of_its_buffers() {
    const DDERR_NOTFLIPPABLE: u32 = 0x8876_0246;
    let made = [(SYSTEM_PLAIN, 64, 64, R5G6B5); 3];
    let line = [On::Attach(0, 1), On::Attach(1, 2)];
    for (gone, left) in [(1, 2), (2, 1)] {
        // One reference is the program's, and one the chain's.
        let ends = [On::Release(gone), On::Release(gone), On::Flip(0)];
        let calls = [&line[..], &ends[..]].concat();
        let (r, says) = attach_calls("end_chain", &made, &calls);
        assert_eq!(r, [0, 0, 1, 0, DDERR_NOTFLIPPABLE], "{gone}");
        assert_eq!([says[0][0], says[left][0]], [SYSTEM_PLAIN; 2], "{gone}");
        let more = [On::Attach(0, left as u32), On::Flip(0)];
        let (r, _) = attach_calls("end_chain", &made, &[&calls[..], &more[..]].concat());
        assert_eq!(r[5..], [0, 0], "{gone}");
    }
}

/// A mipmap flips when each of its levels has a back buffer.
#[test]
fn a_mipmap_flips_with_a_back_buffer_at_every_level() {
    const DDERR_NOTFLIPPABLE: u32 = 0x8876_0246;
    let made = [
        (SYSTEM_MIPMAP, 64, 64, R5G6B5),
        (SYSTEM_MIPMAP, 32, 32, R5G6B5),
        (SYSTEM_TEXTURE, 64, 64, R5G6B5),
        (SYSTEM_TEXTURE, 32, 32, R5G6B5),
    ];
    let calls = [
        On::Attach(0, 1),
        On::Attach(0, 2),
        On::Flip(0),
        On::Attach(1, 3),
        On::Flip(0),
        On::Flip(1),
    ];
    let (r, _) = attach_calls("flip_levels", &made, &calls);
    assert_eq!(r, [0, 0, DDERR_NOTFLIPPABLE, 0, 0, 0]);
}

/// A complex mipmap flips with the back buffer it was made with, which
/// is no level of it. No probe has such a mipmap.
#[test]
fn a_complex_mipmap_flips_with_its_own_back_buffer() {
    let caps = SYSTEM_MIPMAP | DDSCAPS_COMPLEX | DDSCAPS_FLIP;
    let made = [(caps, 64, 64, R5G6B5)];
    let (r, _) = attach_calls("flip_complex_mipmap", &made, &[On::Flip(0)]);
    assert_eq!(r, [0]);
}

/// A surface attaches to its own depth buffer too, where both are in one
/// memory, as on Windows 98 SE (`fixtures/probe-ddraw-attach-mipmap/`).
#[test]
fn a_surface_attaches_to_its_depth_buffer_too() {
    let depth = DDSCAPS_SYSTEMMEMORY | DDSCAPS_ZBUFFER;
    let made = [(SYSTEM_PLAIN, 64, 64, R5G6B5), (depth, 64, 64, R5G6B5)];
    let calls = [On::Attach(0, 1), On::Attach(1, 0), On::Detach(0, 1)];
    let (r, _) = attach_calls("attach_to_depth", &made, &calls);
    assert_eq!(r, [0; 3]);
}

/// A mipmap with a level under it goes in front of a texture, and Flip
/// doesn't take it there, since the level has no back buffer. Behind the
/// texture it flips.
#[test]
fn a_mipmap_doesnt_flip_without_a_back_buffer_at_each_level() {
    const DDERR_NOTFLIPPABLE: u32 = 0x8876_0246;
    let made = [
        (SYSTEM_MIPMAP, 64, 64, R5G6B5),
        (SYSTEM_MIPMAP, 32, 32, R5G6B5),
        (SYSTEM_TEXTURE, 64, 64, R5G6B5),
    ];
    let calls = [
        On::Attach(0, 1),
        On::Attach(0, 2),
        On::Flip(0),
        On::Detach(0, 2),
        On::Attach(2, 0),
        On::Flip(2),
    ];
    let (r, says) = attach_calls("attach_mipmap_front", &made, &calls);
    assert_eq!(r, [0, 0, DDERR_NOTFLIPPABLE, 0, 0, 0]);
    let chain = DDSCAPS_FLIP | DDSCAPS_BACKBUFFER;
    assert_eq!(says[0], [SYSTEM_MIPMAP | chain, 2]);
}

/// A plain surface attached to one of a flipping chain goes into the
/// chain right after it, and only the first behind the front one is a
/// DDSCAPS_BACKBUFFER. Detached, it leaves the others flipping. Windows
/// 98 SE does this (`fixtures/probe-ddraw-attach-mipmap/`).
#[test]
fn plain_surfaces_attach_into_longer_chains() {
    const FRONT_CAPS: u32 = SYSTEM_PLAIN | DDSCAPS_FLIP | DDSCAPS_FRONTBUFFER;
    const BEHIND: u32 = SYSTEM_PLAIN | DDSCAPS_FLIP;
    const FIRST: u32 = BEHIND | DDSCAPS_BACKBUFFER;
    let made = [(SYSTEM_PLAIN, 64, 64, R5G6B5); 4];
    let caps = |calls: &[On]| {
        let (r, says) = attach_calls("attach_longer", &made, calls);
        (r, says.iter().map(|s| s[0]).collect::<Vec<_>>())
    };
    let refused = DDERR_CANNOTATTACHSURFACE;
    let line = [On::Attach(0, 1), On::Attach(1, 2), On::Flip(0)];
    let (r, says) = caps(&line);
    assert_eq!(r, [0; 3]);
    assert_eq!(says, [FRONT_CAPS, FIRST, BEHIND, SYSTEM_PLAIN]);
    // 1, 4, 3 and 2, then 1 and 3.
    let one = [On::Attach(0, 1), On::Attach(0, 2), On::Attach(0, 3)];
    let (r, says) = caps(&one);
    assert_eq!(r, [0; 3]);
    assert_eq!(says, [FRONT_CAPS, BEHIND, BEHIND, FIRST]);
    let apart = [On::Detach(2, 1), On::Detach(0, 3), On::Flip(0)];
    let (r, says) = caps(&[&one[..], &apart[..]].concat());
    assert_eq!(r, [0; 6]);
    assert_eq!(says, [FRONT_CAPS, SYSTEM_PLAIN, FIRST, SYSTEM_PLAIN]);
    // Only the buffer right behind a surface is attached already.
    let again = [On::Attach(1, 0), On::Attach(2, 1), On::Attach(2, 0)];
    let (r, _) = caps(&[&line[..2], &again[..]].concat());
    assert_eq!(r[2..], [refused, refused, DDERR_SURFACEALREADYATTACHED]);
    // One that has a back buffer goes behind no other.
    let (r, _) = caps(&[On::Attach(1, 2), On::Attach(0, 1)]);
    assert_eq!(r, [0, refused]);
}

/// A mode change loses both surfaces of an attached pair in video
/// memory, and Restore brings back one at a time. Flip fails while the
/// back buffer is still lost: it gave the front buffer the memory that
/// the back buffer no longer had.
#[test]
fn a_flip_with_a_lost_back_buffer_fails() {
    let mut d = data();
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    let caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY;
    desc(&mut d, DESC, flags, caps, 64, 64, 0);
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 320, 200))?;
        let level = Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        let args = [Arg::Val(HWND), level];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &args)?;
        let mode = [Arg::I(320), Arg::I(200), Arg::I(8)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        for out in [FRONT, BACK] {
            let args = [Arg::At(DESC), Arg::At(out), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        }
        c.com(a, l, FRONT, S_ADD_ATTACHED_SURFACE, &[Arg::Val(BACK)])?;
        let mode = [Arg::I(640), Arg::I(480), Arg::I(8)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        for restored in [FRONT, BACK] {
            c.com(a, l, restored, S_RESTORE, &[])?;
            c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(1)])?;
        }
        finish(a, l)
    });
    let mut cpu = machine("flip_lost_back", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 12);
    assert_eq!(r[1..8], [0; 7], "{r:X?}");
    assert_eq!(r[8..], [0, SURFACE_LOST, 0, 0], "{r:X?}");
}

/// A mipmap made without DDSCAPS_COMPLEX takes no memory of the
/// program's, with a level under it or under another or alone, and a
/// level isn't attached twice.
#[test]
fn lone_mipmaps_keep_their_memory() {
    let made = [
        (SYSTEM_MIPMAP, 64, 64, R5G6B5),
        (SYSTEM_MIPMAP, 32, 32, R5G6B5),
    ];
    let calls = [
        On::Narrow(0),
        On::Attach(0, 1),
        On::Attach(0, 1),
        On::Narrow(0),
        On::Narrow(1),
        On::Detach(0, 1),
        On::Narrow(1),
    ];
    let (r, _) = attach_calls("attached_memory", &made, &calls);
    let refused = DDERR_INVALIDCAPS;
    assert_eq!(
        r,
        [
            0,
            refused,
            0,
            DDERR_SURFACEALREADYATTACHED,
            0,
            refused,
            0,
            refused,
            0,
            0,
            refused
        ]
    );
}

/// Two mipmaps of one size don't attach each to the other, which would
/// be levels without an end. On Windows 98 SE the second call doesn't
/// return.
#[test]
fn mipmaps_dont_attach_in_a_ring() {
    let made = [(SYSTEM_MIPMAP, 64, 64, R5G6B5); 2];
    let ring = [On::Attach(0, 1), On::Attach(1, 0)];
    let (r, says) = attach_calls("attach_ring", &made, &ring);
    assert_eq!(r, [0, DDERR_CANNOTATTACHSURFACE]);
    assert_eq!(says, [2, 1].map(|count| [SYSTEM_MIPMAP, count]));
}

/// Load copies every level of a mipmap whose levels were made one by one
/// and attached, as Panzer Commander loads its ground's textures into
/// the complex mipmaps it draws with.
#[test]
fn load_copies_the_levels_attached_to_a_mipmap() {
    // The levels are 4x4, 2x2 and 1x1, each of a color of its own. The
    // 4x4 one is SOURCE, made and filled by `dxt_start`.
    const LEVELS: [(u32, u32); 2] = [(DESC3, SOURCE_LEVELS[0]), (DESC4, SOURCE_LEVELS[1])];
    const COLORS: [u16; 3] = [0x1111, 0x2222, 0x3333];
    let mut d = data();
    d.resize(0xC00, 0);
    for (at, size) in [(DESC, 4), (DESC3, 2), (DESC4, 1)] {
        rgb_desc(&mut d, at, R5G6B5, size, size);
        put32(&mut d, at + 0x68, SYSTEM_MIPMAP);
    }
    rgb_desc(&mut d, LOCKED, R5G6B5, 4, 4);
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT | DDSD_MIPMAPCOUNT;
    put32(&mut d, LOCKED + 0x04, flags);
    put32(&mut d, LOCKED + 0x18, 3);
    put32(&mut d, LOCKED + 0x68, SYSTEM_MIPMAP | DDSCAPS_COMPLEX);
    let pixels: Vec<u8> = [COLORS[0]; 16]
        .into_iter()
        .chain([COLORS[1]; 6])
        .chain([COLORS[2]; 2])
        .flat_map(u16::to_le_bytes)
        .collect();
    put(&mut d, BLOCKS, &pixels);
    put(&mut d, IID, &IID_IDIRECT3DTEXTURE2);
    put32(&mut d, LEVEL_CAPS, DDSCAPS_TEXTURE | DDSCAPS_MIPMAP);
    for desc in LEVEL_DESCS {
        put32(&mut d, desc, 108);
    }
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let others = [LEVELS[0], LEVELS[1], (LOCKED, FRONT)];
        dxt_start(a, l, &mut c, 32, &others)?;
        // The rows of a level are 8 bytes apart.
        for ((desc, level), (at, dwords)) in LEVELS.into_iter().zip([(32, 3), (44, 1)]) {
            let args = [Arg::I(0), Arg::At(desc), Arg::I(1), Arg::I(0)];
            c.com(a, l, level, S_LOCK, &args)?;
            copy_in(a, l, BLOCKS + at, desc, dwords)?;
            c.com(a, l, level, S_UNLOCK, &[Arg::I(0)])?;
        }
        for (above, level) in [(SOURCE, LEVELS[0].1), (LEVELS[0].1, LEVELS[1].1)] {
            c.com(a, l, above, S_ADD_ATTACHED_SURFACE, &[Arg::Val(level)])?;
        }
        for (surface, texture) in [(SOURCE, TEX_SOURCE), (FRONT, TEX_FRONT)] {
            let args = [Arg::At(IID), Arg::At(texture)];
            c.com(a, l, surface, S_QUERY_INTERFACE, &args)?;
        }
        c.com(a, l, TEX_FRONT, TEX2_LOAD, &[Arg::Val(TEX_SOURCE)])?;
        find_pixels(a, l, &mut c, FRONT, DESC)?;
        let mut from = FRONT;
        for (to, desc) in FRONT_LEVELS.into_iter().zip(LEVEL_DESCS) {
            let args = [Arg::At(LEVEL_CAPS), Arg::At(to)];
            c.com(a, l, from, S_GET_ATTACHED_SURFACE, &args)?;
            find_pixels(a, l, &mut c, to, desc)?;
            from = to;
        }
        finish(a, l)
    });
    let mut cpu = machine("load_attached_levels", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 26);
    assert_eq!(r[1..26], [0; 25], "{r:X?}");
    for ((desc, size), color) in [(DESC, 4), (LEVEL_DESCS[0], 2), (LEVEL_DESCS[1], 1)]
        .into_iter()
        .zip(COLORS)
    {
        let level = locked_pixels(&cpu, data, desc, (size, size), 2);
        assert_eq!(level, vec![u32::from(color); (size * size) as usize]);
    }
}

/// Load of a palettized mipmap copies the palette of the source's top
/// level into the destination's, and leaves those of the other levels
/// out. Panzer Commander sets one palette on every level of its ground's
/// textures, and one on the destination's top level only: Load failed
/// with DDERR_NOPALETTEATTACHED at the second level, with the first one
/// copied.
#[test]
fn load_takes_the_palette_of_the_top_level() {
    const DDPF_PALETTEINDEXED8: u32 = 0x20;
    const PAL_GET_ENTRIES: u32 = 4;
    const P8: Rgb = (8, 0, 0, 0, 0);
    // The destination's palette and its entries, all 0 until Load.
    const FRONT_PALETTE: u32 = CLIPPER;
    const FRONT_ENTRIES: u32 = 0xC00;
    let level = SOURCE_LEVELS[0];
    let level_of_front = FRONT_LEVELS[1];
    let mut d = data();
    d.resize(0x1000, 0);
    let sizes = [(DESC, 4), (DESC3, 2), (DESC4, 4)];
    for (at, size) in sizes {
        rgb_desc(&mut d, at, P8, size, size);
        put32(&mut d, at + 0x4C, DDPF_RGB | DDPF_PALETTEINDEXED8);
        put32(&mut d, at + 0x68, SYSTEM_MIPMAP);
    }
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT | DDSD_MIPMAPCOUNT;
    put32(&mut d, DESC4 + 0x04, flags);
    put32(&mut d, DESC4 + 0x18, 2);
    put32(&mut d, DESC4 + 0x68, SYSTEM_MIPMAP | DDSCAPS_COMPLEX);
    put(&mut d, BLOCKS, &[0x11; 32]);
    put(&mut d, BLOCKS + 32, &[0x22; 16]);
    put(&mut d, IID, &IID_IDIRECT3DTEXTURE2);
    put32(&mut d, LEVEL_CAPS, DDSCAPS_TEXTURE | DDSCAPS_MIPMAP);
    put32(&mut d, LEVEL_DESCS[0], 108);
    let entry = |i: u32| [i as u8, 0x40, 255 - i as u8, 0];
    for i in 0..256 {
        put(&mut d, ENTRIES + 4 * i, &entry(i));
    }
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        dxt_start(a, l, &mut c, 32, &[(DESC3, level), (DESC4, FRONT)])?;
        // The level's two rows are 8 bytes apart.
        let args = [Arg::I(0), Arg::At(DESC3), Arg::I(1), Arg::I(0)];
        c.com(a, l, level, S_LOCK, &args)?;
        copy_in(a, l, BLOCKS + 32, DESC3, 4)?;
        c.com(a, l, level, S_UNLOCK, &[Arg::I(0)])?;
        c.com(a, l, SOURCE, S_ADD_ATTACHED_SURFACE, &[Arg::Val(level)])?;
        for (entries, palette) in [(ENTRIES, PALETTE), (FRONT_ENTRIES, FRONT_PALETTE)] {
            let caps = Arg::I(DDPCAPS_8BIT | DDPCAPS_ALLOW256);
            let args = [caps, Arg::At(entries), Arg::At(palette), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_PALETTE, &args)?;
        }
        for (surface, palette) in [(SOURCE, PALETTE), (level, PALETTE), (FRONT, FRONT_PALETTE)] {
            c.com(a, l, surface, S_SET_PALETTE, &[Arg::Val(palette)])?;
        }
        for (surface, texture) in [(SOURCE, TEX_SOURCE), (FRONT, TEX_FRONT)] {
            let args = [Arg::At(IID), Arg::At(texture)];
            c.com(a, l, surface, S_QUERY_INTERFACE, &args)?;
        }
        c.com(a, l, TEX_FRONT, TEX2_LOAD, &[Arg::Val(TEX_SOURCE)])?;
        let args = [Arg::I(0), Arg::I(0), Arg::I(256), Arg::At(FRONT_ENTRIES)];
        c.com(a, l, FRONT_PALETTE, PAL_GET_ENTRIES, &args)?;
        let args = [Arg::At(LEVEL_CAPS), Arg::At(level_of_front)];
        c.com(a, l, FRONT, S_GET_ATTACHED_SURFACE, &args)?;
        find_pixels(a, l, &mut c, FRONT, DESC)?;
        find_pixels(a, l, &mut c, level_of_front, LEVEL_DESCS[0])?;
        finish(a, l)
    });
    let mut cpu = machine("load_top_palette", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 25);
    assert_eq!(r[1..25], [0; 24], "{r:X?}");
    for i in 0..256 {
        let copied = peek(&cpu, data + FRONT_ENTRIES + 4 * i);
        assert_eq!(copied, u32::from_le_bytes(entry(i)), "{i}");
    }
    assert_eq!(locked_pixels(&cpu, data, DESC, (4, 4), 1), [0x11; 16]);
    let second = locked_pixels(&cpu, data, LEVEL_DESCS[0], (2, 2), 1);
    assert_eq!(second, [0x22; 4]);
}

// The frame rate cap (`fps_cap`).

/// Where the capped programs count their frames, and their second
/// thread its passes.
const FRAMES: u32 = 0x8A0;
const WORKER: u32 = 0x8A4;
const DDFLIP_WAIT: u32 = 0x1;
const DDFLIP_NOVSYNC: u32 = 0x8;
const DDFLIP_DONOTWAIT: u32 = 0x20;

/// How a capped program presents its frames.
#[derive(Clone, Copy)]
enum Present {
    /// Flip, with these flags, in a 320x200 full-screen mode.
    Flip(u32),
    /// Flip, with these flags, then Sleep for this many milliseconds:
    /// a frame every so often in emulated time.
    FlipEvery(u32, u32),
    /// In a window: a fill of an offscreen surface, then two blits of it
    /// to the primary surface, each a part of the frame.
    Blit,
}

/// A thread that does nothing but count its passes in WORKER, started
/// with CreateThread (the import `create_thread`).
fn start_worker(a: &mut CodeAssembler, l: &Layout, create_thread: usize) -> Result<(), IcedError> {
    start_worker_after(a, l, create_thread, |_| Ok(()))
}

/// `start_worker`, for a thread that runs the code `first` makes before it
/// counts.
fn start_worker_after(
    a: &mut CodeAssembler,
    l: &Layout,
    create_thread: usize,
    first: impl FnOnce(&mut CodeAssembler) -> Result<(), IcedError>,
) -> Result<(), IcedError> {
    // CreateThread's last three arguments, then its start address, which
    // the call pushes: the code after it.
    let mut start = a.create_label();
    a.push(0)?;
    a.push(0)?;
    a.push(0)?;
    a.call(start)?;
    first(a)?;
    let mut spin = a.create_label();
    a.set_label(&mut spin)?;
    a.inc(dword_ptr(l.at(WORKER)))?;
    a.jmp(spin)?;
    a.set_label(&mut start)?;
    a.push(0)?;
    a.push(0)?;
    a.call(l.import(create_thread))
}

/// A program that presents frames as fast as it can, `present`'s way,
/// counting them in FRAMES, while a second thread counts in WORKER.
fn capped_program(present: Present) -> (Vec<u8>, u32) {
    const CREATE_THREAD: usize = 3;
    const SLEEP: usize = 4;
    let mut d = flip_chain_data();
    if let Present::Blit = present {
        desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
        desc(&mut d, LOCKED, DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT, DDSCAPS_OFFSCREENPLAIN, 16, 16, 0);
        put32(&mut d, FX, 100);
        for (i, v) in [100u32, 50, 116, 58, 100, 58, 116, 66].iter().enumerate() {
            put32(&mut d, RECT + 4 * i as u32, *v);
        }
    }
    let kernel32: (&str, &[&str]) = ("KERNEL32.dll", &["CreateThread", "Sleep"]);
    program(&[USER32, DDRAW, kernel32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        match present {
            Present::Flip(_) | Present::FlipEvery(..) => start_flip_chain(a, l, &mut c)?,
            Present::Blit => {
                start(a, l, &mut c, (100, 50, 200, 100))?;
                c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), Arg::I(DDSCL_NORMAL)])?;
                c.com(a, l, DD, DD_CREATE_SURFACE, &[Arg::At(DESC), Arg::At(FRONT), Arg::I(0)])?;
                c.com(a, l, DD, DD_CREATE_SURFACE, &[Arg::At(LOCKED), Arg::At(OFFSCREEN), Arg::I(0)])?;
            }
        }
        start_worker(a, l, CREATE_THREAD)?;
        let mut frame = a.create_label();
        a.set_label(&mut frame)?;
        match present {
            Present::Flip(flags) => {
                c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(flags)])?;
            }
            Present::FlipEvery(flags, ms) => {
                c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(flags)])?;
                a.push(ms)?;
                a.call(l.import(SLEEP))?;
            }
            Present::Blit => {
                let fill = [Arg::I(0), Arg::I(0), Arg::I(0), Arg::I(DDBLT_COLORFILL | DDBLT_WAIT), Arg::At(FX)];
                c.com(a, l, OFFSCREEN, S_BLT, &fill)?;
                for half in 0..2 {
                    let rect = Arg::At(RECT + 16 * half);
                    let blit = [rect, Arg::Val(OFFSCREEN), Arg::I(0), Arg::I(DDBLT_WAIT), Arg::I(0)];
                    c.com(a, l, FRONT, S_BLT, &blit)?;
                }
            }
        }
        a.inc(dword_ptr(l.at(FRAMES)))?;
        a.jmp(frame)
    })
}

/// What a capped program does in a second of emulated time once it runs,
/// under the cap `fps`: its frames a second, and its second thread's
/// passes.
fn capped_rate(test: &str, present: Present, fps: Option<u32>) -> (f64, u32) {
    capped_rate_under(test, present, fps.into())
}

/// `capped_rate` under the cap `cap`.
fn capped_rate_under(test: &str, present: Present, cap: rust_dos::frame_cap::Cap) -> (f64, u32) {
    let (program, data) = capped_program(present);
    let mut cpu = machine(test, program);
    cpu.bus.set_fps_cap(cap);
    let run_until = |cpu: &mut Cpu, done: &dyn Fn(&Cpu) -> bool| {
        for _ in 0..200_000 {
            cpu.bus.start_batch(cpu.bus.clock.icount + 5_000);
            run_batch(cpu, &mut NoHook, false);
            let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
            if paged && done(cpu) {
                return;
            }
        }
        panic!("the program didn't get there: {:?}, at {:X}", printed(cpu), cpu.eip());
    };
    run_until(&mut cpu, &|cpu| peek(cpu, data + FRAMES) >= 3);
    let (start, frames, worker) =
        (cpu.bus.clock.now_ns(), peek(&cpu, data + FRAMES), peek(&cpu, data + WORKER));
    let second = start + 1_000_000_000;
    run_until(&mut cpu, &|cpu| cpu.bus.clock.now_ns() >= second);
    let seconds = (cpu.bus.clock.now_ns() - start) as f64 / 1e9;
    let shown = peek(&cpu, data + FRAMES) - frames;
    (shown as f64 / seconds, peek(&cpu, data + WORKER) - worker)
}

#[test]
fn flips_without_the_retrace_come_at_the_caps_rate() {
    for fps in [60, 45] {
        let (rate, _) = capped_rate("cap_flip_novsync", Present::Flip(DDFLIP_WAIT | DDFLIP_NOVSYNC), Some(fps));
        assert!((rate - fps as f64).abs() < 1.5, "{} flips a second under a cap of {}", rate, fps);
    }
    let (rate, worker) = capped_rate("cap_flip_novsync", Present::Flip(DDFLIP_WAIT | DDFLIP_NOVSYNC), Some(30));
    assert!((rate - 30.0).abs() < 1.5, "{} flips a second", rate);
    // The flipping thread waits for its turns, and the other one runs.
    assert!(worker > 100_000, "the other thread ran {} passes", worker);
    // A flip that mustn't wait still waits for its turn: the program sees
    // only that Flip took longer.
    let (rate, _) = capped_rate("cap_flip_donotwait", Present::Flip(DDFLIP_NOVSYNC | DDFLIP_DONOTWAIT), Some(30));
    assert!((rate - 30.0).abs() < 1.5, "{} flips a second with DDFLIP_DONOTWAIT", rate);
    let (uncapped, _) = capped_rate("cap_flip_off", Present::Flip(DDFLIP_WAIT | DDFLIP_NOVSYNC), None);
    assert!(uncapped > 200.0, "{} flips a second without the cap", uncapped);
}

#[test]
fn a_program_presenting_every_10_ms_gets_the_caps_rate() {
    // A frame every 10 ms of emulated time is 100 a second uncapped; a
    // cap of 60 holds each to its turn, and the Sleep that follows starts
    // from there.
    let every = Present::FlipEvery(DDFLIP_NOVSYNC | DDFLIP_DONOTWAIT, 10);
    let (uncapped, _) = capped_rate("cap_every_10_off", every, None);
    assert!((uncapped - 100.0).abs() < 2.0, "{} flips a second without the cap", uncapped);
    let (rate, worker) = capped_rate("cap_every_10", every, Some(60));
    assert!((rate - 60.0).abs() < 1.0, "{} flips a second under a cap of 60", rate);
    assert!(worker > 100_000, "the other thread ran {} passes", worker);
}

#[test]
fn flips_at_the_retrace_under_a_lower_cap_come_at_the_caps_rate() {
    let flip = Present::Flip(DDFLIP_WAIT);
    let (display, _) = capped_rate("cap_flip_vsync_off", flip, None);
    assert!(display > 55.0 && display < 75.0, "{} flips a second at the retrace", display);
    // A cap at the display's rate, or above it, holds none of them back,
    // nor one a hair below it (60 on a display of 60.00006 Hz).
    for fps in [display.floor() as u32, display.ceil() as u32, 240] {
        let (rate, _) = capped_rate("cap_flip_vsync_at", flip, Some(fps));
        assert!((rate - display).abs() < 1.5, "{} flips a second under a cap of {}", rate, fps);
    }
    // Below it, a flip waits for its turn and then for the retrace
    // nearest it, one frame a turn.
    let (rate, worker) = capped_rate("cap_flip_vsync_30", flip, Some(30));
    assert!((rate - 30.0).abs() < 1.5, "{} flips a second under a cap of 30", rate);
    assert!(worker > 100_000, "the other thread ran {} passes", worker);
}

#[test]
fn blits_to_the_primary_surface_arent_held() {
    // Timing can't tell a frame blitted in parts (dirty rectangles, a
    // sprite and what it covered) from whole frames, so the cap holds no
    // blit: under a cap of 30 the program blits as often as without one.
    let (uncapped, _) = capped_rate("cap_blit_off", Present::Blit, None);
    let (rate, _) = capped_rate("cap_blit", Present::Blit, Some(30));
    assert!(uncapped > 100.0, "{} frames a second without the cap", uncapped);
    let close = (rate - uncapped).abs() < uncapped * 0.02;
    assert!(close, "{} under a cap of 30, {} without", rate, uncapped);
}

#[test]
fn flips_without_the_retrace_come_at_60_under_auto() {
    let auto = rust_dos::frame_cap::Cap::Auto;
    let flip = Present::Flip(DDFLIP_WAIT | DDFLIP_NOVSYNC);
    let (rate, worker) = capped_rate_under("cap_flip_auto", flip, auto);
    assert!((rate - 60.0).abs() < 1.5, "{} flips a second under auto", rate);
    assert!(worker > 100_000, "the other thread ran {} passes", worker);
}

const S_IS_LOST: u32 = 24;
const DD_RELEASE: u32 = 2;
/// DDERR_INVALIDOBJECT and DDERR_SURFACELOST.
const INVALID_OBJECT: u32 = 0x8876_0082;
const SURFACE_LOST: u32 = 0x8876_01C2;

/// IsLost is x86 code that answers from a cache of the interfaces it was
/// asked about (#1517): a surface asked about twice, NULL, and the
/// surface again after its DirectDraw object went, which loses it.
fn is_lost_program() -> (Vec<u8>, u32) {
    let mut d = data();
    desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (100, 50, 200, 100))?;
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
            &[Arg::At(DESC), Arg::At(FRONT), Arg::I(0)],
        )?;
        c.com(a, l, FRONT, S_IS_LOST, &[])?;
        c.com(a, l, FRONT, S_IS_LOST, &[])?;
        // IsLost(NULL), through the surface's vtable.
        a.mov(eax, dword_ptr(l.at(FRONT)))?;
        a.mov(eax, dword_ptr(eax))?;
        a.push(0)?;
        a.call(dword_ptr(eax + 4 * S_IS_LOST))?;
        c.keep(a, l)?;
        c.com(a, l, DD, DD_RELEASE, &[])?;
        c.com(a, l, FRONT, S_IS_LOST, &[])?;
        c.com(a, l, FRONT, S_IS_LOST, &[])?;
        finish(a, l)
    })
}

#[test]
fn is_lost_answers_from_its_cache_and_sees_a_surface_lost() {
    let (program, data) = is_lost_program();
    let mut cpu = machine("is_lost", program);
    run_until_done(&mut cpu, data);
    assert_eq!(
        results(&mut cpu, data, 10)[3..],
        [0, 0, 0, INVALID_OBJECT, 0, SURFACE_LOST, SURFACE_LOST]
    );
    let front = peek(&cpu, data + FRONT);
    let cache = rust_dos::win32::is_lost_cache();
    // The surface's slot holds its interface, with bit 0 for its last
    // answer, DDERR_SURFACELOST.
    let slot = cache + ((front ^ (front >> 10)) >> 3 & 1023) * 4;
    assert_eq!(peek(&cpu, slot), front | 1);
}

/// Where `is_lost_after_release_program` keeps IsLost's address.
const IS_LOST_AT: u32 = SOURCE;

/// A surface lost and asked about, so that the cache holds its
/// DDERR_SURFACELOST, then released, and its interface pointer asked
/// about again through IsLost's address taken before.
fn is_lost_after_release_program() -> (Vec<u8>, u32) {
    let mut d = data();
    desc(&mut d, DESC, DDSD_CAPS, DDSCAPS_PRIMARYSURFACE, 0, 0, 0);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (100, 50, 200, 100))?;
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
            &[Arg::At(DESC), Arg::At(FRONT), Arg::I(0)],
        )?;
        a.mov(eax, dword_ptr(l.at(FRONT)))?;
        a.mov(eax, dword_ptr(eax))?;
        a.mov(eax, dword_ptr(eax + 4 * S_IS_LOST))?;
        a.mov(dword_ptr(l.at(IS_LOST_AT)), eax)?;
        c.com(a, l, DD, DD_RELEASE, &[])?;
        c.com(a, l, FRONT, S_IS_LOST, &[])?;
        c.com(a, l, FRONT, DD_RELEASE, &[])?;
        // The interface is gone: the trap would say so.
        a.push(dword_ptr(l.at(FRONT)))?;
        a.call(dword_ptr(l.at(IS_LOST_AT)))?;
        c.keep(a, l)?;
        finish(a, l)
    })
}

/// Releasing a surface empties IsLost's cache, so its freed interface
/// gets the answer the trap gives, not the one cached while it was a
/// surface (#1517).
#[test]
fn is_lost_forgets_a_released_surface() {
    let (program, data) = is_lost_after_release_program();
    let mut cpu = machine("is_lost_after_release", program);
    run_until_done(&mut cpu, data);
    assert_eq!(
        results(&mut cpu, data, 8)[3..],
        [0, 0, SURFACE_LOST, 0, INVALID_OBJECT]
    );
}

// GDI's display bitmaps in a mode DirectDraw set.

const BITMAP_GDI32: (&str, &[&str]) = (
    "GDI32.DLL",
    &[
        "CreateDCA",
        "CreateCompatibleBitmap",
        "GetDIBits",
        "CreateCompatibleDC",
        "SelectObject",
    ],
);
const B_CREATE_WINDOW: usize = 0;
const B_DIRECT_DRAW_CREATE: usize = 1;
const B_CREATE_DC: usize = 2;
const B_CREATE_COMPATIBLE_BITMAP: usize = 3;
const B_GET_DI_BITS: usize = 4;
const B_CREATE_COMPATIBLE_DC: usize = 5;
const B_SELECT_OBJECT: usize = 6;

// The bitmap program's data, after the screen programs'.
const B_DISPLAY: u32 = 0xA40;
const B_DESKTOP_BITMAP: u32 = 0xA48;
const B_HDC: u32 = 0xA4C;
const B_BITMAP: u32 = 0xA50;
const B_MEMORY_DC: u32 = 0xA54;
const B_COMPATIBLE: u32 = 0xA58;
/// The BITMAPINFOHEADERs GetDIBits fills, and the masks after them: of
/// the mode's bitmap, the desktop's, the memory DC's compatible one, and
/// the mode's again after the mode is restored.
const B_INFO: u32 = 0xA60;
const B_DESKTOP_INFO: u32 = 0xAA0;
const B_COMPATIBLE_INFO: u32 = 0xAE0;
const B_AFTER_INFO: u32 = 0xB20;
const B_DATA_SIZE: usize = 0xB60;

/// GetDIBits(hdc at `hdc`, the bitmap at `bitmap`, 0, 1, NULL, `info`,
/// DIB_RGB_COLORS): the bitmap's format, as the DirectShow base classes'
/// CImageDisplay asks for it.
fn format_query(hdc: u32, bitmap: u32, info: u32) -> [Arg; 7] {
    [
        Arg::Val(hdc),
        Arg::Val(bitmap),
        Arg::I(0),
        Arg::I(1),
        Arg::I(0),
        Arg::At(info),
        Arg::I(0),
    ]
}

/// On the 32-bit desktop, a bitmap compatible with the display, and its
/// format. Then full screen at 640x480x16: another such bitmap, whose
/// format GetDIBits gives as CImageDisplay asks for it (twice, the
/// second time for the masks), both bitmaps selected into a memory DC,
/// and a bitmap compatible with that DC and its format. Then the mode
/// restored: the mode's bitmap's format again, and the bitmap selected.
fn display_bitmap_program() -> (Vec<u8>, u32) {
    let mut d = screen_data();
    d.resize(B_DATA_SIZE, 0);
    put(&mut d, B_DISPLAY, b"DISPLAY\0");
    for info in [B_INFO, B_DESKTOP_INFO, B_COMPATIBLE_INFO, B_AFTER_INFO] {
        put32(&mut d, info, 40);
    }
    let dlls = [
        ("USER32.DLL", &["CreateWindowExA"][..]),
        ("DDRAW.DLL", &["DirectDrawCreate"][..]),
        BITMAP_GDI32,
    ];
    program(&dlls, &d, |a, l| {
        let mut c = Calls { next: 0 };
        let window = [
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
        ];
        c.api(a, l, B_CREATE_WINDOW, &window)?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        let display = [Arg::At(B_DISPLAY), Arg::I(0), Arg::I(0), Arg::I(0)];
        c.api(a, l, B_CREATE_DC, &display)?;
        a.mov(dword_ptr(l.at(B_HDC)), eax)?;
        let bitmap = [Arg::Val(B_HDC), Arg::I(1), Arg::I(1)];
        c.api(a, l, B_CREATE_COMPATIBLE_BITMAP, &bitmap)?;
        a.mov(dword_ptr(l.at(B_DESKTOP_BITMAP)), eax)?;
        let query = format_query(B_HDC, B_DESKTOP_BITMAP, B_DESKTOP_INFO);
        c.api(a, l, B_GET_DI_BITS, &query)?;
        let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
        c.api(a, l, B_DIRECT_DRAW_CREATE, &create)?;
        let level = Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
        let mode = [Arg::I(640), Arg::I(480), Arg::I(16)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        c.api(a, l, B_CREATE_DC, &display)?;
        a.mov(dword_ptr(l.at(B_HDC)), eax)?;
        c.api(a, l, B_CREATE_COMPATIBLE_BITMAP, &bitmap)?;
        a.mov(dword_ptr(l.at(B_BITMAP)), eax)?;
        let query = format_query(B_HDC, B_BITMAP, B_INFO);
        c.api(a, l, B_GET_DI_BITS, &query)?;
        c.api(a, l, B_GET_DI_BITS, &query)?;
        c.api(a, l, B_CREATE_COMPATIBLE_DC, &[Arg::Val(B_HDC)])?;
        a.mov(dword_ptr(l.at(B_MEMORY_DC)), eax)?;
        let select = [Arg::Val(B_MEMORY_DC), Arg::Val(B_BITMAP)];
        c.api(a, l, B_SELECT_OBJECT, &select)?;
        let select = [Arg::Val(B_MEMORY_DC), Arg::Val(B_DESKTOP_BITMAP)];
        c.api(a, l, B_SELECT_OBJECT, &select)?;
        let compatible = [Arg::Val(B_MEMORY_DC), Arg::I(1), Arg::I(1)];
        c.api(a, l, B_CREATE_COMPATIBLE_BITMAP, &compatible)?;
        a.mov(dword_ptr(l.at(B_COMPATIBLE)), eax)?;
        let query = format_query(B_HDC, B_COMPATIBLE, B_COMPATIBLE_INFO);
        c.api(a, l, B_GET_DI_BITS, &query)?;
        c.com(a, l, DD, DD_RESTORE_DISPLAY_MODE, &[])?;
        let query = format_query(B_HDC, B_BITMAP, B_AFTER_INFO);
        c.api(a, l, B_GET_DI_BITS, &query)?;
        c.api(a, l, B_GET_DI_BITS, &query)?;
        let select = [Arg::Val(B_MEMORY_DC), Arg::Val(B_BITMAP)];
        c.api(a, l, B_SELECT_OBJECT, &select)?;
        finish(a, l)
    })
}

/// The BITMAPINFOHEADER at `at` and the three masks after it, as
/// doublewords.
fn bitmap_info(cpu: &Cpu, at: u32) -> Vec<u32> {
    (0..13).map(|i| peek(cpu, at + 4 * i)).collect()
}

#[test]
fn display_bitmaps_take_the_mode_directdraw_set() {
    let (program, data) = display_bitmap_program();
    let mut cpu = machine("display_bitmap", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 20);
    let desktop = bitmap_info(&cpu, data + B_DESKTOP_INFO);
    assert_eq!(desktop[3] >> 16, 32, "the desktop's bitmap: 32 bits");
    assert_eq!(r[5..7], [0, 0], "SetCooperativeLevel, SetDisplayMode");
    assert_eq!(r[9..11], [1, 1], "GetDIBits");
    let info = bitmap_info(&cpu, data + B_INFO);
    assert_eq!(info[3] >> 16, 16, "biBitCount: the mode's depth");
    assert_eq!(info[4], 3, "BI_BITFIELDS");
    let masks = [0xF800, 0x07E0, 0x001F];
    assert_eq!(info[10..13], masks, "5-6-5, as the mode is");
    assert_ne!(r[12], 0, "the mode's bitmap goes into a memory DC");
    assert_ne!(r[13], 0, "and so does the one made on the desktop");
    let compatible = bitmap_info(&cpu, data + B_COMPATIBLE_INFO);
    assert_ne!(r[14], 0, "CreateCompatibleBitmap of the memory DC");
    assert_eq!(compatible[3] >> 16, 32, "the depth of the DC's bitmap");
    assert_eq!(r[16], 0, "RestoreDisplayMode");
    let after = bitmap_info(&cpu, data + B_AFTER_INFO);
    assert_eq!(after[3] >> 16, 16, "the mode's bitmap keeps its depth");
    assert_eq!(after[10..13], masks, "and its 5-6-5 pixels");
    assert_ne!(r[19], 0, "and still goes into a memory DC");
}

/// A DOS program has the screen in text mode also when the program in a
/// DirectDraw mode shows no window, so that no desktop is on the screen.
/// It ran in the DirectDraw mode then, with its text nowhere to be seen.
#[test]
fn a_dos_program_has_the_text_screen_when_no_window_is_shown() {
    const LINE: u32 = PIXELS;
    const STARTUP: u32 = PIXELS + 0x10;
    let mut d = data();
    put(&mut d, LINE, b"C:\\D.COM\0");
    put32(&mut d, STARTUP, 68);
    let kernel32 = ("KERNEL32.DLL", &["CreateProcessA", "Sleep"][..]);
    let (program, _) = program(&[USER32, DDRAW, kernel32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
        c.api(a, l, DIRECT_DRAW_CREATE, &create)?;
        let level = [Arg::I(0), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        let mode = [Arg::I(640), Arg::I(480), Arg::I(16)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        let mut child = [Arg::I(0); 10];
        child[1] = Arg::At(LINE);
        child[8] = Arg::At(STARTUP);
        child[9] = Arg::At(ENTRIES);
        c.api(a, l, DIRECT_DRAW_CREATE_CLIPPER + 1, &child)?;
        c.api(a, l, DIRECT_DRAW_CREATE_CLIPPER + 2, &[Arg::I(10)])?;
        finish(a, l)
    });
    let mut cpu = machine("dos_child_no_window", program);
    // It makes the file RUNS and stays there.
    let mut child = vec![
        0xB4, 0x3C, // mov ah,3Ch
        0x31, 0xC9, // xor cx,cx
        0xBA, 0x0B, 0x01, // mov dx,name
        0xCD, 0x21, // int 21h
        0xEB, 0xFE, // jmp $
    ];
    child.extend_from_slice(b"RUNS\0");
    let base = PathBuf::from("target/test_win32_ddraw/dos_child_no_window");
    fs::write(base.join("D.COM"), child).unwrap();
    for _ in 0..400 {
        if base.join("RUNS").exists() {
            break;
        }
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
    }
    assert!(base.join("RUNS").exists(), "{}", printed(&cpu));
    let text = rust_dos::video::VideoMode::Text80x25Color;
    assert_eq!(cpu.bus.video_mode, text);
}

const IID_IDIRECTDRAW4: [u8; 16] = [
    0x9A, 0x50, 0x59, 0x9C, 0xBD, 0x39, 0xD1, 0x11, 0x8C, 0x4A, 0x00, 0xC0, 0x4F, 0xD9, 0x30, 0xC5,
];
const DDSD_PITCH: u32 = 0x8;
const DDSD_LPSURFACE: u32 = 0x800;
const DDERR_INVALIDCAPS: u32 = 0x8876_0064;
/// The DDSURFACEDESC2s of the program over its own memory: without a
/// pitch, and without system memory.
const U_NO_PITCH: u32 = ENTRIES;
const U_NO_SYSTEM: u32 = ENTRIES + 0x80;
/// A DDSURFACEDESC of IDirectDraw's, over the same memory.
const U_OLD: u32 = ENTRIES + 0x100;
/// A complex mipmap of one level over the program's memory, and an 8x8
/// DXT1 texture there with DDSD_PITCH and a pitch of 0.
const U_MIPMAP: u32 = ENTRIES + 0x180;
const U_DXT: u32 = ENTRIES + 0x200;

/// A DDSURFACEDESC2 (or, `size` 108, DDSURFACEDESC) at `offset` of a
/// 4x2 32-bit surface, rows 32 bytes apart, with `flags` and `caps`.
fn user_memory_desc(d: &mut [u8], offset: u32, size: u32, flags: u32, caps: u32) {
    desc(d, offset, flags, caps, 4, 2, 0);
    put32(d, offset, size);
    put32(d, offset + 0x10, 32);
    rgb32(d, offset);
}

/// IDirectDraw4: a system memory surface over the program's own pixels
/// (DDSD_LPSURFACE), locked, and its second row filled; then the
/// descriptions DirectX turns down: no pitch, no system memory,
/// IDirectDraw's CreateSurface, and a complex mipmap; then a DXT1
/// texture whose pitch IDirectDraw4 doesn't read.
fn user_memory_program() -> (Vec<u8>, u32) {
    let given = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT | DDSD_LPSURFACE;
    let plain_system = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    let mut d = data();
    user_memory_desc(&mut d, DESC, 124, given | DDSD_PITCH, plain_system);
    user_memory_desc(&mut d, U_NO_PITCH, 124, given, plain_system);
    let plain = DDSCAPS_OFFSCREENPLAIN;
    user_memory_desc(&mut d, U_NO_SYSTEM, 124, given | DDSD_PITCH, plain);
    user_memory_desc(&mut d, U_OLD, 108, given | DDSD_PITCH, plain_system);
    let mipmap = DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY | DDSCAPS_MIPMAP | DDSCAPS_COMPLEX;
    let counted = given | DDSD_PITCH | DDSD_MIPMAPCOUNT;
    user_memory_desc(&mut d, U_MIPMAP, 124, counted, mipmap);
    put32(&mut d, U_MIPMAP + 0x18, 1);
    dxt_desc(&mut d, U_DXT, b"DXT1", 8, 8);
    put32(&mut d, U_DXT, 124);
    put32(&mut d, U_DXT + 0x04, given | DDSD_PITCH);
    put32(&mut d, LOCKED, 124);
    put(&mut d, KEY, &IID_IDIRECTDRAW4);
    // The pixels: two rows of four, and what lies between them.
    for i in 0..16 {
        put32(&mut d, PIXELS + 4 * i, 0x0100_0000 + i);
    }
    put32(&mut d, FX, 100);
    put32(&mut d, FX + 0x50, 0x00AB_CDEF);
    // The second row.
    for (i, v) in [0, 1, 4, 2].into_iter().enumerate() {
        put32(&mut d, RECT + 4 * i as u32, v);
    }
    program(&[USER32, DDRAW], &d, |a, l| {
        for offset in [DESC, U_NO_PITCH, U_NO_SYSTEM, U_OLD, U_MIPMAP, U_DXT] {
            a.mov(dword_ptr(l.at(offset + 0x24)), l.at(PIXELS) as u32)?;
        }
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        let query = [Arg::At(KEY), Arg::At(QUERIED)];
        c.com(a, l, DD, S_QUERY_INTERFACE, &query)?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, QUERIED, DD_SET_COOPERATIVE_LEVEL, &level)?;
        let create = [Arg::At(DESC), Arg::At(SOURCE), Arg::I(0)];
        c.com(a, l, QUERIED, DD_CREATE_SURFACE, &create)?;
        let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)];
        c.com(a, l, SOURCE, S_LOCK, &lock)?;
        c.com(a, l, SOURCE, S_UNLOCK, &[Arg::I(0)])?;
        let flags = DDBLT_COLORFILL | DDBLT_WAIT;
        let fill = [
            Arg::At(RECT),
            Arg::I(0),
            Arg::I(0),
            Arg::I(flags),
            Arg::At(FX),
        ];
        c.com(a, l, SOURCE, S_BLT, &fill)?;
        for offset in [U_NO_PITCH, U_NO_SYSTEM] {
            let create = [Arg::At(offset), Arg::At(OFFSCREEN), Arg::I(0)];
            c.com(a, l, QUERIED, DD_CREATE_SURFACE, &create)?;
        }
        let create = [Arg::At(U_OLD), Arg::At(OFFSCREEN), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        for offset in [U_MIPMAP, U_DXT] {
            let create = [Arg::At(offset), Arg::At(OFFSCREEN), Arg::I(0)];
            c.com(a, l, QUERIED, DD_CREATE_SURFACE, &create)?;
        }
        finish(a, l)
    })
}

#[test]
fn create_surface_makes_a_surface_over_the_programs_memory() {
    let (program, data) = user_memory_program();
    let mut cpu = machine("user_memory", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 13);
    assert_eq!(r[2..8], [0; 6], "QueryInterface to Blt");
    // Lock gives the program's own pixels and pitch.
    assert_eq!(peek(&cpu, data + LOCKED + 0x24), data + PIXELS);
    assert_eq!(peek(&cpu, data + LOCKED + 0x10), 32);
    // The fill went into the program's memory: the second row, 32 bytes
    // on, and nothing between the rows.
    let pixels: Vec<u32> = (0..16).map(|i| peek(&cpu, data + PIXELS + 4 * i)).collect();
    let first: Vec<u32> = (0..8).map(|i| 0x0100_0000 + i).collect();
    assert_eq!(pixels[..8], first);
    assert_eq!(pixels[8..12], [0x00AB_CDEF; 4]);
    let after: Vec<u32> = (12..16).map(|i| 0x0100_0000 + i).collect();
    assert_eq!(pixels[12..], after);
    // Wine's ddraw tests find these on Windows: a pitch has to be given,
    // the surface has to be in system memory, and IDirectDraw has no
    // surfaces over the program's memory.
    assert_eq!(r[8], DDERR_INVALIDPARAMS, "no pitch");
    assert_eq!(r[9], DDERR_INVALIDCAPS, "no system memory");
    assert_eq!(r[10], DDERR_INVALIDPARAMS, "IDirectDraw");
    // Wine's test_user_memory and test_block_formats_creation find these
    // on Windows: a complex mipmap fails even with one level, and
    // IDirectDraw4 takes a compressed surface with DDSD_PITCH whatever
    // the pitch.
    assert_eq!(r[11], DDERR_INVALIDCAPS, "complex mipmap");
    assert_eq!(r[12], 0, "DXT1 with DDSD_PITCH 0");
}

const S4_SET_SURFACE_DESC: u32 = 39;
/// The DDSURFACEDESC2s SetSurfaceDesc is given: the program's memory
/// alone, the memory with a width and pitch other than the level's, and
/// the memory with caps.
const SET_MEMORY: u32 = DESC;
const SET_WIDER: u32 = ENTRIES;
const SET_CAPS: u32 = ENTRIES + 0x80;
/// The mipmap's top level through IDirectDrawSurface4.
const TOP4: u32 = CLIPPER;

/// IDirectDrawSurface4's SetSurfaceDesc on the levels of a 4x4 system
/// memory mipmap of two levels: the second level and the top level
/// given the program's memory, the second level given another width,
/// then caps, and the second level locked.
fn mipmap_user_memory_program() -> (Vec<u8>, u32) {
    let mut d = data();
    mipmap_desc(&mut d, DDSCAPS_SYSTEMMEMORY, 4, 2);
    put32(&mut d, SET_MEMORY, 124);
    put32(&mut d, SET_MEMORY + 0x04, DDSD_LPSURFACE);
    put32(&mut d, SET_WIDER, 124);
    put32(
        &mut d,
        SET_WIDER + 0x04,
        DDSD_LPSURFACE | DDSD_WIDTH | DDSD_PITCH,
    );
    put32(&mut d, SET_WIDER + 0x0C, 4);
    put32(&mut d, SET_WIDER + 0x10, 8);
    put32(&mut d, SET_CAPS, 124);
    put32(&mut d, SET_CAPS + 0x04, DDSD_LPSURFACE | DDSD_CAPS);
    put32(&mut d, SET_CAPS + 0x68, DDSCAPS_TEXTURE);
    put32(&mut d, LOCKED, 124);
    put(&mut d, KEY, &IID_IDIRECTDRAWSURFACE4);
    program(&[USER32, DDRAW], &d, |a, l| {
        for offset in [SET_MEMORY, SET_WIDER, SET_CAPS] {
            a.mov(dword_ptr(l.at(offset + 0x24)), l.at(PIXELS) as u32)?;
        }
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        let create = [Arg::At(FX), Arg::At(SOURCE), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        let attached = [Arg::At(LEVEL_CAPS), Arg::At(OFFSCREEN)];
        c.com(a, l, SOURCE, S_GET_ATTACHED_SURFACE, &attached)?;
        for (from, to) in [(OFFSCREEN, QUERIED), (SOURCE, TOP4)] {
            c.com(a, l, from, S_QUERY_INTERFACE, &[Arg::At(KEY), Arg::At(to)])?;
        }
        for (surface, desc) in [
            (QUERIED, SET_MEMORY),
            (TOP4, SET_MEMORY),
            (QUERIED, SET_WIDER),
            (QUERIED, SET_CAPS),
        ] {
            let set = [Arg::At(desc), Arg::I(0)];
            c.com(a, l, surface, S4_SET_SURFACE_DESC, &set)?;
        }
        let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)];
        c.com(a, l, QUERIED, S_LOCK, &lock)?;
        c.com(a, l, QUERIED, S_UNLOCK, &[Arg::I(0)])?;
        finish(a, l)
    })
}

/// SetSurfaceDesc of a system memory surface takes a width and a pitch
/// only together, and only a pitch that is a multiple of 4. With neither
/// the rows stay as CreateSurface or an earlier call made them. All as on
/// Windows 98 SE (fixtures/probe-ddraw-text-surface).
#[test]
fn set_surface_desc_takes_a_width_and_a_pitch_only_together() {
    let cases = [
        (0, 16, 0, 12),
        (DDSD_WIDTH, 16, DDERR_INVALIDPARAMS, 12),
        (DDSD_HEIGHT, 16, 0, 12),
        (DDSD_PITCH, 16, DDERR_INVALIDPARAMS, 12),
        (DDSD_WIDTH | DDSD_HEIGHT, 16, DDERR_INVALIDPARAMS, 12),
        (DDSD_HEIGHT | DDSD_PITCH, 16, DDERR_INVALIDPARAMS, 12),
        (DDSD_WIDTH | DDSD_PITCH, 16, 0, 16),
        (DDSD_WIDTH | DDSD_HEIGHT | DDSD_PITCH, 16, 0, 16),
        (DDSD_WIDTH | DDSD_PITCH, 18, DDERR_INVALIDPARAMS, 12),
    ];
    for (flags, given, result, pitch) in cases {
        let what = format!("flags {flags:X}, pitch {given}");
        let mut d = data();
        let made = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
        // 3 pixels of 32 bits take 12 bytes a row.
        desc(&mut d, DESC, made, DDSCAPS_SYSTEMMEMORY, 3, 2, 0);
        put32(&mut d, SET_WIDER, 124);
        put32(&mut d, SET_WIDER + 0x04, DDSD_LPSURFACE | flags);
        put32(&mut d, SET_WIDER + 0x08, 2);
        put32(&mut d, SET_WIDER + 0x0C, 3);
        put32(&mut d, SET_WIDER + 0x10, given);
        put32(&mut d, LOCKED, 124);
        put(&mut d, KEY, &IID_IDIRECTDRAWSURFACE4);
        let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
            a.mov(dword_ptr(l.at(SET_WIDER + 0x24)), l.at(PIXELS) as u32)?;
            let mut c = Calls { next: 0 };
            start(a, l, &mut c, (0, 0, 64, 64))?;
            let level = [Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)];
            c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
            let size = [Arg::I(640), Arg::I(480), Arg::I(32)];
            c.com(a, l, DD, DD_SET_DISPLAY_MODE, &size)?;
            let create = [Arg::At(DESC), Arg::At(SOURCE), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
            let query = [Arg::At(KEY), Arg::At(QUERIED)];
            c.com(a, l, SOURCE, S_QUERY_INTERFACE, &query)?;
            let set = [Arg::At(SET_WIDER), Arg::I(0)];
            c.com(a, l, QUERIED, S4_SET_SURFACE_DESC, &set)?;
            let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)];
            c.com(a, l, QUERIED, S_LOCK, &lock)?;
            c.com(a, l, QUERIED, S_UNLOCK, &[Arg::I(0)])?;
            // The memory alone, after the first description.
            a.mov(dword_ptr(l.at(SET_WIDER + 0x04)), DDSD_LPSURFACE as i32)?;
            c.com(a, l, QUERIED, S4_SET_SURFACE_DESC, &set)?;
            a.mov(dword_ptr(l.at(DESC)), 124)?;
            let lock = [Arg::I(0), Arg::At(DESC), Arg::I(1), Arg::I(0)];
            c.com(a, l, QUERIED, S_LOCK, &lock)?;
            c.com(a, l, QUERIED, S_UNLOCK, &[Arg::I(0)])?;
            finish(a, l)
        });
        let mut cpu = machine(&format!("set_surface_desc_{flags:x}_{given}"), program);
        run_until_done(&mut cpu, data);
        let r = results(&mut cpu, data, 12);
        assert_eq!(r[1..], [0, 0, 0, 0, 0, result, 0, 0, 0, 0, 0], "{what}");
        assert_eq!(peek(&cpu, data + LOCKED + 0x10), pitch, "{what}");
        // Its pixels are the program's where the call succeeded.
        let at = peek(&cpu, data + LOCKED + 0x24);
        assert_eq!(at == data + PIXELS, result == 0, "{what}");
        assert_eq!(peek(&cpu, data + DESC + 0x10), pitch, "{what}, then memory");
        assert_eq!(peek(&cpu, data + DESC + 0x24), data + PIXELS, "{what}");
    }
}

/// SetSurfaceDesc with another format and no pitch keeps the rows, and a
/// surface takes only the formats that CreateSurface gives it: Windows 98
/// SE's in a 16-bit mode (DDGIVE.EXE of fixtures/probe-ddraw-text-surface).
/// Windows also keeps rows that are too short for the format, which get
/// their own length here.
#[test]
fn set_surface_desc_keeps_the_pitch_for_another_format() {
    const DDPF_PALETTEINDEXED8: u32 = 0x20;
    // DDERR_INVALIDPIXELFORMAT.
    const REFUSED: u32 = 0x8876_0091;
    let offscreen = DDSCAPS_SYSTEMMEMORY | DDSCAPS_OFFSCREENPLAIN;
    let wide: (u32, [u32; 3]) = (32, [0xFF_0000, 0xFF00, 0xFF]);
    let x555 = (16, [0x7C00, 0x03E0, 0x1F]);
    let cases = [
        // 10 pixels of 16 bits take 24 bytes a row, or 20 with the memory's
        // cap alone; of 8 bits they would take 16.
        (offscreen, (8, [0; 3]), 0, 24),
        (offscreen, wide, 0, 40),
        (DDSCAPS_SYSTEMMEMORY, x555, 0, 20),
        (DDSCAPS_SYSTEMMEMORY, wide, REFUSED, 20),
        (DDSCAPS_SYSTEMMEMORY, (8, [0; 3]), REFUSED, 20),
    ];
    for (caps, (bits, masks), result, pitch) in cases {
        let what = format!("caps {caps:X}, {bits} bits");
        let mut d = data();
        let made = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
        desc(&mut d, DESC, made, caps, 10, 2, 0);
        put32(&mut d, SET_WIDER, 124);
        put32(&mut d, SET_WIDER + 0x04, DDSD_LPSURFACE | DDSD_PIXELFORMAT);
        put32(&mut d, SET_WIDER + 0x48, 32);
        let palette = if bits == 8 { DDPF_PALETTEINDEXED8 } else { 0 };
        put32(&mut d, SET_WIDER + 0x4C, DDPF_RGB | palette);
        put32(&mut d, SET_WIDER + 0x54, bits);
        for (at, mask) in [0x58, 0x5C, 0x60].into_iter().zip(masks) {
            put32(&mut d, SET_WIDER + at, mask);
        }
        put32(&mut d, LOCKED, 124);
        put(&mut d, KEY, &IID_IDIRECTDRAWSURFACE4);
        let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
            a.mov(dword_ptr(l.at(SET_WIDER + 0x24)), l.at(PIXELS) as u32)?;
            let mut c = Calls { next: 0 };
            start(a, l, &mut c, (0, 0, 64, 64))?;
            let level = [Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)];
            c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
            let size = [Arg::I(640), Arg::I(480), Arg::I(16)];
            c.com(a, l, DD, DD_SET_DISPLAY_MODE, &size)?;
            let create = [Arg::At(DESC), Arg::At(SOURCE), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
            let query = [Arg::At(KEY), Arg::At(QUERIED)];
            c.com(a, l, SOURCE, S_QUERY_INTERFACE, &query)?;
            let set = [Arg::At(SET_WIDER), Arg::I(0)];
            c.com(a, l, QUERIED, S4_SET_SURFACE_DESC, &set)?;
            let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)];
            c.com(a, l, QUERIED, S_LOCK, &lock)?;
            c.com(a, l, QUERIED, S_UNLOCK, &[Arg::I(0)])?;
            finish(a, l)
        });
        let mut cpu = machine(&format!("set_format_{caps:x}_{bits}"), program);
        run_until_done(&mut cpu, data);
        let r = results(&mut cpu, data, 9);
        assert_eq!(r[1..], [0, 0, 0, 0, 0, result, 0, 0], "{what}");
        assert_eq!(peek(&cpu, data + LOCKED + 0x10), pitch, "{what}");
    }
}

/// A level of a system memory mipmap takes the program's memory as it
/// is, as Demolition Racer has its track's textures' levels take
/// theirs before it loads them into video memory. A size other than
/// the level's is taken too, as on Windows 98 SE
/// (fixtures/probe-ddraw-attach-mipmap/); caps are turned down (Wine's
/// `test_set_surface_desc`).
#[test]
fn set_surface_desc_gives_a_mipmap_level_the_programs_memory() {
    let (program, data) = mipmap_user_memory_program();
    let mut cpu = machine("mipmap_user_memory", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 13);
    assert_eq!(r[2..6], [0; 4], "SetCooperativeLevel to QueryInterface");
    assert_eq!(r[6], 0, "QueryInterface of the top level");
    assert_eq!(r[7], 0, "the second level's memory");
    assert_eq!(r[8], 0, "the top level's memory");
    assert_eq!(r[9], 0, "a width other than the level's");
    assert_eq!(r[10], DDERR_INVALIDCAPS, "caps");
    assert_eq!(r[11..13], [0; 2], "Lock and Unlock");
    // The second level has the program's pixels and is 4x2 now.
    assert_eq!(peek(&cpu, data + LOCKED + 0x24), data + PIXELS);
    assert_eq!(peek(&cpu, data + LOCKED + 0x08), 2);
    assert_eq!(peek(&cpu, data + LOCKED + 0x0C), 4);
}

/// The level of a complex mipmap has DirectDraw's own reference, which the
/// program can release too. The level stays, and GetAttachedSurface gives
/// it again: on Windows 98 SE with each version of the interfaces
/// (fixtures/probe-ddraw-attach-mipmap/, ddmip6.c).
#[test]
fn a_complex_surfaces_level_has_directdraws_reference_too() {
    let mut d = data();
    mipmap_desc(&mut d, DDSCAPS_SYSTEMMEMORY, 4, 2);
    let (program, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        let create = [Arg::At(FX), Arg::At(SOURCE), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        let attached = [Arg::At(LEVEL_CAPS), Arg::At(OFFSCREEN)];
        c.com(a, l, SOURCE, S_GET_ATTACHED_SURFACE, &attached)?;
        for _ in 0..3 {
            c.com(a, l, OFFSCREEN, S_RELEASE, &[])?;
        }
        c.com(a, l, SOURCE, S_GET_ATTACHED_SURFACE, &attached)?;
        c.com(a, l, OFFSCREEN, S_RELEASE, &[])?;
        c.com(a, l, SOURCE, S_RELEASE, &[])?;
        finish(a, l)
    });
    let mut cpu = machine("implicit_reference", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 11);
    assert_eq!(r[2..5], [0; 3], "SetCooperativeLevel to GetAttachedSurface");
    assert_eq!(r[5..8], [1, 0, 0], "released three times");
    assert_eq!(r[8], 0, "GetAttachedSurface again");
    assert_eq!(r[9], 1, "the reference that it gave");
    assert_eq!(r[10], 0, "the mipmap's last reference");
}

/// The DDSURFACEDESC2 that gives the back buffer the program's memory,
/// with a pitch of 64 bytes, and the one Lock fills for the back buffer.
const SET_BACK: u32 = DESC;
const BACK_LOCKED: u32 = ENTRIES;

/// IDirectDraw4: an offscreen flip chain of 4x2 32-bit surfaces in
/// system memory with one back buffer, the back buffer given the
/// program's memory with a pitch of 64, a flip, the front buffer locked
/// (at LOCKED) and the back buffer locked (at BACK_LOCKED), then the
/// chain released.
fn flip_user_memory_program() -> (Vec<u8>, u32) {
    let mut d = data();
    let caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT | DDSD_BACKBUFFERCOUNT;
    user_memory_desc(&mut d, FX, 124, flags, caps);
    put32(&mut d, FX + 0x14, 1);
    put32(&mut d, SET_BACK, 124);
    let flags = DDSD_LPSURFACE | DDSD_WIDTH | DDSD_PITCH;
    put32(&mut d, SET_BACK + 0x04, flags);
    put32(&mut d, SET_BACK + 0x0C, 4);
    put32(&mut d, SET_BACK + 0x10, 64);
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, LOCKED, 124);
    put32(&mut d, BACK_LOCKED, 124);
    put(&mut d, KEY, &IID_IDIRECTDRAW4);
    program(&[USER32, DDRAW], &d, |a, l| {
        a.mov(dword_ptr(l.at(SET_BACK + 0x24)), l.at(PIXELS) as u32)?;
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, (0, 0, 64, 64))?;
        let query = [Arg::At(KEY), Arg::At(QUERIED)];
        c.com(a, l, DD, S_QUERY_INTERFACE, &query)?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, QUERIED, DD_SET_COOPERATIVE_LEVEL, &level)?;
        let create = [Arg::At(FX), Arg::At(FRONT), Arg::I(0)];
        c.com(a, l, QUERIED, DD_CREATE_SURFACE, &create)?;
        let attached = [Arg::At(CAPS), Arg::At(BACK)];
        c.com(a, l, FRONT, S_GET_ATTACHED_SURFACE, &attached)?;
        let set = [Arg::At(SET_BACK), Arg::I(0)];
        c.com(a, l, BACK, S4_SET_SURFACE_DESC, &set)?;
        c.com(a, l, FRONT, S_FLIP, &[Arg::I(0), Arg::I(1)])?;
        for (surface, desc) in [(FRONT, LOCKED), (BACK, BACK_LOCKED)] {
            let lock = [Arg::I(0), Arg::At(desc), Arg::I(1), Arg::I(0)];
            c.com(a, l, surface, S_LOCK, &lock)?;
            c.com(a, l, surface, S_UNLOCK, &[Arg::I(0)])?;
        }
        c.com(a, l, BACK, S_RELEASE, &[])?;
        c.com(a, l, FRONT, S_RELEASE, &[])?;
        finish(a, l)
    })
}

/// A flip moves the program's memory that SetSurfaceDesc gave the back
/// buffer to the front buffer, with its pitch, and the buffer that had
/// it gets the front buffer's own pixels back.
#[test]
fn flip_moves_the_programs_memory_with_its_pitch() {
    let (program, data) = flip_user_memory_program();
    let mut cpu = machine("flip_user_memory", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 12);
    assert_eq!(r[2..12], [0; 10], "QueryInterface to the last Unlock");
    assert_eq!(peek(&cpu, data + LOCKED + 0x24), data + PIXELS);
    assert_eq!(peek(&cpu, data + LOCKED + 0x10), 64);
    let back = peek(&cpu, data + BACK_LOCKED + 0x24);
    assert_ne!(back, data + PIXELS);
    assert_ne!(back, 0);
    assert_eq!(peek(&cpu, data + BACK_LOCKED + 0x10), 16);
}

const MARK: u32 = 0x1234_5678;

const KERNEL32_MEMORY: (&str, &[&str]) = (
    "KERNEL32.DLL",
    &[
        "GetProcessHeap",
        "HeapAlloc",
        "HeapFree",
        "GlobalMemoryStatus",
        "VirtualAlloc",
        "VirtualFree",
    ],
);
const MEMORY_HEAP: usize = 3;
const MEMORY_HEAP_ALLOC: usize = 4;
const MEMORY_HEAP_FREE: usize = 5;
const GLOBAL_MEMORY_STATUS: usize = 6;
const MEMORY_ALLOC: usize = 7;
const MEMORY_FREE: usize = 8;

/// The sizes of the surfaces in the size tests, each at 8, 16 and 32
/// bits.
const SURFACE_SIZES: [(u32, u32); 6] = [
    (640, 480),
    (800, 600),
    (1024, 768),
    (1600, 1200),
    (2048, 2048),
    (4096, 4096),
];
const SURFACES: usize = 18;
const ROUNDS: usize = 24;

/// The size tests' data, after the other programs': the surfaces'
/// DDSURFACEDESCs, the block that stays from each surface's place in the
/// round, the rounds done, the calls that failed, the process heap,
/// where the next round's numbers go, a MEMORYSTATUS (two in the test of
/// HeapAlloc), each round's free address space and free commit, and what
/// the last VirtualAlloc and CreateSurface returned.
const SIZE_DESCS: u32 = DATA_SIZE as u32;
const SIZE_BLOCKS: u32 = SIZE_DESCS + 0x80 * SURFACES as u32;
const SIZE_ROUND: u32 = SIZE_BLOCKS + 0x50;
const SIZE_FAILED: u32 = SIZE_ROUND + 4;
const SIZE_HEAP: u32 = SIZE_ROUND + 8;
const SIZE_NEXT: u32 = SIZE_ROUND + 12;
const SIZE_BLOCK: u32 = SIZE_ROUND + 16;
const SIZE_STATUS: u32 = SIZE_ROUND + 0x20;
const SIZE_STATUS2: u32 = SIZE_STATUS + 0x20;
const SIZE_NUMBERS: u32 = SIZE_STATUS2 + 0x20;
const SIZE_LAST_ALLOC: u32 = SIZE_NUMBERS + 8 * ROUNDS as u32;
const SIZE_LAST_CREATE: u32 = SIZE_LAST_ALLOC + 4;
const SIZE_DATA: usize = SIZE_LAST_CREATE as usize + 4;

/// MEMORYSTATUS's dwAvailPhys, dwAvailPageFile and dwAvailVirtual.
const AVAIL_PHYS: u32 = 12;
const AVAIL_PAGE_FILE: u32 = 20;
const AVAIL_VIRTUAL: u32 = 28;

/// The surfaces in the order of their sizes in bytes, as (width, height,
/// bits).
fn growing() -> Vec<(u32, u32, u32)> {
    let mut all: Vec<_> = SURFACE_SIZES
        .iter()
        .flat_map(|&(w, h)| [8, 16, 32].map(|bits| (w, h, bits)))
        .collect();
    all.sort_by_key(|&(w, h, bits)| (w * h * bits / 8, w, h, bits));
    all
}

/// The DDSURFACEDESC at `offset` of a plain system memory surface.
fn plain_desc(data: &mut [u8], offset: u32, (w, h, bits): (u32, u32, u32)) {
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    let caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    desc(data, offset, flags, caps, w, h, 0);
    rgb32(data, offset);
    let pf = offset + 0x48;
    put32(data, pf + 12, bits);
    // DDPF_RGB, and DDPF_PALETTEINDEXED8 at 8 bits.
    let (flags, masks) = match bits {
        8 => (0x60, [0; 3]),
        16 => (0x40, [0xF800, 0x07E0, 0x1F]),
        _ => return,
    };
    put32(data, pf + 4, flags);
    for (i, mask) in masks.into_iter().enumerate() {
        put32(data, pf + 16 + 4 * i as u32, mask);
    }
}

/// The size tests' machine, with 64 MB.
fn machine_64_mb(test: &str, program: Vec<u8>) -> Box<Cpu> {
    machine_made(test, program, |base| Cpu::with_memory(base, 64))
}

/// A plain system memory surface, its first and last 4 bytes written and
/// read back (the last in LAST, the first in FIRST), and its release.
fn one_surface_program(surface: (u32, u32, u32)) -> (Vec<u8>, u32) {
    let mut d = data();
    plain_desc(&mut d, DESC, surface);
    put32(&mut d, LOCKED, 108);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let mut done = a.create_label();
        start(a, l, &mut c, (0, 0, 64, 64))?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        let create = [Arg::At(DESC), Arg::At(SOURCE), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        a.test(eax, eax)?;
        a.jne(done)?;
        let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)];
        c.com(a, l, SOURCE, S_LOCK, &lock)?;
        a.mov(edi, dword_ptr(l.at(LOCKED + 0x24)))?;
        a.mov(dword_ptr(edi), MARK as i32)?;
        a.mov(eax, dword_ptr(edi))?;
        a.mov(dword_ptr(l.at(FIRST)), eax)?;
        a.mov(eax, dword_ptr(l.at(LOCKED + 0x10)))?;
        a.imul_3(eax, eax, surface.1 as i32)?;
        a.mov(dword_ptr(edi + eax - 4), MARK as i32)?;
        a.mov(eax, dword_ptr(edi + eax - 4))?;
        a.mov(dword_ptr(l.at(LAST)), eax)?;
        c.com(a, l, SOURCE, S_UNLOCK, &[Arg::I(0)])?;
        c.com(a, l, SOURCE, S_RELEASE, &[])?;
        a.set_label(&mut done)?;
        finish(a, l)
    })
}

/// System memory surfaces of up to 64 MB can be made and their ends
/// written on a machine of 64 MB, each in a new process.
#[test]
fn system_memory_surfaces_of_up_to_64_mb_can_be_made() {
    let mut failed = Vec::new();
    for surface in growing() {
        let (w, h, bits) = surface;
        let (program, data) = one_surface_program(surface);
        let mut cpu = machine_64_mb(&format!("surface_{w}x{h}x{bits}"), program);
        run_until_done(&mut cpu, data);
        let r = results(&mut cpu, data, 7);
        let ends = [FIRST, LAST].map(|at| peek(&cpu, data + at));
        eprintln!("{w}x{h}x{bits}: {:X?}, {ends:X?}", &r[2..]);
        if r[2..] != [0; 5] || ends != [MARK; 2] {
            failed.push(surface);
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

/// Keep GlobalMemoryStatus's answer at `status`.
fn memory_status(a: &mut CodeAssembler, l: &Layout, status: u32) -> Result<(), IcedError> {
    a.push(l.at(status) as i32)?;
    a.call(l.import(GLOBAL_MEMORY_STATUS))
}

/// ROUNDS rounds of making and releasing `surfaces` in turn, then
/// VirtualAlloc of 64 MB and its release, and the largest surface again.
/// With `blocks`, each surface has a block of 1000 bytes allocated while
/// it is there, which frees the last round's block at the same place.
fn surface_rounds_program(surfaces: &[(u32, u32, u32)], blocks: bool) -> (Vec<u8>, u32) {
    let mut d = data();
    d.resize(SIZE_DATA, 0);
    for (i, &surface) in surfaces.iter().enumerate() {
        plain_desc(&mut d, SIZE_DESCS + 0x80 * i as u32, surface);
    }
    plain_desc(&mut d, DESC, (4096, 4096, 32));
    program(&[USER32, DDRAW, KERNEL32_MEMORY], &d, |a, l| {
        start(a, l, &mut Calls { next: 0 }, (0, 0, 64, 64))?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        let mut c = Calls { next: 2 };
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        a.call(l.import(MEMORY_HEAP))?;
        a.mov(dword_ptr(l.at(SIZE_HEAP)), eax)?;
        a.mov(dword_ptr(l.at(SIZE_NEXT)), l.at(SIZE_NUMBERS) as i32)?;
        let mut round = a.create_label();
        a.set_label(&mut round)?;
        for i in 0..surfaces.len() as u32 {
            // Each call's result goes over the last one's.
            let mut c = Calls { next: 3 };
            let (mut made, mut next) = (a.create_label(), a.create_label());
            let from = Arg::At(SIZE_DESCS + 0x80 * i);
            let create = [from, Arg::At(SOURCE), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
            a.test(eax, eax)?;
            a.je(made)?;
            a.inc(dword_ptr(l.at(SIZE_FAILED)))?;
            a.jmp(next)?;
            a.set_label(&mut made)?;
            if blocks {
                let block = SIZE_BLOCKS + 4 * i;
                let mut allocated = a.create_label();
                let mut first = a.create_label();
                let alloc = [Arg::Val(SIZE_HEAP), Arg::I(0), Arg::I(1000)];
                c.api(a, l, MEMORY_HEAP_ALLOC, &alloc)?;
                a.mov(dword_ptr(l.at(SIZE_BLOCK)), eax)?;
                a.test(eax, eax)?;
                a.jne(allocated)?;
                a.inc(dword_ptr(l.at(SIZE_FAILED)))?;
                a.set_label(&mut allocated)?;
                a.cmp(dword_ptr(l.at(block)), 0)?;
                a.je(first)?;
                let free = [Arg::Val(SIZE_HEAP), Arg::I(0), Arg::Val(block)];
                c.api(a, l, MEMORY_HEAP_FREE, &free)?;
                a.set_label(&mut first)?;
                a.mov(eax, dword_ptr(l.at(SIZE_BLOCK)))?;
                a.mov(dword_ptr(l.at(block)), eax)?;
            }
            c.com(a, l, SOURCE, S_RELEASE, &[])?;
            a.set_label(&mut next)?;
            // A label needs an instruction after it.
            a.nop()?;
        }
        memory_status(a, l, SIZE_STATUS)?;
        a.mov(edi, dword_ptr(l.at(SIZE_NEXT)))?;
        a.mov(eax, dword_ptr(l.at(SIZE_STATUS + AVAIL_VIRTUAL)))?;
        a.mov(dword_ptr(edi), eax)?;
        a.mov(eax, dword_ptr(l.at(SIZE_STATUS + AVAIL_PHYS)))?;
        a.add(eax, dword_ptr(l.at(SIZE_STATUS + AVAIL_PAGE_FILE)))?;
        a.mov(dword_ptr(edi + 4), eax)?;
        a.add(dword_ptr(l.at(SIZE_NEXT)), 8)?;
        a.inc(dword_ptr(l.at(SIZE_ROUND)))?;
        a.cmp(dword_ptr(l.at(SIZE_ROUND)), ROUNDS as i32)?;
        a.jne(round)?;
        let mut c = Calls { next: 3 };
        // MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE, then MEM_RELEASE.
        let alloc = [Arg::I(0), Arg::I(64 << 20), Arg::I(0x3000), Arg::I(4)];
        c.api(a, l, MEMORY_ALLOC, &alloc)?;
        a.mov(dword_ptr(l.at(SIZE_LAST_ALLOC)), eax)?;
        let free = [Arg::Val(SIZE_LAST_ALLOC), Arg::I(0), Arg::I(0x8000)];
        c.api(a, l, MEMORY_FREE, &free)?;
        let create = [Arg::At(DESC), Arg::At(SOURCE), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        a.mov(dword_ptr(l.at(SIZE_LAST_CREATE)), eax)?;
        finish(a, l)
    })
}

/// Run `surface_rounds_program` with `surfaces`, without and with blocks.
/// No call fails, the memory left stops going down in the first 4 rounds
/// (but for up to 64 KB), and the calls at the end work.
fn surface_rounds(name: &str, surfaces: &[(u32, u32, u32)]) {
    const SLACK: u32 = 64 << 10;
    let mut failed = Vec::new();
    for blocks in [false, true] {
        let (program, data) = surface_rounds_program(surfaces, blocks);
        let test = format!("surface_rounds_{name}_{blocks}");
        let mut cpu = machine_64_mb(&test, program);
        run_until_done(&mut cpu, data);
        let numbers: Vec<[u32; 2]> = (0..ROUNDS as u32)
            .map(|i| [0, 4].map(|at| peek(&cpu, data + SIZE_NUMBERS + 8 * i + at)))
            .collect();
        for (i, [space, commit]) in numbers.iter().enumerate() {
            let round = i + 1;
            eprintln!("{test} round {round}: {space} bytes of space, {commit} of commit");
        }
        let calls = peek(&cpu, data + SIZE_FAILED);
        let alloc = peek(&cpu, data + SIZE_LAST_ALLOC);
        let create = peek(&cpu, data + SIZE_LAST_CREATE);
        eprintln!("{test}: {calls} failed, VirtualAlloc {alloc:X}, CreateSurface {create:X}");
        let (early, late) = (numbers[3], numbers[ROUNDS - 1]);
        let grows = (0..2).any(|i| late[i] + SLACK < early[i]);
        if calls != 0 || grows || alloc == 0 || create != 0 {
            failed.push((blocks, calls, grows, alloc, create));
        }
    }
    assert!(failed.is_empty(), "{failed:X?}");
}

#[test]
fn surfaces_made_in_growing_sizes_leave_memory_for_others() {
    surface_rounds("growing", &growing());
}

#[test]
fn surfaces_made_in_shrinking_sizes_leave_memory_for_others() {
    let mut surfaces = growing();
    surfaces.reverse();
    surface_rounds("shrinking", &surfaces);
}

#[test]
fn surfaces_made_in_mixed_sizes_leave_memory_for_others() {
    let all = growing();
    let surfaces: Vec<_> = (0..SURFACES).map(|i| all[7 * i % SURFACES]).collect();
    surface_rounds("mixed", &surfaces);
}

// What DirectDraw's calls leave a window to paint, and when SetWindowPos
// erases it: Windows 98 SE's order, which
// `tests/win32/data/win98-ddraw-erase-order.c` recorded there (#3321).

const ERASE_USER32: (&str, &[&str]) = (
    "USER32.DLL",
    &[
        "CreateWindowExA",
        "UpdateWindow",
        "GetUpdateRect",
        "InvalidateRect",
        "SetWindowPos",
    ],
);
const E_CREATE_WINDOW: usize = 0;
const E_UPDATE_WINDOW: usize = 1;
const E_GET_UPDATE_RECT: usize = 2;
const E_INVALIDATE_RECT: usize = 3;
const E_SET_WINDOW_POS: usize = 4;
const E_DIRECT_DRAW_CREATE: usize = 5;
const HWND_TOPMOST: u32 = 0xFFFF_FFFF;
const SWP_NOSIZE: u32 = 0x1;
const SWP_NOMOVE: u32 = 0x2;
const SWP_NOACTIVATE: u32 = 0x10;

/// A 640x480 popup on an 800x600 desktop, painted, and a DirectDraw
/// object. Then, with GetUpdateRect after each: exclusive mode, the mode
/// 640x480x16, painted again; the same mode once more; 640x480x8 and
/// then 640x480x16, each painted after, which change the mode and leave
/// the window as it is, so only the mode change can leave it to paint;
/// DDSCL_NORMAL, which keeps the mode and puts the window back among the
/// others. Then the window invalidated with an erase and made topmost
/// again with SetWindowPos, as DirectDraw's SetCooperativeLevel does, and
/// GetUpdateRect.
fn erase_order_program() -> (Vec<u8>, u32) {
    program(&[ERASE_USER32, DDRAW], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        let window = [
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
        ];
        c.api(a, l, E_CREATE_WINDOW, &window)?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        let dd = [Arg::I(0), Arg::At(DD), Arg::I(0)];
        c.api(a, l, E_DIRECT_DRAW_CREATE, &dd)?;
        let paint = [Arg::Val(HWND)];
        let update = [Arg::Val(HWND), Arg::At(RECT), Arg::I(0)];
        c.api(a, l, E_UPDATE_WINDOW, &paint)?;
        let level = [Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        c.api(a, l, E_UPDATE_WINDOW, &paint)?;
        let mode = [Arg::I(640), Arg::I(480), Arg::I(16)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        c.api(a, l, E_GET_UPDATE_RECT, &update)?;
        c.api(a, l, E_UPDATE_WINDOW, &paint)?;
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        c.api(a, l, E_GET_UPDATE_RECT, &update)?;
        let palette_mode = [Arg::I(640), Arg::I(480), Arg::I(8)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &palette_mode)?;
        c.api(a, l, E_GET_UPDATE_RECT, &update)?;
        c.api(a, l, E_UPDATE_WINDOW, &paint)?;
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        c.api(a, l, E_GET_UPDATE_RECT, &update)?;
        c.api(a, l, E_UPDATE_WINDOW, &paint)?;
        let normal = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &normal)?;
        c.api(a, l, E_GET_UPDATE_RECT, &update)?;
        let invalidate = [Arg::Val(HWND), Arg::I(0), Arg::I(1)];
        c.api(a, l, E_INVALIDATE_RECT, &invalidate)?;
        let flags = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE;
        let raise = [
            Arg::Val(HWND),
            Arg::I(HWND_TOPMOST),
            Arg::I(0),
            Arg::I(0),
            Arg::I(0),
            Arg::I(0),
            Arg::I(flags),
        ];
        c.api(a, l, E_SET_WINDOW_POS, &raise)?;
        c.api(a, l, E_GET_UPDATE_RECT, &update)?;
        finish(a, l)
    })
}

/// Run `erase_order_program` on an 800x600 desktop: its results and the
/// window's paint flags at the end.
fn erase_order(test: &str) -> (Vec<u32>, u32) {
    use rust_dos::win32::user32;
    let (program, data) = erase_order_program();
    let mut cpu = machine_made(test, program, |base| {
        let mut cpu = Cpu::new(base);
        cpu.bus.win32.desktop = DesktopSize::Svga;
        cpu
    });
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 21);
    let paint = user32::user(&mut cpu).window(r[0]).unwrap().paint;
    (r, paint)
}

/// On Windows 98 SE a mode change leaves every window to paint, one that
/// leaves the window where it was too, and setting the mode the screen
/// has, or going back to DDSCL_NORMAL in a mode of more than 256
/// colours, leaves nothing. The first mode change also resizes the
/// window, which leaves it to paint by itself; the changes of depth
/// alone show the mode change's own repaint.
#[test]
fn a_mode_change_leaves_the_window_to_paint_and_the_normal_level_doesnt() {
    let (r, _) = erase_order("erase_order_modes");
    assert_ne!(r[0], 0, "CreateWindowExA");
    assert_eq!(r[1], 0, "DirectDrawCreate");
    assert_eq!([r[3], r[5]], [0, 0], "SetCooperativeLevel, SetDisplayMode");
    assert_eq!(r[6], 1, "something to paint after the mode changed");
    assert_eq!(r[8], 0, "the same mode again");
    assert_eq!(r[9], 0, "nothing to paint after it");
    assert_eq!(r[10], 0, "640x480x8");
    assert_eq!(r[11], 1, "something to paint after a change of depth");
    assert_eq!(r[13], 0, "640x480x16 again");
    assert_eq!(r[14], 1, "something to paint after it");
    assert_eq!(r[16], 0, "DDSCL_NORMAL");
    assert_eq!(r[17], 0, "nothing to paint after DDSCL_NORMAL");
}

/// On Windows 98 SE SetWindowPos erases a top-level window that changed
/// (WM_NCPAINT and WM_ERASEBKGND before WM_WINDOWPOSCHANGED) when it had
/// an erase to do, a z-order change included, and leaves its WM_PAINT
/// for later.
#[test]
fn set_window_pos_erases_what_a_top_level_window_has_to_erase() {
    use rust_dos::win32::user32::paint::PAINT_ERASE;
    let (r, paint) = erase_order("erase_order_raise");
    assert_eq!(r[18], 1, "InvalidateRect");
    assert_eq!(r[19], 1, "SetWindowPos");
    assert_eq!(r[20], 1, "the WM_PAINT waits");
    assert_eq!(paint & PAINT_ERASE, 0, "erased within SetWindowPos");
}

// SetCooperativeLevel's focus window and device window: what Windows 98
// SE's DirectDraw takes and makes, which
// `fixtures/probe-ddraw-coop-level` recorded there (#4172).

const COOP_USER32: (&str, &[&str]) = (
    "USER32.DLL",
    &[
        "CreateWindowExA",
        "FindWindowA",
        "GetWindow",
        "GetForegroundWindow",
        "GetActiveWindow",
        "GetWindowLongA",
        "GetWindowRect",
    ],
);
const C_CREATE_WINDOW: usize = 0;
const C_FIND_WINDOW: usize = 1;
const C_GET_WINDOW: usize = 2;
const C_GET_FOREGROUND_WINDOW: usize = 3;
const C_GET_ACTIVE_WINDOW: usize = 4;
const C_GET_WINDOW_LONG: usize = 5;
const C_GET_WINDOW_RECT: usize = 6;
const C_DIRECT_DRAW_CREATE: usize = 7;
const DEVICE_CLASS: u32 = 0x340;
const DDSCL_SETFOCUSWINDOW: u32 = 0x80;
const DDSCL_SETDEVICEWINDOW: u32 = 0x100;
const DDSCL_CREATEDEVICEWINDOW: u32 = 0x200;
const GW_OWNER: u32 = 4;
const GWL_STYLE: u32 = -16i32 as u32;
const GWL_EXSTYLE: u32 = -20i32 as u32;

/// A visible 320x240 popup and a DirectDraw object, then the calls of
/// `coop_level`'s results, in order.
fn coop_level_program() -> (Vec<u8>, u32) {
    let mut data = data();
    put(&mut data, DEVICE_CLASS, b"DirectDrawDeviceWnd\0");
    program(&[COOP_USER32, DDRAW], &data, |a, l| {
        let mut c = Calls { next: 0 };
        let window = [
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
        ];
        c.api(a, l, C_CREATE_WINDOW, &window)?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        let dd = [Arg::I(0), Arg::At(DD), Arg::I(0)];
        c.api(a, l, C_DIRECT_DRAW_CREATE, &dd)?;
        let full = DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN;
        let with_device = DDSCL_SETFOCUSWINDOW | DDSCL_CREATEDEVICEWINDOW | full;
        let level = |a: &mut CodeAssembler, c: &mut Calls, hwnd: Arg, flags: u32| {
            c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &[hwnd, Arg::I(flags)])
        };
        let hwnd = Arg::Val(HWND);
        let null = Arg::I(0);
        // 2 to 7: what fails.
        level(a, &mut c, hwnd, DDSCL_SETFOCUSWINDOW | DDSCL_NORMAL)?;
        level(a, &mut c, hwnd, DDSCL_SETFOCUSWINDOW | full)?;
        level(a, &mut c, hwnd, DDSCL_CREATEDEVICEWINDOW | full)?;
        level(a, &mut c, null, DDSCL_CREATEDEVICEWINDOW | full)?;
        level(a, &mut c, null, with_device)?;
        level(a, &mut c, hwnd, with_device | DDSCL_SETDEVICEWINDOW)?;
        // 8: the device window made.
        level(a, &mut c, hwnd, with_device)?;
        let find = [Arg::At(DEVICE_CLASS), Arg::At(DEVICE_CLASS)];
        // 9 to 15: the device window, its owner and styles, and the
        // foreground and active windows.
        c.api(a, l, C_FIND_WINDOW, &find)?;
        a.mov(dword_ptr(l.at(SOURCE)), eax)?;
        let device = Arg::Val(SOURCE);
        c.api(a, l, C_GET_WINDOW, &[device, Arg::I(GW_OWNER)])?;
        c.api(a, l, C_GET_WINDOW_LONG, &[device, Arg::I(GWL_STYLE)])?;
        c.api(a, l, C_GET_WINDOW_LONG, &[device, Arg::I(GWL_EXSTYLE)])?;
        c.api(a, l, C_GET_WINDOW_RECT, &[device, Arg::At(RECT)])?;
        c.api(a, l, C_GET_FOREGROUND_WINDOW, &[])?;
        c.api(a, l, C_GET_ACTIVE_WINDOW, &[])?;
        // 16 to 18: set again, then left, which takes the device window.
        level(a, &mut c, hwnd, with_device)?;
        level(a, &mut c, hwnd, DDSCL_NORMAL)?;
        c.api(a, l, C_FIND_WINDOW, &find)?;
        // 19 to 23: the focus window first, a device window refused with
        // DDSCL_SETDEVICEWINDOW and then made, and it goes with the object.
        level(a, &mut c, hwnd, DDSCL_SETFOCUSWINDOW)?;
        let both = DDSCL_CREATEDEVICEWINDOW | DDSCL_SETDEVICEWINDOW | full;
        level(a, &mut c, null, both)?;
        level(a, &mut c, null, DDSCL_CREATEDEVICEWINDOW | full)?;
        c.api(a, l, C_FIND_WINDOW, &find)?;
        c.com(a, l, DD, DD_RELEASE, &[])?;
        // 24.
        c.api(a, l, C_FIND_WINDOW, &find)?;
        finish(a, l)
    })
}

/// On Windows 98 SE, DDSCL_SETFOCUSWINDOW goes alone or with
/// DDSCL_CREATEDEVICEWINDOW in exclusive full-screen mode, and
/// DDSCL_CREATEDEVICEWINDOW without it needs a NULL window and a focus
/// window set before. The device window covers the screen, is topmost,
/// shown and owned by the focus window, which keeps the foreground and
/// the activation. It goes when the object leaves exclusive mode, and
/// when the object goes in it.
#[test]
fn create_device_window_makes_an_owned_topmost_window() {
    const DDERR_INVALIDPARAMS: u32 = 0x8007_0057;
    const DDERR_HWNDALREADYSET: u32 = 0x8876_023B;
    const DDERR_NOHWND: u32 = 0x8876_0239;
    const DDERR_NOFOCUSWINDOW: u32 = 0x8876_025A;
    let (program, data) = coop_level_program();
    let mut cpu = machine("coop_level_device", program);
    run_until_done(&mut cpu, data);
    let r = results(&mut cpu, data, 25);
    let hwnd = r[0];
    assert_ne!(hwnd, 0, "CreateWindowExA");
    assert_eq!(r[1], 0, "DirectDrawCreate");
    assert_eq!(r[2], DDERR_INVALIDPARAMS, "focus with DDSCL_NORMAL");
    assert_eq!(r[3], DDERR_INVALIDPARAMS, "focus in exclusive mode");
    assert_eq!(r[4], DDERR_INVALIDPARAMS, "a device window for a window");
    assert_eq!(r[5], DDERR_NOFOCUSWINDOW, "a device window, no focus");
    assert_eq!(r[6], DDERR_NOHWND, "focus and a device window for NULL");
    assert_eq!(r[7], DDERR_INVALIDPARAMS, "with DDSCL_SETDEVICEWINDOW");
    assert_eq!(r[8], 0, "focus and a device window");
    let device = r[9];
    assert!(device != 0 && device != hwnd, "device window {device:X}");
    assert_eq!(r[10], hwnd, "its owner");
    assert_eq!(r[11], 0x9400_0000, "its style");
    assert_eq!(r[12], WS_EX_TOPMOST, "its extended style");
    let rect: Vec<u32> = (0..4).map(|i| peek(&cpu, data + RECT + 4 * i)).collect();
    assert_eq!(rect, [0, 0, 640, 480], "its rectangle");
    assert_eq!(r[14], hwnd, "the foreground window");
    assert_eq!(r[15], hwnd, "the active window");
    assert_eq!(r[16], DDERR_HWNDALREADYSET, "set again");
    assert_eq!(r[17], 0, "DDSCL_NORMAL");
    assert_eq!(r[18], 0, "the device window after DDSCL_NORMAL");
    assert_eq!(r[19], 0, "the focus window alone");
    assert_eq!(r[20], DDERR_INVALIDPARAMS, "for NULL with SETDEVICEWINDOW");
    assert_eq!(r[21], 0, "a device window for NULL");
    assert_ne!(r[22], 0, "the device window made for NULL");
    assert_eq!(r[23], 0, "Release");
    assert_eq!(r[24], 0, "the device window after Release");
}

/// What a program puts in a video memory surface before its first window
/// shows is there as it reads it back, and after the window shows, as on
/// Windows 98 SE, where the desktop has its mode before any program
/// starts (`fixtures/probe-ddraw-before-window/`). The window's showing
/// set the mode and cleared video memory, and the S3 gave FFFFFFFFh
/// before it.
#[test]
fn a_surface_filled_before_the_first_window_shows_keeps_its_pixels() {
    use rust_dos::video::adapter::{Adapter, VideoSetup};
    use rust_dos::video::bios;
    const SHOW_WINDOW: usize = 3;
    const SW_SHOWNORMAL: u32 = 1;
    for (test, adapter) in [("early_svga", Adapter::Svga), ("early_s3", Adapter::S3)] {
        let mut d = data();
        let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
        let caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY;
        desc(&mut d, DESC, flags, caps, 64, 64, 0);
        put32(&mut d, LOCKED, 108);
        let dlls = [USER32, DDRAW, ("USER32.DLL", &["ShowWindow"][..])];
        let (program, data) = program(&dlls, &d, |a, l| {
            let mut c = Calls { next: 0 };
            let mut window = [Arg::I(0); 12];
            window[1] = Arg::At(CLASS);
            window[2] = Arg::At(CLASS);
            window[3] = Arg::I(WS_POPUP);
            (window[6], window[7], window[10]) = (Arg::I(64), Arg::I(64), Arg::I(BASE));
            c.api(a, l, CREATE_WINDOW, &window)?;
            a.mov(dword_ptr(l.at(HWND)), eax)?;
            let create = [Arg::I(0), Arg::At(DD), Arg::I(0)];
            c.api(a, l, DIRECT_DRAW_CREATE, &create)?;
            let level = [Arg::Val(HWND), Arg::I(DDSCL_NORMAL)];
            c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
            let create = [Arg::At(DESC), Arg::At(OFFSCREEN), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
            let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(1), Arg::I(0)];
            c.com(a, l, OFFSCREEN, S_LOCK, &lock)?;
            a.mov(esi, dword_ptr(l.at(LOCKED + 0x24)))?;
            a.mov(dword_ptr(esi), 0x1234_5678)?;
            c.com(a, l, OFFSCREEN, S_UNLOCK, &[Arg::I(0)])?;
            for at in [PIXELS, PIXELS + 4] {
                c.com(a, l, OFFSCREEN, S_LOCK, &lock)?;
                a.mov(esi, dword_ptr(l.at(LOCKED + 0x24)))?;
                a.mov(eax, dword_ptr(esi))?;
                a.mov(dword_ptr(l.at(at)), eax)?;
                c.com(a, l, OFFSCREEN, S_UNLOCK, &[Arg::I(0)])?;
                let show = [Arg::Val(HWND), Arg::I(SW_SHOWNORMAL)];
                c.api(a, l, SHOW_WINDOW, &show)?;
            }
            finish(a, l)
        });
        let mut cpu = machine_made(test, program, |base| {
            let mut cpu = Cpu::new(base);
            let setup = VideoSetup {
                adapter,
                ..Default::default()
            };
            bios::install(&mut cpu.bus, setup);
            cpu
        });
        run_until_done(&mut cpu, data);
        assert_eq!(results(&mut cpu, data, 8)[1..], [0; 7], "{test}");
        let pixels = [PIXELS, PIXELS + 4].map(|at| peek(&cpu, data + at));
        assert_eq!(pixels, [0x1234_5678; 2], "{test}");
    }
}

/// What the main thread of `system_lock_program` holds.
#[derive(Clone, Copy)]
enum Held {
    /// The back buffer, locked with these flags.
    Lock(u32),
    /// The back buffer's DC.
    Dc,
    /// A surface in system memory, locked.
    SystemMemory,
    /// The front buffer, locked with DDLOCK_NOSYSLOCK.
    Front,
    /// The back and the front buffer, locked. The back buffer's Unlock
    /// comes before the main thread lets go.
    Both,
    /// The back buffer, locked again right after its Unlock.
    Again,
}

/// What its second thread calls.
#[derive(Clone, Copy)]
enum Second {
    /// Lock of the front buffer.
    LockFront,
    /// A function of USER32 of no arguments.
    User(&'static str),
}

const DDLOCK_WAIT: u32 = 0x1;
const DDLOCK_NOSYSLOCK: u32 = 0x800;
/// 1 from just before the main thread lets go.
const LETTING_GO: u32 = LAST;
/// The second thread's: 1 and LETTING_GO as its call returned.
const SAW: u32 = FIRST;
/// The result of the main thread's Lock or GetDC.
const TAKEN: u32 = 0x894;
const LOCKED2: u32 = 0x8A0;

/// Full screen with a flip chain: the main thread takes `held`, sleeps
/// for 60 ms and lets go, and a second thread makes its call 20 ms into
/// that.
fn system_lock_program(held: Held, second: Second) -> (Vec<u8>, u32) {
    let mut d = flip_chain_data();
    d.resize(0xA00, 0);
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, LOCKED, 108);
    put32(&mut d, LOCKED2, 108);
    let system = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    desc(&mut d, FX, flags, system, 16, 16, 0);
    let call = match second {
        Second::LockFront => "GetFocus",
        Second::User(name) => name,
    };
    let user32 = ["CreateWindowExA", call];
    let imports: [(&str, &[&str]); 3] = [
        ("USER32.DLL", &user32),
        DDRAW,
        ("KERNEL32.DLL", &["CreateThread", "Sleep"]),
    ];
    const CALL: usize = 1;
    const CREATE: usize = 2;
    const CREATE_THREAD: usize = 4;
    const SLEEP: usize = 5;
    program(&imports, &d, |a, l| {
        let mut after_thread = a.create_label();
        let sleep = |a: &mut CodeAssembler, ms: i32| {
            a.push(ms)?;
            a.call(l.import(SLEEP))
        };
        let com = |a: &mut CodeAssembler, object, method, args: &[Arg]| {
            push(a, l, args)?;
            a.mov(eax, dword_ptr(l.at(object)))?;
            a.push(eax)?;
            a.mov(eax, dword_ptr(eax))?;
            a.call(dword_ptr(eax + 4 * method))
        };
        // `start_flip_chain`, with DirectDrawCreate after two imports.
        let window = [
            Arg::I(0),
            Arg::At(CLASS),
            Arg::At(CLASS),
            Arg::I(WS_POPUP | WS_VISIBLE),
            Arg::I(0),
            Arg::I(0),
            Arg::I(320),
            Arg::I(200),
            Arg::I(0),
            Arg::I(0),
            Arg::I(BASE),
            Arg::I(0),
        ];
        push(a, l, &window)?;
        a.call(l.import(CREATE_WINDOW))?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        push(a, l, &[Arg::I(0), Arg::At(DD), Arg::I(0)])?;
        a.call(l.import(CREATE))?;
        let level = Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        com(a, DD, DD_SET_COOPERATIVE_LEVEL, &[Arg::Val(HWND), level])?;
        let mode = [Arg::I(320), Arg::I(200), Arg::I(8)];
        com(a, DD, DD_SET_DISPLAY_MODE, &mode)?;
        let made = |desc, at| [Arg::At(desc), Arg::At(at), Arg::I(0)];
        com(a, DD, DD_CREATE_SURFACE, &made(DESC, FRONT))?;
        com(a, DD, DD_CREATE_SURFACE, &made(FX, OFFSCREEN))?;
        let back = [Arg::At(CAPS), Arg::At(BACK)];
        com(a, FRONT, S_GET_ATTACHED_SURFACE, &back)?;

        // CreateThread(0, 0, thread, 0, 0, &LINE).
        push(a, l, &[Arg::I(0), Arg::I(0), Arg::At(LINE)])?;
        // The call pushes the address of the thread's code, after it.
        a.call(after_thread)?;
        sleep(a, 20)?;
        match second {
            Second::LockFront => {
                let lock = [Arg::I(0), Arg::At(LOCKED2), Arg::I(DDLOCK_WAIT), Arg::I(0)];
                com(a, FRONT, S_LOCK, &lock)?;
            }
            Second::User(_) => a.call(l.import(CALL))?,
        }
        a.mov(eax, dword_ptr(l.at(LETTING_GO)))?;
        a.inc(eax)?;
        a.mov(dword_ptr(l.at(SAW)), eax)?;
        if let Second::LockFront = second {
            // The main thread's calls would wait for it.
            com(a, FRONT, S_UNLOCK, &[Arg::I(0)])?;
        }
        let mut again = a.create_label();
        a.set_label(&mut again)?;
        sleep(a, 1000)?;
        a.jmp(again)?;
        a.set_label(&mut after_thread)?;
        a.push(0)?;
        a.push(0)?;
        a.call(l.import(CREATE_THREAD))?;

        let lock = |flags| [Arg::I(0), Arg::At(LOCKED), Arg::I(flags), Arg::I(0)];
        match held {
            Held::Lock(flags) => com(a, BACK, S_LOCK, &lock(flags))?,
            Held::Dc => com(a, BACK, S_GET_DC, &[Arg::At(SURFACE_DC)])?,
            Held::SystemMemory => com(a, OFFSCREEN, S_LOCK, &lock(DDLOCK_WAIT))?,
            Held::Front => com(a, FRONT, S_LOCK, &lock(DDLOCK_WAIT | DDLOCK_NOSYSLOCK))?,
            Held::Again => com(a, BACK, S_LOCK, &lock(DDLOCK_WAIT))?,
            Held::Both => {
                com(a, BACK, S_LOCK, &lock(DDLOCK_WAIT))?;
                com(a, FRONT, S_LOCK, &lock(DDLOCK_WAIT))?;
            }
        }
        a.mov(dword_ptr(l.at(TAKEN)), eax)?;
        sleep(a, 60)?;
        if let Held::Both = held {
            com(a, BACK, S_UNLOCK, &[Arg::I(0)])?;
            sleep(a, 20)?;
        }
        a.mov(dword_ptr(l.at(LETTING_GO)), 1)?;
        match held {
            Held::Lock(_) => com(a, BACK, S_UNLOCK, &[Arg::I(0)])?,
            Held::Dc => com(a, BACK, S_RELEASE_DC, &[Arg::Val(SURFACE_DC)])?,
            Held::SystemMemory => com(a, OFFSCREEN, S_UNLOCK, &[Arg::I(0)])?,
            Held::Front | Held::Both => com(a, FRONT, S_UNLOCK, &[Arg::I(0)])?,
            Held::Again => {
                com(a, BACK, S_UNLOCK, &[Arg::I(0)])?;
                com(a, BACK, S_LOCK, &lock(DDLOCK_WAIT))?;
                a.mov(dword_ptr(l.at(LETTING_GO)), 2)?;
                sleep(a, 20)?;
                com(a, BACK, S_UNLOCK, &[Arg::I(0)])?;
            }
        }
        sleep(a, 20)?;
        finish(a, l)
    })
}

/// Whether the second thread's call returned only once the main thread
/// let go.
fn second_waits(test: &str, held: Held, second: Second) -> bool {
    let (program, data) = system_lock_program(held, second);
    let mut cpu = machine(test, program);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + TAKEN), 0, "{test}");
    match peek(&cpu, data + SAW) {
        1 => false,
        2 => true,
        n => panic!("{test}: {n}"),
    }
}

/// While a surface in video memory is locked, or its DC is out, another
/// thread's calls that need the system's lock wait, as Windows 98 SE's do
/// (fixtures/probe-ddraw-system-lock). Ancient Evil's pointer, which a
/// timer's thread draws on the front buffer, moved the frame's drawing
/// there.
#[test]
fn another_threads_calls_wait_while_a_surface_is_locked() {
    let locked = Held::Lock(DDLOCK_WAIT);
    let focus = Second::User("GetFocus");
    assert!(second_waits("lock_front", locked, Second::LockFront));
    assert!(second_waits("lock_focus", locked, focus));
    assert!(second_waits("dc_front", Held::Dc, Second::LockFront));
    assert!(second_waits("dc_focus", Held::Dc, focus));
    // DDLOCK_NOSYSLOCK changes nothing for the primary surface.
    assert!(second_waits("nosyslock_front", Held::Front, focus));
    // The first of two Unlocks doesn't free the lock.
    assert!(second_waits("two_focus", Held::Both, focus));
    // A waiting thread gets in between two holds.
    assert!(second_waits("again_focus", Held::Again, focus));
}

/// The call that the main thread of `waits_for_the_display_program` is in,
/// from 1, or 0. 5 is the loop of WaitForVerticalBlank at its end.
const IN: u32 = 0x8A8;
/// How often that loop still waits.
const LEFT: u32 = 0x8AC;

/// The main thread waits in WaitForVerticalBlank, Flip, Lock and GetDC, the
/// last three for a flip made at a frame's start, and at last in 20 calls
/// of WaitForVerticalBlank with nothing between. Another counts its calls of
/// DirectDraw in WORKER without end.
fn waits_for_the_display_program() -> (Vec<u8>, u32) {
    const CREATE_THREAD: usize = 3;
    let kernel32: (&str, &[&str]) = ("KERNEL32.dll", &["CreateThread"]);
    let mut d = flip_chain_data();
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, LOCKED, 108);
    program(&[USER32, DDRAW, kernel32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        let get_back = [Arg::At(CAPS), Arg::At(BACK)];
        c.com(a, l, FRONT, S_GET_ATTACHED_SURFACE, &get_back)?;
        start_worker_after(a, l, CREATE_THREAD, |a| {
            let mut again = a.create_label();
            a.set_label(&mut again)?;
            // These flags are none: it fails at once.
            c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &[Arg::I(3), Arg::I(0)])?;
            a.inc(dword_ptr(l.at(WORKER)))?;
            a.jmp(again)
        })?;
        let frame = [Arg::I(DDWAITVB_BLOCKEND), Arg::I(0)];
        let flip = [Arg::I(0), Arg::I(DDFLIP_WAIT)];
        let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(DDLOCK_WAIT), Arg::I(0)];
        let dc = [Arg::At(SURFACE_DC)];
        for (i, (object, method, args)) in [
            (DD, DD_WAIT_FOR_VERTICAL_BLANK, &frame[..]),
            (FRONT, S_FLIP, &flip[..]),
            (BACK, S_LOCK, &lock[..]),
            (BACK, S_GET_DC, &dc[..]),
        ]
        .into_iter()
        .enumerate()
        {
            c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &frame)?;
            if i > 0 {
                c.com(a, l, FRONT, S_FLIP, &flip)?;
            }
            a.mov(dword_ptr(l.at(IN)), i as u32 + 1)?;
            c.com(a, l, object, method, args)?;
            a.mov(dword_ptr(l.at(IN)), 0)?;
            match method {
                S_LOCK => c.com(a, l, BACK, S_UNLOCK, &[Arg::I(0)])?,
                S_GET_DC => c.com(a, l, BACK, S_RELEASE_DC, &[Arg::Val(SURFACE_DC)])?,
                _ => {}
            }
        }
        a.mov(dword_ptr(l.at(LEFT)), 20)?;
        a.mov(dword_ptr(l.at(IN)), 5)?;
        let mut again = a.create_label();
        a.set_label(&mut again)?;
        c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &frame)?;
        a.dec(dword_ptr(l.at(LEFT)))?;
        a.jnz(again)?;
        finish(a, l)
    })
}

/// A thread that waits for the display in WaitForVerticalBlank, Flip, Lock
/// or GetDC holds the system's lock: another's calls of DirectDraw stop
/// until the wait ends (`flipwait.c` in fixtures/probe-ddraw-system-lock).
/// It gets one in between two such waits, which is our choice, after what
/// an Unlock does.
#[test]
fn a_wait_for_the_display_holds_the_systems_lock() {
    let (program, data) = waits_for_the_display_program();
    let mut cpu = machine_with_card("holds_in_wait", program, FlipCard::Voodoo3);
    // The longest time without a call of the second thread, in each wait.
    let mut longest = [0; 6];
    let mut before_loop = None;
    let (mut seen, mut since) = ((0, 0), 0);
    for _ in 0..400_000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 200);
        run_batch(&mut cpu, &mut NoHook, false);
        if cpu.cr0 & 0x8000_0001 != 0x8000_0001 {
            continue;
        }
        let now = cpu.bus.clock.now_micros();
        let inside = peek(&cpu, data + IN);
        let calls = peek(&cpu, data + WORKER);
        if inside == 5 {
            before_loop.get_or_insert(calls);
        }
        if (inside, calls) != seen {
            (seen, since) = ((inside, calls), now);
        }
        let quiet = &mut longest[inside as usize];
        *quiet = (*quiet).max(now - since);
        if peek(&cpu, data + DONE) == 1 {
            assert!(calls > 0, "the second thread runs");
            let between = calls - before_loop.expect("the loop ran");
            assert!(between >= 15, "{between} calls between 20 waits");
            // The second thread's turn can take the first part of the frame.
            let frame = longest[1..5].iter().all(|&us| us > 4_000);
            assert!(frame, "{longest:?} us");
            return;
        }
    }
    panic!("the main thread didn't get through: {longest:?} us");
}

/// Whether the second thread of `turns_at_the_systems_lock` has its surface
/// locked.
const INSIDE: u32 = 0x8A8;
/// How often the first thread's call returned in that time.
const TOGETHER: u32 = 0x8B4;

/// A thread that waited for a call of WaitForVerticalBlank to end, and then
/// locks a surface, has the system's lock until its Unlock: the first
/// thread's next call waits that long.
#[test]
fn turns_at_the_systems_lock() {
    const CREATE_THREAD: usize = 3;
    let kernel32: (&str, &[&str]) = ("KERNEL32.dll", &["CreateThread"]);
    let mut d = flip_chain_data();
    put32(&mut d, CAPS, DDSCAPS_BACKBUFFER);
    put32(&mut d, LOCKED, 108);
    let (program, data) = program(&[USER32, DDRAW, kernel32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start_flip_chain(a, l, &mut c)?;
        let get_back = [Arg::At(CAPS), Arg::At(BACK)];
        c.com(a, l, FRONT, S_GET_ATTACHED_SURFACE, &get_back)?;
        start_worker_after(a, l, CREATE_THREAD, |a| {
            let lock = [Arg::I(0), Arg::At(LOCKED), Arg::I(DDLOCK_WAIT), Arg::I(0)];
            let mut again = a.create_label();
            a.set_label(&mut again)?;
            c.com(a, l, BACK, S_LOCK, &lock)?;
            a.mov(dword_ptr(l.at(INSIDE)), 1)?;
            a.inc(dword_ptr(l.at(WORKER)))?;
            // Longer than the first thread's turn.
            a.mov(ecx, 400_000)?;
            let mut busy = a.create_label();
            a.set_label(&mut busy)?;
            a.dec(ecx)?;
            a.jnz(busy)?;
            a.mov(dword_ptr(l.at(INSIDE)), 0)?;
            c.com(a, l, BACK, S_UNLOCK, &[Arg::I(0)])?;
            a.jmp(again)
        })?;
        a.mov(dword_ptr(l.at(LEFT)), 20)?;
        let mut again = a.create_label();
        a.set_label(&mut again)?;
        let frame = [Arg::I(DDWAITVB_BLOCKEND), Arg::I(0)];
        c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &frame)?;
        // Twice: these flags are none, and it fails at once.
        for _ in 0..2 {
            c.com(a, l, DD, DD_WAIT_FOR_VERTICAL_BLANK, &[Arg::I(3), Arg::I(0)])?;
            a.mov(eax, dword_ptr(l.at(INSIDE)))?;
            a.add(dword_ptr(l.at(TOGETHER)), eax)?;
        }
        a.dec(dword_ptr(l.at(LEFT)))?;
        a.jnz(again)?;
        finish(a, l)
    });
    let mut cpu = machine_with_card("lock_turns", program, FlipCard::Voodoo3);
    for _ in 0..400_000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 200);
        run_batch(&mut cpu, &mut NoHook, false);
        if cpu.cr0 & 0x8000_0001 == 0x8000_0001 && peek(&cpu, data + DONE) == 1 {
            let holds = peek(&cpu, data + WORKER);
            assert!(holds >= 10, "{holds} holds of the second thread");
            let together = peek(&cpu, data + TOGETHER);
            // A thread can lose its turn between the call and the look.
            assert!(together <= 2, "{together} calls returned in a hold");
            return;
        }
    }
    panic!("the first thread didn't get through");
}

#[test]
fn another_threads_calls_go_on_without_the_systems_lock() {
    let focus = Second::User("GetFocus");
    let no_lock = Held::Lock(DDLOCK_WAIT | DDLOCK_NOSYSLOCK);
    assert!(!second_waits("nosyslock_focus", no_lock, focus));
    assert!(!second_waits("sysmem_focus", Held::SystemMemory, focus));
    assert!(!second_waits("sysmem_front", Held::SystemMemory, Second::LockFront));
    // A function that doesn't take it.
    let time = Second::User("GetMessageTime");
    assert!(!second_waits("lock_time", Held::Lock(DDLOCK_WAIT), time));
}
