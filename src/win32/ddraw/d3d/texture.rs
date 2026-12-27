//! Textures: IDirect3DTexture and 2, interfaces of a surface, and
//! IDirect3DDevice7's Load. A texture is a surface with DDSCAPS_TEXTURE;
//! a device names it by a handle (GetHandle) in Direct3D 5's render
//! state TEXTUREHANDLE and in execute buffers.
//!
//! Load copies a texture's pixels, palette and color keys into another,
//! level by level of their mipmaps, stretching a level of another size,
//! and between cube maps face by face. IDirect3DDevice7's Load is
//! ported from Wine's device.c.

use super::super::dxt_blt::{self, Plan};
use super::super::links;
use super::super::palette::DDPCAPS_ALPHA;
use super::super::surface::{
    self, DDSCAPS_VIDEOMEMORY, DDSCAPS2_CUBEMAP as CUBEMAP,
    DDSCAPS2_CUBEMAP_POSITIVEX as CUBEMAP_POSITIVEX, DDSCAPS2_MIPMAPSUBLEVEL as MIPMAPSUBLEVEL,
    KEY_SRC_BLT, Surface,
};
use super::super::{
    DDERR_ALREADYINITIALIZED, DDERR_INVALIDOBJECT, DDERR_INVALIDPARAMS, DDERR_NOPALETTEATTACHED,
    DDERR_NOTFOUND, State, state,
};
use super::device::{self, HANDLE_TEXTURE};
use super::{D3D_OK, D3DERR_TEXTURE_LOAD_FAILED, probe, read_dwords};
use crate::cpu::Cpu;
use crate::win32::com::E_NOTIMPL;
use crate::win32::gdi32::Rect;

/// The surface of the texture interface `this`.
fn texture_of(cpu: &mut Cpu, this: u32) -> Result<u32, u32> {
    let (_, id) = super::super::this(cpu, this).ok_or(DDERR_INVALIDOBJECT)?;
    state(cpu).surface(id).ok_or(DDERR_INVALIDOBJECT)?;
    Ok(id)
}

/// Initialize(this, device, surface): it was.
pub fn initialize(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(DDERR_ALREADYINITIALIZED)
}

/// Unload(this).
pub fn unload(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(texture_of(cpu, args[0]));
    Some(D3D_OK)
}

/// GetHandle(this, device, out): the texture's handle on the device.
pub fn get_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, device, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(texture_of(cpu, this));
    let Ok((_, did)) = device::device_of(cpu, device) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    if !probe(cpu, out, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let h = device::get(cpu, did).map_or(0, |d| d.handle_of(HANDLE_TEXTURE, id));
    cpu.bus.guest_write_32(out, h);
    Some(D3D_OK)
}

/// PaletteChanged(this, start, count): the palette is read when the
/// texture is drawn with.
pub fn palette_changed(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(texture_of(cpu, args[0]));
    Some(D3D_OK)
}

/// The next level of the mipmap `id`.
pub fn next_level(cpu: &mut Cpu, id: u32) -> Option<u32> {
    // Draws look up their textures' levels each time, so this borrows
    // the surfaces in place.
    let st = &*state(cpu);
    level_under(st, st.surface(id)?)
}

/// The next level of the mipmap `s`.
fn level_under(st: &State, s: &Surface) -> Option<u32> {
    links::level_under(st, s)
}

/// The surface `id` and the mipmap levels after it that halve each time
/// and have its format, which the HALs draw with. AddAttachedSurface
/// attaches levels of any size up to the one above, and of any format.
/// To stop at the first that doesn't fit is our choice: no log shows
/// which levels a card takes.
pub fn halving_levels(cpu: &mut Cpu, id: u32) -> Vec<u32> {
    let mut levels = vec![id];
    let top = state(cpu).surface(id);
    let Some((mut w, mut h, format)) = top.map(|s| (s.width, s.height, s.format)) else {
        return levels;
    };
    let mut at = id;
    while (w > 1 || h > 1)
        && let Some(next) = next_level(cpu, at)
    {
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
        let fits = state(cpu)
            .surface(next)
            .is_some_and(|l| (l.width, l.height) == (w, h) && l.format == format);
        if !fits {
            break;
        }
        levels.push(next);
        at = next;
    }
    levels
}

