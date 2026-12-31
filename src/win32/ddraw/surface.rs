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
use super::links::{self, Links};
use super::{
    DD_OK, DDERR_CANNOTATTACHSURFACE, DDERR_CANNOTDETACHSURFACE, DDERR_CANTCREATEDC,
    DDERR_CANTDUPLICATE, DDERR_DCALREADYCREATED, DDERR_INVALIDCAPS, DDERR_INVALIDOBJECT,
    DDERR_INVALIDPARAMS, DDERR_INVALIDPIXELFORMAT, DDERR_INVALIDRECT, DDERR_INVALIDSURFACETYPE,
    DDERR_MOREDATA, DDERR_NOCLIPPERATTACHED, DDERR_NOCOLORKEY, DDERR_NOCOOPERATIVELEVELSET,
    DDERR_NODC, DDERR_NOEXCLUSIVEMODE, DDERR_NOOVERLAYHW, DDERR_NOPALETTEATTACHED,
    DDERR_NOTAOVERLAYSURFACE, DDERR_NOTEXTUREHW, DDERR_NOTFLIPPABLE, DDERR_NOTFOUND,
    DDERR_NOTLOCKED, DDERR_OUTOFVIDEOMEMORY, DDERR_PRIMARYSURFACEALREADYEXISTS,
    DDERR_SURFACEALREADYATTACHED, DDERR_SURFACEBUSY, DDERR_SURFACELOST, DDERR_SURFACENOTATTACHED,
    DDERR_WRONGMODE, Format, Object, V_SURFACE1, V_SURFACE3, V_SURFACE4, V_SURFACE7, display,
    palette, state, voodoo,
};
use super::system_lock::{self, Woken};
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
const DDSCAPS_OWNDC: u32 = 0x4_0000;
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
/// is, and where in it the pixels start. Most blocks measured on Windows
/// 98 SE fit the pixels' size and 8 bytes, with the pixels at
/// `(block + 8) & !7`. The smallest levels of a mipmap had larger ones, and
/// a few kinds blocks of the pixels alone
/// (fixtures/probe-ddraw-surface-range). How Windows works them out isn't
/// known.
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
    /// The surfaces attached to it.
    pub attached: Links,
    /// The root of the complex surface it is part of, or 0; the root
    /// has the others.
    pub root: u32,
    pub children: Vec<u32>,
    /// The version of the interfaces it was made through: 1, 4 or 7.
    pub version: u32,
    /// The number of back buffers CreateSurface made with it.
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
    /// The DDSCAPS_BACKBUFFER it was made with, which it gets back when
    /// it flips no more (`links`).
    pub made: crate::savestate::Since<{ super::links::LINKS_SAVED }, u32>,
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
        if self.backbuffers > 0 {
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
            backbuffers: self.backbuffers,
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
/// (`asks_system`), the system memory is a block of the process heap.
fn allocate(cpu: &mut Cpu, id: u32, in_heap: bool) -> Result<(), u32> {
    let Some(s) = state(cpu).surface(id).cloned() else {
        return Err(DDERR_INVALIDOBJECT);
    };
    let size = s.size();
    let card = on_card(cpu, id);
    if !card && !in_heap && (s.is_primary() || s.caps[0] & DDSCAPS_SYSTEMMEMORY == 0) {
        display::ensure_mode(cpu);
    }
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
        let row = match dxt_format(&s.format) {
            Some(dxt) => dxt.row_bytes(s.width) as u32,
            None => s.pitch,
        };
        let bits = alloc_heap(cpu, size, row).ok_or(com::E_OUTOFMEMORY)?;
        (MEM_SYSTEM, bits)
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

/// Whether `desc`, a program's, asks for system memory. Windows 98 SE has
/// the pixels of every such surface measured in blocks of the process's
/// default heap: plain off-screen ones at each size and depth, textures
/// (compressed ones and those allocated on load too), each level of a
/// mipmap, the faces of a cube map, the buffers of a flip chain, Z
/// buffers, render targets, and those that name system memory alone
/// (fixtures/probe-ddraw-surface-range). M.I.A.: Missing in Action reads
/// the row after a texture's last one. Surfaces that didn't ask for
/// system memory and are there all the same have pages of their own, as
/// what Windows does for them wasn't measured: those that video memory
/// had no room for, managed textures, and compressed ones asked for
/// without a memory.
fn asks_system(desc: &Desc) -> bool {
    desc.caps[0] & DDSCAPS_SYSTEMMEMORY != 0
}

/// A surface's `size` bytes of pixels in a block of the running
/// process's heap, zeroed: their address, or None when there is no
/// memory. The `row` bytes after them can be read and written, as after
/// every uncompressed texture that fixtures/probe-ddraw-surface-range made
/// on Windows 98 SE. The block has a range of the heap to itself
/// (`Heap::adopt`), which is this DirectDraw's own choice: Windows 98 SE
/// has it among the heap's other blocks. With a range of its own, every
/// page and address of a surface goes back when it is released, as those
/// of a surface with pages of its own do, and no page is given back in a
/// range other blocks use. The bytes after the pixels are the heap's, as
/// after any block, and so are the two pages in front of them.
fn alloc_heap(cpu: &mut Cpu, size: u32, row: u32) -> Option<u32> {
    use crate::win32::heap::Heap;
    let len = size.checked_add(HEAP_EXTRA)?;
    let committed = Heap::alone_len(len.checked_add(row)?)?;
    let range = crate::win32::kernel32::alloc_pages(cpu, committed)?;
    match crate::win32::with_process(cpu, |p, _| p.heap.adopt(&p.memory, range, len)) {
        Some(block) => Some((block + HEAP_EXTRA) & !7),
        None => {
            crate::win32::kernel32::free_pages(cpu, range);
            None
        }
    }
}

/// Free the pixels at `bits` that a surface has in system memory: their
/// block of the running process's heap with its range (`alloc_heap`),
/// or the pages they have. A block's pixels start `HEAP_EXTRA` bytes in;
/// pixels with pages of their own start at a multiple of 64 KB.
fn free_system(cpu: &mut Cpu, bits: u32) {
    let block = bits.wrapping_sub(HEAP_EXTRA);
    let range = crate::win32::with_process(cpu, |p, _| {
        let range = p.heap.alone_base(block)?;
        p.heap.disown(range).then_some(range)
    });
    crate::win32::kernel32::free_pages(cpu, range.unwrap_or(bits));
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
/// HAL took for its copies of textures. The flips still to show went with
/// the old mode's picture, and hold no surface of the new one
/// (`held_by_flip`).
pub fn video_memory_lost(cpu: &mut Cpu) {
    display::forget_flip(cpu);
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

/// A surface that goes while locked lets go of the system's lock, and a
/// card surface of Glide's lock on its buffer, which would keep every
/// card surface busy after it.
fn end_lock(cpu: &mut Cpu, id: u32) {
    system_lock::release(cpu, id);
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
        && !display::glide_picture(cpu)
    {
        display::show(cpu, 0);
    }
    let (held, others) = links::dissolve(state(cpu), id);
    for iface in held {
        super::release(cpu, iface);
    }
    for other in others {
        recount_levels(cpu, other);
    }
    for held in [s.palette, s.clipper] {
        if held != 0 {
            super::release(cpu, held);
        }
    }
    if s.is_primary() && s.palette != 0 && !s.lost.get() {
        palette::unshow(cpu, id);
    }
    for p in &s.private {
        if p.flags & DDSPD_IUNKNOWNPOINTER != 0 && p.data.len() == 4 {
            let iface = u32::from_le_bytes([p.data[0], p.data[1], p.data[2], p.data[3]]);
            super::release(cpu, iface);
        }
    }
    for child in s.children {
        super::destroy(cpu, child);
    }
}

// CreateSurface.

/// What a pitch the program gives has to be a multiple of.
const PITCH_ALIGN: u32 = 4;

/// What the pitch DirectDraw chooses is a multiple of: Windows 98 SE
/// rounds the rows of an offscreen plain surface, a texture or a z-buffer
/// of 16 or 32 bits in system memory up to 8 bytes in modes of every
/// depth, and those of a surface in the S3 ViRGE's video memory too
/// (`fixtures/probe-ddraw-sysmem-pitch`,
/// `fixtures/probe-ddraw-text-surface`). Cabela's Big Game Hunter 4 copies
/// a sprite surface into a buffer whose rows it takes to be that long.
const CHOSEN_PITCH_ALIGN: u32 = 8;

/// What the rows of a system memory surface are rounded up to when its
/// caps don't say what it is: `UNNAMED_CAPS` are all it has
/// (`fixtures/probe-ddraw-text-surface`). Midtown Madness makes one with
/// DDSCAPS_SYSTEMMEMORY alone for each of its race's texts at 16 bits, and
/// reads its rows as if they had no padding.
const UNNAMED_PITCH_ALIGN: u32 = 4;

/// The caps that the probe found with `UNNAMED_PITCH_ALIGN`: 3DDEVICE and
/// OWNDC, alone or both, and BACKBUFFER, alone or with one of them. The
/// three together, and other caps without OFFSCREENPLAIN, TEXTURE or
/// ZBUFFER, haven't been probed.
const UNNAMED_CAPS: u32 =
    DDSCAPS_SYSTEMMEMORY | DDSCAPS_3DDEVICE | DDSCAPS_OWNDC | DDSCAPS_BACKBUFFER;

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

/// What the rows of a surface with the caps `caps` that is in system memory
/// are rounded up to. The probe has 8, 16, 24 and 32 bits.
fn system_align(caps: u32) -> u32 {
    if caps & DDSCAPS_SYSTEMMEMORY != 0 && caps & !UNNAMED_CAPS == 0 {
        UNNAMED_PITCH_ALIGN
    } else {
        CHOSEN_PITCH_ALIGN
    }
}

/// What DirectDraw rounds the rows of a surface with `caps` up to when it
/// chooses the pitch: `THREEDFX_TEXTURE_PITCH_ALIGN` for a texture headed
/// for the 3dfx device's (`card`) texture memory or a Banshee's or
/// Voodoo3's video memory, `UNNAMED_PITCH_ALIGN` for a system memory
/// surface that no cap says the use of, else `CHOSEN_PITCH_ALIGN`. The
/// Banshee's test is `card_memory`'s, which decides whether `in_place`
/// sees the texture. A managed texture is in system memory. A texture put
/// in system memory because the card's memory is full keeps the rows it
/// was given.
fn chosen_align(cpu: &Cpu, caps: &[u32; 4], managed: bool, card: bool) -> u32 {
    let video_texture =
        caps[0] & (DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY) == DDSCAPS_TEXTURE && !managed;
    if video_texture && (card || screen::is_card(cpu)) {
        THREEDFX_TEXTURE_PITCH_ALIGN
    } else {
        system_align(caps[0])
    }
}

/// The DXT format of a compressed pixel format.
pub fn dxt_format(f: &Format) -> Option<dxt::Format> {
    if f.flags & DDPF_FOURCC == 0 {
        return None;
    }
    dxt::Format::from_fourcc(f.fourcc)
}

/// Whether a surface in system memory with `caps` takes the format `f`
/// on a desktop of `bits` a pixel, as Windows 98 SE with DirectX 8.0a
/// answers (`fixtures/probe-ddraw-attach-mipmap/`, ddmip6.c): a texture
/// takes any, an offscreen plain surface any that isn't compressed (6.1
/// also refuses 4444), and every other kind the desktop's only on a
/// desktop of 8 bits, and 555 only on one of 16. Which format the probe's
/// 16-bit desktop had isn't logged (#4479), so 565, the desktop's here,
/// is taken too. No log has 24 or 32 bits, where every format that isn't
/// compressed is taken.
fn plain_takes(f: &Format, caps: &[u32; 4], bits: u32) -> bool {
    if caps[0] & DDSCAPS_SYSTEMMEMORY == 0 || caps[0] & (DDSCAPS_TEXTURE | DDSCAPS_ZBUFFER) != 0 {
        return true;
    }
    if caps[0] & DDSCAPS_OFFSCREENPLAIN != 0 || bits > 16 {
        return f.flags & DDPF_FOURCC == 0;
    }
    if bits == 16 {
        let x555 = Format {
            r: 0x7C00,
            g: 0x03E0,
            ..rgb_format(16)
        };
        return *f == rgb_format(16) || *f == x555;
    }
    *f == rgb_format(bits)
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

/// A depth buffer of 16 bits for Retained Mode, with the caps `place` for
/// where it goes: its id.
pub fn make_depth(
    cpu: &mut Cpu,
    dd: u32,
    [width, height]: [u32; 2],
    place: u32,
) -> Result<u32, u32> {
    let level = super::directdraw::ddraw(cpu, dd).map_or(0, |d| d.level);
    let desc = Desc {
        flags: DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_ZBUFFERBITDEPTH,
        width,
        height,
        mipmaps: 16,
        caps: [DDSCAPS_ZBUFFER | place, 0, 0, 0],
        ..Desc::default()
    };
    Ok(make(cpu, dd, 1, level, &desc)?[0])
}

/// `make`, for CreateSurface with `program`: the pixels of a surface
/// that asks for system memory (`asks_system`) are then in the process
/// heap, except on the 3dfx device. The surfaces' own caps can't tell:
/// those put in system memory because video memory is full, and Direct3D
/// 8's image surfaces, have the same ones.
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
    // IDirectDraw makes a back or a front buffer on its own, to be
    // attached to another later (AddAttachedSurface), and the later
    // versions don't. It makes none that is both, or a plain surface made
    // as a back buffer, or that is complex without flipping
    // (`fixtures/probe-ddraw-attach-mipmap/`, ddmip6.c).
    let front_back = caps[0] & (DDSCAPS_FRONTBUFFER | DDSCAPS_BACKBUFFER);
    let flips = caps[0] & (DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP) != 0;
    let back = front_back & DDSCAPS_BACKBUFFER != 0;
    if back && (flips || caps[0] & DDSCAPS_OFFSCREENPLAIN != 0)
        || front_back == DDSCAPS_FRONTBUFFER | DDSCAPS_BACKBUFFER
        || front_back != 0 && !flips && (version > 1 || caps[0] & DDSCAPS_COMPLEX != 0)
        || front_back != 0 && version >= 7
        || caps[1] & DDSCAPS2_VOLUME != 0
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
            display::ensure_mode(cpu);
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
                None => {
                    let f = check_format(&desc.format, &caps)?;
                    let desktop = display::current(cpu).2;
                    if !card && !plain_takes(&f, &caps, desktop) {
                        return Err(DDERR_INVALIDPIXELFORMAT);
                    }
                    f
                }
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
        made: crate::savestate::Since(caps[0] & DDSCAPS_BACKBUFFER),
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
    let mut pairs = Vec::new();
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
        pairs.extend(tops[1..].iter().rev().map(|&top| (0, top)));
        pairs.extend(chains);
    } else {
        for level in 1..levels {
            list.push(sublevel(&base, level));
        }
        pairs.extend((1..list.len()).map(|i| (i - 1, i)));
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
        if i > 0
            && let Some(s) = surface(cpu, id)
        {
            s.root = root;
        }
    }
    if let Some(s) = surface(cpu, root) {
        s.children = ids[1..].to_vec();
    }
    links::make_complex(state(cpu), &ids, &pairs, flip);
    if flip && caps[0] & DDSCAPS_PRIMARYSURFACE != 0 {
        // What the display card's driver does with its flips goes by this
        // (`display::flips_always_wait`).
        let with = match caps[0] & DDSCAPS_3DDEVICE {
            0 => "without",
            _ => "with",
        };
        cpu.bus.log_string(&format!(
            "[W32] DDRAW: flip chain {width}x{height}x{} of {backbuffers} back buffers, \
             {with} DDSCAPS_3DDEVICE",
            format.bits
        ));
    }
    // Their pixels: video memory, unless there is none and they didn't
    // ask for it.
    let wants_video = caps[0] & DDSCAPS_VIDEOMEMORY != 0;
    let texture = caps[0] & DDSCAPS_TEXTURE != 0;
    let in_heap = program && !card && asks_system(desc);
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
    // Nothing is attached to the copy, and it is attached to nothing. On
    // Windows 98 SE it keeps the caps of a surface that flips, and one of
    // a mipmap has a mipmap count of 0
    // (`fixtures/probe-ddraw-attach-mipmap/`).
    let copy = Surface {
        attached: Links::default(),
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

/// Whether the surface `id` is lost.
pub fn lost(cpu: &mut Cpu, id: u32) -> bool {
    state(cpu).surface(id).is_some_and(|s| s.lost.get())
}

/// Give the lost surface `id` system memory of its own for a lock, and
/// leave it lost: what is written there is never drawn. The surface, or
/// None if there is no room.
pub fn stand_in_memory(cpu: &mut Cpu, id: u32) -> Option<Surface> {
    let s = state(cpu).surface(id).cloned()?;
    if s.memory != MEM_NONE {
        return Some(s);
    }
    let bits = crate::win32::kernel32::alloc_pages(cpu, s.size())?;
    let s = surface(cpu, id)?;
    (s.memory, s.bits, s.owns_bits) = (MEM_SYSTEM, bits, true);
    Some(s.clone())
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
/// calls Rust each time. The code answers from a cache in DDRAW's
/// variables of the interfaces it was asked about (`is_lost_slot`): a
/// slot holds `this` when the answer was DD_OK and `this | 1` when it was
/// DDERR_SURFACELOST, in one dword, so that another thread filling the
/// slot between two reads can't pair one interface with another's answer.
/// NULL, an odd pointer, and an interface the slot doesn't hold trap to
/// `is_lost`, which answers and fills the slot. The code never reads
/// through `this`, so a pointer that isn't an interface gets the answer
/// the trap gives it.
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

const DDLOCK_WAIT: u32 = 0x1;
const DDLOCK_DONOTWAIT: u32 = 0x4000;

/// Lock(this, rect, desc, flags, event): `lock`, with the system's lock
/// held while it waits for a flip.
pub fn lock_call(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let result = lock(cpu, args);
    system_lock::call_ended(cpu, result)
}

fn lock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, rect_at, desc_at, flags, _] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(surface_of(cpu, this));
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
    if let Some(until) = held_by_flip(cpu, id) {
        // The Voodoo3's driver makes Lock of a texture wait whatever its
        // flags (`fixtures/probe-flip-pending`).
        let wait = s.caps[0] & DDSCAPS_TEXTURE != 0 && screen::is_card(cpu)
            || waits(vtable, flags, DDLOCK_WAIT, DDLOCK_DONOTWAIT);
        // A Lock refused for a flip leaves no address
        // (`fixtures/probe-flip-pending`).
        cpu.bus.guest_write_32(desc_at + 0x24, 0);
        return still_to_show(cpu, until, Waits::holding(wait));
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
    system_lock::hold(cpu, id, flags);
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
    let freed = system_lock::release(cpu, id);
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
    system_lock::done(cpu, freed)
}

const DDGBS_CANBLT: u32 = 0x1;
const DDGBS_ISBLTDONE: u32 = 0x2;

/// GetBltStatus(this, flags): every blit is done when Blt returns. For
/// DDGBS_CANBLT it says of a surface that a flip holds what a blit to it
/// would, as S3's drivers do (`fixtures/probe-flip-pending`).
pub fn get_blt_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(surface_of(cpu, args[0]));
    match args[1] {
        DDGBS_CANBLT => drawing_held(cpu, id, false).unwrap_or(Some(DD_OK)),
        DDGBS_ISBLTDONE => Some(DD_OK),
        _ => Some(DDERR_INVALIDPARAMS),
    }
}

const DDGFS_CANFLIP: u32 = 0x1;
const DDGFS_ISFLIPDONE: u32 = 0x2;

/// GetFlipStatus(this, flags): DDERR_WASSTILLDRAWING while the last flip of
/// the surface's chain is still to show, for DDGFS_CANFLIP and
/// DDGFS_ISFLIPDONE alike. That is a flip of the primary surface's chain
/// that waits for its frame, or a swap of the 3D-only card's that waits for
/// its retrace; the flips of other chains show at once. (On the card, a
/// Flip that waits (`waits`) still goes ahead then: its swap goes behind
/// the pending one.) Where the display card refuses no flip of the chain
/// they always count as done (`display::flips_always_wait`). A thread that
/// does nothing but call it again waits for the flip (`still_to_show`).
/// DDGFS_CANFLIP also fails with DDERR_SURFACEBUSY while a surface of the
/// chain is locked or has a DC, as Flip does, and a lost surface gives
/// DDERR_SURFACELOST. A surface that doesn't flip gives DD_OK for both, on
/// Windows 98 SE with DirectX 6.1 and 8.0a (`DDMIP6.EXE` in
/// `fixtures/probe-ddraw-attach-mipmap/`): a plain surface, a texture, a
/// mipmap and its level. The primary surface without back buffers, which no
/// log has, keeps DDERR_NOTFLIPPABLE.
pub fn get_flip_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(usable(cpu, args[0]));
    if args[1] != DDGFS_CANFLIP && args[1] != DDGFS_ISFLIPDONE {
        return Some(DDERR_INVALIDPARAMS);
    }
    let Some((caps, memory)) = state(cpu).surface(id).map(|s| (s.caps[0], s.memory)) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if caps & DDSCAPS_FLIP == 0 {
        let primary = caps & DDSCAPS_PRIMARYSURFACE != 0;
        return Some(if primary { DDERR_NOTFLIPPABLE } else { DD_OK });
    }
    if args[1] == DDGFS_CANFLIP {
        let busy = links::ring(state(cpu), id)
            .iter()
            .any(|&m| state(cpu).surface(m).is_some_and(|s| s.locked || s.dc != 0));
        if busy {
            return Some(DDERR_SURFACEBUSY);
        }
    }
    // The flip chains are looked for only with a flip still to show. A
    // card that refuses no flip of this one says they are done.
    let pending = if memory == MEM_CARD {
        voodoo::swaps_pending_until(cpu)
    } else {
        display::flip_unshown(cpu).filter(|_| {
            let st = &*state(cpu);
            let front = links::front_of(st, id).unwrap_or(id);
            let shown = st.surface(front).filter(|f| f.is_primary()).cloned();
            shown.is_some_and(|f| !display::flips_always_wait(cpu, &f))
        })
    };
    match pending {
        Some(until) => still_to_show(cpu, until, Waits::No),
        None => Some(DD_OK),
    }
}

/// Whether a call that has to wait does so, through the interface
/// `vtable` with `flags`: through IDirectDrawSurface7 unless the flags
/// have `dont`, through the older interfaces only with `wait`.
pub fn waits(vtable: usize, flags: u32, wait: u32, dont: u32) -> bool {
    if vtable == V_SURFACE7 {
        flags & dont == 0
    } else {
        flags & wait != 0
    }
}

/// Until when Lock or GetDC of surface `id` has to wait for the primary
/// surface's flips, or fail if it isn't to wait.
///
/// Until the retrace that shows one begins, the Voodoo3's driver holds the
/// textures and the surfaces with DDSCAPS_3DDEVICE, of the chain or not,
/// the buffer that is still on the screen and the front one, which the flip
/// has yet to show. A flip it refuses meanwhile makes it hold the buffer
/// that was to be shown instead of the one on the screen
/// (`display::flip_refused_to`). At 16 bits a chain made with
/// DDSCAPS_3DDEVICE holds every surface in video memory
/// (`fixtures/probe-flip-chains`). A surface in system memory is the
/// program's own. S3's drivers hold the buffer that is still on the screen,
/// from blits to it and 3D drawing too (`drawing_held`).
///
/// The ToadForce holds the front buffer alone, which is a choice and no
/// card's behaviour: no GeForce was probed, and each driver that was holds
/// the buffer still on the screen, S3's that one alone. Here the display
/// goes over to the front buffer at the flip and no longer reads the other,
/// so nothing drawn there can show. A wait for it would cost a game that
/// asks for it early in each picture (Jane's F/A-18, a GetDC) the rest of
/// the display's frame each time. The next flip still waits for this one.
/// A primary surface without back buffers, which another DirectDraw object
/// can have beside the chain that flips, isn't held: no probe has that
/// case. The other cards, which weren't probed either, hold none.
fn held_by_flip(cpu: &mut Cpu, id: u32) -> Option<u64> {
    let s = state(cpu).surface(id)?;
    let (memory, bits, caps) = (s.memory, s.bits, s.caps[0]);
    if memory != MEM_VIDEO {
        return None;
    }
    if display::flips_as_s3(cpu) {
        let (leaving, until) = display::leaving(cpu)?;
        return (bits == leaving).then_some(until);
    }
    let card = screen::is_card(cpu);
    if !card && !screen::is_toadforce(cpu) {
        return None;
    }
    let (leaving, until) = display::leaving(cpu)?;
    if card && caps & (DDSCAPS_TEXTURE | DDSCAPS_3DDEVICE) != 0 {
        return Some(until);
    }
    let cpu = &*cpu;
    let st = &cpu.bus.win32.ddraw;
    let front = links::front_of(st, id);
    let front = front.filter(|&f| st.surface(f).is_some_and(Surface::is_primary));
    if !card {
        return (front == Some(id)).then_some(until);
    }
    if front.is_some() && (front == Some(id) || bits == leaving) {
        return Some(until);
    }
    let chain = match front {
        Some(f) => st.surface(f),
        None => exclusive_primary(st),
    }?;
    display::flips_always_wait(cpu, chain).then_some(until)
}

/// Whether a call waits for a flip still to show, and with the system's
/// lock held or not.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Waits {
    No,
    Freely,
    Holding,
}

impl Waits {
    /// For a method of DirectDraw's.
    fn holding(wait: bool) -> Self {
        if wait { Self::Holding } else { Self::No }
    }
}

/// The primary surface of the DirectDraw object in exclusive mode, which is
/// the one that flips.
fn exclusive_primary(st: &super::State) -> Option<&Surface> {
    let owner = st.display.exclusive;
    let primary = |s: &&Surface| s.is_primary() && s.memory == MEM_VIDEO;
    let owned = st.objects.iter().flatten().filter(|o| o.owner == owner);
    owned.filter_map(|o| o.surface.as_ref()).find(primary)
}

/// What a blit to surface `id`, or 3D drawing on it, comes to while a flip
/// of the primary surface holds it, with `wait` for one that waits. None if
/// it can go ahead. An S3 holds them as it does Lock (`held_by_flip`). The
/// Voodoo3's driver takes them at once, and the other cards do here.
pub fn drawing_held(cpu: &mut Cpu, id: u32, wait: bool) -> Option<Option<u32>> {
    if !display::flips_as_s3(cpu) {
        return None;
    }
    let until = held_by_flip(cpu, id)?;
    let waits = if wait { Waits::Freely } else { Waits::No };
    Some(still_to_show(cpu, until, waits))
}

/// A call of Flip, GetFlipStatus, Lock or GetDC, or one that draws, that
/// finds the last flip still to show until `until`, by the clock's
/// nanoseconds. With `Waits::No` it fails with DDERR_WASSTILLDRAWING,
/// unless the thread does nothing but call again (`display::Polls`); then,
/// as with the others, the thread waits until `until` and the call runs
/// again, standing for the polls until then. No flip of another thread
/// fails on the real cards while a Lock waits (`fixtures/probe-flip-
/// pending`), so a Lock here takes the surface only after its wait. It
/// waits again if there is a new flip by then, which takes a thread of a
/// higher priority that flips before this one runs.
///
/// The waiting thread holds the system's lock in DirectDraw's own calls
/// (`fixtures/probe-ddraw-system-lock`), so another's Flip can't go first.
fn still_to_show(cpu: &mut Cpu, until: u64, waits: Waits) -> Option<u32> {
    if waits == Waits::No && !display::flip_poll_failed(cpu) {
        display::flip_refused(cpu);
        return Some(super::DDERR_WASSTILLDRAWING);
    }
    if waits == Waits::Holding {
        system_lock::hold_in_call(cpu);
    }
    let until = display::flip_awaited(cpu, until);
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
    system_lock::let_go_in_call(cpu);
    crate::win32::pace::wait(cpu, until, DD_OK)
}

// Attached surfaces.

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
    let mut above = links::linked_to(state(cpu), id);
    above.retain(|&top| super::d3d::texture::next_level(cpu, top) == Some(id));
    above
}

/// The surface `id` has another level under it, or one less: if it is a
/// mipmap, count its levels again, and those of each mipmap above it.
/// `add_attached_surface` takes no level that is larger than the mipmap,
/// nor a second of its size the other way round, so no mipmap is under
/// itself, and this ends.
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

/// Whether the DirectDraw object of the surface `id` has exclusive mode.
fn exclusive(cpu: &mut Cpu, id: u32) -> bool {
    let dd = state(cpu).object(id).map_or(0, |o| o.owner);
    let level = super::directdraw::ddraw(cpu, dd).map_or(0, |d| d.level);
    level & super::directdraw::DDSCL_EXCLUSIVE != 0
}

/// How AddAttachedSurface joins two surfaces.
enum Join {
    /// `b` is the next level of the mipmap `a`.
    Level,
    /// One is the other's depth buffer.
    Depth,
    /// The two flip.
    Flip,
    /// A texture and a plain surface: nothing but the link.
    Other,
}

/// What AddAttachedSurface makes of the surface `a`, the id `id`, and
/// `b`, which is to be attached to it, or the error. Windows 98 SE does
/// this with DirectX 6.1 and 8.0a, on an S3 ViRGE and a Voodoo3
/// (`fixtures/probe-ddraw-attach-mipmap/`).
fn pair(cpu: &mut Cpu, id: u32, a: &Surface, b: &Surface) -> Result<Join, u32> {
    let is = |s: &Surface, cap: u32| s.caps[0] & cap != 0;
    let same = |cap: u32| is(a, cap) == is(b, cap);
    let sized = (a.width, a.height) == (b.width, b.height);
    let on_card = a.memory == MEM_CARD || b.memory == MEM_CARD;
    let no = Err(DDERR_CANNOTATTACHSURFACE);
    // A primary surface takes others in exclusive mode only, as
    // CreateSurface has it. The 3D-only card is always in that mode.
    if a.is_primary() && !on_card && !exclusive(cpu, id) {
        return Err(DDERR_NOEXCLUSIVEMODE);
    }
    let st = &*state(cpu);
    if is(b, DDSCAPS_ZBUFFER) {
        // A depth buffer goes on a texture in video memory whatever the
        // two sizes, and the device then draws into the texture with the
        // depth buffer's pixels at the texture's: RenderWare games such as
        // Zanzarah give their texture targets the screen's depth buffer,
        // still attached to the back buffer. Other surfaces, a texture in
        // system memory among them, take only one of their own size, and
        // a surface takes one depth buffer. DirectX 7 on Windows 98 SE
        // does this with 3dfx's Voodoo3 drivers 4.11.01.1151 and
        // 4.12.01.0666. One in video memory goes on no surface in system
        // memory.
        let texture = is(a, DDSCAPS_TEXTURE) && !is(a, DDSCAPS_SYSTEMMEMORY);
        let has = |l: &links::Link| st.surface(l.to()).is_some_and(|z| is(z, DDSCAPS_ZBUFFER));
        let apart = is(a, DDSCAPS_SYSTEMMEMORY) && !is(b, DDSCAPS_SYSTEMMEMORY);
        if is(a, DDSCAPS_ZBUFFER) || a.attached.iter().any(has) || apart || !(sized || texture) {
            return no;
        }
        return Ok(Join::Depth);
    }
    if !same(DDSCAPS_SYSTEMMEMORY) {
        return no;
    }
    if is(a, DDSCAPS_ZBUFFER) {
        return if sized { Ok(Join::Depth) } else { no };
    }
    // Panzer Commander makes each level of a texture in system memory and
    // attaches it to the one above.
    if is(a, DDSCAPS_MIPMAP) && is(b, DDSCAPS_MIPMAP) {
        let fits = b.width <= a.width && b.height <= a.height;
        let has = super::d3d::texture::next_level(cpu, id).is_some();
        return if fits && !has { Ok(Join::Level) } else { no };
    }
    if !same(DDSCAPS_TEXTURE) {
        return Ok(Join::Other);
    }
    // One that flips already goes into no other ring, and a texture that
    // flips takes no third. A duplicate of a surface that flips has its
    // caps and is in no ring.
    let flips = is(a, DDSCAPS_FLIP);
    let full = flips && (is(a, DDSCAPS_TEXTURE) || !links::in_ring(st, id));
    if !sized || is(b, DDSCAPS_FLIP) || full {
        return no;
    }
    // The card swaps its own buffers, so a back buffer alone flips there,
    // with a front buffer that doesn't yet.
    if on_card {
        let both = a.memory == b.memory;
        let back = is(b, DDSCAPS_BACKBUFFER) && !is(a, DDSCAPS_BACKBUFFER) && !flips;
        return Ok(if both && back { Join::Flip } else { Join::Other });
    }
    Ok(Join::Flip)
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
    // IDirectDrawSurface7 attaches depth buffers only. An older interface
    // of the same surface attaches the rest too.
    if super::version(vtable) >= 7 && b.caps[0] & DDSCAPS_ZBUFFER == 0 {
        return Some(DDERR_CANNOTATTACHSURFACE);
    }
    let st = &*state(cpu);
    if let Some(link) = links::find(st, id, other_id)
        && (links::named_by(st, link, other) || !links::joins_mipmaps(st, id, other_id))
    {
        return Some(DDERR_SURFACEALREADYATTACHED);
    }
    let join = hr!(pair(cpu, id, &a, &b));
    // Two mipmaps of one size could go round in a ring. Windows makes one
    // and never comes back from the call; here it is refused, since
    // nothing that walks a mipmap's levels would come out of it.
    if matches!(join, Join::Level) && levels_from(cpu, other_id).contains(&id) {
        return Some(DDERR_CANNOTATTACHSURFACE);
    }
    super::add_ref(cpu, other);
    links::add(state(cpu), id, other_id, other, matches!(join, Join::Flip));
    recount_levels(cpu, other_id);
    recount_levels(cpu, id);
    Some(DD_OK)
}

/// DeleteAttachedSurface(this, flags, surface).
pub fn delete_attached_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, _, other] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(surface_of(cpu, this));
    // NULL takes every surface that the program attached away
    // (`fixtures/probe-ddraw-attach-mipmap/`, ddmip7.c).
    if other == 0 {
        let own = state(cpu).surface(id).map_or(vec![], |s| s.attached.0.clone());
        for link in own.iter().filter(|l| !l.implicit()) {
            detach(cpu, id, link.to());
        }
        return Some(DD_OK);
    }
    let Ok((other_vtable, other_id)) = surface_of(cpu, other) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let st = &*state(cpu);
    let Some(link) = links::find(st, id, other_id) else {
        return Some(DDERR_SURFACENOTATTACHED);
    };
    // The first version's interface doesn't find a level that a program
    // attached by the third or fourth ones of both surfaces, with DirectX
    // 8.0a (6.1 gives DDERR_INVALIDPARAMS). No log has a level's third or
    // fourth attached by the first one of the mipmap above: it goes by
    // the level's here.
    let hidden = vtable == V_SURFACE1 && matches!(other_vtable, V_SURFACE3 | V_SURFACE4);
    let level = links::joins_mipmaps(st, id, other_id);
    if level && (!link.implicit() && hidden || !links::named_by(st, link, other)) {
        return Some(DDERR_SURFACENOTATTACHED);
    }
    // The links that DirectDraw made stay: a part of a complex surface,
    // and the front buffer that the last one of a ring has attached.
    if link.implicit() {
        return Some(DDERR_CANNOTDETACHSURFACE);
    }
    detach(cpu, id, other_id);
    Some(DD_OK)
}

