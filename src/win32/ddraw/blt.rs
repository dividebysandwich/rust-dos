//! Blt and BltFast: copying rectangles of pixels between surfaces of one
//! depth, stretched and mirrored, through color keys, and filling them.
//! A destination with a clipper is drawn on only where its clip list
//! says; BltFast takes no clipper. On the 3dfx device's card, fills
//! are the card's fastfills, and copies go through its linear frame
//! buffer. On a Banshee or Voodoo3, a fill of a 16-bit depth buffer is
//! the 3D engine's fastfill, as the HAL's Clear. While the OpenGL
//! renderer draws a Voodoo3, other blits within its memory are the
//! renderer's (`gpu_blt`). Blits from and to DXT surfaces are
//! `dxt_blt`'s.

use std::borrow::Cow;

use super::dxt_blt::{self, Plan};
use super::surface::{self, KEY_DEST_BLT, KEY_SRC_BLT, Surface, surface_of};
use super::{
    DD_OK, DDERR_BLTFASTCANTCLIP, DDERR_INVALIDOBJECT, DDERR_INVALIDPARAMS,
    DDERR_INVALIDPIXELFORMAT, DDERR_INVALIDRECT, DDERR_NORASTEROPHW,
    DDERR_NOROTATIONHW, DDERR_NOZBUFFERHW, DDERR_SURFACEBUSY, DDERR_SURFACELOST, DDERR_UNSUPPORTED,
    state,
};
use crate::cpu::Cpu;
use crate::win32::gdi32::{Rect, Region};

const DDBLT_ALPHADESTCONSTOVERRIDE: u32 = 0x02;
const DDBLT_ALPHADESTSURFACEOVERRIDE: u32 = 0x08;
const DDBLT_ALPHASRCCONSTOVERRIDE: u32 = 0x40;
const DDBLT_ALPHASRCSURFACEOVERRIDE: u32 = 0x100;
const DDBLT_COLORFILL: u32 = 0x400;
const DDBLT_DDFX: u32 = 0x800;
const DDBLT_DDROPS: u32 = 0x1000;
const DDBLT_KEYDEST: u32 = 0x2000;
const DDBLT_KEYDESTOVERRIDE: u32 = 0x4000;
const DDBLT_KEYSRC: u32 = 0x8000;
const DDBLT_KEYSRCOVERRIDE: u32 = 0x1_0000;
const DDBLT_ROP: u32 = 0x2_0000;
const DDBLT_ROTATIONANGLE: u32 = 0x4_0000;
const DDBLT_ZBUFFER: u32 = 0x8_0000 | 0x10_0000 | 0x20_0000 | 0x40_0000 | 0x80_0000;
const DDBLT_WAIT: u32 = 0x100_0000;
const DDBLT_DEPTHFILL: u32 = 0x200_0000;
const DDBLT_DONOTWAIT: u32 = 0x800_0000;

const DDBLTFX_MIRRORLEFTRIGHT: u32 = 0x2;
const DDBLTFX_MIRRORUPDOWN: u32 = 0x4;
const DDBLTFX_ROTATE: u32 = 0x10 | 0x20 | 0x40;

const DDBLTFAST_SRCCOLORKEY: u32 = 0x1;
const DDBLTFAST_DESTCOLORKEY: u32 = 0x2;
const DDBLTFAST_WAIT: u32 = 0x10;
const DDBLTFAST_DONOTWAIT: u32 = 0x20;

const SRCCOPY: u32 = 0x00CC_0020;
const BLACKNESS: u32 = 0x0000_0042;
const WHITENESS: u32 = 0x00FF_0062;

/// DDBLTFX's size, and where its fields are.
const FX_SIZE: u32 = 100;
const FX_DDFX: u32 = 0x04;
const FX_ROP: u32 = 0x08;
const FX_FILL: u32 = 0x50;
const FX_DEST_KEY: u32 = 0x54;
const FX_SRC_KEY: u32 = 0x5C;

/// What a blit does.
#[derive(Default)]
struct Op {
    dst: Rect,
    /// The source and its rectangle, or a value to fill with.
    src: Option<(u32, Rect)>,
    fill: u32,
    src_key: Option<(u32, u32)>,
    dst_key: Option<(u32, u32)>,
    mirror_x: bool,
    mirror_y: bool,
    /// Where it may draw, in the destination's pixels.
    clip: Option<Region>,
    /// What it does when the source or the destination is DXT.
    dxt: Option<Plan>,
}

/// A color key, with the test of a pixel against it worked out once a
/// blit rather than for each pixel.
#[derive(Clone, Copy)]
pub(super) enum Key {
    /// The pixels whose bits under `mask` are `value`: a key of one
    /// color, the usual one.
    Exact { mask: u32, value: u32 },
    /// The pixels each of whose channels (the masks that aren't 0) is
    /// between the key's low and high values of it.
    Ranges {
        masks: [u32; 3],
        low: u32,
        high: u32,
    },
}

impl Key {
    /// The key `key` of pixels of the surface `s`'s format.
    pub(super) fn new(key: (u32, u32), s: &Surface) -> Key {
        let f = &s.format;
        let masks = [f.r, f.g, f.b];
        let (low, high) = key;
        if f.flags & surface::DDPF_RGB == 0
            || f.flags & surface::DDPF_PALETTEINDEXED8 != 0
            || masks.iter().all(|&m| m == 0)
        {
            // The pixel's value as a whole.
            return if low == high {
                Key::Exact {
                    mask: u32::MAX,
                    value: low,
                }
            } else {
                Key::Ranges {
                    masks: [u32::MAX, 0, 0],
                    low,
                    high,
                }
            };
        }
        if masks.iter().all(|&m| low & m == high & m) {
            let mask = masks.iter().fold(0, |all, &m| all | m);
            return Key::Exact {
                mask,
                value: low & mask,
            };
        }
        Key::Ranges { masks, low, high }
    }

    /// Whether the pixel `value` is in the key.
    pub(super) fn holds(&self, value: u32) -> bool {
        match *self {
            Key::Exact { mask, value: key } => value & mask == key,
            Key::Ranges { masks, low, high } => masks
                .iter()
                .filter(|&&m| m != 0)
                .all(|&m| (low & m..=high & m).contains(&(value & m))),
        }
    }
}

fn get(data: &[u8], at: usize, bytes: usize) -> u32 {
    let mut v = [0u8; 4];
    v[..bytes].copy_from_slice(&data[at..at + bytes]);
    u32::from_le_bytes(v)
}

fn put(data: &mut [u8], at: usize, bytes: usize, value: u32) {
    data[at..at + bytes].copy_from_slice(&value.to_le_bytes()[..bytes]);
}

/// A pixel of `N` bytes as a number.
fn pixel<const N: usize>(p: &[u8; N]) -> u32 {
    let mut v = [0u8; 4];
    v[..N].copy_from_slice(p);
    u32::from_le_bytes(v)
}

/// The pixels of `N` bytes of the row `src` copied over those of `dst`,
/// a row as long, but for the ones in the source key and the ones over
/// pixels not in the destination key.
fn merge_row<const N: usize>(
    dst: &mut [u8],
    src: &[u8],
    src_key: Option<Key>,
    dst_key: Option<Key>,
) {
    let dst = dst.as_chunks_mut::<N>().0;
    let src = src.as_chunks::<N>().0;
    for (d, s) in dst.iter_mut().zip(src) {
        if src_key.is_some_and(|k| k.holds(pixel(s))) || dst_key.is_some_and(|k| !k.holds(pixel(d)))
        {
            continue;
        }
        *d = *s;
    }
}

