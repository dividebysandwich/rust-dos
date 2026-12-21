//! IDirect3D9: Direct3DCreate9's object. It is Direct3D 8's IDirect3D8
//! with Direct3D 9's structures and arguments: the modes are listed by
//! format, a windowed device's back buffer can take the display's
//! format, and the caps are D3DCAPS9 (`caps`).

use super::{
    D3D_OK, D3DERR_INVALIDCALL, D3DERR_NOTAVAILABLE, D3DOK_NOAUTOGEN, V_DIRECT3D9, d3d8, d8device,
    d8direct3d, d8resource,
};
use crate::cpu::Cpu;

/// Direct3DCreate9(sdk version): the object, or NULL. Any version is
/// taken, as Wine does: the SDKs of 9.0 to 9.0c have numbers of their
/// own, and a program built with any of them runs on 9.0c.
pub fn direct3d_create9(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    // The device is DirectDraw's underneath, as Direct3D 8's is.
    if crate::win32::loader::map_builtin_named(cpu, "DDRAW.DLL").is_none() {
        return Some(0);
    }
    let o = d3d8::Object {
        d3d: true,
        nine: crate::savestate::Since(true),
        ..d3d8::Object::default()
    };
    let id = d3d8::add(cpu, o, V_DIRECT3D9, 1);
    Some(d3d8::iface(cpu, id))
}

/// D3DADAPTER_IDENTIFIER9's size.
const IDENTIFIER9: usize = 1100;

/// GetAdapterIdentifier(this, adapter, flags, identifier):
/// D3DADAPTER_IDENTIFIER9, with the adapter's identity as Direct3D 8
/// and DirectDraw give it (`identity::of`), the device's name, and a
/// WHQL level when D3DENUM_WHQL_LEVEL asks for one.
pub fn get_adapter_identifier(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, flags, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d8direct3d::d3d_of(cpu, this));
    if adapter != 0 || at == 0 || !cpu.bus.guest_probe(at, IDENTIFIER9, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    cpu.bus.guest_fill(at, IDENTIFIER9, 0);
    crate::win32::identity::write_with_numbers_at(cpu, at, 1056);
    cpu.bus.guest_write_bytes(at + 1024, b"\\\\.\\DISPLAY1");
    // D3DENUM_WHQL_LEVEL: certified.
    if flags & 2 != 0 {
        cpu.bus.guest_write_32(at + 1096, 1);
    }
    Some(D3D_OK)
}

/// The display modes of the format `format`.
fn modes_of(cpu: &Cpu, format: u32) -> Vec<(u32, u32, u32)> {
    let Some(bits) = d8direct3d::display_bits(format) else {
        return Vec::new();
    };
    d8direct3d::modes(cpu)
        .into_iter()
        .filter(|m| m.2 == bits)
        .collect()
}

/// GetAdapterModeCount(this, adapter, format).
pub fn get_adapter_mode_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, format] = args[..] else {
        return Some(0);
    };
    if d8direct3d::d3d_of(cpu, this).is_err() || adapter != 0 {
        return Some(0);
    }
    Some(modes_of(cpu, format).len() as u32)
}

/// EnumAdapterModes(this, adapter, format, mode, out): D3DDISPLAYMODE.
pub fn enum_adapter_modes(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, format, mode, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d8direct3d::d3d_of(cpu, this));
    let list = modes_of(cpu, format);
    let Some(&(w, h, _)) = list.get(mode as usize) else {
        return Some(D3DERR_INVALIDCALL);
    };
    if adapter != 0 || at == 0 || !cpu.bus.guest_probe(at, 16, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    for (i, v) in [w, h, 60, format].iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *v);
    }
    Some(D3D_OK)
}

/// CheckDeviceType(this, adapter, type, display format, back buffer
/// format, windowed): a windowed device's back buffer of
/// D3DFMT_UNKNOWN has the display's format.
pub fn check_device_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, devtype, display, back, windowed] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let back = if back == d8resource::FMT_UNKNOWN && windowed != 0 {
        display
    } else {
        back
    };
    d8direct3d::check_device_type(cpu, &[this, adapter, devtype, display, back, windowed])
}

// D3DUSAGE_ flags Direct3D 9 adds.
const USAGE_DYNAMIC: u32 = 0x200;
const USAGE_AUTOGENMIPMAP: u32 = 0x400;
const USAGE_QUERY_FILTER: u32 = 0x2_0000;
const USAGE_QUERY_POSTPIXELSHADER_BLENDING: u32 = 0x8_0000;
const USAGE_QUERY_WRAPANDMIP: u32 = 0x20_0000;

/// CheckDeviceFormat(this, adapter, type, adapter format, usage,
/// resource type, format): Direct3D 8's answer, with the queries of
/// what the card does with a format it has. It filters, wraps and
/// mipmaps each of its texture formats and blends into each of its
/// render targets; it reads and writes none in sRGB, samples no texture
/// in a vertex shader and has no legacy bump maps. Mipmaps aren't made
/// for any format (D3DOK_NOAUTOGEN).
pub fn check_device_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, devtype, display, usage, rtype, format] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let known = USAGE_QUERY_FILTER | USAGE_QUERY_POSTPIXELSHADER_BLENDING | USAGE_QUERY_WRAPANDMIP;
    let queries = usage & 0xFFFF_8000;
    let base = usage & !(USAGE_DYNAMIC | USAGE_AUTOGENMIPMAP | queries);
    let hr = d8direct3d::check_device_format(
        cpu,
        &[this, adapter, devtype, display, base, rtype, format],
    )?;
    if hr != D3D_OK {
        return Some(hr);
    }
    if queries & !known != 0 {
        return Some(D3DERR_NOTAVAILABLE);
    }
    if usage & USAGE_AUTOGENMIPMAP != 0 {
        return Some(D3DOK_NOAUTOGEN);
    }
    Some(D3D_OK)
}

