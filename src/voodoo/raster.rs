//! The pixel pipeline: what happens to each pixel of a triangle (and of
//! a frame buffer write through the pipeline) on its way into the frame
//! buffer. Stippling, the depth value and test, the texture units'
//! lookups and combines, the colour and alpha combine, chroma key, alpha
//! mask and test, fog, alpha blending, dithering, and the writes to the
//! colour and auxiliary (depth or alpha) buffers.
//!
//! A port of DOSBox-X's `raster_generic` and the pipeline macros in
//! voodoo_data.h (MAME's generic rasterizer), with the pixel counters MAME
//! keeps. Everything a triangle reads comes from a `RasterState` taken
//! when it was drawn, so render workers can draw it while the card goes
//! on changing its registers.
//!
//! The code this comes from is MAME's 3dfx Voodoo emulation: Copyright
//! Aaron Giles, under the BSD 3-clause licence, whose text is in
//! voodoo/mod.rs.

use super::mem::Vram;
use super::tables::{DITHER_MATRIX_2X2, DITHER_MATRIX_4X4, bilinear, tables};
use std::sync::Arc;

#[path = "raster/dispatch.rs"]
mod dispatch;

#[cfg(all(test, feature = "sdl"))]
#[path = "raster/scene_profile.rs"]
pub(super) mod scene_profile;

/// The pixel counters (`stats_block`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub pixels_in: i32,
    pub pixels_out: i32,
    pub chroma_fail: i32,
    pub zfunc_fail: i32,
    pub afunc_fail: i32,
    pub clip_fail: i32,
}

impl Stats {
    pub fn add(&mut self, other: &Stats) {
        self.pixels_in = self.pixels_in.wrapping_add(other.pixels_in);
        self.pixels_out = self.pixels_out.wrapping_add(other.pixels_out);
        self.chroma_fail = self.chroma_fail.wrapping_add(other.chroma_fail);
        self.zfunc_fail = self.zfunc_fail.wrapping_add(other.zfunc_fail);
        self.afunc_fail = self.afunc_fail.wrapping_add(other.afunc_fail);
        self.clip_fail = self.clip_fail.wrapping_add(other.clip_fail);
    }
}

crate::state_fields!(Stats { pixels_in, pixels_out, chroma_fail, zfunc_fail, afunc_fail, clip_fail });

/// A texture unit as a triangle draws with it.
#[derive(Clone)]
pub struct TmuRaster {
    pub ram: Vram,
    pub mask: u32,
    pub mode: u32,
    /// Let OpenGL distinguish forced point sampling from the game's choice.
    pub unfiltered: bool,
    pub lodmin: i32,
    pub lodmax: i32,
    pub lodbias: i32,
    pub lodmask: u32,
    pub lodoffset: [u32; 9],
    pub detailmax: i32,
    pub detailbias: i32,
    pub detailscale: u32,
    pub wmask: i32,
    pub hmask: i32,
    pub lookup: Arc<[u32]>,
    /// The fraction bits bilinear filtering blends with: 4 on a Voodoo
    /// Graphics (F0h), all 8 on a Voodoo2.
    pub bilinear_mask: i32,
}

impl TmuRaster {
    /// The levels the LOD range picks, first to last. The rasterizer
    /// clamps the LOD to lodmin and then to lodmax (`texture`), so with
    /// lodmin above lodmax it reads lodmax alone.
    pub fn levels(&self) -> (i32, i32) {
        let first = (self.lodmin.min(self.lodmax) >> 8).clamp(0, 8);
        (first, (self.lodmax >> 8).clamp(first, 8))
    }

    /// The level whose texels level `level` takes: the next one where
    /// the texture hasn't it (with the LOD split, `lodmask`).
    #[inline(always)]
    pub fn level_read(&self, level: i32) -> i32 {
        let skipped = (self.lodmask >> level.clamp(0, 31)) & 1 == 0;
        (level + skipped as i32).clamp(0, 8)
    }

    /// The bytes the texture may take texels from, first to past the
    /// last: those of the levels its LOD range reads (`levels`, each as
    /// `level_read` takes it), or all of the memory where one wraps
    /// around. The other levels aren't read: Glide points texBaseAddr
    /// below a texture whose largest level is smaller than 256x256, and
    /// past its smallest level is the memory after it, so those lie in
    /// other memory, a colour or depth buffer's among it.
    pub fn texel_span(&self) -> (u64, u64) {
        let wide = ((self.mode >> 8) & 0xF >= 8) as u32;
        let memory = self.mask as u64 + 1;
        let (first, last) = self.levels();
        let (mut start, mut end) = (memory, 0);
        for level in (first..=last).map(|level| self.level_read(level) as usize) {
            let texels = ((self.wmask >> level) + 1) as u64 * ((self.hmask >> level) + 1) as u64;
            let base = self.lodoffset[level] as u64;
            let past = base + (texels << wide);
            if past > memory {
                return (0, memory);
            }
            start = start.min(base);
            end = end.max(past);
        }
        (start, end)
    }
}

/// The registers and memory layout a triangle, a fastfill or a pipelined
/// frame buffer write draws with.
#[derive(Clone)]
pub struct RasterState {
    pub fb: Vram,
    pub fbz_color_path: u32,
    pub fbz_mode: u32,
    pub alpha_mode: u32,
    pub fog_mode: u32,
    pub za_color: u32,
    pub chroma_key: u32,
    pub color0: u32,
    pub color1: u32,
    pub fog_color: u32,
    pub clip_left_right: u32,
    pub clip_low_y_high_y: u32,
    /// The bits of the clip registers' fields: 10 on a Voodoo Graphics, 12
    /// on a Voodoo2.
    pub clip_mask: u32,
    /// chromaRange (Voodoo2; 0 has the range test off).
    pub chroma_range: u32,
    /// The bits of a fog table delta used: all on a Voodoo Graphics, the
    /// top 6 on a Voodoo2.
    pub fogdelta_mask: i32,
    pub yorigin: u32,
    /// The bits of a row counted from the Y origin at the bottom: 10 on a
    /// Voodoo Graphics and Voodoo2, where rows wrap around, all (-1) on a
    /// Banshee.
    pub ymask: i32,
    /// The pixels in a row of the colour buffer, and how its rows and
    /// the auxiliary buffer's lie in memory.
    pub rowpixels: usize,
    pub stride: Stride,
    pub aux_stride: Stride,
    /// Word offsets of the colour buffer drawn into and of the auxiliary
    /// buffer, if there is one.
    pub dest: usize,
    pub aux: Option<usize>,
    pub fogblend: [u8; 64],
    pub fogdelta: [u8; 64],
    /// With trexInit1 bit 18, TMU 0 hands out its configuration (how
    /// Glide counts the texture units) rather than texels.
    pub send_config: Option<u32>,
    /// The stipple register, which pattern-mode stippling reads.
    pub stipple: u32,
    pub tmu: [Option<TmuRaster>; 2],
}

/// How the rows of a buffer lie in memory: one after another, `words`
/// apart, or (a Banshee's tiled buffers) in tiles of 64 pixels by 32
/// rows, 2048 words each, with `words` from one row of tiles to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stride {
    pub words: usize,
    pub tiled: bool,
}

impl Stride {
    pub const fn linear(words: usize) -> Self {
        Self { words, tiled: false }
    }

    /// The word offset of row `y`'s first pixel.
    #[inline(always)]
    pub fn row(self, y: usize) -> usize {
        if self.tiled { (y >> 5) * self.words + (y & 31) * 64 } else { y * self.words }
    }

    /// The word offset of pixel `x` from its row's first.
    #[inline(always)]
    pub fn col(self, x: usize) -> usize {
        if self.tiled { (x & 63) | (x >> 6) << 11 } else { x }
    }

    /// The pixels a row holds.
    pub fn pixels(self) -> usize {
        if self.tiled { self.words / 2048 * 64 } else { self.words }
    }
}

/// A triangle's start values at vertex A and their gradients: colours
/// 12.12, Z 20.12, W and the texture coordinates 16.32.
#[derive(Clone, Copy, Debug, Default)]
pub struct TriParams {
    pub ax: i16,
    pub ay: i16,
    pub startr: i32,
    pub startg: i32,
    pub startb: i32,
    pub starta: i32,
    pub startz: i32,
    pub startw: i64,
    pub drdx: i32,
    pub dgdx: i32,
    pub dbdx: i32,
    pub dadx: i32,
    pub dzdx: i32,
    pub dwdx: i64,
    pub drdy: i32,
    pub dgdy: i32,
    pub dbdy: i32,
    pub dady: i32,
    pub dzdy: i32,
    pub dwdy: i64,
    pub tmu: [TmuParams; 2],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TmuParams {
    pub starts: i64,
    pub startt: i64,
    pub startw: i64,
    pub dsdx: i64,
    pub dtdx: i64,
    pub dwdx: i64,
    pub dsdy: i64,
    pub dtdy: i64,
    pub dwdy: i64,
    /// The level of detail without perspective (`Tmu::prepare`).
    pub lodbase: i32,
}

impl RasterState {
    /// The clip rectangle: left, right, low Y and high Y.
    pub fn clip(&self) -> (i32, i32, i32, i32) {
        let (lr, ly, m) = (self.clip_left_right, self.clip_low_y_high_y, self.clip_mask);
        (((lr >> 16) & m) as i32, (lr & m) as i32, ((ly >> 16) & m) as i32, (ly & m) as i32)
    }

    /// Whether the chroma key rejects `color` (`chroma_key_test`): the key
    /// itself, or with chromaRange bit 28 (a Voodoo2's) its range test,
    /// each component between the key's and the range's, or outside with
    /// its exclusive bit, and all of them or (union mode) any.
    pub fn chroma_rejects(&self, color: u32) -> bool {
        let range = self.chroma_range;
        if range & (1 << 28) == 0 {
            return (color ^ self.chroma_key) & 0xFF_FFFF == 0;
        }
        let mut results = 0;
        for (i, shift) in [0u32, 8, 16].into_iter().enumerate() {
            let (low, high, test) = ((self.chroma_key >> shift) & 0xFF, (range >> shift) & 0xFF, (color >> shift) & 0xFF);
            let inside = (low <= test && test <= high) as u32;
            results |= (inside ^ ((range >> (24 + i)) & 1)) << i;
        }
        if range & (1 << 27) != 0 { results != 0 } else { results == 7 }
    }
}

// The register fields the pipeline tests.
const fn bit(v: u32, n: u32) -> bool {
    (v >> n) & 1 != 0
}

fn a_of(c: u32) -> i32 {
    (c >> 24) as i32
}
fn r_of(c: u32) -> i32 {
    ((c >> 16) & 0xFF) as i32
}
fn g_of(c: u32) -> i32 {
    ((c >> 8) & 0xFF) as i32
}
fn b_of(c: u32) -> i32 {
    (c & 0xFF) as i32
}
fn pack(a: i32, r: i32, g: i32, b: i32) -> u32 {
    (a as u32 & 0xFF) << 24 | (r as u32 & 0xFF) << 16 | (g as u32 & 0xFF) << 8 | (b as u32 & 0xFF)
}
fn clamp8(v: i32) -> i32 {
    v.clamp(0, 0xFF)
}

/// The iterated colour as 8-bit components: without fbzColorPath bit 28
/// (always clear on a Voodoo Graphics) the integer part wraps, with the
/// hardware's special cases for -1 and 256 (`CLAMPED_ARGB`).
fn clamped_argb(iterr: i32, iterg: i32, iterb: i32, itera: i32, fbzcp: u32) -> u32 {
    let wrap = |v: i32| -> i32 {
        let v = (v >> 12) & 0xFFF;
        match v {
            0xFFF => 0,
            0x100 => 0xFF,
            _ => v & 0xFF,
        }
    };
    let clamp = |v: i32| (v >> 12).clamp(0, 0xFF);
    if !bit(fbzcp, 28) {
        pack(wrap(itera), wrap(iterr), wrap(iterg), wrap(iterb))
    } else {
        pack(clamp(itera), clamp(iterr), clamp(iterg), clamp(iterb))
    }
}

/// Z as 16 bits (`CLAMPED_Z`).
fn clamped_z(iterz: i32, fbzcp: u32) -> i32 {
    let v = iterz >> 12;
    if !bit(fbzcp, 28) {
        match v & 0xF_FFFF {
            0xF_FFFF => 0,
            0x1_0000 => 0xFFFF,
            v => v & 0xFFFF,
        }
    } else {
        v.clamp(0, 0xFFFF)
    }
}

/// W's integer part as 8 bits (`CLAMPED_W`).
fn clamped_w(iterw: i64, fbzcp: u32) -> i32 {
    let v = (iterw >> 32) as i16 as i32;
    if !bit(fbzcp, 28) {
        match v & 0xFFFF {
            0xFFFF => 0,
            0x100 => 0xFF,
            v => v & 0xFF,
        }
    } else {
        v.clamp(0, 0xFF)
    }
}

/// W as the 4.12 floating point value the depth buffer and fog use.
fn wfloat(iterw: i64) -> i32 {
    if iterw as u64 & 0xFFFF_0000_0000 != 0 {
        return 0;
    }
    let temp = iterw as u32;
    if temp & 0xFFFF_0000 == 0 {
        return 0xFFFF;
    }
    let exp = temp.leading_zeros() as i32;
    let w = (exp << 12) | ((!temp >> (19 - exp)) & 0xFFF) as i32;
    if w < 0xFFFF { w + 1 } else { w }
}

/// The mode registers the pixel pipeline follows: fbzMode,
/// fbzColorPath, alphaMode, fogMode and the texture units' textureMode.
/// `scanline` may have some of their bits fixed when it is compiled (see
/// `Spec`), which leaves out the code for the others.
#[derive(Clone, Copy)]
pub(crate) struct Modes {
    fbz: u32,
    cp: u32,
    am: u32,
    fog: u32,
    tex: [u32; 2],
}

impl Modes {
    /// The registers as `st` has them, with the bits `S` fixes as it has
    /// them (the triangle's are those, see `Spec::matches`).
    #[inline(always)]
    fn of<S: Spec>(st: &RasterState) -> Self {
        let fix = |reg: u32, (known, value): (u32, u32)| (reg & !known) | value;
        let f = S::FIXED;
        let tex = |i: usize| st.tmu[i].as_ref().map_or(0, |t| t.mode);
        Modes {
            fbz: fix(st.fbz_mode, f[0]),
            cp: fix(st.fbz_color_path, f[1]),
            am: fix(st.alpha_mode, f[2]),
            fog: fix(st.fog_mode, f[3]),
            tex: [fix(tex(0), f[4]), fix(tex(1), f[5])],
        }
    }
}

/// Where the pixels of one scanline go: the rows of the colour and
/// auxiliary buffers, and the dither rows for the scanline's Y.
struct Row<'a> {
    st: &'a RasterState,
    m: Modes,
    dest: usize,
    depth: Option<usize>,
    /// The matrix row for dither subtraction, the 4x4 row for LOD and fog
    /// dither, and the lookup for the colour output (all only with
    /// dithering on).
    dither: Option<&'static [u8]>,
    dither4: Option<&'static [u8]>,
    dither_lookup: Option<&'static [u8]>,
}

