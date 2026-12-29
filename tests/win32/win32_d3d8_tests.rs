//! The built-in Windows' Direct3D 8 (D3D8.DLL): Win32 programs that make
//! a device with software vertex processing on the Voodoo3's HAL and put
//! vertices through geometry blending with ProcessVertices, as Max Payne
//! draws its characters: XYZB FVFs with D3DFVF_LASTBETA_UBYTE4, the
//! world matrices weighed by the vertex's weights, indexed or not. The
//! programs are made as in win32_d3d_tests.rs, whose helpers they use.
//! On a ToadForce a program makes a device with hardware vertex
//! processing and a depth buffer with a stencil, and draws with a
//! compressed texture and the stencil test.

use super::win32_d3d_tests::{
    Arg, Calls, DONE, Layout, RESULTS, copy, finish, machine, machine_toadforce,
    machine_toadforce_on, peek, peek_f32, program, put_f32s, put32, results, run_until_done,
};
use iced_x86::code_asm::*;

// The data's layout. DONE and RESULTS are the helpers'.
const HWND: u32 = 0x00;
const D3D: u32 = 0x04;
const DEVICE: u32 = 0x08;
const SOURCE: u32 = 0x0C;
const SOURCE1: u32 = 0x10;
const DEST: u32 = 0x14;
const LOCKED: u32 = 0x18;
const CLASS: u32 = 0x100;
const PRESENT: u32 = 0x120;
const VIEW: u32 = 0x160;
const LIGHT: u32 = 0x180;
const MATERIAL: u32 = 0x200;
/// The world matrices the program sets: 0, 1, 5 and 9.
const MATRICES: u32 = 0x300;
const VERTICES: u32 = 0x400;
const VERTICES1: u32 = 0x480;
/// The adapter's D3DCAPS8, and then the device's.
const CAPS: u32 = 0x600;
const DEVICE_CAPS: u32 = 0x700;
/// Where, among the results, the program keeps how many calls it made.
const CALLS: u32 = 0x3F0;
const DATA_SIZE: usize = 0x2000;

// Methods' places in their vtables.
const D3D8_GET_DEVICE_CAPS: u32 = 13;
const D3D8_CREATE_DEVICE: u32 = 15;
const DEV_GET_DEVICE_CAPS: u32 = 7;
const DEV_CREATE_VERTEX_BUFFER: u32 = 23;
const DEV_SET_TRANSFORM: u32 = 37;
const DEV_SET_VIEWPORT: u32 = 40;
const DEV_SET_MATERIAL: u32 = 42;
const DEV_SET_LIGHT: u32 = 44;
const DEV_LIGHT_ENABLE: u32 = 46;
const DEV_SET_RENDER_STATE: u32 = 50;
const DEV_PROCESS_VERTICES: u32 = 74;
const DEV_SET_VERTEX_SHADER: u32 = 76;
const DEV_SET_STREAM_SOURCE: u32 = 83;
const VB_LOCK: u32 = 11;
const VB_UNLOCK: u32 = 12;

const D3D_SDK_VERSION: u32 = 220;
const D3DDEVTYPE_HAL: u32 = 1;
const D3DCREATE_SOFTWARE_VERTEXPROCESSING: u32 = 0x20;
const D3DFMT_R5G6B5: u32 = 23;
const D3DSWAPEFFECT_DISCARD: u32 = 1;
const D3DPOOL_SYSTEMMEM: u32 = 2;
const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
/// XYZB2 with LASTBETA_UBYTE4 and a normal (one weight and the
/// indices), and XYZB1 with LASTBETA_UBYTE4 and a normal (the indices
/// only): Max Payne's 0x1118 and 0x1116 without the texture.
const FVF_ONE_WEIGHT: u32 = 0x1018;
const FVF_INDICES_ONLY: u32 = 0x1016;
const FVF_SCREEN: u32 = 0x44;
const D3DTS_WORLD: u32 = 256;
const D3DRS_VERTEXBLEND: u32 = 151;
const D3DRS_INDEXEDVERTEXBLENDENABLE: u32 = 167;
const D3DVBF_1WEIGHTS: u32 = 1;
const D3DVBF_0WEIGHTS: u32 = 256;

const USER32: (&str, &[&str]) = ("USER32.DLL", &["CreateWindowExA"]);
const D3D8: (&str, &[&str]) = ("D3D8.DLL", &["Direct3DCreate8"]);
const CREATE_WINDOW: usize = 0;
const DIRECT3D_CREATE8: usize = 1;

fn check_guard_band_caps(test: &str, d3d9: bool) {
    use super::win32_d3d_tests::machine_with;
    use rust_dos::voodoo::Board;

    const D3D9: (&str, &[&str]) = ("D3D9.DLL", &["Direct3DCreate9"]);
    const D3D9_SDK_VERSION: u32 = 32;
    const D3D9_GET_DEVICE_CAPS: u32 = 14;
    const D3D9_CREATE_DEVICE: u32 = 16;
    const CAPS_OUT: u32 = 0x900;
    let (library, sdk, get_caps, create_device) = if d3d9 {
        (D3D9, D3D9_SDK_VERSION, D3D9_GET_DEVICE_CAPS, D3D9_CREATE_DEVICE)
    } else {
        (D3D8, D3D_SDK_VERSION, D3D8_GET_DEVICE_CAPS, D3D8_CREATE_DEVICE)
    };
    let mut d = vec![0u8; DATA_SIZE];
    d[CLASS as usize..CLASS as usize + 7].copy_from_slice(b"Static\0");
    for (i, v) in [640, 480, D3DFMT_R5G6B5, 1, 0].into_iter().enumerate() {
        put32(&mut d, PRESENT + 4 * i as u32, v);
    }
    // D3D9 adds MultiSampleQuality before SwapEffect and hDeviceWindow.
    let swap = PRESENT + if d3d9 { 24 } else { 20 };
    put32(&mut d, swap, D3DSWAPEFFECT_DISCARD);
    let (exe, data) = program(&[USER32, library], &d, |a, l| {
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
        a.mov(dword_ptr(l.at(swap + 4)), eax)?;
        c.api(a, l, DIRECT3D_CREATE8, &[Arg::I(sdk)])?;
        a.mov(dword_ptr(l.at(D3D)), eax)?;
        c.com(
            a,
            l,
            D3D,
            get_caps,
            &[Arg::I(0), Arg::I(D3DDEVTYPE_HAL), Arg::At(CAPS)],
        )?;
        c.com(
            a,
            l,
            D3D,
            create_device,
            &[
                Arg::I(0),
                Arg::I(D3DDEVTYPE_HAL),
                Arg::Val(HWND),
                Arg::I(D3DCREATE_SOFTWARE_VERTEXPROCESSING),
                Arg::At(PRESENT),
                Arg::At(DEVICE),
            ],
        )?;
        c.com(a, l, DEVICE, DEV_GET_DEVICE_CAPS, &[Arg::At(CAPS_OUT)])?;
        finish(a, l)
    });
    for board in [Board::Banshee, Board::Voodoo3] {
        let mut cpu = machine_with(test, Some(board), exe.clone());
        run_until_done(&mut cpu, data);
        assert_eq!(results(&cpu, data, 5)[2..], [0; 3]);
        let read_band = |at| [29, 30, 31, 32].map(|i| peek_f32(&cpu, data + at + 4 * i));
        let expected = if board == Board::Voodoo3 && !d3d9 {
            [0.0; 4]
        } else {
            [-2048.0, -2048.0, 2048.0, 2048.0]
        };
        let observed = (read_band(CAPS), read_band(CAPS_OUT));
        assert_eq!(observed, (expected, expected), "{board:?}: adapter and device");
    }
}

#[test]
fn direct3d_8_reports_voodoo3_guard_band_caps() {
    check_guard_band_caps("d3d8_guard_band_caps", false);
}

#[test]
fn direct3d_9_preserves_voodoo3_guard_band_caps() {
    check_guard_band_caps("d3d9_guard_band_caps", true);
}

/// A matrix that turns x into y (90 degrees about z) and moves by `t`.
fn turn(t: [f32; 3]) -> [f32; 16] {
    [
        0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, t[0], t[1], t[2], 1.0,
    ]
}

/// A matrix that moves by `t`.
fn moving(t: [f32; 3]) -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, t[0], t[1], t[2], 1.0,
    ]
}

/// The world matrices the program sets, by their index.
fn matrices() -> [(u32, [f32; 16]); 4] {
    [
        (0, moving([0.25, 0.0, 0.0])),
        (1, moving([0.0, 0.25, 0.0])),
        (5, turn([0.0, 0.5, 0.0])),
        (9, moving([-0.5, 0.0, 0.0])),
    ]
}

/// The program: a full-screen device with software vertex processing,
/// a white directional light shining toward -x, a white material, the
/// identity for view and projection and a 64x64 viewport. Its two
/// vertices of one weight and indices go through ProcessVertices with
/// D3DVBF_1WEIGHTS indexed (into screen vertices 0 and 1) and not
/// (2 and 3), and two vertices of indices only with D3DVBF_0WEIGHTS
/// indexed (4 and 5).
fn blend_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    d[CLASS as usize..CLASS as usize + 7].copy_from_slice(b"Static\0");
    // D3DPRESENT_PARAMETERS: 640x480 R5G6B5 in full screen, one back
    // buffer; the window is set by the program.
    for (i, v) in [640, 480, D3DFMT_R5G6B5, 1, 0, D3DSWAPEFFECT_DISCARD]
        .iter()
        .enumerate()
    {
        put32(&mut d, PRESENT + 4 * i as u32, *v);
    }
    // D3DVIEWPORT8: 64x64, depths 0 to 1.
    put32(&mut d, VIEW + 8, 64);
    put32(&mut d, VIEW + 12, 64);
    put_f32s(&mut d, VIEW + 16, &[0.0, 1.0]);
    // D3DLIGHT8: directional, white, along -x.
    put32(&mut d, LIGHT, 3);
    put_f32s(&mut d, LIGHT + 4, &[1.0, 1.0, 1.0, 1.0]);
    put_f32s(&mut d, LIGHT + 64, &[-1.0, 0.0, 0.0]);
    // D3DMATERIAL8: a white diffuse color.
    put_f32s(&mut d, MATERIAL, &[1.0, 1.0, 1.0, 1.0]);
    for (k, (_, m)) in matrices().iter().enumerate() {
        put_f32s(&mut d, MATRICES + 64 * k as u32, m);
    }
    // The vertices: x, y, z, a weight, the indices, the normal.
    let mut vertex = |at: u32, weight: Option<f32>, indices: [u8; 4]| {
        put_f32s(&mut d, at, &[0.0, 0.0, 0.5]);
        let mut at = at + 12;
        if let Some(w) = weight {
            put_f32s(&mut d, at, &[w]);
            at += 4;
        }
        put32(&mut d, at, u32::from_le_bytes(indices));
        put_f32s(&mut d, at + 4, &[1.0, 0.0, 0.0]);
    };
    vertex(VERTICES, Some(0.25), [5, 9, 0, 0]);
    vertex(VERTICES + 32, Some(1.0), [9, 5, 0, 0]);
    vertex(VERTICES1, None, [5, 0, 0, 0]);
    vertex(VERTICES1 + 28, None, [200, 0, 0, 0]);
    program(&[USER32, D3D8], &d, |a, l| {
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
        a.mov(dword_ptr(l.at(PRESENT + 24)), eax)?;
        c.api(a, l, DIRECT3D_CREATE8, &[Arg::I(D3D_SDK_VERSION)])?;
        a.mov(dword_ptr(l.at(D3D)), eax)?;
        c.com(
            a,
            l,
            D3D,
            D3D8_GET_DEVICE_CAPS,
            &[Arg::I(0), Arg::I(D3DDEVTYPE_HAL), Arg::At(CAPS)],
        )?;
        c.com(
            a,
            l,
            D3D,
            D3D8_CREATE_DEVICE,
            &[
                Arg::I(0),
                Arg::I(D3DDEVTYPE_HAL),
                Arg::Val(HWND),
                Arg::I(D3DCREATE_SOFTWARE_VERTEXPROCESSING),
                Arg::At(PRESENT),
                Arg::At(DEVICE),
            ],
        )?;
        c.com(a, l, DEVICE, DEV_GET_DEVICE_CAPS, &[Arg::At(DEVICE_CAPS)])?;
        // The source buffers, and the screen vertices'.
        for (fvf, size, buffer, from) in [
            (FVF_ONE_WEIGHT, 64, SOURCE, VERTICES),
            (FVF_INDICES_ONLY, 56, SOURCE1, VERTICES1),
        ] {
            c.com(
                a,
                l,
                DEVICE,
                DEV_CREATE_VERTEX_BUFFER,
                &[
                    Arg::I(size),
                    Arg::I(0),
                    Arg::I(fvf),
                    Arg::I(D3DPOOL_SYSTEMMEM),
                    Arg::At(buffer),
                ],
            )?;
            c.com(
                a,
                l,
                buffer,
                VB_LOCK,
                &[Arg::I(0), Arg::I(0), Arg::At(LOCKED), Arg::I(0)],
            )?;
            copy(a, l, from, LOCKED, size)?;
            c.com(a, l, buffer, VB_UNLOCK, &[])?;
        }
        c.com(
            a,
            l,
            DEVICE,
            DEV_CREATE_VERTEX_BUFFER,
            &[
                Arg::I(6 * 20),
                Arg::I(0),
                Arg::I(FVF_SCREEN),
                Arg::I(D3DPOOL_SYSTEMMEM),
                Arg::At(DEST),
            ],
        )?;
        c.com(a, l, DEVICE, DEV_SET_VIEWPORT, &[Arg::At(VIEW)])?;
        c.com(a, l, DEVICE, DEV_SET_LIGHT, &[Arg::I(0), Arg::At(LIGHT)])?;
        c.com(a, l, DEVICE, DEV_LIGHT_ENABLE, &[Arg::I(0), Arg::I(1)])?;
        c.com(a, l, DEVICE, DEV_SET_MATERIAL, &[Arg::At(MATERIAL)])?;
        for (k, (index, _)) in matrices().iter().enumerate() {
            c.com(
                a,
                l,
                DEVICE,
                DEV_SET_TRANSFORM,
                &[
                    Arg::I(D3DTS_WORLD + index),
                    Arg::At(MATRICES + 64 * k as u32),
                ],
            )?;
        }
        let state = |a: &mut CodeAssembler, c: &mut Calls, s: u32, v: u32| {
            c.com(a, l, DEVICE, DEV_SET_RENDER_STATE, &[Arg::I(s), Arg::I(v)])
        };
        let process = |a: &mut CodeAssembler, c: &mut Calls, count: u32, to: u32| {
            c.com(
                a,
                l,
                DEVICE,
                DEV_PROCESS_VERTICES,
                &[
                    Arg::I(0),
                    Arg::I(to),
                    Arg::I(count),
                    Arg::Val(DEST),
                    Arg::I(0),
                ],
            )
        };
        let source = |a: &mut CodeAssembler, c: &mut Calls, fvf: u32, buffer: u32, stride| {
            c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER, &[Arg::I(fvf)])?;
            c.com(
                a,
                l,
                DEVICE,
                DEV_SET_STREAM_SOURCE,
                &[Arg::I(0), Arg::Val(buffer), Arg::I(stride)],
            )
        };
        source(a, &mut c, FVF_ONE_WEIGHT, SOURCE, 32)?;
        state(a, &mut c, D3DRS_VERTEXBLEND, D3DVBF_1WEIGHTS)?;
        state(a, &mut c, D3DRS_INDEXEDVERTEXBLENDENABLE, 1)?;
        process(a, &mut c, 2, 0)?;
        state(a, &mut c, D3DRS_INDEXEDVERTEXBLENDENABLE, 0)?;
        process(a, &mut c, 2, 2)?;
        source(a, &mut c, FVF_INDICES_ONLY, SOURCE1, 28)?;
        state(a, &mut c, D3DRS_VERTEXBLEND, D3DVBF_0WEIGHTS)?;
        state(a, &mut c, D3DRS_INDEXEDVERTEXBLENDENABLE, 1)?;
        process(a, &mut c, 2, 4)?;
        c.com(
            a,
            l,
            DEST,
            VB_LOCK,
            &[Arg::I(0), Arg::I(0), Arg::At(LOCKED), Arg::I(0)],
        )?;
        a.mov(dword_ptr(l.at(RESULTS + 4 * CALLS)), c.next as i32)?;
        finish(a, l)
    })
}

