//! The built-in Windows' Glide (GLIDE2X.DLL): Win32 programs that open
//! the 3dfx card, draw shaded, textured, depth-tested, blended and fogged
//! triangles, swap and read the pixels back, on a Voodoo Graphics, a
//! Voodoo2 and a Voodoo3; one without a 3dfx card; and one that ends
//! without closing Glide. Glide 3 (GLIDE3X.DLL) draws a program's own
//! vertices, in arrays, strips and fans, and in clip coordinates. The
//! refresh rate a program asks grSstWinOpen for becomes the card's. The
//! programs are PE files made with rust-dos-pe's builder, their code
//! assembled with iced, as in win32_ddraw_tests.rs.

use crate::dyndiff;
use iced_x86::code_asm::*;
use rust_dos::cpu::{CoreMode, Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::video::bios;
use rust_dos::voodoo::banshee::LFB_MEMORY_CONFIG;
use rust_dos::voodoo::{Board, Now};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

/// Where a test program's data and imports are, for its code.
struct Layout {
    data: u32,
    iat: Vec<u32>,
    /// The Glide functions it imports, the first of `iat`.
    names: &'static [&'static str],
}

impl Layout {
    fn at(&self, offset: u32) -> u64 {
        (self.data + offset) as u64
    }

    /// The place in `iat` of the Glide function `name`.
    fn import(&self, name: &str) -> usize {
        self.names.iter().position(|n| *n == name).unwrap()
    }
}

/// The functions of USER32.DLL a program imports, after CreateThread.
const USER: [&str; 5] = [
    "CreateWindowExA",
    "GetWindowRect",
    "GetSystemMetrics",
    "GetWindowLongA",
    "ShowWindow",
];

/// A program importing GLIDE2X.DLL's `GLIDE`, KERNEL32.DLL's ExitProcess
/// and CreateThread and DDRAW.DLL's DirectDrawCreate, with `data` and the
/// code `f` makes, and where its data is.
fn program(
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> (Vec<u8>, u32) {
    program_of("GLIDE2X.DLL", GLIDE, data, f)
}

/// A program importing `names` of the Glide DLL `dll`, and the others
/// `program` imports.
fn program_of(
    dll: &str,
    names: &'static [&'static str],
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> (Vec<u8>, u32) {
    let glide: Vec<Imp> = names.iter().map(|n| Imp::Name(n)).collect();
    let kernel = [Imp::Name("ExitProcess")];
    let ddraw = [Imp::Name("DirectDrawCreate")];
    let threads = [Imp::Name("CreateThread")];
    let user = USER.map(Imp::Name);
    let imports: [(&str, &[Imp]); 5] = [
        (dll, &glide),
        ("KERNEL32.DLL", &kernel),
        ("DDRAW.DLL", &ddraw),
        ("KERNEL32.DLL", &threads),
        ("USER32.DLL", &user),
    ];
    program_importing(&imports, names, data, f)
}

/// A program with `imports`, the first of them `names` of a Glide DLL.
fn program_importing(
    imports: &[(&str, &[Imp])],
    names: &'static [&'static str],
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> (Vec<u8>, u32) {
    let mut b = Builder::exe(BASE);
    let iat = b.imports(imports).concat();
    let data_rva = b.section(
        ".data",
        data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let layout = Layout {
        data: BASE + data_rva,
        iat,
        names,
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

/// A machine with the built-in Windows on, the 3dfx card `board` and
/// `program` loaded from the shell as T.EXE.
fn machine(test: &str, board: Option<Board>, program: Vec<u8>) -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_glide").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    install_card(&mut cpu, board);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

/// Put the 3dfx card `board` in `cpu`. A Banshee or Voodoo3 is also the
/// VGA, as on an `svga_voodoo3` machine, so its own clock times the
/// screen.
fn install_card(cpu: &mut Cpu, board: Option<Board>) {
    let adapter = match board {
        Some(Board::Voodoo3) => Some(Adapter::Voodoo3),
        Some(Board::Banshee) => Some(Adapter::Banshee),
        _ => None,
    };
    if let Some(adapter) = adapter {
        bios::install(
            &mut cpu.bus,
            VideoSetup {
                adapter,
                ..Default::default()
            },
        );
    }
    cpu.bus.configure_voodoo(board);
}

fn printed(cpu: &Cpu) -> String {
    let console = cpu.host_console.as_ref().unwrap();
    let mut text = console.stdout.clone();
    text.extend(&console.stderr);
    String::from_utf8_lossy(&text).into_owned()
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
    assert!(pte & 1 != 0, "no page at {lin:X}");
    cpu.bus
        .read_32((pte & !0xFFF) as usize + (lin & 0xFFF) as usize)
}

/// Run the program until it says it is done (DONE in its data).
fn run_until_done(cpu: &mut Cpu, data: u32) {
    for _ in 0..600 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(cpu, &mut NoHook, false);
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

/// Run the program to its end.
fn run_to_exit(cpu: &mut Cpu) {
    for _ in 0..600 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            crate::assert_ended_by_itself(cpu);
            return;
        }
    }
    panic!("the program didn't end: {:?}", printed(cpu));
}

// The functions the programs import, and their places.
const GLIDE: &[&str] = &[
    "_grGlideInit@0",
    "_grSstQueryHardware@4",
    "_grSstSelect@4",
    "_grSstWinOpen@28",
    "_grBufferClear@12",
    "_guColorCombineFunction@4",
    "_grDrawTriangle@12",
    "_grDepthBufferMode@4",
    "_grDepthBufferFunction@4",
    "_grDepthMask@4",
    "_grAlphaBlendFunction@16",
    "_guAlphaSource@4",
    "_grTexMinAddress@4",
    "_grTexDownloadMipMap@16",
    "_grTexSource@16",
    "_guTexCombineFunction@8",
    "_grFogColorValue@4",
    "_grFogMode@4",
    "_grFogTable@4",
    "_grLfbReadRegion@28",
    "_grBufferSwap@4",
    "_grBufferNumPending@0",
    "_grLfbLock@24",
    "_grLfbUnlock@8",
    "_grGlideShutdown@0",
    "_grSstScreenWidth@0",
    "_grTexFilterMode@12",
    "_grDitherMode@4",
    "_grSstControl@4",
    "_grSstWinClose@0",
    "_grSstStatus@0",
    "_grLfbWriteRegion@32",
    "_grSstVRetraceOn@0",
    "_grTexMaxAddress@4",
];

/// The functions' values the programs use.
const GR_RESOLUTION_320X240: u32 = 1;
const GR_RESOLUTION_512X384: u32 = 3;
const GR_RESOLUTION_640X400: u32 = 6;
const GR_RESOLUTION_640X480: u32 = 7;
const GR_RESOLUTION_800X600: u32 = 8;
const GR_RESOLUTION_1024X768: u32 = 12;
const GR_REFRESH_60HZ: u32 = 0;
const GR_COLORFORMAT_ARGB: u32 = 0;
const GR_ORIGIN_UPPER_LEFT: u32 = 0;
const GR_COLORCOMBINE_ITRGB: u32 = 2;
const GR_COLORCOMBINE_DECAL_TEXTURE: u32 = 4;
const GR_ALPHASOURCE_ITERATED_ALPHA: u32 = 1;
const GR_TEXTURECOMBINE_DECAL: u32 = 1;
const GR_DEPTHBUFFER_DISABLE: u32 = 0;
const GR_DITHER_DISABLE: u32 = 0;
const GR_DEPTHBUFFER_ZBUFFER: u32 = 1;
const GR_CMP_LESS: u32 = 1;
const GR_BLEND_ZERO: u32 = 0;
const GR_BLEND_SRC_ALPHA: u32 = 1;
const GR_BLEND_ONE: u32 = 4;
const GR_BLEND_ONE_MINUS_SRC_ALPHA: u32 = 5;
const GR_FOG_DISABLE: u32 = 0;
const GR_FOG_WITH_TABLE: u32 = 2;
const GR_BUFFER_FRONTBUFFER: u32 = 0;
const GR_BUFFER_BACKBUFFER: u32 = 1;
const GR_BUFFER_AUXBUFFER: u32 = 2;
const GR_LFB_READ_ONLY: u32 = 0;
const GR_LFB_WRITE_ONLY: u32 = 1;
const GR_LFBWRITEMODE_ANY: u32 = 0xFF;
const GR_MIPMAPLEVELMASK_BOTH: u32 = 3;

// The data's layout.

const RESULTS: u32 = 0x40;
const DONE: u32 = 0x140;
const HWCONFIG: u32 = 0x200;
const LFB_INFO: u32 = 0x300;
const TEX_INFO: u32 = 0x320;
const FOG_TABLE: u32 = 0x340;
/// The pixels read back, 16 bits each.
const PIXELS: u32 = 0x400;
/// A dword read through the locked frame buffer.
const LOCK_READ: u32 = 0x480;
/// The DirectDraw object's pointer.
const DDRAW: u32 = 0x490;
/// An 8x8 texture of 5-6-5 texels: blue on the left, red on the right.
const TEXELS: u32 = 0x500;
const VERTICES: u32 = 0x600;
const DATA_SIZE: usize = 0x1000;

fn put(data: &mut [u8], offset: u32, bytes: &[u8]) {
    data[offset as usize..offset as usize + bytes.len()].copy_from_slice(bytes);
}

fn put32(data: &mut [u8], offset: u32, value: u32) {
    put(data, offset, &value.to_le_bytes());
}

/// A GrVertex: x, y, z, r, g, b, ooz, a, oow, then texture unit 0's
/// sow, tow and oow and unit 1's.
#[derive(Clone, Copy, Default)]
struct V {
    x: f32,
    y: f32,
    rgb: [f32; 3],
    a: f32,
    ooz: f32,
    st: [f32; 2],
}

const VERTEX: u32 = 60;

fn put_vertex(data: &mut [u8], index: u32, v: V) {
    let floats = [
        v.x, v.y, 0.0, v.rgb[0], v.rgb[1], v.rgb[2], v.ooz, v.a, 1.0, v.st[0], v.st[1], 1.0,
        v.st[0], v.st[1], 1.0,
    ];
    for (i, f) in floats.iter().enumerate() {
        put32(data, VERTICES + VERTEX * index + 4 * i as u32, f.to_bits());
    }
}

/// An argument a program passes.
#[derive(Clone, Copy)]
enum Arg {
    I(u32),
    At(u32),
    /// Vertex `n`'s address.
    Vtx(u32),
}

struct Calls {
    next: u32,
}

impl Calls {
    /// Call `name` with `args`, its result kept; the result's place.
    fn call(
        &mut self,
        a: &mut CodeAssembler,
        l: &Layout,
        name: &str,
        args: &[Arg],
    ) -> Result<u32, IcedError> {
        for arg in args.iter().rev() {
            match *arg {
                Arg::I(v) => a.push(v as i32)?,
                Arg::At(o) => a.push(l.at(o) as i32)?,
                Arg::Vtx(n) => a.push(l.at(VERTICES + VERTEX * n) as i32)?,
            }
        }
        a.call(dword_ptr(l.iat[l.import(name)] as u64))?;
        a.mov(dword_ptr(l.at(RESULTS + 4 * self.next)), eax)?;
        self.next += 1;
        Ok(self.next - 1)
    }

    fn triangle(
        &mut self,
        a: &mut CodeAssembler,
        l: &Layout,
        first: u32,
    ) -> Result<u32, IcedError> {
        self.call(
            a,
            l,
            "_grDrawTriangle@12",
            &[Arg::Vtx(first), Arg::Vtx(first + 1), Arg::Vtx(first + 2)],
        )
    }

    /// Read pixel (x, y) of `buffer` into PIXELS slot `slot`.
    fn pixel(
        &mut self,
        a: &mut CodeAssembler,
        l: &Layout,
        buffer: u32,
        (x, y): (u32, u32),
        slot: u32,
    ) -> Result<u32, IcedError> {
        self.call(
            a,
            l,
            "_grLfbReadRegion@28",
            &[
                Arg::I(buffer),
                Arg::I(x),
                Arg::I(y),
                Arg::I(1),
                Arg::I(1),
                Arg::I(2),
                Arg::At(PIXELS + 2 * slot),
            ],
        )
    }
}

/// The end of a program: DONE set, and it spins.
fn finish(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    a.mov(dword_ptr(l.at(DONE)), 1)?;
    let mut again = a.create_label();
    a.set_label(&mut again)?;
    a.jmp(again)
}

fn result(cpu: &Cpu, data: u32, index: u32) -> u32 {
    peek(cpu, data + RESULTS + 4 * index)
}

fn pixel(cpu: &Cpu, data: u32, slot: u32) -> u16 {
    let dword = peek(cpu, data + PIXELS + 2 * (slot & !1));
    (dword >> (16 * (slot & 1))) as u16
}

/// A triangle `size` wide and high, its right angle at (x0, y0), the top
/// left.
fn tri(data: &mut [u8], first: u32, (x0, y0): (f32, f32), size: f32, v: V) {
    put_vertex(data, first, V { x: x0, y: y0, ..v });
    put_vertex(
        data,
        first + 1,
        V {
            x: x0 + size,
            y: y0,
            ..v
        },
    );
    put_vertex(
        data,
        first + 2,
        V {
            x: x0,
            y: y0 + size,
            ..v
        },
    );
}

const RED: [f32; 3] = [255.0, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 255.0, 0.0];
const BLUE: [f32; 3] = [0.0, 0.0, 255.0];

// Where each test draws, and the pixel it reads there.
const SHADED: (u32, u32) = (20, 20);
const GOURAUD: (u32, u32) = (120, 30);
const DEPTH: (u32, u32) = (220, 20);
const BLENDED: (u32, u32) = (320, 20);
const TEXTURED_LEFT: (u32, u32) = (410, 30);
const TEXTURED_RIGHT: (u32, u32) = (450, 30);
const FOGGED: (u32, u32) = (520, 20);
const CLEARED: (u32, u32) = (600, 400);

/// The program the drawing tests run: it opens a 640x480 display and
/// draws a flat triangle, a Gouraud-shaded one, three overlapping ones
/// with the depth test, a blended one, a textured square and a fogged
/// triangle, reads pixels of the back buffer, swaps, reads one of the
/// front buffer and one through the locked frame buffer.
fn drawing_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    // Vertices 0-2: red.
    let flat = V {
        rgb: RED,
        a: 255.0,
        ..V::default()
    };
    tri(&mut d, 0, (10.0, 10.0), 60.0, flat);
    // 3-5: red, green and blue corners.
    put_vertex(
        &mut d,
        3,
        V {
            x: 100.0,
            y: 10.0,
            rgb: RED,
            ..V::default()
        },
    );
    put_vertex(
        &mut d,
        4,
        V {
            x: 180.0,
            y: 10.0,
            rgb: GREEN,
            ..V::default()
        },
    );
    put_vertex(
        &mut d,
        5,
        V {
            x: 100.0,
            y: 90.0,
            rgb: BLUE,
            ..V::default()
        },
    );
    // 6-14: blue far, green near, red between.
    tri(
        &mut d,
        6,
        (210.0, 10.0),
        60.0,
        V {
            rgb: BLUE,
            ooz: 40000.0,
            ..V::default()
        },
    );
    tri(
        &mut d,
        9,
        (210.0, 10.0),
        60.0,
        V {
            rgb: GREEN,
            ooz: 20000.0,
            ..V::default()
        },
    );
    tri(
        &mut d,
        12,
        (210.0, 10.0),
        60.0,
        V {
            rgb: RED,
            ooz: 30000.0,
            ..V::default()
        },
    );
    // 15-20: red, then white at half alpha over it.
    tri(&mut d, 15, (310.0, 10.0), 60.0, flat);
    tri(
        &mut d,
        18,
        (310.0, 10.0),
        60.0,
        V {
            rgb: [255.0; 3],
            a: 128.0,
            ..V::default()
        },
    );
    // 21-26: a 64-pixel square, the texture's 256 by 256 over it.
    let corner = |x: f32, y: f32| V {
        x: 400.0 + x * 64.0,
        y: 10.0 + y * 64.0,
        st: [x * 256.0, y * 256.0],
        ..V::default()
    };
    for (i, (x, y)) in [(0., 0.), (1., 0.), (1., 1.), (0., 0.), (1., 1.), (0., 1.)]
        .into_iter()
        .enumerate()
    {
        put_vertex(&mut d, 21 + i as u32, corner(x, y));
    }
    // 27-29: red under blue fog.
    tri(&mut d, 27, (510.0, 10.0), 60.0, flat);
    for i in 0..64 {
        d[(FOG_TABLE + i) as usize] = 255;
    }
    // The texture: an 8x8 level (GR_LOD_8), square, 5-6-5.
    for t in 0..8u32 {
        for s in 0..8u32 {
            let texel: u16 = if s < 4 { 0x001F } else { 0xF800 };
            put(&mut d, TEXELS + 2 * (t * 8 + s), &texel.to_le_bytes());
        }
    }
    for (i, v) in [5u32, 5, 3, 0xA].iter().enumerate() {
        put32(&mut d, TEX_INFO + 4 * i as u32, *v);
    }
    put32(&mut d, LFB_INFO, 20);
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        c.call(a, l, "_grGlideInit@0", &[])?;
        c.call(a, l, "_grSstQueryHardware@4", &[Arg::At(HWCONFIG)])?;
        c.call(a, l, "_grSstSelect@4", &[Arg::I(0)])?;
        c.call(
            a,
            l,
            "_grSstWinOpen@28",
            &[
                Arg::I(0),
                Arg::I(GR_RESOLUTION_640X480),
                Arg::I(GR_REFRESH_60HZ),
                Arg::I(GR_COLORFORMAT_ARGB),
                Arg::I(GR_ORIGIN_UPPER_LEFT),
                Arg::I(2),
                Arg::I(1),
            ],
        )?;
        c.call(a, l, "_grSstScreenWidth@0", &[])?;
        // Exact colours, and depth buffering on until the depth test is
        // done, so the clear clears the depth buffer.
        c.call(a, l, "_grDitherMode@4", &[Arg::I(GR_DITHER_DISABLE)])?;
        c.call(
            a,
            l,
            "_grDepthBufferMode@4",
            &[Arg::I(GR_DEPTHBUFFER_ZBUFFER)],
        )?;
        c.call(a, l, "_grDepthBufferFunction@4", &[Arg::I(GR_CMP_LESS)])?;
        c.call(a, l, "_grDepthMask@4", &[Arg::I(1)])?;
        // Grey everywhere.
        c.call(
            a,
            l,
            "_grBufferClear@12",
            &[Arg::I(0x0080_8080), Arg::I(0), Arg::I(0xFFFF)],
        )?;
        c.call(
            a,
            l,
            "_guColorCombineFunction@4",
            &[Arg::I(GR_COLORCOMBINE_ITRGB)],
        )?;
        c.triangle(a, l, 0)?;
        c.triangle(a, l, 3)?;
        // The depth test.
        c.triangle(a, l, 6)?;
        c.triangle(a, l, 9)?;
        c.triangle(a, l, 12)?;
        c.call(a, l, "_grDepthMask@4", &[Arg::I(0)])?;
        c.call(
            a,
            l,
            "_grDepthBufferMode@4",
            &[Arg::I(GR_DEPTHBUFFER_DISABLE)],
        )?;
        // Blending.
        c.triangle(a, l, 15)?;
        c.call(
            a,
            l,
            "_guAlphaSource@4",
            &[Arg::I(GR_ALPHASOURCE_ITERATED_ALPHA)],
        )?;
        c.call(
            a,
            l,
            "_grAlphaBlendFunction@16",
            &[
                Arg::I(GR_BLEND_SRC_ALPHA),
                Arg::I(GR_BLEND_ONE_MINUS_SRC_ALPHA),
                Arg::I(GR_BLEND_ONE),
                Arg::I(GR_BLEND_ZERO),
            ],
        )?;
        c.triangle(a, l, 18)?;
        c.call(
            a,
            l,
            "_grAlphaBlendFunction@16",
            &[
                Arg::I(GR_BLEND_ONE),
                Arg::I(GR_BLEND_ZERO),
                Arg::I(GR_BLEND_ONE),
                Arg::I(GR_BLEND_ZERO),
            ],
        )?;
        // The texture, at the start of texture unit 0's memory.
        let start = c.call(a, l, "_grTexMinAddress@4", &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(TEX_INFO + 16)), l.at(TEXELS) as i32)?;
        a.mov(eax, dword_ptr(l.at(RESULTS + 4 * start)))?;
        a.push(l.at(TEX_INFO) as i32)?;
        a.push(GR_MIPMAPLEVELMASK_BOTH as i32)?;
        a.push(eax)?;
        a.push(0)?;
        a.call(dword_ptr(l.iat[l.import("_grTexDownloadMipMap@16")] as u64))?;
        a.mov(eax, dword_ptr(l.at(RESULTS + 4 * start)))?;
        a.push(l.at(TEX_INFO) as i32)?;
        a.push(GR_MIPMAPLEVELMASK_BOTH as i32)?;
        a.push(eax)?;
        a.push(0)?;
        a.call(dword_ptr(l.iat[l.import("_grTexSource@16")] as u64))?;
        c.call(
            a,
            l,
            "_grTexFilterMode@12",
            &[Arg::I(0), Arg::I(0), Arg::I(0)],
        )?;
        c.call(
            a,
            l,
            "_guTexCombineFunction@8",
            &[Arg::I(0), Arg::I(GR_TEXTURECOMBINE_DECAL)],
        )?;
        c.call(
            a,
            l,
            "_guColorCombineFunction@4",
            &[Arg::I(GR_COLORCOMBINE_DECAL_TEXTURE)],
        )?;
        c.triangle(a, l, 21)?;
        c.triangle(a, l, 24)?;
        c.call(
            a,
            l,
            "_guColorCombineFunction@4",
            &[Arg::I(GR_COLORCOMBINE_ITRGB)],
        )?;
        // Fog.
        c.call(a, l, "_grFogColorValue@4", &[Arg::I(0x0000_00FF)])?;
        c.call(a, l, "_grFogTable@4", &[Arg::At(FOG_TABLE)])?;
        c.call(a, l, "_grFogMode@4", &[Arg::I(GR_FOG_WITH_TABLE)])?;
        c.triangle(a, l, 27)?;
        c.call(a, l, "_grFogMode@4", &[Arg::I(GR_FOG_DISABLE)])?;
        // The pixels, from the back buffer.
        let points = [
            SHADED,
            GOURAUD,
            DEPTH,
            BLENDED,
            TEXTURED_LEFT,
            TEXTURED_RIGHT,
            FOGGED,
            CLEARED,
        ];
        for (slot, p) in points.into_iter().enumerate() {
            c.pixel(a, l, GR_BUFFER_BACKBUFFER, p, slot as u32)?;
        }
        // Swap, wait for it, and read the front buffer.
        c.call(a, l, "_grBufferSwap@4", &[Arg::I(1)])?;
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.call(dword_ptr(l.iat[l.import("_grBufferNumPending@0")] as u64))?;
        a.test(eax, eax)?;
        a.jnz(wait)?;
        c.pixel(a, l, GR_BUFFER_FRONTBUFFER, SHADED, 8)?;
        // The front buffer through a lock: the dword at the shaded pixel.
        c.call(
            a,
            l,
            "_grLfbLock@24",
            &[
                Arg::I(GR_LFB_READ_ONLY),
                Arg::I(GR_BUFFER_FRONTBUFFER),
                Arg::I(GR_LFBWRITEMODE_ANY),
                Arg::I(GR_ORIGIN_UPPER_LEFT),
                Arg::I(0),
                Arg::At(LFB_INFO),
            ],
        )?;
        a.mov(eax, dword_ptr(l.at(LFB_INFO + 8)))?;
        a.imul_3(eax, eax, SHADED.1 as i32)?;
        a.add(eax, dword_ptr(l.at(LFB_INFO + 4)))?;
        a.mov(eax, dword_ptr(eax + 2 * SHADED.0))?;
        a.mov(dword_ptr(l.at(LOCK_READ)), eax)?;
        c.call(
            a,
            l,
            "_grLfbUnlock@8",
            &[Arg::I(GR_LFB_READ_ONLY), Arg::I(GR_BUFFER_FRONTBUFFER)],
        )?;
        finish(a, l)
    })
}

