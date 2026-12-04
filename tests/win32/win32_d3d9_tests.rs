//! The built-in Windows' Direct3D 9 (D3D9.DLL): a Win32 program on a
//! ToadForce asks IDirect3D9 about the adapter, makes a device with
//! mixed vertex processing, clears through a scissor rectangle, and
//! draws a quad with an FVF code, one with a vertex declaration that no
//! FVF code says, in hardware, and the same quad again through a vs_1_1
//! vertex shader that moves it and colours it. It reads the back
//! buffer, asks an event query, records the scissor rectangle in a
//! state block, and sets 512 vertex shader constants, which a mixed
//! device takes in hardware too, and 256 integer ones. It makes the
//! shader validator D3DX uses, asks it for IUnknown, and has it pass a
//! shader's version token. Last, in software vertex processing,
//! ProcessVertices runs the vertex shader on the quad into a buffer of
//! screen vertices. The program is made as in win32_d3d_tests.rs, whose
//! helpers it uses.

use super::win32_d3d_tests::{
    Arg, Calls, DONE, RESULTS, copy, finish, machine_toadforce, peek, program, put_f32s, put32,
    results, run_until_done,
};
use iced_x86::code_asm::*;

// The data's layout. DONE and RESULTS are the helpers'.
const HWND: u32 = 0x00;
const D3D: u32 = 0x04;
const DEVICE: u32 = 0x08;
const BACK: u32 = 0x0C;
const QUERY: u32 = 0x10;
const DECL: u32 = 0x14;
const LOCKED: u32 = 0x18;
const EVENT: u32 = 0x20;
const FVF_OUT: u32 = 0x24;
const BLOCK: u32 = 0x28;
const NO_QUERY: u32 = 0x2C;
const SCISSOR_OUT: u32 = 0x30;
const BLOCK_OUT: u32 = 0x40;
const PIXELS: u32 = 0x50;
const CONSTANT_OUT: u32 = 0x70;
const VS: u32 = 0x80;
const VS_OUT: u32 = 0x84;
const VALIDATOR: u32 = 0x88;
const VALIDATOR_OUT: u32 = 0x8C;
/// IID_IUnknown.
const IUNKNOWN: u32 = 0x90;
/// The vertex buffers ProcessVertices reads and writes, and the first
/// two vertices it wrote.
const SOURCE: u32 = 0xA0;
const DEST: u32 = 0xA4;
/// Below the helpers' DONE, at 0xF0.
const PROCESSED: u32 = 0xC0;
const CLASS: u32 = 0x100;
const PRESENT: u32 = 0x120;
const SCISSOR: u32 = 0x160;
const SCISSOR1: u32 = 0x170;
const ELEMENTS: u32 = 0x180;
const QUAD_FVF: u32 = 0x200;
const QUAD_DECL: u32 = 0x300;
const IDENTIFIER: u32 = 0x400;
const CAPS: u32 = 0x900;
/// The mixed device's own caps.
const DEVICE_CAPS: u32 = 0xB00;
/// 512 vertex shader constants, register 95 of them 1, 2, 3, 4: the
/// last that the device keeps.
const CONSTANTS: u32 = 0x2000;
const CONSTANT_COUNT: u32 = 512;
/// An index into RESULTS: how many calls the program made.
const CALLS: u32 = 0x3F0;
/// The vertex shader's function, and its constants c0 and c1, after
/// the helpers' RESULTS and the constants.
const SHADER: u32 = 0x4000;
const SHADER_CONSTANTS: u32 = 0x4100;
const DATA_SIZE: usize = 0x5000;