/// `merge_row` for pixels of `bytes` bytes.
fn merge(bytes: usize, dst: &mut [u8], src: &[u8], src_key: Option<Key>, dst_key: Option<Key>) {
    match bytes {
        1 => merge_row::<1>(dst, src, src_key, dst_key),
        2 => merge_row::<2>(dst, src, src_key, dst_key),
        3 => merge_row::<3>(dst, src, src_key, dst_key),
        _ => merge_row::<4>(dst, src, src_key, dst_key),
    }
}

/// The pixels of `N` bytes of the row `src` that start at `columns`, one
/// for each pixel of `dst`, copied there in turn.
fn stretch_row_of<const N: usize>(dst: &mut [u8], src: &[u8], columns: &[usize]) {
    let dst = dst.as_chunks_mut::<N>().0;
    for (d, &at) in dst.iter_mut().zip(columns) {
        *d = src[at..at + N].try_into().unwrap();
    }
}

/// `stretch_row_of` for pixels of `bytes` bytes.
fn stretch_row(bytes: usize, dst: &mut [u8], src: &[u8], columns: &[usize]) {
    match bytes {
        1 => stretch_row_of::<1>(dst, src, columns),
        2 => stretch_row_of::<2>(dst, src, columns),
        3 => stretch_row_of::<3>(dst, src, columns),
        _ => stretch_row_of::<4>(dst, src, columns),
    }
}

