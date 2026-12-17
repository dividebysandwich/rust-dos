//! Surfaces: IDirectDrawSurface to IDirectDrawSurface7. A surface is a
//! rectangle of pixels in video memory or in the process's memory, with
//! its pixel format, color keys, palette and clipper, and the surfaces
//! attached to it.
//!
//! A complex surface is made at once with surfaces of its own: a flip
//! chain (the front buffer and its back buffers) or a mipmap's levels.
//! The surfaces after the first, its root, have no references until the
//! program asks for them, and their counts don't make them go: they go
//! with the root. Flip swaps the pixels of the chain's surfaces around,
//! and shows the front buffer's; a primary surface whose back buffers
//! are in system memory, which the display can't show, takes a copy of
//! the back buffer's pixels instead.
//!
//! The primary surface is the picture on the screen, at the start of
//! video memory: the desktop in a window, the mode's picture in full
//! screen. Lock gives the program its pixels in its view of video memory
//! (`display.rs`), or a system memory surface's in its own pages; GetDC
//! gives it a GDI memory DC with a DIB section at those pixels.
//!
//! The 3dfx device's primary surface, back buffer and Z buffer are the
//! add-on card's buffers (`voodoo.rs`); its other surfaces are in system
//! memory.

use super::com::{self, CLASS_E_NOAGGREGATION, Guid};
use super::{
    DD_OK, DDERR_CANNOTATTACHSURFACE, DDERR_CANNOTDETACHSURFACE, DDERR_CANTCREATEDC,
    DDERR_CANTDUPLICATE, DDERR_DCALREADYCREATED, DDERR_INVALIDCAPS, DDERR_INVALIDOBJECT,
    DDERR_INVALIDPARAMS, DDERR_INVALIDPIXELFORMAT, DDERR_INVALIDRECT, DDERR_INVALIDSURFACETYPE,
    DDERR_MOREDATA, DDERR_NOCLIPPERATTACHED, DDERR_NOCOLORKEY, DDERR_NOCOOPERATIVELEVELSET,
    DDERR_NODC, DDERR_NOEXCLUSIVEMODE, DDERR_NOOVERLAYHW, DDERR_NOPALETTEATTACHED,
    DDERR_NOTAOVERLAYSURFACE, DDERR_NOTEXTUREHW, DDERR_NOTFLIPPABLE, DDERR_NOTFOUND,
    DDERR_NOTLOCKED, DDERR_OUTOFVIDEOMEMORY, DDERR_PRIMARYSURFACEALREADYEXISTS,
    DDERR_SURFACEALREADYATTACHED, DDERR_SURFACEBUSY, DDERR_SURFACELOST, DDERR_SURFACENOTATTACHED,
    DDERR_WRONGMODE, Format, Object, V_SURFACE1, V_SURFACE4, V_SURFACE7, display, palette, state,
    voodoo,
};
use crate::cpu::Cpu;
use crate::video::dxt;
use crate::win32::TRAP;
use crate::win32::gdi32;
use crate::win32::memory::Memory;
use crate::win32::screen;
use crate::win32::stubs::{self, Fixup};

// DDSURFACEDESC's flags.
pub const DDSD_CAPS: u32 = 0x1;
pub const DDSD_HEIGHT: u32 = 0x2;
pub const DDSD_WIDTH: u32 = 0x4;
pub const DDSD_PITCH: u32 = 0x8;
pub const DDSD_BACKBUFFERCOUNT: u32 = 0x20;
pub const DDSD_ZBUFFERBITDEPTH: u32 = 0x40;
pub const DDSD_LPSURFACE: u32 = 0x800;
pub const DDSD_PIXELFORMAT: u32 = 0x1000;
pub const DDSD_CKDESTOVERLAY: u32 = 0x2000;
pub const DDSD_MIPMAPCOUNT: u32 = 0x2_0000;
pub const DDSD_REFRESHRATE: u32 = 0x4_0000;
pub const DDSD_LINEARSIZE: u32 = 0x8_0000;

// DDSCAPS' flags.
pub const DDSCAPS_BACKBUFFER: u32 = 0x4;
pub const DDSCAPS_COMPLEX: u32 = 0x8;
pub const DDSCAPS_FLIP: u32 = 0x10;
pub const DDSCAPS_FRONTBUFFER: u32 = 0x20;
pub const DDSCAPS_OFFSCREENPLAIN: u32 = 0x40;
pub const DDSCAPS_OVERLAY: u32 = 0x80;
pub const DDSCAPS_PALETTE: u32 = 0x100;
pub const DDSCAPS_PRIMARYSURFACE: u32 = 0x200;
pub const DDSCAPS_SYSTEMMEMORY: u32 = 0x800;
pub const DDSCAPS_TEXTURE: u32 = 0x1000;
pub const DDSCAPS_3DDEVICE: u32 = 0x2000;
pub const DDSCAPS_VIDEOMEMORY: u32 = 0x4000;
pub const DDSCAPS_VISIBLE: u32 = 0x8000;
pub const DDSCAPS_ZBUFFER: u32 = 0x2_0000;
pub const DDSCAPS_MIPMAP: u32 = 0x40_0000;
pub const DDSCAPS_LOCALVIDMEM: u32 = 0x1000_0000;
const DDSCAPS2_TEXTUREMANAGE: u32 = 0x10;
pub const DDSCAPS2_CUBEMAP: u32 = 0x200;
/// DDSCAPS2_CUBEMAP_POSITIVEX to NEGATIVEZ: the six faces, a bit each
/// from POSITIVEX (0x400) up, in the order +x, -x, +y, -y, +z, -z.
pub const DDSCAPS2_CUBEMAP_ALLFACES: u32 = 0xFC00;
pub const DDSCAPS2_CUBEMAP_POSITIVEX: u32 = 0x400;
pub const DDSCAPS2_MIPMAPSUBLEVEL: u32 = 0x1_0000;
const DDSCAPS2_D3DTEXTUREMANAGE: u32 = 0x2_0000;
const DDSCAPS2_VOLUME: u32 = 0x20_0000;

// DDPIXELFORMAT's flags.
pub const DDPF_ALPHAPIXELS: u32 = 0x1;
pub const DDPF_FOURCC: u32 = 0x4;
pub const DDPF_PALETTEINDEXED8: u32 = 0x20;
pub const DDPF_RGB: u32 = 0x40;
pub const DDPF_ZBUFFER: u32 = 0x400;
pub const DDPF_STENCILBUFFER: u32 = 0x4000;

// The color keys' flags.
pub const DDCKEY_COLORSPACE: u32 = 0x1;
pub const DDCKEY_DESTBLT: u32 = 0x2;
pub const DDCKEY_DESTOVERLAY: u32 = 0x4;
pub const DDCKEY_SRCBLT: u32 = 0x8;
pub const DDCKEY_SRCOVERLAY: u32 = 0x10;

/// The color keys, by their places in DDSURFACEDESC.
pub const KEY_DEST_OVERLAY: usize = 0;
pub const KEY_DEST_BLT: usize = 1;
pub const KEY_SRC_OVERLAY: usize = 2;
pub const KEY_SRC_BLT: usize = 3;

/// Where a surface's pixels are.
pub const MEM_NONE: u32 = 0;
pub const MEM_SYSTEM: u32 = 1;
pub const MEM_VIDEO: u32 = 2;
/// A buffer of the 3dfx device's card (`voodoo.rs`): `bits` is which.
pub const MEM_CARD: u32 = 3;

/// How much larger than its pixels a surface's block of the process heap
/// is, and where in it the pixels start: every address and block
/// measured on Windows 98 SE fits a block of the pixels' size and 8
/// bytes with the pixels at `(block + 8) & !7`. How Windows works them
/// out isn't known.
const HEAP_EXTRA: u32 = 8;

/// A DDSURFACEDESC or DDSURFACEDESC2, as its fields are.
#[derive(Clone, Debug, Default)]
pub struct Desc {
    pub flags: u32,
    pub height: u32,
    pub width: u32,
    /// The pitch, or the linear size.
    pub pitch: u32,
    pub backbuffers: u32,
    /// The mipmap count, the refresh rate or DDSURFACEDESC's Z buffer
    /// depth: they share their place.
    pub mipmaps: u32,
    pub refresh: u32,
    pub surface: u32,
    /// The keys, low and high, at their places (`KEY_`).
    pub keys: [(u32, u32); 4],
    pub format: Format,
    pub caps: [u32; 4],
}

impl Desc {
    pub fn read(cpu: &mut Cpu, at: u32, size: u32) -> Desc {
        let r = |cpu: &mut Cpu, offset: u32| cpu.bus.guest_read_32(at + offset);
        let mut keys = [(0, 0); 4];
        for (i, key) in keys.iter_mut().enumerate() {
            let offset = 0x28 + 8 * i as u32;
            *key = (r(cpu, offset), r(cpu, offset + 4));
        }
        let mut caps = [r(cpu, 0x68), 0, 0, 0];
        if size >= 124 {
            for (i, c) in caps.iter_mut().enumerate().skip(1) {
                *c = r(cpu, 0x68 + 4 * i as u32);
            }
        }
        Desc {
            flags: r(cpu, 0x04),
            height: r(cpu, 0x08),
            width: r(cpu, 0x0C),
            pitch: r(cpu, 0x10),
            backbuffers: r(cpu, 0x14),
            mipmaps: r(cpu, 0x18),
            refresh: r(cpu, 0x18),
            surface: r(cpu, 0x24),
            keys,
            format: read_format(cpu, at + 0x48),
            caps,
        }
    }

    /// Write it at `at`, `size` bytes of it, the rest zeroed.
    pub fn write(&self, cpu: &mut Cpu, at: u32, size: u32) {
        cpu.bus.guest_fill(at, size as usize, 0);
        let w = |cpu: &mut Cpu, offset: u32, value: u32| cpu.bus.guest_write_32(at + offset, value);
        w(cpu, 0x00, size);
        w(cpu, 0x04, self.flags);
        w(cpu, 0x08, self.height);
        w(cpu, 0x0C, self.width);
        w(cpu, 0x10, self.pitch);
        w(cpu, 0x14, self.backbuffers);
        w(cpu, 0x18, self.mipmaps | self.refresh);
        w(cpu, 0x24, self.surface);
        for (i, key) in self.keys.iter().enumerate() {
            let offset = 0x28 + 8 * i as u32;
            w(cpu, offset, key.0);
            w(cpu, offset + 4, key.1);
        }
        write_format(cpu, at + 0x48, &self.format);
        let caps = if size >= 124 { 4 } else { 1 };
        for (i, c) in self.caps.iter().take(caps).enumerate() {
            w(cpu, 0x68 + 4 * i as u32, *c);
        }
    }
}

pub fn read_format(cpu: &mut Cpu, at: u32) -> Format {
    let r = |cpu: &mut Cpu, offset: u32| cpu.bus.guest_read_32(at + offset);
    Format {
        flags: r(cpu, 4),
        fourcc: r(cpu, 8),
        bits: r(cpu, 12),
        r: r(cpu, 16),
        g: r(cpu, 20),
        b: r(cpu, 24),
        a: r(cpu, 28),
    }
}

pub fn write_format(cpu: &mut Cpu, at: u32, f: &Format) {
    for (i, v) in [32, f.flags, f.fourcc, f.bits, f.r, f.g, f.b, f.a]
        .into_iter()
        .enumerate()
    {
        cpu.bus.guest_write_32(at + 4 * i as u32, v);
    }
}

/// The format of a depth of the display's.
pub fn rgb_format(bpp: u32) -> Format {
    match bpp {
        8 => Format {
            flags: DDPF_PALETTEINDEXED8 | DDPF_RGB,
            bits: 8,
            ..Format::default()
        },
        16 => Format {
            flags: DDPF_RGB,
            bits: 16,
            r: 0xF800,
            g: 0x07E0,
            b: 0x001F,
            ..Format::default()
        },
        _ => Format {
            flags: DDPF_RGB,
            bits: bpp,
            r: 0xFF_0000,
            g: 0x00_FF00,
            b: 0x00_00FF,
            ..Format::default()
        },
    }
}

/// The size a DDSURFACEDESC at `at` says it has, if it is the one the
/// interface version takes: DDSURFACEDESC up to 3, DDSURFACEDESC2 from
/// 4 on.
pub fn desc_size(cpu: &mut Cpu, at: u32, version: u32) -> Result<u32, u32> {
    if at == 0 || !cpu.bus.guest_probe(at, 4, false) {
        return Err(DDERR_INVALIDPARAMS);
    }
    let size = cpu.bus.guest_read_32(at);
    let wanted = if version >= 4 { 124 } else { 108 };
    if size != wanted || !cpu.bus.guest_probe(at, size as usize, true) {
        return Err(DDERR_INVALIDPARAMS);
    }
    Ok(size)
}

/// Data SetPrivateData stored.
#[derive(Clone, Debug, Default)]
pub struct Private {
    pub tag: Vec<u8>,
    pub flags: u32,
    pub data: Vec<u8>,
    /// The surface's uniqueness value when it was stored.
    pub uniqueness: u32,
}

/// What a surface has of its own.
#[derive(Clone, Debug, Default)]
pub struct Surface {
    /// DDSCAPS2's four words.
    pub caps: [u32; 4],
    pub width: u32,
    pub height: u32,
    /// Bytes a row, or for a compressed format the size.
    pub pitch: u32,
    pub format: Format,
    /// Where its pixels are (`MEM_`): the address in the process, or the
    /// offset in video memory.
    pub memory: u32,
    pub bits: u32,
    /// Whether its pixels are DirectDraw's to free: not SetSurfaceDesc's,
    /// or a mipmap level's in its top level's block.
    pub owns_bits: bool,
    pub lost: Lost,
    pub locked: bool,
    /// GetDC's DC, its bitmap, and the bitmap it had before.
    pub dc: u32,
    pub dc_bitmap: u32,
    pub dc_old: u32,
    pub keys: [(u32, u32); 4],
    /// Which keys are set: a bit for each place.
    pub key_set: u32,
    /// The interfaces of its palette and clipper, which it holds.
    pub palette: u32,
    pub clipper: u32,
    /// The surfaces attached to it, and the interface of each that it
    /// holds, 0 for one of its complex surface.
    pub attached: Vec<(u32, u32)>,
    /// The root of the complex surface it is part of, or 0; the root
    /// has the others.
    pub root: u32,
    pub children: Vec<u32>,
    /// The version of the interfaces it was made through: 1, 4 or 7.
    pub version: u32,
    /// The front buffer's number of back buffers.
    pub backbuffers: u32,
    /// The mipmap levels from this one on.
    pub mipmaps: u32,
    pub private: Vec<Private>,
    pub uniqueness: u32,
    pub priority: u32,
    pub lod: u32,
    /// The gamma ramp IDirectDrawGammaControl set: 256 red, green and
    /// blue values, or none for the identity.
    pub gamma: Vec<u16>,
}

impl Surface {
    pub fn bytes_per_pixel(&self) -> u32 {
        self.format.bits.div_ceil(8)
    }

    pub fn compressed(&self) -> bool {
        self.format.flags & DDPF_FOURCC != 0
    }

    /// The bytes of its pixels.
    pub fn size(&self) -> u32 {
        if self.compressed() {
            self.pitch
        } else {
            self.pitch * self.height
        }
    }

    pub fn is_primary(&self) -> bool {
        self.caps[0] & DDSCAPS_PRIMARYSURFACE != 0
    }

    /// Its description, as GetSurfaceDesc gives it.
    pub fn desc(&self, size: u32) -> Desc {
        let mut flags = DDSD_CAPS | DDSD_HEIGHT | DDSD_WIDTH | DDSD_PIXELFORMAT;
        flags |= if self.compressed() {
            DDSD_LINEARSIZE
        } else {
            DDSD_PITCH
        };
        // A chain that AddAttachedSurface made has no count on Windows
        // 98 SE (`fixtures/probe-ddraw-attach-mipmap/`).
        let complex = self.caps[0] & DDSCAPS_COMPLEX != 0;
        let backbuffers = if complex || self.memory == MEM_CARD {
            self.backbuffers
        } else {
            0
        };
        if backbuffers > 0 {
            flags |= DDSD_BACKBUFFERCOUNT;
        }
        if self.caps[0] & DDSCAPS_MIPMAP != 0 {
            flags |= DDSD_MIPMAPCOUNT;
        }
        let mut zbits = 0;
        if self.format.flags & DDPF_ZBUFFER != 0 && size < 124 {
            flags |= DDSD_ZBUFFERBITDEPTH;
            zbits = self.format.bits;
        }
        for i in 0..4 {
            if self.key_set & 1 << i != 0 {
                flags |= DDSD_CKDESTOVERLAY << i;
            }
        }
        Desc {
            flags,
            height: self.height,
            width: self.width,
            pitch: self.pitch,
            backbuffers,
            mipmaps: if flags & DDSD_MIPMAPCOUNT != 0 {
                self.mipmaps
            } else {
                zbits
            },
            keys: self.keys,
            format: self.format,
            caps: self.caps,
            ..Desc::default()
        }
    }
}

/// The surface `this` is an interface of: its vtable and id.
pub fn surface_of(cpu: &mut Cpu, this: u32) -> Result<(usize, u32), u32> {
    let (vtable, id) = super::this(cpu, this).ok_or(DDERR_INVALIDOBJECT)?;
    if state(cpu).surface(id).is_none() {
        return Err(DDERR_INVALIDOBJECT);
    }
    Ok((vtable, id))
}

fn surface(cpu: &mut Cpu, id: u32) -> Option<&mut Surface> {
    state(cpu).surface_mut(id)
}

/// The surface `this` is, with an error if it is lost.
fn usable(cpu: &mut Cpu, this: u32) -> Result<(usize, u32), u32> {
    let (vtable, id) = surface_of(cpu, this)?;
    if state(cpu).surface(id).is_some_and(|s| s.lost.get()) {
        return Err(DDERR_SURFACELOST);
    }
    Ok((vtable, id))
}

/// Whether the surface `id` is a mipmap sublevel, through an
/// IDirectDrawSurface7, which has no color key or palette of its own.
fn sublevel(cpu: &mut Cpu, vtable: usize, id: u32) -> bool {
    vtable == V_SURFACE7
        && state(cpu)
            .surface(id)
            .is_some_and(|s| s.caps[1] & DDSCAPS2_MIPMAPSUBLEVEL != 0)
}

/// The surface interface vtable of the version a surface was made
/// through.
pub fn vtable_of(version: u32) -> usize {
    match version {
        4 => V_SURFACE4,
        7 => V_SURFACE7,
        _ => V_SURFACE1,
    }
}