#[test]
fn geometry_blending_weighs_the_world_matrices_the_indices_name() {
    let (exe, data) = blend_program();
    let mut cpu = machine("d3d8_blend", exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + DONE), 1);
    let calls = peek(&cpu, data + RESULTS + 4 * CALLS);
    let r = results(&cpu, data, calls);
    // CreateWindowExA and Direct3DCreate8 give a handle and a pointer;
    // every other call succeeds, SetVertexShader with both FVFs among
    // them.
    assert!(r[2..].iter().all(|&hr| hr == 0), "results: {r:X?}");

    // MaxVertexBlendMatrices and MaxVertexBlendMatrixIndex: the HAL
    // blends nothing, the device's software vertex processing 4
    // matrices among 256. Only the device has D3DVTXPCAPS_TWEENING.
    let caps = |at: u32, word: u32| peek(&cpu, data + at + 4 * word);
    assert_eq!((caps(CAPS, 42), caps(CAPS, 43)), (0, 0));
    assert_eq!((caps(DEVICE_CAPS, 42), caps(DEVICE_CAPS, 43)), (4, 255));
    assert_eq!(caps(CAPS, 39) & 0x40, 0);
    assert_eq!(caps(DEVICE_CAPS, 39) & 0x40, 0x40);

    // The screen vertices: x, y, z, rhw and the diffuse color. The view
    // maps x and y from -1 to 1 onto 0 to 64, y down.
    let at = peek(&cpu, data + LOCKED);
    let vertex = |i: u32| {
        let v = at + 20 * i;
        (
            [0, 4, 8, 12].map(|o| peek_f32(&cpu, v + o)),
            peek(&cpu, v + 16),
        )
    };
    let expected = [
        // Matrix 5 takes 0.25 and matrix 9 the 0.75 left: (0, 0.5) and
        // (-0.5, 0) make (-0.375, 0.125). The normal (1, 0, 0) turns to
        // (0, 1) through matrix 5 and stays through matrix 9, which
        // makes (0.75, 0.25, 0): 0.75 of the light, 0xBF.
        ([20.0, 28.0, 0.5, 1.0], 0xFFBF_BFBF),
        // All of it matrix 9's: (-0.5, 0), lit fully.
        ([16.0, 32.0, 0.5, 1.0], 0xFFFF_FFFF),
        // Not indexed: matrices 0 and 1, 0.25 and 0.75: (0.0625,
        // 0.1875). Neither turns the normal.
        ([34.0, 26.0, 0.5, 1.0], 0xFFFF_FFFF),
        // The second vertex, all matrix 0's: (0.25, 0).
        ([40.0, 32.0, 0.5, 1.0], 0xFFFF_FFFF),
        // D3DVBF_0WEIGHTS: all matrix 5's, the first index: (0, 0.5),
        // the normal turned to (0, 1), away from the light.
        ([32.0, 16.0, 0.5, 1.0], 0xFF00_0000),
        // Matrix 200, which the program never set: the identity.
        ([32.0, 32.0, 0.5, 1.0], 0xFFFF_FFFF),
    ];
    for (i, (position, color)) in expected.iter().enumerate() {
        assert_eq!(vertex(i as u32), (*position, *color), "vertex {i}");
    }
}

// The ToadForce program's data, beside what the blend program has.
const TEXTURE: u32 = 0x1C;
const BACK: u32 = 0x20;
/// D3DLOCKED_RECTs: the texture's and the back buffer's.
const TEX_LOCKED: u32 = 0x28;
const BACK_LOCKED: u32 = 0x30;
fn process_clip_program(usage: u32, offset_viewport: bool) -> (Vec<u8>, u32) {
    let mut d = vec![0; DATA_SIZE];
    lockable_present(&mut d);
    let (viewport, depth) = if offset_viewport {
        ([8, 4, 48, 48], [0.25, 0.75])
    } else {
        ([0, 0, 64, 64], [0.0, 1.0])
    };
    for (i, value) in viewport.into_iter().enumerate() {
        put32(&mut d, VIEW + 4 * i as u32, value);
    }
    put_f32s(&mut d, VIEW + 16, &depth);
    // The clip8.c probe's triangle crosses the eye. The remaining
    // vertices are beyond a side, the near plane and the far plane.
    let vertices = [
        [-0.75, -0.5, 1.0],
        [0.75, -0.5, 1.0],
        [0.0, -1.0, -2.0],
        [2.0, 0.5, 1.0],
        [0.125, -0.0625, 0.125],
        [-0.5, 1.0, 6.0],
        [4_000_000.0, 0.0, 1.0],
        [599.0, 0.5, 1.0],
    ];
    let count = vertices.len() as u32;
    for (i, position) in vertices.iter().enumerate() {
        let at = VERTICES + 16 * i as u32;
        put_f32s(&mut d, at, position);
        put32(&mut d, at + 12, 0xFFFF_0000);
    }
    #[rustfmt::skip]
    let projection = [
        1.0, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 16.0 / 15.0, 1.0,
        0.0, 0.0, -4.0 / 15.0, 0.0,
    ];
    put_f32s(&mut d, MATRICES, &projection);
    program(&[USER32, D3D8], &d, |a, l| {
        let mut c = Calls { next: 0 };
        create_device(a, l, &mut c, D3DCREATE_SOFTWARE_VERTEXPROCESSING)?;
        c.com(
            a, l, D3D, D3D8_GET_DEVICE_CAPS,
            &[Arg::I(0), Arg::I(D3DDEVTYPE_HAL), Arg::At(CAPS)],
        )?;
        c.com(a, l, DEVICE, DEV_GET_DEVICE_CAPS, &[Arg::At(DEVICE_CAPS)])?;
        c.com(a, l, DEVICE, DEV_SET_VIEWPORT, &[Arg::At(VIEW)])?;
        c.com(a, l, DEVICE, DEV_SET_TRANSFORM, &[Arg::I(3), Arg::At(MATRICES)])?;
        for (state, value) in [(136, 1), (D3DRS_LIGHTING, 0), (D3DRS_CULLMODE, 1), (7, 0)] {
            c.com(a, l, DEVICE, DEV_SET_RENDER_STATE, &[Arg::I(state), Arg::I(value)])?;
        }
        for (fvf, size, buffer, usage) in [
            (0x42, count * 16, SOURCE, 0),
            (FVF_SCREEN, (count + 1) * 20, DEST, usage),
        ] {
            let args = [
                Arg::I(size),
                Arg::I(usage),
                Arg::I(fvf),
                Arg::I(D3DPOOL_SYSTEMMEM),
                Arg::At(buffer),
            ];
            c.com(a, l, DEVICE, DEV_CREATE_VERTEX_BUFFER, &args)?;
        }
        c.com(a, l, SOURCE, VB_LOCK, &[Arg::I(0), Arg::I(0), Arg::At(LOCKED), Arg::I(0)])?;
        copy(a, l, VERTICES, LOCKED, count * 16)?;
        c.com(a, l, SOURCE, VB_UNLOCK, &[])?;
        let stream = |a: &mut CodeAssembler, c: &mut Calls, fvf, buffer, stride| {
            c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER, &[Arg::I(fvf)])?;
            c.com(
                a, l, DEVICE, DEV_SET_STREAM_SOURCE, &[Arg::I(0), Arg::Val(buffer), Arg::I(stride)],
            )
        };
        stream(a, &mut c, 0x42, SOURCE, 16)?;
        // Write starting at vertex 1 to exercise a nonzero offset.
        c.com(
            a, l, DEVICE, DEV_PROCESS_VERTICES,
            &[Arg::I(0), Arg::I(1), Arg::I(count), Arg::Val(DEST), Arg::I(0)],
        )?;
        let output_bytes = count * 20;
        c.com(
            a, l, DEST, VB_LOCK,
            &[Arg::I(20), Arg::I(output_bytes), Arg::At(LOCKED), Arg::I(0x10)],
        )?;
        a.mov(esi, dword_ptr(l.at(LOCKED)))?;
        a.mov(edi, l.at(VERTICES1) as u32)?;
        a.mov(ecx, output_bytes)?;
        a.cld()?;
        a.rep().movsb()?;
        c.com(a, l, DEST, VB_UNLOCK, &[])?;
        c.com(a, l, DEVICE, DEV_GET_BACK_BUFFER, &[Arg::I(0), Arg::I(0), Arg::At(BACK)])?;
        let samples = [(32, 20), (32, 32), (32, 44), (32, 54), (32, 62)];
        for (pass, first) in [0, 1].into_iter().enumerate() {
            if pass == 1 {
                stream(a, &mut c, FVF_SCREEN, DEST, 20)?;
            }
            let clear = [
                Arg::I(0), Arg::I(0), Arg::I(1), Arg::I(0), Arg::I(1.0f32.to_bits()), Arg::I(0),
            ];
            c.com(a, l, DEVICE, DEV_CLEAR, &clear)?;
            c.com(a, l, DEVICE, DEV_BEGIN_SCENE, &[])?;
            c.com(a, l, DEVICE, 70, &[Arg::I(4), Arg::I(first), Arg::I(1)])?;
            c.com(a, l, DEVICE, DEV_END_SCENE, &[])?;
            read_back_pixels(a, l, &mut c, &samples, PIXELS + 20 * pass as u32)?;
            c.com(a, l, BACK, 10, &[])?;
        }
        a.mov(dword_ptr(l.at(RESULTS + 4 * CALLS)), c.next as i32)?;
        finish(a, l)
    })
}

/// On the Banshee's band of 2048 and on the Voodoo3, which reports no
/// guard band through Direct3D 8, so that the viewport is the limit.
#[test]
fn process_vertices_keeps_the_triangle_crossing_the_eye_clippable() {
    use super::win32_d3d_tests::machine_with;
    use rust_dos::voodoo::Board;

    for (board, band) in [
        (Board::Banshee, [-2048.0, -2048.0, 2048.0, 2048.0]),
        (Board::Voodoo3, [0.0; 4]),
    ] {
        for (shifted, samples) in [
            (false, [0, 0, 0, 0xF800, 0xF800]),
            (true, [0, 0, 0xF800, 0, 0]),
        ] {
            let usage = if shifted { 0x20 } else { 0 };
            let (exe, data) = process_clip_program(usage, shifted);
            let mut cpu = machine_with("d3d8_process_clip", Some(board), exe);
            check_process_clip(&mut cpu, data, band, shifted);
            let pixels = |pass: u32| {
                [0, 4, 8, 12, 16].map(|o| peek(&cpu, data + PIXELS + 20 * pass + o))
            };
            assert_eq!(pixels(0), samples, "{board:?}, shifted viewport {shifted}");
            assert_eq!(pixels(1), samples, "{board:?}, shifted viewport {shifted}");
        }
    }
}

#[test]
fn process_vertices_uses_the_reported_guard_band() {
    for shifted in [false, true] {
        let (exe, data) = process_clip_program(0, shifted);
        let mut cpu = machine_toadforce("d3d8_process_clip_guard", exe);
        check_process_clip(&mut cpu, data, [-16384.0, -16384.0, 16384.0, 16384.0], shifted);
    }
}

fn check_process_clip(cpu: &mut rust_dos::cpu::Cpu, data: u32, band: [f32; 4], shifted: bool) {
    run_until_done(cpu, data);
    let calls = peek(cpu, data + RESULTS + 4 * CALLS);
    let r = results(cpu, data, calls);
    assert!(r[2..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    for at in [CAPS, DEVICE_CAPS] {
        assert_eq!([29, 30, 31, 32].map(|i| peek_f32(cpu, data + at + 4 * i)), band);
    }

    let (inside, side) = if shifted {
        (
            [[14.0, 40.0, 0.65, 1.0], [50.0, 40.0, 0.65, 1.0]],
            [80.0, 16.0, 0.65, 1.0],
        )
    } else {
        ([[8.0, 48.0, 0.8, 1.0], [56.0, 48.0, 0.8, 1.0]], [96.0, 16.0, 0.8, 1.0])
    };
    // With no guard band, the vertex beside the viewport is clipped:
    // its clip coordinates (2, 0.5, 0.8, 1) in the homogeneous unit
    // viewport.
    let side = if band == [0.0; 4] {
        [1.5, 0.75, 0.8, 1.0]
    } else {
        side
    };
    let positions = [
        inside[0],
        inside[1],
        [-1.0, -1.5, -2.4, -2.0],
        side,
        [0.125, 0.03125, -2.0 / 15.0, 0.125],
        [2.75, 3.5, 92.0 / 15.0, 6.0],
        [2_000_000.5, 0.5, 0.8, 1.0],
        if shifted && band[2] >= 14_408.0 {
            [14_408.0, 16.0, 0.65, 1.0]
        } else {
            [300.0, 0.75, 0.8, 1.0]
        },
    ];
    for (i, want) in positions.into_iter().enumerate() {
        let at = data + VERTICES1 + 20 * i as u32;
        let got = [0, 4, 8, 12].map(|offset| peek_f32(cpu, at + offset));
        assert!(
            got.into_iter().zip(want).all(|(g, w)| (g - w).abs() < 0.00001),
            "vertex {i}, shifted viewport {shifted}: {got:?}, expected {want:?}"
        );
    }
}

/// The pixels the program reads from the back buffer.
const PIXELS: u32 = 0x40;
/// The D3DLOCKED_RECT of the locks of a rectangle, the texture that
/// isn't whole blocks, and a rectangle that isn't on blocks.
const RECT_LOCKED: u32 = 0x50;
const ODD_TEXTURE: u32 = 0x58;
const UNALIGNED: u32 = 0x60;
/// The texture's blocks and the two quads' vertices.
const BLOCKS: u32 = 0x800;
const QUAD: u32 = 0x840;
const QUAD1: u32 = 0x900;

const D3D8_CHECK_DEVICE_FORMAT: u32 = 10;
const DEV_GET_BACK_BUFFER: u32 = 16;
const DEV_CREATE_TEXTURE: u32 = 20;
const DEV_BEGIN_SCENE: u32 = 34;
const DEV_END_SCENE: u32 = 35;
const DEV_CLEAR: u32 = 36;
const DEV_SET_TEXTURE: u32 = 61;
const DEV_SET_TEXTURE_STAGE_STATE: u32 = 63;
const DEV_DRAW_PRIMITIVE_UP: u32 = 72;
const TEX_LOCK_RECT: u32 = 16;
const TEX_UNLOCK_RECT: u32 = 17;
const SURF_LOCK_RECT: u32 = 9;

const D3DCREATE_HARDWARE_VERTEXPROCESSING: u32 = 0x40;
const D3DFMT_A8R8G8B8: u32 = 21;
const D3DFMT_D24S8: u32 = 75;
const D3DFMT_DXT1: u32 = u32::from_le_bytes(*b"DXT1");
const D3DUSAGE_DEPTHSTENCIL: u32 = 2;
const D3DRTYPE_SURFACE: u32 = 1;
const D3DRTYPE_TEXTURE: u32 = 3;
const D3DPOOL_DEFAULT: u32 = 0;
const D3DPOOL_MANAGED: u32 = 1;
const D3DFMT_L8: u32 = 50;
const D3DERR_INVALIDCALL: u32 = 0x8876_086C;
const D3DFMT_V8U8: u32 = 60;
const D3DPRESENTFLAG_LOCKABLE_BACKBUFFER: u32 = 1;
const D3DPT_TRIANGLELIST: u32 = 4;
/// XYZRHW with one set of texture coordinates.
const FVF_TEXTURED: u32 = 0x104;
const D3DRS_STENCILENABLE: u32 = 52;
const D3DRS_STENCILPASS: u32 = 55;
const D3DRS_STENCILFUNC: u32 = 56;
const D3DRS_STENCILREF: u32 = 57;
const D3DRS_TEXTUREFACTOR: u32 = 60;
const D3DTSS_COLOROP: u32 = 1;
const D3DTSS_COLORARG1: u32 = 2;
const D3DTOP_SELECTARG1: u32 = 2;
const D3DTA_TFACTOR: u32 = 3;
const D3DSTENCILOP_REPLACE: u32 = 3;
const D3DCMP_EQUAL: u32 = 3;
const D3DCMP_ALWAYS: u32 = 8;

/// The pixels the program reads: x and y in the back buffer.
const READ: [(u32, u32); 4] = [(16, 16), (40, 16), (16, 48), (60, 60)];

/// The program: a full-screen device with hardware vertex processing
/// and a D24S8 depth buffer. It clears colour, depth and stencil, and
/// draws a quad of 48 by 32 pixels with an 8x8 DXT1 texture of one
/// green, which writes 1 to the stencil. A red quad of 32 by 64 pixels
/// then draws where the stencil is 1. Before the draws it also makes an
/// L8 and a V8U8 texture and a DXT1 one in D3DPOOL_DEFAULT. The pixels
/// of `READ` go to the data.
fn toadforce_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    d[CLASS as usize..CLASS as usize + 7].copy_from_slice(b"Static\0");
    // D3DPRESENT_PARAMETERS: 640x480 R5G6B5 in full screen, one back
    // buffer that can be locked, and a depth buffer with a stencil.
    for (i, v) in [640, 480, D3DFMT_R5G6B5, 1, 0, D3DSWAPEFFECT_DISCARD]
        .iter()
        .enumerate()
    {
        put32(&mut d, PRESENT + 4 * i as u32, *v);
    }
    put32(&mut d, PRESENT + 32, 1);
    put32(&mut d, PRESENT + 36, D3DFMT_D24S8);
    put32(&mut d, PRESENT + 40, D3DPRESENTFLAG_LOCKABLE_BACKBUFFER);
    // Four blocks whose two colours are green, every pixel the first.
    for block in 0..4 {
        put32(&mut d, BLOCKS + 8 * block, 0x07E0_07E0);
    }
    // A quad from the top left corner: two triangles, clockwise.
    let mut quad = |at: u32, w: f32, h: f32| {
        let corners = [[0.0, 0.0], [w, 0.0], [0.0, h], [w, 0.0], [w, h], [0.0, h]];
        for (i, [x, y]) in corners.into_iter().enumerate() {
            put_f32s(&mut d, at + 24 * i as u32, &[x, y, 0.5, 1.0, x / w, y / h]);
        }
    };
    quad(QUAD, 48.0, 32.0);
    quad(QUAD1, 32.0, 64.0);
    // From the middle of the first block of the second row of blocks.
    for (i, v) in [2, 4, 4, 8].into_iter().enumerate() {
        put32(&mut d, UNALIGNED + 4 * i as u32, v);
    }
    program(&[USER32, D3D8], &d, |a, l| {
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
        a.mov(dword_ptr(l.at(PRESENT + 24)), eax)?;
        c.api(a, l, DIRECT3D_CREATE8, &[Arg::I(D3D_SDK_VERSION)])?;
        a.mov(dword_ptr(l.at(D3D)), eax)?;
        c.com(
            a,
            l,
            D3D,
            D3D8_GET_DEVICE_CAPS,
            &[Arg::I(0), Arg::I(D3DDEVTYPE_HAL), Arg::At(CAPS)],
        )?;
        // The formats a Voodoo3 has none of: a compressed and a 32-bit
        // texture, and a depth buffer with a stencil.
        for (usage, kind, format) in [
            (0, D3DRTYPE_TEXTURE, D3DFMT_DXT1),
            (0, D3DRTYPE_TEXTURE, D3DFMT_A8R8G8B8),
            (D3DUSAGE_DEPTHSTENCIL, D3DRTYPE_SURFACE, D3DFMT_D24S8),
        ] {
            c.com(
                a,
                l,
                D3D,
                D3D8_CHECK_DEVICE_FORMAT,
                &[
                    Arg::I(0),
                    Arg::I(D3DDEVTYPE_HAL),
                    Arg::I(D3DFMT_R5G6B5),
                    Arg::I(usage),
                    Arg::I(kind),
                    Arg::I(format),
                ],
            )?;
        }
        c.com(
            a,
            l,
            D3D,
            D3D8_CREATE_DEVICE,
            &[
                Arg::I(0),
                Arg::I(D3DDEVTYPE_HAL),
                Arg::Val(HWND),
                Arg::I(D3DCREATE_HARDWARE_VERTEXPROCESSING),
                Arg::At(PRESENT),
                Arg::At(DEVICE),
            ],
        )?;
        c.com(a, l, DEVICE, DEV_GET_DEVICE_CAPS, &[Arg::At(DEVICE_CAPS)])?;
        // Blue, the farthest depth, and a stencil of 0.
        let clear = [
            Arg::I(0),
            Arg::I(0),
            Arg::I(7),
            Arg::I(0xFF00_0080),
            Arg::I(1.0f32.to_bits()),
            Arg::I(0),
        ];
        c.com(a, l, DEVICE, DEV_CLEAR, &clear)?;
        c.com(
            a,
            l,
            DEVICE,
            DEV_CREATE_TEXTURE,
            &[
                Arg::I(8),
                Arg::I(8),
                Arg::I(1),
                Arg::I(0),
                Arg::I(D3DFMT_DXT1),
                Arg::I(D3DPOOL_MANAGED),
                Arg::At(TEXTURE),
            ],
        )?;
        let lock = [Arg::I(0), Arg::At(TEX_LOCKED), Arg::I(0), Arg::I(0)];
        c.com(a, l, TEXTURE, TEX_LOCK_RECT, &lock)?;
        copy(a, l, BLOCKS, TEX_LOCKED + 4, 32)?;
        c.com(a, l, TEXTURE, TEX_UNLOCK_RECT, &[Arg::I(0)])?;
        // Textures of other formats the card samples: luminance, bump,
        // and a compressed one in D3DPOOL_DEFAULT.
        for (format, pool, out) in [
            (D3DFMT_L8, D3DPOOL_MANAGED, SOURCE),
            (D3DFMT_V8U8, D3DPOOL_MANAGED, SOURCE1),
            (D3DFMT_DXT1, D3DPOOL_DEFAULT, DEST),
        ] {
            let args = [
                Arg::I(8),
                Arg::I(8),
                Arg::I(1),
                Arg::I(0),
                Arg::I(format),
                Arg::I(pool),
                Arg::At(out),
            ];
            c.com(a, l, DEVICE, DEV_CREATE_TEXTURE, &args)?;
        }
        let state = |a: &mut CodeAssembler, c: &mut Calls, s: u32, v: u32| {
            c.com(a, l, DEVICE, DEV_SET_RENDER_STATE, &[Arg::I(s), Arg::I(v)])
        };
        let stage = |a: &mut CodeAssembler, c: &mut Calls, s: u32, v: u32| {
            let args = [Arg::I(0), Arg::I(s), Arg::I(v)];
            c.com(a, l, DEVICE, DEV_SET_TEXTURE_STAGE_STATE, &args)
        };
        let draw = |a: &mut CodeAssembler, c: &mut Calls, quad: u32| {
            let args = [
                Arg::I(D3DPT_TRIANGLELIST),
                Arg::I(2),
                Arg::At(quad),
                Arg::I(24),
            ];
            c.com(a, l, DEVICE, DEV_DRAW_PRIMITIVE_UP, &args)
        };
        c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER, &[Arg::I(FVF_TEXTURED)])?;
        c.com(a, l, DEVICE, DEV_BEGIN_SCENE, &[])?;
        // The textured quad, which marks the stencil.
        let texture = [Arg::I(0), Arg::Val(TEXTURE)];
        c.com(a, l, DEVICE, DEV_SET_TEXTURE, &texture)?;
        state(a, &mut c, D3DRS_STENCILENABLE, 1)?;
        state(a, &mut c, D3DRS_STENCILFUNC, D3DCMP_ALWAYS)?;
        state(a, &mut c, D3DRS_STENCILREF, 1)?;
        state(a, &mut c, D3DRS_STENCILPASS, D3DSTENCILOP_REPLACE)?;
        draw(a, &mut c, QUAD)?;
        // The red one, where the stencil is marked.
        c.com(a, l, DEVICE, DEV_SET_TEXTURE, &[Arg::I(0), Arg::I(0)])?;
        state(a, &mut c, D3DRS_TEXTUREFACTOR, 0xFFFF_0000)?;
        stage(a, &mut c, D3DTSS_COLOROP, D3DTOP_SELECTARG1)?;
        stage(a, &mut c, D3DTSS_COLORARG1, D3DTA_TFACTOR)?;
        state(a, &mut c, D3DRS_STENCILFUNC, D3DCMP_EQUAL)?;
        state(a, &mut c, D3DRS_STENCILPASS, 1)?;
        draw(a, &mut c, QUAD1)?;
        c.com(a, l, DEVICE, DEV_END_SCENE, &[])?;
        let back = [Arg::I(0), Arg::I(0), Arg::At(BACK)];
        c.com(a, l, DEVICE, DEV_GET_BACK_BUFFER, &back)?;
        let lock = [Arg::At(BACK_LOCKED), Arg::I(0), Arg::I(0)];
        c.com(a, l, BACK, SURF_LOCK_RECT, &lock)?;
        for (i, (x, y)) in READ.into_iter().enumerate() {
            a.mov(eax, dword_ptr(l.at(BACK_LOCKED)))?;
            a.imul_3(eax, eax, y as i32)?;
            a.add(eax, dword_ptr(l.at(BACK_LOCKED + 4)))?;
            a.movzx(eax, word_ptr(eax + 2 * x))?;
            a.mov(dword_ptr(l.at(PIXELS + 4 * i as u32)), eax)?;
        }
        // The refusals of compressed textures: one of 6 by 6 pixels,
        // which isn't whole blocks, and a rectangle that starts inside a
        // block, in D3DPOOL_DEFAULT. The managed texture locks it.
        let odd = [
            Arg::I(6),
            Arg::I(6),
            Arg::I(1),
            Arg::I(0),
            Arg::I(D3DFMT_DXT1),
            Arg::I(D3DPOOL_MANAGED),
            Arg::At(ODD_TEXTURE),
        ];
        c.com(a, l, DEVICE, DEV_CREATE_TEXTURE, &odd)?;
        let lock = [Arg::I(0), Arg::At(RECT_LOCKED), Arg::At(UNALIGNED), Arg::I(0)];
        c.com(a, l, DEST, TEX_LOCK_RECT, &lock)?;
        c.com(a, l, TEXTURE, TEX_LOCK_RECT, &lock)?;
        c.com(a, l, TEXTURE, TEX_UNLOCK_RECT, &[Arg::I(0)])?;
        a.mov(dword_ptr(l.at(RESULTS + 4 * CALLS)), c.next as i32)?;
        finish(a, l)
    })
}