/// What changes when AddAttachedSurface puts another level under the
/// mipmap `s`, or the pixels of one under it change, for the HALs'
/// copies of a texture, which have those levels too. 0 if it has only
/// the levels it was made with: a HAL asks this at every draw, so these
/// are told by their number, without a walk through them.
pub fn attached_stamp(st: &State, s: &Surface) -> u32 {
    if s.mipmaps as usize <= s.children.len() + 1 {
        return 0;
    }
    let mut h = 0x811C_9DC5u32;
    let mut at = level_under(st, s);
    while let Some(id) = at {
        let Some(l) = st.surface(id) else {
            break;
        };
        for word in [id, l.uniqueness] {
            h = (h ^ word).wrapping_mul(0x0100_0193);
        }
        at = level_under(st, l);
    }
    h | 1
}

/// Whether the texture `id` has alpha of its own: alpha bits in its
/// pixels, or a palette made with DDPCAPS_ALPHA, whose entries' fourth
/// bytes are their alpha. Lemmings Revolution's sprites are 8-bit
/// textures with such a palette, drawn with D3DTBLEND_MODULATE and an
/// alpha test that leaves out their clear background.
pub fn has_alpha(cpu: &mut Cpu, id: u32) -> bool {
    let Some(s) = state(cpu).surface(id) else {
        return false;
    };
    if s.format.a != 0 {
        return true;
    }
    if s.format.flags & surface::DDPF_PALETTEINDEXED8 == 0 {
        return false;
    }
    palette(cpu, id)
        .and_then(|pid| state(cpu).object(pid)?.palette.as_ref())
        .is_some_and(|p| p.caps & DDPCAPS_ALPHA != 0)
}

/// The surface `id`'s palette as ARGB, or opaque black, as the HALs
/// sample a palettized texture and the software device draws an 8-bit
/// target. The alpha is each entry's fourth byte in a palette made
/// with DDPCAPS_ALPHA, which the description's
/// D3DPTEXTURECAPS_ALPHAPALETTE offers, and 255 in any other.
pub fn palette_argb(cpu: &mut Cpu, id: u32) -> [u32; 256] {
    match palette(cpu, id).and_then(|pid| state(cpu).object(pid)?.palette.as_ref()) {
        Some(p) => argb_entries(p.caps, &p.entries),
        None => [0xFF00_0000; 256],
    }
}

/// A palette's entries (red, green, blue and flags each) as ARGB: the
/// flags byte is the alpha if `caps` has DDPCAPS_ALPHA, else 255.
pub fn argb_entries(caps: u32, entries: &[u8]) -> [u32; 256] {
    let mut out = [0xFF00_0000; 256];
    let alpha = caps & DDPCAPS_ALPHA != 0;
    for (o, [r, g, b, a]) in out.iter_mut().zip(entries.as_chunks::<4>().0) {
        let a = if alpha { *a as u32 } else { 0xFF };
        *o = a << 24 | (*r as u32) << 16 | (*g as u32) << 8 | *b as u32;
    }
    out
}

/// The top level of the face `face` (0 to 5: +x, -x, +y, -y, +z, -z)
/// of the cube map whose root is `id`, if it was made with that face.
pub fn cube_face(cpu: &mut Cpu, id: u32, face: u32) -> Option<u32> {
    let bit = CUBEMAP_POSITIVEX << face;
    let is = |cpu: &mut Cpu, id: u32| {
        state(cpu)
            .surface(id)
            .is_some_and(|s| s.caps[1] & (bit | MIPMAPSUBLEVEL) == bit)
    };
    if is(cpu, id) {
        return Some(id);
    }
    let attached = state(cpu).surface(id)?.attached.clone();
    attached.iter().map(|l| l.to()).find(|&a| is(cpu, a))
}

/// The palette object of a surface, if it has one.
fn palette(cpu: &mut Cpu, id: u32) -> Option<u32> {
    let pal = state(cpu).surface(id)?.palette;
    if pal == 0 {
        return None;
    }
    super::super::this(cpu, pal).map(|(_, p)| p)
}