// The places of the results the tests look at.
const R_QUERY: u32 = 1;
const R_OPEN: u32 = 3;
const R_WIDTH: u32 = 4;

/// A 5-6-5 pixel's red, green and blue.
fn rgb(p: u16) -> (u16, u16, u16) {
    (p >> 11, (p >> 5) & 0x3F, p & 0x1F)
}

/// `memory`: the frame buffer and texture unit megabytes the board
/// reports.
fn draws(test: &str, board: Board, memory: (u32, u32)) {
    let (program, data) = drawing_program();
    let mut cpu = machine(test, Some(board), program);
    run_until_done(&mut cpu, data);
    assert_eq!(result(&cpu, data, R_QUERY), 1, "grSstQueryHardware");
    assert_eq!(peek(&cpu, data + HWCONFIG), 1, "one board");
    let config = |i: u32| peek(&cpu, data + HWCONFIG + 4 * i);
    assert_eq!(config(1), 0, "shows as a Voodoo Graphics, as in Glide 2");
    assert_eq!((config(2), config(7)), memory, "fbRam and tmuRam");
    assert_eq!(result(&cpu, data, R_OPEN), 1, "grSstWinOpen");
    assert_eq!(result(&cpu, data, R_WIDTH), 640);
    let p = |slot| pixel(&cpu, data, slot);
    assert_eq!(p(0), 0xF800, "the flat triangle");
    let (r, g, b) = rgb(p(1));
    assert!(r > 0 && g > 0 && b > 0, "Gouraud shading: {:04X}", p(1));
    assert_eq!(p(2), 0x07E0, "the depth test keeps the nearest");
    let (r, g, b) = rgb(p(3));
    assert!(
        r == 31 && (28..=36).contains(&g) && (14..=18).contains(&b),
        "blending: {:04X}",
        p(3)
    );
    assert_eq!(p(4), 0x001F, "the texture's left half");
    assert_eq!(p(5), 0xF800, "the texture's right half");
    assert_eq!(p(6), 0x001F, "fog");
    assert_eq!(p(7), 0x8410, "the clear");
    assert_eq!(p(8), 0xF800, "after the swap, in the front buffer");
    let locked = peek(&cpu, data + LOCK_READ) as u16;
    assert_eq!(locked, 0xF800, "through the locked frame buffer");
}

#[test]
fn glide_draws_on_a_voodoo_graphics() {
    draws("voodoo1", Board::Standard, (2, 2));
}

#[test]
fn glide_draws_on_a_voodoo2() {
    draws("voodoo2", Board::Voodoo2, (4, 2));
}

#[test]
fn glide_draws_on_a_voodoo3() {
    draws("voodoo3", Board::Voodoo3, (12, 2));
}

/// A program that asks for the card and tries to open it.
fn query_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    tri(&mut d, 0, (10.0, 10.0), 60.0, V::default());
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        c.call(a, l, "_grGlideInit@0", &[])?;
        c.call(a, l, "_grSstQueryHardware@4", &[Arg::At(HWCONFIG)])?;
        c.call(a, l, "_grSstSelect@4", &[Arg::I(0)])?;
        c.call(
            a,
            l,
            "_grSstWinOpen@28",
            &[
                Arg::I(0),
                Arg::I(GR_RESOLUTION_640X480),
                Arg::I(GR_REFRESH_60HZ),
                Arg::I(GR_COLORFORMAT_ARGB),
                Arg::I(GR_ORIGIN_UPPER_LEFT),
                Arg::I(2),
                Arg::I(1),
            ],
        )?;
        c.triangle(a, l, 0)?;
        c.call(a, l, "_grGlideShutdown@0", &[])?;
        finish(a, l)
    })
}

#[test]
fn without_a_3dfx_card_there_is_no_glide() {
    // As on Windows without 3dfx's driver: no GLIDE2X.DLL, and a program
    // that imports it doesn't start.
    let (program, _) = query_program();
    let mut cpu = machine("none", None, program);
    run_to_exit(&mut cpu);
    assert_eq!(cpu.errorlevel, 1);
    assert!(printed(&cpu).contains("GLIDE2X.DLL"), "{}", printed(&cpu));
}

/// A program that opens the card and reads its status (grSstStatus).
fn status_program() -> (Vec<u8>, u32) {
    let d = vec![0u8; DATA_SIZE];
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        open_card(&mut c, a, l, GR_RESOLUTION_640X480)?;
        c.call(a, l, "_grSstStatus@0", &[])?;
        finish(a, l)
    })
}

/// grSstStatus's value on `board`, open at 640x480, with no swap waiting.
fn idle_status(test: &str, board: Board) -> u32 {
    let (program, data) = status_program();
    let mut cpu = machine(test, Some(board), program);
    run_until_done(&mut cpu, data);
    result(&cpu, data, 3)
}

