//! The built-in Windows' Direct3D (in DDRAW.DLL): Win32 programs that
//! make a device on the Voodoo3's HAL in a 16-bit mode, or on the 3dfx
//! device of a Voodoo Graphics or Voodoo2 add-on card, put vertices
//! through its transform and lighting, and draw with vertex buffers,
//! DrawPrimitive and execute buffers: flat, gouraud shaded, textured,
//! depth tested, blended and fogged, the pixels read back with Lock.
//! The programs are PE files made with rust-dos-pe's builder, their
//! code assembled with iced, as in win32_ddraw_tests.rs. Each leaves its
//! results in its data and spins, and the test looks at them while the
//! program is still there.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, run_batch};
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::voodoo::Board;
use rust_dos_pe::{self as pe, Builder, Imp};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const BASE: u32 = 0x40_0000;

/// Where a test program's data and imports are, for its code.
pub(super) struct Layout {
    data: u32,
    iat: Vec<u32>,
}

impl Layout {
    /// The address of byte `offset` of the data.
    pub(super) fn at(&self, offset: u32) -> u64 {
        (self.data + offset) as u64
    }

    /// The import address table slot of the function `index`.
    pub(super) fn import(&self, index: usize) -> AsmMemoryOperand {
        dword_ptr(self.iat[index] as u64)
    }
}

/// A program importing `imports`, with `data` and the code `f` makes,
/// and where its data is.
pub(super) fn program(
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

/// A machine with a Voodoo3 as its display adapter, the built-in
/// Windows on and `program` loaded from the shell as T.EXE.
pub(super) fn machine(test: &str, program: Vec<u8>) -> Box<Cpu> {
    machine_with(test, None, program)
}

/// A machine with a Voodoo3 or Banshee as its display adapter, or its
/// usual adapter with an add-on 3dfx card.
pub(super) fn machine_with(test: &str, card: Option<Board>, program: Vec<u8>) -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_d3d").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    let adapter = match card.unwrap_or(Board::Voodoo3) {
        Board::Voodoo3 => Some(Adapter::Voodoo3),
        Board::Banshee => Some(Adapter::Banshee),
        _ => None,
    };
    if let Some(adapter) = adapter {
        let setup = VideoSetup {
            adapter,
            mono_monitor: false,
        };
        rust_dos::video::bios::install(&mut cpu.bus, setup);
    }
    cpu.bus
        .configure_voodoo(Some(card.unwrap_or(Board::Voodoo3)));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

/// A machine with a ToadForce as its display adapter, the built-in
/// Windows on and `program` loaded from the shell as T.EXE.
pub(super) fn machine_toadforce(test: &str, program: Vec<u8>) -> Box<Cpu> {
    machine_toadforce_on(test, program, Default::default())
}

/// `machine_toadforce`, with the built-in Windows being `version`.
pub(super) fn machine_toadforce_on(
    test: &str,
    program: Vec<u8>,
    version: rust_dos::config::WindowsVersion,
) -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_d3d").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    let setup = VideoSetup {
        adapter: Adapter::ToadForce,
        mono_monitor: false,
    };
    rust_dos::video::bios::install(&mut cpu.bus, setup);
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.version = version;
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
pub(super) fn peek(cpu: &Cpu, lin: u32) -> u32 {
    let pde = cpu
        .bus
        .read_32((cpu.cr3 & !0xFFF) as usize + 4 * (lin >> 22) as usize);
    assert!(pde & 1 != 0, "no page table for {lin:X}");
    let pte = cpu
        .bus
        .read_32((pde & !0xFFF) as usize + 4 * ((lin >> 12) & 0x3FF) as usize);
    assert!(pte & 1 != 0, "no page at {lin:X}");
    cpu.bus
        .read_32((pte & !0xFFF) as usize + (lin & 0xFFF) as usize)
}

pub(super) fn peek_f32(cpu: &Cpu, lin: u32) -> f32 {
    f32::from_bits(peek(cpu, lin))
}

/// Run the program until it says it is done (DONE in its data), with
/// its results there.
pub(super) fn run_until_done(cpu: &mut Cpu, data: u32) {
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(cpu, &mut NoHook, false);
        // The program's memory is there while its code runs, with paging.
        let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
        if paged && peek(cpu, data + DONE) == 1 {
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
const D3D: u32 = 0x08;
const TARGET: u32 = 0x0C;
const DEVICE: u32 = 0x10;
const SOURCE: u32 = 0x14;
const DEST: u32 = 0x18;
const LOCKED: u32 = 0x1C;
const VIEWPORT: u32 = 0x20;
const DEVICE1: u32 = 0x24;
const BUFFER: u32 = 0x28;
/// The HRESULTs of the calls, in order, and how many calls a scene
/// made.
pub(super) const RESULTS: u32 = 0x1000;
pub(super) const DONE: u32 = 0xF0;
const CALLS: u32 = 0xF4;
const CLASS: u32 = 0x100;
const IID_DD7: u32 = 0x110;
const IID_D3D7: u32 = 0x120;
const IID_HAL: u32 = 0x130;
const IID_D3D2: u32 = 0x140;
const IID_DEVICE1: u32 = 0x150;
const IID_D3D3: u32 = 0x160;
/// The 3dfx device's GUID, and the DDSCAPS2 of a back buffer.
const CARD_GUID: u32 = 0x170;
const BACK_CAPS: u32 = 0x180;
const DESC: u32 = 0x200;
const VB_DESC: u32 = 0x280;
const VIEW: u32 = 0x2A0;
const LIGHT: u32 = 0x300;
const MATERIAL: u32 = 0x380;
const STATS: u32 = 0x3E0;
const VERTICES: u32 = 0x400;
const EB_DESC: u32 = 0x500;
const EXECUTE_DATA: u32 = 0x520;
/// The 64x64 pixels a scene's target has at its top left, copied there
/// by the program.
const PIXELS: u32 = 0x2000;
const DATA_SIZE: usize = 0x6000;

/// The data the programs start with: the window class's name and the
/// interface IDs.
fn data() -> Vec<u8> {
    let mut data = vec![0u8; DATA_SIZE];
    put(&mut data, CLASS, b"Static\0");
    guid(
        &mut data,
        IID_DD7,
        0x15E6_5EC0,
        0x3B9C,
        0x11D2,
        [0xB9, 0x2F, 0x00, 0x60, 0x97, 0x97, 0xEA, 0x5B],
    );
    guid(
        &mut data,
        IID_D3D7,
        0xF504_9E77,
        0x4861,
        0x11D2,
        [0xA4, 0x07, 0x00, 0xA0, 0xC9, 0x06, 0x29, 0xA8],
    );
    guid(
        &mut data,
        IID_HAL,
        0x84E6_3DE0,
        0x46AA,
        0x11CF,
        [0x81, 0x6F, 0x00, 0x00, 0xC0, 0x20, 0x15, 0x6E],
    );
    guid(
        &mut data,
        IID_D3D2,
        0x6AAE_1EC1,
        0x662A,
        0x11D0,
        [0x88, 0x9D, 0x00, 0xAA, 0x00, 0xBB, 0xB7, 0x6A],
    );
    guid(
        &mut data,
        IID_DEVICE1,
        0x6410_8800,
        0x957D,
        0x11D0,
        [0x89, 0xAB, 0x00, 0xA0, 0xC9, 0x05, 0x41, 0x29],
    );
    guid(
        &mut data,
        IID_D3D3,
        0xBB22_3240,
        0xE72B,
        0x11D0,
        [0xA9, 0xB4, 0x00, 0xAA, 0x00, 0xC0, 0x99, 0x3E],
    );
    data
}

pub(super) fn put(data: &mut [u8], offset: u32, bytes: &[u8]) {
    data[offset as usize..offset as usize + bytes.len()].copy_from_slice(bytes);
}

pub(super) fn put32(data: &mut [u8], offset: u32, value: u32) {
    put(data, offset, &value.to_le_bytes());
}

pub(super) fn put_f32s(data: &mut [u8], offset: u32, values: &[f32]) {
    for (i, v) in values.iter().enumerate() {
        put32(data, offset + 4 * i as u32, v.to_bits());
    }
}

fn guid(data: &mut [u8], offset: u32, d1: u32, d2: u16, d3: u16, d4: [u8; 8]) {
    put32(data, offset, d1);
    put(data, offset + 4, &d2.to_le_bytes());
    put(data, offset + 6, &d3.to_le_bytes());
    put(data, offset + 8, &d4);
}

/// An argument a program passes.
#[derive(Clone, Copy)]
pub(super) enum Arg {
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
pub(super) struct Calls {
    pub(super) next: u32,
}

impl Calls {
    fn keep(&mut self, a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
        a.mov(dword_ptr(l.at(RESULTS + 4 * self.next)), eax)?;
        self.next += 1;
        Ok(())
    }

    /// Call the import `index` with `args`.
    pub(super) fn api(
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
    pub(super) fn com(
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

/// Copy `len` bytes of the data at `from` to where the pointer at data
/// offset `to` points.
pub(super) fn copy(
    a: &mut CodeAssembler,
    l: &Layout,
    from: u32,
    to: u32,
    len: u32,
) -> Result<(), IcedError> {
    a.mov(edi, dword_ptr(l.at(to)))?;
    a.mov(esi, l.at(from) as u32)?;
    a.mov(ecx, len)?;
    a.cld()?;
    a.rep().movsb()
}

/// The end of a program: DONE set, and it spins, its memory there to
/// look at.
pub(super) fn finish(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    a.mov(dword_ptr(l.at(DONE)), 1)?;
    let mut again = a.create_label();
    a.set_label(&mut again)?;
    a.jmp(again)
}

/// The results of the first `n` calls, read from the program's data.
pub(super) fn results(cpu: &Cpu, data: u32, n: u32) -> Vec<u32> {
    (0..n).map(|i| peek(cpu, data + RESULTS + 4 * i)).collect()
}

// Methods' places in their vtables.
const QUERY_INTERFACE: u32 = 0;
const DD_CREATE_SURFACE: u32 = 6;
const DD_SET_COOPERATIVE_LEVEL: u32 = 20;
const DD_SET_DISPLAY_MODE: u32 = 21;
const D3D2_CREATE_VIEWPORT: u32 = 6;
const D3D2_CREATE_DEVICE: u32 = 8;
const D3D7_CREATE_DEVICE: u32 = 4;
const D3D7_CREATE_VERTEX_BUFFER: u32 = 5;
const DEV1_CREATE_EXECUTE_BUFFER: u32 = 6;
const DEV1_EXECUTE: u32 = 8;
const DEV2_GET_STATS: u32 = 5;
const DEV2_ADD_VIEWPORT: u32 = 6;
const DEV2_BEGIN_SCENE: u32 = 10;
const DEV2_END_SCENE: u32 = 11;
const DEV2_SET_CURRENT_VIEWPORT: u32 = 13;
const DEV2_SET_RENDER_STATE: u32 = 23;
const DEV2_SET_LIGHT_STATE: u32 = 25;
const DEV2_SET_TRANSFORM: u32 = 26;
const DEV2_DRAW_PRIMITIVE: u32 = 29;
const DEV7_BEGIN_SCENE: u32 = 5;
const DEV7_END_SCENE: u32 = 6;
const DEV7_SET_VIEWPORT: u32 = 13;
const DEV7_SET_MATERIAL: u32 = 16;
const DEV7_SET_LIGHT: u32 = 18;
const DEV7_DRAW_PRIMITIVE_VB: u32 = 31;
const DEV7_LIGHT_ENABLE: u32 = 44;
const VP2_SET_VIEWPORT2: u32 = 17;
const EB_LOCK: u32 = 4;
const EB_UNLOCK: u32 = 5;
const EB_SET_EXECUTE_DATA: u32 = 6;
const EB_GET_EXECUTE_DATA: u32 = 7;
const VB_LOCK: u32 = 3;
const VB_UNLOCK: u32 = 4;
const VB_PROCESS_VERTICES: u32 = 5;

const DDSD_CAPS: u32 = 0x1;
const DDSD_HEIGHT: u32 = 0x2;
const DDSD_WIDTH: u32 = 0x4;
const DDSCAPS_OFFSCREENPLAIN: u32 = 0x40;
const DDSCAPS_3DDEVICE: u32 = 0x2000;
const DDSCL_FULLSCREEN: u32 = 0x1;
const DDSCL_EXCLUSIVE: u32 = 0x10;
const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const D3DFVF_XYZ: u32 = 0x2;
const D3DFVF_XYZRHW: u32 = 0x4;
const D3DFVF_NORMAL: u32 = 0x10;
const D3DFVF_DIFFUSE: u32 = 0x40;
const D3DFVF_SPECULAR: u32 = 0x80;
/// D3DFVF_LVERTEX: XYZ, a reserved word, DIFFUSE, SPECULAR and TEX1.
const LVERTEX_FVF: u32 = 0x1E2;
const D3DVOP_TRANSFORM: u32 = 0x1;
const D3DVOP_LIGHT: u32 = 0x400;
const D3DPT_POINTLIST: u32 = 1;
const D3DPT_LINELIST: u32 = 2;
const D3DPT_TRIANGLELIST: u32 = 4;
const D3DVT_TLVERTEX: u32 = 3;

const USER32: (&str, &[&str]) = ("USER32.DLL", &["CreateWindowExA"]);
const DDRAW: (&str, &[&str]) = ("DDRAW.DLL", &["DirectDrawCreate", "DirectDrawCreateEx"]);
const CREATE_WINDOW: usize = 0;
const DIRECT_DRAW_CREATE: usize = 1;
const DIRECT_DRAW_CREATE_EX: usize = 2;

/// A DDSURFACEDESC (or, `size` 124, DDSURFACEDESC2) at `offset` of an
/// off-screen surface to draw into, `w` x `h`.
fn target_desc(data: &mut [u8], offset: u32, size: u32, w: u32, h: u32) {
    put32(data, offset, size);
    put32(data, offset + 0x04, DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT);
    put32(data, offset + 0x08, h);
    put32(data, offset + 0x0C, w);
    put32(
        data,
        offset + 0x68,
        DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE,
    );
}

/// Make a window, the DirectDraw object (with DirectDrawCreateEx for
/// IDirectDraw7 when `ex`; the 3dfx device's, with the GUID at
/// CARD_GUID, when `card`), and a 640x480 16-bit mode in full screen.
fn start(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    ex: bool,
    card: bool,
) -> Result<(), IcedError> {
    start_in(a, l, c, ex, card, 16)
}

/// The same, with a mode of `bpp` bits a pixel.
fn start_in(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    ex: bool,
    card: bool,
    bpp: u32,
) -> Result<(), IcedError> {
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
    a.mov(dword_ptr(l.at(HWND)), eax)?;
    if ex {
        c.api(
            a,
            l,
            DIRECT_DRAW_CREATE_EX,
            &[
                Arg::I(if card { l.at(CARD_GUID) as u32 } else { 0 }),
                Arg::At(DD),
                Arg::At(IID_DD7),
                Arg::I(0),
            ],
        )?;
    } else {
        c.api(
            a,
            l,
            DIRECT_DRAW_CREATE,
            &[Arg::I(0), Arg::At(DD), Arg::I(0)],
        )?;
    }
    c.com(
        a,
        l,
        DD,
        DD_SET_COOPERATIVE_LEVEL,
        &[Arg::Val(HWND), Arg::I(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)],
    )?;
    let mode = [Arg::I(640), Arg::I(480), Arg::I(bpp), Arg::I(0), Arg::I(0)];
    let args = if ex { &mode[..] } else { &mode[..3] };
    c.com(a, l, DD, DD_SET_DISPLAY_MODE, args)
}

// The Trio64 run in fixtures/probe-d3d-surface-device shows
// E_NOINTERFACE rather than E_OUTOFMEMORY on the primary adapter.
#[test]
fn a_surface_on_an_adapter_without_a_hal_clears_the_failed_query() {
    let mut d = data();
    target_desc(&mut d, DESC, 108, 64, 64);
    put32(&mut d, DEVICE1, 1);
    let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, false, false)?;
        let args = [Arg::At(DESC), Arg::At(TARGET), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        let args = [Arg::At(IID_HAL), Arg::At(DEVICE1)];
        c.com(a, l, TARGET, QUERY_INTERFACE, &args)?;
        finish(a, l)
    });
    // The Voodoo2 is an add-on. DirectDrawCreate here asks for
    // the primary display, which has no HAL.
    let mut cpu = machine_with("surface_no_hal", Some(Board::Voodoo2), exe);
    run_until_done(&mut cpu, data);
    assert_eq!(&results(&cpu, data, 6)[4..], &[0, 0x8000_4002]);
    assert_eq!(peek(&cpu, data + DEVICE1), 0);
}

// On Windows 98 SE the HAL device queried on Surface1 shares its
// count and cannot be upgraded to Device2 (#4465). See
// fixtures/probe-d3d-surface-device.
#[test]
fn a_surface_device_counts_on_the_surface_and_refuses_device2() {
    const IID_DEVICE2: u32 = 0x190;
    let mut d = data();
    put32(&mut d, DEVICE, 1);
    guid(
        &mut d,
        IID_DEVICE2,
        0x9328_1501,
        0x8CF8,
        0x11D0,
        [0x89, 0xAB, 0x00, 0xA0, 0xC9, 0x05, 0x41, 0x29],
    );
    target_desc(&mut d, DESC, 108, 64, 64);
    let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, false, false)?;
        let args = [Arg::At(DESC), Arg::At(TARGET), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        let args = [Arg::At(IID_HAL), Arg::At(DEVICE1)];
        c.com(a, l, TARGET, QUERY_INTERFACE, &args)?;
        let args = [Arg::At(IID_DEVICE2), Arg::At(DEVICE)];
        c.com(a, l, DEVICE1, QUERY_INTERFACE, &args)?;
        c.com(a, l, DEVICE1, 1, &[])?;
        c.com(a, l, TARGET, 2, &[])?;
        c.com(a, l, DEVICE1, 2, &[])?;
        c.com(a, l, DEVICE1, 2, &[])?;
        finish(a, l)
    });
    let mut cpu = machine("surface_device", exe);
    run_until_done(&mut cpu, data);
    assert_eq!(&results(&cpu, data, 11)[4..], &[0, 0, 0x8007_0057, 3, 2, 1, 0]);
    assert_eq!(peek(&cpu, data + DEVICE), 0);
}

/// Direct3D 7: a device on a 64x64 surface, three vertices with normals
/// put through the transform and a directional light by
/// ProcessVertices into a buffer of screen vertices, which DrawPrimitiveVB
/// draws.
fn process_program() -> (Vec<u8>, u32) {
    let mut d = data();
    target_desc(&mut d, DESC, 124, 64, 64);
    // D3DVERTEXBUFFERDESC: the source's and the destination's.
    put32(&mut d, VB_DESC, 16);
    put32(&mut d, VB_DESC + 8, D3DFVF_XYZ | D3DFVF_NORMAL);
    put32(&mut d, VB_DESC + 12, 3);
    put32(&mut d, VB_DESC + 16, 16);
    put32(&mut d, VB_DESC + 24, D3DFVF_XYZRHW | D3DFVF_DIFFUSE);
    put32(&mut d, VB_DESC + 28, 3);
    // D3DVIEWPORT7: all of the surface, depths 0 to 1.
    put32(&mut d, VIEW + 8, 64);
    put32(&mut d, VIEW + 12, 64);
    put_f32s(&mut d, VIEW + 16, &[0.0, 1.0]);
    // D3DLIGHT7: directional, white, shining along +z.
    put32(&mut d, LIGHT, 3);
    put_f32s(&mut d, LIGHT + 4, &[1.0, 1.0, 1.0, 1.0]);
    put_f32s(&mut d, LIGHT + 64, &[0.0, 0.0, 1.0]);
    // D3DMATERIAL7: its diffuse color.
    put_f32s(&mut d, MATERIAL, &[1.0, 0.5, 0.25, 1.0]);
    // The vertices: positions, and normals facing the light.
    put_f32s(
        &mut d,
        VERTICES,
        &[
            0.0, 0.0, 0.5, 0.0, 0.0, -1.0, //
            1.0, 1.0, 0.0, 0.0, 0.0, -1.0, //
            -0.5, -0.5, 1.0, 0.0, 0.0, -1.0,
        ],
    );
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, true, false)?;
        c.com(
            a,
            l,
            DD,
            QUERY_INTERFACE,
            &[Arg::At(IID_D3D7), Arg::At(D3D)],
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
            D3D,
            D3D7_CREATE_DEVICE,
            &[Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE)],
        )?;
        c.com(
            a,
            l,
            D3D,
            D3D7_CREATE_VERTEX_BUFFER,
            &[Arg::At(VB_DESC), Arg::At(SOURCE), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            D3D,
            D3D7_CREATE_VERTEX_BUFFER,
            &[Arg::At(VB_DESC + 16), Arg::At(DEST), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            SOURCE,
            VB_LOCK,
            &[Arg::I(0), Arg::At(LOCKED), Arg::I(0)],
        )?;
        copy(a, l, VERTICES, LOCKED, 72)?;
        c.com(a, l, SOURCE, VB_UNLOCK, &[])?;
        c.com(a, l, DEVICE, DEV7_SET_VIEWPORT, &[Arg::At(VIEW)])?;
        c.com(a, l, DEVICE, DEV7_SET_LIGHT, &[Arg::I(0), Arg::At(LIGHT)])?;
        c.com(a, l, DEVICE, DEV7_LIGHT_ENABLE, &[Arg::I(0), Arg::I(1)])?;
        c.com(a, l, DEVICE, DEV7_SET_MATERIAL, &[Arg::At(MATERIAL)])?;
        c.com(
            a,
            l,
            DEST,
            VB_PROCESS_VERTICES,
            &[
                Arg::I(D3DVOP_TRANSFORM | D3DVOP_LIGHT),
                Arg::I(0),
                Arg::I(3),
                Arg::Val(SOURCE),
                Arg::I(0),
                Arg::Val(DEVICE),
                Arg::I(0),
            ],
        )?;
        c.com(a, l, DEVICE, DEV7_BEGIN_SCENE, &[])?;
        c.com(
            a,
            l,
            DEVICE,
            DEV7_DRAW_PRIMITIVE_VB,
            &[
                Arg::I(D3DPT_TRIANGLELIST),
                Arg::Val(DEST),
                Arg::I(0),
                Arg::I(3),
                Arg::I(0),
            ],
        )?;
        c.com(a, l, DEVICE, DEV7_END_SCENE, &[])?;
        c.com(
            a,
            l,
            DEST,
            VB_LOCK,
            &[Arg::I(0), Arg::At(LOCKED), Arg::I(0)],
        )?;
        finish(a, l)
    })
}

#[test]
fn process_vertices_transforms_and_lights_into_screen_vertices() {
    let (exe, data) = process_program();
    let mut cpu = machine("process", exe);
    run_until_done(&mut cpu, data);
    let r = results(&cpu, data, 20);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    // The screen vertices: x, y, z, rhw and the diffuse color, 20 bytes
    // each.
    let at = peek(&cpu, data + LOCKED);
    let vertex = |i: u32| {
        let v = at + 20 * i;
        (
            [0, 4, 8, 12].map(|o| peek_f32(&cpu, v + o)),
            peek(&cpu, v + 16),
        )
    };
    let expected = [
        [32.0, 32.0, 0.5, 1.0],
        [64.0, 0.0, 0.0, 1.0],
        [16.0, 48.0, 1.0, 1.0],
    ];
    for (i, e) in expected.iter().enumerate() {
        let (position, color) = vertex(i as u32);
        assert_eq!(position, *e, "vertex {i}");
        // The material's diffuse color, all lit: 1, 0.5, 0.25.
        let [b, g, r, alpha] = color.to_le_bytes();
        assert_eq!((alpha, r), (0xFF, 0xFF), "vertex {i}: {color:08X}");
        assert!((0x7F..=0x80).contains(&g), "vertex {i}: {color:08X}");
        assert!((0x3F..=0x40).contains(&b), "vertex {i}: {color:08X}");
    }
}

/// Direct3D 7's ProcessVertices writes the vertex fog's factor as the
/// specular color's alpha, which a draw with fog on takes: vertices 5, 15
/// and 25 deep, through fog from 10 to 20. It does so without lighting and
/// with D3DPV_DONOTCOPYDATA too, and D3DVOP_LIGHT lights with
/// D3DRENDERSTATE_LIGHTING off. The colors are those of Windows 98 SE
/// (fixtures/probe-d3d7-process-vertices, from 1D2), with table fog on
/// too. Flying Heroes' chests and trees were flat shapes in the fog's color
/// without it.
#[test]
fn process_vertices_writes_the_vertex_fog_and_the_lit_specular() {
    const D3DFVF_SPECULAR: u32 = 0x80;
    const FOGENABLE: u32 = 28;
    const SPECULARENABLE: u32 = 29;
    const FOGTABLEMODE: u32 = 35;
    const FOGVERTEXMODE: u32 = 140;
    const LIGHTING: u32 = 137;
    let mut d = data();
    target_desc(&mut d, DESC, 124, 64, 64);
    put32(&mut d, VB_DESC, 16);
    let colors = D3DFVF_DIFFUSE | D3DFVF_SPECULAR;
    put32(&mut d, VB_DESC + 8, D3DFVF_XYZ | D3DFVF_NORMAL | colors);
    put32(&mut d, VB_DESC + 12, 3);
    put32(&mut d, VB_DESC + 16, 16);
    put32(&mut d, VB_DESC + 24, D3DFVF_XYZRHW | colors);
    put32(&mut d, VB_DESC + 28, 18);
    put32(&mut d, VIEW + 8, 64);
    put32(&mut d, VIEW + 12, 64);
    put_f32s(&mut d, VIEW + 16, &[0.0, 1.0]);
    // A directional light along +z, its diffuse and specular white.
    put32(&mut d, LIGHT, 3);
    put_f32s(&mut d, LIGHT + 4, &[1.0; 8]);
    put_f32s(&mut d, LIGHT + 64, &[0.0, 0.0, 1.0]);
    // The material's power. Its colors are the vertices'.
    put_f32s(&mut d, MATERIAL + 64, &[1.0]);
    for (i, deep) in [5.0, 15.0, 25.0].into_iter().enumerate() {
        let at = VERTICES + 32 * i as u32;
        put_f32s(&mut d, at, &[0.0, 0.0, deep, 0.0, 0.0, -1.0]);
        put32(&mut d, at + 24, 0x8040_6020);
        put32(&mut d, at + 28, 0x4010_2030);
    }
    let light = D3DVOP_TRANSFORM | D3DVOP_LIGHT;
    let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, true, false)?;
        let args = [Arg::At(IID_D3D7), Arg::At(D3D)];
        c.com(a, l, DD, QUERY_INTERFACE, &args)?;
        let args = [Arg::At(DESC), Arg::At(TARGET), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        let args = [Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE)];
        c.com(a, l, D3D, D3D7_CREATE_DEVICE, &args)?;
        let args = [Arg::At(VB_DESC), Arg::At(SOURCE), Arg::I(0)];
        c.com(a, l, D3D, D3D7_CREATE_VERTEX_BUFFER, &args)?;
        let args = [Arg::At(VB_DESC + 16), Arg::At(DEST), Arg::I(0)];
        c.com(a, l, D3D, D3D7_CREATE_VERTEX_BUFFER, &args)?;
        let args = [Arg::I(0), Arg::At(LOCKED), Arg::I(0)];
        c.com(a, l, SOURCE, VB_LOCK, &args)?;
        copy(a, l, VERTICES, LOCKED, 96)?;
        c.com(a, l, SOURCE, VB_UNLOCK, &[])?;
        c.com(a, l, DEVICE, DEV7_SET_VIEWPORT, &[Arg::At(VIEW)])?;
        c.com(a, l, DEVICE, DEV7_SET_LIGHT, &[Arg::I(0), Arg::At(LIGHT)])?;
        c.com(a, l, DEVICE, DEV7_LIGHT_ENABLE, &[Arg::I(0), Arg::I(1)])?;
        c.com(a, l, DEVICE, DEV7_SET_MATERIAL, &[Arg::At(MATERIAL)])?;
        // FOGSTART and FOGEND, D3DFOG_LINEAR.
        let states = [(36, 10f32.to_bits()), (37, 20f32.to_bits())];
        for (s, v) in states.into_iter().chain([(FOGVERTEXMODE, 3), (LIGHTING, 0)]) {
            c.com(a, l, DEVICE, DEV7_SET_RENDER_STATE, &[Arg::I(s), Arg::I(v)])?;
        }
        // The fog, the table fog's mode, the operations and
        // D3DPV_DONOTCOPYDATA of each three.
        let cases = [
            (1, 0, D3DVOP_TRANSFORM, 0),
            (1, 0, D3DVOP_TRANSFORM, 1),
            (0, 0, D3DVOP_TRANSFORM, 0),
            (0, 0, light, 1),
            (1, 3, D3DVOP_TRANSFORM, 0),
            (1, 0, 0, 0),
        ];
        for (i, (fog, table, op, flags)) in cases.into_iter().enumerate() {
            let states = [
                (FOGENABLE, fog),
                (FOGTABLEMODE, table),
                (SPECULARENABLE, 1 - fog),
            ];
            for (s, v) in states {
                c.com(a, l, DEVICE, DEV7_SET_RENDER_STATE, &[Arg::I(s), Arg::I(v)])?;
            }
            let args = [
                Arg::I(op),
                Arg::I(3 * i as u32),
                Arg::I(3),
                Arg::Val(SOURCE),
                Arg::I(0),
                Arg::Val(DEVICE),
                Arg::I(flags),
            ];
            c.com(a, l, DEST, VB_PROCESS_VERTICES, &args)?;
        }
        let args = [Arg::I(0), Arg::At(LOCKED), Arg::I(0)];
        c.com(a, l, DEST, VB_LOCK, &args)?;
        a.mov(dword_ptr(l.at(CALLS)), c.next)?;
        finish(a, l)
    });
    let mut cpu = machine("process_fog", exe);
    run_until_done(&mut cpu, data);
    let n = peek(&cpu, data + CALLS);
    let r = results(&cpu, data, n);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    let at = peek(&cpu, data + LOCKED);
    let colors = |case: u32| {
        [0, 1, 2].map(|i| {
            let v = at + 24 * (3 * case + i);
            (peek(&cpu, v + 16), peek(&cpu, v + 20))
        })
    };
    let fogged = [0xFF10_2030, 0x8010_2030, 0x0010_2030];
    assert_eq!(colors(0), fogged.map(|s| (0x8040_6020, s)), "fog");
    assert_eq!(colors(1), fogged.map(|s| (0, s)), "fog, no copy");
    assert_eq!(colors(2), [(0x8040_6020, 0x4010_2030); 3], "no fog");
    assert_eq!(colors(3), [(0x8040_6020, 0x4010_2030); 3], "lit, no copy");
    assert_eq!(colors(4), colors(0), "table fog on too");
    // Without D3DVOP_TRANSFORM the vertices are transformed all the same.
    let words = |case: u32| -> Vec<u32> {
        (0..18).map(|i| peek(&cpu, at + 72 * case + 4 * i)).collect()
    };
    assert_eq!(words(5), words(0), "no operation");
}

/// D3DVBCAPS_DONOTCLIP.
const D3DVBCAPS_DONOTCLIP: u32 = 0x1;
const D3DVOP_CLIP: u32 = 0x4;
const D3DTRANSFORMSTATE_PROJECTION: u32 = 3;
const D3DRENDERSTATE_CULLMODE: u32 = 22;
const D3DCULL_NONE: u32 = 1;
const D3DCULL_CW: u32 = 2;
const DEV7_SET_TRANSFORM: u32 = 11;
const PROJECTION: u32 = LIGHT;

/// Direct3D 7: a red triangle with a corner behind the eye, drawn with
/// DrawPrimitiveVB after the ProcessVertices calls `steps` (operations,
/// index and count) into a buffer with the caps `caps`. Its near edge is
/// across the screen at y 32, and its bottom edge at y 48; below that is
/// where the corner behind the eye goes on the screen. The render target's
/// pixels, row after row, 5-6-5.
fn draw_processed_triangle(test: &str, caps: u32, steps: &[(u32, u32, u32)]) -> Vec<u16> {
    draw_processed_triangle_from(test, caps, steps, [3, 0]).0
}

/// `draw_processed_triangle` with SetClipStatus before the ProcessVertices
/// calls, of the D3DCLIPSTATUS_ flags and the status `set`, and the flags
/// and the status that GetClipStatus gives after them, before the draw,
/// and again after it.
fn draw_processed_triangle_from(
    test: &str,
    caps: u32,
    steps: &[(u32, u32, u32)],
    set: [u32; 2],
) -> (Vec<u16>, [[u32; 2]; 2]) {
    let mut d = data();
    put32(&mut d, STATS, set[0]);
    put32(&mut d, STATS + 4, set[1]);
    target_desc(&mut d, DESC, 124, 64, 64);
    put32(&mut d, LOCK_DESC, 124);
    put32(&mut d, VB_DESC, 16);
    put32(&mut d, VB_DESC + 8, D3DFVF_XYZ | D3DFVF_DIFFUSE);
    put32(&mut d, VB_DESC + 12, 3);
    put32(&mut d, VB_DESC + 16, 16);
    put32(&mut d, VB_DESC + 20, caps);
    put32(&mut d, VB_DESC + 24, D3DFVF_XYZRHW | D3DFVF_DIFFUSE);
    put32(&mut d, VB_DESC + 28, 3);
    put32(&mut d, VIEW + 8, 64);
    put32(&mut d, VIEW + 12, 64);
    put_f32s(&mut d, VIEW + 16, &[0.0, 1.0]);
    // A perspective projection, near plane 1 and far plane 10.
    let q = 10.0 / 9.0;
    put_f32s(
        &mut d,
        PROJECTION,
        &[
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, q, 1.0, //
            0.0, 0.0, -q, 0.0,
        ],
    );
    let corners = [[-1.0, -1.0, 2.0], [1.0, -1.0, 2.0], [0.0, 3.0, -2.0]];
    for (i, corner) in corners.iter().enumerate() {
        let at = VERTICES + 16 * i as u32;
        put_f32s(&mut d, at, corner);
        put32(&mut d, at + 12, 0xFFFF_0000);
    }
    let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, true, false)?;
        c.com(
            a,
            l,
            DD,
            QUERY_INTERFACE,
            &[Arg::At(IID_D3D7), Arg::At(D3D)],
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
            D3D,
            D3D7_CREATE_DEVICE,
            &[Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE)],
        )?;
        c.com(
            a,
            l,
            D3D,
            D3D7_CREATE_VERTEX_BUFFER,
            &[Arg::At(VB_DESC), Arg::At(SOURCE), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            D3D,
            D3D7_CREATE_VERTEX_BUFFER,
            &[Arg::At(VB_DESC + 16), Arg::At(DEST), Arg::I(0)],
        )?;
        c.com(
            a,
            l,
            SOURCE,
            VB_LOCK,
            &[Arg::I(0), Arg::At(LOCKED), Arg::I(0)],
        )?;
        copy(a, l, VERTICES, LOCKED, 48)?;
        c.com(a, l, SOURCE, VB_UNLOCK, &[])?;
        c.com(a, l, DEVICE, DEV7_SET_VIEWPORT, &[Arg::At(VIEW)])?;
        c.com(
            a,
            l,
            DEVICE,
            DEV7_SET_TRANSFORM,
            &[Arg::I(D3DTRANSFORMSTATE_PROJECTION), Arg::At(PROJECTION)],
        )?;
        c.com(
            a,
            l,
            DEVICE,
            DEV7_SET_RENDER_STATE,
            &[Arg::I(D3DRENDERSTATE_CULLMODE), Arg::I(D3DCULL_NONE)],
        )?;
        c.com(a, l, DEVICE, DEV7_SET_CLIP_STATUS, &[Arg::At(STATS)])?;
        for &(op, index, count) in steps {
            c.com(
                a,
                l,
                DEST,
                VB_PROCESS_VERTICES,
                &[
                    Arg::I(op),
                    Arg::I(index),
                    Arg::I(count),
                    Arg::Val(SOURCE),
                    Arg::I(index),
                    Arg::Val(DEVICE),
                    Arg::I(0),
                ],
            )?;
        }
        c.com(a, l, DEVICE, DEV7_GET_CLIP_STATUS, &[Arg::At(STATS)])?;
        c.com(a, l, DEVICE, DEV7_BEGIN_SCENE, &[])?;
        c.com(
            a,
            l,
            DEVICE,
            DEV7_DRAW_PRIMITIVE_VB,
            &[
                Arg::I(D3DPT_TRIANGLELIST),
                Arg::Val(DEST),
                Arg::I(0),
                Arg::I(3),
                Arg::I(0),
            ],
        )?;
        c.com(a, l, DEVICE, DEV7_END_SCENE, &[])?;
        c.com(a, l, DEVICE, DEV7_GET_CLIP_STATUS, &[Arg::At(MATERIAL)])?;
        read_target(a, l, &mut c, 16)?;
        finish(a, l)
    });
    let mut cpu = machine(test, exe);
    run_until_done(&mut cpu, data);
    let n = peek(&cpu, data + CALLS);
    let r = results(&cpu, data, n);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    let pixels = (0..64 * 64)
        .map(|i| {
            let at = data + PIXELS + 2 * i;
            (peek(&cpu, at & !3) >> (8 * (at & 2))) as u16
        })
        .collect();
    let read = |at: u32| [peek(&cpu, data + at), peek(&cpu, data + at + 4)];
    (pixels, [read(STATS), read(MATERIAL)])
}

/// Hidden & Dangerous sets the clip status's intersection bits before
/// each object, processes the object's vertices with D3DVOP_CLIP, and
/// leaves the object out if any of the bits is still there: a vertex on
/// the screen has to take them away. The emulator only ever added bits,
/// so the game's sky, ground and other large objects were missing (#2905).
/// The union's bits add up, and the draw of the processed vertices changes
/// neither.
#[test]
fn processed_vertices_leave_the_intersection_bits_they_all_have() {
    const ALL: u32 = 0x00FF_F000;
    const CLIP: u32 = D3DVOP_TRANSFORM | D3DVOP_CLIP;
    // The third corner is behind the eye: left, right, top and front.
    const BEHIND: u32 = 0x17;
    for (name, steps, want) in [
        ("in_view", vec![(CLIP, 0, 2)], 0),
        ("part", vec![(CLIP, 0, 3)], BEHIND),
        ("out_of_view", vec![(CLIP, 2, 1)], BEHIND << 12 | BEHIND),
        ("both", vec![(CLIP, 2, 1), (CLIP, 0, 2)], BEHIND),
        ("no_clip", vec![(D3DVOP_TRANSFORM, 0, 3)], ALL),
    ] {
        let test = format!("clip_status_{name}");
        let (_, got) = draw_processed_triangle_from(&test, 0, &steps, [1, ALL]);
        // GetClipStatus's flags are D3DCLIPSTATUS_EXTENTS2 always.
        assert_eq!(got, [[2, want]; 2], "{name}: {got:X?}");
    }
}

/// Whether the triangle of `draw_processed_triangle` came out clipped at
/// the near plane, and whether it came out as the wedge of a corner
/// behind the eye drawn at its screen position.
fn clipped_and_wedge(pixels: &[u16]) -> (bool, bool) {
    let red = |y: usize| rgb(pixels, 32, y)[0] > 0x80;
    (red(40), red(56))
}

#[test]
fn process_vertices_with_clip_keeps_what_the_draw_clips_with() {
    let op = D3DVOP_TRANSFORM | D3DVOP_CLIP;
    let pixels = draw_processed_triangle("vb_clip", 0, &[(op, 0, 3)]);
    assert_eq!(clipped_and_wedge(&pixels), (true, false));
}

#[test]
fn a_buffer_that_can_not_clip_is_drawn_from_its_screen_vertices() {
    let op = D3DVOP_TRANSFORM | D3DVOP_CLIP;
    let pixels = draw_processed_triangle("vb_donotclip", D3DVBCAPS_DONOTCLIP, &[(op, 0, 3)]);
    assert_eq!(clipped_and_wedge(&pixels), (false, true));
}

#[test]
fn process_vertices_without_clip_drops_what_was_kept() {
    let op = D3DVOP_TRANSFORM | D3DVOP_CLIP;
    let steps = [(op, 0, 3), (D3DVOP_TRANSFORM, 0, 3)];
    let pixels = draw_processed_triangle("vb_clip_dropped", 0, &steps);
    assert_eq!(clipped_and_wedge(&pixels), (false, true));
}

#[test]
fn a_corner_behind_the_eye_without_clip_data_is_still_clipped_by_the_others() {
    // Only the corner behind the eye has no clip coordinates kept: it
    // has them back from its screen position, rhw below 0.
    let op = D3DVOP_TRANSFORM | D3DVOP_CLIP;
    let steps = [(op, 0, 2), (D3DVOP_TRANSFORM, 2, 1)];
    let pixels = draw_processed_triangle("vb_clip_mixed", 0, &steps);
    assert_eq!(clipped_and_wedge(&pixels), (true, false));
}

// D3DOP_ instructions and D3DPROCESSVERTICES_COPY.
const D3DOP_TRIANGLE: u8 = 3;
const D3DOP_STATERENDER: u8 = 8;
const D3DOP_PROCESSVERTICES: u8 = 9;
const D3DOP_EXIT: u8 = 11;
const D3DPROCESSVERTICES_COPY: u32 = 2;

// Execute's flags.
const D3DEXECUTE_CLIPPED: u32 = 0x1;
const D3DEXECUTE_UNCLIPPED: u32 = 0x2;

/// Direct3D 5: a device on a 64x64 surface with a viewport, an execute
/// buffer that copies three screen vertices and draws a triangle of
/// them, and DrawPrimitive with the same vertices; then GetStats.
fn execute_program() -> (Vec<u8>, u32) {
    execute_program_with(0.5, 0, None)
}

/// `execute_program` with the vertices at depth `z`, `flags` for
/// Execute, and a STATERENDER instruction setting the render state
/// `state` between the buffer's PROCESSVERTICES and TRIANGLE.
fn execute_program_with(z: f32, flags: u32, state: Option<(u32, u32)>) -> (Vec<u8>, u32) {
    execute_program_of(z, flags, state, D3DPROCESSVERTICES_COPY, false)
}

/// `execute_program_with` with the flags `process` for PROCESSVERTICES,
/// and with `read` a GetExecuteData after the Execute.
fn execute_program_of(
    z: f32,
    flags: u32,
    state: Option<(u32, u32)>,
    process: u32,
    read: bool,
) -> (Vec<u8>, u32) {
    let mut d = data();
    target_desc(&mut d, DESC, 108, 64, 64);
    // D3DVIEWPORT2: all of the surface.
    put32(&mut d, VIEW, 44);
    put32(&mut d, VIEW + 12, 64);
    put32(&mut d, VIEW + 16, 64);
    put_f32s(&mut d, VIEW + 20, &[-1.0, 1.0, 2.0, 2.0, 0.0, 1.0]);
    // Three D3DTLVERTEX, then the instructions.
    let tl = [(8.0, 8.0), (56.0, 8.0), (32.0, 56.0)];
    for (i, (x, y)) in tl.iter().enumerate() {
        let v = VERTICES + 32 * i as u32;
        put_f32s(&mut d, v, &[*x, *y, z, 1.0]);
        put32(&mut d, v + 16, 0xFFFF_FFFF);
    }
    let code = VERTICES + 96;
    put(&mut d, code, &[D3DOP_PROCESSVERTICES, 16, 1, 0]);
    put32(&mut d, code + 4, process);
    put32(&mut d, code + 12, 3);
    let mut at = code + 20;
    if let Some((s, v)) = state {
        put(&mut d, at, &[D3DOP_STATERENDER, 8, 1, 0]);
        put32(&mut d, at + 4, s);
        put32(&mut d, at + 8, v);
        at += 12;
    }
    put(&mut d, at, &[D3DOP_TRIANGLE, 8, 1, 0]);
    put(&mut d, at + 4, &[0, 0, 1, 0, 2, 0, 0, 7]);
    put(&mut d, at + 12, &[D3DOP_EXIT, 0, 0, 0]);
    let length = at + 16 - code;
    // D3DEXECUTEBUFFERDESC: 256 bytes; D3DEXECUTEDATA: the vertices and
    // the instructions.
    put32(&mut d, EB_DESC, 20);
    put32(&mut d, EB_DESC + 4, 1);
    put32(&mut d, EB_DESC + 12, 256);
    put32(&mut d, EXECUTE_DATA, 48);
    put32(&mut d, EXECUTE_DATA + 8, 3);
    put32(&mut d, EXECUTE_DATA + 12, 96);
    put32(&mut d, EXECUTE_DATA + 16, length);
    put32(&mut d, STATS, 24);
    put32(&mut d, LOCK_DESC, 108);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, false, false)?;
        c.com(
            a,
            l,
            DD,
            QUERY_INTERFACE,
            &[Arg::At(IID_D3D2), Arg::At(D3D)],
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
            D3D,
            D3D2_CREATE_DEVICE,
            &[Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE)],
        )?;
        c.com(
            a,
            l,
            D3D,
            D3D2_CREATE_VIEWPORT,
            &[Arg::At(VIEWPORT), Arg::I(0)],
        )?;
        c.com(a, l, DEVICE, DEV2_ADD_VIEWPORT, &[Arg::Val(VIEWPORT)])?;
        c.com(a, l, VIEWPORT, VP2_SET_VIEWPORT2, &[Arg::At(VIEW)])?;
        c.com(
            a,
            l,
            DEVICE,
            DEV2_SET_CURRENT_VIEWPORT,
            &[Arg::Val(VIEWPORT)],
        )?;
        c.com(
            a,
            l,
            DEVICE,
            QUERY_INTERFACE,
            &[Arg::At(IID_DEVICE1), Arg::At(DEVICE1)],
        )?;
        c.com(
            a,
            l,
            DEVICE1,
            DEV1_CREATE_EXECUTE_BUFFER,
            &[Arg::At(EB_DESC), Arg::At(BUFFER), Arg::I(0)],
        )?;
        c.com(a, l, BUFFER, EB_LOCK, &[Arg::At(EB_DESC)])?;
        copy(a, l, VERTICES, EB_DESC + 16, 96 + length)?;
        c.com(a, l, BUFFER, EB_UNLOCK, &[])?;
        c.com(a, l, BUFFER, EB_SET_EXECUTE_DATA, &[Arg::At(EXECUTE_DATA)])?;
        c.com(a, l, DEVICE, DEV2_BEGIN_SCENE, &[])?;
        c.com(
            a,
            l,
            DEVICE1,
            DEV1_EXECUTE,
            &[Arg::Val(BUFFER), Arg::Val(VIEWPORT), Arg::I(flags)],
        )?;
        if read {
            c.com(a, l, BUFFER, EB_GET_EXECUTE_DATA, &[Arg::At(EXECUTE_DATA)])?;
        }
        c.com(
            a,
            l,
            DEVICE,
            DEV2_DRAW_PRIMITIVE,
            &[
                Arg::I(D3DPT_TRIANGLELIST),
                Arg::I(D3DVT_TLVERTEX),
                Arg::At(VERTICES),
                Arg::I(3),
                Arg::I(0),
            ],
        )?;
        c.com(a, l, DEVICE, DEV2_END_SCENE, &[])?;
        c.com(a, l, DEVICE, DEV2_GET_STATS, &[Arg::At(STATS)])?;
        c.com(
            a,
            l,
            TARGET,
            SURF_LOCK,
            &[
                Arg::I(0),
                Arg::At(LOCK_DESC),
                Arg::I(DDLOCK_WAIT),
                Arg::I(0),
            ],
        )?;
        finish(a, l)
    })
}

#[test]
fn an_execute_buffer_and_draw_primitive_draw_and_count_in_get_stats() {
    let (exe, data) = execute_program();
    let mut cpu = machine("execute", exe);
    run_until_done(&mut cpu, data);
    let r = results(&cpu, data, 22);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    assert_eq!(execute_stats(&cpu, data), [2, 0, 0, 6]);
    // The white triangle, on the target's black.
    assert_eq!(locked_pixel(&cpu, data, 32, 20), 0xFFFF);
    assert_eq!(locked_pixel(&cpu, data, 32, 60), 0);
}

/// An Execute leaves the device's clip status in the execute data, with
/// the intersection bits that all vertices it transformed have, and
/// D3DSTATUS_ZNOTVISIBLE as a new device has it. The rectangle of a draw
/// with no vertex on the screen is the new device's, a pixel in on each
/// side for the PROCESSVERTICES and for the Execute.
#[test]
fn an_execute_leaves_the_devices_clip_status_in_its_data() {
    // The corners are right of and above the view volume.
    let empty = [2046, 2046, 2, 2];
    for (name, flags, status) in [
        ("clipped", D3DEXECUTE_CLIPPED, 0x0100_6006),
        ("unclipped", D3DEXECUTE_UNCLIPPED, 0x0100_0000),
    ] {
        const UPDATE_EXTENTS: u32 = 8;
        const TRANSFORM: u32 = 1;
        let (exe, data) = execute_program_of(0.5, flags, None, TRANSFORM | UPDATE_EXTENTS, true);
        let mut cpu = machine(&format!("execute_status_{name}"), exe);
        run_until_done(&mut cpu, data);
        let r = results(&cpu, data, 23);
        assert!(r[1..].iter().all(|&hr| hr == 0), "{name}: {r:X?}");
        let at = data + EXECUTE_DATA + 24;
        assert_eq!([0, 4].map(|o| peek(&cpu, at + o)), [0, status], "{name}");
        if flags == D3DEXECUTE_CLIPPED {
            assert_eq!([8, 12, 16, 20].map(|o| peek(&cpu, at + o)), empty);
        }
    }
}

/// The pixel at (`x`, `y`) of the 16-bit target the program locked.
fn locked_pixel(cpu: &Cpu, data: u32, x: u32, y: u32) -> u16 {
    let bits = peek(cpu, data + LOCK_DESC + 0x24);
    let pitch = peek(cpu, data + LOCK_DESC + 0x10);
    let at = bits + y * pitch + 2 * x;
    (peek(cpu, at & !3) >> (8 * (at & 2))) as u16
}

/// D3DSTATS of the execute program: triangles, lines, points and
/// vertices processed.
fn execute_stats(cpu: &Cpu, data: u32) -> [u32; 4] {
    [4, 8, 12, 20].map(|o| peek(cpu, data + STATS + o))
}

#[test]
fn an_unclipped_execute_draws_screen_vertices_past_z_1() {
    // WarGames draws its screen vertices at depths of 4 to 33 with depth
    // testing off, through Execute with D3DEXECUTE_UNCLIPPED: Direct3D
    // doesn't clip them, and the triangle shows. DrawPrimitive's copy of
    // it is clipped at z 1 and draws nothing: one triangle in the stats.
    let (exe, data) = execute_program_with(4.0, D3DEXECUTE_UNCLIPPED, None);
    let mut cpu = machine("execute_unclipped", exe);
    run_until_done(&mut cpu, data);
    let r = results(&cpu, data, 22);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    assert_eq!(execute_stats(&cpu, data), [1, 0, 0, 6]);
    assert_eq!(locked_pixel(&cpu, data, 32, 20), 0xFFFF);
    assert_eq!(locked_pixel(&cpu, data, 32, 60), 0);
}

#[test]
fn a_clipped_execute_clips_screen_vertices_past_z_1() {
    // D3DEXECUTE_CLIPPED, alone or with D3DEXECUTE_UNCLIPPED, keeps the
    // clipping at z 0 and 1: neither the buffer's triangle nor
    // DrawPrimitive's draws.
    let both = D3DEXECUTE_CLIPPED | D3DEXECUTE_UNCLIPPED;
    for flags in [D3DEXECUTE_CLIPPED, both] {
        let (exe, data) = execute_program_with(4.0, flags, None);
        let mut cpu = machine("execute_clipped", exe);
        run_until_done(&mut cpu, data);
        let r = results(&cpu, data, 22);
        assert!(r[1..].iter().all(|&hr| hr == 0), "flags {flags}: {r:X?}");
        assert_eq!(execute_stats(&cpu, data), [0, 0, 0, 6], "flags {flags}");
        assert_eq!(locked_pixel(&cpu, data, 32, 20), 0, "flags {flags}");
    }
}

#[test]
fn an_execute_draws_with_the_render_states_set_after_processvertices() {
    // A STATERENDER between PROCESSVERTICES and TRIANGLE sets the cull
    // mode the triangle is drawn with, as Wine's execute buffer draws
    // with the device's states at the TRIANGLE. Clockwise culling takes
    // the triangle out, and DrawPrimitive's after it too.
    let state = Some((D3DRENDERSTATE_CULLMODE, D3DCULL_CW));
    let (exe, data) = execute_program_with(0.5, 0, state);
    let mut cpu = machine("execute_state", exe);
    run_until_done(&mut cpu, data);
    let r = results(&cpu, data, 22);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    assert_eq!(execute_stats(&cpu, data), [0, 0, 0, 6]);
    assert_eq!(locked_pixel(&cpu, data, 32, 20), 0);
}

// Drawing: scenes of screen vertices drawn on a 64x64 target, which the
// program then locks for the test to read its pixels.

/// The DDSURFACEDESC2 of the render target's Lock, of a z-buffer, of a
/// texture and of the texture's Lock; the z-buffer's and the texture's
/// interfaces; the texture's texels; a D3DRECT; the DDSURFACEDESC2 of
/// the textures that fill video memory and their interface; the scene's
/// vertices.
const LOCK_DESC: u32 = 0x600;
const Z_DESC: u32 = 0x680;
const TEX_DESC: u32 = 0x700;
const ZBUF: u32 = 0x780;
const TEXTURE: u32 = 0x784;
const TEX_LOCK_DESC: u32 = 0x800;
const TEXELS: u32 = 0x880;
const RECT: u32 = 0x900;
const FILL_DESC: u32 = 0x910;
const FILLED: u32 = 0x990;
const FRONT: u32 = 0x994;
const KEY: u32 = 0x998;
const SCENE: u32 = 0xA00;

/// A `Step::Cube`'s data: where the six DDSCAPS2, the faces' texels, a
/// face's interface and the loaded cube map's interface are after its
/// DDSURFACEDESC2, and its bytes.
const CUBE_CAPS: u32 = 124;
const CUBE_TEXELS: u32 = CUBE_CAPS + 6 * 16;
const CUBE_FACE: u32 = CUBE_TEXELS + 6 * 32;
const CUBE_LOADED: u32 = CUBE_FACE + 4;
const CUBE_BYTES: u32 = CUBE_LOADED + 4;
/// IDirect3DDevice7::Load.
const DEV7_LOAD: u32 = 43;

/// Where a `Step::Cube`'s cube map is filled, and what is sampled.
#[derive(Clone, Copy, PartialEq)]
enum Filled {
    /// In video memory, where the card samples it.
    Video,
    /// In system memory: the card samples the HAL's copy.
    System,
    /// In system memory with red in the low bits and blue in the high
    /// ones, which the card has no format for: the HAL's copy is
    /// converted.
    Converted,
    /// In system memory, then loaded into one in video memory
    /// (IDirect3DDevice7::Load), which the card samples.
    Loaded,
}
const DDSCAPS2_CUBEMAP: u32 = 0x200;
const DDSCAPS2_CUBEMAP_POSITIVEX: u32 = 0x400;
const DDSCAPS2_CUBEMAP_ALLFACES: u32 = 0xFC00;

const DDSD_PIXELFORMAT: u32 = 0x1000;
const DDSCAPS_TEXTURE: u32 = 0x1000;
const DDSCAPS_ZBUFFER: u32 = 0x2_0000;
const DDSCAPS_VIDEOMEMORY: u32 = 0x4000;
const DDSCAPS_BACKBUFFER: u32 = 0x4;
const DDSCAPS_COMPLEX: u32 = 0x8;
const DDSCAPS_FLIP: u32 = 0x10;
const DDSCAPS_PRIMARYSURFACE: u32 = 0x200;
const DDSD_BACKBUFFERCOUNT: u32 = 0x20;
const DDPF_ALPHAPIXELS: u32 = 0x1;
const DDPF_RGB: u32 = 0x40;
const DDPF_ZBUFFER: u32 = 0x400;
const DDPF_STENCILBUFFER: u32 = 0x4000;
const DDLOCK_WAIT: u32 = 1;
const DDFLIP_WAIT: u32 = 1;
const DDFLIP_NOVSYNC: u32 = 8;
const DDFLIP_DONOTWAIT: u32 = 0x20;
const D3DCLEAR_TARGET: u32 = 1;
const D3DCLEAR_ZBUFFER: u32 = 2;
const D3DCLEAR_STENCIL: u32 = 4;
const D3DERR_ZBUFFER_NOTPRESENT: u32 = 0x8876_0816;
const D3DERR_STENCILBUFFER_NOTPRESENT: u32 = 0x8876_0817;
/// D3DFVF_XYZRHW, DIFFUSE, SPECULAR and TEX1: a D3DTLVERTEX.
const TL_FVF: u32 = 0x1C4;

const SURF_ADD_ATTACHED_SURFACE: u32 = 3;
const SURF_BLT: u32 = 5;
const DDBLT_WAIT: u32 = 0x100_0000;
const DDBLT_DEPTHFILL: u32 = 0x200_0000;
const SURF_GET_ATTACHED_SURFACE: u32 = 12;
const SURF_FLIP: u32 = 11;
const SURF_LOCK: u32 = 25;
const SURF_SET_COLOR_KEY: u32 = 29;
const SURF_UNLOCK: u32 = 32;
const D3D3_CREATE_VIEWPORT: u32 = 6;
const D3D3_CREATE_DEVICE: u32 = 8;
const DEV3_ADD_VIEWPORT: u32 = 5;
const DEV3_BEGIN_SCENE: u32 = 9;
const DEV3_END_SCENE: u32 = 10;
const DEV3_SET_CURRENT_VIEWPORT: u32 = 12;
const DEV3_SET_RENDER_STATE: u32 = 22;
const DEV3_SET_LIGHT_STATE: u32 = 24;
const DEV3_SET_TRANSFORM: u32 = 25;
const DEV3_MULTIPLY_TRANSFORM: u32 = 27;
const DEV3_DRAW_PRIMITIVE: u32 = 28;
const VP3_CLEAR: u32 = 12;
const VP3_CLEAR2: u32 = 20;
const DEV7_CLEAR: u32 = 10;
const DEV7_SET_RENDER_STATE: u32 = 20;
const DEV7_GET_RENDER_STATE: u32 = 21;
const DEV7_DRAW_PRIMITIVE: u32 = 25;
const DEV7_DRAW_INDEXED_PRIMITIVE: u32 = 26;
const DEV7_SET_TEXTURE: u32 = 35;
const DEV7_SET_TEXTURE_STAGE_STATE: u32 = 37;
const DDCKEY_SRCBLT: u32 = 8;
const TSS_COLOROP: u32 = 1;
const TSS_ALPHAOP: u32 = 4;
const TOP_DISABLE: u32 = 1;
const TOP_SELECTARG2: u32 = 3;
const TOP_SELECTARG1: u32 = 2;
const TOP_ADD: u32 = 7;
const TOP_BLENDDIFFUSEALPHA: u32 = 12;
const TOP_BLENDCURRENTALPHA: u32 = 16;
const TSS_ALPHAARG1: u32 = 5;
const TSS_ALPHAARG2: u32 = 6;
const TOP_MODULATE: u32 = 4;
const TOP_SUBTRACT: u32 = 10;
const TA_DIFFUSE: u32 = 0;
const TA_TEXTURE: u32 = 2;
const TA_TFACTOR: u32 = 3;

// Render states.
const RS_ZENABLE: u32 = 7;
const RS_ZFUNC: u32 = 23;
const RS_SHADEMODE: u32 = 9;
const RS_SRCBLEND: u32 = 19;
const RS_DESTBLEND: u32 = 20;
const RS_ALPHABLENDENABLE: u32 = 27;
const RS_FOGENABLE: u32 = 28;
const RS_FOGCOLOR: u32 = 34;
const RS_FOGTABLEMODE: u32 = 35;
const RS_FOGSTART: u32 = 36;
const RS_FOGEND: u32 = 37;
const RS_SPECULARENABLE: u32 = 29;
const RS_ALPHATESTENABLE: u32 = 15;
const RS_ALPHAREF: u32 = 24;
const RS_ALPHAFUNC: u32 = 25;
const RS_COLORKEYENABLE: u32 = 41;
const RS_TEXTUREFACTOR: u32 = 60;

/// A D3DTLVERTEX: its position, rhw, diffuse and specular colors and
/// texture coordinates.
#[derive(Clone, Copy)]
struct Tl {
    x: f32,
    y: f32,
    z: f32,
    rhw: f32,
    diffuse: u32,
    specular: u32,
    u: f32,
    v: f32,
}

fn tl(x: f32, y: f32, z: f32, diffuse: u32) -> Tl {
    Tl {
        x,
        y,
        z,
        rhw: 1.0,
        diffuse,
        specular: 0xFF00_0000,
        u: 0.0,
        v: 0.0,
    }
}

/// `v` with the vertex fog factor `factor` (255 no fog, 0 all fog) in
/// its specular alpha.
fn with_fog(v: Tl, factor: u32) -> Tl {
    Tl {
        specular: factor << 24,
        ..v
    }
}

/// Two triangles covering the rectangle from (x0, y0) to (x1, y1), its
/// texture coordinates 0 to 1, all with depth `z` and `color`.
fn quad(x0: f32, y0: f32, x1: f32, y1: f32, z: f32, color: u32) -> Vec<Tl> {
    let at = |x: f32, y: f32, u: f32, v: f32| Tl {
        u,
        v,
        ..tl(x, y, z, color)
    };
    let (a, b) = (at(x0, y0, 0.0, 0.0), at(x1, y0, 1.0, 0.0));
    let (c, d) = (at(x0, y1, 0.0, 1.0), at(x1, y1, 1.0, 1.0));
    vec![a, b, c, b, d, c]
}

/// What a scene does after its Clear.
enum Step {
    /// SetRenderState.
    State(u32, u32),
    /// GetRenderState (Direct3D 7), with the output at a data offset in
    /// `SCENE_READS`.
    ReadState { state: u32, output: u32 },
    /// DrawPrimitive of a triangle list.
    Draw(Vec<Tl>),
    /// DrawPrimitive of another D3DPT_ type, such as a point or line list.
    Prims(u32, Vec<Tl>),
    /// DrawIndexedPrimitive of a triangle list (Direct3D 7): the
    /// vertices of its range, and the indices.
    Indexed(Vec<Tl>, Vec<u16>),
    /// A method of the device, by its place in the interface that the
    /// scene draws through, with numbers for arguments and, after them,
    /// a pointer to words if there are any: SetTransform, SetLight,
    /// SetMaterial, LightEnable.
    Call(u32, Vec<u32>, Vec<u32>),
    /// DrawPrimitive of a triangle list of vertices that aren't
    /// transformed, laid out as the FVF: the words of all of them, and
    /// how many they are.
    World(u32, Vec<u32>, u32),
    /// DrawIndexedPrimitive of such a triangle list (Direct3D 7), with
    /// its indices.
    IndexedWorld(u32, Vec<u32>, u32, Vec<u16>),
    /// 256x256 textures made in video memory until there is no more
    /// room (Direct3D 7), as Unreal does.
    Fill,
    /// Flip of the flip chain, without waiting for the frame.
    Flip,
    /// SetTextureStageState of stage 0 (Direct3D 7).
    Stage(u32, u32),
    /// SetTexture of the scene's texture on a stage (Direct3D 7).
    Texture(u32),
    /// A cube map of 4x4 565 faces, each of one colour (+x, -x, +y, -y,
    /// +z, -z), made, filled where `Filled` says and put on stage 0
    /// (Direct3D 7).
    Cube([u16; 6], Filled),
    /// SetColorKey of the texture: its source blit key (Direct3D 7).
    /// A scene has one key: every Key step sets the last one's.
    Key(u32),
    /// A clear with D3DCLEAR_ flags and an ARGB color, to depth 1:
    /// IDirect3DDevice7's Clear, or Direct3D 6's viewport's Clear2. Its
    /// result is the test's to check (`clear_scene`).
    Clear(u32, u32),
    /// The Direct3D 6 viewport's Clear with D3DCLEAR_ flags, to its
    /// background material, black without one. Its result is the
    /// test's to check.
    ViewportClear(u32),
    /// Blt with DDBLT_DEPTHFILL of the z-buffer to a value, in a
    /// rectangle (left, top, right, bottom) or all of it, as Omikron
    /// fills its z-buffer every frame.
    DepthFill(u32, Option<[i32; 4]>),
}

/// The words of a scene program's data that it leaves alone, for its
/// ReadState steps' outputs.
const SCENE_READS: std::ops::Range<u32> = BUFFER + 4..DONE;

/// Which Direct3D draws a scene.
#[derive(Clone, Copy, PartialEq)]
enum Api {
    /// Direct3D 5: IDirect3DDevice2, cleared through its viewport to
    /// black, whatever the scene's color.
    D3D5,
    /// Direct3D 6: IDirect3DDevice3, cleared through its viewport.
    D3D6,
    /// Direct3D 7: IDirect3DDevice7.
    D3D7,
    /// Direct3D 7 on the T&L HAL device, which a card that transforms
    /// and lights has.
    D3D7Tnl,
    /// Direct3D 7 on the RGB device, which draws on the processor.
    D3D7Rgb,
}

impl Api {
    /// Whether it is Direct3D 7, with DirectDraw 7's surfaces.
    fn seven(self) -> bool {
        !matches!(self, Api::D3D5 | Api::D3D6)
    }
}

struct Scene {
    api: Api,
    /// The add-on card whose 3dfx device draws (Direct3D 7), into the
    /// back buffer of a 640x480 flip chain; the Voodoo3's HAL if None,
    /// into a 64x64 surface.
    card: Option<Board>,
    /// The color the target is cleared with, ARGB.
    clear: u32,
    /// The depth the target's 16-bit z-buffer is cleared to, if it has
    /// one.
    zbuffer: Option<f32>,
    /// An 8x8 565 texture on stage 0 (Direct3D 7).
    texture: Option<[u16; 64]>,
    /// The texture is 4444, with alpha, in place of 565.
    texture_alpha: bool,
    /// The texture is in system memory, where no card reads it.
    texture_system: bool,
    steps: Vec<Step>,
}

/// IID_IDirect3DTnLHalDevice at `offset`.
fn tnl_guid(data: &mut [u8], offset: u32) {
    let d4 = [0xA4, 0x07, 0x00, 0xA0, 0xC9, 0x06, 0x29, 0xA8];
    guid(data, offset, 0xF504_9E78, 0x4861, 0x11D2, d4);
}

/// IID_IDirect3DRGBDevice at `offset`.
fn rgb_guid(data: &mut [u8], offset: u32) {
    let d4 = [0xA3, 0x1A, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56];
    guid(data, offset, 0xA466_5C60, 0x2673, 0x11CF, d4);
}

/// IID_IDirect3DRampDevice at `offset`.
fn ramp_guid(data: &mut [u8], offset: u32) {
    let d4 = [0xA3, 0x1A, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56];
    guid(data, offset, 0xF208_6B20, 0x259F, 0x11CF, d4);
}

/// A program drawing `scene`, which ends with the target locked.
fn scene_program(scene: &Scene) -> (Vec<u8>, u32) {
    scene_program_in(scene, 16)
}

/// The same in a mode of `bpp` bits a pixel (16 or 32), whose z-buffer
/// has as many bits (24 of them depth at 32).
fn scene_program_in(scene: &Scene, bpp: u32) -> (Vec<u8>, u32) {
    scene_program_with(scene, bpp, false, &mut Vec::new())
}

/// The same, noting in `checked` where in the results the calls of the
/// scene's Clear and ViewportClear steps are. With `stencil` the
/// z-buffer of a 32-bit mode has 8 bits of stencil under its 24 of
/// depth, the format a ToadForce's EnumZBufferFormats gives.
fn scene_program_with(
    scene: &Scene,
    bpp: u32,
    stencil: bool,
    checked: &mut Vec<u32>,
) -> (Vec<u8>, u32) {
    let mut d = data();
    if scene.api == Api::D3D7Tnl {
        tnl_guid(&mut d, IID_HAL);
    }
    if scene.api == Api::D3D7Rgb {
        rgb_guid(&mut d, IID_HAL);
    }
    let size = if scene.api.seven() { 124 } else { 108 };
    let (zw, zh) = if let Some(board) = scene.card {
        let d1 = if board == Board::Voodoo2 {
            (0x472B_EA00, 0x40DF, 0x11D1)
        } else {
            (0x3A0C_FD01, 0x9320, 0x11CF)
        };
        let d4 = if board == Board::Voodoo2 {
            [0xA9, 0xDF, 0x00, 0x60, 0x97, 0xC2, 0xED, 0xB2]
        } else {
            [0xAC, 0xA1, 0x00, 0xA0, 0x24, 0x13, 0xC2, 0xE2]
        };
        guid(&mut d, CARD_GUID, d1.0, d1.1, d1.2, d4);
        put32(&mut d, DESC, size);
        put32(&mut d, DESC + 0x04, DDSD_CAPS | DDSD_BACKBUFFERCOUNT);
        put32(&mut d, DESC + 0x14, 1);
        let caps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX | DDSCAPS_3DDEVICE;
        put32(&mut d, DESC + 0x68, caps);
        put32(&mut d, BACK_CAPS, DDSCAPS_BACKBUFFER);
        (640, 480)
    } else {
        target_desc(&mut d, DESC, size, 64, 64);
        (64, 64)
    };
    put32(&mut d, LOCK_DESC, size);
    put32(&mut d, TEX_LOCK_DESC, 124);
    // D3DVIEWPORT7: all of the surface, depths 0 to 1; or D3DVIEWPORT2.
    if scene.api.seven() {
        put32(&mut d, VIEW + 8, 64);
        put32(&mut d, VIEW + 12, 64);
        put_f32s(&mut d, VIEW + 16, &[0.0, 1.0]);
    } else {
        put32(&mut d, VIEW, 44);
        put32(&mut d, VIEW + 12, 64);
        put32(&mut d, VIEW + 16, 64);
        put_f32s(&mut d, VIEW + 20, &[-1.0, 1.0, 2.0, 2.0, 0.0, 1.0]);
    }
    put32(&mut d, RECT + 8, 64);
    put32(&mut d, RECT + 12, 64);
    // The z-buffer's and the texture's DDSURFACEDESC2.
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    put32(&mut d, Z_DESC, size);
    put32(&mut d, Z_DESC + 0x04, flags);
    put32(&mut d, Z_DESC + 0x08, zh);
    put32(&mut d, Z_DESC + 0x0C, zw);
    put32(&mut d, Z_DESC + 0x48, 32);
    put32(&mut d, Z_DESC + 0x4C, DDPF_ZBUFFER);
    put32(&mut d, Z_DESC + 0x54, bpp);
    put32(
        &mut d,
        Z_DESC + 0x5C,
        if bpp == 32 { 0xFF_FFFF } else { 0xFFFF },
    );
    if stencil {
        put32(&mut d, Z_DESC + 0x4C, DDPF_ZBUFFER | DDPF_STENCILBUFFER);
        put32(&mut d, Z_DESC + 0x58, 8);
        put32(&mut d, Z_DESC + 0x5C, 0xFFFF_FF00);
        put32(&mut d, Z_DESC + 0x60, 0xFF);
    }
    put32(&mut d, Z_DESC + 0x68, DDSCAPS_ZBUFFER | DDSCAPS_VIDEOMEMORY);
    put32(&mut d, TEX_DESC, 124);
    put32(&mut d, TEX_DESC + 0x04, flags);
    put32(&mut d, TEX_DESC + 0x08, 8);
    put32(&mut d, TEX_DESC + 0x0C, 8);
    put32(&mut d, TEX_DESC + 0x48, 32);
    put32(&mut d, TEX_DESC + 0x54, 16);
    if scene.texture_alpha {
        put32(&mut d, TEX_DESC + 0x4C, DDPF_RGB | DDPF_ALPHAPIXELS);
        put32(&mut d, TEX_DESC + 0x58, 0x0F00);
        put32(&mut d, TEX_DESC + 0x5C, 0x00F0);
        put32(&mut d, TEX_DESC + 0x60, 0x000F);
        put32(&mut d, TEX_DESC + 0x64, 0xF000);
    } else {
        put32(&mut d, TEX_DESC + 0x4C, DDPF_RGB);
        put32(&mut d, TEX_DESC + 0x58, 0xF800);
        put32(&mut d, TEX_DESC + 0x5C, 0x07E0);
        put32(&mut d, TEX_DESC + 0x60, 0x001F);
    }
    // DDSCAPS_SYSTEMMEMORY.
    let system = if scene.texture_system { 0x800 } else { 0 };
    put32(&mut d, TEX_DESC + 0x68, DDSCAPS_TEXTURE | system);
    let tex_desc = d[TEX_DESC as usize..TEX_DESC as usize + 124].to_vec();
    put(&mut d, FILL_DESC, &tex_desc);
    put32(&mut d, FILL_DESC + 0x08, 256);
    put32(&mut d, FILL_DESC + 0x0C, 256);
    let fill_caps = DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY;
    put32(&mut d, FILL_DESC + 0x68, fill_caps);
    if let Some(texels) = &scene.texture {
        for (i, t) in texels.iter().enumerate() {
            put(&mut d, TEXELS + 2 * i as u32, &t.to_le_bytes());
        }
    }
    // The vertices of the draws, one after another.
    let mut draws = Vec::new();
    let mut at = SCENE;
    for step in &scene.steps {
        if matches!(
            step,
            Step::Stage(..) | Step::Key(_) | Step::ReadState { .. }
        ) {
            assert!(scene.api.seven(), "a Direct3D 7 step");
        }
        if let Step::ReadState { output, .. } = step {
            let word = *output..*output + 4;
            assert!(
                word.start % 4 == 0
                    && SCENE_READS.contains(&word.start)
                    && word.end <= SCENE_READS.end,
                "a ReadState output the program uses: {output:#X}"
            );
        }
        if matches!(step, Step::ViewportClear(_)) {
            assert!(scene.api == Api::D3D6, "a Direct3D 6 step");
        }
        if let Step::Key(key) = step {
            assert!(scene.texture.is_some(), "a key without a texture");
            put32(&mut d, KEY, *key);
            put32(&mut d, KEY + 4, *key);
        }
        if let Step::DepthFill(value, rect) = step {
            // The DDBLTFX, and after it the rectangle.
            draws.push(at);
            put32(&mut d, at, 100);
            put32(&mut d, at + 0x50, *value);
            for (i, v) in rect.unwrap_or_default().iter().enumerate() {
                put32(&mut d, at + 100 + 4 * i as u32, *v as u32);
            }
            at += 116;
        }
        if let Step::Cube(faces, filled) = step {
            // The cube map's DDSURFACEDESC2, the DDSCAPS2 that finds
            // each face, each face's texels, and a face's interface.
            draws.push(at);
            let desc = d[TEX_DESC as usize..TEX_DESC as usize + 124].to_vec();
            put(&mut d, at, &desc);
            put32(&mut d, at + 0x08, 4);
            put32(&mut d, at + 0x0C, 4);
            let memory = match filled {
                Filled::Video => 0,
                Filled::System | Filled::Converted | Filled::Loaded => DDSCAPS_SYSTEMMEMORY,
            };
            if *filled == Filled::Converted {
                put32(&mut d, at + 0x58, 0x001F);
                put32(&mut d, at + 0x60, 0xF800);
            }
            put32(
                &mut d,
                at + 0x68,
                DDSCAPS_TEXTURE | DDSCAPS_COMPLEX | memory,
            );
            put32(&mut d, at + 0x6C, DDSCAPS2_CUBEMAP | DDSCAPS2_CUBEMAP_ALLFACES);
            for (face, colour) in faces.iter().enumerate() {
                let face = face as u32;
                let bit = DDSCAPS2_CUBEMAP_POSITIVEX << face;
                put32(&mut d, at + CUBE_CAPS + 16 * face + 4, DDSCAPS2_CUBEMAP | bit);
                for texel in 0..16 {
                    let to = at + CUBE_TEXELS + 32 * face + 2 * texel;
                    put(&mut d, to, &colour.to_le_bytes());
                }
            }
            at += CUBE_BYTES;
        }
        if let Step::Call(_, _, words) | Step::World(_, words, _) = step {
            draws.push(at);
            for word in words {
                put32(&mut d, at, *word);
                at += 4;
            }
        }
        if let Step::IndexedWorld(_, words, _, indices) = step {
            draws.push(at);
            for word in words {
                put32(&mut d, at, *word);
                at += 4;
            }
            for index in indices {
                put(&mut d, at, &index.to_le_bytes());
                at += 2;
            }
            at = at.next_multiple_of(4);
        }
        if let Step::Draw(verts) | Step::Prims(_, verts) | Step::Indexed(verts, _) = step {
            draws.push(at);
            for v in verts {
                put_f32s(&mut d, at, &[v.x, v.y, v.z, v.rhw]);
                put32(&mut d, at + 16, v.diffuse);
                put32(&mut d, at + 20, v.specular);
                put_f32s(&mut d, at + 24, &[v.u, v.v]);
                at += 32;
            }
        }
        if let Step::Indexed(_, indices) = step {
            assert!(scene.api.seven(), "a Direct3D 7 step");
            for (i, index) in indices.iter().enumerate() {
                put(&mut d, at + 2 * i as u32, &index.to_le_bytes());
            }
            at += (2 * indices.len() as u32).next_multiple_of(4);
        }
    }
    assert!(at <= RESULTS, "too many vertices");
    let ex = scene.api.seven();
    let five = scene.api == Api::D3D5;
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let add_on = scene.card.is_some_and(|b| b != Board::Voodoo3);
        start_in(a, l, &mut c, ex, add_on, bpp)?;
        let iid = match scene.api {
            Api::D3D5 => IID_D3D2,
            Api::D3D6 => IID_D3D3,
            _ => IID_D3D7,
        };
        c.com(a, l, DD, QUERY_INTERFACE, &[Arg::At(iid), Arg::At(D3D)])?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(DESC), Arg::At(TARGET), Arg::I(0)],
        )?;
        if scene.card.is_some() {
            // The flip chain's back buffer is the target.
            a.mov(eax, dword_ptr(l.at(TARGET)))?;
            a.mov(dword_ptr(l.at(FRONT)), eax)?;
            c.com(
                a,
                l,
                TARGET,
                SURF_GET_ATTACHED_SURFACE,
                &[Arg::At(BACK_CAPS), Arg::At(TARGET)],
            )?;
        }
        if scene.zbuffer.is_some() {
            c.com(
                a,
                l,
                DD,
                DD_CREATE_SURFACE,
                &[Arg::At(Z_DESC), Arg::At(ZBUF), Arg::I(0)],
            )?;
            c.com(a, l, TARGET, SURF_ADD_ATTACHED_SURFACE, &[Arg::Val(ZBUF)])?;
        }
        let (set_state, draw) = if ex {
            c.com(
                a,
                l,
                D3D,
                D3D7_CREATE_DEVICE,
                &[Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE)],
            )?;
            c.com(a, l, DEVICE, DEV7_SET_VIEWPORT, &[Arg::At(VIEW)])?;
            if scene.texture.is_some() {
                c.com(
                    a,
                    l,
                    DD,
                    DD_CREATE_SURFACE,
                    &[Arg::At(TEX_DESC), Arg::At(TEXTURE), Arg::I(0)],
                )?;
                c.com(
                    a,
                    l,
                    TEXTURE,
                    SURF_LOCK,
                    &[
                        Arg::I(0),
                        Arg::At(TEX_LOCK_DESC),
                        Arg::I(DDLOCK_WAIT),
                        Arg::I(0),
                    ],
                )?;
                copy(a, l, TEXELS, TEX_LOCK_DESC + 0x24, 128)?;
                c.com(a, l, TEXTURE, SURF_UNLOCK, &[Arg::I(0)])?;
                c.com(
                    a,
                    l,
                    DEVICE,
                    DEV7_SET_TEXTURE,
                    &[Arg::I(0), Arg::Val(TEXTURE)],
                )?;
            }
            let mut what = D3DCLEAR_TARGET;
            if scene.zbuffer.is_some() {
                what |= D3DCLEAR_ZBUFFER;
            }
            c.com(
                a,
                l,
                DEVICE,
                DEV7_CLEAR,
                &[
                    Arg::I(0),
                    Arg::I(0),
                    Arg::I(what),
                    Arg::I(scene.clear),
                    Arg::I(scene.zbuffer.unwrap_or(1.0).to_bits()),
                    Arg::I(0),
                ],
            )?;
            c.com(a, l, DEVICE, DEV7_BEGIN_SCENE, &[])?;
            (DEV7_SET_RENDER_STATE, DEV7_DRAW_PRIMITIVE)
        } else if five {
            let args = [Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE)];
            c.com(a, l, D3D, D3D2_CREATE_DEVICE, &args)?;
            let args = [Arg::At(VIEWPORT), Arg::I(0)];
            c.com(a, l, D3D, D3D2_CREATE_VIEWPORT, &args)?;
            c.com(a, l, DEVICE, DEV2_ADD_VIEWPORT, &[Arg::Val(VIEWPORT)])?;
            c.com(a, l, VIEWPORT, VP2_SET_VIEWPORT2, &[Arg::At(VIEW)])?;
            let args = [Arg::Val(VIEWPORT)];
            c.com(a, l, DEVICE, DEV2_SET_CURRENT_VIEWPORT, &args)?;
            let args = [Arg::I(1), Arg::At(RECT), Arg::I(D3DCLEAR_TARGET)];
            c.com(a, l, VIEWPORT, VP3_CLEAR, &args)?;
            c.com(a, l, DEVICE, DEV2_BEGIN_SCENE, &[])?;
            (DEV2_SET_RENDER_STATE, DEV2_DRAW_PRIMITIVE)
        } else {
            c.com(
                a,
                l,
                D3D,
                D3D3_CREATE_DEVICE,
                &[
                    Arg::At(IID_HAL),
                    Arg::Val(TARGET),
                    Arg::At(DEVICE),
                    Arg::I(0),
                ],
            )?;
            c.com(
                a,
                l,
                D3D,
                D3D3_CREATE_VIEWPORT,
                &[Arg::At(VIEWPORT), Arg::I(0)],
            )?;
            c.com(a, l, DEVICE, DEV3_ADD_VIEWPORT, &[Arg::Val(VIEWPORT)])?;
            c.com(a, l, VIEWPORT, VP2_SET_VIEWPORT2, &[Arg::At(VIEW)])?;
            c.com(
                a,
                l,
                DEVICE,
                DEV3_SET_CURRENT_VIEWPORT,
                &[Arg::Val(VIEWPORT)],
            )?;
            let mut what = D3DCLEAR_TARGET;
            if scene.zbuffer.is_some() {
                what |= D3DCLEAR_ZBUFFER;
            }
            c.com(
                a,
                l,
                VIEWPORT,
                VP3_CLEAR2,
                &[
                    Arg::I(1),
                    Arg::At(RECT),
                    Arg::I(what),
                    Arg::I(scene.clear),
                    Arg::I(scene.zbuffer.unwrap_or(1.0).to_bits()),
                    Arg::I(0),
                ],
            )?;
            c.com(a, l, DEVICE, DEV3_BEGIN_SCENE, &[])?;
            (DEV3_SET_RENDER_STATE, DEV3_DRAW_PRIMITIVE)
        };
        let mut draws = draws.iter();
        for step in &scene.steps {
            match step {
                Step::State(s, v) => {
                    c.com(a, l, DEVICE, set_state, &[Arg::I(*s), Arg::I(*v)])?;
                }
                Step::ReadState { state, output } => {
                    a.mov(dword_ptr(l.at(*output)), 0xDEAD_BEEFu32)?;
                    let args = [Arg::I(*state), Arg::At(*output)];
                    c.com(a, l, DEVICE, DEV7_GET_RENDER_STATE, &args)?;
                }
                Step::Stage(s, v) => {
                    let args = [Arg::I(0), Arg::I(*s), Arg::I(*v)];
                    c.com(a, l, DEVICE, DEV7_SET_TEXTURE_STAGE_STATE, &args)?;
                }
                Step::Texture(stage) => {
                    let args = [Arg::I(*stage), Arg::Val(TEXTURE)];
                    c.com(a, l, DEVICE, DEV7_SET_TEXTURE, &args)?;
                }
                Step::Cube(_, filled) => {
                    let at = *draws.next().unwrap();
                    let face_at = at + CUBE_FACE;
                    let args = [Arg::At(at), Arg::At(TEXTURE), Arg::I(0)];
                    c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
                    for face in 0..6 {
                        // The root is the first face, and has the others.
                        let object = if face == 0 {
                            TEXTURE
                        } else {
                            let args = [Arg::At(at + CUBE_CAPS + 16 * face), Arg::At(face_at)];
                            c.com(a, l, TEXTURE, SURF_GET_ATTACHED_SURFACE, &args)?;
                            face_at
                        };
                        let args = [
                            Arg::I(0),
                            Arg::At(TEX_LOCK_DESC),
                            Arg::I(DDLOCK_WAIT),
                            Arg::I(0),
                        ];
                        c.com(a, l, object, SURF_LOCK, &args)?;
                        copy(a, l, at + CUBE_TEXELS + 32 * face, TEX_LOCK_DESC + 0x24, 32)?;
                        c.com(a, l, object, SURF_UNLOCK, &[Arg::I(0)])?;
                    }
                    let mut sampled = TEXTURE;
                    if *filled == Filled::Loaded {
                        // A cube map in video memory of the same faces,
                        // which takes all of them from the filled one.
                        let caps = DDSCAPS_TEXTURE | DDSCAPS_COMPLEX | DDSCAPS_VIDEOMEMORY;
                        a.mov(dword_ptr(l.at(at + 0x68)), caps)?;
                        let args = [Arg::At(at), Arg::At(at + CUBE_LOADED), Arg::I(0)];
                        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
                        let args = [
                            Arg::Val(at + CUBE_LOADED),
                            Arg::I(0),
                            Arg::Val(TEXTURE),
                            Arg::I(0),
                            Arg::I(DDSCAPS2_CUBEMAP_ALLFACES),
                        ];
                        c.com(a, l, DEVICE, DEV7_LOAD, &args)?;
                        sampled = at + CUBE_LOADED;
                    }
                    let args = [Arg::I(0), Arg::Val(sampled)];
                    c.com(a, l, DEVICE, DEV7_SET_TEXTURE, &args)?;
                }
                Step::Key(_) => {
                    let args = [Arg::I(DDCKEY_SRCBLT), Arg::At(KEY)];
                    c.com(a, l, TEXTURE, SURF_SET_COLOR_KEY, &args)?;
                }
                Step::Clear(flags, color) => {
                    checked.push(c.next);
                    let (object, method, count, rects) = if ex {
                        (DEVICE, DEV7_CLEAR, 0, Arg::I(0))
                    } else {
                        (VIEWPORT, VP3_CLEAR2, 1, Arg::At(RECT))
                    };
                    let args = [
                        Arg::I(count),
                        rects,
                        Arg::I(*flags),
                        Arg::I(*color),
                        Arg::I(1.0f32.to_bits()),
                        Arg::I(0),
                    ];
                    c.com(a, l, object, method, &args)?;
                }
                Step::ViewportClear(flags) => {
                    checked.push(c.next);
                    let args = [Arg::I(1), Arg::At(RECT), Arg::I(*flags)];
                    c.com(a, l, VIEWPORT, VP3_CLEAR, &args)?;
                }
                Step::Flip => {
                    let flags = DDFLIP_WAIT | DDFLIP_NOVSYNC;
                    c.com(a, l, FRONT, SURF_FLIP, &[Arg::I(0), Arg::I(flags)])?;
                }
                Step::Fill => {
                    let mut again = a.create_label();
                    a.set_label(&mut again)?;
                    push(a, l, &[Arg::At(FILL_DESC), Arg::At(FILLED), Arg::I(0)])?;
                    a.mov(eax, dword_ptr(l.at(DD)))?;
                    a.push(eax)?;
                    a.mov(eax, dword_ptr(eax))?;
                    a.call(dword_ptr(eax + 4 * DD_CREATE_SURFACE))?;
                    a.test(eax, eax)?;
                    a.jz(again)?;
                }
                Step::DepthFill(_, rect) => {
                    let at = *draws.next().unwrap();
                    let rect = if rect.is_some() {
                        Arg::At(at + 100)
                    } else {
                        Arg::I(0)
                    };
                    let flags = DDBLT_DEPTHFILL | DDBLT_WAIT;
                    let args = [rect, Arg::I(0), Arg::I(0), Arg::I(flags), Arg::At(at)];
                    c.com(a, l, ZBUF, SURF_BLT, &args)?;
                }
                Step::Call(method, numbers, words) => {
                    let at = *draws.next().unwrap();
                    let mut args: Vec<Arg> = numbers.iter().map(|n| Arg::I(*n)).collect();
                    if !words.is_empty() {
                        args.push(Arg::At(at));
                    }
                    c.com(a, l, DEVICE, *method, &args)?;
                }
                Step::World(fvf, _, count) => {
                    let at = *draws.next().unwrap();
                    let args = [
                        Arg::I(D3DPT_TRIANGLELIST),
                        Arg::I(*fvf),
                        Arg::At(at),
                        Arg::I(*count),
                        Arg::I(0),
                    ];
                    c.com(a, l, DEVICE, draw, &args)?;
                }
                Step::IndexedWorld(fvf, words, count, indices) => {
                    let at = *draws.next().unwrap();
                    let args = [
                        Arg::I(D3DPT_TRIANGLELIST),
                        Arg::I(*fvf),
                        Arg::At(at),
                        Arg::I(*count),
                        Arg::At(at + 4 * words.len() as u32),
                        Arg::I(indices.len() as u32),
                        Arg::I(0),
                    ];
                    c.com(a, l, DEVICE, DEV7_DRAW_INDEXED_PRIMITIVE, &args)?;
                }
                Step::Indexed(verts, indices) => {
                    let at = *draws.next().unwrap();
                    let count = verts.len() as u32;
                    let args = [
                        Arg::I(D3DPT_TRIANGLELIST),
                        Arg::I(TL_FVF),
                        Arg::At(at),
                        Arg::I(count),
                        Arg::At(at + 32 * count),
                        Arg::I(indices.len() as u32),
                        Arg::I(0),
                    ];
                    c.com(a, l, DEVICE, DEV7_DRAW_INDEXED_PRIMITIVE, &args)?;
                }
                Step::Draw(verts) | Step::Prims(_, verts) => {
                    let at = *draws.next().unwrap();
                    let kind = match step {
                        Step::Prims(kind, _) => *kind,
                        _ => D3DPT_TRIANGLELIST,
                    };
                    c.com(
                        a,
                        l,
                        DEVICE,
                        draw,
                        &[
                            Arg::I(kind),
                            Arg::I(TL_FVF),
                            Arg::At(at),
                            Arg::I(verts.len() as u32),
                            Arg::I(0),
                        ],
                    )?;
                }
            }
        }
        let end = match scene.api {
            Api::D3D5 => DEV2_END_SCENE,
            Api::D3D6 => DEV3_END_SCENE,
            _ => DEV7_END_SCENE,
        };
        c.com(a, l, DEVICE, end, &[])?;
        read_target(a, l, &mut c, bpp)?;
        finish(a, l)
    })
}

/// Lock the render target, note how many calls there were in CALLS, and
/// copy the target's top left 64x64 pixels into PIXELS, a row at a time.
fn read_target(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    bpp: u32,
) -> Result<(), IcedError> {
    c.com(
        a,
        l,
        TARGET,
        SURF_LOCK,
        &[
            Arg::I(0),
            Arg::At(LOCK_DESC),
            Arg::I(DDLOCK_WAIT),
            Arg::I(0),
        ],
    )?;
    a.mov(dword_ptr(l.at(CALLS)), c.next)?;
    let row_bytes = 64 * bpp / 8;
    a.mov(esi, dword_ptr(l.at(LOCK_DESC + 0x24)))?;
    a.mov(edi, l.at(PIXELS) as u32)?;
    a.mov(edx, 64)?;
    a.cld()?;
    let mut row = a.create_label();
    a.set_label(&mut row)?;
    a.mov(ecx, row_bytes / 4)?;
    a.rep().movsd()?;
    a.add(esi, dword_ptr(l.at(LOCK_DESC + 0x10)))?;
    a.sub(esi, row_bytes)?;
    a.dec(edx)?;
    a.jnz(row)?;
    Ok(())
}

/// The render target's pixels after `scene`, row after row, 5-6-5,
/// once every call in it succeeded.
fn draw_scene(test: &str, scene: &Scene) -> Vec<u16> {
    let (r, pixels) = clear_scene(test, scene);
    assert!(r.iter().all(|&hr| hr == 0), "Clear results: {r:X?}");
    pixels
}

/// The results of `scene`'s Clear and ViewportClear steps, and the
/// render target's pixels after it, once every other call succeeded.
fn clear_scene(test: &str, scene: &Scene) -> (Vec<u32>, Vec<u16>) {
    clear_scene_on(test, scene, false)
}

/// The same scene drawn by a ToadForce's HAL.
fn draw_scene_toadforce(test: &str, scene: &Scene) -> Vec<u16> {
    let (r, pixels) = clear_scene_on(test, scene, true);
    assert!(r.iter().all(|&hr| hr == 0), "Clear results: {r:X?}");
    pixels
}

/// The render target's pixels after `scene` on a ToadForce in a 32-bit
/// mode, X8R8G8B8.
fn draw_scene32_toadforce(test: &str, scene: &Scene) -> Vec<u32> {
    let (exe, data) = scene_program_in(scene, 32);
    let mut cpu = machine_toadforce(test, exe);
    run_until_done(&mut cpu, data);
    let n = peek(&cpu, data + CALLS);
    let r = results(&cpu, data, n);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    drew_on_the_card(&cpu, scene);
    (0..64 * 64)
        .map(|i| peek(&cpu, data + PIXELS + 4 * i) & 0xFF_FFFF)
        .collect()
}

/// The card drew the scene's primitives, and took every command of the
/// HAL's.
fn drew_on_the_card(cpu: &Cpu, scene: &Scene) {
    let counts = cpu.bus.toadforce.as_ref().unwrap().counts();
    assert_eq!(counts.rejected, 0);
    let draws = scene
        .steps
        .iter()
        .filter(|step| {
            matches!(
                step,
                Step::Draw(_)
                    | Step::Prims(..)
                    | Step::World(..)
                    | Step::Indexed(..)
                    | Step::IndexedWorld(..)
            )
        })
        .count() as u64;
    let transformed = scene
        .steps
        .iter()
        .filter(|step| match step {
            Step::World(fvf, ..) | Step::IndexedWorld(fvf, ..) => fvf & 0xE != D3DFVF_XYZRHW,
            _ => false,
        })
        .count() as u64;
    // The card transforms the vertices that aren't transformed.
    assert_eq!(counts.transformed, transformed, "{counts:?}");
    assert!(counts.draws >= draws, "{counts:?}");
    assert!(draws == 0 || counts.primitives > 0, "{counts:?}");
}

fn clear_scene_on(test: &str, scene: &Scene, toadforce: bool) -> (Vec<u32>, Vec<u16>) {
    let run = run_scene_on(test, scene, toadforce);
    (run.cleared, run.pixels)
}

/// A scene that a program ran to its end.
struct SceneRun {
    cpu: Box<Cpu>,
    /// Where the program's data is.
    data: u32,
    /// The results of the scene's Clear and ViewportClear steps.
    cleared: Vec<u32>,
    /// The render target's pixels, row after row, 5-6-5.
    pixels: Vec<u16>,
}

/// `scene` run on a machine with its 3dfx card, or with a ToadForce
/// that drew it with `toadforce`, once every call but its Clear and
/// ViewportClear steps succeeded.
fn run_scene_on(test: &str, scene: &Scene, toadforce: bool) -> SceneRun {
    let run = run_scene_anyhow(test, scene, toadforce);
    if toadforce {
        drew_on_the_card(&run.cpu, scene);
    }
    run
}

/// The same, whether the ToadForce or the pipeline transformed the
/// vertices.
fn run_scene_anyhow(test: &str, scene: &Scene, toadforce: bool) -> SceneRun {
    let mut checked = Vec::new();
    let (exe, data) = scene_program_with(scene, 16, false, &mut checked);
    let mut cpu = if toadforce {
        machine_toadforce(test, exe)
    } else {
        machine_with(test, scene.card, exe)
    };
    run_until_done(&mut cpu, data);
    let n = peek(&cpu, data + CALLS);
    let r = results(&cpu, data, n);
    let mut others = (1..n).filter(|i| !checked.contains(i));
    assert!(others.all(|i| r[i as usize] == 0), "results: {r:X?}");
    let pixels = (0..64 * 64)
        .map(|i| {
            let at = data + PIXELS + 2 * i;
            (peek(&cpu, at & !3) >> (8 * (at & 2))) as u16
        })
        .collect();
    let cleared = checked.iter().map(|&i| r[i as usize]).collect();
    SceneRun {
        cpu,
        data,
        cleared,
        pixels,
    }
}

/// The render target's pixels after `scene` in a 32-bit mode, row
/// after row, X8R8G8B8.
fn draw_scene32(test: &str, scene: &Scene) -> Vec<u32> {
    let (exe, data) = scene_program_in(scene, 32);
    let mut cpu = machine_with(test, scene.card, exe);
    run_until_done(&mut cpu, data);
    let n = peek(&cpu, data + CALLS);
    let r = results(&cpu, data, n);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    (0..64 * 64)
        .map(|i| peek(&cpu, data + PIXELS + 4 * i) & 0xFF_FFFF)
        .collect()
}

/// The 5-6-5 pixel at (x, y) as 8-bit red, green and blue.
fn rgb(pixels: &[u16], x: usize, y: usize) -> [u32; 3] {
    rgb565(pixels[y * 64 + x])
}

/// Expand an RGB565 pixel to 8 bits per channel.
fn rgb565(pixel: u16) -> [u32; 3] {
    let p = u32::from(pixel);
    let (r, g, b) = (p >> 11, (p >> 5) & 0x3F, p & 0x1F);
    [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]
}

/// Whether each channel of `got` is within `tolerance` of `want`.
fn near(got: [u32; 3], want: [u32; 3], tolerance: u32) -> bool {
    got.iter()
        .zip(want)
        .all(|(&g, w)| g.abs_diff(w) <= tolerance)
}

#[track_caller]
fn assert_rgb(pixels: &[u16], x: usize, y: usize, want: [u32; 3], tolerance: u32) {
    let got = rgb(pixels, x, y);
    assert!(
        near(got, want, tolerance),
        "pixel ({x}, {y}): {got:?}, expected {want:?}"
    );
}

const RED: u32 = 0xFFFF_0000;
const GREEN: u32 = 0xFF00_FF00;
const BLUE: u32 = 0xFF00_00FF;
const WHITE: u32 = 0xFFFF_FFFF;

/// A triangle with a red, a green and a blue corner, over most of the
/// target's top left half.
fn corners() -> Vec<Tl> {
    vec![
        tl(4.0, 4.0, 0.5, RED),
        tl(60.0, 4.0, 0.5, GREEN),
        tl(4.0, 60.0, 0.5, BLUE),
    ]
}

#[test]
fn a_flat_shaded_triangle_has_its_first_vertex_color() {
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: 0xFF00_0080,
        zbuffer: None,
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![Step::State(RS_SHADEMODE, 1), Step::Draw(corners())],
    };
    let p = draw_scene("flat", &scene);
    for (x, y) in [(8, 8), (40, 10), (10, 40), (20, 20)] {
        assert_rgb(&p, x, y, [255, 0, 0], 0);
    }
    // Outside the triangle, the clear color.
    assert_rgb(&p, 60, 60, [0, 0, 0x84], 4);
    assert_rgb(&p, 0, 0, [0, 0, 0x84], 4);
}

/// A scene cleared to blue with `steps` after it, on a target with a
/// 16-bit z-buffer or none.
fn clear_test_scene(api: Api, zbuffer: bool, steps: Vec<Step>) -> Scene {
    Scene {
        api,
        card: None,
        clear: 0xFF00_00FF,
        zbuffer: zbuffer.then_some(1.0),
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps,
    }
}

/// IDirect3DDevice7's Clear and IDirect3DViewport3's Clear2 of a depth
/// buffer or a stencil on a target without a depth buffer fail with
/// D3DERR_ZBUFFER_NOTPRESENT and leave the target as it was, the
/// target's own clear in the same call included. DirectX 7 on Windows
/// 95 with a Voodoo3 does this with the HAL and the RGB device, and so
/// does Windows 11 (issue 616).
#[test]
fn a_clear_of_a_missing_depth_buffer_fails_and_clears_nothing() {
    for (test, api) in [("nozclear7", Api::D3D7), ("nozclear6", Api::D3D6)] {
        let steps = vec![
            Step::Clear(D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, RED),
            Step::Clear(D3DCLEAR_ZBUFFER, RED),
            Step::Clear(D3DCLEAR_TARGET | D3DCLEAR_STENCIL, RED),
        ];
        let (r, p) = clear_scene(test, &clear_test_scene(api, false, steps));
        assert_eq!(r, [D3DERR_ZBUFFER_NOTPRESENT; 3], "{test}");
        assert_rgb(&p, 0, 0, [0, 0, 0xFF], 4);
        assert_rgb(&p, 63, 63, [0, 0, 0xFF], 4);
        // The target alone clears.
        let steps = vec![Step::Clear(D3DCLEAR_TARGET, RED)];
        let (r, p) = clear_scene(test, &clear_test_scene(api, false, steps));
        assert_eq!(r, [0], "{test}");
        assert_rgb(&p, 0, 0, [0xFF, 0, 0], 4);
    }
}

/// With a depth buffer, which has no stencil bits, a clear of the
/// stencil fails with D3DERR_STENCILBUFFER_NOTPRESENT and clears
/// nothing, and one of the target and the depth buffer clears both.
#[test]
fn a_clear_of_a_missing_stencil_fails_and_clears_nothing() {
    for (test, api) in [("nostencil7", Api::D3D7), ("nostencil6", Api::D3D6)] {
        let steps = vec![Step::Clear(D3DCLEAR_TARGET | D3DCLEAR_STENCIL, RED)];
        let (r, p) = clear_scene(test, &clear_test_scene(api, true, steps));
        assert_eq!(r, [D3DERR_STENCILBUFFER_NOTPRESENT], "{test}");
        assert_rgb(&p, 0, 0, [0, 0, 0xFF], 4);
        let steps = vec![Step::Clear(D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, RED)];
        let (r, p) = clear_scene(test, &clear_test_scene(api, true, steps));
        assert_eq!(r, [0], "{test}");
        assert_rgb(&p, 0, 0, [0xFF, 0, 0], 4);
    }
}

/// A ToadForce draws stencil, and its EnumZBufferFormats gives a
/// 32-bit format with 8 bits of it. A z-buffer of that format keeps its
/// stencil bits: Clear with D3DCLEAR_STENCIL succeeds and clears all
/// three, as No One Lives Forever clears each frame, and the stencil
/// test then reads the value the Clear wrote.
#[test]
fn a_toadforce_clears_and_tests_the_stencil_of_a_z_buffer_with_one() {
    const RS_STENCILENABLE: u32 = 52;
    const RS_STENCILFUNC: u32 = 56;
    const RS_STENCILREF: u32 = 57;
    const D3DCMP_EQUAL: u32 = 3;
    let steps = vec![
        Step::Clear(D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER | D3DCLEAR_STENCIL, BLUE),
        Step::State(RS_STENCILENABLE, 1),
        Step::State(RS_STENCILFUNC, D3DCMP_EQUAL),
        // The Clear wrote 0: a quad that wants 1 draws nothing.
        Step::State(RS_STENCILREF, 1),
        Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.5, RED)),
        Step::State(RS_STENCILREF, 0),
        Step::Draw(quad(32.0, 0.0, 64.0, 64.0, 0.5, GREEN)),
    ];
    let scene = clear_test_scene(Api::D3D7, true, steps);
    let mut checked = Vec::new();
    let (exe, data) = scene_program_with(&scene, 32, true, &mut checked);
    let mut cpu = machine_toadforce("stencil_clear", exe);
    run_until_done(&mut cpu, data);
    let n = peek(&cpu, data + CALLS);
    let r = results(&cpu, data, n);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    assert_eq!(checked.len(), 1);
    drew_on_the_card(&cpu, &scene);
    let pixel = |x: u32, y: u32| peek(&cpu, data + PIXELS + 4 * (64 * y + x)) & 0xFF_FFFF;
    assert_eq!(pixel(16, 32), 0x0000FF);
    assert_eq!(pixel(48, 32), 0x00FF00);
}

/// The viewport's older Clear, unlike Clear2, clears the target of one
/// without a depth buffer and succeeds when asked for the depth buffer
/// too, as Windows 95's DirectX 7 and Windows 11 do.
#[test]
fn the_viewports_clear_skips_a_missing_depth_buffer() {
    let steps = vec![Step::ViewportClear(D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER)];
    let (r, p) = clear_scene("vpclear", &clear_test_scene(Api::D3D6, false, steps));
    assert_eq!(r, [0]);
    assert_rgb(&p, 0, 0, [0, 0, 0], 0);
    assert_rgb(&p, 63, 63, [0, 0, 0], 0);
}

/// The HAL on a Voodoo3 leaves the card's second lookup table, the one
/// Glide loads its gamma into, linear, where Glide's grSstWinOpen loads
/// 1.3. The table is the overlay's, which only Glide's display shows:
/// Direct3D's picture is the desktop, with the overlay off.
#[test]
fn direct3d_on_a_voodoo3_leaves_glides_gamma_table_linear() {
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: 0xFF00_0080,
        zbuffer: None,
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![Step::Draw(corners())],
    };
    let (exe, data) = scene_program(&scene);
    let mut cpu = machine("linear_gamma", exe);
    run_until_done(&mut cpu, data);
    let card = cpu.bus.voodoo.as_ref().unwrap().banshee().unwrap();
    for i in 0..256 {
        assert_eq!(card.clut[256 + i], (i * 0x01_0101) as u32, "entry {i}");
    }
    use rust_dos::voodoo::banshee::{
        VID_PROC_CFG, VIDPROC_DESKTOP_CLUT_SEL, VIDPROC_OVERLAY_ENABLE,
    };
    let cfg = card.reg(VID_PROC_CFG);
    assert_eq!(cfg & VIDPROC_OVERLAY_ENABLE, 0, "the overlay is off");
    assert_eq!(cfg & VIDPROC_DESKTOP_CLUT_SEL, 0, "the desktop's table");
}

#[test]
fn a_gouraud_shaded_triangle_blends_its_corners() {
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: 0,
        zbuffer: None,
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![Step::Draw(corners())],
    };
    let p = draw_scene("gouraud", &scene);
    // Near each corner, mostly its color; between them, all three.
    assert_rgb(&p, 5, 5, [255, 0, 0], 16);
    assert_rgb(&p, 57, 5, [0, 255, 0], 24);
    assert_rgb(&p, 5, 57, [0, 0, 255], 24);
    assert_rgb(&p, 22, 22, [85, 85, 85], 24);
    assert_rgb(&p, 60, 60, [0, 0, 0], 0);
}

#[test]
fn direct3d_6_clears_through_its_viewport_and_draws() {
    let scene = Scene {
        api: Api::D3D6,
        card: None,
        clear: 0xFF00_0080,
        zbuffer: None,
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![Step::Draw(corners())],
    };
    let p = draw_scene("d3d6", &scene);
    assert_rgb(&p, 5, 5, [255, 0, 0], 16);
    assert_rgb(&p, 22, 22, [85, 85, 85], 24);
    assert_rgb(&p, 60, 60, [0, 0, 0x84], 4);
}

#[test]
fn a_textured_quad_shows_its_texels() {
    // Red, green, blue and white quarters.
    let texels = std::array::from_fn(|i| match (i % 8 >= 4, i / 8 >= 4) {
        (false, false) => 0xF800,
        (true, false) => 0x07E0,
        (false, true) => 0x001F,
        (true, true) => 0xFFFF,
    });
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: 0,
        zbuffer: None,
        texture: Some(texels),
        texture_alpha: false,
        texture_system: false,
        steps: vec![Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, WHITE))],
    };
    let p = draw_scene("textured", &scene);
    assert_rgb(&p, 16, 16, [255, 0, 0], 8);
    assert_rgb(&p, 48, 16, [0, 255, 0], 8);
    assert_rgb(&p, 16, 48, [0, 0, 255], 8);
    assert_rgb(&p, 48, 48, [255, 255, 255], 8);
    // The last column and row are the quad's too.
    assert_rgb(&p, 63, 0, [0, 255, 0], 8);
    assert_rgb(&p, 63, 63, [255, 255, 255], 8);
}

#[test]
fn the_address_state_of_a_stage_sets_both_directions() {
    // D3DTSS_ADDRESS (12) is ADDRESSU and ADDRESSV at once. Giants sets
    // D3DTADDRESS_CLAMP with it for the tiles of its title picture. The
    // texture's first column and row are red and the rest is green, and
    // the quad's coordinates run from 1 to 2: wrapped, they repeat the
    // texture and its red edges, and clamped they stay on its last
    // texel.
    let texels = std::array::from_fn(|i| match (i % 8, i / 8) {
        (0, _) | (_, 0) => 0xF800,
        _ => 0x07E0,
    });
    let at = |x: f32, y: f32| Tl {
        u: 1.0 + x / 64.0,
        v: 1.0 + y / 64.0,
        ..tl(x, y, 0.5, WHITE)
    };
    let (a, b) = (at(0.0, 0.0), at(64.0, 0.0));
    let (c, d) = (at(0.0, 64.0), at(64.0, 64.0));
    let draw = |address: Option<u32>| {
        let mut steps: Vec<Step> = address.map(|a| Step::Stage(12, a)).into_iter().collect();
        steps.push(Step::Draw(vec![a, b, c, b, d, c]));
        let scene = Scene {
            api: Api::D3D7,
            card: None,
            clear: 0,
            zbuffer: None,
            texture: Some(texels),
            texture_alpha: false,
            texture_system: false,
            steps,
        };
        draw_scene("stage_address", &scene)
    };
    let wrapped = draw(None);
    assert_rgb(&wrapped, 2, 32, [255, 0, 0], 8);
    assert_rgb(&wrapped, 32, 2, [255, 0, 0], 8);
    assert_rgb(&wrapped, 32, 32, [0, 255, 0], 8);
    let clamped = draw(Some(3));
    for (x, y) in [(2, 32), (32, 2), (32, 32)] {
        assert_rgb(&clamped, x, y, [0, 255, 0], 8);
    }
}

#[test]
fn a_texel_centred_on_each_pixel_is_the_one_the_pixel_samples() {
    // Direct3D puts a pixel's centre on its integer coordinates. The 8x8
    // texture over 8x8 pixels, u and v from 0.5/8 to 8.5/8, puts each
    // texel's centre on a pixel's, as Drakan's menu sky does: the last
    // column and row sample the last texels. Sampled half a pixel
    // further on, where the card has a pixel's centre, they would sample
    // 1, which wraps to the first texels.
    let texels = std::array::from_fn(|i| match (i % 8, i / 8) {
        (0, _) | (_, 0) => 0xF800,
        _ => 0x07E0,
    });
    let at = |x: f32, y: f32| Tl {
        u: (x + 0.5) / 8.0,
        v: (y + 0.5) / 8.0,
        ..tl(x, y, 0.5, WHITE)
    };
    let (a, b) = (at(0.0, 0.0), at(8.0, 0.0));
    let (c, d) = (at(0.0, 8.0), at(8.0, 8.0));
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: 0,
        zbuffer: None,
        texture: Some(texels),
        texture_alpha: false,
        texture_system: false,
        steps: vec![Step::Draw(vec![a, b, c, b, d, c])],
    };
    let p = draw_scene("texel_centres", &scene);
    assert_rgb(&p, 0, 4, [255, 0, 0], 8);
    assert_rgb(&p, 4, 0, [255, 0, 0], 8);
    for (x, y) in [(1, 1), (7, 4), (4, 7), (7, 7)] {
        assert_rgb(&p, x, y, [0, 255, 0], 8);
    }
    // Nothing past the quad.
    assert_rgb(&p, 8, 4, [0, 0, 0], 8);
    assert_rgb(&p, 4, 8, [0, 0, 0], 8);
}

#[test]
fn points_and_lines_light_the_pixels_3dfxs_driver_lights() {
    // What 3dfx's own Direct3D driver (4.12.01.0666, Voodoo 3, in 86Box)
    // draws for these, read back pixel by pixel: a point lights the
    // pixel whose centre is nearest, the left or upper one when it is
    // half way between two (10.5 lights 10, 10.6 lights 11), and a line
    // along a whole coordinate lights that row or column.
    let point = |x: f32, y: f32| tl(x, y, 0.5, WHITE);
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: 0,
        zbuffer: None,
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::Prims(
                D3DPT_POINTLIST,
                vec![
                    point(2.0, 2.0),
                    point(6.4, 6.4),
                    point(10.5, 10.5),
                    point(14.6, 14.6),
                ],
            ),
            Step::Prims(D3DPT_LINELIST, vec![point(20.0, 30.0), point(40.0, 30.0)]),
            Step::Prims(D3DPT_LINELIST, vec![point(50.0, 20.0), point(50.0, 40.0)]),
        ],
    };
    let p = draw_scene("points_and_lines", &scene);
    let lit = |x: usize, y: usize| p[y * 64 + x] != 0;
    for (x, y) in [(2, 2), (6, 6), (10, 10), (15, 15)] {
        assert!(lit(x, y), "pixel ({x}, {y})");
    }
    for (x, y) in [(3, 3), (7, 7), (11, 11), (14, 14)] {
        assert!(!lit(x, y), "pixel ({x}, {y}) lit");
    }
    assert!(lit(25, 30) && !lit(25, 29) && !lit(25, 31));
    assert!(lit(50, 25) && !lit(49, 25) && !lit(51, 25));
}

#[test]
fn blending_by_the_current_alpha_on_stage_0_blends_by_the_diffuse_alpha() {
    // White and blue halves, on a red quad with a diffuse alpha of 0x40:
    // a quarter of the texture and three quarters of the red, with
    // BLENDDIFFUSEALPHA and with BLENDCURRENTALPHA, whose current color
    // on stage 0 is the diffuse one.
    let texels = std::array::from_fn(|i| if i % 8 < 4 { 0xFFFF } else { 0x001F });
    for op in [TOP_BLENDDIFFUSEALPHA, TOP_BLENDCURRENTALPHA] {
        let scene = Scene {
            api: Api::D3D7,
            card: None,
            clear: 0,
            zbuffer: None,
            texture: Some(texels),
            texture_alpha: false,
            texture_system: false,
            steps: vec![
                Step::Stage(TSS_COLOROP, op),
                Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, 0x40FF_0000)),
            ],
        };
        let p = draw_scene(&format!("blend_alpha{op}"), &scene);
        assert_rgb(&p, 16, 32, [255, 64, 64], 8);
        assert_rgb(&p, 48, 32, [191, 0, 64], 8);
    }
}

/// Stage 0 off, with a texture bound and ALPHAOP still naming it, draws
/// the diffuse color and alpha alone, as Croc 2's plain triangles have
/// it (#4706). A blue texture with alpha 1 on a red quad with alpha
/// 0x80, over black: half red, where the texture would show as blue or
/// its alpha as full red.
fn check_stage_0_off(name: &str, api: Api, toadforce: bool) {
    for op in [TOP_DISABLE, TOP_SELECTARG1, TOP_MODULATE] {
        let scene = Scene {
            api,
            card: None,
            clear: 0,
            zbuffer: None,
            texture: Some([0xF00F; 64]),
            texture_alpha: true,
            texture_system: false,
            steps: vec![
                Step::State(RS_ALPHABLENDENABLE, 1),
                Step::State(RS_SRCBLEND, 5),
                Step::State(RS_DESTBLEND, 6),
                Step::Stage(TSS_COLOROP, TOP_DISABLE),
                Step::Stage(TSS_ALPHAOP, op),
                Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, 0x80FF_0000)),
            ],
        };
        let p = if toadforce {
            draw_scene_toadforce(name, &scene)
        } else {
            draw_scene(name, &scene)
        };
        assert_rgb(&p, 32, 32, [128, 0, 0], 8);
    }
}

/// ALPHAOP DISABLE under a COLOROP that is on leaves the diffuse alpha:
/// a white texture with alpha 0x88 over black, selected, blends by the
/// quad's 0x40 (fixtures/probe-d3d-stage-disable).
fn check_alphaop_off(name: &str, api: Api, toadforce: bool) {
    let scene = Scene {
        api,
        card: None,
        clear: 0,
        zbuffer: None,
        texture: Some([0x8FFF; 64]),
        texture_alpha: true,
        texture_system: false,
        steps: vec![
            Step::State(RS_ALPHABLENDENABLE, 1),
            Step::State(RS_SRCBLEND, 5),
            Step::State(RS_DESTBLEND, 6),
            Step::Stage(TSS_COLOROP, TOP_SELECTARG1),
            Step::Stage(TSS_ALPHAOP, TOP_DISABLE),
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, 0x40FF_0000)),
        ],
    };
    let p = if toadforce {
        draw_scene_toadforce(name, &scene)
    } else {
        draw_scene(name, &scene)
    };
    assert_rgb(&p, 32, 32, [64; 3], 8);
}

/// The alpha of two textures, as 3dfx's drivers for the Voodoo3 draw it
/// (fixtures/probe-d3d-stage-disable, "two stages"): a stage 1 that is off
/// leaves the diffuse alpha, and so does an operation on the diffuse alpha
/// and the texture's, in this order. A stage 0 that is off leaves what
/// stage 1 makes of the textures' alphas, and the diffuse alpha comes in
/// only where stage 1 names it. The texture is white with alpha 0x88, on
/// both stages, and the quad's alpha 0xC0.
#[test]
fn alphaops_off_with_two_textures_voodoo3() {
    const DIFFUSE: u32 = 0;
    const CURRENT: u32 = 1;
    const TEXTURE: u32 = 2;
    for (first, second, [argument_1, argument_2], alpha) in [
        (TOP_DISABLE, TOP_DISABLE, [TEXTURE, CURRENT], 0xC0),
        (TOP_SELECTARG1, TOP_DISABLE, [TEXTURE, CURRENT], 0xC0),
        (TOP_DISABLE, TOP_SELECTARG1, [TEXTURE, CURRENT], 0x88),
        (TOP_DISABLE, TOP_SELECTARG2, [TEXTURE, CURRENT], 0x88),
        (TOP_DISABLE, TOP_MODULATE, [TEXTURE, CURRENT], 0x48),
        (TOP_SELECTARG1, TOP_MODULATE, [TEXTURE, CURRENT], 0x48),
        (TOP_DISABLE, TOP_SELECTARG2, [TEXTURE, DIFFUSE], 0xC0),
        (TOP_SELECTARG1, TOP_SELECTARG2, [TEXTURE, DIFFUSE], 0xC0),
        (TOP_DISABLE, TOP_MODULATE, [TEXTURE, DIFFUSE], 0x66),
        (TOP_SELECTARG1, TOP_MODULATE, [TEXTURE, DIFFUSE], 0x66),
        (TOP_SELECTARG2, TOP_SELECTARG2, [DIFFUSE, TEXTURE], 0xC0),
        (TOP_SELECTARG1, TOP_MODULATE, [DIFFUSE, TEXTURE], 0xC0),
    ] {
        let stage_1 = |s, v| Step::Call(DEV7_SET_TEXTURE_STAGE_STATE, vec![1, s, v], vec![]);
        let scene = Scene {
            api: Api::D3D7,
            card: None,
            clear: 0,
            zbuffer: None,
            texture: Some([0x8FFF; 64]),
            texture_alpha: true,
            texture_system: false,
            steps: vec![
                Step::State(RS_ALPHABLENDENABLE, 1),
                Step::State(RS_SRCBLEND, 5),
                Step::State(RS_DESTBLEND, 6),
                Step::Texture(1),
                Step::Stage(TSS_COLOROP, TOP_SELECTARG1),
                Step::Stage(TSS_ALPHAOP, first),
                stage_1(TSS_COLOROP, TOP_MODULATE),
                stage_1(TSS_ALPHAOP, second),
                stage_1(TSS_ALPHAARG1, argument_1),
                stage_1(TSS_ALPHAARG2, argument_2),
                Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, 0xC0FF_0000)),
            ],
        };
        let p = draw_scene("two_alphaops_off_voodoo3", &scene);
        assert_rgb(&p, 32, 32, [alpha; 3], 8);
    }
}

#[test]
fn an_alphaop_off_leaves_the_diffuse_alpha_voodoo3() {
    check_alphaop_off("alphaop_off_voodoo3", Api::D3D7, false);
}

#[test]
fn an_alphaop_off_leaves_the_diffuse_alpha_toadforce() {
    check_alphaop_off("alphaop_off_toadforce", Api::D3D7, true);
}

#[test]
fn an_alphaop_off_leaves_the_diffuse_alpha_rgb() {
    check_alphaop_off("alphaop_off_rgb", Api::D3D7Rgb, false);
}

#[test]
fn stage_0_off_draws_no_texture_voodoo3() {
    check_stage_0_off("stage_0_off_voodoo3", Api::D3D7, false);
}

#[test]
fn stage_0_off_draws_no_texture_toadforce() {
    check_stage_0_off("stage_0_off_toadforce", Api::D3D7, true);
}

#[test]
fn stage_0_off_draws_no_texture_rgb() {
    check_stage_0_off("stage_0_off_rgb", Api::D3D7Rgb, false);
}

/// The steps that blend a scene by its alpha over the target, and give
/// stage 0 BLENDDIFFUSEALPHA and the alpha operation `op` of `a1` and
/// `a2`, with the texture factor `factor`.
fn diffuse_alpha_blend_steps(op: u32, a1: u32, a2: u32, factor: u32) -> Vec<Step> {
    vec![
        Step::State(RS_ALPHABLENDENABLE, 1),
        Step::State(RS_SRCBLEND, 5),
        Step::State(RS_DESTBLEND, 6),
        Step::State(RS_TEXTUREFACTOR, factor),
        Step::Stage(TSS_COLOROP, TOP_BLENDDIFFUSEALPHA),
        Step::Stage(TSS_ALPHAOP, op),
        Step::Stage(TSS_ALPHAARG1, a1),
        Step::Stage(TSS_ALPHAARG2, a2),
    ]
}

#[test]
fn blending_by_the_diffuse_alpha_ignores_the_texture_factor_of_the_alpha() {
    // A white texture of alpha 0x88 on a red quad, with alpha operations
    // that take the texture factor. The color blends the white and the
    // red by the diffuse alpha (#492), and then over black by the
    // stage's alpha. With a diffuse alpha of 0x40 the color is
    // (255, 64, 64), and the factor's alpha of 0xC0 would make it
    // (255, 191, 191); with 0xC0 and 0x40 it is the other way round.
    // The cases with the diffuse alpha as an argument run under an alpha
    // test too, which passes every pixel here.
    #[rustfmt::skip]
    let cases = [
        // 0x88 by 0xC0: about 0x66.
        (TOP_MODULATE, TA_TEXTURE, TA_TFACTOR, 0x40, 0xC0, false, [102, 26, 26]),
        // 0x40 by 0xC0: about 0x30.
        (TOP_MODULATE, TA_DIFFUSE, TA_TFACTOR, 0x40, 0xC0, false, [48, 12, 12]),
        (TOP_MODULATE, TA_DIFFUSE, TA_TFACTOR, 0x40, 0xC0, true, [48, 12, 12]),
        // 0xC0 by 0xC0: about 0x90.
        (TOP_MODULATE, TA_TFACTOR, TA_TFACTOR, 0x40, 0xC0, false, [145, 36, 36]),
        // 0x40 and 0xC0: 0xFF, clamped.
        (TOP_ADD, TA_DIFFUSE, TA_TFACTOR, 0x40, 0xC0, false, [255, 64, 64]),
        (TOP_ADD, TA_DIFFUSE, TA_TFACTOR, 0x40, 0xC0, true, [255, 64, 64]),
        // 0xC0 less 0x40: 0x80.
        (TOP_SUBTRACT, TA_DIFFUSE, TA_TFACTOR, 0xC0, 0x40, false, [128, 96, 96]),
        (TOP_SUBTRACT, TA_DIFFUSE, TA_TFACTOR, 0xC0, 0x40, true, [128, 96, 96]),
    ];
    for (i, (op, a1, a2, diffuse, factor, tested, want)) in cases.into_iter().enumerate() {
        let mut steps = diffuse_alpha_blend_steps(op, a1, a2, factor << 24 | 0xFF_FFFF);
        if tested {
            steps.extend([
                Step::State(RS_ALPHATESTENABLE, 1),
                Step::State(RS_ALPHAFUNC, 5),
                Step::State(RS_ALPHAREF, 0),
            ]);
        }
        let color = diffuse << 24 | 0xFF_0000;
        steps.push(Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, color)));
        let scene = Scene {
            api: Api::D3D7,
            card: None,
            clear: 0,
            zbuffer: None,
            texture: Some([0x8FFF; 64]),
            texture_alpha: true,
            texture_system: false,
            steps,
        };
        let p = draw_scene(&format!("blend_diffuse_alpha_tfactor_color{i}"), &scene);
        assert_rgb(&p, 32, 32, want, 8);
    }
}

#[test]
fn blending_by_the_diffuse_alpha_keeps_the_alpha_of_the_texture_factor() {
    // The alpha operations with the texture factor under
    // BLENDDIFFUSEALPHA, white over black, which shows the alpha: the
    // texture's is 0x88, the diffuse 0x40 and the factor's 0x60.
    let cases = [
        (TOP_MODULATE, TA_TEXTURE, TA_TFACTOR, 51),
        (TOP_MODULATE, TA_DIFFUSE, TA_TFACTOR, 24),
        (TOP_MODULATE, TA_TFACTOR, TA_TFACTOR, 36),
        (TOP_ADD, TA_DIFFUSE, TA_TFACTOR, 160),
        (TOP_ADD, TA_TEXTURE, TA_TFACTOR, 232),
        (TOP_SUBTRACT, TA_TEXTURE, TA_TFACTOR, 40),
        (TOP_SUBTRACT, TA_TFACTOR, TA_DIFFUSE, 32),
        (TOP_SELECTARG1, TA_TFACTOR, TA_DIFFUSE, 96),
    ];
    for (i, (op, a1, a2, alpha)) in cases.into_iter().enumerate() {
        let mut steps = diffuse_alpha_blend_steps(op, a1, a2, 0x60FF_FFFF);
        steps.push(Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, 0x40FF_FFFF)));
        let scene = Scene {
            api: Api::D3D7,
            card: None,
            clear: 0,
            zbuffer: None,
            texture: Some([0x8FFF; 64]),
            texture_alpha: true,
            texture_system: false,
            steps,
        };
        let p = draw_scene(&format!("blend_diffuse_alpha_tfactor{i}"), &scene);
        assert_rgb(&p, 32, 32, [alpha; 3], 8);
    }
}

#[test]
fn blending_by_the_diffuse_alpha_keeps_the_alpha_test_on_the_texture() {
    // A white texture of alpha 0 in its left half and 1 in its right,
    // with the alpha the texture's by the texture factor's and the
    // alpha test passing what is above 0: the left half stays out.
    let texels = std::array::from_fn(|i| if i % 8 < 4 { 0x0FFF } else { 0xFFFF });
    let mut steps = diffuse_alpha_blend_steps(TOP_MODULATE, TA_TEXTURE, TA_TFACTOR, 0x60FF_FFFF);
    steps[0] = Step::State(RS_ALPHABLENDENABLE, 0);
    steps.extend([
        Step::State(RS_ALPHATESTENABLE, 1),
        Step::State(RS_ALPHAFUNC, 5),
        Step::State(RS_ALPHAREF, 0),
        Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, 0x40FF_FFFF)),
    ]);
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: BLUE,
        zbuffer: None,
        texture: Some(texels),
        texture_alpha: true,
        texture_system: false,
        steps,
    };
    let p = draw_scene("blend_diffuse_alpha_tfactor_test", &scene);
    assert_rgb(&p, 16, 32, [0, 0, 255], 4);
    assert_rgb(&p, 48, 32, [255, 255, 255], 8);
}

#[test]
fn a_texture_draws_after_its_program_fills_video_memory() {
    // Unreal makes textures in video memory until there is none left,
    // after it makes its device and before it draws: the card's own
    // copies of textures still have room.
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: 0,
        zbuffer: None,
        texture: Some([0xF800; 64]),
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::Fill,
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, WHITE)),
        ],
    };
    let p = draw_scene("fill_video_memory", &scene);
    assert_rgb(&p, 32, 32, [255, 0, 0], 8);
}

#[test]
fn the_z_buffer_keeps_the_nearer_of_two_quads() {
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: 0,
        zbuffer: Some(1.0),
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::State(RS_ZENABLE, 1),
            Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.25, GREEN)),
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.75, RED)),
        ],
    };
    let p = draw_scene("ztest", &scene);
    assert_rgb(&p, 10, 30, [0, 255, 0], 0);
    assert_rgb(&p, 50, 30, [255, 0, 0], 0);
}

#[test]
fn a_depth_fill_blt_resets_the_z_buffer_in_its_rectangle() {
    // A red quad near the eye, then a Blt that fills the left half of
    // the z-buffer with its farthest depth, as Omikron fills its
    // z-buffer each frame: a green quad behind the red one passes the
    // depth test on the left only. The Voodoo3 fills it with its 3D
    // engine's fastfill of the depth, as the HAL's Clear does.
    let scene = Scene {
        api: Api::D3D6,
        card: None,
        clear: 0,
        zbuffer: Some(1.0),
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::State(RS_ZENABLE, 1),
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.25, RED)),
            Step::DepthFill(0xFFFF, Some([0, 0, 32, 64])),
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.75, GREEN)),
        ],
    };
    let p = draw_scene("depth_fill", &scene);
    assert_rgb(&p, 16, 30, [0, 255, 0], 0);
    assert_rgb(&p, 48, 30, [255, 0, 0], 0);
    // All of it, with no rectangle.
    let scene = Scene {
        steps: vec![
            Step::State(RS_ZENABLE, 1),
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.25, RED)),
            Step::DepthFill(0xFFFF, None),
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.75, GREEN)),
        ],
        ..scene
    };
    let p = draw_scene("depth_fill_all", &scene);
    assert_rgb(&p, 16, 30, [0, 255, 0], 0);
    assert_rgb(&p, 48, 30, [0, 255, 0], 0);
}

/// The card's fastfills over `scene`, from the machine's start.
fn fastfills(test: &str, scene: &Scene) -> u64 {
    let (exe, data) = scene_program_with(scene, 16, false, &mut Vec::new());
    let mut cpu = machine_with(test, scene.card, exe);
    run_until_done(&mut cpu, data);
    cpu.bus.voodoo.as_ref().unwrap().fastfills
}

#[test]
fn a_depth_fill_blt_is_one_fastfill_of_the_card_for_each_rectangle() {
    // The fill is the 3D engine's, as the HAL's Clear: with the CPU's
    // writes instead, the OpenGL renderer reads the rows back and draws
    // the triangles into them in software. The pixels are the same
    // either way, so the card's count of fastfills tells them apart.
    let draw = |z, color| Step::Draw(quad(0.0, 0.0, 64.0, 64.0, z, color));
    let scene = |steps| Scene {
        api: Api::D3D6,
        card: None,
        clear: 0,
        zbuffer: Some(1.0),
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps,
    };
    let plain = scene(vec![
        Step::State(RS_ZENABLE, 1),
        draw(0.25, RED),
        draw(0.75, GREEN),
    ]);
    let base = fastfills("depth_fill_count_plain", &plain);
    let tests = [
        ("depth_fill_count", Some([0, 0, 32, 64])),
        ("depth_fill_count_all", None),
    ];
    for (test, rect) in tests {
        let filled = scene(vec![
            Step::State(RS_ZENABLE, 1),
            draw(0.25, RED),
            Step::DepthFill(0xFFFF, rect),
            draw(0.75, GREEN),
        ]);
        assert_eq!(fastfills(test, &filled), base + 1, "{test}");
    }
}

#[test]
fn a_quad_nearer_than_the_cleared_depth_passes_the_depth_test() {
    // Cleared to 0.5 through the viewport, as Expendable does, then
    // with LESSEQUAL a quad at 0.25 is drawn and one at 0.75 isn't: by
    // Z, and by W while the vertices' fog takes Z.
    for (test, fog) in [("zclear", 0), ("zclear_fog", 1)] {
        let at = |x0: f32, x1: f32, z: f32, rhw: f32, color: u32| {
            quad(x0, 0.0, x1, 64.0, z, color)
                .into_iter()
                .map(|v| Tl { rhw, ..v })
                .collect()
        };
        let scene = Scene {
            api: Api::D3D6,
            card: None,
            clear: RED,
            zbuffer: Some(0.5),
            texture: None,
            texture_alpha: false,
            texture_system: false,
            steps: vec![
                Step::State(RS_ZENABLE, 1),
                Step::State(RS_ZFUNC, 4),
                Step::State(RS_FOGENABLE, fog),
                Step::Draw(at(0.0, 32.0, 0.25, 4.0, GREEN)),
                Step::Draw(at(32.0, 64.0, 0.75, 1.0 / 3.0, BLUE)),
            ],
        };
        let p = draw_scene(test, &scene);
        assert_rgb(&p, 16, 30, [0, 255, 0], 0);
        assert_rgb(&p, 48, 30, [255, 0, 0], 0);
    }
}

/// On the Voodoo3's HAL, a green ground with D3DRENDERSTATE_ZBIAS
/// `ground` and then, with `mark`, a red quad `steps` steps of the
/// 16-bit depth buffer behind it on the left and a blue one a step
/// further on the right, by W or by Z with D3DCMP_LESSEQUAL: whether
/// red and blue were drawn. The quads don't write the depth and are
/// blended.
fn marks_drawn(test: &str, by_w: bool, ground: u32, mark: u32, steps: i32) -> [bool; 2] {
    const RS_ZWRITEENABLE: u32 = 14;
    const RS_ZBIAS: u32 = 47;
    // Each depth is the middle of its step. By W the steps from 0.5 to 1
    // are 1/8192 of 1/w each, and the nearer has the larger 1/w.
    let at = |x0: f32, x1: f32, steps: i32, color: u32| {
        let z = (32768.5 + steps as f32) / 65535.0;
        let rhw = 0.75 + (0.5 - steps as f32) / 8192.0;
        let quad = quad(x0, 0.0, x1, 64.0, z, color);
        Step::Draw(quad.into_iter().map(|v| Tl { rhw, ..v }).collect())
    };
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: 0,
        zbuffer: Some(1.0),
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::State(RS_ZENABLE, if by_w { 2 } else { 1 }),
            Step::State(RS_ZFUNC, D3DCMP_LESSEQUAL),
            Step::State(RS_ZBIAS, ground),
            at(0.0, 64.0, 0, GREEN),
            Step::State(RS_ZWRITEENABLE, 0),
            Step::State(RS_ALPHABLENDENABLE, 1),
            Step::State(RS_SRCBLEND, 5),
            Step::State(RS_DESTBLEND, 6),
            Step::State(RS_ZBIAS, mark),
            at(0.0, 32.0, steps, RED),
            at(32.0, 64.0, steps + 1, BLUE),
        ],
    };
    let p = draw_scene(test, &scene);
    let drawn = |x: usize, color: [u32; 3]| {
        let got = rgb(&p, x, 30);
        let drawn = near(got, color, 8);
        assert!(drawn || near(got, [0, 255, 0], 8), "{test}: {got:?}");
        drawn
    };
    [drawn(16, [255, 0, 0]), drawn(48, [0, 0, 255])]
}

/// D3DRENDERSTATE_ZBIAS 1, 2, 16 and 17 bring what is drawn twice as
/// many steps of the depth buffer nearer, by Z and by W, and 0xFFFFFFFE
/// takes it 4 steps further by Z. 3dfx's Direct3D driver for the Voodoo3
/// set the card to the same levels (issue 2401).
#[test]
fn a_depth_bias_is_two_steps_of_the_voodoo3s_depth_buffer() {
    for by_w in [false, true] {
        let name = if by_w { "w" } else { "z" };
        for (zbias, steps) in [(0, 0), (1, 2), (2, 4), (16, 32), (17, 34)] {
            let test = format!("zbias_{name}_{zbias}");
            let drawn = marks_drawn(&test, by_w, 0, zbias, steps);
            assert_eq!(drawn, [true, false], "{name}, ZBIAS {zbias}");
        }
        // The depth stored is the biased one: a quad without a bias has
        // to be as near as it to be drawn.
        let drawn = marks_drawn(&format!("zbias_stored_{name}"), by_w, 2, 0, -4);
        assert_eq!(drawn, [true, false], "{name}, the stored depth");
    }
    // The driver wrote 4 for this one, by Z.
    let drawn = marks_drawn("zbias_z_far", false, 0, 0xFFFF_FFFE, -4);
    assert_eq!(drawn, [true, false], "ZBIAS 0xFFFFFFFE");
}

/// D3DRENDERSTATE_ZBIAS also moves the W that looks up table fog on the
/// Voodoo3's HAL, with depth by Z and by W. Only ZBIAS changes between
/// the three quads. The pixels are worked out by hand from the diagram in
/// 3dfx's Voodoo3 specification (`Row::biased` in `src/voodoo/raster.rs`)
/// and the HAL's fog table.
#[test]
fn zbias_moves_the_w_that_looks_up_table_fog() {
    const RS_DITHERENABLE: u32 = 26;
    const RS_ZBIAS: u32 = 47;
    const D3DCMP_ALWAYS: u32 = 8;
    // The middle of W's step 0x1000, where entry 4 of the fog table
    // starts. Entry 3 has a blend of 77 and entry 4 one of 128. ZBIAS 0,
    // 16 and 255 give blends of 128, 126 and 102.
    let rhw = 0.5 + 0.5 / 8192.0;
    let cases = [(0, 0x8410), (16, 0x7BEF), (255, 0x632C)];
    let mut wrong = Vec::new();
    for by_w in [false, true] {
        let mut steps = vec![
            Step::State(RS_ZENABLE, if by_w { 2 } else { 1 }),
            Step::State(RS_ZFUNC, D3DCMP_ALWAYS),
            Step::State(RS_DITHERENABLE, 0),
            Step::State(RS_FOGENABLE, 1),
            Step::State(RS_FOGCOLOR, 0xFF_FFFF),
            Step::State(RS_FOGTABLEMODE, 3),
            Step::State(RS_FOGSTART, 0.9921875f32.to_bits()),
            Step::State(RS_FOGEND, 2.9921875f32.to_bits()),
        ];
        for (i, (zbias, _)) in cases.into_iter().enumerate() {
            let x = 20.0 * i as f32;
            let quad = quad(x, 0.0, x + 20.0, 64.0, 0.5, 0xFF00_0000);
            let quad = quad.into_iter().map(|v| Tl { rhw, ..v }).collect();
            steps.push(Step::State(RS_ZBIAS, zbias));
            steps.push(Step::Draw(quad));
        }
        let scene = Scene {
            api: Api::D3D7,
            card: None,
            clear: 0,
            zbuffer: Some(1.0),
            texture: None,
            texture_alpha: false,
            texture_system: false,
            steps,
        };
        let name = if by_w { "w" } else { "z" };
        let p = draw_scene(&format!("zbias_table_fog_{name}"), &scene);
        for (i, (zbias, expected)) in cases.into_iter().enumerate() {
            let got = p[30 * 64 + 20 * i + 10];
            if got != expected {
                let what = format!("{name}, ZBIAS {zbias}");
                wrong.push(format!("{what}: {got:04X}, not {expected:04X}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
}

#[test]
fn a_32_bit_target_keeps_its_clear_color_exactly_and_widens_drawn_pixels() {
    // The card draws at 16 bits into a shadow of the target and its
    // 24-bit z-buffer. Clear writes the exact color, so where nothing
    // passes the depth test the target keeps it; drawn pixels are the
    // card's 5-6-5 with their bits repeated.
    for (test, api) in [("target32_d3d7", Api::D3D7), ("target32_d3d6", Api::D3D6)] {
        let scene = Scene {
            api,
            card: None,
            clear: 0xFF12_3456,
            zbuffer: Some(0.5),
            texture: None,
            texture_alpha: false,
            texture_system: false,
            steps: vec![
                Step::State(RS_ZENABLE, 1),
                Step::State(RS_ZFUNC, 4),
                Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.25, 0xFF80_40C0)),
                Step::Draw(quad(32.0, 0.0, 64.0, 64.0, 0.75, GREEN)),
            ],
        };
        let p = draw_scene32(test, &scene);
        assert_eq!(p[30 * 64 + 48], 0x12_3456, "{test}: cleared pixel");
        let drawn = p[30 * 64 + 16];
        let [b, g, r, _] = drawn.to_le_bytes().map(u32::from);
        assert_eq!(
            (r >> 5, b >> 5, g >> 6),
            (r & 7, b & 7, g & 3),
            "{test}: {drawn:06X}"
        );
        assert!(
            near([r, g, b], [0x80, 0x40, 0xC0], 8),
            "{test}: {drawn:06X}"
        );
    }
}

#[test]
fn the_voodoo3_draws_into_a_back_buffer_at_the_start_of_its_memory() {
    // The front buffer starts at 0; after a Flip the back buffer is
    // there, and the card draws into it.
    let scene = Scene {
        api: Api::D3D7,
        card: Some(Board::Voodoo3),
        clear: RED,
        zbuffer: None,
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, GREEN)),
            Step::Flip,
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, BLUE)),
        ],
    };
    let p = draw_scene("flip_at_0", &scene);
    assert_rgb(&p, 10, 30, [0, 0, 255], 0);
    assert_rgb(&p, 50, 30, [0, 0, 255], 0);
}

#[test]
fn alpha_blending_mixes_with_the_target() {
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: BLUE,
        zbuffer: None,
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::State(RS_ALPHABLENDENABLE, 1),
            Step::State(RS_SRCBLEND, 5),
            Step::State(RS_DESTBLEND, 6),
            Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.5, 0x80FF_0000)),
        ],
    };
    let p = draw_scene("blend", &scene);
    assert_rgb(&p, 16, 30, [128, 0, 127], 12);
    assert_rgb(&p, 48, 30, [0, 0, 255], 0);
}

/// ALPHABLENDENABLE is a BOOL, which Jane's Attack Squadron sets to 2
/// and 3: GetRenderState gives back the value set, and every nonzero
/// value blends as 1 does, on the device `api` picks (the HAL is a
/// ToadForce's with `toadforce`, else the Voodoo3's).
fn check_alpha_blend_enable(test: &str, api: Api, toadforce: bool) {
    const VALUES: [u32; 5] = [0, 1, 2, 3, u32::MAX];
    const READBACKS: u32 = SCENE_READS.start;
    const GUID_OFFSET: u32 = 0xC4;
    let mut steps = vec![
        // The first step with data puts the D3DDEVICEDESC7 at SCENE.
        Step::Call(DEV7_GET_CAPS, vec![], vec![0; 236 / 4]),
        Step::State(RS_SRCBLEND, 5),  // SRCALPHA
        Step::State(RS_DESTBLEND, 6), // INVSRCALPHA
    ];
    for (i, value) in VALUES.into_iter().enumerate() {
        let x = 4.0 + 12.0 * i as f32;
        let triangle = |color| {
            Step::Draw(vec![
                tl(x, 16.0, 0.5, color),
                tl(x + 8.0, 16.0, 0.5, color),
                tl(x, 40.0, 0.5, color),
            ])
        };
        // Draw the blue background with blending disabled before each
        // case. Even a backend that leaves the last draw's enable
        // setting in place has to turn blending on for each nonzero.
        steps.extend([
            Step::State(RS_ALPHABLENDENABLE, 0),
            triangle(BLUE),
            Step::State(RS_ALPHABLENDENABLE, value),
            Step::ReadState {
                state: RS_ALPHABLENDENABLE,
                output: READBACKS + 4 * i as u32,
            },
            triangle(0x80FF_0000),
        ]);
    }
    let scene = Scene {
        api,
        ..toadforce_scene(steps)
    };
    // This checks that every call succeeded and that a ToadForce drew
    // the scene on the card.
    let run = run_scene_on(test, &scene, toadforce);
    let (cpu, data) = (&run.cpu, run.data);

    let expected_guid = if api == Api::D3D7Rgb { RGB } else { HAL };
    assert_eq!(peek(cpu, data + SCENE + GUID_OFFSET), expected_guid);
    if !toadforce {
        let card = cpu.bus.voodoo_status().expect("a Voodoo3");
        let drew_on_voodoo3 = card["triangles"].as_u64().unwrap() != 0;
        assert_eq!(drew_on_voodoo3, api == Api::D3D7);
    }

    let mut pixels = [0u16; VALUES.len()];
    for (i, value) in VALUES.into_iter().enumerate() {
        assert_eq!(
            peek(cpu, data + READBACKS + 4 * i as u32),
            value,
            "GetRenderState after setting ALPHABLENDENABLE to {value:#010X}"
        );
        // The same interior point in each triangle. Spacing the draws
        // by a multiple of four preserves their dither phase.
        let x = 6 + 12 * i;
        pixels[i] = run.pixels[22 * 64 + x];
    }
    assert_eq!(rgb565(pixels[0]), [255, 0, 0], "blending disabled");
    let blended = rgb565(pixels[1]);
    assert!(
        near(blended, [128, 0, 127], 12),
        "blended pixel: {blended:?}"
    );
    assert_ne!(pixels[0], pixels[1]);
    for (i, value) in VALUES.into_iter().enumerate().skip(2) {
        assert_eq!(
            pixels[i], pixels[1],
            "ALPHABLENDENABLE={value:#010X} should blend like 1 (RGB565)"
        );
    }
}

#[test]
fn alpha_blend_enable_voodoo3() {
    check_alpha_blend_enable("alpha_blend_enable_voodoo3", Api::D3D7, false);
}

#[test]
fn alpha_blend_enable_toadforce() {
    check_alpha_blend_enable("alpha_blend_enable_toadforce", Api::D3D7, true);
}

#[test]
fn alpha_blend_enable_rgb() {
    check_alpha_blend_enable("alpha_blend_enable_rgb", Api::D3D7Rgb, false);
}

/// The Voodoo3 has no source colour as a source factor. 3dfx's Voodoo3
/// driver (4.11.01.1151) draws a SRCBLEND of SRCCOLOR as the card's
/// code 2, the destination's colour there: Outlaw Racers' rain
/// (SRCCOLOR, ZERO) multiplies the scene on Windows 98 with it. A grey
/// quad so halves the blue clear, where ONE would draw it grey.
#[test]
fn a_srccolor_source_factor_multiplies_by_the_target_on_the_voodoo3() {
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: BLUE,
        zbuffer: None,
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::State(RS_ALPHABLENDENABLE, 1),
            Step::State(RS_SRCBLEND, 3),
            Step::State(RS_DESTBLEND, 1),
            Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.5, 0xFF80_8080)),
        ],
    };
    let p = draw_scene("srccolor_blend", &scene);
    assert_rgb(&p, 16, 30, [0, 0, 128], 12);
    assert_rgb(&p, 48, 30, [0, 0, 255], 0);
}

/// fbzMode's bits for dithering, the 2x2 matrix and the alpha blending
/// dither subtraction.
const FBZ_DITHER: u32 = 1 << 8;
const FBZ_DITHER_2X2: u32 = 1 << 11;
const FBZ_DITHER_SUBTRACT: u32 = 1 << 19;

/// 3dfx's Direct3D driver for the Voodoo3 (4.11.01.1151 and
/// 4.12.01.0666) dithers with the 2x2 matrix and leaves the alpha
/// blending dither subtraction off, for each blend and with none, as
/// the card's fbzMode reads on Windows 98 SE (fixtures/probe-d3d-dither).
/// With the 4x4 matrix and the subtraction, layers of faint smoke drove
/// green up and left blue as it was, a rainbow (Team Apache, #2090).
#[test]
fn direct3d_on_a_voodoo3_dithers_2x2_without_the_subtraction() {
    const RS_DITHERENABLE: u32 = 26;
    let dithered = FBZ_DITHER | FBZ_DITHER_2X2;
    let bits = dithered | FBZ_DITHER_SUBTRACT;
    for (name, state, blend, src, dest, want) in [
        ("opaque", 1, 0, 2, 1, dithered),
        ("mixed", 1, 1, 5, 6, dithered),
        ("added", 1, 1, 5, 2, dithered),
        ("off", 0, 1, 5, 2, 0),
    ] {
        let scene = Scene {
            api: Api::D3D7,
            card: None,
            clear: BLUE,
            zbuffer: None,
            texture: None,
            texture_alpha: false,
            texture_system: false,
            steps: vec![
                Step::State(RS_DITHERENABLE, state),
                Step::State(RS_ALPHABLENDENABLE, blend),
                Step::State(RS_SRCBLEND, src),
                Step::State(RS_DESTBLEND, dest),
                Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, 0x5511_1111)),
            ],
        };
        let (exe, data) = scene_program(&scene);
        let mut cpu = machine_with(&format!("dither_{name}"), scene.card, exe);
        run_until_done(&mut cpu, data);
        let fbz = cpu.bus.voodoo.as_ref().expect("a Voodoo3").reg[0x110 / 4];
        // With DITHERENABLE off the driver leaves the matrix's bit on,
        // which means nothing then (section 8.24).
        let bits = if state == 0 { bits & !FBZ_DITHER_2X2 } else { bits };
        assert_eq!(fbz & bits, want, "{name}: {fbz:08X}");
    }
}

/// Layers that add nothing leave a dithered sky blue as it is on our
/// Voodoo3, whose driver sets no dither subtraction. What a real one's
/// blend puts into the low bits a 5-6-5 pixel lacks isn't known (#5444).
/// With zeros, each layer darkened the sky, and the clear corners of Team
/// Apache's smoke showed as squares. Some greens still drift at one step
/// of the matrix in four (`Row::output` in src/voodoo/raster.rs says
/// which); this blue's 40 of 63 isn't one.
#[test]
fn a_layer_that_adds_nothing_darkens_nothing_on_the_voodoo3() {
    const RS_DITHERENABLE: u32 = 26;
    let mut steps = vec![
        Step::State(RS_DITHERENABLE, 1),
        Step::State(RS_ALPHABLENDENABLE, 1),
        Step::State(RS_SRCBLEND, 5),
        Step::State(RS_DESTBLEND, 2),
    ];
    // A scene's data has room for eight quads. With zeros, one already
    // darkens three pixels in four.
    for _ in 0..6 {
        steps.push(Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.5, 0x5500_0000)));
    }
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: 0xFF88_A0D0,
        zbuffer: None,
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps,
    };
    let p = draw_scene("nothing_added", &scene);
    for (y, x) in (28..32).flat_map(|y| (12..16).map(move |x| (y, x))) {
        assert_eq!(rgb(&p, x, y), rgb(&p, x + 32, y), "({x}, {y})");
    }
}

#[test]
fn vertex_fog_and_table_fog_mix_in_the_fog_color() {
    let fogged = |alpha: u32, x0: f32, x1: f32| {
        quad(x0, 0.0, x1, 32.0, 0.5, WHITE)
            .into_iter()
            .map(|v| with_fog(v, alpha))
            .collect()
    };
    // Table fog by W, linear from 0 to 4: half at W 2.
    let table = quad(0.0, 32.0, 64.0, 64.0, 0.5, WHITE)
        .into_iter()
        .map(|v| Tl { rhw: 0.5, ..v })
        .collect();
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: 0,
        zbuffer: None,
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::State(RS_FOGENABLE, 1),
            Step::State(RS_FOGCOLOR, 0x00_FF00),
            Step::Draw(fogged(0, 0.0, 32.0)),
            Step::Draw(fogged(0xFF, 32.0, 64.0)),
            Step::State(RS_FOGTABLEMODE, 3),
            Step::State(RS_FOGSTART, 0f32.to_bits()),
            Step::State(RS_FOGEND, 4f32.to_bits()),
            Step::Draw(table),
        ],
    };
    let p = draw_scene("fog", &scene);
    // All fog, none, and half.
    assert_rgb(&p, 16, 16, [0, 255, 0], 8);
    assert_rgb(&p, 48, 16, [255, 255, 255], 8);
    assert_rgb(&p, 32, 48, [128, 255, 128], 20);
}

#[test]
fn flat_shading_keeps_each_vertex_fog() {
    // A red first vertex without fog, and fully fogged vertices of
    // another color: the face is red, fogged as the vertices say.
    let tri = vec![
        with_fog(tl(4.0, 4.0, 0.5, RED), 0xFF),
        with_fog(tl(60.0, 4.0, 0.5, BLUE), 0),
        with_fog(tl(4.0, 60.0, 0.5, BLUE), 0),
    ];
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: 0,
        zbuffer: None,
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::State(RS_SHADEMODE, 1),
            Step::State(RS_FOGENABLE, 1),
            Step::State(RS_FOGCOLOR, 0x00_FF00),
            Step::Draw(tri),
        ],
    };
    let p = draw_scene("flat-fog", &scene);
    // At the first corner red, at the others the fog color, and half
    // of each between them.
    assert_rgb(&p, 5, 5, [255, 0, 0], 24);
    assert_rgb(&p, 56, 6, [0, 255, 0], 32);
    assert_rgb(&p, 6, 56, [0, 255, 0], 32);
    assert_rgb(&p, 18, 18, [128, 128, 0], 32);
}

/// Flat shading takes the first vertex's alpha with its colors, as
/// D3DPSHADECAPS_ALPHAFLATBLEND says the HAL does: a red first vertex
/// of alpha 0x80 blends half over the blue clear all over the face,
/// though the other vertices are opaque and clear. Gouraud alpha would
/// go from the first corner's half to red at the second and blue at
/// the third.
#[test]
fn a_flat_shaded_triangle_blends_by_its_first_vertex_alpha() {
    let tri = vec![
        tl(4.0, 4.0, 0.5, 0x80FF_0000),
        tl(60.0, 4.0, 0.5, GREEN),
        tl(4.0, 60.0, 0.5, GREEN & 0xFF_FFFF),
    ];
    let scene = Scene {
        api: Api::D3D7,
        card: None,
        clear: BLUE,
        zbuffer: None,
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::State(RS_SHADEMODE, 1),
            // SRCALPHA and INVSRCALPHA.
            Step::State(RS_ALPHABLENDENABLE, 1),
            Step::State(RS_SRCBLEND, 5),
            Step::State(RS_DESTBLEND, 6),
            Step::Draw(tri),
        ],
    };
    // The Voodoo3's HAL and a ToadForce's. Both give transformed
    // vertices the first one's colors on the processor
    // (`Processed::take_flat_colors`); a ToadForce flat-shades on the
    // card only the vertices it transforms itself (`raster::setup`, and
    // `gpu::Vertex::flat` on the host's GPU).
    let voodoo = draw_scene("flat-alpha", &scene);
    let toadforce = draw_scene_toadforce("toadforce_flat_alpha", &scene);
    for p in [voodoo, toadforce] {
        for (x, y) in [(5, 5), (56, 6), (6, 56), (20, 20)] {
            assert_rgb(&p, x, y, [128, 0, 127], 16);
        }
        assert_rgb(&p, 60, 60, [0, 0, 255], 0);
    }
}

/// A scene with the add-on card `board`: flat, gouraud, z-tested and
/// textured quads on its back buffer.
fn card_scene(test: &str, board: Board) {
    let texels = std::array::from_fn(|i| if i % 8 < 4 { 0xFFFF } else { 0x001F });
    let scene = Scene {
        api: Api::D3D7,
        card: Some(board),
        clear: 0xFF00_0080,
        zbuffer: Some(1.0),
        texture: Some(texels),
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::State(RS_ZENABLE, 1),
            Step::Draw(quad(0.0, 0.0, 32.0, 32.0, 0.25, GREEN)),
            Step::Draw(quad(0.0, 0.0, 64.0, 32.0, 0.75, WHITE)),
            Step::Draw(quad(0.0, 32.0, 64.0, 64.0, 0.5, WHITE)),
        ],
    };
    let p = draw_scene(test, &scene);
    // The nearer green quad, the texture's white and blue halves under
    // it, and the farther quad beside it.
    assert_rgb(&p, 8, 16, [0, 255, 0], 8);
    assert_rgb(&p, 48, 16, [0, 0, 255], 8);
    assert_rgb(&p, 8, 48, [255, 255, 255], 8);
    assert_rgb(&p, 48, 48, [0, 0, 255], 8);
}

#[test]
fn the_3dfx_device_draws_on_a_voodoo2() {
    card_scene("card_v2", Board::Voodoo2);
}

#[test]
fn keyed_texels_stay_out_whatever_the_alpha_on_a_voodoo2() {
    // A texture keyed on black in its left half, white in its right. The
    // stage's alpha is the diffuse one, as Moto Racer's textures without
    // alpha have it under MODULATE, or the program's alpha test lets
    // everything through: Direct3D leaves the keyed texels out all the
    // same.
    let texels = std::array::from_fn(|i| if i % 8 < 4 { 0 } else { 0xFFFF });
    let alpha_steps = [
        vec![Step::Stage(TSS_ALPHAOP, TOP_SELECTARG2)],
        vec![
            Step::State(RS_ALPHATESTENABLE, 1),
            Step::State(RS_ALPHAFUNC, 8),
        ],
    ];
    for (i, steps) in alpha_steps.into_iter().enumerate() {
        let mut all = vec![Step::Key(0), Step::State(RS_COLORKEYENABLE, 1)];
        all.extend(steps);
        all.push(Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, WHITE)));
        let scene = Scene {
            api: Api::D3D7,
            card: Some(Board::Voodoo2),
            clear: 0xFF00_0080,
            zbuffer: None,
            texture: Some(texels),
            texture_alpha: false,
            texture_system: false,
            steps: all,
        };
        let p = draw_scene(&format!("card_v2_keyed{i}"), &scene);
        // The clear color where the texture is keyed, its white beside.
        assert_rgb(&p, 16, 32, [0, 0, 0x84], 4);
        assert_rgb(&p, 48, 32, [255, 255, 255], 8);
    }
}

#[test]
fn keyed_texels_blend_with_the_stages_alpha_on_a_voodoo2() {
    // The keyed texture again, blended by its alpha over blue, with a
    // diffuse alpha of 0. ALPHAOP ADD of the texture gives the texels
    // that aren't keyed alpha 1, so they come out white; the texture
    // factor's alpha selected, 0x80, mixes them half and half. The keyed
    // texels stay out either way.
    let texels = std::array::from_fn(|i| if i % 8 < 4 { 0 } else { 0xFFFF });
    let cases = [
        (vec![Step::Stage(TSS_ALPHAOP, TOP_ADD)], [255, 255, 255]),
        (
            vec![
                Step::Stage(TSS_ALPHAOP, TOP_SELECTARG1),
                Step::Stage(TSS_ALPHAARG1, TA_TFACTOR),
                Step::State(RS_TEXTUREFACTOR, 0x80FF_FFFF),
            ],
            [128, 128, 255],
        ),
    ];
    for (i, (steps, right)) in cases.into_iter().enumerate() {
        let mut all = vec![
            Step::Key(0),
            Step::State(RS_COLORKEYENABLE, 1),
            Step::State(RS_ALPHABLENDENABLE, 1),
            Step::State(RS_SRCBLEND, 5),
            Step::State(RS_DESTBLEND, 6),
        ];
        all.extend(steps);
        all.push(Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, 0x00FF_FFFF)));
        let scene = Scene {
            api: Api::D3D7,
            card: Some(Board::Voodoo2),
            clear: BLUE,
            zbuffer: None,
            texture: Some(texels),
            texture_alpha: false,
            texture_system: false,
            steps: all,
        };
        let p = draw_scene(&format!("card_v2_keyed_blend{i}"), &scene);
        assert_rgb(&p, 16, 32, [0, 0, 255], 4);
        assert_rgb(&p, 48, 32, right, 12);
    }
}

#[test]
fn keyed_texels_with_alpha_below_half_are_drawn_on_a_voodoo3() {
    // A 4444 texture in system memory, which the HAL copies, keyed on
    // black in its left half and white with alpha 7 of 15 in its right,
    // as Final Fantasy VIII's cursor is with its palette's alpha of
    // 0x7F, but for its last column, white and clear. Unblended, the
    // texels that aren't keyed are drawn white. Blended by the stage's
    // alpha, they take the texture's alpha under SELECTARG1 of the
    // texture, and the diffuse alpha, 0x80, under SELECTARG2, with the
    // key's alpha test or the program's GREATER 0. The keyed texels
    // stay out each time. The clear ones stay out where Direct3D leaves
    // them out or blends them away by their alpha of 0: under the
    // program's test or blended by the texture's alpha.
    let texels = std::array::from_fn(|i| match i % 8 {
        0..=3 => 0,
        7 => 0x0FFF,
        _ => 0x7FFF,
    });
    let blend = || {
        vec![
            Step::State(RS_ALPHABLENDENABLE, 1),
            Step::State(RS_SRCBLEND, 5),
            Step::State(RS_DESTBLEND, 6),
        ]
    };
    let greater_0 = || {
        vec![
            Step::State(RS_ALPHATESTENABLE, 1),
            Step::State(RS_ALPHAFUNC, 5),
            Step::State(RS_ALPHAREF, 0),
        ]
    };
    let diffuse = || vec![Step::Stage(TSS_ALPHAOP, TOP_SELECTARG2)];
    let left_out = Some([0, 0, 255]);
    let cases = [
        (vec![], [255, 255, 255], None),
        (blend(), [119, 119, 255], left_out),
        (
            [blend(), diffuse()].into_iter().flatten().collect(),
            [128, 128, 255],
            None,
        ),
        (greater_0(), [255, 255, 255], left_out),
        (
            [greater_0(), blend(), diffuse()]
                .into_iter()
                .flatten()
                .collect(),
            [128, 128, 255],
            None,
        ),
    ];
    for (i, (steps, right, clear)) in cases.into_iter().enumerate() {
        let mut all = vec![Step::Key(0), Step::State(RS_COLORKEYENABLE, 1)];
        all.extend(steps);
        all.push(Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, 0x80FF_FFFF)));
        let scene = Scene {
            api: Api::D3D7,
            card: None,
            clear: BLUE,
            zbuffer: None,
            texture: Some(texels),
            texture_alpha: true,
            texture_system: true,
            steps: all,
        };
        let p = draw_scene(&format!("v3_keyed_graded{i}"), &scene);
        assert_rgb(&p, 16, 32, [0, 0, 255], 4);
        assert_rgb(&p, 48, 32, right, 12);
        if let Some(clear) = clear {
            assert_rgb(&p, 60, 32, clear, 4);
        }
    }
}

#[test]
fn the_3dfx_device_draws_on_a_voodoo_graphics() {
    card_scene("card_v1", Board::Standard);
}

/// Where the card polling program counts its polls and keeps the first
/// one's result and the last one's.
const POLLS: u32 = 0x9A0;
const FIRST_POLL: u32 = 0x9A4;
const LAST_POLL: u32 = 0x9A8;
const DDERR_WASSTILLDRAWING: u32 = 0x8876_021C;
const SURF_GET_FLIP_STATUS: u32 = 18;
const DDGFS_ISFLIPDONE: u32 = 2;

/// What card_polling_program calls until it succeeds.
enum CardPoll {
    /// Flip of the front buffer, with these flags.
    Flip(u32),
    /// GetFlipStatus of the back buffer.
    FlipStatus,
}

/// A flip chain on the Voodoo2's 3dfx device and a flip, whose swap
/// waits for the card's next retrace; then `poll`, again and again with
/// nothing in between until it succeeds.
fn card_polling_program(poll: CardPoll) -> (Vec<u8>, u32) {
    let mut d = data();
    guid(
        &mut d,
        CARD_GUID,
        0x472B_EA00,
        0x40DF,
        0x11D1,
        [0xA9, 0xDF, 0x00, 0x60, 0x97, 0xC2, 0xED, 0xB2],
    );
    put32(&mut d, DESC, 124);
    put32(&mut d, DESC + 0x04, DDSD_CAPS | DDSD_BACKBUFFERCOUNT);
    put32(&mut d, DESC + 0x14, 1);
    let caps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX | DDSCAPS_3DDEVICE;
    put32(&mut d, DESC + 0x68, caps);
    put32(&mut d, BACK_CAPS, DDSCAPS_BACKBUFFER);
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, true, true)?;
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
            SURF_GET_ATTACHED_SURFACE,
            &[Arg::At(BACK_CAPS), Arg::At(TARGET)],
        )?;
        c.com(a, l, FRONT, SURF_FLIP, &[Arg::I(0), Arg::I(0)])?;
        let mut again = a.create_label();
        a.set_label(&mut again)?;
        a.inc(dword_ptr(l.at(POLLS)))?;
        let (object, method) = match poll {
            CardPoll::FlipStatus => {
                push(a, l, &[Arg::I(DDGFS_ISFLIPDONE)])?;
                (TARGET, SURF_GET_FLIP_STATUS)
            }
            CardPoll::Flip(flags) => {
                push(a, l, &[Arg::I(0), Arg::I(flags)])?;
                (FRONT, SURF_FLIP)
            }
        };
        a.mov(eax, dword_ptr(l.at(object)))?;
        a.push(eax)?;
        a.mov(eax, dword_ptr(eax))?;
        a.call(dword_ptr(eax + 4 * method))?;
        let mut kept = a.create_label();
        a.cmp(dword_ptr(l.at(POLLS)), 1)?;
        a.jne(kept)?;
        a.mov(dword_ptr(l.at(FIRST_POLL)), eax)?;
        a.set_label(&mut kept)?;
        a.cmp(eax, DDERR_WASSTILLDRAWING as i32)?;
        a.je(again)?;
        a.mov(dword_ptr(l.at(LAST_POLL)), eax)?;
        finish(a, l)
    })
}

#[test]
fn flip_polled_on_a_voodoo2_waits_for_the_swap() {
    // The swap is pending until the card's next retrace, and each call
    // of Flip fails until then. A loop that only polls waits for that
    // retrace at its 16th call, which flips, instead of making a call
    // for each pass until then. Through IDirectDrawSurface7, Flip fails
    // only with DDFLIP_DONOTWAIT.
    let (exe, data) = card_polling_program(CardPoll::Flip(DDFLIP_DONOTWAIT));
    let mut cpu = machine_with("card_flip_polling", Some(Board::Voodoo2), exe);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&cpu, data, 7)[1..], [0; 6]);
    assert_eq!(peek(&cpu, data + FIRST_POLL), DDERR_WASSTILLDRAWING);
    assert_eq!(peek(&cpu, data + LAST_POLL), 0);
    assert_eq!(peek(&cpu, data + POLLS), 16, "calls of Flip");
}

#[test]
fn flip7_on_a_voodoo2_goes_behind_the_swap_by_default() {
    // Through IDirectDrawSurface7 Flip waits by default (DirectX 7's
    // ddraw.h, at DDFLIP_DONOTWAIT): its swap goes behind the one waiting
    // for the retrace, and the first call succeeds.
    let (exe, data) = card_polling_program(CardPoll::Flip(0));
    let mut cpu = machine_with("card_flip7_default", Some(Board::Voodoo2), exe);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&cpu, data, 7)[1..], [0; 6]);
    assert_eq!(peek(&cpu, data + FIRST_POLL), 0);
    assert_eq!(peek(&cpu, data + POLLS), 1, "calls of Flip");
}

#[test]
fn flip_status_on_a_voodoo2_follows_the_swap() {
    // GetFlipStatus says the flip is still to show while the card's swap
    // waits for its retrace, and a loop that only asks waits for it.
    let (exe, data) = card_polling_program(CardPoll::FlipStatus);
    let mut cpu = machine_with("card_flip_status", Some(Board::Voodoo2), exe);
    run_until_done(&mut cpu, data);
    assert_eq!(results(&cpu, data, 7)[1..], [0; 6]);
    assert_eq!(peek(&cpu, data + FIRST_POLL), DDERR_WASSTILLDRAWING);
    assert_eq!(peek(&cpu, data + LAST_POLL), 0);
    assert_eq!(peek(&cpu, data + POLLS), 16, "calls of GetFlipStatus");
}

/// With an S3, whose Direct3D devices are software, a flip and then a scene
/// and a Clear on the back buffer: each waits until the display has left
/// that buffer, as with S3's drivers (`fixtures/probe-flip-pending`). Drawn
/// at once, the frame would build up in full view. A Clear of the depth
/// buffer alone, which this one doesn't have, doesn't wait.
#[test]
fn a_scene_and_a_clear_wait_for_the_flip_on_an_s3() {
    let mut d = data();
    let d4 = [0xA3, 0x1A, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56];
    guid(&mut d, IID_HAL, RGB, 0x2673, 0x11CF, d4);
    put32(&mut d, DESC, 124);
    put32(&mut d, DESC + 0x04, DDSD_CAPS | DDSD_BACKBUFFERCOUNT);
    put32(&mut d, DESC + 0x14, 1);
    let caps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX | DDSCAPS_3DDEVICE;
    put32(&mut d, DESC + 0x68, caps);
    put32(&mut d, BACK_CAPS, DDSCAPS_BACKBUFFER);
    let clear = [0, 0, D3DCLEAR_TARGET, 0, 0, 0].map(Arg::I);
    let clear_depth = [0, 0, D3DCLEAR_ZBUFFER, 0, 0, 0].map(Arg::I);
    let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, true, false)?;
        let args = [Arg::At(IID_D3D7), Arg::At(D3D)];
        c.com(a, l, DD, QUERY_INTERFACE, &args)?;
        let args = [Arg::At(DESC), Arg::At(FRONT), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        let args = [Arg::At(BACK_CAPS), Arg::At(TARGET)];
        c.com(a, l, FRONT, SURF_GET_ATTACHED_SURFACE, &args)?;
        let args = [Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE)];
        c.com(a, l, D3D, D3D7_CREATE_DEVICE, &args)?;
        let status = [Arg::I(DDGFS_ISFLIPDONE)];
        c.com(a, l, FRONT, SURF_FLIP, &[Arg::I(0), Arg::I(0)])?;
        c.com(a, l, FRONT, SURF_GET_FLIP_STATUS, &status)?;
        c.com(a, l, DEVICE, DEV7_BEGIN_SCENE, &[])?;
        c.com(a, l, FRONT, SURF_GET_FLIP_STATUS, &status)?;
        c.com(a, l, DEVICE, DEV7_END_SCENE, &[])?;
        c.com(a, l, FRONT, SURF_FLIP, &[Arg::I(0), Arg::I(0)])?;
        c.com(a, l, DEVICE, DEV7_CLEAR, &clear_depth)?;
        c.com(a, l, FRONT, SURF_GET_FLIP_STATUS, &status)?;
        c.com(a, l, DEVICE, DEV7_CLEAR, &clear)?;
        c.com(a, l, FRONT, SURF_GET_FLIP_STATUS, &status)?;
        finish(a, l)
    });
    let mut cpu = machine_without_3d("flip_and_scene", exe, Adapter::S3);
    run_until_done(&mut cpu, data);
    let got = results(&cpu, data, 18);
    let pending = DDERR_WASSTILLDRAWING;
    assert_eq!(got[1..9], [0; 8]);
    assert_eq!(got[9..13], [pending, 0, 0, 0], "a scene");
    let clears = [0, D3DERR_ZBUFFER_NOTPRESENT, pending, 0, 0];
    assert_eq!(got[13..], clears, "two Clears");
}

const SURF_GET_DC: u32 = 17;
const SURF_RELEASE_DC: u32 = 26;
/// Where the GDI program keeps the primary surface's DC.
const SURFACE_DC: u32 = 0x9B0;
const BLACKNESS: u32 = 0x0000_0042;
const DSTINVERT: u32 = 0x0055_0009;
const GDI32: (&str, &[&str]) = ("GDI32.DLL", &["PatBlt"]);
const PAT_BLT: usize = 3;

#[test]
fn gdi_draws_into_the_voodoo2s_primary_through_its_dc() {
    // Adrenix's Direct3D build draws its video and menus with GDI into
    // the DC of the primary surface on the card (issue 910): GDI reads
    // and writes the card's frame buffer through the DIB section on its
    // linear frame buffer, which takes words and dwords, not bytes. An
    // 8x4 rectangle made black, then 3x2 pixels of it inverted to white
    // from an odd column, which starts on a word and not a dword.
    let mut d = data();
    guid(
        &mut d,
        CARD_GUID,
        0x472B_EA00,
        0x40DF,
        0x11D1,
        [0xA9, 0xDF, 0x00, 0x60, 0x97, 0xC2, 0xED, 0xB2],
    );
    put32(&mut d, DESC, 124);
    put32(&mut d, DESC + 0x04, DDSD_CAPS);
    put32(&mut d, DESC + 0x68, DDSCAPS_PRIMARYSURFACE);
    put32(&mut d, LOCK_DESC, 124);
    let (exe, data) = program(&[USER32, DDRAW, GDI32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, true, true)?;
        c.com(
            a,
            l,
            DD,
            DD_CREATE_SURFACE,
            &[Arg::At(DESC), Arg::At(TARGET), Arg::I(0)],
        )?;
        c.com(a, l, TARGET, SURF_GET_DC, &[Arg::At(SURFACE_DC)])?;
        let dc = Arg::Val(SURFACE_DC);
        let fill = [dc, Arg::I(0), Arg::I(0), Arg::I(8), Arg::I(4)];
        c.api(a, l, PAT_BLT, &[&fill[..], &[Arg::I(BLACKNESS)]].concat())?;
        let invert = [dc, Arg::I(3), Arg::I(1), Arg::I(3), Arg::I(2)];
        c.api(a, l, PAT_BLT, &[&invert[..], &[Arg::I(DSTINVERT)]].concat())?;
        c.com(a, l, TARGET, SURF_RELEASE_DC, &[dc])?;
        read_target(a, l, &mut c, 16)?;
        finish(a, l)
    });
    let mut cpu = machine_with("card_gdi_primary", Some(Board::Voodoo2), exe);
    run_until_done(&mut cpu, data);
    let n = peek(&cpu, data + CALLS);
    // DirectDraw's calls succeed, and each PatBlt gives TRUE.
    assert_eq!(
        results(&cpu, data, n)[1..],
        [0, 0, 0, 0, 0, 1, 1, 0, 0],
        "results"
    );
    let pixel = |x: u32, y: u32| {
        let at = data + PIXELS + 2 * (64 * y + x);
        (peek(&cpu, at & !3) >> (8 * (at & 2))) as u16
    };
    for y in 0..4 {
        for x in 0..8 {
            let inverted = (3..6).contains(&x) && (1..3).contains(&y);
            let want = if inverted { 0xFFFF } else { 0 };
            assert_eq!(pixel(x, y), want, "pixel ({x}, {y})");
        }
    }
}

#[test]
fn the_specular_color_adds_to_textured_and_untextured_triangles() {
    let gray = |textured: bool| Scene {
        api: Api::D3D7,
        card: None,
        clear: 0,
        zbuffer: Some(1.0),
        texture: textured.then_some([0xFFFF; 64]),
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::State(RS_ZENABLE, 1),
            Step::State(RS_SPECULARENABLE, 1),
            Step::Draw(
                quad(0.0, 0.0, 32.0, 64.0, 0.5, 0xFF80_8080)
                    .into_iter()
                    .map(|v| Tl {
                        specular: 0xFF40_4040,
                        ..v
                    })
                    .collect(),
            ),
        ],
    };
    // Half the white texture, or the diffuse gray, and a quarter more.
    for (test, textured) in [("specular_textured", true), ("specular", false)] {
        let p = draw_scene(test, &gray(textured));
        assert_rgb(&p, 16, 30, [192, 192, 192], 8);
        assert_rgb(&p, 48, 30, [0, 0, 0], 0);
    }
}

// Depth buffers on textures drawn into (issue 877). The expected values
// are what DirectX 7 does on Windows 98 SE with 3dfx's Voodoo3 drivers
// 4.11.01.1151 and 4.12.01.0666.

const DDERR_CANNOTATTACHSURFACE: u32 = 0x8876_000A;
const SURF_DELETE_ATTACHED_SURFACE: u32 = 8;
const DEV7_SET_RENDER_TARGET: u32 = 8;
const D3DCMP_LESSEQUAL: u32 = 4;

const DDSCAPS_SYSTEMMEMORY: u32 = 0x800;

/// The DDSURFACEDESC2s of a 32x32 texture to draw into, of a 16x16
/// depth buffer, of a 32x32 off-screen surface to draw into and of a
/// 32x32 texture in system memory (in TEX_DESC's place, which this
/// program doesn't use otherwise); their interfaces; a 32x32 viewport;
/// ZENABLE as GetRenderState read it on the texture and on the
/// off-screen surface; the draws' vertices; the texture's pixels.
const RT_TEX_DESC: u32 = 0xA00;
const RT_ZSMALL_DESC: u32 = 0xA80;
const RT_OFF_DESC: u32 = 0xB00;
const RT_SYS_DESC: u32 = TEX_DESC;
const RT_TEX: u32 = 0xB80;
const RT_ZSMALL: u32 = 0xB84;
const RT_OFF: u32 = 0xB88;
const RT_SYS: u32 = 0xB8C;
const RT_VIEW: u32 = 0xB90;
const RT_ZENABLE_TEX: u32 = 0xBB0;
const RT_ZENABLE_OFF: u32 = 0xBB4;
const RT_VERTICES: u32 = 0xC00;
const RT_PIXELS: u32 = 0x4000;

/// Where `rt_z_program`'s calls are in its results.
#[derive(Default)]
struct RtZCalls {
    /// AddAttachedSurface of the 64x64 and of the 16x16 depth buffer to
    /// the 32x32 off-screen surface.
    offscreen_larger: u32,
    offscreen_smaller: u32,
    /// AddAttachedSurface of the 16x16 depth buffer to the 32x32
    /// texture in system memory.
    system_smaller: u32,
    /// AddAttachedSurface of the 16x16 depth buffer to the 32x32
    /// texture, then of the 64x64 one while the 16x16 one is on it.
    texture_smaller: u32,
    texture_second: u32,
    /// AddAttachedSurface of the 64x64 depth buffer to the 64x64
    /// target, then to the texture: on both at once.
    target_shared: u32,
    texture_shared: u32,
    /// The texture's Clear of its target and depth, and of its depth
    /// alone; the off-screen surface's Clear of a depth it doesn't have.
    texture_clear: u32,
    texture_clear_z: u32,
    offscreen_clear_z: u32,
}

/// Direct3D 7 on the Voodoo3's HAL: a 64x64 target with a 64x64 depth
/// buffer, which a 32x32 texture to draw into shares. With ZENABLE on,
/// the device switches to the texture, clears it red with depth 1 and
/// draws a green quad at depth 0.5 over its right half, then clears the
/// depth alone to 0 and draws one over the left half. Back on the
/// 64x64 target, cleared blue with depth 1 before, it draws a green
/// quad at depth 0.5 over all of it: where the texture's clear left
/// depth 0, the target stays blue. Last it switches to a 32x32
/// off-screen surface without a depth buffer.
fn rt_z_program(calls: &mut RtZCalls) -> (Vec<u8>, u32) {
    let mut d = data();
    target_desc(&mut d, DESC, 124, 64, 64);
    put32(&mut d, LOCK_DESC, 124);
    put32(&mut d, TEX_LOCK_DESC, 124);
    // The depth buffers: 64x64 and 16x16.
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    for (at, size) in [(Z_DESC, 64), (RT_ZSMALL_DESC, 16)] {
        put32(&mut d, at, 124);
        put32(&mut d, at + 0x04, flags);
        put32(&mut d, at + 0x08, size);
        put32(&mut d, at + 0x0C, size);
        put32(&mut d, at + 0x48, 32);
        put32(&mut d, at + 0x4C, DDPF_ZBUFFER);
        put32(&mut d, at + 0x54, 16);
        put32(&mut d, at + 0x5C, 0xFFFF);
        put32(&mut d, at + 0x68, DDSCAPS_ZBUFFER | DDSCAPS_VIDEOMEMORY);
    }
    // The 32x32 texture to draw into, 5-6-5 as Zanzarah's, and one in
    // system memory.
    let video = DDSCAPS_TEXTURE | DDSCAPS_3DDEVICE | DDSCAPS_VIDEOMEMORY;
    let system = DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY;
    for (at, caps) in [(RT_TEX_DESC, video), (RT_SYS_DESC, system)] {
        put32(&mut d, at, 124);
        put32(&mut d, at + 0x04, flags);
        put32(&mut d, at + 0x08, 32);
        put32(&mut d, at + 0x0C, 32);
        put32(&mut d, at + 0x48, 32);
        put32(&mut d, at + 0x4C, DDPF_RGB);
        put32(&mut d, at + 0x54, 16);
        put32(&mut d, at + 0x58, 0xF800);
        put32(&mut d, at + 0x5C, 0x07E0);
        put32(&mut d, at + 0x60, 0x001F);
        put32(&mut d, at + 0x68, caps);
    }
    target_desc(&mut d, RT_OFF_DESC, 124, 32, 32);
    // D3DVIEWPORT7s: 64x64 and 32x32, depths 0 to 1.
    put32(&mut d, VIEW + 8, 64);
    put32(&mut d, VIEW + 12, 64);
    put_f32s(&mut d, VIEW + 16, &[0.0, 1.0]);
    put32(&mut d, RT_VIEW + 8, 32);
    put32(&mut d, RT_VIEW + 12, 32);
    put_f32s(&mut d, RT_VIEW + 16, &[0.0, 1.0]);
    // The quads: the texture's left and right halves, all of the target.
    let quads = [
        quad(0.0, 0.0, 16.0, 32.0, 0.5, GREEN),
        quad(16.0, 0.0, 32.0, 32.0, 0.5, GREEN),
        quad(0.0, 0.0, 64.0, 64.0, 0.5, GREEN),
    ];
    let mut at = RT_VERTICES;
    let mut quad_at = Vec::new();
    for q in &quads {
        quad_at.push(at);
        for v in q {
            put_f32s(&mut d, at, &[v.x, v.y, v.z, v.rhw]);
            put32(&mut d, at + 16, v.diffuse);
            put32(&mut d, at + 20, v.specular);
            put_f32s(&mut d, at + 24, &[v.u, v.v]);
            at += 32;
        }
    }
    assert!(at <= RESULTS, "too many vertices");
    program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, true, false)?;
        let args = [Arg::At(IID_D3D7), Arg::At(D3D)];
        c.com(a, l, DD, QUERY_INTERFACE, &args)?;
        for (desc, out) in [
            (DESC, TARGET),
            (Z_DESC, ZBUF),
            (RT_TEX_DESC, RT_TEX),
            (RT_ZSMALL_DESC, RT_ZSMALL),
            (RT_OFF_DESC, RT_OFF),
            (RT_SYS_DESC, RT_SYS),
        ] {
            let args = [Arg::At(desc), Arg::At(out), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        }
        let attach = |a: &mut CodeAssembler, c: &mut Calls, to: u32, z: u32| {
            c.com(a, l, to, SURF_ADD_ATTACHED_SURFACE, &[Arg::Val(z)])
        };
        calls.offscreen_larger = c.next;
        attach(a, &mut c, RT_OFF, ZBUF)?;
        calls.offscreen_smaller = c.next;
        attach(a, &mut c, RT_OFF, RT_ZSMALL)?;
        calls.system_smaller = c.next;
        attach(a, &mut c, RT_SYS, RT_ZSMALL)?;
        calls.texture_smaller = c.next;
        attach(a, &mut c, RT_TEX, RT_ZSMALL)?;
        calls.texture_second = c.next;
        attach(a, &mut c, RT_TEX, ZBUF)?;
        let args = [Arg::I(0), Arg::Val(RT_ZSMALL)];
        c.com(a, l, RT_TEX, SURF_DELETE_ATTACHED_SURFACE, &args)?;
        calls.target_shared = c.next;
        attach(a, &mut c, TARGET, ZBUF)?;
        calls.texture_shared = c.next;
        attach(a, &mut c, RT_TEX, ZBUF)?;
        let args = [Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE)];
        c.com(a, l, D3D, D3D7_CREATE_DEVICE, &args)?;
        c.com(a, l, DEVICE, DEV7_SET_VIEWPORT, &[Arg::At(VIEW)])?;
        let state = |a: &mut CodeAssembler, c: &mut Calls, s: u32, v: u32| {
            c.com(a, l, DEVICE, DEV7_SET_RENDER_STATE, &[Arg::I(s), Arg::I(v)])
        };
        state(a, &mut c, RS_ZENABLE, 1)?;
        state(a, &mut c, RS_ZFUNC, D3DCMP_LESSEQUAL)?;
        let clear = |a: &mut CodeAssembler, c: &mut Calls, flags: u32, color: u32, z: f32| {
            let args = [
                Arg::I(0),
                Arg::I(0),
                Arg::I(flags),
                Arg::I(color),
                Arg::I(z.to_bits()),
                Arg::I(0),
            ];
            c.com(a, l, DEVICE, DEV7_CLEAR, &args)
        };
        let draw = |a: &mut CodeAssembler, c: &mut Calls, at: u32| {
            c.com(a, l, DEVICE, DEV7_BEGIN_SCENE, &[])?;
            let args = [
                Arg::I(D3DPT_TRIANGLELIST),
                Arg::I(TL_FVF),
                Arg::At(at),
                Arg::I(6),
                Arg::I(0),
            ];
            c.com(a, l, DEVICE, DEV7_DRAW_PRIMITIVE, &args)?;
            c.com(a, l, DEVICE, DEV7_END_SCENE, &[])
        };
        let set_target = |a: &mut CodeAssembler, c: &mut Calls, target: u32| {
            let args = [Arg::Val(target), Arg::I(0)];
            c.com(a, l, DEVICE, DEV7_SET_RENDER_TARGET, &args)
        };
        let zenable = |a: &mut CodeAssembler, c: &mut Calls, out: u32| {
            let args = [Arg::I(RS_ZENABLE), Arg::At(out)];
            c.com(a, l, DEVICE, DEV7_GET_RENDER_STATE, &args)
        };
        clear(a, &mut c, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, BLUE, 1.0)?;
        // The texture, sharing the depth buffer.
        set_target(a, &mut c, RT_TEX)?;
        c.com(a, l, DEVICE, DEV7_SET_VIEWPORT, &[Arg::At(RT_VIEW)])?;
        zenable(a, &mut c, RT_ZENABLE_TEX)?;
        calls.texture_clear = c.next;
        clear(a, &mut c, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, RED, 1.0)?;
        draw(a, &mut c, quad_at[1])?;
        calls.texture_clear_z = c.next;
        clear(a, &mut c, D3DCLEAR_ZBUFFER, 0, 0.0)?;
        draw(a, &mut c, quad_at[0])?;
        // Back to the target.
        set_target(a, &mut c, TARGET)?;
        c.com(a, l, DEVICE, DEV7_SET_VIEWPORT, &[Arg::At(VIEW)])?;
        draw(a, &mut c, quad_at[2])?;
        // The off-screen surface without a depth buffer.
        set_target(a, &mut c, RT_OFF)?;
        zenable(a, &mut c, RT_ZENABLE_OFF)?;
        calls.offscreen_clear_z = c.next;
        clear(a, &mut c, D3DCLEAR_ZBUFFER, 0, 1.0)?;
        // The texture's pixels, then the target's.
        let args = [
            Arg::I(0),
            Arg::At(TEX_LOCK_DESC),
            Arg::I(DDLOCK_WAIT),
            Arg::I(0),
        ];
        c.com(a, l, RT_TEX, SURF_LOCK, &args)?;
        a.mov(esi, dword_ptr(l.at(TEX_LOCK_DESC + 0x24)))?;
        a.mov(edi, l.at(RT_PIXELS) as u32)?;
        a.mov(edx, 32)?;
        a.cld()?;
        let mut row = a.create_label();
        a.set_label(&mut row)?;
        a.mov(ecx, 16)?;
        a.rep().movsd()?;
        a.add(esi, dword_ptr(l.at(TEX_LOCK_DESC + 0x10)))?;
        a.sub(esi, 64)?;
        a.dec(edx)?;
        a.jnz(row)?;
        c.com(a, l, RT_TEX, SURF_UNLOCK, &[Arg::I(0)])?;
        read_target(a, l, &mut c, 16)?;
        finish(a, l)
    })
}

/// `rt_z_program` run to its end: the machine, where its data is, its
/// calls' results and where some of them are.
fn run_rt_z(test: &str) -> (Box<Cpu>, u32, Vec<u32>, RtZCalls) {
    let mut calls = RtZCalls::default();
    let (exe, data) = rt_z_program(&mut calls);
    let mut cpu = machine(test, exe);
    run_until_done(&mut cpu, data);
    let n = peek(&cpu, data + CALLS);
    let r = results(&cpu, data, n);
    (cpu, data, r, calls)
}

/// A texture in video memory takes a depth buffer of any size, smaller
/// or larger than itself, and one also attached to another surface; an
/// off-screen surface or a texture in system memory takes only one of
/// its own size. A surface takes one depth buffer at a time.
#[test]
fn a_texture_takes_a_depth_buffer_of_any_size() {
    let (_, _, r, calls) = run_rt_z("rtz_attach");
    let at = |i: u32| r[i as usize];
    assert_eq!(at(calls.offscreen_larger), DDERR_CANNOTATTACHSURFACE);
    assert_eq!(at(calls.offscreen_smaller), DDERR_CANNOTATTACHSURFACE);
    assert_eq!(at(calls.system_smaller), DDERR_CANNOTATTACHSURFACE);
    assert_eq!(at(calls.texture_smaller), 0);
    assert_eq!(at(calls.texture_second), DDERR_CANNOTATTACHSURFACE);
    assert_eq!(at(calls.target_shared), 0);
    assert_eq!(at(calls.texture_shared), 0);
}

/// A texture sharing the target's larger depth buffer, as Zanzarah's
/// share the screen's: its Clear of the depth succeeds and fills only
/// the depth buffer's pixels under the texture, and its draws are depth
/// tested. SetRenderTarget leaves ZENABLE on, on a surface without a
/// depth buffer too, whose Clear of the depth fails.
#[test]
fn a_texture_draws_with_a_larger_shared_depth_buffer() {
    let (cpu, data, r, calls) = run_rt_z("rtz_draw");
    let refused = [
        calls.offscreen_larger,
        calls.offscreen_smaller,
        calls.system_smaller,
        calls.texture_second,
        calls.offscreen_clear_z,
    ];
    for i in (1..r.len() as u32).filter(|i| !refused.contains(i)) {
        assert_eq!(r[i as usize], 0, "call {i}: {r:X?}");
    }
    let clear_z = r[calls.offscreen_clear_z as usize];
    assert_eq!(clear_z, D3DERR_ZBUFFER_NOTPRESENT);
    assert_eq!(peek(&cpu, data + RT_ZENABLE_TEX), 1);
    assert_eq!(peek(&cpu, data + RT_ZENABLE_OFF), 1);
    let pixel = |base: u32, width: u32, x: u32, y: u32| {
        let at = data + base + 2 * (width * y + x);
        (peek(&cpu, at & !3) >> (8 * (at & 2))) as u16
    };
    // The texture: the left quad behind depth 0, the right one drawn.
    assert_eq!(pixel(RT_PIXELS, 32, 4, 16), 0xF800);
    assert_eq!(pixel(RT_PIXELS, 32, 28, 16), 0x07E0);
    // The target: the quad behind the depth the texture's clear left in
    // the top left 32x32, drawn elsewhere.
    assert_eq!(pixel(PIXELS, 64, 4, 4), 0x001F);
    assert_eq!(pixel(PIXELS, 64, 28, 28), 0x001F);
    assert_eq!(pixel(PIXELS, 64, 40, 10), 0x07E0);
    assert_eq!(pixel(PIXELS, 64, 10, 40), 0x07E0);
}

// The 3D trace (`--trace-3d`).

/// The 3D trace at `path`: its events in order, without their numbers,
/// and the count of each.
pub(super) fn read_trace(path: &Path) -> (Vec<String>, HashMap<String, u64>) {
    let text = fs::read_to_string(path).unwrap();
    let events = text
        .lines()
        .map(|l| l.trim_start().split_once(' ').unwrap().1.to_string())
        .collect();
    let counts = fs::read_to_string(rust_dos::win32::trace3d::counts_path(path)).unwrap();
    let counts = counts
        .lines()
        .map(|l| {
            let (n, key) = l.split_once('\t').unwrap();
            (key.to_string(), n.parse().unwrap())
        })
        .collect();
    (events, counts)
}

/// The one event that starts with `start`, and its count.
#[track_caller]
pub(super) fn event<'a>(
    events: &'a [String],
    counts: &HashMap<String, u64>,
    start: &str,
) -> (&'a str, u64) {
    let found: Vec<&String> = events.iter().filter(|e| e.starts_with(start)).collect();
    assert_eq!(found.len(), 1, "{start:?} in {events:#?}");
    (found[0], counts[found[0]])
}

/// The scene the trace tests draw: a z-buffer and a texture, the W
/// buffer asked for, and two draws with the texture modulated.
fn traced_scene() -> Scene {
    Scene {
        api: Api::D3D7,
        card: None,
        clear: BLUE,
        zbuffer: Some(1.0),
        texture: Some([0xF800; 64]),
        texture_alpha: false,
        texture_system: false,
        steps: vec![
            Step::State(RS_ZENABLE, 2),
            Step::Stage(TSS_COLOROP, TOP_MODULATE),
            Step::Draw(corners()),
            Step::Draw(corners()),
        ],
    }
}

/// `exe` run to its end in the folder of `test`, with the 3D trace into
/// `t.trace` there when `trace`: the machine, and the trace's path.
fn run_traced(test: &str, exe: Vec<u8>, data: u32, trace: bool) -> (Box<Cpu>, PathBuf) {
    let mut cpu = machine(test, exe);
    let path = PathBuf::from("target/test_win32_d3d")
        .join(test)
        .join("t.trace");
    if trace {
        rust_dos::win32::trace3d::start(&mut cpu, &path).unwrap();
    }
    run_until_done(&mut cpu, data);
    rust_dos::win32::trace3d::flush(&mut cpu);
    (cpu, path)
}

#[test]
fn the_3d_trace_names_the_states_and_the_surfaces_of_each_call() {
    let (exe, data) = scene_program(&traced_scene());
    let (_, path) = run_traced("trace3d_scene", exe, data, true);
    let (events, counts) = read_trace(&path);
    let made = event(
        &events,
        &counts,
        "DDRAW.IDirectDraw_CreateSurface [64x64 OFFSCREENPLAIN|3DDEVICE] made [64x64 R5G6B5 ",
    );
    assert!(made.0.ends_with("] = OK"), "{made:?}");
    let attach = event(&events, &counts, "DDRAW.Surface_AddAttachedSurface [64x64 R5G6B5 ").0;
    let z = " gets [64x64 Z16 VIDEOMEMORY|ZBUFFER|LOCALVIDMEM] = OK";
    assert!(attach.ends_with(z), "{attach}");
    let clear = event(&events, &counts, "DDRAW.IDirect3DDevice7_Clear(").0;
    let start = "DDRAW.IDirect3DDevice7_Clear(rects=0,TARGET|ZBUFFER color=0xFF0000FF z=1.0 \
                 stencil=0) target=[64x64 R5G6B5 ";
    assert!(clear.starts_with(start), "{clear}");
    let z = " depth=[64x64 Z16 VIDEOMEMORY|ZBUFFER|LOCALVIDMEM] = OK";
    assert!(clear.ends_with(z), "{clear}");
    let states = [
        "DDRAW.IDirect3DDevice7_SetRenderState(ZENABLE,USEW) = OK",
        "DDRAW.IDirect3DDevice7_SetTextureStageState(0,COLOROP,MODULATE) = OK",
        "DDRAW.IDirect3DDevice7_SetTexture(0,R5G6B5) = OK",
    ];
    for s in states {
        assert_eq!(event(&events, &counts, s), (s, 1));
    }
    let draw =
        "DDRAW.IDirect3DDevice7_DrawPrimitive(TRIANGLELIST,XYZRHW|DIFFUSE|SPECULAR|TEX1) = OK";
    assert_eq!(event(&events, &counts, draw), (draw, 2));
    // The states the two draws used: once, counted twice.
    let (draw, n) = event(&events, &counts, "draw v7 ");
    assert_eq!(n, 2);
    let start = "draw v7 fvf=XYZRHW|DIFFUSE|SPECULAR|TEX1 z=USEW,1,LESSEQUAL ";
    assert!(draw.starts_with(start), "{draw}");
    assert!(
        draw.contains(" | s0 tex=1 c=MODULATE(TEXTURE,CURRENT) "),
        "{draw}"
    );
    assert!(!events.iter().any(|e| e.starts_with("process ")));
}

#[test]
fn the_3d_trace_names_the_vertex_format_of_an_idirect3ddevice3_draw() {
    // IDirect3DDevice3 shares IDirect3DDevice2's DrawPrimitive, whose
    // vertex type is a D3DVERTEXTYPE there and an FVF code here.
    let scene = Scene {
        api: Api::D3D6,
        steps: vec![Step::Draw(corners()), Step::Draw(corners())],
        ..traced_scene()
    };
    let (exe, data) = scene_program(&scene);
    let (_, path) = run_traced("trace3d_device3", exe, data, true);
    let (events, counts) = read_trace(&path);
    let draw =
        "DDRAW.IDirect3DDevice2_DrawPrimitive(TRIANGLELIST,XYZRHW|DIFFUSE|SPECULAR|TEX1) = OK";
    assert_eq!(event(&events, &counts, draw), (draw, 2));
}

#[test]
fn the_3d_trace_changes_nothing_and_without_it_no_file_is_written() {
    let draw = |test: &str, trace: bool| {
        let (exe, data) = scene_program(&traced_scene());
        let (cpu, path) = run_traced(test, exe, data, trace);
        let n = peek(&cpu, data + CALLS);
        let pixels: Vec<u32> = (0..32 * 64)
            .map(|i| peek(&cpu, data + PIXELS + 4 * i))
            .collect();
        let mut files: Vec<String> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        (results(&cpu, data, n), pixels, files)
    };
    let (r_off, pixels_off, files_off) = draw("trace3d_off", false);
    let (r_on, pixels_on, files_on) = draw("trace3d_on", true);
    assert!(r_off[1..].iter().all(|&hr| hr == 0), "results: {r_off:X?}");
    assert_eq!(r_on, r_off);
    assert_eq!(pixels_on, pixels_off);
    // The session makes Program Files and WINDOWS's temporary folder at
    // its start.
    let files = ["Program Files", "T.EXE", "WINDOWS"];
    assert_eq!(files_off, files);
    assert_eq!(files_on, [&files[..], &["t.trace", "t.trace.counts"]].concat());
}

#[test]
fn the_3d_trace_tells_process_vertices_from_draws() {
    let (exe, data) = process_program();
    let (_, path) = run_traced("trace3d_process", exe, data, true);
    let (events, counts) = read_trace(&path);
    let (process, n) = event(&events, &counts, "process v7 ");
    assert!(
        process.starts_with("process v7 fvf=XYZ|NORMAL z="),
        "{process}"
    );
    assert!(process.contains(" lighting=1/1 "), "{process}");
    assert_eq!(n, 1);
    let (draw, n) = event(&events, &counts, "draw v7 ");
    assert!(draw.starts_with("draw v7 fvf=XYZRHW|DIFFUSE z="), "{draw}");
    assert_eq!(n, 1);
    let call = "DDRAW.IDirect3DVertexBuffer_ProcessVertices(op=0x401,flags=0x0) = OK";
    assert_eq!(event(&events, &counts, call), (call, 1));
}

const D3D7_ENUM_ZBUFFER_FORMATS: u32 = 6;
const DEV7_ENUM_TEXTURE_FORMATS: u32 = 4;
/// Where the program keeps its two callbacks' addresses.
const ENUM_OK: u32 = 0x2C;
const ENUM_CANCEL: u32 = 0x30;

#[test]
fn the_3d_trace_has_what_an_enumeration_offered_and_what_the_callback_said() {
    let mut d = data();
    target_desc(&mut d, DESC, 124, 64, 64);
    let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        // The callbacks (item, context): one goes on, the other stops.
        // Each CALL over one pushes its address.
        let mut after_ok = a.create_label();
        a.call(after_ok)?;
        a.mov(eax, 1)?;
        a.ret_1(8)?;
        a.set_label(&mut after_ok)?;
        a.pop(dword_ptr(l.at(ENUM_OK)))?;
        let mut after_cancel = a.create_label();
        a.call(after_cancel)?;
        a.xor(eax, eax)?;
        a.ret_1(8)?;
        a.set_label(&mut after_cancel)?;
        a.pop(dword_ptr(l.at(ENUM_CANCEL)))?;
        start(a, l, &mut c, true, false)?;
        let args = [Arg::At(IID_D3D7), Arg::At(D3D)];
        c.com(a, l, DD, QUERY_INTERFACE, &args)?;
        let args = [Arg::At(IID_HAL), Arg::Val(ENUM_OK), Arg::I(0)];
        c.com(a, l, D3D, D3D7_ENUM_ZBUFFER_FORMATS, &args)?;
        let args = [Arg::At(DESC), Arg::At(TARGET), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        let args = [Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE)];
        c.com(a, l, D3D, D3D7_CREATE_DEVICE, &args)?;
        let args = [Arg::Val(ENUM_CANCEL), Arg::I(0)];
        c.com(a, l, DEVICE, DEV7_ENUM_TEXTURE_FORMATS, &args)?;
        finish(a, l)
    });
    let (cpu, path) = run_traced("trace3d_enum", exe, data, true);
    let r = results(&cpu, data, 9);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    let (events, counts) = read_trace(&path);
    let z: Vec<&String> = events
        .iter()
        .filter(|e| e.starts_with("DDRAW.EnumZBufferFormats item "))
        .collect();
    assert!(!z.is_empty(), "{events:#?}");
    assert!(z.iter().all(|e| e.ends_with(" -> OK")), "{z:#?}");
    assert!(
        z.iter()
            .any(|e| e.as_str() == "DDRAW.EnumZBufferFormats item Z16 -> OK"),
        "{z:#?}"
    );
    // The callback stopped the list at its first item.
    let textures: Vec<&String> = events
        .iter()
        .filter(|e| e.starts_with("DDRAW.EnumTextureFormats item "))
        .collect();
    assert_eq!(textures.len(), 1, "{events:#?}");
    assert!(textures[0].ends_with(" -> CANCEL"), "{textures:?}");
    assert_eq!(counts[textures[0].as_str()], 1);
}

const DEV2_ENUM_TEXTURE_FORMATS: u32 = 9;
/// What the program's texture format callback saw: every format's
/// DDPIXELFORMAT flags ORed together, and how many formats there were.
const SEEN_FLAGS: u32 = 0x34;
const SEEN_COUNT: u32 = 0x38;

#[test]
fn direct3d_5s_enum_texture_formats_lists_only_rgb_and_palettized_formats() {
    // A ToadForce has FOURCC, alpha, luminance and bump formats too,
    // which IDirect3DDevice3's list hands out as DDPIXELFORMAT.
    // Warhammer: Dark Omen takes each format IDirect3DDevice2 gives it
    // that isn't palettized as RGB, and spins on a zero channel mask.
    let mut d = data();
    target_desc(&mut d, DESC, 108, 64, 64);
    let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        // The callback (surface description, context), its address
        // pushed by the CALL over it.
        let mut after = a.create_label();
        a.call(after)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(eax, dword_ptr(eax + 0x4C))?;
        a.or(dword_ptr(l.at(SEEN_FLAGS)), eax)?;
        a.inc(dword_ptr(l.at(SEEN_COUNT)))?;
        a.mov(eax, 1)?;
        a.ret_1(8)?;
        a.set_label(&mut after)?;
        a.pop(dword_ptr(l.at(ENUM_OK)))?;
        start(a, l, &mut c, false, false)?;
        let args = [Arg::At(IID_D3D2), Arg::At(D3D)];
        c.com(a, l, DD, QUERY_INTERFACE, &args)?;
        let args = [Arg::At(DESC), Arg::At(TARGET), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        let args = [Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE)];
        c.com(a, l, D3D, D3D2_CREATE_DEVICE, &args)?;
        let args = [Arg::Val(ENUM_OK), Arg::I(0)];
        c.com(a, l, DEVICE, DEV2_ENUM_TEXTURE_FORMATS, &args)?;
        a.mov(dword_ptr(l.at(CALLS)), c.next)?;
        finish(a, l)
    });
    let mut cpu = machine_toadforce("enum_texture_formats_v2", exe);
    run_until_done(&mut cpu, data);
    let n = peek(&cpu, data + CALLS);
    let r = results(&cpu, data, n);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    // DDPF_ALPHA, DDPF_FOURCC, DDPF_LUMINANCE and DDPF_BUMPDUDV.
    let flags = peek(&cpu, data + SEEN_FLAGS);
    assert_eq!(flags & (0x2 | 0x4 | 0x2_0000 | 0x8_0000), 0, "{flags:X}");
    // Six RGB formats and P8.
    assert_eq!(peek(&cpu, data + SEEN_COUNT), 7);
}

/// Where a list of devices that `list_devices` makes puts the pointers of
/// each one's GUID and name.
const DEVICE_LIST: u32 = 0x700;
const DEVICES_LISTED: usize = 3;

/// List IDirect3D2's devices from the DirectDraw object at DD, and keep
/// the pointers that the callback gets.
fn list_devices(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    const D3D2_ENUM_DEVICES: u32 = 3;
    // The callback: GUID, description, name, two D3DDEVICEDESC, context.
    let mut after = a.create_label();
    a.call(after)?;
    a.mov(ecx, dword_ptr(l.at(SEEN_COUNT)))?;
    a.mov(eax, dword_ptr(esp + 4))?;
    a.mov(dword_ptr(ecx * 8 + l.at(DEVICE_LIST)), eax)?;
    a.mov(eax, dword_ptr(esp + 12))?;
    a.mov(dword_ptr(ecx * 8 + l.at(DEVICE_LIST + 4)), eax)?;
    a.inc(dword_ptr(l.at(SEEN_COUNT)))?;
    a.mov(eax, 1)?;
    a.ret_1(24)?;
    a.set_label(&mut after)?;
    a.pop(dword_ptr(l.at(ENUM_OK)))?;
    let args = [Arg::At(IID_D3D2), Arg::At(D3D)];
    c.com(a, l, DD, QUERY_INTERFACE, &args)?;
    let args = [Arg::Val(ENUM_OK), Arg::I(0)];
    c.com(a, l, D3D, D3D2_ENUM_DEVICES, &args)
}

/// Copy the first four bytes of what each kept pointer points at now.
fn look_at_devices(a: &mut CodeAssembler, l: &Layout, to: u32) -> Result<(), IcedError> {
    for i in 0..2 * DEVICES_LISTED as u32 {
        a.mov(eax, dword_ptr(l.at(DEVICE_LIST + 4 * i)))?;
        a.mov(eax, dword_ptr(eax))?;
        a.mov(dword_ptr(l.at(to + 4 * i)), eax)?;
    }
    Ok(())
}

fn assert_devices_kept(cpu: &Cpu, at: u32) {
    let kept: Vec<u32> = (0..2 * DEVICES_LISTED as u32)
        .map(|i| peek(cpu, at + 4 * i))
        .collect();
    let name = |text: &[u8; 4]| u32::from_le_bytes(*text);
    let [ramp, rgb, hal] = [name(b"Ramp"), name(b"RGB "), name(b"Dire")];
    let expected = [0xf208_6b20, ramp, 0xa466_5c60, rgb, 0x84e6_3de0, hal];
    assert_eq!(kept, expected, "{kept:X?}");
}

// Windows 98 SE, fixtures/probe-d3d-enum-pointers: each device's GUID and
// name have a place of their own that outlasts the list. Super Taxi Driver
// keeps the GUIDs' pointers and makes its device from one of them later.
#[test]
fn the_guids_that_enum_devices_gives_stay_where_they_are() {
    const KEPT: u32 = DEVICE_LIST + 0x20;
    let (exe, data) = program(&[USER32, DDRAW], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, false, false)?;
        list_devices(a, l, &mut c)?;
        look_at_devices(a, l, KEPT)?;
        a.mov(dword_ptr(l.at(CALLS)), c.next)?;
        finish(a, l)
    });
    let mut cpu = machine("enum_devices_pointers", exe);
    run_until_done(&mut cpu, data);
    let n = peek(&cpu, data + CALLS);
    let r = results(&cpu, data, n);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    assert_eq!(peek(&cpu, data + SEEN_COUNT), DEVICES_LISTED as u32);
    assert_devices_kept(&cpu, data + KEPT);
}

// The same probe: they are there after DDRAW is freed, and after it is
// loaded again.
#[test]
fn the_guids_that_enum_devices_gives_outlast_ddraw() {
    const KERNEL32: (&str, &[&str]) = (
        "KERNEL32.DLL",
        &["LoadLibraryA", "GetProcAddress", "FreeLibrary"],
    );
    const RELEASE: u32 = 2;
    const DLL: u32 = 0x7c0;
    const CREATE: u32 = 0x7d0;
    const MODULE: u32 = 0x7f0;
    const KEPT: u32 = DEVICE_LIST + 0x20;
    let mut data = data();
    put(&mut data, DLL, b"DDRAW.DLL\0");
    put(&mut data, CREATE, b"DirectDrawCreate\0");
    let (exe, data) = program(&[KERNEL32], &data, |a, l| {
        let mut c = Calls { next: 0 };
        c.api(a, l, 0, &[Arg::At(DLL)])?;
        a.mov(dword_ptr(l.at(MODULE)), eax)?;
        c.api(a, l, 1, &[Arg::Val(MODULE), Arg::At(CREATE)])?;
        a.push(0)?;
        a.push(l.at(DD) as u32 as i32)?;
        a.push(0)?;
        a.call(eax)?;
        list_devices(a, l, &mut c)?;
        c.com(a, l, D3D, RELEASE, &[])?;
        c.com(a, l, DD, RELEASE, &[])?;
        c.api(a, l, 2, &[Arg::Val(MODULE)])?;
        look_at_devices(a, l, KEPT)?;
        c.api(a, l, 0, &[Arg::At(DLL)])?;
        look_at_devices(a, l, KEPT + 0x20)?;
        a.mov(dword_ptr(l.at(CALLS)), c.next)?;
        finish(a, l)
    });
    let mut cpu = machine("enum_devices_reload", exe);
    run_until_done(&mut cpu, data);
    let r = results(&cpu, data, peek(&cpu, data + CALLS));
    // The list's two calls succeed, the last Release leaves no reference,
    // and DDRAW is freed and there again.
    assert_eq!(r[2..4], [0, 0], "{r:X?}");
    assert_eq!(r[5..], [0, 1, r[0]], "{r:X?}");
    assert_eq!(peek(&cpu, data + SEEN_COUNT), DEVICES_LISTED as u32);
    assert_devices_kept(&cpu, data + KEPT);
    assert_devices_kept(&cpu, data + KEPT + 0x20);
}

// The same scenes on a ToadForce, whose HAL sends them to the card as
// level 1 commands. The card's pixels are defined
// (`docs/toadforce-spec.md`), so these are exact.

fn toadforce_scene(steps: Vec<Step>) -> Scene {
    Scene {
        api: Api::D3D7,
        card: None,
        clear: 0,
        zbuffer: None,
        texture: None,
        texture_alpha: false,
        texture_system: false,
        steps,
    }
}

#[test]
fn a_toadforce_draws_a_gouraud_shaded_triangle() {
    let scene = toadforce_scene(vec![Step::Draw(corners())]);
    let p = draw_scene_toadforce("toadforce_gouraud", &scene);
    assert_rgb(&p, 5, 5, [255, 0, 0], 16);
    assert_rgb(&p, 57, 5, [0, 255, 0], 24);
    assert_rgb(&p, 5, 57, [0, 0, 255], 24);
    assert_rgb(&p, 22, 22, [85, 85, 85], 24);
    assert_rgb(&p, 60, 60, [0, 0, 0], 0);
}

#[test]
fn a_toadforce_samples_a_texture_where_it_is() {
    // Red, green, blue and white quarters.
    let texels = std::array::from_fn(|i| match (i % 8 >= 4, i / 8 >= 4) {
        (false, false) => 0xF800,
        (true, false) => 0x07E0,
        (false, true) => 0x001F,
        (true, true) => 0xFFFF,
    });
    let scene = Scene {
        texture: Some(texels),
        ..toadforce_scene(vec![Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, WHITE))])
    };
    let p = draw_scene_toadforce("toadforce_textured", &scene);
    assert_rgb(&p, 16, 16, [255, 0, 0], 0);
    assert_rgb(&p, 48, 16, [0, 255, 0], 0);
    assert_rgb(&p, 16, 48, [0, 0, 255], 0);
    assert_rgb(&p, 48, 48, [255, 255, 255], 0);
    assert_rgb(&p, 63, 0, [0, 255, 0], 0);
    assert_rgb(&p, 63, 63, [255, 255, 255], 0);

    // With its color key on, the keyed texels are left out.
    let scene = Scene {
        clear: BLUE,
        texture: Some(texels),
        ..toadforce_scene(vec![
            Step::Key(0x07E0),
            Step::State(RS_COLORKEYENABLE, 1),
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, WHITE)),
        ])
    };
    let p = draw_scene_toadforce("toadforce_keyed", &scene);
    assert_rgb(&p, 16, 16, [255, 0, 0], 0);
    assert_rgb(&p, 48, 16, [0, 0, 255], 0);
    assert_rgb(&p, 48, 48, [255, 255, 255], 0);
}

#[test]
fn a_toadforce_tests_depth_blends_and_fogs() {
    let scene = Scene {
        zbuffer: Some(1.0),
        ..toadforce_scene(vec![
            Step::State(RS_ZENABLE, 1),
            Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.25, GREEN)),
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.75, RED)),
        ])
    };
    let p = draw_scene_toadforce("toadforce_ztest", &scene);
    assert_rgb(&p, 10, 30, [0, 255, 0], 0);
    assert_rgb(&p, 50, 30, [255, 0, 0], 0);

    let scene = Scene {
        clear: BLUE,
        ..toadforce_scene(vec![
            Step::State(RS_ALPHABLENDENABLE, 1),
            Step::State(RS_SRCBLEND, 5),
            Step::State(RS_DESTBLEND, 6),
            Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.5, 0x80FF_0000)),
        ])
    };
    let p = draw_scene_toadforce("toadforce_blend", &scene);
    assert_rgb(&p, 16, 30, [128, 0, 127], 12);
    assert_rgb(&p, 48, 30, [0, 0, 255], 0);

    let fogged = |alpha: u32, x0: f32, x1: f32| {
        quad(x0, 0.0, x1, 32.0, 0.5, WHITE)
            .into_iter()
            .map(|v| with_fog(v, alpha))
            .collect()
    };
    // Table fog, linear from 0 to 1: half at depth 0.5. The projection
    // matrix is the identity, with which Direct3D's table fog goes by
    // depth, whatever the vertices' w (a Voodoo has fog by w only).
    let table = quad(0.0, 32.0, 64.0, 64.0, 0.5, WHITE)
        .into_iter()
        .map(|v| Tl { rhw: 0.5, ..v })
        .collect();
    let scene = toadforce_scene(vec![
        Step::State(RS_FOGENABLE, 1),
        Step::State(RS_FOGCOLOR, 0x00_FF00),
        Step::Draw(fogged(0, 0.0, 32.0)),
        Step::Draw(fogged(0xFF, 32.0, 64.0)),
        Step::State(RS_FOGTABLEMODE, 3),
        Step::State(RS_FOGSTART, 0f32.to_bits()),
        Step::State(RS_FOGEND, 1f32.to_bits()),
        Step::Draw(table),
    ]);
    let p = draw_scene_toadforce("toadforce_fog", &scene);
    assert_rgb(&p, 16, 16, [0, 255, 0], 0);
    assert_rgb(&p, 48, 16, [255, 255, 255], 0);
    assert_rgb(&p, 32, 48, [128, 255, 128], 12);
}

/// What vertex fog goes by: white quads at 100, 210 and 300 from the
/// camera, and at 300 without fog, in black fog. Vulture (Hell-Copter)
/// has its camera in the projection matrix and draws through
/// IDirect3DDevice2, whose HAL device fogs by the projected w, so the
/// nearest quad stays white there (#5040). IDirect3DDevice3 and
/// IDirect3DDevice7 fog by z after the world and view matrices, and leave
/// a z below 0 without fog. Before a world or view matrix is set
/// (`unset`), IDirect3DDevice3 takes 0 for z. Before Direct3D 7 an
/// exponential fog is a linear one. The colours are those of Windows 98 SE on a Voodoo3
/// (`fixtures/probe-d3d-vertex-fog/`). A ToadForce, which no probe
/// covers, has them too, but for a z below 0 where fog goes by z.
#[test]
fn vertex_fog_goes_by_w_or_by_the_eyes_z_with_the_interface() {
    const LINEAR: u32 = 3;
    const EXP: u32 = 1;
    // z' = (z - 1) * 1000 / 999 and w' = z, for a camera at `at` along z.
    // `back` looks the other way, so the quads are at z below 0.
    let projection = |at: f32, back: bool| {
        let z = if back { -1.0f32 } else { 1.0 };
        let mut m = [0f32; 16];
        (m[0], m[5]) = (1.0, 1.0);
        (m[10], m[11]) = (z * 1000.0 / 999.0, z);
        (m[14], m[15]) = (-1000.0 / 999.0 - at * 1000.0 / 999.0, -at);
        m
    };
    let quad = |column: usize, z: f32, d: f32, lvertex: bool| {
        let (x0, x1) = (column as f32 / 2.0 - 1.0, column as f32 / 2.0 - 0.5);
        let corner = |x: f32, y: f32| {
            let mut v = [x * d, y * d, z].map(f32::to_bits).to_vec();
            if lvertex {
                // D3DLVERTEX: a reserved word, and texture coordinates.
                v.extend([0, 0xFFFF_FFFF, 0xFF00_0000, 0, 0]);
            } else {
                v.extend([0xFFFF_FFFF, 0xFF00_0000]);
            }
            v
        };
        [
            (x0, 1.0),
            (x1, 1.0),
            (x0, -1.0),
            (x0, -1.0),
            (x1, 1.0),
            (x1, -1.0),
        ]
        .map(|(x, y)| corner(x, y))
        .concat()
    };
    let cases = [
        ("vfog5", Api::D3D5, LINEAR, 50.0, false, [255, 128, 0]),
        ("vfog6", Api::D3D6, LINEAR, 50.0, false, [255, 0, 0]),
        ("vfog7", Api::D3D7, LINEAR, 50.0, false, [255, 0, 0]),
        ("vfog5_back", Api::D3D5, LINEAR, 0.0, true, [255, 128, 0]),
        ("vfog6_back", Api::D3D6, LINEAR, 0.0, true, [255, 255, 255]),
        ("vfog7_back", Api::D3D7, LINEAR, 0.0, true, [255, 255, 255]),
        ("vfog5_exp", Api::D3D5, EXP, 0.0, false, [255, 162, 85]),
        ("vfog6_exp", Api::D3D6, EXP, 0.0, false, [255, 162, 85]),
        ("vfog7_exp", Api::D3D7, EXP, 0.0, false, [171, 110, 77]),
        // Factors above 1, of which the lowest byte is left.
        ("vfog7_exp_back", Api::D3D7, EXP, 0.0, true, [124, 79, 79]),
        // No world or view matrix, and fog from -100 to 100.
        ("vfog6_unset", Api::D3D6, LINEAR, 50.0, false, [128; 3]),
    ];
    for (test, api, mode, at, back, want) in cases {
        let unset = test == "vfog6_unset";
        let (start, end) = if mode == EXP {
            (100.0f32, 400.0f32)
        } else if unset {
            (-100.0, 100.0)
        } else {
            (175.0, 245.0)
        };
        let numbers = [mode, start.to_bits(), end.to_bits(), 0.004f32.to_bits()];
        // The states: FOGMODE to FOGDENSITY as light states before
        // Direct3D 7, and as render states there.
        let (transform, fog, vertex) = match api {
            Api::D3D5 => (DEV2_SET_TRANSFORM, (DEV2_SET_LIGHT_STATE, [4, 5, 6, 7]), 2),
            Api::D3D6 => (
                DEV3_SET_TRANSFORM,
                (DEV3_SET_LIGHT_STATE, [4, 5, 6, 7]),
                LVERTEX_FVF,
            ),
            _ => (
                DEV7_SET_TRANSFORM,
                (DEV7_SET_RENDER_STATE, [140, 36, 37, 38]),
                D3DFVF_XYZ | D3DFVF_DIFFUSE | D3DFVF_SPECULAR,
            ),
        };
        let identity = std::array::from_fn::<f32, 16, _>(|i| (i % 5 == 0) as u32 as f32);
        let mut steps = vec![
            Step::State(RS_CULLMODE, 1),
            Step::State(RS_FOGENABLE, 1),
            Step::State(RS_FOGCOLOR, 0),
            Step::Call(transform, vec![3], bits(&projection(at, back))),
        ];
        if !unset {
            for matrix in [TS_WORLD, TS_VIEW] {
                steps.push(Step::Call(transform, vec![matrix], bits(&identity)));
            }
        }
        if api.seven() {
            steps.push(Step::State(RS_LIGHTING, 0));
        }
        for (state, number) in fog.1.into_iter().zip(numbers) {
            steps.push(Step::Call(fog.0, vec![state, number], vec![]));
        }
        for (column, d) in [100.0, 210.0, 300.0, 300.0].into_iter().enumerate() {
            if column == 3 {
                steps.push(Step::State(RS_FOGENABLE, 0));
            }
            let z = if back { -d } else { at + d };
            let words = quad(column, z, d, !api.seven());
            steps.push(Step::World(vertex, words, 6));
        }
        let scene = Scene {
            api,
            ..toadforce_scene(steps)
        };
        let check = |p: &[u16], on: &str| {
            for (column, want) in want.into_iter().chain([255]).enumerate() {
                let got = rgb(p, 16 * column + 8, 32);
                assert!(
                    near(got, [want; 3], 12),
                    "{test} on {on}, quad {column}: {got:?}"
                );
            }
        };
        check(&draw_scene(test, &scene), "a Voodoo3");
        // The ToadForce goes by the size of z where Windows' z has a sign.
        if api == Api::D3D5 || !back {
            let run = run_scene_anyhow(&format!("{test}_toadforce"), &scene, true);
            check(&run.pixels, "a ToadForce");
            // With the camera in the projection the pipeline transforms
            // all of a Direct3D 5 device's draws, the one without fog too,
            // and so it does before a Direct3D 6 device's first matrix.
            let kept = (api == Api::D3D5 && at != 0.0) || unset;
            let counts = run.cpu.bus.toadforce.as_ref().unwrap().counts();
            assert_eq!(counts.rejected, 0, "{test}");
            assert_eq!(counts.transformed, if kept { 0 } else { 4 }, "{test}");
        }
    }
}

/// Table fog, linear from 0 to 1000, on two quads at depth 0.5 whose
/// vertices have a w of 1 and of 500: by w it leaves the first white and
/// fogs the second half green, by depth it leaves both white. Before
/// Direct3D 7, a device goes by w until a program sets the projection,
/// and then the matrix says: an identity means depth. From Direct3D 7 on
/// the first matrix, an identity, counts already. Microsoft's reference
/// rasterizer does this on Windows 98 SE
/// (`fixtures/probe-d3d-table-fog/`). Panzer Commander sets no
/// projection and draws its fog through IDirect3DDevice2 (#4403).
/// MultiplyTransform doesn't set one, or change the one that fog goes by.
#[test]
fn a_toadforce_fogs_by_w_until_a_projection_is_set() {
    let at_w = |x: f32, w: f32| {
        quad(x, 0.0, x + 32.0, 64.0, 0.5, WHITE)
            .into_iter()
            .map(|v| Tl { rhw: 1.0 / w, ..v })
            .collect()
    };
    let set = |method: u32, transform: u32, w: [f32; 4]| {
        let mut m = [0f32; 16];
        (m[0], m[5], m[10]) = (1.0, 1.0, 1.0);
        for i in 0..4 {
            m[4 * i + 3] = w[i];
        }
        Step::Call(method, vec![transform], m.map(f32::to_bits).to_vec())
    };
    // The projection, multiplied by the matrix.
    let (world, projection, multiplied) = (1, 3, 103);
    let (affine, perspective) = ([0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 0.0]);
    let cases = [
        ("fog6_none", Api::D3D6, vec![], true),
        ("fog6_world", Api::D3D6, vec![(world, affine)], true),
        (
            "fog6_identity",
            Api::D3D6,
            vec![(projection, affine)],
            false,
        ),
        (
            "fog6_perspective",
            Api::D3D6,
            vec![(projection, perspective)],
            true,
        ),
        // A matrix set after the first one counts too.
        (
            "fog6_identity_then_perspective",
            Api::D3D6,
            vec![(projection, affine), (projection, perspective)],
            true,
        ),
        (
            "fog6_multiplied",
            Api::D3D6,
            vec![(multiplied, affine)],
            true,
        ),
        (
            "fog6_identity_then_multiplied",
            Api::D3D6,
            vec![(projection, affine), (multiplied, perspective)],
            false,
        ),
        ("fog7_none", Api::D3D7, vec![], false),
        (
            "fog7_perspective",
            Api::D3D7,
            vec![(projection, perspective)],
            true,
        ),
    ];
    for (test, api, transforms, by_w) in cases {
        let method = match api {
            Api::D3D6 => DEV3_SET_TRANSFORM,
            _ => DEV7_SET_TRANSFORM,
        };
        let mut steps: Vec<Step> = transforms
            .into_iter()
            .map(|(t, w)| match t == multiplied {
                true => set(DEV3_MULTIPLY_TRANSFORM, projection, w),
                false => set(method, t, w),
            })
            .collect();
        steps.extend([
            Step::State(RS_FOGENABLE, 1),
            Step::State(RS_FOGCOLOR, 0x00_FF00),
            Step::State(RS_FOGTABLEMODE, 3),
            Step::State(RS_FOGSTART, 0f32.to_bits()),
            Step::State(RS_FOGEND, 1000f32.to_bits()),
            Step::Draw(at_w(0.0, 1.0)),
            Step::Draw(at_w(32.0, 500.0)),
        ]);
        let scene = Scene {
            api,
            ..toadforce_scene(steps)
        };
        let p = draw_scene_toadforce(test, &scene);
        let far = if by_w { 128 } else { 255 };
        for (x, want, tolerance) in [(16, [255, 255, 255], 0), (48, [far, 255, far], 12)] {
            let got = rgb(&p, x, 32);
            assert!(near(got, want, tolerance), "{test}: ({x}, 32) is {got:?}");
        }
    }
}

/// The render target's pixels after `scene` on a ToadForce, with the
/// HAL's binds: all of them, and those that found the card's state
/// right already (`hal::toadforce::bind`). A debug build binds again
/// on each of those and stops if that sends the card anything.
fn scene_binds(test: &str, scene: &Scene) -> (Vec<u16>, [u64; 2]) {
    let mut checked = Vec::new();
    let (exe, data) = scene_program_with(scene, 16, false, &mut checked);
    let mut cpu = machine_toadforce(test, exe);
    run_until_done(&mut cpu, data);
    drew_on_the_card(&cpu, scene);
    let n = peek(&cpu, data + CALLS);
    let r = results(&cpu, data, n);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    let pixels = (0..64 * 64)
        .map(|i| {
            let at = data + PIXELS + 2 * i;
            (peek(&cpu, at & !3) >> (8 * (at & 2))) as u16
        })
        .collect();
    (pixels, rust_dos::win32::snapshot::ddraw(&cpu).binds)
}

#[test]
fn a_toadforce_keeps_its_state_for_draws_of_the_same_states() {
    // Three draws with nothing set between them: the first binds the
    // card's state, the others find it there.
    let third = |n: f32| quad(21.0 * n, 0.0, 21.0 * (n + 1.0), 64.0, 0.5, RED);
    let scene = toadforce_scene(vec![
        Step::Draw(third(0.0)),
        Step::Draw(third(1.0)),
        Step::Draw(third(2.0)),
    ]);
    let (p, binds) = scene_binds("toadforce_kept", &scene);
    assert_eq!(binds, [3, 2]);
    for x in [10, 31, 52] {
        assert_rgb(&p, x, 30, [255, 0, 0], 0);
    }

    // A state set to the value it has is no change either.
    let scene = toadforce_scene(vec![
        Step::State(RS_SHADEMODE, 2),
        Step::Draw(third(0.0)),
        Step::State(RS_SHADEMODE, 2),
        Step::Stage(TSS_COLOROP, TOP_MODULATE),
        Step::Draw(third(1.0)),
    ]);
    let (_, binds) = scene_binds("toadforce_kept_same", &scene);
    assert_eq!(binds, [2, 1]);
}

#[test]
fn a_toadforce_draw_after_a_change_has_the_new_state() {
    let green = [0x07E0; 64];
    let (left, right) = (
        quad(0.0, 0.0, 32.0, 64.0, 0.5, WHITE),
        quad(32.0, 0.0, 64.0, 64.0, 0.5, WHITE),
    );
    let draws = |before: Vec<Step>, change: Vec<Step>| {
        let mut steps = before;
        steps.push(Step::Draw(left.clone()));
        steps.extend(change);
        steps.push(Step::Draw(right.clone()));
        steps
    };
    type Case = (&'static str, bool, Vec<Step>, Vec<Step>, [u32; 3]);
    let cases: Vec<Case> = vec![
        // A render state: the second quad is added to the blue behind
        // it.
        (
            "render",
            false,
            vec![Step::State(RS_SRCBLEND, 2), Step::State(RS_DESTBLEND, 2)],
            vec![Step::State(RS_ALPHABLENDENABLE, 1)],
            [0, 255, 255],
        ),
        // A stage state: the second quad has the vertices' white in
        // place of the texture's green.
        (
            "stage",
            false,
            vec![],
            vec![Step::Stage(TSS_COLOROP, TOP_SELECTARG2)],
            [255, 255, 255],
        ),
        // The texture's surface: with its color key set, the second
        // quad's texels are all left out. Where the card samples the
        // texture, and of the HAL's copy of one in system memory.
        (
            "key",
            false,
            vec![Step::State(RS_COLORKEYENABLE, 1)],
            vec![Step::Key(0x07E0)],
            [0, 0, 255],
        ),
        (
            "key_copy",
            true,
            vec![Step::State(RS_COLORKEYENABLE, 1)],
            vec![Step::Key(0x07E0)],
            [0, 0, 255],
        ),
    ];
    for (name, texture_system, before, change, want) in cases {
        let scene = Scene {
            clear: BLUE,
            texture: Some(green),
            texture_system,
            ..toadforce_scene(draws(before, change))
        };
        let (p, binds) = scene_binds(&format!("toadforce_change_{name}"), &scene);
        assert_eq!(binds, [2, 0], "{name}");
        assert_rgb(&p, 16, 30, [0, 255, 0], 0);
        assert_rgb(&p, 48, 30, want, 0);
    }

    // A clear takes the card's state to set the target: the draw after
    // it binds anew, and draws over what was cleared.
    let scene = Scene {
        clear: BLUE,
        ..toadforce_scene(vec![
            Step::Draw(left.clone()),
            Step::Clear(D3DCLEAR_TARGET, RED),
            Step::Draw(right.clone()),
        ])
    };
    let (p, binds) = scene_binds("toadforce_change_clear", &scene);
    assert_eq!(binds, [2, 0]);
    assert_rgb(&p, 16, 30, [255, 0, 0], 0);
    assert_rgb(&p, 48, 30, [255, 255, 255], 0);
}

#[test]
fn a_toadforce_draws_direct3d_6_flat_shading_points_and_lines() {
    let scene = Scene {
        api: Api::D3D6,
        clear: 0xFF00_0080,
        ..toadforce_scene(vec![Step::Draw(corners())])
    };
    let p = draw_scene_toadforce("toadforce_d3d6", &scene);
    assert_rgb(&p, 5, 5, [255, 0, 0], 16);
    assert_rgb(&p, 22, 22, [85, 85, 85], 24);
    assert_rgb(&p, 60, 60, [0, 0, 0x84], 4);

    let scene = toadforce_scene(vec![
        Step::State(RS_SHADEMODE, 1),
        Step::Draw(corners()),
    ]);
    let p = draw_scene_toadforce("toadforce_flat", &scene);
    assert_rgb(&p, 22, 22, [255, 0, 0], 0);
    assert_rgb(&p, 50, 8, [255, 0, 0], 0);

    let scene = toadforce_scene(vec![
        Step::Prims(D3DPT_POINTLIST, vec![tl(10.0, 10.0, 0.5, WHITE)]),
        Step::Prims(
            D3DPT_LINELIST,
            vec![tl(20.0, 20.0, 0.5, RED), tl(30.0, 20.0, 0.5, RED)],
        ),
    ]);
    let p = draw_scene_toadforce("toadforce_points", &scene);
    assert_rgb(&p, 10, 10, [255, 255, 255], 0);
    assert_rgb(&p, 11, 10, [0, 0, 0], 0);
    assert_rgb(&p, 20, 20, [255, 0, 0], 0);
    assert_rgb(&p, 29, 20, [255, 0, 0], 0);
    assert_rgb(&p, 25, 21, [0, 0, 0], 0);
}

#[test]
fn a_toadforce_draws_into_a_32_bit_target_with_a_24_bit_depth_buffer() {
    let scene = Scene {
        zbuffer: Some(1.0),
        ..toadforce_scene(vec![
            Step::State(RS_ZENABLE, 1),
            Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.25, 0xFF12_3456)),
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.75, 0xFFAB_CDEF)),
        ])
    };
    let p = draw_scene32_toadforce("toadforce_32", &scene);
    assert_eq!(p[30 * 64 + 10], 0x12_3456);
    assert_eq!(p[30 * 64 + 50], 0xAB_CDEF);
}

// Vertices the card transforms and lights itself.

const RS_CULLMODE: u32 = 22;
const RS_LIGHTING: u32 = 137;
const TS_WORLD: u32 = 1;
const TS_VIEW: u32 = 2;

fn bits(numbers: &[f32]) -> Vec<u32> {
    numbers.iter().map(|n| n.to_bits()).collect()
}

/// A triangle of positions and, if given, one normal or one color
/// for all three, as the words of its vertices.
fn world_triangle(p: [[f32; 3]; 3], normal: Option<[f32; 3]>, color: Option<u32>) -> Vec<u32> {
    let mut words = Vec::new();
    for position in p {
        words.extend(bits(&position));
        words.extend(normal.iter().flat_map(|n| bits(n)));
        words.extend(color);
    }
    words
}

/// A D3DLIGHT7 that is white: its type, position, direction and the
/// angles of a spot light's cones.
fn light7(kind: u32, position: [f32; 3], direction: [f32; 3], cones: [f32; 2]) -> Vec<u32> {
    let mut words = vec![kind];
    words.extend(bits(&[1.0; 4]));
    words.extend(bits(&[0.0; 8]));
    words.extend(bits(&position));
    words.extend(bits(&direction));
    // Its range and falloff, and no attenuation.
    words.extend(bits(&[10.0, 1.0, 1.0, 0.0, 0.0]));
    words.extend(bits(&cones));
    words
}

/// SetMaterial of a D3DMATERIAL7 with the diffuse color `diffuse`, and
/// light 0 as `light`, switched on.
fn lit_by(light: Vec<u32>, diffuse: [f32; 3]) -> Vec<Step> {
    let mut material = bits(&[diffuse[0], diffuse[1], diffuse[2], 1.0]);
    material.extend(bits(&[0.0; 13]));
    vec![
        Step::State(RS_CULLMODE, 1),
        Step::Call(DEV7_SET_MATERIAL, vec![], material),
        Step::Call(DEV7_SET_LIGHT, vec![0], light),
        Step::Call(DEV7_LIGHT_ENABLE, vec![0, 1], vec![]),
    ]
}

#[test]
fn a_toadforce_transforms_vertices_by_the_devices_matrices() {
    // The top left quarter's upper triangle, which the world matrix
    // moves into the top right quarter.
    let triangle = [[-1.0, 1.0, 0.5], [0.0, 1.0, 0.5], [-1.0, 0.0, 0.5]];
    let mut world = [0.0f32; 16];
    (world[0], world[5], world[10], world[15], world[12]) = (1.0, 1.0, 1.0, 1.0, 1.0);
    let scene = toadforce_scene(vec![
        Step::State(RS_LIGHTING, 0),
        Step::State(RS_CULLMODE, 1),
        Step::Call(DEV7_SET_TRANSFORM, vec![TS_WORLD], bits(&world)),
        Step::World(
            D3DFVF_XYZ | D3DFVF_DIFFUSE,
            world_triangle(triangle, None, Some(0xFF12_3456)),
            3,
        ),
    ]);
    let p = draw_scene32_toadforce("toadforce_world", &scene);
    assert_eq!(p[5 * 64 + 40], 0x12_3456);
    assert_eq!(p[5 * 64 + 34], 0x12_3456);
    assert_eq!(p[5 * 64 + 20], 0);
    assert_eq!(p[30 * 64 + 40], 0);
    // What is off the target's right edge is cut.
    assert_eq!(p[6 * 64 + 63], 0);
    assert_eq!(p[64 + 61], 0x12_3456);
}

#[test]
fn a_toadforce_lights_vertices_with_the_devices_lights_and_material() {
    // A light along z, on a surface that faces it and on one tilted
    // so that the cosine is 0.8.
    let facing = [[-1.0, 1.0, 0.5], [0.0, 1.0, 0.5], [-1.0, 0.0, 0.5]];
    let tilted = [[0.0, 1.0, 0.5], [1.0, 1.0, 0.5], [0.0, 0.0, 0.5]];
    let fvf = D3DFVF_XYZ | D3DFVF_NORMAL;
    let mut steps = lit_by(light7(3, [0.0; 3], [0.0, 0.0, 1.0], [0.0; 2]), [1.0, 0.5, 0.25]);
    steps.push(Step::World(
        fvf,
        world_triangle(facing, Some([0.0, 0.0, -1.0]), None),
        3,
    ));
    steps.push(Step::World(
        fvf,
        world_triangle(tilted, Some([0.0, 0.6, -0.8]), None),
        3,
    ));
    let p = draw_scene32_toadforce("toadforce_lit", &toadforce_scene(steps));
    assert_eq!(p[5 * 64 + 5], 0xFF_8040);
    assert_eq!(p[5 * 64 + 40], 0xCC_6633);
    assert_eq!(p[40 * 64 + 40], 0);
}

/// Direct3D 6 lights a vertex that has a normal only while
/// D3DLIGHTSTATE_MATERIAL names a material. A new device has none: its
/// vertices keep their diffuse colour, and one without a colour is
/// white, as on Windows 98 SE's DirectX 6.1
/// (fixtures/probe-d3d-null-material). Lit with an empty material, they
/// were black, and Earthworm Jim 3D's rooms with them.
#[test]
fn direct3d6_lights_nothing_without_a_material() {
    let fvf = D3DFVF_XYZ | D3DFVF_NORMAL;
    let normal = Some([0.0, 0.0, -1.0]);
    let top_left = [[-1.0, 1.0, 0.5], [0.0, 1.0, 0.5], [-1.0, 0.0, 0.5]];
    let top_right = [[0.0, 1.0, 0.5], [1.0, 1.0, 0.5], [0.0, 0.0, 0.5]];
    let green = world_triangle(top_left, normal, Some(GREEN));
    let scene = Scene {
        api: Api::D3D6,
        clear: BLUE,
        ..toadforce_scene(vec![
            Step::State(RS_CULLMODE, 1),
            Step::World(fvf | D3DFVF_DIFFUSE, green, 3),
            Step::World(fvf, world_triangle(top_right, normal, None), 3),
        ])
    };
    let p = draw_scene("d3d6_no_material", &scene);
    assert_eq!(p[5 * 64 + 5], 0x07E0, "a vertex's own colour");
    assert_eq!(p[5 * 64 + 40], 0xFFFF, "white without one");
    assert_eq!(p[40 * 64 + 40], 0x001F, "the clear's blue");
}

/// A spot light behind a camera that looks the other way round, at a
/// small triangle in the middle of its cone.
fn spot_scene(card: bool) -> Scene {
    let mut view = [0.0f32; 16];
    (view[0], view[5], view[10], view[15]) = (-1.0, 1.0, -1.0, 1.0);
    let triangle = [[-0.1, 0.1, -0.5], [0.1, 0.1, -0.5], [-0.1, -0.1, -0.5]];
    let spot = light7(2, [0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [1.0, 2.0]);
    let mut steps = lit_by(spot, [1.0; 3]);
    steps.push(Step::Call(DEV7_SET_TRANSFORM, vec![TS_VIEW], bits(&view)));
    steps.push(Step::World(
        D3DFVF_XYZ | D3DFVF_NORMAL,
        world_triangle(triangle, Some([0.0, 0.0, 1.0]), None),
        3,
    ));
    let scene = toadforce_scene(steps);
    if card { scene } else { Scene { api: Api::D3D7, ..scene } }
}

#[test]
fn a_spot_light_points_where_the_view_matrix_turns_it() {
    // The card's transform and lighting.
    let p = draw_scene32_toadforce("toadforce_spot", &spot_scene(true));
    let lit = p[30 * 64 + 33];
    assert!(lit & 0xFF >= 0xF8 && lit >> 16 >= 0xF8, "{lit:X}");
    // The pipeline's, for a Voodoo3.
    let p = draw_scene("voodoo3_spot", &spot_scene(false));
    assert_rgb(&p, 33, 30, [255, 255, 255], 12);
}

/// A quad over the whole target, of positions alone, with a texture of
/// red, green, blue and white quarters on stage 0, whose coordinates
/// are the camera-space position through `matrix` with the
/// D3DTSS_TEXTURETRANSFORMFLAGS `flags`.
fn generated_scene(matrix: [f32; 16], flags: u32) -> Scene {
    let texels = std::array::from_fn(|i| match (i % 8 >= 4, i / 8 >= 4) {
        (false, false) => 0xF800,
        (true, false) => 0x07E0,
        (false, true) => 0x001F,
        (true, true) => 0xFFFF,
    });
    let quad = [
        [-1.0, 1.0, 0.5],
        [1.0, 1.0, 0.5],
        [-1.0, -1.0, 0.5],
        [1.0, 1.0, 0.5],
        [1.0, -1.0, 0.5],
        [-1.0, -1.0, 0.5],
    ];
    let scene = toadforce_scene(vec![
        Step::State(RS_LIGHTING, 0),
        Step::State(RS_CULLMODE, 1),
        Step::Stage(TSS_TEXCOORDINDEX, TCI_CAMERASPACEPOSITION),
        Step::Stage(TSS_TEXTURETRANSFORMFLAGS, flags),
        Step::Call(DEV7_SET_TRANSFORM, vec![16], bits(&matrix)),
        Step::World(D3DFVF_XYZ, quad.iter().flat_map(|p| bits(p)).collect(), 6),
    ]);
    Scene {
        texture: Some(texels),
        ..scene
    }
}

const TSS_TEXCOORDINDEX: u32 = 11;
const TSS_TEXTURETRANSFORMFLAGS: u32 = 24;
const TCI_CAMERASPACENORMAL: u32 = 0x1_0000;
const TCI_CAMERASPACEPOSITION: u32 = 0x2_0000;
const TTFF_PROJECTED: u32 = 0x100;
const RS_NORMALIZENORMALS: u32 = 143;

/// The quarters of `generated_scene`'s texture, each where the matrix
/// puts it.
fn assert_quarters(p: &[u16]) {
    assert_rgb(p, 16, 16, [255, 0, 0], 8);
    assert_rgb(p, 48, 16, [0, 255, 0], 8);
    assert_rgb(p, 16, 48, [0, 0, 255], 8);
    assert_rgb(p, 48, 48, [255, 255, 255], 8);
}

#[test]
fn texture_coordinates_made_from_the_position_go_through_the_texture_matrix() {
    // u is x / 2 + 0.5 and v is 0.5 - y / 2: the texture over the
    // target once. D3DTTFF_COUNT2.
    let mut matrix = [0.0f32; 16];
    (matrix[0], matrix[12], matrix[5], matrix[13]) = (0.5, 0.5, -0.5, 0.5);
    let scene = generated_scene(matrix, 2);
    // The pipeline's, for a Voodoo3, and the card's.
    assert_quarters(&draw_scene("voodoo3_generated", &scene));
    assert_quarters(&draw_scene_toadforce("toadforce_generated", &scene));
}

#[test]
fn projected_texture_coordinates_are_divided_by_the_last_one() {
    // Twice the coordinates, and 2 as the third: D3DTTFF_COUNT3 and
    // D3DTTFF_PROJECTED divide the first two by it.
    let mut matrix = [0.0f32; 16];
    (matrix[0], matrix[12], matrix[5], matrix[13]) = (1.0, 1.0, -1.0, 1.0);
    matrix[14] = 2.0;
    let scene = generated_scene(matrix, 3 | TTFF_PROJECTED);
    assert_quarters(&draw_scene("voodoo3_projected", &scene));
    assert_quarters(&draw_scene_toadforce("toadforce_projected", &scene));
    // Transformed vertices keep their set, and with no count the
    // fourth coordinate divides it, which is 1 for a set of two. The
    // ToadForce takes such vertices with four coordinates a set.
    let scene = Scene {
        steps: vec![
            Step::Stage(TSS_TEXTURETRANSFORMFLAGS, TTFF_PROJECTED),
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, WHITE)),
        ],
        ..scene
    };
    assert_quarters(&draw_scene("voodoo3_projected_tl", &scene));
    assert_quarters(&draw_scene_toadforce("toadforce_projected_tl", &scene));
}

#[test]
fn normals_coordinates_are_made_from_are_normalized_without_lighting() {
    // Normals 10 long toward the quad's corners, made 1 long by
    // D3DRENDERSTATE_NORMALIZENORMALS: the texture matrix then puts the
    // texture over the target once. At their own length the texture
    // would repeat ten times, and the right quarters would be the left
    // ones' colours.
    let mut matrix = [0.0f32; 16];
    let k = 0.5f32.sqrt();
    (matrix[0], matrix[12], matrix[5], matrix[13]) = (k, 0.5, -k, 0.5);
    let n = 50.0f32.sqrt();
    let corners = [
        [-1.0, 1.0],
        [1.0, 1.0],
        [-1.0, -1.0],
        [1.0, 1.0],
        [1.0, -1.0],
        [-1.0, -1.0],
    ];
    let vertices = corners
        .iter()
        .flat_map(|&[x, y]| bits(&[x, y, 0.5, x * n, y * n, 0.0]))
        .collect();
    let scene = generated_scene(matrix, 2);
    let scene = Scene {
        steps: vec![
            Step::State(RS_LIGHTING, 0),
            Step::State(RS_CULLMODE, 1),
            Step::State(RS_NORMALIZENORMALS, 1),
            Step::Stage(TSS_TEXCOORDINDEX, TCI_CAMERASPACENORMAL),
            Step::Stage(TSS_TEXTURETRANSFORMFLAGS, 2),
            Step::Call(DEV7_SET_TRANSFORM, vec![16], bits(&matrix)),
            Step::World(D3DFVF_XYZ | D3DFVF_NORMAL, vertices, 6),
        ],
        ..scene
    };
    assert_quarters(&draw_scene("voodoo3_normalized", &scene));
    assert_quarters(&draw_scene_toadforce("toadforce_normalized", &scene));
}

/// The texture of red, green, blue and white quarters on four stages,
/// each with its own set of coordinates: the first three add up the
/// quarters their sets name, and the fourth multiplies by its own.
/// `sets` are the four sets' coordinates, the same at every vertex of
/// a quad over the target's top left quarter, of transformed vertices
/// or of positions the device's identity matrices leave where they are.
fn four_texture_scene(transformed: bool, sets: [[f32; 2]; 4]) -> Scene {
    let texels = std::array::from_fn(|i| match (i % 8 >= 4, i / 8 >= 4) {
        (false, false) => 0xF800,
        (true, false) => 0x07E0,
        (false, true) => 0x001F,
        (true, true) => 0xFFFF,
    });
    let corners: [[f32; 2]; 6] = [
        [0.0, 0.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
    ];
    let mut words = Vec::new();
    for [x, y] in corners {
        match transformed {
            true => words.extend(bits(&[x * 32.0, y * 32.0, 0.5, 1.0])),
            false => words.extend(bits(&[x - 1.0, 1.0 - y, 0.5])),
        }
        words.extend(sets.iter().flat_map(|set| bits(set)));
    }
    let position = if transformed { D3DFVF_XYZRHW } else { D3DFVF_XYZ };
    let stage = |stage: u32, state: u32, value: u32| {
        Step::Call(DEV7_SET_TEXTURE_STAGE_STATE, vec![stage, state, value], vec![])
    };
    let scene = toadforce_scene(vec![
        Step::State(RS_LIGHTING, 0),
        Step::State(RS_CULLMODE, 1),
        Step::Texture(1),
        Step::Texture(2),
        Step::Texture(3),
        stage(0, TSS_COLOROP, TOP_SELECTARG1),
        stage(1, TSS_COLOROP, TOP_ADD),
        stage(2, TSS_COLOROP, TOP_ADD),
        stage(3, TSS_COLOROP, TOP_MODULATE),
        // D3DFVF_TEX4.
        Step::World(position | 0x400, words, 6),
    ]);
    Scene {
        texture: Some(texels),
        ..scene
    }
}

/// Two indexed draws of vertices the device transforms: the window's
/// quarters at the left in red, from eight vertices, and then the one at
/// the top right in green, from four, which have the memory of the first
/// draw's. Each has a vertex in the middle that no index names. The card
/// that transforms them draws what the pipeline does for a Voodoo3.
#[test]
fn an_indexed_draw_of_vertices_to_transform_draws_its_own_triangles() {
    let quarter = |[x, y]: [f32; 2], color: u32| -> Vec<u32> {
        [[x, y], [x + 1.0, y], [x, y - 1.0], [x + 1.0, y - 1.0]]
            .iter()
            .flat_map(|&[x, y]| [&bits(&[x, y, 0.5])[..], &[color]].concat())
            .collect()
    };
    let fvf = D3DFVF_XYZ | D3DFVF_DIFFUSE;
    let unused = [&bits(&[0.0, 0.0, 0.5])[..], &[BLUE]].concat();
    let left = [quarter([-1.0, 1.0], RED), unused.clone(), quarter([-1.0, 0.0], RED)].concat();
    let right = [unused, quarter([0.0, 1.0], GREEN)].concat();
    let scene = toadforce_scene(vec![
        Step::State(RS_LIGHTING, 0),
        Step::State(RS_CULLMODE, 1),
        Step::IndexedWorld(fvf, left, 9, vec![0, 1, 2, 1, 3, 2, 5, 6, 7, 6, 8, 7]),
        Step::IndexedWorld(fvf, right, 5, vec![1, 2, 3, 2, 4, 3]),
    ]);
    for p in [
        draw_scene_toadforce("toadforce_indexed", &scene),
        draw_scene("voodoo3_indexed", &scene),
    ] {
        assert_rgb(&p, 16, 16, [255, 0, 0], 8);
        assert_rgb(&p, 16, 48, [255, 0, 0], 8);
        assert_rgb(&p, 48, 16, [0, 255, 0], 8);
        assert_rgb(&p, 48, 48, [0, 0, 0], 0);
    }
}

#[test]
fn a_toadforce_draws_with_four_textures_each_at_its_own_coordinates() {
    // The quarters' centres: red, green and blue add up to white, and
    // the fourth stage leaves what its own quarter has of it.
    let (red, green, blue) = ([0.25, 0.25], [0.75, 0.25], [0.25, 0.75]);
    for transformed in [true, false] {
        // The pipeline's screen vertices, and the card's transform.
        let draw = |fourth: [f32; 2]| {
            let scene = four_texture_scene(transformed, [red, green, blue, fourth]);
            draw_scene_toadforce("toadforce_four", &scene)
        };
        assert_rgb(&draw(blue), 16, 16, [0, 0, 255], 8);
        assert_rgb(&draw(green), 16, 16, [0, 255, 0], 8);
        let shot = draw(red);
        assert_rgb(&shot, 16, 16, [255, 0, 0], 8);
        // Past the quad.
        assert_rgb(&shot, 48, 16, [0, 0, 0], 0);
    }
}

/// A quad over the target's top left quarter with a cube map of six
/// colours, filled where `filled` says, sampled in the direction
/// `direction` at every vertex: of transformed vertices, or of
/// positions the device's identity matrices leave where they are.
fn cube_scene(transformed: bool, direction: [f32; 3], filled: Filled) -> Scene {
    let corners: [[f32; 2]; 6] = [
        [0.0, 0.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
    ];
    let mut words = Vec::new();
    for [x, y] in corners {
        match transformed {
            true => words.extend(bits(&[x * 32.0, y * 32.0, 0.5, 1.0])),
            false => words.extend(bits(&[x - 1.0, 1.0 - y, 0.5])),
        }
        words.extend(bits(&direction));
    }
    let position = if transformed { D3DFVF_XYZRHW } else { D3DFVF_XYZ };
    toadforce_scene(vec![
        Step::State(RS_LIGHTING, 0),
        Step::State(RS_CULLMODE, 1),
        Step::Cube(CUBE_COLOURS.map(|(colour, _)| colour), filled),
        Step::Stage(TSS_COLOROP, TOP_SELECTARG1),
        // D3DFVF_TEX1 with D3DFVF_TEXCOORDSIZE3(0).
        Step::World(position | 0x100 | 1 << 16, words, 6),
    ])
}

/// The faces' colours as 565 texels and as the pixels they draw: red,
/// green, blue, yellow, cyan and magenta for +x, -x, +y, -y, +z, -z.
const CUBE_COLOURS: [(u16, [u32; 3]); 6] = [
    (0xF800, [255, 0, 0]),
    (0x07E0, [0, 255, 0]),
    (0x001F, [0, 0, 255]),
    (0xFFE0, [255, 255, 0]),
    (0x07FF, [0, 255, 255]),
    (0xF81F, [255, 0, 255]),
];

#[test]
fn a_toadforce_samples_a_cube_map_in_the_direction_of_its_coordinates() {
    for transformed in [true, false] {
        // The pipeline's screen vertices, and the card's transform.
        for (direction, (_, rgb)) in CUBE_DIRECTIONS.into_iter().zip(CUBE_COLOURS) {
            let scene = cube_scene(transformed, direction, Filled::Video);
            let p = draw_scene_toadforce("toadforce_cube", &scene);
            assert_rgb(&p, 16, 16, rgb, 8);
            // Past the quad.
            assert_rgb(&p, 48, 16, [0, 0, 0], 0);
        }
    }
}

/// Directions that point at the faces +x, -x, +y, -y, +z and -z.
const CUBE_DIRECTIONS: [[f32; 3]; 6] = [
    [1.0, 0.2, -0.3],
    [-1.0, 0.2, 0.3],
    [0.2, 1.0, 0.3],
    [-0.2, -1.0, 0.3],
    [0.2, -0.3, 1.0],
    [0.2, 0.3, -1.0],
];

#[test]
fn a_toadforce_samples_a_cube_map_from_system_memory_and_one_loaded_from_it() {
    // The HAL's copy of all six faces, and IDirect3DDevice7::Load's
    // copy of each face into a cube map in video memory.
    for filled in [Filled::System, Filled::Loaded] {
        for (direction, (_, rgb)) in CUBE_DIRECTIONS.into_iter().zip(CUBE_COLOURS) {
            let scene = cube_scene(true, direction, filled);
            let p = draw_scene_toadforce("toadforce_cube_copied", &scene);
            assert_rgb(&p, 16, 16, rgb, 8);
        }
    }
}

#[test]
fn a_toadforce_samples_a_cube_map_in_a_format_it_has_not() {
    // The converted copy has all six faces of each level.
    for (direction, (_, [red, green, blue])) in CUBE_DIRECTIONS.into_iter().zip(CUBE_COLOURS) {
        let scene = cube_scene(true, direction, Filled::Converted);
        let p = draw_scene_toadforce("toadforce_cube_converted", &scene);
        // The same texels with their red and blue the other way round.
        assert_rgb(&p, 16, 16, [blue, green, red], 8);
    }
}

#[test]
fn the_t_and_l_hal_device_draws_as_the_hal_device_does() {
    let scene = |api| {
        let facing = [[-1.0, 1.0, 0.5], [0.0, 1.0, 0.5], [-1.0, 0.0, 0.5]];
        let light = light7(3, [0.0; 3], [0.0, 0.0, 1.0], [0.0; 2]);
        let mut steps = lit_by(light, [1.0, 0.5, 0.25]);
        steps.push(Step::World(
            D3DFVF_XYZ | D3DFVF_NORMAL,
            world_triangle(facing, Some([0.0, 0.0, -1.0]), None),
            3,
        ));
        steps.push(Step::Draw(quad(32.0, 32.0, 64.0, 64.0, 0.5, 0xFF12_3456)));
        Scene {
            api,
            ..toadforce_scene(steps)
        }
    };
    let p = draw_scene32_toadforce("toadforce_tnl_device", &scene(Api::D3D7Tnl));
    assert_eq!(p[5 * 64 + 5], 0xFF_8040);
    assert_eq!(p[40 * 64 + 40], 0x12_3456);
    // Every pixel is the HAL device's.
    let hal = draw_scene32_toadforce("toadforce_hal_device", &scene(Api::D3D7));
    assert!(p == hal, "the T&L HAL device's picture differs from the HAL's");
}

const D3D7_ENUM_DEVICES: u32 = 3;
const DEV7_GET_CAPS: u32 = 3;
/// Where the device's description is read to.
const CAPS7: u32 = 0x600;

/// GetCaps returns the runtime's descriptor size even for earlier
/// callers, without writing past the size they gave it.
#[test]
fn legacy_device_caps_fit_the_requested_size() {
    const HW: u32 = 0x800;
    const SW: u32 = 0x900;
    const CANARY: u32 = 0xAB_CDEF;
    for size in [172, 204] {
        let mut d = data();
        target_desc(&mut d, DESC, 108, 64, 64);
        for at in [HW, SW] {
            put32(&mut d, at, size);
            put32(&mut d, at + size, CANARY);
        }
        let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
            let mut c = Calls { next: 0 };
            start(a, l, &mut c, false, false)?;
            c.com(a, l, DD, QUERY_INTERFACE, &[Arg::At(IID_D3D3), Arg::At(D3D)])?;
            let args = [Arg::At(DESC), Arg::At(TARGET), Arg::I(0)];
            c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
            let create = [Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE), Arg::I(0)];
            c.com(a, l, D3D, D3D3_CREATE_DEVICE, &create)?;
            c.com(a, l, DEVICE, 3, &[Arg::At(HW), Arg::At(SW)])?;
            a.mov(dword_ptr(l.at(CALLS)), c.next)?;
            finish(a, l)
        });
        let mut cpu = machine(&format!("legacy_caps_{size}"), exe);
        run_until_done(&mut cpu, data);
        let calls = results(&cpu, data, peek(&cpu, data + CALLS));
        assert!(calls[1..].iter().all(|&hr| hr == 0), "{calls:X?}");
        for at in [HW, SW] {
            assert_eq!(peek(&cpu, data + at), 252);
            assert_eq!(peek(&cpu, data + at + size), CANARY);
            assert_eq!(peek(&cpu, data + at + 4) & 0x600, 0);
            assert_eq!(peek(&cpu, data + at + 0xA8), 1024);
        }
    }
}

fn check_guard_band_caps(test: &str, d3d7: bool) {
    const ENUMERATED: u32 = 0x700;
    const HAL_CAPS: u32 = 0x800;
    const HEL_CAPS: u32 = 0x900;
    let band_offset = if d3d7 { 0x98 } else { 0xD8 };
    let mut d = data();
    target_desc(&mut d, DESC, if d3d7 { 124 } else { 108 }, 64, 64);
    for at in [HAL_CAPS, HEL_CAPS] {
        put32(&mut d, at, 252);
    }
    let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let mut after = a.create_label();
        a.call(after)?;
        a.mov(ecx, dword_ptr(l.at(SEEN)))?;
        a.imul_3(ecx, ecx, 20)?;
        if d3d7 {
            a.mov(edx, dword_ptr(esp + 12))?;
            a.mov(eax, dword_ptr(edx + 0xC4))?;
        } else {
            a.mov(eax, dword_ptr(esp + 4))?;
            a.mov(eax, dword_ptr(eax))?;
            a.mov(edx, dword_ptr(esp + 20))?;
            let mut have_desc = a.create_label();
            a.cmp(eax, HAL)?;
            a.jne(have_desc)?;
            a.mov(edx, dword_ptr(esp + 16))?;
            a.set_label(&mut have_desc)?;
        }
        a.mov(dword_ptr(ecx + l.at(ENUMERATED)), eax)?;
        for i in [0, 4, 8, 12] {
            a.mov(eax, dword_ptr(edx + band_offset + i))?;
            a.mov(dword_ptr(ecx + l.at(ENUMERATED + 4 + i as u32)), eax)?;
        }
        a.inc(dword_ptr(l.at(SEEN)))?;
        a.mov(eax, 1)?;
        a.ret_1(if d3d7 { 16 } else { 24 })?;
        a.set_label(&mut after)?;
        a.pop(dword_ptr(l.at(ENUM_OK)))?;
        start(a, l, &mut c, d3d7, false)?;
        let iid = if d3d7 { IID_D3D7 } else { IID_D3D3 };
        c.com(a, l, DD, QUERY_INTERFACE, &[Arg::At(iid), Arg::At(D3D)])?;
        c.com(a, l, D3D, D3D7_ENUM_DEVICES, &[Arg::Val(ENUM_OK), Arg::I(0)])?;
        let args = [Arg::At(DESC), Arg::At(TARGET), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        let create = [Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE), Arg::I(0)];
        let caps = [Arg::At(HAL_CAPS), Arg::At(HEL_CAPS)];
        if d3d7 {
            c.com(a, l, D3D, D3D7_CREATE_DEVICE, &create[..3])?;
            c.com(a, l, DEVICE, DEV7_GET_CAPS, &caps[..1])?;
        } else {
            c.com(a, l, D3D, D3D3_CREATE_DEVICE, &create)?;
            c.com(a, l, DEVICE, 3, &caps)?;
        }
        a.mov(dword_ptr(l.at(CALLS)), c.next)?;
        finish(a, l)
    });
    for (board, expected) in [
        (Board::Banshee, [-2048.0, -2048.0, 2048.0, 2048.0]),
        (Board::Voodoo3, [0.0; 4]),
    ] {
        let mut cpu = machine_with(test, Some(board), exe.clone());
        run_until_done(&mut cpu, data);
        let calls = results(&cpu, data, peek(&cpu, data + CALLS));
        assert!(calls[1..].iter().all(|&hr| hr == 0), "{calls:X?}");
        let read_band = |at| [0, 4, 8, 12].map(|i| peek_f32(&cpu, data + at + i));
        assert_eq!(peek(&cpu, data + SEEN), 2);
        assert_eq!(peek(&cpu, data + ENUMERATED), RGB);
        // The RGB device keeps its band whatever the card. DirectX 8.0a's
        // reports a nonzero one (`voodoo3-guard-band/win95-dx8a.txt`),
        // which waits for a measurement of 9.0c's (#3592).
        assert_eq!(read_band(ENUMERATED + 4), [0.0; 4], "{board:?} RGB");
        assert_eq!(peek(&cpu, data + ENUMERATED + 20), HAL);
        let enumerated = read_band(ENUMERATED + 24);
        let device = read_band(HAL_CAPS + band_offset as u32);
        assert_eq!((enumerated, device), (expected, expected), "{board:?}: enum and device");
    }
}

#[test]
fn direct3d_6_reports_voodoo3_guard_band_caps() {
    check_guard_band_caps("d3d6_guard_band_caps", false);
}

#[test]
fn direct3d_7_reports_voodoo3_guard_band_caps() {
    check_guard_band_caps("d3d7_guard_band_caps", true);
}

/// A program that lists Direct3D 7's devices, makes the T&L HAL
/// device and reads its description: its results, with the machine
/// and the lines of the 3D trace.
fn tnl_device_program(test: &str, toadforce: bool) -> (Box<Cpu>, u32, Vec<String>) {
    let mut d = data();
    target_desc(&mut d, DESC, 124, 64, 64);
    tnl_guid(&mut d, IID_HAL);
    let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        // The callback (description, name, device description,
        // context), which goes on.
        let mut after = a.create_label();
        a.call(after)?;
        a.mov(eax, 1)?;
        a.ret_1(16)?;
        a.set_label(&mut after)?;
        a.pop(dword_ptr(l.at(ENUM_OK)))?;
        start(a, l, &mut c, true, false)?;
        let args = [Arg::At(IID_D3D7), Arg::At(D3D)];
        c.com(a, l, DD, QUERY_INTERFACE, &args)?;
        let args = [Arg::Val(ENUM_OK), Arg::I(0)];
        c.com(a, l, D3D, D3D7_ENUM_DEVICES, &args)?;
        let args = [Arg::At(DESC), Arg::At(TARGET), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        let args = [Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE)];
        c.com(a, l, D3D, D3D7_CREATE_DEVICE, &args)?;
        // The calls as far as CreateDevice. Without a device there
        // is nothing to ask.
        a.mov(dword_ptr(l.at(CALLS)), c.next)?;
        let mut done = a.create_label();
        a.test(eax, eax)?;
        a.jnz(done)?;
        c.com(a, l, DEVICE, DEV7_GET_CAPS, &[Arg::At(CAPS7)])?;
        a.set_label(&mut done)?;
        finish(a, l)
    });
    let mut cpu = if toadforce {
        machine_toadforce(test, exe)
    } else {
        machine(test, exe)
    };
    let path = PathBuf::from("target/test_win32_d3d")
        .join(test)
        .join("t.trace");
    rust_dos::win32::trace3d::start(&mut cpu, &path).unwrap();
    run_until_done(&mut cpu, data);
    rust_dos::win32::trace3d::flush(&mut cpu);
    let (events, _) = read_trace(&path);
    let devices = events
        .into_iter()
        .filter(|e| e.starts_with("DDRAW.EnumDevices item "))
        .collect();
    (cpu, data, devices)
}

#[test]
fn a_toadforce_has_direct3d_7s_t_and_l_hal_device_beside_the_hal_one() {
    const TNL: u32 = 0x1_0000;
    let (cpu, data, devices) = tnl_device_program("tnl_device_toadforce", true);
    // The RGB device, the HAL device, then the T&L HAL device, which
    // alone says the card transforms and lights.
    assert_eq!(devices.len(), 3, "{devices:#?}");
    assert!(devices[0].contains("\"RGB Emulation\""), "{devices:#?}");
    let devices = &devices[1..];
    assert!(devices[0].contains("\"Direct3D HAL\""), "{devices:#?}");
    assert!(devices[1].contains("\"Direct3D T&L HAL\""), "{devices:#?}");
    let devcaps = |line: &str| {
        let at = line.find("devcaps=0x").unwrap() + 10;
        let hex: String = line[at..].chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        u32::from_str_radix(&hex, 16).unwrap()
    };
    assert_eq!(devcaps(&devices[0]) & TNL, 0);
    assert_eq!(devcaps(&devices[1]) & TNL, TNL);
    let r = results(&cpu, data, peek(&cpu, data + CALLS) + 1);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    // The device made says what it is: the capability, eight lights
    // on at once and its GUID.
    assert_eq!(peek(&cpu, data + CAPS7) & TNL, TNL);
    assert_eq!(peek(&cpu, data + CAPS7 + 0xBC), 8);
    assert_eq!(peek(&cpu, data + CAPS7 + 0xC4), 0xF504_9E78);
    // wMaxUserClipPlanes and, above it, wMaxVertexBlendMatrices: the
    // four world matrices the card blends a vertex between.
    assert_eq!(peek(&cpu, data + CAPS7 + 0xD4), 6 | 4 << 16);

    // A Voodoo3 has the RGB device and the HAL device, and makes no
    // T&L HAL device.
    let (cpu, data, devices) = tnl_device_program("tnl_device_voodoo3", false);
    assert_eq!(devices.len(), 2, "{devices:#?}");
    assert_eq!(devcaps(&devices[1]) & TNL, 0);
    let r = results(&cpu, data, peek(&cpu, data + CALLS));
    assert_eq!(r.last(), Some(&0x8007_000E), "results: {r:X?}");
}

#[test]
fn a_toadforce_draws_with_a_copy_of_a_texture_in_system_memory() {
    let texels = std::array::from_fn(|i| match (i % 8 >= 4, i / 8 >= 4) {
        (false, false) => 0xF800,
        (true, false) => 0x07E0,
        (false, true) => 0x001F,
        (true, true) => 0xFFFF,
    });
    let scene = Scene {
        clear: BLUE,
        texture: Some(texels),
        texture_system: true,
        ..toadforce_scene(vec![
            Step::Draw(quad(0.0, 0.0, 64.0, 32.0, 0.5, WHITE)),
            // The key changes the copy the next draw is made with.
            Step::Key(0x07E0),
            Step::State(RS_COLORKEYENABLE, 1),
            Step::Draw(quad(0.0, 32.0, 64.0, 64.0, 0.5, WHITE)),
        ])
    };
    let p = draw_scene_toadforce("toadforce_copied", &scene);
    assert_rgb(&p, 16, 8, [255, 0, 0], 0);
    assert_rgb(&p, 48, 8, [0, 255, 0], 0);
    assert_rgb(&p, 16, 24, [0, 0, 255], 0);
    assert_rgb(&p, 48, 24, [255, 255, 255], 0);
    assert_rgb(&p, 16, 40, [255, 0, 0], 0);
    assert_rgb(&p, 48, 40, [0, 0, 255], 0);
    assert_rgb(&p, 48, 56, [255, 255, 255], 0);
}

// Vertices blended between world matrices (D3DRENDERSTATE_VERTEXBLEND),
// by the card on a ToadForce and by the pipeline on a Voodoo3.

const RS_VERTEXBLEND: u32 = 151;
const TS_WORLD1: u32 = 4;
const TS_WORLD2: u32 = 5;
const D3DFVF_XYZB1: u32 = 0x006;
const D3DFVF_XYZB2: u32 = 0x008;

/// The identity moved by `t`.
fn moved(t: [f32; 3]) -> Vec<u32> {
    let mut m = [0.0f32; 16];
    (m[0], m[5], m[10], m[15]) = (1.0, 1.0, 1.0, 1.0);
    m[12..15].copy_from_slice(&t);
    bits(&m)
}

/// The top left quarter's upper triangle, each vertex with two weights
/// of 0.25 and a colour, blended with D3DVBLEND_2WEIGHTS between the
/// world matrix, WORLD1, which moves a quarter's width to the right,
/// and WORLD2, which moves a quarter's height down. The half the
/// weights leave is WORLD2's: 8 pixels right and 16 down.
fn weighted_scene() -> Scene {
    let mut words = Vec::new();
    for position in [[-1.0, 1.0, 0.5], [0.0, 1.0, 0.5], [-1.0, 0.0, 0.5]] {
        words.extend(bits(&position));
        words.extend(bits(&[0.25, 0.25]));
        words.push(0xFF12_3456);
    }
    toadforce_scene(vec![
        Step::State(RS_LIGHTING, 0),
        Step::State(RS_CULLMODE, 1),
        Step::Call(DEV7_SET_TRANSFORM, vec![TS_WORLD1], moved([1.0, 0.0, 0.0])),
        Step::Call(DEV7_SET_TRANSFORM, vec![TS_WORLD2], moved([0.0, -1.0, 0.0])),
        Step::State(RS_VERTEXBLEND, 2),
        Step::World(D3DFVF_XYZB2 | D3DFVF_DIFFUSE, words, 3),
    ])
}

/// The same triangle with a normal along x and one weight of 0.5,
/// blended with D3DVBLEND_1WEIGHT between the world matrix and WORLD1,
/// which turns x into y. A white light shines toward -x on a white
/// material: the blended normal is half along x and half along y, and
/// the triangle is lit by half. Its corners come to (0, 32), (16, 16)
/// and (16, 48).
fn weighted_lit_scene() -> Scene {
    let mut words = Vec::new();
    for position in [[-1.0, 1.0, 0.5], [0.0, 1.0, 0.5], [-1.0, 0.0, 0.5]] {
        words.extend(bits(&position));
        words.extend(bits(&[0.5]));
        words.extend(bits(&[1.0, 0.0, 0.0]));
    }
    let mut turn = [0.0f32; 16];
    (turn[1], turn[4], turn[10], turn[15]) = (1.0, -1.0, 1.0, 1.0);
    let mut steps = lit_by(light7(3, [0.0; 3], [-1.0, 0.0, 0.0], [0.0; 2]), [1.0; 3]);
    steps.extend([
        Step::Call(DEV7_SET_TRANSFORM, vec![TS_WORLD1], bits(&turn)),
        Step::State(RS_VERTEXBLEND, 1),
        Step::World(D3DFVF_XYZB1 | D3DFVF_NORMAL, words, 3),
    ]);
    toadforce_scene(steps)
}

#[test]
fn a_toadforce_blends_vertices_between_the_world_matrices() {
    // The card's blending: `draw_scene32_toadforce` checks that the
    // card transformed the draw.
    let p = draw_scene32_toadforce("toadforce_weights", &weighted_scene());
    assert_eq!(p[20 * 64 + 12], 0x12_3456);
    assert_eq!(p[20 * 64 + 30], 0x12_3456);
    assert_eq!(p[40 * 64 + 12], 0x12_3456);
    // Where the triangle is without the weights, and past its edges.
    assert_eq!(p[5 * 64 + 5], 0);
    assert_eq!(p[20 * 64 + 5], 0);
    assert_eq!(p[40 * 64 + 30], 0);
    // The pipeline's, for a Voodoo3: the same triangle.
    let p = draw_scene("voodoo3_weights", &weighted_scene());
    for (x, y) in [(12, 20), (30, 20), (12, 40)] {
        assert_rgb(&p, x, y, [0x12, 0x34, 0x56], 8);
    }
    for (x, y) in [(5, 5), (5, 20), (30, 40)] {
        assert_rgb(&p, x, y, [0, 0, 0], 0);
    }
}

#[test]
fn a_toadforce_blends_the_normals_of_blended_vertices() {
    let p = draw_scene32_toadforce("toadforce_weights_lit", &weighted_lit_scene());
    for at in [32 * 64 + 10, 24 * 64 + 12, 40 * 64 + 13] {
        let lit = p[at];
        let channels = [lit >> 16, lit >> 8 & 0xFF, lit & 0xFF];
        assert!(channels.iter().all(|c| (0x7E..=0x81).contains(c)), "{lit:X}");
    }
    assert_eq!(p[5 * 64 + 5], 0);
    assert_eq!(p[32 * 64 + 20], 0);
    // The pipeline's, for a Voodoo3.
    let p = draw_scene("voodoo3_weights_lit", &weighted_lit_scene());
    for (x, y) in [(10, 32), (12, 24), (13, 40)] {
        assert_rgb(&p, x, y, [128, 128, 128], 8);
    }
    assert_rgb(&p, 5, 5, [0, 0, 0], 0);
    assert_rgb(&p, 20, 32, [0, 0, 0], 0);
}

/// D3DSHADE_FLAT gives a triangle its first vertex's colours and
/// leaves the fog, the specular colour's alpha, each vertex's own
/// ("the specular alpha is interpolated"): a white square whose left
/// vertices have no fog and whose right ones are all fog is white on
/// the left and the fog's green on the right, in both its triangles.
#[test]
fn a_toadforce_interpolates_the_fog_of_a_flat_shaded_triangle() {
    let square = quad(0.0, 0.0, 64.0, 64.0, 0.5, WHITE)
        .into_iter()
        .map(|v| with_fog(v, if v.x == 0.0 { 0xFF } else { 0 }))
        .collect();
    let scene = toadforce_scene(vec![
        Step::State(RS_SHADEMODE, 1),
        Step::State(RS_FOGENABLE, 1),
        Step::State(RS_FOGCOLOR, 0x00_FF00),
        Step::Draw(square),
    ]);
    let p = draw_scene_toadforce("toadforce_flat_fog", &scene);
    // An eighth of the way across, an eighth of the colour is fog, in
    // the first triangle and in the second.
    assert_rgb(&p, 8, 30, [223, 255, 223], 12);
    assert_rgb(&p, 8, 60, [223, 255, 223], 12);
    assert_rgb(&p, 56, 4, [32, 255, 32], 12);
    assert_rgb(&p, 56, 30, [32, 255, 32], 12);
}

const RS_WRAP0: u32 = 128;

/// Red and green over blue and white, each a quarter of the texture.
fn quarters() -> [u16; 64] {
    std::array::from_fn(|i| match (i % 8 >= 4, i / 8 >= 4) {
        (false, false) => 0xF800,
        (true, false) => 0x07E0,
        (false, true) => 0x001F,
        (true, true) => 0xFFFF,
    })
}

/// A square over the target whose u is 0.9 on the left and 0.3 on the
/// right, in the texture's upper half.
fn over_the_seam() -> Vec<Tl> {
    quad(0.0, 0.0, 64.0, 64.0, 0.5, WHITE)
        .into_iter()
        .map(|v| Tl {
            u: if v.x == 0.0 { 0.9 } else { 0.3 },
            v: 0.25,
            ..v
        })
        .collect()
}

/// Texture wrapping (D3DRENDERSTATE_WRAP0): a u that is half a turn or
/// more from that of the triangle's highest vertex goes a turn towards
/// it. The upper triangle's u goes from 0.9 on through 1 to 1.3, where
/// without it u runs back from 0.9 to 0.3, and the lower one's from
/// -0.1 to 0.3.
#[test]
fn a_toadforce_wraps_texture_coordinates_the_shorter_way_round() {
    // Unwrapped: green down to u of 0.5, two thirds of the way.
    let scene = Scene {
        texture: Some(quarters()),
        ..toadforce_scene(vec![Step::Draw(over_the_seam())])
    };
    let p = draw_scene_toadforce("toadforce_unwrapped", &scene);
    assert_rgb(&p, 6, 16, [0, 255, 0], 0);
    assert_rgb(&p, 32, 16, [0, 255, 0], 0);
    assert_rgb(&p, 60, 16, [255, 0, 0], 0);
    assert_rgb(&p, 32, 48, [0, 255, 0], 0);

    // Wrapped: green up to u of 1, a quarter of the way, then red. The
    // lower triangle's highest vertex is the right one, so its u runs
    // from -0.1, green, on through 0 to 0.3.
    let scene = Scene {
        texture: Some(quarters()),
        ..toadforce_scene(vec![Step::State(RS_WRAP0, 1), Step::Draw(over_the_seam())])
    };
    let p = draw_scene_toadforce("toadforce_wrap0", &scene);
    assert_rgb(&p, 6, 16, [0, 255, 0], 0);
    assert_rgb(&p, 32, 16, [255, 0, 0], 0);
    assert_rgb(&p, 60, 16, [255, 0, 0], 0);
    assert_rgb(&p, 8, 60, [0, 255, 0], 0);
    assert_rgb(&p, 32, 48, [255, 0, 0], 0);
}

/// The same with vertices the card transforms: the HAL sends it the
/// wrap states, and it wraps what it makes of the coordinates.
#[test]
fn a_toadforce_wraps_the_coordinates_of_vertices_it_transforms() {
    let corner = |x: f32, y: f32| [x, y, 0.5, if x < 0.0 { 0.9 } else { 0.3 }, 0.25];
    let (a, b) = (corner(-1.0, 1.0), corner(1.0, 1.0));
    let (c, d) = (corner(-1.0, -1.0), corner(1.0, -1.0));
    let square = || bits(&[a, b, c, b, d, c].concat());
    let fvf = D3DFVF_XYZ | 0x100;
    let scene = Scene {
        texture: Some(quarters()),
        ..toadforce_scene(vec![
            Step::State(RS_LIGHTING, 0),
            Step::World(fvf, square(), 6),
        ])
    };
    let p = draw_scene32_toadforce("toadforce_world_unwrapped", &scene);
    assert_eq!(p[16 * 64 + 6], 0x00_FF00);
    assert_eq!(p[16 * 64 + 32], 0x00_FF00);
    assert_eq!(p[16 * 64 + 60], 0xFF_0000);
    let scene = Scene {
        texture: Some(quarters()),
        ..toadforce_scene(vec![
            Step::State(RS_LIGHTING, 0),
            Step::State(RS_WRAP0, 1),
            Step::World(fvf, square(), 6),
        ])
    };
    let p = draw_scene32_toadforce("toadforce_world_wrapped", &scene);
    assert_eq!(p[16 * 64 + 6], 0x00_FF00);
    assert_eq!(p[16 * 64 + 32], 0xFF_0000);
    assert_eq!(p[48 * 64 + 32], 0xFF_0000);
    assert_eq!(p[16 * 64 + 60], 0xFF_0000);
}

// The software devices: Ramp and RGB, which draw on the processor into
// any surface, with or without a 3D card.

fn rgb_scene(steps: Vec<Step>) -> Scene {
    Scene {
        api: Api::D3D7Rgb,
        ..toadforce_scene(steps)
    }
}

/// The render target's pixels after `scene` on the RGB device of a
/// Voodoo3 machine. A ToadForce's HAL, whose pixels are exact
/// (`docs/toadforce-spec.md`), draws the same scene, and the two agree
/// on every pixel within `tolerance` in each channel of 8 bits.
fn draw_rgb_scene(test: &str, scene: Scene, tolerance: u32) -> Vec<u16> {
    let p = draw_scene(test, &scene);
    let hal = Scene {
        api: Api::D3D7,
        ..scene
    };
    let card = draw_scene_toadforce(&format!("{test}_toadforce"), &hal);
    for y in 0..64 {
        for x in 0..64 {
            let (got, want) = (rgb(&p, x, y), rgb(&card, x, y));
            assert!(
                near(got, want, tolerance),
                "pixel ({x}, {y}): {got:?}, a ToadForce's {want:?}"
            );
        }
    }
    p
}

/// One step of a 5-bit channel, as 8 bits: where colors are worked out
/// between the vertices, the two round the last bit differently.
const STEP: u32 = 9;

#[test]
fn the_rgb_device_draws_a_gouraud_shaded_triangle() {
    let scene = rgb_scene(vec![Step::Draw(corners())]);
    let p = draw_rgb_scene("rgb_gouraud", scene, STEP);
    assert_rgb(&p, 5, 5, [255, 0, 0], 16);
    assert_rgb(&p, 57, 5, [0, 255, 0], 24);
    assert_rgb(&p, 5, 57, [0, 0, 255], 24);
    assert_rgb(&p, 22, 22, [85, 85, 85], 24);
    assert_rgb(&p, 60, 60, [0, 0, 0], 0);
}

#[test]
fn the_rgb_device_samples_a_texture_and_leaves_out_its_key() {
    // Red, green, blue and white quarters.
    let texels = std::array::from_fn(|i| match (i % 8 >= 4, i / 8 >= 4) {
        (false, false) => 0xF800,
        (true, false) => 0x07E0,
        (false, true) => 0x001F,
        (true, true) => 0xFFFF,
    });
    let scene = Scene {
        texture: Some(texels),
        ..rgb_scene(vec![Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, WHITE))])
    };
    let p = draw_rgb_scene("rgb_textured", scene, 0);
    assert_rgb(&p, 16, 16, [255, 0, 0], 0);
    assert_rgb(&p, 48, 16, [0, 255, 0], 0);
    assert_rgb(&p, 16, 48, [0, 0, 255], 0);
    assert_rgb(&p, 63, 63, [255, 255, 255], 0);

    let scene = Scene {
        clear: BLUE,
        texture: Some(texels),
        texture_system: true,
        ..rgb_scene(vec![
            Step::Key(0x07E0),
            Step::State(RS_COLORKEYENABLE, 1),
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, WHITE)),
        ])
    };
    let p = draw_rgb_scene("rgb_keyed", scene, 0);
    assert_rgb(&p, 16, 16, [255, 0, 0], 0);
    assert_rgb(&p, 48, 16, [0, 0, 255], 0);
    assert_rgb(&p, 48, 48, [255, 255, 255], 0);
}

#[test]
fn the_rgb_device_tests_depth_blends_and_fogs() {
    let scene = Scene {
        zbuffer: Some(1.0),
        ..rgb_scene(vec![
            Step::State(RS_ZENABLE, 1),
            Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.25, GREEN)),
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.75, RED)),
        ])
    };
    let p = draw_rgb_scene("rgb_ztest", scene, 0);
    assert_rgb(&p, 10, 30, [0, 255, 0], 0);
    assert_rgb(&p, 50, 30, [255, 0, 0], 0);

    let scene = Scene {
        clear: BLUE,
        ..rgb_scene(vec![
            Step::State(RS_ALPHABLENDENABLE, 1),
            Step::State(RS_SRCBLEND, 5),
            Step::State(RS_DESTBLEND, 6),
            Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.5, 0x80FF_0000)),
        ])
    };
    let p = draw_rgb_scene("rgb_blend", scene, STEP);
    assert_rgb(&p, 16, 30, [128, 0, 127], 12);
    assert_rgb(&p, 48, 30, [0, 0, 255], 0);

    let fogged = |alpha: u32, x0: f32, x1: f32| {
        quad(x0, 0.0, x1, 32.0, 0.5, WHITE)
            .into_iter()
            .map(|v| with_fog(v, alpha))
            .collect()
    };
    let table = quad(0.0, 32.0, 64.0, 64.0, 0.5, WHITE)
        .into_iter()
        .map(|v| Tl { rhw: 0.5, ..v })
        .collect();
    let scene = rgb_scene(vec![
        Step::State(RS_FOGENABLE, 1),
        Step::State(RS_FOGCOLOR, 0x00_FF00),
        Step::Draw(fogged(0, 0.0, 32.0)),
        Step::Draw(fogged(0xFF, 32.0, 64.0)),
        Step::State(RS_FOGTABLEMODE, 3),
        Step::State(RS_FOGSTART, 0f32.to_bits()),
        Step::State(RS_FOGEND, 1f32.to_bits()),
        Step::Draw(table),
    ]);
    let p = draw_rgb_scene("rgb_fog", scene, STEP);
    assert_rgb(&p, 16, 16, [0, 255, 0], 0);
    assert_rgb(&p, 48, 16, [255, 255, 255], 0);
    assert_rgb(&p, 32, 48, [128, 255, 128], 12);
}

const D3D2_ENUM_DEVICES: u32 = 3;
/// What the device list's callback saw: how many devices, and for each
/// the first word of its GUID, its HAL and HEL descriptions' color
/// models, and its HAL description's dwShadeCaps for lines and for
/// triangles.
const SEEN: u32 = 0x40;
const SEEN_GUIDS: u32 = 0x44;
const SEEN_HAL: u32 = 0x64;
const SEEN_HEL: u32 = 0x84;
const SEEN_LINE_SHADE: u32 = 0xA4;
const SEEN_TRI_SHADE: u32 = 0xC4;

/// A machine with a Super VGA and no 3D card, the built-in Windows on
/// and `program` loaded from the shell as T.EXE.
fn machine_without_3d(test: &str, program: Vec<u8>, adapter: Adapter) -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_d3d").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    let setup = VideoSetup {
        adapter,
        ..Default::default()
    };
    rust_dos::video::bios::install(&mut cpu.bus, setup);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

/// A program that lists IDirect3D2's devices, noting what each says
/// (`SEEN`), then makes the Ramp device on a 64x64 target in video
/// memory with a 16-bit depth buffer in system memory, as Warhammer:
/// Dark Omen does: the machine after it, and its data.
fn ramp_device_program(test: &str, machine: fn(&str, Vec<u8>) -> Box<Cpu>) -> (Box<Cpu>, u32) {
    let mut d = data();
    target_desc(&mut d, DESC, 108, 64, 64);
    ramp_guid(&mut d, IID_HAL);
    // The depth buffer's DDSURFACEDESC: 16 bits (DDSD_ZBUFFERBITDEPTH),
    // in system memory.
    put32(&mut d, Z_DESC, 108);
    let flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | 0x40;
    put32(&mut d, Z_DESC + 0x04, flags);
    put32(&mut d, Z_DESC + 0x08, 64);
    put32(&mut d, Z_DESC + 0x0C, 64);
    put32(&mut d, Z_DESC + 0x18, 16);
    let caps = DDSCAPS_ZBUFFER | DDSCAPS_SYSTEMMEMORY;
    put32(&mut d, Z_DESC + 0x68, caps);
    let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        // The callback (guid, description, name, HAL description, HEL
        // description, context), which goes on.
        let mut after = a.create_label();
        a.call(after)?;
        a.mov(ecx, dword_ptr(l.at(SEEN)))?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(eax, dword_ptr(eax))?;
        a.mov(dword_ptr(ecx * 4 + l.at(SEEN_GUIDS)), eax)?;
        a.mov(edx, dword_ptr(esp + 16))?;
        a.mov(eax, dword_ptr(edx + 8))?;
        a.mov(dword_ptr(ecx * 4 + l.at(SEEN_HAL)), eax)?;
        // D3DDEVICEDESC's dpcLineCaps and dpcTriCaps' dwShadeCaps.
        a.mov(eax, dword_ptr(edx + 0x48))?;
        a.mov(dword_ptr(ecx * 4 + l.at(SEEN_LINE_SHADE)), eax)?;
        a.mov(eax, dword_ptr(edx + 0x80))?;
        a.mov(dword_ptr(ecx * 4 + l.at(SEEN_TRI_SHADE)), eax)?;
        a.mov(eax, dword_ptr(esp + 20))?;
        a.mov(eax, dword_ptr(eax + 8))?;
        a.mov(dword_ptr(ecx * 4 + l.at(SEEN_HEL)), eax)?;
        a.inc(dword_ptr(l.at(SEEN)))?;
        a.mov(eax, 1)?;
        a.ret_1(24)?;
        a.set_label(&mut after)?;
        a.pop(dword_ptr(l.at(ENUM_OK)))?;
        start(a, l, &mut c, false, false)?;
        let args = [Arg::At(IID_D3D2), Arg::At(D3D)];
        c.com(a, l, DD, QUERY_INTERFACE, &args)?;
        let args = [Arg::Val(ENUM_OK), Arg::I(0)];
        c.com(a, l, D3D, D3D2_ENUM_DEVICES, &args)?;
        let args = [Arg::At(DESC), Arg::At(TARGET), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        let args = [Arg::At(Z_DESC), Arg::At(ZBUF), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        c.com(a, l, TARGET, SURF_ADD_ATTACHED_SURFACE, &[Arg::Val(ZBUF)])?;
        let args = [Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE)];
        c.com(a, l, D3D, D3D2_CREATE_DEVICE, &args)?;
        a.mov(dword_ptr(l.at(CALLS)), c.next)?;
        finish(a, l)
    });
    let mut cpu = machine(test, exe);
    run_until_done(&mut cpu, data);
    (cpu, data)
}

/// The devices the list saw: their GUIDs' first words, and their HAL
/// and HEL descriptions' color models.
fn seen_devices(cpu: &Cpu, data: u32) -> Vec<[u32; 3]> {
    (0..peek(cpu, data + SEEN))
        .map(|i| [SEEN_GUIDS, SEEN_HAL, SEEN_HEL].map(|at| peek(cpu, data + at + 4 * i)))
        .collect()
}

const RAMP: u32 = 0xF208_6B20;
const RGB: u32 = 0xA466_5C60;
const HAL: u32 = 0x84E6_3DE0;

#[test]
fn direct3d_5_lists_the_ramp_and_rgb_devices_before_the_hal() {
    // D3DCOLOR_MONO and D3DCOLOR_RGB: a software device's description
    // is its HEL one, the HAL's its HAL one.
    let (cpu, data) = ramp_device_program("ramp_device_toadforce", machine_toadforce);
    let want = [[RAMP, 0, 1], [RGB, 0, 2], [HAL, 2, 2]];
    assert_eq!(seen_devices(&cpu, data), want);
    // The Ramp device is made on a target in video memory with a depth
    // buffer in system memory.
    let r = results(&cpu, data, peek(&cpu, data + CALLS));
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");

    // Without a 3D card, the software devices alone.
    let (cpu, data) = ramp_device_program("ramp_device_svga", |test, program| {
        machine_without_3d(test, program, Adapter::Svga)
    });
    assert_eq!(seen_devices(&cpu, data), [[RAMP, 0, 1], [RGB, 0, 2]]);
    let r = results(&cpu, data, peek(&cpu, data + CALLS));
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
}

const D3D3_ENUM_ZBUFFER_FORMATS: u32 = 10;
/// How many depth formats the list for the Ramp device gave.
const SEEN_RAMP: u32 = 0xE4;
/// The depths of the formats the lists gave, where the device list
/// notes GUIDs.
const SEEN_DEPTHS: u32 = SEEN_GUIDS;

/// IDirect3D3 lists the Ramp device's depth formats, the 16-bit one
/// alone, but doesn't make the device, as DirectX 7 on Windows 95 does
/// (the probe of #2862). The Sims asks IDirect3D3 for the depth formats
/// of each device IDirect3D lists, Ramp first, and stops the list at
/// the first call that fails.
#[test]
fn direct3d_6_lists_the_ramp_devices_depth_formats_but_doesnt_make_it() {
    let mut d = data();
    target_desc(&mut d, DESC, 108, 64, 64);
    ramp_guid(&mut d, IID_HAL);
    rgb_guid(&mut d, CARD_GUID);
    let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        // The callback (format, context), which notes the format's
        // depth and goes on.
        let mut after = a.create_label();
        a.call(after)?;
        a.mov(ecx, dword_ptr(l.at(SEEN)))?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(eax, dword_ptr(eax + 12))?;
        a.mov(dword_ptr(ecx * 4 + l.at(SEEN_DEPTHS)), eax)?;
        a.inc(dword_ptr(l.at(SEEN)))?;
        a.mov(eax, 1)?;
        a.ret_1(8)?;
        a.set_label(&mut after)?;
        a.pop(dword_ptr(l.at(ENUM_OK)))?;
        start(a, l, &mut c, false, false)?;
        let args = [Arg::At(IID_D3D3), Arg::At(D3D)];
        c.com(a, l, DD, QUERY_INTERFACE, &args)?;
        let args = [Arg::At(IID_HAL), Arg::Val(ENUM_OK), Arg::I(0)];
        c.com(a, l, D3D, D3D3_ENUM_ZBUFFER_FORMATS, &args)?;
        a.mov(eax, dword_ptr(l.at(SEEN)))?;
        a.mov(dword_ptr(l.at(SEEN_RAMP)), eax)?;
        let args = [Arg::At(CARD_GUID), Arg::Val(ENUM_OK), Arg::I(0)];
        c.com(a, l, D3D, D3D3_ENUM_ZBUFFER_FORMATS, &args)?;
        let args = [Arg::At(DESC), Arg::At(TARGET), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        let args = [
            Arg::At(IID_HAL),
            Arg::Val(TARGET),
            Arg::At(DEVICE),
            Arg::I(0),
        ];
        c.com(a, l, D3D, D3D3_CREATE_DEVICE, &args)?;
        a.mov(dword_ptr(l.at(CALLS)), c.next)?;
        finish(a, l)
    });
    let mut cpu = machine_toadforce("ramp_z_formats", exe);
    run_until_done(&mut cpu, data);
    let r = results(&cpu, data, peek(&cpu, data + CALLS));
    let (last, rest) = r.split_last().unwrap();
    assert!(rest[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    // E_INVALIDARG, the value of DDERR_INVALIDPARAMS.
    assert_eq!(*last, 0x8007_0057, "results: {r:X?}");
    let depths: Vec<u32> = (0..peek(&cpu, data + SEEN))
        .map(|i| peek(&cpu, data + SEEN_DEPTHS + 4 * i))
        .collect();
    // The Ramp device's 16-bit format, then the RGB device's formats.
    assert_eq!(peek(&cpu, data + SEEN_RAMP), 1, "{depths:?}");
    assert_eq!(depths[0], 16);
    assert!(depths.len() > 1, "{depths:?}");
}

const D3D_FIND_DEVICE: u32 = 7;
/// IDirect3D2, beside IDirect3D3 at `D3D`.
const D3D2_IFACE: u32 = 0x30;
/// The D3DFINDDEVICESEARCHes: for any software device, and for
/// D3DCOLOR_MONO.
const SEARCH_SOFTWARE: u32 = 0x5000;
const SEARCH_MONO: u32 = 0x5060;
/// The four D3DFINDDEVICERESULTs, one after another.
const FOUND: u32 = 0x5100;
const FOUND_SIZE: u32 = 0x220;
const D3DFDS_COLORMODEL: u32 = 0x1;
const D3DFDS_HARDWARE: u32 = 0x4;
const D3DCOLOR_MONO: u32 = 1;

/// FindDevice for any software device gives the RGB device, not the
/// Ramp device that IDirect3D and IDirect3D2 list first, and a search
/// for D3DCOLOR_MONO gives the Ramp device through IDirect3D2 and fails
/// with DDERR_NOTFOUND through IDirect3D3, as DirectX 7 on Windows 95
/// does (the probe of #2862). Its IDirect3D2 gives the MMX device for
/// the software search, which the emulator hasn't got.
#[test]
fn find_device_gives_the_rgb_device_for_any_software_device() {
    let mut d = data();
    // D3DFINDDEVICESEARCH: dwSize, dwFlags, bHardware, dcmColorModel.
    put32(&mut d, SEARCH_SOFTWARE, 92);
    put32(&mut d, SEARCH_SOFTWARE + 4, D3DFDS_HARDWARE);
    put32(&mut d, SEARCH_MONO, 92);
    put32(&mut d, SEARCH_MONO + 4, D3DFDS_COLORMODEL);
    put32(&mut d, SEARCH_MONO + 12, D3DCOLOR_MONO);
    // The results' dwSize: IDirect3D3's twice, then IDirect3D2's.
    for (i, size) in [524, 524, 428, 428].into_iter().enumerate() {
        put32(&mut d, FOUND + FOUND_SIZE * i as u32, size);
    }
    let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, false, false)?;
        let args = [Arg::At(IID_D3D3), Arg::At(D3D)];
        c.com(a, l, DD, QUERY_INTERFACE, &args)?;
        let args = [Arg::At(IID_D3D2), Arg::At(D3D2_IFACE)];
        c.com(a, l, DD, QUERY_INTERFACE, &args)?;
        let searches = [
            (D3D, SEARCH_SOFTWARE),
            (D3D, SEARCH_MONO),
            (D3D2_IFACE, SEARCH_SOFTWARE),
            (D3D2_IFACE, SEARCH_MONO),
        ];
        for (i, (iface, search)) in searches.into_iter().enumerate() {
            let found = FOUND + FOUND_SIZE * i as u32;
            let args = [Arg::At(search), Arg::At(found)];
            c.com(a, l, iface, D3D_FIND_DEVICE, &args)?;
        }
        a.mov(dword_ptr(l.at(CALLS)), c.next)?;
        finish(a, l)
    });
    let mut cpu = machine_toadforce("find_device", exe);
    run_until_done(&mut cpu, data);
    let r = results(&cpu, data, peek(&cpu, data + CALLS));
    let (rest, finds) = r.split_at(r.len() - 4);
    assert!(rest[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    // DDERR_NOTFOUND for IDirect3D3's search for D3DCOLOR_MONO.
    assert_eq!(finds, [0, 0x8876_00FF, 0, 0], "results: {r:X?}");
    // The first word of each device's GUID.
    let found = |i: u32| peek(&cpu, data + FOUND + FOUND_SIZE * i + 4);
    assert_eq!([found(0), found(2), found(3)], [RGB, RGB, RAMP]);
}

/// FindDevice spaces the descriptors according to the outer size
/// but reports the interface size in each (fixtures/probe-d3d-limits).
#[test]
fn find_device_by_guid_reports_the_interface_size() {
    const SEARCH_RGB: u32 = 0x5000;
    const D3DFDS_GUID: u32 = 2;
    let mut d = data();
    put32(&mut d, SEARCH_RGB, 92);
    put32(&mut d, SEARCH_RGB + 4, D3DFDS_GUID);
    rgb_guid(&mut d, SEARCH_RGB + 16);
    put32(&mut d, FOUND, 364);
    put32(&mut d, FOUND + FOUND_SIZE, 524);
    let (exe, data) = program(&[USER32, DDRAW], &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, false, false)?;
        for (iid, result) in [(IID_D3D3, FOUND), (IID_D3D2, FOUND + FOUND_SIZE)] {
            c.com(a, l, DD, QUERY_INTERFACE, &[Arg::At(iid), Arg::At(D3D)])?;
            let args = [Arg::At(SEARCH_RGB), Arg::At(result)];
            c.com(a, l, D3D, D3D_FIND_DEVICE, &args)?;
        }
        a.mov(dword_ptr(l.at(CALLS)), c.next)?;
        finish(a, l)
    });
    let mut cpu = machine("find_device_by_guid", exe);
    run_until_done(&mut cpu, data);
    let calls = results(&cpu, data, peek(&cpu, data + CALLS));
    assert!(calls[1..].iter().all(|&hr| hr == 0), "{calls:X?}");
    for (result, spacing, reported) in [(FOUND, 172, 252), (FOUND + FOUND_SIZE, 252, 204)] {
        assert_eq!(peek(&cpu, data + result + 4), RGB);
        let hw = data + result + 20;
        assert_eq!(peek(&cpu, hw), reported);
        assert_eq!(peek(&cpu, hw + spacing), reported);
    }
}

/// The Voodoo3's HAL description, as Direct3D 5's device list gives it,
/// says the device blends and fogs flat-shaded lines and triangles as
/// it does Gouraud-shaded ones: dwShadeCaps 0xC53CA, the value 3dfx's
/// Voodoo3 driver (3dfx32v3.dll 4.12.01.0666) sets for both, with
/// D3DPSHADECAPS_ALPHAFLATBLEND (0x1000) and FOGFLAT (0x40000).
/// G-Police offers its haze and lens flares only on a HAL with
/// ALPHAFLATBLEND (issue 1831).
#[test]
fn the_voodoo3s_hal_says_it_blends_and_fogs_flat_shading() {
    let (cpu, data) = ramp_device_program("hal_shade_caps", machine);
    let devices = seen_devices(&cpu, data);
    let hal = devices.iter().position(|d| d[0] == HAL);
    let hal = hal.unwrap_or_else(|| panic!("no HAL device: {devices:X?}")) as u32;
    let lines = peek(&cpu, data + SEEN_LINE_SHADE + 4 * hal);
    let triangles = peek(&cpu, data + SEEN_TRI_SHADE + 4 * hal);
    assert_eq!(lines, 0xC_53CA, "lines: {lines:#X}");
    assert_eq!(triangles, 0xC_53CA, "triangles: {triangles:#X}");
}

const DEV3_SET_CLIP_STATUS: u32 = 30;
const DEV3_GET_CLIP_STATUS: u32 = 31;
const DEV7_SET_CLIP_STATUS: u32 = 27;
const DEV7_GET_CLIP_STATUS: u32 = 28;

const D3DRENDERSTATE_EXTENTS: u32 = 138;

/// The structure, after the scene's steps' first `at` bytes of words and
/// vertices, that its last GetClipStatus filled.
fn read_clip_status(test: &str, steps: Vec<Step>, api: Api, at: u32) -> [u32; 8] {
    let scene = Scene {
        api,
        ..toadforce_scene(steps)
    };
    let (exe, data) = scene_program(&scene);
    let mut cpu = machine_with(test, None, exe);
    run_until_done(&mut cpu, data);
    let n = peek(&cpu, data + CALLS);
    let r = results(&cpu, data, n);
    assert!(r[1..].iter().all(|&hr| hr == 0), "{test}: results: {r:X?}");
    std::array::from_fn(|i| peek(&cpu, data + SCENE + at + 4 * i as u32))
}

/// A draw grows the clip status's 2D extents once the program has read
/// the clip status: The Sims reads them on a Direct3D 6 device, then
/// resets them with the structure GetClipStatus filled, whose flags are
/// always D3DCLIPSTATUS_EXTENTS2. The emulator kept them only for the
/// flags of the last SetClipStatus, so they never grew and the game left
/// pieces of its Sims behind (#2882). Direct3D 7 grows them only with
/// D3DRENDERSTATE_EXTENTS on. On the RGB device and on the Voodoo3's HAL.
#[test]
fn a_draw_grows_the_extents_after_a_reset() {
    const BIG: f32 = 2_147_483_648.0;
    let empty = || {
        let mut w = vec![2, 0];
        w.extend([BIG, -BIG, BIG, -BIG, 0.0, 0.0].map(f32::to_bits));
        w
    };
    let (get, set) = (DEV7_GET_CLIP_STATUS, DEV7_SET_CLIP_STATUS);
    let draw = || Step::Draw(quad(8.0, 16.0, 24.0, 40.0, 0.5, RED));
    let on = || Step::State(D3DRENDERSTATE_EXTENTS, 1);
    let grown = [8.0, 24.0, 16.0, 40.0];
    let new = [2048.0, 0.0, 2048.0, 0.0];
    let read7 = || Step::Call(get, vec![], vec![0; 8]);
    let reset7 = || Step::Call(set, vec![], empty());
    let read6 = || Step::Call(DEV3_GET_CLIP_STATUS, vec![], vec![0; 8]);
    let reset6 = || Step::Call(DEV3_SET_CLIP_STATUS, vec![], empty());
    // The last read's structure is after the steps' words and the quad's
    // six vertices of 32 bytes.
    for (name, api, steps, at, want) in [
        (
            "6",
            Api::D3D6,
            vec![read6(), reset6(), draw(), read6()],
            256,
            grown,
        ),
        (
            "rgb",
            Api::D3D7Rgb,
            vec![on(), read7(), reset7(), draw(), read7()],
            256,
            grown,
        ),
        (
            "hal",
            Api::D3D7,
            vec![on(), read7(), reset7(), draw(), read7()],
            256,
            grown,
        ),
        (
            "hal_read",
            Api::D3D7,
            vec![on(), read7(), draw(), read7()],
            224,
            grown,
        ),
        ("off", Api::D3D7, vec![read7(), draw(), read7()], 224, new),
    ] {
        let w = read_clip_status(&format!("clip_extents_{name}"), steps, api, at);
        // The quad is in the viewport: no bit but ZNOTVISIBLE.
        assert_eq!(w[..2], [2, 0x0100_0000], "{name}: {w:X?}");
        let extents: [f32; 4] = std::array::from_fn(|i| f32::from_bits(w[2 + i]));
        assert_eq!(extents, want, "{name}: {w:X?}");
        // minz and maxz stay as the program has them.
        assert_eq!(w[6..], [0, 0], "{name}: {w:X?}");
    }
}

/// A draw of transformed vertices has clip codes by the viewport's sides:
/// the union's bits add up over draws and the intersection's stay only
/// while every draw has them. SetClipStatus takes only what its flags
/// name: with the extents alone, a triangle in view that was drawn before
/// it has taken the intersection's bits away (`set_extents_late`).
#[test]
fn draws_add_union_bits_and_take_intersection_bits_away() {
    let set = |flags: u32| {
        let f = [1.0, 2.0, 3.0, 4.0].map(f32::to_bits);
        let w = vec![flags, 0x00FF_F000, f[0], f[1], f[2], f[3], 0, 0];
        Step::Call(DEV7_SET_CLIP_STATUS, vec![], w)
    };
    let read = || Step::Call(DEV7_GET_CLIP_STATUS, vec![], vec![0; 8]);
    let left = || Step::Draw(quad(-24.0, 16.0, -8.0, 40.0, 0.5, RED));
    let top_left = || Step::Draw(quad(-24.0, -40.0, -8.0, -16.0, 0.5, RED));
    let inside = || Step::Draw(quad(8.0, 16.0, 24.0, 40.0, 0.5, RED));
    for (name, steps, at, status) in [
        ("left", vec![set(1), left(), read()], 224, 0x1001),
        // Flags above D3DCLIPSTATUS_EXTENTS3 are passed over.
        ("high", vec![set(9), left(), read()], 224, 0x1001),
        ("two", vec![set(1), top_left(), left(), read()], 416, 0x1005),
        ("three", vec![set(1), left(), inside(), read()], 416, 0x1),
        (
            "set_extents",
            vec![set(2), left(), read()],
            224,
            0x0100_1001,
        ),
        (
            "set_extents_late",
            vec![inside(), set(2), read()],
            224,
            0x0100_0000,
        ),
    ] {
        let test = format!("clip_codes_{name}");
        let w = read_clip_status(&test, steps, Api::D3D7Rgb, at);
        assert_eq!(w[1], status, "{name}: {w:X?}");
        let extents_set = name.starts_with("set_extents");
        let want = if extents_set { 1.0 } else { 2048.0 };
        assert_eq!(f32::from_bits(w[2]), want, "{name}: {w:X?}");
    }
}

/// An indexed draw that uses few of its range's transformed vertices, as
/// Project IGI's do, draws those, and all of the range counts in the
/// clip status's extents. On the RGB device and on the Voodoo3's HAL,
/// with the clip status read before the draw and without.
#[test]
fn a_draw_of_a_few_vertices_counts_its_whole_range_in_the_extents() {
    let read = || Step::Call(DEV7_GET_CLIP_STATUS, vec![], vec![0; 8]);
    // The quad's six vertices are the 10th to the 15th of 24, and each
    // triangle starts at its second. The others are further out, and
    // green, so a mix-up shows.
    let mut range = quad(2.0, 3.0, 60.0, 61.0, 0.5, GREEN).repeat(4);
    range.splice(9..15, quad(8.0, 16.0, 24.0, 40.0, 0.5, RED));
    let indices = vec![10u16, 11, 9, 13, 14, 12];
    let draw = || Step::Indexed(range.clone(), indices.clone());
    let on = || Step::State(D3DRENDERSTATE_EXTENTS, 1);
    for (device, scene) in [
        ("rgb", rgb_scene as fn(Vec<Step>) -> Scene),
        ("hal", toadforce_scene),
    ] {
        for (name, steps) in [
            ("kept", vec![on(), read(), draw(), read()]),
            ("not_kept", vec![draw()]),
        ] {
            let test = format!("sparse_draw_{device}_{name}");
            let kept = steps.len() > 1;
            let (exe, data) = scene_program(&scene(steps));
            let mut cpu = machine_with(&test, None, exe);
            run_until_done(&mut cpu, data);
            let n = peek(&cpu, data + CALLS);
            let r = results(&cpu, data, n);
            assert!(r[1..].iter().all(|&hr| hr == 0), "{test}: results: {r:X?}");
            let p: Vec<u16> = (0..64 * 64)
                .map(|i| {
                    let at = data + PIXELS + 2 * i;
                    (peek(&cpu, at & !3) >> (8 * (at & 2))) as u16
                })
                .collect();
            assert_rgb(&p, 16, 30, [255, 0, 0], 0);
            for (x, y) in [(4, 30), (30, 30), (16, 10), (16, 50)] {
                assert_rgb(&p, x, y, [0, 0, 0], 0);
            }
            if kept {
                // The last read's structure is after the first's, the 24
                // vertices and the six indices.
                let at = data + SCENE + 32 + 24 * 32 + 12;
                let f = |i: u32| f32::from_bits(peek(&cpu, at + 4 * i));
                assert_eq!([f(2), f(3), f(4), f(5)], [2.0, 60.0, 3.0, 61.0], "{test}");
            }
        }
    }
}

#[test]
fn the_rgb_device_draws_without_a_3d_card() {
    let scene = rgb_scene(vec![Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.5, RED))]);
    let (exe, data) = scene_program(&scene);
    let mut cpu = machine_without_3d("rgb_without_3d", exe, Adapter::Svga);
    run_until_done(&mut cpu, data);
    let n = peek(&cpu, data + CALLS);
    let r = results(&cpu, data, n);
    assert!(r[1..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    let p: Vec<u16> = (0..64 * 64)
        .map(|i| {
            let at = data + PIXELS + 2 * i;
            (peek(&cpu, at & !3) >> (8 * (at & 2))) as u16
        })
        .collect();
    assert_rgb(&p, 16, 30, [255, 0, 0], 0);
    assert_rgb(&p, 48, 30, [0, 0, 0], 0);
}

#[test]
fn the_rgb_device_runs_a_stage_that_reads_no_texture() {
    // D3DTSS_COLORARG1. The stage selects the texture factor, and the
    // device has no texture: the stage still runs.
    const TSS_COLORARG1: u32 = 2;
    let scene = rgb_scene(vec![
        Step::Stage(TSS_COLOROP, TOP_SELECTARG1),
        Step::Stage(TSS_COLORARG1, TA_TFACTOR),
        Step::State(RS_TEXTUREFACTOR, GREEN),
        Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.5, RED)),
    ]);
    let p = draw_rgb_scene("rgb_factor", scene, 0);
    assert_rgb(&p, 16, 30, [0, 255, 0], 0);
    assert_rgb(&p, 48, 30, [0, 0, 0], 0);
}

#[test]
fn the_rgb_device_biases_depth() {
    // D3DRENDERSTATE_ZBIAS, which the description offers: the red quad
    // at the green one's depth passes the test of less with a bias,
    // and the blue one without doesn't.
    const RS_ZBIAS: u32 = 47;
    let scene = Scene {
        zbuffer: Some(1.0),
        ..rgb_scene(vec![
            Step::State(RS_ZENABLE, 1),
            Step::State(RS_ZFUNC, 2),
            Step::Draw(quad(0.0, 0.0, 64.0, 64.0, 0.5, GREEN)),
            Step::State(RS_ZBIAS, 16),
            Step::Draw(quad(0.0, 0.0, 32.0, 64.0, 0.5, RED)),
            Step::State(RS_ZBIAS, 0),
            Step::Draw(quad(32.0, 0.0, 64.0, 64.0, 0.5, BLUE)),
        ])
    };
    let p = draw_rgb_scene("rgb_zbias", scene, 0);
    assert_rgb(&p, 16, 30, [255, 0, 0], 0);
    assert_rgb(&p, 48, 30, [0, 255, 0], 0);
}

const ROOT2: u32 = 0x44;
const WRAPPER: u32 = 0x48;
const VIEW1: u32 = 0x50;
const IID_VIEW1: u32 = 0x1a0;

fn retained_program(
    calls: impl FnOnce(&mut CodeAssembler, &Layout, &mut Calls) -> Result<(), IcedError>,
) -> (Vec<u8>, u32) {
    const ROOT: u32 = 0x40;
    const IID_ROOT2: u32 = 0x190;
    let mut d = data();
    guid(
        &mut d,
        IID_ROOT2,
        0x4516_ecc8,
        0x8f20,
        0x11d0,
        [0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3],
    );
    guid(
        &mut d,
        IID_VIEW1,
        0xe9e1_9280,
        0x6e05,
        0x11cf,
        [0xac, 0x4a, 0, 0, 0xc0, 0x38, 0x25, 0xa1],
    );
    rgb_guid(&mut d, CARD_GUID);
    target_desc(&mut d, DESC, 108, 160, 80);
    let caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | DDSCAPS_SYSTEMMEMORY;
    put32(&mut d, DESC + 0x68, caps);
    let imports = [USER32, DDRAW, ("D3DRM.DLL", &["Direct3DRMCreate"][..])];
    program(&imports, &d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c, false, false)?;
        c.api(a, l, 3, &[Arg::At(ROOT)])?;
        let args = [Arg::At(IID_ROOT2), Arg::At(ROOT2)];
        c.com(a, l, ROOT, QUERY_INTERFACE, &args)?;
        let args = [Arg::At(IID_D3D2), Arg::At(D3D)];
        c.com(a, l, DD, QUERY_INTERFACE, &args)?;
        let args = [Arg::At(DESC), Arg::At(TARGET), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        let args = [Arg::At(CARD_GUID), Arg::Val(TARGET), Arg::At(DEVICE)];
        c.com(a, l, D3D, D3D2_CREATE_DEVICE, &args)?;
        let args = [Arg::Val(D3D), Arg::Val(DEVICE), Arg::At(WRAPPER)];
        c.com(a, l, ROOT2, 16, &args)?;
        calls(a, l, &mut c)?;
        finish(a, l)
    })
}

// Windows 98 SE, fixtures/probe-d3drm-device. The wrapper keeps the
// immediate device alive after the caller releases its own reference.
#[test]
fn retained_device_keeps_the_immediate_device_and_reports_target_size() {
    const RETURNED: u32 = 0x4c;
    let (exe, base) = retained_program(|a, l, c| {
        c.com(a, l, DEVICE, 2, &[])?;
        c.com(a, l, WRAPPER, 27, &[])?;
        c.com(a, l, WRAPPER, 26, &[])?;
        c.com(a, l, WRAPPER, 38, &[Arg::At(RETURNED)])?;
        c.com(a, l, WRAPPER, 2, &[])?;
        c.com(a, l, RETURNED, 2, &[])?;
        Ok(())
    });
    let mut cpu = machine("retained_device", exe);
    run_until_done(&mut cpu, base);
    let r = results(&cpu, base, 16);
    assert_eq!(&r[1..10], &[0; 9], "{r:X?}");
    assert_eq!(&r[10..], &[2, 160, 80, 0, 0, 0]);
    assert_eq!(peek(&cpu, base + DEVICE), peek(&cpu, base + RETURNED));
}

// Windows 98 SE, fixtures/probe-d3drm-quality. A second view sees
// the same settings, even after the first view is released.
#[test]
fn retained_quality_survives_a_restore_and_a_failed_shade_change() {
    use rust_dos::exec::{ExecHook, StopReason};
    use rust_dos::savestate::machine as snapshot;

    const MARKER: u32 = 0x514c_5459;
    struct BeforeRead;
    impl ExecHook for BeforeRead {
        fn before_exec(&mut self, cpu: &Cpu, _: usize, _: &[u8]) -> bool {
            cpu.edi() == MARKER
        }
    }

    let (exe, base) = retained_program(|a, l, c| {
        let args = [Arg::At(IID_VIEW1), Arg::At(VIEW1)];
        c.com(a, l, WRAPPER, QUERY_INTERFACE, &args)?;
        for getter in [24, 25, 30, 32] {
            c.com(a, l, VIEW1, getter, &[])?;
        }
        for (setter, value) in [(21, 0x89), (20, 64), (19, 2), (22, 1)] {
            c.com(a, l, WRAPPER, setter, &[Arg::I(value)])?;
        }
        c.com(a, l, WRAPPER, 2, &[])?;
        a.mov(edi, MARKER)?;
        a.xor(edi, edi)?;
        c.com(a, l, VIEW1, 20, &[Arg::I(63)])?;
        for getter in [24, 25, 30, 32] {
            c.com(a, l, VIEW1, getter, &[])?;
        }
        c.com(a, l, VIEW1, 22, &[Arg::I(6)])?;
        c.com(a, l, VIEW1, 32, &[])?;
        c.com(a, l, VIEW1, 2, &[])
    });
    let mut cpu = machine("retained_quality", exe);
    let mut restored = false;
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if matches!(run_batch(&mut cpu, &mut BeforeRead, true), StopReason::Paused) {
            let bytes = snapshot::save(&cpu);
            snapshot::load(&mut cpu, &bytes).unwrap();
            restored = true;
            break;
        }
    }
    assert!(restored, "the setter sequence did not finish");
    run_until_done(&mut cpu, base);
    let r = results(&cpu, base, 28);
    assert_eq!(&r[1..11], &[0; 10], "{r:X?}");
    assert_eq!(&r[11..15], &[1, 32, 0x88, 0]);
    assert_eq!(&r[15..20], &[0, 0, 0, 0, 1]);
    assert_eq!(&r[20..25], &[0x8876_0316, 2, 64, 0x89, 1]);
    assert_eq!(&r[25..], &[0x8876_0316, 6, 0]);
}

// fixtures/probe-d3drm-viewport: Windows 98 SE keeps the camera
// alive, yet returns a null device after its final release.
#[test]
fn retained_viewport_owns_camera_but_not_device() {
    const CAMERA: u32 = 0x54;
    const PORT: u32 = 0x58;
    const RETURNED: u32 = 0x5c;
    let (exe, base) = retained_program(|a, l, c| {
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(CAMERA)])?;
        let args = [
            Arg::Val(WRAPPER),
            Arg::Val(CAMERA),
            Arg::I(4),
            Arg::I(8),
            Arg::I(80),
            Arg::I(40),
            Arg::At(PORT),
        ];
        c.com(a, l, ROOT2, 20, &args)?;
        c.com(a, l, CAMERA, 2, &[])?;
        for slot in [30, 31, 32, 33] {
            c.com(a, l, PORT, slot, &[])?;
        }
        c.com(a, l, PORT, 25, &[Arg::At(RETURNED)])?;
        c.com(a, l, RETURNED, 2, &[])?;
        c.com(a, l, WRAPPER, 2, &[])?;
        c.com(a, l, PORT, 26, &[Arg::At(RETURNED)])?;
        c.com(a, l, PORT, 7, &[])?;
        c.com(a, l, PORT, 6, &[Arg::I(0xfedc_ba98)])?;
        c.com(a, l, PORT, 7, &[])?;
        c.com(a, l, PORT, 2, &[])
    });
    let mut cpu = machine("retained_viewport", exe);
    run_until_done(&mut cpu, base);
    let r = results(&cpu, base, 25);
    assert_eq!(&r[1..12], &[0; 11], "{r:X?}");
    assert_eq!(&r[12..21], &[1, 4, 8, 80, 40, 0, 1, 0, 0]);
    assert_eq!(&r[21..], &[0, 0, 0xfedc_ba98, 0]);
    assert_eq!(peek(&cpu, base + RETURNED), 0);
}

// A program that releases a child once too often frees it while its
// parent still has it. What Windows does then wasn't probed: these check
// that rust-dos goes on and touches nothing else.
#[test]
fn a_retained_child_released_too_often_leaves_its_parent() {
    // The first root interface, whose references the frames hold.
    const ROOT: u32 = 0x40;
    const PARENT: u32 = 0x54;
    const CHILD: u32 = 0x58;
    const OTHER: u32 = 0x5c;
    const MATRIX: u32 = 0x710;
    const FLAT: u32 = 0x750;
    const READ: u32 = 0xa00;
    let matrix = [2f32, 0., 0., 0., 0., 3., 0., 0., 0., 0., 4., 0., 5., 6., 7., 1.];
    let flat = [1f32, 0., 0., 0., 0., 1., 0., 0., 0., 0., 0., 0., 0., 0., 0., 1.];
    let (exe, base) = retained_program(|a, l, c| {
        for (i, value) in matrix.iter().chain(&flat).enumerate() {
            a.mov(dword_ptr(l.at(MATRIX + 4 * i as u32)), value.to_bits())?;
        }
        // 0 to 2: what the root counts while there is one frame.
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(OTHER)])?;
        c.com(a, l, ROOT, 1, &[])?;
        c.com(a, l, OTHER, 2, &[])?;
        // 3 to 8: the matrix gives the parent and the child memory for
        // theirs. The other frame has none yet, and lies behind them.
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(PARENT)])?;
        c.com(a, l, ROOT2, 4, &[Arg::Val(PARENT), Arg::At(CHILD)])?;
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(OTHER)])?;
        c.com(a, l, PARENT, 14, &[Arg::I(0), Arg::At(FLAT)])?;
        c.com(a, l, CHILD, 2, &[])?;
        c.com(a, l, CHILD, 2, &[])?;
        // 9 to 13: the other frame's matrix takes the place of the
        // child's, and stays as it is when the parent goes.
        c.com(a, l, OTHER, 14, &[Arg::I(0), Arg::At(MATRIX)])?;
        c.com(a, l, PARENT, 2, &[])?;
        c.com(a, l, ROOT, 1, &[])?;
        c.com(a, l, OTHER, 29, &[Arg::At(READ)])?;
        c.com(a, l, OTHER, 2, &[])
    });
    let mut cpu = machine("retained_overrelease", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, 24)[10..];
    let read: [u32; 16] = std::array::from_fn(|i| peek(&cpu, base + READ + 4 * i as u32));
    assert_eq!(read.map(f32::from_bits), matrix, "{r:X?}");
    assert_eq!(r[2..11], [0, 0, 0, 0, 0, 1, 0, 0, 0], "{r:X?}");
    assert_eq!(r[11], r[1] + 1, "{r:X?}");
    assert_eq!(r[12..], [0, 0], "{r:X?}");
}

#[test]
fn a_light_and_a_visual_released_too_often_leave_the_others() {
    // The first root interface, whose references frames and lights hold.
    const ROOT: u32 = 0x40;
    const A: u32 = 0x54;
    const B: u32 = 0x58;
    const VISUAL: u32 = 0x5c;
    const LIGHTS: [u32; 2] = [0x60, 0x64];
    const LIST: u32 = 0x68;
    let (exe, base) = retained_program(|a, l, c| {
        c.com(a, l, ROOT, 1, &[])?;
        for frame in [A, B, VISUAL] {
            c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(frame)])?;
        }
        for (light, frame) in LIGHTS.into_iter().zip([A, B]) {
            c.com(a, l, ROOT2, 11, &[Arg::I(0), Arg::I(0), Arg::At(light)])?;
            c.com(a, l, frame, 12, &[Arg::Val(light)])?;
        }
        c.com(a, l, A, 18, &[Arg::Val(VISUAL)])?;
        // The newest light and the visual, twice each.
        for object in [LIGHTS[1], VISUAL] {
            c.com(a, l, object, 2, &[])?;
            c.com(a, l, object, 2, &[])?;
        }
        // The older light is still on its frame, and the visual isn't.
        c.com(a, l, A, 21, &[Arg::At(LIST)])?;
        c.com(a, l, LIST, 3, &[])?;
        c.com(a, l, LIST, 2, &[])?;
        c.com(a, l, A, 32, &[Arg::At(LIST)])?;
        c.com(a, l, LIST, 3, &[])?;
        c.com(a, l, LIST, 2, &[])?;
        for object in [LIGHTS[0], A, B] {
            c.com(a, l, object, 2, &[])?;
        }
        c.com(a, l, ROOT, 1, &[])
    });
    let mut cpu = machine("retained_gone_light", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, 33)[10..];
    assert_eq!(r[1..9], [0; 8], "{r:X?}");
    assert_eq!(r[9..13], [1, 0, 1, 0], "{r:X?}");
    assert_eq!(r[13..19], [0, 1, 0, 0, 0, 0], "{r:X?}");
    assert_eq!(r[19..22], [1, 0, 0], "{r:X?}");
    assert_eq!(r[22], r[0] + 1, "{r:X?}");
}

#[test]
fn a_new_retained_child_can_take_the_place_of_one_released_too_often() {
    const PARENT: u32 = 0x54;
    const FIRST: u32 = 0x58;
    const CHILD: u32 = 0x5c;
    const REUSED: u32 = 0x60;
    let (exe, base) = retained_program(|a, l, c| {
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(PARENT)])?;
        c.com(a, l, ROOT2, 4, &[Arg::Val(PARENT), Arg::At(FIRST)])?;
        c.com(a, l, ROOT2, 4, &[Arg::Val(PARENT), Arg::At(CHILD)])?;
        c.com(a, l, CHILD, 2, &[])?;
        c.com(a, l, CHILD, 2, &[])?;
        // It gets the same memory, so a link left to that would make the
        // parent's list go round.
        c.com(a, l, ROOT2, 4, &[Arg::Val(PARENT), Arg::At(REUSED)])?;
        c.com(a, l, PARENT, 2, &[])?;
        // Both children outlive the parent, with the program's reference.
        c.com(a, l, FIRST, 2, &[])?;
        c.com(a, l, REUSED, 2, &[])
    });
    let mut cpu = machine("retained_reuse", exe);
    run_until_done(&mut cpu, base);
    assert_eq!(peek(&cpu, base + CHILD), peek(&cpu, base + REUSED));
    let r = &results(&cpu, base, 19)[10..];
    assert_eq!(r, [0, 0, 0, 1, 0, 0, 0, 0, 0], "{r:X?}");
}

// Windows 98 SE, edges-win98se.txt in fixtures/probe-d3drm-frames.
// Every expected matrix is that log's. The child's local matrix after
// its parent went is Windows' own rounding, and a collapsed parent
// leaves the child flat.
#[test]
fn retained_frames_combine_and_outlive_transforms_like_windows() {
    const A: u32 = 0x54;
    const B: u32 = 0x58;
    const WORLD: u32 = 0x5c;
    const C: u32 = 0x60;
    const D: u32 = 0x64;
    const E: u32 = 0x68;
    const F: u32 = 0x6c;
    const IID_FRAME3: u32 = 0x700;
    const MATRICES: u32 = 0x710;
    const READS: u32 = 0xa00;
    const BAD_VALUE: u32 = 0x8876_0316;
    const E_INVALIDARG: u32 = 0x8007_0057;
    const CREATE_FRAME: u32 = 4;
    const ADD: u32 = 14;
    const GET: u32 = 29;

    fn affine(rows: [[f32; 3]; 4]) -> [u32; 16] {
        std::array::from_fn(|i| match i % 4 {
            3 => f32::from(u8::from(i == 15)).to_bits(),
            c => rows[i / 4][c].to_bits(),
        })
    }
    let diagonal = |x, y, z, at| affine([[x, 0., 0.], [0., y, 0.], [0., 0., z], at]);
    let mut project = diagonal(1., 1., 1., [3., -4., 5.]);
    project[3] = 1f32.to_bits();
    let mut signed = diagonal(1., 1., 1., [0.; 3]);
    signed[11] = (-0f32).to_bits();
    let matrices = [
        diagonal(2., 3., 4., [3., -4., 5.]),
        diagonal(2., 3., 4., [0.; 3]),
        diagonal(1., 1., 1., [3., -4., 5.]),
        affine([[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.], [1., 2., -3.]]),
        affine([[0.866_025_4, 0.5, 0.], [-0.5, 0.866_025_4, 0.], [0., 0., 1.], [7., -2., 1.]]),
        diagonal(1., 1., 0., [0.; 3]),
        project,
        signed,
    ];
    let matrix = |i: u32| Arg::At(MATRICES + 64 * i);
    let [scale_move, scale, shift, turn, tilt, flat, project, signed] =
        [0, 1, 2, 3, 4, 5, 6, 7].map(|i| move || matrix(i));

    let (exe, base) = retained_program(|a, l, c| {
        let frame3 = [0xff6b_7f70u32, 0x11d1_a40e, 0x0000_f991, 0x668e_75f8];
        for (i, word) in frame3.iter().chain(matrices.iter().flatten()).enumerate() {
            a.mov(dword_ptr(l.at(IID_FRAME3 + 4 * i as u32)), *word)?;
        }
        // 0 to 6: BEFORE and AFTER on a child act on its local matrix.
        c.com(a, l, ROOT2, CREATE_FRAME, &[Arg::I(0), Arg::At(A)])?;
        c.com(a, l, ROOT2, CREATE_FRAME, &[Arg::Val(A), Arg::At(B)])?;
        c.com(a, l, A, ADD, &[Arg::I(0), scale_move()])?;
        c.com(a, l, B, ADD, &[Arg::I(0), turn()])?;
        c.com(a, l, B, ADD, &[Arg::I(1), scale()])?;
        c.com(a, l, B, ADD, &[Arg::I(2), shift()])?;
        let args = [Arg::At(IID_FRAME3), Arg::At(WORLD)];
        c.com(a, l, B, QUERY_INTERFACE, &args)?;
        // 7 to 11: calls that change nothing, then both reads.
        c.com(a, l, B, ADD, &[Arg::I(u32::MAX), scale()])?;
        c.com(a, l, B, ADD, &[Arg::I(0), project()])?;
        c.com(a, l, B, GET, &[Arg::I(0)])?;
        c.com(a, l, B, GET, &[Arg::At(READS)])?;
        c.com(a, l, WORLD, GET, &[Arg::I(0), Arg::At(READS + 64)])?;
        // 12 to 18: a child outlives an ordinary parent.
        c.com(a, l, ROOT2, CREATE_FRAME, &[Arg::I(0), Arg::At(C)])?;
        c.com(a, l, ROOT2, CREATE_FRAME, &[Arg::Val(C), Arg::At(D)])?;
        c.com(a, l, D, ADD, &[Arg::I(0), tilt()])?;
        c.com(a, l, C, ADD, &[Arg::I(0), tilt()])?;
        c.com(a, l, C, ADD, &[Arg::I(1), scale()])?;
        c.com(a, l, C, 2, &[])?;
        c.com(a, l, D, GET, &[Arg::At(READS + 128)])?;
        // 19 to 24: and one that has collapsed.
        c.com(a, l, ROOT2, CREATE_FRAME, &[Arg::I(0), Arg::At(E)])?;
        c.com(a, l, ROOT2, CREATE_FRAME, &[Arg::Val(E), Arg::At(F)])?;
        c.com(a, l, F, ADD, &[Arg::I(0), tilt()])?;
        c.com(a, l, E, ADD, &[Arg::I(0), flat()])?;
        c.com(a, l, E, 2, &[])?;
        c.com(a, l, F, GET, &[Arg::At(READS + 192)])?;
        // 25: Frame3 wants an output, unlike Frame above.
        c.com(a, l, WORLD, GET, &[Arg::I(0), Arg::I(0)])?;
        // 26 to 28: a combine value of 3 moves D, which outlived
        // its parent, to its local matrix (outlived-win98se.txt).
        c.com(a, l, D, ADD, &[Arg::I(3), scale()])?;
        c.com(a, l, D, QUERY_INTERFACE, &[Arg::At(IID_FRAME3), Arg::At(WORLD)])?;
        c.com(a, l, WORLD, GET, &[Arg::I(0), Arg::At(READS + 256)])?;
        // 29 to 30: a negative zero in the last column.
        c.com(a, l, D, ADD, &[Arg::I(0), signed()])?;
        c.com(a, l, D, GET, &[Arg::At(READS + 320)])
    });
    let mut cpu = machine("retained_transforms", exe);
    run_until_done(&mut cpu, base);
    let r = results(&cpu, base, 41);
    let mut expected = [0; 31];
    expected[8] = BAD_VALUE;
    expected[25] = E_INVALIDARG;
    assert_eq!(&r[10..], &expected, "{r:X?}");
    let read = |i: u32| -> [u32; 16] {
        std::array::from_fn(|k| peek(&cpu, base + READS + 64 * i + 4 * k as u32))
    };
    let turned = |x, y, z, at| affine([[0., x, 0.], [y, 0., 0.], [0., 0., z], at]);
    assert_eq!(read(0).map(f32::from_bits), turned(2., -3., 4., [4., -2., 2.]).map(f32::from_bits));
    assert_eq!(
        read(1).map(f32::from_bits),
        turned(6., -6., 16., [11., -10., 13.]).map(f32::from_bits)
    );
    #[rustfmt::skip]
    assert_eq!(read(2), [
        0x3f5d_b3d8, 0x3f00_0000, 0, 0,
        0xbeff_ffff, 0x3f5d_b3d8, 0, 0,
        0, 0, 0x3f80_0000, 0,
        0x40e0_0000, 0xc000_0001, 0x3f80_0000, 0x3f80_0000,
    ]);
    assert_eq!(read(4), read(2));
    assert_eq!(read(5), diagonal(1., 1., 1., [0.; 3]));
    let flattened =
        affine([[0.866_025_4, 0.5, 0.], [-0.5, 0.866_025_4, 0.], [0.; 3], [7., -2., 0.]]);
    assert_eq!(read(3).map(f32::from_bits), flattened.map(f32::from_bits));
}

// Windows 98 SE, scene-win98se.txt in fixtures/probe-d3drm-scene: a
// child stays where it is when it changes parents, the lists keep the
// order in which things were added, and a frame's color and background
// are its own.
#[test]
fn retained_frames_list_what_they_hold_like_windows() {
    const A: u32 = 0x54;
    const B: u32 = 0x58;
    const C: u32 = 0x5c;
    const LIST: u32 = 0x60;
    const ITEM: u32 = 0x64;
    const LIGHT1: u32 = 0x6c;
    const LIGHT2: u32 = 0x70;
    const MATRICES: u32 = 0x710;
    const READ: u32 = 0xa00;
    const NOT_FOUND: u32 = 0x8876_0311;
    const BAD_OBJECT: u32 = 0x8876_030d;
    const BAD_TYPE: u32 = 0x8876_030e;
    const BAD_VALUE: u32 = 0x8876_0316;
    let placed = |s: f32, [x, y, z]: [f32; 3]| {
        [s, 0., 0., 0., 0., s, 0., 0., 0., 0., s, 0., x, y, z, 1.].map(f32::to_bits)
    };
    let matrices = [placed(2., [10., 20., 30.]), placed(1., [1., 2., 3.])];
    let (exe, base) = retained_program(|a, l, c| {
        for (i, word) in matrices.iter().flatten().enumerate() {
            a.mov(dword_ptr(l.at(MATRICES + 4 * i as u32)), *word)?;
        }
        for frame in [A, B, C] {
            c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(frame)])?;
        }
        c.com(a, l, A, 14, &[Arg::I(0), Arg::At(MATRICES)])?;
        c.com(a, l, B, 14, &[Arg::I(0), Arg::At(MATRICES + 64)])?;
        // 5 to 10: B, C, then B again, which goes last.
        for child in [B, C, B] {
            c.com(a, l, A, 11, &[Arg::Val(child)])?;
        }
        c.com(a, l, B, 29, &[Arg::At(READ)])?;
        c.com(a, l, A, 19, &[Arg::At(LIST)])?;
        c.com(a, l, LIST, 3, &[])?;
        // 11 to 17: the elements, one past the end, the array's release.
        for (i, at) in [ITEM, ITEM + 4].into_iter().enumerate() {
            c.com(a, l, LIST, 4, &[Arg::I(i as u32), Arg::At(at)])?;
            c.com(a, l, at, 2, &[])?;
        }
        c.com(a, l, LIST, 4, &[Arg::I(2), Arg::At(READ + 64)])?;
        c.com(a, l, LIST, 2, &[])?;
        // 17 to 20: what can't be added or deleted.
        c.com(a, l, A, 11, &[Arg::I(0)])?;
        c.com(a, l, C, 38, &[Arg::Val(B)])?;
        c.com(a, l, A, 38, &[Arg::Val(B)])?;
        c.com(a, l, A, 38, &[Arg::Val(B)])?;
        c.com(a, l, B, 29, &[Arg::At(READ + 128)])?;
        // 22 to 30: colors and modes.
        c.com(a, l, A, 20, &[])?;
        c.com(a, l, A, 42, &[])?;
        let rgb = [1f32, 0., 0.5].map(|v| Arg::I(v.to_bits()));
        c.com(a, l, A, 57, &rgb)?;
        c.com(a, l, A, 49, &rgb)?;
        c.com(a, l, A, 20, &[])?;
        c.com(a, l, A, 42, &[])?;
        c.com(a, l, C, 42, &[])?;
        c.com(a, l, A, 59, &[Arg::I(u32::MAX)])?;
        c.com(a, l, A, 22, &[])?;
        // 31 on: two lights, the first added again, then deleted.
        for light in [LIGHT1, LIGHT2] {
            c.com(a, l, ROOT2, 11, &[Arg::I(0), Arg::I(0), Arg::At(light)])?;
            c.com(a, l, A, 12, &[Arg::Val(light)])?;
        }
        c.com(a, l, A, 12, &[Arg::Val(LIGHT1)])?;
        c.com(a, l, A, 21, &[Arg::At(LIST)])?;
        c.com(a, l, LIST, 4, &[Arg::I(1), Arg::At(READ + 68)])?;
        c.com(a, l, LIST, 2, &[])?;
        c.com(a, l, A, 39, &[Arg::Val(LIGHT1)])?;
        c.com(a, l, A, 39, &[Arg::Val(LIGHT1)])?;
        // A light in place of a frame, and a matrix that isn't there.
        c.com(a, l, A, 11, &[Arg::Val(LIGHT1)])?;
        c.com(a, l, A, 14, &[Arg::I(0), Arg::I(16)])
    });
    let mut cpu = machine("retained_scene", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, 53)[10..];
    assert_eq!(r[..11], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2], "{r:X?}");
    // C with its own, A's and the array's reference left, then B.
    assert_eq!(r[11..17], [0, 3, 0, 3, BAD_VALUE, 0], "{r:X?}");
    assert_eq!(r[17..22], [BAD_OBJECT, NOT_FOUND, 0, NOT_FOUND, 0], "{r:X?}");
    let (white, black, pink) = (0xffff_ffff, 0xff00_0000, 0xffff_007f);
    assert_eq!(r[22..31], [white, black, 0, 0, pink, pink, black, 0, u32::MAX], "{r:X?}");
    assert_eq!(r[31..41], [0, 0, 0, 0, 0, 0, 0, 0, 0, NOT_FOUND], "{r:X?}");
    assert_eq!(r[41..], [BAD_TYPE, BAD_VALUE], "{r:X?}");
    let at = |offset| peek(&cpu, base + offset);
    // Root2 gave their second interfaces, and the list the first
    // (more-win98se.txt).
    assert_eq!([at(ITEM) + 8, at(ITEM + 4) + 8, at(READ + 64)], [at(C), at(B), 0]);
    assert_eq!(at(READ + 68), at(LIGHT1));
    // B's matrix under A, and the same after it left A.
    for read in [READ, READ + 128] {
        let local: [u32; 16] = std::array::from_fn(|i| at(read + 4 * i as u32));
        assert_eq!(local.map(f32::from_bits), placed(0.5, [-4.5, -9., -13.5]).map(f32::from_bits));
    }
}

// Windows 98 SE, more-win98se.txt in fixtures/probe-d3drm-scene. The
// depth of a point 10 ahead of the origin tells where the viewport sees
// its camera.
#[test]
fn retained_viewport_sees_a_moved_camera_when_windows_does() {
    const SCENE: u32 = 0x54;
    const CAMERA: u32 = 0x58;
    const CHILD: u32 = 0x5c;
    const PORT: u32 = 0x60;
    const POINT: u32 = 0x700;
    const MATRIX: u32 = 0x710;
    const SEEN: u32 = 0xa00;
    const SKIP: u32 = 0xc00;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        a.mov(dword_ptr(l.at(POINT + 8)), 10f32.to_bits())?;
        for i in 0..4 {
            a.mov(dword_ptr(l.at(MATRIX + 20 * i)), 1f32.to_bits())?;
        }
        let make = |a: &mut CodeAssembler, c: &mut Calls, parent: Arg, out: u32| {
            c.com(a, l, ROOT2, 4, &[parent, Arg::At(out)])
        };
        let place = |a: &mut CodeAssembler, c: &mut Calls, frame: u32, z: f32| {
            a.mov(dword_ptr(l.at(MATRIX + 56)), z.to_bits())?;
            c.com(a, l, frame, 14, &[Arg::I(0), Arg::At(MATRIX)])
        };
        let port = |a: &mut CodeAssembler, c: &mut Calls| {
            let mut args = vec![Arg::Val(WRAPPER), Arg::Val(CAMERA)];
            args.extend([0, 0, 160, 80].map(Arg::I));
            args.push(Arg::At(PORT));
            c.com(a, l, ROOT2, 20, &args)
        };
        let mut seen = SEEN;
        let mut look = |a: &mut CodeAssembler, c: &mut Calls| {
            seen += 16;
            c.com(a, l, PORT, 20, &[Arg::At(seen - 16), Arg::At(POINT)])
        };
        // Made under a moved frame, then its matrix read.
        make(a, c, Arg::I(0), SCENE)?;
        place(a, c, SCENE, -20.)?;
        make(a, c, Arg::Val(SCENE), CAMERA)?;
        port(a, c)?;
        look(a, c)?;
        c.com(a, l, CAMERA, 29, &[Arg::At(SKIP)])?;
        look(a, c)?;
        // Its parent moved twice.
        make(a, c, Arg::I(0), SCENE)?;
        make(a, c, Arg::Val(SCENE), CAMERA)?;
        port(a, c)?;
        for z in [-20., -30.] {
            place(a, c, SCENE, z)?;
            look(a, c)?;
        }
        // A move of its own is seen when it gets a child or leaves its
        // parent, also as that goes, but not when the parent moves or it
        // gets a visual.
        for change in 0..5 {
            make(a, c, Arg::I(0), SCENE)?;
            make(a, c, Arg::Val(SCENE), CAMERA)?;
            make(a, c, Arg::I(0), CHILD)?;
            place(a, c, SCENE, 1.)?;
            place(a, c, CAMERA, -5.)?;
            c.com(a, l, CAMERA, 29, &[Arg::At(SKIP)])?;
            port(a, c)?;
            place(a, c, CAMERA, -9.)?;
            match change {
                0 => c.com(a, l, CAMERA, 11, &[Arg::Val(CHILD)])?,
                1 => c.com(a, l, SCENE, 38, &[Arg::Val(CAMERA)])?,
                2 => place(a, c, SCENE, 2.)?,
                3 => c.com(a, l, SCENE, 2, &[])?,
                _ => c.com(a, l, CAMERA, 18, &[Arg::Val(CHILD)])?,
            }
            look(a, c)?;
        }
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_camera", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    let seen: [f32; 9] =
        std::array::from_fn(|i| f32::from_bits(peek(&cpu, base + SEEN + 16 * i as u32 + 12)));
    assert_eq!(seen, [10., 30., 10., 30., 18., 18., 14., 18., 14.]);
}

/// shade-win98se.txt in fixtures/probe-d3drm-render, "quality 2, red" to
/// "second, quality 0 again": a surface keeps its palette until the texture
/// quality starts or stops to want mipmaps.
#[test]
fn a_retained_texture_takes_up_a_palette_when_windows_does() {
    const SCENE: u32 = 0x54;
    const PORT: u32 = 0x58;
    const MESH: u32 = 0x5c;
    const LIGHT: u32 = 0x60;
    const FIRST: u32 = 0x64;
    const ID: u32 = 0x68;
    const SECOND: u32 = 0x6c;
    const SIZE: u32 = 0x70;
    const NAME: u32 = 0x74;
    const FACES: u32 = 0x700;
    const VERTICES: u32 = 0x718;
    const IMAGE: u32 = 0x7b0;
    const COLORS: u32 = 0x800;
    const SEEN: u32 = 0xa00;
    let [red_entry, green_entry, blue_entry, yellow_entry] = [0xff, 0xff00, 0xff_0000, 0xffff];
    let mut words = vec![0u32, 1, 2, 0, 2, 3];
    for (x, y) in [(-1f32, 1f32), (1., 1.), (1., -1.), (-1., -1.)] {
        words.extend([x, y, 10., 0., 0., -1., 0., 0.].map(f32::to_bits));
        words.push(0);
    }
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        for (i, word) in words.iter().enumerate() {
            a.mov(dword_ptr(l.at(FACES + 4 * i as u32)), *word)?;
        }
        // 2 by 2 pixels of 8 bits, all 0, and one color.
        for (i, word) in [2, 2, 1, 1, 8, 0, 4].into_iter().enumerate() {
            a.mov(dword_ptr(l.at(IMAGE + 4 * i as u32)), word)?;
        }
        a.lea(eax, dword_ptr(l.at(COLORS + 16)))?;
        a.mov(dword_ptr(l.at(IMAGE + 28)), eax)?;
        a.mov(dword_ptr(l.at(IMAGE + 52)), 1)?;
        a.lea(eax, dword_ptr(l.at(COLORS)))?;
        a.mov(dword_ptr(l.at(IMAGE + 56)), eax)?;
        a.mov(dword_ptr(l.at(LOCK_DESC)), 108)?;
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(SCENE)])?;
        let mut args = vec![Arg::Val(WRAPPER), Arg::Val(SCENE)];
        args.extend([0, 0, 160, 80].map(Arg::I));
        args.push(Arg::At(PORT));
        c.com(a, l, ROOT2, 20, &args)?;
        c.com(a, l, ROOT2, 5, &[Arg::At(MESH)])?;
        let args = [Arg::I(4), Arg::I(2), Arg::I(3), Arg::At(FACES), Arg::At(ID)];
        c.com(a, l, MESH, 14, &args)?;
        let args = [Arg::I(0), Arg::I(0), Arg::I(4), Arg::At(VERTICES)];
        c.com(a, l, MESH, 15, &args)?;
        c.com(a, l, SCENE, 18, &[Arg::Val(MESH)])?;
        let one = Arg::I(1f32.to_bits());
        c.com(a, l, ROOT2, 12, &[Arg::I(0), one, one, one, Arg::At(LIGHT)])?;
        c.com(a, l, SCENE, 12, &[Arg::Val(LIGHT)])?;
        for texture in [FIRST, SECOND] {
            c.com(a, l, ROOT2, 10, &[Arg::At(IMAGE), Arg::At(texture)])?;
        }
        // An object without a name: the size and the first letter.
        a.mov(dword_ptr(l.at(SIZE)), 4)?;
        a.mov(dword_ptr(l.at(NAME)), 0x7878_7878)?;
        c.com(a, l, MESH, 9, &[Arg::At(SIZE), Arg::At(NAME)])?;

        // The texture, its quality, the palette's color, and whether
        // Changed is called for the pixels and the palette.
        let steps = [
            (FIRST, 2, red_entry, None),
            (FIRST, 2, green_entry, None),
            (FIRST, 2, green_entry, Some([0, 1])),
            (FIRST, 2, blue_entry, Some([1, 1])),
            (FIRST, 0, yellow_entry, None),
            (FIRST, 0, yellow_entry, Some([1, 1])),
            (FIRST, 2, yellow_entry, None),
            (FIRST, 0, yellow_entry, None),
            (SECOND, 0, red_entry, None),
            (SECOND, 2, green_entry, None),
            (SECOND, 0, green_entry, None),
        ];
        for (i, (texture, quality, color, changed)) in steps.into_iter().enumerate() {
            a.mov(dword_ptr(l.at(COLORS)), color)?;
            c.com(a, l, MESH, 21, &[Arg::I(0), Arg::Val(texture)])?;
            c.com(a, l, WRAPPER, 22, &[Arg::I(quality)])?;
            if let Some(what) = changed {
                c.com(a, l, texture, 14, &what.map(Arg::I))?;
            }
            c.com(a, l, PORT, 12, &[])?;
            c.com(a, l, PORT, 13, &[Arg::Val(SCENE)])?;
            let args = [Arg::I(0), Arg::At(LOCK_DESC), Arg::I(1), Arg::I(0)];
            c.com(a, l, TARGET, SURF_LOCK, &args)?;
            a.mov(ecx, dword_ptr(l.at(LOCK_DESC + 0x24)))?;
            a.mov(edx, dword_ptr(l.at(LOCK_DESC + 0x10)))?;
            a.imul_3(edx, edx, 40)?;
            a.add(ecx, edx)?;
            a.movzx(eax, word_ptr(ecx + 160))?;
            a.mov(dword_ptr(l.at(SEEN + 4 * i as u32)), eax)?;
            c.com(a, l, TARGET, SURF_UNLOCK, &[Arg::I(0)])?;
        }
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_palette", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    assert_eq!(peek(&cpu, base + SIZE), 0);
    assert_eq!(peek(&cpu, base + NAME), 0x7878_7800);
    let seen: Vec<u32> = (0..11).map(|i| peek(&cpu, base + SEEN + 4 * i)).collect();
    let [red, green, blue, yellow] = [0xf800, 0x07e0, 0x001f, 0xffe0];
    let expected = [
        red, red, red, red, blue, blue, yellow, yellow, yellow, green, green,
    ];
    assert_eq!(seen, expected, "{seen:X?}");
}

/// shade-win98se.txt in fixtures/probe-d3drm-render, "tilted": without the
/// mapping flag for perspective, the Voodoo3 draws a group's texture
/// straight across the triangles that are left after the cut at the
/// viewport's edges. A draw without that cut or with the correction gives
/// other quarters of the texture at these points.
#[test]
fn a_retained_group_without_perspective_is_cut_at_the_viewport() {
    const SCENE: u32 = 0x54;
    const PORT: u32 = 0x58;
    const MESH: u32 = 0x5c;
    const LIGHT: u32 = 0x60;
    const TEXTURE: u32 = 0x64;
    const ID: u32 = 0x68;
    const FACES: u32 = 0x700;
    const VERTICES: u32 = 0x718;
    const IMAGE: u32 = 0x7b0;
    const COLORS: u32 = 0x800;
    const PIXELS: u32 = 0x820;
    const SEEN: u32 = 0xa00;
    // The probe's square of 12 by 12, turned by 60 degrees and 12 away.
    let mut words = vec![0u32, 1, 2, 0, 2, 3];
    for (right, down) in [(0f32, 0f32), (1., 0.), (1., 1.), (0., 1.)] {
        let side = 12.0 * right - 6.0;
        let place = [0.5 * side, 6.0 - 12.0 * down, 12.0 - 0.866_025_4 * side];
        words.extend(place.map(f32::to_bits));
        words.extend([0., 0., -1., right, down].map(f32::to_bits));
        words.push(0);
    }
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        for (i, word) in words.iter().enumerate() {
            a.mov(dword_ptr(l.at(FACES + 4 * i as u32)), *word)?;
        }
        // The quarters are red, green, blue and white.
        for (i, word) in [2, 2, 1, 1, 8, 0, 4].into_iter().enumerate() {
            a.mov(dword_ptr(l.at(IMAGE + 4 * i as u32)), word)?;
        }
        a.mov(dword_ptr(l.at(PIXELS)), 0x0201)?;
        a.mov(dword_ptr(l.at(PIXELS + 4)), 0x0403)?;
        a.lea(eax, dword_ptr(l.at(PIXELS)))?;
        a.mov(dword_ptr(l.at(IMAGE + 28)), eax)?;
        a.mov(dword_ptr(l.at(IMAGE + 52)), 5)?;
        a.lea(eax, dword_ptr(l.at(COLORS)))?;
        a.mov(dword_ptr(l.at(IMAGE + 56)), eax)?;
        let colors = [0u32, 0xff, 0xff00, 0xff_0000, 0xff_ffff];
        for (i, color) in colors.into_iter().enumerate() {
            a.mov(dword_ptr(l.at(COLORS + 4 * i as u32)), color)?;
        }
        a.mov(dword_ptr(l.at(LOCK_DESC)), 108)?;
        // The card's device on a target of the size of the probe's.
        a.mov(dword_ptr(l.at(DESC + 8)), 480)?;
        a.mov(dword_ptr(l.at(DESC + 12)), 640)?;
        let caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | DDSCAPS_VIDEOMEMORY;
        a.mov(dword_ptr(l.at(DESC + 0x68)), caps)?;
        let args = [Arg::At(DESC), Arg::At(TARGET), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        let args = [Arg::At(IID_HAL), Arg::Val(TARGET), Arg::At(DEVICE)];
        c.com(a, l, D3D, D3D2_CREATE_DEVICE, &args)?;
        let args = [Arg::Val(D3D), Arg::Val(DEVICE), Arg::At(WRAPPER)];
        c.com(a, l, ROOT2, 16, &args)?;
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(SCENE)])?;
        let mut args = vec![Arg::Val(WRAPPER), Arg::Val(SCENE)];
        args.extend([0, 0, 640, 480].map(Arg::I));
        args.push(Arg::At(PORT));
        c.com(a, l, ROOT2, 20, &args)?;
        c.com(a, l, ROOT2, 5, &[Arg::At(MESH)])?;
        let args = [Arg::I(4), Arg::I(2), Arg::I(3), Arg::At(FACES), Arg::At(ID)];
        c.com(a, l, MESH, 14, &args)?;
        let args = [Arg::I(0), Arg::I(0), Arg::I(4), Arg::At(VERTICES)];
        c.com(a, l, MESH, 15, &args)?;
        c.com(a, l, SCENE, 18, &[Arg::Val(MESH)])?;
        let one = Arg::I(1f32.to_bits());
        c.com(a, l, ROOT2, 12, &[Arg::I(0), one, one, one, Arg::At(LIGHT)])?;
        c.com(a, l, SCENE, 12, &[Arg::Val(LIGHT)])?;
        c.com(a, l, ROOT2, 10, &[Arg::At(IMAGE), Arg::At(TEXTURE)])?;
        c.com(a, l, MESH, 21, &[Arg::I(0), Arg::Val(TEXTURE)])?;
        for (i, mapping) in [0, 4].into_iter().enumerate() {
            c.com(a, l, MESH, 18, &[Arg::I(0), Arg::I(mapping)])?;
            c.com(a, l, PORT, 12, &[])?;
            c.com(a, l, PORT, 13, &[Arg::Val(SCENE)])?;
            let args = [Arg::I(0), Arg::At(LOCK_DESC), Arg::I(1), Arg::I(0)];
            c.com(a, l, TARGET, SURF_LOCK, &args)?;
            for (k, y) in [170, 310].into_iter().enumerate() {
                a.mov(ecx, dword_ptr(l.at(LOCK_DESC + 0x24)))?;
                a.mov(edx, dword_ptr(l.at(LOCK_DESC + 0x10)))?;
                a.imul_3(edx, edx, y)?;
                a.add(ecx, edx)?;
                a.movzx(eax, word_ptr(ecx + 2 * 390))?;
                a.mov(dword_ptr(l.at(SEEN + (8 * i + 4 * k) as u32)), eax)?;
            }
            c.com(a, l, TARGET, SURF_UNLOCK, &[Arg::I(0)])?;
        }
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_flat_mapping", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    let card = cpu.bus.voodoo_status().expect("a Voodoo3");
    assert_ne!(card["triangles"].as_u64(), Some(0));
    let seen: Vec<u32> = (0..4).map(|i| peek(&cpu, base + SEEN + 4 * i)).collect();
    assert_eq!(seen, [0xf800, 0x07e0, 0x07e0, 0xffff], "{seen:X?}");
}

/// surf-win98se.txt in fixtures/probe-d3drm-surfaces: a texture made from a
/// surface holds it, shows its new pixels after Changed, and outlives the
/// program's own reference.
#[test]
fn a_retained_texture_shows_the_surface_it_was_made_from() {
    const SCENE: u32 = 0x54;
    const PORT: u32 = 0x58;
    const MESH: u32 = 0x5c;
    const LIGHT: u32 = 0x60;
    const TEXTURE: u32 = 0x64;
    const ID: u32 = 0x68;
    const GIVEN: u32 = 0x6c;
    const PALETTE: u32 = 0x70;
    const NONE: u32 = 0x74;
    const FACES: u32 = 0x700;
    const VERTICES: u32 = 0x718;
    const DESC8: u32 = 0x7b0;
    const SEEN: u32 = 0xa00;
    const COLORS: u32 = 0xb00;
    const BAD_VALUE: u32 = 0x8876_0316;
    let mut words = vec![0u32, 1, 2, 0, 2, 3];
    for (x, y) in [(-1f32, 1f32), (1., 1.), (1., -1.), (-1., -1.)] {
        words.extend([x, y, 10., 0., 0., -1., 0., 0.].map(f32::to_bits));
        words.push(0);
    }
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        for (i, word) in words.iter().enumerate() {
            a.mov(dword_ptr(l.at(FACES + 4 * i as u32)), *word)?;
        }
        // 2 by 2 pixels of 8 bits, a texture in system memory.
        let caps = DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY;
        let desc = [(0, 108), (4, 0x1007), (8, 2), (12, 2), (72, 32), (76, 0x60), (84, 8)];
        for (at, value) in desc.into_iter().chain([(104, caps)]) {
            a.mov(dword_ptr(l.at(DESC8 + at)), value)?;
        }
        for (i, color) in [0u32, 0xff, 0xff00].into_iter().enumerate() {
            a.mov(dword_ptr(l.at(COLORS + 4 * i as u32)), color)?;
        }
        a.mov(dword_ptr(l.at(LOCK_DESC)), 108)?;
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(SCENE)])?;
        let mut args = vec![Arg::Val(WRAPPER), Arg::Val(SCENE)];
        args.extend([0, 0, 160, 80].map(Arg::I));
        args.push(Arg::At(PORT));
        c.com(a, l, ROOT2, 20, &args)?;
        c.com(a, l, ROOT2, 5, &[Arg::At(MESH)])?;
        let args = [Arg::I(4), Arg::I(2), Arg::I(3), Arg::At(FACES), Arg::At(ID)];
        c.com(a, l, MESH, 14, &args)?;
        let args = [Arg::I(0), Arg::I(0), Arg::I(4), Arg::At(VERTICES)];
        c.com(a, l, MESH, 15, &args)?;
        c.com(a, l, SCENE, 18, &[Arg::Val(MESH)])?;
        let one = Arg::I(1f32.to_bits());
        c.com(a, l, ROOT2, 12, &[Arg::I(0), one, one, one, Arg::At(LIGHT)])?;
        c.com(a, l, SCENE, 12, &[Arg::Val(LIGHT)])?;
        let args = [Arg::At(DESC8), Arg::At(GIVEN), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        let args = [Arg::I(0x44), Arg::At(COLORS), Arg::At(PALETTE), Arg::I(0)];
        c.com(a, l, DD, 5, &args)?;

        // Every pixel of the surface gets the color `index`.
        let fill = |a: &mut CodeAssembler, c: &mut Calls, index: u32| {
            let args = [Arg::I(0), Arg::At(LOCK_DESC), Arg::I(1), Arg::I(0)];
            c.com(a, l, GIVEN, SURF_LOCK, &args)?;
            a.mov(ecx, dword_ptr(l.at(LOCK_DESC + 0x24)))?;
            a.mov(edx, dword_ptr(l.at(LOCK_DESC + 0x10)))?;
            a.mov(word_ptr(ecx), 0x101 * index)?;
            a.mov(word_ptr(ecx + edx), 0x101 * index)?;
            c.com(a, l, GIVEN, SURF_UNLOCK, &[Arg::I(0)])
        };
        let mut seen = SEEN;
        let mut look = |a: &mut CodeAssembler, c: &mut Calls| {
            c.com(a, l, PORT, 12, &[])?;
            c.com(a, l, PORT, 13, &[Arg::Val(SCENE)])?;
            let args = [Arg::I(0), Arg::At(LOCK_DESC), Arg::I(1), Arg::I(0)];
            c.com(a, l, TARGET, SURF_LOCK, &args)?;
            a.mov(ecx, dword_ptr(l.at(LOCK_DESC + 0x24)))?;
            a.mov(edx, dword_ptr(l.at(LOCK_DESC + 0x10)))?;
            a.imul_3(edx, edx, 40)?;
            a.add(ecx, edx)?;
            a.movzx(eax, word_ptr(ecx + 160))?;
            a.mov(dword_ptr(l.at(seen)), eax)?;
            seen += 4;
            c.com(a, l, TARGET, SURF_UNLOCK, &[Arg::I(0)])
        };
        fill(a, c, 1)?;
        // Without a surface, and without a palette.
        c.com(a, l, ROOT2, 18, &[Arg::I(0), Arg::At(NONE)])?;
        c.com(a, l, ROOT2, 18, &[Arg::Val(GIVEN), Arg::At(NONE)])?;
        c.com(a, l, GIVEN, 31, &[Arg::Val(PALETTE)])?;
        c.com(a, l, ROOT2, 18, &[Arg::Val(GIVEN), Arg::At(TEXTURE)])?;
        c.com(a, l, MESH, 21, &[Arg::I(0), Arg::Val(TEXTURE)])?;
        look(a, c)?;
        fill(a, c, 2)?;
        look(a, c)?;
        c.com(a, l, TEXTURE, 14, &[Arg::I(1), Arg::I(0)])?;
        look(a, c)?;
        // The program gives its reference up. The texture keeps one, until
        // it goes with the mesh's.
        c.com(a, l, GIVEN, 1, &[])?;
        c.com(a, l, GIVEN, 2, &[])?;
        c.com(a, l, GIVEN, 2, &[])?;
        look(a, c)?;
        c.com(a, l, TEXTURE, 2, &[])?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_given_surface", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    // The calls whose results count, among those that succeed with 0.
    let other: Vec<u32> = r.iter().copied().filter(|&r| r != 0).collect();
    assert_eq!(other, [BAD_VALUE, BAD_VALUE, 5, 4, 3, 1], "{r:X?}");
    let seen: Vec<u32> = (0..4).map(|i| peek(&cpu, base + SEEN + 4 * i)).collect();
    assert_eq!(seen, [0xf800, 0xf800, 0x07e0, 0x07e0], "{seen:X?}");
}

/// The values are those of fixtures/probe-d3drm-meshes: a mesh keeps
/// its vertices, its copy has its own, both hold their texture, and the
/// functions for its end are called last to first.
#[test]
fn retained_meshes_keep_their_groups_and_textures_like_windows() {
    const MESH: u32 = 0x54;
    const COPY: u32 = 0x58;
    const TEXTURE: u32 = 0x5c;
    const HELD: u32 = 0x60;
    const FRAME: u32 = 0x64;
    const ID: u32 = 0x68;
    const CALLBACK: u32 = 0x6c;
    const CALLED: u32 = 0x70;
    const ORDER: u32 = 0x74;
    const IID_MESH: u32 = 0x700;
    const FACES: u32 = 0x710;
    const VERTICES: u32 = 0x730;
    const IMAGE: u32 = 0x7c0;
    const READ: u32 = 0xa00;
    const BAD_VALUE: u32 = 0x8876_0316;
    let mut words = vec![0xa3a8_0d01u32, 0x11cf_6e12, 0x0000_4aac, 0xa125_38c0];
    words.extend([0, 1, 2, 0, 2, 3, 0, 0]);
    for i in 0..4u8 {
        let [x, u] = [f32::from(i), f32::from(i) / 4.];
        words.extend([x, x * x - 2., 5. - x, 0., 0., -2., u, 1. - u].map(f32::to_bits));
        words.push(0x1020_3040 + u32::from(i));
    }
    let (exe, base) = retained_program(|a, l, c| {
        for (i, word) in words.iter().enumerate() {
            a.mov(dword_ptr(l.at(IID_MESH + 4 * i as u32)), *word)?;
        }
        // An 8 by 8 image with 8 bits a pixel and 256 colors.
        for (i, word) in [8, 8, 1, 1, 8, 0, 8].into_iter().enumerate() {
            a.mov(dword_ptr(l.at(IMAGE + 4 * i as u32)), word)?;
        }
        a.lea(eax, dword_ptr(l.at(IMAGE)))?;
        a.mov(dword_ptr(l.at(IMAGE + 28)), eax)?;
        a.mov(dword_ptr(l.at(IMAGE + 52)), 256)?;
        a.mov(dword_ptr(l.at(IMAGE + 56)), eax)?;
        // callback(object, argument) notes its argument.
        let mut over = a.create_label();
        // The call leaves the callback's address on the stack.
        a.call(over)?;
        a.mov(ecx, dword_ptr(l.at(CALLED)))?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(ecx * 4 + l.at(ORDER)), eax)?;
        a.inc(dword_ptr(l.at(CALLED)))?;
        a.ret()?;
        a.set_label(&mut over)?;
        a.pop(dword_ptr(l.at(CALLBACK)))?;

        // 0 to 4: a quad, a group without vertices, and a range past the
        // end.
        c.com(a, l, ROOT2, 5, &[Arg::At(MESH)])?;
        let group = |n| [Arg::I(n), Arg::I(2), Arg::I(3), Arg::At(FACES), Arg::At(ID)];
        c.com(a, l, MESH, 14, &group(4))?;
        c.com(a, l, MESH, 14, &group(0))?;
        let range = |first| [Arg::I(0), Arg::I(first), Arg::I(4), Arg::At(VERTICES)];
        c.com(a, l, MESH, 15, &range(0))?;
        c.com(a, l, MESH, 15, &range(2))?;
        // 5 to 11: a texture, a value and three functions, less one.
        c.com(a, l, ROOT2, 10, &[Arg::At(IMAGE), Arg::At(TEXTURE)])?;
        c.com(a, l, MESH, 21, &[Arg::I(0), Arg::Val(TEXTURE)])?;
        c.com(a, l, MESH, 6, &[Arg::I(0x1234)])?;
        for key in [1, 2, 3] {
            c.com(a, l, MESH, 4, &[Arg::Val(CALLBACK), Arg::I(key)])?;
        }
        c.com(a, l, MESH, 5, &[Arg::Val(CALLBACK), Arg::I(2)])?;
        // 12 to 15: the copy keeps its size.
        c.com(a, l, MESH, 3, &[Arg::I(0), Arg::At(IID_MESH), Arg::At(COPY)])?;
        c.com(a, l, MESH, 11, &[2f32, 3., 4.].map(|v| Arg::I(v.to_bits())))?;
        c.com(a, l, MESH, 13, &[Arg::At(READ)])?;
        c.com(a, l, COPY, 13, &[Arg::At(READ + 24)])?;
        // 16 to 21: who holds the texture.
        c.com(a, l, TEXTURE, 1, &[])?;
        c.com(a, l, TEXTURE, 2, &[])?;
        c.com(a, l, MESH, 29, &[Arg::I(0), Arg::At(HELD)])?;
        c.com(a, l, HELD, 2, &[])?;
        c.com(a, l, MESH, 2, &[])?;
        c.com(a, l, TEXTURE, 2, &[])?;
        // 22 to 26: a frame that draws the copy keeps it.
        c.com(a, l, COPY, 24, &[Arg::I(0), Arg::I(1), Arg::I(1), Arg::At(READ + 48)])?;
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(FRAME)])?;
        c.com(a, l, FRAME, 18, &[Arg::Val(COPY)])?;
        c.com(a, l, COPY, 2, &[])?;
        c.com(a, l, FRAME, 2, &[])
    });
    let mut cpu = machine("retained_meshes", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, 37)[10..];
    assert_eq!(r[..5], [0, 0, BAD_VALUE, 0, BAD_VALUE], "{r:X?}");
    assert_eq!(r[5..16], [0; 11], "{r:X?}");
    assert_eq!(r[16..22], [4, 3, 0, 3, 0, 1], "{r:X?}");
    assert_eq!(r[22..], [0, 0, 0, 1, 0], "{r:X?}");
    let at = |offset| peek(&cpu, base + offset);
    assert_eq!([at(CALLED), at(ORDER), at(ORDER + 4)], [2, 3, 1]);
    let corners: [f32; 12] = std::array::from_fn(|i| f32::from_bits(at(READ + 4 * i as u32)));
    assert_eq!(corners, [0., -6., 8., 6., 21., 20., 0., -2., 2., 3., 7., 5.]);
    let vertex: [u32; 9] = std::array::from_fn(|i| at(READ + 48 + 4 * i as u32));
    assert_eq!(vertex, words[21..30]);
}

// Windows 98 SE, render-win98se.txt in fixtures/probe-d3drm-render. Each
// step's pixel in the middle of the square and one outside it are the
// log's. The target here starts black, and Render clears nothing.
#[test]
fn retained_viewport_draws_lit_meshes_like_windows() {
    const SCENE: u32 = 0x54;
    const PORT: u32 = 0x58;
    const MESH: u32 = 0x5c;
    const LIGHT: u32 = 0x60;
    const TURNED: u32 = 0x64;
    const ID: u32 = 0x68;
    const FACES: u32 = 0x700;
    const VERTICES: u32 = 0x718;
    const MATRIX: u32 = 0x7b0;
    const SEEN: u32 = 0xa00;
    let mut words = vec![0u32, 1, 2, 0, 2, 3];
    for (x, y) in [(-1f32, 1f32), (1., 1.), (1., -1.), (-1., -1.)] {
        words.extend([x, y, 10., 0., 0., -1., 0., 0.].map(f32::to_bits));
        words.push(0);
    }
    // Turned about Y by 60 degrees.
    let [c, s] = [0.5f32, 0.866_025_4];
    let turn = [c, 0., -s, 0., 0., 1., 0., 0., s, 0., c, 0., 0., 0., 0., 1.];
    let rgb = |r: f32, g: f32, b: f32| [r, g, b].map(|v| Arg::I(v.to_bits()));
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        let at = [FACES, VERTICES].into_iter().zip([&words[..6], &words[6..]]);
        for (at, words) in at {
            for (i, word) in words.iter().enumerate() {
                a.mov(dword_ptr(l.at(at + 4 * i as u32)), *word)?;
            }
        }
        for (i, value) in turn.iter().enumerate() {
            a.mov(dword_ptr(l.at(MATRIX + 4 * i as u32)), value.to_bits())?;
        }
        a.mov(dword_ptr(l.at(LOCK_DESC)), 108)?;
        // 0 to 7: a white square ahead of the camera.
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(SCENE)])?;
        let mut args = vec![Arg::Val(WRAPPER), Arg::Val(SCENE)];
        args.extend([0, 0, 160, 80].map(Arg::I));
        args.push(Arg::At(PORT));
        c.com(a, l, ROOT2, 20, &args)?;
        c.com(a, l, ROOT2, 5, &[Arg::At(MESH)])?;
        let args = [Arg::I(4), Arg::I(2), Arg::I(3), Arg::At(FACES), Arg::At(ID)];
        c.com(a, l, MESH, 14, &args)?;
        let args = [Arg::I(0), Arg::I(0), Arg::I(4), Arg::At(VERTICES)];
        c.com(a, l, MESH, 15, &args)?;
        let paint = |r, g, b| [vec![Arg::I(0)], rgb(r, g, b).to_vec()].concat();
        c.com(a, l, MESH, 17, &paint(1., 1., 1.))?;
        c.com(a, l, SCENE, 18, &[Arg::Val(MESH)])?;
        c.com(a, l, SCENE, 49, &rgb(0.25, 0.5, 0.75))?;

        let mut seen = SEEN;
        let mut look = |a: &mut CodeAssembler, c: &mut Calls| {
            let args = [Arg::I(0), Arg::At(LOCK_DESC), Arg::I(1), Arg::I(0)];
            c.com(a, l, TARGET, SURF_LOCK, &args)?;
            a.mov(ecx, dword_ptr(l.at(LOCK_DESC + 0x24)))?;
            a.mov(edx, dword_ptr(l.at(LOCK_DESC + 0x10)))?;
            a.imul_3(edx, edx, 40)?;
            a.add(ecx, edx)?;
            for x in [80, 4] {
                a.movzx(eax, word_ptr(ecx + 2 * x))?;
                a.mov(dword_ptr(l.at(seen)), eax)?;
                seen += 4;
            }
            c.com(a, l, TARGET, SURF_UNLOCK, &[Arg::I(0)])
        };
        let draw = |a: &mut CodeAssembler, c: &mut Calls| {
            c.com(a, l, PORT, 12, &[])?;
            c.com(a, l, PORT, 13, &[Arg::Val(SCENE)])
        };
        // No light. Clear fills the target with the scene's background.
        draw(a, c)?;
        look(a, c)?;
        c.com(a, l, PORT, 12, &[])?;
        look(a, c)?;
        c.com(a, l, SCENE, 49, &rgb(0., 0., 0.))?;
        c.com(a, l, PORT, 13, &[Arg::Val(SCENE)])?;
        // Half of an ambient light on white, then on a color.
        let half = [vec![Arg::I(0)], rgb(0.5, 0.5, 0.5).to_vec(), vec![Arg::At(LIGHT)]].concat();
        c.com(a, l, ROOT2, 12, &half)?;
        c.com(a, l, SCENE, 12, &[Arg::Val(LIGHT)])?;
        draw(a, c)?;
        look(a, c)?;
        c.com(a, l, MESH, 17, &paint(1., 0.5, 0.25))?;
        draw(a, c)?;
        look(a, c)?;
        // SetColorRGB.
        let color = [0.75f32, 0.5, 0.25].map(|v| Arg::I(v.to_bits()));
        c.com(a, l, LIGHT, 13, &color)?;
        c.com(a, l, MESH, 17, &paint(1., 1., 1.))?;
        draw(a, c)?;
        look(a, c)?;
        // A parallel point light at the place of the mesh's frame.
        c.com(a, l, SCENE, 39, &[Arg::Val(LIGHT)])?;
        let args = [vec![Arg::I(4)], rgb(1., 1., 1.).to_vec(), vec![Arg::At(LIGHT)]].concat();
        c.com(a, l, ROOT2, 12, &args)?;
        c.com(a, l, SCENE, 12, &[Arg::Val(LIGHT)])?;
        draw(a, c)?;
        look(a, c)?;
        // A directional light 60 degrees off, on white.
        c.com(a, l, SCENE, 39, &[Arg::Val(LIGHT)])?;
        let args = [vec![Arg::I(3)], rgb(1., 1., 1.).to_vec(), vec![Arg::At(LIGHT)]].concat();
        c.com(a, l, ROOT2, 12, &args)?;
        c.com(a, l, ROOT2, 4, &[Arg::Val(SCENE), Arg::At(TURNED)])?;
        c.com(a, l, TURNED, 14, &[Arg::I(0), Arg::At(MATRIX)])?;
        c.com(a, l, TURNED, 12, &[Arg::Val(LIGHT)])?;
        draw(a, c)?;
        look(a, c)?;
        // The rectangles that ForceUpdate takes and refuses.
        for [x1, y1, x2, y2] in [[0, 0, 100, 50], [100, 50, 0, 0], [0, 0, 1000, 1000]] {
            c.com(a, l, PORT, 23, &[x1, y1, x2, y2].map(Arg::I))?;
        }
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_render", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    let (forced, calls) = r.split_last_chunk::<3>().map(|(a, b)| (b, a)).unwrap();
    assert!(calls.iter().all(|&r| r == 0), "{r:X?}");
    assert_eq!(forced, &[0, 0x8876_0316, 0x8876_0316]);
    let seen: Vec<u32> = (0..14).map(|i| peek(&cpu, base + SEEN + 4 * i)).collect();
    // The software device rounds a color to 565 where the Voodoo3 of the
    // logs cuts it: 3bf7 and c408 there are 43f7 and bc08 here.
    let expected = [
        0, 0x43f7, 0x43f7, 0x43f7, 0x8410, 0, 0x8204, 0, 0xbc08, 0, 0, 0, 0x8410, 0,
    ];
    assert_eq!(seen, expected, "{seen:X?}");
}

// Windows 98 SE, camera-win98se.txt and scene-win98se.txt in
// fixtures/probe-d3drm-scene. A viewport sees its camera where the frame
// was before its last change, until something works the frame's place
// out again.
#[test]
fn retained_viewport_projects_points_like_windows() {
    const CAMERA: u32 = 0x54;
    const PORT: u32 = 0x58;
    const POINT: u32 = 0x700;
    const PIXEL: u32 = 0x70c;
    const MATRIX: u32 = 0x71c;
    const READ: u32 = 0xa00;
    let shift = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., -5., 1.];
    let words = [1f32, 2., 10., 100., 50., 0.5, 2.].into_iter().chain(shift);
    let (exe, base) = retained_program(|a, l, c| {
        for (i, word) in words.enumerate() {
            a.mov(dword_ptr(l.at(POINT + 4 * i as u32)), word.to_bits())?;
        }
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(CAMERA)])?;
        let args = [
            Arg::Val(WRAPPER),
            Arg::Val(CAMERA),
            Arg::I(0),
            Arg::I(0),
            Arg::I(160),
            Arg::I(80),
            Arg::At(PORT),
        ];
        c.com(a, l, ROOT2, 20, &args)?;
        let mut read = READ;
        let mut both = |a: &mut CodeAssembler, c: &mut Calls| {
            c.com(a, l, PORT, 20, &[Arg::At(read), Arg::At(POINT)])?;
            c.com(a, l, PORT, 21, &[Arg::At(read + 16), Arg::At(PIXEL)])?;
            read += 32;
            Ok::<_, IcedError>(())
        };
        both(a, c)?;
        // The projections: orthographic, then the right-handed two.
        for projection in [1, 2, 3, 0] {
            c.com(a, l, PORT, 19, &[Arg::I(projection)])?;
            both(a, c)?;
        }
        c.com(a, l, CAMERA, 14, &[Arg::I(0), Arg::At(MATRIX)])?;
        both(a, c)?;
        c.com(a, l, CAMERA, 29, &[Arg::At(READ + 0x200)])?;
        both(a, c)?;
        c.com(a, l, PORT, 18, &[Arg::I(0)])?;
        // There is no type 4.
        c.com(a, l, PORT, 19, &[Arg::I(4)])?;
        both(a, c)
    });
    let mut cpu = machine("retained_projection", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, 36)[10..];
    assert_eq!(r.iter().filter(|&&r| r != 0).collect::<Vec<_>>(), [&0x8876_030d], "{r:X?}");
    let read = |i: u32| -> [f32; 7] {
        std::array::from_fn(|k| f32::from_bits(peek(&cpu, base + READ + 32 * i + 4 * k as u32)))
    };
    // The log's projections, on this target: 160 by 80, front 1, back
    // 100, field 0.5.
    let z = 100. * 9. / 99.;
    let far = 100. / (100. - 0.25 * 99.);
    let near = 1. + 0.25 * 99.;
    let [x, y] = [(50. - 80.) / 160., (40. - 25.) / 160.];
    let left = [960., 80., z, 10., x * far, y * far, far];
    let expected = [
        left,
        [240., -280., 1. / 11., 1., x, y, near],
        [640., 80., z, 10., -x * far, y * far, far],
        [-80., -280., 1. / 11., 1., -x, y, near],
        left,
        left,
        [1360., 280., 100. * 14. / 99., 15., x * far, y * far, far - 5.],
    ];
    for (i, want) in expected.iter().enumerate() {
        for (got, want) in read(i as u32).iter().zip(want) {
            assert!((got - want).abs() <= 1e-5 * want.abs().max(1.), "{i}: {:?}", read(i as u32));
        }
    }
    // Without a projection, the way back only divides by w and adds the
    // camera's place.
    let odd = read(7);
    assert!(odd[..3].iter().all(|v| v.is_nan()), "{odd:?}");
    assert_eq!(odd[3..], [1., 50., 25., -4.75]);
}

/// Where `retained_scene` puts its objects: the scene, the viewport, a mesh
/// that is a square 10 away, and a frame 5 behind the camera for lights.
const RM_SCENE: u32 = 0x54;
const RM_PORT: u32 = 0x58;
const RM_MESH: u32 = 0x5c;
const RM_LAMP: u32 = 0x60;
const RM_VERTICES: u32 = 0x718;

/// The scene of fixtures/probe-d3drm-objects' shine.c, for the wrapper's
/// target of 160 by 80.
fn retained_scene(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    const ID: u32 = 0x64;
    const FACES: u32 = 0x700;
    const PLACE: u32 = 0x7b0;
    let mut words = vec![0u32, 1, 2, 0, 2, 3];
    for (x, y) in [(-1f32, 1f32), (1., 1.), (1., -1.), (-1., -1.)] {
        words.extend([x, y, 10., 0., 0., -1., 0., 0.].map(f32::to_bits));
        words.push(0);
    }
    for (i, word) in words.iter().enumerate() {
        a.mov(dword_ptr(l.at(FACES + 4 * i as u32)), *word)?;
    }
    for (i, value) in [(0, 1f32), (5, 1.), (10, 1.), (15, 1.), (14, -5.)] {
        a.mov(dword_ptr(l.at(PLACE + 4 * i)), value.to_bits())?;
    }
    a.mov(dword_ptr(l.at(LOCK_DESC)), 108)?;
    c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(RM_SCENE)])?;
    c.com(a, l, ROOT2, 4, &[Arg::Val(RM_SCENE), Arg::At(RM_LAMP)])?;
    c.com(a, l, RM_LAMP, 14, &[Arg::I(0), Arg::At(PLACE)])?;
    let mut args = vec![Arg::Val(WRAPPER), Arg::Val(RM_SCENE)];
    args.extend([0, 0, 160, 80].map(Arg::I));
    args.push(Arg::At(RM_PORT));
    c.com(a, l, ROOT2, 20, &args)?;
    c.com(a, l, ROOT2, 5, &[Arg::At(RM_MESH)])?;
    let args = [Arg::I(4), Arg::I(2), Arg::I(3), Arg::At(FACES), Arg::At(ID)];
    c.com(a, l, RM_MESH, 14, &args)?;
    let args = [Arg::I(0), Arg::I(0), Arg::I(4), Arg::At(RM_VERTICES)];
    c.com(a, l, RM_MESH, 15, &args)?;
    c.com(a, l, RM_SCENE, 18, &[Arg::Val(RM_MESH)])
}

/// Draw the scene and keep the middle pixel at `seen`.
fn retained_look(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    seen: u32,
) -> Result<(), IcedError> {
    retained_part(a, l, c, RM_SCENE, seen)
}

/// The same with only a part of the scene.
fn retained_part(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    top: u32,
    seen: u32,
) -> Result<(), IcedError> {
    c.com(a, l, RM_PORT, 12, &[])?;
    c.com(a, l, RM_PORT, 13, &[Arg::Val(top)])?;
    let args = [Arg::I(0), Arg::At(LOCK_DESC), Arg::I(1), Arg::I(0)];
    c.com(a, l, TARGET, SURF_LOCK, &args)?;
    a.mov(ecx, dword_ptr(l.at(LOCK_DESC + 0x24)))?;
    a.mov(edx, dword_ptr(l.at(LOCK_DESC + 0x10)))?;
    a.imul_3(edx, edx, 40)?;
    a.add(ecx, edx)?;
    a.movzx(eax, word_ptr(ecx + 160))?;
    a.mov(dword_ptr(l.at(seen)), eax)?;
    c.com(a, l, TARGET, SURF_UNLOCK, &[Arg::I(0)])
}

/// Add a white light of a D3DRMLIGHTTYPE to the frame for lights.
fn retained_lamp(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    kind: u32,
) -> Result<(), IcedError> {
    const LIGHT: u32 = 0x68;
    let one = Arg::I(1f32.to_bits());
    let args = [Arg::I(kind), one, one, one, Arg::At(LIGHT)];
    c.com(a, l, ROOT2, 12, &args)?;
    c.com(a, l, RM_LAMP, 12, &[Arg::Val(LIGHT)])
}

/// Windows 98 SE, fixtures/probe-d3drm-user: Render and Tick call the
/// function of each of the program's own visuals, in the order that the
/// frame has them, first to ask whether it can be seen and then to draw it.
/// The function gets the program's viewport. One that says no isn't called
/// again, and the mesh between them is drawn all the same.
#[test]
fn retained_user_visuals_are_called_in_turn_like_windows() {
    const FIRST: u32 = 0x70;
    const SECOND: u32 = 0x74;
    const NONE: u32 = 0x78;
    const IMMEDIATE: u32 = 0x7c;
    const COUNT: u32 = 0x80;
    const SEEN: u32 = 0x84;
    const FUNCTION: u32 = 0x88;
    const VIEWPORT: u32 = 0xa00;
    const LOG: u32 = 0xb00;
    const BAD_VALUE: u32 = 0x8876_0316;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        // int function(visual, arg, reason, device, viewport), in cdecl.
        let mut after = a.create_label();
        let mut no = a.create_label();
        // The call leaves the function's address on the stack.
        a.call(after)?;
        a.mov(ecx, dword_ptr(l.at(COUNT)))?;
        a.mov(edx, dword_ptr(esp + 8))?;
        a.shl(edx, 8)?;
        a.or(edx, dword_ptr(esp + 12))?;
        a.shl(edx, 1)?;
        a.mov(eax, dword_ptr(esp + 20))?;
        a.cmp(eax, dword_ptr(l.at(RM_PORT)))?;
        a.sete(al)?;
        a.movzx(eax, al)?;
        a.or(edx, eax)?;
        a.mov(dword_ptr(ecx * 4 + l.at(LOG)), edx)?;
        a.inc(dword_ptr(l.at(COUNT)))?;
        a.xor(eax, eax)?;
        a.cmp(dword_ptr(esp + 12), 0)?;
        a.jne(no)?;
        // The second one can't be seen.
        a.cmp(dword_ptr(esp + 8), 1)?;
        a.jne(no)?;
        a.inc(eax)?;
        a.set_label(&mut no)?;
        a.ret()?;
        a.set_label(&mut after)?;
        a.pop(esi)?;
        a.mov(dword_ptr(l.at(FUNCTION)), esi)?;

        retained_scene(a, l, c)?;
        c.com(a, l, RM_SCENE, 41, &[Arg::Val(RM_MESH)])?;
        let make = |a: &mut CodeAssembler, c: &mut Calls, arg, out| {
            let args = [Arg::Val(FUNCTION), Arg::I(arg), Arg::At(out)];
            c.com(a, l, ROOT2, 22, &args)
        };
        make(a, c, 1, FIRST)?;
        make(a, c, 2, SECOND)?;
        c.com(a, l, ROOT2, 22, &[Arg::I(0), Arg::I(0), Arg::At(NONE)])?;
        for visual in [FIRST, RM_MESH, SECOND] {
            c.com(a, l, RM_SCENE, 18, &[Arg::Val(visual)])?;
        }
        retained_lamp(a, l, c, 0)?;
        retained_look(a, l, c, SEEN)?;
        c.com(a, l, ROOT2, 34, &[Arg::I(1f32.to_bits())])?;
        c.com(a, l, RM_PORT, 38, &[Arg::At(IMMEDIATE)])?;
        // IDirect3DViewport::GetViewport.
        a.mov(dword_ptr(l.at(VIEWPORT)), 44)?;
        c.com(a, l, IMMEDIATE, 4, &[Arg::At(VIEWPORT)])?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_user_visuals", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    let failed: Vec<u32> = r.iter().copied().filter(|&r| r != 0).collect();
    assert_eq!(failed, [BAD_VALUE], "{r:X?}");
    assert_eq!(peek(&cpu, base + NONE), 0);
    // Argument, reason and whether the viewport is the program's.
    let read = |at: u32, count: u32| -> Vec<u32> {
        (0..count).map(|i| peek(&cpu, base + at + 4 * i)).collect()
    };
    let calls = read(LOG, peek(&cpu, base + COUNT));
    let once = [0x201, 0x203, 0x401];
    assert_eq!(calls, [once, once].concat(), "{calls:X?}");
    assert_eq!(peek(&cpu, base + SEEN), 0xffff);
    let area = read(VIEWPORT, 11);
    let floats = [80f32, 80., 1., 0.5, 0., 1.].map(f32::to_bits);
    let expected = [&[44, 0, 0, 160, 80][..], &floats].concat();
    assert_eq!(area, expected, "{area:X?}");
}

/// Windows 98 SE, lit-win98se.txt in fixtures/probe-d3drm-user: a Render
/// gives the device the sum of the scene's ambient lights as its ambient
/// light state, with the brightness as the alpha, and the viewport the
/// other lights, for what the program draws itself. Lights that are gone
/// from the scene are gone from there with the next Render. A light's
/// direction is as long as its frame's scale makes it (after-win98se.txt).
#[test]
fn retained_renders_leave_the_lights_like_windows() {
    const DEVICE: u32 = 0x70;
    const IMMEDIATE: u32 = 0x74;
    const FOUND: u32 = 0x78;
    const LIGHT: u32 = 0x7c;
    const SEEN: u32 = 0x80;
    const AMBIENT: u32 = 0x84;
    const LAST: u32 = 0x88;
    const DATA: u32 = 0xa00;
    const NO_LIGHT: u32 = 0x8007_0057;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        c.com(a, l, WRAPPER, 38, &[Arg::At(DEVICE)])?;
        c.com(a, l, RM_PORT, 38, &[Arg::At(IMMEDIATE)])?;
        // Two ambient lights and then a directional one.
        for (kind, color) in [(0, [0.7f32, 0.2, 0.]), (0, [0.5, 0.3, 0.1]), (3, [0.5, 0.75, 1.])] {
            let [r, g, b] = color.map(|v| Arg::I(v.to_bits()));
            c.com(a, l, ROOT2, 12, &[Arg::I(kind), r, g, b, Arg::At(LIGHT)])?;
            c.com(a, l, RM_LAMP, 12, &[Arg::Val(LIGHT)])?;
        }
        // The light's frame twice as large, in its own axes.
        let two = Arg::I(2f32.to_bits());
        c.com(a, l, RM_LAMP, 16, &[Arg::I(1), two, two, two])?;
        let head = [Arg::I(0), Arg::At(FOUND), Arg::I(2)];
        let state = |out| [Arg::I(2), Arg::At(out)];
        retained_look(a, l, c, SEEN)?;
        c.com(a, l, DEVICE, 24, &state(AMBIENT))?;
        c.com(a, l, IMMEDIATE, 15, &head)?;
        a.mov(dword_ptr(l.at(DATA)), 76)?;
        c.com(a, l, FOUND, 5, &[Arg::At(DATA)])?;
        c.com(a, l, IMMEDIATE, 15, &[Arg::Val(FOUND), Arg::At(LAST), Arg::I(1)])?;
        c.com(a, l, RM_LAMP, 39, &[Arg::Val(LIGHT)])?;
        retained_look(a, l, c, SEEN)?;
        c.com(a, l, IMMEDIATE, 15, &head)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_left_lights", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    let failed: Vec<u32> = r.iter().copied().filter(|&r| r != 0).collect();
    assert_eq!(failed, [NO_LIGHT; 2], "{r:X?}");
    assert_eq!(peek(&cpu, base + AMBIENT), 0xaaff_8019);
    let data: Vec<u32> = (1..19).map(|i| peek(&cpu, base + DATA + 4 * i)).collect();
    let floats = [
        0.5f32, 0.75, 1., 1., 0., 0., -5., 0., 0., 2., 256., 0., 1., 0., 0., 0.4, 0.5,
    ];
    let expected = [&[3][..], &floats.map(f32::to_bits)].concat();
    assert_eq!(data, expected, "{data:X?}");
}

/// Windows 98 SE, more-win98se.txt in fixtures/probe-d3drm-device:
/// GetTrianglesDrawn counts what the program draws on the immediate mode
/// device too, a strip of five vertices as three triangles.
#[test]
fn retained_devices_count_the_programs_own_triangles_like_windows() {
    const DEVICE: u32 = 0x70;
    const IMMEDIATE: u32 = 0x74;
    const VIEWPORT2: u32 = 0x78;
    const SEEN: u32 = 0x7c;
    const DATA: u32 = 0xa00;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        let iid = [0x9328_1500u32, 0x11d0_8cf8, 0xa000_ab89, 0x2941_05c9];
        for (i, word) in iid.into_iter().enumerate() {
            a.mov(dword_ptr(l.at(DATA + 4 * i as u32)), word)?;
        }
        retained_scene(a, l, c)?;
        retained_look(a, l, c, SEEN)?;
        c.com(a, l, WRAPPER, 38, &[Arg::At(DEVICE)])?;
        c.com(a, l, RM_PORT, 38, &[Arg::At(IMMEDIATE)])?;
        let query = [Arg::At(DATA), Arg::At(VIEWPORT2)];
        c.com(a, l, IMMEDIATE, QUERY_INTERFACE, &query)?;
        c.com(a, l, DEVICE, 13, &[Arg::Val(VIEWPORT2)])?;
        c.com(a, l, WRAPPER, 28, &[])?;
        c.com(a, l, DEVICE, 10, &[])?;
        // DrawPrimitive of a strip of D3DTLVERTEX.
        let strip = [Arg::I(5), Arg::I(3), Arg::At(DATA + 16), Arg::I(5), Arg::I(0)];
        c.com(a, l, DEVICE, 29, &strip)?;
        c.com(a, l, DEVICE, 11, &[])?;
        c.com(a, l, WRAPPER, 28, &[])?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_own_triangles", exe);
    run_until_done(&mut cpu, base);
    let r = results(&cpu, base, count);
    let [before, begun, drawn, ended, after] = r[r.len() - 5..] else {
        panic!("{r:X?}");
    };
    assert_eq!([begun, drawn, ended], [0; 3], "{r:X?}");
    assert!(before > 0, "{r:X?}");
    assert_eq!(after, before + 3, "{r:X?}");
}

/// Windows 98 SE, faces-win98se.txt in fixtures/probe-d3drm-builder: a face
/// that is in a mesh builder can't be added again (88760310), its corners
/// have the numbers of the builder's points, and a color that it gets then
/// is the one it is drawn with, also after the program gave it up.
#[test]
fn retained_faces_live_in_their_builder_like_windows() {
    const FACE: u32 = 0x70;
    const BUILDER: u32 = 0x74;
    const SEEN: u32 = 0x78;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        c.com(a, l, RM_SCENE, 41, &[Arg::Val(RM_MESH)])?;
        c.com(a, l, ROOT2, 6, &[Arg::At(BUILDER)])?;
        c.com(a, l, ROOT2, 7, &[Arg::At(FACE)])?;
        for corner in [[-1f32, -1., 10.], [0., 1., 10.], [1., -1., 10.]] {
            c.com(a, l, FACE, 11, &corner.map(|v| Arg::I(v.to_bits())))?;
        }
        c.com(a, l, FACE, 13, &[1f32, 0., 0.].map(|v| Arg::I(v.to_bits())))?;
        c.com(a, l, BUILDER, 22, &[Arg::Val(FACE)])?;
        c.com(a, l, BUILDER, 22, &[Arg::Val(FACE)])?;
        c.com(a, l, BUILDER, 45, &[])?;
        c.com(a, l, FACE, 27, &[Arg::I(2)])?;
        c.com(a, l, FACE, 14, &[Arg::I(0xffff_ffff)])?;
        c.com(a, l, FACE, 2, &[])?;
        c.com(a, l, RM_SCENE, 18, &[Arg::Val(BUILDER)])?;
        retained_lamp(a, l, c, 0)?;
        retained_look(a, l, c, SEEN)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_faces", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    let other: Vec<u32> = r.iter().copied().filter(|&r| r != 0).collect();
    assert_eq!(other, [0x8876_0310, 1, 2], "{r:X?}");
    assert_eq!(peek(&cpu, base + SEEN), 0xffff);
}

/// A light that the program puts into GetDirect3DViewport's viewport stays
/// as it is when the scene is rendered again, also one that a Render had put
/// there and the program took out. The logs of fixtures/probe-d3drm-user
/// have no such light.
#[test]
fn retained_renders_leave_the_programs_own_lights_alone() {
    const IMMEDIATE: u32 = 0x74;
    const FOUND: u32 = 0x78;
    const LAST: u32 = 0x7c;
    const SEEN: u32 = 0x80;
    const DATA: u32 = 0xa00;
    const RED: u32 = DATA + 8;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        c.com(a, l, RM_PORT, 38, &[Arg::At(IMMEDIATE)])?;
        retained_lamp(a, l, c, 3)?;
        retained_look(a, l, c, SEEN)?;
        c.com(a, l, IMMEDIATE, 15, &[Arg::I(0), Arg::At(FOUND), Arg::I(2)])?;
        a.mov(dword_ptr(l.at(DATA)), 76)?;
        c.com(a, l, FOUND, 5, &[Arg::At(DATA)])?;
        c.com(a, l, IMMEDIATE, 14, &[Arg::Val(FOUND)])?;
        a.mov(dword_ptr(l.at(RED)), 0)?;
        c.com(a, l, FOUND, 4, &[Arg::At(DATA)])?;
        c.com(a, l, IMMEDIATE, 13, &[Arg::Val(FOUND)])?;
        retained_look(a, l, c, SEEN)?;
        // The scene's light is in front of it.
        c.com(a, l, IMMEDIATE, 15, &[Arg::I(0), Arg::At(LAST), Arg::I(4)])?;
        c.com(a, l, FOUND, 5, &[Arg::At(DATA)])?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_own_lights", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    assert_eq!(peek(&cpu, base + LAST), peek(&cpu, base + FOUND));
    assert_eq!(peek(&cpu, base + RED), 0);
}

/// Windows 98 SE, names-win98se.txt in fixtures/probe-d3drm-objects: every
/// object keeps a copy of the name that the program gives it, and GetName
/// counts its 0. Without a name the size is 0. Agile Warrior F-111X names
/// each frame that it makes.
#[test]
fn retained_objects_keep_their_names_like_windows() {
    const NAME: u32 = 0x70;
    const SIZE: u32 = 0x78;
    const GIVEN: u32 = 0x80;
    const LEFT: u32 = 0x90;
    const INVALID: u32 = 0x8007_0057;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        a.mov(dword_ptr(l.at(NAME)), i32::from_le_bytes(*b"SER1"))?;
        for object in [RM_SCENE, WRAPPER, RM_PORT, RM_LAMP, RM_MESH] {
            a.mov(dword_ptr(l.at(SIZE)), 16)?;
            c.com(a, l, object, 9, &[Arg::At(SIZE), Arg::At(GIVEN)])?;
            c.com(a, l, object, 8, &[Arg::At(NAME)])?;
        }
        // The copy stays when the program's text changes.
        a.mov(dword_ptr(l.at(NAME)), 0)?;
        a.mov(eax, dword_ptr(l.at(SIZE)))?;
        a.mov(dword_ptr(l.at(LEFT)), eax)?;
        a.mov(dword_ptr(l.at(SIZE)), 4)?;
        c.com(a, l, RM_SCENE, 9, &[Arg::At(SIZE), Arg::At(GIVEN)])?;
        a.mov(dword_ptr(l.at(SIZE)), 5)?;
        c.com(a, l, RM_LAMP, 9, &[Arg::At(SIZE), Arg::At(GIVEN)])?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_names", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    let failed: Vec<u32> = r.iter().copied().filter(|&r| r != 0).collect();
    assert_eq!(failed, [INVALID], "{r:X?}");
    assert_eq!(peek(&cpu, base + LEFT), 0);
    assert_eq!(peek(&cpu, base + SIZE), 5);
    assert_eq!(peek(&cpu, base + GIVEN).to_le_bytes(), *b"SER1");
    assert_eq!(peek(&cpu, base + GIVEN + 4) & 0xff, 0);
}

/// Windows 98 SE, facelist-win98se.txt in fixtures/probe-d3drm-builder: a
/// face that a builder made can't be added again, and stays there when the
/// program gives it up. GetFaces lists it, and a color that it gets through
/// the list is the one it is drawn with, as Agile Warrior F-111X colors its
/// planes. The device counts its triangle (triangles-win98se.txt in
/// fixtures/probe-d3drm-device).
#[test]
fn retained_builders_make_and_list_their_faces_like_windows() {
    const FACE: u32 = 0x70;
    const BUILDER: u32 = 0x74;
    const SEEN: u32 = 0x78;
    const LIST: u32 = 0x7c;
    const NONE: u32 = 0x80;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        c.com(a, l, RM_SCENE, 41, &[Arg::Val(RM_MESH)])?;
        c.com(a, l, ROOT2, 6, &[Arg::At(BUILDER)])?;
        c.com(a, l, BUILDER, 24, &[Arg::I(3), Arg::I(3), Arg::I(1)])?;
        c.com(a, l, BUILDER, 42, &[Arg::At(FACE)])?;
        for corner in [[-1f32, -1., 10.], [0., 1., 10.], [1., -1., 10.]] {
            c.com(a, l, FACE, 11, &corner.map(|v| Arg::I(v.to_bits())))?;
        }
        c.com(a, l, BUILDER, 22, &[Arg::Val(FACE)])?;
        c.com(a, l, FACE, 2, &[])?;
        c.com(a, l, BUILDER, 37, &[Arg::At(LIST)])?;
        c.com(a, l, LIST, 3, &[])?;
        c.com(a, l, LIST, 4, &[Arg::I(1), Arg::At(NONE)])?;
        c.com(a, l, LIST, 4, &[Arg::I(0), Arg::At(FACE)])?;
        c.com(a, l, FACE, 14, &[Arg::I(0xffff_0000)])?;
        // The list has a reference of it too.
        c.com(a, l, FACE, 2, &[])?;
        c.com(a, l, LIST, 2, &[])?;
        c.com(a, l, RM_SCENE, 18, &[Arg::Val(BUILDER)])?;
        retained_lamp(a, l, c, 0)?;
        retained_look(a, l, c, SEEN)?;
        c.com(a, l, WRAPPER, 28, &[])?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_face_list", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    let other: Vec<u32> = r.iter().copied().filter(|&r| r != 0).collect();
    assert_eq!(other, [0x8876_0310, 1, 0x8876_0316, 1, 1], "{r:X?}");
    assert_eq!(peek(&cpu, base + NONE), 0);
    assert_eq!(peek(&cpu, base + SEEN), 0xf800);
}

/// Windows 98 SE, facelist-win98se.txt in fixtures/probe-d3drm-builder ("the
/// new ones"): AddFaces gives an array of the faces that it adds alone, with
/// one reference of each.
#[test]
fn retained_builders_list_the_faces_they_add_like_windows() {
    const FACE: u32 = 0x70;
    const BUILDER: u32 = 0x74;
    const LIST: u32 = 0x78;
    const DATA: u32 = 0xa00;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        let points = [[0f32, 0., 0.], [0., 2., 0.], [2., 2., 0.], [2., 0., 0.]];
        let faces = [3, 0, 1, 2, 4, 0, 1, 2, 3, 0];
        let words = points.iter().flatten().map(|v| v.to_bits()).chain(faces);
        for (i, word) in words.enumerate() {
            a.mov(dword_ptr(l.at(DATA + 4 * i as u32)), word)?;
        }
        c.com(a, l, ROOT2, 6, &[Arg::At(BUILDER)])?;
        c.com(a, l, BUILDER, 42, &[Arg::At(FACE)])?;
        let [points, faces] = [DATA, DATA + 48].map(Arg::At);
        let none = Arg::I(0);
        let args = [Arg::I(4), points, none, none, faces, Arg::At(LIST)];
        c.com(a, l, BUILDER, 23, &args)?;
        c.com(a, l, BUILDER, 45, &[])?;
        c.com(a, l, LIST, 3, &[])?;
        c.com(a, l, LIST, 4, &[Arg::I(1), Arg::At(FACE)])?;
        c.com(a, l, FACE, 26, &[])?;
        c.com(a, l, FACE, 2, &[])?;
        c.com(a, l, LIST, 2, &[])?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_added_faces", exe);
    run_until_done(&mut cpu, base);
    let r = results(&cpu, base, count);
    let (made, listed) = r[r.len() - 9..].split_at(3);
    assert_eq!(made, [0, 0, 0], "{r:X?}");
    // The faces there are, those in the list, GetElement, the corners of the
    // second one, and what is left of it and of the list.
    assert_eq!(listed, [3, 2, 0, 4, 1, 0], "{r:X?}");
}

/// Windows 98 SE, outside-win98se.txt in fixtures/probe-d3drm-builder:
/// AddFaces of a builder that IDirect3DRM2 made takes a normal that isn't
/// there, and one that IDirect3DRM3 made refuses it. The first mission of
/// Agile Warrior F-111X has two such faces, and ended with "Cannot create
/// faces for mesh". The second one still does after Empty
/// (short-win98se.txt), and its failure leaves a null for the array
/// (faults-win98se.txt).
#[test]
fn retained_faces_take_a_missing_normal_like_windows() {
    const BUILDER: u32 = 0x70;
    const ROOT3: u32 = 0x74;
    const BUILDER3: u32 = 0x78;
    const SEEN: u32 = 0x7c;
    const ARRAY: u32 = 0x80;
    const OTHER: u32 = 0x84;
    const ADD_BUILDER: u32 = 20;
    const LIST: u32 = 0xa00;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        // The points, two normals that face the lamp, the faces, and
        // IID_IDirect3DRM3.
        let corners = [[-1f32, -1., 10.], [0., 1., 10.], [1., -1., 10.]];
        let normals = [[0f32, 0., -1.]; 2];
        let floats = corners.iter().chain(&normals).flatten().map(|v| v.to_bits());
        let faces = [3, 0, 0, 1, 1, 2, 2, 0];
        let iid = [0x4516_ec83, 0x11d0_8f20, 0x0000_6d9b, 0xc31b_78c0];
        let words: Vec<u32> = floats.chain(faces).chain(iid).collect();
        for (i, word) in words.iter().enumerate() {
            a.mov(dword_ptr(l.at(LIST + 4 * i as u32)), *word)?;
        }
        let place = |word: u32| Arg::At(LIST + 4 * word);
        let faces = [Arg::I(3), place(0), Arg::I(2), place(9), place(15), Arg::I(0)];
        c.com(a, l, ROOT2, QUERY_INTERFACE, &[place(23), Arg::At(ROOT3)])?;
        c.com(a, l, ROOT3, 6, &[Arg::At(BUILDER3)])?;
        c.com(a, l, BUILDER3, 23, &faces)?;
        c.com(a, l, BUILDER3, 55, &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(ARRAY)), 0x55)?;
        let listed = [&faces[..5], &[Arg::At(ARRAY)]].concat();
        c.com(a, l, BUILDER3, 23, &listed)?;
        c.com(a, l, ROOT2, 6, &[Arg::At(BUILDER)])?;
        c.com(a, l, BUILDER, 23, &faces)?;
        // Another builder refuses it, and the scene shows the first.
        c.com(a, l, ROOT2, 6, &[Arg::At(OTHER)])?;
        c.com(a, l, OTHER, ADD_BUILDER, &[Arg::Val(BUILDER)])?;
        c.com(a, l, RM_SCENE, 41, &[Arg::Val(RM_MESH)])?;
        c.com(a, l, RM_SCENE, 18, &[Arg::Val(BUILDER)])?;
        retained_lamp(a, l, c, 0)?;
        retained_look(a, l, c, SEEN)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_missing_normal", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    let other: Vec<u32> = r.iter().copied().filter(|&r| r != 0).collect();
    assert_eq!(other, [0x8876_0316; 3], "{r:X?}");
    assert_eq!(peek(&cpu, base + ARRAY), 0);
    // Something of the face is there.
    assert_ne!(peek(&cpu, base + SEEN) & 0xffff, 0);
}

/// Windows 98 SE, short-win98se.txt in fixtures/probe-d3drm-builder:
/// GetVertices fails at the first list that is too short, here the normals.
/// It has written the points then, and leaves the count as it was.
#[test]
fn retained_builders_fail_at_a_short_list_like_windows() {
    const BUILDER: u32 = 0x70;
    const COUNTS: u32 = 0x74;
    const LIST: u32 = 0xa00;
    const POINTS: u32 = 0xb00;
    const NORMALS: u32 = 0xb40;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        let corners = [[1f32, 0., 0.], [0., 1., 0.], [1., 1., 0.]];
        let normals = [[0f32, 0., -1.]; 2];
        let floats = corners.iter().chain(&normals).flatten().map(|v| v.to_bits());
        let words: Vec<u32> = floats.chain([3, 0, 0, 1, 1, 2, 1, 0]).collect();
        for (i, word) in words.iter().enumerate() {
            a.mov(dword_ptr(l.at(LIST + 4 * i as u32)), *word)?;
        }
        for (i, room) in [3, 1, 8].into_iter().enumerate() {
            a.mov(dword_ptr(l.at(COUNTS + 4 * i as u32)), room)?;
        }
        let place = |word: u32| Arg::At(LIST + 4 * word);
        let faces = [Arg::I(3), place(0), Arg::I(2), place(9), place(15), Arg::I(0)];
        c.com(a, l, ROOT2, 6, &[Arg::At(BUILDER)])?;
        c.com(a, l, BUILDER, 23, &faces)?;
        let [points, normals, data] = [0, 4, 8].map(|i| Arg::At(COUNTS + i));
        let lists = [points, Arg::At(POINTS), normals, Arg::At(NORMALS), data, Arg::I(0)];
        c.com(a, l, BUILDER, 38, &lists)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_short_list", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    let other: Vec<u32> = r.iter().copied().filter(|&r| r != 0).collect();
    assert_eq!(other, [0x8876_0316], "{r:X?}");
    assert_eq!([0, 4, 8].map(|i| peek(&cpu, base + COUNTS + i)), [3, 1, 8]);
    assert_eq!(peek(&cpu, base + POINTS), 1f32.to_bits());
    assert_eq!(peek(&cpu, base + NORMALS + 8), 0);
}

/// Windows 98 SE, onsurface-win98se.txt in fixtures/probe-d3drm-device:
/// CreateDeviceFromSurface gives a surface without a depth buffer one, which
/// stays there when the device goes, and the device calls the functions for
/// its end, the last one added first. Agile Warrior F-111X makes its full
/// screen device so.
#[test]
fn retained_devices_on_a_surface_like_windows() {
    const MADE: u32 = 0x70;
    const FUNCTION: u32 = 0x74;
    const COUNT: u32 = 0x78;
    const CAPS: u32 = 0x7c;
    const DEPTH: u32 = 0x80;
    const LOG: u32 = 0xa00;
    const DDSCAPS_ZBUFFER: i32 = 0x2_0000;
    const NOT_FOUND: u32 = 0x8876_00ff;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        // void function(object, argument), in cdecl.
        let mut after = a.create_label();
        a.call(after)?;
        a.mov(ecx, dword_ptr(l.at(COUNT)))?;
        a.mov(edx, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(ecx * 4 + l.at(LOG)), edx)?;
        a.inc(dword_ptr(l.at(COUNT)))?;
        a.ret()?;
        a.set_label(&mut after)?;
        a.pop(dword_ptr(l.at(FUNCTION)))?;
        a.mov(dword_ptr(l.at(CAPS)), DDSCAPS_ZBUFFER)?;

        c.com(a, l, TARGET, 12, &[Arg::At(CAPS), Arg::At(DEPTH)])?;
        let place = [Arg::At(CARD_GUID), Arg::Val(DD), Arg::Val(TARGET), Arg::At(MADE)];
        c.com(a, l, ROOT2, 15, &place)?;
        for argument in [1, 2, 3] {
            c.com(a, l, MADE, 4, &[Arg::Val(FUNCTION), Arg::I(argument)])?;
        }
        c.com(a, l, MADE, 5, &[Arg::Val(FUNCTION), Arg::I(2)])?;
        c.com(a, l, MADE, 27, &[])?;
        c.com(a, l, MADE, 26, &[])?;
        c.com(a, l, MADE, 2, &[])?;
        c.com(a, l, TARGET, 12, &[Arg::At(CAPS), Arg::At(DEPTH)])?;
        let nowhere = [Arg::At(CARD_GUID), Arg::Val(DD), Arg::I(0), Arg::At(MADE)];
        c.com(a, l, ROOT2, 15, &nowhere)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_on_surface", exe);
    run_until_done(&mut cpu, base);
    let r = results(&cpu, base, count);
    let r = &r[r.len() - 11..];
    assert_eq!(r[..2], [NOT_FOUND, 0], "{r:X?}");
    assert_eq!(r[2..], [0, 0, 0, 0, 160, 80, 0, 0, 0x8876_0315][..], "{r:X?}");
    assert_eq!(peek(&cpu, base + MADE), 0);
    let calls: Vec<u32> = (0..peek(&cpu, base + COUNT))
        .map(|i| peek(&cpu, base + LOG + 4 * i))
        .collect();
    assert_eq!(calls, [3, 1]);
}

/// Windows 98 SE, upright-win98se.txt in fixtures/probe-d3drm-user:
/// IDirect3DRM leaves a bitmap's lowest line first, and IDirect3DRM2 puts
/// the top one first. Adidas Power Soccer 98 loads its stadium's boards
/// with the second, and they stood on their heads.
#[test]
fn retained_bitmaps_are_upright_with_the_second_version_like_windows() {
    const ROOT: u32 = 0x40;
    const NAME: u32 = 0x70;
    const TEXTURE: u32 = 0x78;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        for (i, part) in [*b"B.BM", *b"P\0\0\0"].into_iter().enumerate() {
            let at = l.at(NAME + 4 * i as u32);
            a.mov(dword_ptr(at), u32::from_le_bytes(part) as i32)?;
        }
        for root in [ROOT, ROOT2] {
            c.com(a, l, root, 23, &[Arg::At(NAME), Arg::At(TEXTURE)])?;
            c.com(a, l, TEXTURE, 24, &[])?;
        }
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_bitmaps", exe);
    // Four by two with 8 bits, the lowest line first.
    let mut file = b"BM".to_vec();
    for word in [0, 0, 54 + 1024, 40, 4, 2, 0x0008_0001u32] {
        file.extend(word.to_le_bytes());
    }
    file.extend([0; 24 + 1024]);
    file.extend([1, 2, 3, 4, 5, 6, 7, 8]);
    fs::write("target/test_win32_d3d/retained_bitmaps/B.BMP", file).unwrap();
    run_until_done(&mut cpu, base);
    let r = results(&cpu, base, count);
    let [loaded, first, again, second] = r[r.len() - 4..] else {
        unreachable!()
    };
    assert_eq!([loaded, again], [0, 0], "{r:X?}");
    let lines = [first, second].map(|image| {
        let pixels = peek(&cpu, image + 28);
        [peek(&cpu, pixels), peek(&cpu, pixels + 4)]
    });
    let [low, top] = [0x0403_0201, 0x0807_0605];
    assert_eq!(lines, [[low, top], [top, low]], "{lines:X?}");
}

/// Windows 98 SE, rest-win98se.txt in fixtures/probe-d3drm-user: Render
/// holds the device and the viewport while a user visual's function runs, so
/// one that gives the program's own references up gets a count of 1. Windows
/// ends in a fault after that. rust-dos draws the mesh after it. A Tick
/// without a viewport gives 0 (ticks-win98se.txt).
#[test]
fn retained_user_visuals_can_give_up_the_viewport() {
    const VISUAL: u32 = 0x70;
    const SEEN: u32 = 0x74;
    const FUNCTION: u32 = 0x78;
    const LEFT: u32 = 0x80;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        // int function(visual, arg, reason, device, viewport), in cdecl.
        let mut after = a.create_label();
        let mut yes = a.create_label();
        // The call leaves the function's address on the stack.
        a.call(after)?;
        a.cmp(dword_ptr(esp + 12), 0)?;
        a.je(yes)?;
        for (i, argument) in [20, 16].into_iter().enumerate() {
            a.mov(eax, dword_ptr(esp + argument))?;
            a.push(eax)?;
            a.mov(eax, dword_ptr(eax))?;
            a.call(dword_ptr(eax + 4 * 2))?;
            a.mov(dword_ptr(l.at(LEFT + 4 * i as u32)), eax)?;
        }
        a.set_label(&mut yes)?;
        a.mov(eax, 1)?;
        a.ret()?;
        a.set_label(&mut after)?;
        a.pop(esi)?;
        a.mov(dword_ptr(l.at(FUNCTION)), esi)?;

        retained_scene(a, l, c)?;
        c.com(a, l, RM_SCENE, 41, &[Arg::Val(RM_MESH)])?;
        let args = [Arg::Val(FUNCTION), Arg::I(1), Arg::At(VISUAL)];
        c.com(a, l, ROOT2, 22, &args)?;
        for visual in [VISUAL, RM_MESH] {
            c.com(a, l, RM_SCENE, 18, &[Arg::Val(visual)])?;
        }
        retained_lamp(a, l, c, 0)?;
        retained_look(a, l, c, SEEN)?;
        c.com(a, l, DEVICE, DEV2_BEGIN_SCENE, &[])?;
        c.com(a, l, DEVICE, DEV2_END_SCENE, &[])?;
        c.com(a, l, ROOT2, 34, &[Arg::I(1f32.to_bits())])?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_user_releases", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    assert_eq!([0, 4].map(|i| peek(&cpu, base + LEFT + i)), [1, 1]);
    assert_eq!(peek(&cpu, base + SEEN), 0xffff);
}

/// Windows 98 SE, changes-win98se.txt in fixtures/probe-d3drm-user: Render
/// goes through a frame's visuals by their number, so the mesh after one
/// that takes itself away isn't drawn in this Render, but it is in the next
/// one. A value of 1 from RENDER is no error. An error ends the Render,
/// without the meshes and visuals after it. That the Render still gives 0 is
/// rust-dos's own: Windows gives 88760311 after such a mesh.
#[test]
fn retained_user_visuals_change_the_scene_like_windows() {
    const FIRST: u32 = 0x70;
    const SECOND: u32 = 0x74;
    const ANSWER: u32 = 0x78;
    const COUNT: u32 = 0x80;
    const SEEN: u32 = 0x84;
    const FUNCTION: u32 = 0x88;
    const SEEN_NEXT: u32 = 0x8c;
    const LOG: u32 = 0xb00;
    const DELETE_VISUAL: u32 = 41;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        // int function(visual, arg, reason, device, viewport), in cdecl.
        let mut after = a.create_label();
        let mut yes = a.create_label();
        let mut second = a.create_label();
        // The call leaves the function's address on the stack.
        a.call(after)?;
        a.mov(ecx, dword_ptr(l.at(COUNT)))?;
        a.mov(edx, dword_ptr(esp + 8))?;
        a.shl(edx, 4)?;
        a.or(edx, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(ecx * 4 + l.at(LOG)), edx)?;
        a.inc(dword_ptr(l.at(COUNT)))?;
        a.cmp(dword_ptr(esp + 12), 0)?;
        a.je(yes)?;
        a.cmp(dword_ptr(esp + 8), 1)?;
        a.jne(second)?;
        // IDirect3DRMFrame::DeleteVisual(this visual).
        a.push(dword_ptr(esp + 4))?;
        a.mov(eax, dword_ptr(l.at(RM_SCENE)))?;
        a.push(eax)?;
        a.mov(eax, dword_ptr(eax))?;
        a.call(dword_ptr(eax + 4 * DELETE_VISUAL))?;
        a.set_label(&mut yes)?;
        a.mov(eax, 1)?;
        a.ret()?;
        a.set_label(&mut second)?;
        a.mov(eax, dword_ptr(l.at(ANSWER)))?;
        a.ret()?;
        a.set_label(&mut after)?;
        a.pop(esi)?;
        a.mov(dword_ptr(l.at(FUNCTION)), esi)?;

        retained_scene(a, l, c)?;
        c.com(a, l, RM_SCENE, DELETE_VISUAL, &[Arg::Val(RM_MESH)])?;
        for (arg, out) in [(1, FIRST), (2, SECOND)] {
            let args = [Arg::Val(FUNCTION), Arg::I(arg), Arg::At(out)];
            c.com(a, l, ROOT2, 22, &args)?;
        }
        for visual in [FIRST, RM_MESH, SECOND, SECOND] {
            c.com(a, l, RM_SCENE, 18, &[Arg::Val(visual)])?;
        }
        retained_lamp(a, l, c, 0)?;
        a.mov(dword_ptr(l.at(ANSWER)), 1)?;
        retained_look(a, l, c, SEEN)?;
        a.mov(dword_ptr(l.at(ANSWER)), 0x8000_4005u32)?;
        retained_look(a, l, c, SEEN_NEXT)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_user_changes", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    let calls: Vec<u32> = (0..peek(&cpu, base + COUNT))
        .map(|i| peek(&cpu, base + LOG + 4 * i))
        .collect();
    let first = [0x10, 0x11, 0x20, 0x21, 0x20, 0x21];
    assert_eq!(calls, [&first[..], &[0x20, 0x21]].concat(), "{calls:X?}");
    assert_eq!(peek(&cpu, base + SEEN), 0);
    assert_eq!(peek(&cpu, base + SEEN_NEXT), 0xffff);
}

/// A viewport still names its camera after that is gone. A Tick that took it
/// for a scene would write a matrix's address into its freed block.
#[test]
fn a_retained_tick_leaves_a_camera_released_too_often() {
    const CAMERA: u32 = 0x70;
    const PORT: u32 = 0x74;
    const BLOCK: u32 = 0x78;
    const BEFORE: u32 = 0xa00;
    const AFTER: u32 = 0xa80;
    // A frame's five interfaces, up to its references.
    const WORDS: u32 = 10;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        let copy = |a: &mut CodeAssembler, to: u32| -> Result<(), IcedError> {
            a.mov(esi, dword_ptr(l.at(BLOCK)))?;
            for i in 0..WORDS {
                a.mov(eax, dword_ptr(esi + 4 * i))?;
                a.mov(dword_ptr(l.at(to + 4 * i)), eax)?;
            }
            Ok(())
        };
        retained_scene(a, l, c)?;
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(CAMERA)])?;
        a.mov(eax, dword_ptr(l.at(CAMERA)))?;
        a.mov(dword_ptr(l.at(BLOCK)), eax)?;
        let mut args = vec![Arg::Val(WRAPPER), Arg::Val(CAMERA)];
        args.extend([0, 0, 160, 80].map(Arg::I));
        args.push(Arg::At(PORT));
        c.com(a, l, ROOT2, 20, &args)?;
        // The program's reference and the viewport's.
        c.com(a, l, CAMERA, 2, &[])?;
        c.com(a, l, CAMERA, 2, &[])?;
        copy(a, BEFORE)?;
        c.com(a, l, ROOT2, 34, &[Arg::I(0)])?;
        c.com(a, l, ROOT2, 34, &[Arg::I(0)])?;
        copy(a, AFTER)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_gone_camera", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    let n = r.len();
    assert_eq!(r[n - 4..], [1, 0, 0, 0], "{r:X?}");
    let [before, after]: [Vec<u32>; 2] = [BEFORE, AFTER]
        .map(|from| (0..WORDS).map(|i| peek(&cpu, base + from + 4 * i)).collect());
    assert_eq!(before, after);
}

/// Windows 98 SE, rest-win98se.txt in fixtures/probe-d3drm-user: a Tick
/// moves a scene that no viewport shows too.
#[test]
fn a_retained_tick_moves_every_scene_like_windows() {
    const HIDDEN: u32 = 0x70;
    const UNDER: u32 = 0x74;
    const PLACE: u32 = 0xa00;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(HIDDEN)])?;
        c.com(a, l, ROOT2, 4, &[Arg::Val(HIDDEN), Arg::At(UNDER)])?;
        let velocity = [0f32, 3., 0., 0., 0.].map(|v| Arg::I(v.to_bits()));
        c.com(a, l, UNDER, 66, &velocity)?;
        c.com(a, l, ROOT2, 34, &[Arg::I(2f32.to_bits())])?;
        c.com(a, l, UNDER, 24, &[Arg::I(0), Arg::At(PLACE)])?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_hidden_scene", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    assert_eq!(peek(&cpu, base + PLACE), 6f32.to_bits());
}

/// Windows 98 SE, rest-win98se.txt in fixtures/probe-d3drm-user, "textured":
/// the texture of the last mesh stays on the device after a Render, and
/// its handle is the value of the render state for it. A mesh without a
/// texture takes it away.
#[test]
fn a_retained_texture_stays_on_the_device_like_windows() {
    const NAME: u32 = 0x70;
    const TEXTURE: u32 = 0x78;
    const HANDLES: u32 = 0xa00;
    const SEEN: u32 = 0xa20;
    const GET_RENDER_STATE: u32 = 22;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        a.mov(dword_ptr(l.at(NAME)), i32::from_le_bytes(*b"B.PP"))?;
        a.mov(dword_ptr(l.at(NAME + 4)), i32::from_le_bytes(*b"M\0\0\0"))?;
        retained_scene(a, l, c)?;
        c.com(a, l, ROOT2, 23, &[Arg::At(NAME), Arg::At(TEXTURE)])?;
        for (i, texture) in [Arg::Val(TEXTURE), Arg::I(0)].into_iter().enumerate() {
            c.com(a, l, RM_MESH, 21, &[Arg::I(0), texture])?;
            retained_look(a, l, c, SEEN)?;
            let args = [Arg::I(1), Arg::At(HANDLES + 4 * i as u32)];
            c.com(a, l, DEVICE, GET_RENDER_STATE, &args)?;
        }
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_last_texture", exe);
    let mut file = b"P6\n8 8\n255\n".to_vec();
    file.extend([200; 192]);
    fs::write("target/test_win32_d3d/retained_last_texture/B.PPM", file).unwrap();
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    let [textured, plain] = [0, 4].map(|i| peek(&cpu, base + HANDLES + i));
    assert!(textured != 0 && plain == 0, "{textured:X} {plain:X}");
}

// Windows 98 SE, fixtures/probe-d3drm-objects/shine-win98se.txt, "diffuse
// alone": ten point lights turn a group of a tenth of white nearly white.
// They don't stop at the group's own color, as ambient ones do.
// The sum is 249 of 255, which the Voodoo3 cuts to ffdf and the software
// device here makes f7de. Lights that stopped at the group's own color
// would give 18c3.
#[test]
fn retained_lights_together_pass_the_groups_color() {
    const SEEN: u32 = 0xa00;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        c.com(a, l, RM_MESH, 16, &[Arg::I(0), Arg::I(0xff19_1919)])?;
        for _ in 0..10 {
            retained_lamp(a, l, c, 1)?;
        }
        retained_look(a, l, c, SEEN)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_lights", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    assert_eq!(peek(&cpu, base + SEEN), 0xf7de);
}

// Windows 98 SE, fixtures/probe-d3drm-objects. A black group shows a
// material's highlight alone: white under a directional light, and a 15th
// of it under a point light 15 away, and half of that with a constant
// attenuation of 2. The mesh holds the material.
#[test]
fn a_retained_material_gives_a_group_a_highlight() {
    const MATERIAL: u32 = 0x6c;
    const SAME: u32 = 0x70;
    const SEEN: u32 = 0xa00;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        c.com(a, l, RM_MESH, 16, &[Arg::I(0), Arg::I(0xff00_0000)])?;
        let power = Arg::I(10f32.to_bits());
        c.com(a, l, ROOT2, 13, &[power, Arg::At(MATERIAL)])?;
        c.com(a, l, RM_MESH, 20, &[Arg::I(0), Arg::Val(MATERIAL)])?;
        c.com(a, l, RM_MESH, 28, &[Arg::I(0), Arg::At(SAME)])?;
        retained_look(a, l, c, SEEN)?;
        retained_lamp(a, l, c, 1)?;
        retained_look(a, l, c, SEEN + 4)?;
        // SetConstantAttenuation of the point light.
        c.com(a, l, 0x68, 17, &[Arg::I(2f32.to_bits())])?;
        retained_look(a, l, c, SEEN + 20)?;
        retained_lamp(a, l, c, 3)?;
        retained_look(a, l, c, SEEN + 8)?;
        // The program's two references. The mesh keeps its own.
        c.com(a, l, MATERIAL, 2, &[])?;
        c.com(a, l, MATERIAL, 2, &[])?;
        retained_look(a, l, c, SEEN + 12)?;
        c.com(a, l, RM_MESH, 20, &[Arg::I(0), Arg::I(0)])?;
        retained_look(a, l, c, SEEN + 16)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_material", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    let other: Vec<u32> = r.iter().copied().filter(|&r| r != 0).collect();
    assert_eq!(other, [2, 1], "{r:X?}");
    assert_eq!(peek(&cpu, base + SAME), peek(&cpu, base + MATERIAL));
    let seen: Vec<u32> = (0..6).map(|i| peek(&cpu, base + SEEN + 4 * i)).collect();
    assert_eq!(seen, [0, 0x1082, 0xffff, 0xffff, 0, 0x0841], "{seen:X?}");
}

// A group that is out of the view isn't lit or sent. On Windows 98 SE it
// leaves the device's states too, unless the box around its mesh is in the
// view (fixtures/probe-d3drm-builder, keeps-win98se.txt, "outside", and
// flags-win98se.txt, "both sides"). The device counts its vertices. A group
// past the far plane isn't drawn with D3DRENDERSTATE_CLIPPING off either,
// which devices before Direct3D 7 pass over (fixtures/probe-d3d-clip-status,
// "pixels").
#[test]
fn a_retained_group_out_of_the_view_changes_no_states() {
    const MATERIAL: u32 = 0x6c;
    const SEEN: u32 = 0xa00;
    const STATES: u32 = 0xa10;
    const COUNTS: u32 = 0xa40;
    const DEV2_GET_RENDER_STATE: u32 = 22;
    const DEV2_SET_RENDER_STATE: u32 = 23;
    const WRAPU: u32 = 5;
    const SPECULARENABLE: u32 = 29;
    const CLIPPING: u32 = 136;
    const FACES: u32 = 0x700;
    const ID: u32 = 0xa80;
    const LAST: u32 = 0xa90;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        // A group's square at `z`, with sides of twice `half`.
        let move_to = |a: &mut CodeAssembler, c: &mut Calls, id: u32, z: f32, half: f32| {
            for (i, (x, y)) in [(-1., 1.), (1., 1.), (1., -1.), (-1., -1.)].iter().enumerate() {
                for (k, v) in [x * half, y * half, z].into_iter().enumerate() {
                    let at = RM_VERTICES + 36 * i as u32 + 4 * k as u32;
                    a.mov(dword_ptr(l.at(at)), v.to_bits())?;
                }
            }
            let args = [Arg::I(id), Arg::I(0), Arg::I(4), Arg::At(RM_VERTICES)];
            c.com(a, l, RM_MESH, 15, &args)
        };
        let read = |a: &mut CodeAssembler, c: &mut Calls, to: u32| {
            for (i, state) in [WRAPU, SPECULARENABLE].into_iter().enumerate() {
                let args = [Arg::I(state), Arg::At(to + 4 * i as u32)];
                c.com(a, l, DEVICE, DEV2_GET_RENDER_STATE, &args)?;
            }
            Ok::<(), IcedError>(())
        };
        retained_scene(a, l, c)?;
        retained_lamp(a, l, c, 0)?;
        retained_look(a, l, c, SEEN)?;
        // Behind the camera, with a material and wrapping.
        c.com(a, l, ROOT2, 13, &[Arg::I(10f32.to_bits()), Arg::At(MATERIAL)])?;
        c.com(a, l, RM_MESH, 20, &[Arg::I(0), Arg::Val(MATERIAL)])?;
        c.com(a, l, RM_MESH, 18, &[Arg::I(0), Arg::I(1)])?;
        move_to(a, c, 0, -10.0, 1.0)?;
        for at in [COUNTS, COUNTS + 24] {
            a.mov(dword_ptr(l.at(at)), 24)?;
        }
        c.com(a, l, DEVICE, DEV2_GET_STATS, &[Arg::At(COUNTS)])?;
        retained_look(a, l, c, SEEN + 4)?;
        c.com(a, l, DEVICE, DEV2_GET_STATS, &[Arg::At(COUNTS + 24)])?;
        read(a, c, STATES)?;
        // Past the far plane, which is at 100, then with the state off.
        move_to(a, c, 0, 200.0, 32.0)?;
        retained_look(a, l, c, SEEN + 8)?;
        let args = [Arg::I(CLIPPING), Arg::I(0)];
        c.com(a, l, DEVICE, DEV2_SET_RENDER_STATE, &args)?;
        retained_look(a, l, c, SEEN + 12)?;
        // With a plain group in the view beside it.
        let args = [Arg::I(CLIPPING), Arg::I(1)];
        c.com(a, l, DEVICE, DEV2_SET_RENDER_STATE, &args)?;
        let args = [Arg::I(4), Arg::I(2), Arg::I(3), Arg::At(FACES), Arg::At(ID)];
        c.com(a, l, RM_MESH, 14, &args)?;
        move_to(a, c, 1, -10.0, 1.0)?;
        c.com(a, l, RM_MESH, 20, &[Arg::I(1), Arg::Val(MATERIAL)])?;
        c.com(a, l, RM_MESH, 18, &[Arg::I(1), Arg::I(1)])?;
        c.com(a, l, RM_MESH, 20, &[Arg::I(0), Arg::I(0)])?;
        c.com(a, l, RM_MESH, 18, &[Arg::I(0), Arg::I(0)])?;
        move_to(a, c, 0, 10.0, 1.0)?;
        retained_look(a, l, c, LAST + 4)?;
        read(a, c, STATES + 8)?;
        // One group behind the camera and one past the far plane: the box
        // around the mesh is in the view, so both set their states.
        move_to(a, c, 0, 200.0, 32.0)?;
        for state in [WRAPU, SPECULARENABLE] {
            let args = [Arg::I(state), Arg::I(0)];
            c.com(a, l, DEVICE, DEV2_SET_RENDER_STATE, &args)?;
        }
        retained_look(a, l, c, LAST)?;
        read(a, c, STATES + 16)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_out_of_view", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    let states = [0, 4, 8, 12, 16, 20].map(|i| peek(&cpu, base + STATES + i));
    assert_eq!(states, [0, 0, 1, 1, 1, 1], "wrapping and highlights");
    let counted = |at: u32| peek(&cpu, base + COUNTS + at);
    assert_eq!(counted(24 + 20) - counted(20), 4, "vertices");
    assert_eq!(counted(24 + 4) - counted(4), 0, "triangles");
    let seen: Vec<u32> = (0..4).map(|i| peek(&cpu, base + SEEN + 4 * i)).collect();
    assert_eq!(seen[1..], [0, 0, 0], "{seen:X?}");
    assert_ne!(seen[0], 0);
    assert_ne!(peek(&cpu, base + LAST + 4), 0, "the plain group");
}

// Windows 98 SE, keeps-win98se.txt in fixtures/probe-d3drm-builder, "steps"
// and "calls". A group that was drawn with a material still adds highlights
// once that is gone, whatever the program set, until it gets another quality.
#[test]
fn retained_highlights_stay_on_whatever_the_program_sets() {
    const MATERIAL: u32 = 0x6c;
    const SEEN: u32 = 0xa00;
    const STATES: u32 = 0xa10;
    const DEV2_GET_RENDER_STATE: u32 = 22;
    const DEV2_SET_RENDER_STATE: u32 = 23;
    const SPECULARENABLE: u32 = 29;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        retained_lamp(a, l, c, 0)?;
        c.com(a, l, ROOT2, 13, &[Arg::I(10f32.to_bits()), Arg::At(MATERIAL)])?;
        c.com(a, l, RM_MESH, 20, &[Arg::I(0), Arg::Val(MATERIAL)])?;
        retained_look(a, l, c, SEEN)?;
        c.com(a, l, RM_MESH, 20, &[Arg::I(0), Arg::I(0)])?;
        // The group's quality, and what the program sets before it is drawn.
        for (i, (quality, state)) in [(0x89, 0), (0x80, 1), (0x89, 1)].into_iter().enumerate() {
            c.com(a, l, RM_MESH, 19, &[Arg::I(0), Arg::I(quality)])?;
            let args = [Arg::I(SPECULARENABLE), Arg::I(state)];
            c.com(a, l, DEVICE, DEV2_SET_RENDER_STATE, &args)?;
            retained_look(a, l, c, SEEN)?;
            let args = [Arg::I(SPECULARENABLE), Arg::At(STATES + 4 * i as u32)];
            c.com(a, l, DEVICE, DEV2_GET_RENDER_STATE, &args)?;
        }
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_highlights", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    let states = [0, 4, 8].map(|i| peek(&cpu, base + STATES + i));
    assert_eq!(states, [1, 0, 0]);
}

// Windows 98 SE, modes-win98se.txt in fixtures/probe-d3drm-builder. A group
// with an alpha of less than 1 is drawn with the factors that the device has.
// Render mode 1 sets them, and going back to 0 leaves them, so that the group
// still shows what is behind it. The program can set them too.
#[test]
fn a_retained_group_blends_by_the_factors_that_are_left() {
    const SEEN: u32 = 0xa00;
    const STATES: u32 = 0xa20;
    const DEV2_GET_RENDER_STATE: u32 = 22;
    const DEV2_SET_RENDER_STATE: u32 = 23;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        retained_lamp(a, l, c, 0)?;
        c.com(a, l, RM_MESH, 16, &[Arg::I(0), Arg::I(0x80ff_0000)])?;
        for (i, mode) in [0, 1, 0, 0, 2].into_iter().enumerate() {
            if i == 3 {
                // SRCBLEND and DESTBLEND: one and zero.
                for (state, factor) in [(19, 2), (20, 1)] {
                    let args = [Arg::I(state), Arg::I(factor)];
                    c.com(a, l, DEVICE, DEV2_SET_RENDER_STATE, &args)?;
                }
            }
            c.com(a, l, WRAPPER, 36, &[Arg::I(mode)])?;
            retained_look(a, l, c, SEEN + 4 * i as u32)?;
        }
        c.com(a, l, DEVICE, DEV2_GET_RENDER_STATE, &[Arg::I(27), Arg::At(STATES)])?;
        // A solid group turns the blending off.
        c.com(a, l, RM_MESH, 16, &[Arg::I(0), Arg::I(0xffff_0000)])?;
        retained_look(a, l, c, SEEN + 20)?;
        c.com(a, l, DEVICE, DEV2_GET_RENDER_STATE, &[Arg::I(27), Arg::At(STATES + 4)])?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_factors", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    let seen: Vec<u32> = (0..6).map(|i| peek(&cpu, base + SEEN + 4 * i)).collect();
    let (solid, half) = (seen[0], seen[1]);
    assert!(half != 0 && half < solid, "{seen:X?}");
    assert_eq!(seen, [solid, half, half, solid, solid, solid], "{seen:X?}");
    assert_eq!([0, 4].map(|i| peek(&cpu, base + STATES + i)), [1, 0]);
}

// Windows 98 SE, fixtures/probe-d3drm-objects/objects-win98se.txt,
// "textured, no material": a texel of the palette color (128, 64, 0) under
// four fifths of white, which is 102, 51 and 0. The Voodoo3 cuts that to
// 6180, the software device here rounds it to 61a0. A texture of 16 bits
// would give 69a0 on both.
#[test]
fn a_retained_texture_keeps_the_colors_of_its_palette() {
    const TEXTURE: u32 = 0x6c;
    const LIGHT: u32 = 0x70;
    const IMAGE: u32 = 0x900;
    const COLORS: u32 = 0x940;
    const PIXELS: u32 = 0x950;
    const SEEN: u32 = 0xa00;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        for (i, word) in [2, 2, 1, 1, 8, 0, 4].into_iter().enumerate() {
            a.mov(dword_ptr(l.at(IMAGE + 4 * i as u32)), word)?;
        }
        a.mov(dword_ptr(l.at(PIXELS)), 0x0101)?;
        a.mov(dword_ptr(l.at(PIXELS + 4)), 0x0101)?;
        a.lea(eax, dword_ptr(l.at(PIXELS)))?;
        a.mov(dword_ptr(l.at(IMAGE + 28)), eax)?;
        a.mov(dword_ptr(l.at(IMAGE + 52)), 2)?;
        a.lea(eax, dword_ptr(l.at(COLORS)))?;
        a.mov(dword_ptr(l.at(IMAGE + 56)), eax)?;
        a.mov(dword_ptr(l.at(COLORS + 4)), 0x4080)?;
        let light = Arg::I(0.8f32.to_bits());
        let args = [Arg::I(0), light, light, light, Arg::At(LIGHT)];
        c.com(a, l, ROOT2, 12, &args)?;
        c.com(a, l, RM_LAMP, 12, &[Arg::Val(LIGHT)])?;
        c.com(a, l, ROOT2, 10, &[Arg::At(IMAGE), Arg::At(TEXTURE)])?;
        c.com(a, l, RM_MESH, 21, &[Arg::I(0), Arg::Val(TEXTURE)])?;
        retained_look(a, l, c, SEEN)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_texture_colors", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    assert_eq!(peek(&cpu, base + SEEN), 0x61a0);
}

/// Hits of one depth: Windows goes through a frame's children before the
/// frame beside it, and through a frame's visuals in the order they were
/// added, frames and meshes alike. It lists the last one first
/// (fixtures/probe-d3drm-places, "deep and its parent's sibling" and "a
/// shown frame, the frame's own and a child").
#[test]
fn a_retained_pick_takes_a_frames_children_before_the_next_frame() {
    const ONE: u32 = 0x64;
    const TWO: u32 = 0x68;
    const DEEP: u32 = 0x6c;
    const OTHER: u32 = 0x70;
    const PICKED: u32 = 0x74;
    const FOUND: u32 = 0x78;
    const SHOWN: u32 = 0x80;
    const MIXED: u32 = 0x84;
    const IID_RM_MESH: u32 = 0xa80;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        c.com(a, l, RM_SCENE, 41, &[Arg::Val(RM_MESH)])?;
        for (at, under) in [(ONE, RM_SCENE), (TWO, RM_SCENE), (DEEP, ONE)] {
            c.com(a, l, ROOT2, 4, &[Arg::Val(under), Arg::At(at)])?;
        }
        let iid = [0xa3a8_0d01u32, 0x11cf_6e12, 0x0000_4aac, 0xa125_38c0];
        for (i, word) in (0..).zip(iid) {
            a.mov(dword_ptr(l.at(IID_RM_MESH + 4 * i)), word)?;
        }
        let args = [Arg::I(0), Arg::At(IID_RM_MESH), Arg::At(OTHER)];
        c.com(a, l, RM_MESH, 3, &args)?;
        c.com(a, l, DEEP, 18, &[Arg::Val(RM_MESH)])?;
        c.com(a, l, TWO, 18, &[Arg::Val(OTHER)])?;
        c.com(a, l, RM_PORT, 28, &[Arg::I(76), Arg::I(44), Arg::At(PICKED)])?;
        for i in 0..2 {
            let args = [Arg::I(i), Arg::At(FOUND + 4 * i), Arg::I(0), Arg::I(0)];
            c.com(a, l, PICKED, 4, &args)?;
        }
        // A frame among the visuals, and then a mesh.
        c.com(a, l, DEEP, 41, &[Arg::Val(RM_MESH)])?;
        c.com(a, l, TWO, 41, &[Arg::Val(OTHER)])?;
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(SHOWN)])?;
        c.com(a, l, SHOWN, 18, &[Arg::Val(OTHER)])?;
        c.com(a, l, RM_SCENE, 18, &[Arg::Val(SHOWN)])?;
        c.com(a, l, RM_SCENE, 18, &[Arg::Val(RM_MESH)])?;
        c.com(a, l, RM_PORT, 28, &[Arg::I(76), Arg::I(44), Arg::At(PICKED)])?;
        for i in 0..2 {
            let args = [Arg::I(i), Arg::At(MIXED + 4 * i), Arg::I(0), Arg::I(0)];
            c.com(a, l, PICKED, 4, &args)?;
        }
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_pick_order", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    let at = |i: u32| peek(&cpu, base + i);
    assert_eq!([at(FOUND), at(FOUND + 4)], [at(OTHER), at(RM_MESH)]);
    assert_eq!([at(MIXED), at(MIXED + 4)], [at(RM_MESH), at(OTHER)]);
}

// Windows 98 SE, fixtures/probe-d3drm-objects. Pick finds the nearest
// first, with the frames from the scene down, before anything was drawn.
// The device and the viewport are found through their lists.
#[test]
fn a_retained_pick_and_the_lists_find_what_is_there() {
    const NEAR: u32 = 0x64;
    const ARM: u32 = 0x88;
    const PICKED: u32 = 0x68;
    const FOUND: u32 = 0x6c;
    const FRAMES: u32 = 0x70;
    const LAST: u32 = 0x74;
    const LIST: u32 = 0x78;
    const ITEM: u32 = 0x7c;
    const NONE: u32 = 0x84;
    const SECOND: u32 = 0x8c;
    const WHERE: u32 = 0x900;
    const PLACE: u32 = 0xa00;
    const IID_RM_MESH: u32 = 0xa80;
    const BAD_VALUE: u32 = 0x8876_0316;
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        for (i, value) in [(0, 1f32), (5, 1.), (10, 1.), (15, 1.), (14, -2.)] {
            a.mov(dword_ptr(l.at(PLACE + 4 * i)), value.to_bits())?;
        }
        c.com(a, l, ROOT2, 4, &[Arg::Val(RM_SCENE), Arg::At(ARM)])?;
        c.com(a, l, ARM, 14, &[Arg::I(0), Arg::At(PLACE)])?;
        a.mov(dword_ptr(l.at(IID_RM_MESH)), 0xa3a8_0d01u32)?;
        a.mov(dword_ptr(l.at(IID_RM_MESH + 4)), 0x11cf_6e12)?;
        a.mov(dword_ptr(l.at(IID_RM_MESH + 8)), 0x0000_4aac)?;
        a.mov(dword_ptr(l.at(IID_RM_MESH + 12)), 0xa125_38c0u32)?;
        // The same square 2 nearer.
        let iid = Arg::At(IID_RM_MESH);
        c.com(a, l, RM_MESH, 3, &[Arg::I(0), iid, Arg::At(NEAR)])?;
        c.com(a, l, ARM, 18, &[Arg::Val(NEAR)])?;
        // Left of the middle and below it, in the second face.
        c.com(a, l, RM_PORT, 28, &[Arg::I(76), Arg::I(44), Arg::At(PICKED)])?;
        c.com(a, l, PICKED, 3, &[])?;
        let args = [Arg::I(0), Arg::At(FOUND), Arg::At(FRAMES), Arg::At(WHERE)];
        c.com(a, l, PICKED, 4, &args)?;
        c.com(a, l, FRAMES, 3, &[])?;
        c.com(a, l, FRAMES, 4, &[Arg::I(1), Arg::At(LAST)])?;
        let args = [Arg::I(1), Arg::I(0), Arg::I(0), Arg::At(WHERE + 20)];
        c.com(a, l, PICKED, 4, &args)?;
        let args = [Arg::I(2), Arg::I(0), Arg::I(0), Arg::I(0)];
        c.com(a, l, PICKED, 4, &args)?;
        c.com(a, l, PICKED, 2, &[])?;
        c.com(a, l, FOUND, 2, &[])?;
        c.com(a, l, RM_PORT, 28, &[Arg::I(2), Arg::I(2), Arg::At(PICKED)])?;
        c.com(a, l, PICKED, 3, &[])?;
        // The lists hold a reference of what is in them.
        c.com(a, l, ROOT2, 30, &[Arg::At(LIST)])?;
        c.com(a, l, LIST, 3, &[])?;
        c.com(a, l, LIST, 4, &[Arg::I(0), Arg::At(ITEM)])?;
        c.com(a, l, ITEM, 2, &[])?;
        c.com(a, l, LIST, 2, &[])?;
        // Two viewports go with the list.
        let mut args = vec![Arg::Val(WRAPPER), Arg::Val(RM_SCENE)];
        args.extend([0, 0, 80, 40].map(Arg::I));
        args.push(Arg::At(SECOND));
        c.com(a, l, ROOT2, 20, &args)?;
        c.com(a, l, WRAPPER, 23, &[Arg::At(LIST)])?;
        c.com(a, l, RM_PORT, 2, &[])?;
        c.com(a, l, SECOND, 2, &[])?;
        c.com(a, l, LIST, 4, &[Arg::I(2), Arg::At(NONE)])?;
        c.com(a, l, LIST, 2, &[])?;
        c.com(a, l, WRAPPER, 23, &[Arg::At(LIST)])?;
        c.com(a, l, LIST, 3, &[])?;
        c.com(a, l, WRAPPER, 17, &[Arg::I(2)])?;
        c.com(a, l, WRAPPER, 18, &[])?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_pick", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    let other: Vec<u32> = r.iter().copied().filter(|&r| r != 0).collect();
    let expected = [2, 2, BAD_VALUE, 2, 1, 2, 1, 1, BAD_VALUE, 2];
    assert_eq!(other, expected, "{r:X?}");
    let at = |i: u32| peek(&cpu, base + i);
    assert_eq!(at(FOUND), at(NEAR));
    // An array gives a frame's first interface, CreateFrame its second.
    assert_eq!(at(LAST) + 8, at(ARM));
    let place = |i: u32| f32::from_bits(at(WHERE + i));
    assert_eq!([at(WHERE), at(WHERE + 4)], [1, 0]);
    assert_eq!([place(8), place(12)], [76.0, 44.0]);
    // The depths that Windows gives for 8 and 10.
    assert!((place(16) - 0.883_835).abs() < 1e-6, "{}", place(16));
    assert!((place(36) - 0.909_088).abs() < 1e-6, "{}", place(36));
}

// Windows 98 SE, places-win98se.txt in fixtures/probe-d3drm-places: a frame
// under one that is turned, stretched and moved gets its place and turn in
// the spaces of other frames and of its own, and moves by its velocity and
// rotation.
#[test]
fn retained_frames_go_where_other_frames_say_like_windows() {
    const A: u32 = 0x54;
    const B: u32 = 0x58;
    const C: u32 = 0x60;
    const WORLD: u32 = 0x5c;
    const IID_FRAME3: u32 = 0x700;
    const TURNED: u32 = 0x710;
    const NONE: u32 = 0x750;
    const QUATERNION: u32 = 0x790;
    const READS: u32 = 0xa00;
    let turned = [
        0., 2., 0., 0., -2., 0., 0., 0., 0., 0., 2., 0., 1., 2., 3., 1.,
    ];
    let none: [f32; 16] = std::array::from_fn(|i| if i % 5 == 0 { 1. } else { 0. });
    let quaternion = [0.866_025_4, 0., 0.5, 0.];
    let real = |v: f32| Arg::I(v.to_bits());
    let along = |v: [f32; 6]| v.map(real);
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        let frame3 = [0xff6b_7f70u32, 0x11d1_a40e, 0x0000_f991, 0x668e_75f8];
        let floats = turned.iter().chain(&none).chain(&quaternion);
        let words = frame3.into_iter().chain(floats.map(|v| v.to_bits()));
        for (i, word) in words.enumerate() {
            a.mov(dword_ptr(l.at(IID_FRAME3 + 4 * i as u32)), word)?;
        }
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(A)])?;
        c.com(a, l, ROOT2, 4, &[Arg::Val(A), Arg::At(B)])?;
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(C)])?;
        c.com(a, l, A, 14, &[Arg::I(0), Arg::At(TURNED)])?;
        let args = [Arg::At(IID_FRAME3), Arg::At(WORLD)];
        c.com(a, l, B, QUERY_INTERFACE, &args)?;
        let mut reads = 0;
        let mut read = |a: &mut CodeAssembler, c: &mut Calls| {
            reads += 64;
            c.com(a, l, WORLD, 29, &[Arg::I(0), Arg::At(READS + reads - 64)])
        };
        let [x, y, z] = [4., 5., 6.].map(real);
        c.com(a, l, B, 61, &[Arg::Val(A), x, y, z])?;
        read(a, c)?;
        for reference in [A, B] {
            let mut args = vec![Arg::Val(reference)];
            args.extend(along([1., 0., 0., 0., 1., 0.]));
            c.com(a, l, B, 60, &args)?;
            read(a, c)?;
        }
        c.com(a, l, B, 81, &[Arg::Val(A), Arg::At(QUATERNION)])?;
        read(a, c)?;
        let [x, y, z] = [-3., 1., 10.].map(real);
        c.com(a, l, C, 61, &[Arg::I(0), x, y, z])?;
        c.com(a, l, B, 36, &[Arg::Val(C), Arg::I(0), Arg::I(0)])?;
        read(a, c)?;
        // Straight above, where the axis that would be up is in line.
        let [x, y, z] = [-9., 15., 15.].map(real);
        c.com(a, l, C, 61, &[Arg::I(0), x, y, z])?;
        c.com(a, l, B, 36, &[Arg::Val(C), Arg::I(0), Arg::I(0)])?;
        read(a, c)?;
        c.com(a, l, B, 14, &[Arg::I(0), Arg::At(NONE)])?;
        let [x, y, z, angle] = [0., 3., 0., 0.25].map(real);
        c.com(a, l, B, 62, &[Arg::Val(A), x, y, z, angle])?;
        let [x, y, z] = [1., 2., 3.].map(real);
        c.com(a, l, B, 66, &[Arg::Val(A), x, y, z, Arg::I(0)])?;
        c.com(a, l, B, 37, &[real(1.)])?;
        read(a, c)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_places", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    let there = [-9., 10., 15.];
    #[rustfmt::skip]
    let expected = [
        ("position", [[0., 2., 0.], [-2., 0., 0.], [0., 0., 2.], there]),
        ("orientation", [[0., 0., -2.], [-2., 0., 0.], [0., 2., 0.], there]),
        ("orientation by itself", [[-2., 0., 0.], [0., 0., 2.], [0., 2., 0.], there]),
        ("quaternion", [[0., 1., 1.7321], [-2., 0., 0.], [0., -1.7321, 1.], there]),
        ("look at", [
            [-0.64018, 0., -0.76822], [0.58021, 0.65542, -0.48351],
            [0.50351, -0.75526, -0.41959], there,
        ]),
        ("look up", [[0., 0., -1.], [-1., 0., 0.], [0., 1., 0.], there]),
        ("move", [
            [0., 1.9378, -0.49481], [-2., 0., 0.], [0., 0.49481, 1.9378], [-3., 4., 9.],
        ]),
    ];
    for (i, (what, rows)) in expected.iter().enumerate() {
        let read = |k: usize| peek(&cpu, base + READS + 64 * i as u32 + 4 * k as u32);
        let got: [f32; 16] = std::array::from_fn(|k| f32::from_bits(read(k)));
        let near = |k: usize| k % 4 == 3 || (got[k] - rows[k / 4][k % 4]).abs() < 1e-3;
        assert!((0..16).all(near), "{what}: {got:?}");
    }
}

// Windows 98 SE, fixtures/probe-d3drm-places. The scene's fog goes
// linearly from its start to its end along the camera's axis: a square 10
// away is half the fog's color from 5 to 15, all of it once it has moved
// 5 on, and has none of it while the fog is off or a part's own.
#[test]
fn the_retained_scenes_fog_covers_a_mesh_by_its_distance() {
    const PART: u32 = 0x6c;
    const SEEN: u32 = 0xa00;
    let mut count = 0;
    let real = |v: f32| Arg::I(v.to_bits());
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        retained_lamp(a, l, c, 0)?;
        c.com(a, l, RM_MESH, 16, &[Arg::I(0), Arg::I(0xffff_0000)])?;
        c.com(a, l, RM_SCENE, 41, &[Arg::Val(RM_MESH)])?;
        c.com(a, l, ROOT2, 4, &[Arg::Val(RM_SCENE), Arg::At(PART)])?;
        c.com(a, l, PART, 18, &[Arg::Val(RM_MESH)])?;
        for frame in [PART, RM_SCENE] {
            c.com(a, l, frame, 53, &[Arg::I(0xff00_ff00)])?;
            c.com(a, l, frame, 55, &[real(5.0), real(15.0), real(1.0)])?;
        }
        c.com(a, l, PART, 52, &[Arg::I(1)])?;
        retained_look(a, l, c, SEEN)?;
        c.com(a, l, RM_SCENE, 52, &[Arg::I(1)])?;
        retained_look(a, l, c, SEEN + 4)?;
        let args = [Arg::I(0), real(0.0), real(0.0), real(2.5), Arg::I(0)];
        c.com(a, l, PART, 66, &args)?;
        c.com(a, l, RM_SCENE, 37, &[real(2.0)])?;
        retained_look(a, l, c, SEEN + 8)?;
        let args = [Arg::Val(RM_SCENE), real(0.0), real(0.0), real(-5.0)];
        c.com(a, l, PART, 61, &args)?;
        retained_look(a, l, c, SEEN + 12)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_fog", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    let seen: Vec<u32> = (0..4).map(|i| peek(&cpu, base + SEEN + 4 * i)).collect();
    let whole = [seen[0], seen[2], seen[3]];
    assert_eq!(whole, [0xf800, 0x07e0, 0xf800], "{seen:X?}");
    let (red, green) = (seen[1] >> 11, seen[1] >> 5 & 0x3f);
    let half = (14..=17).contains(&red) && (30..=33).contains(&green);
    assert!(half, "{seen:X?}");
}

// Windows 98 SE, corners-win98se.txt in fixtures/probe-d3drm-places: a
// frame is turned beside another that is turned and stretched itself, and
// a velocity counts the motion and the turns of the frames above. The
// reference can't be the target of LookAt.
#[test]
fn retained_motion_goes_by_that_of_other_frames_like_windows() {
    const TOP: u32 = 0x54;
    const A: u32 = 0x58;
    const B: u32 = 0x5c;
    const C: u32 = 0x60;
    const PLACES: u32 = 0x700;
    const READS: u32 = 0xa00;
    #[rustfmt::skip]
    let places = [
        [0.6, 0., -0.8, 0., 0., 1., 0., 0., 0.8, 0., 0.6, 0., 5., 1., 2., 1.],
        [0., 2., 0., 0., -2., 0., 0., 0., 0., 0., 2., 0., 1., 2., 3., 1.],
        [
            0.781_642, 0.550_117, -0.293_959, 0., -0.482_928, 0.832_027, 0.272_957, 0.,
            0.394_737, -0.071_394, 0.916_022, 0., 4., 5., 6., 1f32,
        ],
        [0., 3., 0., 0., -3., 0., 0., 0., 0., 0., 3., 0., -2., 4., 1., 1.],
    ];
    let real = |v: f32| Arg::I(v.to_bits());
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        for (i, v) in places.iter().flatten().enumerate() {
            a.mov(dword_ptr(l.at(PLACES + 4 * i as u32)), v.to_bits())?;
        }
        c.com(a, l, ROOT2, 4, &[Arg::I(0), Arg::At(TOP)])?;
        for (above, frame) in [(TOP, A), (A, B), (TOP, C)] {
            c.com(a, l, ROOT2, 4, &[Arg::Val(above), Arg::At(frame)])?;
        }
        for (i, frame) in [TOP, A, B, C].into_iter().enumerate() {
            let args = [Arg::I(0), Arg::At(PLACES + 64 * i as u32)];
            c.com(a, l, frame, 14, &args)?;
        }
        let args = [Arg::Val(C), Arg::At(READS), Arg::At(READS + 12)];
        c.com(a, l, B, 31, &args)?;
        let mut args = vec![Arg::Val(C)];
        args.extend([1., 2., 3., 0., 1., 0.].map(real));
        c.com(a, l, B, 60, &args)?;
        let args = [Arg::I(0), Arg::At(READS + 24), Arg::At(READS + 36)];
        c.com(a, l, B, 31, &args)?;
        c.com(a, l, B, 14, &[Arg::I(0), Arg::At(PLACES + 128)])?;
        let mut turn = |a: &mut CodeAssembler, frame, by_it, v: [f32; 4]| {
            let mut args = vec![by_it];
            args.extend(v.map(real));
            c.com(a, l, frame, 62, &args)
        };
        turn(a, TOP, Arg::I(0), [0., 1., 0., 0.3])?;
        turn(a, A, Arg::Val(TOP), [1., 0., 0., 0.5])?;
        let [zero, one, two, three] = [0., 1., 2., 3.].map(real);
        c.com(a, l, A, 66, &[Arg::Val(TOP), one, one, zero, Arg::I(0)])?;
        c.com(a, l, B, 66, &[Arg::I(0), one, two, three, Arg::I(1)])?;
        c.com(a, l, B, 30, &[Arg::Val(A), Arg::At(READS + 48), Arg::I(0)])?;
        c.com(a, l, B, 30, &[Arg::I(0), Arg::At(READS + 60), Arg::I(0)])?;
        c.com(a, l, B, 30, &[Arg::I(0), Arg::At(READS + 72), Arg::I(1)])?;
        c.com(a, l, B, 37, &[one])?;
        c.com(a, l, B, 24, &[Arg::I(0), Arg::At(READS + 84)])?;
        c.com(a, l, B, 36, &[Arg::Val(C), Arg::Val(C), Arg::I(0)])?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_motion", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    let (last, before) = r.split_last().expect("results");
    assert!(before.iter().all(|&r| r == 0), "{r:X?}");
    assert_eq!(*last, 0x8876_0316);
    let expected = [
        ("direction beside c", [0.2407, -0.1495, 0.9590]),
        ("up beside c", [-0.5652, 0.7816, 0.2637]),
        ("direction as set", [0.9193, 0.3207, 0.2281]),
        ("up as set", [-0.3554, 0.4276, 0.8312]),
        ("velocity beside a", [0.5, 4.85, -1.05]),
        ("velocity", [-6.9, 2., 5.7]),
        ("velocity with rotation", [1., 2., 3.]),
        ("place after the move", [4.1, 12., 24.7]),
    ];
    for (i, (what, expected)) in expected.iter().enumerate() {
        let read = |k: usize| peek(&cpu, base + READS + (12 * i + 4 * k) as u32);
        let got: [f32; 3] = std::array::from_fn(|k| f32::from_bits(read(k)));
        let near = |k: usize| (got[k] - expected[k]).abs() < 1e-3;
        assert!((0..3).all(near), "{what}: {got:?}");
    }
}

// Windows 98 SE, rest-win98se.txt and corners-win98se.txt in
// fixtures/probe-d3drm-places. Without a depth buffer the frame drawn last
// is on top: the frames under another go by their depth if its sort mode
// says so, each with all that is under it. A part of a scene that is drawn
// alone has its own depth mode and fog.
#[test]
fn retained_frames_are_drawn_in_the_order_of_their_sort_mode() {
    const PART: u32 = 0x6c;
    const NEAR: u32 = 0x70;
    const DEEP: u32 = 0x74;
    const FAR: u32 = 0x78;
    const DEPTH: u32 = 0x7c;
    const DEPTH_DESC: u32 = 0x900;
    const SEEN: u32 = 0xa00;
    const RED: u32 = 0xf800;
    const GREEN: u32 = 0x07e0;
    let mut count = 0;
    let real = |v: f32| Arg::I(v.to_bits());
    let (exe, base) = retained_program(|a, l, c| {
        retained_scene(a, l, c)?;
        retained_lamp(a, l, c, 0)?;
        let desc = [
            (0x00, 108),
            (0x04, 0x1007),
            (0x08, 80),
            (0x0c, 160),
            (0x48, 32),
            (0x4c, DDPF_ZBUFFER),
            (0x54, 16),
            (0x5c, 0xffff),
            (0x68, DDSCAPS_ZBUFFER | DDSCAPS_SYSTEMMEMORY),
        ];
        for (at, value) in desc {
            a.mov(dword_ptr(l.at(DEPTH_DESC + at)), value)?;
        }
        let args = [Arg::At(DEPTH_DESC), Arg::At(DEPTH), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &args)?;
        c.com(a, l, TARGET, SURF_ADD_ATTACHED_SURFACE, &[Arg::Val(DEPTH)])?;
        c.com(a, l, RM_SCENE, 41, &[Arg::Val(RM_MESH)])?;
        for (above, frame) in [(RM_SCENE, PART), (PART, NEAR), (NEAR, DEEP), (PART, FAR)] {
            c.com(a, l, ROOT2, 4, &[Arg::Val(above), Arg::At(frame)])?;
        }
        for (frame, color) in [(DEEP, 0xffff_0000), (FAR, 0xff00_ff00)] {
            c.com(a, l, frame, 18, &[Arg::Val(RM_MESH)])?;
            c.com(a, l, frame, 56, &[Arg::I(color)])?;
            c.com(a, l, frame, 59, &[Arg::I(2)])?;
        }
        let args = [Arg::Val(PART), real(0.), real(0.), real(10.)];
        c.com(a, l, FAR, 61, &args)?;
        c.com(a, l, RM_SCENE, 67, &[Arg::I(2)])?;
        retained_look(a, l, c, SEEN)?;
        c.com(a, l, PART, 63, &[Arg::I(3)])?;
        retained_look(a, l, c, SEEN + 4)?;
        c.com(a, l, PART, 63, &[Arg::I(0)])?;
        retained_part(a, l, c, PART, SEEN + 8)?;
        // The near one goes to the end of the list.
        c.com(a, l, PART, 11, &[Arg::Val(NEAR)])?;
        retained_look(a, l, c, SEEN + 12)?;
        c.com(a, l, RM_SCENE, 63, &[Arg::I(2)])?;
        retained_look(a, l, c, SEEN + 16)?;
        c.com(a, l, RM_SCENE, 63, &[Arg::I(1)])?;
        c.com(a, l, PART, 53, &[Arg::I(0xff00_00ff)])?;
        c.com(a, l, PART, 55, &[real(1.), real(2.), real(1.)])?;
        c.com(a, l, PART, 52, &[Arg::I(1)])?;
        retained_look(a, l, c, SEEN + 20)?;
        retained_part(a, l, c, PART, SEEN + 24)?;
        // The far one among the visuals of the part comes before the near
        // one, which is under it.
        c.com(a, l, PART, 38, &[Arg::Val(FAR)])?;
        c.com(a, l, PART, 18, &[Arg::Val(FAR)])?;
        retained_look(a, l, c, SEEN + 28)?;
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_order", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    assert!(r.iter().all(|&r| r == 0), "{r:X?}");
    let seen: Vec<u32> = (0..8).map(|i| peek(&cpu, base + SEEN + 4 * i)).collect();
    let expected = [GREEN, RED, RED, RED, GREEN, RED, 0x001f, RED];
    assert_eq!(seen, expected, "{seen:X?}");
}

// Windows 98 SE, fixtures/probe-d3drm-builder. A builder takes the points,
// faces and material of an X file in memory, a second file goes behind
// them, and a file that is cut off changes nothing. Its mesh is drawn in
// the material's color, and so is the builder itself, with the light off
// too. The mesh's vertices have that color then, whatever the group's is.
// Pick finds the builder under its first interface.
#[test]
fn a_retained_builder_loads_a_file_and_is_drawn_as_its_mesh() {
    const BAD_FILE: u32 = 0x8876_0314;
    const BUILDER: u32 = 0x6c;
    const MESH: u32 = 0x70;
    const FILE: u32 = 0x74;
    const PICKED: u32 = 0x7c;
    const FOUND: u32 = 0x88;
    const TEXT: u32 = 0xb00;
    const SEEN: u32 = 0xa00;
    let mut text = b"xof 0302txt 0032
Mesh { 4; -1.0;1.0;10.0;, 1.0;1.0;10.0;, 1.0;-1.0;10.0;, -1.0;-1.0;10.0;;
1; 4;0,1,2,3;;
MeshMaterialList { 1; 1; 0;;
Material { 0.0;0.0;1.0;1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;; } } }
"
    .to_vec();
    let size = text.len() as u32;
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut count = 0;
    let (exe, base) = retained_program(|a, l, c| {
        for (i, word) in text.chunks(4).enumerate() {
            let word = u32::from_le_bytes(word.try_into().unwrap());
            a.mov(dword_ptr(l.at(TEXT + 4 * i as u32)), word)?;
        }
        a.mov(dword_ptr(l.at(FILE)), l.at(TEXT) as u32)?;
        retained_scene(a, l, c)?;
        retained_lamp(a, l, c, 0)?;
        c.com(a, l, RM_SCENE, 41, &[Arg::Val(RM_MESH)])?;
        c.com(a, l, ROOT2, 6, &[Arg::At(BUILDER)])?;
        for size in [size, size, size / 2] {
            a.mov(dword_ptr(l.at(FILE + 4)), size)?;
            let none = Arg::I(0);
            let args = [Arg::At(FILE), none, Arg::I(2), none, none];
            c.com(a, l, BUILDER, 11, &args)?;
        }
        c.com(a, l, BUILDER, 46, &[])?;
        c.com(a, l, BUILDER, 45, &[])?;
        c.com(a, l, BUILDER, 48, &[Arg::At(MESH)])?;
        c.com(a, l, RM_SCENE, 18, &[Arg::Val(MESH)])?;
        retained_look(a, l, c, SEEN)?;
        c.com(a, l, RM_SCENE, 41, &[Arg::Val(MESH)])?;
        retained_look(a, l, c, SEEN + 4)?;
        c.com(a, l, RM_SCENE, 18, &[Arg::Val(BUILDER)])?;
        c.com(a, l, RM_PORT, 28, &[Arg::I(76), Arg::I(44), Arg::At(PICKED)])?;
        let args = [Arg::I(0), Arg::At(FOUND), Arg::I(0), Arg::I(0)];
        c.com(a, l, PICKED, 4, &args)?;
        retained_look(a, l, c, SEEN + 8)?;
        c.com(a, l, BUILDER, 30, &[Arg::I(0x80)])?;
        retained_look(a, l, c, SEEN + 12)?;
        c.com(a, l, RM_SCENE, 41, &[Arg::Val(BUILDER)])?;
        // The mesh has a group from each file. They were lit at first, which
        // leaves them the bits of the normals' y and z as their two colors:
        // 0, and 0xbf800000 for -1. The second one is added since the groups
        // have a material, with their light off too. A new mesh shows its
        // vertices' own color.
        c.com(a, l, MESH, 19, &[Arg::I(u32::MAX), Arg::I(0x80)])?;
        c.com(a, l, RM_SCENE, 18, &[Arg::Val(MESH)])?;
        retained_look(a, l, c, SEEN + 16)?;
        // That ends with a new color once the material is gone.
        c.com(a, l, MESH, 20, &[Arg::I(u32::MAX), Arg::I(0)])?;
        c.com(a, l, MESH, 16, &[Arg::I(u32::MAX), Arg::I(0xff00_ff00)])?;
        retained_look(a, l, c, SEEN + 24)?;
        c.com(a, l, RM_SCENE, 41, &[Arg::Val(MESH)])?;
        c.com(a, l, BUILDER, 48, &[Arg::At(MESH)])?;
        c.com(a, l, MESH, 16, &[Arg::I(u32::MAX), Arg::I(0xffff_0000)])?;
        c.com(a, l, RM_SCENE, 18, &[Arg::Val(MESH)])?;
        retained_look(a, l, c, SEEN + 20)?;
        // The group's alpha says that it is blended, and the vertices' how
        // much, all of it here (odd-win98se.txt, "alphas").
        c.com(a, l, WRAPPER, 36, &[Arg::I(1)])?;
        c.com(a, l, MESH, 16, &[Arg::I(u32::MAX), Arg::I(0x40ff_0000)])?;
        retained_look(a, l, c, SEEN + 28)?;
        // A frame's color takes the place of the vertices'.
        c.com(a, l, RM_SCENE, 56, &[Arg::I(0xff00_ff00)])?;
        c.com(a, l, RM_SCENE, 59, &[Arg::I(2)])?;
        retained_look(a, l, c, SEEN + 32)?;
        // It also makes the vertices of a mesh that was lit start anew, so
        // that they show their own color afterwards ("alike" there).
        c.com(a, l, RM_SCENE, 41, &[Arg::Val(MESH)])?;
        c.com(a, l, BUILDER, 30, &[Arg::I(0x89)])?;
        c.com(a, l, BUILDER, 48, &[Arg::At(MESH)])?;
        c.com(a, l, RM_SCENE, 18, &[Arg::Val(MESH)])?;
        for (mode, quality) in [(0, 0x89), (2, 0x89), (0, 0x80)] {
            c.com(a, l, RM_SCENE, 59, &[Arg::I(mode)])?;
            c.com(a, l, MESH, 19, &[Arg::I(u32::MAX), Arg::I(quality)])?;
            retained_look(a, l, c, SEEN + 36)?;
        }
        count = c.next;
        Ok(())
    });
    let mut cpu = machine("retained_builder", exe);
    run_until_done(&mut cpu, base);
    let r = &results(&cpu, base, count)[10..];
    let other: Vec<u32> = r.iter().copied().filter(|&r| r != 0).collect();
    assert_eq!(other, [BAD_FILE, 8, 2], "{r:X?}");
    let seen: Vec<u32> = (0..10).map(|i| peek(&cpu, base + SEEN + 4 * i)).collect();
    let blue = 0x001f;
    let expected = [blue, 0, blue, blue, 0x8000, blue, 0, blue, 0x07e0, blue];
    assert_eq!(seen, expected, "{seen:X?}");
    let [found, made] = [FOUND, BUILDER].map(|at| peek(&cpu, base + at));
    // CreateMeshBuilder of the second root gives the second interface.
    assert_eq!(found + 8, made);
}
