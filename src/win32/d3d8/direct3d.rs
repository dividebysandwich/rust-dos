//! IDirect3D8: Direct3DCreate8's object, which tells of the display
//! adapter, its modes and formats and the HAL device's caps, and makes
//! devices. There is one adapter, and its only device type is the HAL.
//!
//! Render targets and full-screen back buffers are 565 on a Voodoo, and
//! 565, X8R8G8B8 or A8R8G8B8 on a ToadForce (`resource::target_format`);
//! a windowed device's render targets take 565, X8R8G8B8 and A8R8G8B8
//! on every card (`resource::device_target`), textures the formats the
//! card samples (`resource::card_texture`), and depth buffers D16, D16
//! lockable or D24X8 (on a Voodoo through a 16-bit shadow), and D24S8
//! on a ToadForce. The display modes are the
//! adapter's of 16 and 32 bits a pixel, and only the 16-bit ones on a
//! Voodoo.

use super::device::{self, DEVTYPE_HAL, DEVTYPE_REF};
use super::resource::{
    self, FMT_A8R8G8B8, FMT_R5G6B5, FMT_X8R8G8B8, USAGE_DEPTHSTENCIL, USAGE_RENDERTARGET,
};
use super::{D3D_OK, D3DERR_INVALIDCALL, D3DERR_NOTAVAILABLE, Object, V_DIRECT3D8, add, of};
use crate::cpu::Cpu;

/// The IDirect3D8 `this` is.
pub fn d3d_of(cpu: &mut Cpu, this: u32) -> Result<u32, u32> {
    match of(cpu, this) {
        Some((V_DIRECT3D8, id)) => Ok(id),
        _ => Err(D3DERR_INVALIDCALL),
    }
}

/// Direct3DCreate8(sdk version): the object, or NULL.
pub fn direct3d_create8(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    // The device is DirectDraw's underneath, and DirectDraw's window
    // procedure, in front of the focus window's, is in its image.
    if crate::win32::loader::map_builtin_named(cpu, "DDRAW.DLL").is_none() {
        return Some(0);
    }
    let o = Object {
        d3d: true,
        ..Object::default()
    };
    let id = add(cpu, o, V_DIRECT3D8, 1);
    Some(super::iface(cpu, id))
}

/// RegisterSoftwareDevice(this, function).
pub fn register_software_device(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(d3d_of(cpu, args[0]));
    Some(D3D_OK)
}

/// GetAdapterCount(this).
pub fn get_adapter_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(d3d_of(cpu, args[0]).map_or(0, |_| 1))
}

/// GetAdapterIdentifier(this, adapter, flags, identifier):
/// D3DADAPTER_IDENTIFIER8, as DirectDraw's DDDEVICEIDENTIFIER2 has the
/// adapter.
pub fn get_adapter_identifier(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, flags, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d3d_of(cpu, this));
    // D3DENUM_NO_WHQL_LEVEL is the only flag.
    if adapter != 0 || flags & !2 != 0 || at == 0 || !cpu.bus.guest_probe(at, 1068, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    cpu.bus.guest_fill(at, 1068, 0);
    super::super::identity::write(cpu, at);
    // WHQL: certified.
    if flags & 2 == 0 {
        cpu.bus.guest_write_32(at + 1064, 1);
    }
    Some(D3D_OK)
}

/// The modes Direct3D offers: the adapter's of 16 and 32 bits, by size,
/// or only those of 16 bits on a Voodoo, whose full-screen back buffers
/// are all 565.
/// Windows 98 SE's D3D8.DLL on a Voodoo3 lists only R5G6B5 modes, with
/// 3dfx's driver 4.11.01.1151 (`fixtures/probe-d3d8-rt-texture`).
pub fn modes(cpu: &Cpu) -> Vec<(u32, u32, u32)> {
    let wide = resource::target_format(cpu, FMT_X8R8G8B8);
    super::super::ddraw::display::modes(cpu)
        .into_iter()
        .filter(|m| m.2 == 16 || (wide && m.2 == 32))
        .collect()
}

/// GetAdapterModeCount(this, adapter).
pub fn get_adapter_mode_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if d3d_of(cpu, args[0]).is_err() || args[1] != 0 {
        return Some(0);
    }
    Some(modes(cpu).len() as u32)
}

/// EnumAdapterModes(this, adapter, mode, out): D3DDISPLAYMODE.
pub fn enum_adapter_modes(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, mode, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d3d_of(cpu, this));
    let list = modes(cpu);
    let Some(&(w, h, bpp)) = list.get(mode as usize) else {
        return Some(D3DERR_INVALIDCALL);
    };
    if adapter != 0 || at == 0 || !cpu.bus.guest_probe(at, 16, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    let words = [w, h, 60, resource::display_format(bpp)];
    for (i, v) in words.iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *v);
    }
    Some(D3D_OK)
}

/// GetAdapterDisplayMode(this, adapter, out).
pub fn get_adapter_display_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d3d_of(cpu, this));
    if adapter != 0 || !device::write_display_mode(cpu, at) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

/// Whether the adapter `adapter` has the device type `devtype`: an
/// error if it hasn't.
pub fn check_device(cpu: &mut Cpu, adapter: u32, devtype: u32) -> Result<(), u32> {
    if adapter != 0 {
        return Err(D3DERR_INVALIDCALL);
    }
    match devtype {
        DEVTYPE_HAL if super::caps::card(cpu).is_some() => Ok(()),
        DEVTYPE_HAL | DEVTYPE_REF => Err(D3DERR_NOTAVAILABLE),
        _ => Err(D3DERR_INVALIDCALL),
    }
}