/// Copy the palette entries of `src`'s palette into `dest`'s.
fn copy_palette(cpu: &mut Cpu, dest: u32, src: u32) {
    let Some(entries) = state(cpu)
        .object(src)
        .and_then(|o| o.palette.as_ref().map(|p| p.entries.clone()))
    else {
        return;
    };
    if let Some(p) = state(cpu).object_mut(dest).and_then(|o| o.palette.as_mut()) {
        let n = p.entries.len().min(entries.len());
        p.entries[..n].copy_from_slice(&entries[..n]);
    }
}

/// Why Load left a level of a texture as it was.
#[derive(Clone, Copy)]
enum Unloaded {
    /// The source's format isn't the destination's: different bits a
    /// pixel, or DXT and another format.
    Formats,
    /// The rectangle of a DXT level doesn't lie on whole blocks.
    Blocks,
    /// The rectangle of a level of less than a byte a pixel doesn't
    /// start and end on whole bytes.
    Packed,
}

/// The format of a surface, for the log.
fn format_name(s: &surface::Surface) -> String {
    match surface::dxt_format(&s.format) {
        Some(f) => format!("{f:?}").to_uppercase(),
        None => format!("{}-bit", s.format.bits),
    }
}

/// Log, the first time for each reason, that Load left the level `d`
/// as it was instead of copying the rectangle `r` of `s` into it. A game
/// that goes on draws the level with what it held before, and the log
/// says why.
fn unloaded(cpu: &mut Cpu, why: Unloaded, d: &surface::Surface, s: &surface::Surface, r: Rect) {
    let bit = 1 << why as u32;
    if state(cpu).load_logged & bit != 0 {
        return;
    }
    state(cpu).load_logged |= bit;
    let (from, to) = (format_name(s), format_name(d));
    let what = match why {
        Unloaded::Formats => format!(
            "from a {from} {}x{} level into a {to} one: their formats differ",
            s.width, s.height
        ),
        Unloaded::Blocks => format!(
            "of ({}, {})-({}, {}) of a {}x{} {from} level: only whole blocks are \
             copied between DXT levels",
            r.left, r.top, r.right, r.bottom, s.width, s.height
        ),
        Unloaded::Packed => format!(
            "of ({}, {})-({}, {}) of a {}x{} {from} level: pixels of less than a \
             byte are copied in whole bytes only",
            r.left, r.top, r.right, r.bottom, s.width, s.height
        ),
    };
    cpu.bus.log_string(&format!(
        "[W32] DDRAW: texture Load {what}; the level is left as it was"
    ));
}