/// A new uniqueness value.
fn next_uniqueness(cpu: &mut Cpu) -> u32 {
    let s = state(cpu);
    s.uniqueness = s.uniqueness.wrapping_add(1).max(1);
    s.uniqueness
}

/// The surface `id` changed: its uniqueness value with it.
pub fn changed(cpu: &mut Cpu, id: u32) {
    let value = next_uniqueness(cpu);
    state(cpu).surface_drawn(id, value);
}

/// Count a frame at the next retrace if the surface `id` is the primary
/// surface: the program flipped it, blitted to it, or wrote to it
/// through a lock or a device context.
pub fn shown(cpu: &mut Cpu, id: u32) {
    if state(cpu).surface(id).is_some_and(Surface::is_primary) {
        cpu.bus.vga.presented = true;
    }
}

// Pixel memory.

/// Where the program sees a surface's pixels: None if they aren't
/// there.
pub fn address(cpu: &mut Cpu, s: &Surface) -> Option<u32> {
    match s.memory {
        MEM_SYSTEM => Some(s.bits),
        MEM_VIDEO => {
            // The program reads the pixels by itself from here on.
            screen::expose(cpu);
            Some(display::view(cpu)? + s.bits)
        }
        _ => None,
    }
}

/// Where the surface `id`'s pixels are in a Banshee's or Voodoo3's
/// memory, for its 3D engine to draw into or read: the byte offset and
/// the bytes a row. None if it isn't in video memory (or is lost), or
/// the display adapter isn't one of those cards.
#[allow(dead_code)] // For Direct3D's HAL.
pub fn card_memory(cpu: &mut Cpu, id: u32) -> Option<(u32, u32)> {
    if !screen::is_card(cpu) {
        return None;
    }
    let s = state(cpu).surface(id)?;
    (s.memory == MEM_VIDEO && !s.lost.get()).then_some((s.bits, s.pitch))
}

/// Read `len` bytes of a surface's pixels from byte `offset`.
pub fn read_bytes(cpu: &mut Cpu, s: &Surface, offset: u32, data: &mut [u8]) {
    match s.memory {
        MEM_VIDEO => screen::read(cpu, s.bits + offset, data),
        MEM_CARD => voodoo::read(cpu, s, offset, data.len(), data),
        MEM_SYSTEM => cpu.bus.guest_read_bytes(s.bits + offset, data),
        _ => data.fill(0),
    }
}

/// Write bytes of a surface's pixels at byte `offset`.
pub fn write_bytes(cpu: &mut Cpu, s: &Surface, offset: u32, data: &[u8]) {
    match s.memory {
        MEM_VIDEO => screen::write(cpu, s.bits + offset, data),
        MEM_CARD => voodoo::write(cpu, s, offset, data.len(), data),
        MEM_SYSTEM => cpu.bus.guest_write_bytes(s.bits + offset, data),
        _ => {}
    }
}

/// Before `read_bytes` of `rows` rows of `len` bytes of a surface's
/// pixels, the first from byte `offset` and each of the others `step`
/// after the one before: a ToadForce reads back the rows of its host
/// renderer's copy they lie in at once (`screen::will_read`), where
/// each `read_bytes` of a row would read its row back by itself.
pub fn will_read_rows(cpu: &mut Cpu, s: &Surface, offset: u32, step: u32, rows: u32, len: usize) {
    if s.memory == MEM_VIDEO && rows > 1 {
        let span = (rows - 1) as usize * step as usize + len;
        screen::will_read(cpu, s.bits + offset, span);
    }
}

/// Read rows of `len` bytes of a surface's pixels into `data`, one after
/// another: the first from byte `offset`, each of the others a pitch
/// after the one before. Rows as long as the pitch are read at once,
/// and a card surface's frame buffer is set up once for all of them.
pub fn read_rows(cpu: &mut Cpu, s: &Surface, offset: u32, len: usize, data: &mut [u8]) {
    if len == 0 {
        return;
    }
    if len == s.pitch as usize {
        return read_bytes(cpu, s, offset, data);
    }
    if s.memory == MEM_CARD {
        return voodoo::read(cpu, s, offset, len, data);
    }
    let rows = data.len().div_ceil(len) as u32;
    will_read_rows(cpu, s, offset, s.pitch, rows, len);
    for (row, y) in data.chunks_mut(len).zip(0u32..) {
        read_bytes(cpu, s, offset + y * s.pitch, row);
    }
}

/// Write rows of `len` bytes of `data` into a surface's pixels, as
/// `read_rows` reads them.
pub fn write_rows(cpu: &mut Cpu, s: &Surface, offset: u32, len: usize, data: &[u8]) {
    if len == 0 {
        return;
    }
    if s.memory == MEM_VIDEO {
        // Rows as long as the pitch are one run.
        let runs: Vec<_> = if len == s.pitch as usize {
            vec![(offset, data.len())]
        } else {
            let rows = data.chunks(len).zip(0u32..);
            rows.map(|(row, y)| (offset + y * s.pitch, row.len()))
                .collect()
        };
        return write_runs(cpu, s, &runs, data);
    }
    if len == s.pitch as usize {
        return write_bytes(cpu, s, offset, data);
    }
    if s.memory == MEM_CARD {
        return voodoo::write(cpu, s, offset, len, data);
    }
    for (row, y) in data.chunks(len).zip(0u32..) {
        write_bytes(cpu, s, offset + y * s.pitch, row);
    }
}

/// Write runs of bytes into a surface's pixels: run `(offset, len)`
/// puts the next `len` bytes of `data` at byte `offset`. In video memory
/// they go to the display adapter together (`screen::write_runs`).
pub fn write_runs(cpu: &mut Cpu, s: &Surface, runs: &[(u32, usize)], data: &[u8]) {
    if s.memory == MEM_VIDEO {
        let runs: Vec<_> = runs.iter().map(|&(at, len)| (s.bits + at, len)).collect();
        return screen::write_runs(cpu, &runs, data);
    }
    let mut from = 0;
    for &(at, len) in runs {
        write_bytes(cpu, s, at, &data[from..from + len]);
        from += len;
    }
}

/// Whether the surface `id` is the 3dfx device's.
fn on_card(cpu: &mut Cpu, id: u32) -> bool {
    let owner = state(cpu).object(id).map_or(0, |o| o.owner);
    super::directdraw::is_card(cpu, owner)
}

/// Give the surface `id` its pixels: video memory unless it asked for
/// system memory or video memory is full and it didn't ask for that.
/// The primary surface is the picture on the screen. On the 3dfx
/// device, the card's buffer, or system memory. With `in_heap`
/// (`plain_system`), the system memory is a block of the process heap.
fn allocate(cpu: &mut Cpu, id: u32, in_heap: bool) -> Result<(), u32> {
    let Some(s) = state(cpu).surface(id).cloned() else {
        return Err(DDERR_INVALIDOBJECT);
    };
    let size = s.size();
    let card = on_card(cpu, id);
    let level = level_of_block(cpu, id, &s);
    let (memory, bits) = if card {
        match voodoo::role(s.caps[0]) {
            Some(role) => {
                if !voodoo::has_buffer(cpu, role, s.width, s.height) {
                    return Err(if role == crate::win32::glide::api::BUFFER_AUXBUFFER {
                        DDERR_OUTOFVIDEOMEMORY
                    } else {
                        DDERR_WRONGMODE
                    });
                }
                (MEM_CARD, role)
            }
            None => {
                let bits =
                    crate::win32::kernel32::alloc_pages(cpu, size).ok_or(com::E_OUTOFMEMORY)?;
                (MEM_SYSTEM, bits)
            }
        }
    } else if s.is_primary() {
        let (w, h, bpp, pitch) = display::current(cpu);
        if (w, h, bpp, pitch) != (s.width, s.height, s.format.bits, s.pitch) {
            return Err(DDERR_WRONGMODE);
        }
        (MEM_VIDEO, 0)
    } else if in_heap {
        (MEM_SYSTEM, alloc_heap(cpu, size).ok_or(com::E_OUTOFMEMORY)?)
    } else if s.caps[0] & DDSCAPS_SYSTEMMEMORY != 0 {
        let bits = crate::win32::kernel32::alloc_pages(cpu, size).ok_or(com::E_OUTOFMEMORY)?;
        (MEM_SYSTEM, bits)
    } else if let Some(bits) = level {
        (MEM_VIDEO, bits)
    } else {
        let size = chain_size(cpu, &s);
        (MEM_VIDEO, super::d3d::hal::voodoo::alloc(cpu, size)?)
    };
    if let Some(s) = surface(cpu, id) {
        s.memory = memory;
        s.bits = bits;
        s.owns_bits = level.is_none();
    }
    set_lost(cpu, id, false);
    Ok(())
}

/// A mipmap level's bytes in video memory: as many as the texture units
/// step over to the next level, which is at least 4 texels.
fn level_bytes(s: &Surface) -> u32 {
    s.size().max(4 * s.format.bits / 8)
}

/// Whether `s` is part of a mipmap whose levels share one block of video
/// memory. A mipmap that flips doesn't: Flip moves the surfaces' pixels
/// round the chain, levels too, and each needs a block it can free
/// wherever its pixels end up.
fn shares_block(s: &Surface) -> bool {
    // A cube map's surfaces each have their own block: a block is one
    // chain of levels, and a cube map has a chain for each face.
    s.caps[0] & (DDSCAPS_MIPMAP | DDSCAPS_FLIP) == DDSCAPS_MIPMAP
        && s.caps[1] & DDSCAPS2_CUBEMAP == 0
        && !s.compressed()
}

/// The bytes the surface takes in video memory: a texture's top level
/// takes its levels' too. Its levels lie one after the other in one
/// block, as a Banshee or Voodoo3 needs them with its single base
/// address, and as 3dfx's driver places them, whatever the holes in
/// video memory.
fn chain_size(cpu: &mut Cpu, s: &Surface) -> u32 {
    if !shares_block(s) {
        return s.size();
    }
    let st = &*state(cpu);
    let levels: u32 = s
        .children
        .iter()
        .filter_map(|&id| st.surface(id))
        .map(level_bytes)
        .sum();
    level_bytes(s) + levels
}

/// Where the mipmap level `id`, which is `s`, lies, when its top level's
/// block in video memory holds it.
fn level_of_block(cpu: &mut Cpu, id: u32, s: &Surface) -> Option<u32> {
    if s.root == 0 || !shares_block(s) {
        return None;
    }
    let st = &*state(cpu);
    let root = st.surface(s.root)?;
    if root.memory != MEM_VIDEO {
        return None;
    }
    let mut at = root.bits + level_bytes(root);
    for &level in &root.children {
        if level == id {
            return Some(at);
        }
        at += level_bytes(st.surface(level)?);
    }
    None
}

/// Whether `desc`, a program's, asks for a plain off-screen surface in
/// system memory and nothing more. On the one Windows 98 SE installation
/// measured, DirectDraw has those in blocks of the process's default
/// heap, at each size and depth measured (16x16 to 640x480, 8 to 32 bits
/// a pixel, 24 only in a 16-bit mode); other sizes follow them here.
/// Surfaces of other kinds, and those in system memory because video
/// memory is full, have pages of their own: what Windows does for them
/// wasn't measured.
fn plain_system(desc: &Desc, format: &Format) -> bool {
    desc.caps[0] == DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY
        && desc.caps[1] == 0
        && format.flags & DDPF_FOURCC == 0
}

/// A surface's `size` bytes of pixels in a block of the running
/// process's heap, zeroed: their address, or None when there is no
/// memory. The block has a range of the heap to itself (`Heap::adopt`),
/// which is this DirectDraw's own choice: which range of its heap Windows
/// 98 has a surface's block in wasn't measured. With a range of its own,
/// every page and address of a surface goes back when it is released, as
/// those of a surface with pages of its own do, and no page is given back
/// in a range other blocks use. The bytes after the pixels are the
/// heap's, as after any block.
fn alloc_heap(cpu: &mut Cpu, size: u32) -> Option<u32> {
    use crate::win32::heap::Heap;
    let len = size.checked_add(HEAP_EXTRA)?;
    let block = crate::win32::kernel32::alloc_pages(cpu, Heap::alone_len(len)?)?;
    if !crate::win32::with_process(cpu, |p, _| p.heap.adopt(&p.memory, block, len)) {
        crate::win32::kernel32::free_pages(cpu, block);
        return None;
    }
    Some((block + HEAP_EXTRA) & !7)
}

/// Free the pixels at `bits` that a surface has in system memory: their
/// block of the running process's heap with its range (`alloc_heap`),
/// or the pages they have. A block starts at a multiple of 64 KB and its
/// pixels `HEAP_EXTRA` bytes on; pixels with pages of their own start at
/// a multiple of 64 KB.
fn free_system(cpu: &mut Cpu, bits: u32) {
    let block = bits.wrapping_sub(HEAP_EXTRA);
    let in_heap = crate::win32::with_process(cpu, |p, _| p.heap.disown(block));
    crate::win32::kernel32::free_pages(cpu, if in_heap { block } else { bits });
}

/// Let go of the surface `id`'s pixels, unless another surface has them
/// too (DuplicateSurface's).
fn free_memory(cpu: &mut Cpu, id: u32) {
    let Some(s) = state(cpu).surface(id).cloned() else {
        return;
    };
    let shared = state(cpu)
        .ids(|o| {
            o.surface
                .as_ref()
                .is_some_and(|t| t.memory == s.memory && t.bits == s.bits)
        })
        .len()
        > 1;
    if !shared && s.owns_bits {
        match s.memory {
            MEM_SYSTEM if s.bits != 0 => free_system(cpu, s.bits),
            MEM_VIDEO => display::free(cpu, s.bits),
            _ => {}
        }
    }
    if let Some(s) = surface(cpu, id) {
        s.memory = MEM_NONE;
        s.bits = 0;
    }
}

/// The mode is about to change or go, and video memory to be the new
/// mode's: the surfaces OpenGL's driver keeps move out of it while their
/// pixels are still there (a mode set clears the new picture's part).
/// OpenGL's textures are its driver's, which keeps them through the
/// change, as a card's OpenGL driver does: the program never hears of a
/// loss, and has no way to restore them. Called before the mode is set,
/// and before `video_memory_lost`.
pub fn video_memory_to_change(cpu: &mut Cpu) {
    for id in crate::win32::opengl32::texture_surfaces(cpu) {
        to_system_memory(cpu, id);
    }
}

/// The mode changed or went: video memory is the new mode's, and the
/// surfaces that had pixels there are lost, as are the blocks Direct3D's
/// HAL took for its copies of textures.
pub fn video_memory_lost(cpu: &mut Cpu) {
    let mut changed = false;
    for id in state(cpu).ids(|o| o.surface.as_ref().is_some_and(|s| s.memory == MEM_VIDEO)) {
        if let Some(s) = surface(cpu, id) {
            s.memory = MEM_NONE;
            s.bits = 0;
        }
        changed |= mark_lost(cpu, id, true);
    }
    if changed {
        forget_is_lost(cpu);
    }
    super::d3d::hal::video_memory_lost(cpu);
}

/// Move the surface `id` from video memory to a block of system memory
/// of its own, with its pixels; Direct3D's HAL then copies it to the
/// card as it draws with it. A mipmap level in its top level's block
/// gets a block of its own too. Nothing changes for a surface elsewhere,
/// one of another process, whose memory isn't the running one's, or
/// with no room in system memory: it is then lost with the rest.
fn to_system_memory(cpu: &mut Cpu, id: u32) {
    let pid = super::current_pid(cpu);
    if state(cpu).object(id).is_none_or(|o| o.pid != pid) {
        return;
    }
    let Some(s) = state(cpu).surface(id).cloned() else {
        return;
    };
    if s.memory != MEM_VIDEO {
        return;
    }
    let size = s.size();
    let Some(bits) = crate::win32::kernel32::alloc_pages(cpu, size) else {
        return;
    };
    let mut pixels = vec![0u8; size as usize];
    read_bytes(cpu, &s, 0, &mut pixels);
    cpu.bus.guest_write_bytes(bits, &pixels);
    if let Some(s) = surface(cpu, id) {
        s.memory = MEM_SYSTEM;
        s.bits = bits;
        s.owns_bits = true;
        s.caps[0] &= !(DDSCAPS_VIDEOMEMORY | DDSCAPS_LOCALVIDMEM);
        s.caps[0] |= DDSCAPS_SYSTEMMEMORY;
    }
    changed(cpu, id);
}

/// The DirectDraw object of the surface `id` went: it has no pixels.
pub fn orphan(cpu: &mut Cpu, id: u32) {
    if state(cpu).surface(id).is_none() {
        return;
    }
    end_dc(cpu, id);
    end_lock(cpu, id);
    free_memory(cpu, id);
    if let Some(s) = surface(cpu, id) {
        s.locked = false;
    }
    set_lost(cpu, id, true);
}

/// A card surface that goes while locked lets go of Glide's lock on
/// its buffer, which would keep every card surface busy after it.
fn end_lock(cpu: &mut Cpu, id: u32) {
    let Some(s) = surface(cpu, id) else {
        return;
    };
    if s.locked && s.memory == MEM_CARD {
        s.locked = false;
        let role = s.bits;
        voodoo::unlock(cpu, role);
    }
}

/// The surface `id` goes: the rest of its complex surface with it, and
/// what it holds is let go.
pub fn destroyed(cpu: &mut Cpu, id: u32) {
    let Some(s) = state(cpu).surface(id).cloned() else {
        return;
    };
    end_dc(cpu, id);
    end_lock(cpu, id);
    super::d3d::shadow::forget(cpu, id);
    free_memory(cpu, id);
    // The front buffer of a flip chain in video memory goes: the screen
    // shows the start of video memory again, GDI's surface, as after
    // FlipToGDISurface. A flip may have left it on a back buffer's
    // memory, which no surface has now, and the next primary surface the
    // program makes is at the start.
    if s.is_primary()
        && s.caps[0] & DDSCAPS_FLIP != 0
        && s.memory == MEM_VIDEO
        && display::screen_mode(cpu).is_some()
    {
        display::show(cpu, 0);
    }
    let links = dissolve(cpu, id);
    for &(_, held) in s.attached.iter().chain(&links) {
        if held != 0 {
            super::release(cpu, held);
        }
    }
    for held in [s.palette, s.clipper] {
        if held != 0 {
            super::release(cpu, held);
        }
    }
    for p in &s.private {
        if p.flags & DDSPD_IUNKNOWNPOINTER != 0 && p.data.len() == 4 {
            let iface = u32::from_le_bytes([p.data[0], p.data[1], p.data[2], p.data[3]]);
            super::release(cpu, iface);
        }
    }
    // Others it is attached to let it go.
    for other in state(cpu).ids(|o| {
        o.surface
            .as_ref()
            .is_some_and(|t| t.attached.iter().any(|a| a.0 == id))
    }) {
        if let Some(t) = surface(cpu, other) {
            t.attached.retain(|a| a.0 != id);
        }
        recount_levels(cpu, other);
    }
    for child in s.children {
        super::destroy(cpu, child);
    }
}

