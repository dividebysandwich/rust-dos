//! The built-in Windows' OpenGL (OPENGL32.DLL): Win32 programs that set
//! a pixel format on a window's DC, make a context on the Voodoo3 (and
//! some of them on a ToadForce), draw with glBegin and glEnd and with
//! vertex arrays (shaded, textured, depth tested), read the pixels back
//! with glReadPixels and swap the buffers with GDI's SwapBuffers; one
//! that draws full screen on a Voodoo2 beside the VGA; and one on a
//! machine without a 3dfx card, which loads the DLL but has no pixel
//! format; GLU32.DLL's mipmaps, matrices and texts on top of it; and
//! display lists.
//! The programs are PE files made with rust-dos-pe's builder, their
//! code assembled with iced, as in win32_d3d_tests.rs. Each leaves its
//! results in its data and spins, and the test looks at them while the
//! program is still there.

use crate::dyndiff;
use iced_x86::code_asm::*;
use rust_dos::cpu::{CoreMode, Cpu, HostConsole};
use rust_dos::exec::{NoHook, run_batch};
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::voodoo::Board;
use rust_dos::win32::identity::ToadForceIdentity;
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
}

// The functions the programs import, and their places.
const USER32: &[&str] = &["CreateWindowExA", "GetDC"];
const GDI32: &[&str] = &["ChoosePixelFormat", "SetPixelFormat", "SwapBuffers"];
const OPENGL32: &[&str] = &[
    "wglCreateContext",
    "wglMakeCurrent",
    "wglGetProcAddress",
    "glGetString",
    "glGetError",
    "glClearColor",
    "glClear",
    "glBegin",
    "glEnd",
    "glColor3f",
    "glVertex2f",
    "glReadPixels",
    "glEnable",
    "glDepthFunc",
    "glGenTextures",
    "glBindTexture",
    "glTexImage2D",
    "glTexParameteri",
    "glTexEnvi",
    "glEnableClientState",
    "glVertexPointer",
    "glTexCoordPointer",
    "glDrawElements",
    "glVertex3f",
    "glDisable",
    "glViewport",
    "glMatrixMode",
    "glLoadIdentity",
    "glOrtho",
    "glFrustum",
    "glDepthRange",
    "glShadeModel",
    "glLightfv",
    "glLightf",
    "glMaterialfv",
    "glNormal3f",
    "glLightModeli",
    "glColorMaterial",
    "glGetLightfv",
    "glGetMaterialfv",
    "glIsEnabled",
    "glGetFloatv",
    "glPushAttrib",
    "glPopAttrib",
    "glScalef",
    "glNormalPointer",
    "glColorMask",
    "glNewList",
    "glEndList",
    "glCallList",
    "glCallLists",
    "glGenLists",
    "glDeleteLists",
    "glIsList",
    "glListBase",
    "glGetIntegerv",
    "glColor3fv",
    "glVertex2fv",
    "glTranslatef",
    "glDrawArrays",
    "glArrayElement",
    "glColorPointer",
    "wglShareLists",
    "wglDeleteContext",
    "glRasterPos2i",
    "glPixelStorei",
    "glTexCoord2f",
    "glIsTexture",
    "glDeleteTextures",
    "glTexSubImage2D",
    "glCopyTexSubImage2D",
    "glAreTexturesResident",
    "glPrioritizeTextures",
    "glGetTexLevelParameteriv",
    "glTexGeni",
    "glTexGenfv",
    "glGetTexGenfv",
    "glClipPlane",
    "glGetClipPlane",
    "glBitmap",
    "glCopyPixels",
    "wglUseFontBitmapsA",
    "glRasterPos3f",
    "glPassThrough",
    "glBlendFunc",
    "glColor4f",
    "glVertex4f",
    "glVertex3fv",
    "glVertex4fv",
    "glColor4fv",
    "glColor3ub",
    "glColor3ubv",
    "glColor4ub",
    "glColor4ubv",
    "glNormal3fv",
    "glTexCoord2fv",
    "glTexCoord4f",
    "glTexCoord4fv",
    "glPolygonOffset",
    "glPolygonMode",
    "glDepthMask",
];
const GLU32: &[&str] = &[
    "gluBuild2DMipmaps",
    "gluOrtho2D",
    "gluErrorString",
    "gluGetString",
];
const KERNEL32: &[&str] = &["CreateThread"];
/// USER32's imports after the others', so that the places above stay.
const USER32_MORE: &[&str] = &["ChangeDisplaySettingsA", "SendMessageA"];
/// GDI32's imports after the others', so that the places above stay.
const GDI32_MORE: &[&str] = &[
    "CreateCompatibleDC",
    "CreateDIBSection",
    "SelectObject",
    "TextOutA",
    "SetBkMode",
    "SetTextColor",
    "GetTextMetricsA",
];
const DDRAW: &[&str] = &["DirectDrawCreate"];
const CREATE_WINDOW: usize = 0;
const GET_DC: usize = 1;
const CHOOSE_PIXEL_FORMAT: usize = 2;
const SET_PIXEL_FORMAT: usize = 3;
const SWAP_BUFFERS: usize = 4;
const GL: usize = 5;
const WGL_CREATE_CONTEXT: usize = GL;
const WGL_MAKE_CURRENT: usize = GL + 1;
const WGL_GET_PROC_ADDRESS: usize = GL + 2;
const GET_STRING: usize = GL + 3;
const GET_ERROR: usize = GL + 4;
const CLEAR_COLOR: usize = GL + 5;
const CLEAR: usize = GL + 6;
const BEGIN: usize = GL + 7;
const END: usize = GL + 8;
const COLOR3F: usize = GL + 9;
const VERTEX2F: usize = GL + 10;
const READ_PIXELS: usize = GL + 11;
const ENABLE: usize = GL + 12;
const DEPTH_FUNC: usize = GL + 13;
const GEN_TEXTURES: usize = GL + 14;
const BIND_TEXTURE: usize = GL + 15;
const TEX_IMAGE_2D: usize = GL + 16;
const TEX_PARAMETERI: usize = GL + 17;
const TEX_ENVI: usize = GL + 18;
const ENABLE_CLIENT_STATE: usize = GL + 19;
const VERTEX_POINTER: usize = GL + 20;
const TEX_COORD_POINTER: usize = GL + 21;
const DRAW_ELEMENTS: usize = GL + 22;
const VERTEX3F: usize = GL + 23;
const DISABLE: usize = GL + 24;
const VIEWPORT: usize = GL + 25;
const MATRIX_MODE: usize = GL + 26;
const LOAD_IDENTITY: usize = GL + 27;
const ORTHO: usize = GL + 28;
const FRUSTUM: usize = GL + 29;
const DEPTH_RANGE: usize = GL + 30;
const SHADE_MODEL: usize = GL + 31;
const LIGHTFV: usize = GL + 32;
const LIGHTF: usize = GL + 33;
const MATERIALFV: usize = GL + 34;
const NORMAL3F: usize = GL + 35;
const LIGHT_MODELI: usize = GL + 36;
const COLOR_MATERIAL: usize = GL + 37;
const GET_LIGHTFV: usize = GL + 38;
const GET_MATERIALFV: usize = GL + 39;
const IS_ENABLED: usize = GL + 40;
const GET_FLOATV: usize = GL + 41;
const PUSH_ATTRIB: usize = GL + 42;
const POP_ATTRIB: usize = GL + 43;
const SCALEF: usize = GL + 44;
const NORMAL_POINTER: usize = GL + 45;
const COLOR_MASK: usize = GL + 46;
const NEW_LIST: usize = GL + 47;
const END_LIST: usize = GL + 48;
const CALL_LIST: usize = GL + 49;
const CALL_LISTS: usize = GL + 50;
const GEN_LISTS: usize = GL + 51;
const DELETE_LISTS: usize = GL + 52;
const IS_LIST: usize = GL + 53;
const LIST_BASE: usize = GL + 54;
const GET_INTEGERV: usize = GL + 55;
const COLOR3FV: usize = GL + 56;
const VERTEX2FV: usize = GL + 57;
const TRANSLATEF: usize = GL + 58;
const DRAW_ARRAYS: usize = GL + 59;
const ARRAY_ELEMENT: usize = GL + 60;
const COLOR_POINTER: usize = GL + 61;
const WGL_SHARE_LISTS: usize = GL + 62;
const WGL_DELETE_CONTEXT: usize = GL + 63;
const RASTER_POS2I: usize = GL + 64;
const PIXEL_STOREI: usize = GL + 65;
const TEX_COORD2F: usize = GL + 66;
const IS_TEXTURE: usize = GL + 67;
const DELETE_TEXTURES: usize = GL + 68;
const TEX_SUB_IMAGE_2D: usize = GL + 69;
const COPY_TEX_SUB_IMAGE_2D: usize = GL + 70;
const ARE_TEXTURES_RESIDENT: usize = GL + 71;
const PRIORITIZE_TEXTURES: usize = GL + 72;
const GET_TEX_LEVEL_PARAMETERIV: usize = GL + 73;
const TEX_GENI: usize = GL + 74;
const TEX_GENFV: usize = GL + 75;
const GET_TEX_GENFV: usize = GL + 76;
const CLIP_PLANE: usize = GL + 77;
const GET_CLIP_PLANE: usize = GL + 78;
const BITMAP: usize = GL + 79;
const COPY_PIXELS: usize = GL + 80;
const WGL_USE_FONT_BITMAPS: usize = GL + 81;
const RASTER_POS3F: usize = GL + 82;
const PASS_THROUGH: usize = GL + 83;
const BLEND_FUNC: usize = GL + 84;
const COLOR4F: usize = GL + 85;
const VERTEX4F: usize = GL + 86;
const VERTEX3FV: usize = GL + 87;
const VERTEX4FV: usize = GL + 88;
const COLOR4FV: usize = GL + 89;
const COLOR3UB: usize = GL + 90;
const COLOR3UBV: usize = GL + 91;
const COLOR4UB: usize = GL + 92;
const COLOR4UBV: usize = GL + 93;
const NORMAL3FV: usize = GL + 94;
const TEX_COORD2FV: usize = GL + 95;
const TEX_COORD4F: usize = GL + 96;
const TEX_COORD4FV: usize = GL + 97;
const POLYGON_OFFSET: usize = GL + 98;
const POLYGON_MODE: usize = GL + 99;
const DEPTH_MASK: usize = GL + 100;
const GLU: usize = GL + OPENGL32.len();
const BUILD_2D_MIPMAPS: usize = GLU;
const ORTHO_2D: usize = GLU + 1;
const ERROR_STRING: usize = GLU + 2;
const GLU_GET_STRING: usize = GLU + 3;
const CREATE_THREAD: usize = GLU + GLU32.len();
const CHANGE_DISPLAY_SETTINGS: usize = CREATE_THREAD + KERNEL32.len();
const SEND_MESSAGE: usize = CHANGE_DISPLAY_SETTINGS + 1;
const GDI_MORE: usize = CHANGE_DISPLAY_SETTINGS + USER32_MORE.len();
const CREATE_COMPATIBLE_DC: usize = GDI_MORE;
const CREATE_DIB_SECTION: usize = GDI_MORE + 1;
const SELECT_OBJECT: usize = GDI_MORE + 2;
const TEXT_OUT: usize = GDI_MORE + 3;
const SET_BK_MODE: usize = GDI_MORE + 4;
const SET_TEXT_COLOR: usize = GDI_MORE + 5;
const GET_TEXT_METRICS: usize = GDI_MORE + 6;
const DIRECT_DRAW_CREATE: usize = GDI_MORE + GDI32_MORE.len();

/// A program importing the functions above, with `data` and the code
/// `f` makes, and where its data is.
fn program(
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> (Vec<u8>, u32) {
    program_importing(data, true, f)
}

/// `program`, importing DirectDraw's function only with `ddraw`: a
/// program without it doesn't load DDRAW.DLL, as GLQuake doesn't.
fn program_importing(
    data: &[u8],
    ddraw: bool,
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> (Vec<u8>, u32) {
    let mut b = Builder::exe(BASE);
    let list =
        |names: &[&'static str]| -> Vec<Imp> { names.iter().map(|n| Imp::Name(n)).collect() };
    let (user, gdi, gl, glu) = (list(USER32), list(GDI32), list(OPENGL32), list(GLU32));
    let (kernel, user_more) = (list(KERNEL32), list(USER32_MORE));
    let gdi_more = list(GDI32_MORE);
    let ddraw_imports = list(DDRAW);
    let mut dlls: Vec<(&str, &[Imp])> = vec![
        ("USER32.DLL", &user),
        ("GDI32.DLL", &gdi),
        ("OPENGL32.DLL", &gl),
        ("GLU32.DLL", &glu),
        ("KERNEL32.DLL", &kernel),
        ("USER32.DLL", &user_more),
        ("GDI32.DLL", &gdi_more),
    ];
    if ddraw {
        dlls.push(("DDRAW.DLL", &ddraw_imports));
    }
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

/// A machine with the built-in Windows on, `program` loaded from the
/// shell as T.EXE, and a Voodoo3 as its display adapter when `voodoo3`.
fn machine(test: &str, voodoo3: bool, program: Vec<u8>) -> Box<Cpu> {
    machine_with(test, voodoo3.then_some(Board::Voodoo3), program)
}

/// A machine with the built-in Windows on, `program` loaded from the
/// shell as T.EXE, and the 3dfx card `card`: a Voodoo3 is the display
/// adapter, a Voodoo2 a card beside the VGA.
fn machine_with(test: &str, card: Option<Board>, program: Vec<u8>) -> Box<Cpu> {
    let adapter = (card == Some(Board::Voodoo3)).then_some(Adapter::Voodoo3);
    boot(test, adapter, card, program)
}

/// A machine with the built-in Windows on, `program` loaded from the
/// shell as T.EXE, `adapter` as its display adapter (the VGA when
/// None), and the 3dfx card `voodoo`.
fn boot(test: &str, adapter: Option<Adapter>, voodoo: Option<Board>, program: Vec<u8>) -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_opengl").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    if let Some(adapter) = adapter {
        let setup = VideoSetup {
            adapter,
            mono_monitor: false,
        };
        rust_dos::video::bios::install(&mut cpu.bus, setup);
    }
    if voodoo.is_some() {
        cpu.bus.configure_voodoo(voodoo);
    }
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

/// The display adapter that draws a test's scene.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Draws {
    Voodoo3,
    ToadForce,
}

/// A machine with the built-in Windows on, `program` loaded from the
/// shell as T.EXE, and `card` as its display adapter. Its folder is
/// `folder_on(test, card)`.
fn machine_on(test: &str, card: Draws, program: Vec<u8>) -> Box<Cpu> {
    match card {
        Draws::Voodoo3 => machine(test, true, program),
        Draws::ToadForce => boot(
            &format!("{test}_toadforce"),
            Some(Adapter::ToadForce),
            None,
            program,
        ),
    }
}

/// The folder of `machine_on(test, card)`'s machine, which only that
/// test makes and empties: the place for the files the test writes.
fn folder_on(test: &str, card: Draws) -> PathBuf {
    let name = match card {
        Draws::Voodoo3 => test.to_string(),
        Draws::ToadForce => format!("{test}_toadforce"),
    };
    PathBuf::from("target/test_win32_opengl").join(name)
}

/// On a ToadForce, the card drew and took every command its drivers
/// gave it.
fn card_drew(cpu: &Cpu, card: Draws) {
    if card != Draws::ToadForce {
        return;
    }
    let counts = cpu.bus.toadforce.as_ref().expect("a ToadForce").counts();
    assert_eq!(counts.rejected, 0, "{counts:?}");
    assert!(counts.primitives > 0, "{counts:?}");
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

/// The program's bytes from `lin` to a zero.
fn peek_string(cpu: &Cpu, lin: u32) -> String {
    let mut out = Vec::new();
    for i in 0..256 {
        let b = (peek(cpu, (lin + i) & !3) >> (8 * ((lin + i) & 3))) as u8;
        if b == 0 {
            break;
        }
        out.push(b);
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Run the program until it says it is done (DONE in its data).
fn run_until_done(cpu: &mut Cpu, data: u32) {
    for _ in 0..400 {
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

// The data's layout.
const HWND: u32 = 0x00;
const HDC: u32 = 0x04;
const HGLRC: u32 = 0x08;
const TEXTURE: u32 = 0x0C;
const DONE: u32 = 0xF0;
const CLASS: u32 = 0x100;
const PFD: u32 = 0x110;
const PROC_NAME: u32 = 0x140;
const TEXELS: u32 = 0x200;
const VERTICES: u32 = 0x300;
const TEX_COORDS: u32 = 0x380;
const INDICES: u32 = 0x3C0;
/// The results of the calls, one after another.
const RESULTS: u32 = 0x400;
/// The pixels glReadPixels reads: 64x64, RGBA.
const PIXELS: u32 = 0x1000;
const DATA_SIZE: usize = 0x5000;

const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;

const GL_VENDOR: u32 = 0x1F00;
const GL_RENDERER: u32 = 0x1F01;
const GL_EXTENSIONS: u32 = 0x1F03;
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_DEPTH_BUFFER_BIT: u32 = 0x100;
const GL_POINTS: u32 = 0;
const GL_TRIANGLES: u32 = 4;
const GL_TRIANGLE_FAN: u32 = 6;
const GL_FLAT: u32 = 0x1D00;
const GL_SMOOTH: u32 = 0x1D01;
const GL_QUADS: u32 = 7;
const GL_RGBA: u32 = 0x1908;
const GL_RGB: u32 = 0x1907;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_UNSIGNED_SHORT: u32 = 0x1403;
const GL_UNSIGNED_INT: u32 = 0x1405;
const GL_MODULATE: u32 = 0x2100;
const GL_PROJECTION: u32 = 0x1701;
const GL_MODELVIEW: u32 = 0x1700;
const GL_FLOAT: u32 = 0x1406;
const GL_DEPTH_TEST: u32 = 0x0B71;
const GL_LESS: u32 = 0x0201;
const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
const GL_NEAREST: u32 = 0x2600;
const GL_TEXTURE_ENV: u32 = 0x2300;
const GL_TEXTURE_ENV_MODE: u32 = 0x2200;
const GL_REPLACE: u32 = 0x1E01;
const GL_BLEND: u32 = 0x0BE2;
const GL_SRC_ALPHA: u32 = 0x0302;
const GL_ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
const GL_VERTEX_ARRAY: u32 = 0x8074;
const GL_TEXTURE_COORD_ARRAY: u32 = 0x8078;

fn put(data: &mut [u8], offset: u32, bytes: &[u8]) {
    data[offset as usize..offset as usize + bytes.len()].copy_from_slice(bytes);
}

fn put32(data: &mut [u8], offset: u32, value: u32) {
    put(data, offset, &value.to_le_bytes());
}

fn put_f32s(data: &mut [u8], offset: u32, values: &[f32]) {
    for (i, v) in values.iter().enumerate() {
        put32(data, offset + 4 * i as u32, v.to_bits());
    }
}

/// The data the programs start with: the window class's name, a
/// PIXELFORMATDESCRIPTOR asking for 32-bit color, double buffered,
/// with a depth buffer, and a function's name for wglGetProcAddress.
fn data() -> Vec<u8> {
    let mut d = vec![0u8; DATA_SIZE];
    put(&mut d, CLASS, b"Static\0");
    put(&mut d, PFD, &40u16.to_le_bytes());
    put(&mut d, PFD + 2, &1u16.to_le_bytes());
    // PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER.
    put32(&mut d, PFD + 4, 0x25);
    d[(PFD + 9) as usize] = 32;
    d[(PFD + 23) as usize] = 24;
    put(&mut d, PROC_NAME, b"glActiveTextureARB\0");
    d
}

/// An argument a program passes.
#[derive(Clone, Copy)]
enum Arg {
    /// A value.
    I(u32),
    /// A float.
    F(f32),
    /// The address of the data's byte at an offset.
    At(u32),
    /// The value in the data at an offset.
    Val(u32),
    /// A double, in two words.
    D(f64),
}

/// The program's calls, their results one after another in RESULTS.
struct Calls {
    next: u32,
}

impl Calls {
    /// Call the import `index` with `args`, and keep what it returns.
    fn api(
        &mut self,
        a: &mut CodeAssembler,
        l: &Layout,
        index: usize,
        args: &[Arg],
    ) -> Result<(), IcedError> {
        gl(a, l, index, args)?;
        a.mov(dword_ptr(l.at(RESULTS + 4 * self.next)), eax)?;
        self.next += 1;
        Ok(())
    }
}

/// Call the import `index` with `args`, its result left in EAX.
fn gl(a: &mut CodeAssembler, l: &Layout, index: usize, args: &[Arg]) -> Result<(), IcedError> {
    push(a, l, args)?;
    a.call(dword_ptr(l.iat[index] as u64))
}

/// Push a call's arguments.
fn push(a: &mut CodeAssembler, l: &Layout, args: &[Arg]) -> Result<(), IcedError> {
    for arg in args.iter().rev() {
        match *arg {
            Arg::I(v) => a.push(v as i32)?,
            Arg::F(v) => a.push(v.to_bits() as i32)?,
            Arg::At(o) => a.push(l.at(o) as i32)?,
            Arg::Val(o) => a.push(dword_ptr(l.at(o)))?,
            // The high word first, so that the low one is below it.
            Arg::D(v) => {
                a.push((v.to_bits() >> 32) as u32 as i32)?;
                a.push(v.to_bits() as u32 as i32)?;
            }
        }
    }
    Ok(())
}

/// The end of a program: DONE set, and it spins, its memory there to
/// look at.
fn finish(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    a.mov(dword_ptr(l.at(DONE)), 1)?;
    let mut again = a.create_label();
    a.set_label(&mut again)?;
    a.jmp(again)
}

/// Make a 64x64 window and its DC, choose and set a pixel format, and
/// make a context current on it: six results.
fn start(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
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
    c.api(a, l, CHOOSE_PIXEL_FORMAT, &[Arg::Val(HDC), Arg::At(PFD)])?;
    a.push(l.at(PFD) as i32)?;
    a.push(eax)?;
    a.push(dword_ptr(l.at(HDC)))?;
    a.call(dword_ptr(l.iat[SET_PIXEL_FORMAT] as u64))?;
    a.mov(dword_ptr(l.at(RESULTS + 4 * c.next)), eax)?;
    c.next += 1;
    c.api(a, l, WGL_CREATE_CONTEXT, &[Arg::Val(HDC)])?;
    a.mov(dword_ptr(l.at(HGLRC)), eax)?;
    c.api(a, l, WGL_MAKE_CURRENT, &[Arg::Val(HDC), Arg::Val(HGLRC)])
}

/// Read the 64x64 pixels into PIXELS, swap the buffers and ask for the
/// error.
fn read_back(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    c.api(
        a,
        l,
        READ_PIXELS,
        &[
            Arg::I(0),
            Arg::I(0),
            Arg::I(64),
            Arg::I(64),
            Arg::I(GL_RGBA),
            Arg::I(GL_UNSIGNED_BYTE),
            Arg::At(PIXELS),
        ],
    )?;
    c.api(a, l, SWAP_BUFFERS, &[Arg::Val(HDC)])?;
    c.api(a, l, GET_ERROR, &[])
}

/// The pixel at (x, y) from the bottom left, red, green and blue.
fn pixel(cpu: &Cpu, data: u32, x: u32, y: u32) -> [u8; 3] {
    let p = peek(cpu, data + PIXELS + 4 * (y * 64 + x));
    [p as u8, (p >> 8) as u8, (p >> 16) as u8]
}

#[test]
fn a_context_draws_a_shaded_triangle_and_reads_it_back() {
    shaded_triangle(Draws::Voodoo3, Default::default());
}

#[test]
fn a_context_on_a_toadforce_draws_a_shaded_triangle_and_reads_it_back() {
    shaded_triangle(Draws::ToadForce, Default::default());
}

/// With `toadforce_identity=toadforce`, the ToadForce's driver names the
/// card itself.
#[test]
fn a_toadforce_with_its_own_identity_names_itself() {
    shaded_triangle(Draws::ToadForce, ToadForceIdentity::Own);
}

fn shaded_triangle(card: Draws, identity: ToadForceIdentity) {
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, GET_STRING, &[Arg::I(GL_VENDOR)])?;
        c.api(a, l, GET_STRING, &[Arg::I(GL_RENDERER)])?;
        c.api(a, l, GET_STRING, &[Arg::I(GL_EXTENSIONS)])?;
        c.api(a, l, WGL_GET_PROC_ADDRESS, &[Arg::At(PROC_NAME)])?;
        let blue = [Arg::F(0.0), Arg::F(0.0), Arg::F(1.0), Arg::F(1.0)];
        c.api(a, l, CLEAR_COLOR, &blue)?;
        c.api(
            a,
            l,
            CLEAR,
            &[Arg::I(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT)],
        )?;
        // A red triangle over the bottom left half.
        c.api(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        c.api(a, l, COLOR3F, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
        c.api(a, l, VERTEX2F, &[Arg::F(-1.0), Arg::F(-1.0)])?;
        c.api(a, l, VERTEX2F, &[Arg::F(1.0), Arg::F(-1.0)])?;
        c.api(a, l, VERTEX2F, &[Arg::F(-1.0), Arg::F(1.0)])?;
        c.api(a, l, END, &[])?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let test = format!("triangle_{card:?}_{}", identity.name());
    let mut cpu = machine_on(&test, card, exe);
    cpu.bus.toadforce_identity = identity;
    run_until_done(&mut cpu, data);
    let r: Vec<u32> = (0..21)
        .map(|i| peek(&cpu, data + RESULTS + 4 * i))
        .collect();
    // The window, its DC, the double-buffered format, set, a context,
    // made current.
    assert_ne!(r[0], 0, "window");
    assert_ne!(r[1], 0, "DC");
    assert_eq!(r[2], 2, "the double-buffered pixel format");
    assert_eq!(r[3], 1, "SetPixelFormat");
    assert_ne!(r[4], 0, "wglCreateContext");
    assert_eq!(r[5], 1, "wglMakeCurrent");
    if card == Draws::Voodoo3 {
        assert_eq!(peek_string(&cpu, r[6]), "3Dfx Interactive Inc.");
        assert!(peek_string(&cpu, r[7]).starts_with("3Dfx/Voodoo3"));
    } else if identity == ToadForceIdentity::Own {
        assert_eq!(peek_string(&cpu, r[6]), "Rust-DOS");
        assert_eq!(peek_string(&cpu, r[7]), "ToadForce/64 MB");
    } else {
        // The default identity's names (`toadforce_identity`), with the
        // processor's extensions the driver uses.
        assert_eq!(peek_string(&cpu, r[6]), "NVIDIA Corporation");
        let sse = if cpu.model.has_sse() { "/SSE" } else { "" };
        assert_eq!(peek_string(&cpu, r[7]), format!("GeForce4 MX 440/AGP{sse}"));
    }
    card_drew(&cpu, card);
    let extensions = peek_string(&cpu, r[8]);
    assert!(extensions.contains("GL_ARB_multitexture"));
    // As 3dfx's Voodoo3 ICD has it; Myth II 1.8.3 needs it of OpenGL 1.1.
    assert!(extensions.split(' ').any(|e| e == "GL_EXT_bgra"));
    assert_ne!(r[9], 0, "glActiveTextureARB");
    // SwapBuffers, and no error.
    assert_eq!(r[19], 1, "SwapBuffers");
    assert_eq!(r[20], 0, "glGetError");
    assert_eq!(pixel(&cpu, data, 4, 4), [255, 0, 0]);
    assert_eq!(pixel(&cpu, data, 60, 60), [0, 0, 255]);
    if card == Draws::ToadForce {
        // The window's buffers are of the desktop's format, 8 bits a
        // channel, so SwapBuffers is a copy of the card's (`BLT`) and
        // the processor reads nothing of the back buffer. The screen
        // has the triangle's red and the clear's blue, half of the
        // window's 64x64 pixels each.
        cpu.bus.toadforce_flush();
        let counts = cpu.bus.toadforce.as_ref().unwrap().counts();
        assert!(counts.blt >= 1, "{counts:?}");
        let screen = &cpu.bus.vbe.vram[..640 * 480 * 4];
        let count = |colour: u32| {
            let pixels = screen.as_chunks::<4>().0.iter();
            let same = |p: &&[u8; 4]| u32::from_le_bytes([p[0], p[1], p[2], 0]) == colour;
            pixels.filter(same).count()
        };
        assert!((1900..2200).contains(&count(0xFF_0000)), "red");
        assert!((1900..2200).contains(&count(0xFF)), "blue");
    }
}

#[test]
fn the_color_mask_on_a_toadforce_writes_the_channels_it_lets_through() {
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let blue = [Arg::F(0.0), Arg::F(0.0), Arg::F(1.0), Arg::F(1.0)];
        c.api(a, l, CLEAR_COLOR, &blue)?;
        c.api(a, l, CLEAR, &[Arg::I(GL_COLOR_BUFFER_BIT)])?;
        // White with only red let through over the bottom left half,
        // then green with nothing let through over the top right half.
        let red_only = [Arg::I(1), Arg::I(0), Arg::I(0), Arg::I(1)];
        c.api(a, l, COLOR_MASK, &red_only)?;
        triangle(a, l, &mut c, [1.0, 1.0, 1.0], BOTTOM_LEFT)?;
        c.api(a, l, COLOR_MASK, &[Arg::I(0); 4])?;
        triangle(a, l, &mut c, [0.0, 1.0, 0.0], TOP_RIGHT)?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine_on("color_mask", Draws::ToadForce, exe);
    run_until_done(&mut cpu, data);
    card_drew(&cpu, Draws::ToadForce);
    // Six results of `start`, two of the clear, a mask and a
    // triangle's six twice, glReadPixels and SwapBuffers.
    let error = peek(&cpu, data + RESULTS + 4 * (6 + 2 + 2 * 7 + 2));
    assert_eq!(error, 0, "glGetError");
    // Red written over the blue, which stays.
    assert_eq!(pixel(&cpu, data, 4, 4), [255, 0, 255]);
    assert_eq!(pixel(&cpu, data, 60, 60), [0, 0, 255]);
}

#[test]
fn draws_of_one_state_on_a_toadforce_reach_direct3d_as_one() {
    // Three triangles, the last over the first, with a call of the
    // function `between` after the first: how often Direct3D's HAL
    // set the card up for a draw.
    let binds = |name: &str, between: Option<(usize, u32)>| {
        let (exe, data) = program(&data(), |a, l| {
            let mut c = Calls { next: 0 };
            start(a, l, &mut c)?;
            let both = [Arg::I(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT)];
            c.api(a, l, CLEAR, &both)?;
            triangle(a, l, &mut c, [1.0, 0.0, 0.0], BOTTOM_LEFT)?;
            if let Some((function, cap)) = between {
                c.api(a, l, function, &[Arg::I(cap)])?;
            }
            triangle(a, l, &mut c, [0.0, 1.0, 0.0], TOP_RIGHT)?;
            triangle(a, l, &mut c, [0.0, 0.0, 1.0], BOTTOM_LEFT)?;
            read_back(a, l, &mut c)?;
            finish(a, l)
        });
        let mut cpu = machine_on(name, Draws::ToadForce, exe);
        run_until_done(&mut cpu, data);
        card_drew(&cpu, Draws::ToadForce);
        // In the order they were given: the third over the first.
        assert_eq!(pixel(&cpu, data, 4, 4), [0, 0, 255], "{name}");
        assert_eq!(pixel(&cpu, data, 60, 60), [0, 255, 0], "{name}");
        rust_dos::win32::snapshot::ddraw(&cpu).binds[0]
    };
    assert_eq!(binds("waiting_one", None), 1);
    // A capability set to what it is leaves the state the same.
    assert_eq!(binds("waiting_same", Some((DISABLE, GL_DEPTH_TEST))), 1);
    // With another state the draws after it are a draw of their own.
    assert_eq!(binds("waiting_two", Some((ENABLE, GL_DEPTH_TEST))), 2);
}

/// The memory of draws that waited goes to later ones, whose picture has
/// nothing of theirs. The shading changes before each of three draws, so
/// each is a draw of its own: the whole window in red, the half at the
/// bottom left in green, and the other in blue. The third has the memory
/// of the first, whose red triangles would cover the green half.
#[test]
fn a_draw_on_a_toadforce_has_nothing_of_those_drawn_before_it() {
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let both = [Arg::I(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT)];
        c.api(a, l, CLEAR, &both)?;
        c.api(a, l, SHADE_MODEL, &[Arg::I(GL_FLAT)])?;
        triangle(a, l, &mut c, [1.0, 0.0, 0.0], BOTTOM_LEFT)?;
        triangle(a, l, &mut c, [1.0, 0.0, 0.0], TOP_RIGHT)?;
        c.api(a, l, SHADE_MODEL, &[Arg::I(GL_SMOOTH)])?;
        triangle(a, l, &mut c, [0.0, 1.0, 0.0], BOTTOM_LEFT)?;
        c.api(a, l, SHADE_MODEL, &[Arg::I(GL_FLAT)])?;
        triangle(a, l, &mut c, [0.0, 0.0, 1.0], TOP_RIGHT)?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine_on("waiting_memory", Draws::ToadForce, exe);
    run_until_done(&mut cpu, data);
    card_drew(&cpu, Draws::ToadForce);
    assert_eq!(rust_dos::win32::snapshot::ddraw(&cpu).binds[0], 3);
    assert_eq!(pixel(&cpu, data, 4, 4), [0, 255, 0]);
    assert_eq!(pixel(&cpu, data, 60, 60), [0, 0, 255]);
}

#[test]
fn a_draw_on_a_toadforce_has_its_texture_as_it_was_when_it_was_given() {
    let mut d = data();
    for i in 0..4 {
        put(&mut d, TEXELS + 4 * i, &[255, 0, 0, 255]);
        put(&mut d, TEXELS + 0x40 + 4 * i, &[0, 255, 0, 255]);
    }
    put_f32s(
        &mut d,
        VERTICES,
        &[
            -1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0, -1.0, 1.0, 0.0,
        ],
    );
    put_f32s(
        &mut d,
        TEX_COORDS,
        &[0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0],
    );
    for (i, v) in [0u32, 1, 2, 0, 2, 3].iter().enumerate() {
        put32(&mut d, INDICES + 4 * i as u32, *v);
    }
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(TEXTURE)])?;
        c.api(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_VERTEX_ARRAY)])?;
        let vertices = [Arg::I(3), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(VERTICES)];
        c.api(a, l, VERTEX_POINTER, &vertices)?;
        c.api(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_TEXTURE_COORD_ARRAY)])?;
        let coords = [Arg::I(2), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(TEX_COORDS)];
        c.api(a, l, TEX_COORD_POINTER, &coords)?;
        let replace = [
            Arg::I(GL_TEXTURE_ENV),
            Arg::I(GL_TEXTURE_ENV_MODE),
            Arg::I(GL_REPLACE),
        ];
        let quad = [
            Arg::I(GL_TRIANGLES),
            Arg::I(6),
            Arg::I(GL_UNSIGNED_INT),
            Arg::At(INDICES),
        ];
        // The window in red texels, then the texture's image again in
        // green and the right half of the window with that.
        texture_2x2(a, l, &mut c, TEXTURE, TEXELS)?;
        c.api(a, l, TEX_ENVI, &replace)?;
        c.api(a, l, DRAW_ELEMENTS, &quad)?;
        texture_2x2(a, l, &mut c, TEXTURE, TEXELS + 0x40)?;
        let right = [Arg::I(32), Arg::I(0), Arg::I(32), Arg::I(64)];
        c.api(a, l, VIEWPORT, &right)?;
        c.api(a, l, DRAW_ELEMENTS, &quad)?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine_on("waiting_texture", Draws::ToadForce, exe);
    run_until_done(&mut cpu, data);
    card_drew(&cpu, Draws::ToadForce);
    assert_eq!(pixel(&cpu, data, 16, 32), [255, 0, 0]);
    assert_eq!(pixel(&cpu, data, 48, 32), [0, 255, 0]);
}

/// On a ToadForce a texture's surfaces are in system memory, as a
/// driver keeps a copy of each texture there, and the card's memory
/// holds copies of those drawn with, the least recently used going when
/// it needs room. In video memory, the textures a program made first
/// would keep it, and a scene drawn with ones made later would copy
/// them into what is left again every frame (Soldier of Fortune II's
/// streets).
#[test]
fn textures_on_a_toadforce_are_in_system_memory_and_draw_from_the_card() {
    const DDSCAPS_TEXTURE: u32 = 0x1000;
    let mut d = data();
    for i in 0..4 {
        put(&mut d, TEXELS + 4 * i, &[0, 0, 255, 255]);
    }
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(TEXTURE)])?;
        texture_2x2(a, l, &mut c, TEXTURE, TEXELS)?;
        let replace = [
            Arg::I(GL_TEXTURE_ENV),
            Arg::I(GL_TEXTURE_ENV_MODE),
            Arg::I(GL_REPLACE),
        ];
        c.api(a, l, TEX_ENVI, &replace)?;
        c.api(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let st = [Arg::F((x + 1.0) / 2.0), Arg::F((y + 1.0) / 2.0)];
            c.api(a, l, TEX_COORD2F, &st)?;
            c.api(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
        }
        c.api(a, l, END, &[])?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine_on("texture_memory", Draws::ToadForce, exe);
    run_until_done(&mut cpu, data);
    card_drew(&cpu, Draws::ToadForce);
    assert_eq!(pixel(&cpu, data, 16, 32), [0, 0, 255]);
    let dd = rust_dos::win32::snapshot::ddraw(&cpu);
    let textures: Vec<_> = dd
        .surfaces
        .iter()
        .filter(|s| s.caps[0] & DDSCAPS_TEXTURE != 0)
        .map(|s| s.memory)
        .collect();
    assert!(!textures.is_empty(), "no texture surfaces");
    assert!(textures.iter().all(|&m| m == "system"), "{textures:?}");
}

/// Draw a triangle of color `rgb` with the corners `corners`.
fn triangle(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    rgb: [f32; 3],
    corners: [[f32; 2]; 3],
) -> Result<(), IcedError> {
    c.api(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
    let [r, g, b] = rgb.map(Arg::F);
    c.api(a, l, COLOR3F, &[r, g, b])?;
    for [x, y] in corners {
        c.api(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
    }
    c.api(a, l, END, &[])
}

/// The bottom left half of the window, and the top right half.
const BOTTOM_LEFT: [[f32; 2]; 3] = [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0]];
const TOP_RIGHT: [[f32; 2]; 3] = [[1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];

/// A program that clears the color and depth buffers and draws a red
/// triangle over the bottom left half and, with `clear`, then clears
/// the color buffer to blue and the depth buffer, before it draws a
/// green triangle over the top right half. The depth test is on for the
/// triangles with `depth_test`; without it the frames are drawn as Oni's
/// menus draw theirs.
fn two_triangles(clear: bool, depth_test: bool) -> (Box<Cpu>, u32) {
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let both = [Arg::I(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT)];
        c.api(a, l, CLEAR, &both)?;
        if depth_test {
            c.api(a, l, ENABLE, &[Arg::I(GL_DEPTH_TEST)])?;
        }
        triangle(a, l, &mut c, [1.0, 0.0, 0.0], BOTTOM_LEFT)?;
        if clear {
            let blue = [Arg::F(0.0), Arg::F(0.0), Arg::F(1.0), Arg::F(1.0)];
            c.api(a, l, CLEAR_COLOR, &blue)?;
            c.api(a, l, CLEAR, &both)?;
        }
        triangle(a, l, &mut c, [0.0, 1.0, 0.0], TOP_RIGHT)?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let name = format!("two_triangles_{clear}_{depth_test}");
    let mut cpu = machine(&name, true, exe);
    run_until_done(&mut cpu, data);
    (cpu, data)
}

/// The card's colBufferAddr, colBufferStride, auxBufferAddr and
/// auxBufferStride.
fn buffer_registers(cpu: &Cpu) -> [u32; 4] {
    use rust_dos::voodoo::banshee::render3d::{
        AUX_BUFFER_ADDR, AUX_BUFFER_STRIDE, COL_BUFFER_ADDR, COL_BUFFER_STRIDE,
    };
    let v = cpu.bus.voodoo.as_ref().unwrap();
    [COL_BUFFER_ADDR, COL_BUFFER_STRIDE, AUX_BUFFER_ADDR, AUX_BUFFER_STRIDE].map(|r| v.reg[r])
}

#[test]
fn a_depth_clear_without_the_depth_test_gives_the_card_the_depth_buffer() {
    // The card's fastfill clears the depth buffer, and the card keeps
    // it as its depth buffer, where drawing with the depth test on puts
    // it: pointing the card at it for the fill alone and back would move
    // the buffer in the OpenGL renderer's layout at every clear.
    let (cleared, data) = two_triangles(true, false);
    assert_eq!(peek(&cleared, data + RESULTS + 4 * 23), 0, "glGetError");
    assert_eq!(pixel(&cleared, data, 4, 4), [0, 0, 255]);
    assert_eq!(pixel(&cleared, data, 60, 60), [0, 255, 0]);
    let (plain, _) = two_triangles(false, false);
    let (depth_tested, data) = two_triangles(false, true);
    assert_eq!(pixel(&depth_tested, data, 4, 4), [255, 0, 0]);
    let registers = buffer_registers(&cleared);
    assert_eq!(registers, buffer_registers(&depth_tested));
    assert_ne!(registers[2..], buffer_registers(&plain)[2..]);
}

/// A program that draws a red triangle with the depth test on in one
/// window and then, with `second`, makes a context in another window,
/// clears its color and depth buffers and draws a green triangle in it,
/// with the depth test on if `second` is true.
fn two_contexts(second: Option<bool>) -> (Box<Cpu>, u32) {
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        let both = [Arg::I(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT)];
        start(a, l, &mut c)?;
        c.api(a, l, ENABLE, &[Arg::I(GL_DEPTH_TEST)])?;
        c.api(a, l, CLEAR, &both)?;
        triangle(a, l, &mut c, [1.0, 0.0, 0.0], BOTTOM_LEFT)?;
        if let Some(depth_test) = second {
            start(a, l, &mut c)?;
            c.api(a, l, CLEAR, &both)?;
            if depth_test {
                c.api(a, l, ENABLE, &[Arg::I(GL_DEPTH_TEST)])?;
            }
            triangle(a, l, &mut c, [0.0, 1.0, 0.0], TOP_RIGHT)?;
        }
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let name = format!("two_contexts_{second:?}");
    let mut cpu = machine(&name, true, exe);
    run_until_done(&mut cpu, data);
    (cpu, data)
}

#[test]
fn a_depth_clear_without_the_depth_test_takes_the_card_from_another_depth_buffer() {
    // The card has the first context's depth buffer from its drawing
    // when the second clears its own and draws with the test off: the
    // card keeps the second's, as when it draws with the test on.
    let (cleared, data) = two_contexts(Some(false));
    assert_eq!(pixel(&cleared, data, 60, 60), [0, 255, 0]);
    let (depth_tested, _) = two_contexts(Some(true));
    let (first, _) = two_contexts(None);
    let registers = buffer_registers(&cleared);
    assert_eq!(registers, buffer_registers(&depth_tested));
    assert_ne!(registers[2..], buffer_registers(&first)[2..]);
}

#[test]
fn a_window_swaps_its_buffers_once_a_frame() {
    // The swap interval is 1, as 3dfx's ICD has it: of ten swaps in a
    // row the first shows at once, and each of the others comes back
    // when the next frame's picture begins, 60 Hz frames of the 640x480
    // desktop apart.
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, CLEAR, &[Arg::I(GL_COLOR_BUFFER_BIT)])?;
        for _ in 0..10 {
            c.api(a, l, SWAP_BUFFERS, &[Arg::Val(HDC)])?;
        }
        finish(a, l)
    });
    let mut cpu = machine("swap_interval", true, exe);
    // When each swap's result is stored, run in small batches.
    let mut times = Vec::new();
    for _ in 0..1_000_000 {
        if times.len() == 10 {
            break;
        }
        cpu.bus.start_batch(cpu.bus.clock.icount + 100);
        run_batch(&mut cpu, &mut NoHook, false);
        if cpu.cr0 & 0x8000_0001 != 0x8000_0001 {
            continue;
        }
        while times.len() < 10 && peek(&cpu, data + RESULTS + 4 * (7 + times.len() as u32)) != 0 {
            times.push(cpu.bus.clock.now_ns());
        }
    }
    let swaps: Vec<u32> = (7..17)
        .map(|i| peek(&cpu, data + RESULTS + 4 * i))
        .collect();
    assert_eq!(swaps, [1; 10], "SwapBuffers");
    // The desktop's frame, about 16.7 ms.
    let frame = cpu.bus.vga.peek_timing().frame_ns();
    assert!((16_600_000..16_800_000).contains(&frame), "{frame} ns");
    // A batch's hundred instructions late at most.
    let late = 100_000;
    assert!(times[1] - times[0] < frame + late, "{times:?}");
    for pair in times[1..].windows(2) {
        assert!(pair[1] - pair[0] < frame + late, "{times:?}");
        assert!(pair[1] - pair[0] > frame - late, "{times:?}");
    }
    for &t in &times[1..] {
        assert!(t % frame < late, "{t} ns: past a frame's start, {times:?}");
    }
}