#[test]
fn gr_sst_status_has_the_memory_fifo_free_on_every_card() {
    // A Voodoo Graphics' status register has the free entries of its
    // memory FIFO in bits 12-27, and games made for it wait on them
    // (Hardcore 4x4 loops until at most 4000h are in use). A Banshee's
    // or Voodoo3's register has no such field, and 3dfx's Glide 2 for
    // them sets the bits in grSstStatus: `status |= (0xffff << 0xc)` in
    // the h3 tree's gsst.c, which also clears bits 28-31 and puts the
    // pending swaps in bits 28-30. The busy bits aren't checked: on a
    // Banshee or Voodoo3 they show whether the workers have drawn the
    // clears of grSstWinOpen yet, which depends on the host.
    for (test, board) in [
        ("status-voodoo1", Board::Standard),
        ("status-voodoo2", Board::Voodoo2),
        ("status-banshee", Board::Banshee),
        ("status-voodoo3", Board::Voodoo3),
    ] {
        let status = idle_status(test, board);
        assert_eq!(status >> 12 & 0xFFFF, 0xFFFF, "{test}: {status:08X}");
        assert_eq!(status >> 28, 0, "{test}: {status:08X}");
    }
}

/// A program that opens the card and waits with grSstVRetraceOn for three
/// retraces to begin and end, as Test Drive 4 does after its opening film.
/// It counts its calls in a register, and leaves the count in result 0.
fn retrace_program() -> (Vec<u8>, u32) {
    let d = vec![0u8; DATA_SIZE];
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        open_card(&mut c, a, l, GR_RESOLUTION_640X480)?;
        a.mov(esi, 3)?;
        a.xor(edi, edi)?;
        let mut round = a.create_label();
        a.set_label(&mut round)?;
        a.nop()?;
        for on in [1, 0] {
            let mut again = a.create_label();
            a.set_label(&mut again)?;
            a.call(dword_ptr(l.iat[l.import("_grSstVRetraceOn@0")] as u64))?;
            a.inc(edi)?;
            a.cmp(eax, on)?;
            a.jne(again)?;
        }
        a.dec(esi)?;
        a.jnz(round)?;
        a.mov(dword_ptr(l.at(RESULTS)), edi)?;
        finish(a, l)
    })
}

/// The passes of a loop that waits with grSstVRetraceOn are skipped up to
/// the retrace's next edge, and the program counts as many of them as when
/// they all run. (The count is in a register, which moves on in each pass.)
#[test]
fn a_gr_sst_v_retrace_on_poll_loop_is_skipped() {
    for board in [Board::Voodoo2, Board::Voodoo3] {
        let (program, data) = retrace_program();
        let start = |name: &str, core, skip| {
            let test = format!("retrace-{board:?}-{name}");
            let mut cpu = machine(&test, Some(board), program.clone());
            cpu.core = core;
            cpu.bus.observe.enabled = skip;
            cpu
        };
        let day = chrono::NaiveDate::from_ymd_opt(1998, 4, 11);
        rust_dos::hosttime::fix(day.and_then(|d| d.and_hms_opt(12, 0, 0)));
        let mut plain = start("plain", CoreMode::Normal, false);
        let mut skipping = start("skipping", CoreMode::Dynamic, true);
        let paged = |cpu: &Cpu| cpu.cr0 & 0x8000_0001 == 0x8000_0001;
        // (The loop the program ends with is skipped as well, on its own.)
        let mut done = false;
        for _ in 0..3000 {
            dyndiff::lockstep(&mut plain, &mut skipping, 1, 2_003, |_, _| {})
                .unwrap_or_else(|e| panic!("{board:?}: {e}"));
            done = paged(&plain) && peek(&plain, data + DONE) == 1;
            if done {
                break;
            }
        }
        assert!(done, "{board:?}: it didn't finish");
        // A pass has the call, the stub's trap and four other instructions.
        let passes = result(&plain, data, 0) as u64;
        let stats = skipping.bus.observe.stats;
        assert!(stats.skipped > 3 * passes, "{board:?}, {passes} passes: {stats:?}");
    }
}

/// A program that opens the card, clears and swaps, and ends without
/// grSstWinClose or grGlideShutdown.
fn leaving_program() -> (Vec<u8>, u32) {
    let d = vec![0u8; DATA_SIZE];
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        c.call(a, l, "_grGlideInit@0", &[])?;
        c.call(a, l, "_grSstQueryHardware@4", &[Arg::At(HWCONFIG)])?;
        c.call(
            a,
            l,
            "_grSstWinOpen@28",
            &[
                Arg::I(0),
                Arg::I(GR_RESOLUTION_640X480),
                Arg::I(GR_REFRESH_60HZ),
                Arg::I(GR_COLORFORMAT_ARGB),
                Arg::I(GR_ORIGIN_UPPER_LEFT),
                Arg::I(2),
                Arg::I(1),
            ],
        )?;
        c.call(
            a,
            l,
            "_grBufferClear@12",
            &[Arg::I(0x00FF_0000), Arg::I(0), Arg::I(0)],
        )?;
        c.call(a, l, "_grBufferSwap@4", &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(DONE)), 1)?;
        // A while for the test to see the card open.
        a.mov(ecx, 2_000_000)?;
        let mut spin = a.create_label();
        a.set_label(&mut spin)?;
        a.dec(ecx)?;
        a.jnz(spin)?;
        a.push(0)?;
        a.call(dword_ptr(l.iat[GLIDE.len()] as u64))?;
        a.int3()
    })
}

/// The start of the grSstControl programs: the card open at
/// `resolution`.
fn open_card(
    c: &mut Calls,
    a: &mut CodeAssembler,
    l: &Layout,
    resolution: u32,
) -> Result<(), IcedError> {
    c.call(a, l, "_grGlideInit@0", &[])?;
    c.call(a, l, "_grSstQueryHardware@4", &[Arg::At(HWCONFIG)])?;
    c.call(
        a,
        l,
        "_grSstWinOpen@28",
        &[
            Arg::I(0),
            Arg::I(resolution),
            Arg::I(GR_REFRESH_60HZ),
            Arg::I(GR_COLORFORMAT_ARGB),
            Arg::I(GR_ORIGIN_UPPER_LEFT),
            Arg::I(2),
            Arg::I(1),
        ],
    )?;
    Ok(())
}

/// SetDisplayMode to 320x240x8, through a new DirectDraw object.
fn directdraw_mode(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    const SET_DISPLAY_MODE: i32 = 21;
    a.push(0)?;
    a.push(l.at(DDRAW) as i32)?;
    a.push(0)?;
    a.call(dword_ptr(l.iat[GLIDE.len() + 1] as u64))?;
    a.push(8)?;
    a.push(240)?;
    a.push(320)?;
    a.mov(eax, dword_ptr(l.at(DDRAW)))?;
    a.push(eax)?;
    a.mov(eax, dword_ptr(eax))?;
    a.call(dword_ptr(eax + 4 * SET_DISPLAY_MODE))
}

/// Call the USER32 function `index` of `USER` with `args`.
fn user_call(
    a: &mut CodeAssembler,
    l: &Layout,
    index: usize,
    args: &[i32],
) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg)?;
    }
    a.call(dword_ptr(l.iat[GLIDE.len() + 3 + index] as u64))
}

/// Where `window_program` keeps its window's class name, and its
/// rectangle, the screen's width and the window's extended style at each
/// step.
const CLASS: u32 = 0x800;
const RECTS: u32 = 0x820;
const WIDTHS: u32 = 0x860;
const EX_STYLES: u32 = 0x870;
const WS_EX_TOPMOST: u32 = 8;

/// The calls with which `window_program` closes the card.
type Close = fn(&mut Calls, &mut CodeAssembler, &Layout) -> Result<u32, IcedError>;

/// A program with a popup window at 10,20 of `size`, which logs the
/// window's rectangle, SM_CXSCREEN and the window's extended style, tries
/// to open the card on a window that isn't there, opens it at 640x480,
/// logs, closes it with `close` and logs again.
fn window_program(size: (i32, i32), close: Close) -> (Vec<u8>, u32) {
    const WS_POPUP_VISIBLE: i32 = 0x9000_0000u32 as i32;
    const GWL_EXSTYLE: i32 = -20;
    let mut d = vec![0u8; DATA_SIZE];
    put(&mut d, CLASS, b"STATIC\0");
    program(&d, |a, l| {
        let log = |a: &mut CodeAssembler, step: u32| {
            a.push(l.at(RECTS + 16 * step) as i32)?;
            a.push(ebx)?;
            a.call(dword_ptr(l.iat[GLIDE.len() + 4] as u64))?;
            user_call(a, l, 2, &[0])?;
            a.mov(dword_ptr(l.at(WIDTHS + 4 * step)), eax)?;
            a.push(GWL_EXSTYLE)?;
            a.push(ebx)?;
            a.call(dword_ptr(l.iat[GLIDE.len() + 6] as u64))?;
            a.mov(dword_ptr(l.at(EX_STYLES + 4 * step)), eax)
        };
        let (class, style) = (l.at(CLASS) as i32, WS_POPUP_VISIBLE);
        let (w, h) = size;
        let args = [0, class, class, style, 10, 20, w, h, 0, 0, 0, 0];
        user_call(a, l, 0, &args)?;
        a.mov(ebx, eax)?;
        log(a, 0)?;
        let mut c = Calls { next: 0 };
        c.call(a, l, "_grGlideInit@0", &[])?;
        let none = [0x1234, GR_RESOLUTION_640X480, 0, 0, 0, 2, 0].map(Arg::I);
        c.call(a, l, "_grSstWinOpen@28", &none)?;
        open_card(&mut c, a, l, GR_RESOLUTION_640X480)?;
        log(a, 1)?;
        close(&mut c, a, l)?;
        log(a, 2)?;
        stay(a, l)
    })
}

/// On an 800x600 desktop, Glide on a Voodoo3 makes the program's window as
/// large as its 640x480 mode before grSstWinOpen returns. The window covers
/// the desktop once Glide is closed, whatever size it had before
/// (fixtures/probe-glide-screen): with grSstWinClose, also after
/// grSstControl gave the display back, and with grGlideShutdown alone. It
/// also does while grSstControl has the display given back, and is as large
/// as Glide's mode again once Glide takes it. The window is topmost while
/// Glide's picture shows. A handle that is no window gets no display. On a
/// Voodoo2 the window and Windows' screen stay as they are.
#[test]
fn glide_makes_the_window_as_large_as_a_voodoo3s_mode() {
    let steps = |test: &str, board: Board, size: (i32, i32), close: Close| {
        let voodoo2 = matches!(board, Board::Voodoo2);
        let (program, data) = window_program(size, close);
        let mut cpu = machine(test, Some(board), program);
        cpu.bus.win32.desktop = rust_dos::config::DesktopSize::Svga;
        run_until_done(&mut cpu, data);
        assert_eq!(result(&cpu, data, 1), voodoo2 as u32, "{test}: no window");
        [0, 1, 2].map(|step| {
            let rect = [0, 1, 2, 3].map(|i| peek(&cpu, data + RECTS + 16 * step + 4 * i));
            let shown = peek(&cpu, data + WIDTHS + 4 * step) == 640;
            let ex_style = peek(&cpu, data + EX_STYLES + 4 * step);
            assert_eq!(ex_style & WS_EX_TOPMOST != 0, shown, "{test}: topmost");
            (rect, peek(&cpu, data + WIDTHS + 4 * step))
        })
    };
    let close: Close = |c, a, l| c.call(a, l, "_grSstWinClose@0", &[]);
    let shutdown: Close = |c, a, l| c.call(a, l, "_grGlideShutdown@0", &[]);
    let away: Close = |c, a, l| {
        c.call(a, l, "_grSstControl@4", &[Arg::I(GR_CONTROL_DEACTIVATE)])?;
        c.call(a, l, "_grSstWinClose@0", &[])
    };
    let off: Close = |c, a, l| c.call(a, l, "_grSstControl@4", &[Arg::I(GR_CONTROL_DEACTIVATE)]);
    let on_again: Close = |c, a, l| {
        c.call(a, l, "_grSstControl@4", &[Arg::I(GR_CONTROL_DEACTIVATE)])?;
        c.call(a, l, "_grSstControl@4", &[Arg::I(GR_CONTROL_ACTIVATE)])
    };
    for (test, size, close) in [
        ("window_v3", (700, 500), close),
        ("window_v3_small", (300, 200), close),
        ("window_v3_shutdown", (700, 500), shutdown),
        ("window_v3_away", (700, 500), away),
        ("window_v3_off", (700, 500), off),
    ] {
        let [first, open, closed] = steps(test, Board::Voodoo3, size, close);
        let (right, bottom) = (10 + size.0 as u32, 20 + size.1 as u32);
        assert_eq!(first, ([10, 20, right, bottom], 800), "{test}");
        assert_eq!(open, ([0, 0, 640, 480], 640), "{test}");
        assert_eq!(closed, ([0, 0, 800, 600], 800), "{test}");
    }
    let [_, open, again] = steps("window_v3_on", Board::Voodoo3, (700, 500), on_again);
    assert_eq!(open, ([0, 0, 640, 480], 640));
    assert_eq!(again, open);

    let [first, open, closed] = steps("window_v2", Board::Voodoo2, (700, 500), close);
    assert_eq!(first, ([10, 20, 710, 520], 800));
    assert_eq!(open, first);
    assert_eq!(closed, first);
}

/// A window minimized while Glide is open keeps its minimized place and
/// size when Glide closes and gives the 800x600 desktop back, and it is
/// restored to Glide's 640x480 (fixtures/probe-glide-screen/glmin.c).
/// Resized to the desktop's 800x600, it covered the lower part of the
/// desktop with a grey box: GTA 2 minimizes itself like that for its
/// Options.
#[test]
fn closing_glide_leaves_a_minimized_window_as_it_is() {
    const SW_SHOWMINNOACTIVE: i32 = 7;
    const SW_RESTORE: i32 = 9;
    fn show(a: &mut CodeAssembler, l: &Layout, cmd: i32) -> Result<(), IcedError> {
        a.push(cmd)?;
        a.push(ebx)?;
        a.call(dword_ptr(l.iat[GLIDE.len() + 7] as u64))
    }
    let shut: Close = |c, a, l| {
        show(a, l, SW_SHOWMINNOACTIVE)?;
        c.call(a, l, "_grSstWinClose@0", &[])
    };
    let restored: Close = |c, a, l| {
        show(a, l, SW_SHOWMINNOACTIVE)?;
        let closed = c.call(a, l, "_grSstWinClose@0", &[])?;
        show(a, l, SW_RESTORE)?;
        Ok(closed)
    };
    let after = |test: &str, close: Close| {
        let (program, data) = window_program((300, 200), close);
        let mut cpu = machine(test, Some(Board::Voodoo3), program);
        cpu.bus.win32.desktop = rust_dos::config::DesktopSize::Svga;
        run_until_done(&mut cpu, data);
        assert_eq!(peek(&cpu, data + WIDTHS + 8), 800, "{test}: the desktop");
        let topmost = peek(&cpu, data + EX_STYLES + 8) & 0x8;
        assert_eq!(topmost, 0, "{test}: WS_EX_TOPMOST");
        [0, 1, 2, 3].map(|i| peek(&cpu, data + RECTS + 32 + 4 * i))
    };
    // At the bottom left of Glide's 640x480.
    assert_eq!(after("window_v3_min", shut), [0, 456, 160, 480]);
    assert_eq!(after("window_v3_min_restored", restored), [0, 0, 640, 480]);
}