/// Copy the rectangle `rect` (left, top, right, bottom) of the surface
/// `src` to `point` in `dest`: the bytes of its pixels when both have as
/// many bits a pixel, its blocks when both have one DXT format, as a
/// blit between two such surfaces does (`dxt_blt::copy`). A game that
/// fills a DXT texture in system memory and loads it into a managed one
/// samples those blocks. Anything else leaves `dest` as it was and is
/// logged.
fn copy_rect(cpu: &mut Cpu, dest: u32, src: u32, point: (u32, u32), rect: [u32; 4]) {
    let (Some(d), Some(s)) = (
        state(cpu).surface(dest).cloned(),
        state(cpu).surface(src).cloned(),
    ) else {
        return;
    };
    let [left, top, right, bottom] = rect;
    let right = right.min(s.width);
    let bottom = bottom.min(s.height);
    if left >= right || top >= bottom || point.0 >= d.width || point.1 >= d.height {
        return;
    }
    let w = (right - left).min(d.width - point.0);
    let h = (bottom - top).min(d.height - point.1);
    let at = |l: u32, t: u32| Rect::new(l as i32, t as i32, (l + w) as i32, (t + h) as i32);
    let (from, to) = (at(left, top), at(point.0, point.1));
    if d.compressed() || s.compressed() {
        if dxt_blt::plan(&s, &d) != Ok(Plan::Copy) {
            unloaded(cpu, Unloaded::Formats, &d, &s, from);
        } else if dxt_blt::copy(cpu, &s, &from, &d, &to).is_err() {
            unloaded(cpu, Unloaded::Blocks, &d, &s, from);
        } else {
            surface::changed(cpu, dest);
        }
        return;
    }
    if d.format.bits != s.format.bits {
        unloaded(cpu, Unloaded::Formats, &d, &s, from);
        return;
    }
    // Pixels of less than a byte are copied as whole bytes: the rectangle
    // starts on a byte in both levels, and ends on one or at the end of
    // both rows, where the rest of the byte is padding.
    let bits = s.format.bits;
    let packed = (1..8).contains(&bits);
    if packed {
        let per_byte = 8 / bits;
        let ends = w % per_byte == 0 || (left + w == s.width && point.0 + w == d.width);
        if !left.is_multiple_of(per_byte) || !point.0.is_multiple_of(per_byte) || !ends {
            unloaded(cpu, Unloaded::Packed, &d, &s, from);
            return;
        }
    }
    let bpp = s.bytes_per_pixel();
    let bytes = |pixels: u32| {
        if packed {
            (pixels * bits).div_ceil(8)
        } else {
            pixels * bpp
        }
    };
    let mut row = vec![0; bytes(w) as usize];
    let first = top * s.pitch + bytes(left);
    surface::will_read_rows(cpu, &s, first, s.pitch, h, row.len());
    for y in 0..h {
        surface::read_bytes(cpu, &s, (top + y) * s.pitch + bytes(left), &mut row);
        surface::write_bytes(cpu, &d, (point.1 + y) * d.pitch + bytes(point.0), &row);
    }
    surface::changed(cpu, dest);
}

/// Stretch the level `s` over all of the level `dest`, described by `d`,
/// of another size: each of `dest`'s pixels takes the pixel of `s`
/// under its middle, as Load does on Windows 98 SE
/// (`tests/win32/data/win98-texture-load.md`). Both have as many bits a
/// pixel, a whole number of bytes, and neither is DXT.
fn stretch_level(cpu: &mut Cpu, dest: u32, d: &surface::Surface, s: &surface::Surface) {
    let bpp = s.bytes_per_pixel() as usize;
    let row_len = s.width as usize * bpp;
    let mut source = vec![0; row_len * s.height as usize];
    surface::will_read_rows(cpu, s, 0, s.pitch, s.height, row_len);
    for (y, row) in source.chunks_exact_mut(row_len).enumerate() {
        surface::read_bytes(cpu, s, y as u32 * s.pitch, row);
    }
    // The source's pixel under the middle of the destination's `x`th of
    // `to`, of `from`.
    let under = |x: u32, from: u32, to: u32| ((2 * x + 1) * from / (2 * to)) as usize;
    let columns: Vec<usize> = (0..d.width).map(|x| under(x, s.width, d.width) * bpp).collect();
    let mut row = vec![0; d.width as usize * bpp];
    for y in 0..d.height {
        let from = &source[under(y, s.height, d.height) * row_len..][..row_len];
        for (out, &at) in row.chunks_exact_mut(bpp).zip(&columns) {
            out.copy_from_slice(&from[at..at + bpp]);
        }
        surface::write_bytes(cpu, d, y * d.pitch, &row);
    }
    surface::changed(cpu, dest);
}

/// Copy the level `s` into the level `dest` in video memory, described by
/// `d`, of the same size and another format: each row takes as many bytes
/// as it has itself from the start of the source's row, whatever they are
/// there, and where the source's rows are shorter they go on into its next
/// ones. This is one driver's answer: 3dfx's for the Voodoo 3
/// (4.11.01.1151) on Windows 98 SE, for the pairs of formats without DXT
/// that the probe has (`fixtures/probe-ddraw-attach-mipmap/`, ddmip5.c).
/// That driver keeps a texture made with 24 or 32 bits a pixel in 16, so
/// its rows there take fewer bytes than they do here.
///
/// A row of `dest` is written whole and no further, so what is left of
/// the source's longer rows is dropped. After the source's last byte the
/// rest is 0.
fn copy_other_format(cpu: &mut Cpu, dest: u32, d: &surface::Surface, s: &surface::Surface) {
    let mut row = vec![0; (d.width * d.bytes_per_pixel()) as usize];
    let size = s.pitch * s.height;
    surface::will_read_rows(cpu, s, 0, s.pitch, s.height, s.pitch as usize);
    for y in 0..d.height {
        let from = y * s.pitch;
        let held = row.len().min((size - from) as usize);
        surface::read_bytes(cpu, s, from, &mut row[..held]);
        row[held..].fill(0);
        surface::write_bytes(cpu, d, y * d.pitch, &row);
    }
    surface::changed(cpu, dest);
}