#[test]
fn a_toadforce_has_a_device_with_a_stencil_and_compressed_textures() {
    let (exe, data) = toadforce_program();
    let mut cpu = machine_toadforce("d3d8_toadforce", exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + DONE), 1);
    let calls = peek(&cpu, data + RESULTS + 4 * CALLS);
    let r = results(&cpu, data, calls);
    // Every call after CreateWindowExA and Direct3DCreate8 succeeds:
    // the format checks, CreateDevice with hardware vertex processing,
    // the Clear of the stencil and the texture among them. Then the
    // texture of 6 by 6 and the lock of the rectangle off the blocks in
    // D3DPOOL_DEFAULT fail, and the managed texture's lock and unlock
    // of it succeed.
    let (draws, refusals) = r.split_at(r.len() - 4);
    assert!(draws[2..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    assert_eq!(refusals, [D3DERR_INVALIDCALL, D3DERR_INVALIDCALL, 0, 0]);
    assert_eq!(peek(&cpu, data + ODD_TEXTURE), 0);
    // That lock gives the block the rectangle starts in: the first of
    // the second row, 16 bytes on.
    let base = peek(&cpu, data + TEX_LOCKED + 4);
    assert_eq!(peek(&cpu, data + RECT_LOCKED), 16);
    assert_eq!(peek(&cpu, data + RECT_LOCKED + 4), base + 16);

    let caps = |at: u32, word: u32| peek(&cpu, data + at + 4 * word);
    // D3DDEVCAPS_HWTRANSFORMANDLIGHT, textures up to 2048, the eight
    // stencil operations, eight stages with four textures at once.
    assert_eq!(caps(CAPS, 7) & 0x1_0000, 0x1_0000);
    assert_eq!((caps(CAPS, 22), caps(CAPS, 23)), (2048, 2048));
    assert_eq!(caps(CAPS, 34), 0xFF);
    assert_eq!((caps(CAPS, 37), caps(CAPS, 38)), (8, 4));
    // D3DPMISCCAPS_: the color write mask, D3DTA_TEMP and the blend
    // operations.
    assert_eq!(caps(CAPS, 8) & 0xC80, 0xC80);
    // The card blends between four matrices and picks none by index.
    // Vertex shaders run on the processor, which a device with
    // hardware vertex processing alone doesn't have.
    for at in [CAPS, DEVICE_CAPS] {
        assert_eq!((caps(at, 42), caps(at, 43)), (4, 0));
        assert_eq!(caps(at, 49), 0);
    }

    // A row of the 8x8 DXT1 texture is two blocks.
    assert_eq!(peek(&cpu, data + TEX_LOCKED), 16);
    let pixel = |i: u32| peek(&cpu, data + PIXELS + 4 * i);
    // Red where both quads are, green where the textured one alone
    // is, and the blue of the Clear where the stencil kept the red one
    // out and where nothing drew.
    assert_eq!(
        [pixel(0), pixel(1), pixel(2), pixel(3)],
        [0xF800, 0x07E0, 0x0010, 0x0010]
    );
    let counts = cpu.bus.toadforce.as_ref().expect("a ToadForce").counts();
    assert_eq!(counts.rejected, 0);
    assert_eq!(counts.draws, 2);
}

// Cube textures and blended vertices on a ToadForce.

const DEV_CREATE_CUBE_TEXTURE: u32 = 22;
const RES_GET_TYPE: u32 = 10;
const BASE_GET_LEVEL_COUNT: u32 = 13;
const CUBE_GET_CUBE_MAP_SURFACE: u32 = 15;
const CUBE_LOCK_RECT: u32 = 16;
const CUBE_UNLOCK_RECT: u32 = 17;
const D3DRTYPE_CUBETEXTURE: u32 = 5;
const D3DERR_NOTAVAILABLE: u32 = 0x8876_086A;
const D3DRS_CULLMODE: u32 = 22;
const D3DRS_LIGHTING: u32 = 137;
/// XYZRHW with one set of three texture coordinates.
const FVF_CUBE: u32 = 0x1_0104;
/// XYZB1 with a diffuse colour: one weight. With LASTBETA_UBYTE4 the
/// one beta is the matrix indices.
const FVF_WEIGHT: u32 = 0x046;
const FVF_INDICES: u32 = 0x1046;

/// A full screen 640x480 R5G6B5 device with one lockable back buffer.
fn lockable_present(d: &mut [u8]) {
    d[CLASS as usize..CLASS as usize + 7].copy_from_slice(b"Static\0");
    for (i, v) in [640, 480, D3DFMT_R5G6B5, 1, 0, D3DSWAPEFFECT_DISCARD]
        .iter()
        .enumerate()
    {
        put32(d, PRESENT + 4 * i as u32, *v);
    }
    put32(d, PRESENT + 40, D3DPRESENTFLAG_LOCKABLE_BACKBUFFER);
}

/// The ToadForce programs also use a depth buffer with a stencil.
fn toadforce_present(d: &mut [u8]) {
    lockable_present(d);
    put32(d, PRESENT + 32, 1);
    put32(d, PRESENT + 36, D3DFMT_D24S8);
}

fn create_device(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    behavior: u32,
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
            Arg::I(0x40_0000),
            Arg::I(0),
        ],
    )?;
    a.mov(dword_ptr(l.at(HWND)), eax)?;
    a.mov(dword_ptr(l.at(PRESENT + 24)), eax)?;
    c.api(a, l, DIRECT3D_CREATE8, &[Arg::I(D3D_SDK_VERSION)])?;
    a.mov(dword_ptr(l.at(D3D)), eax)?;
    c.com(
        a,
        l,
        D3D,
        D3D8_CREATE_DEVICE,
        &[
            Arg::I(0),
            Arg::I(D3DDEVTYPE_HAL),
            Arg::Val(HWND),
            Arg::I(behavior),
            Arg::At(PRESENT),
            Arg::At(DEVICE),
        ],
    )
}

/// The start of a ToadForce program: a window, Direct3D 8 and a device
/// with hardware vertex processing, cleared to blue. Four calls.
fn toadforce_device(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    create_device(a, l, c, D3DCREATE_HARDWARE_VERTEXPROCESSING)?;
    let clear = [
        Arg::I(0),
        Arg::I(0),
        Arg::I(7),
        Arg::I(0xFF00_0080),
        Arg::I(1.0f32.to_bits()),
        Arg::I(0),
    ];
    c.com(a, l, DEVICE, DEV_CLEAR, &clear)
}

/// The end of a ToadForce program: the back buffer locked and the
/// pixels at `read` copied to PIXELS, and the number of calls kept.
fn toadforce_pixels(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    read: &[(u32, u32)],
) -> Result<(), IcedError> {
    let back = [Arg::I(0), Arg::I(0), Arg::At(BACK)];
    c.com(a, l, DEVICE, DEV_GET_BACK_BUFFER, &back)?;
    read_back_pixels(a, l, c, read, PIXELS)
}

fn read_back_pixels(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    read: &[(u32, u32)],
    pixels: u32,
) -> Result<(), IcedError> {
    let lock = [Arg::At(BACK_LOCKED), Arg::I(0), Arg::I(0)];
    c.com(a, l, BACK, SURF_LOCK_RECT, &lock)?;
    for (i, &(x, y)) in read.iter().enumerate() {
        a.mov(eax, dword_ptr(l.at(BACK_LOCKED)))?;
        a.imul_3(eax, eax, y as i32)?;
        a.add(eax, dword_ptr(l.at(BACK_LOCKED + 4)))?;
        a.movzx(eax, word_ptr(eax + 2 * x))?;
        a.mov(dword_ptr(l.at(pixels + 4 * i as u32)), eax)?;
    }
    Ok(())
}

/// The colours of the cube texture's faces, in the order of
/// D3DCUBEMAP_FACES: +x, -x, +y, -y, +z, -z.
const FACE_COLOURS: [u32; 6] = [
    0xFFFF_0000,
    0xFF00_FFFF,
    0xFFFF_FF00,
    0xFF00_FF00,
    0xFF00_00FF,
    0xFFFF_00FF,
];

/// The program: a cube texture of 4x4 A8R8G8B8 faces, each locked and
/// filled with its colour, sampled by two quads of screen vertices
/// whose texture coordinates point along +x and along -y. Then the
/// calls whose results the test checks: the texture's level count and
/// type, a face that doesn't exist, a cube texture whose edge isn't a
/// power of two, and the formats CheckDeviceFormat is asked about.
fn cube_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    toadforce_present(&mut d);
    let mut quad = |at: u32, x0: f32, direction: [f32; 3]| {
        let corners = [
            [0.0, 0.0],
            [32.0, 0.0],
            [0.0, 32.0],
            [32.0, 0.0],
            [32.0, 32.0],
            [0.0, 32.0],
        ];
        for (i, [x, y]) in corners.into_iter().enumerate() {
            let [u, v, w] = direction;
            put_f32s(&mut d, at + 28 * i as u32, &[x0 + x, y, 0.5, 1.0, u, v, w]);
        }
    };
    quad(QUAD, 0.0, [1.0, 0.1, 0.2]);
    quad(QUAD1, 32.0, [0.1, -1.0, 0.2]);
    program(&[USER32, D3D8], &d, |a, l| {
        let mut c = Calls { next: 0 };
        toadforce_device(a, l, &mut c)?;
        let create = |edge: u32, out: u32| {
            [
                Arg::I(edge),
                Arg::I(1),
                Arg::I(0),
                Arg::I(D3DFMT_A8R8G8B8),
                Arg::I(D3DPOOL_MANAGED),
                Arg::At(out),
            ]
        };
        c.com(a, l, DEVICE, DEV_CREATE_CUBE_TEXTURE, &create(4, TEXTURE))?;
        for (face, colour) in FACE_COLOURS.into_iter().enumerate() {
            let face = Arg::I(face as u32);
            let lock = [face, Arg::I(0), Arg::At(TEX_LOCKED), Arg::I(0), Arg::I(0)];
            c.com(a, l, TEXTURE, CUBE_LOCK_RECT, &lock)?;
            // Four rows of four pixels, a pitch apart.
            a.mov(edx, dword_ptr(l.at(TEX_LOCKED + 4)))?;
            a.mov(eax, colour)?;
            a.cld()?;
            for _ in 0..4 {
                a.mov(edi, edx)?;
                a.mov(ecx, 4u32)?;
                a.rep().stosd()?;
                a.add(edx, dword_ptr(l.at(TEX_LOCKED)))?;
            }
            c.com(a, l, TEXTURE, CUBE_UNLOCK_RECT, &[face, Arg::I(0)])?;
        }
        c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER, &[Arg::I(FVF_CUBE)])?;
        c.com(a, l, DEVICE, DEV_BEGIN_SCENE, &[])?;
        let texture = [Arg::I(0), Arg::Val(TEXTURE)];
        c.com(a, l, DEVICE, DEV_SET_TEXTURE, &texture)?;
        for quad in [QUAD, QUAD1] {
            let args = [
                Arg::I(D3DPT_TRIANGLELIST),
                Arg::I(2),
                Arg::At(quad),
                Arg::I(28),
            ];
            c.com(a, l, DEVICE, DEV_DRAW_PRIMITIVE_UP, &args)?;
        }
        c.com(a, l, DEVICE, DEV_END_SCENE, &[])?;
        toadforce_pixels(a, l, &mut c, &CUBE_READ)?;
        let face = [Arg::I(5), Arg::I(0), Arg::At(SOURCE)];
        c.com(a, l, TEXTURE, CUBE_GET_CUBE_MAP_SURFACE, &face)?;
        // The eight calls the test tells apart.
        c.com(a, l, TEXTURE, BASE_GET_LEVEL_COUNT, &[])?;
        c.com(a, l, TEXTURE, RES_GET_TYPE, &[])?;
        let face = [Arg::I(6), Arg::I(0), Arg::At(SOURCE1)];
        c.com(a, l, TEXTURE, CUBE_GET_CUBE_MAP_SURFACE, &face)?;
        c.com(a, l, DEVICE, DEV_CREATE_CUBE_TEXTURE, &create(6, ODD_TEXTURE))?;
        for (usage, format) in [
            (0, D3DFMT_A8R8G8B8),
            (0, D3DFMT_DXT1),
            (0, D3DFMT_D24S8),
            (D3DUSAGE_DEPTHSTENCIL, D3DFMT_D24S8),
        ] {
            c.com(
                a,
                l,
                D3D,
                D3D8_CHECK_DEVICE_FORMAT,
                &[
                    Arg::I(0),
                    Arg::I(D3DDEVTYPE_HAL),
                    Arg::I(D3DFMT_R5G6B5),
                    Arg::I(usage),
                    Arg::I(D3DRTYPE_CUBETEXTURE),
                    Arg::I(format),
                ],
            )?;
        }
        c.com(a, l, DEVICE, DEV_GET_DEVICE_CAPS, &[Arg::At(DEVICE_CAPS)])?;
        a.mov(dword_ptr(l.at(RESULTS + 4 * CALLS)), c.next as i32)?;
        finish(a, l)
    })
}