/// A console program that imports only Glide, and has no USER32.DLL to tell
/// the windows with, opens and closes a Voodoo3's 640x480 on an 800x600
/// desktop. A call into USER32's image without the DLL there would fault.
#[test]
fn a_program_without_user32_opens_and_closes_a_voodoo3() {
    let glide: Vec<Imp> = GLIDE.iter().map(|n| Imp::Name(n)).collect();
    let d = vec![0u8; DATA_SIZE];
    let imports: [(&str, &[Imp]); 1] = [("GLIDE2X.DLL", &glide)];
    let (program, data) = program_importing(&imports, GLIDE, &d, |a, l| {
        let mut c = Calls { next: 0 };
        open_card(&mut c, a, l, GR_RESOLUTION_640X480)?;
        c.call(a, l, "_grSstWinClose@0", &[])?;
        stay(a, l)
    });
    let mut cpu = machine("no_user32", Some(Board::Voodoo3), program);
    cpu.bus.win32.desktop = rust_dos::config::DesktopSize::Svga;
    run_until_done(&mut cpu, data);
    assert_eq!(result(&cpu, data, 2), 1, "grSstWinOpen");
}

/// The end of a grSstControl program: DONE set, and it stays, with the
/// card open, until the test is done with it.
fn stay(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    a.mov(dword_ptr(l.at(DONE)), 1)?;
    let mut spin = a.create_label();
    a.set_label(&mut spin)?;
    a.jmp(spin)
}

/// A program that opens the card and calls grSstControl with each of
/// `codes`.
fn control_program(codes: &'static [u32]) -> (Vec<u8>, u32) {
    let d = vec![0u8; DATA_SIZE];
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        open_card(&mut c, a, l, GR_RESOLUTION_640X480)?;
        for &code in codes {
            c.call(a, l, "_grSstControl@4", &[Arg::I(code)])?;
        }
        stay(a, l)
    })
}

/// A program that opens the card, sets a DirectDraw mode, which ends
/// Glide's, and calls grSstControl with each of `codes`.
fn mode_then_control_program(codes: &'static [u32]) -> (Vec<u8>, u32) {
    let d = vec![0u8; DATA_SIZE];
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        open_card(&mut c, a, l, GR_RESOLUTION_640X480)?;
        directdraw_mode(a, l)?;
        for &code in codes {
            c.call(a, l, "_grSstControl@4", &[Arg::I(code)])?;
        }
        stay(a, l)
    })
}

/// The rows of a 640x480 buffer that `overflow_program` writes past its
/// end: the first, the last that Myth: The Fallen Lords clears, one past
/// the memory's end for the upper buffer, and the aperture's last for Glide
/// 3's upper buffer (4396 rows from the first buffer's start to the
/// aperture's end, 480 of them in front of the upper buffer).
const OVERFLOW: [u32; 4] = [480, 599, 1000, 3915];
/// The pixel the program writes `OVERFLOW[i]` of the front buffer with,
/// and 16 more for the back buffer.
const OVERFLOW_PIXEL: u32 = 0x5A01;

/// A program that opens a 640x480 display of two buffers and no auxiliary
/// one through `dll`, clears it, writes OVERFLOW's rows of each buffer
/// through a lock, and reads the first pixel of `upper`, the one behind the
/// other in the memory, back through one. Its result 3 is grTexMaxAddress.
fn overflow_program(dll: &str, names: &'static [&'static str], upper: u32) -> (Vec<u8>, u32) {
    let d = vec![0u8; DATA_SIZE];
    program_of(dll, names, &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.call(a, l, "_grGlideInit@0", &[])?;
        c.call(a, l, "_grSstSelect@4", &[Arg::I(0)])?;
        let open = [
            Arg::I(0),
            Arg::I(GR_RESOLUTION_640X480),
            Arg::I(GR_REFRESH_60HZ),
            Arg::I(GR_COLORFORMAT_ARGB),
            Arg::I(GR_ORIGIN_UPPER_LEFT),
            Arg::I(2),
            Arg::I(0),
        ];
        c.call(a, l, "_grSstWinOpen@28", &open)?;
        c.call(a, l, "_grTexMaxAddress@4", &[Arg::I(1)])?;
        c.call(a, l, "_grBufferClear@12", &[Arg::I(0); 3])?;
        a.mov(dword_ptr(l.at(LFB_INFO)), 20)?;
        let lock = |c: &mut Calls, a: &mut CodeAssembler, kind: u32, buffer: u32| {
            let args = [
                Arg::I(kind),
                Arg::I(buffer),
                Arg::I(0),
                Arg::I(GR_ORIGIN_UPPER_LEFT),
                Arg::I(0),
                Arg::At(LFB_INFO),
            ];
            c.call(a, l, "_grLfbLock@24", &args)
        };
        for buffer in [GR_BUFFER_FRONTBUFFER, GR_BUFFER_BACKBUFFER] {
            lock(&mut c, a, GR_LFB_WRITE_ONLY, buffer)?;
            for (i, row) in OVERFLOW.into_iter().enumerate() {
                a.imul_3(eax, dword_ptr(l.at(LFB_INFO + 8)), row as i32)?;
                a.add(eax, dword_ptr(l.at(LFB_INFO + 4)))?;
                let pixel = OVERFLOW_PIXEL + 16 * buffer + i as u32;
                a.mov(dword_ptr(eax), pixel as i32)?;
            }
            let args = [Arg::I(GR_LFB_WRITE_ONLY), Arg::I(buffer)];
            c.call(a, l, "_grLfbUnlock@8", &args)?;
        }
        lock(&mut c, a, GR_LFB_READ_ONLY, upper)?;
        a.mov(eax, dword_ptr(l.at(LFB_INFO + 4)))?;
        a.mov(eax, dword_ptr(eax))?;
        a.mov(dword_ptr(l.at(LOCK_READ)), eax)?;
        stay(a, l)
    })
}

/// Rows written past a buffer's end through a lock, as Myth: The Fallen
/// Lords writes them, don't fault and are the rows of what is next in the
/// memory, as with 3dfx's driver on a Voodoo3
/// (`fixtures/probe-glide-lfb-extent`): the next buffer, and behind the last
/// one the free room of an auxiliary buffer with Glide 2. At first the
/// upper buffer is the front one with Glide 2 and the back one with Glide
/// 3. Nothing of the desktop's picture, at the memory's start, changes.
#[test]
fn rows_past_a_locked_buffers_end_are_the_next_buffers() {
    // The driver's lfbMemoryConfig and grTexMaxAddress, its upper buffer,
    // and how many of that one's rows past its end the memory has.
    let (front, back) = (GR_BUFFER_FRONTBUFFER, GR_BUFFER_BACKBUFFER);
    let glide2 = ("GLIDE2X.DLL", GLIDE, 0xE3C, 0x69_E7F0, front, 2);
    let glide3 = ("GLIDE3X.DLL", GLIDE3, 0xED4, 0x6E_A7F0, back, 0);
    for (dll, names, start, textures, upper, kept) in [glide2, glide3] {
        for board in [Board::Voodoo3, Board::Banshee] {
            let (program, data) = overflow_program(dll, names, upper);
            let test = format!("overflow_{}_{board:?}", &dll[..6]);
            let mut cpu = machine(&test, Some(board), program);
            run_until_done(&mut cpu, data);
            let what = format!("{dll}, {board:?}");
            assert_ne!(result(&cpu, data, 2), 0, "{what}: opened");
            if board == Board::Voodoo3 {
                assert_eq!(result(&cpu, data, 3), textures, "{what}: textures");
            }
            assert_eq!(
                peek(&cpu, data + LOCK_READ),
                OVERFLOW_PIXEL + 16 * (1 - upper),
                "{what}: the lower buffer's row 480"
            );
            let card = cpu.bus.voodoo.as_ref().unwrap();
            let config = card.banshee().unwrap().reg(LFB_MEMORY_CONFIG);
            assert_eq!(config & 0x1FFF, start, "{what}: the first buffer");
            let mut memory = vec![0u8; 16 << 20];
            card.banshee_memory_read(0, &mut memory);
            // A row's address in the upper buffer: 10 tiles of 32 rows.
            let first = ((start as usize) << 12) + 10 * 4096 * 15;
            for (i, row) in OVERFLOW.into_iter().enumerate().take(kept) {
                let row = row as usize;
                let at = first + row / 32 * 10 * 4096 + row % 32 * 128;
                let pixel = u32::from_le_bytes(memory[at..at + 4].try_into().unwrap());
                let written = OVERFLOW_PIXEL + 16 * upper + i as u32;
                assert_eq!(pixel, written, "{what}: the upper buffer's row {row}");
            }
            let desktop = &memory[..640 * 480 * 2];
            assert!(desktop.iter().all(|&b| b == 0), "{what}: the desktop");
        }
    }
}

/// grTexMaxAddress of both units without a display, in Glide 2: 2 MB for
/// each unit before the first one, and the last one's answer once it is
/// closed, as with 3dfx's driver on a Voodoo3
/// (`fixtures/probe-glide-lfb-extent`). A Banshee is taken to do the same,
/// with nothing for the second unit that it doesn't have.
#[test]
fn a_closed_displays_texture_memory_stays_the_answer() {
    for (board, last) in [
        (Board::Voodoo3, [0x69_E7F0, 0x69_E7F0]),
        (Board::Banshee, [0xD3_CFF0, 0]),
    ] {
        let d = vec![0u8; DATA_SIZE];
        let (program, data) = program(&d, |a, l| {
            let mut c = Calls { next: 0 };
            c.call(a, l, "_grGlideInit@0", &[])?;
            c.call(a, l, "_grSstSelect@4", &[Arg::I(0)])?;
            c.call(a, l, "_grTexMaxAddress@4", &[Arg::I(0)])?;
            c.call(a, l, "_grTexMaxAddress@4", &[Arg::I(1)])?;
            let open = [
                Arg::I(0),
                Arg::I(GR_RESOLUTION_640X480),
                Arg::I(GR_REFRESH_60HZ),
                Arg::I(GR_COLORFORMAT_ARGB),
                Arg::I(GR_ORIGIN_UPPER_LEFT),
                Arg::I(2),
                Arg::I(1),
            ];
            c.call(a, l, "_grSstWinOpen@28", &open)?;
            c.call(a, l, "_grSstWinClose@0", &[])?;
            c.call(a, l, "_grTexMaxAddress@4", &[Arg::I(0)])?;
            c.call(a, l, "_grTexMaxAddress@4", &[Arg::I(1)])?;
            stay(a, l)
        });
        let mut cpu = machine(&format!("closed_{board:?}"), Some(board), program);
        run_until_done(&mut cpu, data);
        let answers = [2, 3, 6, 7].map(|i| result(&cpu, data, i));
        let first = 0x1F_FFF0;
        assert_eq!(answers, [first, first, last[0], last[1]], "{board:?}");
    }
}

/// Where `deactivated_lock_program` reads the back buffer.
const LOCK_AT: (i32, i32) = (100, 450);

/// A program that clears the card grey, deactivates it, sets a DirectDraw
/// mode, and reads the back buffer through a lock into LOCK_READ.
fn deactivated_lock_program() -> (Vec<u8>, u32) {
    let d = vec![0u8; DATA_SIZE];
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        open_card(&mut c, a, l, GR_RESOLUTION_640X480)?;
        c.call(a, l, "_grDitherMode@4", &[Arg::I(GR_DITHER_DISABLE)])?;
        c.call(
            a,
            l,
            "_grBufferClear@12",
            &[Arg::I(0x0080_8080), Arg::I(0), Arg::I(0)],
        )?;
        let deactivate = Arg::I(GR_CONTROL_DEACTIVATE);
        c.call(a, l, "_grSstControl@4", &[deactivate])?;
        directdraw_mode(a, l)?;
        a.mov(dword_ptr(l.at(LFB_INFO)), 20)?;
        c.call(
            a,
            l,
            "_grLfbLock@24",
            &[
                Arg::I(GR_LFB_READ_ONLY),
                Arg::I(GR_BUFFER_BACKBUFFER),
                Arg::I(GR_LFBWRITEMODE_ANY),
                Arg::I(GR_ORIGIN_UPPER_LEFT),
                Arg::I(0),
                Arg::At(LFB_INFO),
            ],
        )?;
        a.mov(eax, dword_ptr(l.at(LFB_INFO + 8)))?;
        a.imul_3(eax, eax, LOCK_AT.1)?;
        a.add(eax, dword_ptr(l.at(LFB_INFO + 4)))?;
        a.mov(eax, dword_ptr(eax + 2 * LOCK_AT.0))?;
        a.mov(dword_ptr(l.at(LOCK_READ)), eax)?;
        stay(a, l)
    })
}

/// A program that opens the card at 512x384 and downloads an 8x8
/// texture to the start of texture unit 0's memory.
fn small_mode_texture_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    for offset in (0..64 * 2).step_by(2) {
        put(&mut d, TEXELS + offset, &0xF800u16.to_le_bytes());
    }
    for (i, v) in [5u32, 5, 3, 0xA].iter().enumerate() {
        put32(&mut d, TEX_INFO + 4 * i as u32, *v);
    }
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        open_card(&mut c, a, l, GR_RESOLUTION_512X384)?;
        let start = c.call(a, l, "_grTexMinAddress@4", &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(TEX_INFO + 16)), l.at(TEXELS) as i32)?;
        a.mov(eax, dword_ptr(l.at(RESULTS + 4 * start)))?;
        a.push(l.at(TEX_INFO) as i32)?;
        a.push(GR_MIPMAPLEVELMASK_BOTH as i32)?;
        a.push(eax)?;
        a.push(0)?;
        a.call(dword_ptr(l.iat[l.import("_grTexDownloadMipMap@16")] as u64))?;
        stay(a, l)
    })
}

const GR_CONTROL_ACTIVATE: u32 = 1;
const GR_CONTROL_DEACTIVATE: u32 = 2;

/// The bit of a Banshee's vidProcCfg that shows the overlay, Glide's
/// picture.
const OVERLAY_ENABLE: u32 = 1 << 8;