/// The runs of the pixels of `N` bytes of the row `row` that aren't in
/// the key, each given to `run` as the byte it starts at and the byte
/// after its end.
fn unkeyed_runs_of<const N: usize>(row: &[u8], key: Key, mut run: impl FnMut(usize, usize)) {
    let pixels = row.as_chunks::<N>().0;
    let mut start = None;
    for (i, p) in pixels.iter().enumerate() {
        match (key.holds(pixel(p)), start) {
            (false, None) => start = Some(i),
            (true, Some(first)) => {
                run(first * N, i * N);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(first) = start {
        run(first * N, pixels.len() * N);
    }
}

/// `unkeyed_runs_of` for pixels of `bytes` bytes.
fn unkeyed_runs(bytes: usize, row: &[u8], key: Key, run: impl FnMut(usize, usize)) {
    match bytes {
        1 => unkeyed_runs_of::<1>(row, key, run),
        2 => unkeyed_runs_of::<2>(row, key, run),
        3 => unkeyed_runs_of::<3>(row, key, run),
        _ => unkeyed_runs_of::<4>(row, key, run),
    }
}

/// Where the pixel at (`x`, `y`) of a surface is in its memory.
fn offset(s: &Surface, x: i32, y: i32) -> u32 {
    y as u32 * s.pitch + x as u32 * s.bytes_per_pixel()
}

/// The bytes of a row of the rectangle `r` of a surface.
fn row_len(s: &Surface, r: &Rect) -> usize {
    r.width().max(0) as usize * s.bytes_per_pixel() as usize
}

/// The pixels of the rectangle `r` of a surface, `r.width()` a row: only
/// its columns are read, which on a card is what takes the time.
fn load(cpu: &mut Cpu, s: &Surface, r: &Rect) -> Vec<u8> {
    let len = row_len(s, r);
    let mut data = vec![0u8; len * r.height().max(0) as usize];
    surface::read_rows(cpu, s, offset(s, r.left, r.top), len, &mut data);
    data
}

/// Pixels as `load` gives them stored as the rectangle `r` of a
/// surface.
fn store(cpu: &mut Cpu, s: &Surface, r: &Rect, data: &[u8]) {
    let len = row_len(s, r);
    surface::write_rows(cpu, s, offset(s, r.left, r.top), len, data);
}

/// A fill of a 16-bit depth buffer in a Banshee's or Voodoo3's memory,
/// done as the 3D engine's fastfill of the depth, as the HAL's Clear
/// does it (`hal::card_fill`): true if it was. The fill is usually
/// DDBLT_DEPTHFILL's, but a color fill or a BLACKNESS or WHITENESS
/// raster operation of a depth buffer writes its value the same way, so
/// they come here too. The card fills the memory with its own engine,
/// and so does the emulated one, in the order of the 3D drawing queued
/// before it. Written by the CPU instead, the rows of a depth buffer the
/// OpenGL renderer draws are read back from the GPU first, and stay hot:
/// every triangle that tests depth there is then drawn in software until
/// they cool, which a game that fills its depth buffer this way every
/// frame (Omikron) never lets them do.
fn depth_fill(cpu: &mut Cpu, id: u32, d: &Surface, rects: &[Rect], op: &Op) -> bool {
    if d.memory != surface::MEM_VIDEO
        || d.format.flags & surface::DDPF_ZBUFFER == 0
        || d.bytes_per_pixel() != 2
        || op.src.is_some()
        || op.dst_key.is_some()
    {
        return false;
    }
    let rects: Vec<[i32; 4]> = rects.iter().map(super::gpu_blt::corners).collect();
    super::d3d::hal::card_fill(cpu, d, id, &rects, op.fill as u16)
}

/// How long a blit took on a period PC: the Pentium II 350 with a
/// Voodoo3 under Windows 95, in 86Box, that GDI's blit times come from
/// (`gdi32::draw::take_blit_time`). A probe counted Blt and BltFast
/// calls with DDBLT_WAIT for a second each, in DirectDraw's exclusive
/// 640x480 mode at 8 and 16 bits a pixel, by where the surfaces were:
///
/// - From system memory to system memory, the HEL's copy: 1x1 88,500 a
///   second, 640x480 2,121 at 8 bits and 1,094 at 16, and color fills
///   as many: about 11.3 us a call and 1.5 ns a byte. Through a source
///   key 640x480 1,462 and 947: 2.2 and 1.7 ns a byte, 2.2 taken.
/// - From system memory to video memory, the primary or not: 640x480
///   122 to 136 a second at 8 bits and 84 to 86 at 16, 320x240 326 to
///   559 and 336 to 337: 19 ns a byte at 16 bits, 22 to 27 at 8,
///   through a source key or not, 20 taken. That is the bus, as GDI's
///   18 ns a byte to the screen.
/// - From the primary to system memory: 640x480 17 a second at 8 bits
///   and 9 at 16, 64x64 1,186 and 599: about 185 ns a byte, read
///   across the bus.
///
/// Every call that wrote video memory took about 100 us more (1x1
/// 9,900 a second), and 86Box's times for the card's own work don't
/// hold together: a fill of the primary ran 26,500 a second at 640x480
/// and 300 at 1x1, BltFast from video memory 19,000 and 258 to 443,
/// while Blt of the same copy followed its size (640x480 283 and 299,
/// 1x1 9,866 and 9,929). That is how long 86Box's Voodoo3 reports its
/// 2D engine busy, not the card's speed, whose blitter fills and copies
/// hundreds of megabytes a second. Those calls take the call's time
/// only, until the card's own times are measured (#2806).
const CALL_NS: u64 = 11_300;
const MEMORY_BYTE_PS: u64 = 1_500;
const KEYED_MEMORY_BYTE_PS: u64 = 2_200;
const BUS_WRITE_BYTE_PS: u64 = 20_000;
const BUS_READ_BYTE_PS: u64 = 185_000;

/// Whether a surface's pixels are on a card, across the bus from the
/// CPU.
fn on_card(s: &Surface) -> bool {
    s.memory == surface::MEM_VIDEO || s.memory == surface::MEM_CARD
}

/// The bytes of `pixels` pixels of the surface `s`; of a DXT surface,
/// the share of its blocks they cover.
fn bytes_of(s: &Surface, pixels: u64) -> u64 {
    if s.compressed() {
        let area = (s.width as u64 * s.height as u64).max(1);
        pixels * s.size() as u64 / area
    } else {
        pixels * s.bytes_per_pixel() as u64
    }
}

/// The period PC's time in ns for the blit `op` of `pixels` pixels onto
/// `d` from `src`. The display card's blitter does a fill of its memory
/// and a copy within it, and the 3dfx device's card fills with its
/// fastfill, so those take the call's time only. The HEL's copies and
/// fills in system memory take the memory's time for each byte written,
/// and those that cross the bus the bus's: a write to a card at its
/// write rate, a read from one at its read rate. The 3dfx device's card
/// has no blitter: its copies, and its fills through a destination key,
/// which the fastfill can't test, go through its linear frame buffer.
/// A destination key there has its pixels read across the bus too.
fn blit_ns(d: &Surface, src: Option<&Surface>, op: &Op, pixels: u64) -> u64 {
    let card_keyed = d.memory == surface::MEM_CARD && op.dst_key.is_some();
    let by_card = match src {
        None => on_card(d) && !card_keyed,
        Some(s) => d.memory == surface::MEM_VIDEO && s.memory == surface::MEM_VIDEO,
    };
    if by_card || pixels == 0 {
        return CALL_NS;
    }
    let keyed = op.src_key.is_some() || op.dst_key.is_some();
    let read = src.is_some_and(on_card) || card_keyed;
    let byte_ps = match (read, on_card(d)) {
        (false, false) if keyed => KEYED_MEMORY_BYTE_PS,
        (false, false) => MEMORY_BYTE_PS,
        (read, write) => {
            u64::from(read) * BUS_READ_BYTE_PS + u64::from(write) * BUS_WRITE_BYTE_PS
        }
    };
    CALL_NS + bytes_of(d, pixels) * byte_ps / 1000
}

/// Do the blit `op` on the surface `dst_id`, and let the emulated time
/// pass that it took on a period PC (`blit_ns`), scaled to the emulated
/// CPU's speed as GDI's blits are (`gdi32::draw::stall_period`). The
/// built-in DirectDraw's blits run outside the emulated CPU, so without
/// it they take no time at all: a program that blits a frame and peeks
/// for messages in a loop with no wait, as Streets of SimCity's menus
/// do, then runs as many blits as the host can do, and emulated time
/// crawls (#834).
fn run(cpu: &mut Cpu, dst_id: u32, op: &Op) -> Result<(), u32> {
    let pixels = draw(cpu, dst_id, op)?;
    let st = state(cpu);
    let Some(d) = st.surface(dst_id) else {
        return Ok(());
    };
    let src = op.src.and_then(|(id, _)| st.surface(id));
    let ns = blit_ns(d, src, op, pixels);
    crate::win32::gdi32::draw::stall_period(cpu, ns);
    Ok(())
}

/// Draw the blit `op` on the surface `dst_id`: the pixels it drew, 0
/// where it drew none.
fn draw(cpu: &mut Cpu, dst_id: u32, op: &Op) -> Result<u64, u32> {
    let Some(d) = state(cpu).surface(dst_id).cloned() else {
        return Err(DDERR_INVALIDOBJECT);
    };
    let bytes = d.bytes_per_pixel() as usize;
    let area = op.dst.intersect(&surface::bounds(&d));
    let rects: Vec<Rect> = match &op.clip {
        Some(clip) => clip.and_rect(&area).rects,
        None => vec![area],
    };
    let rects: Vec<Rect> = rects.into_iter().filter(|r| !r.is_empty()).collect();
    if rects.is_empty() {
        return Ok(0);
    }
    let pixels = rects.iter().map(Rect::pixels).sum();
    match op.dxt {
        Some(Plan::Nothing) => return Ok(0),
        Some(plan @ (Plan::Copy | Plan::Compress)) => {
            let (src_id, sr) = op.src.ok_or(DDERR_INVALIDPARAMS)?;
            let s = state(cpu).surface(src_id).cloned();
            let s = s.ok_or(DDERR_INVALIDOBJECT)?;
            // Blocks are copied whole where they can be. The rectangles a
            // clip leaves don't overlap and lie within the destination's,
            // so they cover it when their areas add up to its area.
            let size = |r: &Rect| r.width() as i64 * r.height() as i64;
            let covered: i64 = rects.iter().map(size).sum();
            let whole = area == op.dst && covered == size(&op.dst);
            let copied = plan == Plan::Copy
                && whole
                && !op.mirror_x
                && !op.mirror_y
                && dxt_blt::copy(cpu, &s, &sr, &d, &op.dst).is_ok();
            if !copied {
                // A copy that cuts blocks, stretches or mirrors has its
                // blocks compressed again, as other sources do.
                let mirror = [op.mirror_x, op.mirror_y];
                dxt_blt::compress(cpu, &s, &sr, &d, &op.dst, &rects, mirror)?;
            }
            surface::changed(cpu, dst_id);
            return Ok(pixels);
        }
        _ => {}
    }
    surface::shown(cpu, dst_id);
    if d.memory == surface::MEM_CARD && op.src.is_none() && op.dst_key.is_none() {
        super::voodoo::fill(cpu, &d, &rects, op.fill);
        surface::changed(cpu, dst_id);
        return Ok(pixels);
    }
    if depth_fill(cpu, dst_id, &d, &rects, op) {
        surface::changed(cpu, dst_id);
        return Ok(pixels);
    }
    // A ToadForce fills and copies in its own memory. The other adapters
    // don't come here, which would copy the source's description for
    // nothing on every blit.
    let plain = op.dxt.is_none() && op.dst_key.is_none() && !op.mirror_x && !op.mirror_y;
    if plain && crate::win32::screen::is_toadforce(cpu) {
        let blit = super::toadforce::Blit {
            dst: &d,
            rects: &rects,
            area: op.dst,
        };
        let done = match op.src {
            None => super::toadforce::fill(cpu, &blit, op.fill),
            Some((src_id, from)) => state(cpu)
                .surface(src_id)
                .cloned()
                .is_some_and(|s| super::toadforce::copy(cpu, &blit, &s, &from, op.src_key)),
        };
        if done {
            surface::changed(cpu, dst_id);
            return Ok(pixels);
        }
    }
    let gpu = super::gpu_blt::Blit {
        dst_id,
        dst: &d,
        area: op.dst,
        rects: &rects,
        src: op.src,
        fill: op.fill,
        src_key: op.src_key,
        dst_key: op.dst_key,
        mirror: [op.mirror_x, op.mirror_y],
    };
    if op.dxt.is_none() && super::gpu_blt::run(cpu, &gpu) {
        // The renderer copied the pixels in its own copy of the card's
        // memory, not through `screen::write`, which counts them.
        let bytes = d.bytes_per_pixel();
        crate::win32::screen::drew_rects(cpu, d.bits, d.pitch, bytes, &rects, true);
        surface::changed(cpu, dst_id);
        return Ok(pixels);
    }
    let (dw, dh) = (op.dst.width() as i64, op.dst.height() as i64);
    let decode = op.dxt == Some(Plan::Decode);
    // Where the source's pixels start, in the destination's.
    let mut origin = (op.dst.left, op.dst.top);
    // The source's pixels, its rectangle's only. A DXT source's are
    // decoded already stretched and mirrored, in the destination's
    // format, over the part of its rectangle on the surface: a rectangle
    // a clipper cuts may reach far outside it.
    let source = match op.src {
        Some((src_id, r)) => {
            let Some(s) = state(cpu).surface(src_id).cloned() else {
                return Err(DDERR_INVALIDOBJECT);
            };
            if decode {
                let mirror = [op.mirror_x, op.mirror_y];
                let data = dxt_blt::decode(cpu, &s, &r, &op.dst, &area, mirror, &d);
                origin = (area.left, area.top);
                let size = Rect::new(0, 0, area.width(), area.height());
                Some((data, d.clone(), size))
            } else {
                Some((load(cpu, &s, &r), s, r))
            }
        }
        None => None,
    };
    // A copy of the same size, not mirrored, takes the source's rows as
    // they are, and so does a decoded DXT source.
    let unscaled = decode
        || source.as_ref().is_some_and(|(_, _, sr)| {
            sr.width() as i64 == dw && sr.height() as i64 == dh && !op.mirror_x && !op.mirror_y
        });
    let src_key = match (&source, op.src_key) {
        (Some((_, s, _)), Some(k)) => Some(Key::new(k, s)),
        _ => None,
    };
    let dst_key = op.dst_key.map(|k| Key::new(k, &d));
    // Where the pixel under the destination's (`x`, `y`) is in the
    // source's, of an unscaled copy.
    let src_width = source.as_ref().map_or(0, |(_, _, sr)| sr.width() as usize);
    let src_at =
        |x: i32, y: i32| ((y - origin.1) as usize * src_width + (x - origin.0) as usize) * bytes;
    // A blit through no key puts its pixels over all that was there: the
    // destination isn't read. A fill or an unscaled copy stores its rows
    // as they are.
    let keyless = dst_key.is_none() && src_key.is_none();
    let overwrite = keyless && (source.is_none() || unscaled);
    let unscaled_source = source.as_ref().filter(|_| unscaled).map(|(data, ..)| data);
    // Of a copy that isn't unscaled, the byte in a row of the source
    // where the pixel under each column of `area` starts, worked out once
    // a blit rather than for each pixel.
    let columns: Vec<usize> = match &source {
        Some((_, _, sr)) if !unscaled => {
            let sw = sr.width() as i64;
            (area.left..area.right)
                .map(|x| {
                    let u = (x - op.dst.left) as i64;
                    let u = if op.mirror_x { dw - 1 - u } else { u };
                    (u * sw / dw) as usize * bytes
                })
                .collect()
        }
        _ => Vec::new(),
    };
    // The columns of the rectangle `r`.
    let columns_of =
        |r: &Rect| &columns[(r.left - area.left) as usize..(r.right - area.left) as usize];
    // The row of the source under the destination's row `y`, of a copy
    // that isn't unscaled.
    let source_span = |data: &[u8], sr: &Rect, y: i32| -> std::ops::Range<usize> {
        let (sw, sh) = (sr.width() as i64, sr.height() as i64);
        let v = (y - op.dst.top) as i64;
        let v = if op.mirror_y { dh - 1 - v } else { v };
        let start = (v * sh / dh * sw) as usize * bytes;
        debug_assert!(start + sw as usize * bytes <= data.len());
        start..start + sw as usize * bytes
    };
    // A copy through a source key alone puts the source's pixels outside
    // the key over those of the destination, which it doesn't read: the
    // runs of them are written, and the pixels between are left as they
    // are. On a card the destination then needn't be brought up to date
    // first: the runs take their turn behind the drawing queued before
    // (`screen::write_runs`), as the card's 2D engine's blit does. The
    // 3dfx device's buffers (`MEM_CARD`) keep the rows written whole:
    // each write there sets up the card's frame buffer access first.
    let key_only = src_key.filter(|_| dst_key.is_none() && d.memory != surface::MEM_CARD);
    for r in &rects {
        if let (Some(key), Some((data, _, sr))) = (key_only, &source) {
            let len = r.width() as usize * bytes;
            let mut row = vec![0; len];
            let mut runs = Vec::new();
            let mut out = Vec::new();
            for y in r.top..r.bottom {
                let source_row: &[u8] = if unscaled {
                    let from = src_at(r.left, y);
                    &data[from..from + len]
                } else {
                    let from = &data[source_span(data, sr, y)];
                    stretch_row(bytes, &mut row, from, columns_of(r));
                    &row
                };
                let at = offset(&d, r.left, y);
                unkeyed_runs(bytes, source_row, key, |start, end| {
                    runs.push((at + start as u32, end - start));
                    out.extend_from_slice(&source_row[start..end]);
                });
            }
            surface::write_runs(cpu, &d, &runs, &out);
            continue;
        }
        let len = r.width() as usize * bytes;
        let rows = r.height() as usize;
        if overwrite {
            let data: Cow<[u8]> = match &source {
                // The source's rows as they are, when they are as wide.
                Some((data, ..)) if r.width() as usize == src_width => {
                    Cow::Borrowed(&data[src_at(r.left, r.top)..][..len * rows])
                }
                Some((data, ..)) => (r.top..r.bottom)
                    .flat_map(|y| &data[src_at(r.left, y)..][..len])
                    .copied()
                    .collect(),
                None => {
                    let value = &op.fill.to_le_bytes()[..bytes];
                    Cow::Owned(value.repeat(r.width() as usize * rows))
                }
            };
            store(cpu, &d, r, &data);
            continue;
        }
        let mut out = if keyless {
            vec![0; len * rows]
        } else {
            load(cpu, &d, r)
        };
        for (dst_row, y) in out.chunks_exact_mut(len).zip(r.top..) {
            if let Some(data) = unscaled_source {
                let from = src_at(r.left, y);
                merge(bytes, dst_row, &data[from..from + len], src_key, dst_key);
                continue;
            }
            let from = source
                .as_ref()
                .map(|(data, _, sr)| &data[source_span(data, sr, y)]);
            if let (Some(from), true) = (from, keyless) {
                stretch_row(bytes, dst_row, from, columns_of(r));
                continue;
            }
            // For each pixel, the source's column: none for a fill.
            let columns: &[usize] = if from.is_some() { columns_of(r) } else { &[] };
            let columns = columns
                .iter()
                .map(|&c| Some(c))
                .chain(std::iter::repeat(None));
            for (i, column) in columns.take(r.width() as usize).enumerate() {
                let at = i * bytes;
                let value = match from.zip(column) {
                    Some((from, column)) => {
                        let value = get(from, column, bytes);
                        if src_key.is_some_and(|k| k.holds(value)) {
                            continue;
                        }
                        value
                    }
                    None => op.fill,
                };
                if dst_key.is_some_and(|k| !k.holds(get(dst_row, at, bytes))) {
                    continue;
                }
                put(dst_row, at, bytes, value);
            }
        }
        store(cpu, &d, r, &out);
    }
    surface::changed(cpu, dst_id);
    Ok(pixels)
}

/// The surface `this` is, if a blit can draw on it or read it.
fn ready(cpu: &mut Cpu, this: u32) -> Result<(u32, Surface), u32> {
    let (_, id) = surface_of(cpu, this)?;
    // What Direct3D drew in a 16-bit shadow of it, first.
    super::d3d::shadow::expose(cpu, id);
    let s = state(cpu).surface(id).cloned().ok_or(DDERR_INVALIDOBJECT)?;
    if s.lost.get() {
        return Err(DDERR_SURFACELOST);
    }
    if s.locked || s.dc != 0 {
        return Err(DDERR_SURFACEBUSY);
    }
    Ok((id, s))
}

/// What a blit to surface `dst` comes to while a flip holds that
/// (`surface::drawing_held`): one that `waits` waits. So does a copy from
/// system memory, whatever its flags (`fixtures/probe-flip-pending`).
fn held(cpu: &mut Cpu, dst: u32, op: &Op, waits: bool) -> Option<Option<u32>> {
    let memory = |s: &Surface| s.memory == surface::MEM_SYSTEM;
    let copied = (op.src).is_some_and(|(id, _)| state(cpu).surface(id).is_some_and(memory));
    surface::drawing_held(cpu, dst, waits || copied)
}

/// Read a COLORKEY at `at`.
fn read_key(cpu: &mut Cpu, at: u32) -> (u32, u32) {
    (cpu.bus.guest_read_32(at), cpu.bus.guest_read_32(at + 4))
}

/// Blt(this, dest rect, source, source rect, flags, fx).
pub fn blt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, dst_rect, src, src_rect, flags, fx] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (dst_id, d) = hr!(ready(cpu, this));
    if flags & DDBLT_KEYSRC != 0 && flags & DDBLT_KEYSRCOVERRIDE != 0
        || flags & DDBLT_KEYDEST != 0 && flags & DDBLT_KEYDESTOVERRIDE != 0
    {
        return Some(DDERR_INVALIDPARAMS);
    }
    let uses_fx = DDBLT_KEYSRCOVERRIDE
        | DDBLT_KEYDESTOVERRIDE
        | DDBLT_DDFX
        | DDBLT_ROP
        | DDBLT_COLORFILL
        | DDBLT_DEPTHFILL
        | DDBLT_ROTATIONANGLE;
    let alpha_overrides = DDBLT_ALPHADESTCONSTOVERRIDE
        | DDBLT_ALPHADESTSURFACEOVERRIDE
        | DDBLT_ALPHASRCCONSTOVERRIDE
        | DDBLT_ALPHASRCSURFACEOVERRIDE;
    // Windows checks the structure size for a supplied DDBLTFX.
    // The alpha overrides also need one when no effect data is read.
    if fx == 0 && flags & (uses_fx | alpha_overrides) != 0 {
        return Some(DDERR_INVALIDPARAMS);
    }
    if fx != 0 {
        let bytes = if flags & uses_fx == 0 {
            size_of::<u32>()
        } else {
            FX_SIZE as usize
        };
        if !cpu.bus.guest_probe(fx, bytes, false) || cpu.bus.guest_read_32(fx) != FX_SIZE {
            return Some(DDERR_INVALIDPARAMS);
        }
    }
    if flags & DDBLT_ZBUFFER != 0 {
        return Some(DDERR_NOZBUFFERHW);
    }
    if flags & (DDBLT_ROTATIONANGLE | DDBLT_DDROPS) != 0 {
        return Some(DDERR_NOROTATIONHW);
    }
    // The destination's rectangle: inside it, unless a clipper cuts it.
    let clip = if d.clipper != 0 {
        super::clipper::region(cpu, d.clipper)
    } else {
        None
    };
    let dst = if dst_rect != 0 {
        if !cpu.bus.guest_probe(dst_rect, 16, false) {
            return Some(DDERR_INVALIDPARAMS);
        }
        let r = Rect::read(cpu, dst_rect);
        let inside = surface::bounds(&d).intersect(&r) == r;
        // One a clipper cuts may be outside, but no wider than an i32.
        let huge = r.right as i64 - r.left as i64 > i32::MAX as i64
            || r.bottom as i64 - r.top as i64 > i32::MAX as i64;
        if r.left >= r.right || r.top >= r.bottom || huge || (!inside && clip.is_none()) {
            return Some(DDERR_INVALIDRECT);
        }
        r
    } else {
        surface::bounds(&d)
    };
    let mut op = Op {
        dst,
        clip,
        ..Op::default()
    };
    let rop = if flags & DDBLT_ROP != 0 {
        cpu.bus.guest_read_32(fx + FX_ROP)
    } else {
        SRCCOPY
    };
    let fill = if flags & (DDBLT_COLORFILL | DDBLT_DEPTHFILL) != 0 {
        Some(cpu.bus.guest_read_32(fx + FX_FILL))
    } else {
        match rop {
            SRCCOPY => None,
            BLACKNESS => Some(0),
            WHITENESS => Some(u32::MAX),
            _ => return Some(DDERR_NORASTEROPHW),
        }
    };
    if let Some(value) = fill {
        if d.compressed() {
            return Some(DDERR_UNSUPPORTED);
        }
        let bits = d.format.bits.min(32);
        op.fill = if bits >= 32 {
            value
        } else {
            value & ((1 << bits) - 1)
        };
    } else {
        if src == 0 {
            return Some(DDERR_INVALIDPARAMS);
        }
        // A fault left from earlier in the call (writing a Direct3D
        // shadow into the destination, say) isn't the source's, and the
        // arm below would drop it: the call ends here, and the program
        // gets the fault or the call runs again after it.
        if cpu.bus.guest_faulted() {
            return None;
        }
        let (src_id, s) = match ready(cpu, src) {
            Ok(v) => v,
            Err(DDERR_SURFACEBUSY) if surface_of(cpu, src).is_ok_and(|(_, i)| i == dst_id) => {
                return Some(DDERR_SURFACEBUSY);
            }
            // A source that isn't a surface is DDERR_INVALIDPARAMS on
            // Windows 98 SE, as NULL is, and a pointer to memory the
            // program can't read raises no exception in it: Blt checks
            // the pointer first (`fixtures/probe-ddraw-bad-surface`).
            // BltFast doesn't, and faults. A page the system puts there
            // keeps its fault, and the call runs again after it.
            Err(DDERR_INVALIDOBJECT) => {
                cpu.bus.take_access_violation();
                return Some(DDERR_INVALIDPARAMS);
            }
            Err(e) => return Some(e),
        };
        if s.compressed() || d.compressed() {
            op.dxt = Some(hr!(dxt_blt::plan(&s, &d)));
        } else if s.format.bits != d.format.bits {
            return Some(DDERR_INVALIDPIXELFORMAT);
        }
        let r = hr!(surface::rect_in(cpu, &s, src_rect));
        op.src = Some((src_id, r));
        if flags & DDBLT_KEYSRC != 0 {
            if s.key_set & 1 << KEY_SRC_BLT == 0 {
                return Some(DDERR_INVALIDPARAMS);
            }
            op.src_key = Some(s.keys[KEY_SRC_BLT]);
        }
        if flags & DDBLT_KEYSRCOVERRIDE != 0 {
            op.src_key = Some(read_key(cpu, fx + FX_SRC_KEY));
        }
        if flags & DDBLT_KEYDEST != 0 {
            // The destination key: the source's, as Windows takes it,
            // or the destination's own.
            let key = if s.key_set & 1 << KEY_DEST_BLT != 0 {
                s.keys[KEY_DEST_BLT]
            } else if d.key_set & 1 << KEY_DEST_BLT != 0 {
                d.keys[KEY_DEST_BLT]
            } else {
                s.keys[KEY_DEST_BLT]
            };
            op.dst_key = Some(key);
        }
    }
    if flags & DDBLT_KEYDESTOVERRIDE != 0 {
        op.dst_key = Some(read_key(cpu, fx + FX_DEST_KEY));
    }
    if op.dxt.is_some() {
        // A source key Blt asks for without the source having one was
        // DDERR_INVALIDPARAMS above.
        hr!(dxt_blt::keys(
            op.src_key.is_some(),
            true,
            op.dst_key.is_some()
        ));
    }
    // Rotation and mirroring operate on the source, so a fill has
    // neither. Diplomacy supplies a rotation flag on its color clear.
    if flags & DDBLT_DDFX != 0 && op.src.is_some() {
        let ddfx = cpu.bus.guest_read_32(fx + FX_DDFX);
        if ddfx & DDBLTFX_ROTATE != 0 {
            return Some(DDERR_NOROTATIONHW);
        }
        op.mirror_x = ddfx & DDBLTFX_MIRRORLEFTRIGHT != 0;
        op.mirror_y = ddfx & DDBLTFX_MIRRORUPDOWN != 0;
    }
    let (vtable, _) = hr!(surface_of(cpu, this));
    let waits = surface::waits(vtable, flags, DDBLT_WAIT, DDBLT_DONOTWAIT);
    if let Some(held) = held(cpu, dst_id, &op, waits) {
        return held;
    }
    Some(match run(cpu, dst_id, &op) {
        Ok(()) => DD_OK,
        Err(e) => e,
    })
}

/// BltFast(this, x, y, source, source rect, flags).
pub fn blt_fast(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, x, y, src, src_rect, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (dst_id, d) = hr!(ready(cpu, this));
    if src == 0 {
        return Some(DDERR_INVALIDPARAMS);
    }
    if flags & DDBLTFAST_SRCCOLORKEY != 0 && flags & DDBLTFAST_DESTCOLORKEY != 0 {
        return Some(DDERR_INVALIDPARAMS);
    }
    let (src_id, s) = hr!(ready(cpu, src));
    if d.clipper != 0 {
        return Some(DDERR_BLTFASTCANTCLIP);
    }
    let dxt = if s.compressed() || d.compressed() {
        Some(hr!(dxt_blt::plan(&s, &d)))
    } else if s.format.bits != d.format.bits {
        return Some(DDERR_INVALIDPIXELFORMAT);
    } else {
        None
    };
    let r = hr!(surface::rect_in(cpu, &s, src_rect));
    let (x, y) = (x as i32, y as i32);
    let (Some(right), Some(bottom)) = (x.checked_add(r.width()), y.checked_add(r.height())) else {
        return Some(DDERR_INVALIDRECT);
    };
    let dst = Rect::new(x, y, right, bottom);
    if x < 0 || y < 0 || surface::bounds(&d).intersect(&dst) != dst {
        return Some(DDERR_INVALIDRECT);
    }
    if dxt.is_some() {
        hr!(dxt_blt::keys(
            flags & DDBLTFAST_SRCCOLORKEY != 0,
            s.key_set & 1 << KEY_SRC_BLT != 0,
            flags & DDBLTFAST_DESTCOLORKEY != 0
        ));
    }
    let mut op = Op {
        dst,
        src: Some((src_id, r)),
        dxt,
        ..Op::default()
    };
    if flags & DDBLTFAST_SRCCOLORKEY != 0 && s.key_set & 1 << KEY_SRC_BLT != 0 {
        op.src_key = Some(s.keys[KEY_SRC_BLT]);
    }
    if flags & DDBLTFAST_DESTCOLORKEY != 0 && d.key_set & 1 << KEY_DEST_BLT != 0 {
        op.dst_key = Some(d.keys[KEY_DEST_BLT]);
    }
    let (vtable, _) = hr!(surface_of(cpu, this));
    let waits = surface::waits(vtable, flags, DDBLTFAST_WAIT, DDBLTFAST_DONOTWAIT);
    if let Some(held) = held(cpu, dst_id, &op, waits) {
        return held;
    }
    Some(match run(cpu, dst_id, &op) {
        Ok(()) => DD_OK,
        Err(e) => e,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voodoo::workers::Job;
    use crate::voodoo::{Board, Voodoo};
    use std::sync::{Arc, Condvar, Mutex};

    const KEY: u32 = 0xE01C;

    /// A 16-bit surface of `width` by `height` pixels in `memory` at
    /// `bits`.
    fn surface(memory: u32, bits: u32, width: u32, height: u32) -> Surface {
        let format = super::super::Format {
            flags: surface::DDPF_RGB,
            bits: 16,
            r: 0xF800,
            g: 0x07E0,
            b: 0x001F,
            ..Default::default()
        };
        Surface {
            width,
            height,
            pitch: width * 2,
            format,
            memory,
            bits,
            ..Default::default()
        }
    }

    fn add(cpu: &mut Cpu, s: Surface) -> u32 {
        let object = super::super::Object {
            surface: Some(s),
            ..Default::default()
        };
        state(cpu).add(object)
    }

    /// A source-keyed blit from system memory onto a Voodoo3's back
    /// buffer comes after the 3D drawing queued before it, as the card's
    /// 2D engine draws it in its turn, without waiting for that drawing:
    /// the render threads are held at a gate while the blits run. If a
    /// blit waits for them after all, a watchdog opens the gate after a
    /// while and the test fails, instead of waiting for ever.
    #[test]
    fn a_keyed_blit_onto_the_card_takes_its_turn_behind_the_3d_drawing() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.configure_voodoo(Some(Board::Voodoo3));
        cpu.bus.voodoo = Some(Voodoo::with_workers(Board::Voodoo3, 2));
        const BACK: u32 = 0x1_0000;
        let (width, height) = (16, 4);
        let dst = add(&mut cpu, surface(surface::MEM_VIDEO, BACK, width, height));
        // A 4x2 source with the key in four of its pixels.
        const SYS: u32 = 0x2_0000;
        let pixels = [KEY, 1, 2, KEY, 3, KEY, KEY, 4];
        for (i, &p) in pixels.iter().enumerate() {
            cpu.bus.guest_write_16(SYS + 2 * i as u32, p as u16);
        }
        let src = add(&mut cpu, surface(surface::MEM_SYSTEM, SYS, 4, 2));
        // The drawing queued before: the render threads wait at the gate,
        // then fill the back buffer with 1111h.
        let gate: Arc<(Mutex<bool>, Condvar)> = Arc::default();
        let v = cpu.bus.voodoo.as_ref().unwrap();
        let fb = v.fbi.ram.clone();
        let filled = vec![0x11; (width * height * 2) as usize];
        v.submit_outside(Job::Hold(gate.clone()), None);
        v.submit_outside(Job::bytes(fb, BACK as usize, filled), None);
        // One copy as it is, and one stretched to twice its size.
        let copy = |dst: Rect| Op {
            dst,
            src: Some((src, Rect::new(0, 0, 4, 2))),
            src_key: Some((KEY, KEY)),
            ..Default::default()
        };
        let open = |gate: &Arc<(Mutex<bool>, Condvar)>| {
            *gate.0.lock().unwrap() = true;
            gate.1.notify_all();
        };
        let (done, wait) = std::sync::mpsc::channel::<()>();
        let late = std::thread::scope(|s| {
            let (gate, open) = (&gate, &open);
            let watchdog = s.spawn(move || {
                let late = wait
                    .recv_timeout(std::time::Duration::from_secs(10))
                    .is_err();
                if late {
                    open(gate);
                }
                late
            });
            assert_eq!(run(&mut cpu, dst, &copy(Rect::new(2, 1, 6, 3))), Ok(()));
            assert_eq!(run(&mut cpu, dst, &copy(Rect::new(8, 0, 16, 4))), Ok(()));
            // Gone if the watchdog gave up waiting.
            let _ = done.send(());
            watchdog.join().unwrap()
        });
        assert!(!late, "the blits waited for the 3D drawing");
        open(&gate);
        let mut memory = vec![0; (width * height * 2) as usize];
        crate::win32::screen::read(&mut cpu, BACK, &mut memory);
        let at = |x: u32, y: u32| {
            let i = ((y * width + x) * 2) as usize;
            u16::from_le_bytes([memory[i], memory[i + 1]]) as u32
        };
        // The pixels of the source in the key show the drawing.
        let shown = |p: u32| if p == KEY { 0x1111 } else { p };
        for y in 0..height {
            for x in 0..width {
                let want = match (x, y) {
                    (2..6, 1..3) => shown(pixels[((y - 1) * 4 + x - 2) as usize]),
                    (8..16, _) => shown(pixels[(y / 2 * 4 + (x - 8) / 2) as usize]),
                    _ => 0x1111,
                };
                assert_eq!(at(x, y), want, "pixel ({x}, {y})");
            }
        }
    }

    /// Stretched and mirrored copies between surfaces in system memory,
    /// through no key, a source key and a destination key, and cut by a
    /// clipper, take for each destination pixel the source pixel under
    /// its top left corner: column `u * sw / dw` and row `v * sh / dh`
    /// of the source's rectangle, `u` and `v` counted from the far side
    /// when mirrored.
    #[test]
    fn stretched_copies_take_the_source_pixel_under_each_corner() {
        const SRC: u32 = 0x1_0000;
        const DST: u32 = 0x2_0000;
        let (sw, sh) = (5u32, 3u32);
        let (width, height) = (13u32, 7u32);
        // Each source pixel different, one of them the key.
        let source = |x: u32, y: u32| {
            if (x, y) == (2, 1) {
                KEY
            } else {
                0x100 + y * 16 + x
            }
        };
        let fresh = |cpu: &mut Cpu| {
            for y in 0..height {
                for x in 0..width {
                    let old = if (x + y) % 3 == 0 {
                        KEY
                    } else {
                        0x7000 + y * 16 + x
                    };
                    cpu.bus
                        .guest_write_16(DST + 2 * (y * width + x), old as u16);
                }
            }
        };
        let read = |cpu: &mut Cpu| -> Vec<u32> {
            (0..width * height)
                .map(|i| cpu.bus.guest_read_16(DST + 2 * i) as u32)
                .collect()
        };
        let cases = [
            // Destination, mirrored, source key, destination key, clip.
            (Rect::new(1, 0, 12, 7), [false, false], false, false, None),
            (Rect::new(0, 1, 13, 6), [true, true], false, false, None),
            (Rect::new(2, 2, 5, 4), [false, false], true, false, None),
            (Rect::new(0, 0, 8, 7), [true, false], true, false, None),
            (Rect::new(1, 0, 12, 7), [false, true], false, true, None),
            (
                Rect::new(-3, 1, 9, 6),
                [true, false],
                false,
                false,
                Some(Rect::new(0, 2, 7, 6)),
            ),
        ];
        for (n, (dst_rect, mirror, src_key, dst_key, clip)) in cases.into_iter().enumerate() {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            for y in 0..sh {
                for x in 0..sw {
                    cpu.bus
                        .guest_write_16(SRC + 2 * (y * sw + x), source(x, y) as u16);
                }
            }
            let src = add(&mut cpu, surface(surface::MEM_SYSTEM, SRC, sw, sh));
            let dst = add(&mut cpu, surface(surface::MEM_SYSTEM, DST, width, height));
            fresh(&mut cpu);
            let before = read(&mut cpu);
            let op = Op {
                dst: dst_rect,
                src: Some((src, Rect::new(0, 0, sw as i32, sh as i32))),
                src_key: src_key.then_some((KEY, KEY)),
                dst_key: dst_key.then_some((KEY, KEY)),
                mirror_x: mirror[0],
                mirror_y: mirror[1],
                clip: clip.map(Region::from_rect),
                ..Default::default()
            };
            assert_eq!(run(&mut cpu, dst, &op), Ok(()), "case {n}");
            let after = read(&mut cpu);
            let (dw, dh) = (dst_rect.width() as i64, dst_rect.height() as i64);
            let drawn = clip.unwrap_or(dst_rect);
            for y in 0..height as i32 {
                for x in 0..width as i32 {
                    let i = (y as u32 * width + x as u32) as usize;
                    let mut want = before[i];
                    if dst_rect.contains(x, y) && drawn.contains(x, y) {
                        let mut u = (x - dst_rect.left) as i64;
                        let mut v = (y - dst_rect.top) as i64;
                        if mirror[0] {
                            u = dw - 1 - u;
                        }
                        if mirror[1] {
                            v = dh - 1 - v;
                        }
                        let p = source((u * sw as i64 / dw) as u32, (v * sh as i64 / dh) as u32);
                        let keyed = src_key && p == KEY || dst_key && before[i] != KEY;
                        if !keyed {
                            want = p;
                        }
                    }
                    assert_eq!(after[i], want, "case {n}, pixel ({x}, {y})");
                }
            }
        }
    }

    /// A surface in system memory at `bits` of `width` by `height` pixels,
    /// `depth` bits a pixel: palette indices at 8, RGB above.
    fn surface_of_depth(bits: u32, width: u32, height: u32, depth: u32) -> Surface {
        let (flags, r, g, b) = match depth {
            8 => (surface::DDPF_PALETTEINDEXED8 | surface::DDPF_RGB, 0, 0, 0),
            16 => (surface::DDPF_RGB, 0xF800, 0x07E0, 0x001F),
            _ => (surface::DDPF_RGB, 0xFF_0000, 0xFF00, 0xFF),
        };
        let format = super::super::Format {
            flags,
            bits: depth,
            r,
            g,
            b,
            ..Default::default()
        };
        Surface {
            width,
            height,
            pitch: width * depth / 8,
            format,
            memory: surface::MEM_SYSTEM,
            bits,
            ..Default::default()
        }
    }

    /// Stretched copies, mirrored or not, through no key, a source key, a
    /// destination key or both, and cut by clippers with the destination
    /// rectangle partly off the surface, at every depth and at many sizes
    /// up and down: each destination pixel takes the source pixel at
    /// column `u * sw / dw` and row `v * sh / dh` of the source's
    /// rectangle, `u` and `v` counted from the far side when mirrored, as
    /// a blit worked out pixel by pixel took it.
    #[test]
    fn stretched_copies_match_the_pixel_by_pixel_rule() {
        const SRC: u32 = 0x1_0000;
        const DST: u32 = 0x3_0000;
        let mut seed = 0x2545_F491u32;
        let mut next = |n: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % n
        };
        for depth in [8, 16, 24, 32] {
            let bytes = depth / 8;
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            for case in 0..300 {
                // The source's surface, and a rectangle of it.
                let (sw, sh) = (1 + next(16), 1 + next(10));
                let (sx, sy) = (next(4), next(3));
                let s = surface_of_depth(SRC, sw + sx + next(3), sh + sy + 1, depth);
                let s_bytes = s.pitch * s.height;
                // Few values, so that keys hit.
                for i in 0..s_bytes {
                    cpu.bus.guest_write_8(SRC + i, next(3) as u8 * 0x41);
                }
                let src_rect = Rect::new(sx as i32, sy as i32, (sx + sw) as i32, (sy + sh) as i32);
                // The destination, and a rectangle on it or, cut by a
                // clipper, partly off it.
                let (width, height) = (1 + next(30), 1 + next(14));
                let d = surface_of_depth(DST, width, height, depth);
                let clip = match next(3) {
                    0 => None,
                    1 => Some(Region::from_rect(Rect::new(
                        next(width) as i32 - 2,
                        next(height) as i32 - 2,
                        (width + 2) as i32,
                        (height + 2) as i32,
                    ))),
                    _ => {
                        let (x, y) = (next(width) as i32, next(height) as i32);
                        let left = Rect::new(-5, -5, x, height as i32 + 5);
                        let low = Rect::new(x, y, width as i32 + 5, height as i32 + 5);
                        Some(Region::from_rect(left).or_rect(&low))
                    }
                };
                let dst_rect = if clip.is_some() {
                    let (l, t) = (next(width + 6) as i32 - 4, next(height + 6) as i32 - 4);
                    Rect::new(l, t, l + 1 + next(40) as i32, t + 1 + next(20) as i32)
                } else {
                    let (l, t) = (next(width), next(height));
                    let (w, h) = (1 + next(width - l), 1 + next(height - t));
                    Rect::new(l as i32, t as i32, (l + w) as i32, (t + h) as i32)
                };
                for i in 0..d.pitch * height {
                    cpu.bus.guest_write_8(DST + i, next(3) as u8 * 0x41);
                }
                let src_key = next(2) == 0;
                let dst_key = next(3) == 0;
                // A key that is a value the pixels take.
                let key = (0..bytes).fold(0, |key, i| key | (next(3) * 0x41) << (8 * i));
                let src = add(&mut cpu, s.clone());
                let dst = add(&mut cpu, d.clone());
                let before: Vec<u8> = (0..d.pitch * height)
                    .map(|i| cpu.bus.guest_read_8(DST + i))
                    .collect();
                let source: Vec<u8> = (0..s_bytes)
                    .map(|i| cpu.bus.guest_read_8(SRC + i))
                    .collect();
                let (mirror_x, mirror_y) = (next(2) == 0, next(2) == 0);
                let op = Op {
                    dst: dst_rect,
                    src: Some((src, src_rect)),
                    src_key: src_key.then_some((key, key)),
                    dst_key: dst_key.then_some((key, key)),
                    mirror_x,
                    mirror_y,
                    clip: clip.clone(),
                    ..Default::default()
                };
                assert_eq!(run(&mut cpu, dst, &op), Ok(()), "{depth} bits, case {case}");
                let after: Vec<u8> = (0..d.pitch * height)
                    .map(|i| cpu.bus.guest_read_8(DST + i))
                    .collect();
                let (skey, dkey) = (Key::new((key, key), &s), Key::new((key, key), &d));
                let (dw, dh) = (dst_rect.width() as i64, dst_rect.height() as i64);
                let b = bytes as usize;
                for y in 0..height as i32 {
                    for x in 0..width as i32 {
                        let at = y as usize * d.pitch as usize + x as usize * b;
                        let old = get(&before, at, b);
                        let mut want = old;
                        let drawn = clip.as_ref().is_none_or(|c| c.contains(x, y));
                        if dst_rect.contains(x, y) && drawn {
                            let mut u = (x - dst_rect.left) as i64;
                            let mut v = (y - dst_rect.top) as i64;
                            if mirror_x {
                                u = dw - 1 - u;
                            }
                            if mirror_y {
                                v = dh - 1 - v;
                            }
                            let px = sx as i64 + u * sw as i64 / dw;
                            let py = sy as i64 + v * sh as i64 / dh;
                            let from = py as usize * s.pitch as usize + px as usize * b;
                            let p = get(&source, from, b);
                            let keyed = src_key && skey.holds(p) || dst_key && !dkey.holds(old);
                            if !keyed {
                                want = p;
                            }
                        }
                        assert_eq!(
                            get(&after, at, b),
                            want,
                            "{depth} bits, case {case}, pixel ({x}, {y})"
                        );
                    }
                }
            }
        }
    }

    /// The emulated nanoseconds the blit `op` onto `dst` takes at
    /// `cycles`.
    fn blit_time(cpu: &mut Cpu, cycles: u64, dst: u32, op: &Op) -> u64 {
        cpu.bus.clock.set_cycles_per_ms(cycles as u32);
        let start = cpu.bus.clock.now_ns();
        assert_eq!(run(cpu, dst, op), Ok(()));
        cpu.bus.clock.now_ns() - start
    }

    /// Blits in system memory take the time the period PC's HEL took for
    /// them: the call's 11.3 us and 1.5 ns a byte written, 2.2 through a
    /// key, a copy or a fill. One that a clipper hides all of takes the
    /// call's time, and on a CPU four times as fast a blit takes a
    /// quarter of the time, as GDI's do.
    #[test]
    fn blits_in_system_memory_take_the_period_pcs_time() {
        use crate::win32::gdi32::draw::PERIOD_CYCLES;
        const SRC: u32 = 0x1_0000;
        const DST: u32 = 0x3_0000;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let src = add(&mut cpu, surface(surface::MEM_SYSTEM, SRC, 64, 48));
        let dst = add(&mut cpu, surface(surface::MEM_SYSTEM, DST, 64, 48));
        let whole = Rect::new(0, 0, 64, 48);
        let copy = Op {
            dst: whole,
            src: Some((src, whole)),
            ..Default::default()
        };
        let keyed = Op {
            dst: whole,
            src: Some((src, whole)),
            src_key: Some((KEY, KEY)),
            ..Default::default()
        };
        let fill = Op {
            dst: whole,
            fill: 0x1234,
            ..Default::default()
        };
        let hidden = Op {
            dst: whole,
            src: Some((src, whole)),
            clip: Some(Region::from_rect(Rect::new(100, 100, 200, 200))),
            ..Default::default()
        };
        let bytes = 64 * 48 * 2;
        let cases = [
            (&copy, 11_300 + bytes * 1_500 / 1000),
            (&keyed, 11_300 + bytes * 2_200 / 1000),
            (&fill, 11_300 + bytes * 1_500 / 1000),
            (&hidden, 11_300),
        ];
        for (n, (op, want)) in cases.into_iter().enumerate() {
            let ns = blit_time(&mut cpu, PERIOD_CYCLES, dst, op);
            assert!(ns.abs_diff(want) < 20, "case {n}: {ns} ns, {want} wanted");
            let ns = blit_time(&mut cpu, 4 * PERIOD_CYCLES, dst, op);
            let want = want / 4;
            assert!(ns.abs_diff(want) < 20, "case {n}, 4x: {ns} ns, {want} wanted");
        }
    }

    /// A blit that crosses the bus takes its time for each byte: 20 ns a
    /// byte written to a card's memory, 185 read from it, both through
    /// the 3dfx device's linear frame buffer. The display card's blitter
    /// fills and copies within its memory, and the 3dfx device's
    /// fastfill fills its, in the call's time.
    #[test]
    fn blits_across_the_bus_take_its_time_and_the_cards_own_the_calls() {
        let sys = surface(surface::MEM_SYSTEM, 0, 640, 480);
        let vid = surface(surface::MEM_VIDEO, 0, 640, 480);
        let card = surface(surface::MEM_CARD, 0, 640, 480);
        let copy = Op::default();
        let keyed = Op {
            src_key: Some((KEY, KEY)),
            ..Default::default()
        };
        let dst_keyed = Op {
            dst_key: Some((KEY, KEY)),
            ..Default::default()
        };
        let pixels = 640 * 480;
        let bytes = pixels * 2;
        let cases = [
            (&vid, Some(&sys), &copy, 11_300 + bytes * 20),
            (&vid, Some(&sys), &keyed, 11_300 + bytes * 20),
            (&card, Some(&sys), &copy, 11_300 + bytes * 20),
            (&sys, Some(&vid), &copy, 11_300 + bytes * 185),
            (&card, Some(&card), &copy, 11_300 + bytes * 205),
            (&card, Some(&vid), &copy, 11_300 + bytes * 205),
            (&sys, Some(&sys), &copy, 11_300 + bytes * 3 / 2),
            (&vid, Some(&vid), &copy, 11_300),
            (&vid, Some(&vid), &keyed, 11_300),
            (&vid, None, &copy, 11_300),
            (&card, None, &copy, 11_300),
            (&sys, None, &copy, 11_300 + bytes * 3 / 2),
            // The fastfill can't test a destination key: the fill reads
            // and writes the 3dfx card's buffer across the bus, and so
            // does a copy onto it through one.
            (&card, None, &dst_keyed, 11_300 + bytes * 205),
            (&card, Some(&sys), &dst_keyed, 11_300 + bytes * 205),
            (&vid, None, &dst_keyed, 11_300),
            (&vid, Some(&sys), &dst_keyed, 11_300 + bytes * 20),
        ];
        for (n, (d, s, op, want)) in cases.into_iter().enumerate() {
            assert_eq!(blit_ns(d, s, op, pixels), want, "case {n}");
        }
        // Nothing drawn: the call's time.
        assert_eq!(blit_ns(&vid, Some(&sys), &copy, 0), 11_300);
    }
}