/// Take the surface `other`, which the program attached, from `id`.
fn detach(cpu: &mut Cpu, id: u32, other: u32) {
    let held = links::remove(cpu, id, other);
    recount_levels(cpu, id);
    for iface in held {
        super::release(cpu, iface);
    }
}

/// The surfaces attached to the surface `id` whose caps have all of
/// `caps`.
pub fn attached_matching(cpu: &mut Cpu, id: u32, caps: &[u32; 4]) -> Vec<u32> {
    let st = &*state(cpu);
    let attached = st.surface(id).map(|s| s.attached.as_slice());
    let ids = attached.unwrap_or_default().iter().map(|l| l.to());
    ids.filter(|&a| {
        st.surface(a)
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

/// Flip(this, target, flags): `flip`, with the system's lock held while it
/// waits for the last one.
pub fn flip_call(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let result = flip_waiting(cpu, args, false, Waits::Holding);
    system_lock::call_ended(cpu, result)
}

/// Flip(this, target, flags): the front buffer takes the pixels of the back
/// buffer (or of `target`), the back buffers the next ones', and the last
/// the front buffer's. A primary front buffer is shown from the next frame;
/// a back buffer in system memory is copied to it instead (`copy_flip`),
/// and shows at once. With a flip still to show, it waits for that frame if
/// the display card refuses none of the chain's
/// (`display::flips_always_wait`), and else if its flags say so (`waits`),
/// or fails; a thread that calls it again and again with nothing else in
/// between waits too (`display::Polls`). DirectX 7's ddraw.h has the flags at
/// DDFLIP_DONOTWAIT. On the 3D-only card the card swaps its buffers at a
/// retrace, and a flip that doesn't wait fails the same way while a swap
/// waits.
pub fn flip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    flip_waiting(cpu, args, false, Waits::Freely)
}

/// `flip` for Direct3D 8's Present, which waits for the last one only as
/// its flags say: what it does with flips still to show wasn't probed.
pub fn flip_for_present(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    flip_waiting(cpu, args, true, Waits::Freely)
}

/// `flip`, or Direct3D 8's Present (`presents`), which waits in the way
/// `how` says.
fn flip_waiting(cpu: &mut Cpu, args: &[u32], presents: bool, how: Waits) -> Option<u32> {
    let [this, target, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(usable(cpu, this));
    let wait = waits(vtable, flags, DDFLIP_WAIT, DDFLIP_DONOTWAIT);
    let Some(s) = state(cpu).surface(id).cloned() else {
        return Some(DDERR_INVALIDOBJECT);
    };
    // A mipmap flips with the levels under it, each the front buffer of a
    // ring of its own: where one has no back buffer, none flips. Those of
    // a complex mipmap made with back buffers go with them.
    let levels = match s.root == 0 && s.backbuffers > 0 {
        true => vec![id],
        false => levels_from(cpu, id),
    };
    let st = &*state(cpu);
    if levels.iter().any(|&l| links::front_of(st, l) != Some(l)) {
        return Some(DDERR_NOTFLIPPABLE);
    }
    if s.is_primary() && !exclusive(cpu, id) && s.memory != MEM_CARD {
        return Some(DDERR_NOEXCLUSIVEMODE);
    }
    let st = &*state(cpu);
    let list = links::ring(st, id);
    let under: Vec<Vec<u32>> = levels[1..].iter().map(|&l| links::ring(st, l)).collect();
    let all: Vec<u32> = list.iter().chain(under.iter().flatten()).copied().collect();
    for &m in &all {
        super::d3d::shadow::expose(cpu, m);
    }
    let target_id = if target != 0 {
        let Ok((_, t)) = surface_of(cpu, target) else {
            return Some(DDERR_INVALIDPARAMS);
        };
        if !list.contains(&t) {
            return Some(DDERR_NOTFLIPPABLE);
        }
        Some(t)
    } else {
        None
    };
    // Surfaces attached to each other are lost and restored one by one.
    let st = &*state(cpu);
    let any = |f: &dyn Fn(&Surface) -> bool| all.iter().any(|&m| st.surface(m).is_some_and(f));
    if any(&|s| s.lost.get()) {
        return Some(DDERR_SURFACELOST);
    }
    if any(&|s| s.locked || s.dc != 0) {
        return Some(DDERR_SURFACEBUSY);
    }
    // Any ring takes its own front buffer as the target, and nothing
    // moves.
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
            return still_to_show(cpu, until, Waits::No);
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
    let primary = s.is_primary();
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
    // A flip shown at a frame waits until the display has the picture of
    // the last, whatever its flags on a card that refuses none of the
    // chain's. On the others it does so only if the last is still to show,
    // and fails or waits as its flags say, unless it is a copy: with S3's
    // drivers that is done when Flip returns, and none is refused. The
    // Voodoo3 has shown the last once the retrace has begun, or if that was
    // a copy, and the flip only waits then. A flip with DDFLIP_NOVSYNC
    // fails or waits there too with one still to show.
    let none_refused = display::flips_always_wait(cpu, &s);
    let refuses = screen::is_card(cpu) && !none_refused;
    let pending = match refuses {
        true => display::flip_unshown(cpu),
        false => display::flip_pending(cpu),
    };
    let always_waits = none_refused && !presents
        || copies && display::flips_as_s3(cpu)
        || refuses && pending.is_none();
    let vsync = flags & DDFLIP_NOVSYNC == 0 || display::flips_as_s3(cpu);
    let checks = match vsync {
        true => always_waits || pending.is_some(),
        false => refuses && !presents && pending.is_some(),
    };
    if primary
        && checks
        && let Some(taken) = display::picture_pending(cpu).max(pending)
    {
        // Flip runs again when the display has that picture: the call that
        // ends the wait stands for the polls until then, the last of which
        // flips.
        let waits = wait || always_waits;
        if refuses && !waits && !presents {
            let to = order.get(1).and_then(|&m| state(cpu).surface(m));
            if let Some(to) = to.map(|s| s.bits) {
                display::flip_refused_to(cpu, to);
            }
        }
        return still_to_show(cpu, taken, if waits { how } else { Waits::No });
    }
    // A flip of the primary surface is a frame, which the frame rate cap
    // may hold back (`frame_held`): one waiting for the retrace shows
    // from the next frame of the display, one without it at once.
    if primary {
        let (timing, now) = display::timing(cpu);
        let at = if vsync { timing.next_display(now) } else { now };
        let at = match crate::win32::pace::check(cpu, at, vsync.then(|| timing.frame_ns())) {
            Ok(at) => at,
            Err(until) => return frame_held(cpu, until),
        };
        if vsync {
            display::flipped(cpu, s.bits, copies);
        }
        crate::win32::pace::shown(cpu, at);
        cpu.bus.vga.page_flips += 1;
    }
    shown(cpu, id);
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

/// Each of `ring`'s surfaces takes the next one's pixels, and the last
/// the first one's. Each keeps its own size and depth; a pitch goes with
/// its memory, which SetSurfaceDesc may have given one buffer.
///
/// Windows gives each the next one's memory, so two of different depths
/// read and write past the smaller one's end. Where the surfaces' sizes or
/// formats differ, or a mipmap level lies in its top level's block
/// (`shares_block`), the bytes go round here instead, as many as both
/// have.
fn turn(cpu: &mut Cpu, ring: &[u32]) {
    let st = &*state(cpu);
    let of = |m: &u32| st.surface(*m).cloned();
    let buffers: Vec<Surface> = ring.iter().filter_map(of).collect();
    let [first, ..] = &buffers[..] else {
        return;
    };
    let alike = |s: &Surface| {
        let complex = s.root != 0 || !s.children.is_empty();
        let shape = |s: &Surface| (s.width, s.height, s.format);
        shape(s) == shape(first) && !(shares_block(s) && complex)
    };
    if buffers.iter().all(alike) {
        for (i, &m) in ring.iter().enumerate() {
            let from = &buffers[(i + 1) % buffers.len()];
            if let Some(s) = surface(cpu, m) {
                (s.memory, s.bits, s.owns_bits) = (from.memory, from.bits, from.owns_bits);
                s.pitch = from.pitch;
            }
        }
        return;
    }
    let mut pixels = Vec::new();
    for s in &buffers {
        let mut bytes = vec![0; s.size() as usize];
        read_bytes(cpu, s, 0, &mut bytes);
        pixels.push(bytes);
    }
    for (i, s) in buffers.iter().enumerate() {
        let from = &pixels[(i + 1) % buffers.len()];
        write_bytes(cpu, s, 0, &from[..from.len().min(s.size() as usize)]);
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
/// GDI's, is shown again. Where that takes a flip, S3's drivers make it as
/// any other: it waits for the last one, and holds the buffer that it takes
/// off the screen (`fixtures/probe-flip-pending`).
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
                .is_some_and(|s| s.is_primary() && s.attached.iter().any(|l| l.flips()))
    });
    for front in fronts {
        let list = links::ring(state(cpu), front);
        let gdi = list.iter().copied().find(|&m| {
            state(cpu)
                .surface(m)
                .is_some_and(|s| s.memory == MEM_VIDEO && s.bits == 0)
        });
        if let Some(g) = gdi
            && g != front
        {
            let waits = display::flips_as_s3(cpu);
            if waits && let Some(until) = display::flip_pending(cpu) {
                return still_to_show(cpu, until, Waits::Freely);
            }
            let a = state(cpu).surface(front).map(|s| (s.memory, s.bits));
            let b = state(cpu).surface(g).map(|s| (s.memory, s.bits));
            if let (Some(a), Some(b)) = (a, b) {
                if let Some(s) = surface(cpu, front) {
                    (s.memory, s.bits) = b;
                }
                if let Some(s) = surface(cpu, g) {
                    (s.memory, s.bits) = a;
                }
                if waits {
                    display::flipped(cpu, a.1, false);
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
    if s.is_primary() && pal != 0 {
        palette::show(cpu, pal);
    } else if s.is_primary() && s.palette != 0 {
        palette::unshow(cpu, id);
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

/// GetDC(this, out): `get_dc_waiting`, with the system's lock held while it
/// waits for a flip.
pub fn get_dc_call(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let result = get_dc_waiting(cpu, args);
    system_lock::call_ended(cpu, result)
}

/// GetDC(this, out): `get_dc`, once no flip holds the surface any more
/// (`held_by_flip`). It has no flags, and waits through every interface.
/// The probe tried the first and IDirectDrawSurface7.
fn get_dc_waiting(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(usable(cpu, args[0]));
    let taken = |s: &Surface| s.locked || s.dc != 0;
    if !state(cpu).surface(id).is_some_and(taken)
        && let Some(until) = held_by_flip(cpu, id)
    {
        return still_to_show(cpu, until, Waits::Holding);
    }
    get_dc(cpu, args)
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
    system_lock::hold(cpu, id, 0);
    cpu.bus.guest_write_32(out, hdc);
    Some(DD_OK)
}

/// Let go of the surface `id`'s DC, if it has one: who that let go on, as
/// `system_lock::release` gives it, or None if it had none.
fn end_dc(cpu: &mut Cpu, id: u32) -> Option<Woken> {
    let s = state(cpu).surface(id).cloned()?;
    if s.dc == 0 {
        return None;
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
    Some(system_lock::release(cpu, id))
}

/// ReleaseDC(this, dc).
pub fn release_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let freed = hr!(let_dc_go(cpu, args));
    system_lock::done(cpu, freed)
}

/// ReleaseDC's work: what `system_lock::done` needs at the end of the call.
pub fn let_dc_go(cpu: &mut Cpu, args: &[u32]) -> Result<Woken, u32> {
    // Windows 98's DirectDraw releases the surface's DC whatever handle
    // it is given: Adrenix passes the address of its HDC variable, and
    // its cockpit surfaces would stay busy for good otherwise.
    let [this, _dc] = args[..] else {
        return Err(DDERR_INVALIDPARAMS);
    };
    let (_, id) = surface_of(cpu, this)?;
    let freed = end_dc(cpu, id).ok_or(DDERR_NODC)?;
    shown(cpu, id);
    changed(cpu, id);
    Ok(freed)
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
        let format = hr!(check_format(&desc.format, &s.caps));
        // The formats CreateSurface refuses for such a surface are refused
        // here too (DDGIVE.EXE of `fixtures/probe-ddraw-text-surface`, in
        // a 16-bit mode).
        if !plain_takes(&format, &s.caps, display::current(cpu).2) {
            return Some(DDERR_INVALIDPIXELFORMAT);
        }
        format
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
    // A mipmap that isn't part of a complex one takes no memory of the
    // program's on Windows 98 SE, attached to another or not, also for
    // its own size and format (`fixtures/probe-ddraw-attach-mipmap/`).
    if s.caps[0] & (DDSCAPS_MIPMAP | DDSCAPS_COMPLEX) == DDSCAPS_MIPMAP {
        return Some(DDERR_INVALIDCAPS);
    }
    // A surface of a complex surface, a mipmap's level among them, takes
    // the program's memory for its pixels: games fill each level of a
    // system memory mipmap this way before Load (Demolition Racer's
    // track). A mipmap's level takes another size too on Windows 98 SE
    // (`fixtures/probe-ddraw-attach-mipmap/`), and Load and the HALs stop
    // at a level that doesn't fit the one above. What another format
    // does, and another size in a chain that flips, hasn't been tried
    // there: they are turned down.
    if s.root != 0 || !s.children.is_empty() {
        let resized = (width, height) != (s.width, s.height);
        if format != s.format || resized && s.caps[0] & DDSCAPS_MIPMAP == 0 {
            return Some(DDERR_INVALIDPARAMS);
        }
    } else if s.caps[0] & DDSCAPS_FLIP != 0 {
        // One that flips takes no other memory at all on Windows 98 SE,
        // whatever the description says
        // (`fixtures/probe-ddraw-attach-mipmap/`).
        return Some(DDERR_INVALIDCAPS);
    }
    // A compressed surface's pitch is the size of its blocks, which
    // DDSD_PITCH doesn't set.
    let dxt = dxt_format(&format);
    // On Windows 98 SE a width needs a pitch and a pitch a width, and the
    // pitch is a multiple of 4. A surface whose description has no pitch
    // keeps its own, another format or height given or not. The probe
    // (`fixtures/probe-ddraw-text-surface`, DDGIVE.EXE) has no compressed
    // surfaces.
    // Windows lets rows overlap when the pitch is shorter than them. The
    // blits here copy whole rows, so a pitch given like that is refused,
    // and one kept, which another format made too short, is chosen anew.
    let given = |flag| desc.flags & flag != 0;
    let aligned = !given(DDSD_PITCH) || desc.pitch.is_multiple_of(PITCH_ALIGN);
    if dxt.is_none() && (given(DDSD_WIDTH) != given(DDSD_PITCH) || !aligned) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let least = (width * format.bits).div_ceil(8);
    let pitch = if let Some(dxt) = dxt {
        dxt.size(width, height) as u32
    } else if desc.flags & DDSD_PITCH != 0 {
        desc.pitch
    } else if dxt_format(&s.format).is_none() && s.pitch >= least {
        s.pitch
    } else {
        pitch_of(width, format.bits, system_align(s.caps[0]))
    };
    // The program's memory has to hold the pixels: blits copy them whole.
    let size = if dxt.is_some() {
        pitch as u64
    } else {
        pitch as u64 * height as u64
    };
    if pitch < least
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
    gamma,
    made
});

#[cfg(test)]
#[path = "heap_tests.rs"]
mod heap_tests;

#[cfg(test)]
mod attach_tests {
    use super::*;

    const MIPMAP: u32 = DDSCAPS_SYSTEMMEMORY | DDSCAPS_TEXTURE | DDSCAPS_MIPMAP;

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
        links::add(state(cpu), id, other, 8, false);
        recount_levels(cpu, other);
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

    /// The copy that DuplicateSurface makes of a mipmap counts no level
    /// until it is attached, under another mipmap too: then it counts
    /// itself, and the one above both. Each stayed one short, so the
    /// HALs took the one above for a texture without attached levels.
    #[test]
    fn a_copy_attached_under_a_mipmap_counts_itself() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let top = add(&mut cpu, made(MIPMAP));
        let mut copy = made(MIPMAP);
        copy.mipmaps = 0;
        let copy = add(&mut cpu, copy);
        link(&mut cpu, top, copy);
        for (id, levels) in [(top, 2), (copy, 1)] {
            assert_eq!(surface(&mut cpu, id).unwrap().mipmaps, levels);
        }
    }

    /// The level that a complex mipmap was made with is named by the
    /// interface of the version that made it, and not by another one, as
    /// on Windows 98 SE: AddAttachedSurface then answers as for any
    /// second level.
    #[test]
    fn a_complex_mipmaps_own_level_is_named_by_its_own_interface() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let top = add(&mut cpu, made(MIPMAP));
        let level = add(&mut cpu, made(MIPMAP));
        links::make_complex(state(&mut cpu), &[top, level], &[(0, 1)], false);
        let (first, fourth) = (0x1000, 0x2000);
        for (vtable, address) in [(V_SURFACE1, first), (V_SURFACE4, fourth)] {
            let iface = super::super::Iface {
                vtable: vtable as u32,
                address,
                ..Default::default()
            };
            state(&mut cpu)
                .object_mut(level)
                .unwrap()
                .ifaces
                .push(iface);
        }
        let st = state(&mut cpu);
        let link = links::find(st, top, level).unwrap();
        assert!(links::named_by(st, link, first));
        assert!(!links::named_by(st, link, fourth));
        assert!(links::joins_mipmaps(st, top, level));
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
