//! The built-in Windows' DxDiag provider (DXDIAGN.DLL): a Win32 program on
//! a ToadForce makes it with CoCreateInstance, as The Sims 2 does, walks
//! its tree to the display adapter, and reads the properties The Sims 2
//! reads there: the device identifier, which it matches with Direct3D
//! 9's, and the display memory, from which it picks the screen sizes it
//! offers. The program is made as in win32_d3d_tests.rs, whose helpers
//! it uses.

use super::win32_d3d_tests::{
    Arg, Calls, DONE, finish, machine_toadforce, peek, program, put, put32, results, run_until_done,
};
use iced_x86::code_asm::*;
use rust_dos::cpu::Cpu;

// The data's layout. DONE and the results' place are the helpers'.
const D3D: u32 = 0x00;
const PROVIDER: u32 = 0x04;
const ROOT: u32 = 0x08;
const DEVICES: u32 = 0x0C;
const DEVICE: u32 = 0x10;
const PATH_DEVICE: u32 = 0x14;
const NONE: u32 = 0x18;
const UNINITIALIZED: u32 = 0x1C;
const NO_ROOT: u32 = 0x20;
const ROOT_CHILDREN: u32 = 0x24;
const DEVICE_CHILDREN: u32 = 0x28;
const PROPS: u32 = 0x2C;
const CALLS: u32 = 0x30;
const CLSID: u32 = 0x100;
const IID_PROVIDER: u32 = 0x110;
const PARAMS: u32 = 0x120;
const BAD_PARAMS: u32 = 0x130;
/// The VARIANTs GetProp fills.
const MEMORY: u32 = 0x140;
const IDENT: u32 = 0x150;
const WIDTH: u32 = 0x160;
const MISSING: u32 = 0x170;
/// The names the program passes, and buffers for those it is given.
const DISPLAY_DEVICES: u32 = 0x200;
const ZERO: u32 = 0x240;
const SYSTEM_INFO: u32 = 0x260;
const PATH: u32 = 0x2A0;
const DISPLAY_MEMORY: u32 = 0x300;
const DEVICE_IDENTIFIER: u32 = 0x340;
const DW_WIDTH: u32 = 0x380;
const NO_SUCH: u32 = 0x3A0;
const NAME: u32 = 0x3C0;
const SHORT_NAME: u32 = 0x440;
const PAST_NAME: u32 = 0x480;
const IDENTIFIER: u32 = 0x800;
const DATA_SIZE: usize = 0x2000;

// Methods' places in their vtables.
const D3D9_GET_ADAPTER_IDENTIFIER: u32 = 5;
const INITIALIZE: u32 = 3;
const GET_ROOT_CONTAINER: u32 = 4;
const GET_NUMBER_OF_CHILD_CONTAINERS: u32 = 3;
const ENUM_CHILD_CONTAINER_NAMES: u32 = 4;
const GET_CHILD_CONTAINER: u32 = 5;
const GET_NUMBER_OF_PROPS: u32 = 6;
const GET_PROP: u32 = 8;

const OLE32: (&str, &[&str]) = ("OLE32.DLL", &["CoInitialize", "CoCreateInstance"]);
const D3D9: (&str, &[&str]) = ("D3D9.DLL", &["Direct3DCreate9"]);
const CO_INITIALIZE: usize = 0;
const CO_CREATE_INSTANCE: usize = 1;
const DIRECT3D_CREATE9: usize = 2;

const E_INVALIDARG: u32 = 0x8007_0057;
const CO_E_NOTINITIALIZED: u32 = 0x8004_01F0;
const DXDIAG_E_INSUFFICIENT_BUFFER: u32 = 0x8007_007A;
const VT_BSTR: u32 = 8;
const VT_UI4: u32 = 19;

/// `text` as 16-bit characters with a 0.
fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn guid(data: &mut [u8], offset: u32, d1: u32, d2: u16, d3: u16, d4: [u8; 8]) {
    put32(data, offset, d1);
    put(data, offset + 4, &d2.to_le_bytes());
    put(data, offset + 6, &d3.to_le_bytes());
    put(data, offset + 8, &d4);
}