#[test]
fn a_negative_swap_interval_fails_and_the_last_one_stays() {
    // WGL_EXT_swap_control: a negative interval fails. Kept, -1 would
    // have the next swap wait 2^32 - 2 frames.
    const SET_NAME: u32 = 0x160;
    const GET_NAME: u32 = 0x180;
    const PROCS: u32 = 0x10;
    let mut d = data();
    put(&mut d, SET_NAME, b"wglSwapIntervalEXT\0");
    put(&mut d, GET_NAME, b"wglGetSwapIntervalEXT\0");
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, WGL_GET_PROC_ADDRESS, &[Arg::At(SET_NAME)])?;
        a.mov(dword_ptr(l.at(PROCS)), eax)?;
        c.api(a, l, WGL_GET_PROC_ADDRESS, &[Arg::At(GET_NAME)])?;
        a.mov(dword_ptr(l.at(PROCS + 4)), eax)?;
        for interval in [2, -1] {
            a.push(interval)?;
            a.call(dword_ptr(l.at(PROCS)))?;
            a.mov(dword_ptr(l.at(RESULTS + 4 * c.next)), eax)?;
            c.next += 1;
        }
        a.call(dword_ptr(l.at(PROCS + 4)))?;
        a.mov(dword_ptr(l.at(RESULTS + 4 * c.next)), eax)?;
        finish(a, l)
    });
    let mut cpu = machine("negative_swap_interval", true, exe);
    run_until_done(&mut cpu, data);
    let r: Vec<u32> = (6..11)
        .map(|i| peek(&cpu, data + RESULTS + 4 * i))
        .collect();
    assert_ne!(r[0], 0, "wglSwapIntervalEXT");
    assert_ne!(r[1], 0, "wglGetSwapIntervalEXT");
    assert_eq!(r[2..], [1, 0, 2], "set 2, set -1, get");
}

#[test]
fn flat_shading_takes_the_color_of_the_vertex_opengl_gives() {
    // Two flat triangles, each vertex its own color: OpenGL colors an
    // independent triangle as its third vertex, and a fan's triangle
    // as its third too (Direct3D: the first and the second).
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let black = [Arg::F(0.0), Arg::F(0.0), Arg::F(0.0), Arg::F(1.0)];
        c.api(a, l, CLEAR_COLOR, &black)?;
        c.api(a, l, CLEAR, &[Arg::I(GL_COLOR_BUFFER_BIT)])?;
        c.api(a, l, SHADE_MODEL, &[Arg::I(GL_FLAT)])?;
        let vertex = |a: &mut CodeAssembler,
                      c: &mut Calls,
                      rgb: [f32; 3],
                      xy: [f32; 2]|
         -> Result<(), IcedError> {
            let [r, g, b] = rgb.map(Arg::F);
            c.api(a, l, COLOR3F, &[r, g, b])?;
            c.api(a, l, VERTEX2F, &[Arg::F(xy[0]), Arg::F(xy[1])])
        };
        // Red, green, blue over the bottom left half.
        c.api(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        vertex(a, &mut c, [1.0, 0.0, 0.0], [-1.0, -1.0])?;
        vertex(a, &mut c, [0.0, 1.0, 0.0], [1.0, -1.0])?;
        vertex(a, &mut c, [0.0, 0.0, 1.0], [-1.0, 1.0])?;
        c.api(a, l, END, &[])?;
        // Red, green, white over the top right half.
        c.api(a, l, BEGIN, &[Arg::I(GL_TRIANGLE_FAN)])?;
        vertex(a, &mut c, [1.0, 0.0, 0.0], [1.0, -1.0])?;
        vertex(a, &mut c, [0.0, 1.0, 0.0], [1.0, 1.0])?;
        vertex(a, &mut c, [1.0, 1.0, 1.0], [-1.0, 1.0])?;
        c.api(a, l, END, &[])?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine("flat", true, exe);
    run_until_done(&mut cpu, data);
    // The last result is glGetError's.
    assert_eq!(peek(&cpu, data + RESULTS + 4 * 27), 0, "glGetError");
    assert_eq!(pixel(&cpu, data, 4, 4), [0, 0, 255]);
    assert_eq!(pixel(&cpu, data, 60, 60), [255, 255, 255]);
}

#[test]
fn a_point_on_a_pixels_centre_lights_that_pixel() {
    // OpenGL puts a pixel's centre half a pixel right of and above its
    // window coordinates, where the card has it too: a point at window
    // (10.5, 10.5) is pixel (10, 10). Moved the half pixel Direct3D's
    // vertices move by, it would light the pixel right of and below it.
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let black = [Arg::F(0.0), Arg::F(0.0), Arg::F(0.0), Arg::F(1.0)];
        c.api(a, l, CLEAR_COLOR, &black)?;
        c.api(a, l, CLEAR, &[Arg::I(GL_COLOR_BUFFER_BIT)])?;
        c.api(a, l, BEGIN, &[Arg::I(GL_POINTS)])?;
        c.api(a, l, COLOR3F, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
        // 10.5 of the 64 pixels: -1 + 10.5 / 32.
        let at = Arg::F(-0.671875);
        c.api(a, l, VERTEX2F, &[at, at])?;
        c.api(a, l, END, &[])?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine("point_centre", true, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(pixel(&cpu, data, 10, 10), [255, 0, 0]);
    assert_eq!(pixel(&cpu, data, 11, 9), [0, 0, 0]);
}

#[test]
fn a_triangle_reaching_far_off_the_window_is_drawn_where_it_covers_it() {
    // A red triangle whose bottom right corner is a hundred widths of
    // the view to the right: thousands of pixels past the window, past
    // the band the card's vertices are clipped to. OpenGL draws the
    // part in the view. The card's vertex registers hold 12.4 fixed
    // point, and a vertex clipped at their end wraps round to the far
    // left, where nothing of the triangle shows.
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let blue = [Arg::F(0.0), Arg::F(0.0), Arg::F(1.0), Arg::F(1.0)];
        c.api(a, l, CLEAR_COLOR, &blue)?;
        c.api(
            a,
            l,
            CLEAR,
            &[Arg::I(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT)],
        )?;
        c.api(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        c.api(a, l, COLOR3F, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
        c.api(a, l, VERTEX2F, &[Arg::F(-1.0), Arg::F(-1.0)])?;
        c.api(a, l, VERTEX2F, &[Arg::F(200.0), Arg::F(-1.0)])?;
        c.api(a, l, VERTEX2F, &[Arg::F(-1.0), Arg::F(1.0)])?;
        c.api(a, l, END, &[])?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine("far_triangle", true, exe);
    run_until_done(&mut cpu, data);
    // SwapBuffers, and no error.
    assert_eq!(peek(&cpu, data + RESULTS + 4 * 15), 1, "SwapBuffers");
    assert_eq!(peek(&cpu, data + RESULTS + 4 * 16), 0, "glGetError");
    // Its top edge falls a hundredth of the view's height across the
    // window: the triangle covers the window but for its top right
    // corner.
    for (x, y) in [(4, 4), (60, 4), (4, 60), (60, 60)] {
        assert_eq!(pixel(&cpu, data, x, y), [255, 0, 0], "({x}, {y})");
    }
}

#[test]
fn vertex_arrays_draw_a_textured_depth_tested_quad() {
    textured_depth_tested_quad(Draws::Voodoo3);
}

#[test]
fn vertex_arrays_on_a_toadforce_draw_a_textured_depth_tested_quad() {
    textured_depth_tested_quad(Draws::ToadForce);
}

fn textured_depth_tested_quad(card: Draws) {
    let mut d = data();
    // A 2x2 green texture, RGBA (rows of RGB would be padded to 4
    // bytes by the unpack alignment).
    for i in 0..4 {
        put(&mut d, TEXELS + 4 * i, &[0, 255, 0, 255]);
    }
    // A quad over the top right quarter, then a nearer one over the
    // middle that the depth test keeps, and a farther one it drops.
    put_f32s(
        &mut d,
        VERTICES,
        &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0],
    );
    put_f32s(
        &mut d,
        TEX_COORDS,
        &[0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0],
    );
    for (i, v) in [0u16, 1, 2, 3].iter().enumerate() {
        put(&mut d, INDICES + 2 * i as u32, &v.to_le_bytes());
    }
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(
            a,
            l,
            CLEAR,
            &[Arg::I(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT)],
        )?;
        c.api(a, l, ENABLE, &[Arg::I(GL_DEPTH_TEST)])?;
        c.api(a, l, DEPTH_FUNC, &[Arg::I(GL_LESS)])?;
        c.api(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(TEXTURE)])?;
        c.api(
            a,
            l,
            BIND_TEXTURE,
            &[Arg::I(GL_TEXTURE_2D), Arg::Val(TEXTURE)],
        )?;
        c.api(
            a,
            l,
            TEX_IMAGE_2D,
            &[
                Arg::I(GL_TEXTURE_2D),
                Arg::I(0),
                Arg::I(GL_RGB),
                Arg::I(2),
                Arg::I(2),
                Arg::I(0),
                Arg::I(GL_RGBA),
                Arg::I(GL_UNSIGNED_BYTE),
                Arg::At(TEXELS),
            ],
        )?;
        c.api(
            a,
            l,
            TEX_PARAMETERI,
            &[
                Arg::I(GL_TEXTURE_2D),
                Arg::I(GL_TEXTURE_MIN_FILTER),
                Arg::I(GL_NEAREST),
            ],
        )?;
        c.api(
            a,
            l,
            TEX_ENVI,
            &[
                Arg::I(GL_TEXTURE_ENV),
                Arg::I(GL_TEXTURE_ENV_MODE),
                Arg::I(GL_REPLACE),
            ],
        )?;
        c.api(a, l, ENABLE, &[Arg::I(GL_TEXTURE_2D)])?;
        c.api(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_VERTEX_ARRAY)])?;
        c.api(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_TEXTURE_COORD_ARRAY)])?;
        c.api(
            a,
            l,
            VERTEX_POINTER,
            &[Arg::I(3), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(VERTICES)],
        )?;
        c.api(
            a,
            l,
            TEX_COORD_POINTER,
            &[Arg::I(2), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(TEX_COORDS)],
        )?;
        c.api(
            a,
            l,
            DRAW_ELEMENTS,
            &[
                Arg::I(GL_QUADS),
                Arg::I(4),
                Arg::I(GL_UNSIGNED_SHORT),
                Arg::At(INDICES),
            ],
        )?;
        // Untextured red behind it, at z 0.5: hidden where the green
        // is, shown below it.
        c.api(a, l, DISABLE, &[Arg::I(GL_TEXTURE_2D)])?;
        c.api(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        c.api(a, l, COLOR3F, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
        for (x, y) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
            c.api(a, l, VERTEX3F, &[Arg::F(x), Arg::F(y), Arg::F(0.5)])?;
        }
        c.api(a, l, END, &[])?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine_on("arrays", card, exe);
    run_until_done(&mut cpu, data);
    card_drew(&cpu, card);
    let error = peek(&cpu, data + RESULTS + 4 * 30);
    assert_eq!(error, 0, "glGetError");
    // Green in the top right quarter, over the red; red below it in
    // the middle; black elsewhere.
    assert_eq!(pixel(&cpu, data, 48, 48), [0, 255, 0]);
    assert_eq!(pixel(&cpu, data, 36, 36), [0, 255, 0]);
    assert_eq!(pixel(&cpu, data, 24, 24), [255, 0, 0]);
    assert_eq!(pixel(&cpu, data, 4, 4), [0, 0, 0]);
}

#[test]
fn without_a_3dfx_card_there_is_no_pixel_format() {
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine("no_card", false, exe);
    run_until_done(&mut cpu, data);
    let r: Vec<u32> = (0..6).map(|i| peek(&cpu, data + RESULTS + 4 * i)).collect();
    assert_ne!(r[1], 0, "DC");
    // No format to choose or set, no context.
    assert_eq!(r[2..5], [0, 0, 0]);
}

#[test]
fn on_a_voodoo2_a_context_draws_full_screen_on_the_card() {
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, GET_STRING, &[Arg::I(GL_RENDERER)])?;
        let blue = [Arg::F(0.0), Arg::F(0.0), Arg::F(1.0), Arg::F(1.0)];
        c.api(a, l, CLEAR_COLOR, &blue)?;
        c.api(
            a,
            l,
            CLEAR,
            &[Arg::I(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT)],
        )?;
        // A red triangle over the bottom left half of the window.
        c.api(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        c.api(a, l, COLOR3F, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
        c.api(a, l, VERTEX2F, &[Arg::F(-1.0), Arg::F(-1.0)])?;
        c.api(a, l, VERTEX2F, &[Arg::F(1.0), Arg::F(-1.0)])?;
        c.api(a, l, VERTEX2F, &[Arg::F(-1.0), Arg::F(1.0)])?;
        c.api(a, l, END, &[])?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine_with("voodoo2", Some(Board::Voodoo2), exe);
    run_until_done(&mut cpu, data);
    let r: Vec<u32> = (0..18)
        .map(|i| peek(&cpu, data + RESULTS + 4 * i))
        .collect();
    // 3dfx's Voodoo2 ICD: its double-buffered format for 32-bit color,
    // a context, made current.
    assert_eq!(r[2], 2, "the double-buffered pixel format");
    assert_eq!(r[3], 1, "SetPixelFormat");
    assert_ne!(r[4], 0, "wglCreateContext");
    assert_eq!(r[5], 1, "wglMakeCurrent");
    assert_eq!(peek_string(&cpu, r[6]), "3Dfx/Voodoo2/2 TMUs/4 MB");
    assert_eq!(r[16], 1, "SwapBuffers");
    assert_eq!(r[17], 0, "glGetError");
    // The window is the top left of the card's screen, which is in its
    // smallest mode, 512x384, and shows instead of the VGA's.
    let v = cpu.bus.voodoo.as_ref().unwrap();
    assert!(v.output(), "the card shows its picture");
    assert_eq!((v.fbi.width, v.fbi.height), (512, 384));
    assert_eq!(pixel(&cpu, data, 4, 4), [255, 0, 0]);
    assert_eq!(pixel(&cpu, data, 60, 60), [0, 0, 255]);
}

/// On a Voodoo2 a full-screen context puts DirectDraw's window procedure
/// in front of the window's. A program that imports OpenGL alone, as
/// GLQuake does, gets its messages through it all the same: DDRAW.DLL,
/// where the procedure is, is loaded with the context.
#[test]
fn on_a_voodoo2_a_program_without_directdraw_gets_its_window_messages() {
    let (exe, data) = program_importing(&data(), false, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        // WM_NULL, through the window's procedure.
        c.api(
            a,
            l,
            SEND_MESSAGE,
            &[Arg::Val(HWND), Arg::I(0), Arg::I(0), Arg::I(0)],
        )?;
        c.api(a, l, SWAP_BUFFERS, &[Arg::Val(HDC)])?;
        finish(a, l)
    });
    let mut cpu = machine_with("voodoo2_no_ddraw", Some(Board::Voodoo2), exe);
    run_until_done(&mut cpu, data);
    let r: Vec<u32> = (0..8).map(|i| peek(&cpu, data + RESULTS + 4 * i)).collect();
    assert_ne!(r[4], 0, "wglCreateContext");
    assert_eq!(r[5], 1, "wglMakeCurrent");
    assert_eq!(r[7], 1, "SwapBuffers");
    assert!(cpu.bus.voodoo.as_ref().unwrap().output(), "the card shows");
}

/// Upload a 2x2 texture of the RGBA texel `texel` as texture `name` (a
/// data offset that glGenTextures filled), with nearest filtering.
fn texture_2x2(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    name: u32,
    texels: u32,
) -> Result<(), IcedError> {
    c.api(a, l, BIND_TEXTURE, &[Arg::I(GL_TEXTURE_2D), Arg::Val(name)])?;
    c.api(
        a,
        l,
        TEX_IMAGE_2D,
        &[
            Arg::I(GL_TEXTURE_2D),
            Arg::I(0),
            Arg::I(GL_RGB),
            Arg::I(2),
            Arg::I(2),
            Arg::I(0),
            Arg::I(GL_RGBA),
            Arg::I(GL_UNSIGNED_BYTE),
            Arg::At(texels),
        ],
    )?;
    c.api(
        a,
        l,
        TEX_PARAMETERI,
        &[
            Arg::I(GL_TEXTURE_2D),
            Arg::I(GL_TEXTURE_MIN_FILTER),
            Arg::I(GL_NEAREST),
        ],
    )?;
    c.api(a, l, ENABLE, &[Arg::I(GL_TEXTURE_2D)])
}

#[test]
fn two_texture_units_modulate_a_lightmap_as_quake_iii_draws_walls() {
    lightmapped_wall(Draws::Voodoo3);
}

#[test]
fn two_texture_units_on_a_toadforce_modulate_a_lightmap() {
    lightmapped_wall(Draws::ToadForce);
}

fn lightmapped_wall(card: Draws) {
    const LIGHTMAP: u32 = TEXTURE + 4;
    const LIGHT_TEXELS: u32 = TEXELS + 0x40;
    const ACTIVE: u32 = 0x20;
    const CLIENT_ACTIVE: u32 = 0x24;
    let mut d = data();
    for i in 0..4 {
        put(&mut d, TEXELS + 4 * i, &[0, 255, 0, 255]);
        put(&mut d, LIGHT_TEXELS + 4 * i, &[128, 128, 128, 255]);
    }
    put(&mut d, PROC_NAME + 0x20, b"glClientActiveTextureARB\0");
    // The whole window, as a quad of two triangles by 32-bit indices.
    put_f32s(
        &mut d,
        VERTICES,
        &[
            -1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0, -1.0, 1.0, 0.0,
        ],
    );
    put_f32s(
        &mut d,
        TEX_COORDS,
        &[0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0],
    );
    for (i, v) in [0u32, 1, 2, 0, 2, 3].iter().enumerate() {
        put32(&mut d, INDICES + 4 * i as u32, *v);
    }
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, WGL_GET_PROC_ADDRESS, &[Arg::At(PROC_NAME)])?;
        a.mov(dword_ptr(l.at(ACTIVE)), eax)?;
        c.api(a, l, WGL_GET_PROC_ADDRESS, &[Arg::At(PROC_NAME + 0x20)])?;
        a.mov(dword_ptr(l.at(CLIENT_ACTIVE)), eax)?;
        c.api(a, l, GEN_TEXTURES, &[Arg::I(2), Arg::At(TEXTURE)])?;
        c.api(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_VERTEX_ARRAY)])?;
        let vertices = [Arg::I(3), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(VERTICES)];
        c.api(a, l, VERTEX_POINTER, &vertices)?;
        // Each unit: its texture, modulated, and texture coordinates.
        for (unit, name, texels) in [(0, TEXTURE, TEXELS), (1, LIGHTMAP, LIGHT_TEXELS)] {
            for f in [ACTIVE, CLIENT_ACTIVE] {
                a.push(0x84C0 + unit)?;
                a.call(dword_ptr(l.at(f)))?;
            }
            texture_2x2(a, l, &mut c, name, texels)?;
            c.api(
                a,
                l,
                TEX_ENVI,
                &[
                    Arg::I(GL_TEXTURE_ENV),
                    Arg::I(GL_TEXTURE_ENV_MODE),
                    Arg::I(GL_MODULATE),
                ],
            )?;
            c.api(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_TEXTURE_COORD_ARRAY)])?;
            let coords = [Arg::I(2), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(TEX_COORDS)];
            c.api(a, l, TEX_COORD_POINTER, &coords)?;
        }
        c.api(
            a,
            l,
            DRAW_ELEMENTS,
            &[
                Arg::I(GL_TRIANGLES),
                Arg::I(6),
                Arg::I(GL_UNSIGNED_INT),
                Arg::At(INDICES),
            ],
        )?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine_on("multitexture", card, exe);
    run_until_done(&mut cpu, data);
    card_drew(&cpu, card);
    let error = peek(&cpu, data + RESULTS + 4 * 25);
    assert_eq!(error, 0, "glGetError");
    // Green by the lightmap's half.
    let [r, g, b] = pixel(&cpu, data, 32, 32);
    assert!(r == 0 && b == 0 && (120..=136).contains(&g), "{r} {g} {b}");
}

/// Push a double as two dwords, low first.
fn double(v: f64) -> [Arg; 2] {
    let bits = v.to_bits();
    [Arg::I(bits as u32), Arg::I((bits >> 32) as u32)]
}

#[test]
fn a_small_viewport_in_a_corner_keeps_what_it_draws_there() {
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(
            a,
            l,
            CLEAR,
            &[Arg::I(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT)],
        )?;
        // A 16x16 viewport at the bottom right, as Quake III's engine
        // draws a HUD model in a refdef of its own, with a perspective
        // projection and the depth range cut down.
        c.api(
            a,
            l,
            VIEWPORT,
            &[Arg::I(48), Arg::I(0), Arg::I(16), Arg::I(16)],
        )?;
        c.api(a, l, DEPTH_RANGE, &[double(0.0), double(0.3)].concat())?;
        c.api(a, l, MATRIX_MODE, &[Arg::I(GL_PROJECTION)])?;
        c.api(a, l, LOAD_IDENTITY, &[])?;
        let frustum = [
            double(-1.0),
            double(1.0),
            double(-1.0),
            double(1.0),
            double(1.0),
            double(100.0),
        ]
        .concat();
        c.api(a, l, FRUSTUM, &frustum)?;
        c.api(a, l, MATRIX_MODE, &[Arg::I(GL_MODELVIEW)])?;
        c.api(a, l, LOAD_IDENTITY, &[])?;
        // A tall red triangle filling the viewport's view at z -2.
        c.api(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        c.api(a, l, COLOR3F, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
        c.api(a, l, VERTEX3F, &[Arg::F(-4.0), Arg::F(-4.0), Arg::F(-2.0)])?;
        c.api(a, l, VERTEX3F, &[Arg::F(4.0), Arg::F(-4.0), Arg::F(-2.0)])?;
        c.api(a, l, VERTEX3F, &[Arg::F(0.0), Arg::F(4.0), Arg::F(-2.0)])?;
        c.api(a, l, END, &[])?;
        // The whole window again, and a 2D green square at its top left
        // with an orthographic projection.
        c.api(
            a,
            l,
            VIEWPORT,
            &[Arg::I(0), Arg::I(0), Arg::I(64), Arg::I(64)],
        )?;
        c.api(a, l, DEPTH_RANGE, &[double(0.0), double(1.0)].concat())?;
        c.api(a, l, MATRIX_MODE, &[Arg::I(GL_PROJECTION)])?;
        c.api(a, l, LOAD_IDENTITY, &[])?;
        let ortho = [
            double(0.0),
            double(64.0),
            double(64.0),
            double(0.0),
            double(0.0),
            double(1.0),
        ]
        .concat();
        c.api(a, l, ORTHO, &ortho)?;
        c.api(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        c.api(a, l, COLOR3F, &[Arg::F(0.0), Arg::F(1.0), Arg::F(0.0)])?;
        for (x, y) in [(0.0, 0.0), (8.0, 0.0), (8.0, 8.0), (0.0, 8.0)] {
            c.api(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
        }
        c.api(a, l, END, &[])?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine("small_viewport", true, exe);
    run_until_done(&mut cpu, data);
    // The calls before glGetError.
    let n = 34;
    assert_eq!(peek(&cpu, data + RESULTS + 4 * n), 0, "glGetError");
    // Red only inside the bottom right 16x16.
    assert_eq!(pixel(&cpu, data, 56, 4), [255, 0, 0]);
    for (x, y) in [(56, 24), (56, 40), (56, 60), (40, 4), (24, 8), (32, 32)] {
        assert_eq!(pixel(&cpu, data, x, y), [0, 0, 0], "({x}, {y})");
    }
    // Green at the top left, y from the bottom.
    assert_eq!(pixel(&cpu, data, 4, 60), [0, 255, 0]);
    assert_eq!(pixel(&cpu, data, 4, 52), [0, 0, 0]);
}

#[test]
fn a_viewport_hanging_off_the_window_keeps_its_center_where_opengl_puts_it() {
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, CLEAR, &[Arg::I(GL_COLOR_BUFFER_BIT)])?;
        // As Alice draws its health vial: a viewport the window's size
        // moved off its left edge, the model at its center.
        let vp = [Arg::I((-24i32) as u32), Arg::I(8), Arg::I(64), Arg::I(64)];
        c.api(a, l, VIEWPORT, &vp)?;
        c.api(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        c.api(a, l, COLOR3F, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
        for (x, y) in [
            (-0.125, -0.125),
            (0.125, -0.125),
            (0.125, 0.125),
            (-0.125, 0.125),
        ] {
            c.api(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
        }
        c.api(a, l, END, &[])?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine("offset_viewport", true, exe);
    run_until_done(&mut cpu, data);
    // The quad's center is at x -24 + 32 = 8, y 8 + 32 = 40 from the
    // bottom, 8 pixels square.
    assert_eq!(pixel(&cpu, data, 8, 40), [255, 0, 0]);
    for (x, y) in [(20, 40), (32, 40), (8, 28), (8, 52)] {
        assert_eq!(pixel(&cpu, data, x, y), [0, 0, 0], "({x}, {y})");
    }
}

const GLU_VERSION: u32 = 100_800;
const GLU_EXTENSIONS: u32 = 100_801;
const GLU_INVALID_ENUM: u32 = 100_900;
const GL_DEPTH_COMPONENT: u32 = 0x1902;

#[test]
fn glu_builds_mipmaps_of_an_image_of_no_power_of_two_and_sets_up_2d() {
    let mut d = data();
    // A 6x6 red image of RGB bytes, its rows of 18 bytes padded to 20
    // by the unpack alignment. glTexImage2D refuses a size that isn't
    // a power of two; gluBuild2DMipmaps scales it to 8x8 first.
    for y in 0..6 {
        for x in 0..6 {
            put(&mut d, TEXELS + 20 * y + 3 * x, &[255, 0, 0]);
        }
    }
    // A quad from (0, 0) to (1, 1), which gluOrtho2D(0, 2, 0, 2) puts
    // over the bottom left quarter of the window.
    put_f32s(
        &mut d,
        VERTICES,
        &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0],
    );
    put_f32s(
        &mut d,
        TEX_COORDS,
        &[0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0],
    );
    for (i, v) in [0u16, 1, 2, 3].iter().enumerate() {
        put(&mut d, INDICES + 2 * i as u32, &v.to_le_bytes());
    }
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let blue = [Arg::F(0.0), Arg::F(0.0), Arg::F(1.0), Arg::F(1.0)];
        c.api(a, l, CLEAR_COLOR, &blue)?;
        c.api(a, l, CLEAR, &[Arg::I(GL_COLOR_BUFFER_BIT)])?;
        c.api(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(TEXTURE)])?;
        let bind = [Arg::I(GL_TEXTURE_2D), Arg::Val(TEXTURE)];
        c.api(a, l, BIND_TEXTURE, &bind)?;
        // 10: the mipmaps, 0.
        let image = |format| {
            [
                Arg::I(GL_TEXTURE_2D),
                Arg::I(3),
                Arg::I(6),
                Arg::I(6),
                Arg::I(format),
                Arg::I(GL_UNSIGNED_BYTE),
                Arg::At(TEXELS),
            ]
        };
        c.api(a, l, BUILD_2D_MIPMAPS, &image(GL_RGB))?;
        // 11: a format GLU refuses, GLU_INVALID_ENUM.
        c.api(a, l, BUILD_2D_MIPMAPS, &image(GL_DEPTH_COMPONENT))?;
        // 12 to 14: the texts.
        c.api(a, l, ERROR_STRING, &[Arg::I(GLU_INVALID_ENUM)])?;
        c.api(a, l, GLU_GET_STRING, &[Arg::I(GLU_VERSION)])?;
        c.api(a, l, GLU_GET_STRING, &[Arg::I(GLU_EXTENSIONS)])?;
        let mut ortho = Vec::new();
        for v in [0.0, 2.0, 0.0, 2.0] {
            ortho.extend(double(v));
        }
        c.api(a, l, ORTHO_2D, &ortho)?;
        let env = [
            Arg::I(GL_TEXTURE_ENV),
            Arg::I(GL_TEXTURE_ENV_MODE),
            Arg::I(GL_REPLACE),
        ];
        c.api(a, l, TEX_ENVI, &env)?;
        c.api(a, l, ENABLE, &[Arg::I(GL_TEXTURE_2D)])?;
        c.api(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_VERTEX_ARRAY)])?;
        c.api(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_TEXTURE_COORD_ARRAY)])?;
        let vertices = [Arg::I(3), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(VERTICES)];
        c.api(a, l, VERTEX_POINTER, &vertices)?;
        let coords = [Arg::I(2), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(TEX_COORDS)];
        c.api(a, l, TEX_COORD_POINTER, &coords)?;
        let quad = [
            Arg::I(GL_QUADS),
            Arg::I(4),
            Arg::I(GL_UNSIGNED_SHORT),
            Arg::At(INDICES),
        ];
        c.api(a, l, DRAW_ELEMENTS, &quad)?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine("glu", true, exe);
    run_until_done(&mut cpu, data);
    let r = |i: u32| peek(&cpu, data + RESULTS + 4 * i);
    assert_eq!(r(10), 0, "gluBuild2DMipmaps");
    assert_eq!(r(11), GLU_INVALID_ENUM, "a depth image");
    assert_eq!(peek_string(&cpu, r(12)), "invalid enumerant");
    assert_eq!(peek_string(&cpu, r(13)), "1.2.2.0 Microsoft Corporation");
    // The built-in OpenGL lists GL_EXT_bgra on a Voodoo3, as 3dfx's ICD
    // does, so GLU does too.
    assert_eq!(peek_string(&cpu, r(14)), "GL_EXT_bgra");
    assert_eq!(r(25), 0, "glGetError");
    // The red texture in the bottom left quarter, the clear color
    // elsewhere.
    assert_eq!(pixel(&cpu, data, 8, 8), [255, 0, 0]);
    assert_eq!(pixel(&cpu, data, 24, 24), [255, 0, 0]);
    assert_eq!(pixel(&cpu, data, 48, 48), [0, 0, 255]);
    assert_eq!(pixel(&cpu, data, 48, 8), [0, 0, 255]);
}

