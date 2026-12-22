//! Resources: surfaces (IDirect3DSurface8), textures (IDirect3DTexture8)
//! and vertex and index buffers, and the methods of IDirect3DResource8
//! they share.
//!
//! A surface is a DirectDraw surface of its device's DirectDraw object:
//! a render target and a depth buffer in video memory, an image surface
//! in system memory. A texture is a DirectDraw texture with its mipmap
//! levels, in video memory for D3DPOOL_DEFAULT (a compressed one in
//! system memory, where DirectDraw makes them), managed for
//! D3DPOOL_MANAGED (in system memory, which the HAL copies to the card),
//! and in system memory for the other pools; each level is a surface of
//! Direct3D 8's whose count is the texture's. A Voodoo's HAL draws
//! from 565, 1555 and 4444 textures where they are and copies the
//! others, converted, to its heap on the card, so textures of the
//! 32-bit formats work too though CheckDeviceFormat leaves them out, as
//! the Voodoo3's driver did. A ToadForce has the formats its HAL lists
//! (`card_texture`): the 32-bit ones, the compressed ones, alpha and
//! luminance, and the bump formats. A texture of a format other than
//! RGB is made only on a card that samples it (`makes_texture`). A cube
//! texture is a cube map of DirectDraw's, made on a card that samples
//! cube textures (`card_cube`), which a ToadForce does. Volume textures
//! fail.
//!
//! Vertex and index buffers are blocks of the process's memory.

use super::super::ddraw::d3d::vertexbuffer::Clipped;
use super::super::ddraw::surface::{
    self as dd_surface, DDPF_ALPHAPIXELS, DDPF_FOURCC, DDPF_RGB, DDPF_ZBUFFER, DDSCAPS_3DDEVICE,
    DDSCAPS_COMPLEX, DDSCAPS_FLIP, DDSCAPS_MIPMAP, DDSCAPS_OFFSCREENPLAIN, DDSCAPS_PRIMARYSURFACE,
    DDSCAPS_SYSTEMMEMORY, DDSCAPS_TEXTURE, DDSCAPS_VIDEOMEMORY, DDSCAPS_ZBUFFER, DDSCAPS2_CUBEMAP,
    DDSCAPS2_CUBEMAP_ALLFACES, DDSD_BACKBUFFERCOUNT, DDSD_CAPS, DDSD_HEIGHT, DDSD_MIPMAPCOUNT,
    DDSD_PIXELFORMAT, DDSD_WIDTH, Desc,
};
use super::super::ddraw::{self, Format, V_SURFACE7};
use super::{
    D3D_OK, D3DERR_INVALIDCALL, D3DERR_NOTFOUND, D3DERR_OUTOFVIDEOMEMORY, Object, V_CUBETEXTURE8,
    V_INDEXBUFFER8, V_SURFACE8, V_TEXTURE8, V_VERTEXBUFFER8, add, object, of, state,
};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::com::{self, Guid};
use std::collections::BTreeMap;
use std::sync::Arc;

// DDPF_ bits of the formats a ToadForce adds.
const DDPF_ALPHA: u32 = 0x2;
const DDPF_STENCILBUFFER: u32 = 0x4000;
const DDPF_LUMINANCE: u32 = 0x2_0000;
const DDPF_BUMPLUMINANCE: u32 = 0x4_0000;
const DDPF_BUMPDUDV: u32 = 0x8_0000;

// D3DFORMATs.
pub const FMT_UNKNOWN: u32 = 0;
pub const FMT_R8G8B8: u32 = 20;
pub const FMT_A8R8G8B8: u32 = 21;
pub const FMT_X8R8G8B8: u32 = 22;
pub const FMT_R5G6B5: u32 = 23;
pub const FMT_X1R5G5B5: u32 = 24;
pub const FMT_A1R5G5B5: u32 = 25;
pub const FMT_A4R4G4B4: u32 = 26;
pub const FMT_A8: u32 = 28;
pub const FMT_X4R4G4B4: u32 = 30;
pub const FMT_L8: u32 = 50;
pub const FMT_A8L8: u32 = 51;
pub const FMT_V8U8: u32 = 60;
pub const FMT_L6V5U5: u32 = 61;
pub const FMT_X8L8V8U8: u32 = 62;
pub const FMT_DXT1: u32 = u32::from_le_bytes(*b"DXT1");
pub const FMT_DXT2: u32 = u32::from_le_bytes(*b"DXT2");
pub const FMT_DXT3: u32 = u32::from_le_bytes(*b"DXT3");
pub const FMT_DXT4: u32 = u32::from_le_bytes(*b"DXT4");
pub const FMT_DXT5: u32 = u32::from_le_bytes(*b"DXT5");
pub const FMT_D24S8: u32 = 75;
pub const FMT_D16_LOCKABLE: u32 = 70;
pub const FMT_D24X8: u32 = 77;
pub const FMT_D16: u32 = 80;
pub const FMT_VERTEXDATA: u32 = 100;
pub const FMT_INDEX16: u32 = 101;
pub const FMT_INDEX32: u32 = 102;

// D3DPOOL.
pub const POOL_DEFAULT: u32 = 0;
pub const POOL_MANAGED: u32 = 1;
pub const POOL_SYSTEMMEM: u32 = 2;
pub const POOL_SCRATCH: u32 = 3;

// D3DUSAGE.
pub const USAGE_RENDERTARGET: u32 = 0x1;
pub const USAGE_DEPTHSTENCIL: u32 = 0x2;

// D3DRESOURCETYPE.
const RTYPE_SURFACE: u32 = 1;
const RTYPE_TEXTURE: u32 = 3;
const RTYPE_CUBETEXTURE: u32 = 5;
const RTYPE_VERTEXBUFFER: u32 = 6;
const RTYPE_INDEXBUFFER: u32 = 7;

/// Data SetPrivateData stored.
#[derive(Clone, Debug, Default)]
pub struct Private {
    pub guid: [u8; 16],
    pub flags: u32,
    pub data: Vec<u8>,
}

/// A surface: the DirectDraw surface it is, and the interface of it it
/// holds a reference on (none for a texture's level or a back buffer
/// of a flip chain, which go with their root).
#[derive(Clone, Debug, Default)]
pub struct Surface {
    pub dd: u32,
    pub dd_iface: u32,
    pub owns: bool,
    pub format: u32,
    pub usage: u32,
    pub pool: u32,
    pub width: u32,
    pub height: u32,
    pub multisample: u32,
    pub lockable: bool,
    pub locked: bool,
    /// Its level in its texture.
    pub level: u32,
}

