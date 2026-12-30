//! What the OpenGL renderer draws (`renderer=opengl`). The software
//! rasterizer goes on keeping the card's memory, which games read back,
//! save states keep and screenshots show (drawing only what they can still
//! see, `backlog`); the mirror records the same drawing for the front end
//! to do again with OpenGL, at a higher resolution, for the window:
//! triangles as vertices carrying the values the card iterates, fastfills,
//! the pixels frame buffer writes left, the textures the triangles use
//! decoded as the card reads them into the RGBA bytes OpenGL uploads
//! (`Level`), and the buffers' pixels whenever their layout changes or a
//! state loads.

use super::NONE;
use super::raster::{RasterState, Stride, TmuRaster, TriParams, fetch_texel_in};
use super::texture::{PAGE_SHIFT, Tmu};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

/// A vertex: where it is in the buffer in pixels, rows counted from the
/// top of the buffer (the Y origin applied), and the values the card
/// iterates there: the colour in 8-bit units, Z in 16-bit units, W, and
/// each texture unit's S, T and W (16.32 values as numbers). The rest is
/// the triangle's and the same at its three vertices. `lod` is each unit's
/// level of detail without perspective (8.8, `Tmu::prepare`). `grad` is
/// each unit's gradients of S, T and W across the screen and down it, from
/// which a pixel in perspective works out its own level
/// (`raster::footprint`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub color: [f32; 4],
    pub zw: [f32; 2],
    pub tex: [[f32; 3]; 2],
    pub lod: [f32; 2],
    pub grad: [[[f32; 3]; 2]; 2],
}

/// A texture unit as triangles draw with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TexUnit {
    /// The texture (`Command::Texture`).
    pub texture: u32,
    pub mode: u32,
    /// The host requested point sampling; OpenGL may still blend mip levels
    /// when anisotropic filtering is enabled.
    pub unfiltered: bool,
    /// The size of level 0 in texels, which S and T count in.
    pub width: u32,
    pub height: u32,
    /// The level the texture starts with, and the level of detail's limits
    /// and bias, in 8.8.
    pub first_level: i32,
    pub lodmin: i32,
    pub lodmax: i32,
    pub lodbias: i32,
    /// The levels the texture has (`TmuRaster::lodmask`), and the fraction
    /// bits bilinear filtering blends with (`Chip::bilinear_mask`).
    pub lodmask: u32,
    pub bilinear_mask: i32,
    pub detailmax: i32,
    pub detailbias: i32,
    pub detailscale: u32,
}

/// Everything the triangles of a `Draw` draw with besides their vertices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawState {
    /// The colour buffer drawn into (its word offset in the frame buffer).
    pub dest: u32,
    pub fbz_color_path: u32,
    pub fbz_mode: u32,
    pub alpha_mode: u32,
    pub fog_mode: u32,
    pub za_color: u32,
    pub chroma_key: u32,
    /// chromaRange, a Voodoo2's (`RasterState::chroma_rejects`).
    pub chroma_range: u32,
    pub color0: u32,
    pub color1: u32,
    pub fog_color: u32,
    pub stipple: u32,
    pub yorigin: u32,
    /// The clip rectangle in buffer pixels (left, right, top, bottom
    /// rows), when fbzMode clips.
    pub clip: Option<[u32; 4]>,
    /// Whether there is an auxiliary (depth or alpha) buffer.
    pub aux: bool,
    pub fogblend: [u8; 64],
    /// The fog table deltas as the pipeline uses them: the chip's bits,
    /// negated where fogMode bit 7 and the delta's bit 1 say so.
    pub fogdelta: [i16; 64],
    /// TMU 0's configuration instead of its texels (`RasterState`).
    pub send_config: Option<u32>,
    pub tmu: [Option<TexUnit>; 2],
}

/// Triangles, three vertices each.
#[derive(Clone, Debug)]
pub struct Draw {
    pub state: DrawState,
    pub vertices: Vec<Vertex>,
}

/// A fastfill of a rectangle of buffer pixels (left, right, top, bottom,
/// the right and bottom ones not filled): the colour buffer `dest` with
/// `color` (RGB), the auxiliary buffer with `aux`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fill {
    pub dest: u32,
    pub rect: [u32; 4],
    pub color: Option<u32>,
    pub aux: Option<u16>,
    /// Whether the auxiliary buffer holds alpha rather than depth.
    pub alpha_planes: bool,
    /// With fbzMode's dithering, the 5-6-5 values the card fills a 4x4
    /// block of pixels with, by buffer row and column (each `& 3`). Boxed,
    /// so that it doesn't make every command bigger.
    pub pattern: Option<Box<[u16; 16]>>,
}

/// Pixels of a row as frame buffer writes left them, 5-6-5 colours in the
/// colour buffer `dest`, or with `dest` None depths (or alphas) in the
/// auxiliary buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    pub dest: Option<u32>,
    pub x: u32,
    pub y: u32,
    pub values: Vec<u16>,
}

/// The renderer's pictures of the buffers: their size in pixels, the
/// same for all of them (as wide as the widest buffer, `LayoutKey`), and
/// the word offsets of the colour buffers and the auxiliary buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub color: Vec<u32>,
    pub aux: Option<u32>,
}

/// The most colour buffers a layout has: a Voodoo2's three, and on a
/// Banshee or Voodoo3 the render targets a program draws into in turn
/// (`banshee_mirror_key`), such as a game's two back buffers and the
/// textures it draws into each frame.
pub const COLOR_BUFFERS: usize = 8;

/// A buffer of a layout: the byte offset of its first pixel (`NONE` for
/// none), how its rows lie in memory (linear or in a Banshee's tiles),
/// and its width in pixels. Each buffer has its own, so that a program
/// that draws into render targets of different widths in turn keeps
/// them all in one layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferKey {
    pub at: u32,
    pub stride: Stride,
    pub width: u32,
}

impl BufferKey {
    pub const NONE: Self = Self {
        at: NONE,
        stride: Stride::linear(0),
        width: 0,
    };

    pub fn new(at: u32, stride: Stride, width: u32) -> Self {
        if at == NONE {
            return Self::NONE;
        }
        Self { at, stride, width }
    }

    pub fn is_some(&self) -> bool {
        self.at != NONE
    }

    /// The bytes of the frame buffer its `height` rows take.
    pub fn span(&self, height: u32) -> (u64, u64) {
        let base = self.at as u64;
        (base, base + span(self.stride, height) as u64 * 2)
    }
}

/// What the layout is worked out from, which the card compares on every
/// command without building a `Layout`: the rows the buffers have, the
/// colour buffers and the auxiliary buffer (`BufferKey::NONE` where there
/// is none), and the width of the renderer's pictures, the widest
/// buffer's (`new`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutKey {
    pub width: u32,
    pub height: u32,
    pub color: [BufferKey; COLOR_BUFFERS],
    pub aux: BufferKey,
}

impl LayoutKey {
    /// The layout of these buffers, `height` rows each. The renderer
    /// draws every one of them in a picture as wide as the widest, and
    /// only a buffer's own columns are its pixels.
    pub fn new(height: u32, color: [BufferKey; COLOR_BUFFERS], aux: BufferKey) -> Self {
        let buffers = color.iter().chain([&aux]).filter(|b| b.is_some());
        Self {
            width: buffers.map(|b| b.width).max().unwrap_or(0).max(1),
            height,
            color,
            aux,
        }
    }

    /// The colour buffers there are.
    pub fn colors(&self) -> impl Iterator<Item = &BufferKey> + '_ {
        self.color.iter().filter(|b| b.is_some())
    }

    /// The colour buffer whose first byte is `at`, if there is one.
    pub fn color_at(&self, at: u32) -> Option<&BufferKey> {
        self.colors().find(|b| b.at == at)
    }

    /// The buffer with key `key` in the recording (`buffers`): a colour
    /// buffer by its word offset, or with None the auxiliary buffer.
    pub fn buffer(&self, key: Option<u32>) -> Option<&BufferKey> {
        match key {
            Some(offs) => self.color_at(offs.checked_mul(2)?),
            None => Some(&self.aux).filter(|b| b.is_some()),
        }
    }

    pub fn layout(&self) -> Layout {
        Layout {
            width: self.width,
            height: self.height,
            color: self.colors().map(|b| b.at / 2).collect(),
            aux: self.aux.is_some().then_some(self.aux.at / 2),
        }
    }

    /// The buffers: each one's word offset, its key in the recording (the
    /// offset for a colour buffer, None for the auxiliary buffer), its
    /// stride and its width.
    fn buffers(&self) -> impl Iterator<Item = (u32, Option<u32>, Stride, u32)> + '_ {
        let color = self
            .colors()
            .map(|b| (b.at / 2, Some(b.at / 2), b.stride, b.width));
        let aux = Some(self.aux).filter(|b| b.is_some());
        color.chain(aux.map(|b| (b.at / 2, None, b.stride, b.width)))
    }

    /// Where word `at` of the frame buffer is in the buffers: the buffer's
    /// key (`buffers`) and the pixel's column and row, if it is a pixel
    /// of one.
    pub fn locate(&self, at: u32) -> Option<(Option<u32>, u32, u32)> {
        self.buffers().find_map(|(base, key, stride, width)| {
            let (x, y) = pixel_at(stride, at.checked_sub(base)? as usize)?;
            (x < width && y < self.height).then_some((key, x, y))
        })
    }

    /// `locate`, and how many words from `at` on are the buffer's next
    /// pixels in that row: to its end, or to the end of the tile's part of
    /// it. Only the auxiliary buffer can share memory with the others
    /// (`aux_overlaps`), which come first there, word by word.
    pub fn locate_run(&self, at: u32) -> Option<(Option<u32>, u32, u32, u32)> {
        let (dest, x, y) = self.locate(at)?;
        let buffer = self.buffer(dest)?;
        let run = if dest.is_none() && self.aux_overlaps() {
            1
        } else if buffer.stride.tiled {
            (64 - x % 64).min(buffer.width - x)
        } else {
            buffer.width - x
        };
        Some((dest, x, y, run))
    }

    /// Whether bytes `start..end` of the frame buffer hold any of the
    /// buffers' memory.
    pub fn overlaps(&self, start: u32, end: u32) -> bool {
        self.spans().any(|(base, last)| (start as u64) < last && base < end as u64)
    }

    /// The bytes of the frame buffer each buffer takes, first to last.
    pub fn spans(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        let aux = Some(&self.aux).filter(|b| b.is_some());
        self.colors().chain(aux).map(|b| b.span(self.height))
    }

    /// The bytes of `buffer`'s rows.
    pub fn bytes(&self, buffer: &BufferKey) -> (u32, u32) {
        row_bytes(buffer.at / 2, buffer.stride, (0, self.height))
    }

    /// Whether the auxiliary buffer shares bytes with a colour buffer.
    /// The rows are as many as the desktop has, so those of a window's
    /// smaller buffer can reach into the auxiliary buffer after it, and
    /// the program may have left that at an old address, within a buffer
    /// it draws into. What such bytes hold can't be told.
    pub fn aux_overlaps(&self) -> bool {
        let (first, last) = self.aux.span(self.height);
        self.aux.is_some()
            && self
                .colors()
                .map(|b| b.span(self.height))
                .any(|(start, end)| start < last && first < end)
    }

    /// The buffers' rows that bytes `start..end` of the frame buffer may
    /// hold pixels of: the buffer's key (`buffers`) and rows `first..last`.
    pub fn rows_in(&self, start: u32, end: u32) -> Vec<(Option<u32>, u32, u32)> {
        self.buffers()
            .filter_map(|(base, key, stride, _)| {
                let (first, last) = row_bytes(base, stride, (0, self.height));
                let (start, end) = (start.max(first), end.min(last));
                if start >= end {
                    return None;
                }
                let (r0, r1) = rows_of(base, stride, (start, end));
                let r1 = r1.min(self.height);
                (r0 < r1).then_some((key, r0, r1))
            })
            .collect()
    }
}