/// Whether Load converts between the levels' formats: between DXT1 and
/// 565, either way, into system memory, where Windows 98 SE succeeds
/// (`fixtures/probe-ddraw-attach-mipmap/`). Its logs fit a conversion,
/// but would fit a copy of the bytes too (#4490). They have no other
/// pair with DXT, and into the Voodoo 3's memory Load of DXT1 into 565
/// fails. Those other pairs leave the level as it was.
fn converts(d: &surface::Surface, s: &surface::Surface) -> bool {
    let dxt1 = |x: &surface::Surface| {
        surface::dxt_format(&x.format) == Some(crate::video::dxt::Format::Dxt1)
    };
    let r565 = |x: &surface::Surface| x.format == surface::rgb_format(16);
    d.caps[0] & surface::DDSCAPS_SYSTEMMEMORY != 0
        && ((dxt1(d) && r565(s)) || (r565(d) && dxt1(s)))
}

/// Copy the level `s` to `dest`, described by `d`, where `converts` says
/// so: the blocks are decoded or compressed, as a blit does it. Where a
/// blit fails, the level stays as it was, which is logged.
fn convert_level(cpu: &mut Cpu, dest: u32, d: &surface::Surface, s: &surface::Surface) {
    let whole = Rect::new(0, 0, d.width as i32, d.height as i32);
    let done = match dxt_blt::plan(s, d) {
        Ok(Plan::Decode) => {
            let data = dxt_blt::decode(cpu, s, &whole, &whole, &whole, [false; 2], d);
            let row = (d.width * d.bytes_per_pixel()) as usize;
            for (y, line) in data.chunks_exact(row).enumerate() {
                surface::write_bytes(cpu, d, y as u32 * d.pitch, line);
            }
            true
        }
        Ok(Plan::Compress) => {
            dxt_blt::compress(cpu, s, &whole, d, &whole, &[whole], [false; 2]).is_ok()
        }
        _ => false,
    };
    if done {
        surface::changed(cpu, dest);
    } else {
        unloaded(cpu, Unloaded::Formats, d, s, whole);
    }
}

/// Load(this, source) of IDirect3DTexture and 2: the source's pixels,
/// level by level, its palette's entries and its source color key.
pub fn load(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, source] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let dest = hr!(texture_of(cpu, this));
    let Ok(src) = texture_of(cpu, source) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    Some(match load_surfaces(cpu, dest, src) {
        Ok(()) => D3D_OK,
        Err(e) => e,
    })
}

/// Whether the two levels' formats differ, where Load fails into system
/// memory. Pairs with DXT aren't among them: `converts` says which of
/// those `convert_level` converts, and the rest are left as they were.
fn formats_differ(a: &surface::Surface, b: &surface::Surface) -> bool {
    a.format != b.format && !a.compressed() && !b.compressed()
}