/// A texture: its root DirectDraw surface's interface, which it holds,
/// and its levels (surfaces of Direct3D 8's). A cube texture has the
/// levels of its six faces, one face's after another's, in the order
/// of D3DCUBEMAP_FACES.
#[derive(Clone, Debug, Default)]
pub struct Texture {
    pub dd: u32,
    pub dd_iface: u32,
    pub levels: Vec<u32>,
    pub format: u32,
    pub usage: u32,
    pub pool: u32,
    pub lod: u32,
    pub cube: bool,
}

/// The faces of a cube texture.
const FACES: usize = 6;

impl Texture {
    /// How many levels it has: each face's, for a cube texture.
    pub fn level_count(&self) -> usize {
        match self.cube {
            true => self.levels.len() / FACES,
            false => self.levels.len(),
        }
    }

    /// The surface of the level `level` of the face `face`, which is 0
    /// for a texture that isn't a cube.
    pub fn level(&self, face: u32, level: u32) -> Option<u32> {
        let (face, level) = (face as usize, level as usize);
        let faces = if self.cube { FACES } else { 1 };
        if face >= faces || level >= self.level_count() {
            return None;
        }
        self.levels.get(face * self.level_count() + level).copied()
    }

    /// The levels of each face: of the texture, when it isn't a cube.
    pub fn faces(&self) -> impl Iterator<Item = &[u32]> {
        self.levels.chunks(self.level_count().max(1))
    }
}

/// A vertex or index buffer: its memory in the process.
#[derive(Clone, Debug, Default)]
pub struct Buffer {
    pub index: bool,
    pub memory: u32,
    pub size: u32,
    pub usage: u32,
    pub pool: u32,
    /// The FVF code of a vertex buffer, the D3DFORMAT of an index
    /// buffer's indices.
    pub format: u32,
    pub locks: u32,
    /// Positions ProcessVertices wrote in homogeneous coordinates, by
    /// byte offset. Other attributes still come from the buffer's bytes.
    pub clipped: Since<CLIPPED_VERTICES_SAVED, Arc<BTreeMap<u32, Clipped>>>,
}

pub const CLIPPED_VERTICES_SAVED: u16 = 171;

/// An additional swap chain: its back buffers and presentation
/// parameters.
#[derive(Clone, Debug, Default)]
pub struct SwapChain {
    pub backbuffers: Vec<u32>,
    pub params: Vec<u32>,
}

crate::state_fields!(Private { guid, flags, data });
crate::state_fields!(Surface {
    dd,
    dd_iface,
    owns,
    format,
    usage,
    pool,
    width,
    height,
    multisample,
    lockable,
    locked,
    level
});
crate::state_fields!(Texture {
    dd,
    dd_iface,
    levels,
    format,
    usage,
    pool,
    lod,
    cube
});
crate::state_fields!(Buffer {
    index,
    memory,
    size,
    usage,
    pool,
    format,
    locks,
    clipped
});
crate::state_fields!(SwapChain {
    backbuffers,
    params
});

/// DirectDraw's pixel format of a D3DFORMAT, if surfaces can have it.
pub fn dd_format(format: u32) -> Option<Format> {
    let rgb = |bits: u32, r: u32, g: u32, b: u32, a: u32| Format {
        flags: DDPF_RGB | if a != 0 { DDPF_ALPHAPIXELS } else { 0 },
        fourcc: 0,
        bits,
        r,
        g,
        b,
        a,
    };
    let other = |flags: u32, bits: u32, r: u32, g: u32, b: u32, a: u32| Format {
        flags,
        fourcc: 0,
        bits,
        r,
        g,
        b,
        a,
    };
    Some(match format {
        FMT_R5G6B5 => rgb(16, 0xF800, 0x07E0, 0x001F, 0),
        FMT_X1R5G5B5 => rgb(16, 0x7C00, 0x03E0, 0x001F, 0),
        FMT_A1R5G5B5 => rgb(16, 0x7C00, 0x03E0, 0x001F, 0x8000),
        FMT_A4R4G4B4 => rgb(16, 0x0F00, 0x00F0, 0x000F, 0xF000),
        FMT_X4R4G4B4 => rgb(16, 0x0F00, 0x00F0, 0x000F, 0),
        FMT_R8G8B8 => rgb(24, 0xFF_0000, 0xFF00, 0xFF, 0),
        FMT_X8R8G8B8 => rgb(32, 0xFF_0000, 0xFF00, 0xFF, 0),
        FMT_A8R8G8B8 => rgb(32, 0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000),
        FMT_D16 | FMT_D16_LOCKABLE => Format {
            flags: DDPF_ZBUFFER,
            bits: 16,
            g: 0xFFFF,
            ..Format::default()
        },
        FMT_D24X8 => Format {
            flags: DDPF_ZBUFFER,
            bits: 32,
            g: 0xFF_FFFF,
            ..Format::default()
        },
        // The stencil's bits, the depth's mask and the stencil's.
        FMT_D24S8 => Format {
            flags: DDPF_ZBUFFER | DDPF_STENCILBUFFER,
            bits: 32,
            r: 8,
            g: 0xFFFF_FF00,
            b: 0xFF,
            ..Format::default()
        },
        FMT_A8 => other(DDPF_ALPHA, 8, 0, 0, 0, 0xFF),
        FMT_L8 => other(DDPF_LUMINANCE, 8, 0xFF, 0, 0, 0),
        FMT_A8L8 => other(DDPF_LUMINANCE | DDPF_ALPHAPIXELS, 16, 0xFF, 0, 0, 0xFF00),
        // The bump formats: du, dv and luminance where red, green and
        // blue are.
        FMT_V8U8 => other(DDPF_BUMPDUDV, 16, 0xFF, 0xFF00, 0, 0),
        FMT_L6V5U5 => other(
            DDPF_BUMPDUDV | DDPF_BUMPLUMINANCE,
            16,
            0x1F,
            0x3E0,
            0xFC00,
            0,
        ),
        FMT_X8L8V8U8 => other(
            DDPF_BUMPDUDV | DDPF_BUMPLUMINANCE,
            32,
            0xFF,
            0xFF00,
            0xFF_0000,
            0,
        ),
        FMT_DXT1 | FMT_DXT2 | FMT_DXT3 | FMT_DXT4 | FMT_DXT5 => Format {
            flags: DDPF_FOURCC,
            fourcc: format,
            ..Format::default()
        },
        _ => return None,
    })
}