// CreateSurface.

/// What a pitch the program gives has to be a multiple of.
const PITCH_ALIGN: u32 = 4;

/// What the pitch DirectDraw chooses is a multiple of: Windows 98 SE
/// rounds a surface's rows in system memory up to 8 bytes at every
/// depth, and those of an 8-bit surface in the S3 ViRGE's video memory
/// too, the only video memory surfaces the probe could make
/// (`fixtures/probe-ddraw-sysmem-pitch`). Cabela's Big Game Hunter 4
/// copies a sprite surface into a buffer whose rows it takes to be that
/// long.
const CHOSEN_PITCH_ALIGN: u32 = 8;

/// What the rows of a texture in a 3dfx card's memory are rounded up to:
/// 4, as before `CHOSEN_PITCH_ALIGN`. What 3dfx's driver gives there
/// hasn't been probed. The built-in Banshee and Voodoo3 HAL samples a
/// texture in place only when its rows have no padding (`in_place` in
/// `d3d/hal/voodoo.rs`), and 8 would pad the levels 4 texels wide at 8
/// bits and 2 wide at 16, and take them, and a mipmap's smaller levels,
/// off the card. On the 3dfx device, a texture takes `pitch * height` of
/// the card's texture memory (`voodoo::texture_memory`), which padding
/// would make fill up sooner than on main.
const THREEDFX_TEXTURE_PITCH_ALIGN: u32 = 4;

/// The most bytes of pixels a surface can have in the program's memory
/// (`SetSurfaceDesc`, and CreateSurface with `DDSD_LPSURFACE`).
const MAX_GIVEN_BITS: u64 = 0x1000_0000;

/// The pixels CreateSurface is given with `DDSD_LPSURFACE`: their
/// address and the surface's pitch (for a compressed format, its size).
/// DirectX 7 makes a system memory surface over the program's memory
/// from IDirectDraw4 on, when the program gives the pitch, or a
/// compressed surface's linear size. The checks and their errors are
/// those of Wine's `ddraw_surface_create` and `ddraw_texture_init`,
/// which its tests hold to Windows'. A complex surface fails with
/// DDERR_INVALIDCAPS: Wine's `test_user_memory` finds Windows turns
/// down a mipmap with DDSCAPS_COMPLEX, even of one level, and a cube
/// map; a flipping chain is complex too. The primary surface is the
/// screen, with no memory to give: it fails with DDERR_INVALIDPARAMS, a
/// case no program has shown.
fn given_memory(
    cpu: &mut Cpu,
    version: u32,
    desc: &Desc,
    caps: &[u32; 4],
    format: &Format,
) -> Result<(u32, u32), u32> {
    if caps[0] & DDSCAPS_SYSTEMMEMORY == 0 || caps[0] & DDSCAPS_COMPLEX != 0 {
        return Err(DDERR_INVALIDCAPS);
    }
    if version < 4 || desc.surface == 0 || caps[0] & DDSCAPS_PRIMARYSURFACE != 0 {
        return Err(DDERR_INVALIDPARAMS);
    }
    let (width, height) = (desc.width, desc.height);
    let pitch = if let Some(dxt) = dxt_format(format) {
        // dwLinearSize shares lPitch's place, and is checked only when
        // DDSD_LINEARSIZE names it. IDirectDraw4 takes DDSD_PITCH in its
        // place with any value, 0 too, as Wine's
        // `test_block_formats_creation` finds on Windows.
        let size = dxt.size(width, height) as u32;
        let sized = desc.flags & (DDSD_LINEARSIZE | DDSD_PITCH) != 0;
        let short = desc.flags & DDSD_LINEARSIZE != 0 && desc.pitch < size;
        if !sized || version != 4 && desc.flags & DDSD_PITCH != 0 || short {
            return Err(DDERR_INVALIDPARAMS);
        }
        size
    } else {
        let least = (width * format.bits).div_ceil(8);
        if desc.flags & DDSD_PITCH == 0
            || desc.pitch < least
            || !desc.pitch.is_multiple_of(PITCH_ALIGN)
        {
            return Err(DDERR_INVALIDPARAMS);
        }
        desc.pitch
    };
    // The surface's pixels are read and written where the program put
    // them, so they have to be there.
    let size = if dxt_format(format).is_some() {
        pitch as u64
    } else {
        pitch as u64 * height as u64
    };
    if size > MAX_GIVEN_BITS || !cpu.bus.guest_probe(desc.surface, size as usize, false) {
        return Err(DDERR_INVALIDPARAMS);
    }
    Ok((desc.surface, pitch))
}

/// The pitch DirectDraw chooses for `width` pixels of `bits` bits, its
/// rows rounded up to `align` bytes (`chosen_align`).
fn pitch_of(width: u32, bits: u32, align: u32) -> u32 {
    (width * bits).div_ceil(8).next_multiple_of(align)
}

/// What DirectDraw rounds the rows of a surface with `caps` up to when it
/// chooses the pitch: `THREEDFX_TEXTURE_PITCH_ALIGN` for a texture headed
/// for the 3dfx device's (`card`) texture memory or a Banshee's or
/// Voodoo3's video memory, else `CHOSEN_PITCH_ALIGN`. The Banshee's test
/// is `card_memory`'s, which decides whether `in_place` sees the
/// texture. A managed texture is in system memory. A texture put in
/// system memory because the card's memory is full keeps the rows it was
/// given.
fn chosen_align(cpu: &Cpu, caps: &[u32; 4], managed: bool, card: bool) -> u32 {
    let video_texture =
        caps[0] & (DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY) == DDSCAPS_TEXTURE && !managed;
    if video_texture && (card || screen::is_card(cpu)) {
        THREEDFX_TEXTURE_PITCH_ALIGN
    } else {
        CHOSEN_PITCH_ALIGN
    }
}

/// The DXT format of a compressed pixel format.
pub fn dxt_format(f: &Format) -> Option<dxt::Format> {
    if f.flags & DDPF_FOURCC == 0 {
        return None;
    }
    dxt::Format::from_fourcc(f.fourcc)
}

/// Check a pixel format a program gave: the ones surfaces can have.
fn check_format(f: &Format, caps: &[u32; 4]) -> Result<Format, u32> {
    if f.flags & DDPF_FOURCC != 0 {
        // The compressed formats, which only system memory has.
        if dxt::Format::from_fourcc(f.fourcc).is_none() {
            return Err(DDERR_INVALIDPIXELFORMAT);
        }
        return Ok(Format {
            flags: DDPF_FOURCC,
            fourcc: f.fourcc,
            ..Format::default()
        });
    }
    if f.flags & DDPF_ZBUFFER != 0 {
        if caps[0] & DDSCAPS_ZBUFFER == 0 || ![16, 24, 32].contains(&f.bits) {
            return Err(DDERR_INVALIDPIXELFORMAT);
        }
        if f.flags & DDPF_STENCILBUFFER != 0 {
            return stencil_format(f);
        }
        return Ok(z_format(f.bits));
    }
    if f.flags & !(DDPF_RGB | DDPF_PALETTEINDEXED8 | DDPF_ALPHAPIXELS) != 0 {
        return Err(DDERR_INVALIDPIXELFORMAT);
    }
    if f.flags & DDPF_PALETTEINDEXED8 != 0 {
        return if f.bits == 8 {
            Ok(rgb_format(8))
        } else {
            Err(DDERR_INVALIDPIXELFORMAT)
        };
    }
    if f.flags & DDPF_RGB == 0 || ![16, 24, 32].contains(&f.bits) {
        return Err(DDERR_INVALIDPIXELFORMAT);
    }
    Ok(Format {
        flags: f.flags & (DDPF_RGB | DDPF_ALPHAPIXELS),
        fourcc: 0,
        a: if f.flags & DDPF_ALPHAPIXELS != 0 {
            f.a
        } else {
            0
        },
        ..*f
    })
}

/// A texture's pixel format of a kind `check_format` doesn't know
/// (luminance, alpha only, or bump), where the card the DirectDraw
/// object `dd` draws on samples it: its HAL lists it among the texture
/// formats (EnumTextureFormats, CheckDeviceFormat). None for every
/// other format and surface.
fn card_texture_format(cpu: &mut Cpu, dd: u32, f: &Format, caps: &[u32; 4]) -> Option<Format> {
    let known = DDPF_RGB | DDPF_PALETTEINDEXED8 | DDPF_ALPHAPIXELS | DDPF_FOURCC | DDPF_ZBUFFER;
    if caps[0] & DDSCAPS_TEXTURE == 0 || f.flags & !known == 0 {
        return None;
    }
    let f = Format { fourcc: 0, ..*f };
    let offer = super::d3d::hal::card(cpu, dd)?;
    super::d3d::hal::description(offer.kind)
        .textures
        .contains(&f)
        .then_some(f)
}

/// A depth buffer's format with stencil bits, as EnumZBufferFormats
/// gives it: the stencil's depth where a color format's red mask is,
/// the depth mask where green is and the stencil mask where blue is.
/// The two masks share no bit and hold as many stencil bits as the
/// format says. Whether a card draws with it is its HAL's to say.
fn stencil_format(f: &Format) -> Result<Format, u32> {
    let all = if f.bits == 32 {
        u32::MAX
    } else {
        (1 << f.bits) - 1
    };
    let (depth, stencil) = (f.g, f.b);
    if f.r == 0
        || stencil.count_ones() != f.r
        || depth == 0
        || depth & stencil != 0
        || (depth | stencil) & !all != 0
    {
        return Err(DDERR_INVALIDPIXELFORMAT);
    }
    Ok(Format {
        flags: DDPF_ZBUFFER | DDPF_STENCILBUFFER,
        fourcc: 0,
        a: 0,
        ..*f
    })
}

/// A Z buffer's format of `bits` bits.
fn z_format(bits: u32) -> Format {
    Format {
        flags: DDPF_ZBUFFER,
        bits,
        g: if bits == 32 {
            0xFFFF_FFFF
        } else {
            (1u32 << bits.min(31)) - 1
        },
        ..Format::default()
    }
}

/// CreateSurface(this, desc, out, outer).
pub fn create_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, desc_at, out, outer] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, dd) = hr!(super::directdraw::ddraw_of(cpu, this));
    let version = super::version(vtable);
    if outer != 0 {
        return Some(CLASS_E_NOAGGREGATION);
    }
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    cpu.bus.guest_write_32(out, 0);
    let size = hr!(desc_size(cpu, desc_at, version));
    let level = super::directdraw::ddraw(cpu, dd).map_or(0, |d| d.level);
    if level == 0 {
        return Some(DDERR_NOCOOPERATIVELEVELSET);
    }
    let desc = Desc::read(cpu, desc_at, size);
    let ids = hr!(make_for(cpu, dd, version, level, &desc, true));
    let root = ids[0];
    let surface_version = match version {
        1 | 2 => 1,
        v => v,
    };
    let hr = super::give(cpu, root, vtable_of(surface_version), out);
    if hr != DD_OK {
        super::destroy(cpu, root);
        return Some(hr);
    }
    if version >= 4 {
        super::add_ref(cpu, this);
        if let Some(o) = state(cpu).object_mut(root) {
            o.holds_creator = true;
        }
    }
    Some(DD_OK)
}

/// Make the surfaces `desc` describes for the DirectDraw object `dd`:
/// their ids, the root first. They aren't ones a program asked
/// CreateSurface for, and none has its pixels in the process heap.
pub fn make(
    cpu: &mut Cpu,
    dd: u32,
    version: u32,
    level: u32,
    desc: &Desc,
) -> Result<Vec<u32>, u32> {
    make_for(cpu, dd, version, level, desc, false)
}