fn overlay_shown(cpu: &Cpu) -> bool {
    let card = cpu.bus.voodoo.as_ref().unwrap().banshee().unwrap();
    let cfg = card.reg(rust_dos::voodoo::banshee::VID_PROC_CFG);
    cfg & OVERLAY_ENABLE != 0
}

#[test]
fn gr_sst_control_turns_a_voodoo2s_pass_through() {
    let (program, data) = control_program(&[GR_CONTROL_DEACTIVATE]);
    let mut cpu = machine("control_off", Some(Board::Voodoo2), program);
    run_until_done(&mut cpu, data);
    assert_eq!(fbi_init0(&cpu) & 1, 0, "the VGA has the monitor");

    let codes = &[GR_CONTROL_DEACTIVATE, GR_CONTROL_ACTIVATE];
    let (program, data) = control_program(codes);
    let mut cpu = machine("control_on", Some(Board::Voodoo2), program);
    run_until_done(&mut cpu, data);
    assert_eq!(fbi_init0(&cpu) & 1, 1, "the card has the monitor again");
}

#[test]
fn gr_sst_control_gives_a_voodoo3s_display_away_and_takes_it_back() {
    let (program, data) = control_program(&[GR_CONTROL_DEACTIVATE]);
    let mut cpu = machine("control_off_v3", Some(Board::Voodoo3), program);
    let before = cpu.bus.vga.crtc_regs;
    run_until_done(&mut cpu, data);
    assert!(!overlay_shown(&cpu), "Glide's picture is gone");
    assert_eq!(cpu.bus.vga.crtc_regs, before, "the mode the screen was in");

    let codes = &[GR_CONTROL_DEACTIVATE, GR_CONTROL_ACTIVATE];
    let (program, data) = control_program(codes);
    let mut cpu = machine("control_on_v3", Some(Board::Voodoo3), program);
    let before = cpu.bus.vga.crtc_regs;
    run_until_done(&mut cpu, data);
    assert!(overlay_shown(&cpu), "Glide's picture is back");
    assert_ne!(cpu.bus.vga.crtc_regs, before, "Glide's mode");
}

#[test]
fn gr_sst_control_takes_the_display_back_from_a_directdraw_mode() {
    let (program, data) = mode_then_control_program(&[]);
    let mut cpu = machine("control_mode", Some(Board::Voodoo3), program);
    run_until_done(&mut cpu, data);
    assert!(!overlay_shown(&cpu), "DirectDraw's mode ended Glide's picture");

    let (program, data) = mode_then_control_program(&[GR_CONTROL_ACTIVATE]);
    let mut cpu = machine("control_mode_on", Some(Board::Voodoo3), program);
    run_until_done(&mut cpu, data);
    assert!(overlay_shown(&cpu), "Glide's picture is back");
}

#[test]
fn gr_lfb_lock_reads_the_buffers_of_a_deactivated_card() {
    let (program, data) = deactivated_lock_program();
    let mut cpu = machine("control_lock", Some(Board::Voodoo3), program);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + LOCK_READ) as u16, 0x8410, "the clear");
}

/// The desktop's picture, 640x480 at 16 bits a pixel, comes back when the
/// card is deactivated, so the textures of a smaller mode start after it.
#[test]
fn a_small_modes_textures_are_above_the_desktops_picture() {
    const DESKTOP_END: u32 = 640 * 480 * 2;
    let (program, data) = small_mode_texture_program();
    let mut cpu = machine("small_textures", Some(Board::Voodoo3), program);
    run_until_done(&mut cpu, data);
    let card = cpu.bus.voodoo.as_ref().unwrap();
    let mut below = vec![0xFFu8; 0x1000];
    card.banshee_memory_read(DESKTOP_END - 0x1000, &mut below);
    assert!(below.iter().all(|&b| b == 0), "under the desktop's end");
    let mut texel = [0u8; 2];
    card.banshee_memory_read(DESKTOP_END, &mut texel);
    assert_eq!(u16::from_le_bytes(texel), 0xF800, "the first texel");
}

/// The 5-6-5 pixels and the row of 8-8-8 ones that `write_region_program`
/// writes.
const REGION: u32 = 0xC00;
const REGION_WIDE: u32 = 0xC40;

/// A program that clears the back buffer to grey and writes, with
/// grLfbWriteRegion, two rows of six 5-6-5 pixels from (3, 5), the first
/// starting in a dword's high half, and three 8-8-8 red ones from
/// (3, 7). It reads rows 5 to 7 back from x = 2, eight pixels a row.
fn write_region_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    for i in 0..12 {
        put(&mut d, REGION + 2 * i, &(0x1000 + i as u16).to_le_bytes());
    }
    for i in 0..3 {
        put32(&mut d, REGION_WIDE + 4 * i, 0x00FF_0000);
    }
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        open_card(&mut c, a, l, GR_RESOLUTION_640X480)?;
        c.call(a, l, "_grDitherMode@4", &[Arg::I(GR_DITHER_DISABLE)])?;
        let grey = [Arg::I(0x0080_8080), Arg::I(0), Arg::I(0)];
        c.call(a, l, "_grBufferClear@12", &grey)?;
        let write = |at: u32, y: u32, format: u32, w: u32, h: u32, stride: u32| {
            [
                Arg::I(GR_BUFFER_BACKBUFFER),
                Arg::I(3),
                Arg::I(y),
                Arg::I(format),
                Arg::I(w),
                Arg::I(h),
                Arg::I(stride),
                Arg::At(at),
            ]
        };
        c.call(a, l, "_grLfbWriteRegion@32", &write(REGION, 5, 0, 6, 2, 12))?;
        c.call(
            a,
            l,
            "_grLfbWriteRegion@32",
            &write(REGION_WIDE, 7, 4, 3, 1, 12),
        )?;
        let read = [
            Arg::I(GR_BUFFER_BACKBUFFER),
            Arg::I(2),
            Arg::I(5),
            Arg::I(8),
            Arg::I(3),
            Arg::I(16),
            Arg::At(PIXELS),
        ];
        c.call(a, l, "_grLfbReadRegion@28", &read)?;
        finish(a, l)
    })
}

/// grLfbWriteRegion puts each pixel where it belongs and leaves those
/// beside the rectangle, on every card: rows that start in the high half
/// of a dword and end in the low half of one, and 32-bit pixels.
#[test]
fn gr_lfb_write_region_writes_the_rectangle() {
    for (test, board) in [
        ("write_region_v1", Board::Standard),
        ("write_region_v2", Board::Voodoo2),
        ("write_region_v3", Board::Voodoo3),
    ] {
        let (program, data) = write_region_program();
        let mut cpu = machine(test, Some(board), program);
        run_until_done(&mut cpu, data);
        assert_eq!(result(&cpu, data, 5), 1, "{test}: the 5-6-5 write");
        assert_eq!(result(&cpu, data, 6), 1, "{test}: the 8-8-8 write");
        assert_eq!(result(&cpu, data, 7), 1, "{test}: the read");
        let row = |y: u32| -> Vec<u16> { (0..8).map(|x| pixel(&cpu, data, 8 * y + x)).collect() };
        let grey = 0x8410;
        for y in 0..2 {
            let mut want = vec![grey];
            want.extend((0..6).map(|i| 0x1000 + 6 * y as u16 + i));
            want.push(grey);
            assert_eq!(row(y), want, "{test}: row {}", 5 + y);
        }
        let red = vec![grey, 0xF800, 0xF800, 0xF800, grey, grey, grey, grey];
        assert_eq!(row(2), red, "{test}: row 7");
        // The whole dwords went to the card as runs, two in each 5-6-5
        // row and the three 8-8-8 pixels; the program draws no triangle,
        // which could be a run too.
        let card = cpu.bus.voodoo.as_ref().unwrap();
        let runs = card.describe(Now::default());
        assert_eq!(runs["run_writes"], 2 * 2 + 3u64, "{test}: the run writes");
    }
}

/// The card's fbiInit0 (Voodoo Graphics and Voodoo2): bit 0 takes the
/// monitor from the VGA.
fn fbi_init0(cpu: &Cpu) -> u32 {
    cpu.bus.voodoo.as_ref().unwrap().reg[0x210 / 4]
}

#[test]
fn a_program_ending_without_closing_glide_gives_the_screen_back() {
    let (program, data) = leaving_program();
    let mut cpu = machine("leaving", Some(Board::Voodoo2), program);
    run_until_done(&mut cpu, data);
    assert_eq!(fbi_init0(&cpu) & 1, 1, "the card has the monitor");
    run_to_exit(&mut cpu);
    assert_eq!(fbi_init0(&cpu) & 1, 0, "the VGA has the monitor back");
}

#[test]
fn a_program_ending_without_closing_glide_gives_a_voodoo3_its_mode_back() {
    let (program, data) = leaving_program();
    let mut cpu = machine("leaving_v3", Some(Board::Voodoo3), program);
    let before = cpu.bus.vga.crtc_regs;
    run_until_done(&mut cpu, data);
    assert_ne!(cpu.bus.vga.crtc_regs, before, "Glide's mode");
    run_to_exit(&mut cpu);
    assert_eq!(cpu.bus.vga.crtc_regs, before, "the mode the screen was in");
}

/// A program that opens the card, clears the back buffer to grey
/// 0x808080 undithered and swaps it to the screen.
fn grey_program() -> (Vec<u8>, u32) {
    let d = vec![0u8; DATA_SIZE];
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        open_card(&mut c, a, l, GR_RESOLUTION_640X480)?;
        c.call(a, l, "_grDitherMode@4", &[Arg::I(GR_DITHER_DISABLE)])?;
        let grey = [Arg::I(0x0080_8080), Arg::I(0), Arg::I(0)];
        c.call(a, l, "_grBufferClear@12", &grey)?;
        c.call(a, l, "_grBufferSwap@4", &[Arg::I(0)])?;
        stay(a, l)
    })
}

/// The red of the middle of the screen after `grey_program` on `board`.
fn grey_shown(test: &str, board: Board) -> u8 {
    let (program, data) = grey_program();
    let mut cpu = machine(test, Some(board), program);
    run_until_done(&mut cpu, data);
    cpu.bus.sync_display();
    let (w, h) = rust_dos::video::frame_size(&cpu.bus);
    assert_eq!((w, h), (640, 480), "Glide's mode is shown");
    let mut frame = rust_dos::video::Frame::new(w, h);
    rust_dos::video::render_screen(&mut frame, &cpu.bus);
    frame.rgba[4 * (240 * 640 + 320)]
}

/// The 5-bit level 16 (0x84 in 8 bits) through a gamma table of `gamma`.
fn grey_through(gamma: f64) -> u8 {
    ((0x84 as f64 / 255.0).powf(1.0 / gamma) * 255.0 + 0.5) as u8
}

/// grSstWinOpen loads the gamma table 3dfx's Glide 2 loads: 1.3 on a
/// Voodoo2 and a Voodoo3, 1.7 on a Voodoo Graphics. A Voodoo Graphics'
/// or Voodoo2's table has 33 entries the card interpolates between, so
/// their levels come within a few of the formula's.
#[test]
fn gr_sst_win_open_loads_glides_gamma_table() {
    let near = |got: u8, want: u8| got.abs_diff(want) <= 2;
    let v3 = grey_shown("gamma_v3", Board::Voodoo3);
    assert_eq!(v3, grey_through(1.3), "Voodoo3");
    let v2 = grey_shown("gamma_v2", Board::Voodoo2);
    assert!(near(v2, grey_through(1.3)), "Voodoo2: {v2}");
    let v1 = grey_shown("gamma_v1", Board::Standard);
    assert!(near(v1, grey_through(1.7)), "Voodoo Graphics: {v1}");
}

// --- Glide 3 (GLIDE3X.DLL) ---

const GLIDE3: &[&str] = &[
    "_grGlideInit@0",
    "_grSstSelect@4",
    "_grSstWinOpen@28",
    "_grGet@12",
    "_grGetString@4",
    "_grQueryResolutions@8",
    "_grVertexLayout@12",
    "_grCoordinateSpace@4",
    "_grViewport@16",
    "_grColorCombine@20",
    "_grDitherMode@4",
    "_grBufferClear@12",
    "_grDrawTriangle@12",
    "_grDrawVertexArray@12",
    "_grDrawVertexArrayContiguous@16",
    "_grTexMinAddress@4",
    "_grTexDownloadMipMap@16",
    "_grTexSource@16",
    "_grTexCombine@28",
    "_grTexFilterMode@12",
    "_grLfbReadRegion@28",
    "_grSstWinClose@4",
    "_grGlideShutdown@0",
    "_grDepthRange@8",
    "_grDepthBufferMode@4",
    "_grDepthMask@4",
    "_grLfbLock@24",
    "_grLfbUnlock@8",
    "_grTexMaxAddress@4",
];

// Glide 3's values the program uses.
const GR_NUM_TMU: u32 = 0x13;
const GR_MEMORY_FB: u32 = 0x0C;
const GR_MEMORY_TMU: u32 = 0x0D;
const GR_MEMORY_UMA: u32 = 0x0E;
const GR_HARDWARE: u32 = 0xA1;
const GR_VERSION: u32 = 0xA4;
const GR_QUERY_ANY: u32 = u32::MAX;
const GR_PARAM_XY: u32 = 0x01;
const GR_PARAM_Z: u32 = 0x02;
const GR_PARAM_W: u32 = 0x03;
const GR_PARAM_Q: u32 = 0x04;
const GR_PARAM_PARGB: u32 = 0x30;
const GR_PARAM_ST0: u32 = 0x40;
const GR_PARAM_DISABLE: u32 = 0;
const GR_PARAM_ENABLE: u32 = 1;
const GR_WINDOW_COORDS: u32 = 0;
const GR_CLIP_COORDS: u32 = 1;
const GR_TRIANGLE_STRIP: u32 = 4;
const GR_TRIANGLE_FAN: u32 = 5;
const GR_TRIANGLE_STRIP_CONTINUE: u32 = 7;
const GR_COMBINE_FUNCTION_LOCAL: u32 = 1;
const GR_COMBINE_FUNCTION_SCALE_OTHER: u32 = 3;
const GR_COMBINE_FACTOR_NONE: u32 = 0;
const GR_COMBINE_FACTOR_ONE: u32 = 8;
const GR_COMBINE_LOCAL_ITERATED: u32 = 0;
const GR_COMBINE_LOCAL_NONE: u32 = 1;
const GR_COMBINE_OTHER_ITERATED: u32 = 0;
const GR_COMBINE_OTHER_TEXTURE: u32 = 1;
const GR_TEXFMT_RGB_565: u32 = 0xA;