/// Whether the display adapter's card samples textures of `format`:
/// the formats a Voodoo3's driver listed, or the ones a ToadForce's HAL
/// has.
pub fn card_texture(cpu: &Cpu, format: u32) -> bool {
    use super::super::ddraw::d3d::hal;
    match super::caps::card(cpu) {
        Some(hal::Kind::ToadForce) => dd_format(format)
            .is_some_and(|f| hal::description(hal::Kind::ToadForce).textures.contains(&f)),
        _ => matches!(
            format,
            FMT_R5G6B5 | FMT_X1R5G5B5 | FMT_A1R5G5B5 | FMT_A4R4G4B4 | FMT_X4R4G4B4
        ),
    }
}

/// Whether the display adapter's card has depth buffers of `format`: a
/// ToadForce has one with a stencil too.
pub fn card_depth(cpu: &Cpu, format: u32) -> bool {
    use super::super::ddraw::d3d::hal;
    match format {
        FMT_D16 | FMT_D16_LOCKABLE | FMT_D24X8 => true,
        FMT_D24S8 => super::caps::card(cpu) == Some(hal::Kind::ToadForce),
        _ => false,
    }
}

/// Whether a surface or texture of `format`, `w` by `h` pixels, is
/// whole blocks of 4 by 4 where the format is compressed. Direct3D 8
/// makes a compressed one only so (Wine's d3d8 test_surface_blocks);
/// its smaller mipmap levels may be less than a block.
fn whole_blocks(format: u32, w: u32, h: u32) -> bool {
    let compressed = dd_format(format).is_some_and(|f| dd_surface::dxt_format(&f).is_some());
    !compressed || (w.is_multiple_of(4) && h.is_multiple_of(4))
}

/// Whether CreateTexture makes a texture of `format` on the display
/// adapter's card. The RGB formats are made on every card, which the
/// HAL converts where the card doesn't sample them, as the Voodoo3's
/// driver made the 32-bit ones. The others (compressed, luminance,
/// alpha and bump) are only the card's that samples them: elsewhere
/// CreateTexture fails as CheckDeviceFormat does.
fn makes_texture(cpu: &Cpu, format: u32) -> bool {
    match dd_format(format) {
        Some(f) if f.flags & DDPF_RGB != 0 => true,
        Some(_) => card_texture(cpu, format),
        None => false,
    }
}

/// The D3DFORMAT of a display depth.
pub fn display_format(bpp: u32) -> u32 {
    match bpp {
        16 => FMT_R5G6B5,
        24 => FMT_R8G8B8,
        32 => FMT_X8R8G8B8,
        _ => FMT_UNKNOWN,
    }
}

/// Whether `format` is a depth buffer's.
pub fn is_depth(format: u32) -> bool {
    matches!(format, 70..=80)
}

/// What a DirectDraw surface is made as.
pub enum Role {
    Target,
    Depth,
    Image,
    /// Direct3D 9's offscreen plain surface, in the pool it is made in.
    Offscreen,
    Texture(u32),
    /// A cube texture: its six faces, each with this many levels.
    Cube(u32),
    /// The primary surface and its back buffers, for full screen.
    Primary(u32),
}

/// Make the DirectDraw surfaces of `role` for the device `device`: their
/// ids, the root first, with a reference on the root's interface.
pub fn make_dd(
    cpu: &mut Cpu,
    device: u32,
    role: Role,
    size: (u32, u32),
    format: u32,
    pool: u32,
) -> Result<(Vec<u32>, u32), u32> {
    let Some(dd) = super::device::get(cpu, device).map(|d| d.dd) else {
        return Err(D3DERR_INVALIDCALL);
    };
    let level = ddraw::directdraw::ddraw(cpu, dd).map_or(0, |d| d.level);
    let mut desc = Desc {
        flags: DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT,
        width: size.0,
        height: size.1,
        ..Desc::default()
    };
    if !matches!(role, Role::Primary(_)) {
        desc.format = dd_format(format).ok_or(D3DERR_INVALIDCALL)?;
    }
    let memory = match pool {
        // DirectDraw makes compressed surfaces in system memory only,
        // and the HAL copies one to the card as it does a managed
        // texture: a texture of D3DPOOL_DEFAULT is there too.
        POOL_DEFAULT if desc.format.flags & DDPF_FOURCC != 0 => 0,
        POOL_DEFAULT => DDSCAPS_VIDEOMEMORY,
        POOL_MANAGED => 0,
        _ => DDSCAPS_SYSTEMMEMORY,
    };
    match role {
        Role::Target => desc.caps[0] = DDSCAPS_3DDEVICE | DDSCAPS_OFFSCREENPLAIN | memory,
        Role::Depth => desc.caps[0] = DDSCAPS_ZBUFFER | memory,
        Role::Image => desc.caps[0] = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY,
        Role::Offscreen => desc.caps[0] = DDSCAPS_OFFSCREENPLAIN | memory,
        Role::Texture(levels) | Role::Cube(levels) => {
            desc.caps[0] = DDSCAPS_TEXTURE | memory;
            if pool == POOL_MANAGED {
                // DDSCAPS2_TEXTUREMANAGE.
                desc.caps[1] = 0x10;
            }
            if matches!(role, Role::Cube(_)) {
                // A cube map is a complex surface whatever its levels.
                desc.caps[0] |= DDSCAPS_COMPLEX;
                desc.caps[1] |= DDSCAPS2_CUBEMAP | DDSCAPS2_CUBEMAP_ALLFACES;
            }
            if levels > 1 {
                desc.caps[0] |= DDSCAPS_MIPMAP | DDSCAPS_COMPLEX;
                desc.flags |= DDSD_MIPMAPCOUNT;
                desc.mipmaps = levels;
            }
        }
        Role::Primary(backbuffers) => {
            desc.flags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
            desc.caps[0] =
                DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX | DDSCAPS_3DDEVICE;
            desc.backbuffers = backbuffers;
        }
    }
    let ids = dd_surface::make(cpu, dd, 7, level, &desc).map_err(|e| {
        if e == ddraw::DDERR_OUTOFVIDEOMEMORY {
            D3DERR_OUTOFVIDEOMEMORY
        } else {
            D3DERR_INVALIDCALL
        }
    })?;
    let root = ddraw::iface(cpu, ids[0], V_SURFACE7);
    if root == 0 {
        ddraw::destroy(cpu, ids[0]);
        return Err(com::E_OUTOFMEMORY);
    }
    ddraw::add_ref(cpu, root);
    Ok((ids, root))
}