impl<'a> Row<'a> {
    #[inline(always)]
    fn new(st: &'a RasterState, m: Modes, y: i32, scry: i32) -> Self {
        let fbz = m.fbz;
        let (mut dither, mut dither4, mut dither_lookup) = (None, None, None);
        if bit(fbz, 8) {
            let y3 = (y & 3) as usize;
            dither4 = Some(&DITHER_MATRIX_4X4[y3 * 4..y3 * 4 + 4]);
            if !bit(fbz, 11) {
                dither = dither4;
                dither_lookup = Some(&tables().dither4[y3 << 11..(y3 + 1) << 11]);
            } else {
                dither = Some(&DITHER_MATRIX_2X2[y3 * 4..y3 * 4 + 4]);
                dither_lookup = Some(&tables().dither2[y3 << 11..(y3 + 1) << 11]);
            }
        }
        let scry = scry as usize;
        Self {
            st,
            m,
            dest: st.dest + st.stride.row(scry),
            depth: st.aux.map(|aux| aux + st.aux_stride.row(scry)),
            dither,
            dither4,
            dither_lookup,
        }
    }

    #[inline(always)]
    fn get(&self, at: usize) -> u16 {
        if at < self.st.fb.len() { self.st.fb.get(at) } else { 0 }
    }

    #[inline(always)]
    fn set(&self, at: usize, value: u16) {
        if at < self.st.fb.len() {
            self.st.fb.set(at, value);
        }
    }

    /// The word of pixel `x` in the colour buffer's row.
    #[inline(always)]
    fn color_word(&self, x: i32) -> usize {
        self.dest + self.st.stride.col(x as usize)
    }

    #[inline(always)]
    fn depth_at(&self, x: i32) -> Option<i32> {
        self.depth.map(|d| self.get(d + self.st.aux_stride.col(x as usize)) as i32)
    }

    /// A depth, or the W that looks up the fog table, with the depth
    /// bias: with fbzMode bit 16, zaColor's low 16 bits, signed, are added
    /// and the sum is clamped. The diagram in 3dfx's Voodoo2 and Voodoo3
    /// specifications has an adder and a clamp for each, and sends this
    /// bias to both adders. It has the signed add's steps and the clamp's
    /// limits only beside the depth's adder, and the fog's are taken to be
    /// the same. Only the depth's underflow is shown going to its adder.
    /// For fog too, W outside 0 to 1 is taken as 0 before the bias.
    /// Neither specification is for the first Voodoo, which is assumed to
    /// do this too. `wfloat` has already added the fog adder's carry-in of
    /// 1, except where the sum would be 0x10000, which it leaves at 0xFFFF.
    #[inline(always)]
    fn biased(&self, value: i32) -> i32 {
        if bit(self.m.fbz, 16) {
            (value + self.st.za_color as i16 as i32).clamp(0, 0xFFFF)
        } else {
            value
        }
    }

    /// Stippling, the depth value and the depth test
    /// (`PIXEL_PIPELINE_BEGIN`). The depth value, or None to skip the
    /// pixel.
    #[inline(always)]
    fn begin(&self, x: i32, y: i32, iterz: i32, iterw: i64, stipple: &mut u32, stats: &mut Stats) -> Option<i32> {
        let st = self.st;
        let fbz = self.m.fbz;
        stats.pixels_in += 1;
        if bit(fbz, 2) {
            if !bit(fbz, 12) {
                // Rotate mode: one bit a pixel, drawn where it is set.
                *stipple = stipple.rotate_left(1);
                if *stipple & 0x8000_0000 == 0 {
                    return None;
                }
            } else {
                let index = ((y & 3) << 3) | (!x & 7);
                if (st.stipple >> index) & 1 == 0 {
                    return None;
                }
            }
        }

        let depthval = if !bit(fbz, 3) {
            clamped_z(iterz, self.m.cp)
        } else if !bit(fbz, 21) {
            wfloat(iterw)
        } else if iterz as u32 & 0xF000_0000 != 0 {
            0
        } else {
            let temp = (iterz as u32) << 4;
            if temp & 0xFFFF_0000 == 0 {
                0xFFFF
            } else {
                let exp = temp.leading_zeros() as i32;
                let v = (exp << 12) | ((!temp >> (19 - exp)) & 0xFFF) as i32;
                if v < 0xFFFF { v + 1 } else { v }
            }
        };
        let depthval = self.biased(depthval);

        if bit(fbz, 4) {
            let source = if !bit(fbz, 20) { depthval } else { st.za_color as u16 as i32 };
            let pass = match (fbz >> 5) & 7 {
                0 => false,
                7 => true,
                func => match self.depth_at(x) {
                    None => true,
                    Some(d) => match func {
                        1 => source < d,
                        2 => source == d,
                        3 => source <= d,
                        4 => source > d,
                        5 => source != d,
                        _ => source >= d,
                    },
                },
            };
            if !pass {
                stats.zfunc_fail += 1;
                return None;
            }
        }
        Some(depthval)
    }

    /// Chroma key, alpha mask and alpha test on the colour going on
    /// (`APPLY_CHROMAKEY`, `APPLY_ALPHAMASK`, `APPLY_ALPHATEST`); false to
    /// skip the pixel. The chroma test is on `color`, the others on its
    /// alpha.
    #[inline(always)]
    fn tests(&self, color: u32, alpha: i32, stats: &mut Stats) -> bool {
        let (st, m) = (self.st, self.m);
        if bit(m.fbz, 1) && st.chroma_rejects(color) {
            stats.chroma_fail += 1;
            return false;
        }
        if bit(m.fbz, 13) && alpha & 1 == 0 {
            stats.afunc_fail += 1;
            return false;
        }
        self.alpha_test(alpha, stats)
    }

    /// Fog, alpha blending and the writes (`PIXEL_PIPELINE_MODIFY`,
    /// `PIXEL_PIPELINE_FINISH`). `iter_a` is the iterated alpha fog can
    /// use.
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn finish(&self, x: i32, color: (i32, i32, i32, i32), depthval: i32, iterz: i32, iterw: i64, iter_a: i32, stats: &mut Stats) {
        let (color, aux) = self.output(x, color, depthval, iterz, iterw, iter_a, stats);
        if let Some(value) = color {
            self.set(self.color_word(x), value);
        }
        if let (Some(value), Some(at)) = (aux, self.aux_word(x)) {
            self.set(at, value);
        }
    }

    /// The word of pixel `x` in the auxiliary buffer's row, if there is
    /// one.
    #[inline(always)]
    fn aux_word(&self, x: i32) -> Option<usize> {
        self.depth.map(|d| d + self.st.aux_stride.col(x as usize))
    }

    /// What `finish` writes: the colour buffer's word, and the auxiliary
    /// buffer's (depth, or alpha with the alpha planes).
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn output(
        &self,
        x: i32,
        color: (i32, i32, i32, i32),
        depthval: i32,
        iterz: i32,
        iterw: i64,
        iter_a: i32,
        stats: &mut Stats,
    ) -> (Option<u16>, Option<u16>) {
        let st = self.st;
        let fbz = self.m.fbz;
        let (mut r, mut g, mut b, mut a) = color;
        let (prefogr, prefogg, prefogb) = (r, g, b);

        // Fog.
        let fog = self.m.fog;
        if bit(fog, 0) {
            let fc = st.fog_color;
            let (fr, fg, fb);
            if bit(fog, 5) {
                (fr, fg, fb) = (r_of(fc), g_of(fc), b_of(fc));
            } else {
                let (mut tr, mut tg, mut tb) = if !bit(fog, 1) { (r_of(fc), g_of(fc), b_of(fc)) } else { (0, 0, 0) };
                if !bit(fog, 2) {
                    tr -= r;
                    tg -= g;
                    tb -= b;
                }
                let mut blend = match (fog >> 3) & 3 {
                    0 => {
                        let w = self.biased(wfloat(iterw));
                        let delta = st.fogdelta[(w >> 10) as usize] as i32;
                        let mut deltaval = (delta & st.fogdelta_mask) * ((w >> 2) & 0xFF);
                        if bit(fog, 7) && delta & 2 != 0 {
                            deltaval = -deltaval;
                        }
                        deltaval >>= 6;
                        if bit(fog, 6)
                            && let Some(d) = self.dither4
                        {
                            deltaval += d[(x & 3) as usize] as i32;
                        }
                        deltaval >>= 4;
                        st.fogblend[(w >> 10) as usize] as i32 + deltaval
                    }
                    1 => iter_a,
                    2 => clamped_z(iterz, self.m.cp) >> 8,
                    _ => clamped_w(iterw, self.m.cp),
                };
                blend += 1;
                (fr, fg, fb) = ((tr * blend) >> 8, (tg * blend) >> 8, (tb * blend) >> 8);
            }
            if !bit(fog, 2) {
                r += fr;
                g += fg;
                b += fb;
            } else {
                (r, g, b) = (fr, fg, fb);
            }
            (r, g, b) = (clamp8(r), clamp8(g), clamp8(b));
        }

        // Alpha blending with the colour and alpha already there.
        let am = self.m.am;
        if bit(am, 4) {
            let dpix = self.get(self.color_word(x)) as i32;
            let (mut dr, mut dg, mut db) = ((dpix >> 8) & 0xF8, (dpix >> 3) & 0xFC, (dpix << 3) & 0xF8);
            let da = match self.depth_at(x) {
                Some(d) if bit(fbz, 18) => d,
                _ => 0xFF,
            };
            let (sr, sg, sb, sa) = (r, g, b, a);
            if bit(fbz, 19)
                && let Some(d) = self.dither
            {
                let dith = d[(x & 3) as usize] as i32;
                dr = ((dr << 1) + 15 - dith) >> 1;
                dg = ((dg << 2) + 15 - dith) >> 2;
                db = ((db << 1) + 15 - dith) >> 1;
            } else if bit(fbz, 8) {
                // Dithered without it: the missing low bits repeat the
                // high ones. That is our choice, with no evidence yet
                // (#5444). The Voodoo3 specification has the texture
                // units (8.67) and the 2D engine (7.2.9) do this, and
                // says nothing of the blend. Zeros would have a layer
                // that adds nothing darken a dithered picture. With
                // these it leaves red and blue as they were under the 2x2
                // matrix, and green but for 16 of the 256 pairs of a
                // value and a step of the matrix, which drift over
                // several layers: down from 12-15 to 11, up from 32-35
                // to 36 and from 48-55 to 56, at one step in four.
                (dr, dg, db) = (dr | dr >> 5, dg | dg >> 6, db | db >> 5);
            }
            let scale = |c: i32, f: i32| (c * f) >> 8;
            (r, g, b) = match (am >> 8) & 15 {
                1 => (scale(sr, sa + 1), scale(sg, sa + 1), scale(sb, sa + 1)),
                2 => (scale(sr, dr + 1), scale(sg, dg + 1), scale(sb, db + 1)),
                3 => (scale(sr, da + 1), scale(sg, da + 1), scale(sb, da + 1)),
                4 => (sr, sg, sb),
                5 => (scale(sr, 0x100 - sa), scale(sg, 0x100 - sa), scale(sb, 0x100 - sa)),
                6 => (scale(sr, 0x100 - dr), scale(sg, 0x100 - dg), scale(sb, 0x100 - db)),
                7 => (scale(sr, 0x100 - da), scale(sg, 0x100 - da), scale(sb, 0x100 - da)),
                15 => {
                    let ta = sa.min(0x100 - da);
                    (scale(sr, ta + 1), scale(sg, ta + 1), scale(sb, ta + 1))
                }
                _ => (0, 0, 0),
            };
            let (ar, ag, ab) = match (am >> 12) & 15 {
                1 => (scale(dr, sa + 1), scale(dg, sa + 1), scale(db, sa + 1)),
                2 => (scale(dr, sr + 1), scale(dg, sg + 1), scale(db, sb + 1)),
                3 => (scale(dr, da + 1), scale(dg, da + 1), scale(db, da + 1)),
                4 => (dr, dg, db),
                5 => (scale(dr, 0x100 - sa), scale(dg, 0x100 - sa), scale(db, 0x100 - sa)),
                6 => (scale(dr, 0x100 - sr), scale(dg, 0x100 - sg), scale(db, 0x100 - sb)),
                7 => (scale(dr, 0x100 - da), scale(dg, 0x100 - da), scale(db, 0x100 - da)),
                15 => (scale(dr, prefogr + 1), scale(dg, prefogg + 1), scale(db, prefogb + 1)),
                _ => (0, 0, 0),
            };
            (r, g, b) = (r + ar, g + ag, b + ab);
            a = 0;
            if (am >> 16) & 15 == 4 {
                a = sa;
            }
            if (am >> 20) & 15 == 4 {
                a += da;
            }
            (r, g, b, a) = (clamp8(r), clamp8(g), clamp8(b), clamp8(a));
        }

        // The colour, dithered to 5-6-5.
        let color = bit(fbz, 9).then(|| {
            let (r5, g6, b5) = match self.dither_lookup {
                Some(lookup) => {
                    let col = ((x & 3) << 1) as usize;
                    (
                        lookup[col + ((r as usize) << 3)] as u16,
                        lookup[col + ((g as usize) << 3) + 1] as u16,
                        lookup[col + ((b as usize) << 3)] as u16,
                    )
                }
                None => ((r >> 3) as u16, (g >> 2) as u16, (b >> 3) as u16),
            };
            r5 << 11 | g6 << 5 | b5
        });
        // Depth, or alpha with the alpha planes.
        let aux = (self.depth.is_some() && bit(fbz, 10))
            .then(|| if bit(fbz, 18) { a } else { depthval } as u16);
        stats.pixels_out += 1;
        (color, aux)
    }
}