// Lighting (OpenGL 1.1, section 2.13).
const GL_LIGHTING: u32 = 0x0B50;
const GL_LIGHT0: u32 = 0x4000;
const GL_DITHER: u32 = 0x0BD0;
const GL_COLOR_MATERIAL: u32 = 0x0B57;
const GL_DIFFUSE: u32 = 0x1201;
const GL_POSITION: u32 = 0x1203;
const GL_SPOT_DIRECTION: u32 = 0x1204;
const GL_SPOT_CUTOFF: u32 = 0x1206;
const GL_EMISSION: u32 = 0x1600;
const GL_FRONT: u32 = 0x0404;
const GL_BACK: u32 = 0x0405;
const GL_LIGHT_MODEL_TWO_SIDE: u32 = 0x0B52;
const GL_LIGHT_MODEL_AMBIENT: u32 = 0x0B53;
const GL_LIGHTING_BIT: u32 = 0x40;
const GL_SHORT: u32 = 0x1402;
const GL_NORMAL_ARRAY: u32 = 0x8075;
const GL_INVALID_ENUM: u32 = 0x0500;
const GL_INVALID_VALUE: u32 = 0x0501;
const GL_INVALID_OPERATION: u32 = 0x0502;

/// Where the lighting tests keep the vectors they pass, and where the
/// queries write theirs.
const VECTORS: u32 = 0x600;
const OUT: u32 = 0x700;

/// A color read back from the 5-6-5 color buffer is `want` (0 to 1)
/// within its steps.
fn near(got: [u8; 3], want: [f32; 3]) {
    for k in 0..3 {
        let w = want[k] * 255.0;
        assert!(
            (got[k] as f32 - w).abs() <= 9.0,
            "{got:?} is not near {:?}",
            want.map(|x| x * 255.0)
        );
    }
}

/// The 4 floats of the program's data at `offset`.
fn floats(cpu: &Cpu, data: u32, offset: u32) -> [f32; 4] {
    std::array::from_fn(|i| f32::from_bits(peek(cpu, data + offset + 4 * i as u32)))
}

/// OpenGL's draws on a ToadForce by where they were transformed and
/// lit: those the card took, and those the processor did. None was
/// refused by the card.
fn transformed(cpu: &Cpu) -> (u64, u64) {
    let counts = rust_dos::win32::snapshot::ddraw(cpu).gl_draws;
    let of = |name: &str| counts.iter().find(|c| c.0 == name).map_or(0, |c| c.1);
    assert_eq!(of("refused"), 0, "{counts:?}");
    let processor = counts
        .iter()
        .filter(|c| !["card", "card_vertices", "refused"].contains(&c.0))
        .map(|c| c.1)
        .sum();
    (of("card"), processor)
}

#[test]
fn lighting_colors_vertices_by_their_normals_from_calls_and_arrays() {
    lit_by_normals(Draws::Voodoo3);
}

/// The card lights both draws itself, to the colors the processor
/// gives them on a Voodoo3.
#[test]
fn lighting_on_a_toadforce_is_the_cards() {
    lit_by_normals(Draws::ToadForce);
}

fn lit_by_normals(card: Draws) {
    let mut d = data();
    // Light 0's diffuse color.
    put_f32s(&mut d, VECTORS, &[1.0, 0.5, 0.25, 1.0]);
    // The top right triangle for the arrays, with shorts for normals
    // straight along z: 32767 is (2 * 32767 + 1) / 65535 = 1.
    put_f32s(
        &mut d,
        VERTICES,
        &[1.0, -1.0, 0.0, 1.0, 1.0, 0.0, -1.0, 1.0, 0.0],
    );
    for i in 0..3 {
        put(&mut d, TEX_COORDS + 6 * i, &[0, 0, 0, 0, 0xFF, 0x7F]);
    }
    for (i, v) in [0u16, 1, 2].iter().enumerate() {
        put(&mut d, INDICES + 2 * i as u32, &v.to_le_bytes());
    }
    let mut error_at = 0;
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, DISABLE, &[Arg::I(GL_DITHER)])?;
        c.api(a, l, CLEAR, &[Arg::I(GL_COLOR_BUFFER_BIT)])?;
        let diffuse = [Arg::I(GL_LIGHT0), Arg::I(GL_DIFFUSE), Arg::At(VECTORS)];
        c.api(a, l, LIGHTFV, &diffuse)?;
        c.api(a, l, ENABLE, &[Arg::I(GL_LIGHTING)])?;
        c.api(a, l, ENABLE, &[Arg::I(GL_LIGHT0)])?;
        // The bottom left triangle: its normal at 0.8 to the light, which
        // is along z at infinity. The color doesn't count.
        c.api(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        c.api(a, l, COLOR3F, &[Arg::F(0.0), Arg::F(0.0), Arg::F(1.0)])?;
        c.api(a, l, NORMAL3F, &[Arg::F(0.0), Arg::F(0.6), Arg::F(0.8)])?;
        for [x, y] in BOTTOM_LEFT {
            c.api(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
        }
        c.api(a, l, END, &[])?;
        // The top right one from arrays, green taken for the ambient and
        // diffuse material by GL_COLOR_MATERIAL.
        c.api(a, l, COLOR3F, &[Arg::F(0.0), Arg::F(1.0), Arg::F(0.0)])?;
        c.api(a, l, ENABLE, &[Arg::I(GL_COLOR_MATERIAL)])?;
        c.api(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_VERTEX_ARRAY)])?;
        c.api(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_NORMAL_ARRAY)])?;
        let vertices = [Arg::I(3), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(VERTICES)];
        c.api(a, l, VERTEX_POINTER, &vertices)?;
        let normals = [Arg::I(GL_SHORT), Arg::I(0), Arg::At(TEX_COORDS)];
        c.api(a, l, NORMAL_POINTER, &normals)?;
        let triangle = [
            Arg::I(GL_TRIANGLES),
            Arg::I(3),
            Arg::I(GL_UNSIGNED_SHORT),
            Arg::At(INDICES),
        ];
        c.api(a, l, DRAW_ELEMENTS, &triangle)?;
        read_back(a, l, &mut c)?;
        error_at = c.next - 1;
        finish(a, l)
    });
    let mut cpu = machine_on("lighting", card, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
    card_drew(&cpu, card);
    let on_card = if card == Draws::ToadForce { 2 } else { 0 };
    assert_eq!(transformed(&cpu), (on_card, 2 - on_card));
    // Equation 2.1: the scene's ambient 0.2 times the material's 0.2,
    // and n.L 0.8 times the material's diffuse 0.8 times the light's.
    let lit = [0.04 + 0.64, 0.04 + 0.64 * 0.5, 0.04 + 0.64 * 0.25];
    near(pixel(&cpu, data, 4, 4), lit);
    // Green for both: 0.2 of it from the scene's ambient, and the light's
    // green, 0.5, at n.L 1.
    near(pixel(&cpu, data, 60, 60), [0.0, 0.7, 0.0]);
}

/// A program that lights two triangles from behind them, a red front
/// material and a green back one: the bottom left triangle wound
/// counter-clockwise, so its front shows, and the top right one
/// clockwise, so its back shows. With `two_side`, lighting is
/// two-sided.
fn two_sided(two_side: bool, card: Draws) -> (Box<Cpu>, u32) {
    let mut d = data();
    put_f32s(&mut d, VECTORS, &[0.0, 0.0, -1.0, 0.0]);
    put_f32s(&mut d, VECTORS + 16, &[1.0, 0.0, 0.0, 1.0]);
    put_f32s(&mut d, VECTORS + 32, &[0.0, 1.0, 0.0, 1.0]);
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, DISABLE, &[Arg::I(GL_DITHER)])?;
        c.api(a, l, CLEAR, &[Arg::I(GL_COLOR_BUFFER_BIT)])?;
        let position = [Arg::I(GL_LIGHT0), Arg::I(GL_POSITION), Arg::At(VECTORS)];
        c.api(a, l, LIGHTFV, &position)?;
        let front = [Arg::I(GL_FRONT), Arg::I(GL_DIFFUSE), Arg::At(VECTORS + 16)];
        c.api(a, l, MATERIALFV, &front)?;
        let back = [Arg::I(GL_BACK), Arg::I(GL_DIFFUSE), Arg::At(VECTORS + 32)];
        c.api(a, l, MATERIALFV, &back)?;
        let model = [Arg::I(GL_LIGHT_MODEL_TWO_SIDE), Arg::I(two_side as u32)];
        c.api(a, l, LIGHT_MODELI, &model)?;
        c.api(a, l, ENABLE, &[Arg::I(GL_LIGHTING)])?;
        c.api(a, l, ENABLE, &[Arg::I(GL_LIGHT0)])?;
        c.api(a, l, NORMAL3F, &[Arg::F(0.0), Arg::F(0.0), Arg::F(1.0)])?;
        c.api(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        for [x, y] in BOTTOM_LEFT {
            c.api(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
        }
        for [x, y] in TOP_RIGHT.iter().rev() {
            c.api(a, l, VERTEX2F, &[Arg::F(*x), Arg::F(*y)])?;
        }
        c.api(a, l, END, &[])?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine_on(&format!("two_sided_{two_side}"), card, exe);
    run_until_done(&mut cpu, data);
    card_drew(&cpu, card);
    let on_card = (card == Draws::ToadForce) as u64;
    assert_eq!(transformed(&cpu), (on_card, 1 - on_card));
    (cpu, data)
}

#[test]
fn two_sided_lighting_lights_the_back_that_shows_with_the_back_material() {
    // On a ToadForce the card lights the triangles, with a material
    // for each side.
    for card in [Draws::Voodoo3, Draws::ToadForce] {
        let ambient = [0.04; 3];
        // The front faces away from the light: the ambient term alone.
        let (cpu, data) = two_sided(true, card);
        near(pixel(&cpu, data, 4, 4), ambient);
        // The back faces it, and is the back material's green.
        near(pixel(&cpu, data, 60, 60), [0.04, 1.0, 0.04]);
        // One-sided, the back shows the front's color, of the front
        // material and the normal as given.
        let (cpu, data) = two_sided(false, card);
        near(pixel(&cpu, data, 4, 4), ambient);
        near(pixel(&cpu, data, 60, 60), ambient);
    }
}

#[test]
fn lighting_queries_give_back_what_was_set() {
    let mut d = data();
    put_f32s(&mut d, VECTORS, &[1.0, 2.0, 3.0, 1.0]);
    put_f32s(&mut d, VECTORS + 16, &[1.0, 0.0, 0.0, 0.0]);
    let mut at = Vec::new();
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let light1 = GL_LIGHT0 + 1;
        // The position and spot direction go through the modelview matrix
        // as they are given, a scale by 2 along x.
        c.api(a, l, SCALEF, &[Arg::F(2.0), Arg::F(1.0), Arg::F(1.0)])?;
        let position = [Arg::I(light1), Arg::I(GL_POSITION), Arg::At(VECTORS)];
        c.api(a, l, LIGHTFV, &position)?;
        let spot = [
            Arg::I(light1),
            Arg::I(GL_SPOT_DIRECTION),
            Arg::At(VECTORS + 16),
        ];
        c.api(a, l, LIGHTFV, &spot)?;
        c.api(a, l, LOAD_IDENTITY, &[])?;
        let get = |p, out| [Arg::I(light1), Arg::I(p), Arg::At(out)];
        c.api(a, l, GET_LIGHTFV, &get(GL_POSITION, OUT))?;
        c.api(a, l, GET_LIGHTFV, &get(GL_SPOT_DIRECTION, OUT + 16))?;
        // A cutoff over 90 that isn't 180 is refused.
        let cutoff = [Arg::I(light1), Arg::I(GL_SPOT_CUTOFF), Arg::F(100.0)];
        c.api(a, l, LIGHTF, &cutoff)?;
        at.push(c.next);
        c.api(a, l, GET_ERROR, &[])?;
        c.api(a, l, ENABLE, &[Arg::I(GL_LIGHT0 + 3)])?;
        at.push(c.next);
        c.api(a, l, IS_ENABLED, &[Arg::I(GL_LIGHT0 + 3)])?;
        c.api(a, l, IS_ENABLED, &[Arg::I(GL_LIGHT0 + 2)])?;
        // The front emission follows the current color.
        c.api(a, l, ENABLE, &[Arg::I(GL_COLOR_MATERIAL)])?;
        let track = [Arg::I(GL_FRONT), Arg::I(GL_EMISSION)];
        c.api(a, l, COLOR_MATERIAL, &track)?;
        c.api(a, l, COLOR3F, &[Arg::F(0.5), Arg::F(0.25), Arg::F(1.0)])?;
        let emission = |face, out| [Arg::I(face), Arg::I(GL_EMISSION), Arg::At(out)];
        c.api(a, l, GET_MATERIALFV, &emission(GL_FRONT, OUT + 32))?;
        c.api(a, l, GET_MATERIALFV, &emission(GL_BACK, OUT + 48))?;
        let ambient = [Arg::I(GL_LIGHT_MODEL_AMBIENT), Arg::At(OUT + 64)];
        c.api(a, l, GET_FLOATV, &ambient)?;
        // glPopAttrib puts back the lighting group.
        c.api(a, l, ENABLE, &[Arg::I(GL_LIGHTING)])?;
        c.api(a, l, PUSH_ATTRIB, &[Arg::I(GL_LIGHTING_BIT)])?;
        c.api(a, l, DISABLE, &[Arg::I(GL_LIGHTING)])?;
        let model = [Arg::I(GL_LIGHT_MODEL_TWO_SIDE), Arg::I(1)];
        c.api(a, l, LIGHT_MODELI, &model)?;
        c.api(a, l, POP_ATTRIB, &[])?;
        at.push(c.next);
        c.api(a, l, IS_ENABLED, &[Arg::I(GL_LIGHTING)])?;
        let two_side = [Arg::I(GL_LIGHT_MODEL_TWO_SIDE), Arg::At(OUT + 80)];
        c.api(a, l, GET_FLOATV, &two_side)?;
        c.api(a, l, GET_ERROR, &[])?;
        // A query between glBegin and glEnd is refused.
        c.api(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        c.api(a, l, GET_LIGHTFV, &get(GL_POSITION, OUT + 96))?;
        c.api(a, l, END, &[])?;
        at.push(c.next);
        c.api(a, l, GET_ERROR, &[])?;
        finish(a, l)
    });
    let mut cpu = machine("lighting_queries", true, exe);
    run_until_done(&mut cpu, data);
    let r = |i: u32| peek(&cpu, data + RESULTS + 4 * i);
    assert_eq!(floats(&cpu, data, OUT), [2.0, 2.0, 3.0, 1.0]);
    assert_eq!(floats(&cpu, data, OUT + 16)[..3], [2.0, 0.0, 0.0]);
    assert_eq!(r(at[0]), GL_INVALID_VALUE, "a cutoff of 100");
    assert_eq!([r(at[1]), r(at[1] + 1)], [1, 0], "lights 3 and 2 on");
    assert_eq!(floats(&cpu, data, OUT + 32), [0.5, 0.25, 1.0, 1.0]);
    assert_eq!(floats(&cpu, data, OUT + 48), [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(floats(&cpu, data, OUT + 64), [0.2, 0.2, 0.2, 1.0]);
    assert_eq!(r(at[2]), 1, "lighting on again");
    assert_eq!(floats(&cpu, data, OUT + 80)[0], 0.0, "one-sided again");
    assert_eq!(r(at[2] + 2), 0, "glGetError");
    assert_eq!(r(at[3]), GL_INVALID_OPERATION, "glGetLightfv in glBegin");
    assert_eq!(floats(&cpu, data, OUT + 96), [0.0; 4], "nothing written");
}

#[test]
fn the_3d_trace_names_opengls_enums_and_counts_its_calls() {
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, GET_STRING, &[Arg::I(GL_VENDOR)])?;
        c.api(a, l, ENABLE, &[Arg::I(GL_DEPTH_TEST)])?;
        c.api(a, l, DEPTH_FUNC, &[Arg::I(GL_LESS)])?;
        triangle(a, l, &mut c, [1.0, 0.0, 0.0], BOTTOM_LEFT)?;
        triangle(a, l, &mut c, [0.0, 1.0, 0.0], TOP_RIGHT)?;
        finish(a, l)
    });
    let mut cpu = machine("trace3d", true, exe);
    let path = PathBuf::from("target/test_win32_opengl/trace3d/t.trace");
    rust_dos::win32::trace3d::start(&mut cpu, &path).unwrap();
    run_until_done(&mut cpu, data);
    rust_dos::win32::trace3d::flush(&mut cpu);
    let (events, counts) = super::win32_d3d_tests::read_trace(&path);
    let event = |start: &str| super::win32_d3d_tests::event(&events, &counts, start);
    let choose = event("GDI32.ChoosePixelFormat pfd[").0;
    // PFD_DRAW_TO_WINDOW, PFD_SUPPORT_OPENGL and PFD_DOUBLEBUFFER.
    let start = "GDI32.ChoosePixelFormat pfd[flags=0x25 ";
    assert!(choose.starts_with(start), "{choose}");
    assert!(choose.ends_with("] = 2"), "{choose}");
    let calls = [
        ("OPENGL32.glGetString(VENDOR) = \"3Dfx Interactive Inc.\"", 1),
        ("OPENGL32.glEnable(DEPTH_TEST)", 1),
        ("OPENGL32.glDepthFunc(LESS)", 1),
        ("OPENGL32.glBegin(TRIANGLES)", 2),
        ("OPENGL32.glVertex2f", 6),
        ("OPENGL32.glEnd", 2),
    ];
    for (call, n) in calls {
        assert_eq!(event(call), (call, n));
    }
}

#[test]
fn swaps_in_a_window_come_at_the_frame_rate_caps_rate() {
    // A window swapping as fast as it can, its swap interval 0, under a
    // cap of 30, while a second thread counts its passes.
    const SET_NAME: u32 = 0x160;
    const SET: u32 = 0x10;
    const FRAMES: u32 = 0x18;
    const WORKER: u32 = 0x1C;
    let mut d = data();
    put(&mut d, SET_NAME, b"wglSwapIntervalEXT\0");
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, WGL_GET_PROC_ADDRESS, &[Arg::At(SET_NAME)])?;
        a.mov(dword_ptr(l.at(SET)), eax)?;
        a.push(0)?;
        a.call(dword_ptr(l.at(SET)))?;
        // CreateThread's last three arguments, then its start address,
        // which the call pushes: the code after it, the thread's.
        let (mut thread, mut frame, mut spin) = (a.create_label(), a.create_label(), a.create_label());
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
        a.call(dword_ptr(l.iat[CREATE_THREAD] as u64))?;
        a.set_label(&mut frame)?;
        a.push(dword_ptr(l.at(HDC)))?;
        a.call(dword_ptr(l.iat[SWAP_BUFFERS] as u64))?;
        a.inc(dword_ptr(l.at(FRAMES)))?;
        a.jmp(frame)
    });
    let rate = |test: &str, fps: Option<u32>| {
        let mut cpu = machine(test, true, exe.clone());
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
    };
    let (capped, worker) = rate("swap_cap_30", Some(30));
    assert!((capped - 30.0).abs() < 1.5, "{capped} swaps a second");
    assert!(worker > 100_000, "the other thread ran {worker} passes");
    let (uncapped, _) = rate("swap_cap_off", None);
    assert!(uncapped > 60.0, "{uncapped} swaps a second without the cap");
}

/// GL_MAX_TEXTURE_SIZE is the card's: 256 on a Voodoo3, whose
/// glTexImage2D refuses a 512 by 512 texture, and 2048 on a ToadForce,
/// which takes it. Both take texels in GL_EXT_packed_pixels' types
/// (GL_RGBA as GL_UNSIGNED_INT_8_8_8_8). The ToadForce takes OpenGL
/// 1.2's _REV types too (Myth II 1.8.1 gives GL_BGRA as
/// GL_UNSIGNED_INT_8_8_8_8_REV), and refuses a four-component type with
/// GL_RGB, with texels or without; 3dfx's ICD has no _REV type, and
/// the Voodoo3 refuses it as a type there isn't.
#[test]
fn the_largest_texture_is_the_cards_and_texels_come_packed() {
    const GL_MAX_TEXTURE_SIZE: u32 = 0x0D33;
    const GL_MAX_TEXTURE_UNITS_ARB: u32 = 0x84E2;
    const GL_BGRA: u32 = 0x80E1;
    const GL_UNSIGNED_INT_8_8_8_8: u32 = 0x8035;
    const GL_UNSIGNED_INT_8_8_8_8_REV: u32 = 0x8367;
    for (card, name, largest, big, rev, mismatched) in [
        (
            Draws::Voodoo3,
            "a Voodoo3",
            256.0,
            GL_INVALID_VALUE,
            GL_INVALID_ENUM,
            GL_INVALID_ENUM,
        ),
        (
            Draws::ToadForce,
            "a ToadForce",
            2048.0,
            0,
            0,
            GL_INVALID_OPERATION,
        ),
    ] {
        let mut at = 0;
        let (exe, data) = program(&data(), |a, l| {
            let mut c = Calls { next: 0 };
            start(a, l, &mut c)?;
            let size = [Arg::I(GL_MAX_TEXTURE_SIZE), Arg::At(OUT)];
            c.api(a, l, GET_FLOATV, &size)?;
            let units = [Arg::I(GL_MAX_TEXTURE_UNITS_ARB), Arg::At(OUT + 16)];
            c.api(a, l, GET_FLOATV, &units)?;
            c.api(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(TEXTURE)])?;
            let bind = [Arg::I(GL_TEXTURE_2D), Arg::Val(TEXTURE)];
            c.api(a, l, BIND_TEXTURE, &bind)?;
            let image = |side, format, kind, texels| {
                [
                    Arg::I(GL_TEXTURE_2D),
                    Arg::I(0),
                    Arg::I(GL_RGBA),
                    Arg::I(side),
                    Arg::I(side),
                    Arg::I(0),
                    Arg::I(format),
                    Arg::I(kind),
                    texels,
                ]
            };
            let none = image(512, GL_RGBA, GL_UNSIGNED_BYTE, Arg::I(0));
            c.api(a, l, TEX_IMAGE_2D, &none)?;
            at = c.next;
            c.api(a, l, GET_ERROR, &[])?;
            let packed = image(2, GL_BGRA, GL_UNSIGNED_INT_8_8_8_8_REV, Arg::At(TEXELS));
            c.api(a, l, TEX_IMAGE_2D, &packed)?;
            c.api(a, l, GET_ERROR, &[])?;
            let mismatched = image(2, GL_RGB, GL_UNSIGNED_INT_8_8_8_8_REV, Arg::At(TEXELS));
            c.api(a, l, TEX_IMAGE_2D, &mismatched)?;
            c.api(a, l, GET_ERROR, &[])?;
            let no_texels = image(2, GL_RGB, GL_UNSIGNED_INT_8_8_8_8_REV, Arg::I(0));
            c.api(a, l, TEX_IMAGE_2D, &no_texels)?;
            c.api(a, l, GET_ERROR, &[])?;
            let extension = image(2, GL_RGBA, GL_UNSIGNED_INT_8_8_8_8, Arg::At(TEXELS));
            c.api(a, l, TEX_IMAGE_2D, &extension)?;
            c.api(a, l, GET_ERROR, &[])?;
            finish(a, l)
        });
        let mut cpu = machine_on("largest_texture", card, exe);
        run_until_done(&mut cpu, data);
        let r = |i: u32| peek(&cpu, data + RESULTS + 4 * i);
        assert_eq!(floats(&cpu, data, OUT)[0], largest, "{name}");
        // The units glActiveTextureARB takes, of which a ToadForce
        // itself has four.
        assert_eq!(floats(&cpu, data, OUT + 16)[0], 2.0, "units on {name}");
        assert_eq!(r(at), big, "512 by 512 on {name}");
        assert_eq!(r(at + 2), rev, "_REV texels on {name}");
        assert_eq!(r(at + 4), mismatched, "{name}");
        assert_eq!(r(at + 6), mismatched, "no texels on {name}");
        assert_eq!(r(at + 8), 0, "GL_EXT_packed_pixels' texels on {name}");
    }
}

/// glReadPixels gives the pixels in the packed types texels may come
/// in, each component in the type's bits: a blue screen is 0x0000FFFF
/// as GL_RGBA in GL_UNSIGNED_INT_8_8_8_8, 0xFF0000FF as GL_BGRA in
/// GL_UNSIGNED_INT_8_8_8_8_REV and 0x001F as GL_RGB in
/// GL_UNSIGNED_SHORT_5_6_5. The Voodoo3 has GL_EXT_packed_pixels' types
/// alone, and refuses the others as types there aren't.
#[test]
fn pixels_read_back_in_the_packed_types_texels_come_in() {
    const GL_BGRA: u32 = 0x80E1;
    const GL_UNSIGNED_INT_8_8_8_8: u32 = 0x8035;
    const GL_UNSIGNED_INT_8_8_8_8_REV: u32 = 0x8367;
    const GL_UNSIGNED_SHORT_5_6_5: u32 = 0x8363;
    let reads = [
        (GL_RGBA, GL_UNSIGNED_INT_8_8_8_8, 0x0000_FFFFu32),
        (GL_BGRA, GL_UNSIGNED_INT_8_8_8_8_REV, 0xFF00_00FF),
        (GL_RGB, GL_UNSIGNED_SHORT_5_6_5, 0x001F),
    ];
    for (card, name, core) in [
        (Draws::Voodoo3, "a Voodoo3", false),
        (Draws::ToadForce, "a ToadForce", true),
    ] {
        let mut at = 0;
        let (exe, data) = program(&data(), |a, l| {
            let mut c = Calls { next: 0 };
            start(a, l, &mut c)?;
            let blue = [Arg::F(0.0), Arg::F(0.0), Arg::F(1.0), Arg::F(1.0)];
            c.api(a, l, CLEAR_COLOR, &blue)?;
            c.api(a, l, CLEAR, &[Arg::I(GL_COLOR_BUFFER_BIT)])?;
            at = c.next;
            for (i, (format, kind, _)) in reads.iter().enumerate() {
                let one = [
                    Arg::I(0),
                    Arg::I(0),
                    Arg::I(1),
                    Arg::I(1),
                    Arg::I(*format),
                    Arg::I(*kind),
                    Arg::At(PIXELS + 4 * i as u32),
                ];
                c.api(a, l, READ_PIXELS, &one)?;
                c.api(a, l, GET_ERROR, &[])?;
            }
            finish(a, l)
        });
        let mut cpu = machine_on("packed_read_back", card, exe);
        run_until_done(&mut cpu, data);
        let r = |i: u32| peek(&cpu, data + RESULTS + 4 * i);
        for (i, (_, kind, value)) in reads.iter().enumerate() {
            let taken = core || *kind == GL_UNSIGNED_INT_8_8_8_8;
            let error = r(at + 2 * i as u32 + 1);
            let pixel = peek(&cpu, data + PIXELS + 4 * i as u32);
            if taken {
                assert_eq!(error, 0, "{kind:#x} on {name}");
                assert_eq!(pixel, *value, "{kind:#x} on {name}");
            } else {
                assert_eq!(error, GL_INVALID_ENUM, "{kind:#x} on {name}");
                assert_eq!(pixel, 0, "{kind:#x} on {name}");
            }
        }
    }
}