/// The words a buffer of `height` rows of `stride` spans.
pub fn span(stride: Stride, height: u32) -> usize {
    if stride.tiled {
        (height as usize).div_ceil(32) * stride.words
    } else {
        height as usize * stride.words
    }
}

/// The bytes of the memory rows `top..bottom` of a buffer take, the
/// buffer at word offset `base` with rows `stride` apart: whole rows, or
/// in tiles whole bands of 32 rows.
pub fn row_bytes(base: u32, stride: Stride, (top, bottom): (u32, u32)) -> (u32, u32) {
    let (unit, per) = (stride.words as u64 * 2, if stride.tiled { 32 } else { 1 });
    let at = |rows: u64| (base as u64 * 2 + rows * unit).min(u32::MAX as u64) as u32;
    (at(top as u64 / per), at((bottom as u64).div_ceil(per)))
}

/// The rows of such a buffer that bytes `start..end` of the memory hold
/// pixels of, rounded out to whole rows (or bands of 32 rows in tiles).
/// The bytes are within the buffer: `start` is at or after its first.
pub fn rows_of(base: u32, stride: Stride, (start, end): (u32, u32)) -> (u32, u32) {
    let unit = stride.words.max(1) as u64 * 2;
    let per = if stride.tiled { 32 } else { 1 };
    let (a, b) = (start as u64 - base as u64 * 2, end as u64 - base as u64 * 2);
    let rows = |n: u64| (n * per).min(u32::MAX as u64) as u32;
    (rows(a / unit), rows(b.div_ceil(unit)))
}

/// The column and row of the pixel `at` words from a buffer's first.
pub fn pixel_at(stride: Stride, at: usize) -> Option<(u32, u32)> {
    if stride.words == 0 {
        return None;
    }
    let (x, y) = if stride.tiled {
        // Rows of tiles of 64 pixels by 32 rows (`Stride::row`).
        let (band, within) = (at / stride.words, at % stride.words);
        let (tile, word) = (within / 2048, within % 2048);
        (tile * 64 + word % 64, band * 32 + word / 64)
    } else {
        (at % stride.words, at / stride.words)
    };
    Some((x as u32, y as u32))
}

/// The buffers' pixels, `width * height` each, in `Layout` order.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub layout: Layout,
    pub color: Vec<Vec<u16>>,
    pub aux: Option<Vec<u16>>,
}

/// A mipmap level: its size and texels, row by row, four bytes each in
/// the order OpenGL's `RGBA` and `UNSIGNED_BYTE` read (red first), so the
/// renderer uploads them as they are (#3148).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Level {
    /// A level of `width` by `height` texels of the ARGB colour `argb`.
    #[cfg(test)]
    pub fn solid(width: u32, height: u32, argb: u32) -> Level {
        Level::of(width, height, |_| argb)
    }

    /// A level of `width` by `height` texels, texel `i` of the ARGB colour
    /// `argb(i)`.
    #[cfg(test)]
    pub fn of(width: u32, height: u32, mut argb: impl FnMut(u32) -> u32) -> Level {
        let rgba = (0..width * height).flat_map(|i| rgba_bytes(argb(i))).collect();
        Level {
            width,
            height,
            rgba,
        }
    }

    /// Texel `i` as an ARGB colour.
    pub fn argb(&self, i: usize) -> u32 {
        let (texels, _) = self.rgba.as_chunks::<4>();
        let [r, g, b, a] = texels[i];
        u32::from_be_bytes([a, r, g, b])
    }
}

/// The ARGB colour `argb` as OpenGL's `RGBA` bytes.
#[inline(always)]
fn rgba_bytes(argb: u32) -> [u8; 4] {
    let [a, r, g, b] = argb.to_be_bytes();
    [r, g, b, a]
}

/// A texture, new or in place of the one with its number.
#[derive(Clone, Debug)]
pub struct Texture {
    pub id: u32,
    pub levels: Vec<Level>,
}

/// What to draw, in order.
#[derive(Clone, Debug)]
pub enum Command {
    /// Start over from the buffers' pixels, in a layout that may be new.
    Resync(Box<Snapshot>),
    Draw(Box<Draw>),
    Fill(Fill),
    Pixels(Pixels),
    Texture(Box<Texture>),
    FreeTexture(u32),
    /// Bytes of a Banshee's or Voodoo3's memory of `size` bytes, from
    /// byte `at` on (whole pages, `tracker::PAGE`), for the renderer's copy
    /// of it.
    Memory { size: u32, at: u32, bytes: Vec<u8> },
    /// A 2D operation the renderer does in its copy of the memory, which
    /// the card's memory doesn't get until something reads it there
    /// (`gpu`).
    Blit(Box<Blit>),
    /// A copy between colour buffers in the renderer's pictures of them,
    /// which the card's memory doesn't get until the rows are read back.
    Copy(BufferCopy),
    /// A surface in the renderer's copy of the memory into its picture of
    /// a colour buffer, which the card's memory doesn't get until the
    /// rows are read back.
    Load(BufferLoad),
}

/// The pixels of a surface in a Banshee's or Voodoo3's memory, `plane`,
/// 8 bits a channel from bit 0 on (24 or 32 bits), into colour buffer
/// `to` (its word offset, as `Draw`'s `dest`), each one's top 5-6-5
/// bits: `size` pixels across and down from the top left of both. A
/// Direct3D shadow's load from its surface (`ddraw::d3d::shadow`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BufferLoad {
    pub to: u32,
    pub plane: Plane,
    pub size: [u32; 2],
}

/// A copy of pixels from colour buffer `from` to colour buffer `to` (word
/// offsets, as `Draw`'s `dest`): `rect` of `to` (left, right, top,
/// bottom, the right and bottom ones not drawn, as `Fill`'s) gets the
/// pixels of `from` from (`src[0]`, `src[1]`) on. The two rectangles
/// share no pixel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BufferCopy {
    pub from: u32,
    pub to: u32,
    pub src: [u32; 2],
    pub rect: [u32; 4],
}

/// A surface in a Banshee's or Voodoo3's memory, for a 2D operation: its
/// first byte, the bytes from one row to the next, and its bytes a pixel
/// (1 to 4). In tiles (`tiled`), as the 2D engine addresses them, the
/// rows lie in tiles of 128 bytes by 32 rows, and `stride` is the bytes
/// from one row of tiles to the next; a pixel is then 1, 2 or 4 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plane {
    pub start: u32,
    pub stride: u32,
    pub bpp: u32,
    pub tiled: bool,
}

impl Plane {
    /// The byte address of pixel (`x`, `y`), which are not negative.
    pub fn at(&self, x: u32, y: u32) -> u32 {
        let x = x * self.bpp;
        if self.tiled {
            self.start + (x & 127) + (x >> 7) * 128 * 32 + (y & 31) * 128 + (y >> 5) * self.stride
        } else {
            self.start + x + y * self.stride
        }
    }

    /// The bytes rows `top..bottom` of columns `left..right` span, first
    /// to last: in tiles, from the first byte of the first column in the
    /// first row of its tiles to the last of the last column in the last
    /// row of its tiles.
    pub fn span(&self, [left, top, right, bottom]: [i32; 4]) -> (u32, u32) {
        let (left, top) = (left.max(0) as u32, top.max(0) as u32);
        let (right, bottom) = (right.max(0) as u32, bottom.max(0) as u32);
        if left >= right || top >= bottom {
            return (self.start, self.start);
        }
        if self.tiled {
            // A byte's place in its row of tiles, which grows with it.
            let col = |x: u32| (x & 127) + (x >> 7) * 128 * 32;
            let first = self.start + col(left * self.bpp) + (top >> 5) * self.stride;
            let last = col(right * self.bpp - 1) + ((bottom - 1) >> 5) * self.stride + 31 * 128;
            return (first, self.start + last + 1);
        }
        let first = self.start + top * self.stride + left * self.bpp;
        (first, self.start + (bottom - 1) * self.stride + right * self.bpp)
    }
}

/// Where a 2D operation's pixels come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlitSource {
    /// One value for every pixel, in the destination's format.
    Fill(u32),
    /// The rectangle (left, top, right, bottom) of a surface in the
    /// card's memory, in the destination's format or the one `Convert`
    /// says.
    Memory { plane: Plane, rect: [i32; 4] },
    /// The rectangle of a colour buffer the renderer draws (its word
    /// offset, as `Draw`'s `dest`), in the buffer's pixels: the picture
    /// it drew there, 5-6-5 as the card has it.
    Buffer { buffer: u32, rect: [i32; 4] },
}