/// `make`, for CreateSurface with `program`: the pixels of a plain
/// system memory surface (`plain_system`) are then in the process heap,
/// except on the 3dfx device. The surfaces' own caps can't tell: those
/// put in system memory because video memory is full, and Direct3D 8's
/// image surfaces, have the same ones.
fn make_for(
    cpu: &mut Cpu,
    dd: u32,
    version: u32,
    level: u32,
    desc: &Desc,
    program: bool,
) -> Result<Vec<u32>, u32> {
    // DirectDraw on Windows 98 SE reads ddsCaps whether dwFlags has
    // DDSD_CAPS or not: a description with no flags and
    // DDSCAPS_PRIMARYSURFACE makes the primary surface, and one with
    // DDSCAPS_SYSTEMMEMORY and no DDSD_CAPS puts the surface in system
    // memory. Intel RDX's DMIX.DLL asks for its primary surface that
    // way.
    let mut caps = desc.caps;
    if caps[0] & DDSCAPS_SYSTEMMEMORY != 0 && caps[0] & DDSCAPS_VIDEOMEMORY != 0 {
        return Err(DDERR_INVALIDCAPS);
    }
    // Before IDirectDraw7 a back buffer can be made on its own, to be
    // attached to a front buffer later (AddAttachedSurface), but not as
    // the primary surface or a flipping chain.
    let front_back = DDSCAPS_FRONTBUFFER | DDSCAPS_BACKBUFFER;
    if caps[0] & DDSCAPS_BACKBUFFER != 0
        && (version >= 7 || caps[0] & (DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP) != 0)
        || caps[0] & front_back == front_back
        || caps[1] & DDSCAPS2_VOLUME != 0
        || caps[0] & DDSCAPS_FRONTBUFFER != 0 && version >= 7
    {
        return Err(DDERR_INVALIDCAPS);
    }
    // A cube map is a complex texture of IDirectDraw7, on a card that
    // samples cube maps. Its faces are the ones the caps name, at least
    // one; face bits without DDSCAPS2_CUBEMAP name nothing.
    let cube = caps[1] & DDSCAPS2_CUBEMAP != 0;
    if cube {
        let complex_texture = DDSCAPS_COMPLEX | DDSCAPS_TEXTURE;
        let other = DDSCAPS_PRIMARYSURFACE | DDSCAPS_ZBUFFER;
        if caps[0] & DDSCAPS_FLIP != 0 {
            // A cube map that flips, as Wine's ddraw_surface_create
            // turns it down.
            return Err(DDERR_INVALIDPARAMS);
        }
        if version < 7
            || caps[0] & complex_texture != complex_texture
            || caps[0] & other != 0
            || !super::d3d::hal::cube_maps(cpu, dd)
        {
            return Err(DDERR_INVALIDCAPS);
        }
        if caps[1] & DDSCAPS2_CUBEMAP_ALLFACES == 0 {
            return Err(DDERR_INVALIDPARAMS);
        }
    } else if caps[1] & DDSCAPS2_CUBEMAP_ALLFACES != 0 {
        return Err(DDERR_INVALIDCAPS);
    }
    if caps[0] & DDSCAPS_OVERLAY != 0 {
        return Err(DDERR_NOOVERLAYHW);
    }
    let managed = caps[1] & (DDSCAPS2_TEXTUREMANAGE | DDSCAPS2_D3DTEXTUREMANAGE) != 0;
    if managed && caps[0] & (DDSCAPS_SYSTEMMEMORY | DDSCAPS_VIDEOMEMORY) != 0 {
        return Err(DDERR_INVALIDCAPS);
    }
    let card = super::directdraw::is_card(cpu, dd);
    let align = chosen_align(cpu, &caps, managed, card);
    let flip = caps[0] & DDSCAPS_FLIP != 0;
    if card && flip && caps[0] & DDSCAPS_PRIMARYSURFACE == 0 {
        // The card's flip chain is its front and back buffers.
        return Err(DDERR_INVALIDCAPS);
    }
    let backbuffers = if flip {
        if caps[0] & DDSCAPS_COMPLEX == 0 {
            return Err(DDERR_INVALIDCAPS);
        }
        if desc.flags & DDSD_BACKBUFFERCOUNT == 0 || !(1..=0xFF).contains(&desc.backbuffers) {
            return Err(DDERR_INVALIDPARAMS);
        }
        if card && desc.backbuffers > 1 {
            return Err(DDERR_OUTOFVIDEOMEMORY);
        }
        desc.backbuffers
    } else {
        0
    };
    let primary = caps[0] & DDSCAPS_PRIMARYSURFACE != 0;
    let (width, height, format, mut pitch);
    if primary {
        if desc.flags & (DDSD_WIDTH | DDSD_HEIGHT) != 0 {
            return Err(DDERR_INVALIDPARAMS);
        }
        let exists = state(cpu)
            .objects
            .iter()
            .flatten()
            .any(|o| o.owner == dd && o.surface.as_ref().is_some_and(|s| s.is_primary()));
        if exists {
            return Err(DDERR_PRIMARYSURFACEALREADYEXISTS);
        }
        if (flip || card) && level & super::directdraw::DDSCL_EXCLUSIVE == 0 {
            return Err(DDERR_NOEXCLUSIVEMODE);
        }
        let (w, h, bpp, p) = if card {
            voodoo::current(cpu)
        } else {
            display::current(cpu)
        };
        (width, height, format, pitch) = (w, h, rgb_format(bpp), p);
        // It is the screen, but says it is in system memory if it was
        // asked to be.
        caps[0] &= !DDSCAPS_FRONTBUFFER;
        caps[0] |= DDSCAPS_VISIBLE;
    } else {
        if desc.flags & DDSD_WIDTH == 0 || desc.flags & DDSD_HEIGHT == 0 {
            return Err(DDERR_INVALIDPARAMS);
        }
        if desc.width == 0 || desc.height == 0 || desc.width > 0x4000 || desc.height > 0x4000 {
            return Err(DDERR_INVALIDPARAMS);
        }
        let f = if desc.flags & DDSD_PIXELFORMAT != 0 {
            match card_texture_format(cpu, dd, &desc.format, &caps) {
                Some(f) => f,
                None => check_format(&desc.format, &caps)?,
            }
        } else if caps[0] & DDSCAPS_ZBUFFER != 0 {
            if desc.flags & DDSD_ZBUFFERBITDEPTH == 0 || ![16, 24, 32].contains(&desc.mipmaps) {
                return Err(DDERR_INVALIDPIXELFORMAT);
            }
            z_format(desc.mipmaps)
        } else if card {
            rgb_format(16)
        } else {
            rgb_format(display::current(cpu).2)
        };
        if card && caps[0] & DDSCAPS_ZBUFFER != 0 && f.bits != 16 {
            // The card's auxiliary buffer: 16-bit depth.
            return Err(DDERR_INVALIDPIXELFORMAT);
        }
        if f.flags & DDPF_FOURCC != 0 {
            // Compressed formats are in system memory, and managed. They
            // are whole blocks of 4x4 pixels, as DirectX 7 on Windows 98
            // SE makes them: a width or height that isn't a multiple of
            // 4 fails. Mipmap levels below 4 pixels are made, of one
            // block each. One asked for without a memory is put in system
            // memory, as there; a texture asked for in video memory fails
            // with DDERR_NOTEXTUREHW, as on a card without compressed
            // textures there.
            if caps[0] & DDSCAPS_VIDEOMEMORY != 0 {
                return Err(if caps[0] & DDSCAPS_TEXTURE != 0 {
                    DDERR_NOTEXTUREHW
                } else {
                    DDERR_INVALIDPARAMS
                });
            }
            if !managed {
                caps[0] |= DDSCAPS_SYSTEMMEMORY;
            }
            if !desc.width.is_multiple_of(4) || !desc.height.is_multiple_of(4) {
                return Err(DDERR_INVALIDPARAMS);
            }
        }
        (width, height, format) = (desc.width, desc.height, f);
        pitch = if let Some(dxt) = dxt_format(&f) {
            dxt.size(width, height) as u32
        } else if card && voodoo::role(caps[0]).is_some() {
            // One of the card's buffers (a back buffer made on its own
            // and attached later, too): its rows are the linear frame
            // buffer's, whatever its width.
            voodoo::PITCH
        } else {
            pitch_of(width, f.bits, align)
        };
        if managed {
            caps[0] |= DDSCAPS_SYSTEMMEMORY;
        }
    }
    if cube && width != height {
        // A cube map's faces are square, as Direct3D 7 has them and as
        // the card samples them.
        return Err(DDERR_INVALIDPARAMS);
    }
    // The mipmap levels.
    let mipmap = caps[0] & DDSCAPS_MIPMAP != 0;
    let levels = if mipmap && caps[0] & DDSCAPS_COMPLEX != 0 {
        if desc.flags & DDSD_MIPMAPCOUNT != 0 {
            // No more levels than halving the larger side down to 1 gives.
            if desc.mipmaps == 0 || desc.mipmaps > 32 - width.max(height).leading_zeros() {
                return Err(DDERR_INVALIDPARAMS);
            }
            desc.mipmaps
        } else {
            32 - width.min(height).leading_zeros()
        }
    } else {
        1
    };
    // A surface over the program's own memory.
    let given = if desc.flags & DDSD_LPSURFACE != 0 {
        let (bits, given_pitch) = given_memory(cpu, version, desc, &caps, &format)?;
        pitch = given_pitch;
        Some(bits)
    } else {
        None
    };
    let mut base = Surface {
        caps,
        width,
        height,
        pitch,
        format,
        version: match version {
            1 | 2 => 1,
            v => v,
        },
        mipmaps: if mipmap { levels } else { 0 },
        ..Surface::default()
    };
    for i in 0..4 {
        if desc.flags & DDSD_CKDESTOVERLAY << i != 0 {
            base.keys[i] = desc.keys[i];
            base.key_set |= 1 << i;
        }
    }
    // The surfaces: the root, then the back buffers or the levels.
    let mut list = vec![base.clone()];
    if flip {
        list[0].caps[0] |= DDSCAPS_FRONTBUFFER;
        list[0].backbuffers = backbuffers;
        for i in 0..backbuffers {
            let mut back = base.clone();
            back.caps[0] &= !(DDSCAPS_PRIMARYSURFACE | DDSCAPS_VISIBLE);
            if i == 0 {
                back.caps[0] |= DDSCAPS_BACKBUFFER;
            }
            list.push(back);
        }
    }
    let sublevel = |top: &Surface, level: u32| {
        let mut sub = top.clone();
        sub.width = (width >> level).max(1);
        sub.height = (height >> level).max(1);
        sub.pitch = match dxt_format(&format) {
            Some(dxt) => dxt.size(sub.width, sub.height) as u32,
            None => pitch_of(sub.width, format.bits, align),
        };
        sub.mipmaps = levels - level;
        if version >= 7 {
            sub.caps[1] |= DDSCAPS2_MIPMAPSUBLEVEL;
        }
        sub
    };
    // What is attached to what, by place in the list, in the order
    // GetAttachedSurface and EnumAttachedSurfaces find them.
    let mut links = Vec::new();
    if cube {
        // The faces asked for, each with its own levels. The root is the
        // first of them, and has the others attached, the last first as
        // Wine's does, and then its own next level.
        let faces: Vec<u32> = (0..6)
            .map(|face| DDSCAPS2_CUBEMAP_POSITIVEX << face)
            .filter(|bit| caps[1] & bit != 0)
            .collect();
        list.clear();
        let mut tops = Vec::new();
        let mut chains = Vec::new();
        for bit in faces {
            let mut top = base.clone();
            top.caps[1] = top.caps[1] & !DDSCAPS2_CUBEMAP_ALLFACES | bit;
            tops.push(list.len());
            for level in 0..levels {
                if level > 0 {
                    chains.push((list.len() - 1, list.len()));
                    list.push(sublevel(&top, level));
                } else {
                    list.push(top.clone());
                }
            }
        }
        links.extend(tops[1..].iter().rev().map(|&top| (0, top)));
        links.extend(chains);
    } else {
        for level in 1..levels {
            list.push(sublevel(&base, level));
        }
        links.extend((1..list.len()).map(|i| (i - 1, i)));
    }
    let pid = super::current_pid(cpu);
    let mut ids = Vec::new();
    for s in list {
        let id = super::add_object(
            cpu,
            Object {
                pid,
                owner: dd,
                creator: 0,
                surface: Some(s),
                ..Object::default()
            },
        );
        ids.push(id);
    }
    let creator = super::iface(cpu, dd, super::vtable_for_version(version));
    let root = ids[0];
    for (i, &id) in ids.iter().enumerate() {
        if let Some(o) = state(cpu).object_mut(id) {
            o.creator = creator;
        }
        if let Some(s) = surface(cpu, id) {
            if i > 0 {
                s.root = root;
            }
            let attached = links.iter().filter(|link| link.0 == i);
            s.attached.extend(attached.map(|link| (ids[link.1], 0)));
        }
    }
    if let Some(s) = surface(cpu, root) {
        s.children = ids[1..].to_vec();
    }
    // Their pixels: video memory, unless there is none and they didn't
    // ask for it.
    let wants_video = caps[0] & DDSCAPS_VIDEOMEMORY != 0;
    let texture = caps[0] & DDSCAPS_TEXTURE != 0;
    let in_heap = program && !card && plain_system(desc, &format);
    // The 3dfx device's textures take the card's texture memory; when
    // there isn't room for all their levels they are in system memory,
    // unless they asked for video memory.
    if card && texture && caps[0] & DDSCAPS_SYSTEMMEMORY == 0 {
        let size: u32 = ids
            .iter()
            .map(|&id| state(cpu).surface(id).map_or(0, |s| s.size()))
            .sum();
        if voodoo::texture_memory(cpu, &ids).1 < size {
            if wants_video {
                super::destroy(cpu, root);
                return Err(DDERR_OUTOFVIDEOMEMORY);
            }
            for &id in &ids {
                if let Some(s) = surface(cpu, id) {
                    s.caps[0] |= DDSCAPS_SYSTEMMEMORY;
                }
            }
        }
    }
    let mut i = 0;
    while let Some(&id) = ids.get(i) {
        if let Some(bits) = given {
            // The only surface: `given_memory` turned down chains.
            if let Some(s) = surface(cpu, id) {
                s.memory = MEM_SYSTEM;
                s.bits = bits;
                s.owns_bits = false;
            }
            set_lost(cpu, id, false);
            changed(cpu, id);
            i += 1;
            continue;
        }
        let mut result = allocate(cpu, id, in_heap);
        if result == Err(DDERR_OUTOFVIDEOMEMORY) && !wants_video && !primary {
            // The surfaces after it go with it: a mipmap whose block
            // doesn't fit keeps its levels with its top level, though
            // the smaller ones would fit on their own. A cube map's
            // surfaces each have a block, and all of them go, those
            // before it too: a cube map is in one memory.
            let from = if cube { 0 } else { i };
            for &id in &ids[from..i] {
                free_memory(cpu, id);
                if let Some(s) = surface(cpu, id) {
                    s.caps[0] &= !(DDSCAPS_VIDEOMEMORY | DDSCAPS_LOCALVIDMEM);
                }
            }
            for &id in &ids[from..] {
                if let Some(s) = surface(cpu, id) {
                    s.caps[0] |= DDSCAPS_SYSTEMMEMORY;
                }
            }
            if from < i {
                i = from;
                continue;
            }
            result = allocate(cpu, id, false);
        }
        if let Err(e) = result {
            super::destroy(cpu, root);
            return Err(e);
        }
        if let Some(s) = surface(cpu, id) {
            let system = s.caps[0] & DDSCAPS_SYSTEMMEMORY != 0;
            // The 3dfx device's surfaces in video memory other than the
            // card's buffers are in system memory, but are what they
            // asked to be; its textures are in the card's texture memory
            // unless they asked for system memory.
            let card_video = card && (wants_video || texture) && !system;
            if (s.memory == MEM_VIDEO || s.memory == MEM_CARD || card_video) && !system {
                s.caps[0] |= DDSCAPS_VIDEOMEMORY | DDSCAPS_LOCALVIDMEM;
            } else if s.memory == MEM_SYSTEM && !managed {
                s.caps[0] |= DDSCAPS_SYSTEMMEMORY;
            }
        }
        changed(cpu, id);
        i += 1;
    }
    Ok(ids)
}

/// DuplicateSurface(this, surface, out): a surface with the same pixels.
pub fn duplicate_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, src, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, dd) = hr!(super::directdraw::ddraw_of(cpu, this));
    let (src_vtable, id) = hr!(surface_of(cpu, src));
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let Some(s) = state(cpu).surface(id).cloned() else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if s.is_primary() || s.root != 0 || !s.children.is_empty() {
        return Some(DDERR_CANTDUPLICATE);
    }
    // Nothing is attached to the copy, and it is attached to nothing: it
    // has no levels under it, and is in no flipping chain. On Windows 98
    // SE it keeps the chain's caps, and has a mipmap count of 0
    // (`fixtures/probe-ddraw-attach-mipmap/`).
    let copy = Surface {
        attached: Vec::new(),
        backbuffers: 0,
        mipmaps: 0,
        palette: 0,
        clipper: 0,
        dc: 0,
        dc_bitmap: 0,
        dc_old: 0,
        locked: false,
        private: Vec::new(),
        ..s
    };
    let creator = super::iface(cpu, dd, vtable);
    let new = super::add_object(
        cpu,
        Object {
            owner: dd,
            creator,
            surface: Some(copy),
            ..Object::default()
        },
    );
    Some(super::give(cpu, new, src_vtable, out))
}

// The methods.

/// Overlay methods: no surface is an overlay.
pub fn not_overlay(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(surface_of(cpu, args[0]));
    Some(DDERR_NOTAOVERLAYSURFACE)
}

/// Initialize(this, ddraw, desc).
pub fn initialize(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(surface_of(cpu, args[0]));
    Some(super::DDERR_ALREADYINITIALIZED)
}

/// GetCaps(this, caps): DDSCAPS, or DDSCAPS2 from IDirectDrawSurface4.
pub fn get_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (vtable, id) = hr!(surface_of(cpu, args[0]));
    let words = if super::version(vtable) >= 4 { 4 } else { 1 };
    let at = args[1];
    if at == 0 || !cpu.bus.guest_probe(at, 4 * words, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let caps = state(cpu).surface(id).map(|s| s.caps).unwrap_or_default();
    for (i, c) in caps.iter().take(words).enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *c);
    }
    Some(DD_OK)
}

/// GetSurfaceDesc(this, desc).
pub fn get_surface_desc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (vtable, id) = hr!(surface_of(cpu, args[0]));
    let size = hr!(desc_size(cpu, args[1], super::version(vtable)));
    let Some(s) = state(cpu).surface(id).cloned() else {
        return Some(DDERR_INVALIDOBJECT);
    };
    s.desc(size).write(cpu, args[1], size);
    Some(DD_OK)
}

/// GetPixelFormat(this, format).
pub fn get_pixel_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(surface_of(cpu, args[0]));
    let at = args[1];
    if at == 0 || !cpu.bus.guest_probe(at, 32, true) || cpu.bus.guest_read_32(at) != 32 {
        return Some(DDERR_INVALIDPARAMS);
    }
    let format = state(cpu).surface(id).map(|s| s.format).unwrap_or_default();
    write_format(cpu, at, &format);
    Some(DD_OK)
}

/// IsLost(this). Only a call, here or in another program, loses or
/// restores a surface, so an idle proof goes through it (#1306), lost or
/// not: Biosys asks it in every pass of the loop it waits in. It reads
/// no RAM but its argument and the interface block (`com::interface_of`).
///
/// IsLost is x86 code (`IS_LOST`) that answers from a cache and traps
/// here for an interface the cache doesn't hold, and this puts the answer
/// in the cache. In a state saved when IsLost was a trap, its stub traps
/// here on every call and the process has no cache.
pub fn is_lost(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    crate::idle::pure_call(cpu, None);
    crate::idle::reads_arguments(cpu);
    let this = args[0];
    let result = match usable(cpu, this) {
        Ok(_) => DD_OK,
        Err(e) => e,
    };
    let entry = match result {
        DD_OK => this,
        DDERR_SURFACELOST => this | 1,
        _ => return Some(result),
    };
    if this == 0 || this & 1 != 0 {
        return Some(result);
    }
    let Some(cr3) = crate::win32::running(cpu).map(|p| p.memory.cr3) else {
        return Some(result);
    };
    let memory = Memory::tables(cr3);
    if has_is_lost_cache(cpu, &memory) {
        let at = stubs::var_address(super::dll_index(), 0) + is_lost_slot(this);
        memory.write(&mut cpu.bus, at, &entry.to_le_bytes());
        // The next pass reads what this one wrote.
        crate::idle::not_pure(cpu);
    }
    Some(result)
}

/// Whether a surface is lost. It changes through `set_lost` alone, which
/// keeps IsLost's caches (`IS_LOST`) right.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lost(bool);

impl Lost {
    pub fn get(self) -> bool {
        self.0
    }
}

impl crate::savestate::State for Lost {
    fn save(&self, w: &mut crate::savestate::Writer) {
        crate::savestate::State::save(&self.0, w);
    }
    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        crate::savestate::State::load(&mut self.0, r)
    }
}

/// The surface `id` is lost, or has its pixels again. Every process's
/// cache of IsLost's answers is emptied when that changes.
pub(super) fn set_lost(cpu: &mut Cpu, id: u32, lost: bool) {
    if mark_lost(cpu, id, lost) {
        forget_is_lost(cpu);
    }
}

/// `set_lost` for one of many surfaces that change together, as when a
/// mode switch loses all of video memory: whether the surface's state
/// changed, so the caller empties the caches (`forget_is_lost`) once
/// after the last of them.
pub(super) fn mark_lost(cpu: &mut Cpu, id: u32, lost: bool) -> bool {
    let Some(s) = surface(cpu, id) else {
        return false;
    };
    let changed = s.lost.0 != lost;
    s.lost = Lost(lost);
    changed
}

/// Slots of IsLost's cache, the DDRAW variable `IsLostCache`, 4 bytes
/// each: a power of two.
pub(super) const IS_LOST_SLOTS: u32 = 1024;

/// The id of `Surface_IsLost`, which its code traps with on a miss:
/// DDRAW's place in `stubs::DLLS` and the function's in its table. A
/// test checks it.
pub(super) const IS_LOST_ID: u32 = stubs::id(6, 62);

/// Byte `n` of the trap with id `id` (`win32::trap`).
const fn t(id: u32, n: usize) -> u8 {
    crate::win32::trap(id)[n]
}

/// IsLost(this) as x86 code. Some games call it for every sprite they
/// draw (Beasts and Bumpkins 140,000 times a second, #1517), and a trap
/// leaves translated code at each call. The code answers from a cache in
/// DDRAW's variables of the interfaces it was asked about
/// (`is_lost_slot`): a slot holds `this` when the answer was DD_OK and
/// `this | 1` when it was DDERR_SURFACELOST, in one dword, so that
/// another thread filling the slot between two reads can't pair one
/// interface with another's answer. NULL, an odd pointer, and an
/// interface the slot doesn't hold trap to `is_lost`, which answers and
/// fills the slot. The code never reads through `this`, so a pointer
/// that isn't an interface gets the answer the trap gives it.
#[rustfmt::skip]
pub(super) const IS_LOST: &[u8] = &[
    0x8B, 0x44, 0x24, 0x04, //       00: mov eax, [esp+4]
    0x85, 0xC0, //                   04: test eax, eax
    0x74, 0x2F, //                   06: je 37h (miss)
    0xA8, 0x01, //                   08: test al, 1
    0x75, 0x2B, //                   0A: jne 37h (miss)
    0x89, 0xC1, //                   0C: mov ecx, eax
    0xC1, 0xE9, 0x0A, //             0E: shr ecx, 10
    0x31, 0xC1, //                   11: xor ecx, eax
    0xC1, 0xE9, 0x03, //             13: shr ecx, 3
    0x81, 0xE1, 0xFF, 0x03, 0x00, 0x00, // 16: and ecx, 3FFh
    0x8B, 0x0C, 0x8D, 0x00, 0x00, 0x00, 0x00, // 1C: mov ecx, [ecx*4+cache]
    0x31, 0xC1, //                   23: xor ecx, eax
    0x83, 0xF9, 0x01, //             25: cmp ecx, 1
    0x77, 0x0D, //                   28: ja 37h (miss)
    0xF7, 0xD9, //                   2A: neg ecx
    0x81, 0xE1, 0xC2, 0x01, 0x76, 0x88, // 2C: and ecx, DDERR_SURFACELOST
    0x89, 0xC8, //                   32: mov eax, ecx
    0xC2, 0x04, 0x00, //             34: ret 4
    0xFE, TRAP, t(IS_LOST_ID, 2), t(IS_LOST_ID, 3), t(IS_LOST_ID, 4), // 37: trap IsLost
    0xC2, 0x04, 0x00, //             3C: ret 4
];

/// The place in `IS_LOST` that holds the cache's address.
pub(super) const IS_LOST_FIXUPS: &[Fixup] = &[Fixup { at: 0x1F, var: 0 }];

