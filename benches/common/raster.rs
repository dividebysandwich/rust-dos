//! A triangle's scanlines drawn by the Voodoo software rasterizer with
//! the pipeline `raster::variant` picks for its registers, as a raster
//! worker draws them: what `benches/icount.rs` counts of a game's pixel
//! pipeline.

use rust_dos::voodoo::mem::Vram;
use rust_dos::voodoo::mirror;
use rust_dos::voodoo::raster::{self, RasterState, Stats, Stride, TmuParams, TmuRaster, TriParams};
use std::hint::black_box;
use std::sync::Arc;

/// The registers Hardcore 4x4 draws every triangle of a race with (the
/// built-in GLIDE2X.DLL, on a Voodoo3 and on a Voodoo Graphics alike):
/// fbzMode, fbzColorPath, alphaMode, fogMode and TMU 0's textureMode,
/// with one texture unit. TMU 0's texel with its alpha, times the
/// iterated colour, alpha-tested and blended, depth from W.
pub const HARDCORE_4X4: [u32; 5] = [0x0009_4779, 0x0C00_2425, 0x0004_511D, 0, 0x0C26_1BCF];

/// Buffers and a 256x256 texture filled with noise, and a triangle's
/// parameters with every iterator moving.
pub fn triangle(regs: [u32; 5]) -> (RasterState, TriParams) {
    let lookup: Arc<[u32]> = (0..0x10000u32)
        .map(|i| i.wrapping_mul(0x9E37_79B9))
        .collect();
    let ram = Vram::new(1 << 20);
    for i in 0..ram.len() {
        ram.set(i, (i as u16).wrapping_mul(40503));
    }
    let tmu = TmuRaster {
        ram,
        mask: (1 << 20) - 1,
        mode: regs[4],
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
        lookup,
        bilinear_mask: 0xFF,
    };
    let fb = Vram::new(4 << 20);
    for i in 0..fb.len() {
        fb.set(i, (i as u16).wrapping_mul(25173));
    }
    let st = RasterState {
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
        ymask: -1,
        rowpixels: 1024,
        stride: Stride::linear(1024),
        aux_stride: Stride::linear(1024),
        dest: 0,
        aux: Some(1 << 20),
        fogblend: std::array::from_fn(|i| (i * 4) as u8),
        fogdelta: [4; 64],
        send_config: None,
        stipple: 0,
        tmu: [Some(tmu), None],
    };
    let tp = TmuParams {
        starts: 10 << 32,
        startt: 20 << 32,
        startw: 1 << 32,
        dsdx: 3 << 28,
        dtdx: 1 << 27,
        dwdx: 1 << 20,
        dsdy: 1 << 27,
        dtdy: 3 << 28,
        dwdy: 1 << 21,
        ..Default::default()
    };
    let p = TriParams {
        startr: 100 << 12,
        startg: 50 << 12,
        startb: 20 << 12,
        starta: 200 << 12,
        drdx: 1 << 10,
        dadx: -(1 << 9),
        startz: 0x4000 << 12,
        startw: 1 << 32,
        dwdx: 1 << 20,
        tmu: [tp, tp],
        ..Default::default()
    };
    (st, p)
}

/// Rows 0 to 239 of a triangle 320 pixels wide at the top, drawn with
/// the variant the registers take, or the generic code if none: about
/// 38,000 pixels. Returns the pipeline's counters.
pub fn draw((st, p): &(RasterState, TriParams), units: usize) -> Stats {
    let variant = raster::variant(st, units);
    let mut stats = Stats::default();
    let mut stipple = 0;
    for y in 0..240 {
        raster::scanline_as(
            black_box(variant),
            units,
            st,
            p,
            y,
            0,
            320 - y * 4 / 3,
            &mut stipple,
            &mut stats,
        );
    }
    stats
}

/// The texture of `triangle` with texels of `format`, the number a card's
/// textureMode has for it.
pub fn texture(format: u32) -> TmuRaster {
    let regs = [0, 0, 0, 0, format << 8];
    let [texture, _] = triangle(regs).0.tmu;
    texture.expect("the triangle has a texture")
}

/// What tells the OpenGL renderer whether it has `texture` already, when
/// its memory was written.
pub fn texture_hash(texture: &TmuRaster) -> u64 {
    mirror::hash_texels(black_box(texture), 0, 8)
}

/// The bytes that OpenGL uploads for each level of `texture`.
pub fn texture_bytes(texture: &TmuRaster) -> Vec<Vec<u8>> {
    let levels = mirror::decode(black_box(texture), 0, 8);
    levels.into_iter().map(|level| level.rgba).collect()
}