/// The bytes of the program's vertices: X, Y, a packed ARGB colour, Q
/// (W in clip coordinates), S and T.
const VERTEX3: u32 = 24;
/// The answers grGet and grGetString write, and the pointers
/// grDrawVertexArray takes.
const ANSWERS: u32 = 0x180;
const QUERY: u32 = 0x1C0;
const POINTERS: u32 = 0x1E0;

fn put_vertex3(data: &mut [u8], index: u32, (x, y): (f32, f32), argb: u32, q: f32, st: [f32; 2]) {
    let at = VERTICES + VERTEX3 * index;
    let words = [
        x.to_bits(),
        y.to_bits(),
        argb,
        q.to_bits(),
        st[0].to_bits(),
        st[1].to_bits(),
    ];
    for (i, w) in words.iter().enumerate() {
        put32(data, at + 4 * i as u32, *w);
    }
}

/// Four vertices of the square `size` wide at (x0, y0) in `argb`: top
/// left, top right, bottom left, bottom right.
fn square3(data: &mut [u8], first: u32, (x0, y0): (f32, f32), size: f32, argb: u32) {
    let corners = [(0., 0.), (1., 0.), (0., 1.), (1., 1.)];
    for (i, (x, y)) in corners.into_iter().enumerate() {
        let at = (x0 + x * size, y0 + y * size);
        put_vertex3(data, first + i as u32, at, argb, 1.0, [0.0; 2]);
    }
}

fn vtx3(n: u32) -> Arg {
    Arg::At(VERTICES + VERTEX3 * n)
}

// Where the Glide 3 program draws, and the pixel it reads there.
const G3_TRIANGLE: (u32, u32) = (20, 20);
const G3_STRIP: (u32, u32) = (150, 60);
const G3_FAN: (u32, u32) = (210, 60);
const G3_CONTINUED: (u32, u32) = (350, 60);
const G3_TEXTURED_LEFT: (u32, u32) = (410, 30);
const G3_TEXTURED_RIGHT: (u32, u32) = (450, 30);
const G3_CLIPPED: (u32, u32) = (490, 34);
const G3_CLEARED: (u32, u32) = (600, 400);

/// The program the Glide 3 tests run: it opens a 640x480 display, asks
/// grGet and grGetString about the board and grQueryResolutions about
/// 640x480, and draws with vertices of its own layout: a triangle, a
/// strip, a fan, a strip that goes on in a second call, a textured
/// square, and a triangle in clip coordinates. It reads pixels of the
/// back buffer.
fn glide3_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    // 0-2: a red triangle.
    for (i, at) in [(10.0, 10.0), (70.0, 10.0), (10.0, 70.0)]
        .into_iter()
        .enumerate()
    {
        put_vertex3(&mut d, i as u32, at, 0xFFFF_0000, 1.0, [0.0; 2]);
    }
    // 3-6: a green square as a strip; 7-10: a blue one as a fan, which
    // the program's code points to corner by corner.
    square3(&mut d, 3, (100.0, 10.0), 60.0, 0xFF00_FF00);
    square3(&mut d, 7, (200.0, 10.0), 60.0, 0xFF00_00FF);
    // 11-14: a white square, as a strip of three and one more vertex.
    square3(&mut d, 11, (300.0, 10.0), 60.0, 0xFFFF_FFFF);
    // 15-20: a 64-pixel square, the texture's 256 by 256 over it.
    let corner = |x: f32, y: f32| ((400.0 + x * 64.0, 10.0 + y * 64.0), [x * 256.0, y * 256.0]);
    for (i, (x, y)) in [(0., 0.), (1., 0.), (1., 1.), (0., 0.), (1., 1.), (0., 1.)]
        .into_iter()
        .enumerate()
    {
        let (at, st) = corner(x, y);
        put_vertex3(&mut d, 15 + i as u32, at, 0, 1.0, st);
    }
    // 21-23: yellow, in clip coordinates with a W of 2: (480, 24),
    // (560, 24) and (480, 96) on the screen.
    for (i, (x, y)) in [(0.5f32, -0.9f32), (0.75, -0.9), (0.5, -0.6)]
        .into_iter()
        .enumerate()
    {
        put_vertex3(
            &mut d,
            21 + i as u32,
            (2.0 * x, 2.0 * y),
            0xFFFF_FF00,
            2.0,
            [0.0; 2],
        );
    }
    // The texture: an 8x8 level (GR_LOD_LOG2_8), square, 5-6-5.
    for t in 0..8u32 {
        for s in 0..8u32 {
            let texel: u16 = if s < 4 { 0x001F } else { 0xF800 };
            put(&mut d, TEXELS + 2 * (t * 8 + s), &texel.to_le_bytes());
        }
    }
    for (i, v) in [3u32, 3, 0, GR_TEXFMT_RGB_565].iter().enumerate() {
        put32(&mut d, TEX_INFO + 4 * i as u32, *v);
    }
    // grQueryResolutions' template: 640x480, anything else.
    for (i, v) in [
        GR_RESOLUTION_640X480,
        GR_QUERY_ANY,
        GR_QUERY_ANY,
        GR_QUERY_ANY,
    ]
    .iter()
    .enumerate()
    {
        put32(&mut d, QUERY + 4 * i as u32, *v);
    }
    program_of("GLIDE3X.DLL", GLIDE3, &d, |a, l| {
        // The fan's vertices by their pointers.
        for (i, n) in [7u32, 8, 10, 9].into_iter().enumerate() {
            let at = l.at(VERTICES + VERTEX3 * n) as i32;
            a.mov(dword_ptr(l.at(POINTERS + 4 * i as u32)), at)?;
        }
        let mut c = Calls { next: 0 };
        c.call(a, l, "_grGlideInit@0", &[])?;
        c.call(a, l, "_grSstSelect@4", &[Arg::I(0)])?;
        let tex_max = |a: &mut CodeAssembler, tmu: i32, slot: u32| {
            a.push(tmu)?;
            a.call(dword_ptr(l.iat[l.import("_grTexMaxAddress@4")] as u64))?;
            a.mov(dword_ptr(l.at(ANSWERS + 4 * slot)), eax)
        };
        tex_max(a, 0, 6)?;
        tex_max(a, 1, 7)?;
        c.call(
            a,
            l,
            "_grSstWinOpen@28",
            &[
                Arg::I(0),
                Arg::I(GR_RESOLUTION_640X480),
                Arg::I(GR_REFRESH_60HZ),
                Arg::I(GR_COLORFORMAT_ARGB),
                Arg::I(GR_ORIGIN_UPPER_LEFT),
                Arg::I(2),
                Arg::I(1),
            ],
        )?;
        let get = |c: &mut Calls, a: &mut CodeAssembler, what: u32, slot: u32| {
            c.call(
                a,
                l,
                "_grGet@12",
                &[Arg::I(what), Arg::I(4), Arg::At(ANSWERS + 4 * slot)],
            )
        };
        get(&mut c, a, GR_NUM_TMU, 0)?;
        get(&mut c, a, GR_MEMORY_FB, 1)?;
        c.call(a, l, "_grGetString@4", &[Arg::I(GR_HARDWARE)])?;
        c.call(a, l, "_grGetString@4", &[Arg::I(GR_VERSION)])?;
        c.call(a, l, "_grQueryResolutions@8", &[Arg::At(QUERY), Arg::I(0)])?;
        // The layout: X and Y, the colour, Q, and S and T.
        let layout = [
            (GR_PARAM_XY, 0),
            (GR_PARAM_PARGB, 8),
            (GR_PARAM_Q, 12),
            (GR_PARAM_ST0, 16),
        ];
        for (param, offset) in layout {
            c.call(
                a,
                l,
                "_grVertexLayout@12",
                &[Arg::I(param), Arg::I(offset), Arg::I(GR_PARAM_ENABLE)],
            )?;
        }
        c.call(a, l, "_grDitherMode@4", &[Arg::I(GR_DITHER_DISABLE)])?;
        c.call(
            a,
            l,
            "_grBufferClear@12",
            &[Arg::I(0x0080_8080), Arg::I(0), Arg::I(0xFFFF)],
        )?;
        let iterated = [
            Arg::I(GR_COMBINE_FUNCTION_LOCAL),
            Arg::I(GR_COMBINE_FACTOR_NONE),
            Arg::I(GR_COMBINE_LOCAL_ITERATED),
            Arg::I(GR_COMBINE_OTHER_ITERATED),
            Arg::I(0),
        ];
        c.call(a, l, "_grColorCombine@20", &iterated)?;
        c.call(a, l, "_grDrawTriangle@12", &[vtx3(0), vtx3(1), vtx3(2)])?;
        c.call(
            a,
            l,
            "_grDrawVertexArrayContiguous@16",
            &[
                Arg::I(GR_TRIANGLE_STRIP),
                Arg::I(4),
                vtx3(3),
                Arg::I(VERTEX3),
            ],
        )?;
        c.call(
            a,
            l,
            "_grDrawVertexArray@12",
            &[Arg::I(GR_TRIANGLE_FAN), Arg::I(4), Arg::At(POINTERS)],
        )?;
        c.call(
            a,
            l,
            "_grDrawVertexArrayContiguous@16",
            &[
                Arg::I(GR_TRIANGLE_STRIP),
                Arg::I(3),
                vtx3(11),
                Arg::I(VERTEX3),
            ],
        )?;
        c.call(
            a,
            l,
            "_grDrawVertexArrayContiguous@16",
            &[
                Arg::I(GR_TRIANGLE_STRIP_CONTINUE),
                Arg::I(1),
                vtx3(14),
                Arg::I(VERTEX3),
            ],
        )?;
        // The texture, at the start of texture unit 0's memory.
        let start = c.call(a, l, "_grTexMinAddress@4", &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(TEX_INFO + 16)), l.at(TEXELS) as i32)?;
        for name in ["_grTexDownloadMipMap@16", "_grTexSource@16"] {
            a.mov(eax, dword_ptr(l.at(RESULTS + 4 * start)))?;
            a.push(l.at(TEX_INFO) as i32)?;
            a.push(GR_MIPMAPLEVELMASK_BOTH as i32)?;
            a.push(eax)?;
            a.push(0)?;
            a.call(dword_ptr(l.iat[l.import(name)] as u64))?;
        }
        c.call(
            a,
            l,
            "_grTexFilterMode@12",
            &[Arg::I(0), Arg::I(0), Arg::I(0)],
        )?;
        c.call(
            a,
            l,
            "_grTexCombine@28",
            &[
                Arg::I(0),
                Arg::I(GR_COMBINE_FUNCTION_LOCAL),
                Arg::I(GR_COMBINE_FACTOR_NONE),
                Arg::I(GR_COMBINE_FUNCTION_LOCAL),
                Arg::I(GR_COMBINE_FACTOR_NONE),
                Arg::I(0),
                Arg::I(0),
            ],
        )?;
        c.call(
            a,
            l,
            "_grColorCombine@20",
            &[
                Arg::I(GR_COMBINE_FUNCTION_SCALE_OTHER),
                Arg::I(GR_COMBINE_FACTOR_ONE),
                Arg::I(GR_COMBINE_LOCAL_NONE),
                Arg::I(GR_COMBINE_OTHER_TEXTURE),
                Arg::I(0),
            ],
        )?;
        c.call(a, l, "_grDrawTriangle@12", &[vtx3(15), vtx3(16), vtx3(17)])?;
        c.call(a, l, "_grDrawTriangle@12", &[vtx3(18), vtx3(19), vtx3(20)])?;
        // Clip coordinates: W in place of Q.
        c.call(a, l, "_grColorCombine@20", &iterated)?;
        c.call(a, l, "_grCoordinateSpace@4", &[Arg::I(GR_CLIP_COORDS)])?;
        c.call(
            a,
            l,
            "_grViewport@16",
            &[Arg::I(0), Arg::I(0), Arg::I(640), Arg::I(480)],
        )?;
        let w_for_q = [
            (GR_PARAM_Q, 12, GR_PARAM_DISABLE),
            (GR_PARAM_W, 12, GR_PARAM_ENABLE),
        ];
        for (param, offset, mode) in w_for_q {
            c.call(
                a,
                l,
                "_grVertexLayout@12",
                &[Arg::I(param), Arg::I(offset), Arg::I(mode)],
            )?;
        }
        c.call(a, l, "_grDrawTriangle@12", &[vtx3(21), vtx3(22), vtx3(23)])?;
        c.call(a, l, "_grCoordinateSpace@4", &[Arg::I(GR_WINDOW_COORDS)])?;
        let points = [
            G3_TRIANGLE,
            G3_STRIP,
            G3_FAN,
            G3_CONTINUED,
            G3_TEXTURED_LEFT,
            G3_TEXTURED_RIGHT,
            G3_CLIPPED,
            G3_CLEARED,
        ];
        for (slot, p) in points.into_iter().enumerate() {
            c.pixel(a, l, GR_BUFFER_BACKBUFFER, p, slot as u32)?;
        }
        get(&mut c, a, GR_MEMORY_UMA, 2)?;
        let context = 2;
        a.mov(eax, dword_ptr(l.at(RESULTS + 4 * context)))?;
        a.push(eax)?;
        a.call(dword_ptr(l.iat[l.import("_grSstWinClose@4")] as u64))?;
        tex_max(a, 0, 3)?;
        tex_max(a, 1, 8)?;
        get(&mut c, a, GR_MEMORY_FB, 4)?;
        get(&mut c, a, GR_MEMORY_TMU, 5)?;
        c.call(a, l, "_grGlideShutdown@0", &[])?;
        finish(a, l)
    })
}

/// The NUL-terminated string at `lin` in the program's memory.
fn peek_string(cpu: &Cpu, lin: u32) -> String {
    let mut text = Vec::new();
    for i in 0..64 {
        let byte = (peek(cpu, (lin + i) & !3) >> (8 * ((lin + i) & 3))) as u8;
        if byte == 0 {
            break;
        }
        text.push(byte);
    }
    String::from_utf8_lossy(&text).into_owned()
}