// Methods' places in their vtables.
const D3D9_GET_ADAPTER_IDENTIFIER: u32 = 5;
const D3D9_GET_ADAPTER_MODE_COUNT: u32 = 6;
const D3D9_CHECK_DEVICE_FORMAT: u32 = 10;
const D3D9_GET_DEVICE_CAPS: u32 = 14;
const D3D9_CREATE_DEVICE: u32 = 16;
const DEV_PRESENT: u32 = 17;
const DEV_GET_BACK_BUFFER: u32 = 18;
const DEV_GET_DEVICE_CAPS: u32 = 7;
const DEV_BEGIN_SCENE: u32 = 41;
const DEV_END_SCENE: u32 = 42;
const DEV_CLEAR: u32 = 43;
const DEV_CREATE_VERTEX_BUFFER: u32 = 26;
const DEV_SET_RENDER_STATE: u32 = 57;
const DEV_BEGIN_STATE_BLOCK: u32 = 60;
const DEV_END_STATE_BLOCK: u32 = 61;
const DEV_SET_SCISSOR_RECT: u32 = 75;
const DEV_GET_SCISSOR_RECT: u32 = 76;
const DEV_SET_SOFTWARE_VERTEX_PROCESSING: u32 = 77;
const DEV_DRAW_PRIMITIVE_UP: u32 = 83;
const DEV_PROCESS_VERTICES: u32 = 85;
const DEV_CREATE_VERTEX_DECLARATION: u32 = 86;
const DEV_SET_VERTEX_DECLARATION: u32 = 87;
const DEV_SET_FVF: u32 = 89;
const DEV_GET_FVF: u32 = 90;
const DEV_CREATE_VERTEX_SHADER: u32 = 91;
const DEV_SET_VERTEX_SHADER: u32 = 92;
const DEV_GET_VERTEX_SHADER: u32 = 93;
const DEV_SET_VERTEX_SHADER_CONSTANT_F: u32 = 94;
const DEV_GET_VERTEX_SHADER_CONSTANT_F: u32 = 95;
const DEV_SET_VERTEX_SHADER_CONSTANT_I: u32 = 96;
const DEV_SET_STREAM_SOURCE: u32 = 100;
const DEV_SET_PIXEL_SHADER_CONSTANT_I: u32 = 111;
const DEV_CREATE_QUERY: u32 = 118;
const SURF_LOCK_RECT: u32 = 13;
const SURF_UNLOCK_RECT: u32 = 14;
const QUERY_ISSUE: u32 = 6;
const QUERY_GET_DATA: u32 = 7;
const BLOCK_APPLY: u32 = 5;
const VB_LOCK: u32 = 11;
const VB_UNLOCK: u32 = 12;

const D3D_SDK_VERSION: u32 = 32;
const D3DDEVTYPE_HAL: u32 = 1;
const D3DCREATE_MIXED_VERTEXPROCESSING: u32 = 0x80;
const D3DFMT_R5G6B5: u32 = 23;
const D3DFMT_A8R8G8B8: u32 = 21;
const D3DFMT_D24S8: u32 = 75;
const D3DSWAPEFFECT_DISCARD: u32 = 1;
const D3DPOOL_SYSTEMMEM: u32 = 2;
const D3DPRESENTFLAG_LOCKABLE_BACKBUFFER: u32 = 1;
const D3DUSAGE_AUTOGENMIPMAP: u32 = 0x400;
const D3DUSAGE_QUERY_FILTER: u32 = 0x2_0000;
const D3DRTYPE_TEXTURE: u32 = 3;
const D3DENUM_WHQL_LEVEL: u32 = 2;
const D3DRS_LIGHTING: u32 = 137;
const D3DRS_SCISSORTESTENABLE: u32 = 174;
const D3DPT_TRIANGLELIST: u32 = 4;
const D3DQUERYTYPE_EVENT: u32 = 8;
const D3DQUERYTYPE_OCCLUSION: u32 = 9;
const D3DISSUE_END: u32 = 1;
const D3DGETDATA_FLUSH: u32 = 1;
const D3DOK_NOAUTOGEN: u32 = 0x0876_086F;
const D3DERR_NOTAVAILABLE: u32 = 0x8876_086A;
const D3DERR_INVALIDCALL: u32 = 0x8876_086C;
/// XYZRHW with a diffuse colour.
const FVF_SCREEN: u32 = 0x44;
const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;