fn data() -> Vec<u8> {
    let mut d = vec![0u8; DATA_SIZE];
    guid(
        &mut d,
        CLSID,
        0xA65B_8071,
        0x3BFE,
        0x4213,
        [0x9A, 0x5B, 0x49, 0x1D, 0xA4, 0x46, 0x1C, 0xA7],
    );
    guid(
        &mut d,
        IID_PROVIDER,
        0x9C6B_4CB0,
        0x23F8,
        0x49CC,
        [0xA3, 0xED, 0x45, 0xA5, 0x50, 0x00, 0xA6, 0xD2],
    );
    // DXDIAG_INIT_PARAMS: its size, DXDIAG_DX9_SDK_VERSION, no WHQL
    // checks. The other has DirectX 8's header version.
    put32(&mut d, PARAMS, 16);
    put32(&mut d, PARAMS + 4, 111);
    put32(&mut d, BAD_PARAMS, 16);
    put32(&mut d, BAD_PARAMS + 4, 100);
    put(&mut d, DISPLAY_DEVICES, &wide("DxDiag_DisplayDevices"));
    put(&mut d, ZERO, &wide("0"));
    put(&mut d, SYSTEM_INFO, &wide("DxDiag_SystemInfo"));
    put(&mut d, PATH, &wide("DxDiag_DisplayDevices.0."));
    put(&mut d, DISPLAY_MEMORY, &wide("szDisplayMemoryEnglish"));
    put(&mut d, DEVICE_IDENTIFIER, &wide("szDeviceIdentifier"));
    put(&mut d, DW_WIDTH, &wide("dwWidth"));
    put(&mut d, NO_SUCH, &wide("szNoSuchProperty"));
    // What the calls that fail have to leave or empty.
    put(&mut d, PAST_NAME, &wide("x"));
    put32(&mut d, MISSING, 0x1234);
    d
}

fn dxdiag_program() -> (Vec<u8>, u32) {
    program(&[OLE32, D3D9], &data(), |a, l| {
        let mut c = Calls { next: 0 };
        c.api(a, l, CO_INITIALIZE, &[Arg::I(0)])?;
        let create = |out| {
            [
                Arg::At(CLSID),
                Arg::I(0),
                Arg::I(1),
                Arg::At(IID_PROVIDER),
                Arg::At(out),
            ]
        };
        c.api(a, l, CO_CREATE_INSTANCE, &create(PROVIDER))?;
        c.api(a, l, DIRECT3D_CREATE9, &[Arg::I(32)])?;
        a.mov(dword_ptr(l.at(D3D)), eax)?;
        let identifier = [Arg::I(0), Arg::I(0), Arg::At(IDENTIFIER)];
        c.com(a, l, D3D, D3D9_GET_ADAPTER_IDENTIFIER, &identifier)?;
        // 4: a provider not initialized has no root; DirectX 8's header
        // version is turned down.
        c.api(a, l, CO_CREATE_INSTANCE, &create(UNINITIALIZED))?;
        c.com(a, l, UNINITIALIZED, GET_ROOT_CONTAINER, &[Arg::At(NO_ROOT)])?;
        c.com(a, l, UNINITIALIZED, INITIALIZE, &[Arg::At(BAD_PARAMS)])?;
        // 7: the root, its one child, and the display adapter in it.
        c.com(a, l, PROVIDER, INITIALIZE, &[Arg::At(PARAMS)])?;
        c.com(a, l, PROVIDER, GET_ROOT_CONTAINER, &[Arg::At(ROOT)])?;
        let count = [Arg::At(ROOT_CHILDREN)];
        c.com(a, l, ROOT, GET_NUMBER_OF_CHILD_CONTAINERS, &count)?;
        let name = [Arg::I(0), Arg::At(NAME), Arg::I(64)];
        c.com(a, l, ROOT, ENUM_CHILD_CONTAINER_NAMES, &name)?;
        let child = [Arg::At(DISPLAY_DEVICES), Arg::At(DEVICES)];
        c.com(a, l, ROOT, GET_CHILD_CONTAINER, &child)?;
        let count = [Arg::At(DEVICE_CHILDREN)];
        c.com(a, l, DEVICES, GET_NUMBER_OF_CHILD_CONTAINERS, &count)?;
        let child = [Arg::At(ZERO), Arg::At(DEVICE)];
        c.com(a, l, DEVICES, GET_CHILD_CONTAINER, &child)?;
        // 14: the adapter's properties.
        c.com(a, l, DEVICE, GET_NUMBER_OF_PROPS, &[Arg::At(PROPS)])?;
        let prop = |name, out| [Arg::At(name), Arg::At(out)];
        c.com(a, l, DEVICE, GET_PROP, &prop(DISPLAY_MEMORY, MEMORY))?;
        c.com(a, l, DEVICE, GET_PROP, &prop(DEVICE_IDENTIFIER, IDENT))?;
        c.com(a, l, DEVICE, GET_PROP, &prop(DW_WIDTH, WIDTH))?;
        // 18: what the tree doesn't have, a path, and a name cut short.
        c.com(a, l, DEVICE, GET_PROP, &prop(NO_SUCH, MISSING))?;
        let child = [Arg::At(SYSTEM_INFO), Arg::At(NONE)];
        c.com(a, l, ROOT, GET_CHILD_CONTAINER, &child)?;
        let child = [Arg::At(PATH), Arg::At(PATH_DEVICE)];
        c.com(a, l, ROOT, GET_CHILD_CONTAINER, &child)?;
        let name = [Arg::I(1), Arg::At(PAST_NAME), Arg::I(64)];
        c.com(a, l, ROOT, ENUM_CHILD_CONTAINER_NAMES, &name)?;
        let name = [Arg::I(0), Arg::At(SHORT_NAME), Arg::I(4)];
        c.com(a, l, ROOT, ENUM_CHILD_CONTAINER_NAMES, &name)?;
        a.mov(dword_ptr(l.at(CALLS)), c.next as i32)?;
        finish(a, l)
    })
}