/// The pixels the cube program reads: in the first quad, in the second
/// and past both.
const CUBE_READ: [(u32, u32); 3] = [(16, 16), (48, 16), (100, 16)];

#[test]
fn a_toadforce_makes_cube_textures_in_direct3d_8() {
    let (exe, data) = cube_program();
    let mut cpu = machine_toadforce("d3d8_toadforce_cube", exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + DONE), 1);
    let calls = peek(&cpu, data + RESULTS + 4 * CALLS);
    let r = results(&cpu, data, calls);
    // Every call after CreateWindowExA and Direct3DCreate8 succeeds up
    // to the last nine. Those are: one level and D3DRTYPE_CUBETEXTURE;
    // no seventh face; no cube texture with an edge of 6; A8R8G8B8 and
    // DXT1 are cube texture formats, and a depth format is none, as a
    // texture or as a depth buffer; GetDeviceCaps.
    let (draws, told) = r.split_at(r.len() - 9);
    assert!(draws[2..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    assert_eq!(
        told,
        [
            1,
            D3DRTYPE_CUBETEXTURE,
            D3DERR_INVALIDCALL,
            D3DERR_INVALIDCALL,
            0,
            0,
            D3DERR_NOTAVAILABLE,
            D3DERR_NOTAVAILABLE,
            0
        ]
    );
    assert_ne!(peek(&cpu, data + SOURCE), 0);
    assert_eq!(peek(&cpu, data + SOURCE1), 0);
    assert_eq!(peek(&cpu, data + ODD_TEXTURE), 0);
    // D3DPTEXTURECAPS_CUBEMAP, MIPCUBEMAP and CUBEMAP_POW2.
    assert_eq!(peek(&cpu, data + DEVICE_CAPS + 4 * 15) & 0x3_0800, 0x3_0800);
    // D3DCAPS2_FULLSCREENGAMMA: the card has a gamma ramp, and games
    // such as Max Payne set none without the bit.
    assert_eq!(peek(&cpu, data + DEVICE_CAPS + 4 * 3) & 0x2_0000, 0x2_0000);
    // CubeTextureFilterCaps are the TextureFilterCaps: the card filters
    // a cube texture's faces as it does a texture.
    let filters = peek(&cpu, data + DEVICE_CAPS + 4 * 16);
    assert_ne!(filters, 0);
    assert_eq!(peek(&cpu, data + DEVICE_CAPS + 4 * 17), filters);
    // A face is 4 pixels of 4 bytes wide.
    assert_eq!(peek(&cpu, data + TEX_LOCKED), 16);
    let pixel = |i: u32| peek(&cpu, data + PIXELS + 4 * i);
    // The red of +x, the green of -y, and the blue of the Clear.
    assert_eq!([pixel(0), pixel(1), pixel(2)], [0xF800, 0x07E0, 0x0010]);
    let counts = cpu.bus.toadforce.as_ref().expect("a ToadForce").counts();
    assert_eq!(counts.rejected, 0);
    assert_eq!(counts.draws, 2);
}

/// The pixels the blending program reads: in the triangle the weights
/// moved, where it would be without them, and in the triangle the
/// indices moved.
const BLEND_READ: [(u32, u32); 3] = [(300, 20), (100, 20), (400, 260)];

/// The program: the world matrix 1 moves by the width of the top left
/// quarter. A red triangle in that quarter, each vertex with a weight
/// of 0.25 for matrix 0, is drawn with D3DVBF_1WEIGHTS: three quarters
/// of the way. A green one in the bottom left quarter, each vertex
/// with the index 1, is drawn with D3DVBF_0WEIGHTS and indexed
/// blending: all the way.
fn card_blend_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    toadforce_present(&mut d);
    put_f32s(&mut d, MATRICES, &moving([0.0; 3]));
    put_f32s(&mut d, MATRICES + 64, &moving([1.0, 0.0, 0.0]));
    let mut triangle = |at: u32, top: f32, beta: u32, colour: u32| {
        for (i, [x, y]) in [[-1.0, top], [0.0, top], [-1.0, top - 1.0]].into_iter().enumerate() {
            let at = at + 20 * i as u32;
            put_f32s(&mut d, at, &[x, y, 0.5]);
            put32(&mut d, at + 12, beta);
            put32(&mut d, at + 16, colour);
        }
    };
    triangle(VERTICES, 1.0, 0.25f32.to_bits(), 0xFFFF_0000);
    triangle(VERTICES1, 0.0, 1, 0xFF00_FF00);
    program(&[USER32, D3D8], &d, |a, l| {
        let mut c = Calls { next: 0 };
        toadforce_device(a, l, &mut c)?;
        let state = |a: &mut CodeAssembler, c: &mut Calls, s: u32, v: u32| {
            c.com(a, l, DEVICE, DEV_SET_RENDER_STATE, &[Arg::I(s), Arg::I(v)])
        };
        let draw = |a: &mut CodeAssembler, c: &mut Calls, vertices: u32| {
            let args = [
                Arg::I(D3DPT_TRIANGLELIST),
                Arg::I(1),
                Arg::At(vertices),
                Arg::I(20),
            ];
            c.com(a, l, DEVICE, DEV_DRAW_PRIMITIVE_UP, &args)
        };
        for k in 0..2 {
            let args = [Arg::I(D3DTS_WORLD + k), Arg::At(MATRICES + 64 * k)];
            c.com(a, l, DEVICE, DEV_SET_TRANSFORM, &args)?;
        }
        state(a, &mut c, D3DRS_LIGHTING, 0)?;
        state(a, &mut c, D3DRS_CULLMODE, 1)?;
        c.com(a, l, DEVICE, DEV_BEGIN_SCENE, &[])?;
        c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER, &[Arg::I(FVF_WEIGHT)])?;
        state(a, &mut c, D3DRS_VERTEXBLEND, D3DVBF_1WEIGHTS)?;
        draw(a, &mut c, VERTICES)?;
        c.com(a, l, DEVICE, DEV_SET_VERTEX_SHADER, &[Arg::I(FVF_INDICES)])?;
        state(a, &mut c, D3DRS_VERTEXBLEND, D3DVBF_0WEIGHTS)?;
        state(a, &mut c, D3DRS_INDEXEDVERTEXBLENDENABLE, 1)?;
        draw(a, &mut c, VERTICES1)?;
        c.com(a, l, DEVICE, DEV_END_SCENE, &[])?;
        toadforce_pixels(a, l, &mut c, &BLEND_READ)?;
        a.mov(dword_ptr(l.at(RESULTS + 4 * CALLS)), c.next as i32)?;
        finish(a, l)
    })
}

#[test]
fn a_toadforce_blends_vertices_by_their_weights_and_the_pipeline_by_their_indices() {
    let (exe, data) = card_blend_program();
    let mut cpu = machine_toadforce("d3d8_toadforce_blend", exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + DONE), 1);
    let calls = peek(&cpu, data + RESULTS + 4 * CALLS);
    let r = results(&cpu, data, calls);
    assert!(r[2..].iter().all(|&hr| hr == 0), "results: {r:X?}");
    let pixel = |i: u32| peek(&cpu, data + PIXELS + 4 * i);
    // Red 240 pixels to the right of where the vertices are, the blue
    // of the Clear where they are, and green 320 pixels to the right.
    assert_eq!([pixel(0), pixel(1), pixel(2)], [0xF800, 0x0010, 0x07E0]);
    // The card transformed the draw blended by weights. The one whose
    // matrices the indices name came from the pipeline, as screen
    // vertices.
    let counts = cpu.bus.toadforce.as_ref().expect("a ToadForce").counts();
    assert_eq!(counts.rejected, 0);
    assert_eq!((counts.draws, counts.transformed), (2, 1), "{counts:?}");
}

// The frame rate cap (`fps_cap`) at Present.

const DEV_PRESENT: u32 = 15;
const D3DPRESENT_INTERVAL_IMMEDIATE: u32 = 0x8000_0000;
/// Where the capped program counts its frames, and its second thread
/// its passes.
const FRAMES: u32 = 0x1F00;
const WORKER: u32 = 0x1F04;

/// A full-screen program on a ToadForce presenting as fast as it can,
/// with D3DPRESENT_INTERVAL_IMMEDIATE, counting its frames in FRAMES,
/// while a second thread counts in WORKER.
fn presenting_program() -> (Vec<u8>, u32) {
    const CREATE_THREAD: usize = 2;
    let mut d = vec![0u8; DATA_SIZE];
    toadforce_present(&mut d);
    put32(&mut d, PRESENT + 48, D3DPRESENT_INTERVAL_IMMEDIATE);
    let kernel32: (&str, &[&str]) = ("KERNEL32.DLL", &["CreateThread"]);
    program(&[USER32, D3D8, kernel32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        toadforce_device(a, l, &mut c)?;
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
        c.api(a, l, CREATE_THREAD, &[])?;
        a.set_label(&mut frame)?;
        let present = [Arg::I(0), Arg::I(0), Arg::I(0), Arg::I(0)];
        c.com(a, l, DEVICE, DEV_PRESENT, &present)?;
        a.inc(dword_ptr(l.at(FRAMES)))?;
        a.jmp(frame)
    })
}

#[test]
fn present_comes_at_the_frame_rate_caps_rate() {
    let (exe, data) = presenting_program();
    let rate = |test: &str, fps: Option<u32>| {
        let mut cpu = machine_toadforce(test, exe.clone());
        cpu.bus.set_fps_cap(fps);
        let run_until = |cpu: &mut rust_dos::cpu::Cpu, done: &dyn Fn(&rust_dos::cpu::Cpu) -> bool| {
            for _ in 0..200_000 {
                cpu.bus.start_batch(cpu.bus.clock.icount + 5_000);
                rust_dos::exec::run_batch(cpu, &mut rust_dos::exec::NoHook, false);
                if cpu.cr0 & 0x8000_0001 == 0x8000_0001 && done(cpu) {
                    return;
                }
            }
            panic!("the program didn't get there, at {:X}", cpu.eip());
        };
        run_until(&mut cpu, &|cpu| peek(cpu, data + FRAMES) >= 3);
        let start = cpu.bus.clock.now_ns();
        let (frames, worker) = (peek(&cpu, data + FRAMES), peek(&cpu, data + WORKER));
        run_until(&mut cpu, &|cpu| cpu.bus.clock.now_ns() >= start + 1_000_000_000);
        let seconds = (cpu.bus.clock.now_ns() - start) as f64 / 1e9;
        let shown = f64::from(peek(&cpu, data + FRAMES) - frames) / seconds;
        (shown, peek(&cpu, data + WORKER) - worker)
    };
    let (capped, worker) = rate("d3d8_present_cap_30", Some(30));
    assert!((capped - 30.0).abs() < 1.5, "{capped} presents a second");
    assert!(worker > 100_000, "the other thread ran {worker} passes");
    let (uncapped, _) = rate("d3d8_present_cap_off", None);
    assert!(uncapped > 60.0, "{uncapped} presents a second without the cap");
}

// The device window of full screen.

/// Where the program keeps the window's rectangle after CreateDevice.
const WINDOW_RECT: u32 = 0x800;
const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOPMOST: u32 = 0x8;
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;

/// The program: a 640x480 window, shown, as a game makes its window
/// before it takes a larger mode, then a device of full screen at
/// 800x600 on it, and the window's rectangle, style and extended style.
fn device_window_program() -> (Vec<u8>, u32) {
    const GET_WINDOW_RECT: usize = 1;
    const GET_WINDOW_LONG: usize = 2;
    const CREATE8: usize = 3;
    let mut d = vec![0u8; DATA_SIZE];
    toadforce_present(&mut d);
    put32(&mut d, PRESENT, 800);
    put32(&mut d, PRESENT + 4, 600);
    let user32: (&str, &[&str]) = (
        "USER32.DLL",
        &["CreateWindowExA", "GetWindowRect", "GetWindowLongA"],
    );
    program(&[user32, D3D8], &d, |a, l| {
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
            Arg::I(0x40_0000),
            Arg::I(0),
        ];
        c.api(a, l, CREATE_WINDOW, &window)?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        c.api(a, l, CREATE8, &[Arg::I(D3D_SDK_VERSION)])?;
        a.mov(dword_ptr(l.at(D3D)), eax)?;
        let create = [
            Arg::I(0),
            Arg::I(D3DDEVTYPE_HAL),
            Arg::Val(HWND),
            Arg::I(D3DCREATE_HARDWARE_VERTEXPROCESSING),
            Arg::At(PRESENT),
            Arg::At(DEVICE),
        ];
        c.com(a, l, D3D, D3D8_CREATE_DEVICE, &create)?;
        let rect = [Arg::Val(HWND), Arg::At(WINDOW_RECT)];
        c.api(a, l, GET_WINDOW_RECT, &rect)?;
        for index in [GWL_STYLE, GWL_EXSTYLE] {
            let long = [Arg::Val(HWND), Arg::I(index as u32)];
            c.api(a, l, GET_WINDOW_LONG, &long)?;
        }
        a.mov(dword_ptr(l.at(RESULTS + 4 * CALLS)), c.next as i32)?;
        finish(a, l)
    })
}

/// A device of full screen makes its device window cover the screen of
/// its mode, shown and topmost, as Wine's d3d8 test_window_style finds
/// on Windows; the window keeps its style otherwise. Magic & Mayhem:
/// The Art of Magic makes its window at 640x480 and plays at 800x600,
/// and before this the mouse's messages beyond 640x480 went to no
/// window of the game's.
#[test]
fn a_full_screen_device_window_covers_the_screen_of_its_mode() {
    let (exe, data) = device_window_program();
    let mut cpu = machine_toadforce("d3d8_device_window", exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + DONE), 1);
    let calls = peek(&cpu, data + RESULTS + 4 * CALLS);
    let r = results(&cpu, data, calls);
    assert_eq!(r[2], 0, "CreateDevice: {r:X?}");
    assert_eq!(r[3], 1, "GetWindowRect: {r:X?}");
    let rect: Vec<u32> = (0..4)
        .map(|i| peek(&cpu, data + WINDOW_RECT + 4 * i))
        .collect();
    assert_eq!(rect, [0, 0, 800, 600]);
    // The style CreateWindowExA gave it (a top-level window clips its
    // siblings).
    assert_eq!(r[4], WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS, "style");
    assert_eq!(
        r[5] & WS_EX_TOPMOST,
        WS_EX_TOPMOST,
        "extended style {:X}",
        r[5]
    );
}

// The focus window's procedure.

/// The focus window program's data: its windows, the window its
/// procedure counts messages of, what the procedure saw, and the
/// window class it registers.
const FOCUS: u32 = 0x700;
const DEVWIN: u32 = 0x704;
const FILTER: u32 = 0x708;
const FILTERED_COUNT: u32 = 0x70C;
const SETFOCUS: u32 = 0x710;
const SETFOCUS_AT_CREATE: u32 = 0x714;
const PROC_DURING: u32 = 0x718;
const USER_SEEN: u32 = 0x71C;
const THREAD_WINDOW: u32 = 0x720;
const THREAD_DONE: u32 = 0x724;
const THREAD: u32 = 0x728;
const PROC: u32 = 0x72C;
const DEF_PROC: u32 = 0x730;
const WNDCLASS: u32 = 0x740;
const MSG: u32 = 0x780;
const NAME: u32 = 0x7C0;
const GWL_WNDPROC: i32 = -4;
const WM_SIZE: u32 = 0x5;
const WM_SETFOCUS: u32 = 0x7;
const WM_DISPLAYCHANGE: u32 = 0x7E;
const WM_IME_NOTIFY: u32 = 0x282;
const WM_USER: u32 = 0x400;
const IUNKNOWN_RELEASE: u32 = 2;