/// The offset in the cache of the slot of the interface `this`:
/// `((this >> 3) ^ (this >> 13)) & 1023`, 4 bytes each. Interfaces are
/// blocks of the process's heap at multiples of 8 bytes, so the low bits
/// give each interface in an aligned 8 KB block a slot of its own, and
/// the higher bits folded in keep interfaces at the same place in
/// neighbouring blocks apart. With `(this >> 3) & 255` alone, Beasts
/// and Bumpkins' sprites' interfaces, 4 KB and 10 KB apart, took turns
/// in their slots and missed 360 times a second.
pub(super) fn is_lost_slot(this: u32) -> u32 {
    (((this ^ (this >> 10)) >> 3) & (IS_LOST_SLOTS - 1)) * 4
}

/// Empty the cache of IsLost's answers of every process that has one: a
/// surface was lost or got its pixels back, or went with its
/// interfaces. A process whose DDRAW is from a state saved before IsLost
/// was code has no cache, and its IsLost is the trap.
pub(super) fn forget_is_lost(cpu: &mut Cpu) {
    let dll = super::dll_index();
    let cache = stubs::var_address(dll, 0);
    let base = stubs::DLLS[dll].base;
    let tables: Vec<u32> = cpu
        .bus
        .win32
        .processes
        .iter()
        .filter(|p| p.modules.iter().any(|m| m.base == base))
        .map(|p| p.memory.cr3)
        .collect();
    let zeros = [0u8; (IS_LOST_SLOTS * 4) as usize];
    for cr3 in tables {
        let memory = Memory::tables(cr3);
        if has_is_lost_cache(cpu, &memory) {
            memory.write(&mut cpu.bus, cache, &zeros);
        }
    }
}

/// Whether the DDRAW in `memory` has IsLost's cache: its IsLost is code,
/// whose stub is a JMP to it. In a state saved when IsLost was a trap,
/// the stub is the trap and the cache's address holds something else.
fn has_is_lost_cache(cpu: &Cpu, memory: &Memory) -> bool {
    let stub = stubs::stub_address(super::dll_index(), stubs::split(IS_LOST_ID).1);
    let mut first = [0u8; 1];
    memory.read(&cpu.bus, stub, &mut first).is_some() && first[0] == 0xE9
}

/// Restore(this): pixels again for a lost surface, the rest of its
/// complex surface with it.
pub fn restore(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(surface_of(cpu, args[0]));
    Some(match restore_surface(cpu, id) {
        Ok(()) => DD_OK,
        Err(e) => e,
    })
}

fn restore_surface(cpu: &mut Cpu, id: u32) -> Result<(), u32> {
    let Some(o) = state(cpu).object(id) else {
        return Err(DDERR_INVALIDOBJECT);
    };
    if o.owner == 0 {
        return Err(DDERR_SURFACELOST);
    }
    let owner = o.owner;
    let Some(mut s) = o.surface.clone() else {
        return Err(DDERR_INVALIDOBJECT);
    };
    // A mipmap level's pixels are in its top level's block, which has to
    // come back first, so a level restored on its own brings all of them
    // back.
    let mut id = id;
    if s.root != 0 && shares_block(&s) {
        id = s.root;
        let Some(root) = state(cpu).surface(id).cloned() else {
            return Err(DDERR_INVALIDOBJECT);
        };
        s = root;
    }
    let mut list = vec![id];
    list.extend(&s.children);
    // While the window of exclusive mode has given up the screen to
    // another program's, a lost surface stays lost (`app_step`).
    let away = super::directdraw::ddraw(cpu, owner).is_some_and(|d| *d.deactivated);
    for id in list {
        if state(cpu).surface(id).is_some_and(|s| s.lost.get()) {
            if away {
                return Err(DDERR_WRONGMODE);
            }
            // Only surfaces that were in video memory or on the card are
            // lost and can be restored, and none of those was in the
            // process heap. One in system memory is lost only when its
            // DirectDraw object goes (`orphan`), and then stays lost.
            allocate(cpu, id, false)?;
            changed(cpu, id);
        }
    }
    Ok(())
}

/// RestoreAllSurfaces(this): the DirectDraw object's.
pub fn restore_all_surfaces(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, dd) = hr!(super::directdraw::ddraw_of(cpu, args[0]));
    for id in state(cpu).ids(|o| o.owner == dd && o.surface.as_ref().is_some_and(|s| s.root == 0)) {
        hr!(restore_surface(cpu, id));
    }
    Some(DD_OK)
}

/// Lock(this, rect, desc, flags, event).
pub fn lock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, rect_at, desc_at, _flags, _] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(surface_of(cpu, this));
    super::d3d::shadow::expose(cpu, id);
    if desc_at == 0 || !cpu.bus.guest_probe(desc_at, 4, false) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let size = cpu.bus.guest_read_32(desc_at);
    if (size != 108 && size != 124) || !cpu.bus.guest_probe(desc_at, size as usize, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let Some(s) = state(cpu).surface(id).cloned() else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if s.lost.get() {
        return Some(DDERR_SURFACELOST);
    }
    let rect = if rect_at != 0 {
        let r = gdi32::Rect::read(cpu, rect_at);
        let inside = r.left >= 0
            && r.top >= 0
            && r.left <= r.right
            && r.top <= r.bottom
            && r.right as u32 <= s.width
            && r.bottom as u32 <= s.height;
        if !inside {
            cpu.bus.guest_write_32(desc_at + 0x24, 0);
            return Some(DDERR_INVALIDPARAMS);
        }
        Some(r)
    } else {
        None
    };
    if s.locked || s.dc != 0 {
        return Some(DDERR_SURFACEBUSY);
    }
    // A surface in video memory is settled by `address`. One in system
    // memory isn't: a ToadForce's queued commands read and draw card
    // memory only, so the program can write it while they wait.
    let found = if s.memory == MEM_CARD {
        Some(hr!(voodoo::lock(cpu, id, s.bits)))
    } else {
        address(cpu, &s)
    };
    let Some(mut at) = found else {
        return Some(com::E_OUTOFMEMORY);
    };
    if let Some(r) = rect
        && !s.compressed()
    {
        at += r.top as u32 * s.pitch + r.left as u32 * s.bytes_per_pixel();
    }
    let mut desc = s.desc(size);
    desc.surface = at;
    desc.write(cpu, desc_at, size);
    if let Some(s) = surface(cpu, id) {
        s.locked = true;
    }
    Some(DD_OK)
}

/// Unlock(this, rect): IDirectDrawSurface's takes the pointer instead.
pub fn unlock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(surface_of(cpu, args[0]));
    let Some(s) = surface(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if !s.locked {
        return Some(DDERR_NOTLOCKED);
    }
    s.locked = false;
    let (memory, role) = (s.memory, s.bits);
    if memory == MEM_CARD {
        voodoo::unlock(cpu, role);
    }
    // Unlock isn't one of the calls `stubs::call` settles before
    // (`screen::api_settles`): a ToadForce's queue reads and draws card
    // memory only, and has nothing to do with a surface in system memory.
    if memory == MEM_VIDEO {
        screen::settle(cpu);
    }
    shown(cpu, id);
    changed(cpu, id);
    Some(DD_OK)
}

/// GetBltStatus(this, flags).
pub fn get_blt_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(surface_of(cpu, args[0]));
    Some(match args[1] {
        1 | 2 => DD_OK,
        _ => DDERR_INVALIDPARAMS,
    })
}

const DDGFS_CANFLIP: u32 = 0x1;
const DDGFS_ISFLIPDONE: u32 = 0x2;

/// GetFlipStatus(this, flags): DDERR_WASSTILLDRAWING while the last flip
/// of the surface's chain is still to show, for DDGFS_CANFLIP and
/// DDGFS_ISFLIPDONE alike. That is a flip of the primary surface's chain
/// that waits for its frame, or a swap of the 3D-only card's that waits
/// for its retrace; the flips of other chains show at once. (On the card,
/// a Flip that waits (`flip_waits`) still goes ahead then: its swap goes
/// behind the pending one.) A thread that does nothing but call it again
/// waits for the flip (`still_to_show`). DDGFS_CANFLIP also fails with
/// DDERR_SURFACEBUSY while a surface of the chain is locked or has a DC,
/// as Flip does, and a lost surface gives DDERR_SURFACELOST.
pub fn get_flip_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(usable(cpu, args[0]));
    if args[1] != DDGFS_CANFLIP && args[1] != DDGFS_ISFLIPDONE {
        return Some(DDERR_INVALIDPARAMS);
    }
    let Some((caps, memory)) = state(cpu).surface(id).map(|s| (s.caps[0], s.memory)) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if caps & DDSCAPS_FLIP == 0 {
        return Some(DDERR_NOTFLIPPABLE);
    }
    if args[1] == DDGFS_CANFLIP {
        let busy = flip_chain(cpu, id)
            .iter()
            .any(|&m| state(cpu).surface(m).is_some_and(|s| s.locked || s.dc != 0));
        if busy {
            return Some(DDERR_SURFACEBUSY);
        }
    }
    // The flip chains are looked for only with a flip still to show.
    let pending = if memory == MEM_CARD {
        voodoo::swaps_pending_until(cpu)
    } else {
        display::flip_pending(cpu).filter(|_| on_display(cpu, id))
    };
    match pending {
        Some(until) => still_to_show(cpu, until, false),
        None => Some(DD_OK),
    }
}

/// The flip chain surface `id` is in, the front buffer first (`chain`);
/// just `id` if it is in none.
fn flip_chain(cpu: &mut Cpu, id: u32) -> Vec<u32> {
    let fronts = state(cpu).ids(|o| {
        o.surface
            .as_ref()
            .is_some_and(|s| s.caps[0] & DDSCAPS_FRONTBUFFER != 0)
    });
    fronts
        .into_iter()
        .map(|f| chain(cpu, f))
        .find(|c| c.contains(&id))
        .unwrap_or_else(|| vec![id])
}

/// Whether surface `id` is in the flip chain of a primary surface, whose
/// flips show at a frame.
fn on_display(cpu: &mut Cpu, id: u32) -> bool {
    let front = flip_chain(cpu, id)[0];
    state(cpu).surface(front).is_some_and(Surface::is_primary)
}

/// A call of Flip or GetFlipStatus that finds the last flip still to
/// show until `until`, by the clock's nanoseconds. Without `wait` it
/// fails with DDERR_WASSTILLDRAWING, unless the thread does nothing but
/// call again (`display::Polls`); then, as with `wait`, the thread waits
/// until `until` and the call runs again, standing for the polls until
/// then.
fn still_to_show(cpu: &mut Cpu, until: u64, wait: bool) -> Option<u32> {
    if !wait && !display::flip_poll_failed(cpu) {
        return Some(super::DDERR_WASSTILLDRAWING);
    }
    cpu.set_eip(cpu.eip().wrapping_sub(crate::win32::TRAP_LEN));
    super::directdraw::wait_until(cpu, until, DD_OK)
}

/// A flip the frame rate cap holds back until `until`: the thread waits
/// for it and Flip runs again then, with DDFLIP_DONOTWAIT too. The cap
/// is the emulator's own and the program has no way to know of it, so it
/// only takes time: an error would send a program that flips without
/// waiting (Grom: DDFLIP_NOVSYNC | DDFLIP_DONOTWAIT) round its loop, to
/// flip again or draw its frame again, the work the cap is there to
/// spare.
fn frame_held(cpu: &mut Cpu, until: u64) -> Option<u32> {
    crate::win32::pace::wait(cpu, until, DD_OK)
}

// Attached surfaces.

/// Whether `s` is a buffer behind the front one of a flipping chain that
/// AddAttachedSurface made: one of its own, outside a complex surface.
fn chained_buffer(s: &Surface) -> bool {
    s.root == 0 && s.caps[0] & (DDSCAPS_FRONTBUFFER | DDSCAPS_FLIP) == DDSCAPS_FLIP
}

/// The buffer after the surface `id` in a flipping chain that
/// AddAttachedSurface made: the first of the buffers attached to it
/// (`join`). None for a complex surface, whose buffers are its own, and
/// for a chain's last one.
fn next_buffer(st: &super::State, id: u32) -> Option<u32> {
    let s = st.surface(id)?;
    if s.caps[0] & DDSCAPS_FLIP == 0 || s.backbuffers == 0 || s.attached.iter().any(|a| a.1 == 0) {
        return None;
    }
    let mut attached = s.attached.iter().map(|a| a.0);
    attached.find(|&a| st.surface(a).is_some_and(chained_buffer))
}

/// The front buffer of the chain that AddAttachedSurface made, where the
/// surface `id` is its last one. The chain is a ring for the calls that
/// look at what is attached: on Windows 98 SE the last buffer has the
/// front one attached.
pub fn front_after(st: &super::State, id: u32) -> Option<u32> {
    if !st.surface(id).is_some_and(chained_buffer) || next_buffer(st, id).is_some() {
        return None;
    }
    let mut front = None;
    let mut at = id;
    while let Some(before) = buffer_before(st, at).filter(|&b| b != id) {
        (front, at) = (Some(before), before);
    }
    front
}

/// The buffer that has the surface `id` as its next one.
fn buffer_before(st: &super::State, id: u32) -> Option<u32> {
    let has = |o: &Object| {
        let s = o.surface.as_ref();
        s.is_some_and(|s| s.attached.iter().any(|a| a.0 == id))
    };
    let above = st.ids(has);
    above.into_iter().find(|&b| next_buffer(st, b) == Some(id))
}

/// Take the surface `id`'s link to the next buffer of its chain from it.
fn take_link(cpu: &mut Cpu, id: u32) -> Option<(u32, u32)> {
    let next = next_buffer(state(cpu), id)?;
    let s = surface(cpu, id)?;
    s.backbuffers = 0;
    let i = s.attached.iter().position(|a| a.0 == next)?;
    Some(s.attached.remove(i))
}

/// Make `link` the surface `id`'s link to the next buffer of its chain.
/// Of the buffers behind the front one, only the first has
/// DDSCAPS_BACKBUFFER.
fn link(cpu: &mut Cpu, id: u32, link: (u32, u32)) {
    let Some(s) = surface(cpu, id) else {
        return;
    };
    let front = !chained_buffer(s);
    s.attached.insert(0, link);
    s.backbuffers = 1;
    s.caps[0] |= DDSCAPS_FLIP;
    if front {
        s.caps[0] |= DDSCAPS_FRONTBUFFER;
    }
    if let Some(b) = surface(cpu, link.0) {
        b.caps[0] &= !(DDSCAPS_FRONTBUFFER | DDSCAPS_BACKBUFFER);
        b.caps[0] |= DDSCAPS_FLIP;
        if front {
            b.caps[0] |= DDSCAPS_BACKBUFFER;
        }
    }
}

/// Attach the surface `other_id` to `id`, which holds its interface
/// `other`. With `flips` it goes into a flipping chain right after `id`,
/// before the buffer that was there.
fn join(cpu: &mut Cpu, id: u32, other_id: u32, other: u32, flips: bool) {
    super::add_ref(cpu, other);
    if flips {
        let after = take_link(cpu, id);
        link(cpu, id, (other_id, other));
        if let Some(after) = after {
            link(cpu, other_id, after);
        }
    } else if let Some(s) = surface(cpu, id) {
        s.attached.push((other_id, other));
    }
    recount_levels(cpu, other_id);
    recount_levels(cpu, id);
}

/// The surface `id` goes away. Where it is in a flipping chain that
/// AddAttachedSurface made, as the front buffer or behind it, the whole
/// chain ends, as on Windows 98 SE: its surfaces flip no more and are
/// free for other chains. Returns the links between the others, whose
/// interfaces are to be released.
fn dissolve(cpu: &mut Cpu, id: u32) -> Vec<(u32, u32)> {
    let mut front = id;
    while let Some(before) = buffer_before(state(cpu), front).filter(|&b| b != id) {
        front = before;
    }
    let mut buffers = vec![front];
    while let Some(next) = next_buffer(state(cpu), buffers[buffers.len() - 1]) {
        buffers.push(next);
    }
    let mut links = Vec::new();
    for &buffer in buffers.iter().filter(|_| buffers.len() > 1) {
        if buffer != id {
            links.extend(take_link(cpu, buffer).filter(|l| l.0 != id));
        }
        if buffer != front {
            leave_chain(cpu, buffer);
        } else if let Some(s) = surface(cpu, front) {
            s.caps[0] &= !(DDSCAPS_FLIP | DDSCAPS_FRONTBUFFER);
        }
    }
    links
}

/// The surface `id` is no buffer of a flipping chain any more. One made
/// as a back buffer is one again, as on Windows 98 SE: without
/// DDSCAPS_BACKBUFFER it wouldn't flip with a front buffer when it is
/// attached again. A texture or a plain surface is none.
fn leave_chain(cpu: &mut Cpu, id: u32) {
    if let Some(s) = surface(cpu, id) {
        s.caps[0] &= !(DDSCAPS_FLIP | DDSCAPS_BACKBUFFER);
        if s.caps[0] & (DDSCAPS_TEXTURE | DDSCAPS_OFFSCREENPLAIN) == 0 {
            s.caps[0] |= DDSCAPS_BACKBUFFER;
        }
    }
}

/// The surface `back` leaves the flipping chain where it was after
/// `before`, which takes the buffer after it, or has none any more.
fn unchain(cpu: &mut Cpu, before: u32, back: u32) {
    let after = take_link(cpu, back);
    if let Some(s) = surface(cpu, before) {
        s.backbuffers = 0;
        if after.is_none() && !chained_buffer(s) {
            s.caps[0] &= !(DDSCAPS_FLIP | DDSCAPS_FRONTBUFFER);
        }
    }
    leave_chain(cpu, back);
    if let Some(after) = after {
        link(cpu, before, after);
    }
}

/// The kind of the surface `s`, for AddAttachedSurface: a texture, or
/// one that draws to the screen, which a primary surface and one made as
/// a back buffer are as a plain surface is. None for a depth buffer.
fn surface_kind(s: &Surface) -> Option<u32> {
    if s.caps[0] & DDSCAPS_ZBUFFER != 0 {
        return None;
    }
    Some(match s.caps[0] & DDSCAPS_TEXTURE {
        0 => DDSCAPS_OFFSCREENPLAIN,
        texture => texture,
    })
}