/// glReadPixels of GL_DEPTH_COMPONENT reads the depth buffer: 1.0 where
/// it was cleared, and 0.5 where a quad at z 0 was drawn with the
/// identity matrices, which the 16-bit buffer holds as 0x7FFF or 0x8000.
/// A float gets the depth, an unsigned integer of b bits the depth times
/// 2^b - 1. Oni reads one pixel's depth so each frame.
#[test]
fn depth_reads_back_as_float_and_unsigned_integers() {
    // (type, the cleared depth, the quad's, a value's bytes).
    let reads = [
        (GL_FLOAT, 1.0f32.to_bits(), 0.5f32.to_bits(), 4),
        (GL_UNSIGNED_SHORT, 0xFFFF, 0x8000, 2),
        (GL_UNSIGNED_INT, 0xFFFF_FFFF, 0x8000_0000, 4),
    ];
    // Outside the quad, then inside it.
    let places = [(4, 4), (32, 32)];
    for (card, name) in [
        (Draws::Voodoo3, "a Voodoo3"),
        (Draws::ToadForce, "a ToadForce"),
    ] {
        let mut at = 0;
        let (exe, data) = program(&data(), |a, l| {
            let mut c = Calls { next: 0 };
            start(a, l, &mut c)?;
            let both = GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT;
            c.api(a, l, CLEAR, &[Arg::I(both)])?;
            c.api(a, l, ENABLE, &[Arg::I(GL_DEPTH_TEST)])?;
            c.api(a, l, DEPTH_FUNC, &[Arg::I(GL_LESS)])?;
            c.api(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
            c.api(a, l, COLOR3F, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
            for (x, y) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                c.api(a, l, VERTEX3F, &[Arg::F(x), Arg::F(y), Arg::F(0.0)])?;
            }
            c.api(a, l, END, &[])?;
            at = c.next;
            for (i, (kind, ..)) in reads.iter().enumerate() {
                for (j, (x, y)) in places.iter().enumerate() {
                    let one = [
                        Arg::I(*x),
                        Arg::I(*y),
                        Arg::I(1),
                        Arg::I(1),
                        Arg::I(GL_DEPTH_COMPONENT),
                        Arg::I(*kind),
                        Arg::At(PIXELS + 8 * (2 * i + j) as u32),
                    ];
                    c.api(a, l, READ_PIXELS, &one)?;
                    c.api(a, l, GET_ERROR, &[])?;
                }
            }
            finish(a, l)
        });
        let mut cpu = machine_on("depth_read_back", card, exe);
        run_until_done(&mut cpu, data);
        for (i, (kind, cleared, drawn, bytes)) in reads.iter().enumerate() {
            for (j, want) in [cleared, drawn].iter().enumerate() {
                let n = (2 * i + j) as u32;
                let error = peek(&cpu, data + RESULTS + 4 * (at + 2 * n + 1));
                assert_eq!(error, 0, "{kind:#x} on {name}");
                // A value is its bytes alone: the ones after it stay 0.
                let got = peek(&cpu, data + PIXELS + 8 * n);
                assert_eq!(peek(&cpu, data + PIXELS + 8 * n + 4), 0, "{name}");
                assert!(*bytes == 4 || got >> 16 == 0, "{kind:#x} on {name}");
                // The quad's depth is a half, whichever way it rounds to
                // 16 bits.
                let near = match *kind {
                    GL_FLOAT => (f32::from_bits(got) - f32::from_bits(**want)).abs() < 1e-4,
                    GL_UNSIGNED_SHORT => got.abs_diff(**want) <= 1,
                    _ => got.abs_diff(**want) <= 0x1_0001,
                };
                assert!(near, "{kind:#x} at {:?} on {name}: {got:#x}", places[j]);
            }
        }
    }
}

/// Depth read back in bytes and signed types, laid out as the pack
/// settings say. A 2 by 2 rectangle at (15, 15) has the corner at
/// (16, 16) in the quad of `depth_reads_back_as_float_and_unsigned_integers`:
/// its bottom row comes first, a row to each 4 bytes with the default
/// alignment and to each 2 with an alignment of 1. A cleared pixel is
/// 2^b - 1 as an unsigned byte, and (2^b - 2) / 2 as a signed type of b
/// bits (OpenGL 1.1's section 4.3.2). GL_BITMAP is no type for depth.
#[test]
fn depth_reads_back_in_bytes_and_signed_types_as_packed() {
    const GL_INT: u32 = 0x1404;
    const GL_BITMAP: u32 = 0x1A00;
    const GL_PACK_ALIGNMENT: u32 = 0x0D05;
    let slot = |n: u32| PIXELS + 8 * n;
    // (x, y, width, height, type, pack alignment).
    let reads = [
        (15, 15, 2, 2, GL_UNSIGNED_BYTE, 4),
        (15, 15, 2, 2, GL_UNSIGNED_BYTE, 1),
        (4, 4, 1, 1, GL_BYTE, 4),
        (4, 4, 1, 1, GL_SHORT, 4),
        (4, 4, 1, 1, GL_INT, 4),
        (4, 4, 1, 1, GL_BITMAP, 4),
    ];
    for (card, name) in [
        (Draws::Voodoo3, "a Voodoo3"),
        (Draws::ToadForce, "a ToadForce"),
    ] {
        let mut errors = Vec::new();
        let (exe, data) = program(&data(), |a, l| {
            let mut c = Calls { next: 0 };
            start(a, l, &mut c)?;
            let both = GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT;
            c.api(a, l, CLEAR, &[Arg::I(both)])?;
            c.api(a, l, ENABLE, &[Arg::I(GL_DEPTH_TEST)])?;
            c.api(a, l, DEPTH_FUNC, &[Arg::I(GL_LESS)])?;
            c.api(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
            for (x, y) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                c.api(a, l, VERTEX3F, &[Arg::F(x), Arg::F(y), Arg::F(0.0)])?;
            }
            c.api(a, l, END, &[])?;
            for (n, &(x, y, w, h, kind, align)) in reads.iter().enumerate() {
                let pack = [Arg::I(GL_PACK_ALIGNMENT), Arg::I(align)];
                gl(a, l, PIXEL_STOREI, &pack)?;
                let read = [
                    Arg::I(x),
                    Arg::I(y),
                    Arg::I(w),
                    Arg::I(h),
                    Arg::I(GL_DEPTH_COMPONENT),
                    Arg::I(kind),
                    Arg::At(slot(n as u32)),
                ];
                c.api(a, l, READ_PIXELS, &read)?;
                errors.push(c.next);
                c.api(a, l, GET_ERROR, &[])?;
            }
            finish(a, l)
        });
        let mut cpu = machine_on("depth_read_packed", card, exe);
        run_until_done(&mut cpu, data);
        let error = |n: usize| peek(&cpu, data + RESULTS + 4 * errors[n]);
        let got = |n: u32, at: u32| peek(&cpu, data + slot(n) + at);
        for n in 0..5 {
            assert_eq!(error(n), 0, "read {n} on {name}");
        }
        // The quad's corner is a half: 0x7FFF or 0x8000, 127 either way.
        assert_eq!(
            (got(0, 0), got(0, 4)),
            (0xFFFF, 0x7FFF),
            "aligned to 4 on {name}"
        );
        assert_eq!(
            (got(1, 0), got(1, 4)),
            (0x7FFF_FFFF, 0),
            "aligned to 1 on {name}"
        );
        assert_eq!(got(2, 0), 0x7F, "GL_BYTE on {name}");
        assert_eq!(got(3, 0), 0x7FFF, "GL_SHORT on {name}");
        assert_eq!(got(4, 0), 0x7FFF_FFFF, "GL_INT on {name}");
        assert_eq!(error(5), GL_INVALID_ENUM, "GL_BITMAP on {name}");
        assert_eq!(got(5, 0), 0, "GL_BITMAP on {name}");
    }
}

/// A texture keeps its texels when the display's mode changes: the
/// driver keeps OpenGL's textures, where DirectDraw's surfaces in video
/// memory are lost. Oni draws its menus and play from textures it made
/// before the player picks another resolution in its options.
#[test]
fn textures_survive_a_change_of_the_display_mode() {
    const DEVMODE: u32 = 0x160;
    // DM_BITSPERPEL, DM_PELSWIDTH and DM_PELSHEIGHT.
    const DM_FIELDS: u32 = 0x1C_0000;
    let mut d = data();
    put(&mut d, DEVMODE + 36, &124u16.to_le_bytes());
    put32(&mut d, DEVMODE + 40, DM_FIELDS);
    put32(&mut d, DEVMODE + 104, 32);
    put32(&mut d, DEVMODE + 108, 800);
    put32(&mut d, DEVMODE + 112, 600);
    textures_kept_through("textures_mode_change", d, |a, l, c| {
        let changed = c.next;
        let mode = [Arg::At(DEVMODE), Arg::I(0)];
        c.api(a, l, CHANGE_DISPLAY_SETTINGS, &mode)?;
        Ok(vec![changed])
    });
}

/// The same through DirectDraw's SetDisplayMode, whose mode set clears
/// the new picture's part of video memory before the surfaces there are
/// lost: the textures leave it before that.
#[test]
fn textures_survive_a_display_mode_directdraw_sets() {
    const DIRECT_DRAW: u32 = 0xE0;
    // DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN.
    const EXCLUSIVE: i32 = 0x11;
    textures_kept_through("textures_ddraw_mode", data(), |a, l, c| {
        let created = c.next;
        let create = [Arg::I(0), Arg::At(DIRECT_DRAW), Arg::I(0)];
        c.api(a, l, DIRECT_DRAW_CREATE, &create)?;
        // IDirectDraw's SetCooperativeLevel (20) and SetDisplayMode (21).
        let method = |a: &mut CodeAssembler, slot: i32| -> Result<(), IcedError> {
            a.mov(eax, dword_ptr(l.at(DIRECT_DRAW)))?;
            a.push(eax)?;
            a.mov(ecx, dword_ptr(eax))?;
            a.call(dword_ptr(ecx + 4 * slot))
        };
        let record = |a: &mut CodeAssembler, c: &mut Calls| -> Result<u32, IcedError> {
            a.mov(dword_ptr(l.at(RESULTS + 4 * c.next)), eax)?;
            c.next += 1;
            Ok(c.next - 1)
        };
        a.push(EXCLUSIVE)?;
        a.push(dword_ptr(l.at(HWND)))?;
        method(a, 20)?;
        let level = record(a, c)?;
        a.push(32)?;
        a.push(600)?;
        a.push(800)?;
        method(a, 21)?;
        let mode = record(a, c)?;
        Ok(vec![created, level, mode])
    });
}

/// Draw with a green texture, change the mode with the code `change`
/// makes (the places of the results it gives must be 0), and draw with
/// it again, then with a red texture made after the change, on a
/// Voodoo3 and on a ToadForce.
fn textures_kept_through(
    test: &str,
    mut d: Vec<u8>,
    change: impl Fn(&mut CodeAssembler, &Layout, &mut Calls) -> Result<Vec<u32>, IcedError>,
) {
    const SECOND: u32 = 0xE4;
    for i in 0..4 {
        put(&mut d, TEXELS + 4 * i, &[0, 255, 0, 255]);
        put(&mut d, TEXELS + 16 + 4 * i, &[255, 0, 0, 255]);
    }
    let quad = |a: &mut CodeAssembler, l: &Layout, c: &mut Calls| -> Result<(), IcedError> {
        c.api(a, l, CLEAR, &[Arg::I(GL_COLOR_BUFFER_BIT)])?;
        c.api(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let st = [Arg::F((x + 1.0) / 2.0), Arg::F((y + 1.0) / 2.0)];
            c.api(a, l, TEX_COORD2F, &st)?;
            c.api(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
        }
        c.api(a, l, END, &[])
    };
    let read = |a: &mut CodeAssembler, l: &Layout, c: &mut Calls, at| -> Result<(), IcedError> {
        let one = [
            Arg::I(32),
            Arg::I(32),
            Arg::I(1),
            Arg::I(1),
            Arg::I(GL_RGBA),
            Arg::I(GL_UNSIGNED_BYTE),
            Arg::At(at),
        ];
        c.api(a, l, READ_PIXELS, &one)
    };
    // Make the texture named at `name` from the 2x2 texels at `texels`,
    // bound.
    let texture = |a: &mut CodeAssembler,
                   l: &Layout,
                   c: &mut Calls,
                   name: u32,
                   texels: u32|
     -> Result<(), IcedError> {
        let texture_2d = Arg::I(GL_TEXTURE_2D);
        c.api(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(name)])?;
        c.api(a, l, BIND_TEXTURE, &[texture_2d, Arg::Val(name)])?;
        let image = [
            texture_2d,
            Arg::I(0),
            Arg::I(GL_RGB),
            Arg::I(2),
            Arg::I(2),
            Arg::I(0),
            Arg::I(GL_RGBA),
            Arg::I(GL_UNSIGNED_BYTE),
            Arg::At(texels),
        ];
        c.api(a, l, TEX_IMAGE_2D, &image)?;
        let nearest = [
            texture_2d,
            Arg::I(GL_TEXTURE_MIN_FILTER),
            Arg::I(GL_NEAREST),
        ];
        c.api(a, l, TEX_PARAMETERI, &nearest)
    };
    for (card, name) in [
        (Draws::Voodoo3, "a Voodoo3"),
        (Draws::ToadForce, "a ToadForce"),
    ] {
        let mut zeros = Vec::new();
        let (exe, data) = program(&d, |a, l| {
            let mut c = Calls { next: 0 };
            start(a, l, &mut c)?;
            texture(a, l, &mut c, TEXTURE, TEXELS)?;
            let replace = [
                Arg::I(GL_TEXTURE_ENV),
                Arg::I(GL_TEXTURE_ENV_MODE),
                Arg::I(GL_REPLACE),
            ];
            c.api(a, l, TEX_ENVI, &replace)?;
            c.api(a, l, ENABLE, &[Arg::I(GL_TEXTURE_2D)])?;
            quad(a, l, &mut c)?;
            read(a, l, &mut c, PIXELS)?;
            c.api(a, l, SWAP_BUFFERS, &[Arg::Val(HDC)])?;
            zeros = change(a, l, &mut c)?;
            // The swap after the change makes the buffers again.
            c.api(a, l, SWAP_BUFFERS, &[Arg::Val(HDC)])?;
            quad(a, l, &mut c)?;
            read(a, l, &mut c, PIXELS + 4)?;
            texture(a, l, &mut c, SECOND, TEXELS + 16)?;
            quad(a, l, &mut c)?;
            read(a, l, &mut c, PIXELS + 8)?;
            finish(a, l)
        });
        let mut cpu = machine_on(test, card, exe);
        run_until_done(&mut cpu, data);
        for i in zeros {
            let r = peek(&cpu, data + RESULTS + 4 * i);
            assert_eq!(r, 0, "result {i} of the change on {name}");
        }
        let pixel = |at: u32| peek(&cpu, data + PIXELS + at) & 0xFF_FFFF;
        assert_eq!(pixel(0), 0x00_FF00, "before the change on {name}");
        assert_eq!(
            pixel(8),
            0x00_00FF,
            "a texture made after the change on {name}"
        );
        assert_eq!(pixel(4), 0x00_FF00, "after the change on {name}");
    }
}

// Display lists.

const GL_COMPILE: u32 = 0x1300;
const GL_COMPILE_AND_EXECUTE: u32 = 0x1301;
const GL_LIST_MODE: u32 = 0x0B30;
const GL_MAX_LIST_NESTING: u32 = 0x0B31;
const GL_LIST_BASE: u32 = 0x0B32;
const GL_LIST_INDEX: u32 = 0x0B33;
const GL_LIST_BIT: u32 = 0x2_0000;
const GL_MODELVIEW_MATRIX: u32 = 0x0BA6;
const GL_PROJECTION_MATRIX: u32 = 0x0BA7;
const GL_BYTE: u32 = 0x1400;
const GL_COLOR_ARRAY: u32 = 0x8076;

/// Where the list tests' programs read the window back: PIXELS and
/// three more.
const SHOTS: [u32; 4] = [PIXELS, 0x5000, 0x9000, 0xD000];
/// Their vectors, arrays and strings, and values they keep.
const LIST_DATA: u32 = 0x1_1000;
const KEPT: u32 = LIST_DATA + 0x200;
/// The step a program lets the test know it reached is in DONE; it
/// goes on when GO is as much.
const GO: u32 = 0xF4;

const RED: [f32; 3] = [1.0, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 1.0, 0.0];
/// The window's left and right halves and all of it: two corners.
const LEFT: [f32; 4] = [-1.0, -1.0, 0.0, 1.0];
const RIGHT: [f32; 4] = [0.0, -1.0, 1.0, 1.0];
const WHOLE: [f32; 4] = [-1.0, -1.0, 1.0, 1.0];

/// The data of the list tests' programs: `data` with room after it.
fn lists_data() -> Vec<u8> {
    let mut d = data();
    d.resize(0x1_2000, 0);
    d
}

/// Clear the color and depth buffers, the color to blue.
fn clear_blue(a: &mut CodeAssembler, l: &Layout) -> Result<(), IcedError> {
    let blue = [Arg::F(0.0), Arg::F(0.0), Arg::F(1.0), Arg::F(1.0)];
    gl(a, l, CLEAR_COLOR, &blue)?;
    let both = GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT;
    gl(a, l, CLEAR, &[Arg::I(both)])
}

/// The four corners of the rectangle `r`, counter-clockwise.
fn corners([x0, y0, x1, y1]: [f32; 4]) -> [[f32; 2]; 4] {
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// Draw the rectangle `r` in the color `rgb`.
fn quad(a: &mut CodeAssembler, l: &Layout, rgb: [f32; 3], r: [f32; 4]) -> Result<(), IcedError> {
    gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
    gl(a, l, COLOR3F, &rgb.map(Arg::F))?;
    for corner in corners(r) {
        gl(a, l, VERTEX2F, &corner.map(Arg::F))?;
    }
    gl(a, l, END, &[])
}

/// Read the window's 64x64 pixels into the data at `to`.
fn read_into(a: &mut CodeAssembler, l: &Layout, to: u32) -> Result<(), IcedError> {
    let all = [
        Arg::I(0),
        Arg::I(0),
        Arg::I(64),
        Arg::I(64),
        Arg::I(GL_RGBA),
        Arg::I(GL_UNSIGNED_BYTE),
        Arg::At(to),
    ];
    gl(a, l, READ_PIXELS, &all)
}

/// The red, green and blue of the 64x64 pixels read into `at`.
fn shot(cpu: &Cpu, data: u32, at: u32) -> Vec<u32> {
    (0..64 * 64)
        .map(|i| peek(cpu, data + at + 4 * i) & 0xFF_FFFF)
        .collect()
}

/// The pixel at (x, y) from the bottom left of a `shot`.
fn at(shot: &[u32], x: usize, y: usize) -> [u8; 3] {
    let p = shot[y * 64 + x];
    [p as u8, (p >> 8) as u8, (p >> 16) as u8]
}

/// Ask for the error, and note which result it is.
fn error(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    errors: &mut Vec<u32>,
) -> Result<(), IcedError> {
    c.api(a, l, GET_ERROR, &[])?;
    errors.push(c.next - 1);
    Ok(())
}

/// Step `step` done: DONE says so, and the program waits until the
/// test lets it go on (`go_on`).
fn wait(a: &mut CodeAssembler, l: &Layout, step: u32) -> Result<(), IcedError> {
    a.mov(dword_ptr(l.at(DONE)), step)?;
    let mut again = a.create_label();
    a.set_label(&mut again)?;
    a.cmp(dword_ptr(l.at(GO)), step as i32)?;
    a.jb(again)
}

/// Let the program waiting at `step` go on.
fn go_on(cpu: &mut Cpu, data: u32, step: u32) {
    let lin = data + GO;
    let pde = cpu
        .bus
        .read_32((cpu.cr3 & !0xFFF) as usize + 4 * (lin >> 22) as usize);
    let pte = cpu
        .bus
        .read_32((pde & !0xFFF) as usize + 4 * ((lin >> 12) & 0x3FF) as usize);
    assert!(pde & 1 != 0 && pte & 1 != 0, "no page at {lin:X}");
    cpu.bus
        .write_32((pte & !0xFFF) as usize + (lin & 0xFFF) as usize, step);
}

/// Run the program until it says it reached `step`.
fn run_until_step(cpu: &mut Cpu, data: u32, step: u32) {
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(cpu, &mut NoHook, false);
        let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
        if paged && peek(cpu, data + DONE) == step {
            return;
        }
    }
    panic!("the program didn't reach step {step}: {:?}", printed(cpu));
}

#[test]
fn a_display_list_draws_what_its_calls_drew() {
    list_draws(Draws::Voodoo3);
}

#[test]
fn a_display_list_on_a_toadforce_draws_what_its_calls_drew() {
    list_draws(Draws::ToadForce);
}

/// A scene drawn by its calls, compiled into a list with GL_COMPILE,
/// which draws nothing, drawn by glCallList, and compiled with
/// GL_COMPILE_AND_EXECUTE, which draws it at once: the three pictures
/// are the same pixel for pixel.
fn list_draws(card: Draws) {
    let mut error_at = 0;
    let (exe, data) = program(&lists_data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let scene = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            quad(a, l, RED, LEFT)?;
            gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
            gl(a, l, COLOR3F, &GREEN.map(Arg::F))?;
            for corner in TOP_RIGHT {
                gl(a, l, VERTEX2F, &corner.map(Arg::F))?;
            }
            gl(a, l, END, &[])
        };
        clear_blue(a, l)?;
        scene(a)?;
        read_into(a, l, SHOTS[0])?;
        clear_blue(a, l)?;
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        scene(a)?;
        gl(a, l, END_LIST, &[])?;
        read_into(a, l, SHOTS[1])?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        read_into(a, l, SHOTS[2])?;
        clear_blue(a, l)?;
        gl(a, l, NEW_LIST, &[Arg::I(2), Arg::I(GL_COMPILE_AND_EXECUTE)])?;
        scene(a)?;
        gl(a, l, END_LIST, &[])?;
        read_into(a, l, SHOTS[3])?;
        c.api(a, l, GET_ERROR, &[])?;
        error_at = c.next - 1;
        finish(a, l)
    });
    let mut cpu = machine_on("list_draws", card, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
    card_drew(&cpu, card);
    let [direct, compiled, called, executed] = SHOTS.map(|s| shot(&cpu, data, s));
    assert_eq!(at(&direct, 8, 8), [255, 0, 0]);
    assert_eq!(at(&direct, 60, 60), [0, 255, 0]);
    assert_eq!(at(&direct, 40, 8), [0, 0, 255]);
    assert!(compiled.iter().all(|&p| p == 0xFF_0000), "GL_COMPILE drew");
    assert!(called == direct, "glCallList");
    assert!(executed == direct, "GL_COMPILE_AND_EXECUTE");
}

/// A lit triangle drawn by its calls and then from two lists, which
/// keep a glBegin to glEnd run as a batch of vertices: one whose run
/// gives its normal itself, and one whose run takes the normal in
/// force when the list is called. A batch goes the way glEnd's
/// vertices go, so on a ToadForce the card transforms and lights all
/// three draws, to the same pixels. Compiling a list draws nothing
/// and counts nothing.
#[test]
fn a_display_lists_lit_draw_on_a_toadforce_is_the_cards() {
    let mut d = lists_data();
    // Light 0's diffuse color.
    put_f32s(&mut d, VECTORS, &[1.0, 0.5, 0.25, 1.0]);
    let mut error_at = 0;
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        gl(a, l, DISABLE, &[Arg::I(GL_DITHER)])?;
        let diffuse = [Arg::I(GL_LIGHT0), Arg::I(GL_DIFFUSE), Arg::At(VECTORS)];
        gl(a, l, LIGHTFV, &diffuse)?;
        gl(a, l, ENABLE, &[Arg::I(GL_LIGHTING)])?;
        gl(a, l, ENABLE, &[Arg::I(GL_LIGHT0)])?;
        let lit = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
            gl(a, l, NORMAL3F, &[Arg::F(0.0), Arg::F(0.6), Arg::F(0.8)])?;
            for corner in BOTTOM_LEFT {
                gl(a, l, VERTEX2F, &corner.map(Arg::F))?;
            }
            gl(a, l, END, &[])
        };
        clear_blue(a, l)?;
        lit(a)?;
        read_into(a, l, SHOTS[0])?;
        clear_blue(a, l)?;
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        lit(a)?;
        gl(a, l, END_LIST, &[])?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        read_into(a, l, SHOTS[1])?;
        clear_blue(a, l)?;
        gl(a, l, NEW_LIST, &[Arg::I(2), Arg::I(GL_COMPILE)])?;
        gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        for corner in BOTTOM_LEFT {
            gl(a, l, VERTEX2F, &corner.map(Arg::F))?;
        }
        gl(a, l, END, &[])?;
        gl(a, l, END_LIST, &[])?;
        // Another normal while the list is compiled, and the lit one
        // when it is called.
        gl(a, l, NORMAL3F, &[Arg::F(0.0), Arg::F(0.0), Arg::F(-1.0)])?;
        gl(a, l, NORMAL3F, &[Arg::F(0.0), Arg::F(0.6), Arg::F(0.8)])?;
        gl(a, l, CALL_LIST, &[Arg::I(2)])?;
        read_into(a, l, SHOTS[2])?;
        c.api(a, l, GET_ERROR, &[])?;
        error_at = c.next - 1;
        finish(a, l)
    });
    let mut cpu = machine_on("list_lit", Draws::ToadForce, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
    card_drew(&cpu, Draws::ToadForce);
    assert_eq!(transformed(&cpu), (3, 0));
    let [direct, called, inherited] = [SHOTS[0], SHOTS[1], SHOTS[2]].map(|s| shot(&cpu, data, s));
    // As `lit_by_normals`: ambient 0.04, and n.L 0.8 times the
    // material's diffuse 0.8 times the light's.
    near(at(&direct, 4, 4), [0.04 + 0.64, 0.04 + 0.64 * 0.5, 0.04 + 0.64 * 0.25]);
    assert_eq!(at(&direct, 60, 60), [0, 0, 255]);
    assert!(called == direct, "glCallList");
    assert!(inherited == direct, "a run with the current normal");
}

/// A list may leave a glBegin open for the calls after it, and
/// glCallList is allowed between glBegin and glEnd: one list begins
/// a quad and gives two of its corners, a second gives the others,
/// and a third, called inside the program's own glBegin, a whole quad.
#[test]
fn display_lists_run_across_glbegin_and_glend() {
    let mut error_at = 0;
    let (exe, data) = program(&lists_data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let [c0, c1, c2, c3] = corners(LEFT);
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        gl(a, l, COLOR3F, &RED.map(Arg::F))?;
        gl(a, l, VERTEX2F, &c0.map(Arg::F))?;
        gl(a, l, VERTEX2F, &c1.map(Arg::F))?;
        gl(a, l, END_LIST, &[])?;
        gl(a, l, NEW_LIST, &[Arg::I(2), Arg::I(GL_COMPILE)])?;
        gl(a, l, VERTEX2F, &c2.map(Arg::F))?;
        gl(a, l, VERTEX2F, &c3.map(Arg::F))?;
        gl(a, l, END_LIST, &[])?;
        gl(a, l, NEW_LIST, &[Arg::I(3), Arg::I(GL_COMPILE)])?;
        gl(a, l, COLOR3F, &GREEN.map(Arg::F))?;
        for corner in corners(RIGHT) {
            gl(a, l, VERTEX2F, &corner.map(Arg::F))?;
        }
        gl(a, l, END_LIST, &[])?;
        clear_blue(a, l)?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        gl(a, l, CALL_LIST, &[Arg::I(2)])?;
        gl(a, l, END, &[])?;
        gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        gl(a, l, CALL_LIST, &[Arg::I(3)])?;
        gl(a, l, END, &[])?;
        read_into(a, l, PIXELS)?;
        c.api(a, l, GET_ERROR, &[])?;
        error_at = c.next - 1;
        finish(a, l)
    });
    let mut cpu = machine("list_begin", true, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
    assert_eq!(pixel(&cpu, data, 16, 32), [255, 0, 0]);
    assert_eq!(pixel(&cpu, data, 48, 32), [0, 255, 0]);
}

/// What a call's pointer points at is the list's from the moment the
/// call is compiled: glColor3fv's color, glVertex2fv's corners, and
/// the vertices and colors glDrawArrays and glArrayElement take from
/// the arrays. The program writes over all of them after glEndList,
/// and the lists draw what was there.
#[test]
fn a_display_list_keeps_the_data_of_when_it_was_compiled() {
    const COLOR: u32 = LIST_DATA;
    const CORNERS: u32 = LIST_DATA + 0x10;
    const ARRAY: u32 = LIST_DATA + 0x40;
    const COLORS: u32 = LIST_DATA + 0x80;
    let mut d = lists_data();
    put_f32s(&mut d, COLOR, &RED);
    put_f32s(&mut d, CORNERS, corners(LEFT).as_flattened());
    put_f32s(&mut d, ARRAY, corners(RIGHT).as_flattened());
    put_f32s(&mut d, COLORS, &[GREEN; 4].concat());
    let mut error_at = 0;
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        gl(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_VERTEX_ARRAY)])?;
        let vertices = [Arg::I(2), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(ARRAY)];
        gl(a, l, VERTEX_POINTER, &vertices)?;
        gl(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_COLOR_ARRAY)])?;
        let colors = [Arg::I(3), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(COLORS)];
        gl(a, l, COLOR_POINTER, &colors)?;
        // The left half by vectors and the right by glDrawArrays, then
        // the right half by glArrayElement in a list of its own.
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        gl(a, l, COLOR3FV, &[Arg::At(COLOR)])?;
        gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        for i in 0..4 {
            gl(a, l, VERTEX2FV, &[Arg::At(CORNERS + 8 * i)])?;
        }
        gl(a, l, END, &[])?;
        gl(a, l, DRAW_ARRAYS, &[Arg::I(GL_QUADS), Arg::I(0), Arg::I(4)])?;
        gl(a, l, END_LIST, &[])?;
        gl(a, l, NEW_LIST, &[Arg::I(2), Arg::I(GL_COMPILE)])?;
        gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        for i in 0..4 {
            gl(a, l, ARRAY_ELEMENT, &[Arg::I(i)])?;
        }
        gl(a, l, END, &[])?;
        gl(a, l, END_LIST, &[])?;
        // Everything the calls pointed at is zeros now, and the arrays
        // point at nothing.
        for at in (COLOR..COLORS + 0x30).step_by(4) {
            a.mov(dword_ptr(l.at(at)), 0)?;
        }
        let nowhere = [Arg::I(2), Arg::I(GL_FLOAT), Arg::I(0), Arg::I(0)];
        gl(a, l, VERTEX_POINTER, &nowhere)?;
        clear_blue(a, l)?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        read_into(a, l, SHOTS[0])?;
        clear_blue(a, l)?;
        gl(a, l, CALL_LIST, &[Arg::I(2)])?;
        read_into(a, l, SHOTS[1])?;
        c.api(a, l, GET_ERROR, &[])?;
        error_at = c.next - 1;
        finish(a, l)
    });
    let mut cpu = machine("list_data", true, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
    let [first, second] = [SHOTS[0], SHOTS[1]].map(|s| shot(&cpu, data, s));
    assert_eq!(at(&first, 16, 32), [255, 0, 0], "the vectors");
    assert_eq!(at(&first, 48, 32), [0, 255, 0], "glDrawArrays");
    assert_eq!(at(&second, 16, 32), [0, 0, 255]);
    assert_eq!(at(&second, 48, 32), [0, 255, 0], "glArrayElement");
}

/// glTexImage2D in a list keeps the texels the unpack state picked
/// when it was compiled: the last two of each row of four, with a row
/// length of 4 and two pixels skipped. The program then puts the
/// unpack state back and writes over the texels, and the list still
/// gives the texture those four.
#[test]
fn a_display_list_keeps_texels_as_they_were_unpacked() {
    const GL_UNPACK_ROW_LENGTH: u32 = 0x0CF2;
    const GL_UNPACK_SKIP_PIXELS: u32 = 0x0CF4;
    const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
    let mut d = lists_data();
    let texels = [
        [9, 9, 9, 255],
        [9, 9, 9, 255],
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [9, 9, 9, 255],
        [9, 9, 9, 255],
        [0, 0, 255, 255],
        [255, 255, 255, 255],
    ];
    put(&mut d, TEXELS, texels.as_flattened());
    let mut error_at = 0;
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(TEXTURE)])?;
        gl(a, l, PIXEL_STOREI, &[Arg::I(GL_UNPACK_ROW_LENGTH), Arg::I(4)])?;
        gl(a, l, PIXEL_STOREI, &[Arg::I(GL_UNPACK_SKIP_PIXELS), Arg::I(2)])?;
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        gl(a, l, BIND_TEXTURE, &[Arg::I(GL_TEXTURE_2D), Arg::Val(TEXTURE)])?;
        let image = [
            Arg::I(GL_TEXTURE_2D),
            Arg::I(0),
            Arg::I(GL_RGB),
            Arg::I(2),
            Arg::I(2),
            Arg::I(0),
            Arg::I(GL_RGBA),
            Arg::I(GL_UNSIGNED_BYTE),
            Arg::At(TEXELS),
        ];
        gl(a, l, TEX_IMAGE_2D, &image)?;
        for filter in [GL_TEXTURE_MIN_FILTER, GL_TEXTURE_MAG_FILTER] {
            let nearest = [Arg::I(GL_TEXTURE_2D), Arg::I(filter), Arg::I(GL_NEAREST)];
            gl(a, l, TEX_PARAMETERI, &nearest)?;
        }
        gl(a, l, END_LIST, &[])?;
        gl(a, l, PIXEL_STOREI, &[Arg::I(GL_UNPACK_ROW_LENGTH), Arg::I(0)])?;
        gl(a, l, PIXEL_STOREI, &[Arg::I(GL_UNPACK_SKIP_PIXELS), Arg::I(0)])?;
        for i in 0..8 {
            a.mov(dword_ptr(l.at(TEXELS + 4 * i)), 0)?;
        }
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        gl(a, l, ENABLE, &[Arg::I(GL_TEXTURE_2D)])?;
        let replace = [
            Arg::I(GL_TEXTURE_ENV),
            Arg::I(GL_TEXTURE_ENV_MODE),
            Arg::I(GL_REPLACE),
        ];
        gl(a, l, TEX_ENVI, &replace)?;
        gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        for [x, y] in corners(WHOLE) {
            let st = [x, y].map(|v| Arg::F((v + 1.0) / 2.0));
            gl(a, l, TEX_COORD2F, &st)?;
            gl(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
        }
        gl(a, l, END, &[])?;
        read_into(a, l, PIXELS)?;
        c.api(a, l, GET_ERROR, &[])?;
        error_at = c.next - 1;
        finish(a, l)
    });
    let mut cpu = machine("list_texels", true, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
    // The first row given is the bottom one.
    assert_eq!(pixel(&cpu, data, 16, 16), [255, 0, 0]);
    assert_eq!(pixel(&cpu, data, 48, 16), [0, 255, 0]);
    assert_eq!(pixel(&cpu, data, 16, 48), [0, 0, 255]);
    assert_eq!(pixel(&cpu, data, 48, 48), [255, 255, 255]);
}

#[test]
fn sub_images_land_at_their_offsets() {
    sub_images(Draws::Voodoo3);
}

#[test]
fn sub_images_on_a_toadforce_land_at_their_offsets() {
    sub_images(Draws::ToadForce);
}

/// glTexSubImage2D and glCopyTexSubImage2D write their texels into
/// part of a level, row by row at the level's pitch, and leave the
/// texels around them as they were: a black 4x4 texture gets a 2x2
/// image at (1, 2) and a column of two texels copied from the blue
/// color buffer at (3, 0). The quad drawn with it shows each texel 16
/// pixels square.
fn sub_images(card: Draws) {
    const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
    const SUB: u32 = TEXELS + 0x40;
    let mut d = lists_data();
    put(&mut d, TEXELS, [[0, 0, 0, 255u8]; 16].as_flattened());
    let sub = [
        [255, 0, 0, 255u8],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 255, 255],
    ];
    put(&mut d, SUB, sub.as_flattened());
    let mut error_at = 0;
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(TEXTURE)])?;
        gl(a, l, BIND_TEXTURE, &[Arg::I(GL_TEXTURE_2D), Arg::Val(TEXTURE)])?;
        let image = [
            Arg::I(GL_TEXTURE_2D),
            Arg::I(0),
            Arg::I(GL_RGB),
            Arg::I(4),
            Arg::I(4),
            Arg::I(0),
            Arg::I(GL_RGBA),
            Arg::I(GL_UNSIGNED_BYTE),
            Arg::At(TEXELS),
        ];
        gl(a, l, TEX_IMAGE_2D, &image)?;
        let part = [
            Arg::I(GL_TEXTURE_2D),
            Arg::I(0),
            Arg::I(1),
            Arg::I(2),
            Arg::I(2),
            Arg::I(2),
            Arg::I(GL_RGBA),
            Arg::I(GL_UNSIGNED_BYTE),
            Arg::At(SUB),
        ];
        gl(a, l, TEX_SUB_IMAGE_2D, &part)?;
        clear_blue(a, l)?;
        let copy = [
            Arg::I(GL_TEXTURE_2D),
            Arg::I(0),
            Arg::I(3),
            Arg::I(0),
            Arg::I(0),
            Arg::I(0),
            Arg::I(1),
            Arg::I(2),
        ];
        gl(a, l, COPY_TEX_SUB_IMAGE_2D, &copy)?;
        for filter in [GL_TEXTURE_MIN_FILTER, GL_TEXTURE_MAG_FILTER] {
            let nearest = [Arg::I(GL_TEXTURE_2D), Arg::I(filter), Arg::I(GL_NEAREST)];
            gl(a, l, TEX_PARAMETERI, &nearest)?;
        }
        gl(a, l, ENABLE, &[Arg::I(GL_TEXTURE_2D)])?;
        let replace = [
            Arg::I(GL_TEXTURE_ENV),
            Arg::I(GL_TEXTURE_ENV_MODE),
            Arg::I(GL_REPLACE),
        ];
        gl(a, l, TEX_ENVI, &replace)?;
        gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        for [x, y] in corners(WHOLE) {
            let st = [x, y].map(|v| Arg::F((v + 1.0) / 2.0));
            gl(a, l, TEX_COORD2F, &st)?;
            gl(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
        }
        gl(a, l, END, &[])?;
        read_into(a, l, PIXELS)?;
        c.api(a, l, GET_ERROR, &[])?;
        error_at = c.next - 1;
        finish(a, l)
    });
    let mut cpu = machine_on("sub_images", card, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
    card_drew(&cpu, card);
    // Texel (x, y), the first row given the bottom one.
    let texel = |x: u32, y: u32| pixel(&cpu, data, x * 16 + 8, y * 16 + 8);
    let rows = [
        [[0; 3], [0; 3], [0; 3], [0, 0, 255]],
        [[0; 3], [0; 3], [0; 3], [0, 0, 255]],
        [[0; 3], [255, 0, 0], [0, 255, 0], [0; 3]],
        [[0; 3], [0, 0, 255], [255, 255, 255], [0; 3]],
    ];
    for (y, row) in rows.iter().enumerate() {
        for (x, &rgb) in row.iter().enumerate() {
            assert_eq!(texel(x as u32, y as u32), rgb, "texel ({x}, {y})");
        }
    }
}

/// Lists call lists 64 deep (GL_MAX_LIST_NESTING), and a call past
/// that does nothing: of seventy lists that each move the modelview
/// matrix one to the right and call the next, the first 64 run.
#[test]
fn display_lists_nest_sixty_four_deep() {
    let (exe, data) = program(&lists_data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        for i in 1..=70 {
            gl(a, l, NEW_LIST, &[Arg::I(i), Arg::I(GL_COMPILE)])?;
            gl(a, l, TRANSLATEF, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
            gl(a, l, CALL_LIST, &[Arg::I(i + 1)])?;
            gl(a, l, END_LIST, &[])?;
        }
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        gl(a, l, GET_FLOATV, &[Arg::I(GL_MODELVIEW_MATRIX), Arg::At(OUT)])?;
        // A list that calls itself stops at the same depth.
        gl(a, l, LOAD_IDENTITY, &[])?;
        gl(a, l, NEW_LIST, &[Arg::I(100), Arg::I(GL_COMPILE)])?;
        gl(a, l, TRANSLATEF, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
        gl(a, l, CALL_LIST, &[Arg::I(100)])?;
        gl(a, l, END_LIST, &[])?;
        gl(a, l, CALL_LIST, &[Arg::I(100)])?;
        let again = [Arg::I(GL_MODELVIEW_MATRIX), Arg::At(OUT + 0x40)];
        gl(a, l, GET_FLOATV, &again)?;
        gl(a, l, GET_INTEGERV, &[Arg::I(GL_MAX_LIST_NESTING), Arg::At(KEPT)])?;
        c.api(a, l, GET_ERROR, &[])?;
        finish(a, l)
    });
    let mut cpu = machine("list_nesting", true, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(floats(&cpu, data, OUT + 48)[0], 64.0);
    assert_eq!(floats(&cpu, data, OUT + 0x40 + 48)[0], 64.0);
    assert_eq!(peek(&cpu, data + KEPT), 64, "GL_MAX_LIST_NESTING");
}

/// Text as programs draw it: a list for each character, which draws
/// it and moves on by its width, and a string given to glCallLists as
/// bytes with glListBase at the first character's list. Then every
/// type glCallLists takes names the same list.
#[test]
fn glcalllists_draws_a_string_from_the_list_base() {
    const STRING: u32 = LIST_DATA;
    const NAMES: u32 = LIST_DATA + 0x10;
    let mut d = lists_data();
    put(&mut d, STRING, b"AB");
    // 64 in each type from GL_BYTE to GL_4_BYTES, eight bytes each.
    let names: [&[u8]; 10] = [
        &[64],
        &[64],
        &[64, 0],
        &[64, 0],
        &[64, 0, 0, 0],
        &[64, 0, 0, 0],
        &64.0f32.to_le_bytes(),
        &[0, 64],
        &[0, 0, 64],
        &[0, 0, 0, 64],
    ];
    for (i, name) in names.iter().enumerate() {
        put(&mut d, NAMES + 8 * i as u32, name);
    }
    // -1 as a GL_BYTE, and three names in a row.
    put(&mut d, NAMES + 0x60, &[0xFF]);
    put(&mut d, NAMES + 0x68, &[64, 64, 64]);
    let mut error_at = 0;
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let advance = [Arg::F(0.5), Arg::F(0.0), Arg::F(0.0)];
        for (letter, color) in [(b'A', RED), (b'B', GREEN)] {
            let list = [Arg::I(100 + letter as u32), Arg::I(GL_COMPILE)];
            gl(a, l, NEW_LIST, &list)?;
            quad(a, l, color, [-1.0, -1.0, -0.5, 1.0])?;
            gl(a, l, TRANSLATEF, &advance)?;
            gl(a, l, END_LIST, &[])?;
        }
        clear_blue(a, l)?;
        gl(a, l, LIST_BASE, &[Arg::I(100)])?;
        let string = [Arg::I(2), Arg::I(GL_UNSIGNED_BYTE), Arg::At(STRING)];
        gl(a, l, CALL_LISTS, &string)?;
        read_into(a, l, PIXELS)?;
        // List 300 moves one to the right: 236 and each type's 64.
        gl(a, l, LOAD_IDENTITY, &[])?;
        gl(a, l, NEW_LIST, &[Arg::I(300), Arg::I(GL_COMPILE)])?;
        gl(a, l, TRANSLATEF, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
        gl(a, l, END_LIST, &[])?;
        gl(a, l, LIST_BASE, &[Arg::I(236)])?;
        for i in 0..10 {
            let one = [Arg::I(1), Arg::I(GL_BYTE + i), Arg::At(NAMES + 8 * i)];
            gl(a, l, CALL_LISTS, &one)?;
        }
        let three = [Arg::I(3), Arg::I(GL_UNSIGNED_BYTE), Arg::At(NAMES + 0x68)];
        gl(a, l, CALL_LISTS, &three)?;
        // A name below the base.
        gl(a, l, LIST_BASE, &[Arg::I(301)])?;
        let below = [Arg::I(1), Arg::I(GL_BYTE), Arg::At(NAMES + 0x60)];
        gl(a, l, CALL_LISTS, &below)?;
        gl(a, l, GET_FLOATV, &[Arg::I(GL_MODELVIEW_MATRIX), Arg::At(OUT)])?;
        gl(a, l, GET_INTEGERV, &[Arg::I(GL_LIST_BASE), Arg::At(KEPT)])?;
        c.api(a, l, GET_ERROR, &[])?;
        error_at = c.next - 1;
        finish(a, l)
    });
    let mut cpu = machine("list_string", true, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
    assert_eq!(pixel(&cpu, data, 8, 32), [255, 0, 0], "A");
    assert_eq!(pixel(&cpu, data, 24, 32), [0, 255, 0], "B");
    assert_eq!(pixel(&cpu, data, 40, 32), [0, 0, 255]);
    assert_eq!(floats(&cpu, data, OUT + 48)[0], 14.0, "the types' names");
    assert_eq!(peek(&cpu, data + KEPT), 301, "GL_LIST_BASE");
}

/// The errors of the list functions, as OpenGL 1.1 gives them, and
/// the lists' state as glGetIntegerv has it.
#[test]
fn the_list_functions_give_opengls_errors() {
    const NAME: u32 = LIST_DATA;
    let mut errors = Vec::new();
    let mut results = 0;
    let (exe, data) = program(&lists_data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let e = &mut errors;
        let compile = |n: u32| [Arg::I(n), Arg::I(GL_COMPILE)];
        let get = |p: u32, i: u32| [Arg::I(p), Arg::At(KEPT + 4 * i)];
        // 0: glEndList without a list.
        gl(a, l, END_LIST, &[])?;
        error(a, l, &mut c, e)?;
        // 1, 2: the name 0, and a mode there isn't.
        gl(a, l, NEW_LIST, &compile(0))?;
        error(a, l, &mut c, e)?;
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(0x1234)])?;
        error(a, l, &mut c, e)?;
        // 3: glNewList inside a list, whose name and mode glGet has.
        gl(a, l, NEW_LIST, &compile(1))?;
        gl(a, l, NEW_LIST, &compile(2))?;
        error(a, l, &mut c, e)?;
        gl(a, l, GET_INTEGERV, &get(GL_LIST_INDEX, 0))?;
        gl(a, l, GET_INTEGERV, &get(GL_LIST_MODE, 1))?;
        // 4: a call with an error is compiled without it.
        gl(a, l, BEGIN, &[Arg::I(0x99)])?;
        error(a, l, &mut c, e)?;
        gl(a, l, END_LIST, &[])?;
        // 5: a negative range.
        results = c.next;
        c.api(a, l, GEN_LISTS, &[Arg::I(-1i32 as u32)])?;
        error(a, l, &mut c, e)?;
        // 6: a name without a list does nothing.
        gl(a, l, CALL_LIST, &[Arg::I(999)])?;
        error(a, l, &mut c, e)?;
        // 7, 8: a negative count, and a type there isn't.
        let names = |n: i32, kind: u32| [Arg::I(n as u32), Arg::I(kind), Arg::At(NAME)];
        gl(a, l, CALL_LISTS, &names(-1, GL_UNSIGNED_BYTE))?;
        error(a, l, &mut c, e)?;
        gl(a, l, CALL_LISTS, &names(1, 0x1234))?;
        error(a, l, &mut c, e)?;
        // 9: a negative range.
        gl(a, l, DELETE_LISTS, &[Arg::I(1), Arg::I(-1i32 as u32)])?;
        error(a, l, &mut c, e)?;
        // 10: the compiled call's error comes when the list runs.
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        error(a, l, &mut c, e)?;
        // 11, 12: glNewList and glGenLists between glBegin and glEnd.
        gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        gl(a, l, NEW_LIST, &compile(5))?;
        gl(a, l, END, &[])?;
        error(a, l, &mut c, e)?;
        gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        c.api(a, l, GEN_LISTS, &[Arg::I(1)])?;
        gl(a, l, END, &[])?;
        error(a, l, &mut c, e)?;
        // Which names have lists, and the state.
        for name in [1, 5, 2] {
            c.api(a, l, IS_LIST, &[Arg::I(name)])?;
        }
        gl(a, l, GET_INTEGERV, &get(GL_MAX_LIST_NESTING, 2))?;
        gl(a, l, GET_INTEGERV, &get(GL_LIST_INDEX, 3))?;
        gl(a, l, GET_INTEGERV, &get(GL_LIST_MODE, 4))?;
        // The list base is the list group's, which glPopAttrib puts
        // back.
        gl(a, l, LIST_BASE, &[Arg::I(5)])?;
        gl(a, l, PUSH_ATTRIB, &[Arg::I(GL_LIST_BIT)])?;
        gl(a, l, LIST_BASE, &[Arg::I(9)])?;
        gl(a, l, POP_ATTRIB, &[])?;
        gl(a, l, GET_INTEGERV, &get(GL_LIST_BASE, 5))?;
        // 13, 14: with GL_COMPILE_AND_EXECUTE the list's glBegin has
        // run, so glEndList before its glEnd is refused and leaves the
        // list open; the one after the glEnd ends it.
        gl(a, l, NEW_LIST, &[Arg::I(6), Arg::I(GL_COMPILE_AND_EXECUTE)])?;
        gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        gl(a, l, END_LIST, &[])?;
        gl(a, l, END, &[])?;
        error(a, l, &mut c, e)?;
        gl(a, l, END_LIST, &[])?;
        error(a, l, &mut c, e)?;
        // 15: none left.
        error(a, l, &mut c, e)?;
        finish(a, l)
    });
    let mut cpu = machine("list_errors", true, exe);
    run_until_done(&mut cpu, data);
    let r = |i: u32| peek(&cpu, data + RESULTS + 4 * i);
    let got: Vec<u32> = errors.iter().map(|&i| r(i)).collect();
    let want = [
        GL_INVALID_OPERATION,
        GL_INVALID_VALUE,
        GL_INVALID_ENUM,
        GL_INVALID_OPERATION,
        0,
        GL_INVALID_VALUE,
        0,
        GL_INVALID_VALUE,
        GL_INVALID_ENUM,
        GL_INVALID_VALUE,
        GL_INVALID_ENUM,
        GL_INVALID_OPERATION,
        GL_INVALID_OPERATION,
        GL_INVALID_OPERATION,
        0,
        0,
    ];
    assert_eq!(got, want);
    assert_eq!(r(results), 0, "glGenLists(-1)");
    let kept: Vec<u32> = (0..6).map(|i| peek(&cpu, data + KEPT + 4 * i)).collect();
    assert_eq!(kept, [1, GL_COMPILE, 64, 0, 0, 5]);
    // glGenLists between glBegin and glEnd gives no name; list 1 is
    // there, and neither of the two that glNewList refused.
    let end = errors[12];
    assert_eq!(r(end - 1), 0, "glGenLists in glBegin");
    assert_eq!([r(end + 1), r(end + 2), r(end + 3)], [1, 0, 0], "glIsList");
}