/// The ARGB colour of texel `s`, `tc` of the level at `texbase`, which is
/// `smax + 1` texels wide.
#[inline(always)]
pub(crate) fn fetch_texel(t: &TmuRaster, texbase: u32, smax: i32, s: i32, tc: i32) -> u32 {
    fetch_texel_in(t, t.mode, texbase, smax, s, tc)
}

/// `fetch_texel` with the textureMode `mode` (see `Modes`).
#[inline(always)]
fn fetch_texel_in(t: &TmuRaster, mode: u32, texbase: u32, smax: i32, s: i32, tc: i32) -> u32 {
    let format = (mode >> 8) & 0xF;
    let index = (tc as u32).wrapping_mul(smax as u32 + 1).wrapping_add(s as u32);
    // The addresses are masked to the memory's size (a power of two), and
    // the tables have an entry for every byte, or for every word of the
    // 16-bit formats that look a word up (`Tmu::lookup`).
    debug_assert!(t.mask as usize + 1 == t.ram.bytes() && t.lookup.len() >= 256);
    let lookup = |i: usize| {
        debug_assert!(i < t.lookup.len());
        // SAFETY: see above.
        unsafe { *t.lookup.get_unchecked(i) }
    };
    if format < 8 {
        let a = (texbase.wrapping_add(index) & t.mask) as usize;
        // SAFETY: a byte address within the memory.
        let word = unsafe { t.ram.get_unchecked(a >> 1) };
        lookup((word >> ((a & 1) * 8)) as u8 as usize)
    } else {
        // SAFETY: a word within the memory.
        let texel = unsafe { t.ram.get_unchecked(((texbase.wrapping_add(index.wrapping_mul(2)) & t.mask) >> 1) as usize) } as u32;
        if (10..=12).contains(&format) {
            debug_assert!(t.lookup.len() == 0x10000);
            lookup(texel as usize)
        } else {
            (lookup((texel & 0xFF) as usize) & 0xFF_FFFF) | ((texel & 0xFF00) << 16)
        }
    }
}

/// Whether the texture combine of textureMode `mode` reads the unit's own
/// texel (c_local). A unit that only passes on the colour of the one
/// before it, as TMU 0 does under 3dfx's OpenGL driver with one texture,
/// doesn't.
pub(crate) const fn uses_local(mode: u32) -> bool {
    bit(mode, 13)
        || matches!((mode >> 14) & 7, 1 | 3)
        || matches!((mode >> 18) & 3, 1 | 2)
        || bit(mode, 22)
        || matches!((mode >> 23) & 7, 1 | 3)
        || (mode >> 27) & 3 != 0
}

/// Whether the texture combine of textureMode `mode` reads the colour the
/// unit before it passes on (c_other): as the value it starts from, or as
/// the blend factor (a_other). TMU 0 under Glide's `grTexCombine` with
/// `GR_COMBINE_FUNCTION_LOCAL`, as games with one texture set it on a
/// card with two units, doesn't, and TMU 1's texel is then thrown away.
const fn uses_other(mode: u32) -> bool {
    !bit(mode, 12) || (mode >> 14) & 7 == 2 || !bit(mode, 21) || (mode >> 23) & 7 == 2
}

/// A pixel's level of detail in perspective (8.8), less 2 log2(1/W): its
/// footprint, log2 of how many texels s and t move a pixel across or down,
/// whichever is more, from S/W, T/W and W at the pixel and the
/// triangle's gradients of them. 3dfx's specifications don't give the
/// card's equation; Glide 2.4 says that "an LOD of n is calculated when a
/// pixel covers approximately 2^2n texels".
///
/// s is (S/W) / W, so d(s)/dx = (W d(S/W)/dx - (S/W) dW/dx) / W^2, and
/// the same for t and down the screen: this takes log2 of the numerators'
/// length, and the caller adds 2 log2(1/W). MAME and DOSBox-X take only
/// d(S/W)/dx / W, without the (S/W) dW/dx term; far from the texture's
/// origin the two nearly cancel, and that level comes out several levels
/// too coarse.
///
/// Along a scanline the numerators are affine in the pixel's position:
/// a pixel to the right adds d/dx to S/W, T/W and W, which leaves the
/// ones across as they are and adds the same amount to each one down at
/// every pixel. So `new` works them out once a row, with the level of
/// the ones across, and `at` only the two down at a pixel, from how far
/// it is from the row's first: where they are no longer than the ones
/// across, the pixel takes the row's level without a log of its own.
pub(crate) struct Footprint {
    /// The squared length of the numerators across.
    across: f64,
    /// The level of `across`.
    across_lod: i32,
    /// The numerators down for S/W and T/W at the row's first pixel.
    down: [f64; 2],
    /// What a pixel to the right adds to each of `down`.
    step: [f64; 2],
}

impl Footprint {
    /// The footprint of a unit that takes no texels: every pixel's level
    /// is below every lodmin.
    const NONE: Footprint = Footprint {
        across: 0.0,
        across_lod: NO_FOOTPRINT,
        down: [0.0; 2],
        step: [0.0; 2],
    };

    /// The footprint of a row whose first pixel has `iters`, `itert` and
    /// `iterw`.
    pub(crate) fn new(q: &TmuParams, iters: i64, itert: i64, iterw: i64) -> Self {
        let (s, t, w) = (iters as f64, itert as f64, iterw as f64);
        let [dsdx, dtdx, dwdx] = [q.dsdx, q.dtdx, q.dwdx].map(|d| d as f64);
        let [dsdy, dtdy, dwdy] = [q.dsdy, q.dtdy, q.dwdy].map(|d| d as f64);
        let (a, b) = (w * dsdx - s * dwdx, w * dtdx - t * dwdx);
        let across = a * a + b * b;
        Self {
            across,
            across_lod: level(across),
            down: [w * dsdy - s * dwdy, w * dtdy - t * dwdy],
            step: [dwdx * dsdy - dsdx * dwdy, dwdx * dtdy - dtdx * dwdy],
        }
    }

    /// The level, less 2 log2(1/W), of the pixel `n` to the right of the
    /// row's first.
    #[inline(always)]
    fn at(&self, n: i32) -> i32 {
        let n = n as f64;
        let (a, b) = (self.down[0] + self.step[0] * n, self.down[1] + self.step[1] * n);
        let down = a * a + b * b;
        if down <= self.across { self.across_lod } else { level(down) }
    }
}

/// The level of a squared length of the footprint's numerators.
#[inline(always)]
fn level(squared: f64) -> i32 {
    if squared > 0.0 {
        // The values have 32 fraction bits, the products 64: a square's
        // log2 is 128 too high, half of it 64.
        tables().half_log2(squared) - (64 << 8)
    } else {
        NO_FOOTPRINT
    }
}

/// The footprint where s and t don't change: below every lodmin.
const NO_FOOTPRINT: i32 = -(1000 << 8);

/// A texture unit's colour for a pixel, combined with `cother`, the
/// colour of the unit before it (`TEXTURE_PIPELINE`). `foot` gives the
/// pixel's footprint (`Footprint::at`), called only where the level
/// takes it.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn texture(
    t: &TmuRaster,
    mode: u32,
    x: i32,
    dither4: Option<&[u8]>,
    cother: u32,
    lodbase: i32,
    foot: impl FnOnce() -> i32,
    iters: i64,
    itert: i64,
    iterw: i64,
    rl: Option<(i64, i32)>,
) -> u32 {
    let (mut s, mut tc, mut lod);
    if bit(mode, 0) {
        // (`rl`: the reciprocal and log of `iterw`, where the other unit
        // worked them out for the same W.)
        let (oow, log) = rl.unwrap_or_else(|| tables().reciplog(iterw));
        s = (oow.wrapping_mul(iters) >> 29) as i32;
        tc = (oow.wrapping_mul(itert) >> 29) as i32;
        // With lodmin at or above lodmax (one level, as Glide sets up a
        // texture without mipmaps) the clamps below make any level lodmax:
        // the footprint isn't worked out for it.
        lod = if t.lodmin < t.lodmax { foot() + 2 * log } else { t.lodmax };
    } else {
        s = (iters >> 14) as i32;
        tc = (itert >> 14) as i32;
        lod = lodbase;
    }
    if bit(mode, 3) && iterw < 0 {
        s = 0;
        tc = 0;
    }

    lod += t.lodbias;
    if bit(mode, 4)
        && let Some(d) = dither4
    {
        lod += (d[(x & 3) as usize] as i32) << 4;
    }
    if lod < t.lodmin {
        lod = t.lodmin;
    }
    if lod > t.lodmax {
        lod = t.lodmax;
    }
    // A level the texture hasn't (with the LOD split) takes the next.
    let ilod = t.level_read(lod >> 8);
    let texbase = t.lodoffset[ilod as usize];
    let smax = t.wmask >> ilod;
    let tmax = t.hmask >> ilod;
    let fetch = |s: i32, tc: i32| fetch_texel_in(t, mode, texbase, smax, s, tc);

    let point = (lod == t.lodmin && !bit(mode, 2)) || (lod != t.lodmin && !bit(mode, 1));
    let c_local = if !uses_local(mode) {
        // Nothing reads it: skip the lookups.
        0
    } else if point {
        s >>= ilod + 18;
        tc >>= ilod + 18;
        if bit(mode, 6) {
            s = s.clamp(0, smax);
        }
        if bit(mode, 7) {
            tc = tc.clamp(0, tmax);
        }
        fetch(s & smax, tc & tmax)
    } else {
        s >>= ilod + 10;
        tc >>= ilod + 10;
        s -= 0x80;
        tc -= 0x80;
        // A Voodoo Graphics filters with 4 bits of fraction, a Voodoo2
        // with 8.
        let sfrac = (s & t.bilinear_mask) as u32;
        let tfrac = (tc & t.bilinear_mask) as u32;
        s >>= 8;
        tc >>= 8;
        let (mut s1, mut t1) = (s + 1, tc + 1);
        if bit(mode, 6) {
            s = s.clamp(0, smax);
            s1 = s1.clamp(0, smax);
        }
        if bit(mode, 7) {
            tc = tc.clamp(0, tmax);
            t1 = t1.clamp(0, tmax);
        }
        let (s, s1, tc, t1) = (s & smax, s1 & smax, tc & tmax, t1 & tmax);
        bilinear(fetch(s, tc), fetch(s1, tc), fetch(s, t1), fetch(s1, t1), sfrac, tfrac)
    };
    texture_combine(t, mode, lod, cother, c_local)
}

/// The texture combine unit of textureMode `mode`: the unit's texel
/// `c_local` with `cother`, at level of detail `lod`.
#[inline(always)]
fn texture_combine(t: &TmuRaster, mode: u32, lod: i32, cother: u32, c_local: u32) -> u32 {
    let (mut tr, mut tg, mut tb) = if !bit(mode, 12) { (r_of(cother), g_of(cother), b_of(cother)) } else { (0, 0, 0) };
    let mut ta = if !bit(mode, 21) { a_of(cother) } else { 0 };
    if bit(mode, 13) {
        tr -= r_of(c_local);
        tg -= g_of(c_local);
        tb -= b_of(c_local);
    }
    if bit(mode, 22) {
        ta -= a_of(c_local);
    }
    let detail = || {
        if t.detailbias <= lod {
            0
        } else {
            (((t.detailbias - lod) << t.detailscale) >> 8).min(t.detailmax)
        }
    };
    let (mut br, mut bg, mut bb) = match (mode >> 14) & 7 {
        1 => (r_of(c_local), g_of(c_local), b_of(c_local)),
        2 => (a_of(cother), a_of(cother), a_of(cother)),
        3 => (a_of(c_local), a_of(c_local), a_of(c_local)),
        4 => {
            let d = detail();
            (d, d, d)
        }
        5 => (lod & 0xFF, lod & 0xFF, lod & 0xFF),
        _ => (0, 0, 0),
    };
    let mut ba = match (mode >> 23) & 7 {
        1 | 3 => a_of(c_local),
        2 => a_of(cother),
        4 => detail(),
        5 => lod & 0xFF,
        _ => 0,
    };
    // With trilinear on (bit 30), the reverse blend bits flip at odd
    // levels: a unit that holds the even levels then passes the other
    // unit's texel of the odd level through at a fraction of 0.
    let odd = bit(mode, 30) && (lod >> 8) & 1 != 0;
    if bit(mode, 17) == odd {
        br ^= 0xFF;
        bg ^= 0xFF;
        bb ^= 0xFF;
    }
    if bit(mode, 26) == odd {
        ba ^= 0xFF;
    }
    tr = (tr * (br + 1)) >> 8;
    tg = (tg * (bg + 1)) >> 8;
    tb = (tb * (bb + 1)) >> 8;
    ta = (ta * (ba + 1)) >> 8;
    match (mode >> 18) & 3 {
        1 => {
            tr += r_of(c_local);
            tg += g_of(c_local);
            tb += b_of(c_local);
        }
        2 => {
            tr += a_of(c_local);
            tg += a_of(c_local);
            tb += a_of(c_local);
        }
        _ => {}
    }
    if (mode >> 27) & 3 != 0 {
        ta += a_of(c_local);
    }
    let mut result = pack(clamp8(ta), clamp8(tr), clamp8(tg), clamp8(tb));
    if bit(mode, 20) {
        result ^= 0x00FF_FFFF;
    }
    if bit(mode, 29) {
        result ^= 0xFF00_0000;
    }
    result
}