/// The program of Wine's d3d8 test_wndproc: a focus window and a device
/// window of a class whose procedure counts the messages of the window
/// in FILTER (in FILTERED_COUNT, but WM_DISPLAYCHANGE and
/// WM_IME_NOTIFY), and the focus window's WM_SETFOCUS and WM_USER, and
/// keeps the focus window's GWL_WNDPROC when the device window gets
/// WM_SIZE. Devices of full screen at 800x600: on the device window, on
/// the focus window, and on the device window again with the program's
/// SetWindowLongA of the focus window's procedure before Release. Then a
/// second thread makes a device on a window of its own, whose procedure
/// ends the thread at WM_SIZE, inside the device's change of its
/// windows, and the program sends the focus window WM_USER.
fn focus_window_program() -> (Vec<u8>, u32) {
    const REGISTER_CLASS: usize = 1;
    const GET_WINDOW_LONG: usize = 2;
    const SET_WINDOW_LONG: usize = 3;
    const DEF_WINDOW_PROC: usize = 4;
    const PEEK_MESSAGE: usize = 5;
    const SEND_MESSAGE: usize = 6;
    const CREATE8: usize = 7;
    const CREATE_THREAD: usize = 8;
    const WAIT: usize = 9;
    const EXIT_THREAD: usize = 10;
    let mut d = vec![0u8; DATA_SIZE];
    toadforce_present(&mut d);
    put32(&mut d, PRESENT, 800);
    put32(&mut d, PRESENT + 4, 600);
    d[NAME as usize..NAME as usize + 6].copy_from_slice(b"Focus\0");
    let user32: (&str, &[&str]) = (
        "USER32.DLL",
        &[
            "CreateWindowExA",
            "RegisterClassA",
            "GetWindowLongA",
            "SetWindowLongA",
            "DefWindowProcA",
            "PeekMessageA",
            "SendMessageA",
        ],
    );
    let kernel32: (&str, &[&str]) = (
        "KERNEL32.DLL",
        &["CreateThread", "WaitForSingleObject", "ExitThread"],
    );
    program(&[user32, D3D8, kernel32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        // The window procedure, whose address the call pushes.
        let mut start = a.create_label();
        a.call(start)?;
        let (mut counted, mut focus_done, mut def) =
            (a.create_label(), a.create_label(), a.create_label());
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(ecx, dword_ptr(esp + 8))?;
        a.cmp(eax, dword_ptr(l.at(FILTER)))?;
        a.jne(counted)?;
        a.cmp(ecx, WM_DISPLAYCHANGE)?;
        a.je(counted)?;
        a.cmp(ecx, WM_IME_NOTIFY)?;
        a.je(counted)?;
        a.inc(dword_ptr(l.at(FILTERED_COUNT)))?;
        a.set_label(&mut counted)?;
        a.cmp(eax, dword_ptr(l.at(FOCUS)))?;
        a.jne(focus_done)?;
        let mut not_setfocus = a.create_label();
        a.cmp(ecx, WM_SETFOCUS)?;
        a.jne(not_setfocus)?;
        a.inc(dword_ptr(l.at(SETFOCUS)))?;
        a.set_label(&mut not_setfocus)?;
        a.cmp(ecx, WM_USER)?;
        a.jne(focus_done)?;
        a.inc(dword_ptr(l.at(USER_SEEN)))?;
        a.set_label(&mut focus_done)?;
        a.cmp(ecx, WM_SIZE)?;
        a.jne(def)?;
        let mut not_device = a.create_label();
        a.cmp(eax, dword_ptr(l.at(DEVWIN)))?;
        a.jne(not_device)?;
        a.push(GWL_WNDPROC)?;
        a.push(dword_ptr(l.at(FOCUS)))?;
        a.call(l.import(GET_WINDOW_LONG))?;
        a.mov(dword_ptr(l.at(PROC_DURING)), eax)?;
        a.jmp(def)?;
        a.set_label(&mut not_device)?;
        a.cmp(eax, dword_ptr(l.at(THREAD_WINDOW)))?;
        a.jne(def)?;
        a.mov(dword_ptr(l.at(THREAD_DONE)), 1)?;
        a.push(0)?;
        a.call(l.import(EXIT_THREAD))?;
        a.set_label(&mut def)?;
        a.jmp(l.import(DEF_WINDOW_PROC))?;

        a.set_label(&mut start)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(PROC)), eax)?;
        a.mov(dword_ptr(l.at(WNDCLASS + 4)), eax)?;
        a.mov(dword_ptr(l.at(WNDCLASS + 16)), 0x40_0000)?;
        a.mov(dword_ptr(l.at(WNDCLASS + 36)), l.at(NAME) as u32)?;
        a.mov(eax, l.import(DEF_WINDOW_PROC))?;
        a.mov(dword_ptr(l.at(DEF_PROC)), eax)?;
        c.api(a, l, REGISTER_CLASS, &[Arg::At(WNDCLASS)])?;
        let window = [
            Arg::I(0),
            Arg::At(NAME),
            Arg::At(NAME),
            Arg::I(WS_POPUP | WS_VISIBLE),
            Arg::I(0),
            Arg::I(0),
            Arg::I(640),
            Arg::I(480),
            Arg::I(0),
            Arg::I(0),
            Arg::I(0x40_0000),
            Arg::I(0),
        ];
        c.api(a, l, CREATE_WINDOW, &window)?;
        a.mov(dword_ptr(l.at(FOCUS)), eax)?;
        c.api(a, l, CREATE_WINDOW, &window)?;
        a.mov(dword_ptr(l.at(DEVWIN)), eax)?;
        let long = [Arg::Val(FOCUS), Arg::I(GWL_WNDPROC as u32)];
        c.api(a, l, GET_WINDOW_LONG, &long)?;
        c.api(a, l, CREATE8, &[Arg::I(D3D_SDK_VERSION)])?;
        a.mov(dword_ptr(l.at(D3D)), eax)?;
        let create = [
            Arg::I(0),
            Arg::I(D3DDEVTYPE_HAL),
            Arg::Val(FOCUS),
            Arg::I(D3DCREATE_HARDWARE_VERTEXPROCESSING),
            Arg::At(PRESENT),
            Arg::At(DEVICE),
        ];
        let device_window = |a: &mut CodeAssembler, window: u32| -> Result<(), IcedError> {
            a.mov(eax, dword_ptr(l.at(window)))?;
            a.mov(dword_ptr(l.at(PRESENT + 24)), eax)
        };
        // r[5]: on the device window.
        device_window(a, DEVWIN)?;
        c.com(a, l, D3D, D3D8_CREATE_DEVICE, &create)?;
        a.mov(eax, dword_ptr(l.at(SETFOCUS)))?;
        a.mov(dword_ptr(l.at(SETFOCUS_AT_CREATE)), eax)?;
        c.api(a, l, GET_WINDOW_LONG, &long)?;
        a.mov(eax, dword_ptr(l.at(FOCUS)))?;
        a.mov(dword_ptr(l.at(FILTER)), eax)?;
        c.com(a, l, DEVICE, IUNKNOWN_RELEASE, &[])?;
        c.api(a, l, GET_WINDOW_LONG, &long)?;
        // r[9]: on the focus window.
        device_window(a, FOCUS)?;
        c.com(a, l, D3D, D3D8_CREATE_DEVICE, &create)?;
        c.com(a, l, DEVICE, IUNKNOWN_RELEASE, &[])?;
        // r[11]: on the device window, the procedure changed.
        device_window(a, DEVWIN)?;
        c.com(a, l, D3D, D3D8_CREATE_DEVICE, &create)?;
        let set = [
            Arg::Val(FOCUS),
            Arg::I(GWL_WNDPROC as u32),
            Arg::Val(DEF_PROC),
        ];
        c.api(a, l, SET_WINDOW_LONG, &set)?;
        c.com(a, l, DEVICE, IUNKNOWN_RELEASE, &[])?;
        c.api(a, l, GET_WINDOW_LONG, &long)?;
        let set = [Arg::Val(FOCUS), Arg::I(GWL_WNDPROC as u32), Arg::Val(PROC)];
        c.api(a, l, SET_WINDOW_LONG, &set)?;
        a.mov(dword_ptr(l.at(FILTER)), 0)?;
        // r[16]: a new focus window, whose procedure no device put
        // DirectDraw's in front of.
        c.api(a, l, CREATE_WINDOW, &window)?;
        a.mov(dword_ptr(l.at(FOCUS)), eax)?;
        // r[17]: the second thread, which ends inside CreateDevice. The
        // program handles the messages it sends the focus window until
        // then. CreateThread's last three arguments, then its start
        // address, which the call pushes: the code after it, the
        // thread's.
        let (mut thread, mut pump) = (a.create_label(), a.create_label());
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(thread)?;
        let mut tc = Calls { next: 30 };
        tc.api(a, l, CREATE_WINDOW, &window)?;
        a.mov(dword_ptr(l.at(THREAD_WINDOW)), eax)?;
        a.mov(dword_ptr(l.at(PRESENT + 24)), eax)?;
        tc.com(a, l, D3D, D3D8_CREATE_DEVICE, &create)?;
        a.push(0)?;
        a.call(l.import(EXIT_THREAD))?;
        a.set_label(&mut thread)?;
        a.push(0)?;
        a.push(0)?;
        c.api(a, l, CREATE_THREAD, &[])?;
        a.mov(dword_ptr(l.at(THREAD)), eax)?;
        a.set_label(&mut pump)?;
        let peek_args = [Arg::At(MSG), Arg::I(0), Arg::I(0), Arg::I(0), Arg::I(1)];
        let mut pc = Calls { next: 40 };
        pc.api(a, l, PEEK_MESSAGE, &peek_args)?;
        a.cmp(dword_ptr(l.at(THREAD_DONE)), 0)?;
        a.je(pump)?;
        c.api(a, l, WAIT, &[Arg::Val(THREAD), Arg::I(u32::MAX)])?;
        let send = [Arg::Val(FOCUS), Arg::I(WM_USER), Arg::I(0), Arg::I(0)];
        c.api(a, l, SEND_MESSAGE, &send)?;
        a.mov(dword_ptr(l.at(RESULTS + 4 * CALLS)), c.next as i32)?;
        finish(a, l)
    })
}

/// The focus window program run to its end: the machine, where its data
/// is, and its calls' results.
fn run_focus_window_program(test: &str) -> (Box<rust_dos::cpu::Cpu>, u32, Vec<u32>) {
    let (exe, data) = focus_window_program();
    let mut cpu = machine_toadforce(test, exe);
    run_until_done(&mut cpu, data);
    let calls = peek(&cpu, data + RESULTS + 4 * CALLS);
    let r = results(&cpu, data, calls);
    assert_ne!(r[0], 0, "RegisterClassA: {r:X?}");
    assert_eq!(r[5], 0, "CreateDevice on the device window: {r:X?}");
    (cpu, data, r)
}

/// CreateDevice of full screen makes the focus window the foreground
/// one: it gets WM_SETFOCUS, as Wine's d3d8 test_wndproc finds on
/// Windows.
#[test]
fn a_full_screen_device_activates_its_focus_window() {
    let (cpu, data, _) = run_focus_window_program("d3d8_focus_activate");
    assert_eq!(peek(&cpu, data + SETFOCUS_AT_CREATE), 1, "WM_SETFOCUS");
}

/// Direct3D 8's device of full screen puts its procedure in front of
/// the focus window's from CreateDevice until Release, and while it
/// changes its windows passes the focus window's messages to
/// DefWindowProc, as Wine's d3d8 test_wndproc finds on Windows: the
/// procedure GetWindowLongA gives is another than the program's after
/// CreateDevice, also while the device window gets WM_SIZE, and the
/// program's after Release, unless the program changed it in between.
/// A device on the focus window sends its procedure no message.
#[test]
fn a_full_screen_device_hooks_its_focus_window_procedure() {
    let (cpu, data, r) = run_focus_window_program("d3d8_focus_hook");
    let proc = peek(&cpu, data + PROC);
    let def_proc = peek(&cpu, data + DEF_PROC);
    assert_eq!(r[3], proc, "the focus window's procedure before: {r:X?}");
    assert_ne!(r[6], proc, "Direct3D's procedure after CreateDevice");
    assert_eq!(
        peek(&cpu, data + PROC_DURING),
        r[6],
        "GetWindowLongA while the device changes its windows"
    );
    assert_eq!(r[7], 0, "Release: {r:X?}");
    assert_eq!(r[8], proc, "the program's procedure after Release");
    assert_eq!(r[9], 0, "CreateDevice on the focus window: {r:X?}");
    assert_eq!(r[10], 0, "Release: {r:X?}");
    assert_eq!(r[11], 0, "CreateDevice: {r:X?}");
    assert_ne!(r[12], proc, "SetWindowLongA's procedure before");
    assert_eq!(r[13], 0, "Release: {r:X?}");
    assert_eq!(r[14], def_proc, "the program's procedure stays");
    assert_eq!(
        peek(&cpu, data + FILTERED_COUNT),
        0,
        "messages to the focus window's procedure while filtered"
    );
}

/// A thread that ends inside CreateDevice's change of the device's
/// windows leaves no filter behind: the focus window's messages go to
/// its procedure again.
#[test]
fn the_focus_window_filter_ends_with_its_thread() {
    let (cpu, data, r) = run_focus_window_program("d3d8_focus_thread");
    assert_eq!(peek(&cpu, data + THREAD_DONE), 1, "the thread's WM_SIZE");
    assert_eq!(r[19], 0, "WaitForSingleObject: {r:X?}");
    assert_eq!(
        peek(&cpu, data + USER_SEEN),
        1,
        "WM_USER after the thread ended"
    );
}

// The adapter's identity, through Direct3D 8 and DirectDraw 7.

/// Where the identity program keeps its identifiers.
const ID_D3D8: u32 = 0x1100;
const ID_DD7: u32 = 0x1600;
const ID_DD: u32 = 0x40;
const IID_DD7: u32 = 0x50;
const D3D8_GET_ADAPTER_IDENTIFIER: u32 = 5;
const DD7_GET_DEVICE_IDENTIFIER: u32 = 27;
/// Where the identity program keeps the adapter's DISPLAY_DEVICEA, and
/// the structure's size.
const DISPLAY_DEVICE: u32 = 0x1B00;
const DISPLAY_DEVICE_SIZE: u32 = 424;

/// A program that asks Direct3D 8 for the adapter's identifier,
/// DirectDraw 7 for the device's and EnumDisplayDevicesA for the
/// adapter.
fn identity_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    // IID_IDirectDraw7: 15E65EC0-3B9C-11D2-B92F-00609797EA5B.
    put32(&mut d, IID_DD7, 0x15E6_5EC0);
    put32(&mut d, IID_DD7 + 4, 0x11D2_3B9C);
    put32(&mut d, IID_DD7 + 8, 0x6000_2FB9);
    put32(&mut d, IID_DD7 + 12, 0x5BEA_9797);
    put32(&mut d, DISPLAY_DEVICE, DISPLAY_DEVICE_SIZE);
    let ddraw = ("DDRAW.DLL", &["DirectDrawCreateEx"][..]);
    let user32 = ("USER32.DLL", &["EnumDisplayDevicesA"][..]);
    program(&[D3D8, ddraw, user32], &d, |a, l| {
        let mut c = Calls { next: 0 };
        c.api(a, l, 0, &[Arg::I(D3D_SDK_VERSION)])?;
        a.mov(dword_ptr(l.at(D3D)), eax)?;
        let args = [Arg::I(0), Arg::I(0), Arg::At(ID_D3D8)];
        c.com(a, l, D3D, D3D8_GET_ADAPTER_IDENTIFIER, &args)?;
        let args = [Arg::I(0), Arg::At(ID_DD), Arg::At(IID_DD7), Arg::I(0)];
        c.api(a, l, 1, &args)?;
        c.com(a, l, ID_DD, DD7_GET_DEVICE_IDENTIFIER, &[Arg::At(ID_DD7), Arg::I(0)])?;
        let args = [Arg::I(0), Arg::I(0), Arg::At(DISPLAY_DEVICE), Arg::I(0)];
        c.api(a, l, 2, &args)?;
        a.mov(dword_ptr(l.at(RESULTS + 4 * CALLS)), c.next as i32)?;
        finish(a, l)
    })
}