/// Load the texture `src` into `dest`, as IDirect3DTexture's Load and
/// an execute buffer's TEXTURELOAD do: level by level, each level of
/// another size than the source's stretched over it.
pub fn load_surfaces(cpu: &mut Cpu, dest: u32, src: u32) -> Result<(), u32> {
    if dest == src {
        return Ok(());
    }
    // The top levels' palettes count alone, as on Windows 98 SE
    // (`fixtures/probe-ddraw-attach-mipmap/`): Panzer Commander sets one
    // on each level of the source, and on the destination's top only.
    // Formats that differ fail before the palettes do.
    let st = state(cpu);
    let differ = match (st.surface(dest), st.surface(src)) {
        (Some(a), Some(b)) => formats_differ(a, b),
        _ => false,
    };
    if !differ && let Some(from) = palette(cpu, src) {
        let Some(to) = palette(cpu, dest) else {
            return Err(DDERR_NOPALETTEATTACHED);
        };
        copy_palette(cpu, to, from);
    }
    let (mut d, mut s) = (Some(dest), Some(src));
    while let (Some(dl), Some(sl)) = (d, s) {
        let (Some(a), Some(b)) = (
            state(cpu).surface(dl).cloned(),
            state(cpu).surface(sl).cloned(),
        ) else {
            return Err(D3DERR_TEXTURE_LOAD_FAILED);
        };
        // At a level of another format than the destination's Load fails,
        // also where only the alpha bits differ, with the levels above it
        // copied (`fixtures/probe-ddraw-attach-mipmap/`). In video memory
        // the card's driver copies it, and Load goes on. With a level of
        // another size there 3dfx's driver copies bytes or fails. Here
        // it is stretched, as in system memory, where both formats have
        // as many bits a pixel.
        let differ = formats_differ(&a, &b);
        let stretch = (a.width, a.height) != (b.width, b.height);
        let video = a.caps[0] & DDSCAPS_VIDEOMEMORY != 0;
        let whole_bytes = a.format.bits >= 8 && b.format.bits >= 8;
        let copies = whole_bytes && (!stretch || a.format.bits == b.format.bits);
        if differ && !(video && copies) {
            let whole = Rect::new(0, 0, b.width as i32, b.height as i32);
            unloaded(cpu, Unloaded::Formats, &a, &b, whole);
            return Err(E_NOTIMPL);
        }
        // The probe measured stretches of 16-bit levels only. One of DXT
        // levels would have to decode and compress the blocks again, and
        // one of levels of less than a byte a pixel would have to take
        // the bytes apart: both fail as they did before.
        let packed = |l: &surface::Surface| l.compressed() || l.format.bits < 8;
        if stretch && (packed(&a) || packed(&b)) {
            return Err(D3DERR_TEXTURE_LOAD_FAILED);
        }
        if b.key_set & 1 << KEY_SRC_BLT != 0
            && let Some(t) = state(cpu).surface_mut(dl)
        {
            t.keys[KEY_SRC_BLT] = b.keys[KEY_SRC_BLT];
            t.key_set |= 1 << KEY_SRC_BLT;
        }
        if stretch {
            stretch_level(cpu, dl, &a, &b);
        } else if differ {
            copy_other_format(cpu, dl, &a, &b);
        } else if converts(&a, &b) {
            convert_level(cpu, dl, &a, &b);
        } else {
            copy_rect(cpu, dl, sl, (0, 0), [0, 0, b.width, b.height]);
        }
        d = next_level(cpu, dl);
        s = next_level(cpu, sl);
    }
    // A source of more levels than the destination has its other levels
    // left out, and Load fails, as on Windows 98 SE.
    match s {
        Some(_) => Err(DDERR_NOTFOUND),
        None => Ok(()),
    }
}

/// Whether the levels of the mipmap `dest` are some of `src`'s: one that
/// `src` was made with has the size of `dest`'s top, and `src` counts as
/// many from there as `dest` has. Windows 98 SE goes by the count, so a
/// level that was attached counts too, also one of another size
/// (`fixtures/probe-ddraw-attach-mipmap/`, ddmip7.c).
fn is_mip_level_subset(cpu: &mut Cpu, dest: u32, src: u32) -> bool {
    let surface = |cpu: &mut Cpu, id: u32| {
        let s = state(cpu).surface(id)?;
        Some((s.width, s.height, s.mipmaps.max(1)))
    };
    let (Some(d), Some(s)) = (surface(cpu, dest), surface(cpu, src)) else {
        return false;
    };
    let (mut level, mut left) = (Some(src), s.2);
    while let Some(id) = level.filter(|_| left >= d.2) {
        if surface(cpu, id).is_some_and(|l| (l.0, l.1) == (d.0, d.1)) {
            return true;
        }
        level = made_level(cpu, id);
        left -= 1;
    }
    false
}