/// The colour combine unit: c_other and c_local, chosen by fbzColorPath,
/// subtracted, blended, added and clamped. The ARGB result, or None if the
/// chroma key, alpha mask or alpha test rejects the pixel.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn color_combine(row: &Row, iterargb: u32, texel: u32, iterz: i32, iterw: i64, stats: &mut Stats) -> Option<(i32, i32, i32, i32)> {
    let st = row.st;
    let cp = row.m.cp;
    let mut c_other = match cp & 3 {
        0 => iterargb,
        1 => texel,
        2 => st.color1,
        _ => 0,
    };
    // The chroma key tests c_other before its alpha is chosen.
    if bit(row.m.fbz, 1) && st.chroma_rejects(c_other) {
        stats.chroma_fail += 1;
        return None;
    }
    let a_other = match (cp >> 2) & 3 {
        0 => a_of(iterargb),
        1 => a_of(texel),
        2 => a_of(st.color1),
        _ => 0,
    };
    c_other = (c_other & 0xFF_FFFF) | (a_other as u32) << 24;
    if bit(row.m.fbz, 13) && a_other & 1 == 0 {
        stats.afunc_fail += 1;
        return None;
    }
    if !row.alpha_test(a_other, stats) {
        return None;
    }

    let local = if !bit(cp, 7) { if !bit(cp, 4) { iterargb } else { st.color0 } } else if a_of(texel) & 0x80 == 0 {
        iterargb
    } else {
        st.color0
    };
    let a_local = match (cp >> 5) & 3 {
        0 => a_of(iterargb),
        1 => a_of(st.color0),
        2 => clamped_z(iterz, cp) & 0xFF,
        _ => clamped_w(iterw, cp) & 0xFF,
    };
    Some(combine(cp, c_other, (local & 0xFF_FFFF) | (a_local as u32) << 24, texel))
}

/// The arithmetic of the colour combine unit on c_other and c_local.
#[inline(always)]
fn combine(cp: u32, c_other: u32, c_local: u32, texel: u32) -> (i32, i32, i32, i32) {
    let (mut r, mut g, mut b) = if !bit(cp, 8) { (r_of(c_other), g_of(c_other), b_of(c_other)) } else { (0, 0, 0) };
    let mut a = if !bit(cp, 17) { a_of(c_other) } else { 0 };
    if bit(cp, 9) {
        r -= r_of(c_local);
        g -= g_of(c_local);
        b -= b_of(c_local);
    }
    if bit(cp, 18) {
        a -= a_of(c_local);
    }
    let (mut br, mut bg, mut bb) = match (cp >> 10) & 7 {
        1 => (r_of(c_local), g_of(c_local), b_of(c_local)),
        2 => (a_of(c_other), a_of(c_other), a_of(c_other)),
        3 => (a_of(c_local), a_of(c_local), a_of(c_local)),
        4 => (a_of(texel), a_of(texel), a_of(texel)),
        5 => (r_of(texel), g_of(texel), b_of(texel)),
        _ => (0, 0, 0),
    };
    let mut ba = match (cp >> 19) & 7 {
        1 | 3 => a_of(c_local),
        2 => a_of(c_other),
        4 => a_of(texel),
        _ => 0,
    };
    if !bit(cp, 13) {
        br ^= 0xFF;
        bg ^= 0xFF;
        bb ^= 0xFF;
    }
    if !bit(cp, 22) {
        ba ^= 0xFF;
    }
    r = (r * (br + 1)) >> 8;
    g = (g * (bg + 1)) >> 8;
    b = (b * (bb + 1)) >> 8;
    a = (a * (ba + 1)) >> 8;
    match (cp >> 14) & 3 {
        1 => {
            r += r_of(c_local);
            g += g_of(c_local);
            b += b_of(c_local);
        }
        2 => {
            r += a_of(c_local);
            g += a_of(c_local);
            b += a_of(c_local);
        }
        _ => {}
    }
    if (cp >> 23) & 3 != 0 {
        a += a_of(c_local);
    }
    let (mut r, mut g, mut b, mut a) = (clamp8(r), clamp8(g), clamp8(b), clamp8(a));
    if bit(cp, 16) {
        r ^= 0xFF;
        g ^= 0xFF;
        b ^= 0xFF;
    }
    if bit(cp, 25) {
        a ^= 0xFF;
    }
    (r, g, b, a)
}

impl Row<'_> {
    #[inline(always)]
    fn alpha_test(&self, alpha: i32, stats: &mut Stats) -> bool {
        let am = self.m.am;
        if !bit(am, 0) {
            return true;
        }
        let reference = (am >> 24) as i32;
        let pass = match (am >> 1) & 7 {
            0 => false,
            1 => alpha < reference,
            2 => alpha == reference,
            3 => alpha <= reference,
            4 => alpha > reference,
            5 => alpha != reference,
            6 => alpha >= reference,
            _ => true,
        };
        if !pass {
            stats.afunc_fail += 1;
        }
        pass
    }
}

/// Bits of the mode registers a `scanline` is compiled for (`Modes`): per
/// register (fbzMode, fbzColorPath, alphaMode, fogMode, and textureMode of
/// TMU 0 and 1), the bits fixed and their values. The compiler leaves out
/// the stages and choices those bits rule out, as MAME's rasterizer cache
/// does for the modes games use; any triangle whose registers have those
/// bits as fixed may be drawn with it (`variant`), the others by the
/// `Generic` one, which fixes none.
pub trait Spec {
    const FIXED: [(u32, u32); 6];
}

/// No bits fixed: every stage as the registers say.
pub struct Generic;

impl Spec for Generic {
    const FIXED: [(u32, u32); 6] = [(0, 0); 6];
}

/// The bits of fbzMode a variant fixes: those that choose the stages and
/// sources (stipple, depth from W and as floating point, the depth test
/// on, dithering and its kind, depth bias, the alpha planes, dither
/// subtraction, the depth source), not the depth function, writes,
/// clipping, chroma key or alpha mask, which stay as the triangle has
/// them. alphaMode's: all but the reference value of the alpha test.
const FBZ_FIXED: u32 = 1 << 2 | 1 << 3 | 1 << 4 | 1 << 8 | 1 << 11 | 1 << 12 | 1 << 16 | 1 << 18 | 1 << 19 | 1 << 20 | 1 << 21;
const AM_FIXED: u32 = 0x00FF_FFFF;
/// fbzColorPath's: all the raster reads, that is all but the subpixel
/// adjustment (26, applied at setup), the texture enable (27, which the
/// unit count stands for) and anti-aliasing (29).
const CP_FIXED: u32 = 0x13FF_FFFF;

/// A variant that fixes every bit that chooses a stage or a source:
/// fbzMode, alphaMode and fbzColorPath as `FBZ_FIXED`, `AM_FIXED` and
/// `CP_FIXED` say, and all of fogMode and the textureMode of the units
/// used.
const fn full(tmus: usize, [fbz, cp, am, fog, t0, t1]: [u32; 6]) -> [(u32, u32); 6] {
    [
        (FBZ_FIXED, fbz & FBZ_FIXED),
        (CP_FIXED, cp & CP_FIXED),
        (AM_FIXED, am & AM_FIXED),
        (u32::MAX, fog),
        (if tmus >= 1 { u32::MAX } else { 0 }, t0),
        (if tmus >= 2 { u32::MAX } else { 0 }, t1),
    ]
}

/// The bits of textureMode that choose the texture combine (12-29).
/// Trilinear (bit 30) also changes it, flipping the reverse blend bits at
/// odd levels, but isn't fixed: a variant reads it from the register.
const TC_FIXED: u32 = 0x3FFF_F000;

/// A variant that fixes only fbzColorPath (as `CP_FIXED` says) and the
/// texture combine of the units used, and leaves fbzMode, alphaMode,
/// fogMode and the texture filtering as the triangle has them. Those cost
/// a variant little against the generic code, the combines most of the
/// difference, so one of these covers the depth, blending and fog settings
/// a game draws a colour path with.
const fn combine_only(tmus: usize, [cp, t0, t1]: [u32; 3]) -> [(u32, u32); 6] {
    [
        (0, 0),
        (CP_FIXED, cp & CP_FIXED),
        (0, 0),
        (0, 0),
        (if tmus >= 1 { TC_FIXED } else { 0 }, t0 & TC_FIXED),
        (if tmus >= 2 { TC_FIXED } else { 0 }, t1 & TC_FIXED),
    ]
}

/// A selected software scanline pipeline.
pub(crate) type Scanline = fn(&RasterState, &TriParams, i32, i32, i32, &mut u32, &mut Stats);

/// The variants: textures used, and the registers' fixed bits, from
/// `full` or `combine_only`. The first that fits a triangle draws it
/// (`variant`).
macro_rules! variants {
    ($($name:ident: $tmus:literal, $kind:ident [$($reg:expr),*];)*) => {
        $(
            struct $name;
            impl Spec for $name {
                const FIXED: [(u32, u32); 6] = $kind($tmus, [$($reg),*]);
            }
        )*
        $(
            impl $name {
                const KEY: dispatch::Key = dispatch::Key::$kind($tmus, [$($reg),*]);
            }
        )*
        #[repr(usize)]
        enum VariantId {
            $($name),*
        }

        #[cfg(test)]
        const VARIANTS: &[(usize, [(u32, u32); 6])] = &[$(($tmus, $name::FIXED)),*];
        const SCANLINES: &[Scanline] = &[$(scanline::<$tmus, $name>),*];

        const VARIANT_COUNTS: usize = 0 $(| (1 << $tmus))*;
        const FIRST_COMBINE: usize = {
            let keys = [$($name::KEY),*];
            let mut i = 0;
            while i < keys.len() {
                if matches!(keys[i], dispatch::Key::Combine(..)) {
                    break;
                }
                i += 1;
            }
            i
        };

        #[inline(always)]
        fn variant_index(key: dispatch::Key) -> Option<usize> {
            match key {
                $($name::KEY => Some(VariantId::$name as usize),)*
                _ => None,
            }
        }

        /// Draw a scanline with variant `variant` (from `variant`), or the
        /// generic code for `texcount` units.
        #[allow(clippy::too_many_arguments)]
        pub fn scanline_as(variant: Option<usize>, texcount: usize, st: &RasterState, p: &TriParams, y: i32, startx: i32, stopx: i32, stipple: &mut u32, stats: &mut Stats) {
            pipeline(variant, texcount)(st, p, y, startx, stopx, stipple, stats);
        }

        /// Select once for all the scanlines of a triangle.
        pub(crate) fn pipeline(variant: Option<usize>, texcount: usize) -> Scanline {
            if let Some(&draw) = variant.and_then(|i| SCANLINES.get(i)) {
                return draw;
            }
            match texcount {
                0 => scanline::<0, Generic>,
                1 => scanline::<1, Generic>,
                _ => scanline::<2, Generic>,
            }
        }
    };
}