/// The bits a pixel of `format` as the adapter format of a check: none
/// for X8R8G8B8 on a Voodoo, to which Windows 98 SE's D3D8.DLL on a
/// Voodoo3 answers D3DERR_NOTAVAILABLE in CheckDeviceType,
/// CheckDeviceFormat and CheckDepthStencilMatch
/// (`fixtures/probe-d3d8-rt-texture`).
fn adapter_bits(cpu: &Cpu, format: u32) -> Option<u32> {
    display_bits(format).filter(|_| resource::target_format(cpu, format))
}

/// A display mode's format's bits a pixel.
pub fn display_bits(format: u32) -> Option<u32> {
    match format {
        FMT_R5G6B5 => Some(16),
        FMT_X8R8G8B8 => Some(32),
        _ => None,
    }
}

/// CheckDeviceType(this, adapter, type, display format, back buffer
/// format, windowed).
pub fn check_device_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, devtype, display, back, windowed] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d3d_of(cpu, this));
    hr!(check_device(cpu, adapter, devtype));
    let Some(bits) = adapter_bits(cpu, display) else {
        return Some(D3DERR_NOTAVAILABLE);
    };
    let back_ok = if windowed != 0 {
        resource::window_format(back)
    } else {
        resource::target_format(cpu, back)
    };
    if !back_ok {
        return Some(D3DERR_NOTAVAILABLE);
    }
    let back_bits = if back == FMT_R5G6B5 { 16 } else { 32 };
    if windowed == 0 && back_bits != bits {
        return Some(D3DERR_NOTAVAILABLE);
    }
    Some(D3D_OK)
}

// D3DRESOURCETYPE.
const RTYPE_SURFACE: u32 = 1;
const RTYPE_TEXTURE: u32 = 3;
const RTYPE_CUBETEXTURE: u32 = 5;

/// CheckDeviceFormat(this, adapter, type, adapter format, usage,
/// resource type, format). A cube texture has the formats a texture
/// has, on a card that samples cube textures.
pub fn check_device_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, devtype, display, usage, rtype, format] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d3d_of(cpu, this));
    hr!(check_device(cpu, adapter, devtype));
    if adapter_bits(cpu, display).is_none() {
        return Some(D3DERR_NOTAVAILABLE);
    }
    let cube = rtype == RTYPE_CUBETEXTURE && resource::card_cube(cpu);
    let surface_or_texture = matches!(rtype, RTYPE_SURFACE | RTYPE_TEXTURE) || cube;
    let ok = if usage & USAGE_DEPTHSTENCIL != 0 {
        rtype == RTYPE_SURFACE && resource::card_depth(cpu, format)
    } else if usage & USAGE_RENDERTARGET != 0 {
        surface_or_texture && resource::target_format(cpu, format)
    } else {
        let texture = resource::card_texture(cpu, format);
        let surface = texture || matches!(format, FMT_X8R8G8B8 | FMT_A8R8G8B8);
        match rtype {
            RTYPE_TEXTURE => texture,
            RTYPE_CUBETEXTURE => texture && cube,
            RTYPE_SURFACE => surface,
            _ => false,
        }
    };
    Some(if ok { D3D_OK } else { D3DERR_NOTAVAILABLE })
}

/// CheckDeviceMultiSampleType(this, adapter, type, format, windowed,
/// multisample type): only none.
pub fn check_multi_sample_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, devtype, _, _, kind] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d3d_of(cpu, this));
    hr!(check_device(cpu, adapter, devtype));
    Some(if kind == 0 {
        D3D_OK
    } else {
        D3DERR_NOTAVAILABLE
    })
}

/// CheckDepthStencilMatch(this, adapter, type, adapter format, render
/// target format, depth format): a depth buffer the card has goes with
/// a target of the formats a windowed back buffer takes
/// (`resource::window_format`). A Voodoo3 matches D16 with an X8R8G8B8
/// target too, although it renders into none, and answers
/// D3DERR_INVALIDCALL for D24X8 and for an A8R8G8B8 target
/// (`fixtures/probe-d3d8-rt-texture`).
pub fn check_depth_stencil_match(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, devtype, display, target, depth] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d3d_of(cpu, this));
    hr!(check_device(cpu, adapter, devtype));
    if adapter_bits(cpu, display).is_none() {
        return Some(D3DERR_NOTAVAILABLE);
    }
    let voodoo = super::caps::card(cpu) == Some(super::super::ddraw::d3d::hal::Kind::Voodoo);
    if voodoo && (depth == resource::FMT_D24X8 || target == FMT_A8R8G8B8) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(
        if resource::window_format(target) && resource::card_depth(cpu, depth) {
            D3D_OK
        } else {
            D3DERR_NOTAVAILABLE
        },
    )
}

/// GetDeviceCaps(this, adapter, type, caps).
pub fn get_device_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, devtype, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d3d_of(cpu, this));
    hr!(check_device(cpu, adapter, devtype));
    Some(super::caps::write(cpu, at, super::caps::Whose::Adapter))
}

/// GetAdapterMonitor(this, adapter).
pub fn get_adapter_monitor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if d3d_of(cpu, args[0]).is_err() || args[1] != 0 {
        return Some(0);
    }
    Some(crate::win32::user32::monitor::MONITOR)
}

/// CreateDevice(this, adapter, type, focus, flags, params, out).
pub fn create_device(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, adapter, devtype, focus, flags, params, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(d3d_of(cpu, this));
    device::create(cpu, id, adapter, devtype, focus, flags, params, out)
}