/// A new surface of Direct3D 8's for the DirectDraw surface `dd` of the
/// device `device`: with a reference for the program, or with none for
/// an implicit one. Its id, or 0.
#[allow(clippy::too_many_arguments)]
pub fn new_surface(
    cpu: &mut Cpu,
    device: u32,
    dd: u32,
    dd_iface: u32,
    format: u32,
    usage: u32,
    pool: u32,
    implicit: bool,
) -> u32 {
    let (width, height) = ddraw::state(cpu)
        .surface(dd)
        .map_or((0, 0), |s| (s.width, s.height));
    let s = Surface {
        dd,
        dd_iface: if dd_iface != 0 {
            dd_iface
        } else {
            ddraw::iface(cpu, dd, V_SURFACE7)
        },
        owns: dd_iface != 0,
        format,
        usage,
        pool,
        width,
        height,
        lockable: !is_depth(format) || format == FMT_D16_LOCKABLE,
        ..Surface::default()
    };
    let o = Object {
        device,
        implicit,
        surface: Some(s),
        ..Object::default()
    };
    let id = add(cpu, o, V_SURFACE8, if implicit { 0 } else { 1 });
    if id == 0 && dd_iface != 0 {
        ddraw::release(cpu, dd_iface);
    }
    id
}

/// The object `id` goes: what it is of DirectDraw goes with it. A
/// texture's levels go with it, and devices forget it.
pub fn destroyed(cpu: &mut Cpu, id: u32, o: &Object) {
    if o.device != 0 {
        super::device::forget(cpu, o.device, id);
    }
    if let Some(s) = &o.surface
        && s.owns
    {
        ddraw::release(cpu, s.dd_iface);
    }
    if let Some(t) = &o.texture {
        for &level in &t.levels {
            super::destroy(cpu, level);
        }
        ddraw::release(cpu, t.dd_iface);
    }
    if let Some(b) = &o.buffer
        && b.memory != 0
    {
        crate::win32::kernel32::free_pages(cpu, b.memory);
    }
    if let Some(c) = &o.chain {
        for &b in &c.backbuffers {
            super::destroy(cpu, b);
        }
    }
}

const D3DSPD_IUNKNOWN: u32 = 1;

/// The interface pointer private data holds, if it holds one.
fn held_pointer(p: &Private) -> Option<u32> {
    (p.flags & D3DSPD_IUNKNOWN != 0 && p.data.len() == 4)
        .then(|| u32::from_le_bytes([p.data[0], p.data[1], p.data[2], p.data[3]]))
}

/// Add or take a reference on an interface private data holds: one of
/// Direct3D 8's or DirectDraw's. Another's count stays as it is.
fn reference(cpu: &mut Cpu, iface: u32, add: bool) {
    if let Some((_, id)) = of(cpu, iface) {
        if add {
            super::add_ref(cpu, id);
        } else {
            super::release(cpu, id);
        }
    } else if ddraw::this(cpu, iface).is_some() {
        if add {
            ddraw::add_ref(cpu, iface);
        } else {
            ddraw::release(cpu, iface);
        }
    }
}

/// An object went with private data: the interfaces it held go.
pub fn release_private(cpu: &mut Cpu, list: &[Private]) {
    for p in list {
        if let Some(iface) = held_pointer(p) {
            reference(cpu, iface, false);
        }
    }
}

// Making them.

/// The device of the interface `this`, an error if it is none.
fn device_of(cpu: &mut Cpu, this: u32) -> Result<u32, u32> {
    super::device::device_of(cpu, this)
}

/// The number of levels a texture of `w` x `h` has: all of them for 0.
fn level_count(w: u32, h: u32, asked: u32) -> u32 {
    let all = 32 - w.max(h).leading_zeros();
    if asked == 0 || asked > all {
        all
    } else {
        asked
    }
}

/// CreateTexture(this, width, height, levels, usage, format, pool,
/// out).
pub fn create_texture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, w, h, levels, usage, format, pool, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let device = hr!(device_of(cpu, this));
    if !com::write_out(cpu, out, 0) {
        return Some(D3DERR_INVALIDCALL);
    }
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return Some(D3DERR_INVALIDCALL);
    }
    let role = Role::Texture(level_count(w, h, levels));
    let id = hr!(make_texture(cpu, device, role, (w, h), usage, format, pool));
    let iface = super::iface(cpu, id);
    com::write_out(cpu, out, iface);
    Some(D3D_OK)
}

/// A texture of `role` (a texture's or a cube texture's) for the device
/// `device`, with the DirectDraw surfaces it is and a surface of
/// Direct3D 8's for each: its id, with a reference for the program.
/// The pool, the format and the usage are checked here, for both kinds.
/// A render-target texture is in the default pool and of a format that
/// CreateRenderTarget takes as a render target (`device_target`):
/// Windows 98 SE's D3D8.DLL on a Voodoo3 refuses another with
/// D3DERR_INVALIDCALL and a null pointer on a full-screen device
/// (`fixtures/probe-d3d8-rt-texture`); a windowed one wasn't probed.
fn make_texture(
    cpu: &mut Cpu,
    device: u32,
    role: Role,
    size: (u32, u32),
    usage: u32,
    format: u32,
    pool: u32,
) -> Result<u32, u32> {
    let (cube, per_face) = match role {
        Role::Cube(levels) => (true, levels),
        Role::Texture(levels) => (false, levels),
        _ => return Err(D3DERR_INVALIDCALL),
    };
    let (w, h) = size;
    if pool > POOL_SCRATCH
        || is_depth(format)
        || !makes_texture(cpu, format)
        || !whole_blocks(format, w, h)
        || (usage & USAGE_RENDERTARGET != 0
            && (pool != POOL_DEFAULT || !device_target(cpu, device, format)))
    {
        return Err(D3DERR_INVALIDCALL);
    }
    let (ids, root) = make_dd(cpu, device, role, size, format, pool)?;
    if usage & USAGE_RENDERTARGET != 0 {
        // A texture the device can draw into.
        for &id in &ids {
            if let Some(s) = ddraw::state(cpu).surface_mut(id) {
                s.caps[0] |= DDSCAPS_3DDEVICE;
            }
        }
    }
    let t = Texture {
        dd: ids[0],
        dd_iface: root,
        format,
        usage,
        pool,
        cube,
        ..Texture::default()
    };
    let o = Object {
        device,
        texture: Some(t),
        ..Object::default()
    };
    let vtable = if cube { V_CUBETEXTURE8 } else { V_TEXTURE8 };
    let id = add(cpu, o, vtable, 1);
    if id == 0 {
        ddraw::release(cpu, root);
        return Err(com::E_OUTOFMEMORY);
    }
    let mut list = Vec::new();
    for (i, &dd) in ids.iter().enumerate() {
        let level = new_surface(cpu, device, dd, 0, format, usage, pool, false);
        if let Some(o) = object(cpu, level) {
            // Its count is the texture's.
            o.refs = 0;
            o.container = id;
            if o.holds {
                o.holds = false;
            }
            if let Some(s) = o.surface.as_mut() {
                // DirectDraw lists a cube map's surfaces a face at a
                // time, each face's levels in their order.
                s.level = i as u32 % per_face.max(1);
            }
        }
        // `new_surface` took a reference on the device for it, unless it
        // made none.
        if level != 0 {
            super::release(cpu, device);
        }
        list.push(level);
    }
    if let Some(t) = object(cpu, id).and_then(|o| o.texture.as_mut()) {
        t.levels = list;
    }
    Ok(id)
}