// V0-V3, V5 and V6 are the pipelines of Quake's 3dfx renderers (textures in
// TMU 0 alone and lightmapped ones in two units, blended or not, and the
// untextured ones), which other Glide games share. V8 and V9 fix the two
// states observed in a 60-batch Oni main-menu capture. C0 and C1 are 3dfx's
// OpenGL driver (`3DFXVGL.DLL`) with one texture, which it gives TMU 1
// while TMU 0 passes its colour on: the texture times the iterated colour,
// with the iterated alpha or the texture's times it. Oni draws its menu and
// its levels with these. V10-V15 and C2 are 3dfx's Direct3D driver for the
// Voodoo2, which also gives the texture to TMU 1 and has TMU 0 pass it on,
// modulated by the iterated colour. V10-V14 are its textured states in a
// saved Omikron scene, most drawn area first: the frame darkened by the
// colour, opaque, blended by alpha with fog, opaque with fog, and added.
// V15 darkens without a texture, and C2 covers the driver's other blends,
// fog and formats. C3 is Myth's Glide renderer on a Voodoo3: TMU 0's texel
// alone, which it draws its terrain, units and lighting with, opaque or
// blended, in its palettized, intensity and 16-bit formats. V16-V19 and C4
// are the built-in Windows' Direct3D HAL (`win32::ddraw::d3d::hal`), which
// gives the texture to TMU 0 and leaves TMU 1's texel unused (TMU 0's
// combine sets zero_other). V16 and V17 are its textured states with the
// most area in Omikron's first dialogue, with two alpha blends, and V18 and
// V19 the same blends untextured; C4 covers its other blends, fog modes,
// filtering and texel formats. V16-V22 have the dithering that the HAL sets
// for Direct3D on a Banshee or Voodoo3: the 2x2 matrix (bit 11) without
// the subtraction (bit 19). V27-V33 are V16-V22 with the 4x4 matrix and
// the subtraction, which it sets on a Voodoo Graphics or Voodoo2.
//
// V20-V22 and C5-C7 are Rage Rally on the same HAL with the texture's
// alpha: fbzColorPath 0x0C00_2405 (the texel times the iterated colour),
// 0x0C58_2405 (its alpha also times the iterated alpha) and 0x0C58_0004
// (the iterated colour with that alpha). V20 and V21 are its textured
// states with the most area in a race at Goldstone, fogged and opaque,
// with the alpha test off and on, and V22 the blended triangles it draws
// untextured; C5-C7 cover its other states with those colour paths.
// V23-V25 and C8 are Redguard's Glide renderer (`RGFX.EXE`): TMU 0's
// texel times the iterated colour, with depth from W. V23 and V24 are
// its textured states with the most area in the fight on the ship,
// fogged and not, V25 its untextured one, and C8 its other blends and
// its point-sampled textures.
//
// V26 and C9 are Hardcore 4x4 on the built-in GLIDE2X.DLL, on a Voodoo3
// or a Voodoo Graphics: TMU 0's texel with its alpha times the iterated
// colour (fbzColorPath 0x0C00_2425), depth from W. V26 is the state it
// draws every triangle of a race with, alpha-tested and blended, and C9
// its colour path with other blends, fog and texture formats.
//
// A triangle whose TMU 0 ignores TMU 1 draws with one unit (`units`), so
// V0, V1, V16, V17, V20, V21, V23, V24, V26-V28, V31, V32 and C3-C9 are
// one-unit variants: they take those triangles whatever TMU 1 holds, on a Voodoo
// Graphics, Voodoo2 or Voodoo3 as on a Banshee, which has one unit.
variants! {
    V0: 1, full[0x90110, 0x0D42_0009, 0x0004_0400, 0, 0x8C26_1A0F, 0];
    V1: 1, full[0x90110, 0x0D42_0009, 0x0000_6010, 0, 0x8C26_130F, 0];
    V2: 2, full[0x90110, 0x0D42_0009, 0x0004_0409, 0, 0x8844_2A0F, 0x8C26_1A0F];
    V3: 0, full[0x90110, 0x0542_610A, 0x0004_5110, 0, 0, 0];
    V5: 2, full[0x90110, 0x0D42_0009, 0x0000_6010, 0, 0x8844_230F, 0x8C26_130F];
    V6: 2, full[0x90110, 0x0C00_0005, 0x0004_0409, 0, 0x8844_2A0F, 0x8C26_1C0F];
    V8: 2, full[0x80100, 0x0048_2405, 0x0000_5110, 0xC0, 0x8000_0006, 0x8C26_1C0F];
    V9: 2, full[0x80100, 0x0142_2409, 0x0000_5110, 0xC0, 0x8000_0006, 0x8C26_1ACF];
    V10: 2, full[0x10910, 0x0000_2401, 0x0000_601E, 0, 0x0000_0507, 0x0824_1507];
    V11: 2, full[0x10910, 0x0000_2401, 0x0000_040E, 0, 0x0000_0507, 0x0824_1507];
    V12: 2, full[0x10910, 0x0000_2401, 0x0000_511E, 0x41, 0x0000_0507, 0x0824_1507];
    V13: 2, full[0x10910, 0x0000_2401, 0x0000_040E, 0x41, 0x0000_0507, 0x0824_1507];
    V14: 2, full[0x10910, 0x0000_2401, 0x0000_441E, 0, 0x0000_0507, 0x0824_1507];
    V15: 0, full[0x10900, 0, 0x0000_601E, 0, 0, 0];
    V16: 1, full[0x10910, 0x0000_2401, 0x0004_4410, 0, 0x0C26_1A0F, 0];
    V17: 1, full[0x10910, 0x0000_2401, 0x0004_6010, 0, 0x0C26_1A0F, 0];
    V18: 0, full[0x00900, 0, 0x0004_6010, 0, 0, 0];
    V19: 0, full[0x00900, 0, 0x0004_4410, 0, 0, 0];
    V20: 1, full[0x10910, 0x0C00_2405, 0x0004_0400, 0x19, 0x0C26_1B0F, 0];
    V21: 1, full[0x10910, 0x0C00_2405, 0x0004_0409, 0x19, 0x0C26_1B0F, 0];
    V22: 0, full[0x10910, 0, 0x0104_5119, 0, 0, 0];
    V23: 1, full[0x90118, 0x0D42_2429, 0x0004_0400, 0x01, 0x8C26_150F, 0];
    V24: 1, full[0x90118, 0x0D42_2429, 0x0004_0400, 0, 0x8C26_150F, 0];
    V25: 0, full[0x90118, 0x0542_610A, 0x0004_5110, 0, 0, 0];
    V26: 1, full[0x90118, 0x0C00_2425, 0x0004_511D, 0, 0x0C26_1BCF, 0];
    V27: 1, full[0x90110, 0x0000_2401, 0x0004_4410, 0, 0x0C26_1A0F, 0];
    V28: 1, full[0x90110, 0x0000_2401, 0x0004_6010, 0, 0x0C26_1A0F, 0];
    V29: 0, full[0x80100, 0, 0x0004_6010, 0, 0, 0];
    V30: 0, full[0x80100, 0, 0x0004_4410, 0, 0, 0];
    V31: 1, full[0x90110, 0x0C00_2405, 0x0004_0400, 0x19, 0x0C26_1B0F, 0];
    V32: 1, full[0x90110, 0x0C00_2405, 0x0004_0409, 0x19, 0x0C26_1B0F, 0];
    V33: 0, full[0x90110, 0, 0x0104_5119, 0, 0, 0];
    C0: 2, combine_only[0x0D42_2409, 0x8000_0006, 0x8C26_1A0F];
    C1: 2, combine_only[0x0C48_2405, 0x8000_0006, 0x8C26_1C0F];
    C2: 2, combine_only[0x0000_2401, 0x0000_0507, 0x0824_1507];
    C3: 1, combine_only[0x0C00_0035, 0x0C26_150F, 0];
    C4: 1, combine_only[0x0000_2401, 0x0C26_1A0F, 0];
    C5: 1, combine_only[0x0C00_2405, 0x0C26_1A0F, 0];
    C6: 1, combine_only[0x0C58_2405, 0x0C26_1A0F, 0];
    C7: 1, combine_only[0x0C58_0004, 0x0C26_1A0F, 0];
    C8: 1, combine_only[0x0D42_2429, 0x8C26_150F, 0];
    C9: 1, combine_only[0x0C00_2425, 0x0C26_1BCF, 0];
}

/// The texture units a triangle with `texcount` units and `st`'s registers
/// draws with. TMU 1's texel goes only to TMU 0, so where TMU 0 draws and
/// doesn't read it (its combine reads neither c_other nor a_other) or
/// sends its configuration instead, the triangle is a one-unit one: TMU
/// 1's mode then neither picks the variant nor costs its iterators, and
/// the picture is the same, since TMU 0 gets a c_other of 0 it doesn't
/// read.
pub fn units(st: &RasterState, texcount: usize) -> usize {
    let alone = st.tmu[0].as_ref().is_some_and(|t| {
        t.lodmin < 8 << 8 && (st.send_config.is_some() || !uses_other(t.mode))
    });
    if texcount >= 2 && alone { 1 } else { texcount }
}

/// The variant a triangle with `texcount` units and `st`'s registers can be
/// drawn with: one whose fixed bits the registers have.
pub fn variant(st: &RasterState, texcount: usize) -> Option<usize> {
    let tmus = texcount.min(2);
    if VARIANT_COUNTS & (1 << tmus) == 0 {
        return None;
    }
    let tex = |i: usize| {
        if i < tmus {
            st.tmu[i].as_ref().map_or(0, |t| t.mode)
        } else {
            0
        }
    };
    let regs = [
        st.fbz_mode,
        st.fbz_color_path,
        st.alpha_mode,
        st.fog_mode,
        tex(0),
        tex(1),
    ];
    dispatch::variant(regs, tmus)
}

/// The screen row scanline `y` draws into: flipped with the Y origin at
/// the bottom (fbzMode bit 17).
pub(crate) fn screen_y(st: &RasterState, y: i32, flip: bool) -> i32 {
    if flip { (st.yorigin as i32 - y) & st.ymask } else { y }
}

/// Draw pixels `startx..stopx` of scanline `y` of a triangle with `TMUS`
/// texture units (`raster_generic`).
pub fn scanline<const TMUS: usize, S: Spec>(st: &RasterState, p: &TriParams, y: i32, startx: i32, stopx: i32, stipple: &mut u32, stats: &mut Stats) {
    let (mut startx, mut stopx) = (startx, stopx);
    let scry = screen_y(st, y, bit(st.fbz_mode, 17));
    if bit(st.fbz_mode, 0) {
        // Clipping: a row outside takes the whole scanline.
        let (left, right, low, high) = st.clip();
        if scry < low || scry >= high {
            stats.pixels_in += stopx - startx;
            stats.clip_fail += stopx - startx;
            return;
        }
        if startx < left {
            stats.pixels_in += left - startx;
            startx = left;
        }
        // Pixels left of clipRight are drawn: Glide's clip window of
        // the whole screen sets it to the screen's width.
        if stopx > right {
            stats.pixels_in += stopx - right;
            stopx = right;
        }
    }
    // Rows off the buffer, and pixels left of it, have nowhere to go.
    if scry < 0 || startx < 0 && stopx <= 0 {
        return;
    }
    let startx = startx.max(0);
    let m = Modes::of::<S>(st);
    let row = Row::new(st, m, y, scry);

    let dx = startx - (p.ax >> 4) as i32;
    let dy = y - (p.ay >> 4) as i32;
    let at = |start: i32, ddy: i32, ddx: i32| start.wrapping_add(dy.wrapping_mul(ddy)).wrapping_add(dx.wrapping_mul(ddx));
    let at64 = |start: i64, ddy: i64, ddx: i64| {
        start.wrapping_add((dy as i64).wrapping_mul(ddy)).wrapping_add((dx as i64).wrapping_mul(ddx))
    };
    let mut iterr = at(p.startr, p.drdy, p.drdx);
    let mut iterg = at(p.startg, p.dgdy, p.dgdx);
    let mut iterb = at(p.startb, p.dbdy, p.dbdx);
    let mut itera = at(p.starta, p.dady, p.dadx);
    let mut iterz = at(p.startz, p.dzdy, p.dzdx);
    let mut iterw = at64(p.startw, p.dwdy, p.dwdx);
    let mut tex = [(0i64, 0i64, 0i64); 2];
    for (i, t) in tex.iter_mut().enumerate().take(TMUS) {
        let q = &p.tmu[i];
        *t = (at64(q.starts, q.dsdy, q.dsdx), at64(q.startt, q.dtdy, q.dtdx), at64(q.startw, q.dwdy, q.dwdx));
    }
    // A unit the triangle doesn't draw with (`units`) has none to work
    // out.
    let fp: [Footprint; 2] = std::array::from_fn(|i| {
        if i >= TMUS {
            return Footprint::NONE;
        }
        let (s, tc, w) = tex[i];
        Footprint::new(&p.tmu[i], s, tc, w)
    });
    // Both units iterating the same W (as Glide sets them up) divide by it
    // once.
    let (w0, w1) = (&p.tmu[0], &p.tmu[1]);
    let same_w = TMUS >= 2
        && (w0.startw, w0.dwdx, w0.dwdy) == (w1.startw, w1.dwdx, w1.dwdy)
        && st.tmu[0].as_ref().is_some_and(|t| bit(m.tex[0], 0) && t.lodmin < 8 << 8)
        && st.tmu[1].as_ref().is_some_and(|t| bit(m.tex[1], 0) && t.lodmin < 8 << 8)
        && st.send_config.is_none();
    // Both units iterating the same S/W, T/W and W (as Glide sets them up
    // for two textures over the same coordinates) have the same footprint.
    let stw = |q: &TmuParams| {
        (q.starts, q.startt, q.startw, q.dsdx, q.dtdx, q.dwdx, q.dsdy, q.dtdy, q.dwdy)
    };
    let same_stw = TMUS >= 2 && stw(w0) == stw(w1);

    for x in startx..stopx {
        if let Some(depthval) = row.begin(x, y, iterz, iterw, stipple, stats) {
            // TMU 1 first, whose output TMU 0 combines with.
            let mut texel = 0u32;
            let rl = same_w.then(|| tables().reciplog(tex[1].2));
            let n = x - startx;
            // TMU 1's footprint, where TMU 0's is the same.
            let mut shared = None;
            if TMUS >= 2
                && let Some(t) = &st.tmu[1]
                && t.lodmin < 8 << 8
            {
                let (s, tc, w) = tex[1];
                let foot = || {
                    let f = fp[1].at(n);
                    shared = same_stw.then_some(f);
                    f
                };
                let lodbase = p.tmu[1].lodbase;
                texel = texture(t, m.tex[1], x, row.dither4, texel, lodbase, foot, s, tc, w, rl);
            }
            if TMUS >= 1
                && let Some(t) = &st.tmu[0]
                && t.lodmin < 8 << 8
            {
                texel = match st.send_config {
                    Some(config) => config,
                    None => {
                        let (s, tc, w) = tex[0];
                        let foot = || shared.unwrap_or_else(|| fp[0].at(n));
                        let lodbase = p.tmu[0].lodbase;
                        texture(t, m.tex[0], x, row.dither4, texel, lodbase, foot, s, tc, w, rl)
                    }
                };
            }
            let iterargb = clamped_argb(iterr, iterg, iterb, itera, m.cp);
            if let Some(color) = color_combine(&row, iterargb, texel, iterz, iterw, stats) {
                row.finish(x, color, depthval, iterz, iterw, a_of(iterargb), stats);
            }
        }

        iterr = iterr.wrapping_add(p.drdx);
        iterg = iterg.wrapping_add(p.dgdx);
        iterb = iterb.wrapping_add(p.dbdx);
        itera = itera.wrapping_add(p.dadx);
        iterz = iterz.wrapping_add(p.dzdx);
        iterw = iterw.wrapping_add(p.dwdx);
        for (i, t) in tex.iter_mut().enumerate().take(TMUS) {
            let q = &p.tmu[i];
            *t = (t.0.wrapping_add(q.dsdx), t.1.wrapping_add(q.dtdx), t.2.wrapping_add(q.dwdx));
        }
    }
}