/// The text at `at`, up to its zero.
fn text_at(cpu: &rust_dos::cpu::Cpu, at: u32) -> String {
    let bytes: Vec<u8> = (0..128).flat_map(|i| peek(cpu, at + 4 * i).to_le_bytes()).collect();
    let end = bytes.iter().position(|&b| b == 0).unwrap();
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// The identifiers' driver, description, version (low and high part),
/// vendor, device, subsystem and revision.
fn identifier(cpu: &rust_dos::cpu::Cpu, at: u32) -> (String, String, [u32; 6]) {
    let words = std::array::from_fn(|i| peek(cpu, at + 1024 + 4 * i as u32));
    (text_at(cpu, at), text_at(cpu, at + 512), words)
}

/// A ToadForce gives its own identity, the same through Direct3D 8 and
/// DirectDraw, and with `toadforce_identity=geforce4_mx` an NVIDIA
/// GeForce4 MX 440's on NVIDIA's driver 4.14.10.8198, whose name
/// EnumDisplayDevicesA (Windows 98's) gives too.
#[test]
fn a_toadforce_reports_its_own_identity_or_its_preset() {
    use rust_dos::win32::identity::ToadForceIdentity;
    for identity in ToadForceIdentity::ALL {
        let (exe, data) = identity_program();
        let test = format!("d3d8_identity_{}", identity.name());
        let win98 = rust_dos::config::WindowsVersion::Win98Se;
        let mut cpu = machine_toadforce_on(&test, exe, win98);
        cpu.bus.toadforce_identity = identity;
        run_until_done(&mut cpu, data);
        let calls = peek(&cpu, data + RESULTS + 4 * CALLS);
        let r = results(&cpu, data, calls);
        assert_eq!(r[1..], [0, 0, 0, 1], "{identity:?}: {r:X?}");
        let d3d8 = identifier(&cpu, data + ID_D3D8);
        let expected = match identity {
            ToadForceIdentity::Own => (
                "display.drv",
                "ToadForce",
                [1998, 4 << 16 | 10, 0x1234, 0x7F01, 0x5446_1234, 0],
            ),
            ToadForceIdentity::GeForce4Mx => (
                "nvdisp.drv",
                "NVIDIA GeForce4 MX 440",
                [10 << 16 | 8198, 4 << 16 | 14, 0x10DE, 0x0171, 0, 0xA3],
            ),
        };
        assert_eq!((d3d8.0.as_str(), d3d8.1.as_str(), d3d8.2), expected, "{identity:?}");
        assert_eq!(identifier(&cpu, data + ID_DD7), d3d8, "{identity:?}");
        // The device identifier GUID, which has the device ID in it.
        let guid = |at: u32| peek(&cpu, data + at + 1052);
        assert_eq!(guid(ID_D3D8), 0x11CF_4A29 ^ expected.2[3], "{identity:?}");
        assert_eq!(guid(ID_DD7), guid(ID_D3D8), "{identity:?}");
        // DeviceString, at 36: Windows 98's standard driver's name for
        // the card's own identity, the preset card's otherwise.
        let string = text_at(&cpu, data + DISPLAY_DEVICE + 36);
        let expected = match identity {
            ToadForceIdentity::Own => "Standard PCI Graphics Adapter (VGA)",
            ToadForceIdentity::GeForce4Mx => "NVIDIA GeForce4 MX 440",
        };
        assert_eq!(string, expected, "{identity:?}");
    }
}

/// The imports of the programs below that start a DOS program, in this
/// order: USER32's, DDRAW's or D3D8's, KERNEL32's.
const DOS_USER32: (&str, &[&str]) = (
    "USER32.DLL",
    &[
        "CreateWindowExA",
        "PeekMessageA",
        "IsIconic",
        "ChangeDisplaySettingsA",
        "DispatchMessageA",
        "RegisterClassA",
        "DefWindowProcA",
        "SetForegroundWindow",
    ],
);
const DOS_KERNEL32: (&str, &[&str]) = (
    "KERNEL32.DLL",
    &["CreateProcessA", "Sleep", "WaitForSingleObject"],
);
const DOS_PEEK: usize = 1;
const DOS_IS_ICONIC: usize = 2;
const DOS_CHANGE_DISPLAY: usize = 3;
const DOS_DISPATCH: usize = 4;
const DOS_REGISTER_CLASS: usize = 5;
const DOS_DEF_WINDOW_PROC: usize = 6;
const DOS_SET_FOREGROUND: usize = 7;
/// The second DLL's one import.
const DOS_CREATE: usize = 8;
const DOS_CREATE_PROCESS: usize = 9;
const DOS_SLEEP: usize = 10;
const DOS_WAIT: usize = 11;
// The data of the programs that start a DOS program.
const DOS_LINE: u32 = 0x800;
const DOS_STARTUP: u32 = 0x810;
const DOS_PROCESS: u32 = 0x860;
const DOS_MSG: u32 = 0x880;
const DOS_OUT: u32 = 0x8A0;
const DOS_DEVMODE: u32 = 0x900;
const DOS_WNDCLASS: u32 = 0xB00;
const DOS_NAME: u32 = 0xB40;
/// How many WM_ACTIVATEAPP with wParam FALSE the window's procedure got.
const DOS_DEACTIVATIONS: u32 = 0xB50;
/// The lParam of the last WM_DISPLAYCHANGE since the last
/// WM_ACTIVATEAPP, and its value at the last WM_ACTIVATEAPP(TRUE) and
/// the last WM_ACTIVATEAPP(FALSE); then the same of its wParam.
const DOS_DISPLAYED: u32 = 0xB54;
const DOS_DISPLAYED_AT_RETURN: u32 = 0xB58;
const DOS_DISPLAYED_AT_LEAVE: u32 = 0xB5C;
const DOS_DEPTH: u32 = 0xB60;
const DOS_DEPTH_AT_RETURN: u32 = 0xB64;
const DOS_DEPTH_AT_LEAVE: u32 = 0xB68;

/// The data of a program that starts C:\D.COM, with a window class.
fn dos_data() -> Vec<u8> {
    let mut d = vec![0u8; DATA_SIZE];
    d[CLASS as usize..CLASS as usize + 7].copy_from_slice(b"Static\0");
    d[DOS_LINE as usize..DOS_LINE as usize + 9].copy_from_slice(b"C:\\D.COM\0");
    put32(&mut d, DOS_STARTUP, 68);
    d
}

/// A popup the screen's size of a class whose procedure counts the
/// WM_ACTIVATEAPP messages with wParam FALSE at DOS_DEACTIVATIONS, and
/// keeps the WM_DISPLAYCHANGE that came before WM_ACTIVATEAPP(TRUE)
/// (`DOS_DISPLAYED`), its handle at HWND.
fn dos_counting_window(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    const WM_ACTIVATEAPP: u32 = 0x1C;
    const WM_DISPLAYCHANGE: u32 = 0x7E;
    // The window procedure, whose address the call pushes.
    let (mut start, mut def) = (a.create_label(), a.create_label());
    let (mut activate, mut active) = (a.create_label(), a.create_label());
    a.call(start)?;
    a.cmp(dword_ptr(esp + 8), WM_DISPLAYCHANGE)?;
    a.jne(activate)?;
    a.mov(eax, dword_ptr(esp + 16))?;
    a.mov(dword_ptr(l.at(DOS_DISPLAYED)), eax)?;
    a.mov(eax, dword_ptr(esp + 12))?;
    a.mov(dword_ptr(l.at(DOS_DEPTH)), eax)?;
    a.jmp(def)?;
    a.set_label(&mut activate)?;
    a.cmp(dword_ptr(esp + 8), WM_ACTIVATEAPP)?;
    a.jne(def)?;
    a.cmp(dword_ptr(esp + 12), 0)?;
    a.jne(active)?;
    a.inc(dword_ptr(l.at(DOS_DEACTIVATIONS)))?;
    a.mov(eax, dword_ptr(l.at(DOS_DISPLAYED)))?;
    a.mov(dword_ptr(l.at(DOS_DISPLAYED_AT_LEAVE)), eax)?;
    a.mov(eax, dword_ptr(l.at(DOS_DEPTH)))?;
    a.mov(dword_ptr(l.at(DOS_DEPTH_AT_LEAVE)), eax)?;
    a.mov(dword_ptr(l.at(DOS_DISPLAYED)), 0)?;
    a.mov(dword_ptr(l.at(DOS_DEPTH)), 0)?;
    a.jmp(def)?;
    a.set_label(&mut active)?;
    a.mov(eax, dword_ptr(l.at(DOS_DISPLAYED)))?;
    a.mov(dword_ptr(l.at(DOS_DISPLAYED_AT_RETURN)), eax)?;
    a.mov(eax, dword_ptr(l.at(DOS_DEPTH)))?;
    a.mov(dword_ptr(l.at(DOS_DEPTH_AT_RETURN)), eax)?;
    a.mov(dword_ptr(l.at(DOS_DISPLAYED)), 0)?;
    a.mov(dword_ptr(l.at(DOS_DEPTH)), 0)?;
    a.set_label(&mut def)?;
    a.jmp(l.import(DOS_DEF_WINDOW_PROC))?;
    a.set_label(&mut start)?;
    a.pop(eax)?;
    a.mov(dword_ptr(l.at(DOS_WNDCLASS + 4)), eax)?;
    a.mov(dword_ptr(l.at(DOS_WNDCLASS + 16)), 0x40_0000)?;
    a.mov(dword_ptr(l.at(DOS_WNDCLASS + 36)), l.at(DOS_NAME) as u32)?;
    a.push(l.at(DOS_WNDCLASS) as i32)?;
    a.call(l.import(DOS_REGISTER_CLASS))?;
    let mut window = [Arg::I(0); 12];
    window[1] = Arg::At(DOS_NAME);
    window[2] = Arg::At(DOS_NAME);
    window[3] = Arg::I(WS_POPUP | WS_VISIBLE);
    window[6] = Arg::I(640);
    window[7] = Arg::I(480);
    window[10] = Arg::I(0x40_0000);
    c.api(a, l, CREATE_WINDOW, &window)?;
    a.mov(dword_ptr(l.at(HWND)), eax)
}

/// CreateProcessA of C:\D.COM, then four looks for messages, which
/// take the deactivation that its start gives the program's window.
fn dos_start(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    let mut child = [Arg::I(0); 10];
    child[1] = Arg::At(DOS_LINE);
    child[8] = Arg::At(DOS_STARTUP);
    child[9] = Arg::At(DOS_PROCESS);
    c.api(a, l, DOS_CREATE_PROCESS, &child)?;
    dos_messages(a, l, c)
}

/// Four looks for messages (PeekMessageA with PM_REMOVE), each message
/// dispatched.
fn dos_messages(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    for _ in 0..4 {
        let peek = [Arg::At(DOS_MSG), Arg::I(0), Arg::I(0), Arg::I(0), Arg::I(1)];
        c.api(a, l, DOS_PEEK, &peek)?;
        let mut none = a.create_label();
        a.test(eax, eax)?;
        a.jz(none)?;
        a.push(l.at(DOS_MSG) as i32)?;
        a.call(l.import(DOS_DISPATCH))?;
        a.set_label(&mut none)?;
    }
    Ok(())
}

/// A machine for a program that starts C:\D.COM, which ends at once.
fn dos_machine(test: &str, exe: Vec<u8>) -> Box<rust_dos::cpu::Cpu> {
    let mut cpu = machine(test, exe);
    // A desktop of 256 colours, as in `dosscr.c`'s runs, so that the
    // programs' modes of 16 bits change the display both ways.
    cpu.bus.win32.depth = rust_dos::config::DesktopDepth::Palette;
    // mov ax,4C05h; int 21h
    let child = [0xB8, 0x05, 0x4C, 0xCD, 0x21];
    std::fs::write(format!("target/test_win32_d3d/{test}/D.COM"), child).unwrap();
    cpu
}

/// The screen's size and the colour of its middle pixel, a frame after
/// the program's last Present.
fn dos_screen(cpu: &mut rust_dos::cpu::Cpu) -> ((u32, u32), Vec<u8>) {
    for _ in 0..40 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        rust_dos::exec::run_batch(cpu, &mut rust_dos::exec::NoHook, false);
    }
    cpu.bus.sync_display();
    let (w, h) = rust_dos::video::frame_size(&cpu.bus);
    let mut frame = rust_dos::video::Frame::new(w, h);
    rust_dos::video::render_screen(&mut frame, &cpu.bus);
    let middle = (h / 2 * w + w / 2) as usize * 4;
    ((w, h), frame.rgba[middle..middle + 3].to_vec())
}

const DEV_TEST_COOPERATIVE_LEVEL: u32 = 3;
const DEV_RESET: u32 = 14;
const DEV_VALIDATE_DEVICE: u32 = 64;
const D3DCLEAR_TARGET: u32 = 1;
const D3DERR_DEVICELOST: u32 = 0x8876_0868;
const D3DERR_DEVICENOTRESET: u32 = 0x8876_0869;
const D3DERR_DRIVERINTERNALERROR: u32 = 0x8876_0827;

/// A Direct3D 8 device for the window at HWND, from the parameters at
/// PRESENT.
fn dos_device(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    a.mov(eax, dword_ptr(l.at(HWND)))?;
    a.mov(dword_ptr(l.at(PRESENT + 24)), eax)?;
    c.api(a, l, DOS_CREATE, &[Arg::I(D3D_SDK_VERSION)])?;
    a.mov(dword_ptr(l.at(D3D)), eax)?;
    let create = [
        Arg::I(0),
        Arg::I(D3DDEVTYPE_HAL),
        Arg::Val(HWND),
        Arg::I(D3DCREATE_SOFTWARE_VERTEXPROCESSING),
        Arg::At(PRESENT),
        Arg::At(DEVICE),
    ];
    c.com(a, l, D3D, D3D8_CREATE_DEVICE, &create)
}

fn dos_clear(
    a: &mut CodeAssembler,
    l: &Layout,
    c: &mut Calls,
    color: u32,
) -> Result<(), IcedError> {
    let mut args = [Arg::I(0); 6];
    args[2] = Arg::I(D3DCLEAR_TARGET);
    args[3] = Arg::I(color);
    c.com(a, l, DEVICE, DEV_CLEAR, &args)
}

fn dos_present(a: &mut CodeAssembler, l: &Layout, c: &mut Calls) -> Result<(), IcedError> {
    c.com(a, l, DEVICE, DEV_PRESENT, &[Arg::I(0); 4])
}

/// A full-screen Direct3D 8 program that starts the DOS program C:\D.COM.
/// Each stage is checked against Windows 98 SE with DirectX 8.0a on a
/// Voodoo3 (fixtures/probe-dos-child-suspended, `dosscr.c`, cases C and
/// D). The DOS program takes the activation: the window is minimized and
/// the device lost, TestCooperativeLevel and Present give
/// D3DERR_DEVICELOST, Clear succeeds and ValidateDevice fails, also after
/// the program has ended, while the window stays minimized. Once the
/// window is restored, which the built-in Windows does in the place of
/// the player's click on the taskbar, TestCooperativeLevel gives
/// D3DERR_DEVICENOTRESET, and after Reset the program's picture is on the
/// screen again. On main every call succeeded after the DOS program and
/// the screen stayed black in text mode.
#[test]
fn a_direct3d_8_device_is_lost_after_a_dos_program() {
    let mut d = dos_data();
    for (i, v) in [640, 480, D3DFMT_R5G6B5, 1, 0, D3DSWAPEFFECT_DISCARD]
        .into_iter()
        .enumerate()
    {
        put32(&mut d, PRESENT + 4 * i as u32, v);
    }
    d[DOS_NAME as usize..DOS_NAME as usize + 7].copy_from_slice(b"DosWin\0");
    let imports = [DOS_USER32, D3D8, DOS_KERNEL32];
    let (exe, data) = program(&imports, &d, |a, l| {
        let mut c = Calls { next: 0 };
        dos_counting_window(a, l, &mut c)?;
        dos_device(a, l, &mut c)?;
        dos_clear(a, l, &mut c, 0xFFFF_0000)?;
        dos_present(a, l, &mut c)?;
        c.com(a, l, DEVICE, DEV_TEST_COOPERATIVE_LEVEL, &[])?;
        // 6: CreateProcessA, 7 to 10: the looks for messages.
        dos_start(a, l, &mut c)?;
        c.api(a, l, DOS_IS_ICONIC, &[Arg::Val(HWND)])?;
        c.com(a, l, DEVICE, DEV_TEST_COOPERATIVE_LEVEL, &[])?;
        // 13: the DOS program runs, and ends.
        c.api(a, l, DOS_SLEEP, &[Arg::I(10)])?;
        c.com(a, l, DEVICE, DEV_TEST_COOPERATIVE_LEVEL, &[])?;
        dos_clear(a, l, &mut c, 0xFFFF_0000)?;
        dos_present(a, l, &mut c)?;
        c.com(a, l, DEVICE, DEV_VALIDATE_DEVICE, &[Arg::At(DOS_OUT)])?;
        // 18 to 21: the activation comes back, and the window's restore.
        dos_messages(a, l, &mut c)?;
        c.api(a, l, DOS_IS_ICONIC, &[Arg::Val(HWND)])?;
        c.com(a, l, DEVICE, DEV_TEST_COOPERATIVE_LEVEL, &[])?;
        c.com(a, l, DEVICE, DEV_RESET, &[Arg::At(PRESENT)])?;
        c.com(a, l, DEVICE, DEV_TEST_COOPERATIVE_LEVEL, &[])?;
        dos_clear(a, l, &mut c, 0xFF00_FF00)?;
        dos_present(a, l, &mut c)?;
        finish(a, l)
    });
    let mut cpu = dos_machine("d3d8_dos_child", exe);
    // A desktop of 800x600, so that the size in the desktop's
    // WM_DISPLAYCHANGE tells its mode from the program's 640x480.
    cpu.bus.win32.desktop = rust_dos::config::DesktopSize::Svga;
    run_until_done(&mut cpu, data);
    let r = results(&cpu, data, 28);
    let shown = dos_screen(&mut cpu);
    assert_eq!(
        r[2..6],
        [0; 4],
        "CreateDevice to TestCooperativeLevel: {r:X?}"
    );
    assert_eq!(r[6], 1, "CreateProcessA");
    assert_eq!(r[11], 1, "minimized as the DOS program starts: {r:X?}");
    assert_eq!(r[12], D3DERR_DEVICELOST, "while it runs: {r:X?}");
    assert_eq!(r[14], D3DERR_DEVICELOST, "after it: {r:X?}");
    assert_eq!(r[15], 0, "Clear of a lost device");
    assert_eq!(r[16], D3DERR_DEVICELOST, "Present of a lost device");
    assert_eq!(
        r[17], D3DERR_DRIVERINTERNALERROR,
        "ValidateDevice of a lost device"
    );
    assert_eq!(r[22], 0, "restored: {r:X?}");
    assert_eq!(r[23], D3DERR_DEVICENOTRESET, "once restored: {r:X?}");
    assert_eq!(r[24..28], [0; 4], "Reset to Present: {r:X?}");
    assert_eq!(shown, ((640, 480), vec![0, 255, 0]), "the picture");
    let order = [
        DOS_DEPTH_AT_LEAVE,
        DOS_DISPLAYED_AT_LEAVE,
        DOS_DEPTH_AT_RETURN,
        DOS_DISPLAYED_AT_RETURN,
    ]
    .map(|at| peek(&cpu, data + at));
    // The desktop's mode, 800x600 at 8 bits, then the device's, 640x480
    // at 16. `dosscr.c`'s logs show the same order at a desktop of
    // 640x480.
    assert_eq!(
        order,
        [8, 600 << 16 | 800, 16, 480 << 16 | 640],
        "WM_DISPLAYCHANGE before WM_ACTIVATEAPP, each way"
    );
}