const USER32: (&str, &[&str]) = ("USER32.DLL", &["CreateWindowExA"]);
const D3D9: (&str, &[&str]) = (
    "D3D9.DLL",
    &["Direct3DCreate9", "Direct3DShaderValidatorCreate9"],
);
const CREATE_WINDOW: usize = 0;
const DIRECT3D_CREATE9: usize = 1;
const SHADER_VALIDATOR_CREATE9: usize = 2;
const VALIDATOR_QUERY_INTERFACE: u32 = 0;
const VALIDATOR_RELEASE: u32 = 2;
const VALIDATOR_BEGIN: u32 = 3;
const VALIDATOR_INSTRUCTION: u32 = 4;
const VALIDATOR_END: u32 = 5;

/// The pixels the program reads: x and y in the back buffer.
const READ: [(u32, u32); 5] = [(16, 16), (100, 16), (220, 30), (480, 360), (100, 400)];

/// D3DVERTEXELEMENT9: stream, offset, type, method, usage and usage
/// index.
fn element(d: &mut [u8], at: u32, e: (u16, u16, u8, u8, u8, u8)) {
    let (stream, offset, kind, method, usage, index) = e;
    put32(d, at, stream as u32 | (offset as u32) << 16);
    put32(d, at + 4, u32::from_le_bytes([kind, method, usage, index]));
}