/// How a 2D operation turns the source's pixels into the destination's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Convert {
    /// The bytes as they are, the two formats being the same.
    None,
    /// 5-6-5 into 8 bits a channel (each channel's bits repeated below
    /// them), in 24 or 32 bits with the top byte 0.
    Widen,
    /// 8 bits a channel into 5-6-5, each channel's top bits.
    Narrow,
    /// 8 bits a channel as they are, with the byte above them 0.
    ClearTop,
    /// 8 bits a channel cut to 5-6-5 and widened again (`Widen`), into
    /// the destination's pixels whose 5-6-5 top bits differ from that
    /// value; the other pixels, and the byte above the channels, stay.
    /// Direct3D's store of a 16-bit shadow into its 32-bit surface
    /// (`ddraw::d3d::shadow`), from the renderer's picture of it.
    WidenChanged,
}

/// A colour key: the lowest and highest values in it, and the format's
/// channel masks (red, green, blue), all 0 for a palette's indices,
/// which compare whole (`ddraw::blt::keyed`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub low: u32,
    pub high: u32,
    pub masks: [u32; 3],
}

/// A 2D operation in the card's memory: DirectDraw's Blt, or a window's
/// Present. The source's rectangle is stretched onto `area` (left, top,
/// right, bottom) of the destination, mirrored across or down if
/// `mirror` says, and drawn where `rects` (parts of `area` within the
/// destination) are, but for the source's pixels in `src_key` and the
/// destination's not in `dst_key`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blit {
    pub dst: Plane,
    pub area: [i32; 4],
    pub rects: Vec<[i32; 4]>,
    pub src: BlitSource,
    pub convert: Convert,
    pub mirror: [bool; 2],
    pub src_key: Option<Key>,
    pub dst_key: Option<Key>,
}

impl Blit {
    /// The bytes of the destination it may draw into, first to last.
    pub fn dst_span(&self) -> (u32, u32) {
        let spans = self.rects.iter().map(|&r| self.dst.span(r));
        spans
            .filter(|(a, b)| a < b)
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
            .unwrap_or((self.dst.start, self.dst.start))
    }

    /// The bytes of the card's memory it reads from the source, first to
    /// last.
    pub fn src_span(&self) -> Option<(u32, u32)> {
        match &self.src {
            BlitSource::Memory { plane, rect } => Some(plane.span(*rect)),
            _ => None,
        }
    }
}

/// The drawing since the last frame, and what the card shows now.
#[derive(Clone, Debug)]
pub struct Frame {
    pub commands: Vec<Command>,
    /// The colour buffer shown, and whether the card shows it rather than
    /// the VGA its picture.
    pub front: Option<u32>,
    pub output: bool,
    pub width: u32,
    pub height: u32,
    /// The gamma table (clutData): 33 entries of RGB.
    pub clut: [u32; 33],
    /// A Banshee's or Voodoo3's picture, which its video processor
    /// composes, while the card shows it.
    pub scanout: Option<Box<Scanout>>,
}

impl Frame {
    /// Whether the renderer's picture is the one to show: the card shows
    /// its own output, and it is a colour buffer or a Banshee's scanout.
    /// A frontend that can't compose a scanout never asks a Banshee to
    /// record, so this holds for both frontends.
    pub fn shown(&self) -> bool {
        self.output && (self.front.is_some() || self.scanout.is_some())
    }
}

/// A surface a Banshee's video processor shows: its first byte in the
/// card's memory, its stride in bytes (a row's, or a row of tiles' when
/// tiled), its pixel format (the vidProcCfg field), the CLUT half it goes
/// through (0 or 256) unless it bypasses the CLUT, and the recording's
/// colour buffer it is (a word offset), when the OpenGL renderer draws
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Surface {
    pub start: u32,
    pub stride: u32,
    pub tiled: bool,
    pub format: u32,
    pub clut: u32,
    pub bypass: bool,
    pub buffer: Option<u32>,
}

/// The overlay window: its surface, where it is on the screen (left,
/// top, right, bottom, all inclusive) and its scaling: the source pixels
/// a screen pixel steps across and down, and the first row's offset, in
/// 20-bit fractions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overlay {
    pub surface: Surface,
    pub rect: [u32; 4],
    pub dudx: u32,
    pub dvdy: u32,
    pub v_offset: u32,
}

/// The hardware cursor: its top left corner on the screen, whether it is
/// in X11 mode, its two colours (RGB) and its two bit planes, 16 bytes a
/// row of 64 pixels, 64 rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub x: i32,
    pub y: i32,
    pub x11: bool,
    pub colors: [u32; 2],
    pub pattern: Vec<u8>,
}

/// What a Banshee's or Voodoo3's video processor shows, for the OpenGL
/// renderer to compose as `Banshee::render` draws it: the desktop of
/// `width` by `height` pixels, each line twice in half mode and each
/// pixel twice across when `wide`, the overlay window over it and the
/// cursor on top, through the CLUT (512 entries of RGB). The desktop and
/// the overlay, where they aren't buffers the renderer draws, show the
/// renderer's copy of the card's memory, which `Command::Memory` keeps up
/// to date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scanout {
    pub width: u32,
    pub height: u32,
    pub half: bool,
    pub wide: bool,
    pub desktop: Surface,
    pub overlay: Option<Overlay>,
    pub cursor: Option<Cursor>,
    pub clut: Vec<u32>,
    /// The picture composed last stays shown (`Voodoo::picture_held`).
    pub held: bool,
}

/// Frames a texture stays decoded without being drawn with.
const UNUSED_FRAMES: u64 = 600;
/// The bytes of decoded textures over which those that lie nowhere in
/// texture RAM any more go: about twice what 16 MB of 16-bit texels take.
const DECODED_BYTES: usize = 64 << 20;
/// Commands that pile up without a front end taking them are dropped for
/// the buffers' pixels.
const MAX_COMMANDS: usize = 500_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TexKey {
    unit: u8,
    /// Where each level starts. With multibase (tLOD bit 24) levels 1, 2
    /// and 3 to 8 have base registers of their own, so textures that
    /// share level 0's address can differ in every other level, and a
    /// unit that holds only the odd levels never reads level 0's.
    bases: [u32; 9],
    format: u32,
    wmask: i32,
    hmask: i32,
    lodmask: u32,
    first: i32,
    last: i32,
    /// The colours of its palette or NCC table, hashed (`lookup_hash`).
    lookup: u64,
}

/// What a place in texture RAM held when a triangle last drew from it.
struct Place {
    holds: Texels,
    /// Their number: a place goes when the renderer gives them up.
    id: u32,
    /// The bytes of texture RAM the levels it was decoded from lie in,
    /// first to last (`TmuRaster::texel_span`), all of it if they wrap.
    start: u32,
    end: u32,
    /// The unit's write count it was last known good at.
    good_at: u32,
    used: u64,
    /// The texture that wasn't to be kept (`Decoded::keep`) when one known
    /// already took its place: the next new one here takes its number. If
    /// the renderer has it under another number, it went in between, and
    /// was decoded for another place.
    lost: Option<(Texels, u32)>,
}

/// What a texture was decoded from, wherever it lies in its unit's RAM: a
/// program with more textures than the card has room for writes the same
/// ones to the same places again and again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Texels {
    /// The key of a place, without where the place is. The unit stays in
    /// it: the renderer sets a texture's filter and wrapping with it, and a
    /// triangle can have the same texels with others in both units.
    shape: TexKey,
    /// The bytes of its levels, hashed (`hash_texels`).
    hash: u64,
}

/// A texture that the renderer has.
struct Decoded {
    id: u32,
    /// The bytes it takes there.
    bytes: usize,
    used: u64,
    /// It came back after its place held something else, or lies in two
    /// places. The next texture written to its place gets a number of its
    /// own, where it would take this one's otherwise.
    keep: bool,
}

/// The texture a unit drew with last, while its memory stays as it was:
/// the next triangle with the same one needs no look-up.
#[derive(Clone, Copy)]
struct LastTexture {
    key: TexKey,
    writes: u32,
    id: u32,
    frame: u64,
}

/// What the state of the last `Draw` recorded was made from: a triangle
/// with the same goes into that `Draw`, if nothing was recorded after it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct DrawnFrom {
    /// The raster state, by the number the card gives each it makes
    /// (`Voodoo::raster_states`).
    made: u64,
    stipple: u32,
    /// Each unit's write count (`Tmu::writes`), 0 for a unit there isn't:
    /// the textures' texels.
    writes: [u32; 2],
}

/// Where the OpenGL renderer keeps the alpha planes, which the card keeps
/// in its one auxiliary buffer (`Row::finish`): in the alpha of the
/// colour buffer drawn into, so of one colour buffer at a time. The
/// recording and the renderer follow it from the same commands
/// (`command`), so the card knows which alpha the renderer has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AlphaPlanes {
    /// The colour buffer (its word offset) whose alpha holds what the
    /// auxiliary buffer holds as alpha planes: the one drawn into by the
    /// last command that wrote alpha planes there. None while the
    /// auxiliary buffer holds depth or values the renderer keeps in its
    /// depth buffer: frame buffer writes, a snapshot, the blitter's or
    /// the 2D engine's fills.
    pub owner: Option<u32>,
}

impl AlphaPlanes {
    /// Follow `command`: true if it is a triangle that reads alpha planes
    /// the renderer doesn't have where it draws (`alpha_read`).
    pub fn command(&mut self, command: &Command) -> bool {
        match command {
            Command::Resync(_) => self.owner = None,
            Command::Draw(draw) => {
                let s = &draw.state;
                let missing = match alpha_read(s.fbz_mode, s.alpha_mode, s.aux) {
                    AlphaRead::None => false,
                    AlphaRead::Blend => self.owner != Some(s.dest),
                    AlphaRead::DepthTest => true,
                };
                if s.aux && s.fbz_mode & (1 << 10) != 0 {
                    self.owner = (s.fbz_mode & (1 << 18) != 0).then_some(s.dest);
                }
                return missing;
            }
            Command::Fill(fill) if fill.aux.is_some() => {
                self.owner = fill.alpha_planes.then_some(fill.dest);
            }
            Command::Pixels(Pixels { dest: None, .. }) => self.owner = None,
            // The renderer copies the alpha with the colours.
            Command::Copy(copy) if self.owner == Some(copy.to) => self.owner = None,
            _ => {}
        }
        false
    }
}