/// glGenLists gives names no list has, each an empty list's from then
/// on; glNewList on a name that has a list puts the new one in its
/// place; and glDeleteLists takes the lists away, after which their
/// names draw nothing and may be given out again.
#[test]
fn list_names_are_given_out_once_and_lists_are_replaced_and_deleted() {
    const NAME: u32 = KEPT;
    let mut first = 0;
    let (exe, data) = program(&lists_data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        first = c.next;
        // 0, 1: two ranges; the second list of the first is NAME.
        c.api(a, l, GEN_LISTS, &[Arg::I(3)])?;
        a.inc(eax)?;
        a.mov(dword_ptr(l.at(NAME)), eax)?;
        c.api(a, l, GEN_LISTS, &[Arg::I(2)])?;
        a.mov(dword_ptr(l.at(NAME + 4)), eax)?;
        // 2: a name of glGenLists' has a list, with nothing in it.
        c.api(a, l, IS_LIST, &[Arg::Val(NAME)])?;
        for color in [RED, GREEN] {
            gl(a, l, NEW_LIST, &[Arg::Val(NAME), Arg::I(GL_COMPILE)])?;
            quad(a, l, color, WHOLE)?;
            gl(a, l, END_LIST, &[])?;
        }
        clear_blue(a, l)?;
        gl(a, l, CALL_LIST, &[Arg::Val(NAME)])?;
        read_into(a, l, SHOTS[0])?;
        // The first range goes: its start is one below NAME.
        a.mov(eax, dword_ptr(l.at(NAME)))?;
        a.dec(eax)?;
        a.push(3)?;
        a.push(eax)?;
        a.call(dword_ptr(l.iat[DELETE_LISTS] as u64))?;
        // 3, 4: its list is gone, the second range's are there.
        c.api(a, l, IS_LIST, &[Arg::Val(NAME)])?;
        c.api(a, l, IS_LIST, &[Arg::Val(NAME + 4)])?;
        clear_blue(a, l)?;
        gl(a, l, CALL_LIST, &[Arg::Val(NAME)])?;
        read_into(a, l, SHOTS[1])?;
        // 5, 6: one more name, and no error.
        c.api(a, l, GEN_LISTS, &[Arg::I(1)])?;
        c.api(a, l, GET_ERROR, &[])?;
        finish(a, l)
    });
    let mut cpu = machine("list_names", true, exe);
    run_until_done(&mut cpu, data);
    let r = |i: u32| peek(&cpu, data + RESULTS + 4 * (first + i));
    let (a, b, c) = (r(0), r(1), r(5));
    assert_ne!(a, 0);
    assert!(b >= a + 3 || b + 2 <= a, "{a} and {b} overlap");
    assert!(c != 0 && !(b..b + 2).contains(&c), "{c} is one of {b}'s");
    assert_eq!([r(2), r(3), r(4), r(6)], [1, 0, 1, 0]);
    let [replaced, deleted] = [SHOTS[0], SHOTS[1]].map(|s| shot(&cpu, data, s));
    assert!(replaced.iter().all(|&p| p == 0x00_FF00), "the second list");
    assert!(deleted.iter().all(|&p| p == 0xFF_0000), "a deleted list drew");
}

/// What a list's calls change stays changed after glCallList: the
/// modelview matrix, the current color, the texture bound, and the
/// projection matrix, which GLU32's gluOrtho2D multiplies by its
/// glOrtho. Compiling the list changes none of them.
#[test]
fn a_display_lists_state_changes_stay_after_the_call() {
    const GL_CURRENT_COLOR: u32 = 0x0B00;
    const GL_TEXTURE_BINDING_2D: u32 = 0x8069;
    let mut error_at = 0;
    let (exe, data) = program(&lists_data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(TEXTURE)])?;
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        gl(a, l, TRANSLATEF, &[Arg::F(3.0), Arg::F(0.0), Arg::F(0.0)])?;
        gl(a, l, COLOR3F, &GREEN.map(Arg::F))?;
        gl(a, l, BIND_TEXTURE, &[Arg::I(GL_TEXTURE_2D), Arg::Val(TEXTURE)])?;
        gl(a, l, MATRIX_MODE, &[Arg::I(GL_PROJECTION)])?;
        let ortho: Vec<Arg> = [0.0, 4.0, 0.0, 4.0].into_iter().flat_map(double).collect();
        gl(a, l, ORTHO_2D, &ortho)?;
        gl(a, l, MATRIX_MODE, &[Arg::I(GL_MODELVIEW)])?;
        gl(a, l, END_LIST, &[])?;
        for (i, after) in [false, true].into_iter().enumerate() {
            if after {
                gl(a, l, CALL_LIST, &[Arg::I(1)])?;
            }
            let out = OUT + 0x100 * i as u32;
            let get = |p: u32, at: u32| [Arg::I(p), Arg::At(out + at)];
            gl(a, l, GET_FLOATV, &get(GL_MODELVIEW_MATRIX, 0))?;
            gl(a, l, GET_FLOATV, &get(GL_PROJECTION_MATRIX, 0x40))?;
            gl(a, l, GET_FLOATV, &get(GL_CURRENT_COLOR, 0x80))?;
            gl(a, l, GET_INTEGERV, &get(GL_TEXTURE_BINDING_2D, 0x90))?;
        }
        c.api(a, l, GET_ERROR, &[])?;
        error_at = c.next - 1;
        finish(a, l)
    });
    let mut cpu = machine("list_state", true, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
    let texture = peek(&cpu, data + TEXTURE);
    assert_ne!(texture, 0);
    // Compiled: the matrices are the identity's, the color white.
    assert_eq!(floats(&cpu, data, OUT + 48)[0], 0.0);
    assert_eq!(floats(&cpu, data, OUT + 0x40)[0], 1.0);
    assert_eq!(floats(&cpu, data, OUT + 0x80), [1.0; 4]);
    assert_eq!(peek(&cpu, data + OUT + 0x90), 0);
    // Called.
    let out = OUT + 0x100;
    assert_eq!(floats(&cpu, data, out + 48)[0], 3.0);
    assert_eq!(floats(&cpu, data, out + 0x40)[0], 0.5);
    assert_eq!(floats(&cpu, data, out + 0x80), [0.0, 1.0, 0.0, 1.0]);
    assert_eq!(peek(&cpu, data + out + 0x90), texture);
}

/// wglShareLists gives a second context the first one's lists, those
/// there and those made later by either, and they stay when the first
/// context is deleted. A context that has lists of its own can't take
/// another's.
#[test]
fn wglsharelists_shares_the_lists_of_two_contexts() {
    const SECOND: u32 = KEPT;
    const THIRD: u32 = KEPT + 4;
    let mut first = 0;
    let (exe, data) = program(&lists_data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        first = c.next;
        let compile = |n: u32| [Arg::I(n), Arg::I(GL_COMPILE)];
        let moves = [Arg::F(3.0), Arg::F(0.0), Arg::F(0.0)];
        // 0, 1: a second context, sharing the first's lists.
        c.api(a, l, WGL_CREATE_CONTEXT, &[Arg::Val(HDC)])?;
        a.mov(dword_ptr(l.at(SECOND)), eax)?;
        c.api(a, l, WGL_SHARE_LISTS, &[Arg::Val(HGLRC), Arg::Val(SECOND)])?;
        gl(a, l, NEW_LIST, &compile(1))?;
        gl(a, l, TRANSLATEF, &moves)?;
        gl(a, l, END_LIST, &[])?;
        // 2, 3: the second context has the list, and runs it.
        c.api(a, l, WGL_MAKE_CURRENT, &[Arg::Val(HDC), Arg::Val(SECOND)])?;
        c.api(a, l, IS_LIST, &[Arg::I(1)])?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        gl(a, l, GET_FLOATV, &[Arg::I(GL_MODELVIEW_MATRIX), Arg::At(OUT)])?;
        gl(a, l, NEW_LIST, &compile(2))?;
        gl(a, l, END_LIST, &[])?;
        // 4, 5: the first has the second's list.
        c.api(a, l, WGL_MAKE_CURRENT, &[Arg::Val(HDC), Arg::Val(HGLRC)])?;
        c.api(a, l, IS_LIST, &[Arg::I(2)])?;
        // 6 to 8: the first context goes, its lists stay.
        c.api(a, l, WGL_MAKE_CURRENT, &[Arg::Val(HDC), Arg::Val(SECOND)])?;
        c.api(a, l, WGL_DELETE_CONTEXT, &[Arg::Val(HGLRC)])?;
        c.api(a, l, IS_LIST, &[Arg::I(1)])?;
        // 9 to 12: a third context has lists of its own, none of the
        // others', and can't take them.
        c.api(a, l, WGL_CREATE_CONTEXT, &[Arg::Val(HDC)])?;
        a.mov(dword_ptr(l.at(THIRD)), eax)?;
        c.api(a, l, WGL_MAKE_CURRENT, &[Arg::Val(HDC), Arg::Val(THIRD)])?;
        gl(a, l, NEW_LIST, &compile(7))?;
        gl(a, l, END_LIST, &[])?;
        c.api(a, l, IS_LIST, &[Arg::I(1)])?;
        c.api(a, l, WGL_SHARE_LISTS, &[Arg::Val(SECOND), Arg::Val(THIRD)])?;
        // 13: its own list is still its own.
        c.api(a, l, IS_LIST, &[Arg::I(7)])?;
        finish(a, l)
    });
    let mut cpu = machine("list_share", true, exe);
    run_until_done(&mut cpu, data);
    let r: Vec<u32> = (0..14)
        .map(|i| peek(&cpu, data + RESULTS + 4 * (first + i)))
        .collect();
    assert_ne!(r[0], 0, "a second context");
    assert_eq!(r[1..9], [1, 1, 1, 1, 1, 1, 1, 1]);
    assert_eq!(floats(&cpu, data, OUT + 48)[0], 3.0);
    assert_ne!(r[9], 0, "a third context");
    assert_eq!(r[10..], [1, 0, 0, 1]);
}

/// A saved state has the lists, the finished ones and the one being
/// compiled: the program goes on from it to the same picture.
#[test]
fn a_saved_state_has_the_display_lists() {
    const COLOR: u32 = LIST_DATA;
    let mut d = lists_data();
    put_f32s(&mut d, COLOR, &RED);
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        gl(a, l, COLOR3FV, &[Arg::At(COLOR)])?;
        gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        for corner in corners(LEFT) {
            gl(a, l, VERTEX2F, &corner.map(Arg::F))?;
        }
        gl(a, l, END, &[])?;
        gl(a, l, END_LIST, &[])?;
        // The second list is half compiled when the state is saved.
        gl(a, l, NEW_LIST, &[Arg::I(2), Arg::I(GL_COMPILE)])?;
        gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        gl(a, l, COLOR3F, &GREEN.map(Arg::F))?;
        wait(a, l, 1)?;
        for corner in corners(RIGHT) {
            gl(a, l, VERTEX2F, &corner.map(Arg::F))?;
        }
        gl(a, l, END, &[])?;
        gl(a, l, END_LIST, &[])?;
        clear_blue(a, l)?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        gl(a, l, CALL_LIST, &[Arg::I(2)])?;
        read_into(a, l, PIXELS)?;
        c.api(a, l, GET_ERROR, &[])?;
        a.mov(dword_ptr(l.at(DONE)), 2)?;
        finish_at(a)
    });
    let mut cpu = machine("list_state_saved", true, exe);
    run_until_step(&mut cpu, data, 1);
    let state = rust_dos::savestate::machine::save(&cpu);
    go_on(&mut cpu, data, 1);
    run_until_step(&mut cpu, data, 2);
    let before = shot(&cpu, data, PIXELS);
    assert_eq!(at(&before, 16, 32), [255, 0, 0]);
    assert_eq!(at(&before, 48, 32), [0, 255, 0]);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    assert!(shot(&cpu, data, PIXELS).iter().all(|&p| p == 0));
    go_on(&mut cpu, data, 1);
    run_until_step(&mut cpu, data, 2);
    assert!(shot(&cpu, data, PIXELS) == before, "after the load");
}

/// Spin, the program's memory there to look at.
fn finish_at(a: &mut CodeAssembler) -> Result<(), IcedError> {
    let mut again = a.create_label();
    a.set_label(&mut again)?;
    a.jmp(again)
}

/// A function OpenGL here doesn't have is compiled as the call it is
/// and called each time the list runs, under its own name: it starts
/// to work in lists when it gets its handler.
#[test]
fn a_display_list_replays_a_function_that_is_not_there_yet() {
    let (exe, data) = program(&lists_data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        gl(a, l, PASS_THROUGH, &[Arg::F(1.0)])?;
        gl(a, l, END_LIST, &[])?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        finish(a, l)
    });
    let mut cpu = machine("list_missing", true, exe);
    let path = PathBuf::from("target/test_win32_opengl/list_missing/t.trace");
    rust_dos::win32::trace3d::start(&mut cpu, &path).unwrap();
    run_until_done(&mut cpu, data);
    rust_dos::win32::trace3d::flush(&mut cpu);
    let (events, counts) = super::win32_d3d_tests::read_trace(&path);
    let event = |start: &str| super::win32_d3d_tests::event(&events, &counts, start);
    // Not when it was compiled, and twice by the two calls of the list.
    assert_eq!(event("OPENGL32 not implemented: glPassThrough").1, 2);
    assert_eq!(event("OPENGL32.glCallList").1, 2);
}

#[test]
fn a_lists_runs_of_vertices_draw_as_its_calls_do() {
    runs_draw_alike(Draws::Voodoo3);
}

#[test]
fn a_lists_runs_of_vertices_on_a_toadforce_draw_as_its_calls_do() {
    runs_draw_alike(Draws::ToadForce);
}

/// A list draws its glBegin to glEnd runs as vertices it kept, in one
/// step each, and under the 3D trace it replays their calls one by
/// one. The same program on two machines, one of them traced, draws
/// the same picture pixel for pixel both ways, and the picture its own
/// calls drew; the current color and normal after the list are the
/// last ones it gave.
///
/// The first quad's first vertex comes before the list's first color,
/// and takes the color current when the list is called. The triangle
/// is lit, with its colors as the material's by GL_COLOR_MATERIAL,
/// and its vertices are given as arrays.
fn runs_draw_alike(card: Draws) {
    const GL_CURRENT_COLOR: u32 = 0x0B00;
    const GL_CURRENT_NORMAL: u32 = 0x0B02;
    const BLUE: u32 = LIST_DATA;
    const CORNERS: u32 = LIST_DATA + 0x10;
    const AFTER: u32 = KEPT;
    let mut d = lists_data();
    put_f32s(&mut d, BLUE, &[0.25, 0.5, 1.0]);
    put_f32s(&mut d, CORNERS, TOP_RIGHT.as_flattened());
    let mut error_at = 0;
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let scene = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            let [c0, c1, c2, c3] = corners(LEFT);
            gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
            gl(a, l, VERTEX2F, &c0.map(Arg::F))?;
            gl(a, l, COLOR3F, &GREEN.map(Arg::F))?;
            gl(a, l, VERTEX2F, &c1.map(Arg::F))?;
            gl(a, l, TEX_COORD2F, &[Arg::F(0.5), Arg::F(0.25)])?;
            gl(a, l, VERTEX2F, &c2.map(Arg::F))?;
            gl(a, l, VERTEX2F, &c3.map(Arg::F))?;
            gl(a, l, END, &[])?;
            gl(a, l, ENABLE, &[Arg::I(GL_LIGHTING)])?;
            gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
            gl(a, l, NORMAL3F, &[Arg::F(0.0), Arg::F(0.6), Arg::F(0.8)])?;
            gl(a, l, VERTEX2FV, &[Arg::At(CORNERS)])?;
            gl(a, l, COLOR3FV, &[Arg::At(BLUE)])?;
            gl(a, l, VERTEX2FV, &[Arg::At(CORNERS + 8)])?;
            gl(a, l, VERTEX2FV, &[Arg::At(CORNERS + 16)])?;
            gl(a, l, END, &[])?;
            gl(a, l, DISABLE, &[Arg::I(GL_LIGHTING)])
        };
        gl(a, l, ENABLE, &[Arg::I(GL_LIGHT0)])?;
        gl(a, l, ENABLE, &[Arg::I(GL_COLOR_MATERIAL)])?;
        clear_blue(a, l)?;
        gl(a, l, COLOR3F, &RED.map(Arg::F))?;
        scene(a)?;
        read_into(a, l, SHOTS[0])?;
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        scene(a)?;
        gl(a, l, END_LIST, &[])?;
        // What the list read is gone by the time it is called.
        for i in 0..3 {
            a.mov(dword_ptr(l.at(BLUE + 4 * i)), 0)?;
        }
        clear_blue(a, l)?;
        gl(a, l, COLOR3F, &RED.map(Arg::F))?;
        gl(a, l, NORMAL3F, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        gl(
            a,
            l,
            GET_FLOATV,
            &[Arg::I(GL_CURRENT_COLOR), Arg::At(AFTER)],
        )?;
        let normal = [Arg::I(GL_CURRENT_NORMAL), Arg::At(AFTER + 16)];
        gl(a, l, GET_FLOATV, &normal)?;
        read_into(a, l, SHOTS[1])?;
        c.api(a, l, GET_ERROR, &[])?;
        error_at = c.next - 1;
        finish(a, l)
    });
    let run = |traced: bool| {
        let name = if traced {
            "list_runs_traced"
        } else {
            "list_runs"
        };
        let mut cpu = machine_on(name, card, exe.clone());
        // In this card's own folder: both cards' tests run at once, and
        // each empties its folder as it starts, so a file in the other
        // card's folder may be gone, or its folder not there yet.
        let path = folder_on(name, card).join("t.trace");
        if traced {
            rust_dos::win32::trace3d::start(&mut cpu, &path).unwrap();
        }
        run_until_done(&mut cpu, data);
        assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
        card_drew(&cpu, card);
        if traced {
            // Its own calls, the list's when it was compiled, and the
            // list's again when it was called.
            rust_dos::win32::trace3d::flush(&mut cpu);
            let (events, counts) = super::win32_d3d_tests::read_trace(&path);
            let event = |start: &str| super::win32_d3d_tests::event(&events, &counts, start);
            assert_eq!(event("OPENGL32.glVertex2fv").1, 3 * 3);
        }
        let shots = [SHOTS[0], SHOTS[1]].map(|s| shot(&cpu, data, s));
        let after = [floats(&cpu, data, AFTER), floats(&cpu, data, AFTER + 16)];
        (shots, after)
    };
    let ([direct, called], after) = run(false);
    // The quad from the red that was current to the list's green, the
    // lit triangle, and the clear color where neither is.
    let [r, g, _] = at(&direct, 1, 1);
    assert!(r > 200 && g < 60, "the first vertex's color: {r} {g}");
    let [r, g, _] = at(&direct, 28, 4);
    assert!(r < 60 && g > 190, "the list's color: {r} {g}");
    assert_ne!(at(&direct, 60, 60), [0, 0, 255]);
    assert_eq!(at(&direct, 40, 8), [0, 0, 255]);
    assert!(called == direct, "the list, its runs as vertices");
    assert_eq!(after[0], [0.25, 0.5, 1.0, 1.0]);
    assert_eq!(after[1][..3], [0.0, 0.6, 0.8]);
    let ([traced_direct, traced_called], traced_after) = run(true);
    assert!(traced_direct == direct, "the calls under the trace");
    assert!(traced_called == called, "the list call by call");
    assert_eq!(traced_after, after);
}

#[test]
fn wglsharelists_shares_the_textures_of_two_contexts() {
    shared_textures(Draws::Voodoo3);
}

#[test]
fn wglsharelists_on_a_toadforce_shares_the_textures_of_two_contexts() {
    shared_textures(Draws::ToadForce);
}

/// Two contexts that share their lists have one set of texture
/// objects, as contexts of OpenGL 1.1 do: a texture one makes is the
/// other's under the same name, with its image, and a name either is
/// given is one neither has. A texture one deletes is gone for both.
/// When the context that made a texture is deleted, the other still
/// draws with it. A context that has a texture of its own can't take
/// another's.
fn shared_textures(card: Draws) {
    const SECOND: u32 = KEPT;
    const THIRD: u32 = KEPT + 4;
    const RED_NAME: u32 = KEPT + 8;
    const GREEN_NAME: u32 = KEPT + 12;
    const OWN_NAME: u32 = KEPT + 16;
    const GREEN_TEXELS: u32 = TEXELS + 0x10;
    let mut d = lists_data();
    put(&mut d, TEXELS, [[255u8, 0, 0, 255]; 4].as_flattened());
    put(&mut d, GREEN_TEXELS, [[0u8, 255, 0, 255]; 4].as_flattened());
    // The results looked at, by what they are.
    let mut at_result = Vec::new();
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let mut note = |c: &Calls, what: &'static str| at_result.push((what, c.next - 1));
        let current = |a: &mut CodeAssembler, c: &mut Calls, context: u32| {
            c.api(a, l, WGL_MAKE_CURRENT, &[Arg::Val(HDC), Arg::Val(context)])
        };
        // The window textured with what is bound, in the color `rgb`.
        let draw = |a: &mut CodeAssembler, rgb: [f32; 3], to: u32| -> Result<(), IcedError> {
            clear_blue(a, l)?;
            gl(a, l, COLOR3F, &rgb.map(Arg::F))?;
            gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
            for [x, y] in corners(WHOLE) {
                let st = [x, y].map(|v| Arg::F((v + 1.0) / 2.0));
                gl(a, l, TEX_COORD2F, &st)?;
                gl(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
            }
            gl(a, l, END, &[])?;
            read_into(a, l, to)
        };
        let white = [1.0, 1.0, 1.0];
        c.api(a, l, WGL_CREATE_CONTEXT, &[Arg::Val(HDC)])?;
        a.mov(dword_ptr(l.at(SECOND)), eax)?;
        c.api(a, l, WGL_SHARE_LISTS, &[Arg::Val(HGLRC), Arg::Val(SECOND)])?;
        note(&c, "shared");
        // The first context makes a red texture, and the second draws
        // with it.
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(RED_NAME)])?;
        texture_2x2(a, l, &mut c, RED_NAME, TEXELS)?;
        current(a, &mut c, SECOND)?;
        c.api(a, l, IS_TEXTURE, &[Arg::Val(RED_NAME)])?;
        note(&c, "the first's texture in the second");
        gl(a, l, ENABLE, &[Arg::I(GL_TEXTURE_2D)])?;
        gl(
            a,
            l,
            BIND_TEXTURE,
            &[Arg::I(GL_TEXTURE_2D), Arg::Val(RED_NAME)],
        )?;
        draw(a, white, SHOTS[0])?;
        // The second makes a green one, under another name, and the
        // first draws with it.
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(GREEN_NAME)])?;
        texture_2x2(a, l, &mut c, GREEN_NAME, GREEN_TEXELS)?;
        current(a, &mut c, HGLRC)?;
        c.api(a, l, IS_TEXTURE, &[Arg::Val(GREEN_NAME)])?;
        note(&c, "the second's texture in the first");
        gl(
            a,
            l,
            BIND_TEXTURE,
            &[Arg::I(GL_TEXTURE_2D), Arg::Val(GREEN_NAME)],
        )?;
        draw(a, white, SHOTS[1])?;
        // The first deletes the green one, which the second still has
        // bound: it is gone there too, and the second draws untextured.
        gl(a, l, DELETE_TEXTURES, &[Arg::I(1), Arg::At(GREEN_NAME)])?;
        current(a, &mut c, SECOND)?;
        c.api(a, l, IS_TEXTURE, &[Arg::Val(GREEN_NAME)])?;
        note(&c, "the deleted texture in the second");
        draw(a, [1.0, 1.0, 0.0], SHOTS[2])?;
        // The first context goes, and the texture it made stays.
        c.api(a, l, WGL_DELETE_CONTEXT, &[Arg::Val(HGLRC)])?;
        note(&c, "the first context deleted");
        c.api(a, l, IS_TEXTURE, &[Arg::Val(RED_NAME)])?;
        note(&c, "the first's texture after it");
        gl(
            a,
            l,
            BIND_TEXTURE,
            &[Arg::I(GL_TEXTURE_2D), Arg::Val(RED_NAME)],
        )?;
        draw(a, white, SHOTS[3])?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "glGetError");
        // A third context with a texture of its own can't take the
        // second's, and has none of them.
        c.api(a, l, WGL_CREATE_CONTEXT, &[Arg::Val(HDC)])?;
        a.mov(dword_ptr(l.at(THIRD)), eax)?;
        current(a, &mut c, THIRD)?;
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(OWN_NAME)])?;
        c.api(a, l, WGL_SHARE_LISTS, &[Arg::Val(SECOND), Arg::Val(THIRD)])?;
        note(&c, "sharing into a context with a texture");
        gl(a, l, DELETE_TEXTURES, &[Arg::I(1), Arg::At(OWN_NAME)])?;
        c.api(a, l, WGL_SHARE_LISTS, &[Arg::Val(SECOND), Arg::Val(THIRD)])?;
        note(&c, "sharing into a context with none");
        c.api(a, l, IS_TEXTURE, &[Arg::Val(RED_NAME)])?;
        note(&c, "the texture in the third");
        finish(a, l)
    });
    let mut cpu = machine_on("texture_share", card, exe);
    run_until_done(&mut cpu, data);
    let results: Vec<(&str, u32)> = at_result
        .iter()
        .map(|&(what, i)| (what, peek(&cpu, data + RESULTS + 4 * i)))
        .collect();
    assert_eq!(
        results,
        [
            ("shared", 1),
            ("the first's texture in the second", 1),
            ("the second's texture in the first", 1),
            ("the deleted texture in the second", 0),
            ("the first context deleted", 1),
            ("the first's texture after it", 1),
            ("glGetError", 0),
            ("sharing into a context with a texture", 0),
            ("sharing into a context with none", 1),
            ("the texture in the third", 1),
        ]
    );
    let names = [RED_NAME, GREEN_NAME].map(|n| peek(&cpu, data + n));
    assert!(
        names[0] != 0 && names[1] != 0 && names[0] != names[1],
        "{names:?}"
    );
    card_drew(&cpu, card);
    let [red, green, untextured, kept] = SHOTS.map(|s| shot(&cpu, data, s));
    let all = |shot: &[u32], rgb: u32| shot.iter().all(|&p| p == rgb);
    assert!(all(&red, 0x00_00FF), "the first's texture in the second");
    assert!(all(&green, 0x00_FF00), "the second's texture in the first");
    assert!(all(&untextured, 0x00_FFFF), "a deleted texture");
    assert!(all(&kept, 0x00_00FF), "a texture whose context is gone");
}

/// On a Voodoo2 a context that shares textures with one that was
/// deleted opens the card and draws with them. The deleted context's
/// DirectDraw object stays while a texture made on it does, but out of
/// the card's exclusive mode, as deleting the context left it before
/// the object outlived it: the card is free for the other context.
#[test]
fn on_a_voodoo2_a_shared_texture_outlives_its_context_and_frees_the_card() {
    const SECOND: u32 = KEPT;
    const NAME: u32 = KEPT + 8;
    let mut d = lists_data();
    put(&mut d, TEXELS, [[255u8, 0, 0, 255]; 4].as_flattened());
    let mut at_result = Vec::new();
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let mut note = |c: &Calls, what: &'static str| at_result.push((what, c.next - 1));
        note(&c, "the first made current");
        c.api(a, l, WGL_CREATE_CONTEXT, &[Arg::Val(HDC)])?;
        a.mov(dword_ptr(l.at(SECOND)), eax)?;
        c.api(a, l, WGL_SHARE_LISTS, &[Arg::Val(HGLRC), Arg::Val(SECOND)])?;
        note(&c, "shared");
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(NAME)])?;
        texture_2x2(a, l, &mut c, NAME, TEXELS)?;
        c.api(a, l, WGL_DELETE_CONTEXT, &[Arg::Val(HGLRC)])?;
        note(&c, "the first deleted");
        let second = [Arg::Val(HDC), Arg::Val(SECOND)];
        c.api(a, l, WGL_MAKE_CURRENT, &second)?;
        note(&c, "the second made current");
        c.api(a, l, IS_TEXTURE, &[Arg::Val(NAME)])?;
        note(&c, "the texture in the second");
        gl(a, l, ENABLE, &[Arg::I(GL_TEXTURE_2D)])?;
        gl(a, l, BIND_TEXTURE, &[Arg::I(GL_TEXTURE_2D), Arg::Val(NAME)])?;
        clear_blue(a, l)?;
        gl(a, l, COLOR3F, &[1.0, 1.0, 1.0].map(Arg::F))?;
        gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        for [x, y] in corners(WHOLE) {
            let st = [x, y].map(|v| Arg::F((v + 1.0) / 2.0));
            gl(a, l, TEX_COORD2F, &st)?;
            gl(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
        }
        gl(a, l, END, &[])?;
        read_into(a, l, PIXELS)?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "glGetError");
        finish(a, l)
    });
    let mut cpu = machine_with("voodoo2_shared", Some(Board::Voodoo2), exe);
    run_until_done(&mut cpu, data);
    let results: Vec<(&str, u32)> = at_result
        .iter()
        .map(|&(what, i)| (what, peek(&cpu, data + RESULTS + 4 * i)))
        .collect();
    assert_eq!(
        results,
        [
            ("the first made current", 1),
            ("shared", 1),
            ("the first deleted", 1),
            ("the second made current", 1),
            ("the texture in the second", 1),
            ("glGetError", 0),
        ]
    );
    assert!(cpu.bus.voodoo.as_ref().unwrap().output(), "the card shows");
    let shot = shot(&cpu, data, PIXELS);
    assert!(shot.iter().all(|&p| p == 0x00_00FF), "the shared texture");
}

/// A saved state has the textures two contexts share: the program
/// goes on from it to the same picture.
#[test]
fn a_saved_state_has_the_shared_textures() {
    const SECOND: u32 = KEPT;
    const NAME: u32 = KEPT + 8;
    let mut d = lists_data();
    put(&mut d, TEXELS, [[255u8, 0, 0, 255]; 4].as_flattened());
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, WGL_CREATE_CONTEXT, &[Arg::Val(HDC)])?;
        a.mov(dword_ptr(l.at(SECOND)), eax)?;
        c.api(a, l, WGL_SHARE_LISTS, &[Arg::Val(HGLRC), Arg::Val(SECOND)])?;
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(NAME)])?;
        texture_2x2(a, l, &mut c, NAME, TEXELS)?;
        wait(a, l, 1)?;
        c.api(a, l, WGL_MAKE_CURRENT, &[Arg::Val(HDC), Arg::Val(SECOND)])?;
        gl(a, l, ENABLE, &[Arg::I(GL_TEXTURE_2D)])?;
        gl(a, l, BIND_TEXTURE, &[Arg::I(GL_TEXTURE_2D), Arg::Val(NAME)])?;
        clear_blue(a, l)?;
        gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        for [x, y] in corners(WHOLE) {
            gl(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
        }
        gl(a, l, END, &[])?;
        read_into(a, l, PIXELS)?;
        a.mov(dword_ptr(l.at(DONE)), 2)?;
        finish_at(a)
    });
    let mut cpu = machine("texture_share_saved", true, exe);
    run_until_step(&mut cpu, data, 1);
    let state = rust_dos::savestate::machine::save(&cpu);
    go_on(&mut cpu, data, 1);
    run_until_step(&mut cpu, data, 2);
    let before = shot(&cpu, data, PIXELS);
    assert!(before.iter().all(|&p| p == 0x00_00FF), "the shared texture");
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    go_on(&mut cpu, data, 1);
    run_until_step(&mut cpu, data, 2);
    assert!(shot(&cpu, data, PIXELS) == before, "after the load");
}

/// glDeleteTextures takes a texture's name off the units of every
/// context that shares it. The second context has the first's texture
/// bound when the first deletes it and makes another, which gets the
/// name again: the second's unit is back at the default texture, and
/// it draws untextured, where a binding left behind would have drawn
/// with the new texture.
#[test]
fn a_deleted_texture_is_unbound_in_the_contexts_that_share_it() {
    const GL_TEXTURE_BINDING_2D: u32 = 0x8069;
    const SECOND: u32 = KEPT;
    const NAME: u32 = KEPT + 8;
    const AGAIN: u32 = KEPT + 12;
    const BINDING: u32 = KEPT + 16;
    const GREEN_TEXELS: u32 = TEXELS + 0x10;
    let mut d = lists_data();
    put(&mut d, TEXELS, [[255u8, 0, 0, 255]; 4].as_flattened());
    put(&mut d, GREEN_TEXELS, [[0u8, 255, 0, 255]; 4].as_flattened());
    put(&mut d, BINDING, &[0xFF; 4]);
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let current = |a: &mut CodeAssembler, c: &mut Calls, context: u32| {
            c.api(a, l, WGL_MAKE_CURRENT, &[Arg::Val(HDC), Arg::Val(context)])
        };
        // The window textured with what is bound, in the color `rgb`.
        let draw = |a: &mut CodeAssembler, rgb: [f32; 3], to: u32| -> Result<(), IcedError> {
            clear_blue(a, l)?;
            gl(a, l, COLOR3F, &rgb.map(Arg::F))?;
            gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
            for [x, y] in corners(WHOLE) {
                let st = [x, y].map(|v| Arg::F((v + 1.0) / 2.0));
                gl(a, l, TEX_COORD2F, &st)?;
                gl(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
            }
            gl(a, l, END, &[])?;
            read_into(a, l, to)
        };
        c.api(a, l, WGL_CREATE_CONTEXT, &[Arg::Val(HDC)])?;
        a.mov(dword_ptr(l.at(SECOND)), eax)?;
        c.api(a, l, WGL_SHARE_LISTS, &[Arg::Val(HGLRC), Arg::Val(SECOND)])?;
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(NAME)])?;
        texture_2x2(a, l, &mut c, NAME, TEXELS)?;
        current(a, &mut c, SECOND)?;
        gl(a, l, ENABLE, &[Arg::I(GL_TEXTURE_2D)])?;
        gl(a, l, BIND_TEXTURE, &[Arg::I(GL_TEXTURE_2D), Arg::Val(NAME)])?;
        draw(a, [1.0, 1.0, 1.0], SHOTS[0])?;
        // The first deletes it and makes a green one.
        current(a, &mut c, HGLRC)?;
        gl(a, l, DELETE_TEXTURES, &[Arg::I(1), Arg::At(NAME)])?;
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(AGAIN)])?;
        texture_2x2(a, l, &mut c, AGAIN, GREEN_TEXELS)?;
        // The second, which bound nothing since.
        current(a, &mut c, SECOND)?;
        let binding = [Arg::I(GL_TEXTURE_BINDING_2D), Arg::At(BINDING)];
        gl(a, l, GET_INTEGERV, &binding)?;
        draw(a, [1.0, 1.0, 0.0], SHOTS[1])?;
        // The first still has the green one bound.
        current(a, &mut c, HGLRC)?;
        gl(a, l, ENABLE, &[Arg::I(GL_TEXTURE_2D)])?;
        draw(a, [1.0, 1.0, 1.0], SHOTS[2])?;
        finish(a, l)
    });
    let mut cpu = machine("texture_share_delete", true, exe);
    run_until_done(&mut cpu, data);
    let [name, again, binding] = [NAME, AGAIN, BINDING].map(|at| peek(&cpu, data + at));
    assert!(
        name != 0 && again == name,
        "the name given again: {name} {again}"
    );
    assert_eq!(binding, 0, "the second's binding");
    let all = |at: u32, rgb: u32| shot(&cpu, data, at).iter().all(|&p| p == rgb);
    assert!(
        all(SHOTS[0], 0x00_00FF),
        "the first's texture in the second"
    );
    assert!(
        all(SHOTS[1], 0x00_FFFF),
        "the unit the deleted texture was on"
    );
    assert!(all(SHOTS[2], 0x00_FF00), "the new texture in the first");
}