/// The program, with the data's layout above.
fn device_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    d[CLASS as usize..CLASS as usize + 7].copy_from_slice(b"Static\0");
    // D3DPRESENT_PARAMETERS: 640x480 R5G6B5 in full screen, one back
    // buffer that can be locked, and a depth buffer with a stencil. The
    // window is set by the program.
    let present = [640, 480, D3DFMT_R5G6B5, 1, 0, 0, D3DSWAPEFFECT_DISCARD];
    for (i, v) in present.iter().enumerate() {
        put32(&mut d, PRESENT + 4 * i as u32, *v);
    }
    put32(&mut d, PRESENT + 36, 1);
    put32(&mut d, PRESENT + 40, D3DFMT_D24S8);
    put32(&mut d, PRESENT + 44, D3DPRESENTFLAG_LOCKABLE_BACKBUFFER);
    // The scissor rectangles: the top left 32 by 32 pixels, and another
    // that a state block records.
    for (i, v) in [0, 0, 32, 32].into_iter().enumerate() {
        put32(&mut d, SCISSOR + 4 * i as u32, v);
    }
    for (i, v) in [8, 4, 300, 200].into_iter().enumerate() {
        put32(&mut d, SCISSOR1 + 4 * i as u32, v);
    }
    // A white quad of 64 by 32 pixels at (200, 16) on the screen, XYZRHW
    // and a diffuse colour; two triangles, clockwise.
    let corners = [
        [0.0, 0.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
    ];
    for (i, [x, y]) in corners.into_iter().enumerate() {
        let at = QUAD_FVF + 20 * i as u32;
        put_f32s(&mut d, at, &[200.0 + 64.0 * x, 16.0 + 32.0 * y, 0.5, 1.0]);
        put32(&mut d, at + 16, 0xFFFF_FFFF);
    }
    // A green quad in the bottom right quarter of the clip space, the
    // colour before the position: no FVF code orders them so. The
    // device's transforms are the identity.
    for (i, [x, y]) in corners.into_iter().enumerate() {
        let at = QUAD_DECL + 16 * i as u32;
        put32(&mut d, at, 0xFF00_FF00);
        put_f32s(&mut d, at + 4, &[x, -y, 0.5]);
    }
    // D3DDECLTYPE_D3DCOLOR (4) as D3DDECLUSAGE_COLOR (10), then FLOAT3
    // (2) as POSITION (0), and D3DDECL_END.
    element(&mut d, ELEMENTS, (0, 0, 4, 0, 10, 0));
    element(&mut d, ELEMENTS + 8, (0, 4, 2, 0, 0, 0));
    element(&mut d, ELEMENTS + 16, (0xFF, 0, 17, 0, 0, 0));
    put_f32s(&mut d, CONSTANTS + 16 * 95, &[1.0, 2.0, 3.0, 4.0]);
    d[IUNKNOWN as usize + 8] = 0xC0;
    d[IUNKNOWN as usize + 15] = 0x46;
    // vs_1_1: dcl_color v0, dcl_position v1, add oPos, v1, c0, and
    // mov oD0, c1. The inputs are in the other order from the
    // fixed-function registers', so the DCLs decide where they go. c0
    // moves the quad to the bottom left quarter, c1 makes it magenta.
    let function = [
        0xFFFE_0101,
        0x1F,
        0x8000_000A,
        0x900F_0000,
        0x1F,
        0x8000_0000,
        0x900F_0001,
        0x02,
        0xC00F_0000,
        0x90E4_0001,
        0xA0E4_0000,
        0x01,
        0xD00F_0000,
        0xA0E4_0001,
        0xFFFF,
    ];
    for (i, w) in function.into_iter().enumerate() {
        put32(&mut d, SHADER + 4 * i as u32, w);
    }
    put_f32s(&mut d, SHADER_CONSTANTS, &[-1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0]);
    program(&[USER32, D3D9], &d, |a, l| {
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
                Arg::I(640),
                Arg::I(480),
                Arg::I(0),
                Arg::I(0),
                Arg::I(0x40_0000),
                Arg::I(0),
            ],
        )?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        a.mov(dword_ptr(l.at(PRESENT + 28)), eax)?;
        c.api(a, l, DIRECT3D_CREATE9, &[Arg::I(D3D_SDK_VERSION)])?;
        a.mov(dword_ptr(l.at(D3D)), eax)?;
        let identifier = [Arg::I(0), Arg::I(D3DENUM_WHQL_LEVEL), Arg::At(IDENTIFIER)];
        c.com(a, l, D3D, D3D9_GET_ADAPTER_IDENTIFIER, &identifier)?;
        let count = [Arg::I(0), Arg::I(D3DFMT_R5G6B5)];
        c.com(a, l, D3D, D3D9_GET_ADAPTER_MODE_COUNT, &count)?;
        for usage in [D3DUSAGE_AUTOGENMIPMAP, D3DUSAGE_QUERY_FILTER] {
            let args = [
                Arg::I(0),
                Arg::I(D3DDEVTYPE_HAL),
                Arg::I(D3DFMT_R5G6B5),
                Arg::I(usage),
                Arg::I(D3DRTYPE_TEXTURE),
                Arg::I(D3DFMT_A8R8G8B8),
            ];
            c.com(a, l, D3D, D3D9_CHECK_DEVICE_FORMAT, &args)?;
        }
        let caps = [Arg::I(0), Arg::I(D3DDEVTYPE_HAL), Arg::At(CAPS)];
        c.com(a, l, D3D, D3D9_GET_DEVICE_CAPS, &caps)?;
        c.com(
            a,
            l,
            D3D,
            D3D9_CREATE_DEVICE,
            &[
                Arg::I(0),
                Arg::I(D3DDEVTYPE_HAL),
                Arg::Val(HWND),
                Arg::I(D3DCREATE_MIXED_VERTEXPROCESSING),
                Arg::At(PRESENT),
                Arg::At(DEVICE),
            ],
        )?;
        let state = |a: &mut CodeAssembler, c: &mut Calls, s: u32, v: u32| {
            c.com(a, l, DEVICE, DEV_SET_RENDER_STATE, &[Arg::I(s), Arg::I(v)])
        };
        let clear = |a: &mut CodeAssembler, c: &mut Calls, flags: u32, color: u32| {
            let args = [
                Arg::I(0),
                Arg::I(0),
                Arg::I(flags),
                Arg::I(color),
                Arg::I(1.0f32.to_bits()),
                Arg::I(0),
            ];
            c.com(a, l, DEVICE, DEV_CLEAR, &args)
        };
        let draw = |a: &mut CodeAssembler, c: &mut Calls, quad: u32, stride: u32| {
            let args = [
                Arg::I(D3DPT_TRIANGLELIST),
                Arg::I(2),
                Arg::At(quad),
                Arg::I(stride),
            ];
            c.com(a, l, DEVICE, DEV_DRAW_PRIMITIVE_UP, &args)
        };
        // Blue, the farthest depth and a stencil of 0; then red through
        // the scissor rectangle.
        clear(a, &mut c, 7, 0xFF00_00FF)?;
        c.com(a, l, DEVICE, DEV_SET_SCISSOR_RECT, &[Arg::At(SCISSOR)])?;
        state(a, &mut c, D3DRS_SCISSORTESTENABLE, 1)?;
        clear(a, &mut c, 1, 0xFFFF_0000)?;
        state(a, &mut c, D3DRS_SCISSORTESTENABLE, 0)?;
        c.com(a, l, DEVICE, DEV_GET_SCISSOR_RECT, &[Arg::At(SCISSOR_OUT)])?;
        state(a, &mut c, D3DRS_LIGHTING, 0)?;
        c.com(a, l, DEVICE, DEV_BEGIN_SCENE, &[])?;
        c.com(a, l, DEVICE, DEV_SET_FVF, &[Arg::I(FVF_SCREEN)])?;
        c.com(a, l, DEVICE, DEV_GET_FVF, &[Arg::At(FVF_OUT)])?;
        draw(a, &mut c, QUAD_FVF, 20)?;
        let create = [Arg::At(ELEMENTS), Arg::At(DECL)];
        c.com(a, l, DEVICE, DEV_CREATE_VERTEX_DECLARATION, &create)?;
        c.com(a, l, DEVICE, DEV_SET_VERTEX_DECLARATION, &[Arg::Val(DECL)])?;
        draw(a, &mut c, QUAD_DECL, 16)?;
        let create = [Arg::At(SHADER), Arg::At(VS)];
        c.com(a, l, DEVICE, DEV_CREATE_VERTEX_SHADER, &create)?;
        let constants = [Arg::I(0), Arg::At(SHADER_CONSTANTS), Arg::I(2)];
        c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER_CONSTANT_F, &constants)?;
        c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER, &[Arg::Val(VS)])?;
        c.com(a, l, DEVICE, DEV_GET_VERTEX_SHADER, &[Arg::At(VS_OUT)])?;
        draw(a, &mut c, QUAD_DECL, 16)?;
        c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER, &[Arg::I(0)])?;
        c.com(a, l, DEVICE, DEV_END_SCENE, &[])?;
        let back = [Arg::I(0), Arg::I(0), Arg::I(0), Arg::At(BACK)];
        c.com(a, l, DEVICE, DEV_GET_BACK_BUFFER, &back)?;
        let lock = [Arg::At(LOCKED), Arg::I(0), Arg::I(0)];
        c.com(a, l, BACK, SURF_LOCK_RECT, &lock)?;
        for (i, (x, y)) in READ.into_iter().enumerate() {
            a.mov(eax, dword_ptr(l.at(LOCKED)))?;
            a.imul_3(eax, eax, y as i32)?;
            a.add(eax, dword_ptr(l.at(LOCKED + 4)))?;
            a.movzx(eax, word_ptr(eax + 2 * x))?;
            a.mov(dword_ptr(l.at(PIXELS + 4 * i as u32)), eax)?;
        }
        c.com(a, l, BACK, SURF_UNLOCK_RECT, &[])?;
        // An event query, and an occlusion query the card hasn't.
        let query = [Arg::I(D3DQUERYTYPE_EVENT), Arg::At(QUERY)];
        c.com(a, l, DEVICE, DEV_CREATE_QUERY, &query)?;
        c.com(a, l, QUERY, QUERY_ISSUE, &[Arg::I(D3DISSUE_END)])?;
        let get = [Arg::At(EVENT), Arg::I(4), Arg::I(D3DGETDATA_FLUSH)];
        c.com(a, l, QUERY, QUERY_GET_DATA, &get)?;
        let query = [Arg::I(D3DQUERYTYPE_OCCLUSION), Arg::At(NO_QUERY)];
        c.com(a, l, DEVICE, DEV_CREATE_QUERY, &query)?;
        let present = [Arg::I(0), Arg::I(0), Arg::I(0), Arg::I(0)];
        c.com(a, l, DEVICE, DEV_PRESENT, &present)?;
        // A state block records the second scissor rectangle, and gives
        // it back over the first.
        c.com(a, l, DEVICE, DEV_BEGIN_STATE_BLOCK, &[])?;
        c.com(a, l, DEVICE, DEV_SET_SCISSOR_RECT, &[Arg::At(SCISSOR1)])?;
        c.com(a, l, DEVICE, DEV_END_STATE_BLOCK, &[Arg::At(BLOCK)])?;
        c.com(a, l, DEVICE, DEV_SET_SCISSOR_RECT, &[Arg::At(SCISSOR)])?;
        c.com(a, l, BLOCK, BLOCK_APPLY, &[])?;
        c.com(a, l, DEVICE, DEV_GET_SCISSOR_RECT, &[Arg::At(BLOCK_OUT)])?;
        // A mixed device has software vertex processing's 8192 vertex
        // shader constants whichever way it processes vertices: 512 are
        // taken in hardware, and registers 8191 and 8192 are refused in
        // software.
        let set = [Arg::I(0), Arg::At(CONSTANTS), Arg::I(CONSTANT_COUNT)];
        c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER_CONSTANT_F, &set)?;
        let software = [Arg::I(1)];
        c.com(a, l, DEVICE, DEV_SET_SOFTWARE_VERTEX_PROCESSING, &software)?;
        let past = [Arg::I(8191), Arg::At(CONSTANTS), Arg::I(2)];
        c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER_CONSTANT_F, &past)?;
        let get = [Arg::I(95), Arg::At(CONSTANT_OUT), Arg::I(1)];
        c.com(a, l, DEVICE, DEV_GET_VERTEX_SHADER_CONSTANT_F, &get)?;
        // And vs_2_sw's 2048 integer constants, where the pixel shader
        // keeps ps_2_0's 16.
        let ints = [Arg::I(0), Arg::At(CONSTANTS), Arg::I(256)];
        c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER_CONSTANT_I, &ints)?;
        let pixel_ints = [Arg::I(0), Arg::At(CONSTANTS), Arg::I(17)];
        c.com(a, l, DEVICE, DEV_SET_PIXEL_SHADER_CONSTANT_I, &pixel_ints)?;
        // D3DX's shader validator. Its IUnknown is itself, with a
        // second reference, which Release gives back. It passes the
        // shader's version token.
        c.api(a, l, SHADER_VALIDATOR_CREATE9, &[])?;
        a.mov(dword_ptr(l.at(VALIDATOR)), eax)?;
        let unknown = [Arg::At(IUNKNOWN), Arg::At(VALIDATOR_OUT)];
        c.com(a, l, VALIDATOR, VALIDATOR_QUERY_INTERFACE, &unknown)?;
        c.com(a, l, VALIDATOR, VALIDATOR_RELEASE, &[])?;
        let begin = [Arg::I(0), Arg::I(0), Arg::I(0)];
        c.com(a, l, VALIDATOR, VALIDATOR_BEGIN, &begin)?;
        let tokens = [Arg::I(0), Arg::I(0), Arg::At(SHADER), Arg::I(1)];
        c.com(a, l, VALIDATOR, VALIDATOR_INSTRUCTION, &tokens)?;
        c.com(a, l, VALIDATOR, VALIDATOR_END, &[])?;
        c.com(a, l, VALIDATOR, VALIDATOR_RELEASE, &[])?;
        let device_caps = [Arg::At(DEVICE_CAPS)];
        c.com(a, l, DEVICE, DEV_GET_DEVICE_CAPS, &device_caps)?;
        // ProcessVertices runs the vertex shader on the declaration's
        // quad, in software, into screen vertices.
        for (size, fvf, buffer) in [(96, 0, SOURCE), (120, FVF_SCREEN, DEST)] {
            let args = [
                Arg::I(size),
                Arg::I(0),
                Arg::I(fvf),
                Arg::I(D3DPOOL_SYSTEMMEM),
                Arg::At(buffer),
                Arg::I(0),
            ];
            c.com(a, l, DEVICE, DEV_CREATE_VERTEX_BUFFER, &args)?;
        }
        let lock = [Arg::I(0), Arg::I(0), Arg::At(LOCKED), Arg::I(0)];
        c.com(a, l, SOURCE, VB_LOCK, &lock)?;
        copy(a, l, QUAD_DECL, LOCKED, 96)?;
        c.com(a, l, SOURCE, VB_UNLOCK, &[])?;
        let stream = [Arg::I(0), Arg::Val(SOURCE), Arg::I(0), Arg::I(16)];
        c.com(a, l, DEVICE, DEV_SET_STREAM_SOURCE, &stream)?;
        let constants = [Arg::I(0), Arg::At(SHADER_CONSTANTS), Arg::I(2)];
        c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER_CONSTANT_F, &constants)?;
        c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER, &[Arg::Val(VS)])?;
        let process = [
            Arg::I(0),
            Arg::I(0),
            Arg::I(6),
            Arg::Val(DEST),
            Arg::I(0),
            Arg::I(0),
        ];
        c.com(a, l, DEVICE, DEV_PROCESS_VERTICES, &process)?;
        c.com(a, l, DEST, VB_LOCK, &lock)?;
        a.mov(esi, dword_ptr(l.at(LOCKED)))?;
        a.mov(edi, l.at(PROCESSED) as u32)?;
        a.mov(ecx, 40u32)?;
        a.cld()?;
        a.rep().movsb()?;
        c.com(a, l, DEST, VB_UNLOCK, &[])?;
        a.mov(dword_ptr(l.at(RESULTS + 4 * CALLS)), c.next as i32)?;
        finish(a, l)
    })
}