/// How a triangle drawn with fbzMode `fbz` and alphaMode `am` reads the
/// alpha planes, which it has (fbzMode bit 18) in an auxiliary buffer if
/// `aux` (`Row::finish`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AlphaRead {
    None,
    /// It blends with the destination's alpha: a colour factor of
    /// ADST_ALPHA, AOMDST_ALPHA or ASATURATE, or the destination's alpha
    /// added to the alpha it writes. The renderer blends with the alpha
    /// of the colour buffer drawn into.
    Blend,
    /// Its depth test compares with the alpha there, which the renderer
    /// doesn't do.
    DepthTest,
}

fn alpha_read(fbz: u32, am: u32, aux: bool) -> AlphaRead {
    if fbz & (1 << 18) == 0 || !aux {
        return AlphaRead::None;
    }
    let blend = am & (1 << 4) != 0;
    let (src, dst, dst_alpha) = ((am >> 8) & 15, (am >> 12) & 15, (am >> 20) & 15);
    if fbz & (1 << 4) != 0 {
        AlphaRead::DepthTest
    } else if blend && (matches!(src, 3 | 7 | 15) || matches!(dst, 3 | 7) || dst_alpha == 4) {
        AlphaRead::Blend
    } else {
        AlphaRead::None
    }
}

/// Words of the frame buffer that are pixels beside each other in one
/// row of a buffer (`LayoutKey::locate_run`); none by default.
#[derive(Default)]
struct Row {
    words: std::ops::Range<u32>,
    dest: Option<u32>,
    x: u32,
    y: u32,
}

/// How often textures were looked at and decoded.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TextureCounts {
    /// Textures new in their place or written, whose bytes were hashed.
    pub(crate) hashed: u64,
    /// Those that the renderer didn't have, and their texels.
    pub(crate) decoded: u64,
    pub(crate) texels: u64,
    /// Those given up for want of room.
    pub(crate) no_room: u64,
    /// The most bytes that the decoded ones took at once.
    pub(crate) most_bytes: usize,
}

/// The recording.
pub struct Mirror {
    /// Commands were dropped since the card last asked (`take_dropped`),
    /// and the memory they carried with them.
    dropped: bool,
    commands: Vec<Command>,
    /// The places in texture RAM that triangles drew from.
    places: HashMap<TexKey, Place>,
    /// The textures that the renderer has, and the bytes they take.
    decoded: HashMap<Texels, Decoded>,
    decoded_bytes: usize,
    /// The bytes at which `make_room` runs next.
    room: usize,
    counts: TextureCounts,
    /// Textures that gave their number to the next one in their place, and
    /// the frame it was in. One that comes back is decoded to be kept.
    replaced: HashMap<Texels, u64>,
    next_id: u32,
    frame: u64,
    /// The layout of the last snapshot; None to take one.
    layout: Option<LayoutKey>,
    /// The part of a row that `row_at` found last, in that layout.
    row: Row,
    /// The row of pixels each buffer's frame buffer writes go on adding
    /// to, one a buffer, and the one written last: commands once the
    /// writes go elsewhere or something draws.
    open: Vec<Pixels>,
    last_open: usize,
    last_texture: [Option<LastTexture>; 2],
    /// What the last triangle was recorded with.
    last_draw: Option<DrawnFrom>,
    /// Each unit's look-up table as hashed last: its change count
    /// (`Tmu::lookup_key`) and the hash of its colours.
    lookups: [(u64, u64); 2],
    /// Where the renderer keeps the alpha planes, as of the commands
    /// recorded.
    alpha: AlphaPlanes,
    /// A triangle recorded read alpha planes the renderer didn't have
    /// (`alpha_lost`).
    alpha_lost: bool,
    /// How often pixels came into the buffers other than from a triangle
    /// or a fastfill (`others`).
    others: u64,
}

impl Default for Mirror {
    fn default() -> Self {
        Self::new()
    }
}

impl Mirror {
    pub fn new() -> Self {
        Self {
            dropped: false,
            commands: Vec::new(),
            places: HashMap::new(),
            decoded: HashMap::new(),
            decoded_bytes: 0,
            room: DECODED_BYTES,
            counts: TextureCounts::default(),
            replaced: HashMap::new(),
            next_id: 1,
            frame: 0,
            layout: None,
            row: Row::default(),
            open: Vec::new(),
            last_open: 0,
            last_texture: [None; 2],
            last_draw: None,
            lookups: [(0, 0); 2],
            alpha: AlphaPlanes::default(),
            alpha_lost: false,
            others: 0,
        }
    }

    /// Whether a triangle recorded since the recording started (or since
    /// `forget_alpha_lost`) read alpha planes the renderer didn't have: an
    /// alpha written with another colour buffer, by the CPU or by the
    /// blitter, or a depth test against them (`AlphaPlanes`). The
    /// renderer drew it with other values than the card.
    pub(crate) fn alpha_lost(&self) -> bool {
        self.alpha_lost
    }

    /// A count that goes up whenever pixels come into the buffers other
    /// than from a triangle or a fastfill: frame buffer writes, the
    /// blitter's and the 2D engine's fills, copies, loads and the buffers'
    /// pixels taken anew.
    pub(crate) fn others(&self) -> u64 {
        self.others
    }

    /// Start `alpha_lost` over: the card was reset.
    pub(crate) fn forget_alpha_lost(&mut self) {
        self.alpha_lost = false;
    }

    /// The layout the next command is in: a snapshot first if it is new,
    /// or if one is wanted.
    pub(crate) fn needs_snapshot(&self, layout: &LayoutKey) -> bool {
        self.layout.as_ref() != Some(layout)
    }

    /// The layout of the last snapshot, while it is good.
    pub(crate) fn layout(&self) -> Option<&LayoutKey> {
        self.layout.as_ref()
    }

    /// `LayoutKey::locate_run` in the recording's layout. Programs write
    /// pictures a word or two at a time, so the row found last answers for
    /// the words after it.
    pub(crate) fn row_at(&mut self, at: u32) -> Option<(Option<u32>, u32, u32, u32)> {
        if !self.row.words.contains(&at) {
            let (dest, x, y, run) = self.layout.as_ref()?.locate_run(at)?;
            let words = at..at + run;
            self.row = Row { words, dest, x, y };
        }
        let Row { words, dest, x, y } = &self.row;
        Some((*dest, x + (at - words.start), *y, words.end - at))
    }

    pub(crate) fn resync(&mut self, snapshot: Snapshot, key: LayoutKey) {
        // What was recorded before is drawn over, but for what isn't in
        // the buffers.
        self.commands.retain(|c| {
            matches!(c, Command::Texture(_) | Command::FreeTexture(_) | Command::Memory { .. })
        });
        self.open.clear();
        self.layout = Some(key);
        self.others += 1;
        self.row = Row::default();
        let command = Command::Resync(Box::new(snapshot));
        self.alpha.command(&command);
        self.commands.push(command);
    }

    /// Take a snapshot before the next command: the memory changed under
    /// the recording (a state loaded).
    pub(crate) fn invalidate(&mut self) {
        self.layout = None;
        self.row = Row::default();
    }

    /// Forget the decoded textures: the TMUs start over.
    pub(crate) fn forget_textures(&mut self) {
        self.last_texture = [None; 2];
        self.last_draw = None;
        self.lookups = [(0, 0); 2];
        self.places.clear();
        self.replaced.clear();
        self.decoded_bytes = 0;
        for (_, decoded) in self.decoded.drain() {
            self.commands.push(Command::FreeTexture(decoded.id));
        }
    }

    fn push(&mut self, command: Command) {
        // The frame buffer writes before a drawing come before it.
        if matches!(
            command,
            Command::Draw(_)
                | Command::Fill(_)
                | Command::Blit(_)
                | Command::Copy(_)
                | Command::Load(_)
        ) {
            self.close_rows();
        }
        self.push_command(command);
    }

    fn push_command(&mut self, command: Command) {
        if self.commands.len() >= MAX_COMMANDS {
            self.drop_commands();
        }
        self.alpha_lost |= self.alpha.command(&command);
        self.commands.push(command);
    }

    /// Nobody draws the commands: start over from the pixels when someone
    /// does. The textures given up are still the renderer's to free.
    #[cold]
    #[inline(never)]
    fn drop_commands(&mut self) {
        self.commands
            .retain(|c| matches!(c, Command::FreeTexture(_)));
        self.open.clear();
        self.forget_textures();
        self.layout = None;
        self.row = Row::default();
        self.dropped = true;
    }

    /// Bytes of the card's memory of `size` bytes from byte `at` on, for
    /// the renderer's copy of it.
    pub(crate) fn memory(&mut self, size: u32, at: u32, bytes: Vec<u8>) {
        self.push_command(Command::Memory { size, at, bytes });
    }

    /// The commands recorded so far, for the renderer to do before the
    /// frame ends (`gpu`): the frame and the textures' ages stay as they
    /// are.
    pub(crate) fn take_commands(&mut self) -> Vec<Command> {
        self.close_rows();
        std::mem::take(&mut self.commands)
    }

    /// A 2D operation for the renderer to do in its copy of the memory.
    pub(crate) fn blit(&mut self, blit: Blit) {
        self.push(Command::Blit(Box::new(blit)));
    }

    /// A copy between colour buffers for the renderer to do.
    pub(crate) fn copy(&mut self, copy: BufferCopy) {
        self.others += 1;
        self.push(Command::Copy(copy));
    }

    /// A load of a colour buffer from a surface for the renderer to do.
    pub(crate) fn load(&mut self, load: BufferLoad) {
        self.others += 1;
        self.push(Command::Load(load));
    }

    /// Whether commands were dropped since the last call, with the memory
    /// they carried: the renderer's copy of it needs all of it again.
    pub(crate) fn take_dropped(&mut self) -> bool {
        std::mem::take(&mut self.dropped)
    }

    /// The rows of pixels being written, as commands.
    fn close_rows(&mut self) {
        for row in std::mem::take(&mut self.open) {
            self.push_command(Command::Pixels(row));
        }
    }