/// `hardware` and `tmus`: what grGetString and grGet say of `board`.
fn glide3_draws(test: &str, board: Board, hardware: &str, tmus: u32) {
    let (program, data) = glide3_program();
    let mut cpu = machine(test, Some(board), program);
    run_until_done(&mut cpu, data);
    assert!(printed(&cpu).is_empty(), "{}", printed(&cpu));
    assert_ne!(result(&cpu, data, 2), 0, "grSstWinOpen's context");
    assert_eq!(result(&cpu, data, 3), 4, "grGet's bytes");
    assert_eq!(peek(&cpu, data + ANSWERS), tmus, "GR_NUM_TMU");
    // GR_MEMORY_FB and GR_MEMORY_UMA, with the display closed
    // grTexMaxAddress, GR_MEMORY_FB and GR_MEMORY_TMU, and grTexMaxAddress
    // of both units before the display and of unit 1 after it: the driver's
    // on a Voodoo3 (`fixtures/probe-glide-lfb-extent`), and taken to be the
    // same on a Banshee.
    let memory = [1, 2, 3, 4, 5, 6, 7, 8].map(|i| peek(&cpu, data + ANSWERS + 4 * i));
    if matches!(board, Board::Voodoo3 | Board::Banshee) {
        let closed = [0x1C_4000, 16 << 20, 0, 10 << 20, 2 << 20];
        assert_eq!(memory[..5], closed, "the card's memory");
        assert_eq!(memory[5..], [0x1F_FFF0, 0xFFFF_FFF0, 0], "grTexMaxAddress");
    } else {
        assert_eq!(memory[..2], [4 << 20, 0], "the card's memory");
    }
    assert_eq!(peek_string(&cpu, result(&cpu, data, 5)), hardware);
    assert!(peek_string(&cpu, result(&cpu, data, 6)).starts_with("3."));
    let resolutions = result(&cpu, data, 7);
    assert!(
        resolutions > 0 && resolutions.is_multiple_of(16),
        "grQueryResolutions: {resolutions}"
    );
    let p = |slot| pixel(&cpu, data, slot);
    assert_eq!(p(0), 0xF800, "the triangle");
    assert_eq!(p(1), 0x07E0, "the strip's second triangle");
    assert_eq!(p(2), 0x001F, "the fan's second triangle");
    assert_eq!(p(3), 0xFFFF, "the strip that went on");
    assert_eq!(p(4), 0x001F, "the texture's left half");
    assert_eq!(p(5), 0xF800, "the texture's right half");
    assert_eq!(p(6), 0xFFE0, "the triangle in clip coordinates");
    assert_eq!(p(7), 0x8410, "the clear");
}

#[test]
fn glide3_draws_on_a_voodoo2() {
    glide3_draws("glide3_voodoo2", Board::Voodoo2, "Voodoo2", 2);
}

#[test]
fn glide3_draws_on_a_voodoo3() {
    glide3_draws("glide3_voodoo3", Board::Voodoo3, "Voodoo3", 2);
}

#[test]
fn without_a_3dfx_card_there_is_no_glide3() {
    let (program, _) = glide3_program();
    let mut cpu = machine("glide3_none", None, program);
    run_to_exit(&mut cpu);
    assert_eq!(cpu.errorlevel, 1);
    assert!(printed(&cpu).contains("GLIDE3X.DLL"), "{}", printed(&cpu));
}

/// A program that sets its vertex layout after grSstSelect and before
/// grSstWinOpen, as Die Hard Trilogy 2 does, then draws a red triangle
/// and reads a pixel of it into slot 0.
fn glide3_layout_before_open_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    for (i, at) in [(10.0, 10.0), (70.0, 10.0), (10.0, 70.0)]
        .into_iter()
        .enumerate()
    {
        put_vertex3(&mut d, i as u32, at, 0xFFFF_0000, 1.0, [0.0; 2]);
    }
    program_of("GLIDE3X.DLL", GLIDE3, &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.call(a, l, "_grGlideInit@0", &[])?;
        c.call(a, l, "_grSstSelect@4", &[Arg::I(0)])?;
        for (param, offset) in [(GR_PARAM_XY, 0), (GR_PARAM_PARGB, 8), (GR_PARAM_Q, 12)] {
            c.call(
                a,
                l,
                "_grVertexLayout@12",
                &[Arg::I(param), Arg::I(offset), Arg::I(GR_PARAM_ENABLE)],
            )?;
        }
        c.call(
            a,
            l,
            "_grSstWinOpen@28",
            &[
                Arg::I(0),
                Arg::I(GR_RESOLUTION_640X480),
                Arg::I(GR_REFRESH_60HZ),
                Arg::I(GR_COLORFORMAT_ARGB),
                Arg::I(GR_ORIGIN_UPPER_LEFT),
                Arg::I(2),
                Arg::I(1),
            ],
        )?;
        c.call(a, l, "_grDitherMode@4", &[Arg::I(GR_DITHER_DISABLE)])?;
        c.call(
            a,
            l,
            "_grBufferClear@12",
            &[Arg::I(0x0080_8080), Arg::I(0), Arg::I(0xFFFF)],
        )?;
        c.call(
            a,
            l,
            "_grColorCombine@20",
            &[
                Arg::I(GR_COMBINE_FUNCTION_LOCAL),
                Arg::I(GR_COMBINE_FACTOR_NONE),
                Arg::I(GR_COMBINE_LOCAL_ITERATED),
                Arg::I(GR_COMBINE_OTHER_ITERATED),
                Arg::I(0),
            ],
        )?;
        c.call(a, l, "_grDrawTriangle@12", &[vtx3(0), vtx3(1), vtx3(2)])?;
        c.pixel(a, l, GR_BUFFER_BACKBUFFER, G3_TRIANGLE, 0)?;
        c.call(a, l, "_grGlideShutdown@0", &[])?;
        finish(a, l)
    })
}

/// 3dfx's grSstWinOpen keeps the layout grVertexLayout gave the
/// selected context before it (initGC and assertDefaultState in gsst.c
/// leave `vData` alone): a triangle drawn with it shows.
#[test]
fn glide3_keeps_a_vertex_layout_set_before_grsstwinopen() {
    let (program, data) = glide3_layout_before_open_program();
    let mut cpu = machine("glide3_layout_first", Some(Board::Voodoo3), program);
    run_until_done(&mut cpu, data);
    assert!(printed(&cpu).is_empty(), "{}", printed(&cpu));
    assert_ne!(result(&cpu, data, 5), 0, "grSstWinOpen's context");
    assert_eq!(pixel(&cpu, data, 0), 0xF800, "the triangle");
}

/// A program that calls grDepthRange(0.25, 0.25) after grSstSelect and
/// before grSstWinOpen, then draws a triangle in clip coordinates with
/// a Z of 0 into the depth buffer and reads the depth at one of its
/// pixels into slot 0.
fn glide3_depth_range_before_open_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    // (480, 24), (560, 24) and (480, 96) on the screen, W 2, and Z (the
    // vertex's S) 0.
    for (i, (x, y)) in [(0.5f32, -0.9f32), (0.75, -0.9), (0.5, -0.6)]
        .into_iter()
        .enumerate()
    {
        put_vertex3(
            &mut d,
            i as u32,
            (2.0 * x, 2.0 * y),
            0xFFFF_FF00,
            2.0,
            [0.0; 2],
        );
    }
    program_of("GLIDE3X.DLL", GLIDE3, &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.call(a, l, "_grGlideInit@0", &[])?;
        c.call(a, l, "_grSstSelect@4", &[Arg::I(0)])?;
        let quarter = 0.25f32.to_bits();
        c.call(a, l, "_grDepthRange@8", &[Arg::I(quarter), Arg::I(quarter)])?;
        c.call(
            a,
            l,
            "_grSstWinOpen@28",
            &[
                Arg::I(0),
                Arg::I(GR_RESOLUTION_640X480),
                Arg::I(GR_REFRESH_60HZ),
                Arg::I(GR_COLORFORMAT_ARGB),
                Arg::I(GR_ORIGIN_UPPER_LEFT),
                Arg::I(2),
                Arg::I(1),
            ],
        )?;
        let layout = [
            (GR_PARAM_XY, 0),
            (GR_PARAM_PARGB, 8),
            (GR_PARAM_W, 12),
            (GR_PARAM_Z, 16),
        ];
        for (param, offset) in layout {
            c.call(
                a,
                l,
                "_grVertexLayout@12",
                &[Arg::I(param), Arg::I(offset), Arg::I(GR_PARAM_ENABLE)],
            )?;
        }
        c.call(a, l, "_grCoordinateSpace@4", &[Arg::I(GR_CLIP_COORDS)])?;
        c.call(
            a,
            l,
            "_grDepthBufferMode@4",
            &[Arg::I(GR_DEPTHBUFFER_ZBUFFER)],
        )?;
        c.call(a, l, "_grDepthMask@4", &[Arg::I(1)])?;
        c.call(
            a,
            l,
            "_grBufferClear@12",
            &[Arg::I(0), Arg::I(0), Arg::I(0xFFFF)],
        )?;
        c.call(a, l, "_grDrawTriangle@12", &[vtx3(0), vtx3(1), vtx3(2)])?;
        c.pixel(a, l, GR_BUFFER_AUXBUFFER, G3_CLIPPED, 0)?;
        c.call(a, l, "_grGlideShutdown@0", &[])?;
        finish(a, l)
    })
}

/// 3dfx's grSstWinOpen keeps the depth range grDepthRange gave the
/// selected context before it: only grDepthRange writes the viewport's
/// near and far (distate.c), and initGC and assertDefaultState (gsst.c)
/// leave them alone. A Z of 0 lands halfway between them, a quarter of
/// the depth buffer's range, where the default range of 0 to 1 would
/// put it at half.
#[test]
fn glide3_keeps_a_depth_range_set_before_grsstwinopen() {
    let (program, data) = glide3_depth_range_before_open_program();
    let mut cpu = machine("glide3_depth_first", Some(Board::Voodoo3), program);
    run_until_done(&mut cpu, data);
    assert!(printed(&cpu).is_empty(), "{}", printed(&cpu));
    assert_ne!(result(&cpu, data, 3), 0, "grSstWinOpen's context");
    let depth = pixel(&cpu, data, 0);
    assert!((0x3FFE..=0x4000).contains(&depth), "the depth: {depth:#06X}");
}

/// GrScreenRefresh_t of each rate, in Hz.
const REFRESH: [(u32, u32); 9] = [
    (60, 0),
    (70, 1),
    (72, 2),
    (75, 3),
    (80, 4),
    (90, 5),
    (100, 6),
    (85, 7),
    (120, 8),
];

/// GrScreenRefresh_t of `hz`.
fn refresh_of(hz: u32) -> u32 {
    REFRESH.iter().find(|r| r.0 == hz).unwrap().1
}

/// A program that opens the card at `resolution` and `refresh` (a
/// GrScreenRefresh_t), grSstWinOpen's result its result 2, and stays.
fn refresh_program(resolution: u32, refresh: u32) -> (Vec<u8>, u32) {
    let d = vec![0u8; DATA_SIZE];
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        c.call(a, l, "_grGlideInit@0", &[])?;
        c.call(a, l, "_grSstQueryHardware@4", &[Arg::At(HWCONFIG)])?;
        c.call(
            a,
            l,
            "_grSstWinOpen@28",
            &[
                Arg::I(0),
                Arg::I(resolution),
                Arg::I(refresh),
                Arg::I(GR_COLORFORMAT_ARGB),
                Arg::I(GR_ORIGIN_UPPER_LEFT),
                Arg::I(2),
                Arg::I(1),
            ],
        )?;
        stay(a, l)
    })
}

/// A program that opens the card at 640x480 and `first` (a
/// GrScreenRefresh_t), closes it, and opens it again at `second`.
fn reopen_program(first: u32, second: u32) -> (Vec<u8>, u32) {
    let d = vec![0u8; DATA_SIZE];
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        c.call(a, l, "_grGlideInit@0", &[])?;
        c.call(a, l, "_grSstQueryHardware@4", &[Arg::At(HWCONFIG)])?;
        for (at, refresh) in [first, second].into_iter().enumerate() {
            if at > 0 {
                c.call(a, l, "_grSstWinClose@0", &[])?;
            }
            c.call(
                a,
                l,
                "_grSstWinOpen@28",
                &[
                    Arg::I(0),
                    Arg::I(GR_RESOLUTION_640X480),
                    Arg::I(refresh),
                    Arg::I(GR_COLORFORMAT_ARGB),
                    Arg::I(GR_ORIGIN_UPPER_LEFT),
                    Arg::I(2),
                    Arg::I(1),
                ],
            )?;
        }
        stay(a, l)
    })
}

/// Open `board` at `resolution` and `refresh` with the variables `env`
/// set: whether grSstWinOpen succeeded, and the card's refresh rate then.
fn open_at(
    test: &str,
    board: Board,
    resolution: u32,
    refresh: u32,
    env: &[(&str, &str)],
) -> (bool, f64) {
    let (cpu, data) = run_with(test, board, refresh_program(resolution, refresh), env);
    let opened = result(&cpu, data, 2) != 0;
    (opened, cpu.bus.voodoo.as_ref().unwrap().timing().hz())
}

/// Run `program` (with its data's address) on `board` with the
/// variables `env` set, until it is done.
fn run_with(
    test: &str,
    board: Board,
    (program, data): (Vec<u8>, u32),
    env: &[(&str, &str)],
) -> (Box<Cpu>, u32) {
    let base = PathBuf::from("target/test_win32_glide").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    install_card(&mut cpu, Some(board));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    for (name, value) in env {
        assert!(cpu.set_env(name, value));
    }
    assert!(cpu.load_executable("T.EXE", None));
    run_until_done(&mut cpu, data);
    (cpu, data)
}

/// A Glide 3 program that opens the card at 640x480 and `refresh` (a
/// GrScreenRefresh_t), grSstWinOpen's result its result 2, and asks
/// grQueryResolutions how many bytes 640x480 has at any rate (result 3)
/// and at the template's rate `rate` (result 4).
fn glide3_refresh_program(refresh: u32, rate: u32) -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    let any = GR_QUERY_ANY;
    for (at, template) in [
        (QUERY, [GR_RESOLUTION_640X480, any, any, any]),
        (ANSWERS, [GR_RESOLUTION_640X480, rate, any, any]),
    ] {
        for (i, v) in template.iter().enumerate() {
            put32(&mut d, at + 4 * i as u32, *v);
        }
    }
    program_of("GLIDE3X.DLL", GLIDE3, &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.call(a, l, "_grGlideInit@0", &[])?;
        c.call(a, l, "_grSstSelect@4", &[Arg::I(0)])?;
        c.call(
            a,
            l,
            "_grSstWinOpen@28",
            &[
                Arg::I(0),
                Arg::I(GR_RESOLUTION_640X480),
                Arg::I(refresh),
                Arg::I(GR_COLORFORMAT_ARGB),
                Arg::I(GR_ORIGIN_UPPER_LEFT),
                Arg::I(2),
                Arg::I(1),
            ],
        )?;
        c.call(a, l, "_grQueryResolutions@8", &[Arg::At(QUERY), Arg::I(0)])?;
        c.call(
            a,
            l,
            "_grQueryResolutions@8",
            &[Arg::At(ANSWERS), Arg::I(0)],
        )?;
        stay(a, l)
    })
}