/// The level that the mipmap `id` was made with under it. IDirect3DDevice7's
/// Load leaves out a source's that AddAttachedSurface attached, on Windows
/// 98 SE with DirectX 8.0a (`fixtures/probe-ddraw-attach-mipmap/`). No log
/// has a destination with one, which is treated the same here.
fn made_level(cpu: &mut Cpu, id: u32) -> Option<u32> {
    let next = next_level(cpu, id)?;
    let s = state(cpu).surface(id)?;
    let made = s.attached.iter().any(|l| l.to() == next && l.implicit());
    made.then_some(next)
}

/// Copy the levels of `src` into those of `dest` of the same sizes,
/// with the palette's entries and the color keys.
fn copy_mipmap_chain(cpu: &mut Cpu, dest: u32, src: u32, point: (u32, u32), rect: [u32; 4]) {
    if let (Some(ps), Some(p)) = (palette(cpu, src), palette(cpu, dest)) {
        copy_palette(cpu, p, ps);
    }
    if let Some(sk) = state(cpu).surface(src).map(|s| (s.keys, s.key_set))
        && let Some(t) = state(cpu).surface_mut(dest)
    {
        for i in 0..4 {
            if sk.1 & 1 << i != 0 {
                t.keys[i] = sk.0[i];
                t.key_set |= 1 << i;
            }
        }
    }
    let (mut d, mut s) = (Some(dest), Some(src));
    let (mut point, mut rect) = (point, rect);
    while let (Some(dl), Some(sl)) = (d, s) {
        let same = state(cpu).surface(dl).map(|x| (x.width, x.height))
            == state(cpu).surface(sl).map(|x| (x.width, x.height));
        if same {
            copy_rect(cpu, dl, sl, point, rect);
            d = made_level(cpu, dl);
        }
        s = made_level(cpu, sl);
        point = (point.0 / 2, point.1 / 2);
        rect = [
            rect[0] / 2,
            rect[1] / 2,
            rect[2].div_ceil(2),
            rect[3].div_ceil(2),
        ];
    }
}