    /// A triangle the software rasterizer draws with `st` and `p`, from
    /// `verts` (in pixels), with `texcount` texture units. `made` is
    /// another number for every other `st` (`Voodoo::raster_states`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn triangle(
        &mut self,
        made: u64,
        st: &RasterState,
        p: &TriParams,
        verts: [(f32, f32); 3],
        texcount: usize,
        tmus: &[Tmu],
        stipple: u32,
    ) {
        let flip = st.fbz_mode & (1 << 17) != 0;
        let (ax, ay) = ((p.ax >> 4) as f64, (p.ay >> 4) as f64);
        let number = |d: i64| (d as f64 / 4_294_967_296.0) as f32;
        let grad = p.tmu.map(|q| {
            [[q.dsdx, q.dtdx, q.dwdx], [q.dsdy, q.dtdy, q.dwdy]].map(|d| d.map(number))
        });
        let vertex = |(x, y): (f32, f32)| {
            // The card iterates from vertex A's pixel, sampling each pixel
            // at its top left corner; here the values are at the vertex.
            let (dx, dy) = (x as f64 - 0.5 - ax, y as f64 - 0.5 - ay);
            let at = |start: f64, ddx: f64, ddy: f64| start + dx * ddx + dy * ddy;
            let color = |start: i32, ddx: i32, ddy: i32| (at(start as f64, ddx as f64, ddy as f64) / 4096.0) as f32;
            let wide = |start: i64, ddx: i64, ddy: i64| (at(start as f64, ddx as f64, ddy as f64) / 4_294_967_296.0) as f32;
            let mut tex = [[0.0; 3]; 2];
            for (unit, t) in tex.iter_mut().enumerate().take(texcount) {
                let q = &p.tmu[unit];
                *t = [wide(q.starts, q.dsdx, q.dsdy), wide(q.startt, q.dtdx, q.dtdy), wide(q.startw, q.dwdx, q.dwdy)];
            }
            Vertex {
                pos: [x, if flip { st.yorigin as f32 + 1.0 - y } else { y }],
                color: [
                    color(p.startr, p.drdx, p.drdy),
                    color(p.startg, p.dgdx, p.dgdy),
                    color(p.startb, p.dbdx, p.dbdy),
                    color(p.starta, p.dadx, p.dady),
                ],
                zw: [color(p.startz, p.dzdx, p.dzdy), wide(p.startw, p.dwdx, p.dwdy)],
                tex,
                lod: p.tmu.map(|q| q.lodbase as f32),
                grad,
            }
        };
        let add = |vertices: &mut Vec<Vertex>| {
            vertices.reserve(3);
            for v in verts {
                vertices.push(vertex(v));
            }
        };
        // Most triangles go on with the draw of the one before, whose
        // state is then known to be the same without making it.
        let from = DrawnFrom {
            made,
            stipple,
            writes: std::array::from_fn(|unit| tmus.get(unit).map_or(0, |t| t.writes)),
        };
        if self.open.is_empty()
            && self.last_draw == Some(from)
            && let Some(Command::Draw(draw)) = self.commands.last_mut()
        {
            add(&mut draw.vertices);
            return;
        }
        let mut tmu = [None, None];
        for (unit, slot) in tmu.iter_mut().enumerate().take(texcount) {
            if let Some(t) = &st.tmu[unit]
                && t.lodmin < 8 << 8
            {
                *slot = Some(self.texture(unit, t, &tmus[unit]));
            }
        }
        let state = draw_state(st, stipple, tmu);
        // LFB writes between identical draws must stay between them,
        // not be replayed after a merged draw.
        self.close_rows();
        if let Some(Command::Draw(draw)) = self.commands.last_mut()
            && draw.state == state
        {
            add(&mut draw.vertices);
        } else {
            let mut vertices = Vec::new();
            add(&mut vertices);
            self.push(Command::Draw(Box::new(Draw { state, vertices })));
        }
        self.last_draw = Some(from);
    }

    /// A fastfill of rows `y0..y1` (as triangles count them), columns
    /// `x0..x1`, with `dither` the colour's pattern if it is dithered, by
    /// rows as triangles count them.
    pub(crate) fn fastfill(
        &mut self,
        st: &RasterState,
        (x0, x1, y0, y1): (i32, i32, i32, i32),
        rgb: bool,
        aux: bool,
        dither: Option<&[u16; 16]>,
    ) {
        let fbz = st.fbz_mode;
        let (top, bottom) = if fbz & (1 << 17) != 0 {
            (st.yorigin as i32 + 1 - y1, st.yorigin as i32 + 1 - y0)
        } else {
            (y0, y1)
        };
        let rect = [x0.max(0) as u32, x1.max(0) as u32, top.max(0) as u32, bottom.max(0) as u32];
        if rect[0] >= rect[1] || rect[2] >= rect[3] {
            return;
        }
        self.push(Command::Fill(Fill {
            dest: st.dest as u32,
            rect,
            color: rgb.then_some(st.color1 & 0xFF_FFFF),
            aux: (aux && st.aux.is_some()).then_some(st.za_color as u16),
            alpha_planes: fbz & (1 << 18) != 0,
            pattern: dither.filter(|_| rgb).map(|d| {
                // Buffer row r is row yorigin - r as the card counts them.
                let flip = fbz & (1 << 17) != 0;
                Box::new(std::array::from_fn(|i| {
                    let (r, x) = (i as u32 >> 2, i & 3);
                    let y = if flip { st.yorigin.wrapping_sub(r) } else { r };
                    d[(y & 3) as usize * 4 + x]
                }))
            }),
        }));
    }

    /// A rectangle of a buffer filled with one value, as a Voodoo2's
    /// blitter fills whole pages.
    pub(crate) fn fill(&mut self, fill: Fill) {
        self.others += 1;
        self.push(Command::Fill(fill));
    }

    /// Pixel `x` of buffer row `y` is `value` after a frame buffer write:
    /// in colour buffer `dest`, or with None in the auxiliary buffer, of
    /// `width` pixels.
    pub(crate) fn pixel(&mut self, dest: Option<u32>, x: u32, y: u32, value: u16, width: u32) {
        self.others += 1;
        let goes_on = |p: &Pixels| p.dest == dest && p.y == y && p.x + p.values.len() as u32 == x;
        if let Some(p) = self.open.get_mut(self.last_open)
            && goes_on(p)
        {
            p.values.push(value);
            return;
        }
        let at = self.open.iter().position(|p| p.dest == dest);
        if let Some(i) = at
            && goes_on(&self.open[i])
        {
            self.open[i].values.push(value);
            self.last_open = i;
            return;
        }
        // Room for the rest of the row, which writes usually go on to.
        let mut values = Vec::with_capacity(width.saturating_sub(x).max(1) as usize);
        values.push(value);
        let row = Pixels { dest, x, y, values };
        match at {
            Some(i) => {
                let done = std::mem::replace(&mut self.open[i], row);
                self.push_command(Command::Pixels(done));
                self.last_open = i;
            }
            None => {
                self.open.push(row);
                self.last_open = self.open.len() - 1;
            }
        }
    }

    /// `values` from pixel `(x, y)` of `dest` to the right, as `pixel`
    /// gives them one at a time.
    pub(crate) fn pixels(&mut self, dest: Option<u32>, x: u32, y: u32, values: &[u16], width: u32) {
        self.pixel_run(dest, (x, y), values.iter().copied(), width);
    }

    /// `pixels`, of values that aren't in a slice.
    pub(crate) fn pixel_run(
        &mut self,
        dest: Option<u32>,
        (x, y): (u32, u32),
        mut values: impl Iterator<Item = u16>,
        width: u32,
    ) {
        let Some(first) = values.next() else { return };
        self.pixel(dest, x, y, first, width);
        // None after too many commands (`push_command`), which the next
        // snapshot makes up for.
        if let Some(row) = self.open.get_mut(self.last_open) {
            row.values.extend(values);
        }
    }

    /// The texture unit `unit` draws with, decoded if the renderer hasn't
    /// one with the same texels and colours yet.
    fn texture(&mut self, unit: usize, t: &TmuRaster, tmu: &Tmu) -> TexUnit {
        let (first, last) = t.levels();
        let key = TexKey {
            unit: unit as u8,
            bases: t.lodoffset,
            format: (t.mode >> 8) & 0xF,
            wmask: t.wmask,
            hmask: t.hmask,
            lodmask: t.lodmask,
            first,
            last,
            lookup: self.lookup_hash(unit, t, tmu),
        };
        let frame = self.frame;
        let unit_info = |id: u32| TexUnit {
            texture: id,
            mode: t.mode,
            unfiltered: t.unfiltered,
            width: t.wmask as u32 + 1,
            height: t.hmask as u32 + 1,
            first_level: first,
            lodmin: t.lodmin,
            lodmax: t.lodmax,
            lodbias: t.lodbias,
            lodmask: t.lodmask,
            bilinear_mask: t.bilinear_mask,
            detailmax: t.detailmax,
            detailbias: t.detailbias,
            detailscale: t.detailscale,
        };
        if let Some(last) = &mut self.last_texture[unit]
            && last.key == key
            && last.writes == tmu.writes
        {
            if last.frame != frame {
                last.frame = frame;
                if let Some(place) = self.places.get_mut(&key) {
                    place.used = frame;
                    if let Some(decoded) = self.decoded.get_mut(&place.holds) {
                        decoded.used = frame;
                    }
                }
            }
            return unit_info(last.id);
        }
        let id = match self.places.get_mut(&key) {
            Some(place) if place.is_good(tmu) => {
                place.good_at = tmu.writes;
                if place.used != frame {
                    place.used = frame;
                    if let Some(decoded) = self.decoded.get_mut(&place.holds) {
                        decoded.used = frame;
                    }
                }
                Some(place.id)
            }
            _ => None,
        };
        let id = id.unwrap_or_else(|| self.written_texture(key, t, tmu));
        self.last_texture[unit] = Some(LastTexture {
            key,
            writes: tmu.writes,
            id,
            frame,
        });
        unit_info(id)
    }

    /// The number of the texture `t`, whose place `key` is new or was
    /// written: of one the renderer has with the same texels, or of `t`,
    /// decoded.
    fn written_texture(&mut self, key: TexKey, t: &TmuRaster, tmu: &Tmu) -> u32 {
        let frame = self.frame;
        let holds = Texels {
            shape: TexKey {
                bases: [0; 9],
                ..key
            },
            hash: hash_texels(t, key.first, key.last),
        };
        let (start, end) = t.texel_span();
        let place = |id, lost| Place {
            holds,
            id,
            lost,
            start: start as u32,
            end: end.saturating_sub(1) as u32,
            good_at: tmu.writes,
            used: frame,
        };
        self.counts.hashed += 1;
        // The textures whose number a new one here can take: the renderer
        // writes over them, as a program does that changes a texture.
        let old = self.places.get(&key).map_or([None; 2], |place| {
            [Some((place.holds, place.id)), place.lost]
        });
        let held = old[0].map(|(texels, _)| texels);
        let lost = old.into_iter().flatten().find(|(texels, id)| {
            let old = self.decoded.get(texels);
            *texels != holds && old.is_some_and(|old| old.id == *id && !old.keep)
        });
        if let Some(decoded) = self.decoded.get_mut(&holds) {
            decoded.used = frame;
            decoded.keep |= held != Some(holds);
            self.places.insert(key, place(decoded.id, lost));
            return decoded.id;
        }
        let keep = self.replaced.remove(&holds).is_some();
        let old = lost.filter(|_| !keep);
        let id = match old.and_then(|(old, _)| Some((old, self.decoded.remove(&old)?))) {
            Some((texels, old)) => {
                self.decoded_bytes -= old.bytes;
                self.replaced.insert(texels, frame);
                old.id
            }
            None => {
                self.next_id = self.next_id.wrapping_add(1).max(1);
                self.next_id
            }
        };
        let levels = decode(t, key.first, key.last);
        let bytes = levels.iter().map(|level| level.rgba.len()).sum();
        // Before it is known here: this can forget all the textures known.
        self.push(Command::Texture(Box::new(Texture { id, levels })));
        self.decoded_bytes += bytes;
        self.counts.decoded += 1;
        self.counts.texels += bytes as u64 / 4;
        self.counts.most_bytes = self.counts.most_bytes.max(self.decoded_bytes);
        let decoded = Decoded {
            id,
            bytes,
            used: frame,
            keep,
        };
        self.decoded.insert(holds, decoded);
        self.places.insert(key, place(id, lost.filter(|_| keep)));
        if self.decoded_bytes > self.room {
            self.make_room();
        }
        id
    }

    /// Give up the textures drawn with longest ago that lie nowhere in
    /// texture RAM, until the rest takes three quarters of `DECODED_BYTES`:
    /// more than is needed, so that this runs seldom. Those in their places
    /// stay, however many they are, since nothing says that they are to be
    /// decoded again.
    fn make_room(&mut self) {
        let placed: HashSet<u32> = self.places.values().map(|place| place.id).collect();
        let old = self.decoded.iter().filter(|(_, d)| !placed.contains(&d.id));
        let mut old: Vec<_> = old.map(|(texels, d)| (d.used, d.id, *texels)).collect();
        old.sort_unstable_by_key(|&(used, id, _)| (used, id));
        for (.., texels) in old {
            if self.decoded_bytes <= DECODED_BYTES / 4 * 3 {
                break;
            }
            self.give_up(&texels);
            self.counts.no_room += 1;
            // It may well come back.
            self.replaced.insert(texels, self.frame);
        }
        self.room = DECODED_BYTES.max(self.decoded_bytes + DECODED_BYTES / 4);
    }

    /// The renderer needs `texels`, which no place holds, no more. The
    /// command doesn't count for `MAX_COMMANDS`: without it, the renderer
    /// would keep the texture for good.
    fn give_up(&mut self, texels: &Texels) {
        if let Some(decoded) = self.decoded.remove(texels) {
            self.decoded_bytes -= decoded.bytes;
            self.commands.push(Command::FreeTexture(decoded.id));
        }
    }

    pub(crate) fn texture_counts(&self) -> TextureCounts {
        self.counts
    }

    /// The colours unit `unit`'s look-up table gives the texture `t`, as a
    /// hash; 0 for a format without one. A program may load a texture's
    /// palette each time before it draws with it. The table's change count
    /// then goes up every time, while its colours are the ones the texture
    /// was decoded with before.
    fn lookup_hash(&mut self, unit: usize, t: &TmuRaster, tmu: &Tmu) -> u64 {
        let changes = tmu.lookup_key(t.mode);
        if changes == 0 {
            return 0;
        }
        let (seen, hash) = self.lookups[unit];
        if seen == changes {
            return hash;
        }
        let mut hasher = DefaultHasher::new();
        // The kind of table, as `lookup_key` gives it in bits 41:40.
        (changes >> 40).hash(&mut hasher);
        t.lookup.hash(&mut hasher);
        let hash = hasher.finish() | 1;
        self.lookups[unit] = (changes, hash);
        hash
    }

    /// What was recorded since the last frame, the textures not drawn
    /// with for long given up.
    pub(crate) fn take(&mut self) -> Vec<Command> {
        self.frame += 1;
        let frame = self.frame;
        self.close_rows();
        let places = self.places.len();
        self.places
            .retain(|_, place| frame - place.used < UNUSED_FRAMES);
        if self.places.len() < places {
            for last in &mut self.last_texture {
                last.take_if(|last| !self.places.contains_key(&last.key));
            }
        }
        // A place holds none of these: it would have been drawn with too.
        let unused = self
            .decoded
            .iter()
            .filter(|(_, d)| frame - d.used >= UNUSED_FRAMES);
        let mut unused: Vec<_> = unused.map(|(texels, d)| (d.id, *texels)).collect();
        unused.sort_unstable_by_key(|&(id, _)| id);
        for (_, texels) in unused {
            self.give_up(&texels);
        }
        if frame.is_multiple_of(UNUSED_FRAMES / 10) {
            self.replaced
                .retain(|_, replaced| frame - *replaced < UNUSED_FRAMES);
        }
        std::mem::take(&mut self.commands)
    }
}