/// glGenTextures gives the lowest names not in use. Soldier of Fortune
/// binds its images to names it counts up itself from 0x481 and takes
/// a few names from glGenTextures between them: a name above the ones
/// in use would be the next image's, which would then replace the
/// texture made under it. Here the program binds 0x481 (red), takes
/// two names and gives the first a cyan image, then binds 0x482
/// (green), and the generated texture still draws cyan. Cyan, so that
/// the shot tells it from the blue the window is cleared to.
#[test]
fn generated_texture_names_stay_clear_of_the_names_a_program_counts_itself() {
    const FIRST: u32 = KEPT;
    const NEXT: u32 = KEPT + 4;
    const NAMES: u32 = KEPT + 8;
    const CYAN_TEXELS: u32 = TEXELS + 0x10;
    const GREEN_TEXELS: u32 = TEXELS + 0x20;
    let mut d = lists_data();
    put32(&mut d, FIRST, 0x481);
    put32(&mut d, NEXT, 0x482);
    put(&mut d, TEXELS, [[255u8, 0, 0, 255]; 4].as_flattened());
    put(&mut d, CYAN_TEXELS, [[0u8, 255, 255, 255]; 4].as_flattened());
    put(&mut d, GREEN_TEXELS, [[0u8, 255, 0, 255]; 4].as_flattened());
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        texture_2x2(a, l, &mut c, FIRST, TEXELS)?;
        gl(a, l, GEN_TEXTURES, &[Arg::I(2), Arg::At(NAMES)])?;
        texture_2x2(a, l, &mut c, NAMES, CYAN_TEXELS)?;
        texture_2x2(a, l, &mut c, NEXT, GREEN_TEXELS)?;
        let generated = [Arg::I(GL_TEXTURE_2D), Arg::Val(NAMES)];
        gl(a, l, BIND_TEXTURE, &generated)?;
        clear_blue(a, l)?;
        gl(a, l, COLOR3F, &[1.0, 1.0, 1.0].map(Arg::F))?;
        gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        for [x, y] in corners(WHOLE) {
            let st = [x, y].map(|v| Arg::F((v + 1.0) / 2.0));
            gl(a, l, TEX_COORD2F, &st)?;
            gl(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
        }
        gl(a, l, END, &[])?;
        read_into(a, l, SHOTS[0])?;
        finish(a, l)
    });
    let mut cpu = machine("texture_gen_lowest", true, exe);
    run_until_done(&mut cpu, data);
    let names = [NAMES, NAMES + 4].map(|at| peek(&cpu, data + at));
    assert_eq!(names, [1, 2], "the names glGenTextures gave");
    let drawn = shot(&cpu, data, SHOTS[0]);
    assert!(
        drawn.iter().all(|&p| p == 0xFF_FF00),
        "the generated texture draws cyan: {:06X}",
        drawn[0]
    );
}

/// A name glGenTextures gives is reserved and names no texture until
/// glBindTexture first binds it (OpenGL 1.1, 3.8.8): glIsTexture says
/// GL_FALSE for it, glAreTexturesResident gives GL_INVALID_VALUE, and
/// glGenTextures doesn't give it again, in any context of the group.
/// Once bound it is a texture, and glDeleteTextures frees it, bound
/// or not. The program binds 2 itself, takes two names (1 and 3, the
/// lowest free ones), and a context sharing its textures takes a
/// fourth and binds 1. A third context, which has only a reserved
/// name, can't take the first's textures through wglShareLists, as one
/// with textures can't. glPrioritizeTextures of a negative count is
/// GL_INVALID_VALUE.
#[test]
fn generated_texture_names_are_reserved_until_they_are_bound() {
    const SECOND: u32 = KEPT;
    const OWN: u32 = KEPT + 4;
    const NAMES: u32 = KEPT + 8;
    const FOURTH: u32 = KEPT + 16;
    const AGAIN: u32 = KEPT + 20;
    const RESIDENCES: u32 = KEPT + 32;
    const THIRD: u32 = KEPT + 40;
    const THIRD_NAME: u32 = KEPT + 44;
    const GL_INVALID_VALUE: u32 = 0x501;
    let mut d = lists_data();
    put32(&mut d, OWN, 2);
    put(&mut d, RESIDENCES, &[0xFF; 8]);
    let mut at_result = Vec::new();
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let mut note = |c: &Calls, what: &'static str| at_result.push((what, c.next - 1));
        let current = |a: &mut CodeAssembler, c: &mut Calls, context: u32| {
            c.api(a, l, WGL_MAKE_CURRENT, &[Arg::Val(HDC), Arg::Val(context)])
        };
        let first = Arg::Val(NAMES);
        let second = Arg::Val(NAMES + 4);
        c.api(a, l, WGL_CREATE_CONTEXT, &[Arg::Val(HDC)])?;
        a.mov(dword_ptr(l.at(SECOND)), eax)?;
        c.api(a, l, WGL_SHARE_LISTS, &[Arg::Val(HGLRC), Arg::Val(SECOND)])?;
        note(&c, "shared");
        c.api(a, l, BIND_TEXTURE, &[Arg::I(GL_TEXTURE_2D), Arg::Val(OWN)])?;
        gl(a, l, GEN_TEXTURES, &[Arg::I(2), Arg::At(NAMES)])?;
        c.api(a, l, IS_TEXTURE, &[first])?;
        note(&c, "the first name generated");
        c.api(a, l, IS_TEXTURE, &[second])?;
        note(&c, "the second name generated");
        c.api(a, l, IS_TEXTURE, &[Arg::Val(OWN)])?;
        note(&c, "the program's own name, bound");
        let names = [Arg::I(2), Arg::At(NAMES), Arg::At(RESIDENCES)];
        c.api(a, l, ARE_TEXTURES_RESIDENT, &names)?;
        note(&c, "glAreTexturesResident of the generated names");
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "its error");
        // The other context of the group.
        current(a, &mut c, SECOND)?;
        c.api(a, l, IS_TEXTURE, &[first])?;
        note(&c, "the first name in the second context");
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(FOURTH)])?;
        c.api(a, l, BIND_TEXTURE, &[Arg::I(GL_TEXTURE_2D), first])?;
        current(a, &mut c, HGLRC)?;
        c.api(a, l, IS_TEXTURE, &[first])?;
        note(&c, "the first name bound in the second context");
        let one = [Arg::I(1), Arg::At(NAMES), Arg::At(RESIDENCES)];
        c.api(a, l, ARE_TEXTURES_RESIDENT, &one)?;
        note(&c, "glAreTexturesResident of the bound one");
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "no error");
        // Deleting a name that is only reserved frees it, as deleting
        // a texture does.
        gl(a, l, DELETE_TEXTURES, &[Arg::I(1), Arg::At(NAMES + 4)])?;
        gl(a, l, DELETE_TEXTURES, &[Arg::I(1), Arg::At(NAMES)])?;
        c.api(a, l, IS_TEXTURE, &[first])?;
        note(&c, "the first name deleted");
        gl(a, l, GEN_TEXTURES, &[Arg::I(3), Arg::At(AGAIN)])?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "glGetError at the end");
        // A context whose names are only reserved has names of its
        // own all the same, so it can't take another's.
        c.api(a, l, WGL_CREATE_CONTEXT, &[Arg::Val(HDC)])?;
        a.mov(dword_ptr(l.at(THIRD)), eax)?;
        current(a, &mut c, THIRD)?;
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(THIRD_NAME)])?;
        c.api(a, l, WGL_SHARE_LISTS, &[Arg::Val(HGLRC), Arg::Val(THIRD)])?;
        note(&c, "sharing into a context with a reserved name");
        let negative = [Arg::I(u32::MAX), Arg::At(NAMES), Arg::At(RESIDENCES)];
        gl(a, l, PRIORITIZE_TEXTURES, &negative)?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "glPrioritizeTextures of a negative count");
        finish(a, l)
    });
    let mut cpu = machine("texture_reserved", true, exe);
    run_until_done(&mut cpu, data);
    let results: Vec<(&str, u32)> = at_result
        .iter()
        .map(|&(what, i)| (what, peek(&cpu, data + RESULTS + 4 * i)))
        .collect();
    assert_eq!(
        results,
        [
            ("shared", 1),
            ("the first name generated", 0),
            ("the second name generated", 0),
            ("the program's own name, bound", 1),
            ("glAreTexturesResident of the generated names", 0),
            ("its error", GL_INVALID_VALUE),
            ("the first name in the second context", 0),
            ("the first name bound in the second context", 1),
            ("glAreTexturesResident of the bound one", 1),
            ("no error", 0),
            ("the first name deleted", 0),
            ("glGetError at the end", 0),
            ("sharing into a context with a reserved name", 0),
            ("glPrioritizeTextures of a negative count", GL_INVALID_VALUE),
        ]
    );
    let names =
        |at: u32, n: u32| -> Vec<u32> { (0..n).map(|i| peek(&cpu, data + at + 4 * i)).collect() };
    assert_eq!(names(NAMES, 2), [1, 3], "the lowest names not in use");
    assert_eq!(names(FOURTH, 1), [4], "the next one in the second context");
    assert_eq!(names(THIRD_NAME, 1), [1], "the third context's own group");
    assert_eq!(
        names(AGAIN, 3),
        [1, 3, 5],
        "the deleted names again, and none still reserved"
    );
    assert_eq!(
        names(RESIDENCES, 2),
        [u32::MAX; 2],
        "glAreTexturesResident leaves the residences"
    );
}

/// None of the texture object functions runs between glBegin and glEnd
/// (OpenGL 1.1, 2.6.3): each is GL_INVALID_OPERATION there, ahead of
/// its other errors, and does nothing else. glGenTextures gives and
/// reserves no name, glDeleteTextures leaves the texture and its
/// binding, glBindTexture leaves the binding, and glIsTexture and
/// glAreTexturesResident answer GL_FALSE. glBindTexture and
/// glPrioritizeTextures are compiled into a list without the error,
/// and the list has it when it runs between glBegin and glEnd; outside
/// them it binds.
#[test]
fn texture_object_functions_are_refused_between_begin_and_end() {
    const OWN: u32 = KEPT;
    const NAMES: u32 = KEPT + 4;
    const AFTER: u32 = KEPT + 8;
    const OTHER: u32 = KEPT + 12;
    const RESIDENCES: u32 = KEPT + 16;
    const PRIORITIES: u32 = KEPT + 20;
    const BINDING: u32 = KEPT + 24;
    const GL_TEXTURE_BINDING_2D: u32 = 0x8069;
    let mut d = lists_data();
    put32(&mut d, OWN, 5);
    put32(&mut d, NAMES, 0xDEAD);
    put32(&mut d, OTHER, 7);
    put32(&mut d, RESIDENCES, 0xFF);
    put(&mut d, PRIORITIES, &0.5f32.to_le_bytes());
    let mut at_result = Vec::new();
    let mut bindings = 0;
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let mut note = |c: &Calls, what: &'static str| at_result.push((what, c.next - 1));
        let begin = |a: &mut CodeAssembler| gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)]);
        let mut binding = |a: &mut CodeAssembler| {
            let at = Arg::At(BINDING + 4 * bindings);
            bindings += 1;
            gl(a, l, GET_INTEGERV, &[Arg::I(GL_TEXTURE_BINDING_2D), at])
        };
        let own = [Arg::I(1), Arg::At(OWN)];
        let other = [Arg::I(GL_TEXTURE_2D), Arg::Val(OTHER)];
        gl(a, l, BIND_TEXTURE, &[Arg::I(GL_TEXTURE_2D), Arg::Val(OWN)])?;
        // A list that binds 7 and sets its priority.
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        gl(a, l, BIND_TEXTURE, &other)?;
        let priority = [Arg::I(1), Arg::At(OTHER), Arg::At(PRIORITIES)];
        gl(a, l, PRIORITIZE_TEXTURES, &priority)?;
        gl(a, l, END_LIST, &[])?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "compiling the list");
        begin(a)?;
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(NAMES)])?;
        gl(a, l, END, &[])?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "glGenTextures");
        begin(a)?;
        gl(a, l, GEN_TEXTURES, &[Arg::I(u32::MAX), Arg::At(NAMES)])?;
        gl(a, l, END, &[])?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "glGenTextures of a negative count");
        begin(a)?;
        gl(a, l, DELETE_TEXTURES, &own)?;
        gl(a, l, END, &[])?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "glDeleteTextures");
        begin(a)?;
        gl(a, l, BIND_TEXTURE, &other)?;
        gl(a, l, END, &[])?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "glBindTexture");
        begin(a)?;
        gl(a, l, BIND_TEXTURE, &[Arg::I(0x1234), Arg::Val(OTHER)])?;
        gl(a, l, END, &[])?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "glBindTexture of a target there isn't");
        binding(a)?;
        begin(a)?;
        c.api(a, l, IS_TEXTURE, &[Arg::Val(OWN)])?;
        note(&c, "glIsTexture");
        gl(a, l, END, &[])?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "its error");
        begin(a)?;
        let resident = [Arg::I(1), Arg::At(OWN), Arg::At(RESIDENCES)];
        c.api(a, l, ARE_TEXTURES_RESIDENT, &resident)?;
        note(&c, "glAreTexturesResident");
        gl(a, l, END, &[])?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "its error");
        begin(a)?;
        gl(a, l, PRIORITIZE_TEXTURES, &priority)?;
        gl(a, l, END, &[])?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "glPrioritizeTextures");
        begin(a)?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        gl(a, l, END, &[])?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "the list between glBegin and glEnd");
        binding(a)?;
        // Outside them the same calls do their work.
        c.api(a, l, IS_TEXTURE, &[Arg::Val(OWN)])?;
        note(&c, "glIsTexture after glEnd");
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(AFTER)])?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        binding(a)?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "no error at the end");
        finish(a, l)
    });
    let mut cpu = machine("texture_begin_end", true, exe);
    run_until_done(&mut cpu, data);
    let results: Vec<(&str, u32)> = at_result
        .iter()
        .map(|&(what, i)| (what, peek(&cpu, data + RESULTS + 4 * i)))
        .collect();
    let refused = GL_INVALID_OPERATION;
    assert_eq!(
        results,
        [
            ("compiling the list", 0),
            ("glGenTextures", refused),
            ("glGenTextures of a negative count", refused),
            ("glDeleteTextures", refused),
            ("glBindTexture", refused),
            ("glBindTexture of a target there isn't", refused),
            ("glIsTexture", 0),
            ("its error", refused),
            ("glAreTexturesResident", 0),
            ("its error", refused),
            ("glPrioritizeTextures", refused),
            ("the list between glBegin and glEnd", refused),
            ("glIsTexture after glEnd", 1),
            ("no error at the end", 0),
        ]
    );
    let word = |at: u32| peek(&cpu, data + at);
    assert_eq!(word(NAMES), 0xDEAD, "glGenTextures wrote no name");
    // Name 1 wasn't reserved in glBegin, so it is the lowest free one.
    assert_eq!(word(AFTER), 1, "the name glGenTextures gives after");
    let bound: Vec<u32> = (0..3).map(|i| word(BINDING + 4 * i)).collect();
    assert_eq!(bound, [5, 5, 7], "the binding");
    assert_eq!(word(RESIDENCES), 0xFF, "glAreTexturesResident wrote nothing");
}

/// glPopAttrib(GL_TEXTURE_BIT) binds the pushed names again as
/// glBindTexture does, as Mesa and SGI's sample implementation do: a
/// texture deleted since the push comes back as a new texture under
/// its name, so the name is bound to a texture and glGenTextures
/// doesn't give it out again.
#[test]
fn pop_attrib_makes_a_texture_of_a_name_deleted_since_the_push() {
    const NAME: u32 = KEPT;
    const GEN: u32 = KEPT + 4;
    const BINDING: u32 = KEPT + 8;
    const GL_TEXTURE_BIT: u32 = 0x4_0000;
    const GL_TEXTURE_BINDING_2D: u32 = 0x8069;
    let mut d = lists_data();
    put32(&mut d, NAME, 1);
    let mut at_result = Vec::new();
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let mut note = |c: &Calls, what: &'static str| at_result.push((what, c.next - 1));
        let binding = |a: &mut CodeAssembler, i: u32| {
            let at = [Arg::I(GL_TEXTURE_BINDING_2D), Arg::At(BINDING + 4 * i)];
            gl(a, l, GET_INTEGERV, &at)
        };
        gl(a, l, BIND_TEXTURE, &[Arg::I(GL_TEXTURE_2D), Arg::Val(NAME)])?;
        gl(a, l, PUSH_ATTRIB, &[Arg::I(GL_TEXTURE_BIT)])?;
        gl(a, l, DELETE_TEXTURES, &[Arg::I(1), Arg::At(NAME)])?;
        c.api(a, l, IS_TEXTURE, &[Arg::Val(NAME)])?;
        note(&c, "the name deleted");
        binding(a, 0)?;
        gl(a, l, POP_ATTRIB, &[])?;
        binding(a, 1)?;
        c.api(a, l, IS_TEXTURE, &[Arg::Val(NAME)])?;
        note(&c, "the name after the pop");
        gl(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(GEN)])?;
        c.api(a, l, GET_ERROR, &[])?;
        note(&c, "glGetError at the end");
        finish(a, l)
    });
    let mut cpu = machine("texture_pop_deleted", true, exe);
    run_until_done(&mut cpu, data);
    let results: Vec<(&str, u32)> = at_result
        .iter()
        .map(|&(what, i)| (what, peek(&cpu, data + RESULTS + 4 * i)))
        .collect();
    assert_eq!(
        results,
        [
            ("the name deleted", 0),
            ("the name after the pop", 1),
            ("glGetError at the end", 0),
        ]
    );
    let word = |at: u32| peek(&cpu, data + at);
    let bound = [word(BINDING), word(BINDING + 4)];
    assert_eq!(bound, [0, 1], "the binding after the delete and the pop");
    assert_eq!(word(GEN), 2, "glGenTextures passes over the popped name");
}

/// Between glBegin and glEnd OpenGL 1.1 allows only the functions that
/// give vertices and their values, glMaterial, glEvalCoord and
/// glEvalPoint, glCallList and glCallLists, glArrayElement and glEnd
/// (2.6.3). Each other one is GL_INVALID_OPERATION there and does
/// nothing else: here the state (glEnable, glDepthFunc), the matrices
/// (glMatrixMode, glTranslatef), a texture's image and environment
/// (glTexImage2D, glTexEnvi), the pixel store and glReadPixels, a draw
/// of the arrays, and the queries: glGetIntegerv and
/// glGetTexLevelParameteriv write nothing, and glGetError gives 0 and
/// records its own error.
#[test]
fn functions_other_than_the_vertices_are_refused_between_begin_and_end() {
    const GL_GREATER: u32 = 0x0204;
    const GL_DEPTH_FUNC: u32 = 0x0B74;
    const GL_MATRIX_MODE: u32 = 0x0BA0;
    const GL_UNPACK_ALIGNMENT: u32 = 0x0CF5;
    const GL_TEXTURE_WIDTH: u32 = 0x1000;
    // What the queries inside write, what those after them read, and
    // the modelview matrix.
    const INSIDE: u32 = KEPT;
    const AFTER: u32 = KEPT + 0x10;
    const MATRIX: u32 = KEPT + 0x20;
    let mut d = lists_data();
    for i in 0..3 {
        put32(&mut d, INSIDE + 4 * i, 0xDEAD);
    }
    let mut at_result = Vec::new();
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let mut refused = |a: &mut CodeAssembler,
                           c: &mut Calls,
                           what: &'static str,
                           index: usize,
                           args: &[Arg]|
         -> Result<(), IcedError> {
            gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
            gl(a, l, index, args)?;
            gl(a, l, END, &[])?;
            c.api(a, l, GET_ERROR, &[])?;
            at_result.push((what, c.next - 1));
            Ok(())
        };
        let c = &mut c;
        refused(a, c, "glEnable", ENABLE, &[Arg::I(GL_DEPTH_TEST)])?;
        refused(a, c, "glDepthFunc", DEPTH_FUNC, &[Arg::I(GL_GREATER)])?;
        let projection = [Arg::I(GL_PROJECTION)];
        refused(a, c, "glMatrixMode", MATRIX_MODE, &projection)?;
        let by = [Arg::F(1.0), Arg::F(2.0), Arg::F(3.0)];
        refused(a, c, "glTranslatef", TRANSLATEF, &by)?;
        let image = [
            Arg::I(GL_TEXTURE_2D),
            Arg::I(0),
            Arg::I(GL_RGBA),
            Arg::I(2),
            Arg::I(2),
            Arg::I(0),
            Arg::I(GL_RGBA),
            Arg::I(GL_UNSIGNED_BYTE),
            Arg::At(TEXELS),
        ];
        refused(a, c, "glTexImage2D", TEX_IMAGE_2D, &image)?;
        let env = [GL_TEXTURE_ENV, GL_TEXTURE_ENV_MODE, GL_REPLACE].map(Arg::I);
        refused(a, c, "glTexEnvi", TEX_ENVI, &env)?;
        let store = [Arg::I(GL_UNPACK_ALIGNMENT), Arg::I(1)];
        refused(a, c, "glPixelStorei", PIXEL_STOREI, &store)?;
        let mut read = [0, 0, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE].map(Arg::I).to_vec();
        read.push(Arg::At(INSIDE));
        refused(a, c, "glReadPixels", READ_PIXELS, &read)?;
        let depth_func = [Arg::I(GL_DEPTH_FUNC), Arg::At(INSIDE + 4)];
        refused(a, c, "glGetIntegerv", GET_INTEGERV, &depth_func)?;
        let width = [GL_TEXTURE_2D, 0, GL_TEXTURE_WIDTH].map(Arg::I);
        let mut level = width.to_vec();
        level.push(Arg::At(INSIDE + 8));
        let what = "glGetTexLevelParameteriv";
        refused(a, c, what, GET_TEX_LEVEL_PARAMETERIV, &level)?;
        let arrays = [GL_TRIANGLES, 0, 3].map(Arg::I);
        refused(a, c, "glDrawArrays", DRAW_ARRAYS, &arrays)?;
        gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        c.api(a, l, GET_ERROR, &[])?;
        at_result.push(("glGetError", c.next - 1));
        gl(a, l, END, &[])?;
        c.api(a, l, GET_ERROR, &[])?;
        at_result.push(("its own error", c.next - 1));
        // After glEnd the state is as it was.
        c.api(a, l, IS_ENABLED, &[Arg::I(GL_DEPTH_TEST)])?;
        at_result.push(("the depth test", c.next - 1));
        let after = [GL_DEPTH_FUNC, GL_MATRIX_MODE, GL_UNPACK_ALIGNMENT];
        for (i, p) in after.into_iter().enumerate() {
            let at = Arg::At(AFTER + 4 * i as u32);
            gl(a, l, GET_INTEGERV, &[Arg::I(p), at])?;
        }
        let modelview = [Arg::I(GL_MODELVIEW_MATRIX), Arg::At(MATRIX)];
        gl(a, l, GET_FLOATV, &modelview)?;
        let mut level = width.to_vec();
        level.push(Arg::At(AFTER + 12));
        gl(a, l, GET_TEX_LEVEL_PARAMETERIV, &level)?;
        c.api(a, l, GET_ERROR, &[])?;
        at_result.push(("no error at the end", c.next - 1));
        finish(a, l)
    });
    let mut cpu = machine("begin_end_refused", true, exe);
    run_until_done(&mut cpu, data);
    let results: Vec<(&str, u32)> = at_result
        .iter()
        .map(|&(what, i)| (what, peek(&cpu, data + RESULTS + 4 * i)))
        .collect();
    let refused = GL_INVALID_OPERATION;
    assert_eq!(
        results,
        [
            ("glEnable", refused),
            ("glDepthFunc", refused),
            ("glMatrixMode", refused),
            ("glTranslatef", refused),
            ("glTexImage2D", refused),
            ("glTexEnvi", refused),
            ("glPixelStorei", refused),
            ("glReadPixels", refused),
            ("glGetIntegerv", refused),
            ("glGetTexLevelParameteriv", refused),
            ("glDrawArrays", refused),
            ("glGetError", 0),
            ("its own error", refused),
            ("the depth test", 0),
            ("no error at the end", 0),
        ]
    );
    let words =
        |at: u32, n: u32| -> Vec<u32> { (0..n).map(|i| peek(&cpu, data + at + 4 * i)).collect() };
    assert_eq!(words(INSIDE, 3), [0xDEAD; 3], "the queries wrote nothing");
    assert_eq!(
        words(AFTER, 4),
        [GL_LESS, GL_MODELVIEW, 4, 0],
        "the depth function, the matrix mode, the unpack alignment and the texture's width"
    );
    let translation = floats(&cpu, data, MATRIX + 48);
    assert_eq!(translation, [0.0, 0.0, 0.0, 1.0], "the modelview matrix");
}

/// The functions OpenGL allows between glBegin and glEnd run there:
/// glColor, glTexCoord, glMaterial, glVertex, glArrayElement, and a
/// list of glColor, glNormal and glVertex that glCallList runs. The
/// flat triangle has the color of its third vertex, the list's, and
/// there is no error.
#[test]
fn the_vertex_functions_and_a_list_of_them_run_between_begin_and_end() {
    const GL_CURRENT_COLOR: u32 = 0x0B00;
    const GL_CURRENT_NORMAL: u32 = 0x0B02;
    const GL_CURRENT_TEXTURE_COORDS: u32 = 0x0B03;
    const DIFFUSE: u32 = KEPT;
    const CURRENT: u32 = KEPT + 0x10;
    const MATERIAL: u32 = KEPT + 0x40;
    let mut d = lists_data();
    put_f32s(&mut d, DIFFUSE, &[0.25, 0.5, 0.75, 1.0]);
    put_f32s(&mut d, VERTICES, &[3.0, -1.0]);
    let mut at_error = 0;
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        gl(a, l, COLOR3F, &GREEN.map(Arg::F))?;
        let up = [Arg::F(0.0), Arg::F(1.0), Arg::F(0.0)];
        gl(a, l, NORMAL3F, &up)?;
        gl(a, l, VERTEX2F, &[Arg::F(-1.0), Arg::F(3.0)])?;
        gl(a, l, END_LIST, &[])?;
        let pointer = [Arg::I(2), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(VERTICES)];
        gl(a, l, VERTEX_POINTER, &pointer)?;
        gl(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_VERTEX_ARRAY)])?;
        clear_blue(a, l)?;
        gl(a, l, SHADE_MODEL, &[Arg::I(GL_FLAT)])?;
        gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        gl(a, l, COLOR3F, &RED.map(Arg::F))?;
        gl(a, l, TEX_COORD2F, &[Arg::F(0.5), Arg::F(0.25)])?;
        let diffuse = [Arg::I(GL_FRONT), Arg::I(GL_DIFFUSE), Arg::At(DIFFUSE)];
        gl(a, l, MATERIALFV, &diffuse)?;
        gl(a, l, VERTEX2F, &[Arg::F(-1.0), Arg::F(-1.0)])?;
        gl(a, l, ARRAY_ELEMENT, &[Arg::I(0)])?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        gl(a, l, END, &[])?;
        c.api(a, l, GET_ERROR, &[])?;
        at_error = c.next - 1;
        let current = [
            GL_CURRENT_COLOR,
            GL_CURRENT_NORMAL,
            GL_CURRENT_TEXTURE_COORDS,
        ];
        for (i, p) in current.into_iter().enumerate() {
            let at = Arg::At(CURRENT + 16 * i as u32);
            gl(a, l, GET_FLOATV, &[Arg::I(p), at])?;
        }
        let material = [Arg::I(GL_FRONT), Arg::I(GL_DIFFUSE), Arg::At(MATERIAL)];
        gl(a, l, GET_MATERIALFV, &material)?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine("begin_end_allowed", true, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * at_error), 0, "glGetError");
    assert_eq!(pixel(&cpu, data, 32, 32), [0, 255, 0], "the triangle");
    let color = floats(&cpu, data, CURRENT);
    assert_eq!(color, [0.0, 1.0, 0.0, 1.0], "the current color");
    let normal = floats(&cpu, data, CURRENT + 16);
    assert_eq!(normal[..3], [0.0, 1.0, 0.0], "the current normal");
    let tex = floats(&cpu, data, CURRENT + 32);
    assert_eq!(tex, [0.5, 0.25, 0.0, 1.0], "the texture coordinates");
    let material = floats(&cpu, data, MATERIAL);
    assert_eq!(material, [0.25, 0.5, 0.75, 1.0], "the diffuse material");
}

/// glDrawArrays and glDrawElements compiled between a list's glBegin
/// and its glEnd are recorded as they are, and have the error when
/// the list runs, as the program's own calls there do.
#[test]
fn a_list_draw_of_the_arrays_between_begin_and_end_is_refused() {
    let mut d = lists_data();
    put_f32s(&mut d, VERTICES, &[-1.0, -1.0, 3.0, -1.0, -1.0, 3.0]);
    put(&mut d, INDICES, &[0, 1, 2]);
    let mut at_result = Vec::new();
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let pointer = [Arg::I(2), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(VERTICES)];
        gl(a, l, VERTEX_POINTER, &pointer)?;
        gl(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_VERTEX_ARRAY)])?;
        let indices = [GL_TRIANGLES, 3, GL_UNSIGNED_BYTE].map(Arg::I);
        let mut indices = indices.to_vec();
        indices.push(Arg::At(INDICES));
        let draws = [
            (DRAW_ARRAYS, [GL_TRIANGLES, 0, 3].map(Arg::I).to_vec()),
            (DRAW_ELEMENTS, indices),
        ];
        for (list, (index, args)) in draws.iter().enumerate() {
            gl(a, l, NEW_LIST, &[Arg::I(list as u32 + 1), Arg::I(GL_COMPILE)])?;
            gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
            gl(a, l, *index, args)?;
            gl(a, l, END, &[])?;
            gl(a, l, END_LIST, &[])?;
        }
        c.api(a, l, GET_ERROR, &[])?;
        at_result.push(("compiling", c.next - 1));
        for (list, what) in [(1, "glDrawArrays"), (2, "glDrawElements")] {
            gl(a, l, CALL_LIST, &[Arg::I(list)])?;
            c.api(a, l, GET_ERROR, &[])?;
            at_result.push((what, c.next - 1));
        }
        finish(a, l)
    });
    let mut cpu = machine("list_draw_begin_end", true, exe);
    run_until_done(&mut cpu, data);
    let results: Vec<(&str, u32)> = at_result
        .iter()
        .map(|&(what, i)| (what, peek(&cpu, data + RESULTS + 4 * i)))
        .collect();
    let refused = GL_INVALID_OPERATION;
    assert_eq!(
        results,
        [
            ("compiling", 0),
            ("glDrawArrays", refused),
            ("glDrawElements", refused),
        ]
    );
}

// The raster position, glBitmap, glCopyPixels and wglUseFontBitmaps.

const GL_CURRENT_BIT: u32 = 0x1;
const GL_CURRENT_RASTER_COLOR: u32 = 0x0B04;
const GL_CURRENT_RASTER_TEXTURE_COORDS: u32 = 0x0B06;
const GL_CURRENT_RASTER_POSITION: u32 = 0x0B07;
const GL_CURRENT_RASTER_POSITION_VALID: u32 = 0x0B08;
const GL_CURRENT_RASTER_DISTANCE: u32 = 0x0B09;
const GL_COLOR: u32 = 0x1800;
const GL_STENCIL: u32 = 0x1802;
const YELLOW: [f32; 3] = [1.0, 1.0, 0.0];

/// glRasterPos puts its point through the modelview and projection
/// matrices and the viewport (OpenGL 1.1, section 2.12), and keeps the
/// current color and texture coordinates and the distance from the
/// eye, which glGet gives back. A point outside the view volume makes
/// the position invalid; glPushAttrib's current group keeps the
/// position, and a display list replays glRasterPos.
#[test]
fn the_raster_position_is_a_transformed_point() {
    const POSITION: u32 = KEPT;
    const VALID: u32 = KEPT + 0x10;
    const COLOR: u32 = KEPT + 0x20;
    const DISTANCE: u32 = KEPT + 0x30;
    const TEX: u32 = KEPT + 0x40;
    const INVALID: u32 = KEPT + 0x50;
    const POPPED: u32 = KEPT + 0x54;
    const POPPED_AT: u32 = KEPT + 0x60;
    const LISTED: u32 = KEPT + 0x70;
    const LISTED_VALID: u32 = KEPT + 0x80;
    let mut error_at = 0;
    let (exe, data) = program(&lists_data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let get_floats = |a: &mut CodeAssembler, p: u32, to: u32| {
            gl(a, l, GET_FLOATV, &[Arg::I(p), Arg::At(to)])
        };
        let get_valid = |a: &mut CodeAssembler, to: u32| {
            let p = GL_CURRENT_RASTER_POSITION_VALID;
            gl(a, l, GET_INTEGERV, &[Arg::I(p), Arg::At(to)])
        };
        gl(a, l, COLOR3F, &RED.map(Arg::F))?;
        gl(a, l, TEX_COORD2F, &[Arg::F(0.5), Arg::F(0.25)])?;
        gl(a, l, TRANSLATEF, &[Arg::F(0.25), Arg::F(0.0), Arg::F(0.0)])?;
        let point = [Arg::F(0.5), Arg::F(-0.5), Arg::F(0.5)];
        gl(a, l, RASTER_POS3F, &point)?;
        // What glRasterPos took stays: a later color isn't the raster's.
        gl(a, l, COLOR3F, &GREEN.map(Arg::F))?;
        get_floats(a, GL_CURRENT_RASTER_POSITION, POSITION)?;
        get_valid(a, VALID)?;
        get_floats(a, GL_CURRENT_RASTER_COLOR, COLOR)?;
        get_floats(a, GL_CURRENT_RASTER_DISTANCE, DISTANCE)?;
        get_floats(a, GL_CURRENT_RASTER_TEXTURE_COORDS, TEX)?;
        gl(a, l, PUSH_ATTRIB, &[Arg::I(GL_CURRENT_BIT)])?;
        gl(a, l, RASTER_POS3F, &[Arg::F(2.0), Arg::F(0.0), Arg::F(0.0)])?;
        get_valid(a, INVALID)?;
        gl(a, l, POP_ATTRIB, &[])?;
        get_valid(a, POPPED)?;
        get_floats(a, GL_CURRENT_RASTER_POSITION, POPPED_AT)?;
        gl(a, l, LOAD_IDENTITY, &[])?;
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        gl(a, l, RASTER_POS2I, &[Arg::I(0), Arg::I(0)])?;
        gl(a, l, END_LIST, &[])?;
        gl(
            a,
            l,
            RASTER_POS3F,
            &[Arg::F(0.0), Arg::F(0.0), Arg::F(-3.0)],
        )?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        get_floats(a, GL_CURRENT_RASTER_POSITION, LISTED)?;
        get_valid(a, LISTED_VALID)?;
        c.api(a, l, GET_ERROR, &[])?;
        error_at = c.next - 1;
        finish(a, l)
    });
    let mut cpu = machine("raster_position", true, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
    // (0.75, -0.5, 0.5) in the 64x64 viewport, depth from 0 to 1.
    assert_eq!(floats(&cpu, data, POSITION), [56.0, 16.0, 0.75, 1.0]);
    assert_eq!(peek(&cpu, data + VALID), 1);
    assert_eq!(floats(&cpu, data, COLOR), [1.0, 0.0, 0.0, 1.0]);
    let distance = floats(&cpu, data, DISTANCE)[0];
    assert!((distance - 1.0625f32.sqrt()).abs() < 1e-5, "{distance}");
    assert_eq!(floats(&cpu, data, TEX), [0.5, 0.25, 0.0, 1.0]);
    assert_eq!(peek(&cpu, data + INVALID), 0);
    assert_eq!(peek(&cpu, data + POPPED), 1);
    assert_eq!(floats(&cpu, data, POPPED_AT), [56.0, 16.0, 0.75, 1.0]);
    assert_eq!(floats(&cpu, data, LISTED), [32.0, 32.0, 0.5, 1.0]);
    assert_eq!(peek(&cpu, data + LISTED_VALID), 1);
}