/// One pixel written through the frame buffer with the pixel pipeline
/// on (lfbMode bit 8): the frame buffer write's colour stands in for the
/// iterated colour and for c_other, as in DOSBox-X's `lfb_w`, which has no
/// texture in this path. `depth` is the write's depth (or zaColor's).
pub fn lfb_pixel(st: &RasterState, x: i32, y: i32, color: u32, depth: i32, stipple: &mut u32, stats: &mut Stats) {
    for (at, value) in lfb_pixel_out(st, x, y, color, depth, stipple, stats).into_iter().flatten() {
        if at < st.fb.len() {
            st.fb.set(at, value);
        }
    }
}

/// Whether a write through the pixel pipeline with `st` reads the
/// buffers: a depth test that compares with the auxiliary buffer, or
/// alpha blending. Without either, what it writes depends only on the
/// write and the registers (`lfb_pixel_out`).
pub fn lfb_reads_buffers(st: &RasterState) -> bool {
    let depth_test =
        bit(st.fbz_mode, 4) && !matches!((st.fbz_mode >> 5) & 7, 0 | 7) && st.aux.is_some();
    depth_test || bit(st.alpha_mode, 4)
}

/// What `lfb_pixel` writes, without writing it: the word offset and
/// value of the colour buffer's pixel and of the auxiliary buffer's,
/// each where it is written. Their offsets may be past the memory.
pub fn lfb_pixel_out(
    st: &RasterState,
    x: i32,
    y: i32,
    color: u32,
    depth: i32,
    stipple: &mut u32,
    stats: &mut Stats,
) -> [Option<(usize, u16)>; 2] {
    let scry = screen_y(st, y, bit(st.fbz_mode, 17));
    let (left, right, low, high) = st.clip();
    if bit(st.fbz_mode, 0) && (x < left || x >= right || scry < low || scry >= high) {
        stats.pixels_in += 1;
        stats.clip_fail += 1;
        return [None; 2];
    }
    if scry < 0 || x < 0 {
        return [None; 2];
    }
    let row = Row::new(st, Modes::of::<Generic>(st), y, scry);
    let iterw = (depth as i64) << (30 - 16);
    let iterz = depth << 12;
    let Some(depthval) = row.begin(x, y, iterz, iterw, stipple, stats) else { return [None; 2] };
    if !row.tests(color, a_of(color), stats) {
        return [None; 2];
    }
    let cp = st.fbz_color_path;
    // c_local: the write's colour (the "iterated" one) or color0.
    let local = if !bit(cp, 4) || bit(cp, 7) { color } else { st.color0 };
    let a_local = match (cp >> 5) & 3 {
        0 => a_of(color),
        1 => a_of(st.color0),
        2 => clamped_z(iterz, cp) & 0xFF,
        _ => clamped_w(iterw, cp) & 0xFF,
    };
    let rgba = combine(cp, color, (local & 0xFF_FFFF) | (a_local as u32) << 24, 0);
    let (color, aux) = row.output(x, rgba, depthval, iterz, iterw, a_of(st.za_color), stats);
    [color.map(|v| (row.color_word(x), v)), aux.zip(row.aux_word(x)).map(|(v, at)| (at, v))]
}