fn draw_state(st: &RasterState, stipple: u32, tmu: [Option<TexUnit>; 2]) -> DrawState {
    let clip = (st.fbz_mode & 1 != 0).then(|| {
        let (left, right, low, high) = st.clip();
        [left as u32, right as u32, low as u32, high as u32]
    });
    DrawState {
        dest: st.dest as u32,
        fbz_color_path: st.fbz_color_path,
        fbz_mode: st.fbz_mode,
        alpha_mode: st.alpha_mode,
        fog_mode: st.fog_mode,
        za_color: st.za_color,
        chroma_key: st.chroma_key,
        chroma_range: st.chroma_range,
        color0: st.color0,
        color1: st.color1,
        fog_color: st.fog_color,
        stipple,
        yorigin: st.yorigin,
        clip,
        aux: st.aux.is_some(),
        fogblend: st.fogblend,
        fogdelta: st.fogdelta.map(|d| {
            let delta = (d as i32 & st.fogdelta_mask) as i16;
            if st.fog_mode & (1 << 7) != 0 && d & 2 != 0 { -delta } else { delta }
        }),
        send_config: st.send_config,
        tmu,
    }
}

impl Place {
    /// Whether `tmu`'s RAM has what was here still: none of its pages was
    /// written since.
    fn is_good(&self, tmu: &Tmu) -> bool {
        if self.good_at == tmu.writes {
            return true;
        }
        let pages = &tmu.page_writes;
        let first = (self.start >> PAGE_SHIFT) as usize;
        let last = ((self.end >> PAGE_SHIFT) as usize).min(pages.len().saturating_sub(1));
        let range = pages.get(first..=last).unwrap_or(pages);
        // Writes since count up from it (wrapping).
        let since = |&w: &u32| w.wrapping_sub(self.good_at) as i32 > 0;
        !range.iter().any(since)
    }
}

/// A hash of the bytes that `decode` reads for levels `first..=last` of the
/// texture `t`: the texels are the same if it is, with the same key but for
/// the place.
pub fn hash_texels(t: &TmuRaster, first: i32, last: i32) -> u64 {
    let wide = ((t.mode >> 8) & 0xF >= 8) as usize;
    let words = t.ram.len();
    let mut hash = 0;
    let mut read = None;
    for level in (first..=last).map(|level| t.level_read(level)) {
        if read.replace(level) == Some(level) {
            continue;
        }
        let size = ((t.wmask >> level) + 1) as usize * ((t.hmask >> level) + 1) as usize;
        // The words that have the level's bytes, which can start at an odd
        // one, and go on at the start of the memory past its end.
        let base = (t.lodoffset[level as usize] & t.mask) as usize;
        let len = ((base & 1) + (size << wide)).div_ceil(2).min(words);
        let at = base / 2;
        let here = len.min(words - at);
        hash = t.ram.hash_words(at, here, hash ^ (base & 1) as u64);
        if here < len {
            hash = t.ram.hash_words(0, len - here, hash);
        }
    }
    hash
}

/// Levels `first..=last` of the texture `t` draws with, as its texels
/// read: a level the texture hasn't (with the LOD split) is the next one
/// up, twice the size.
pub fn decode(t: &TmuRaster, first: i32, last: i32) -> Vec<Level> {
    (first..=last)
        .map(|level| {
            let (width, height) = ((t.wmask >> level) + 1, (t.hmask >> level) + 1);
            let source = t.level_read(level);
            let shift = source - level;
            let texbase = t.lodoffset[source as usize];
            let size = (width as usize, height as usize);
            // Each kind of format has a loop of its own, so that no texel
            // looks at the format again.
            let read = |mode| move |i: u32| fetch_texel_in(t, mode, texbase, 0, i as i32, 0);
            let rgba = match (t.mode >> 8) & 0xF {
                0..=7 => texels(size, shift, read(0)),
                10..=12 => texels(size, shift, read(10 << 8)),
                _ => texels(size, shift, read(8 << 8)),
            };
            Level {
                width: width as u32,
                height: height as u32,
                rgba,
            }
        })
        .collect()
}