/// How AddAttachedSurface joins `b` to `a`, both a texture or a plain
/// surface, as Windows 98 SE does with DirectX 6.1 and 8.0a
/// (`fixtures/probe-ddraw-attach-mipmap/`): None if it doesn't, or
/// whether they flip.
///
/// A mipmap level takes one more level under it, of its own width and
/// height or less, of any format: Panzer Commander makes each level of a
/// texture in system memory and attaches it to the one above. Other
/// surfaces of one kind and size flip. A texture and a plain surface
/// attach whatever their sizes. One in system memory and one in video
/// memory don't.
fn attach_kinds(a: &Surface, b: &Surface, has_level: bool, in_chain: bool) -> Option<bool> {
    if (a.caps[0] ^ b.caps[0]) & DDSCAPS_SYSTEMMEMORY != 0 {
        return None;
    }
    if a.caps[0] & b.caps[0] & DDSCAPS_MIPMAP != 0 {
        return (b.width <= a.width && b.height <= a.height && !has_level).then_some(false);
    }
    let kind = surface_kind(a);
    if kind != surface_kind(b) {
        return Some(false);
    }
    if (a.width, a.height) != (b.width, b.height) {
        return None;
    }
    if (a.caps[0] | b.caps[0]) & DDSCAPS_FLIP != 0 {
        // One that is in a chain already goes into no other, and a
        // texture that flips takes no third, as a plain surface does. A
        // duplicate of one that flips has its caps, and takes none.
        if b.caps[0] & DDSCAPS_FLIP != 0 || kind == Some(DDSCAPS_TEXTURE) || !in_chain {
            return None;
        }
    }
    // Flip swaps the surfaces' memory, so the two flip only when the
    // pixels of one fit the other's, and the card swaps its own buffers.
    // Windows marks two of different depths as flipping too. A mipmap's
    // levels can share one block of video memory (`shares_block`), which
    // has to stay with them, so a complex surface doesn't flip here.
    let alone = |s: &Surface| s.root == 0 && s.children.is_empty();
    let fits = a.format.bits == b.format.bits && dxt_format(&a.format) == dxt_format(&b.format);
    Some(fits && alone(a) && alone(b) && a.memory != MEM_CARD && b.memory != MEM_CARD)
}

/// The mipmap `id` and the levels under it.
fn levels_from(cpu: &mut Cpu, id: u32) -> Vec<u32> {
    let mut levels = vec![id];
    while let Some(next) = super::d3d::texture::next_level(cpu, levels[levels.len() - 1]) {
        levels.push(next);
    }
    levels
}

/// The mipmaps that have the surface `id` as their next level. It can be
/// under several.
fn levels_above(cpu: &mut Cpu, id: u32) -> Vec<u32> {
    let mut above = state(cpu).ids(|o| {
        let s = o.surface.as_ref();
        s.is_some_and(|s| s.attached.iter().any(|a| a.0 == id))
    });
    above.retain(|&top| super::d3d::texture::next_level(cpu, top) == Some(id));
    above
}

/// The surface `id` has another level under it, or one less: if it is a
/// mipmap, count its levels again, and those of each mipmap above it. No
/// level is under itself (`add_attached_surface`), so this ends.
fn recount_levels(cpu: &mut Cpu, id: u32) {
    let mut left = vec![id];
    while let Some(id) = left.pop() {
        let under = super::d3d::texture::next_level(cpu, id)
            .and_then(|n| state(cpu).surface(n))
            .map_or(0, |n| n.mipmaps);
        let Some(s) = surface(cpu, id) else {
            continue;
        };
        if s.caps[0] & DDSCAPS_MIPMAP == 0 {
            continue;
        }
        s.mipmaps = under + 1;
        left.extend(levels_above(cpu, id));
    }
}

/// AddAttachedSurface(this, surface).
pub fn add_attached_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, other] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(surface_of(cpu, this));
    let Ok((_, other_id)) = surface_of(cpu, other) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (Some(a), Some(b)) = (
        state(cpu).surface(id).cloned(),
        state(cpu).surface(other_id).cloned(),
    ) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if id == other_id {
        return Some(DDERR_CANNOTATTACHSURFACE);
    }
    let kinds = surface_kind(&a).is_some() && surface_kind(&b).is_some();
    let mipmaps = kinds && a.caps[0] & b.caps[0] & DDSCAPS_MIPMAP != 0;
    // The last buffer of a chain has the front one attached. Of two that
    // are attached and don't flip here for their depths, each has the
    // other, and so have a surface and its depth buffer. A mipmap attached
    // to its own level fails as any larger one does, and a texture and a
    // plain surface go each on the other.
    let same_kind = surface_kind(&a) == surface_kind(&b);
    let both_ways = !kinds || same_kind && !mipmaps && b.caps[0] & DDSCAPS_FLIP == 0;
    if a.attached.iter().any(|x| x.0 == other_id)
        || front_after(state(cpu), id) == Some(other_id)
        || both_ways && b.attached.iter().any(|x| x.0 == id)
    {
        return Some(DDERR_SURFACEALREADYATTACHED);
    }
    let z = b.caps[0] & DDSCAPS_ZBUFFER != 0;
    // IDirectDrawSurface7 attaches depth buffers only. An older interface
    // of the same surface attaches the rest too.
    if super::version(vtable) >= 7 && !z {
        return Some(DDERR_CANNOTATTACHSURFACE);
    }
    // Levels of one size could go round in a ring, which nothing that
    // walks a mipmap would get out of.
    if levels_from(cpu, other_id).contains(&id) {
        return Some(DDERR_CANNOTATTACHSURFACE);
    }
    // A primary surface takes others only in exclusive mode. The card's
    // own buffers go by the rules below.
    let dd = state(cpu).object(id).map_or(0, |o| o.owner);
    let level = super::directdraw::ddraw(cpu, dd).map_or(0, |d| d.level);
    let exclusive = level & super::directdraw::DDSCL_EXCLUSIVE != 0;
    let on_card = a.memory == MEM_CARD || b.memory == MEM_CARD;
    if kinds && same_kind && !on_card && a.is_primary() && !exclusive {
        return Some(DDERR_NOEXCLUSIVEMODE);
    }
    if mipmaps || kinds && !on_card {
        let has_level = super::d3d::texture::next_level(cpu, id).is_some();
        let st = &*state(cpu);
        let in_chain = !a.children.is_empty()
            || a.root != 0
            || next_buffer(st, id).is_some()
            || front_after(st, id).is_some();
        let Some(flips) = attach_kinds(&a, &b, has_level, in_chain) else {
            return Some(DDERR_CANNOTATTACHSURFACE);
        };
        // Windows makes a surface made as a back buffer the back buffer
        // of the one attached to it, and flips a primary surface behind
        // another. Here neither pair flips.
        let to_back = a.caps[0] & (DDSCAPS_BACKBUFFER | DDSCAPS_FLIP) == DDSCAPS_BACKBUFFER;
        join(cpu, id, other_id, other, flips && !to_back && !b.is_primary());
        return Some(DD_OK);
    }
    // A depth buffer goes on a texture in video memory whatever the two
    // sizes, and the device then draws into the texture with the depth
    // buffer's pixels at the texture's: RenderWare games such as
    // Zanzarah give their texture targets the screen's depth buffer,
    // still attached to the back buffer. Other surfaces, a texture in
    // system memory among them, take only one of their own size, and a
    // surface takes one depth buffer. DirectX 7 on Windows 98 SE does
    // this with 3dfx's Voodoo3 drivers 4.11.01.1151 and 4.12.01.0666.
    let texture = a.caps[0] & (DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY) == DDSCAPS_TEXTURE;
    if (a.width != b.width || a.height != b.height) && !(z && texture) {
        return Some(DDERR_CANNOTATTACHSURFACE);
    }
    if z && !attached_matching(cpu, id, &[DDSCAPS_ZBUFFER, 0, 0, 0]).is_empty() {
        return Some(DDERR_CANNOTATTACHSURFACE);
    }
    if a.caps[0] & DDSCAPS_ZBUFFER != 0 {
        return Some(DDERR_CANNOTATTACHSURFACE);
    }
    // The card swaps its own buffers: a back buffer attached to a front
    // buffer, or to a primary surface, that doesn't flip yet makes a
    // flipping chain with it.
    let flips = a.memory == MEM_CARD
        && b.memory == MEM_CARD
        && b.caps[0] & (DDSCAPS_BACKBUFFER | DDSCAPS_FLIP) == DDSCAPS_BACKBUFFER
        && b.caps[0] & (DDSCAPS_ZBUFFER | DDSCAPS_SYSTEMMEMORY) == 0
        && b.root == 0
        && a.caps[0] & DDSCAPS_BACKBUFFER == 0
        && a.backbuffers == 0
        && (a.caps[0] & DDSCAPS_FRONTBUFFER != 0 || a.is_primary() && exclusive);
    join(cpu, id, other_id, other, flips);
    Some(DD_OK)
}

/// DeleteAttachedSurface(this, flags, surface).
pub fn delete_attached_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, _, other] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(surface_of(cpu, this));
    let Ok((_, other_id)) = surface_of(cpu, other) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let flipped = next_buffer(state(cpu), id) == Some(other_id);
    let front = front_after(state(cpu), id);
    let Some(s) = surface(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    let Some(i) = s.attached.iter().position(|a| a.0 == other_id) else {
        // The last buffer of a chain has its front one attached, and
        // can't let it go.
        return Some(match front == Some(other_id) {
            true => DDERR_CANNOTDETACHSURFACE,
            false => DDERR_SURFACENOTATTACHED,
        });
    };
    let (_, held) = s.attached[i];
    if held == 0 {
        return Some(DDERR_CANNOTDETACHSURFACE);
    }
    s.attached.remove(i);
    // A back buffer attached to make a flipping chain leaves it.
    if flipped {
        unchain(cpu, id, other_id);
    }
    recount_levels(cpu, id);
    super::release(cpu, held);
    Some(DD_OK)
}

/// The surfaces attached to the surface `id`, for the calls that a
/// program looks at them with.
pub fn attached_to(st: &super::State, id: u32) -> Vec<u32> {
    let attached = st.surface(id).map(|s| s.attached.as_slice());
    let own = attached.unwrap_or_default().iter().map(|a| a.0);
    own.chain(front_after(st, id)).collect()
}

/// The surfaces attached to the surface `id` whose caps have all of
/// `caps`.
pub fn attached_matching(cpu: &mut Cpu, id: u32, caps: &[u32; 4]) -> Vec<u32> {
    attached_to(state(cpu), id)
        .into_iter()
        .filter(|&a| {
            state(cpu)
                .surface(a)
                .is_some_and(|s| (0..4).all(|i| s.caps[i] & caps[i] == caps[i]))
        })
        .collect()
}

/// GetAttachedSurface(this, caps, out).
pub fn get_attached_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, caps_at, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(surface_of(cpu, this));
    // IDirectDrawSurface4 takes a DDSCAPS2 as 7 does, but only 7 looks past
    // its first word: DirectX 6 programs that fill in dwCaps alone, like
    // Omikron with a DDSCAPS2 on its stack, leave garbage in the others.
    let version = super::version(vtable);
    let readable = if version >= 4 { 4 } else { 1 };
    let compared = if version >= 7 { 4 } else { 1 };
    if caps_at == 0 || !cpu.bus.guest_probe(caps_at, 4 * readable, false) {
        return Some(DDERR_INVALIDPARAMS);
    }
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let mut caps = [0; 4];
    for (i, c) in caps.iter_mut().take(compared).enumerate() {
        *c = cpu.bus.guest_read_32(caps_at + 4 * i as u32);
    }
    cpu.bus.guest_write_32(out, 0);
    // Without a cap to look for, Windows 98 SE finds none.
    if caps == [0; 4] {
        return Some(DDERR_NOTFOUND);
    }
    match attached_matching(cpu, id, &caps).first() {
        Some(&found) => Some(super::give(cpu, found, vtable, out)),
        None => Some(DDERR_NOTFOUND),
    }
}

// Flip.

pub const DDFLIP_WAIT: u32 = 0x1;
pub const DDFLIP_NOVSYNC: u32 = 0x8;
pub const DDFLIP_DONOTWAIT: u32 = 0x20;

/// Whether Flip through the interface `vtable` with `flags` waits for a
/// flip still to show. Through IDirectDrawSurface7 it does unless the
/// flags have DDFLIP_DONOTWAIT, as DirectX 7's ddraw.h says at that
/// flag; through the older interfaces only with DDFLIP_WAIT.
fn flip_waits(vtable: usize, flags: u32) -> bool {
    if vtable == V_SURFACE7 {
        flags & DDFLIP_DONOTWAIT == 0
    } else {
        flags & DDFLIP_WAIT != 0
    }
}

/// The surfaces of the flip chain whose front buffer is `front`, the
/// front first.
fn chain(cpu: &mut Cpu, front: u32) -> Vec<u32> {
    let mut list = vec![front];
    let mut at = front;
    let st = &*state(cpu);
    // A complex surface's buffers are each attached to the one before,
    // as those that AddAttachedSurface made a chain of are.
    let own = |id| {
        let s = st.surface(id)?;
        s.attached.iter().find(|a| a.1 == 0).map(|a| a.0)
    };
    while let Some(next) = own(at)
        .or_else(|| next_buffer(st, at))
        .filter(|next| !list.contains(next))
    {
        list.push(next);
        at = next;
    }
    list
}

/// Flip(this, target, flags): the front buffer takes the pixels of the
/// back buffer (or of `target`), the back buffers the next ones', and
/// the last the front buffer's. A primary front buffer is shown from
/// the next frame; a back buffer in system memory is copied to it instead
/// (`copy_flip`), and shows at once. With a flip still to show, it waits
/// for that frame when it waits (`flip_waits`), and fails otherwise; a
/// thread that calls it again and again with nothing else in between
/// waits too (`display::Polls`). On the 3D-only card the card swaps its
/// buffers at a retrace, and a flip that doesn't wait fails the same way
/// while a swap waits.
pub fn flip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, target, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(usable(cpu, this));
    let wait = flip_waits(vtable, flags);
    let Some(s) = state(cpu).surface(id).cloned() else {
        return Some(DDERR_INVALIDOBJECT);
    };
    // A mipmap flips with all the levels under it, each with a back
    // buffer of its own. On Windows 98 SE it doesn't where a level has
    // none (`fixtures/probe-ddraw-attach-mipmap/`). One made with its
    // back buffers flips with those, which no probe has.
    let is_buffer = |st: &super::State, id: u32| {
        let s = st.surface(id);
        s.is_some_and(|s| s.caps[0] & DDSCAPS_FLIP != 0)
    };
    let st = &*state(cpu);
    let fronts = if s.attached.iter().any(|a| a.1 == 0 && is_buffer(st, a.0)) {
        vec![id]
    } else {
        levels_from(cpu, id)
    };
    let flippable = |cpu: &mut Cpu, id: u32| {
        let s = state(cpu).surface(id);
        s.is_some_and(|s| s.caps[0] & DDSCAPS_FRONTBUFFER != 0 && s.backbuffers != 0)
    };
    if !fronts.iter().all(|&front| flippable(cpu, front)) {
        return Some(DDERR_NOTFLIPPABLE);
    }
    let list = chain(cpu, id);
    let under: Vec<Vec<u32>> = fronts[1..].iter().map(|&front| chain(cpu, front)).collect();
    let all: Vec<u32> = list.iter().chain(under.iter().flatten()).copied().collect();
    for &m in &all {
        super::d3d::shadow::expose(cpu, m);
    }
    let target_id = if target != 0 {
        let Ok((_, t)) = surface_of(cpu, target) else {
            return Some(DDERR_INVALIDPARAMS);
        };
        // Any chain takes its own front buffer, and nothing moves.
        if !list.contains(&t) {
            return Some(DDERR_NOTFLIPPABLE);
        }
        Some(t)
    } else {
        None
    };
    // Surfaces attached to each other are restored one by one. With one
    // still lost, the flip would give its missing memory to another,
    // which isn't marked as lost.
    let lost = all
        .iter()
        .any(|&m| state(cpu).surface(m).is_some_and(|s| s.lost.get()));
    if lost {
        return Some(DDERR_SURFACELOST);
    }
    let busy = all
        .iter()
        .any(|&m| state(cpu).surface(m).is_some_and(|s| s.locked || s.dc != 0));
    if busy {
        return Some(DDERR_SURFACEBUSY);
    }
    if target_id == Some(id) {
        return Some(DD_OK);
    }
    if s.memory == MEM_CARD {
        // With swaps still waiting for their retraces, a flip that doesn't
        // wait fails, or waits for them if the thread only polls. One
        // that waits goes behind them, and the card's FIFO holds the
        // program up when it fills.
        if !wait
            && let Some(until) = voodoo::swaps_pending_until(cpu)
        {
            return still_to_show(cpu, until, false);
        }
        // The swap waits for its turn under the frame rate cap, the
        // thread with it whatever the flags (`frame_held`).
        let cmd = (flags & DDFLIP_NOVSYNC == 0) as u32;
        if let Some(until) = crate::win32::pace::card_check(cpu, cmd) {
            return frame_held(cpu, until);
        }
        // The card swaps its buffers; the surfaces keep theirs.
        voodoo::swap(cpu, flags & DDFLIP_NOVSYNC == 0);
        state(cpu).display.flip_polls = Default::default();
        // The card counts its swap as a frame (`Voodoo::swapped`) when
        // it makes it, which under a frame rate cap is a frame or more
        // later: counting the flip here as well would count it twice.
        for &m in &list {
            changed(cpu, m);
        }
        return Some(DD_OK);
    }
    // A flip shown at a frame waits for the frame of the last.
    let primary = s.is_primary();
    if primary
        && flags & DDFLIP_NOVSYNC == 0
        && let Some(pending) = display::flip_pending(cpu)
    {
        // Flip runs again when that frame begins: the call that ends the
        // wait stands for the polls until the frame, the last of which
        // flips.
        return still_to_show(cpu, pending, wait);
    }
    // A flip of the primary surface is a frame, which the frame rate cap
    // may hold back (`frame_held`): one waiting for the retrace shows
    // from the next frame of the display, one without it at once.
    if primary {
        let (timing, now) = display::timing(cpu);
        let vsync = flags & DDFLIP_NOVSYNC == 0;
        let at = if vsync { timing.next_display(now) } else { now };
        let at = match crate::win32::pace::check(cpu, at, vsync.then(|| timing.frame_ns())) {
            Ok(at) => at,
            Err(until) => return frame_held(cpu, until),
        };
        let display = &mut state(cpu).display;
        if vsync {
            display.flip_at = timing.next_display(now);
            display.flip_polls = Default::default();
        }
        crate::win32::pace::shown(cpu, at);
    }
    shown(cpu, id);
    // The pixels go round: each surface takes the next one's, and the
    // last the front buffer's.
    let order: Vec<u32> = match target_id {
        Some(t) => vec![id, t],
        None => list.clone(),
    };
    // A buffer in system memory that the flip brings to the front of the
    // primary surface's chain, which the display can't show, is copied
    // there instead (`copy_flip`): the front buffer stays the screen,
    // and only the others go round. A buffer in video memory is shown
    // where it is, and the front buffer takes its memory.
    let copies = primary
        && order.get(1).is_some_and(|&m| {
            state(cpu)
                .surface(m)
                .is_some_and(|s| s.memory == MEM_SYSTEM)
        });
    // An older build left the front buffer in system memory after some
    // flips of such a chain (a save state of G-Police made before #1830
    // was fixed), and the screen with one of the back buffers. A page
    // flip puts that right by itself. Before a copy, the front buffer
    // first trades memory with the buffer that has the screen, so that
    // the copy lands on what the display shows; with two back buffers
    // or more, the one brought to the front can be in system memory
    // while the front buffer still is.
    let front = state(cpu)
        .surface(id)
        .map_or((MEM_NONE, 0), |f| (f.memory, f.bits));
    if copies && front.0 != MEM_VIDEO {
        let screen = list.iter().find_map(|&m| {
            let b = state(cpu).surface(m)?;
            (b.memory == MEM_VIDEO).then_some((m, b.bits))
        });
        if let Some((m, bits)) = screen {
            if let Some(b) = surface(cpu, m) {
                (b.memory, b.bits) = front;
            }
            if let Some(f) = surface(cpu, id) {
                (f.memory, f.bits) = (MEM_VIDEO, bits);
            }
            changed(cpu, m);
        }
    }
    let first = if copies {
        copy_flip(cpu, id, order[1]);
        1
    } else {
        0
    };
    turn(cpu, &order[first..]);
    for buffers in &under {
        turn(cpu, buffers);
    }
    for &m in order.iter().chain(under.iter().flatten()) {
        changed(cpu, m);
    }
    if primary {
        let bits = state(cpu).surface(id).map_or(0, |s| s.bits);
        display::show(cpu, bits);
    }
    Some(DD_OK)
}