#[test]
fn a_toadforce_has_a_direct3d_9_device_that_draws_declarations_and_scissors() {
    let (exe, data) = device_program();
    let mut cpu = machine_toadforce("d3d9_device", exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + DONE), 1);
    let calls = peek(&cpu, data + RESULTS + 4 * CALLS);
    let r = results(&cpu, data, calls);
    // CreateWindowExA and Direct3DCreate9 give a handle and a pointer,
    // GetAdapterModeCount a number of modes. CheckDeviceFormat says that
    // the card makes no mipmaps, and filters A8R8G8B8. The occlusion
    // query is refused, and so are vertex shader constants past 8192
    // and pixel shader integer constants past 16. The shader validator
    // is a pointer, and Release gives its count: 1 after the reference
    // QueryInterface added, then 0. Every other call succeeds.
    assert_eq!(r.len(), 67, "results: {r:X?}");
    assert!(r[0] != 0 && r[1] != 0, "results: {r:X?}");
    assert!(r[3] > 0, "no R5G6B5 modes: {r:X?}");
    assert_eq!(r[4..6], [D3DOK_NOAUTOGEN, 0], "results: {r:X?}");
    let refused = 35;
    assert_eq!(r[refused], D3DERR_NOTAVAILABLE, "results: {r:X?}");
    let past = 45;
    assert_eq!(r[past], D3DERR_INVALIDCALL, "results: {r:X?}");
    let pixel_ints = 48;
    assert_eq!(r[pixel_ints], D3DERR_INVALIDCALL, "results: {r:X?}");
    let (validator, released_once) = (49, 51);
    assert_ne!(r[validator], 0, "results: {r:X?}");
    assert_eq!(peek(&cpu, data + VALIDATOR_OUT), r[validator]);
    assert_eq!(r[released_once], 1, "results: {r:X?}");
    let not_hrs = [0, 1, 3, 4, refused, past, pixel_ints, validator];
    for (i, &hr) in r.iter().enumerate() {
        if !not_hrs.contains(&i) && i != released_once {
            assert_eq!(hr, 0, "call {i}: {r:X?}");
        }
    }
    assert_eq!(peek(&cpu, data + NO_QUERY), 0);

    // D3DADAPTER_IDENTIFIER9: a description, the device's name, and a
    // WHQL level.
    let at = |offset: u32| peek(&cpu, data + IDENTIFIER + offset);
    assert_ne!(at(512), 0);
    assert_eq!(at(1024).to_le_bytes(), *b"\\\\.\\");
    assert_eq!(at(1096), 1);

    let caps = |word: u32| peek(&cpu, data + CAPS + 4 * word);
    // D3DPRASTERCAPS_SCISSORTEST, no vertex or pixel shaders in the
    // card, DevCaps2's stream offsets, one adapter in its group, the
    // declaration types and one render target at a time.
    assert_eq!(caps(9) & 0x100_0000, 0x100_0000);
    assert_eq!((caps(49), caps(50), caps(51)), (0, 0, 0));
    assert_eq!(caps(53) & 1, 1);
    assert_eq!((caps(58), caps(59), caps(60)), (1, 0x3FF, 1));
    // The mixed device, asked after SetSoftwareVertexProcessing(TRUE),
    // gives the caps of software vertex processing: vs_3_0 with 8192
    // constants, predication and vs_3_0's depths, and still no pixel
    // shaders.
    let device_caps = |word: u32| peek(&cpu, data + DEVICE_CAPS + 4 * word);
    assert_eq!(
        (device_caps(49), device_caps(50), device_caps(51)),
        (0xFFFE_0300, 8192, 0)
    );
    assert_eq!((62..66).map(device_caps).collect::<Vec<_>>(), [1, 24, 32, 4]);
    assert_eq!(device_caps(74), 512);

    let rect = |at: u32| [0, 4, 8, 12].map(|o| peek(&cpu, data + at + o));
    assert_eq!(rect(SCISSOR_OUT), [0, 0, 32, 32]);
    assert_eq!(rect(BLOCK_OUT), [8, 4, 300, 200]);
    assert_eq!(peek(&cpu, data + FVF_OUT), FVF_SCREEN);
    let vs = peek(&cpu, data + VS);
    assert!(vs != 0 && peek(&cpu, data + VS_OUT) == vs);
    assert_eq!(peek(&cpu, data + EVENT), 1);
    let constant = [0, 4, 8, 12].map(|o| f32::from_bits(peek(&cpu, data + CONSTANT_OUT + o)));
    assert_eq!(constant, [1.0, 2.0, 3.0, 4.0]);

    let pixel = |i: u32| peek(&cpu, data + PIXELS + 4 * i);
    // Red in the scissor rectangle and blue outside it, the white quad
    // of the FVF code, the green one of the declaration, and the
    // magenta one of the vertex shader.
    assert_eq!(
        [pixel(0), pixel(1), pixel(2), pixel(3), pixel(4)],
        [0xF800, 0x001F, 0xFFFF, 0x07E0, 0xF81F]
    );
    let counts = cpu.bus.toadforce.as_ref().expect("a ToadForce").counts();
    assert_eq!(counts.rejected, 0);
    assert_eq!(counts.draws, 3);

    // ProcessVertices wrote what the shader made of the quad's first
    // two corners, (0, 0) and (1, 0) moved left by one, on the 640x480
    // viewport: x, y, z and 1/w, and magenta.
    let word = |i: u32| peek(&cpu, data + PROCESSED + 4 * i);
    let vertex = |v: u32| {
        let f = |i: u32| f32::from_bits(word(5 * v + i));
        ([f(0), f(1), f(2), f(3)], word(5 * v + 4))
    };
    assert_eq!(vertex(0), ([0.0, 240.0, 0.5, 1.0], 0xFFFF_00FF));
    assert_eq!(vertex(1), ([320.0, 240.0, 0.5, 1.0], 0xFFFF_00FF));
}