/// The texels of a level of `width` by `height`, as `Level::rgba` has them.
/// `read` gives texel `i` of the level that is read, in ARGB, whose sides
/// are the level's shifted right by `shift`.
#[inline(always)]
fn texels((width, height): (usize, usize), shift: i32, read: impl Fn(u32) -> u32) -> Vec<u8> {
    let mut rgba = vec![0; width * height * 4];
    let across = ((width - 1) >> shift) + 1;
    for (tc, row) in rgba.chunks_exact_mut(width * 4).enumerate() {
        let start = ((tc >> shift) * across) as u32;
        let row = row.as_chunks_mut::<4>().0.iter_mut().enumerate();
        if shift == 0 {
            row.for_each(|(s, texel)| *texel = rgba_bytes(read(start + s as u32)));
        } else {
            row.for_each(|(s, texel)| *texel = rgba_bytes(read(start + (s >> shift) as u32)));
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::super::mem::Vram;
    use super::*;

    /// A colour buffer at 64 KB, in linear rows of 100 pixels or in tiles
    /// two a row; depth at 256 KB, linear rows of 64 pixels.
    fn key(tiled: bool) -> LayoutKey {
        let stride = if tiled {
            Stride {
                words: 2 * 2048,
                tiled: true,
            }
        } else {
            Stride::linear(100)
        };
        let mut color = [BufferKey::NONE; COLOR_BUFFERS];
        color[0] = BufferKey::new(0x1_0000, stride, 96);
        LayoutKey::new(40, color, BufferKey::new(0x4_0000, Stride::linear(64), 64))
    }

    #[test]
    fn a_level_holds_its_texels_in_opengls_rgba_byte_order() {
        let level = Level::solid(2, 1, 0x8011_2233);
        assert_eq!(level.rgba, [0x11, 0x22, 0x33, 0x80, 0x11, 0x22, 0x33, 0x80]);
        assert_eq!(level.argb(1), 0x8011_2233);
    }

    /// Each format's loop reads the texels that a pixel's fetch does, also
    /// in a level the LOD split leaves out, a level one texel high, and one
    /// that wraps at the end of the memory.
    #[test]
    fn a_decoded_texture_has_the_texels_a_pixel_gets() {
        let mask = 0xFFF;
        let ram = Vram::new(mask as usize + 1);
        for i in 0..ram.len() {
            ram.set(
                i,
                (i as u32).wrapping_mul(0x9E37_79B1).rotate_left(16) as u16,
            );
        }
        let colour = |i: u32| i.wrapping_mul(0x85EB_CA77) ^ (i << 3);
        let mut lodoffset = [0; 9];
        lodoffset[1] = 0xFF1;
        lodoffset[2] = 0x7F0;
        lodoffset[4] = 0x100;
        for format in 0..16 {
            let words = if (10..=12).contains(&format) {
                0x10000
            } else {
                256
            };
            let t = TmuRaster {
                ram: ram.clone(),
                mask,
                mode: format << 8,
                unfiltered: false,
                lodmin: 0,
                lodmax: 3 << 8,
                lodbias: 0,
                lodmask: 0b1_1111_0110,
                lodoffset,
                detailmax: 0,
                detailbias: 0,
                detailscale: 0,
                wmask: 31,
                hmask: 3,
                lookup: (0..words).map(colour).collect(),
                bilinear_mask: 0xFF,
            };
            let levels = decode(&t, 0, 3);
            let sizes: Vec<_> = levels.iter().map(|l| (l.width, l.height)).collect();
            assert_eq!(sizes, [(32, 4), (16, 2), (8, 1), (4, 1)]);
            for (level, decoded) in levels.iter().enumerate() {
                // Levels 0 and 3 aren't there: the next one is read.
                let source = [1, 1, 2, 4][level];
                let shift = source - level as i32;
                let (smax, tmax) = (31 >> source, 3 >> source);
                for i in 0..decoded.width * decoded.height {
                    let (s, tc) = ((i % decoded.width) as i32, (i / decoded.width) as i32);
                    let (s, tc) = ((s >> shift) & smax, (tc >> shift) & tmax);
                    let base = lodoffset[source as usize];
                    let texel = fetch_texel_in(&t, t.mode, base, smax, s, tc);
                    let what = format!("format {format}, level {level}, texel {i}");
                    assert_eq!(decoded.argb(i as usize), texel, "{what}");
                }
            }
        }
    }

    #[test]
    fn the_alpha_planes_follow_what_writes_the_auxiliary_buffer() {
        let fill = |aux, alpha_planes| {
            Command::Fill(Fill {
                dest: 8,
                rect: [0, 4, 0, 4],
                color: None,
                aux,
                alpha_planes,
                pattern: None,
            })
        };
        let pixels = |dest| Command::Pixels(Pixels { dest, x: 0, y: 0, values: vec![0] });
        let mut a = AlphaPlanes::default();
        a.command(&fill(Some(0x80), true));
        assert_eq!(a.owner, Some(8));
        // Colours alone leave them.
        a.command(&fill(None, false));
        a.command(&pixels(Some(8)));
        assert_eq!(a.owner, Some(8));
        // The blitter's or the 2D engine's fill of the auxiliary buffer.
        a.command(&fill(Some(0x80), false));
        assert_eq!(a.owner, None);
        // Frame buffer writes there, which the renderer keeps as depth.
        a.command(&fill(Some(0x80), true));
        a.command(&pixels(None));
        assert_eq!(a.owner, None);
        // A copy into the buffer brings the alpha of the one copied.
        a.command(&fill(Some(0x80), true));
        let copy = BufferCopy {
            from: 16,
            to: 8,
            src: [0, 0],
            rect: [0, 4, 0, 4],
        };
        a.command(&Command::Copy(copy));
        assert_eq!(a.owner, None);
    }

    #[test]
    fn words_are_located_in_the_buffers() {
        let linear = key(false);
        let base = 0x1_0000 / 2;
        assert_eq!(linear.locate(base + 3 * 100 + 7), Some((Some(base), 7, 3)));
        // Past the row's 96 pixels, and below the last row.
        assert_eq!(linear.locate(base + 3 * 100 + 98), None);
        assert_eq!(linear.locate(base + 40 * 100), None);
        assert_eq!(linear.locate(0x4_0000 / 2 + 64 + 5), Some((None, 5, 1)));
        let tiled = key(true);
        // Pixel (65, 33): the second tile of the second row of tiles.
        let at = base + 2 * 2048 + 2048 + 64 + 1;
        assert_eq!(tiled.locate(at), Some((Some(base), 65, 33)));
        assert_eq!(tiled.locate(base - 1), None);
    }

    #[test]
    fn runs_are_the_words_located_one_by_one() {
        // Two colour buffers beside each other and an auxiliary buffer on
        // its own, over the end of the second one, or from the middle of
        // the first one's rows on.
        for tiled in [false, true] {
            let two = key(tiled);
            let second = BufferKey {
                at: two.color[0].span(40).1 as u32,
                ..two.color[0]
            };
            for aux in [two.aux.at, second.at + 6 * 1024, two.color[0].at + 2 * 90] {
                let mut color = two.color;
                color[1] = second;
                let key = LayoutKey::new(40, color, BufferKey { at: aux, ..two.aux });
                let end = key.spans().map(|(_, last)| last as u32 / 2).max().unwrap() + 9;
                for from in [0, 1, 63] {
                    let mut at = key.color[0].at / 2 - 9 + from;
                    while at < end {
                        let run = key.locate_run(at);
                        assert_eq!(run.map(|(dest, x, y, _)| (dest, x, y)), key.locate(at));
                        let Some((dest, x, y, words)) = run else {
                            at += 1;
                            continue;
                        };
                        assert!(words > 0);
                        for i in 0..words {
                            assert_eq!(key.locate(at + i), Some((dest, x + i, y)), "{at} + {i}");
                        }
                        at += words;
                    }
                }
            }
        }
    }

    #[test]
    fn runs_go_to_the_end_of_the_row_or_tile() {
        let run = |tiled, x| {
            let key = key(tiled);
            key.locate_run(key.color[0].at / 2 + x).map(|(_, _, _, words)| words)
        };
        // The buffer is 96 pixels wide.
        assert_eq!([run(false, 0), run(false, 7)], [Some(96), Some(89)]);
        assert_eq!([run(true, 5), run(true, 63)], [Some(59), Some(1)]);
    }

    #[test]
    fn the_row_found_last_goes_with_its_layout() {
        let mut mirror = Mirror::new();
        // The same words are other pixels in the second layout.
        for tiled in [false, true] {
            let key = key(tiled);
            let snapshot = Snapshot {
                layout: key.layout(),
                color: Vec::new(),
                aux: None,
            };
            mirror.resync(snapshot, key);
            let first = key.color[0].at / 2;
            // The row is kept from the first word to its end.
            mirror.row_at(first);
            assert_eq!(mirror.row.words, first..first + if tiled { 64 } else { 96 });
            for at in (first - 3..first + 220).chain((first - 3..first + 220).rev()) {
                assert_eq!(mirror.row_at(at), key.locate_run(at), "{tiled} {at}");
            }
        }
        let first = key(true).color[0].at / 2;
        mirror.row_at(first);
        // Too many commands drop the layout, and the row with it.
        mirror.commands = (0..MAX_COMMANDS)
            .map(|id| Command::FreeTexture(id as u32))
            .collect();
        mirror.push(Command::FreeTexture(0));
        assert_eq!(mirror.row_at(first), None);
        let snapshot = Snapshot {
            layout: key(true).layout(),
            color: Vec::new(),
            aux: None,
        };
        mirror.resync(snapshot, key(true));
        assert!(mirror.row_at(first).is_some());
        mirror.invalidate();
        assert_eq!(mirror.row_at(first), None);
    }

    #[test]
    fn a_run_at_the_limit_of_commands_is_dropped() {
        let mut mirror = Mirror::new();
        mirror.pixels(None, 0, 0, &[1, 2], 4);
        mirror.commands = (0..MAX_COMMANDS)
            .map(|id| Command::FreeTexture(id as u32))
            .collect();
        // The row that was open goes to the commands, which are full.
        mirror.pixels(None, 0, 1, &[3, 4], 4);
        assert!(mirror.dropped);
        mirror.pixels(None, 0, 2, &[5, 6], 4);
        assert_eq!(mirror.open[mirror.last_open].values, [5, 6]);
    }

    #[test]
    fn byte_ranges_cover_rows() {
        let linear = key(false);
        let base = 0x1_0000;
        // Bytes 10..12 of row 2 and the start of row 3.
        assert_eq!(
            linear.rows_in(base + 410, base + 602),
            [(Some(base / 2), 2, 4)]
        );
        // From before the buffer to past its end: all its rows.
        assert_eq!(linear.rows_in(0, 0x2_0000), [(Some(base / 2), 0, 40)]);
        // A tiled buffer's band of 32 rows, the second cut at the height.
        let tiled = key(true);
        let band = base + 2 * 4096;
        assert_eq!(
            tiled.rows_in(band + 6, band + 8),
            [(Some(base / 2), 32, 40)]
        );
        assert_eq!(tiled.rows_in(band - 2, band + 2), [(Some(base / 2), 0, 40)]);
        assert!(tiled.rows_in(0x3_0000, 0x3_0010).is_empty());
        assert_eq!(
            tiled.rows_in(0x4_0000 + 128, 0x4_0000 + 130),
            [(None, 1, 2)]
        );
    }

    /// A texture of one level of 256x256 texels of 16 bits at byte `at` of
    /// `tmu`'s RAM, all of them `texel`.
    fn whole(tmu: &mut Tmu, at: u32, texel: u16) -> TmuRaster {
        for word in 0..0x1_0000 {
            tmu.ram.set(at as usize / 2 + word, texel);
        }
        tmu.note_written(at, at + 0x2_0000);
        TmuRaster {
            ram: tmu.ram.clone(),
            mask: tmu.mask,
            mode: 10 << 8,
            unfiltered: false,
            lodmin: 0,
            lodmax: 0,
            lodbias: 0,
            lodmask: 0x1FF,
            lodoffset: [at; 9],
            detailmax: 0,
            detailbias: 0,
            detailscale: 0,
            wmask: 255,
            hmask: 255,
            lookup: (0..0x1_0000).collect(),
            bilinear_mask: 0xFF,
        }
    }

    /// The numbers of the textures that `commands` bring and give up.
    fn brought_and_gone(commands: &[Command]) -> (Vec<u32>, Vec<u32>) {
        let (mut brought, mut gone) = (Vec::new(), Vec::new());
        for command in commands {
            match command {
                Command::Texture(t) => brought.push(t.id),
                Command::FreeTexture(id) => gone.push(*id),
                _ => {}
            }
        }
        (brought, gone)
    }

    /// 256 textures of 256 KB are all that the renderer keeps besides those
    /// in their places: the ones drawn with longest ago go for the next, and
    /// are decoded when they are drawn with again.
    #[test]
    fn the_textures_drawn_with_longest_ago_make_room() {
        let mut tmu = Tmu::new(0x4_0000, 0);
        let mut mirror = Mirror::new();
        let mut draw = |mirror: &mut Mirror, texel: u16| {
            let t = whole(&mut tmu, (texel as u32 & 1) << 17, texel);
            let id = mirror.texture(0, &t, &tmu).texture;
            (id, brought_and_gone(&mirror.take()))
        };
        // Twice around, so that all of them are known and kept: the first
        // time, each takes the number of the one before in its place.
        for texel in (0..250).chain(0..250) {
            draw(&mut mirror, texel);
        }
        let mut ids = Vec::new();
        for texel in 0..250 {
            let (id, commands) = draw(&mut mirror, texel);
            assert_eq!(commands, (vec![], vec![]), "{texel}");
            ids.push(id);
        }
        // The 257th takes the room of a quarter, the oldest.
        let mut gone = Vec::new();
        for texel in (1000..1014).chain(1000..1014) {
            gone.extend(draw(&mut mirror, texel).1.1);
        }
        assert!(mirror.decoded_bytes <= DECODED_BYTES);
        let bytes: usize = mirror.decoded.values().map(|d| d.bytes).sum();
        assert_eq!(mirror.decoded_bytes, bytes);
        assert_eq!(gone, ids[..gone.len()]);
        assert!((60..70).contains(&gone.len()), "{}", gone.len());
        assert_eq!(draw(&mut mirror, 249), (ids[249], (vec![], vec![])));
        // One that went and comes back is kept from then on.
        let (again, (brought, _)) = draw(&mut mirror, 0);
        assert_eq!(brought, [again]);
        draw(&mut mirror, 2000);
        assert_eq!(draw(&mut mirror, 0), (again, (vec![], vec![])));
    }

    /// Textures that stay in their places aren't given up, however many
    /// bytes they take: they would be decoded again for nothing.
    #[test]
    fn textures_in_their_places_all_stay() {
        let mut tmu = Tmu::new(0x400_0000, 0);
        let mut mirror = Mirror::new();
        let mut textures = Vec::new();
        for i in 0..300 {
            textures.push(whole(&mut tmu, i << 17, i as u16));
        }
        // A third of them a frame, so that most are older than the frame
        // that wants room.
        let mut around = || {
            let (mut ids, mut commands) = (Vec::new(), Vec::new());
            for third in textures.chunks(100) {
                ids.extend(third.iter().map(|t| mirror.texture(0, t, &tmu).texture));
                commands.extend(mirror.take());
            }
            (ids, brought_and_gone(&commands))
        };
        let (ids, (brought, gone)) = around();
        assert_eq!((&brought, gone.len()), (&ids, 0));
        assert_eq!(around(), (ids, (vec![], vec![])));
    }

    /// A texture that lost its place, went, and was decoded anew for
    /// another place keeps its number when the first place gets a new one.
    #[test]
    fn a_texture_decoded_anew_elsewhere_isnt_taken_for_the_lost_one() {
        let mut tmu = Tmu::new(0x4_0000, 0);
        let mut mirror = Mirror::new();
        let (here, there) = (0, 1 << 17);
        for texel in [1, 2] {
            let t = whole(&mut tmu, here, texel);
            mirror.texture(0, &t, &tmu);
        }
        let t = whole(&mut tmu, here, 1);
        mirror.texture(0, &t, &tmu);
        assert!(mirror.places.values().all(|place| place.lost.is_some()));
        // Texture 1 stays drawn with, and 2 goes.
        for _ in 0..=UNUSED_FRAMES {
            mirror.take();
            mirror.texture(0, &t, &tmu);
        }
        assert_eq!(mirror.decoded.len(), 1);
        let elsewhere = whole(&mut tmu, there, 2);
        let two = mirror.texture(0, &elsewhere, &tmu).texture;
        let t = whole(&mut tmu, here, 3);
        let three = mirror.texture(0, &t, &tmu).texture;
        assert_ne!(three, two);
        assert_eq!(mirror.texture(0, &elsewhere, &tmu).texture, two);
        assert_eq!(mirror.decoded.len(), 3);
    }

    /// When the commands become too many and are dropped, each texture that
    /// the renderer may have is still freed, and the next one is drawn with
    /// what it was decoded from.
    #[test]
    fn dropped_commands_leave_no_texture_behind() {
        let mut tmu = Tmu::new(0x4_0000, 0);
        let mut mirror = Mirror::new();
        let mut there = std::collections::BTreeSet::new();
        let mut run = |commands: Vec<Command>| {
            for command in &commands {
                match command {
                    Command::Texture(t) => _ = there.insert(t.id),
                    Command::FreeTexture(id) => _ = there.remove(id),
                    _ => {}
                }
            }
            there.clone()
        };
        let t = whole(&mut tmu, 0, 1);
        let first = mirror.texture(0, &t, &tmu).texture;
        let holds = mirror.places.values().next().unwrap().holds;
        assert_eq!(run(mirror.take()).into_iter().collect::<Vec<_>>(), [first]);
        // Given up in a frame whose commands nobody takes.
        mirror.places.clear();
        mirror.last_texture = [None; 2];
        mirror.give_up(&holds);
        let filled = |mirror: &mut Mirror| {
            while mirror.commands.len() < MAX_COMMANDS {
                mirror.commands.push(Command::Pixels(Pixels {
                    dest: None,
                    x: 0,
                    y: 0,
                    values: Vec::new(),
                }));
            }
        };
        filled(&mut mirror);
        let t = whole(&mut tmu, 0, 2);
        let second = mirror.texture(0, &t, &tmu).texture;
        assert!(mirror.take_dropped());
        assert_eq!(mirror.texture(0, &t, &tmu).texture, second);
        assert_eq!(run(mirror.take()).into_iter().collect::<Vec<_>>(), [second]);
        // It is known here, and goes with the others.
        assert_eq!(mirror.decoded.len(), 1);
        mirror.forget_textures();
        assert!(run(mirror.take()).is_empty());
    }

    /// A texture not drawn with for `UNUSED_FRAMES` goes, and its place
    /// has a new one after it.
    #[test]
    fn a_texture_unused_for_long_goes() {
        let mut tmu = Tmu::new(0x4_0000, 0);
        let mut mirror = Mirror::new();
        let t = whole(&mut tmu, 0, 1);
        let id = mirror.texture(0, &t, &tmu).texture;
        let mut gone = Vec::new();
        for _ in 0..=UNUSED_FRAMES {
            gone.extend(brought_and_gone(&mirror.take()).1);
        }
        assert_eq!(gone, [id]);
        assert_eq!((mirror.decoded_bytes, mirror.places.len()), (0, 0));
        let again = mirror.texture(0, &t, &tmu).texture;
        assert_eq!(brought_and_gone(&mirror.take()).0, [again]);
    }

    /// Every byte that `decode` reads counts for the hash, also of a level
    /// that starts at an odd byte or goes on at the memory's start.
    #[test]
    fn a_texture_s_hash_goes_by_each_of_its_bytes() {
        let ram = Vram::new(0x400);
        for at in 0..0x400 {
            ram.set_byte(at, (at * 7) as u8);
        }
        for (format, base) in [(5, 0x101), (5, 0x3F9), (10, 0x100), (10, 0x3F0)] {
            let mut lodoffset = [0; 9];
            lodoffset[1] = base;
            let t = TmuRaster {
                ram: ram.clone(),
                mask: 0x3FF,
                mode: format << 8,
                unfiltered: false,
                lodmin: 0,
                lodmax: 1 << 8,
                lodbias: 0,
                lodmask: 0b10,
                lodoffset,
                detailmax: 0,
                detailbias: 0,
                detailscale: 0,
                wmask: 15,
                hmask: 7,
                lookup: (0..0x1_0000).collect(),
                bilinear_mask: 0xFF,
            };
            let texels = |t: &TmuRaster| -> Vec<Vec<u8>> {
                decode(t, 0, 1)
                    .into_iter()
                    .map(|level| level.rgba)
                    .collect()
            };
            let (hash, before) = (hash_texels(&t, 0, 1), texels(&t));
            let mut read = 0;
            for at in 0..0x400 {
                let byte = ram.byte(at);
                ram.set_byte(at, byte ^ 0x10);
                if texels(&t) != before {
                    read += 1;
                    assert_ne!(hash_texels(&t, 0, 1), hash, "format {format}, byte {at:#x}");
                }
                ram.set_byte(at, byte);
            }
            assert_eq!(read, if format < 8 { 32 } else { 64 });
            assert_eq!(hash_texels(&t, 0, 1), hash);
        }
    }
}