/// Fill pixels `startx..stopx` of row `y` for a fastfill: the colour
/// buffer with the dither pattern of color1, and the auxiliary buffer
/// with zaColor's depth (`raster_fastfill`).
pub fn fastfill_row(st: &RasterState, dither: &[u16; 16], y: i32, startx: i32, stopx: i32, stats: &mut Stats) {
    let scry = screen_y(st, y, bit(st.fbz_mode, 17));
    if scry < 0 {
        return;
    }
    let (startx, stopx) = (startx.max(0) as usize, stopx.max(0) as usize);
    let len = st.fb.len();
    if bit(st.fbz_mode, 9) {
        let pattern = &dither[(y as usize & 3) * 4..(y as usize & 3) * 4 + 4];
        let row = st.dest + st.stride.row(scry as usize);
        for x in startx..stopx {
            let at = row + st.stride.col(x);
            if at < len {
                st.fb.set(at, pattern[x & 3]);
            }
        }
        stats.pixels_out += (stopx - startx) as i32;
    }
    if bit(st.fbz_mode, 10)
        && let Some(aux) = st.aux
    {
        let color = st.za_color as u16;
        let row = aux + st.aux_stride.row(scry as usize);
        for x in startx..stopx {
            let at = row + st.aux_stride.col(x);
            if at < len {
                st.fb.set(at, color);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn iterated_colours_wrap_as_the_hardware_does() {
        // 255.5 stays 255; 256 is 255 too; -1 (FFF) is 0; 257 wraps to 1.
        assert_eq!(clamped_argb(0xFF << 12 | 0x800, 0, 0, 0, 0) >> 16 & 0xFF, 0xFF);
        assert_eq!(clamped_argb(0x100 << 12, 0, 0, 0, 0) >> 16 & 0xFF, 0xFF);
        assert_eq!(clamped_argb(-(1 << 12), 0, 0, 0, 0) >> 16 & 0xFF, 0);
        assert_eq!(clamped_argb(0x101 << 12, 0, 0, 0, 0) >> 16 & 0xFF, 1);
        assert_eq!(clamped_z(0x1_0000 << 12, 0), 0xFFFF);
        assert_eq!(clamped_z(0x1234 << 12, 0), 0x1234);
    }

    #[test]
    fn w_as_floating_point() {
        // W = 1.0 (1 << 32 in 16.32) has bits 32+ set: nearest.
        assert_eq!(wfloat(1 << 32), 0);
        // Small W is far away.
        assert_eq!(wfloat(0x8000), 0xFFFF);
        // 0.5: one leading zero.
        assert_eq!(wfloat(0x8000_0000), ((!0x8000_0000u32 >> 19) & 0xFFF) as i32 + 1);
    }

    #[test]
    fn combine_passes_c_other_through() {
        // Default fbzColorPath 0: c_other, times (0 ^ FF) + 1 = 256.
        assert_eq!(combine(0, 0x80_40_20_10, 0, 0), (0x40, 0x20, 0x10, 0x80));
        // Zero other, add c_local: c_local.
        assert_eq!(combine(1 << 8 | 1 << 17 | 1 << 14 | 1 << 23, 0xFFFF_FFFF, 0x0112_2334, 0), (0x12, 0x23, 0x34, 0x01));
    }

    /// Depth biases to test: what 3dfx's Direct3D driver wrote for the
    /// ZBIAS values measured (`bias_level` in the Voodoo HAL), and -1 and
    /// 100.
    pub(crate) const DEPTH_BIASES: [i16; 11] = [0, -1, -2, -4, -16, -32, -34, -64, -510, 4, 100];

    /// The depths by Z and by W of `biased_depth(0)`.
    pub(crate) const BIASED_GROUND: [i32; 2] = [0x8000, 0x800];

    /// Z, and W, of the middle of the step `steps` behind
    /// `BIASED_GROUND`. W's steps from 0.5 to 1 are 1/8192 each.
    pub(crate) fn biased_depth(steps: i32) -> [f32; 2] {
        let steps = steps as f32;
        [32768.5 + steps, 0.75 + (0.5 - steps) / 8192.0]
    }

    /// zaColor's low 16 bits, signed, are added to the depth that is
    /// compared and stored, by Z and by W: what is behind another is drawn
    /// with a bias of as many steps, and isn't from a step further.
    /// `a_depth_bias_is_added_to_the_compared_and_stored_depth` in
    /// `gl.rs` is OpenGL's.
    #[test]
    fn the_depth_bias_is_added_to_the_compared_and_stored_depth() {
        // LESSEQUAL, the color and depth writes, and the bias.
        let fbz_mode = (1 << 4) | (3 << 5) | (1 << 9) | (1 << 10) | (1 << 16);
        for (by_w, bias) in [false, true]
            .into_iter()
            .flat_map(|by_w| DEPTH_BIASES.map(|bias| (by_w, bias)))
        {
            for past in [0, 1] {
                let w = if by_w { 1 << 3 } else { 0 };
                let mut st = two_unit_state([fbz_mode | w, 0, 0, 0, 0, 0]);
                let depth = st.aux.unwrap();
                st.fb.set(depth, 0xFFFF);
                let draw = |st: &RasterState, steps: i32, r: i32, g: i32| {
                    let [z, w] = biased_depth(steps);
                    let p = TriParams {
                        startr: r << 12,
                        startg: g << 12,
                        startz: (z * 4096.0) as i32,
                        startw: (w as f64 * 4_294_967_296.0) as i64,
                        ..Default::default()
                    };
                    let (mut stipple, mut stats) = (0, Stats::default());
                    scanline_as(None, 0, st, &p, 0, 0, 1, &mut stipple, &mut stats);
                };
                draw(&st, 0, 0, 255);
                st.za_color = bias as u16 as u32;
                draw(&st, past - bias as i32, 255, 0);
                let what = format!("by_w={by_w}, bias={bias}, {past} past it");
                let expected = if past == 0 { 0xF800 } else { 0x07E0 };
                assert_eq!(st.fb.get(0), expected, "{what}");
                // Drawn or not, the pixel's depth is the first one's.
                let ground = BIASED_GROUND[by_w as usize];
                assert_eq!(st.fb.get(depth) as i32, ground, "{what}: the depth");
            }
        }
    }

    /// W from 0 to 1, from the 32 bits of its fraction.
    pub(crate) const fn w_fraction(bits: u32) -> f32 {
        bits as f32 / 4_294_967_296.0
    }

    /// A pixel whose fog comes from `biased_fog_table`, with the expected
    /// results worked out by hand from the diagram in 3dfx's Voodoo2 and
    /// Voodoo3 specifications (`Row::biased`).
    #[derive(Clone, Copy, Debug)]
    pub(crate) struct FogCase {
        /// W's fraction, in the middle of one of its 4.12 steps.
        pub w: u32,
        /// Whether fbzMode has the bias on, and zaColor's low 16 bits.
        pub on: bool,
        pub level: i16,
        /// What white fog over black gives, and as 5-6-5.
        pub color: u8,
        pub pixel: u16,
        /// The stored depth by Z, from 0x8000, and by W.
        pub depth: [u16; 2],
    }

    impl FogCase {
        const fn new(
            w: u32,
            on: bool,
            level: i16,
            (color, pixel): (u8, u16),
            depth: [u16; 2],
        ) -> Self {
            Self {
                w,
                on,
                level,
                color,
                pixel,
                depth,
            }
        }

        /// Z and W. The table's blend is 0 wherever a biased Z would look
        /// it up, and no case has that colour.
        pub fn zw(&self) -> [f32; 2] {
            [32768.5, w_fraction(self.w)]
        }

        /// ALWAYS, the colour and depth writes, and the bias if it's on.
        pub fn fbz_mode(&self, by_w: bool) -> u32 {
            let bias = (self.on as u32) << 16;
            (1 << 4) | (7 << 5) | (1 << 9) | (1 << 10) | (by_w as u32) << 3 | bias
        }

        /// The level, with bits above it that don't count.
        pub fn za_color(&self) -> u32 {
            0x5A00_0000 | self.level as u16 as u32
        }
    }

    /// No bias, nearer by 32 and 510 steps within entry 3, farther by 4
    /// from entry 4 into 5, the bias off, and sums of -1 and 0x10000,
    /// which are one past the limits.
    pub(crate) const FOG_CASES: [FogCase; 7] = [
        FogCase::new(0x8004_0000, true, 0, (160, 0xA514), [0x8000, 0x1000]),
        FogCase::new(0x8004_0000, true, -32, (158, 0x9CF3), [0x7FE0, 0x0FE0]),
        FogCase::new(0x8004_0000, true, -510, (130, 0x8410), [0x7E02, 0x0E02]),
        FogCase::new(0x7012_0000, true, 4, (220, 0xDEFB), [0x8004, 0x1400]),
        FogCase::new(0x8004_0000, false, -510, (160, 0xA514), [0x8000, 0x1000]),
        FogCase::new(0x8004_0000, true, -4097, (20, 0x10A2), [0x6FFF, 0]),
        FogCase::new(0x0008_0040, true, 12288, (91, 0x5ACB), [0xB000, 0xFFFF]),
    ];

    /// The fog table of `FOG_CASES`: its blends and deltas. Entry 0's
    /// delta doesn't change the clamped 0, but changes the colour if a
    /// lookup below 0 gets that entry.
    pub(crate) fn biased_fog_table() -> ([u8; 64], [u8; 64]) {
        let (mut blends, mut deltas) = ([0; 64], [0; 64]);
        for (entry, blend, delta) in [
            (0, 20, 128),
            (3, 100, 240),
            (4, 160, 0),
            (5, 220, 0),
            (52, 200, 0),
            (63, 60, 128),
        ] {
            (blends[entry], deltas[entry]) = (blend, delta);
        }
        (blends, deltas)
    }

    /// Whether depth is by W, Z and W, a bias that takes the sum past an
    /// end of the depth buffer's range, and that end.
    pub(crate) const CLAMPED_DEPTHS: [(bool, [f32; 2], i16, u16); 4] = [
        (false, [16.5, 0.0], -0x20, 0),
        (false, [65520.5, 0.0], 0x20, 0xFFFF),
        (true, [0.0, w_fraction(0xFF84_0000)], -0x20, 0),
        (true, [0.0, w_fraction(0x0008_0040)], 0x3010, 0xFFFF),
    ];

    /// The first pixel and its depth, after drawing it with Z and W `zw`
    /// and a colour with only red.
    fn draw_pixel(st: &RasterState, [z, w]: [f32; 2], red: i32) -> (u16, u16) {
        let p = TriParams {
            startr: red << 12,
            startz: (z * 4096.0) as i32,
            startw: (w as f64 * 4_294_967_296.0) as i64,
            ..Default::default()
        };
        let (mut stipple, mut stats) = (0, Stats::default());
        scanline_as(None, 0, st, &p, 0, 0, 1, &mut stipple, &mut stats);
        (st.fb.get(0), st.fb.get(st.aux.unwrap()))
    }

    /// The W that looks up the fog table has the depth bias, with the
    /// depth by Z and by W. `table_fog_looks_up_the_biased_w` in `gl.rs`
    /// is OpenGL's.
    #[test]
    fn table_fog_looks_up_the_biased_w() {
        // Each case's 5-6-5 pixel is its grey `color`, which `gl.rs`
        // checks.
        for case in FOG_CASES {
            let c = u16::from(case.color);
            let pixel = ((c >> 3) << 11) | ((c >> 2) << 5) | (c >> 3);
            assert_eq!(case.pixel, pixel, "{case:X?}");
        }
        let mut wrong = Vec::new();
        for by_w in [false, true] {
            for case in FOG_CASES {
                let mut st = two_unit_state([case.fbz_mode(by_w), 0, 0, 1, 0, 0]);
                (st.fogblend, st.fogdelta) = biased_fog_table();
                st.fog_color = 0xFF_FFFF;
                st.za_color = case.za_color();
                let drawn = draw_pixel(&st, case.zw(), 0);
                if drawn != (case.pixel, case.depth[by_w as usize]) {
                    wrong.push(format!("by_w={by_w}: {drawn:X?}, {case:X?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
    }

    /// The biased depth is clamped at both ends, by Z and by W, and the
    /// clamped one is stored and compared: with ALWAYS over the other
    /// end, and with EQUAL over the same one.
    /// `the_biased_depth_is_clamped_at_both_ends` in `gl.rs` is OpenGL's.
    #[test]
    fn the_biased_depth_is_clamped_at_both_ends() {
        let mut wrong = Vec::new();
        for (by_w, zw, level, end) in CLAMPED_DEPTHS {
            for (func, old) in [(7, !end), (2, end)] {
                let fbz_mode = (1 << 4) | (func << 5) | (1 << 9) | (1 << 10) | (1 << 16);
                let mut st = two_unit_state([fbz_mode | (by_w as u32) << 3, 0, 0, 0, 0, 0]);
                st.fb.set(st.aux.unwrap(), old);
                st.za_color = level as u16 as u32;
                let drawn = draw_pixel(&st, zw, 255);
                if drawn != (0xF800, end) {
                    let what = format!("by_w={by_w}, level={level}, function {func}");
                    wrong.push(format!("{what}: {drawn:X?}, the end is {end:X}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
    }

    /// The full variants that fix table fog and the bias draw as the
    /// generic code. Both give the same colours with a biased W as with
    /// the W that has the same lookup without a bias, and others without
    /// either.
    #[test]
    fn specialised_pipelines_bias_the_w_of_table_fog() {
        let mut wrong = Vec::new();
        for (id, tmus) in [
            (VariantId::V12, 2),
            (VariantId::V13, 2),
            (VariantId::V23, 1),
        ] {
            let index = id as usize;
            let state = VARIANTS[index].1.map(|(_, value)| value);
            // ALWAYS, with the colour and depth writes.
            let regs = dynamic(state).next().unwrap();
            let draw = |pipeline: Option<usize>, w: u32, level: i16| {
                let mut st = two_unit_state(regs);
                (st.fogblend, st.fogdelta) = biased_fog_table();
                st.fog_color = 0xFF_FFFF;
                st.za_color = level as u16 as u32;
                assert_eq!(variant(&st, tmus), Some(index), "{regs:08X?}");
                let p = TriParams {
                    startw: w as i64,
                    dwdx: 0,
                    dwdy: 0,
                    ..moving_parameters()
                };
                let (mut stipple, mut stats) = (0x1234_5678, Stats::default());
                for y in 0..48 {
                    scanline_as(pipeline, tmus, &st, &p, y, 0, 320, &mut stipple, &mut stats);
                }
                (st, stipple, stats)
            };
            let same_colors = |a: &RasterState, b: &RasterState| {
                (0..a.aux.unwrap()).all(|i| a.fb.get(i) == b.fb.get(i))
            };
            let biased = [Some(index), None].map(|pipeline| {
                let (st, stipple, stats) = draw(pipeline, 0x8004_0000, -510);
                // 0xE02, the biased W's lookup, and 0x1000, its own.
                let (same, _, _) = draw(pipeline, 0x8FF4_0000, 0);
                if !same_colors(&st, &same) {
                    wrong.push(format!("{index}, {pipeline:?}: not the biased W's colours"));
                }
                let (other, _, _) = draw(pipeline, 0x8004_0000, 0);
                if same_colors(&st, &other) {
                    wrong.push(format!("{index}, {pipeline:?}: the unbiased W's colours"));
                }
                assert!(stats.pixels_out > 0, "{regs:08X?} writes nothing");
                (st, stipple, stats)
            });
            let [(selected, a, sa), (generic, b, sb)] = &biased;
            if (a, sa) != (b, sb) || first_difference(selected, generic).is_some() {
                wrong.push(format!("{index}: it isn't drawn as by the generic code"));
            }
        }
        assert!(wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
    }

    /// Two units with bilinear 256x256 textures of 16-bit texels, a
    /// 1024-pixel-wide colour buffer with a depth buffer after it, and
    /// fbzMode, fbzColorPath, alphaMode, fogMode and the units' modes from
    /// `regs`.
    pub(crate) fn two_unit_state(regs: [u32; 6]) -> RasterState {
        let lookup: Arc<[u32]> = (0..0x10000u32).map(|i| i.wrapping_mul(0x9E37_79B9)).collect();
        let tmu = |mode: u32| {
            let ram = Vram::new(1 << 20);
            for i in 0..ram.len() {
                ram.set(i, (i as u16).wrapping_mul(40503));
            }
            TmuRaster {
                ram,
                mask: (1 << 20) - 1,
                mode,
                unfiltered: false,
                lodmin: 0,
                lodmax: 8 << 8,
                lodbias: 0,
                lodmask: 0x1FF,
                lodoffset: [
                    0, 0x20000, 0x28000, 0x2A000, 0x2A800, 0x2AA00, 0x2AA80, 0x2AAA0, 0x2AAA8,
                ],
                detailmax: 0,
                detailbias: 0,
                detailscale: 0,
                wmask: 255,
                hmask: 255,
                lookup: lookup.clone(),
                bilinear_mask: 0xFF,
            }
        };
        let fb = Vram::new(4 << 20);
        for i in 0..fb.len() {
            fb.set(i, (i as u16).wrapping_mul(25173));
        }
        RasterState {
            fb,
            fbz_mode: regs[0],
            fbz_color_path: regs[1],
            alpha_mode: regs[2],
            fog_mode: regs[3],
            za_color: 0,
            chroma_key: 0,
            color0: 0x8040_2010,
            color1: 0x1020_4080,
            fog_color: 0x0030_3030,
            clip_left_right: 640,
            clip_low_y_high_y: 480,
            clip_mask: 0xFFF,
            chroma_range: 0,
            fogdelta_mask: 0xFC,
            yorigin: 479,
            ymask: 0x3FF,
            rowpixels: 1024,
            stride: Stride::linear(1024),
            aux_stride: Stride::linear(1024),
            dest: 0,
            aux: Some(1 << 20),
            fogblend: std::array::from_fn(|i| (i * 4) as u8),
            fogdelta: [4; 64],
            send_config: None,
            stipple: 0,
            tmu: [Some(tmu(regs[4])), Some(tmu(regs[5]))],
        }
    }

    /// A triangle's parameters with every iterator moving, so that depth,
    /// fog, the texture's level of detail and the colours change along a
    /// scanline and down the rows. W starts at 0.5 and stays below 1.0 in
    /// `draw_rows`: from 1.0 up, the depth and fog taken from W
    /// (`wfloat`) are 0 at every pixel.
    pub(crate) fn moving_parameters() -> TriParams {
        let tp = TmuParams {
            starts: 10 << 32,
            startt: 20 << 32,
            startw: 1 << 32,
            dsdx: 3 << 28,
            dtdx: 1 << 27,
            dwdx: 1 << 20,
            dsdy: 1 << 27,
            dtdy: 3 << 28,
            dwdy: 1 << 20,
            lodbase: 0,
        };
        TriParams {
            startr: 100 << 12,
            startg: 50 << 12,
            startb: 20 << 12,
            starta: 200 << 12,
            startz: 0x4000 << 12,
            startw: 1 << 31,
            drdx: 1 << 10,
            dgdx: 1 << 9,
            dbdx: 1 << 8,
            dadx: -(1 << 10),
            dzdx: 1 << 14,
            dwdx: 1 << 20,
            drdy: 1 << 9,
            dzdy: -(1 << 13),
            dwdy: 1 << 20,
            tmu: [tp, tp],
            ..Default::default()
        }
    }

    /// 48 rows of `st` with `moving_parameters`, drawn with variant
    /// `index` (None: the generic code) for `tmus` units: the stipple
    /// and counters after them.
    pub(crate) fn draw_rows(st: &RasterState, tmus: usize, index: Option<usize>) -> (u32, Stats) {
        let p = moving_parameters();
        let (mut stipple, mut stats) = (0x1234_5678, Stats::default());
        for y in 0..48 {
            scanline_as(index, tmus, st, &p, y, 0, 320, &mut stipple, &mut stats);
        }
        (stipple, stats)
    }

    /// The first word two states' colour and depth buffers differ in.
    pub(crate) fn first_difference(a: &RasterState, b: &RasterState) -> Option<usize> {
        (0..a.fb.len()).find(|&i| a.fb.get(i) != b.fb.get(i))
    }

    /// Draw `regs` with variant `index` and with the generic code, and
    /// require the same memory, counters and stipple.
    pub(crate) fn same_as_generic(regs: [u32; 6], tmus: usize, index: usize) {
        let selected = two_unit_state(regs);
        let generic = two_unit_state(regs);
        let expected = draw_rows(&generic, tmus, None);
        assert!(expected.1.pixels_out > 0, "{regs:08X?} writes nothing");
        assert_eq!(
            draw_rows(&selected, tmus, Some(index)),
            expected,
            "{regs:08X?}"
        );
        let differ = first_difference(&selected, &generic);
        assert_eq!(differ, None, "{regs:08X?} drawn with variant {index}");
    }

    /// `regs` with the bits of fbzMode a variant leaves to the triangle
    /// replaced: the depth function (always, less, greater or equal, less
    /// or equal), the colour and depth writes, clipping and the Y origin;
    /// and with alphaMode's reference value set.
    pub(crate) fn dynamic(regs: [u32; 6]) -> impl Iterator<Item = [u32; 6]> {
        [
            (7 << 5 | 3 << 9, 0),
            (1 << 5 | 3 << 9, 64),
            (6 << 5 | 1 << 9 | 1, 128),
            (3 << 5 | 3 << 9 | 1 << 17, 255),
        ]
        .into_iter()
        .map(move |(fbz, reference)| {
            let mut r = regs;
            r[0] = r[0] & !(7 << 5 | 3 << 9 | 1 | 1 << 17) | fbz;
            r[2] = r[2] & AM_FIXED | reference << 24;
            r
        })
    }

    /// The level a pixel in perspective reads follows the texels it
    /// covers: Glide 2.4 says that "an LOD of n is calculated when a pixel
    /// covers approximately 2^2n texels". A floor whose W falls from 1 to
    /// 0.6 down the screen, point sampled from a 256 by 256 texture whose
    /// level n holds the value n, drawn near the texture's origin and 8000
    /// texels from it, where a pixel covers as many texels.
    #[test]
    fn levels_follow_the_texels_a_pixel_covers() {
        let mut t = two_unit_state([0; 6]).tmu[0].take().unwrap();
        t.lookup = (0..0x10000u32).collect();
        for level in 0..9 {
            let start = t.lodoffset[level] as usize / 2;
            for i in start..start + ((256 >> level) * (256 >> level)).max(4) {
                t.ram.set(i, level as u16);
            }
        }
        // In perspective, 5-6-5, and the combine passes the texel on.
        let mode = 1 | (10 << 8) | (1 << 12) | (1 << 18) | (1 << 21) | (1 << 27);
        let one = 4_294_967_296.0;
        let fixed = |v: f64| (v * one) as i64;
        let dwdy = -0.002;
        for shift in [0.0, 8000.0] {
            // s = (S/W) / W, 4 texels a pixel across and t 4 down where W
            // is 1, both `shift` at pixel (0, 0).
            let (dsdx, dsdy, dtdy) = (fixed(4.0), fixed(shift * dwdy), fixed(4.0 + shift * dwdy));
            let q = TmuParams {
                starts: fixed(shift),
                startt: fixed(shift),
                startw: fixed(1.0),
                dsdx,
                dtdx: 0,
                dwdx: 0,
                dsdy,
                dtdy,
                dwdy: fixed(dwdy),
                lodbase: super::super::texture::lodbase([dsdx, 0, dsdy, dtdy]),
            };
            for y in (0..200i64).step_by(10) {
                // The row's footprint from its pixel at x = 0, as the
                // scanline works it out.
                let first = |start: i64, ddy: i64| start + y * ddy;
                let (s0, t0) = (first(q.starts, q.dsdy), first(q.startt, q.dtdy));
                let fp = Footprint::new(&q, s0, t0, first(q.startw, q.dwdy));
                for x in (0..40i64).step_by(10) {
                    let at = |start: i64, ddx: i64, ddy: i64| start + x * ddx + y * ddy;
                    let s = at(q.starts, q.dsdx, q.dsdy);
                    let tc = at(q.startt, q.dtdx, q.dtdy);
                    let w = at(q.startw, q.dwdx, q.dwdy);
                    let n = || fp.at(x as i32);
                    let level = texture(&t, mode, 0, None, 0, q.lodbase, n, s, tc, w, None) & 0xFF;
                    // The texels the pixel covers: the area its image has
                    // in the texture, from the derivatives of s and t: t
                    // doesn't change across, so d(s)/dy doesn't count.
                    let (tc, w) = (tc as f64 / one, w as f64 / one);
                    let dsdx = 4.0 / w;
                    let dtdy = ((4.0 + shift * dwdy) * w - tc * dwdy) / (w * w);
                    let n = (dsdx * dtdy).abs().log2() / 2.0;
                    // The card takes the level below the one it works out,
                    // from the longer side of a footprint a little longer
                    // than wide.
                    assert!(
                        level as f64 > n - 1.0 && level as f64 <= n + 0.5,
                        "{shift} texels away, pixel ({x}, {y}): level {level}, 2^{:.2} texels",
                        2.0 * n
                    );
                }
            }
        }
    }

    /// A row's footprint `n` pixels on is the one worked out at that
    /// pixel, with every gradient in use, across a row as wide as the
    /// screen and thousands of texels from the texture's origin.
    #[test]
    fn a_rows_footprint_is_each_pixels() {
        let fixed = |v: f64| (v * 4_294_967_296.0) as i64;
        let q = TmuParams {
            starts: fixed(3000.0),
            startt: fixed(-1700.0),
            startw: fixed(0.9),
            dsdx: fixed(1.3),
            dtdx: fixed(-0.4),
            dwdx: fixed(-0.0003),
            dsdy: fixed(0.2),
            dtdy: fixed(2.1),
            dwdy: fixed(-0.0011),
            lodbase: 0,
        };
        let row = Footprint::new(&q, q.starts, q.startt, q.startw);
        for n in [0i64, 1, 7, 100, 639, 2047] {
            let at = |start: i64, d: i64| start + n * d;
            let (s, tc, w) = (at(q.starts, q.dsdx), at(q.startt, q.dtdx), at(q.startw, q.dwdx));
            let pixel = Footprint::new(&q, s, tc, w);
            assert_eq!(row.at(n as i32), pixel.at(0), "pixel {n}");
        }
    }

    /// Time the software rasterizer drawing a floor in perspective with
    /// both units bilinear from mipmaps, as Unreal draws its floors: W
    /// from 1 to 0.28 down 640 by 480 pixels, S and T 3000 texels from 0,
    /// 20 times a round. `cargo test --release --lib -- --ignored
    /// benchmark_perspective_texturing --nocapture`.
    #[test]
    #[ignore = "a benchmark"]
    fn benchmark_perspective_texturing() {
        let mode = 1 | 2 | 4 | (10 << 8) | (1 << 12) | (1 << 18) | (1 << 21) | (1 << 27);
        let st = two_unit_state([1 << 9, 1 | (1 << 27), 0, 0, mode, mode]);
        let dwdy = -6_442_450i64;
        let tp = TmuParams {
            starts: 3000 << 32,
            startt: 3000 << 32,
            startw: 1 << 32,
            dsdx: 4 << 32,
            dtdx: 0,
            dwdx: 0,
            dsdy: 3000 * dwdy,
            dtdy: (4 << 32) + 3000 * dwdy,
            dwdy,
            // What `Tmu::prepare` gives, log2 of 4.53 texels.
            lodbase: 558,
        };
        let p = TriParams { tmu: [tp, tp], ..Default::default() };
        let (mut stipple, mut stats) = (0, Stats::default());
        let mut ms = Vec::new();
        for _ in 0..8 {
            let start = std::time::Instant::now();
            for _ in 0..20 {
                for y in 0..480 {
                    scanline::<2, Generic>(&st, &p, y, 0, 640, &mut stipple, &mut stats);
                }
            }
            ms.push(start.elapsed().as_secs_f64() * 1000.0 / 20.0);
        }
        ms.sort_by(f64::total_cmp);
        println!("perspective texturing: median {:.2} ms a frame {ms:.2?}", ms[4]);
        assert!(stats.pixels_out > 0);
    }

    #[test]
    fn texture_combines_without_local_ignore_the_texel() {
        let t = TmuRaster {
            ram: Vram::new(2),
            mask: 1,
            mode: 0,
            unfiltered: false,
            lodmin: 0,
            lodmax: 8 << 8,
            lodbias: 0,
            lodmask: 0x1FF,
            lodoffset: [0; 9],
            detailmax: 0xFF,
            detailbias: 0x400,
            detailscale: 2,
            wmask: 255,
            hmask: 255,
            lookup: Arc::new([0; 256]),
            bilinear_mask: 0xFF,
        };
        let (lod, cother) = (0x123, 0x9A3C_E571);
        for tc in 0..1u32 << 18 {
            let mode = tc << 12;
            if uses_local(mode) {
                continue;
            }
            let a = texture_combine(&t, mode, lod, cother, 0);
            for c_local in [0xFFFF_FFFF, 0x8040_C020] {
                let b = texture_combine(&t, mode, lod, cother, c_local);
                assert_eq!(a, b, "textureMode {mode:08X} reads c_local");
            }
        }
    }

    #[test]
    fn trilinear_flips_the_lod_fraction_blend_at_odd_levels() {
        let t = TmuRaster {
            ram: Vram::new(2),
            mask: 1,
            mode: 0,
            unfiltered: false,
            lodmin: 0,
            lodmax: 8 << 8,
            lodbias: 0,
            lodmask: 0x155,
            lodoffset: [0; 9],
            detailmax: 0xFF,
            detailbias: 0,
            detailscale: 0,
            wmask: 255,
            hmask: 255,
            lookup: Arc::new([0; 256]),
            bilinear_mask: 0xFF,
        };
        // Glide's grTexCombine(BLEND, LOD_FRACTION) for colour and alpha:
        // (other - local) * fraction + local, reverse blend set.
        let blend = 1 << 13 | 5 << 14 | 1 << 17 | 1 << 18 | 1 << 22 | 5 << 23 | 1 << 26 | 1 << 27;
        let trilinear = blend | 1 << 30;
        let (other, local) = (0xFF11_2233, 0x8044_5566);
        // A fraction of 0 takes the unit's own texel (less the 1/256 of
        // the difference that the blend's factor + 1 adds)...
        let own = texture_combine(&t, blend, 0x100, other, local);
        assert!((0..32).step_by(8).all(|s| ((own >> s) as u8).abs_diff((local >> s) as u8) <= 1));
        assert_eq!(texture_combine(&t, trilinear, 0x200, other, local), own);
        // ...but at an odd level with trilinear on, the other unit's.
        assert_eq!(texture_combine(&t, trilinear, 0x100, other, local), other);
        assert_eq!(texture_combine(&t, trilinear, 0x300, other, local), other);
        // Halfway from level 1 to 2: the two texels about equally.
        let half = texture_combine(&t, trilinear, 0x180, other, local);
        assert_eq!(half, 0xBF2A_3B4C);
    }

    #[test]
    fn a_texels_span_is_the_levels_its_lod_range_reads() {
        // A 5-6-5 texture of 256x256 levels, laid out as `Tmu` lays them
        // out from texBaseAddr, the levels `lodmask` hasn't taking no
        // room.
        let unit = |lodmin: i32, lodmax: i32, lodmask: u32, base: u32| {
            let mut lodoffset = [base; 9];
            for level in 1..9 {
                let texels = (256u32 >> (level - 1))
                    .pow(2)
                    .max(if level >= 4 { 4 } else { 0 });
                let had = (lodmask >> (level - 1)) & 1;
                lodoffset[level] = lodoffset[level - 1] + had * 2 * texels;
            }
            let t = TmuRaster {
                ram: Vram::new(2),
                mask: 0xFF_FFFF,
                mode: 10 << 8,
                unfiltered: false,
                lodmin: lodmin << 8,
                lodmax: lodmax << 8,
                lodbias: 0,
                lodmask,
                lodoffset,
                detailmax: 0,
                detailbias: 0,
                detailscale: 0,
                wmask: 255,
                hmask: 255,
                lookup: Arc::new([0; 256]),
                bilinear_mask: 0xFF,
            };
            (t.texel_span(), lodoffset.map(u64::from))
        };
        let level = |n: u32| 2 * (256u64 >> n).pow(2);
        // Levels 2 to 5: not the ones below, nor level 6 past them.
        let (span, at) = unit(2, 5, 0x1FF, 0x10_0000);
        assert_eq!(span, (at[2], at[5] + level(5)));
        // With lodmin above lodmax, lodmax alone.
        let (span, at) = unit(6, 3, 0x1FF, 0x10_0000);
        assert_eq!(span, (at[3], at[3] + level(3)));
        // Only the odd levels (the LOD split): 2 reads 3, and 5 is the
        // last read.
        let (span, at) = unit(2, 5, 0xAA, 0x10_0000);
        assert_eq!(span, (at[3], at[5] + level(5)));
        // Levels that run past the end of the memory wrap around.
        let (span, _) = unit(0, 8, 0x1FF, 0xFF_0000);
        assert_eq!(span, (0, 0x100_0000));
    }

    #[test]
    fn combine_only_variants_draw_as_the_generic_code() {
        // The states Oni draws with through 3dfx's OpenGL driver, which
        // differ in fbzMode, alphaMode and the texture formats as well.
        let states = [
            [0x0008_43E1, 0x0C48_2405, 0x0000_5110, 0xC0, 0x8000_0006, 0x8C26_1C0F],
            [0x0008_43E1, 0x0D42_2409, 0x0000_5110, 0xC0, 0x8000_0006, 0x8C26_1ACF],
            [0x0009_4771, 0x0D42_2409, 0x0000_5110, 0xC0, 0x8000_0006, 0x8C26_1A0F],
            [0x0009_4371, 0x0C48_2405, 0x0000_4110, 0xC0, 0x8000_0006, 0x8C26_1CCF],
            [0x0009_4771, 0x0D42_2409, 0x0000_0410, 0xC0, 0x8000_0006, 0x8C26_1A0F],
            [0x0009_4771, 0x0C48_2405, 0x0000_1410, 0xC0, 0x8000_0006, 0x8C26_1C0F],
            // And two with the colour path bits the raster doesn't read
            // changed: no subpixel adjustment, and anti-aliasing on.
            [0x0009_4771, 0x0942_2409, 0x0000_5110, 0xC0, 0x8000_0006, 0x8C26_1A0F],
            [0x0008_43E1, 0x2C48_2405, 0x0000_5110, 0xC0, 0x8000_0006, 0x8C26_1C0F],
        ];
        let tp = TmuParams {
            starts: 10 << 32,
            startt: 20 << 32,
            startw: 1 << 32,
            dsdx: 3 << 28,
            dtdx: 1 << 27,
            dwdx: 1 << 20,
            dsdy: 1 << 27,
            dtdy: 3 << 28,
            dwdy: 1 << 20,
            lodbase: 0,
        };
        let p = TriParams {
            startr: 100 << 12,
            startg: 50 << 12,
            startb: 20 << 12,
            starta: 200 << 12,
            startz: 0x4000 << 12,
            startw: 1 << 32,
            drdx: 1 << 10,
            dgdx: 1 << 9,
            dbdx: 1 << 8,
            dadx: -(1 << 10),
            dzdx: 1 << 14,
            dwdx: 1 << 20,
            drdy: 1 << 9,
            dzdy: -(1 << 13),
            dwdy: 1 << 20,
            tmu: [tp, tp],
            ..Default::default()
        };
        for regs in states {
            let st = two_unit_state(regs);
            let combine_only = [C0::FIXED, C1::FIXED];
            let v = combine_only
                .iter()
                .position(|fixed| {
                    regs.iter()
                        .zip(fixed)
                        .all(|(r, (mask, value))| r & mask == *value)
                })
                .map(|i| FIRST_COMBINE + i);
            assert!(
                v.is_some_and(|i| combine_only.contains(&VARIANTS[i].1)),
                "no combine-only variant for {regs:08X?}"
            );
            let generic = two_unit_state(regs);
            let (mut a, mut b) = (0, 0);
            let (mut sa, mut sb) = (Stats::default(), Stats::default());
            for y in 0..64 {
                scanline_as(v, 2, &st, &p, y, 0, 320, &mut a, &mut sa);
                scanline::<2, Generic>(&generic, &p, y, 0, 320, &mut b, &mut sb);
            }
            let differ = (0..st.fb.len()).find(|&i| st.fb.get(i) != generic.fb.get(i));
            assert_eq!(differ, None, "{regs:08X?} drawn with variant {v:?}");
            assert!(sa.pixels_out > 0 && sa.pixels_out == sb.pixels_out);
        }
    }
}

#[cfg(test)]
#[path = "raster/dispatch_output_tests.rs"]
mod dispatch_output_tests;

#[cfg(test)]
#[path = "raster/oni_state_tests.rs"]
mod oni_state_tests;

#[cfg(test)]
#[path = "raster/d3d_state_tests.rs"]
mod d3d_state_tests;

#[cfg(test)]
#[path = "raster/myth_state_tests.rs"]
mod myth_state_tests;

#[cfg(test)]
#[path = "raster/hal_state_tests.rs"]
mod hal_state_tests;

#[cfg(test)]
#[path = "raster/rage_rally_state_tests.rs"]
mod rage_rally_state_tests;

#[cfg(test)]
#[path = "raster/redguard_state_tests.rs"]
mod redguard_state_tests;

#[cfg(test)]
#[path = "raster/hardcore_4x4_state_tests.rs"]
mod hardcore_4x4_state_tests;