/// CreateVolumeTexture(this, width, height, depth, levels, usage,
/// format, pool, out): the card has no volume textures.
pub fn create_volume_texture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(device_of(cpu, args[0]));
    com::write_out(cpu, args[8], 0);
    Some(D3DERR_INVALIDCALL)
}

/// Whether the display adapter's card samples cube textures.
pub fn card_cube(cpu: &Cpu) -> bool {
    use super::super::ddraw::d3d::hal;
    super::caps::card(cpu)
        .is_some_and(|kind| hal::description(kind).texture & hal::TEXTURECAPS_CUBEMAP != 0)
}

/// CreateCubeTexture(this, edge, levels, usage, format, pool, out): six
/// square faces of `edge` pixels, a power of two, on a card that
/// samples cube textures. They are a cube map of DirectDraw's, which
/// the HAL hands the card as one texture.
pub fn create_cube_texture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, edge, levels, usage, format, pool, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let device = hr!(device_of(cpu, this));
    if !com::write_out(cpu, out, 0) {
        return Some(D3DERR_INVALIDCALL);
    }
    if !card_cube(cpu) || !edge.is_power_of_two() || edge > 4096 {
        return Some(D3DERR_INVALIDCALL);
    }
    let role = Role::Cube(level_count(edge, edge, levels));
    let size = (edge, edge);
    let id = hr!(make_texture(cpu, device, role, size, usage, format, pool));
    let iface = super::iface(cpu, id);
    com::write_out(cpu, out, iface);
    Some(D3D_OK)
}

/// A buffer of `size` bytes.
#[allow(clippy::too_many_arguments)]
fn create_buffer(
    cpu: &mut Cpu,
    this: u32,
    size: u32,
    usage: u32,
    format: u32,
    pool: u32,
    out: u32,
    index: bool,
) -> u32 {
    let device = match device_of(cpu, this) {
        Ok(d) => d,
        Err(e) => return e,
    };
    if !com::write_out(cpu, out, 0) || pool > POOL_SCRATCH {
        return D3DERR_INVALIDCALL;
    }
    if size == 0 || size > 0x400_0000 {
        return D3DERR_INVALIDCALL;
    }
    if index && format != FMT_INDEX16 && format != FMT_INDEX32 {
        return D3DERR_INVALIDCALL;
    }
    let Some(memory) = crate::win32::kernel32::alloc_pages(cpu, size) else {
        return D3DERR_OUTOFVIDEOMEMORY;
    };
    let b = Buffer {
        index,
        memory,
        size,
        usage,
        pool,
        format,
        locks: 0,
        ..Buffer::default()
    };
    let o = Object {
        device,
        buffer: Some(b),
        ..Object::default()
    };
    let vtable = if index {
        V_INDEXBUFFER8
    } else {
        V_VERTEXBUFFER8
    };
    let id = add(cpu, o, vtable, 1);
    if id == 0 {
        crate::win32::kernel32::free_pages(cpu, memory);
        return com::E_OUTOFMEMORY;
    }
    let iface = super::iface(cpu, id);
    com::write_out(cpu, out, iface);
    D3D_OK
}

/// CreateVertexBuffer(this, length, usage, fvf, pool, out).
pub fn create_vertex_buffer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, size, usage, fvf, pool, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    Some(create_buffer(cpu, this, size, usage, fvf, pool, out, false))
}

/// CreateIndexBuffer(this, length, usage, format, pool, out).
pub fn create_index_buffer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, size, usage, format, pool, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    Some(create_buffer(
        cpu, this, size, usage, format, pool, out, true,
    ))
}

/// A standalone surface of `role`, given at `out`.
#[allow(clippy::too_many_arguments)]
pub fn create_surface(
    cpu: &mut Cpu,
    this: u32,
    role: Role,
    w: u32,
    h: u32,
    format: u32,
    usage: u32,
    pool: u32,
    out: u32,
) -> u32 {
    let device = match device_of(cpu, this) {
        Ok(d) => d,
        Err(e) => return e,
    };
    if !com::write_out(cpu, out, 0) || w == 0 || h == 0 || w > 4096 || h > 4096 {
        return D3DERR_INVALIDCALL;
    }
    if !whole_blocks(format, w, h) {
        return D3DERR_INVALIDCALL;
    }
    let (ids, root) = match make_dd(cpu, device, role, (w, h), format, pool) {
        Ok(r) => r,
        Err(e) => return e,
    };
    let id = new_surface(cpu, device, ids[0], root, format, usage, pool, false);
    if id == 0 {
        return com::E_OUTOFMEMORY;
    }
    let iface = super::iface(cpu, id);
    com::write_out(cpu, out, iface);
    D3D_OK
}

/// Whether `format` can be a render target or a full-screen back
/// buffer on the display adapter's card. A Voodoo draws only into 565:
/// Windows 98 SE's D3D8.DLL on a Voodoo3 refuses the 32-bit formats as
/// render targets in CheckDeviceFormat, CreateRenderTarget and
/// CreateTexture, and a 32-bit mode in CheckDeviceType and CreateDevice
/// (`fixtures/probe-d3d8-rt-texture`). A ToadForce draws into 565 and
/// the 32-bit formats (docs/toadforce.md, "Render target formats"), and
/// so does a machine with no card for Direct3D, which has no device.
pub fn target_format(cpu: &Cpu, format: u32) -> bool {
    use super::super::ddraw::d3d::hal;
    match super::caps::card(cpu) {
        Some(hal::Kind::Voodoo) => format == FMT_R5G6B5,
        _ => window_format(format),
    }
}

/// Whether the device `device` renders into `format`: a format the card
/// renders into (`target_format`), and on a windowed device also the
/// formats a windowed back buffer takes (`window_format`), as such a
/// device renders on a Voodoo through 16-bit shadows. The probe made
/// only full-screen devices; a windowed one keeps main's render
/// targets until one is probed (#4847).
fn device_target(cpu: &mut Cpu, device: u32, format: u32) -> bool {
    let windowed = super::state(cpu)
        .object(device)
        .and_then(|o| o.dev.as_ref())
        .is_some_and(|d| d.params.get(super::device::PP_WINDOWED).is_some_and(|&w| w != 0));
    target_format(cpu, format) || (windowed && window_format(format))
}