/// The 16-bit characters at `lin` up to their 0.
fn peek_wide(cpu: &Cpu, lin: u32) -> String {
    let mut units = Vec::new();
    for i in 0.. {
        let at = lin + 2 * i;
        let unit = (peek(cpu, at & !3) >> (8 * (at & 3))) as u16;
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    String::from_utf16_lossy(&units)
}

/// The string in the VARIANT at `lin`, which has to be a BSTR.
fn peek_bstr(cpu: &Cpu, lin: u32) -> String {
    assert_eq!(peek(cpu, lin) & 0xFFFF, VT_BSTR);
    peek_wide(cpu, peek(cpu, lin + 8))
}

#[test]
fn the_dxdiag_provider_gives_the_display_adapter_s_memory_and_identifier() {
    let (exe, data) = dxdiag_program();
    let mut cpu = machine_toadforce("dxdiag_display", exe);
    run_until_done(&mut cpu, data);
    assert_eq!(peek(&cpu, data + DONE), 1);
    let r = results(&cpu, data, peek(&cpu, data + CALLS));
    let ok: Vec<usize> = [0, 1, 3, 4, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 20].into();
    for i in ok {
        assert_eq!(r[i], 0, "call {i}: {r:X?}");
    }
    assert_eq!(r[5], CO_E_NOTINITIALIZED);
    assert_eq!(r[6], E_INVALIDARG);
    assert_eq!(r[18], E_INVALIDARG, "a property it doesn't have");
    assert_eq!(r[19], E_INVALIDARG, "a container it doesn't have");
    assert_eq!(r[21], E_INVALIDARG, "a child past the last");
    assert_eq!(r[22], DXDIAG_E_INSUFFICIENT_BUFFER);
    assert_eq!(peek(&cpu, data + NONE), 0);
    assert_ne!(peek(&cpu, data + PATH_DEVICE), 0);

    let at = |offset| data + offset;
    assert_eq!(peek(&cpu, at(ROOT_CHILDREN)), 1);
    assert_eq!(peek_wide(&cpu, at(NAME)), "DxDiag_DisplayDevices");
    assert_eq!(peek_wide(&cpu, at(PAST_NAME)), "");
    assert_eq!(peek_wide(&cpu, at(SHORT_NAME)), "DxD");
    assert_eq!(peek(&cpu, at(DEVICE_CHILDREN)), 1);
    assert!(peek(&cpu, at(PROPS)) >= 3);
    // The ToadForce's 64 MB, as DxDiag shows a 64 MB card's, which The
    // Sims 2 reads as 64.
    assert_eq!(peek_bstr(&cpu, at(MEMORY)), "64.0 MB");
    // Direct3D 9's device identifier, in braces.
    let words: Vec<u32> = (0..4)
        .map(|i| peek(&cpu, at(IDENTIFIER + 1080 + 4 * i)))
        .collect();
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let guid = format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{}}}",
        words[0],
        u16::from_le_bytes([bytes[4], bytes[5]]),
        u16::from_le_bytes([bytes[6], bytes[7]]),
        bytes[8],
        bytes[9],
        bytes[10..]
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<String>()
    );
    assert_eq!(peek_bstr(&cpu, at(IDENT)), guid);
    assert_eq!(peek(&cpu, at(WIDTH)) & 0xFFFF, VT_UI4);
    assert_ne!(peek(&cpu, at(WIDTH) + 8), 0);
    assert_eq!(
        peek(&cpu, at(MISSING)),
        0x1234,
        "the VARIANT stays as it was"
    );
}