/// Whether `hz` is the rate `want` within one and a half percent. VESA's
/// modes miss their names by up to that: its 640x480 at 72 Hz is 72.81 Hz.
fn near(hz: f64, want: u32) -> bool {
    (hz - want as f64).abs() < want as f64 * 0.015
}

#[test]
fn gr_sst_win_open_runs_the_card_at_the_rate_asked_for() {
    // The rates each card's Glide has at 640x480 besides 60 Hz: 3dfx's
    // initialisation code for the Voodoo Graphics and Voodoo2, the mode
    // table for the Voodoo3.
    for (board, rates) in [
        (Board::Standard, &[75, 85, 120][..]),
        (Board::Voodoo2, &[75, 85, 120][..]),
        (Board::Voodoo3, &[72, 75, 85, 100, 120][..]),
    ] {
        for &hz in rates {
            let test = format!("refresh_{board:?}_{hz}");
            let (opened, got) = open_at(&test, board, GR_RESOLUTION_640X480, refresh_of(hz), &[]);
            assert!(opened, "{board:?} at {hz} Hz");
            assert!(near(got, hz), "{board:?} at {hz} Hz runs at {got}");
        }
    }
    // VESA's 640x480 at 75 Hz is 75 Hz to the hundredth: 840 by 500 at
    // 31.5 MHz.
    let (_, v2) = open_at("refresh_v2_exact", Board::Voodoo2, GR_RESOLUTION_640X480, 3, &[]);
    assert!((v2 - 75.0).abs() < 0.01, "a Voodoo2 at 75 Hz runs at {v2}");
    // Other sizes: a Voodoo2's 800x600 at 120 Hz, a Voodoo3's 1024x768 at
    // 100 Hz, and its 320x240, shown as 640x480, at 85.
    for (board, resolution, hz) in [
        (Board::Voodoo2, GR_RESOLUTION_800X600, 120),
        (Board::Voodoo3, GR_RESOLUTION_1024X768, 100),
        (Board::Voodoo3, GR_RESOLUTION_320X240, 85),
    ] {
        let test = format!("refresh_{board:?}_{resolution}_{hz}");
        let (opened, got) = open_at(&test, board, resolution, refresh_of(hz), &[]);
        assert!(opened && near(got, hz), "{board:?} {resolution} at {hz} Hz: {got}");
    }
}

#[test]
fn a_rate_the_size_lacks_opens_the_sizes_own_mode() {
    // No card has 640x480 at 70, 80 or 90 Hz. A Voodoo Graphics' and
    // Voodoo2's library opens the size's own mode instead, and a
    // Voodoo3's on Windows sets the mode at the display's default rate.
    for hz in [70, 80, 90] {
        let refresh = refresh_of(hz);
        for board in [Board::Voodoo2, Board::Voodoo3] {
            let test = format!("refresh_{board:?}_lacks_{hz}");
            let (opened, got) = open_at(&test, board, GR_RESOLUTION_640X480, refresh, &[]);
            assert!(
                opened && near(got, 60),
                "{board:?} asked for {hz} Hz: {got}"
            );
        }
    }
    // The size's own mode is 70 Hz at 640x400, and 72 Hz at a Voodoo
    // Graphics' 512x384 (sst1InitVideo, sst1InitFindVideoTimingStruct).
    for (board, resolution, hz) in [
        (Board::Standard, GR_RESOLUTION_640X400, 70),
        (Board::Voodoo2, GR_RESOLUTION_640X400, 70),
        (Board::Standard, GR_RESOLUTION_512X384, 72),
    ] {
        let test = format!("refresh_{board:?}_{resolution}_own");
        let (opened, got) = open_at(&test, board, resolution, GR_REFRESH_60HZ, &[]);
        assert!(opened && near(got, hz), "{board:?} {resolution}: {got}");
    }
    // A value that is no rate: a Voodoo Graphics' library refuses it, the
    // others open at 60 Hz.
    let none = 0xFF;
    let (opened, _) = open_at("refresh_none_v1", Board::Standard, GR_RESOLUTION_640X480, none, &[]);
    assert!(!opened);
    for board in [Board::Voodoo2, Board::Voodoo3] {
        let test = format!("refresh_none_{board:?}");
        let (opened, got) = open_at(&test, board, GR_RESOLUTION_640X480, none, &[]);
        assert!(opened && near(got, 60), "{board:?}: {got}");
    }
}

#[test]
fn sixty_hz_runs_vesas_640x480_on_every_card() {
    // Most games ask for 60 Hz. Every card runs VESA's 640x480 then: 525
    // lines, 480 of them shown, at 25.175 MHz, 59.94 Hz. A Voodoo
    // Graphics' or Voodoo2's clock comes from its DAC's PLL, as 3dfx's
    // libraries program it for every mode.
    for board in [Board::Standard, Board::Voodoo2] {
        let test = format!("refresh_60_{board:?}");
        let (program, data) = refresh_program(GR_RESOLUTION_640X480, GR_REFRESH_60HZ);
        let mut cpu = machine(&test, Some(board), program);
        run_until_done(&mut cpu, data);
        let t = cpu.bus.voodoo.as_ref().unwrap().timing();
        assert_eq!((t.total, t.display), (525, 480), "{board:?}");
        assert!((t.hz() - 59.94).abs() < 0.02, "{board:?}: {}", t.hz());
    }
    let (opened, got) = open_at(
        "refresh_60_v3",
        Board::Voodoo3,
        GR_RESOLUTION_640X480,
        GR_REFRESH_60HZ,
        &[],
    );
    assert!(opened && (got - 59.94).abs() < 0.02, "{got}");
}

#[test]
fn a_second_open_runs_at_its_own_rate() {
    // Closing and opening the card again sets the rate anew: 75 Hz after
    // 60, 60 after 75, and 75 again after 75.
    let r = |hz| refresh_of(hz);
    for board in [Board::Standard, Board::Voodoo2, Board::Voodoo3] {
        for (first, second, want) in [(60, 75, 75.0), (75, 60, 59.94), (75, 75, 75.0)] {
            let test = format!("reopen_{board:?}_{first}_{second}");
            let (cpu, data) = run_with(&test, board, reopen_program(r(first), r(second)), &[]);
            // Results 2 and 4: the two opens.
            assert!(result(&cpu, data, 2) != 0 && result(&cpu, data, 4) != 0, "{test}");
            let hz = cpu.bus.voodoo.as_ref().unwrap().timing().hz();
            assert!((hz - want).abs() < 0.02, "{test}: {hz}");
        }
    }
}

#[test]
fn the_environment_overrides_the_rate_as_3dfxs_libraries_read_it() {
    let at = |test: &str, board, refresh, env: &[(&str, &str)]| {
        let (opened, got) = open_at(test, board, GR_RESOLUTION_640X480, refresh, env);
        assert!(opened, "{test}");
        got
    };
    let r60 = GR_REFRESH_60HZ;
    let r85 = refresh_of(85);
    assert!(near(at("env_v1", Board::Standard, r60, &[("SST_SCREENREFRESH", "75")]), 75));
    assert!(near(at("env_v2", Board::Voodoo2, r60, &[("SSTV2_SCREENREFRESH", "120")]), 120));
    // A number other than the library's rates is 60 Hz; the size's own
    // variable comes last.
    assert!(near(at("env_v2_72", Board::Voodoo2, r85, &[("SSTV2_SCREENREFRESH", "72")]), 60));
    let both = [("SSTV2_SCREENREFRESH", "120"), ("SSTV2_REFRESH_640x480", "85")];
    assert!(near(at("env_v2_size", Board::Voodoo2, r60, &both), 85));
    // Glide 2 on a Voodoo3 doesn't read the Voodoo2's variables.
    assert!(near(at("env_v3", Board::Voodoo3, r60, &[("SSTV2_SCREENREFRESH", "85")]), 60));
}

#[test]
fn glide3_on_a_voodoo3_takes_fx_glide_refresh_and_lists_every_rate() {
    // FX_GLIDE_REFRESH, in Hz, overrides the program's rate
    // (hwcInitVideo in 3dfx's minihwc).
    let program = glide3_refresh_program(GR_REFRESH_60HZ, GR_REFRESH_60HZ);
    let env = [("FX_GLIDE_REFRESH", "85")];
    let (cpu, data) = run_with("g3_refresh_v3", Board::Voodoo3, program, &env);
    assert_ne!(result(&cpu, data, 2), 0, "grSstWinOpen");
    let hz = cpu.bus.voodoo.as_ref().unwrap().timing().hz();
    assert!(near(hz, 85), "{hz}");
    // grQueryResolutions lists 640x480 at each of the nine rates, with
    // as many numbers of buffers at each as at 60 Hz: grSstWinOpen
    // leaves the rate to the display driver.
    let (any, at_60) = (result(&cpu, data, 3), result(&cpu, data, 4));
    assert!(at_60 > 0);
    assert_eq!(any, 9 * at_60);
}

#[test]
fn glide3_on_a_voodoo2_lists_the_rates_each_size_has() {
    // 640x480 at 60, 75, 85 and 120 Hz. FX_GLIDE_REFRESH is only the
    // Banshee's and Voodoo3's.
    let env = [("FX_GLIDE_REFRESH", "85")];
    let program = glide3_refresh_program(GR_REFRESH_60HZ, GR_REFRESH_60HZ);
    let (cpu, data) = run_with("g3_refresh_v2", Board::Voodoo2, program, &env);
    assert_ne!(result(&cpu, data, 2), 0, "grSstWinOpen");
    let hz = cpu.bus.voodoo.as_ref().unwrap().timing().hz();
    assert!(near(hz, 60), "{hz}");
    let (any, at_60) = (result(&cpu, data, 3), result(&cpu, data, 4));
    assert!(at_60 > 0);
    assert_eq!(any, 4 * at_60);
    // None at 80 Hz.
    let program = glide3_refresh_program(GR_REFRESH_60HZ, refresh_of(80));
    let (cpu, data) = run_with("g3_refresh_v2_80", Board::Voodoo2, program, &[]);
    assert_eq!(result(&cpu, data, 4), 0);
}

#[test]
fn glide3_on_a_voodoo3_dithers_2x2_without_the_subtraction() {
    // grSstWinOpen sets grDitherMode(GR_DITHER_4x4) (gsst.c). The
    // Voodoo3's Glide 3 takes the 2x2 matrix for it and leaves the
    // alpha blending dither subtraction off, as the control panel's
    // "Alpha Blending Quality" has it unless the user picks "Smoother"
    // (gglide.c, gpci.c). The Voodoo2's dithers 4x4 with the
    // subtraction.
    let (dither, dither_2x2, subtract) = (1 << 8, 1 << 11, 1 << 19);
    for (board, want) in [
        (Board::Voodoo3, dither | dither_2x2),
        (Board::Voodoo2, dither | subtract),
    ] {
        let program = glide3_refresh_program(GR_REFRESH_60HZ, GR_REFRESH_60HZ);
        let (cpu, data) = run_with(&format!("g3_dither_{board:?}"), board, program, &[]);
        assert_ne!(result(&cpu, data, 2), 0, "grSstWinOpen");
        let fbz = cpu.bus.voodoo.as_ref().unwrap().reg[0x110 / 4];
        assert_eq!(fbz & (dither | dither_2x2 | subtract), want, "{board:?}");
    }
}

/// Where `swapping_program` counts its swaps, and its second thread its
/// passes.
const FRAMES: u32 = 0xE00;
const WORKER: u32 = 0xE04;

/// A program that opens the card and swaps as fast as it can, without
/// waiting for the retrace, counting its swaps in FRAMES, while a second
/// thread counts in WORKER.
fn swapping_program() -> (Vec<u8>, u32) {
    let d = vec![0u8; DATA_SIZE];
    program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        open_card(&mut c, a, l, GR_RESOLUTION_640X480)?;
        // CreateThread's last three arguments, then its start address,
        // which the call pushes: the code after it, the thread's.
        let (mut thread, mut spin, mut frame) =
            (a.create_label(), a.create_label(), a.create_label());
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(thread)?;
        a.set_label(&mut spin)?;
        a.inc(dword_ptr(l.at(WORKER)))?;
        a.jmp(spin)?;
        a.set_label(&mut thread)?;
        a.push(0)?;
        a.push(0)?;
        a.call(dword_ptr(l.iat[GLIDE.len() + 2] as u64))?;
        a.set_label(&mut frame)?;
        c.call(a, l, "_grBufferSwap@4", &[Arg::I(0)])?;
        a.inc(dword_ptr(l.at(FRAMES)))?;
        a.jmp(frame)
    })
}

/// Swaps a second of `swapping_program` on `board` under the cap `fps`,
/// once it runs, and its second thread's passes then.
fn swap_rate(test: &str, board: Board, fps: Option<u32>) -> (f64, u32) {
    let (program, data) = swapping_program();
    let mut cpu = machine(test, Some(board), program);
    cpu.bus.set_fps_cap(fps);
    let run_until = |cpu: &mut Cpu, done: &dyn Fn(&Cpu) -> bool| {
        for _ in 0..200_000 {
            cpu.bus.start_batch(cpu.bus.clock.icount + 5_000);
            run_batch(cpu, &mut NoHook, false);
            if cpu.cr0 & 0x8000_0001 == 0x8000_0001 && done(cpu) {
                return;
            }
        }
        panic!("the program didn't get there: {:?}", printed(cpu));
    };
    run_until(&mut cpu, &|cpu| peek(cpu, data + FRAMES) >= 3);
    let start = cpu.bus.clock.now_ns();
    let (frames, worker) = (peek(&cpu, data + FRAMES), peek(&cpu, data + WORKER));
    run_until(&mut cpu, &|cpu| cpu.bus.clock.now_ns() >= start + 1_000_000_000);
    let seconds = (cpu.bus.clock.now_ns() - start) as f64 / 1e9;
    let shown = f64::from(peek(&cpu, data + FRAMES) - frames) / seconds;
    (shown, peek(&cpu, data + WORKER) - worker)
}

#[test]
fn glide_swaps_come_at_the_frame_rate_caps_rate() {
    for board in [Board::Voodoo2, Board::Voodoo3] {
        let test = format!("swap_cap_{board:?}");
        let (capped, worker) = swap_rate(&test, board, Some(30));
        assert!((capped - 30.0).abs() < 1.5, "{board:?}: {capped} swaps a second");
        // The swapping thread waits for its turns, and the other runs.
        assert!(worker > 100_000, "{board:?}: the other thread ran {worker} passes");
        let (uncapped, _) = swap_rate(&format!("{test}_off"), board, None);
        assert!(uncapped > 60.0, "{board:?}: {uncapped} swaps a second without the cap");
    }
}