/// Whether `format` can be a windowed device's back buffer: 565 and the
/// 32-bit formats on every card, those on a Voodoo through 16-bit
/// shadows. A real Voodoo3's windowed CheckDeviceType with a 565
/// adapter format takes only 565 (#4850); its windowed CreateDevice
/// wasn't probed (#4847).
pub fn window_format(format: u32) -> bool {
    matches!(format, FMT_R5G6B5 | FMT_X8R8G8B8 | FMT_A8R8G8B8)
}

/// CreateRenderTarget(this, width, height, format, multisample,
/// lockable, out).
pub fn create_render_target(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, w, h, format, ms, _, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let device = match device_of(cpu, this) {
        Ok(device) => device,
        Err(e) => return Some(e),
    };
    if !device_target(cpu, device, format) || ms > 1 {
        com::write_out(cpu, out, 0);
        return Some(D3DERR_INVALIDCALL);
    }
    let hr = create_surface(
        cpu,
        this,
        Role::Target,
        w,
        h,
        format,
        USAGE_RENDERTARGET,
        POOL_DEFAULT,
        out,
    );
    Some(hr)
}

/// CreateDepthStencilSurface(this, width, height, format, multisample,
/// out): of the formats the card has (`card_depth`).
pub fn create_depth_stencil(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, w, h, format, ms, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    if !card_depth(cpu, format) || ms > 1 {
        com::write_out(cpu, out, 0);
        return Some(D3DERR_INVALIDCALL);
    }
    let hr = create_surface(
        cpu,
        this,
        Role::Depth,
        w,
        h,
        format,
        USAGE_DEPTHSTENCIL,
        POOL_DEFAULT,
        out,
    );
    Some(hr)
}

/// CreateImageSurface(this, width, height, format, out): in system
/// memory.
pub fn create_image_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, w, h, format, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    if is_depth(format) {
        com::write_out(cpu, out, 0);
        return Some(D3DERR_INVALIDCALL);
    }
    let hr = create_surface(cpu, this, Role::Image, w, h, format, 0, POOL_SYSTEMMEM, out);
    Some(hr)
}

// IDirect3DResource8.

/// The object `this` is, with an error if it is none.
fn this_of(cpu: &mut Cpu, this: u32) -> Result<u32, u32> {
    of(cpu, this).map(|(_, id)| id).ok_or(D3DERR_INVALIDCALL)
}

/// GetDevice(this, out).
pub fn get_device(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_of(cpu, this));
    let device = state(cpu).object(id).map_or(0, |o| o.device);
    if !super::give(cpu, device, out) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

/// SetPrivateData(this, guid, data, size, flags): with D3DSPD_IUNKNOWN
/// the data is an interface, which it holds a reference on.
pub fn set_private_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, guid, data, size, flags] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_of(cpu, this));
    let Some(g) = Guid::read(cpu, guid) else {
        return Some(D3DERR_INVALIDCALL);
    };
    if flags & D3DSPD_IUNKNOWN != 0 && size != 4 {
        return Some(D3DERR_INVALIDCALL);
    }
    // An IUnknown's data is the interface pointer itself.
    let bytes = if flags & D3DSPD_IUNKNOWN != 0 {
        data.to_le_bytes().to_vec()
    } else {
        if size > 0x10_0000 || size > 0 && !cpu.bus.guest_probe(data, size as usize, false) {
            return Some(D3DERR_INVALIDCALL);
        }
        let mut bytes = vec![0; size as usize];
        cpu.bus.guest_read_bytes(data, &mut bytes);
        bytes
    };
    free(cpu, id, &g.0);
    let p = Private {
        guid: g.0,
        flags,
        data: bytes,
    };
    if let Some(iface) = held_pointer(&p) {
        reference(cpu, iface, true);
    }
    if let Some(o) = object(cpu, id) {
        o.private.push(p);
    }
    Some(D3D_OK)
}

/// Take the data `guid` off the object `id`: whether it had it.
fn free(cpu: &mut Cpu, id: u32, guid: &[u8; 16]) -> bool {
    let Some(o) = object(cpu, id) else {
        return false;
    };
    let Some(i) = o.private.iter().position(|p| p.guid == *guid) else {
        return false;
    };
    let p = o.private.remove(i);
    release_private(cpu, &[p]);
    true
}

/// GetPrivateData(this, guid, data, size): the size it needs when
/// `data` is NULL or too small.
pub fn get_private_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, guid, data, size_at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_of(cpu, this));
    let Some(g) = Guid::read(cpu, guid) else {
        return Some(D3DERR_INVALIDCALL);
    };
    if !cpu.bus.guest_probe(size_at, 4, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    let Some(p) = state(cpu)
        .object(id)
        .and_then(|o| o.private.iter().find(|p| p.guid == g.0).cloned())
    else {
        return Some(D3DERR_NOTFOUND);
    };
    let room = cpu.bus.guest_read_32(size_at);
    cpu.bus.guest_write_32(size_at, p.data.len() as u32);
    if data == 0 {
        return Some(D3D_OK);
    }
    if (room as usize) < p.data.len() {
        return Some(super::D3DERR_MOREDATA);
    }
    if !cpu.bus.guest_probe(data, p.data.len(), true) {
        return Some(D3DERR_INVALIDCALL);
    }
    cpu.bus.guest_write_bytes(data, &p.data);
    // The interface given back has a reference of the caller's.
    if let Some(iface) = held_pointer(&p) {
        reference(cpu, iface, true);
    }
    Some(D3D_OK)
}

/// FreePrivateData(this, guid).
pub fn free_private_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, guid] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_of(cpu, this));
    let Some(g) = Guid::read(cpu, guid) else {
        return Some(D3DERR_INVALIDCALL);
    };
    Some(if free(cpu, id, &g.0) {
        D3D_OK
    } else {
        D3DERR_NOTFOUND
    })
}

/// SetPriority(this, priority): the one before.
pub fn set_priority(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(id) = this_of(cpu, args[0]) else {
        return Some(0);
    };
    let o = object(cpu, id)?;
    Some(std::mem::replace(&mut o.priority, args[1]))
}

/// GetPriority(this).
pub fn get_priority(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(id) = this_of(cpu, args[0]) else {
        return Some(0);
    };
    Some(state(cpu).object(id).map_or(0, |o| o.priority))
}