/// A windowed Direct3D 8 device isn't lost while a DOS program runs, and
/// is lost, with D3DERR_DEVICENOTRESET, after ChangeDisplaySettings, as
/// on Windows 98 SE with DirectX 8.0a (fixtures/probe-dos-child-suspended,
/// `dosscr.c`, cases E and F, and the change of the display after them).
#[test]
fn a_windowed_direct3d_8_device_is_lost_only_after_a_change_of_the_display() {
    const D3DSWAPEFFECT_COPY: u32 = 3;
    const DM_BITSPERPEL: u32 = 0x4_0000;
    const DM_PELSWIDTH: u32 = 0x8_0000;
    const DM_PELSHEIGHT: u32 = 0x10_0000;
    const MODE_640: u32 = DOS_DEVMODE + 0x100;
    let mut d = dos_data();
    let params = [320, 240, D3DFMT_R5G6B5, 1, 0, D3DSWAPEFFECT_COPY, 0, 1];
    for (i, v) in params.into_iter().enumerate() {
        put32(&mut d, PRESENT + 4 * i as u32, v);
    }
    // DEVMODEAs of 800x600 and 640x480 at 16 bits.
    for (at, w, h) in [(DOS_DEVMODE, 800, 600), (MODE_640, 640, 480)] {
        put32(&mut d, at + 36, 156);
        let fields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
        put32(&mut d, at + 40, fields);
        put32(&mut d, at + 104, 16);
        put32(&mut d, at + 108, w);
        put32(&mut d, at + 112, h);
    }
    let imports = [DOS_USER32, D3D8, DOS_KERNEL32];
    let (exe, data) = program(&imports, &d, |a, l| {
        let mut c = Calls { next: 0 };
        let mut window = [Arg::I(0); 12];
        window[1] = Arg::At(CLASS);
        window[2] = Arg::At(CLASS);
        window[3] = Arg::I(WS_POPUP | WS_VISIBLE);
        window[4] = Arg::I(40);
        window[5] = Arg::I(40);
        window[6] = Arg::I(320);
        window[7] = Arg::I(240);
        window[10] = Arg::I(0x40_0000);
        c.api(a, l, CREATE_WINDOW, &window)?;
        a.mov(dword_ptr(l.at(HWND)), eax)?;
        // 1: the desktop at 800x600x16, as in the probe.
        c.api(a, l, DOS_CHANGE_DISPLAY, &[Arg::At(DOS_DEVMODE), Arg::I(0)])?;
        dos_device(a, l, &mut c)?;
        // 4: CreateProcessA, 5 to 8: the looks for messages, 9: Sleep.
        dos_start(a, l, &mut c)?;
        c.api(a, l, DOS_SLEEP, &[Arg::I(10)])?;
        dos_messages(a, l, &mut c)?;
        // 14
        c.com(a, l, DEVICE, DEV_TEST_COOPERATIVE_LEVEL, &[])?;
        dos_clear(a, l, &mut c, 0xFFFF_0000)?;
        dos_present(a, l, &mut c)?;
        c.api(a, l, DOS_CHANGE_DISPLAY, &[Arg::At(MODE_640), Arg::I(0)])?;
        // 18
        c.com(a, l, DEVICE, DEV_TEST_COOPERATIVE_LEVEL, &[])?;
        dos_present(a, l, &mut c)?;
        c.com(a, l, DEVICE, DEV_RESET, &[Arg::At(PRESENT)])?;
        c.com(a, l, DEVICE, DEV_TEST_COOPERATIVE_LEVEL, &[])?;
        finish(a, l)
    });
    let mut cpu = dos_machine("d3d8_windowed_dos_child", exe);
    run_until_done(&mut cpu, data);
    let r = results(&cpu, data, 22);
    assert_eq!(r[1], 0, "ChangeDisplaySettings (DISP_CHANGE_SUCCESSFUL)");
    assert_eq!(r[3], 0, "CreateDevice: {r:X?}");
    assert_eq!(r[4], 1, "CreateProcessA");
    assert_eq!(r[14..17], [0; 3], "after the DOS program: {r:X?}");
    assert_eq!(r[17], 0, "ChangeDisplaySettings");
    assert_eq!(r[18], D3DERR_DEVICENOTRESET, "after it: {r:X?}");
    assert_eq!(r[19], D3DERR_DEVICELOST, "Present after it: {r:X?}");
    assert_eq!(r[20..22], [0; 2], "Reset: {r:X?}");
}

/// A full-screen DirectDraw program that starts the DOS program C:\D.COM,
/// checked against Windows 98 SE on an S3 ViRGE and a Voodoo3
/// (fixtures/probe-dos-child-suspended, `dosscr.c`, cases A and B). The
/// DOS program takes the activation: the window is minimized and its
/// surfaces are lost. Restore gives DDERR_WRONGMODE while it stays
/// minimized, also after the program has ended, as after another
/// window takes the activation (`probe-ddraw-deactivate`). Once the
/// window is restored, which the built-in Windows does in the place of
/// the player's click on the taskbar, Restore succeeds. On main the
/// screen stayed in text mode and the surfaces were never lost.
#[test]
fn a_directdraw_program_is_minimized_by_a_dos_program() {
    directdraw_across_a_dos_program("ddraw_dos_child", false);
}

/// A full-screen DirectDraw program that waits for the DOS program it
/// starts, without looking for messages, gets its deactivation when it
/// looks after the program, and then the activation back. Windows sends
/// a thread the messages for its windows when it looks for messages
/// (SendMessage, Remarks), so the program gets them late there too. The
/// probe doesn't show this case (it looks every 100 ms). Without the
/// late deactivation the program got only the activation back, and its
/// window procedure never saw WM_ACTIVATEAPP with wParam FALSE.
#[test]
fn a_directdraw_program_that_waits_for_a_dos_program_is_deactivated_late() {
    directdraw_across_a_dos_program("ddraw_dos_child_wait", true);
}

/// The program of the two tests above; with `wait` it waits for the DOS
/// program with WaitForSingleObject instead of looking for messages.
fn directdraw_across_a_dos_program(test: &str, wait: bool) {
    const DDRAW: (&str, &[&str]) = ("DDRAW.DLL", &["DirectDrawCreate"]);
    const DD: u32 = D3D;
    const PRIMARY: u32 = DEVICE;
    const DD_CREATE_SURFACE: u32 = 6;
    const DD_SET_COOPERATIVE_LEVEL: u32 = 20;
    const DD_SET_DISPLAY_MODE: u32 = 21;
    const S_IS_LOST: u32 = 24;
    const S_RESTORE: u32 = 27;
    const DDSD: u32 = 0x400;
    const DDSERR_SURFACELOST: u32 = 0x8876_01C2;
    const DDERR_WRONGMODE: u32 = 0x8876_024B;
    let mut d = dos_data();
    // A primary surface's DDSURFACEDESC: DDSD_CAPS, DDSCAPS_PRIMARYSURFACE.
    put32(&mut d, DDSD, 108);
    put32(&mut d, DDSD + 4, 1);
    put32(&mut d, DDSD + 104, 0x200);
    d[DOS_NAME as usize..DOS_NAME as usize + 7].copy_from_slice(b"DosWin\0");
    let imports = [DOS_USER32, DDRAW, DOS_KERNEL32];
    let (exe, data) = program(&imports, &d, |a, l| {
        let mut c = Calls { next: 0 };
        dos_counting_window(a, l, &mut c)?;
        c.api(a, l, DOS_CREATE, &[Arg::I(0), Arg::At(DD), Arg::I(0)])?;
        let level = [Arg::Val(HWND), Arg::I(0x11)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        c.com(
            a,
            l,
            DD,
            DD_SET_DISPLAY_MODE,
            &[Arg::I(640), Arg::I(480), Arg::I(16)],
        )?;
        let create = [Arg::At(DDSD), Arg::At(PRIMARY), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        // 5: CreateProcessA, 6 to 9: the looks for messages, or the wait
        // and three calls whose results don't count.
        if wait {
            let mut child = [Arg::I(0); 10];
            child[1] = Arg::At(DOS_LINE);
            child[8] = Arg::At(DOS_STARTUP);
            child[9] = Arg::At(DOS_PROCESS);
            c.api(a, l, DOS_CREATE_PROCESS, &child)?;
            let infinite = [Arg::Val(DOS_PROCESS), Arg::I(0xFFFF_FFFF)];
            for _ in 0..4 {
                c.api(a, l, DOS_WAIT, &infinite)?;
            }
        } else {
            dos_start(a, l, &mut c)?;
        }
        c.api(a, l, DOS_IS_ICONIC, &[Arg::Val(HWND)])?;
        c.com(a, l, PRIMARY, S_IS_LOST, &[])?;
        c.api(a, l, DOS_SLEEP, &[Arg::I(10)])?;
        // 13
        c.com(a, l, PRIMARY, S_RESTORE, &[])?;
        dos_messages(a, l, &mut c)?;
        // 18
        c.api(a, l, DOS_IS_ICONIC, &[Arg::Val(HWND)])?;
        c.com(a, l, PRIMARY, S_RESTORE, &[])?;
        c.com(a, l, PRIMARY, S_IS_LOST, &[])?;
        finish(a, l)
    });
    let mut cpu = dos_machine(test, exe);
    // A desktop of 800x600, so that the size in the desktop's
    // WM_DISPLAYCHANGE tells its mode from the program's 640x480.
    cpu.bus.win32.desktop = rust_dos::config::DesktopSize::Svga;
    run_until_done(&mut cpu, data);
    let r = results(&cpu, data, 21);
    assert_eq!(r[1..5], [0; 4], "DirectDrawCreate to CreateSurface: {r:X?}");
    assert_eq!(r[5], 1, "CreateProcessA");
    let deactivations = peek(&cpu, data + DOS_DEACTIVATIONS);
    assert_eq!(deactivations, 1, "WM_ACTIVATEAPP(FALSE): {r:X?}");
    // The desktop's mode, 800x600 at 8 bits, comes before the
    // deactivation, as in `dosscr.c`'s logs. A program that waits for
    // the DOS program gets its late deactivation before that notice
    // (#4218), so the wait isn't checked here.
    let left = [DOS_DEPTH_AT_LEAVE, DOS_DISPLAYED_AT_LEAVE].map(|at| peek(&cpu, data + at));
    if !wait {
        assert_eq!(
            left,
            [8, 600 << 16 | 800],
            "WM_DISPLAYCHANGE before WM_ACTIVATEAPP(FALSE)"
        );
    }
    if wait {
        assert_eq!(r[6], 0, "the wait for the DOS program: {r:X?}");
    } else {
        assert_eq!(r[10], 1, "minimized as the DOS program starts: {r:X?}");
        assert_eq!(r[11], DDSERR_SURFACELOST, "while it runs: {r:X?}");
        let restore = r[13];
        assert_eq!(restore, DDERR_WRONGMODE, "Restore when minimized: {r:X?}");
    }
    assert_eq!(r[18], 0, "restored: {r:X?}");
    assert_eq!(
        r[19..21],
        [0; 2],
        "Restore and IsLost once restored: {r:X?}"
    );
}

/// A program that takes the foreground back after it started a DOS
/// program, and then sets a DirectDraw mode before the DOS program
/// starts, as a game that a disc menu starts beside a batch file does.
/// The DOS program takes the foreground from it as it starts, and when it
/// ends the program's window is restored and its mode, 800x600 here, set
/// again, with WM_DISPLAYCHANGE before WM_ACTIVATEAPP(TRUE), as in
/// `dosscr.c`'s logs. Before, the DOS program took the foreground only at
/// CreateProcessA: the program that took it later wasn't deactivated, and
/// its mode was lost to the desktop's.
#[test]
fn a_program_that_takes_the_foreground_before_the_dos_program_starts_loses_it() {
    const DDRAW: (&str, &[&str]) = ("DDRAW.DLL", &["DirectDrawCreate"]);
    const DD: u32 = D3D;
    const PRIMARY: u32 = DEVICE;
    const DD_CREATE_SURFACE: u32 = 6;
    const DD_SET_COOPERATIVE_LEVEL: u32 = 20;
    const DD_SET_DISPLAY_MODE: u32 = 21;
    const S_RESTORE: u32 = 27;
    const DDSD: u32 = 0x400;
    let mut d = dos_data();
    put32(&mut d, DDSD, 108);
    put32(&mut d, DDSD + 4, 1);
    put32(&mut d, DDSD + 104, 0x200);
    d[DOS_NAME as usize..DOS_NAME as usize + 7].copy_from_slice(b"DosWin\0");
    let imports = [DOS_USER32, DDRAW, DOS_KERNEL32];
    let (exe, data) = program(&imports, &d, |a, l| {
        let mut c = Calls { next: 0 };
        dos_counting_window(a, l, &mut c)?;
        // 1: CreateProcessA, 2 to 5: the deactivation.
        dos_start(a, l, &mut c)?;
        c.api(a, l, DOS_SET_FOREGROUND, &[Arg::Val(HWND)])?;
        dos_messages(a, l, &mut c)?;
        // 11
        c.api(a, l, DOS_CREATE, &[Arg::I(0), Arg::At(DD), Arg::I(0)])?;
        let level = [Arg::Val(HWND), Arg::I(0x11)];
        c.com(a, l, DD, DD_SET_COOPERATIVE_LEVEL, &level)?;
        let mode = [Arg::I(800), Arg::I(600), Arg::I(16)];
        c.com(a, l, DD, DD_SET_DISPLAY_MODE, &mode)?;
        let create = [Arg::At(DDSD), Arg::At(PRIMARY), Arg::I(0)];
        c.com(a, l, DD, DD_CREATE_SURFACE, &create)?;
        // 15: the DOS program runs, and ends.
        c.api(a, l, DOS_SLEEP, &[Arg::I(10)])?;
        dos_messages(a, l, &mut c)?;
        dos_messages(a, l, &mut c)?;
        // 24
        c.api(a, l, DOS_IS_ICONIC, &[Arg::Val(HWND)])?;
        c.com(a, l, PRIMARY, S_RESTORE, &[])?;
        finish(a, l)
    });
    let mut cpu = dos_machine("ddraw_dos_child_late_foreground", exe);
    run_until_done(&mut cpu, data);
    let r = results(&cpu, data, 26);
    let (size, _) = dos_screen(&mut cpu);
    assert_eq!(r[1], 1, "CreateProcessA");
    assert_eq!(r[11..15], [0; 4], "the mode and the surface: {r:X?}");
    let deactivations = peek(&cpu, data + DOS_DEACTIVATIONS);
    assert_eq!(deactivations, 2, "WM_ACTIVATEAPP(FALSE): {r:X?}");
    assert_eq!(r[24..26], [0; 2], "restored, and Restore: {r:X?}");
    assert_eq!(size, (800, 600), "the program's mode");
    let displayed = peek(&cpu, data + DOS_DISPLAYED_AT_RETURN);
    let depth = peek(&cpu, data + DOS_DEPTH_AT_RETURN);
    let returned = (depth, displayed);
    assert_eq!(returned, (16, 600 << 16 | 800), "WM_DISPLAYCHANGE before WM_ACTIVATEAPP(TRUE)");
}

// Render targets on a Voodoo3 and a ToadForce.

const D3D8_CHECK_DEVICE_TYPE: u32 = 9;
const D3D8_CHECK_DEPTH_STENCIL_MATCH: u32 = 12;
const FMT_D24X8: u32 = 77;
const FMT_D16: u32 = 80;
const D3DUSAGE_RENDERTARGET: u32 = 1;
const D3DFMT_X8R8G8B8: u32 = 22;
const D3DFMT_X1R5G5B5: u32 = 24;
const D3DFMT_A1R5G5B5: u32 = 25;
const D3DFMT_A4R4G4B4: u32 = 26;
/// The formats the program asks about, and where it keeps each
/// texture's pointer.
const RT_FORMATS: [u32; 6] = [
    D3DFMT_R5G6B5,
    D3DFMT_X8R8G8B8,
    D3DFMT_A8R8G8B8,
    D3DFMT_X1R5G5B5,
    D3DFMT_A1R5G5B5,
    D3DFMT_A4R4G4B4,
];
const RT_TEXTURES: u32 = 0x80;
/// Where CreateRenderTarget writes its X8R8G8B8 surface.
const RT_SURFACE: u32 = 0x98;
const DEV_CREATE_RENDER_TARGET: u32 = 25;

/// The program: a device on the HAL in 640x480x16, CheckDeviceType for
/// a full-screen X8R8G8B8 mode, then for each of RT_FORMATS,
/// CheckDeviceFormat for a render-target texture and CreateTexture of
/// one, 256x256 in the default pool, as Devastation makes them.
fn rt_texture_program(windowed: bool) -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    lockable_present(&mut d);
    put32(&mut d, PRESENT + 28, windowed as u32);
    for i in 0..RT_FORMATS.len() as u32 {
        put32(&mut d, RT_TEXTURES + 4 * i, 0x1234_5678);
    }
    put32(&mut d, RT_SURFACE, 0x1234_5678);
    program(&[USER32, D3D8], &d, |a, l| {
        let mut c = Calls { next: 0 };
        create_device(a, l, &mut c, D3DCREATE_SOFTWARE_VERTEXPROCESSING)?;
        let mode = [
            Arg::I(0),
            Arg::I(D3DDEVTYPE_HAL),
            Arg::I(D3DFMT_X8R8G8B8),
            Arg::I(D3DFMT_X8R8G8B8),
            Arg::I(0),
        ];
        c.com(a, l, D3D, D3D8_CHECK_DEVICE_TYPE, &mode)?;
        for (i, format) in RT_FORMATS.into_iter().enumerate() {
            let check = [
                Arg::I(0),
                Arg::I(D3DDEVTYPE_HAL),
                Arg::I(D3DFMT_R5G6B5),
                Arg::I(D3DUSAGE_RENDERTARGET),
                Arg::I(D3DRTYPE_TEXTURE),
                Arg::I(format),
            ];
            c.com(a, l, D3D, D3D8_CHECK_DEVICE_FORMAT, &check)?;
            let create = [
                Arg::I(256),
                Arg::I(256),
                Arg::I(1),
                Arg::I(D3DUSAGE_RENDERTARGET),
                Arg::I(format),
                Arg::I(D3DPOOL_DEFAULT),
                Arg::At(RT_TEXTURES + 4 * i as u32),
            ];
            c.com(a, l, DEVICE, DEV_CREATE_TEXTURE, &create)?;
        }
        let target = [
            Arg::I(64),
            Arg::I(64),
            Arg::I(D3DFMT_X8R8G8B8),
            Arg::I(0),
            Arg::I(0),
            Arg::At(RT_SURFACE),
        ];
        c.com(a, l, DEVICE, DEV_CREATE_RENDER_TARGET, &target)?;
        for depth in [FMT_D16, FMT_D24X8] {
            let check = [
                Arg::I(0),
                Arg::I(D3DDEVTYPE_HAL),
                Arg::I(D3DFMT_R5G6B5),
                Arg::I(D3DFMT_R5G6B5),
                Arg::I(depth),
            ];
            c.com(a, l, D3D, D3D8_CHECK_DEPTH_STENCIL_MATCH, &check)?;
        }
        a.mov(dword_ptr(l.at(RESULTS + 4 * CALLS)), c.next as i32)?;
        finish(a, l)
    })
}

/// Runs the program and checks that the card has a 32-bit mode for
/// Direct3D only if `targets` has a 32-bit format, that
/// CheckDeviceFormat takes as render targets exactly the formats in
/// `targets`, and that CreateTexture and CreateRenderTarget make render
/// targets of exactly those in `made`, refusing the others with
/// D3DERR_INVALIDCALL and a cleared pointer.
fn check_rt_textures(
    mut cpu: Box<rust_dos::cpu::Cpu>,
    data: u32,
    targets: &[u32],
    made: &[u32],
) {
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + DONE), 1);
    let calls = peek(&cpu, data + RESULTS + 4 * CALLS);
    let r = results(&cpu, data, calls);
    // CreateWindowExA, Direct3DCreate8, CreateDevice, CheckDeviceType,
    // a pair of CheckDeviceFormat and CreateTexture for each format,
    // CreateRenderTarget of X8R8G8B8, then CheckDepthStencilMatch for an
    // R5G6B5 target with D16 and D24X8: a real Voodoo3 refuses D24X8
    // with D3DERR_INVALIDCALL.
    assert_eq!(r[2], 0, "CreateDevice: {r:X?}");
    let wide = targets.contains(&D3DFMT_X8R8G8B8);
    let mode = if wide { 0 } else { D3DERR_NOTAVAILABLE };
    assert_eq!(r[3], mode, "CheckDeviceType X8R8G8B8: {r:X?}");
    let pairs = &r[4..4 + 2 * RT_FORMATS.len()];
    let target = r[4 + 2 * RT_FORMATS.len()];
    let surface = peek(&cpu, data + RT_SURFACE);
    if made.contains(&D3DFMT_X8R8G8B8) {
        assert_eq!(target, 0, "CreateRenderTarget X8R8G8B8");
        assert_ne!(surface, 0, "CreateRenderTarget X8R8G8B8");
    } else {
        assert_eq!(target, D3DERR_INVALIDCALL, "CreateRenderTarget X8R8G8B8");
        assert_eq!(surface, 0, "CreateRenderTarget X8R8G8B8");
    }
    let matches = &r[5 + 2 * RT_FORMATS.len()..];
    let d24 = if wide { 0 } else { D3DERR_INVALIDCALL };
    assert_eq!(matches, [0, d24], "CheckDepthStencilMatch D16, D24X8");
    for (i, format) in RT_FORMATS.into_iter().enumerate() {
        let got = (pairs[2 * i], pairs[2 * i + 1]);
        let texture = peek(&cpu, data + RT_TEXTURES + 4 * i as u32);
        let check = if targets.contains(&format) { 0 } else { D3DERR_NOTAVAILABLE };
        assert_eq!(got.0, check, "CheckDeviceFormat {format}");
        if made.contains(&format) {
            assert_eq!(got.1, 0, "format {format}");
            assert_ne!(texture, 0, "format {format}");
        } else {
            assert_eq!(got.1, D3DERR_INVALIDCALL, "format {format}");
            assert_eq!(texture, 0, "format {format}");
        }
    }
}