/// Load(this, dest, point, src, rect, flags) of IDirect3DDevice7: the
/// rectangle of `src` (all of it if NULL) to `point` of `dest` (its
/// corner if NULL), in the levels of `dest` that `src` has.
pub fn load7(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, dest, point_at, src, rect_at, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    hr!(device::device_of(cpu, this));
    let (Ok(dest), Ok(src)) = (texture_of(cpu, dest), texture_of(cpu, src)) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (Some(d), Some(s)) = (
        state(cpu).surface(dest).cloned(),
        state(cpu).surface(src).cloned(),
    ) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let rect = if rect_at != 0 {
        if !probe(cpu, rect_at, 16, false) {
            return Some(DDERR_INVALIDPARAMS);
        }
        read_dwords::<4>(cpu, rect_at).map(|v| v as i32)
    } else {
        [0, 0, s.width as i32, s.height as i32]
    };
    let point = if point_at != 0 {
        if !probe(cpu, point_at, 8, false) {
            return Some(DDERR_INVALIDPARAMS);
        }
        read_dwords::<2>(cpu, point_at).map(|v| v as i32)
    } else {
        [0, 0]
    };
    let [left, top, right, bottom] = rect;
    let (sw, sh) = (s.width as i64, s.height as i64);
    let bad = left >= right
        || top >= bottom
        || right as i64 > sw
        || bottom as i64 > sh
        || point[0] as i64 + (right - left) as i64 > sw
        || point[1] as i64 + (bottom - top) as i64 > sh
        || d.width > s.width
        || d.height > s.height
        || left < 0
        || top < 0
        || point[0] < 0
        || point[1] < 0;
    if bad {
        return Some(DDERR_INVALIDPARAMS);
    }
    if (s.caps[1] | d.caps[1]) & MIPMAPSUBLEVEL != 0 {
        return Some(DDERR_INVALIDPARAMS);
    }
    let rect = [left as u32, top as u32, right as u32, bottom as u32];
    let point = (point[0] as u32, point[1] as u32);
    // As in `load_surfaces`. What a card's driver does between two
    // formats here hasn't been tried.
    if formats_differ(&d, &s) && d.caps[0] & DDSCAPS_VIDEOMEMORY == 0 {
        let whole = Rect::new(0, 0, s.width as i32, s.height as i32);
        unloaded(cpu, Unloaded::Formats, &d, &s, whole);
        return Some(E_NOTIMPL);
    }
    if (s.caps[1] ^ d.caps[1]) & CUBEMAP != 0 {
        return Some(DDERR_INVALIDPARAMS);
    }
    if s.caps[1] & CUBEMAP != 0 {
        // Every face of `src` has to be one of `dest`'s, with levels
        // `dest`'s are some of, whatever `flags` names: native fails
        // otherwise, as Wine's Load has it. All of them are checked
        // before any is copied, and then the faces `flags` names
        // (DDSCAPS2_CUBEMAP_ bits) are.
        let mut pairs = Vec::new();
        for face in 0..6 {
            let Some(sf) = cube_face(cpu, src, face) else {
                continue;
            };
            let Some(df) = cube_face(cpu, dest, face) else {
                return Some(DDERR_INVALIDPARAMS);
            };
            if !is_mip_level_subset(cpu, df, sf) {
                return Some(DDERR_INVALIDPARAMS);
            }
            if flags & CUBEMAP_POSITIVEX << face != 0 {
                pairs.push((df, sf));
            }
        }
        for (df, sf) in pairs {
            copy_mipmap_chain(cpu, df, sf, point, rect);
        }
        return Some(D3D_OK);
    }
    if !is_mip_level_subset(cpu, dest, src) {
        return Some(DDERR_INVALIDPARAMS);
    }
    copy_mipmap_chain(cpu, dest, src, point, rect);
    Some(D3D_OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mipmap(cpu: &mut Cpu, size: u32, levels: u32) -> u32 {
        let surface = surface::Surface {
            caps: [surface::DDSCAPS_MIPMAP, 0, 0, 0],
            width: size,
            height: size,
            mipmaps: levels,
            ..Default::default()
        };
        let object = super::super::super::Object {
            surface: Some(surface),
            ..Default::default()
        };
        super::super::super::add_object(cpu, object)
    }

    /// IDirect3DDevice7's Load on Windows 98 SE takes a source with an
    /// attached level for a destination of its size with as many levels,
    /// whatever size the attached one has, and copies the top one alone.
    /// A smaller destination matches only a level made with the source.
    #[test]
    fn load7_counts_attached_levels_and_leaves_them_out() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let top = mipmap(&mut cpu, 64, 2);
        let level = mipmap(&mut cpu, 32, 1);
        // Attached by the program, which left an interface with the link,
        // then made with the mipmap.
        for (held, made) in [(0x1000, None), (0, Some(level))] {
            let link = links::Link::new(level, held, false, held == 0);
            state(&mut cpu).surface_mut(top).unwrap().attached = links::Links(vec![link]);
            assert_eq!(made_level(&mut cpu, top), made);
            for (size, levels, fits) in [
                (64, 1, true),
                (64, 2, true),
                (64, 3, false),
                (32, 1, made.is_some()),
                (32, 2, false),
                (16, 1, false),
            ] {
                let dest = mipmap(&mut cpu, size, levels);
                let subset = is_mip_level_subset(&mut cpu, dest, top);
                assert_eq!(subset, fits, "{size} with {levels} levels, {held}");
            }
        }
    }

    #[test]
    fn a_palette_with_alpha_gives_its_entries_alpha() {
        // DDPCAPS_8BIT, with DDPCAPS_ALPHA and without.
        let entries = [0x11, 0x22, 0x33, 0x40, 0xAA, 0xBB, 0xCC, 0x00];
        let with = argb_entries(0x4 | DDPCAPS_ALPHA, &entries);
        assert_eq!(with[..2], [0x4011_2233, 0x00AA_BBCC]);
        let without = argb_entries(0x4, &entries);
        assert_eq!(without[..2], [0xFF11_2233, 0xFFAA_BBCC]);
        // Entries the palette hasn't got are opaque black.
        assert_eq!(with[2], 0xFF00_0000);
    }
}