/// PreLoad(this): textures go to the card when they are drawn with.
pub fn preload(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// GetType(this): its D3DRESOURCETYPE.
pub fn get_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((vtable, _)) = of(cpu, args[0]) else {
        return Some(0);
    };
    Some(match vtable {
        V_SURFACE8 => RTYPE_SURFACE,
        V_TEXTURE8 => RTYPE_TEXTURE,
        V_CUBETEXTURE8 => RTYPE_CUBETEXTURE,
        V_VERTEXBUFFER8 => RTYPE_VERTEXBUFFER,
        V_INDEXBUFFER8 => RTYPE_INDEXBUFFER,
        _ => 0,
    })
}

// IDirect3DSurface8.

/// The surface `this` is: its id and what it has.
pub fn surface_of(cpu: &mut Cpu, this: u32) -> Result<(u32, Surface), u32> {
    let id = this_of(cpu, this)?;
    let s = state(cpu)
        .object(id)
        .and_then(|o| o.surface.clone())
        .ok_or(D3DERR_INVALIDCALL)?;
    Ok((id, s))
}

/// GetContainer(this, iid, out): a level's texture, or the device for
/// the others.
pub fn get_container(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, iid, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, _) = hr!(surface_of(cpu, this));
    let Some(g) = Guid::read(cpu, iid) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let o = state(cpu).object(id).cloned().unwrap_or_default();
    let container = if o.container != 0 {
        o.container
    } else {
        o.device
    };
    Some(super::query(cpu, container, &g, out))
}

/// Write D3DSURFACE_DESC at `at` for the surface `id`: Direct3D 9's,
/// which has MultiSampleQuality where Direct3D 8's has Size, for one of
/// Direct3D 9's.
fn write_surface_desc(cpu: &mut Cpu, at: u32, id: u32, s: &Surface) -> bool {
    if !cpu.bus.guest_probe(at, 32, true) {
        return false;
    }
    let nine = state(cpu).object(id).is_some_and(|o| *o.nine);
    let size = ddraw::state(cpu).surface(s.dd).map_or(0, |d| d.size());
    let words = if nine {
        [
            s.format,
            RTYPE_SURFACE,
            s.usage,
            s.pool,
            s.multisample,
            0,
            s.width,
            s.height,
        ]
    } else {
        [
            s.format,
            RTYPE_SURFACE,
            s.usage,
            s.pool,
            size,
            s.multisample,
            s.width,
            s.height,
        ]
    };
    for (i, w) in words.iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *w);
    }
    true
}

/// GetDesc(this, desc).
pub fn surface_get_desc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, s) = hr!(surface_of(cpu, this));
    if !write_surface_desc(cpu, at, id, &s) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

/// Lock the surface `id`: D3DLOCKED_RECT's pitch and bits at `at`, for
/// the rectangle at `rect` or all of it.
fn lock_surface(cpu: &mut Cpu, id: u32, at: u32, rect: u32) -> u32 {
    let Some(s) = state(cpu).object(id).and_then(|o| o.surface.clone()) else {
        return D3DERR_INVALIDCALL;
    };
    if s.locked || !s.lockable || !cpu.bus.guest_probe(at, 8, true) {
        return D3DERR_INVALIDCALL;
    }
    let Some(dd) = ddraw::state(cpu).surface(s.dd).cloned() else {
        return D3DERR_INVALIDCALL;
    };
    let (mut x, mut y) = (0, 0);
    if rect != 0 {
        if !cpu.bus.guest_probe(rect, 16, false) {
            return D3DERR_INVALIDCALL;
        }
        let r: [i32; 4] =
            std::array::from_fn(|i| cpu.bus.guest_read_32(rect + 4 * i as u32) as i32);
        let (w, h) = (dd.width as i32, dd.height as i32);
        if r[0] < 0 || r[1] < 0 || r[0] >= r[2] || r[1] >= r[3] || r[2] > w || r[3] > h {
            return D3DERR_INVALIDCALL;
        }
        // A compressed surface of D3DPOOL_DEFAULT locks whole blocks
        // only: a rectangle starts on a block and ends on one or at the
        // edge. In the other pools Direct3D 8 takes any rectangle and
        // gives the block it starts in (Wine's d3d8 test_surface_blocks).
        let ends = |end: i32, edge: i32| end % 4 == 0 || end == edge;
        if s.pool == POOL_DEFAULT
            && dd_surface::dxt_format(&dd.format).is_some()
            && (r[0] % 4 != 0 || r[1] % 4 != 0 || !ends(r[2], w) || !ends(r[3], h))
        {
            return D3DERR_INVALIDCALL;
        }
        (x, y) = (r[0] as u32, r[1] as u32);
    }
    // What the card drew into a 32-bit target's shadow is there.
    ddraw::d3d::shadow::expose(cpu, s.dd);
    // A lock doesn't fail for a lost device's surface, whose pixels mean
    // nothing (Microsoft's Direct3D 9 documentation, "Lost Devices",
    // "Locking Operations").
    let dd = if dd_surface::lost(cpu, s.dd) {
        dd_surface::stand_in_memory(cpu, s.dd).unwrap_or(dd)
    } else {
        dd
    };
    let Some(base) = dd_surface::address(cpu, &dd) else {
        return D3DERR_INVALIDCALL;
    };
    // A compressed surface is its blocks, row after row of them: the
    // pitch is a row's bytes, and a rectangle starts at a block.
    let (pitch, bits) = match dd_surface::dxt_format(&dd.format) {
        Some(f) => {
            let (pitch, block) = (f.row_bytes(dd.width) as u32, f.block_bytes() as u32);
            (pitch, base + y / 4 * pitch + x / 4 * block)
        }
        None => (dd.pitch, base + y * dd.pitch + x * dd.bytes_per_pixel()),
    };
    cpu.bus.guest_write_32(at, pitch);
    cpu.bus.guest_write_32(at + 4, bits);
    if let Some(s) = object(cpu, id).and_then(|o| o.surface.as_mut()) {
        s.locked = true;
    }
    D3D_OK
}

/// Unlock the surface `id`: its pixels changed, and its texture's.
fn unlock_surface(cpu: &mut Cpu, id: u32) -> u32 {
    let Some(o) = state(cpu).object(id).cloned() else {
        return D3DERR_INVALIDCALL;
    };
    let Some(s) = o.surface else {
        return D3DERR_INVALIDCALL;
    };
    if !s.locked {
        return D3DERR_INVALIDCALL;
    }
    if let Some(s) = object(cpu, id).and_then(|o| o.surface.as_mut()) {
        s.locked = false;
    }
    dd_surface::changed(cpu, s.dd);
    if let Some(t) = state(cpu)
        .object(o.container)
        .and_then(|c| c.texture.clone())
    {
        dd_surface::changed(cpu, t.dd);
    }
    D3D_OK
}