/// Windows 98 SE's D3D8.DLL on a Voodoo3 takes only R5G6B5 as a render
/// target and has no 32-bit mode (fixtures/probe-d3d8-rt-texture).
#[test]
fn a_voodoo3_renders_only_into_r5g6b5() {
    let (exe, data) = rt_texture_program(false);
    let cpu = machine("d3d8_rt_texture_voodoo3", exe);
    check_rt_textures(cpu, data, &[D3DFMT_R5G6B5], &[D3DFMT_R5G6B5]);
}

/// A windowed device on a Voodoo3 renders through 16-bit shadows, so it
/// keeps its render targets of the 32-bit formats a windowed back
/// buffer takes; Wine's d3d8 tests make such targets on a windowed
/// device. The probe made no windowed device (#4847).
#[test]
fn a_windowed_voodoo3_device_renders_into_its_back_buffer_formats() {
    let (exe, data) = rt_texture_program(true);
    let cpu = machine("d3d8_rt_texture_voodoo3_windowed", exe);
    let made = [D3DFMT_R5G6B5, D3DFMT_X8R8G8B8, D3DFMT_A8R8G8B8];
    check_rt_textures(cpu, data, &[D3DFMT_R5G6B5], &made);
}

/// A ToadForce draws into 565 and the 32-bit formats
/// (docs/toadforce.md, "Render target formats"), and into no other.
#[test]
fn a_toadforce_renders_into_565_and_the_32_bit_formats() {
    let (exe, data) = rt_texture_program(false);
    let cpu = machine_toadforce("d3d8_rt_texture_toadforce", exe);
    let targets = [D3DFMT_R5G6B5, D3DFMT_X8R8G8B8, D3DFMT_A8R8G8B8];
    check_rt_textures(cpu, data, &targets, &targets);
}

// A device's own cursor.

const DEV_SET_CURSOR_PROPERTIES: u32 = 10;
const DEV_SET_CURSOR_POSITION: u32 = 11;
const DEV_SHOW_CURSOR: u32 = 12;
const DEV_CREATE_IMAGE_SURFACE: u32 = 27;
const DEV_GET_FRONT_BUFFER: u32 = 30;
const SURF_UNLOCK_RECT: u32 = 10;
/// The cursor's image and the front buffer's copy, and how far the
/// program is.
const IMAGE: u32 = 0x34;
const SCREEN: u32 = 0x38;
const STAGE: u32 = 0x1F08;
/// Turns of the empty loop the program stays at each stage for.
const STAY: u32 = 2_000_000;

/// The program: a full-screen device cleared to blue and a cursor of
/// 16x16, its left half red and its right half red of alpha 80h, with its
/// hot spot at (4, 6). It stays a while at each stage: before the
/// cursor is shown, shown, moved with no flag, presented, moved with
/// D3DCURSOR_IMMEDIATE_UPDATE, hidden, and shown after a Reset. Before the
/// last two it copies the front buffer and keeps pixels of the copy.
fn cursor_program() -> (Vec<u8>, u32) {
    let mut d = vec![0u8; DATA_SIZE];
    toadforce_present(&mut d);
    let user32: (&str, &[&str]) = ("USER32.DLL", &["CreateWindowExA"]);
    program(&[user32, D3D8], &d, |a, l| {
        let mut c = Calls { next: 0 };
        let stage = |a: &mut CodeAssembler| -> Result<(), IcedError> {
            a.inc(dword_ptr(l.at(STAGE)))?;
            a.mov(ecx, STAY)?;
            let mut wait = a.create_label();
            a.set_label(&mut wait)?;
            a.dec(ecx)?;
            a.jnz(wait)
        };
        let present = [Arg::I(0); 4];
        let at = |x: u32, y: u32, flags: u32| [Arg::I(x), Arg::I(y), Arg::I(flags)];
        toadforce_device(a, l, &mut c)?;
        let image = [
            Arg::I(16),
            Arg::I(16),
            Arg::I(D3DFMT_A8R8G8B8),
            Arg::At(IMAGE),
        ];
        c.com(a, l, DEVICE, DEV_CREATE_IMAGE_SURFACE, &image)?;
        let screen = [
            Arg::I(640),
            Arg::I(480),
            Arg::I(D3DFMT_A8R8G8B8),
            Arg::At(SCREEN),
        ];
        c.com(a, l, DEVICE, DEV_CREATE_IMAGE_SURFACE, &screen)?;
        let lock = [Arg::At(LOCKED), Arg::I(0), Arg::I(0)];
        c.com(a, l, IMAGE, SURF_LOCK_RECT, &lock)?;
        for y in 0..16 {
            a.mov(eax, dword_ptr(l.at(LOCKED)))?;
            a.imul_3(eax, eax, y)?;
            a.add(eax, dword_ptr(l.at(LOCKED + 4)))?;
            for x in 0..16 {
                let pixel = if x < 8 { 0xFFFF_0000 } else { 0x80FF_0000u32 };
                a.mov(dword_ptr(eax + 4 * x), pixel)?;
            }
        }
        c.com(a, l, IMAGE, SURF_UNLOCK_RECT, &[])?;
        let properties = [Arg::I(4), Arg::I(6), Arg::Val(IMAGE)];
        // From here on, the calls whose results the test reads.
        a.mov(dword_ptr(l.at(RESULTS + 4 * CALLS)), c.next as i32)?;
        c.com(a, l, DEVICE, DEV_SHOW_CURSOR, &[Arg::I(1)])?;
        c.com(a, l, DEVICE, DEV_SET_CURSOR_PROPERTIES, &properties)?;
        c.com(a, l, DEVICE, DEV_PRESENT, &present)?;
        stage(a)?;
        c.com(a, l, DEVICE, DEV_SHOW_CURSOR, &[Arg::I(1)])?;
        c.com(a, l, DEVICE, DEV_SHOW_CURSOR, &[Arg::I(1)])?;
        stage(a)?;
        c.com(a, l, DEVICE, DEV_SET_CURSOR_POSITION, &at(100, 100, 0))?;
        stage(a)?;
        c.com(a, l, DEVICE, DEV_PRESENT, &present)?;
        stage(a)?;
        c.com(
            a,
            l,
            DEVICE,
            DEV_SET_CURSOR_POSITION,
            &at(-20i32 as u32, 50, 1),
        )?;
        stage(a)?;
        c.com(a, l, DEVICE, DEV_GET_FRONT_BUFFER, &[Arg::Val(SCREEN)])?;
        c.com(a, l, SCREEN, SURF_LOCK_RECT, &lock)?;
        for (i, x) in [634, 635, 639].into_iter().enumerate() {
            a.mov(eax, dword_ptr(l.at(LOCKED)))?;
            a.imul_3(eax, eax, 50)?;
            a.add(eax, dword_ptr(l.at(LOCKED + 4)))?;
            a.mov(eax, dword_ptr(eax + 4 * x))?;
            a.mov(dword_ptr(l.at(PIXELS + 4 * i as u32)), eax)?;
        }
        c.com(a, l, DEVICE, DEV_SHOW_CURSOR, &[Arg::I(0)])?;
        stage(a)?;
        c.com(a, l, DEVICE, DEV_RESET, &[Arg::At(PRESENT)])?;
        c.com(a, l, DEVICE, DEV_SHOW_CURSOR, &[Arg::I(1)])?;
        stage(a)?;
        c.com(a, l, DEVICE, DEV_SHOW_CURSOR, &[Arg::I(1)])?;
        finish(a, l)
    })
}

/// A full-screen device's cursor is on the screen as Windows 98 SE has it
/// (fixtures/probe-d3d8-cursor), and a state saved with it keeps it.
/// Magic & Mayhem: The Art of Magic had no pointer over the ground of its
/// levels, as the calls drew nothing.
#[test]
fn a_full_screen_device_shows_its_own_cursor() {
    let (exe, data) = cursor_program();
    let mut cpu = machine_toadforce("d3d8_cursor", exe.clone());
    // The box of the frame's red pixels.
    let red = |cpu: &mut rust_dos::cpu::Cpu| {
        cpu.bus.sync_display();
        let (w, h) = rust_dos::video::frame_size(&cpu.bus);
        let mut frame = rust_dos::video::Frame::new(w, h);
        rust_dos::video::render_screen(&mut frame, &cpu.bus);
        rust_dos::video::overlay::draw_cursors(&mut frame, &cpu.bus, false);
        let pixels = frame.rgba.as_chunks::<4>().0.iter().zip(0u32..);
        let at = pixels
            .filter(|(p, _)| p[..3] == [0xFF, 0, 0])
            .map(|(_, i)| (i % w, i / w));
        at.fold(None, |b: Option<[u32; 4]>, (x, y)| {
            let [l, t, r, b] = b.unwrap_or([x, y, x, y]);
            Some([l.min(x), t.min(y), r.max(x), b.max(y)])
        })
    };
    let mut boxes = Vec::new();
    for stage in 1..=7 {
        for _ in 0..200_000 {
            cpu.bus.start_batch(cpu.bus.clock.icount + 20_000);
            rust_dos::exec::run_batch(&mut cpu, &mut rust_dos::exec::NoHook, false);
            if cpu.cr0 & 0x8000_0001 == 0x8000_0001 && peek(&cpu, data + STAGE) >= stage {
                break;
            }
        }
        assert_eq!(peek(&cpu, data + STAGE), stage);
        boxes.push(red(&mut cpu));
        if stage == 1 || stage == 6 {
            // The arrow was set, and SetCursorProperties took it away. The
            // host's pointer doesn't take its place.
            use rust_dos::video::overlay;
            assert!(!overlay::draws_windows_cursor(&cpu.bus), "stage {stage}");
            assert!(overlay::hides_host_pointer(&cpu.bus), "stage {stage}");
        }
        if stage == 5 {
            // Another machine has the cursor from the state alone.
            let state = rust_dos::savestate::machine::save(&cpu);
            let mut loaded = machine_toadforce("d3d8_cursor_loaded", exe.clone());
            rust_dos::savestate::machine::load(&mut loaded, &state).unwrap();
            assert_eq!(red(&mut loaded), boxes[4], "in the machine that loaded it");
        }
    }
    let middle = Some([316, 234, 323, 249]);
    let moved = Some([96, 94, 103, 109]);
    let edge = Some([635, 44, 639, 59]);
    assert_eq!(boxes, [None, middle, middle, moved, edge, None, None]);

    run_until_done(&mut cpu, data);
    // The front buffer's copy: beside the image, and in it.
    let image = |i: u32| peek(&cpu, data + PIXELS + 4 * i) == 0xFFFF_0000;
    assert_eq!([image(0), image(1), image(2)], [false, true, true]);
    let first = peek(&cpu, data + RESULTS + 4 * CALLS);
    let r = results(&cpu, data, first + 14);
    // Not shown without an image, nor by the first call that shows it,
    // whose result is what it was; nothing after the Reset.
    assert_eq!(
        r[first as usize..],
        [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0][..],
        "from call {first}"
    );
}

/// SetCursorProperties takes and refuses the images and hot spots that it
/// does on Windows 98 SE (fixtures/probe-d3d8-cursor). It took any image
/// and any hot spot.
#[test]
fn a_device_refuses_the_cursors_that_windows_refuses() {
    // Width, height, format and the hot spot, and the result.
    let cases = [
        ([32, 32, D3DFMT_X8R8G8B8, 0, 0], D3DERR_INVALIDCALL),
        ([32, 32, D3DFMT_R5G6B5, 0, 0], D3DERR_INVALIDCALL),
        ([24, 24, D3DFMT_A8R8G8B8, 0, 0], D3DERR_INVALIDCALL),
        ([16, 16, D3DFMT_A8R8G8B8, 0, 0], 0),
        ([64, 32, D3DFMT_A8R8G8B8, 0, 0], 0),
        ([64, 64, D3DFMT_A8R8G8B8, 0, 0], 0),
        ([512, 512, D3DFMT_A8R8G8B8, 0, 0], D3DERR_INVALIDCALL),
        ([1024, 32, D3DFMT_A8R8G8B8, 0, 0], D3DERR_INVALIDCALL),
        ([32, 32, D3DFMT_A8R8G8B8, 32, 32], D3DERR_INVALIDCALL),
        ([32, 32, D3DFMT_A8R8G8B8, 40, 0], D3DERR_INVALIDCALL),
        ([32, 32, D3DFMT_A8R8G8B8, 4, 6], 0),
    ];
    let mut d = vec![0u8; DATA_SIZE];
    toadforce_present(&mut d);
    let (exe, data) = program(&[USER32, D3D8], &d, |a, l| {
        let mut c = Calls { next: 0 };
        toadforce_device(a, l, &mut c)?;
        a.mov(dword_ptr(l.at(RESULTS + 4 * CALLS)), c.next as i32)?;
        for ([w, h, format, x, y], _) in cases {
            let image = [Arg::I(w), Arg::I(h), Arg::I(format), Arg::At(IMAGE)];
            c.com(a, l, DEVICE, DEV_CREATE_IMAGE_SURFACE, &image)?;
            let properties = [Arg::I(x), Arg::I(y), Arg::Val(IMAGE)];
            c.com(a, l, DEVICE, DEV_SET_CURSOR_PROPERTIES, &properties)?;
        }
        finish(a, l)
    });
    let mut cpu = machine_toadforce("d3d8_cursor_refused", exe);
    run_until_done(&mut cpu, data);
    let first = peek(&cpu, data + RESULTS + 4 * CALLS);
    let r = results(&cpu, data, first + 2 * cases.len() as u32);
    // CreateImageSurface, then SetCursorProperties.
    for (got, (case, result)) in r[first as usize..].chunks(2).zip(cases) {
        assert_eq!(got, [0, result], "{case:?}");
    }
}