/// Each of `ring`'s surfaces takes the next one's memory, and the last
/// the first one's. The memory goes round with its layout and with
/// whether DirectDraw frees it: SetSurfaceDesc may have given one buffer
/// the program's memory, which the buffer that takes it mustn't free.
fn turn(cpu: &mut Cpu, ring: &[u32]) {
    let memory: Vec<(u32, u32, u32, bool)> = ring
        .iter()
        .filter_map(|&m| {
            let s = state(cpu).surface(m)?;
            Some((s.memory, s.bits, s.pitch, s.owns_bits))
        })
        .collect();
    for (i, &m) in ring.iter().enumerate() {
        let (memory, bits, pitch, owns_bits) = memory[(i + 1) % ring.len()];
        if let Some(s) = surface(cpu, m) {
            s.memory = memory;
            s.bits = bits;
            s.pitch = pitch;
            s.owns_bits = owns_bits;
        }
    }
}

/// A flip of the primary surface's chain that brings `next`, a buffer in
/// system memory, to the front (G-Police's software renderer asks for its
/// back buffer there): the front buffer, the screen at the start of video
/// memory, takes a copy of `next`'s pixels. The display shows video
/// memory only, so the front buffer can't take `next`'s memory as a page
/// flip does; it stays the screen, and the primary surface's Lock and DC
/// still draw on what is shown after the flip. DirectDraw emulates a flip
/// it can't make on the card with copies too: Wine's tests (`test_flip`)
/// accept, as `broken()`, Windows machines with their primary surface in
/// system memory that copy pixels between the chain's surfaces instead
/// of swapping them. What those machines leave in the back buffers
/// differs from a page flip and isn't copied here. The back buffers
/// still go round among themselves (`flip`): the last one takes `next`'s
/// memory, with the frame now on the screen, where a page flip would
/// leave it the frame shown before.
fn copy_flip(cpu: &mut Cpu, front: u32, next: u32) {
    let st = &*state(cpu);
    let (Some(to), Some(from)) = (st.surface(front).cloned(), st.surface(next).cloned()) else {
        return;
    };
    let len = (from.width.min(to.width) * from.bytes_per_pixel()) as usize;
    let mut pixels = vec![0u8; len * from.height.min(to.height) as usize];
    read_rows(cpu, &from, 0, len, &mut pixels);
    write_rows(cpu, &to, 0, len, &pixels);
}

/// FlipToGDISurface(this): the picture at the start of video memory,
/// GDI's, is shown again.
pub fn flip_to_gdi_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, dd) = hr!(super::directdraw::ddraw_of(cpu, args[0]));
    if super::directdraw::is_card(cpu, dd) {
        // GDI has nothing on the card.
        return Some(DD_OK);
    }
    let fronts = state(cpu).ids(|o| {
        o.owner == dd
            && o.surface
                .as_ref()
                .is_some_and(|s| s.is_primary() && s.backbuffers > 0)
    });
    for front in fronts {
        let list = chain(cpu, front);
        let gdi = list.iter().copied().find(|&m| {
            state(cpu)
                .surface(m)
                .is_some_and(|s| s.memory == MEM_VIDEO && s.bits == 0)
        });
        if let Some(g) = gdi
            && g != front
        {
            let a = state(cpu).surface(front).map(|s| (s.memory, s.bits));
            let b = state(cpu).surface(g).map(|s| (s.memory, s.bits));
            if let (Some(a), Some(b)) = (a, b) {
                if let Some(s) = surface(cpu, front) {
                    (s.memory, s.bits) = b;
                }
                if let Some(s) = surface(cpu, g) {
                    (s.memory, s.bits) = a;
                }
            }
        }
    }
    if display::owns_display(cpu) {
        display::show(cpu, 0);
    }
    Some(DD_OK)
}

/// GetGDISurface(this, out): the surface whose pixels GDI draws on.
pub fn get_gdi_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, dd) = hr!(super::directdraw::ddraw_of(cpu, this));
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let found = state(cpu)
        .ids(|o| {
            o.owner == dd
                && o.surface.as_ref().is_some_and(|s| {
                    s.memory == MEM_VIDEO && s.bits == 0 && s.caps[0] & DDSCAPS_FLIP != 0
                        || s.is_primary() && s.memory == MEM_VIDEO && s.bits == 0
                })
        })
        .first()
        .copied();
    let Some(id) = found else {
        cpu.bus.guest_write_32(out, 0);
        return Some(DDERR_NOTFOUND);
    };
    let version = state(cpu).surface(id).map_or(1, |s| s.version);
    Some(super::give(cpu, id, vtable_of(version), out))
}

// Color keys.

/// The key's place of a DDCKEY_ flag.
fn key_place(flags: u32) -> Option<usize> {
    match flags & !DDCKEY_COLORSPACE {
        DDCKEY_DESTOVERLAY => Some(KEY_DEST_OVERLAY),
        DDCKEY_DESTBLT => Some(KEY_DEST_BLT),
        DDCKEY_SRCOVERLAY => Some(KEY_SRC_OVERLAY),
        DDCKEY_SRCBLT => Some(KEY_SRC_BLT),
        _ => None,
    }
}

/// SetColorKey(this, flags, key).
pub fn set_color_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, flags, key] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(usable(cpu, this));
    if sublevel(cpu, vtable, id) {
        return Some(super::d3d::DDERR_NOTONMIPMAPSUBLEVEL);
    }
    // Windows 98 SE succeeds without changing any key when both
    // arguments are zero. Deer Hunter 3 uses this result when
    // preparing its cursor's surface.
    if flags == 0 && key == 0 {
        return Some(DD_OK);
    }
    let Some(place) = key_place(flags) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let value = if key != 0 {
        if !cpu.bus.guest_probe(key, 8, false) {
            return Some(DDERR_INVALIDPARAMS);
        }
        let low = cpu.bus.guest_read_32(key);
        let high = cpu.bus.guest_read_32(key + 4);
        Some(if flags & DDCKEY_COLORSPACE != 0 {
            (low, high)
        } else {
            (low, low)
        })
    } else {
        None
    };
    let Some(s) = surface(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    match value {
        Some(v) => {
            s.keys[place] = v;
            s.key_set |= 1 << place;
        }
        None => s.key_set &= !(1 << place),
    }
    Some(DD_OK)
}

/// GetColorKey(this, flags, key).
pub fn get_color_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, flags, key] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(usable(cpu, this));
    let Some(place) = key_place(flags) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    if flags & DDCKEY_COLORSPACE != 0 || key == 0 || !cpu.bus.guest_probe(key, 8, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let Some(s) = state(cpu).surface(id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if s.key_set & 1 << place == 0 {
        return Some(DDERR_NOCOLORKEY);
    }
    let (low, high) = s.keys[place];
    cpu.bus.guest_write_32(key, low);
    cpu.bus.guest_write_32(key + 4, high);
    Some(DD_OK)
}

// The palette and the clipper.

/// SetPalette(this, palette).
pub fn set_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, pal] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(usable(cpu, this));
    if sublevel(cpu, vtable, id) {
        return Some(super::d3d::DDERR_NOTONMIPMAPSUBLEVEL);
    }
    let Some(s) = state(cpu).surface(id).cloned() else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if pal != 0 {
        let palette_object = super::this(cpu, pal).filter(|&(v, _)| v == super::V_PALETTE);
        if palette_object.is_none() {
            return Some(DDERR_INVALIDPARAMS);
        }
    }
    if s.format.flags & DDPF_PALETTEINDEXED8 == 0 {
        return Some(DDERR_INVALIDPIXELFORMAT);
    }
    if pal != 0 {
        super::add_ref(cpu, pal);
    }
    if s.palette != 0 {
        super::release(cpu, s.palette);
    }
    if let Some(s) = surface(cpu, id) {
        s.palette = pal;
    }
    if pal != 0 && s.is_primary() {
        palette::show(cpu, pal);
    }
    Some(DD_OK)
}

/// GetPalette(this, out).
pub fn get_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(usable(cpu, this));
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let pal = state(cpu).surface(id).map_or(0, |s| s.palette);
    if pal == 0 {
        cpu.bus.guest_write_32(out, 0);
        return Some(DDERR_NOPALETTEATTACHED);
    }
    super::add_ref(cpu, pal);
    cpu.bus.guest_write_32(out, pal);
    Some(DD_OK)
}

/// SetClipper(this, clipper).
pub fn set_clipper(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, clipper] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(surface_of(cpu, this));
    if clipper != 0 {
        let ok = super::this(cpu, clipper).is_some_and(|(v, _)| v == super::V_CLIPPER);
        if !ok {
            return Some(DDERR_INVALIDPARAMS);
        }
        super::add_ref(cpu, clipper);
    }
    let old = state(cpu).surface(id).map_or(0, |s| s.clipper);
    if old != 0 {
        super::release(cpu, old);
    }
    if let Some(s) = surface(cpu, id) {
        s.clipper = clipper;
    }
    Some(DD_OK)
}

/// GetClipper(this, out).
pub fn get_clipper(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(surface_of(cpu, this));
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let clipper = state(cpu).surface(id).map_or(0, |s| s.clipper);
    if clipper == 0 {
        return Some(DDERR_NOCLIPPERATTACHED);
    }
    super::add_ref(cpu, clipper);
    cpu.bus.guest_write_32(out, clipper);
    Some(DD_OK)
}

// GDI.

const BI_BITFIELDS: u32 = 3;

/// The colors of an 8-bit surface for GDI: its palette's, the primary
/// surface's, or the display's.
fn gdi_colors(cpu: &mut Cpu, s: &Surface) -> Vec<u32> {
    let pal = if s.palette != 0 {
        s.palette
    } else {
        let primary = state(cpu)
            .ids(|o| {
                o.surface
                    .as_ref()
                    .is_some_and(|t| t.is_primary() && t.palette != 0)
            })
            .first()
            .copied();
        primary
            .and_then(|p| state(cpu).surface(p))
            .map_or(0, |t| t.palette)
    };
    if let Some(colors) = palette::colors(cpu, pal) {
        return colors;
    }
    screen::colors(cpu)
}

/// GetDC(this, out): a memory DC with a DIB section on the pixels.
pub fn get_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(usable(cpu, this));
    super::d3d::shadow::expose(cpu, id);
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let Some(s) = state(cpu).surface(id).cloned() else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if s.dc != 0 {
        return Some(DDERR_DCALREADYCREATED);
    }
    if s.locked {
        return Some(DDERR_SURFACEBUSY);
    }
    let gdi_format = s.format.flags & (DDPF_RGB | DDPF_PALETTEINDEXED8) != 0
        && s.format.flags & (DDPF_FOURCC | DDPF_ZBUFFER) == 0
        && [8, 16, 24, 32].contains(&s.format.bits);
    let at = if s.memory == MEM_CARD && gdi_format {
        // GDI draws through the card's linear frame buffer.
        Some(hr!(voodoo::lock(cpu, id, s.bits)))
    } else {
        address(cpu, &s)
    };
    let (true, Some(at)) = (gdi_format, at) else {
        cpu.bus.guest_write_32(out, 0);
        return Some(DDERR_CANTCREATEDC);
    };
    let bpp = s.format.bits;
    let colors = if bpp == 8 {
        gdi_colors(cpu, &s)
    } else {
        Vec::new()
    };
    // On Windows 98 SE, the DC of a 16-bit surface has a BI_BITFIELDS
    // DIB section with the 5-6-5 masks when the surface is 5-6-5, and a
    // BI_RGB one, which GDI draws as 5-5-5, for any other masks: GDI
    // writes white into an A4R4G4B4 texture as 7FFF. 24 and 32-bit
    // surfaces get BI_RGB sections too, and GetObject gives a BI_RGB
    // section's bit fields as 0 (fixtures/probe-getdc-16-bit).
    // Lemmings Revolution fills its A4R4G4B4 textures through GetDC and
    // converts them from 5-5-5 itself.
    let rgb565 = (s.format.r, s.format.g, s.format.b) == (0xF800, 0x07E0, 0x001F);
    let (compression, masks) = match bpp {
        16 if rgb565 => (BI_BITFIELDS, [0xF800, 0x07E0, 0x001F]),
        _ => (0, [0; 3]),
    };
    let mut header = vec![0u8; 40];
    let words = [
        40,
        s.width,
        (s.height as i32).wrapping_neg() as u32,
        1 | bpp << 16,
        compression,
        s.size(),
        0,
        0,
        colors.len() as u32,
        0,
    ];
    for (i, w) in words.iter().enumerate() {
        header[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
    }
    let bitmap = gdi32::Bitmap {
        width: s.width as i32,
        height: s.height as i32,
        bpp: bpp as u16,
        planes: 1,
        stride: s.pitch,
        dib: Some(gdi32::Dib {
            bits: at,
            header,
            colors,
            masks,
            top_down: true,
            compression,
            section: 0,
            offset: 0,
        }),
        ..gdi32::Bitmap::default()
    };
    let handle = gdi32::add(cpu, gdi32::Kind::Bitmap { bitmap });
    let hdc = gdi32::dc::create_compatible_dc(cpu, &[0]).unwrap_or(0);
    if handle == 0 || hdc == 0 {
        if handle != 0 {
            gdi32::delete_object_now(cpu, handle);
        }
        if s.memory == MEM_CARD {
            voodoo::unlock(cpu, s.bits);
        }
        cpu.bus.guest_write_32(out, 0);
        return Some(DDERR_CANTCREATEDC);
    }
    let old = gdi32::dc::select_object(cpu, &[hdc, handle]).unwrap_or(0);
    if let Some(s) = surface(cpu, id) {
        s.dc = hdc;
        s.dc_bitmap = handle;
        s.dc_old = old;
    }
    cpu.bus.guest_write_32(out, hdc);
    Some(DD_OK)
}

/// Let go of the surface `id`'s DC, if it has one; false if it had none.
fn end_dc(cpu: &mut Cpu, id: u32) -> bool {
    let Some(s) = state(cpu).surface(id).cloned() else {
        return false;
    };
    if s.dc == 0 {
        return false;
    }
    if s.dc_old != 0 {
        gdi32::dc::select_object(cpu, &[s.dc, s.dc_old]);
    }
    gdi32::dc::delete_dc(cpu, &[s.dc]);
    gdi32::delete_object_now(cpu, s.dc_bitmap);
    if s.memory == MEM_CARD {
        voodoo::unlock(cpu, s.bits);
    }
    if let Some(s) = surface(cpu, id) {
        s.dc = 0;
        s.dc_bitmap = 0;
        s.dc_old = 0;
    }
    true
}

/// ReleaseDC(this, dc).
pub fn release_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // Windows 98's DirectDraw releases the surface's DC whatever handle
    // it is given: Adrenix passes the address of its HDC variable, and
    // its cockpit surfaces would stay busy for good otherwise.
    let [this, _dc] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(surface_of(cpu, this));
    if !end_dc(cpu, id) {
        return Some(DDERR_NODC);
    }
    shown(cpu, id);
    changed(cpu, id);
    Some(DD_OK)
}

/// GetSurfaceFromDC(this, dc, out).
pub fn get_surface_from_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, dc, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, _) = hr!(super::directdraw::ddraw_of(cpu, this));
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(com::E_INVALIDARG);
    }
    cpu.bus.guest_write_32(out, 0);
    let found = state(cpu)
        .ids(|o| o.surface.as_ref().is_some_and(|s| s.dc == dc && dc != 0))
        .first()
        .copied();
    let Some(id) = found else {
        return Some(DDERR_NOTFOUND);
    };
    let wanted = if vtable == super::V_DD7 {
        V_SURFACE7
    } else {
        V_SURFACE1
    };
    Some(super::give(cpu, id, wanted, out))
}

// IDirectDrawSurface2 to 7.

/// GetDDInterface(this, out): the interface it was made through.
pub fn get_dd_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(surface_of(cpu, this));
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let (owner, creator) = state(cpu)
        .object(id)
        .map_or((0, 0), |o| (o.owner, o.creator));
    if owner == 0 || creator == 0 {
        return Some(DDERR_INVALIDOBJECT);
    }
    super::add_ref(cpu, creator);
    cpu.bus.guest_write_32(out, creator);
    Some(DD_OK)
}

/// PageLock and PageUnlock(this, flags): pages are always there.
pub fn page_lock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(surface_of(cpu, args[0]));
    Some(DD_OK)
}