/// LockRect(this, locked, rect, flags).
pub fn surface_lock_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at, rect, _] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, _) = hr!(surface_of(cpu, this));
    Some(lock_surface(cpu, id, at, rect))
}

/// UnlockRect(this).
pub fn surface_unlock_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _) = hr!(surface_of(cpu, args[0]));
    Some(unlock_surface(cpu, id))
}

// IDirect3DBaseTexture8 and IDirect3DTexture8.

/// The texture `this` is: its id and what it has.
pub fn texture_of(cpu: &mut Cpu, this: u32) -> Result<(u32, Texture), u32> {
    let id = this_of(cpu, this)?;
    let t = state(cpu)
        .object(id)
        .and_then(|o| o.texture.clone())
        .ok_or(D3DERR_INVALIDCALL)?;
    Ok((id, t))
}

/// SetLOD(this, lod): the one before. Only managed textures have one.
pub fn set_lod(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok((id, t)) = texture_of(cpu, args[0]) else {
        return Some(0);
    };
    if t.pool != POOL_MANAGED {
        return Some(0);
    }
    let lod = args[1].min(t.level_count().saturating_sub(1) as u32);
    let t = object(cpu, id)?.texture.as_mut()?;
    Some(std::mem::replace(&mut t.lod, lod))
}

/// GetLOD(this).
pub fn get_lod(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(texture_of(cpu, args[0]).map_or(0, |(_, t)| t.lod))
}

/// GetLevelCount(this).
pub fn get_level_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(texture_of(cpu, args[0]).map_or(0, |(_, t)| t.level_count() as u32))
}

/// The level `level` of the texture `this`: of its first face, for a
/// cube texture.
fn level_of(cpu: &mut Cpu, this: u32, level: u32) -> Result<u32, u32> {
    face_level_of(cpu, this, 0, level)
}

/// The level `level` of the face `face` of the texture `this`.
fn face_level_of(cpu: &mut Cpu, this: u32, face: u32, level: u32) -> Result<u32, u32> {
    let (_, t) = texture_of(cpu, this)?;
    t.level(face, level).ok_or(D3DERR_INVALIDCALL)
}

/// GetLevelDesc(this, level, desc): a cube texture's faces all have
/// the description of the first.
pub fn get_level_desc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, level, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(level_of(cpu, this, level));
    let Some(s) = state(cpu).object(id).and_then(|o| o.surface.clone()) else {
        return Some(D3DERR_INVALIDCALL);
    };
    if !write_surface_desc(cpu, at, id, &s) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

/// GetSurfaceLevel(this, level, out).
pub fn get_surface_level(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, level, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(level_of(cpu, this, level));
    if !super::give(cpu, id, out) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

/// LockRect(this, level, locked, rect, flags).
pub fn texture_lock_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, level, at, rect, _] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(level_of(cpu, this, level));
    Some(lock_surface(cpu, id, at, rect))
}

/// UnlockRect(this, level).
pub fn texture_unlock_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(level_of(cpu, args[0], args[1]));
    Some(unlock_surface(cpu, id))
}

// IDirect3DCubeTexture8.

/// GetCubeMapSurface(this, face, level, out).
pub fn get_cube_map_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, face, level, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(face_level_of(cpu, this, face, level));
    if !super::give(cpu, id, out) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

/// LockRect(this, face, level, locked, rect, flags) of a cube texture.
pub fn cube_lock_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, face, level, at, rect, _] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(face_level_of(cpu, this, face, level));
    Some(lock_surface(cpu, id, at, rect))
}

/// UnlockRect(this, face, level) of a cube texture.
pub fn cube_unlock_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(face_level_of(cpu, args[0], args[1], args[2]));
    Some(unlock_surface(cpu, id))
}

/// AddDirtyRect(this, rect), and (this, face, rect) of a cube texture:
/// the whole texture is copied again when it changed.
pub fn add_dirty_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, t) = hr!(texture_of(cpu, args[0]));
    dd_surface::changed(cpu, t.dd);
    Some(D3D_OK)
}

// Vertex and index buffers.

const D3DLOCK_DISCARD: u32 = 0x2000;

/// The buffer `this` is: its id and what it has.
pub fn buffer_of(cpu: &mut Cpu, this: u32) -> Result<(u32, Buffer), u32> {
    let id = this_of(cpu, this)?;
    let b = state(cpu)
        .object(id)
        .and_then(|o| o.buffer.clone())
        .ok_or(D3DERR_INVALIDCALL)?;
    Ok((id, b))
}

/// Lock(this, offset, size, out, flags): any number of times, with any
/// flags. D3DLOCK_DISCARD drops the positions ProcessVertices kept
/// (`Buffer::clipped`), as the program fills the buffer anew.
pub fn buffer_lock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, offset, _, out, flags] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, b) = hr!(buffer_of(cpu, this));
    if offset > b.size || !com::write_out(cpu, out, b.memory + offset) {
        return Some(D3DERR_INVALIDCALL);
    }
    if let Some(b) = object(cpu, id).and_then(|o| o.buffer.as_mut()) {
        b.locks += 1;
        if flags & D3DLOCK_DISCARD != 0 && !b.clipped.0.is_empty() {
            b.clipped.0 = Default::default();
        }
    }
    Some(D3D_OK)
}

/// Unlock(this).
pub fn buffer_unlock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, _) = hr!(buffer_of(cpu, args[0]));
    if let Some(b) = object(cpu, id).and_then(|o| o.buffer.as_mut()) {
        b.locks = b.locks.saturating_sub(1);
    }
    Some(D3D_OK)
}

/// GetDesc(this, desc) of a vertex buffer: D3DVERTEXBUFFER_DESC.
pub fn vertex_buffer_get_desc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, b) = hr!(buffer_of(cpu, this));
    if !cpu.bus.guest_probe(at, 24, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    let words = [
        FMT_VERTEXDATA,
        RTYPE_VERTEXBUFFER,
        b.usage,
        b.pool,
        b.size,
        b.format,
    ];
    for (i, w) in words.iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *w);
    }
    Some(D3D_OK)
}

/// GetDesc(this, desc) of an index buffer: D3DINDEXBUFFER_DESC.
pub fn index_buffer_get_desc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, b) = hr!(buffer_of(cpu, this));
    if !cpu.bus.guest_probe(at, 20, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    let words = [b.format, RTYPE_INDEXBUFFER, b.usage, b.pool, b.size];
    for (i, w) in words.iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *w);
    }
    Some(D3D_OK)
}