/// glRasterPos's point is a vertex to the clip planes and to texture
/// coordinate generation as well (section 2.12): a point inside the
/// view volume but outside a clip plane that is on makes the position
/// invalid, and the raster position's texture coordinates are the ones
/// glTexGen gives the point.
#[test]
fn the_raster_position_takes_clip_planes_and_texgen() {
    const CLIP: u32 = LIST_DATA;
    const S_PLANE: u32 = LIST_DATA + 0x40;
    const KEPT_VALID: u32 = KEPT;
    const CUT_VALID: u32 = KEPT + 4;
    const TEX: u32 = KEPT + 0x10;
    let mut d = lists_data();
    for (i, v) in [1.0f64, 0.0, 0.0, 0.0].iter().enumerate() {
        put(&mut d, CLIP + 8 * i as u32, &v.to_le_bytes());
    }
    for (i, v) in [2.0f32, 0.0, 0.0, 0.5].iter().enumerate() {
        put(&mut d, S_PLANE + 4 * i as u32, &v.to_le_bytes());
    }
    let mut error_at = 0;
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let valid = |a: &mut CodeAssembler, to: u32| {
            let p = GL_CURRENT_RASTER_POSITION_VALID;
            gl(a, l, GET_INTEGERV, &[Arg::I(p), Arg::At(to)])
        };
        // Keeps eye x >= 0. The modelview matrix then moves the points
        // by -1, so that x 0.5 is on the kept side of the plane in object
        // coordinates and on the cut side in eye coordinates, where the
        // plane is.
        let plane0 = Arg::I(GL_CLIP_PLANE0);
        gl(a, l, CLIP_PLANE, &[plane0, Arg::At(CLIP)])?;
        gl(a, l, ENABLE, &[plane0])?;
        gl(a, l, TRANSLATEF, &[Arg::F(-1.0), Arg::F(0.0), Arg::F(0.0)])?;
        gl(a, l, RASTER_POS3F, &[Arg::F(1.5), Arg::F(0.0), Arg::F(0.0)])?;
        valid(a, KEPT_VALID)?;
        gl(a, l, RASTER_POS3F, &[Arg::F(0.5), Arg::F(0.0), Arg::F(0.0)])?;
        valid(a, CUT_VALID)?;
        gl(a, l, DISABLE, &[plane0])?;
        // s = 2x + 1/2.
        let mode = [GL_S, GL_TEXTURE_GEN_MODE, GL_OBJECT_LINEAR].map(Arg::I);
        gl(a, l, TEX_GENI, &mode)?;
        let plane = [Arg::I(GL_S), Arg::I(GL_OBJECT_PLANE), Arg::At(S_PLANE)];
        gl(a, l, TEX_GENFV, &plane)?;
        gl(a, l, ENABLE, &[Arg::I(GL_TEXTURE_GEN_S)])?;
        gl(a, l, TEX_COORD2F, &[Arg::F(0.0), Arg::F(0.25)])?;
        gl(
            a,
            l,
            RASTER_POS3F,
            &[Arg::F(0.25), Arg::F(0.0), Arg::F(0.0)],
        )?;
        gl(
            a,
            l,
            GET_FLOATV,
            &[Arg::I(GL_CURRENT_RASTER_TEXTURE_COORDS), Arg::At(TEX)],
        )?;
        c.api(a, l, GET_ERROR, &[])?;
        error_at = c.next - 1;
        finish(a, l)
    });
    let mut cpu = machine("raster_clip_texgen", true, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
    assert_eq!(peek(&cpu, data + KEPT_VALID), 1, "inside the plane");
    assert_eq!(peek(&cpu, data + CUT_VALID), 0, "outside the plane");
    assert_eq!(floats(&cpu, data, TEX), [1.0, 0.25, 0.0, 1.0]);
}

#[test]
fn a_bitmap_draws_at_the_raster_position() {
    bitmap_draws(Draws::Voodoo3);
}

#[test]
fn a_bitmap_on_a_toadforce_draws_at_the_raster_position() {
    bitmap_draws(Draws::ToadForce);
}

/// glBitmap (section 3.6.4) draws the raster color at each lit bit, the
/// lower left corner at the raster position less the origin, and moves
/// the position by (xmove, ymove). Its fragments go through the depth
/// test. With the raster position invalid it draws nothing.
fn bitmap_draws(card: Draws) {
    const BITS: u32 = LIST_DATA;
    const MOVED: u32 = KEPT;
    // Window coordinates as the identity matrices give them in the 64x64
    // viewport: x = (ox + 1) * 32.
    let object = |w: f32| w / 32.0 - 1.0;
    let mut d = lists_data();
    // Two rows of 8 bits, each in 4 bytes (the unpack alignment), the
    // bottom one first.
    put(&mut d, BITS, &[0b1010_0000, 0, 0, 0, 0b1111_0000]);
    let mut error_at = 0;
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let bitmap = |a: &mut CodeAssembler, orig: [f32; 2], step: f32| {
            let [x, y] = orig.map(Arg::F);
            let args = [Arg::I(8), Arg::I(2), x, y, Arg::F(step), Arg::F(0.0)];
            gl(a, l, BITMAP, &[&args[..], &[Arg::At(BITS)]].concat())
        };
        let raster_at = |a: &mut CodeAssembler, x: f32, y: f32| {
            gl(a, l, COLOR3F, &YELLOW.map(Arg::F))?;
            gl(
                a,
                l,
                RASTER_POS3F,
                &[Arg::F(object(x)), Arg::F(object(y)), Arg::F(0.0)],
            )?;
            gl(a, l, COLOR3F, &GREEN.map(Arg::F))
        };
        clear_blue(a, l)?;
        raster_at(a, 10.0, 20.0)?;
        bitmap(a, [0.0, 0.0], 12.0)?;
        bitmap(a, [0.0, 0.0], 12.0)?;
        // At (34, 20), from an origin of (2, 1).
        bitmap(a, [2.0, 1.0], 0.0)?;
        gl(
            a,
            l,
            GET_FLOATV,
            &[Arg::I(GL_CURRENT_RASTER_POSITION), Arg::At(MOVED)],
        )?;
        // A red quad nearer than the raster position's depth of 1/2 on
        // the window's right quarter hides what is drawn behind it.
        gl(a, l, ENABLE, &[Arg::I(GL_DEPTH_TEST)])?;
        gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
        gl(a, l, COLOR3F, &RED.map(Arg::F))?;
        for [x, y] in corners([0.25, -1.0, 1.0, 1.0]) {
            gl(a, l, VERTEX3F, &[Arg::F(x), Arg::F(y), Arg::F(-0.5)])?;
        }
        gl(a, l, END, &[])?;
        raster_at(a, 44.0, 40.0)?;
        bitmap(a, [0.0, 0.0], 0.0)?;
        raster_at(a, 8.0, 40.0)?;
        bitmap(a, [0.0, 0.0], 0.0)?;
        gl(a, l, DISABLE, &[Arg::I(GL_DEPTH_TEST)])?;
        // A move far past the window keeps the position valid, and the
        // next bitmap, its pixels' columns past what an i32 holds, is
        // all off the window.
        raster_at(a, 8.0, 40.0)?;
        bitmap(a, [0.0, 0.0], 3e9)?;
        bitmap(a, [0.0, 0.0], 0.0)?;
        // Outside the view volume: nothing is drawn.
        gl(a, l, RASTER_POS3F, &[Arg::F(2.0), Arg::F(0.0), Arg::F(0.0)])?;
        bitmap(a, [-20.0, 0.0], 0.0)?;
        read_into(a, l, PIXELS)?;
        c.api(a, l, GET_ERROR, &[])?;
        error_at = c.next - 1;
        finish(a, l)
    });
    let mut cpu = machine_on("bitmap", card, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
    card_drew(&cpu, card);
    let s = shot(&cpu, data, PIXELS);
    const Y: [u8; 3] = [255, 255, 0];
    const B: [u8; 3] = [0, 0, 255];
    // The bottom row is 1010, the top one 1111, in yellow.
    for left in [10, 22] {
        let row0: Vec<[u8; 3]> = (left..left + 5).map(|x| at(&s, x, 20)).collect();
        let row1: Vec<[u8; 3]> = (left..left + 5).map(|x| at(&s, x, 21)).collect();
        assert_eq!(row0, [Y, B, Y, B, B], "at {left}");
        assert_eq!(row1, [Y, Y, Y, Y, B], "at {left}");
        assert_eq!(at(&s, left, 22), B);
    }
    assert_eq!(at(&s, 32, 19), Y);
    assert_eq!(at(&s, 33, 19), B);
    assert_eq!(at(&s, 35, 20), Y);
    assert_eq!(at(&s, 32, 18), B);
    assert_eq!(floats(&cpu, data, MOVED), [34.0, 20.0, 0.5, 1.0]);
    // Behind the quad, and in front of the clear depth.
    assert_eq!(at(&s, 44, 40), [255, 0, 0]);
    assert_eq!(at(&s, 8, 40), Y);
    assert_eq!(at(&s, 9, 40), B);
    // The invalid position drew nothing on the window's left.
    assert!((0..64).all(|y| at(&s, 0, y) == B));
}

#[test]
fn glcopypixels_draws_a_rectangle_again_at_the_raster_position() {
    copy_pixels_draws(Draws::Voodoo3);
}

#[test]
fn glcopypixels_on_a_toadforce_draws_a_rectangle_again() {
    copy_pixels_draws(Draws::ToadForce);
}

/// glCopyPixels (section 4.3.3) of GL_COLOR draws the rectangle's
/// pixels with the lower left at the raster position. GL_STENCIL is
/// GL_INVALID_OPERATION without a stencil buffer, a negative width
/// GL_INVALID_VALUE.
fn copy_pixels_draws(card: Draws) {
    let mut errors = Vec::new();
    let (exe, data) = program(&lists_data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        clear_blue(a, l)?;
        // Red at 0 to 16 across, green at 16 to 24, 16 high.
        quad(a, l, RED, [-1.0, -1.0, -0.5, -0.5])?;
        quad(a, l, GREEN, [-0.5, -1.0, -0.25, -0.5])?;
        gl(a, l, RASTER_POS3F, &[Arg::F(0.0), Arg::F(0.0), Arg::F(0.0)])?;
        let copy = |w: u32, kind: u32| [Arg::I(0), Arg::I(0), Arg::I(w), Arg::I(16), Arg::I(kind)];
        gl(a, l, COPY_PIXELS, &copy(24, GL_COLOR))?;
        error(a, l, &mut c, &mut errors)?;
        gl(a, l, COPY_PIXELS, &copy(24, GL_STENCIL))?;
        error(a, l, &mut c, &mut errors)?;
        gl(a, l, COPY_PIXELS, &copy(u32::MAX, GL_COLOR))?;
        error(a, l, &mut c, &mut errors)?;
        read_into(a, l, PIXELS)?;
        finish(a, l)
    });
    let mut cpu = machine_on("copy_pixels", card, exe);
    run_until_done(&mut cpu, data);
    let errors: Vec<u32> = errors
        .iter()
        .map(|&i| peek(&cpu, data + RESULTS + 4 * i))
        .collect();
    assert_eq!(errors, [0, GL_INVALID_OPERATION, GL_INVALID_VALUE]);
    card_drew(&cpu, card);
    let s = shot(&cpu, data, PIXELS);
    const R: [u8; 3] = [255, 0, 0];
    const G: [u8; 3] = [0, 255, 0];
    const B: [u8; 3] = [0, 0, 255];
    for (x, y, want) in [
        (32, 32, R),
        (47, 47, R),
        (48, 32, G),
        (55, 47, G),
        (56, 40, B),
        (40, 48, B),
        (31, 40, B),
        (40, 31, B),
        // The source stays.
        (0, 0, R),
        (20, 8, G),
    ] {
        assert_eq!(at(&s, x, y), want, "at ({x}, {y})");
    }
}

#[test]
fn font_bitmaps_draw_the_text_textout_draws() {
    font_bitmaps_draw(Draws::Voodoo3);
}

#[test]
fn font_bitmaps_on_a_toadforce_draw_the_text_textout_draws() {
    font_bitmaps_draw(Draws::ToadForce);
}

/// wglUseFontBitmaps makes a list of each glyph of the DC's font, and
/// glCallLists of a string's characters draws it at the raster
/// position, each glyph moving the position on: the same pixels as
/// GDI's TextOut of the string with the same font, in a DIB section,
/// with the raster position on the baseline where TextOut's top left
/// puts it.
fn font_bitmaps_draw(card: Draws) {
    const TEXT: u32 = LIST_DATA;
    const BMI: u32 = LIST_DATA + 0x100;
    const TM: u32 = LIST_DATA + 0x180;
    const MEMORY_DC: u32 = KEPT;
    const BITS: u32 = KEPT + 4;
    const STRING: &[u8] = b"Hg!";
    let mut d = lists_data();
    put(&mut d, TEXT, STRING);
    // BITMAPINFOHEADER: 64 by 64 from the top, 32 bits.
    put32(&mut d, BMI, 40);
    put32(&mut d, BMI + 4, 64);
    put32(&mut d, BMI + 8, (-64i32) as u32);
    put(&mut d, BMI + 12, &[1, 0, 32, 0]);
    let mut results = (0, 0);
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, CREATE_COMPATIBLE_DC, &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(MEMORY_DC)), eax)?;
        let dib = [
            Arg::Val(MEMORY_DC),
            Arg::At(BMI),
            Arg::I(0),
            Arg::At(BITS),
            Arg::I(0),
            Arg::I(0),
        ];
        c.api(a, l, CREATE_DIB_SECTION, &dib)?;
        a.push(eax)?;
        a.push(dword_ptr(l.at(MEMORY_DC)))?;
        a.call(dword_ptr(l.iat[SELECT_OBJECT] as u64))?;
        gl(a, l, SET_BK_MODE, &[Arg::Val(MEMORY_DC), Arg::I(1)])?;
        gl(
            a,
            l,
            SET_TEXT_COLOR,
            &[Arg::Val(MEMORY_DC), Arg::I(0xFF_FFFF)],
        )?;
        let text = [
            Arg::Val(MEMORY_DC),
            Arg::I(4),
            Arg::I(20),
            Arg::At(TEXT),
            Arg::I(3),
        ];
        gl(a, l, TEXT_OUT, &text)?;
        gl(a, l, GET_TEXT_METRICS, &[Arg::Val(HDC), Arg::At(TM)])?;
        gl(a, l, MATRIX_MODE, &[Arg::I(GL_PROJECTION)])?;
        let window = [0.0, 64.0, 0.0, 64.0, -1.0, 1.0].map(Arg::D);
        gl(a, l, ORTHO, &window)?;
        gl(a, l, MATRIX_MODE, &[Arg::I(GL_MODELVIEW)])?;
        let black = [Arg::F(0.0), Arg::F(0.0), Arg::F(0.0), Arg::F(1.0)];
        gl(a, l, CLEAR_COLOR, &black)?;
        gl(a, l, CLEAR, &[Arg::I(GL_COLOR_BUFFER_BIT)])?;
        let lists = [Arg::Val(HDC), Arg::I(0), Arg::I(256), Arg::I(1000)];
        c.api(a, l, WGL_USE_FONT_BITMAPS, &lists)?;
        results.0 = c.next - 1;
        gl(a, l, LIST_BASE, &[Arg::I(1000)])?;
        gl(a, l, COLOR3F, &[Arg::F(1.0), Arg::F(1.0), Arg::F(1.0)])?;
        // TextOut's top is row 20 from the top: the baseline is the
        // ascent below it, 64 - 20 - ascent from the bottom.
        a.mov(eax, 44)?;
        a.sub(eax, dword_ptr(l.at(TM + 4)))?;
        a.push(eax)?;
        a.push(4)?;
        a.call(dword_ptr(l.iat[RASTER_POS2I] as u64))?;
        gl(
            a,
            l,
            CALL_LISTS,
            &[Arg::I(3), Arg::I(GL_UNSIGNED_BYTE), Arg::At(TEXT)],
        )?;
        read_into(a, l, PIXELS)?;
        c.api(a, l, GET_ERROR, &[])?;
        results.1 = c.next - 1;
        finish(a, l)
    });
    let mut cpu = machine_on("font_bitmaps", card, exe);
    run_until_done(&mut cpu, data);
    assert_eq!(
        peek(&cpu, data + RESULTS + 4 * results.0),
        1,
        "wglUseFontBitmapsA"
    );
    assert_eq!(peek(&cpu, data + RESULTS + 4 * results.1), 0, "glGetError");
    card_drew(&cpu, card);
    let s = shot(&cpu, data, PIXELS);
    let bits = peek(&cpu, data + BITS);
    assert_ne!(bits, 0, "the DIB section's bits");
    let mut lit = 0;
    for y in 0..64 {
        for x in 0..64 {
            let gdi = peek(&cpu, bits + 4 * (64 * (63 - y) + x) as u32) & 0xFF_FFFF != 0;
            let gl = at(&s, x, y) != [0, 0, 0];
            assert_eq!(gl, gdi, "at ({x}, {y}) from the bottom");
            lit += gl as u32;
        }
    }
    assert!(lit > 20, "{lit} pixels");
}

// Texture coordinate generation and the user's clip planes.

const GL_S: u32 = 0x2000;
const GL_T: u32 = 0x2001;
const GL_TEXTURE_GEN_MODE: u32 = 0x2500;
const GL_OBJECT_PLANE: u32 = 0x2501;
const GL_EYE_PLANE: u32 = 0x2502;
const GL_OBJECT_LINEAR: u32 = 0x2401;
const GL_SPHERE_MAP: u32 = 0x2402;
const GL_TEXTURE_GEN_S: u32 = 0x0C60;
const GL_TEXTURE_GEN_T: u32 = 0x0C61;
const GL_CLIP_PLANE0: u32 = 0x3000;
const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
const GL_ENABLE_BIT: u32 = 0x2000;
const GL_TRANSFORM_BIT: u32 = 0x1000;
/// Two planes for glTexGenfv, s's and t's, and four values glGet
/// writes; or a plane of doubles for glClipPlane, and the one
/// glGetClipPlane writes.
const PLANES: u32 = 0x380;
const GOT: u32 = 0x3A0;

/// The texels of `texgen_quad`'s texture, from the bottom left: red,
/// green, blue and white.
const QUADRANTS: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];

/// How `texgen_quad` makes s and t.
#[derive(Clone, Copy, PartialEq)]
enum Gen {
    /// GL_OBJECT_LINEAR, set by a display list, drawn mirrored.
    Object,
    /// GL_EYE_LINEAR (the initial mode), drawn mirrored.
    Eye,
    /// GL_SPHERE_MAP, of a quad that faces the eye.
    Sphere,
    /// The same quad from arrays by glDrawArrays, its normals from a
    /// normal array while the current normal is (1, 0, 0).
    SphereArrays,
}

/// Draw the window's quad at z = -0.5, with the texture coordinates
/// (0, 0) and the normal (0, 0, 1) at every vertex, with s and t made
/// as `how` says, of a 2x2 texture whose texels are `QUADRANTS`. The
/// planes are s = x / 2 + 1/2 and t = y / 2 + 1/2, which put a texel in
/// each quarter of the window. The generation's enables are on inside
/// a glPushAttrib(GL_ENABLE_BIT). The results: the error after the
/// draw and glIsEnabled(GL_TEXTURE_GEN_S) after the pop; s's plane as
/// glGetTexGenfv gives it is at GOT.
fn texgen_quad(card: Draws, how: Gen) -> (Box<Cpu>, u32, [u32; 2]) {
    let mut d = data();
    for (i, texel) in QUADRANTS.iter().enumerate() {
        put(
            &mut d,
            TEXELS + 4 * i as u32,
            &[texel[0], texel[1], texel[2], 255],
        );
    }
    put_f32s(&mut d, PLANES, &[0.5, 0.0, 0.0, 0.5, 0.0, 0.5, 0.0, 0.5]);
    // For the arrays, the quad's corners and then their normals, shorts
    // straight along z.
    let normals = VERTICES + 4 * 12;
    for (i, [x, y]) in (0u32..).zip(corners([-1.0, -1.0, 1.0, 1.0])) {
        put_f32s(&mut d, VERTICES + 12 * i, &[x, y, -0.5]);
        put(&mut d, normals + 6 * i, &[0, 0, 0, 0, 0xFF, 0x7F]);
    }
    let mut results = [0; 2];
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        c.api(a, l, GEN_TEXTURES, &[Arg::I(1), Arg::At(TEXTURE)])?;
        texture_2x2(a, l, &mut c, TEXTURE, TEXELS)?;
        let replace = [GL_TEXTURE_ENV, GL_TEXTURE_ENV_MODE, GL_REPLACE].map(Arg::I);
        c.api(a, l, TEX_ENVI, &replace)?;
        // The sphere map spreads s and t from 0.3 to 0.7 over the
        // window: each texel is drawn as it is, unfiltered.
        let nearest = [GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST].map(Arg::I);
        c.api(a, l, TEX_PARAMETERI, &nearest)?;
        let (mode, plane) = match how {
            Gen::Object => (Some(GL_OBJECT_LINEAR), GL_OBJECT_PLANE),
            Gen::Eye => (None, GL_EYE_PLANE),
            Gen::Sphere | Gen::SphereArrays => (Some(GL_SPHERE_MAP), GL_EYE_PLANE),
        };
        if how == Gen::Object {
            gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        }
        for (coord, at) in [(GL_S, PLANES), (GL_T, PLANES + 16)] {
            if let Some(mode) = mode {
                let args = [coord, GL_TEXTURE_GEN_MODE, mode].map(Arg::I);
                gl(a, l, TEX_GENI, &args)?;
            }
            gl(
                a,
                l,
                TEX_GENFV,
                &[Arg::I(coord), Arg::I(plane), Arg::At(at)],
            )?;
        }
        if how == Gen::Object {
            gl(a, l, END_LIST, &[])?;
            gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        }
        // Mirrored, the eye's x is the object's turned round.
        if matches!(how, Gen::Object | Gen::Eye) {
            gl(a, l, SCALEF, &[Arg::F(-1.0), Arg::F(1.0), Arg::F(1.0)])?;
        }
        gl(a, l, PUSH_ATTRIB, &[Arg::I(GL_ENABLE_BIT)])?;
        gl(a, l, ENABLE, &[Arg::I(GL_TEXTURE_GEN_S)])?;
        gl(a, l, ENABLE, &[Arg::I(GL_TEXTURE_GEN_T)])?;
        if how == Gen::SphereArrays {
            gl(a, l, NORMAL3F, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
            gl(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_VERTEX_ARRAY)])?;
            gl(a, l, ENABLE_CLIENT_STATE, &[Arg::I(GL_NORMAL_ARRAY)])?;
            let vertices = [Arg::I(3), Arg::I(GL_FLOAT), Arg::I(0), Arg::At(VERTICES)];
            gl(a, l, VERTEX_POINTER, &vertices)?;
            let normals = [Arg::I(GL_SHORT), Arg::I(0), Arg::At(normals)];
            gl(a, l, NORMAL_POINTER, &normals)?;
            gl(a, l, DRAW_ARRAYS, &[GL_QUADS, 0, 4].map(Arg::I))?;
        } else {
            gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
            gl(a, l, TEX_COORD2F, &[Arg::F(0.0), Arg::F(0.0)])?;
            gl(a, l, NORMAL3F, &[Arg::F(0.0), Arg::F(0.0), Arg::F(1.0)])?;
            for [x, y] in corners([-1.0, -1.0, 1.0, 1.0]) {
                gl(a, l, VERTEX3F, &[Arg::F(x), Arg::F(y), Arg::F(-0.5)])?;
            }
            gl(a, l, END, &[])?;
        }
        c.api(a, l, GET_ERROR, &[])?;
        results[0] = c.next - 1;
        gl(a, l, POP_ATTRIB, &[])?;
        c.api(a, l, IS_ENABLED, &[Arg::I(GL_TEXTURE_GEN_S)])?;
        results[1] = c.next - 1;
        gl(
            a,
            l,
            GET_TEX_GENFV,
            &[Arg::I(GL_S), Arg::I(plane), Arg::At(GOT)],
        )?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let name = match how {
        Gen::Object => "texgen_object",
        Gen::Eye => "texgen_eye",
        Gen::Sphere => "texgen_sphere",
        Gen::SphereArrays => "texgen_sphere_arrays",
    };
    let mut cpu = machine_on(name, card, exe);
    run_until_done(&mut cpu, data);
    card_drew(&cpu, card);
    (cpu, data, results)
}

/// The window's quarters, from the bottom left: the pixel in the
/// middle of each, as the texel of `QUADRANTS` it is within 16 of in
/// each channel (the texture is 5-6-5, and dithered), or its color.
fn quarters(cpu: &Cpu, data: u32) -> [[u8; 3]; 4] {
    [(16, 16), (48, 16), (16, 48), (48, 48)].map(|(x, y)| {
        let p = pixel(cpu, data, x, y);
        let near = |t: &&[u8; 3]| (0..3).all(|k| p[k].abs_diff(t[k]) <= 16);
        QUADRANTS.iter().find(near).copied().unwrap_or(p)
    })
}

fn texgen_object_linear(card: Draws) {
    let (cpu, data, [error, enabled]) = texgen_quad(card, Gen::Object);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error), 0, "glGetError");
    assert_eq!(peek(&cpu, data + RESULTS + 4 * enabled), 0, "the pop");
    // The object's coordinates make s and t, whatever the modelview
    // matrix does: mirrored, the texel of the object's right is on the
    // window's left.
    let [red, green, blue, white] = QUADRANTS;
    assert_eq!(quarters(&cpu, data), [green, red, white, blue]);
    let plane = floats(&cpu, data, GOT);
    assert_eq!(plane, [0.5, 0.0, 0.0, 0.5], "the object plane as given");
}

#[test]
fn texgen_object_linear_makes_coordinates_from_the_objects_place() {
    texgen_object_linear(Draws::Voodoo3);
}

#[test]
fn texgen_object_linear_on_a_toadforce() {
    texgen_object_linear(Draws::ToadForce);
}

fn texgen_eye_linear(card: Draws) {
    let (cpu, data, [error, enabled]) = texgen_quad(card, Gen::Eye);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error), 0, "glGetError");
    assert_eq!(peek(&cpu, data + RESULTS + 4 * enabled), 0, "the pop");
    // The eye's coordinates make them: mirrored or not, the texel of
    // the window's left is on its left.
    assert_eq!(quarters(&cpu, data), QUADRANTS);
    // Given under the identity, the eye plane is as given.
    assert_eq!(floats(&cpu, data, GOT), [0.5, 0.0, 0.0, 0.5]);
}

#[test]
fn texgen_eye_linear_makes_coordinates_from_the_eyes_place() {
    texgen_eye_linear(Draws::Voodoo3);
}

#[test]
fn texgen_eye_linear_on_a_toadforce() {
    texgen_eye_linear(Draws::ToadForce);
}

fn texgen_sphere_map(card: Draws, how: Gen) {
    let (cpu, data, [error, _]) = texgen_quad(card, how);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error), 0, "glGetError");
    // A quad facing the eye throws the lines of sight back turned
    // toward its edges: s and t are below a half on its left and bottom
    // (0.30 at the corner, by section 2.10.4's formula) and above on
    // its right and top.
    assert_eq!(quarters(&cpu, data), QUADRANTS);
}

#[test]
fn texgen_sphere_map_makes_coordinates_from_the_reflection() {
    texgen_sphere_map(Draws::Voodoo3, Gen::Sphere);
}

#[test]
fn texgen_sphere_map_on_a_toadforce() {
    texgen_sphere_map(Draws::ToadForce, Gen::Sphere);
}

/// With lighting off too: the current normal, (1, 0, 0), would turn
/// the map round from left to right.
#[test]
fn texgen_sphere_map_takes_the_normal_array_without_lighting() {
    texgen_sphere_map(Draws::Voodoo3, Gen::SphereArrays);
}

#[test]
fn texgen_sphere_map_on_a_toadforce_takes_the_normal_array_without_lighting() {
    texgen_sphere_map(Draws::ToadForce, Gen::SphereArrays);
}

fn clip_plane_cuts(card: Draws) {
    let mut d = data();
    for (i, x) in [1.0f64, 0.0, 0.0, 0.0].iter().enumerate() {
        put(&mut d, PLANES + 8 * i as u32, &x.to_le_bytes());
    }
    let mut results = [0; 3];
    let (exe, data) = program(&d, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let blue = [Arg::F(0.0), Arg::F(0.0), Arg::F(1.0), Arg::F(1.0)];
        gl(a, l, CLEAR_COLOR, &blue)?;
        gl(a, l, CLEAR, &[Arg::I(GL_COLOR_BUFFER_BIT)])?;
        // x >= 0, given with the modelview matrix half the window to the
        // right: x >= 1/2 of the eye.
        gl(a, l, TRANSLATEF, &[Arg::F(0.5), Arg::F(0.0), Arg::F(0.0)])?;
        let plane0 = Arg::I(GL_CLIP_PLANE0);
        gl(a, l, CLIP_PLANE, &[plane0, Arg::At(PLANES)])?;
        gl(a, l, LOAD_IDENTITY, &[])?;
        gl(a, l, ENABLE, &[plane0])?;
        // A red triangle over the bottom right half.
        gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        gl(a, l, COLOR3F, &[Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)])?;
        gl(a, l, VERTEX2F, &[Arg::F(-1.0), Arg::F(-1.0)])?;
        gl(a, l, VERTEX2F, &[Arg::F(1.0), Arg::F(-1.0)])?;
        gl(a, l, VERTEX2F, &[Arg::F(1.0), Arg::F(1.0)])?;
        gl(a, l, END, &[])?;
        c.api(a, l, GET_ERROR, &[])?;
        results[0] = c.next - 1;
        gl(a, l, GET_CLIP_PLANE, &[plane0, Arg::At(GOT)])?;
        // The transform group keeps the enable.
        gl(a, l, PUSH_ATTRIB, &[Arg::I(GL_TRANSFORM_BIT)])?;
        gl(a, l, DISABLE, &[plane0])?;
        c.api(a, l, IS_ENABLED, &[plane0])?;
        results[1] = c.next - 1;
        gl(a, l, POP_ATTRIB, &[])?;
        c.api(a, l, IS_ENABLED, &[plane0])?;
        results[2] = c.next - 1;
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine_on("clip_plane", card, exe);
    run_until_done(&mut cpu, data);
    card_drew(&cpu, card);
    let [error, off, on] = results.map(|i| peek(&cpu, data + RESULTS + 4 * i));
    assert_eq!(
        (error, off, on),
        (0, 0, 1),
        "glGetError, the enable, popped"
    );
    let got: Vec<f64> = (0..4)
        .map(|i| {
            let lo = peek(&cpu, data + GOT + 8 * i) as u64;
            let hi = peek(&cpu, data + GOT + 8 * i + 4) as u64;
            f64::from_bits(hi << 32 | lo)
        })
        .collect();
    assert_eq!(got, [1.0, 0.0, 0.0, -0.5], "the plane in eye coordinates");
    let (red, blue) = ([255, 0, 0], [0, 0, 255]);
    // The triangle is there right of x = 1/2 (pixel 48) and cut away
    // left of it.
    assert_eq!(pixel(&cpu, data, 56, 8), red);
    assert_eq!(pixel(&cpu, data, 56, 40), red);
    assert_eq!(pixel(&cpu, data, 50, 8), red);
    assert_eq!(pixel(&cpu, data, 45, 8), blue);
    assert_eq!(pixel(&cpu, data, 20, 8), blue);
    // Above the triangle's diagonal it was never drawn.
    assert_eq!(pixel(&cpu, data, 52, 60), blue);
}

#[test]
fn a_clip_plane_cuts_a_triangle_where_the_eye_has_it() {
    clip_plane_cuts(Draws::Voodoo3);
}

#[test]
fn a_clip_plane_on_a_toadforce_cuts_a_triangle() {
    clip_plane_cuts(Draws::ToadForce);
}

/// The average of each channel of the 64x64 pixels read back.
fn average(cpu: &Cpu, data: u32) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for y in 0..64 {
        for x in 0..64 {
            for (s, c) in sum.iter_mut().zip(pixel(cpu, data, x, y)) {
                *s += f64::from(c);
            }
        }
    }
    sum.map(|s| s / 4096.0)
}