/// CheckDeviceMultiSampleType(this, adapter, type, format, windowed,
/// multisample type, quality levels): only none, with one level.
pub fn check_multi_sample_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, devtype, format, windowed, kind, levels] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let hr = d8direct3d::check_multi_sample_type(
        cpu,
        &[this, adapter, devtype, format, windowed, kind],
    )?;
    if hr == D3D_OK && levels != 0 {
        crate::win32::com::write_out(cpu, levels, 1);
    }
    Some(hr)
}

/// CheckDeviceFormatConversion(this, adapter, type, source format,
/// target format): StretchRect copies between render targets of one
/// format, and converts none.
pub fn check_format_conversion(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, devtype, src, dst] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d8direct3d::d3d_of(cpu, this));
    hr!(d8direct3d::check_device(cpu, adapter, devtype));
    Some(if src == dst && d8resource::target_format(cpu, src) {
        D3D_OK
    } else {
        D3DERR_NOTAVAILABLE
    })
}

/// GetDeviceCaps(this, adapter, type, caps): D3DCAPS9.
pub fn get_device_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, devtype, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d8direct3d::d3d_of(cpu, this));
    hr!(d8direct3d::check_device(cpu, adapter, devtype));
    Some(write_caps(cpu, at, d3d8::caps::Whose::Adapter))
}

// D3DCREATE_ flags.
const CREATE_PUREDEVICE: u32 = 0x10;

/// CreateDevice(this, adapter, type, focus, flags, params, out): a pure
/// device has hardware vertex processing.
pub fn create_device(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [_, _, _, _, flags, _, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    if flags & CREATE_PUREDEVICE != 0 && flags & d8device::CREATE_HARDWARE_VERTEXPROCESSING == 0 {
        crate::win32::com::write_out(cpu, out, 0);
        return Some(D3DERR_INVALIDCALL);
    }
    d8direct3d::create_device(cpu, args)
}

// D3DCAPS9.

/// D3DCAPS9's size: D3DCAPS8's 53 words, and 23 more.
const CAPS9: usize = 76;

/// D3DCAPS9 at `at`: the adapter's or a device's.
pub fn write_caps(cpu: &mut Cpu, at: u32, whose: d3d8::caps::Whose) -> u32 {
    if at == 0 || !cpu.bus.guest_probe(at, CAPS9 * 4, true) {
        return D3DERR_INVALIDCALL;
    }
    for (i, v) in caps(cpu, whose).iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *v);
    }
    D3D_OK
}

/// D3DCAPS9's words: Direct3D 8's caps (`d3d8::caps`), with what
/// Direct3D 9 changed and added.
pub fn caps(cpu: &Cpu, whose: d3d8::caps::Whose) -> [u32; CAPS9] {
    let eight = d3d8::caps::words(cpu, whose);
    let mut w = [0u32; CAPS9];
    w[..eight.len()].copy_from_slice(&eight);
    // D3DCAPS2_DYNAMICTEXTURES: a texture of D3DUSAGE_DYNAMIC is one
    // in the pool it is made in.
    w[3] |= 0x2000_0000;
    // D3DPRASTERCAPS_: Direct3D 9 has no ZBIAS, pattern, edge
    // antialiasing or multisampled StretchBlt; it has the scissor test.
    w[9] &= !(0x8 | 0x1000 | 0x4000 | 0x80_0000);
    w[9] |= 0x100_0000;
    // Vertex shaders: a device processing vertices in software runs
    // vs_3_0 on the processor, with the 8192 float constants of the
    // runtime's software vertex processing (Wine's
    // test_vertex_shader_constant on Windows) and VS20Caps and
    // MaxVertexShader30InstructionSlots as vs_3_0 has them (the DDK's
    // "Reporting Capabilities for Shader 3 Support"). The adapter's
    // caps and a device in hardware have the card's (`d3d8::caps`):
    // none on a card that transforms. No pixel shaders, and no vertex
    // textures (VertexTextureFilterCaps 0).
    let software = match whose {
        d3d8::caps::Whose::Adapter => false,
        d3d8::caps::Whose::Device { behavior } => {
            behavior & d8device::CREATE_HARDWARE_VERTEXPROCESSING == 0
        }
    };
    if software {
        w[49] = 0xFFFE_0300;
        w[50] = d8device::SOFTWARE_VS_CONSTANTS as u32;
        // D3DVS20CAPS_PREDICATION, and the depths and temporaries.
        w[62] = 1;
        w[63] = 24;
        w[64] = 32;
        w[65] = 4;
        // MaxVShaderInstructionsExecuted, MaxVertexShader30InstructionSlots.
        w[72] = 0xFFFF;
        w[74] = 512;
    }
    w[51] = 0;
    w[52] = 0;
    // DevCaps2: stream offsets, StretchRect from textures, and elements
    // of a declaration that share an offset.
    w[53] = 0x1 | 0x10 | 0x40;
    // Adapter 0, the master of a group of one.
    w[58] = 1;
    // DeclTypes: UBYTE4 to FLOAT16_4, which `d3d8::shader::fetch` reads.
    w[59] = 0x3FF;
    w[60] = 1;
    // StretchRectFilterCaps: point minification and magnification, as
    // DirectDraw's Blt stretches.
    w[61] = 0x100 | 0x100_0000;
    w
}