/// SetSurfaceDesc(this, desc, flags): a system memory surface takes the
/// program's pixels.
pub fn set_surface_desc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, desc_at, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(surface_of(cpu, this));
    if flags != 0 {
        return Some(DDERR_INVALIDPARAMS);
    }
    let size = hr!(desc_size(cpu, desc_at, super::version(vtable)));
    let desc = Desc::read(cpu, desc_at, size);
    let Some(s) = state(cpu).surface(id).cloned() else {
        return Some(DDERR_INVALIDOBJECT);
    };
    // Only a system memory surface takes the program's memory: not one
    // in video memory, the primary surface or a managed texture, whatever
    // the description asks, as Wine's `test_set_surface_desc` finds on
    // Windows.
    if s.memory != MEM_SYSTEM || s.is_primary() || managed(cpu, id) {
        return Some(DDERR_INVALIDSURFACETYPE);
    }
    let allowed =
        DDSD_LPSURFACE | DDSD_PITCH | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT | DDSD_CAPS;
    if desc.flags & !allowed != 0 || desc.flags & DDSD_LPSURFACE == 0 || desc.surface == 0 {
        return Some(DDERR_INVALIDPARAMS);
    }
    if desc.flags & DDSD_CAPS != 0 && desc.caps[0] != 0 {
        return Some(DDERR_INVALIDCAPS);
    }
    let format = if desc.flags & DDSD_PIXELFORMAT != 0 {
        hr!(check_format(&desc.format, &s.caps))
    } else {
        s.format
    };
    let width = if desc.flags & DDSD_WIDTH != 0 {
        desc.width
    } else {
        s.width
    };
    let height = if desc.flags & DDSD_HEIGHT != 0 {
        desc.height
    } else {
        s.height
    };
    if width == 0 || height == 0 || width > 0x4000 || height > 0x4000 {
        return Some(DDERR_INVALIDPARAMS);
    }
    // A surface of a complex surface, a mipmap's level among them, takes
    // the program's memory for pixels of its own size and format: games
    // fill each level of a system memory mipmap this way before Load
    // (Demolition Racer's track). Windows lets it take another size too
    // (Wine's `test_set_surface_desc`, `todo_wine`); here, as in Wine, it
    // can't, since Load, the HALs and Flip take the chain's surfaces to
    // keep their sizes (#2207).
    if s.root != 0 || !s.children.is_empty() {
        if (width, height, format) != (s.width, s.height, s.format) {
            return Some(DDERR_INVALIDPARAMS);
        }
    } else {
        // One in a flipping chain or a mipmap that AddAttachedSurface
        // made takes no other memory at all on Windows 98 SE, whatever
        // the description says (`fixtures/probe-ddraw-attach-mipmap/`).
        let flips = s.caps[0] & DDSCAPS_FLIP != 0;
        let level = super::d3d::texture::next_level(cpu, id).is_some();
        if flips || level || !levels_above(cpu, id).is_empty() {
            return Some(DDERR_INVALIDCAPS);
        }
    }
    // A compressed surface's pitch is the size of its blocks, which
    // DDSD_PITCH doesn't set.
    let dxt = dxt_format(&format);
    let pitch = if let Some(dxt) = dxt {
        dxt.size(width, height) as u32
    } else if desc.flags & DDSD_PITCH != 0 {
        desc.pitch
    } else {
        // The program's memory, in system memory.
        pitch_of(width, format.bits, CHOSEN_PITCH_ALIGN)
    };
    // The program's memory has to hold the pixels: blits copy them whole.
    let size = if dxt.is_some() {
        pitch as u64
    } else {
        pitch as u64 * height as u64
    };
    if pitch < (width * format.bits).div_ceil(8)
        || size > MAX_GIVEN_BITS
        || !cpu.bus.guest_probe(desc.surface, size as usize, false)
    {
        return Some(DDERR_INVALIDPARAMS);
    }
    free_memory(cpu, id);
    if let Some(s) = surface(cpu, id) {
        s.memory = MEM_SYSTEM;
        s.bits = desc.surface;
        s.owns_bits = false;
        s.width = width;
        s.height = height;
        s.pitch = pitch;
        s.format = format;
    }
    changed(cpu, id);
    Some(DD_OK)
}

const DDSPD_IUNKNOWNPOINTER: u32 = 0x1;
const DDSPD_VOLATILE: u32 = 0x2;

/// SetPrivateData(this, tag, data, size, flags).
pub fn set_private_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, tag, data, size, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(surface_of(cpu, this));
    let Some(tag) = Guid::read(cpu, tag) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    if flags & !(DDSPD_IUNKNOWNPOINTER | DDSPD_VOLATILE) != 0 {
        return Some(DDERR_INVALIDPARAMS);
    }
    let bytes = if flags & DDSPD_IUNKNOWNPOINTER != 0 {
        if size != 4 || data == 0 {
            return Some(DDERR_INVALIDPARAMS);
        }
        // The data is the interface pointer itself, which it holds if it
        // is DirectDraw's.
        super::add_ref(cpu, data);
        data.to_le_bytes().to_vec()
    } else {
        if size > 0 && (data == 0 || !cpu.bus.guest_probe(data, size as usize, false)) {
            return Some(DDERR_INVALIDPARAMS);
        }
        let mut bytes = vec![0; size as usize];
        cpu.bus.guest_read_bytes(data, &mut bytes);
        bytes
    };
    remove_private(cpu, id, &tag.0);
    let uniqueness = state(cpu).surface(id).map_or(0, |s| s.uniqueness);
    if let Some(s) = surface(cpu, id) {
        s.private.push(Private {
            tag: tag.0.to_vec(),
            flags,
            data: bytes,
            uniqueness,
        });
    }
    Some(DD_OK)
}

/// Take the private data `tag` away, letting go of an interface it
/// holds: whether there was any.
fn remove_private(cpu: &mut Cpu, id: u32, tag: &[u8]) -> bool {
    let Some(s) = surface(cpu, id) else {
        return false;
    };
    let Some(i) = s.private.iter().position(|p| p.tag == tag) else {
        return false;
    };
    let p = s.private.remove(i);
    if p.flags & DDSPD_IUNKNOWNPOINTER != 0 && p.data.len() == 4 {
        let iface = u32::from_le_bytes([p.data[0], p.data[1], p.data[2], p.data[3]]);
        super::release(cpu, iface);
    }
    true
}

/// GetPrivateData(this, tag, buffer, size).
pub fn get_private_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, tag, buffer, size_at] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(surface_of(cpu, this));
    let Some(tag) = Guid::read(cpu, tag) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    if size_at == 0 || !cpu.bus.guest_probe(size_at, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let Some(s) = state(cpu).surface(id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    let uniqueness = s.uniqueness;
    let Some(p) = s.private.iter().find(|p| p.tag == tag.0).cloned() else {
        return Some(DDERR_NOTFOUND);
    };
    if p.flags & DDSPD_VOLATILE != 0 && p.uniqueness != uniqueness {
        return Some(super::DDERR_EXPIRED);
    }
    let room = cpu.bus.guest_read_32(size_at);
    cpu.bus.guest_write_32(size_at, p.data.len() as u32);
    if room < p.data.len() as u32 {
        return Some(DDERR_MOREDATA);
    }
    if !p.data.is_empty() {
        if buffer == 0 || !cpu.bus.guest_probe(buffer, p.data.len(), true) {
            return Some(DDERR_INVALIDPARAMS);
        }
        cpu.bus.guest_write_bytes(buffer, &p.data);
    }
    Some(DD_OK)
}

/// FreePrivateData(this, tag).
pub fn free_private_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(surface_of(cpu, args[0]));
    let Some(tag) = Guid::read(cpu, args[1]) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    Some(if remove_private(cpu, id, &tag.0) {
        DD_OK
    } else {
        DDERR_NOTFOUND
    })
}

/// GetUniquenessValue(this, out).
pub fn get_uniqueness_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(surface_of(cpu, args[0]));
    let value = state(cpu).surface(id).map_or(0, |s| s.uniqueness);
    if !com::write_out(cpu, args[1], value) {
        return Some(DDERR_INVALIDPARAMS);
    }
    Some(DD_OK)
}

/// ChangeUniquenessValue(this).
pub fn change_uniqueness_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(surface_of(cpu, args[0]));
    changed(cpu, id);
    Some(DD_OK)
}

/// Whether the surface `id` is a texture that DirectDraw manages:
/// SetPriority's and SetLOD's.
fn managed(cpu: &mut Cpu, id: u32) -> bool {
    state(cpu)
        .surface(id)
        .is_some_and(|s| s.caps[1] & (DDSCAPS2_TEXTUREMANAGE | DDSCAPS2_D3DTEXTUREMANAGE) != 0)
}

/// SetPriority(this, priority).
pub fn set_priority(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(surface_of(cpu, args[0]));
    if !managed(cpu, id) {
        return Some(DDERR_INVALIDOBJECT);
    }
    if let Some(s) = surface(cpu, id) {
        s.priority = args[1];
    }
    Some(DD_OK)
}

/// GetPriority(this, out).
pub fn get_priority(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(surface_of(cpu, args[0]));
    if !managed(cpu, id) {
        return Some(DDERR_INVALIDOBJECT);
    }
    let value = state(cpu).surface(id).map_or(0, |s| s.priority);
    if !com::write_out(cpu, args[1], value) {
        return Some(DDERR_INVALIDPARAMS);
    }
    Some(DD_OK)
}

/// SetLOD(this, lod).
pub fn set_lod(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(surface_of(cpu, args[0]));
    if !managed(cpu, id) {
        return Some(DDERR_INVALIDOBJECT);
    }
    if let Some(s) = surface(cpu, id) {
        s.lod = args[1];
    }
    Some(DD_OK)
}

/// GetLOD(this, out).
pub fn get_lod(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(surface_of(cpu, args[0]));
    if !managed(cpu, id) {
        return Some(DDERR_INVALIDOBJECT);
    }
    let value = state(cpu).surface(id).map_or(0, |s| s.lod);
    if !com::write_out(cpu, args[1], value) {
        return Some(DDERR_INVALIDPARAMS);
    }
    Some(DD_OK)
}

/// The rectangle of a surface.
pub fn bounds(s: &Surface) -> gdi32::Rect {
    gdi32::Rect::new(0, 0, s.width as i32, s.height as i32)
}

/// A rectangle a method was given, or the whole surface without one;
/// `DDERR_INVALIDRECT` if it is empty or reaches out of the surface.
pub fn rect_in(cpu: &mut Cpu, s: &Surface, at: u32) -> Result<gdi32::Rect, u32> {
    if at == 0 {
        return Ok(bounds(s));
    }
    if !cpu.bus.guest_probe(at, 16, false) {
        return Err(DDERR_INVALIDPARAMS);
    }
    let r = gdi32::Rect::read(cpu, at);
    if r.left < 0
        || r.top < 0
        || r.left >= r.right
        || r.top >= r.bottom
        || r.right > s.width as i32
        || r.bottom > s.height as i32
    {
        return Err(DDERR_INVALIDRECT);
    }
    Ok(r)
}

crate::state_fields!(Private {
    tag,
    flags,
    data,
    uniqueness
});
crate::state_fields!(Surface {
    caps,
    width,
    height,
    pitch,
    format,
    memory,
    bits,
    owns_bits,
    lost,
    locked,
    dc,
    dc_bitmap,
    dc_old,
    keys,
    key_set,
    palette,
    clipper,
    attached,
    root,
    children,
    version,
    backbuffers,
    mipmaps,
    private,
    uniqueness,
    priority,
    lod,
    gamma
});

#[cfg(test)]
#[path = "heap_tests.rs"]
mod heap_tests;

#[cfg(test)]
mod attach_tests {
    use super::*;

    const PLAIN: u32 = DDSCAPS_SYSTEMMEMORY | DDSCAPS_OFFSCREENPLAIN;
    const TEXTURE: u32 = DDSCAPS_SYSTEMMEMORY | DDSCAPS_TEXTURE;
    const MIPMAP: u32 = TEXTURE | DDSCAPS_MIPMAP;

    /// A 64x64 surface in system memory, as CreateSurface makes it.
    fn made(caps: u32) -> Surface {
        Surface {
            caps: [caps, 0, 0, 0],
            width: 64,
            height: 64,
            format: rgb_format(16),
            memory: MEM_SYSTEM,
            mipmaps: u32::from(caps & DDSCAPS_MIPMAP != 0),
            ..Surface::default()
        }
    }

    fn add(cpu: &mut Cpu, surface: Surface) -> u32 {
        let object = Object {
            surface: Some(surface),
            ..Object::default()
        };
        super::super::add_object(cpu, object)
    }

    /// The surface `other` attached to `id`, its interface not a real
    /// one.
    fn link(cpu: &mut Cpu, id: u32, other: u32) {
        surface(cpu, id).unwrap().attached.push((other, 1));
        recount_levels(cpu, id);
    }

    /// Two mipmaps attached to each other, where neither is a level of
    /// the other: a cube map's face isn't one of a plain mipmap. The
    /// count went round between them for good.
    #[test]
    fn counting_levels_ends_where_mipmaps_hold_each_other() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut face = made(MIPMAP);
        face.caps[1] = DDSCAPS2_CUBEMAP | DDSCAPS2_CUBEMAP_POSITIVEX;
        let face = add(&mut cpu, face);
        let mipmap = add(&mut cpu, made(MIPMAP));
        link(&mut cpu, face, mipmap);
        link(&mut cpu, mipmap, face);
        for id in [face, mipmap] {
            assert_eq!(surface(&mut cpu, id).unwrap().mipmaps, 1);
        }
    }

    /// Flip swaps the memory of the two surfaces, so a mipmap whose
    /// levels can lie in its block of memory doesn't flip with another
    /// texture, and nor do two whose pixels don't fit each other's.
    #[test]
    fn textures_flip_only_where_their_memory_can_be_swapped() {
        let texture = made(TEXTURE);
        let flips = |a: &Surface, b: &Surface| attach_kinds(a, b, false, true);
        assert_eq!(flips(&texture, &texture), Some(true));
        let top = Surface {
            children: vec![9],
            ..made(MIPMAP)
        };
        let level = Surface {
            root: 9,
            ..made(MIPMAP)
        };
        let deeper = Surface {
            format: rgb_format(32),
            ..made(TEXTURE)
        };
        for other in [top, level, deeper] {
            assert_eq!(flips(&texture, &other), Some(false));
            assert_eq!(flips(&other, &texture), Some(false));
        }
        // One that flips already: a texture takes no third, and a plain
        // surface does. It goes into no other chain. A duplicate of it
        // is in no chain and takes none.
        for (caps, third) in [(TEXTURE, None), (PLAIN, Some(true))] {
            let front = made(caps | DDSCAPS_FLIP | DDSCAPS_FRONTBUFFER);
            assert_eq!(flips(&front, &made(caps)), third);
            assert_eq!(flips(&made(caps), &front), None);
            assert_eq!(attach_kinds(&front, &made(caps), false, false), None);
        }
    }

    /// A surface flips with its own back buffer alone, whatever else is
    /// attached to it, and the two have the caps they had before once
    /// they are apart: a back buffer of a primary surface was made as
    /// one.
    #[test]
    fn a_chain_is_the_front_buffer_and_its_own_back_buffer() {
        for primary in [false, true] {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            let (front_caps, back_caps) = match primary {
                true => (DDSCAPS_PRIMARYSURFACE, DDSCAPS_BACKBUFFER),
                false => (PLAIN, PLAIN),
            };
            let front = Surface {
                backbuffers: 1,
                ..made(front_caps | DDSCAPS_FLIP | DDSCAPS_FRONTBUFFER)
            };
            let front = add(&mut cpu, front);
            let back = made(back_caps | DDSCAPS_FLIP | DDSCAPS_BACKBUFFER);
            let others = add(&mut cpu, back.clone());
            let back = add(&mut cpu, back);
            link(&mut cpu, front, back);
            link(&mut cpu, front, others);
            assert_eq!(chain(&mut cpu, front), [front, back]);
            // The back buffer is attached to one that is no front.
            let third = add(&mut cpu, made(PLAIN));
            link(&mut cpu, third, back);
            assert_eq!(next_buffer(state(&mut cpu), third), None);
            unchain(&mut cpu, front, back);
            assert_eq!(next_buffer(state(&mut cpu), front), None);
            assert_eq!(surface(&mut cpu, front).unwrap().caps[0], front_caps);
            assert_eq!(surface(&mut cpu, back).unwrap().caps[0], back_caps);
        }
    }
}

#[cfg(test)]
mod is_lost_tests {
    use super::*;
    use iced_x86::code_asm::*;

    /// The id IsLost's code traps with is its own.
    #[test]
    fn is_lost_traps_to_is_lost() {
        let dll = super::super::dll_index();
        let index = stubs::DLLS[dll]
            .apis
            .iter()
            .position(|a| a.name == "Surface_IsLost")
            .unwrap();
        assert_eq!(IS_LOST_ID, stubs::id(dll, index));
    }

    /// Interfaces 4 KB and 8 KB apart, as Beasts and Bumpkins' sprites'
    /// are, have slots of their own, and the slot's mask is the code's.
    #[test]
    fn is_lost_slots_fold_in_the_high_bits() {
        let slots: Vec<u32> = [0xB9_D120, 0xB9_E120, 0xB9_F920, 0xB9_D128]
            .iter()
            .map(|&p| is_lost_slot(p))
            .collect();
        for (i, a) in slots.iter().enumerate() {
            assert!(slots[i + 1..].iter().all(|b| b != a), "{slots:X?}");
        }
        assert!((0..1 << 20).all(|p| is_lost_slot(p * 8) < IS_LOST_SLOTS * 4));
    }

    /// The bytes of IsLost are the instructions their comments list,
    /// assembled, and the fixups are where the cache's address goes.
    #[test]
    fn is_lost_is_its_listing() {
        let mut a = CodeAssembler::new(32).unwrap();
        let mut miss = a.create_label();
        a.mov(eax, dword_ptr(esp + 4)).unwrap();
        a.test(eax, eax).unwrap();
        a.je(miss).unwrap();
        a.test(al, 1).unwrap();
        a.jne(miss).unwrap();
        a.mov(ecx, eax).unwrap();
        a.shr(ecx, 10).unwrap();
        a.xor(ecx, eax).unwrap();
        a.shr(ecx, 3).unwrap();
        a.and(ecx, 0x3FF).unwrap();
        a.mov(ecx, dword_ptr(ecx * 4 + 0x1234_5678)).unwrap();
        a.xor(ecx, eax).unwrap();
        a.cmp(ecx, 1).unwrap();
        a.ja(miss).unwrap();
        a.neg(ecx).unwrap();
        a.and(ecx, DDERR_SURFACELOST as i32).unwrap();
        a.mov(eax, ecx).unwrap();
        a.ret_1(4).unwrap();
        a.set_label(&mut miss).unwrap();
        a.db(&crate::win32::trap(IS_LOST_ID)).unwrap();
        a.ret_1(4).unwrap();
        let mut listed = IS_LOST.to_vec();
        for fixup in IS_LOST_FIXUPS {
            let at = fixup.at..fixup.at + 4;
            assert_eq!(listed[at.clone()], [0; 4]);
            listed[at].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        }
        assert_eq!(a.assemble(0).unwrap(), listed);
    }
}