#[test]
fn faint_blends_on_a_voodoo3_keep_the_colour_they_blend_over() {
    // Soldier of Fortune II's car windows: a dark warm picture, then two
    // layers of glass of low alpha over it, as 3dfx's Glide 3 for the
    // Voodoo3 dithers them (2x2, without the dither subtraction). With
    // the 4x4 matrix and the subtraction, red and blue came out a step
    // brighter than green each time, and the windows pink (#2052).
    let layers: [([f32; 3], f32); 2] = [([6.0, 5.0, 4.0], 44.0), ([71.0, 69.0, 62.0], 32.0)];
    let under = [48.0f32, 36.0, 24.0];
    let (exe, data) = program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        let [r, g, b] = under.map(|v| Arg::F(v / 255.0));
        c.api(a, l, CLEAR_COLOR, &[r, g, b, Arg::F(1.0)])?;
        c.api(a, l, CLEAR, &[Arg::I(GL_COLOR_BUFFER_BIT)])?;
        c.api(a, l, ENABLE, &[Arg::I(GL_BLEND)])?;
        let factors = [Arg::I(GL_SRC_ALPHA), Arg::I(GL_ONE_MINUS_SRC_ALPHA)];
        c.api(a, l, BLEND_FUNC, &factors)?;
        for (rgb, alpha) in layers {
            c.api(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
            let [r, g, b] = rgb.map(|v| Arg::F(v / 255.0));
            c.api(a, l, COLOR4F, &[r, g, b, Arg::F(alpha / 255.0)])?;
            for [x, y] in [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]] {
                c.api(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
            }
            c.api(a, l, END, &[])?;
        }
        read_back(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = machine("faint_blends", true, exe);
    run_until_done(&mut cpu, data);
    let mut want = under.map(f64::from);
    for (rgb, alpha) in layers {
        let a = f64::from(alpha) / 255.0;
        for (w, s) in want.iter_mut().zip(rgb) {
            *w = *w * (1.0 - a) + f64::from(s) * a;
        }
    }
    // Without the subtraction each write truncates, which leaves green
    // and blue a little below the exact blend (45.0, 33.0, 22.2). With
    // it, blue came out 7 above and red 4.5 (49, 35, 33).
    let got = average(&cpu, data);
    for (channel, (g, w)) in ["red", "green", "blue"].iter().zip(got.iter().zip(want)) {
        assert!((g - w).abs() < 4.0, "{channel}: {got:.1?}, want {want:.1?}");
    }
}

/// Where `immediate_calls` keeps values of its own, in PIXELS until it
/// reads the pixels there. A pointer to `ACROSS` has its values on two
/// pages, as PIXELS starts a page.
const OWN: u32 = PIXELS + 0x800;
const ACROSS: u32 = PIXELS + 0x1000 - 4;
/// Rounds of its loop.
const IMMEDIATE_ROUNDS: i32 = 60;

/// Triangles whose colors and vertices are given in every way that
/// matters to `opengl32::direct`: by value and by pointer, across the end
/// of a page, in a list being compiled, with no context, and in calls
/// that are errors.
fn immediate_calls() -> (Vec<u8>, u32) {
    program(&data(), |a, l| {
        const GL_COMPILE: u32 = 0x1300;
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        a.mov(esi, IMMEDIATE_ROUNDS)?;
        let mut round = a.create_label();
        a.set_label(&mut round)?;
        // The values change from round to round: 1 / round.
        a.mov(dword_ptr(l.at(OWN + 12)), esi)?;
        a.fld1()?;
        a.fidiv(dword_ptr(l.at(OWN + 12)))?;
        a.fst(dword_ptr(l.at(OWN)))?;
        a.fst(dword_ptr(l.at(OWN + 4)))?;
        a.fst(dword_ptr(l.at(OWN + 8)))?;
        a.fst(dword_ptr(l.at(ACROSS)))?;
        a.fstp(dword_ptr(l.at(ACROSS + 4)))?;

        // glBegin between glBegin and glEnd is an error and does nothing.
        gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        gl(a, l, COLOR3F, &[Arg::F(1.0), Arg::F(0.5), Arg::F(0.0)])?;
        gl(a, l, VERTEX2F, &[Arg::F(-1.0), Arg::F(-1.0)])?;
        gl(a, l, BEGIN, &[Arg::I(GL_POINTS)])?;
        gl(a, l, COLOR3FV, &[Arg::At(OWN)])?;
        gl(a, l, VERTEX2FV, &[Arg::At(OWN)])?;
        gl(a, l, TEX_COORD2F, &[Arg::F(0.25), Arg::F(0.75)])?;
        gl(a, l, NORMAL3F, &[Arg::F(0.0), Arg::F(0.0), Arg::F(1.0)])?;
        gl(a, l, VERTEX2FV, &[Arg::At(ACROSS)])?;
        gl(a, l, VERTEX3F, &[Arg::F(1.0), Arg::F(-1.0), Arg::F(0.0)])?;
        gl(a, l, VERTEX2F, &[Arg::F(-1.0), Arg::F(1.0)])?;
        gl(a, l, VERTEX2F, &[Arg::F(-1.0), Arg::F(-1.0)])?;
        gl(a, l, END, &[])?;
        gl(a, l, GET_ERROR, &[])?;
        a.add(dword_ptr(l.at(RESULTS + 0x100)), eax)?;
        // There is no such kind.
        gl(a, l, BEGIN, &[Arg::I(99)])?;
        gl(a, l, GET_ERROR, &[])?;
        a.add(dword_ptr(l.at(RESULTS + 0x104)), eax)?;
        // A list takes the calls, and draws them when it is called.
        gl(a, l, NEW_LIST, &[Arg::I(1), Arg::I(GL_COMPILE)])?;
        gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        gl(a, l, COLOR3FV, &[Arg::At(OWN)])?;
        gl(a, l, VERTEX2F, &[Arg::F(0.0), Arg::F(0.0)])?;
        gl(a, l, VERTEX2F, &[Arg::F(1.0), Arg::F(0.0)])?;
        gl(a, l, VERTEX2FV, &[Arg::At(OWN)])?;
        gl(a, l, END, &[])?;
        gl(a, l, END_LIST, &[])?;
        gl(a, l, CALL_LIST, &[Arg::I(1)])?;
        // Without a context the calls do nothing.
        gl(a, l, WGL_MAKE_CURRENT, &[Arg::I(0), Arg::I(0)])?;
        gl(a, l, COLOR3F, &[Arg::F(0.0), Arg::F(0.0), Arg::F(1.0)])?;
        gl(a, l, VERTEX2F, &[Arg::F(0.0), Arg::F(0.0)])?;
        gl(a, l, WGL_MAKE_CURRENT, &[Arg::Val(HDC), Arg::Val(HGLRC)])?;
        a.dec(esi)?;
        a.jnz(round)?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    })
}

/// OpenGL's calls done straight from translated code
/// (`opengl32::direct`) leave the program, its registers, its memory and
/// the pixels it reads back as the interpreter's calls do, at the end of
/// every batch.
#[test]
fn immediate_calls_from_translated_code_do_what_they_do_from_the_interpreter() {
    let noon = chrono::NaiveDate::from_ymd_opt(1999, 4, 11).and_then(|d| d.and_hms_opt(12, 0, 0));
    rust_dos::hosttime::fix(noon);
    let (exe, data) = immediate_calls();
    let on = |core| {
        let name = format!("immediate-{core:?}");
        let mut cpu = machine(&name, true, exe.clone());
        cpu.core = core;
        cpu
    };
    let (mut a, mut b) = (on(CoreMode::Normal), on(CoreMode::Dynamic));
    // (Batches of a length that isn't a round one end at every place of
    // the loop sooner or later.)
    let mut done = false;
    for n in 0..2000 {
        let len = if n < 1000 { 1_237 } else { 50_021 };
        dyndiff::lockstep(&mut a, &mut b, 1, len, |_, _| {}).unwrap_or_else(|e| panic!("{e}"));
        done = a.cr0 & 0x8000_0001 == 0x8000_0001 && peek(&a, data + DONE) == 1;
        if done {
            break;
        }
    }
    assert!(done, "the program didn't finish: {:?}", printed(&a));
    // One error a round of each kind: GL_INVALID_OPERATION and
    // GL_INVALID_ENUM.
    let errors = [0x100, 0x104].map(|at| peek(&a, data + RESULTS + at));
    let rounds = IMMEDIATE_ROUNDS as u32;
    assert_eq!(errors, [0x502 * rounds, 0x500 * rounds]);
    assert_ne!(pixel(&a, data, 4, 2), [0, 0, 0], "nothing was drawn");
    let calls = b.dynrec.calls().expect("translated code ran").clone();
    // Of a round's calls of these functions, 10 can be done directly.
    // Those of the list and without a context, both errors and the
    // pointer across the page's end go the usual way: 10 more. (A few of
    // the first are the interpreter's, before their code is translated.)
    let rounds = rounds as u64;
    let (direct, declined) = (calls.win32_direct, calls.win32_declined);
    assert!(direct > 8 * rounds, "{direct}");
    assert!(declined > 8 * rounds, "{declined}");
    assert_eq!(a.dynrec.calls().map_or(0, |c| c.win32_direct), 0);
}

/// Rounds of `every_common_attribute`'s loop.
const ATTRIBUTE_ROUNDS: i32 = 40;

/// Each function that `opengl32::direct` has code of its own for, and
/// after each attribute what the context has for it, read with
/// glGetFloatv. Then the calls among them that go the usual way: with a
/// null pointer, and for a texture unit there isn't.
fn every_common_attribute() -> (Vec<u8>, u32) {
    const GL_CURRENT_COLOR: u32 = 0x0B00;
    const GL_CURRENT_NORMAL: u32 = 0x0B02;
    const GL_CURRENT_TEXTURE_COORDS: u32 = 0x0B03;
    const GL_TEXTURE0: u32 = 0x84C0;
    const UNITS: [&str; 4] = [
        "glMultiTexCoord2fARB",
        "glMultiTexCoord2fvARB",
        "glMultiTexCoord4fARB",
        "glMultiTexCoord4fvARB",
    ];
    // In PIXELS until the pixels are read there: the floats, the bytes,
    // the last functions' names and addresses, and what the context has.
    const FLOATS: u32 = OWN;
    const BYTES: u32 = OWN + 0x10;
    const NAMES: u32 = OWN + 0x20;
    const ADDRESSES: u32 = OWN + 0x90;
    const FOUND: u32 = OWN + 0x100;
    let mut data = data();
    put_f32s(&mut data, FLOATS, &[0.5, -0.25, 0.125, 2.0]);
    put(&mut data, BYTES, &[255, 128, 1, 77]);
    for (k, name) in (0..).zip(UNITS) {
        put(&mut data, NAMES + 28 * k, name.as_bytes());
    }
    program(&data, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        for k in 0..4 {
            gl(a, l, WGL_GET_PROC_ADDRESS, &[Arg::At(NAMES + 28 * k)])?;
            a.mov(dword_ptr(l.at(ADDRESSES + 4 * k)), eax)?;
        }
        a.mov(esi, ATTRIBUTE_ROUNDS)?;
        let mut round = a.create_label();
        a.set_label(&mut round)?;
        let [x, y, z, w] = [0.75, 0.375, 1.0, 0.5].map(Arg::F);
        let [red, green, blue, alpha] = [3, 200, 255, 9].map(Arg::I);
        let (floats, bytes) = (Arg::At(FLOATS), Arg::At(BYTES));
        let (color, normal, coords) = (
            GL_CURRENT_COLOR,
            GL_CURRENT_NORMAL,
            GL_CURRENT_TEXTURE_COORDS,
        );
        let attributes: &[(usize, u32, &[Arg])] = &[
            (COLOR3F, color, &[x, y, z]),
            (COLOR3FV, color, &[floats]),
            (COLOR4F, color, &[x, y, z, w]),
            (COLOR4FV, color, &[floats]),
            (COLOR3UB, color, &[red, green, blue]),
            (COLOR3UBV, color, &[bytes]),
            (COLOR4UB, color, &[red, green, blue, alpha]),
            (COLOR4UBV, color, &[bytes]),
            (NORMAL3F, normal, &[x, y, z]),
            (NORMAL3FV, normal, &[floats]),
            (TEX_COORD2F, coords, &[x, y]),
            (TEX_COORD2FV, coords, &[floats]),
            (TEX_COORD4F, coords, &[x, y, z, w]),
            (TEX_COORD4FV, coords, &[floats]),
        ];
        let mut found = FOUND;
        for &(function, what, args) in attributes {
            gl(a, l, function, args)?;
            gl(a, l, GET_FLOATV, &[Arg::I(what), Arg::At(found)])?;
            found += 16;
        }
        let unit = Arg::I(GL_TEXTURE0);
        let units: [&[Arg]; 4] = [
            &[unit, x, y],
            &[unit, floats],
            &[unit, x, y, z, w],
            &[unit, floats],
        ];
        for (k, args) in (0..).zip(units) {
            gl_at(a, l, ADDRESSES + 4 * k, args)?;
            gl(a, l, GET_FLOATV, &[Arg::I(coords), Arg::At(found)])?;
            found += 16;
        }
        assert!(found <= PIXELS + 0x1000);

        gl(a, l, COLOR3FV, &[Arg::I(0)])?;
        gl_at(a, l, ADDRESSES, &[Arg::I(GL_TEXTURE0 + 31), x, y])?;
        gl(a, l, GET_ERROR, &[])?;
        a.add(dword_ptr(l.at(RESULTS + 0x100)), eax)?;

        let (minus, one, zero) = (Arg::F(-1.0), Arg::F(1.0), Arg::F(0.0));
        gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        gl(a, l, VERTEX2F, &[minus, minus])?;
        gl(a, l, VERTEX3F, &[one, minus, zero])?;
        gl(
            a,
            l,
            VERTEX4F,
            &[Arg::F(-2.0), Arg::F(2.0), zero, Arg::F(2.0)],
        )?;
        gl(a, l, VERTEX2FV, &[floats])?;
        gl(a, l, VERTEX3FV, &[floats])?;
        gl(a, l, VERTEX4FV, &[floats])?;
        gl(a, l, END, &[])?;
        a.dec(esi)?;
        a.jnz(round)?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    })
}

/// `gl` for a function whose address is in the data at an offset.
fn gl_at(a: &mut CodeAssembler, l: &Layout, at: u32, args: &[Arg]) -> Result<(), IcedError> {
    push(a, l, args)?;
    a.call(dword_ptr(l.at(at)))
}

/// The functions with code of their own in `opengl32::direct` give the
/// context what the interpreter's calls give it, and are done straight
/// from translated code.
#[test]
fn common_attributes_from_translated_code_are_the_interpreters() {
    let noon = chrono::NaiveDate::from_ymd_opt(1999, 4, 11).and_then(|d| d.and_hms_opt(12, 0, 0));
    rust_dos::hosttime::fix(noon);
    let (exe, data) = every_common_attribute();
    let on = |core| {
        let mut cpu = machine(&format!("attributes-{core:?}"), true, exe.clone());
        cpu.core = core;
        cpu
    };
    let (mut a, mut b) = (on(CoreMode::Normal), on(CoreMode::Dynamic));
    let mut done = false;
    for n in 0..2000 {
        let len = if n < 1000 { 1_237 } else { 50_021 };
        dyndiff::lockstep(&mut a, &mut b, 1, len, |_, _| {}).unwrap_or_else(|e| panic!("{e}"));
        done = a.cr0 & 0x8000_0001 == 0x8000_0001 && peek(&a, data + DONE) == 1;
        if done {
            break;
        }
    }
    assert!(done, "the program didn't finish: {:?}", printed(&a));
    let rounds = ATTRIBUTE_ROUNDS as u32;
    assert_eq!(peek(&a, data + RESULTS + 0x100), 0x500 * rounds);
    assert_ne!(pixel(&a, data, 1, 1), [0, 0, 0], "nothing was drawn");
    // 14 attributes, 4 for a unit, glBegin and 6 vertices a round. (Those
    // of the first rounds are the interpreter's, before their code is
    // translated.)
    let calls = b.dynrec.calls().expect("translated code ran").clone();
    let (direct, declined) = (calls.win32_direct, calls.win32_declined);
    assert!(direct > 22 * rounds as u64, "{direct}");
    assert!(declined > rounds as u64, "{declined}");
}

/// Rounds of `triangles_one_by_one`'s loop, and the triangles of a round
/// that follow one with their state.
const SINGLE_ROUNDS: i32 = 60;
const SINGLES: u32 = 12;

/// Triangles that each have a glBegin and glEnd of their own, as Oni draws
/// them: most join the draws that wait. Others come after a change of the
/// state or with lines before them, and a glEnd has no glBegin. Then every
/// kind of primitive (`shapes`), smooth, flat and with a texture matrix.
fn triangles_one_by_one() -> (Vec<u8>, u32) {
    const GL_LINES: u32 = 1;
    program(&data(), |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        a.mov(esi, SINGLE_ROUNDS)?;
        let mut round = a.create_label();
        a.set_label(&mut round)?;
        let triangle = |a: &mut CodeAssembler, k: u32| -> Result<(), IcedError> {
            let (x, green) = (k as f32 / 8.0 - 1.0, k as f32 / SINGLES as f32);
            gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
            gl(a, l, COLOR3F, &[Arg::F(1.0), Arg::F(green), Arg::F(0.25)])?;
            gl(a, l, VERTEX2F, &[Arg::F(x), Arg::F(-1.0)])?;
            gl(a, l, VERTEX2F, &[Arg::F(x + 0.5), Arg::F(-1.0)])?;
            gl(a, l, VERTEX2F, &[Arg::F(x), Arg::F(1.0)])?;
            gl(a, l, END, &[])
        };
        // Each kind from GL_POINTS to GL_POLYGON with enough vertices, and
        // two of them with too few for a primitive.
        let shapes = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            for (kind, n) in (0..=9).map(|kind| (kind, 7)).chain([(1, 1), (4, 2)]) {
                gl(a, l, BEGIN, &[Arg::I(kind)])?;
                for k in 0..n {
                    let (x, y) = (k as f32 / 8.0 - 0.5, (k % 2 * kind) as f32 / 9.0);
                    gl(a, l, COLOR3F, &[Arg::F(x + 0.5), Arg::F(y), Arg::F(1.0)])?;
                    gl(a, l, TEX_COORD2F, &[Arg::F(x), Arg::F(y)])?;
                    gl(a, l, VERTEX2F, &[Arg::F(x), Arg::F(y)])?;
                }
                gl(a, l, END, &[])?;
            }
            Ok(())
        };
        for k in 0..=SINGLES {
            triangle(a, k)?;
        }
        // Lines and an empty draw between them.
        gl(a, l, BEGIN, &[Arg::I(GL_LINES)])?;
        gl(a, l, VERTEX2F, &[Arg::F(-1.0), Arg::F(-1.0)])?;
        gl(a, l, VERTEX2F, &[Arg::F(1.0), Arg::F(1.0)])?;
        gl(a, l, END, &[])?;
        gl(a, l, BEGIN, &[Arg::I(GL_TRIANGLES)])?;
        gl(a, l, END, &[])?;
        // Another state, and the first one again.
        gl(a, l, ENABLE, &[Arg::I(GL_BLEND)])?;
        triangle(a, 3)?;
        gl(a, l, DISABLE, &[Arg::I(GL_BLEND)])?;
        triangle(a, 5)?;
        shapes(a)?;
        // GL_FLAT, where the card takes no quads, and GL_SMOOTH.
        gl(a, l, SHADE_MODEL, &[Arg::I(0x1D00)])?;
        shapes(a)?;
        gl(a, l, SHADE_MODEL, &[Arg::I(0x1D01)])?;
        // GL_TEXTURE and GL_MODELVIEW.
        gl(a, l, MATRIX_MODE, &[Arg::I(0x1702)])?;
        gl(a, l, SCALEF, &[Arg::F(2.0), Arg::F(0.5), Arg::F(1.0)])?;
        shapes(a)?;
        gl(a, l, LOAD_IDENTITY, &[])?;
        gl(a, l, MATRIX_MODE, &[Arg::I(0x1700)])?;
        // No glBegin before it.
        gl(a, l, END, &[])?;
        gl(a, l, GET_ERROR, &[])?;
        a.add(dword_ptr(l.at(RESULTS + 0x100)), eax)?;
        a.dec(esi)?;
        a.jnz(round)?;
        read_back(a, l, &mut c)?;
        finish(a, l)
    })
}

/// glEnd done straight from translated code, where its draw joins those
/// that wait, leaves what the interpreter's does, at the end of every
/// batch, on a card that transforms the vertices and on one that doesn't.
#[test]
fn single_triangles_from_translated_code_draw_as_from_the_interpreter() {
    let noon = chrono::NaiveDate::from_ymd_opt(1999, 4, 11).and_then(|d| d.and_hms_opt(12, 0, 0));
    rust_dos::hosttime::fix(noon);
    let (exe, data) = triangles_one_by_one();
    for card in [Draws::ToadForce, Draws::Voodoo3] {
        let on = |core| {
            let mut cpu = machine_on(&format!("singles-{core:?}"), card, exe.clone());
            cpu.core = core;
            cpu
        };
        let (mut a, mut b) = (on(CoreMode::Normal), on(CoreMode::Dynamic));
        let mut done = false;
        for n in 0..3000 {
            let len = if n < 1000 { 1_237 } else { 50_021 };
            dyndiff::lockstep(&mut a, &mut b, 1, len, |_, _| {}).unwrap_or_else(|e| panic!("{e}"));
            done = a.cr0 & 0x8000_0001 == 0x8000_0001 && peek(&a, data + DONE) == 1;
            if done {
                break;
            }
        }
        assert!(done, "the program didn't finish: {:?}", printed(&a));
        let rounds = SINGLE_ROUNDS as u32;
        assert_eq!(peek(&a, data + RESULTS + 0x100), 0x502 * rounds);
        assert_ne!(pixel(&a, data, 1, 2), [0, 0, 0], "nothing was drawn");
        let calls = b.dynrec.calls().expect("translated code ran").clone();
        // A round has 54 glEnds. Those after a change of the state, the one
        // without a glBegin and the flat quads among the other shapes go the
        // usual way, as the eight calls that change it and glGetError do.
        // Without glEnd's short way it would be 63 calls.
        assert!(calls.win32 < 30 * rounds as u64, "{calls:?}");
    }
}

// Polygon offset (OpenGL 1.3, section 3.5.5). A polygon's depth moves
// by
//
//   o = m * factor + r * units
//
// where m is its largest change of depth over a pixel: the length of
// (dz/dx, dz/dy), or the larger of the two. The depth buffers here have
// 16 bits, so r is a step of 1/65535. A depth past 0 or 1 is limited to
// it. The offset is for polygons drawn filled, as lines or as points,
// each with a switch of its own, and never for lines and points.
//
// The depths below are in steps. Where a pixel is checked, the depth
// before the offset is a whole number and a quarter, which rust-dos's
// 3dfx card cuts and its ToadForce rounds to the same step, and depth
// changes by whole steps a pixel, which the 12 bits of fraction that
// the 3dfx card has here hold. What each card's own rounding between
// the vertices does to other depths, such as one near a half step,
// isn't checked.

const GL_LINES: u32 = 1;
const GL_GREATER: u32 = 0x0204;
const GL_ALWAYS: u32 = 0x0207;
const GL_FRONT_AND_BACK: u32 = 0x0408;
const GL_POINT: u32 = 0x1B00;
const GL_LINE: u32 = 0x1B01;
const GL_FILL: u32 = 0x1B02;
const OFFSET_POINT: u32 = 0x2A01;
const OFFSET_LINE: u32 = 0x2A02;
const OFFSET_FILL: u32 = 0x8037;

/// A depth in the middle of the range, and the quarter step.
const MIDDLE: f64 = 32767.25;

/// A shape in a 16x16 cell of the window, from its bottom left corner.
/// All but the points have their lower edge through the centres of the
/// pixels of row 8.
#[derive(Clone, Copy, Debug)]
struct Shape {
    kind: u32,
    /// Its left and right end.
    x: [f64; 2],
    /// Its depth at the cell's corner, and the change for a pixel to
    /// the right and for one up, in steps.
    depth: [f64; 3],
    /// The pixel whose depth is looked at.
    pixel: [u32; 2],
    /// How many steps the pixel's depth moves, at least and at most.
    moved: [i32; 2],
}

impl Shape {
    /// A flat `kind` in the middle of the range, whose depth at `pixel`
    /// moves by `moved` steps.
    fn new(kind: u32, pixel: [u32; 2], moved: i32) -> Shape {
        Shape {
            kind,
            x: [1.5, 14.5],
            depth: [MIDDLE, 0.0, 0.0],
            pixel,
            moved: [moved; 2],
        }
    }

    /// A filled quad.
    fn quad(moved: i32) -> Shape {
        Shape::new(GL_QUADS, [8, 11], moved)
    }

    /// It with the depth `depth`.
    fn at(self, depth: [f64; 3]) -> Shape {
        Shape { depth, ..self }
    }

    /// The depth at (`x`, `y`) without an offset.
    fn depth_at(&self, x: f64, y: f64) -> f64 {
        self.depth[0] + self.depth[1] * x + self.depth[2] * y
    }

    fn corners(&self) -> Vec<[f64; 2]> {
        let [left, right] = self.x;
        match self.kind {
            GL_POINTS => vec![[8.5, 8.5]],
            GL_LINES => vec![[left, 8.5], [right, 8.5]],
            GL_TRIANGLES => vec![[left, 8.5], [right, 8.5], [8.5, 14.5]],
            _ => vec![[left, 8.5], [right, 8.5], [right, 14.5], [left, 14.5]],
        }
    }

    /// The steps the pixel's depth may be, the lowest and the highest.
    fn stored(&self) -> [i32; 2] {
        let [x, y] = self.pixel.map(|p| f64::from(p) + 0.5);
        let plain = self.depth_at(x, y).floor() as i32;
        self.moved.map(|m| (plain + m).clamp(0, 65535))
    }
}

/// Shapes drawn one after another with nothing set between them, with
/// the offset's switches `on`, the polygon mode `mode` and glPolygonOffset
/// of `offset`.
struct OffsetGroup {
    on: Vec<u32>,
    mode: u32,
    offset: [f32; 2],
    shapes: Vec<Shape>,
}

/// A group of filled polygons.
fn filled(offset: [f32; 2], shapes: &[Shape]) -> OffsetGroup {
    OffsetGroup {
        on: vec![OFFSET_FILL],
        mode: GL_FILL,
        offset,
        shapes: shapes.to_vec(),
    }
}

/// A vertex at (`x`, `y`) of the window's pixels from its bottom left,
/// its depth `depth` steps.
fn window_vertex(
    a: &mut CodeAssembler,
    l: &Layout,
    x: f64,
    y: f64,
    depth: f64,
) -> Result<(), IcedError> {
    let place = |v: f64| Arg::F((v / 32.0 - 1.0) as f32);
    let z = Arg::F((2.0 * depth / 65535.0 - 1.0) as f32);
    gl(a, l, VERTEX3F, &[place(x), place(y), z])
}

/// A quad over cell `cell`, its depth `depth` steps.
fn cell_quad(a: &mut CodeAssembler, l: &Layout, cell: usize, depth: f64) -> Result<(), IcedError> {
    let (x, y) = ((cell % 4 * 16) as f64, (cell / 4 * 16) as f64);
    gl(a, l, BEGIN, &[Arg::I(GL_QUADS)])?;
    for (across, up) in [(0.0, 0.0), (16.0, 0.0), (16.0, 16.0), (0.0, 16.0)] {
        window_vertex(a, l, x + across, y + up, depth)?;
    }
    gl(a, l, END, &[])
}

/// Draw each shape of `groups` in a cell of its own, red and without a
/// comparison, and check the depth it leaves at its pixel. A blue quad
/// at the lowest depth it may have covers a pixel that is nearer, and
/// a yellow one at the highest covers one that is farther. So a pixel
/// that is blue came out too near. A yellow one came out too far or
/// wasn't drawn: the cleared depth is the farthest there is. Where that
/// is also the highest depth the pixel may have, one that wasn't drawn
/// stays black. With `flat`, flat shading, which has the processor
/// transform quads on a ToadForce.
///
/// The colours are the check. The depth glReadPixels gives for the pixel
/// is only in the message. It is read last, and the quads that check
/// don't write depth, so reading it changes nothing that was drawn.
fn check_offsets(
    boot: impl FnOnce(Vec<u8>) -> Box<Cpu>,
    flat: bool,
    groups: &[OffsetGroup],
) -> Box<Cpu> {
    let shapes: Vec<Shape> = groups.iter().flat_map(|g| g.shapes.clone()).collect();
    assert!(shapes.len() <= 16, "a cell for each shape");
    let mut error_at = 0;
    // The depths, 64x64 of 16 bits, follow the data.
    let depths = DATA_SIZE as u32;
    let mut bytes = data();
    bytes.resize(DATA_SIZE + 2 * 64 * 64, 0);
    let (exe, data) = program(&bytes, |a, l| {
        let mut c = Calls { next: 0 };
        start(a, l, &mut c)?;
        gl(a, l, DISABLE, &[Arg::I(GL_DITHER)])?;
        gl(a, l, ENABLE, &[Arg::I(GL_DEPTH_TEST)])?;
        let both = GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT;
        gl(a, l, CLEAR, &[Arg::I(both)])?;
        if flat {
            gl(a, l, SHADE_MODEL, &[Arg::I(GL_FLAT)])?;
        }
        gl(a, l, DEPTH_FUNC, &[Arg::I(GL_ALWAYS)])?;
        let red = [Arg::F(1.0), Arg::F(0.0), Arg::F(0.0)];
        gl(a, l, COLOR3F, &red)?;
        let mode = |a: &mut CodeAssembler, mode: u32| {
            let args = [Arg::I(GL_FRONT_AND_BACK), Arg::I(mode)];
            gl(a, l, POLYGON_MODE, &args)
        };
        let mut cell = 0;
        for group in groups {
            let offset = group.offset.map(Arg::F);
            gl(a, l, POLYGON_OFFSET, &offset)?;
            mode(a, group.mode)?;
            for &cap in &group.on {
                gl(a, l, ENABLE, &[Arg::I(cap)])?;
            }
            for shape in &group.shapes {
                let (x, y) = ((cell % 4 * 16) as f64, (cell / 4 * 16) as f64);
                gl(a, l, BEGIN, &[Arg::I(shape.kind)])?;
                for [across, up] in shape.corners() {
                    window_vertex(a, l, x + across, y + up, shape.depth_at(across, up))?;
                }
                gl(a, l, END, &[])?;
                cell += 1;
            }
            for &cap in &group.on {
                gl(a, l, DISABLE, &[Arg::I(cap)])?;
            }
        }
        mode(a, GL_FILL)?;
        gl(a, l, DEPTH_MASK, &[Arg::I(0)])?;
        // The quarter step keeps a quad's own depth off the half steps.
        // The last step has none past it.
        let quad = |steps: i32| (f64::from(steps) + 0.25).min(65535.0);
        let blue = [Arg::F(0.0), Arg::F(0.0), Arg::F(1.0)];
        gl(a, l, COLOR3F, &blue)?;
        gl(a, l, DEPTH_FUNC, &[Arg::I(GL_GREATER)])?;
        for (cell, shape) in shapes.iter().enumerate() {
            cell_quad(a, l, cell, quad(shape.stored()[0]))?;
        }
        let yellow = [Arg::F(1.0), Arg::F(1.0), Arg::F(0.0)];
        gl(a, l, COLOR3F, &yellow)?;
        gl(a, l, DEPTH_FUNC, &[Arg::I(GL_LESS)])?;
        for (cell, shape) in shapes.iter().enumerate() {
            cell_quad(a, l, cell, quad(shape.stored()[1]))?;
        }
        read_back(a, l, &mut c)?;
        error_at = c.next - 1;
        let place = [Arg::I(0), Arg::I(0), Arg::I(64), Arg::I(64)];
        let into = [
            Arg::I(GL_DEPTH_COMPONENT),
            Arg::I(GL_UNSIGNED_SHORT),
            Arg::At(depths),
        ];
        gl(a, l, READ_PIXELS, &[&place[..], &into[..]].concat())?;
        finish(a, l)
    });
    let mut cpu = boot(exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + RESULTS + 4 * error_at), 0, "glGetError");
    let depth = |x: u32, y: u32| {
        let at = 2 * (y * 64 + x);
        peek(&cpu, data + depths + (at & !3)) >> (8 * (at & 3)) & 0xFFFF
    };
    let mut wrong = Vec::new();
    let mut cell = 0;
    for (g, group) in groups.iter().enumerate() {
        for (s, shape) in group.shapes.iter().enumerate() {
            let x = cell % 4 * 16 + shape.pixel[0];
            let y = cell / 4 * 16 + shape.pixel[1];
            cell += 1;
            let what = match pixel(&cpu, data, x, y) {
                [255, 0, 0] => continue,
                [0, 0, 255] => "too near".to_string(),
                [255, 255, 0] => "too far, or not drawn".to_string(),
                [0, 0, 0] => "not drawn".to_string(),
                other => format!("{other:?}"),
            };
            wrong.push(format!(
                "group {g} ({:X?} on, mode {:X}, offset {:?}), shape {s}: {what}, \
                 depth {} of {:?}, {shape:?}",
                group.on,
                group.mode,
                group.offset,
                depth(x, y),
                shape.stored()
            ));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    cpu
}

/// `check_offsets` on `card`, in a folder of the name `test`.
fn offsets_on(test: &str, card: Draws, flat: bool, groups: &[OffsetGroup]) -> Box<Cpu> {
    let cpu = check_offsets(|exe| machine_on(test, card, exe), flat, groups);
    card_drew(&cpu, card);
    cpu
}

/// Offsets of units alone. With a factor of 0, o is `units` steps.
fn units() -> Vec<OffsetGroup> {
    let near = [10.25, 0.0, 0.0];
    let far = [65530.25, 0.0, 0.0];
    let mut groups: Vec<OffsetGroup> = [1, -1, 2, -2, 17, -17, 40, -40, 32767, -32767]
        .map(|units: i32| filled([0.0, units as f32], &[Shape::quad(units)]))
        .into();
    // Past an end of the range: 10 - 40 is 0 and 65530 + 40 is 65535,
    // where the polygon is drawn all the same. The other way from the
    // end they move by all of it.
    groups.push(filled(
        [0.0, -40.0],
        &[Shape::quad(-40).at(near), Shape::quad(-40).at(far)],
    ));
    groups.push(filled(
        [0.0, 40.0],
        &[Shape::quad(40).at(near), Shape::quad(40).at(far)],
    ));
    groups.push(filled([0.0, 0.0], &[Shape::quad(0)]));
    groups
}

#[test]
fn polygon_offset_units_on_a_voodoo3_move_a_polygon_by_steps() {
    offsets_on("offset_units", Draws::Voodoo3, false, &units());
}

/// Offsets with a factor. All but the flat polygons change by 10 steps
/// a pixel along one axis and not along the other, so m is 10 by both
/// of its formulas and o is 10 * factor + units.
fn factors() -> Vec<OffsetGroup> {
    let right = [MIDDLE, 10.0, 0.0];
    let left = [MIDDLE, -10.0, 0.0];
    let up = [MIDDLE, 0.0, 10.0];
    let sloped = |moved: i32| Shape::quad(moved).at(right);
    // A whole number of units below; the fraction is up to rounding.
    let between = |low: i32, high: i32| Shape {
        moved: [low, high],
        ..sloped(0)
    };
    vec![
        // m is never negative: the way the depth changes doesn't count.
        filled(
            [1.0, 0.0],
            &[
                sloped(10),
                Shape::quad(10).at(left),
                Shape::quad(10).at(up),
                // m is 0.
                Shape::quad(0),
            ],
        ),
        filled([-1.0, 0.0], &[sloped(-10), Shape::quad(0)]),
        filled([1.0, 1.0], &[sloped(11)]),
        filled([-1.0, -1.0], &[sloped(-11), Shape::quad(-1)]),
        // Opposite signs: 10 - 2 and -10 + 2, and where m is 0 the units
        // alone.
        filled([1.0, -2.0], &[sloped(8), Shape::quad(-2)]),
        filled([-1.0, 2.0], &[sloped(-8), Shape::quad(2)]),
        // 10.4 and -9.6. 0.4 is no whole unit.
        filled([1.0, 0.4], &[between(10, 11)]),
        filled([-1.0, 0.4], &[between(-10, -9)]),
    ]
}

#[test]
fn polygon_offset_factors_on_a_voodoo3_move_a_polygon_by_its_slope() {
    offsets_on("offset_factors", Draws::Voodoo3, false, &factors());
}

#[test]
fn polygon_offset_factors_on_a_voodoo2_move_a_polygon_by_its_slope() {
    let boot = |exe| machine_with("offset_factors_voodoo2", Some(Board::Voodoo2), exe);
    check_offsets(boot, false, &factors());
}

/// Offsets of opposite signs on polygons that end at a limit of the
/// range, a pixel between their ends, and how far it moves.
///
/// The first rises by 10 steps a pixel from 65435 at 1.875 to 65535 at
/// 11.875. At 7.5 it is 65435 + 5.625 * 10 = 65491.25. The factor 1 and
/// -8 units make o 10 - 8 = 2. Limiting the pixel's depth after the
/// offset gives 65493.25, 2 steps on. Limiting the vertices', which the
/// specification allows too, gives 65437 and 65535, so 9.8 a pixel, and
/// 65437 + 5.625 * 9.8 = 65492.125, 1 step on.
///
/// The second falls from 100 at 1.625 to 0 at 11.625, and its o is
/// -10 + 8 = -2. At 7.5 it is 4.125 * 10 = 41.25, and then 39.25, 2
/// steps back, or 4.125 * 9.8 = 40.425, 1 step back.
///
/// The specification allows both, so 0 to 2 steps are right. The way the
/// offset doesn't go is wrong for either.
fn at_the_limits() -> Vec<OffsetGroup> {
    let shape = |x: [f64; 2], depth: [f64; 3], moved: [i32; 2]| Shape {
        x,
        depth,
        moved,
        ..Shape::new(GL_QUADS, [7, 11], 0)
    };
    let [first, second] = [[0, 2], [-2, 0]];
    let far = [65435.0 - 18.75, 10.0, 0.0];
    let near = [116.25, -10.0, 0.0];
    vec![
        filled([1.0, -8.0], &[shape([1.875, 11.875], far, first)]),
        filled([-1.0, 8.0], &[shape([1.625, 11.625], near, second)]),
    ]
}

#[test]
fn polygon_offset_at_the_depth_limits_goes_the_right_way_on_a_voodoo3() {
    offsets_on("offset_limits", Draws::Voodoo3, false, &at_the_limits());
}

/// Which primitives the offset moves: polygons, by the switch of the
/// mode they are drawn in. With 4 units o is 4, and with a factor of 1
/// and a slope of 10 it is 10.
fn primitives_and_modes() -> Vec<OffsetGroup> {
    let group = |on: &[u32], mode, offset, shapes: &[Shape]| OffsetGroup {
        on: on.to_vec(),
        mode,
        offset,
        shapes: shapes.to_vec(),
    };
    let units = [0.0, 4.0];
    let line = Shape::new(GL_LINES, [8, 8], 0);
    let point = Shape::new(GL_POINTS, [8, 8], 0);
    let filled = Shape::quad;
    // The quad's lower edge, and its lower left corner.
    let edge = |moved| Shape::new(GL_QUADS, [8, 8], moved);
    let corner = |moved| Shape::new(GL_QUADS, [1, 8], moved);
    let right = [MIDDLE, 10.0, 0.0];
    let triangle = Shape::new(GL_TRIANGLES, [8, 8], 10).at(right);
    vec![
        // With nothing set between them, lines and points stay where
        // they are after a polygon and before one.
        group(
            &[OFFSET_FILL, OFFSET_LINE, OFFSET_POINT],
            GL_FILL,
            units,
            &[filled(4), line, point, filled(4)],
        ),
        // Each mode has its own switch.
        group(&[OFFSET_LINE], GL_LINE, units, &[edge(4)]),
        group(&[OFFSET_POINT], GL_POINT, units, &[corner(4)]),
        group(&[OFFSET_FILL, OFFSET_POINT], GL_LINE, units, &[edge(0)]),
        group(&[OFFSET_FILL, OFFSET_LINE], GL_POINT, units, &[corner(0)]),
        group(&[OFFSET_LINE, OFFSET_POINT], GL_FILL, units, &[filled(0)]),
        // A polygon drawn as lines or points moves by its own slope.
        group(
            &[OFFSET_LINE],
            GL_LINE,
            [1.0, 0.0],
            &[edge(10).at(right), triangle],
        ),
        group(
            &[OFFSET_POINT],
            GL_POINT,
            [1.0, 0.0],
            &[corner(10).at(right)],
        ),
    ]
}

#[test]
fn polygon_offset_on_a_voodoo3_moves_polygons_by_their_modes_switch() {
    let groups = primitives_and_modes();
    offsets_on("offset_modes", Draws::Voodoo3, false, &groups);
}

/// Line strips and loops are lines: with every switch on, only the
/// polygon between them moves. Both go along row 8, and round a quad's
/// place from there.
#[test]
fn polygon_offset_leaves_line_strips_and_loops_where_they_are() {
    const GL_LINE_LOOP: u32 = 2;
    const GL_LINE_STRIP: u32 = 3;
    let group = OffsetGroup {
        on: vec![OFFSET_FILL, OFFSET_LINE, OFFSET_POINT],
        mode: GL_FILL,
        offset: [0.0, 4.0],
        shapes: vec![
            Shape::new(GL_LINE_STRIP, [8, 8], 0),
            Shape::quad(4),
            Shape::new(GL_LINE_LOOP, [8, 8], 0),
        ],
    };
    let groups = [group];
    offsets_on("offset_strips", Draws::Voodoo3, false, &groups);
}

/// A sloped quad whose factor's part and units are both past 32767 and
/// mostly cancel out.
///
/// It is drawn at window z 0.5 + 2^-18 + x * 2^-16. The positions are
/// halves of a pixel, and a float holds these depths exactly, as it does
/// the z that OpenGL takes, 2^-17 + x * 2^-15. A rounded slope, multiplied
/// by the factor, could be off by many steps. m is 2^-16 of the range, so
/// with the factor 39000 and -40000 units
///
///   o = 39000 * 65535 / 65536 - 40000 = -1000.595 steps
///
/// The fraction is up to rounding, as in `factors`. At 8.5 the depth is
/// 32767.5 + 65535 / 2^18 + 8.5 * 65535 / 65536 = 32776.25 steps, and
/// with o 31775.65.
fn past_the_card() -> Vec<OffsetGroup> {
    let step = 65535.0 / 65536.0;
    let start = 32767.5 + step / 4.0;
    let shape = Shape {
        moved: [-1001, -1000],
        ..Shape::quad(0).at([start, step, 0.0])
    };
    vec![filled([39000.0, -40000.0], &[shape])]
}

/// Units at both ends of a 3dfx card's 16-bit bias, and past them. With a
/// factor of 0, o is `units` steps, and on a slope of 10 it is
/// 10 * factor + units. Near an end of the range, the polygon stops there.
fn large_units() -> Vec<OffsetGroup> {
    let near = [10.25, 0.0, 0.0];
    let far = [65530.25, 0.0, 0.0];
    // 95.25 and 65385.25 at the pixel, and inside the range at the edges.
    let near_slope = [10.25, 10.0, 0.0];
    let far_slope = [65300.25, 10.0, 0.0];
    let one = |offset: [f32; 2], moved: i32, depth: [f64; 3]| {
        filled(offset, &[Shape::quad(moved).at(depth)])
    };
    vec![
        // The last that fits and the first that doesn't, both ways.
        one([0.0, -32768.0], -32768, far),
        one([0.0, -32769.0], -32769, far),
        one([0.0, 32767.0], 32767, near),
        one([0.0, 32768.0], 32768, near),
        one([0.0, 32769.0], 32769, near),
        // Away from both ends, before and after.
        one([0.0, -40000.0], -40000, [50000.25, 0.0, 0.0]),
        one([0.0, 40000.0], 40000, [15000.25, 0.0, 0.0]),
        // From one end to the other.
        one([0.0, -65535.0], -65535, [65535.0, 0.0, 0.0]),
        one([0.0, 65535.0], 65535, [0.0, 0.0, 0.0]),
        // Past an end: the polygon is drawn there.
        one([0.0, -1e9], -1_000_000_000, far),
        one([0.0, f32::MAX], i32::MAX - 65535, near),
        one([0.0, f32::NEG_INFINITY], -1_000_000_000, far),
        // The slope and the units, of one sign and of opposite ones.
        one([1.0, 32768.0], 32778, near_slope),
        one([-1.0, -32769.0], -32779, far_slope),
        one([1.0, -32769.0], -32759, far_slope),
        one([-1.0, 32768.0], 32758, near_slope),
    ]
}

#[test]
fn a_polygon_offset_past_the_cards_bias_on_a_voodoo3_moves_a_polygon_by_all_of_it() {
    let groups = [past_the_card(), large_units()];
    for (n, groups) in groups.iter().enumerate() {
        let name = format!("offset_past_{n}");
        offsets_on(&name, Draws::Voodoo3, false, groups);
    }
}
