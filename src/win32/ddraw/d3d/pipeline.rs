//! The geometry pipeline: what Windows' Direct3D did on the processor
//! for cards without transform and lighting of their own, all of 3dfx's
//! among them. Vertices go from the program's coordinates through the
//! world, view and projection matrices, are lit and fogged, clipped
//! against the view volume, the user's clip planes and the card's guard
//! band, culled, and come out as screen vertices of triangles, lines and
//! points for the card's rasterizer.
//!
//! It is plain Rust on plain data: the device (`draw.rs`) makes a
//! `Setup` of its states, reads the program's vertices into `Vertex`es
//! with a `Layout`, and gives the primitives that come out to a
//! `Rasterizer`. The matrices are Direct3D's: row-major, and a row
//! vector is transformed by multiplying it on their left.

use crate::fixed_vec::FixedVec;
use crate::toadforce::level1 as card;
use crate::toadforce::raster::light as card_light;
use std::sync::Arc;

/// A 4x4 matrix, row by row (D3DMATRIX's _11 to _44).
pub type Matrix = [f32; 16];

pub const IDENTITY: Matrix = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// The product `a`·`b`: what transforms a vector by `a` and then by `b`.
pub fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    let mut m = [0.0; 16];
    for i in 0..4 {
        for j in 0..4 {
            m[i * 4 + j] = a[i * 4] * b[j]
                + a[i * 4 + 1] * b[4 + j]
                + a[i * 4 + 2] * b[8 + j]
                + a[i * 4 + 3] * b[12 + j];
        }
    }
    m
}

/// The row vector `v` transformed by `m`.
pub fn transform(v: [f32; 4], m: &Matrix) -> [f32; 4] {
    let mut r = [0.0; 4];
    for (j, r) in r.iter_mut().enumerate() {
        *r = v[0] * m[j] + v[1] * m[4 + j] + v[2] * m[8 + j] + v[3] * m[12 + j];
    }
    r
}

fn point(v: [f32; 3], m: &Matrix) -> [f32; 3] {
    let r = transform([v[0], v[1], v[2], 1.0], m);
    [r[0], r[1], r[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

/// `a` made 1 long; a vector of length 0 stays as it is.
fn normalize(a: [f32; 3]) -> [f32; 3] {
    let l = length(a);
    if l > 0.0 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        a
    }
}

// The matrix that transforms normals as a matrix transforms points
// (the inverse of its upper 3x3 part, transposed, and the matrix itself
// where it is singular), and a normal through it: the ToadForce's, so
// that the vertices the pipeline keeps of a device on that card have
// the normals of those the card transforms.
use crate::toadforce::raster::geometry::{self as card_geometry, normal_matrix, times};
use crate::toadforce::raster::wrap_base;

// Flexible vertex formats.

pub const FVF_XYZ: u32 = 0x002;
pub const FVF_XYZRHW: u32 = 0x004;
const FVF_POSITION_MASK: u32 = 0x00E;
pub const FVF_NORMAL: u32 = 0x010;
const FVF_RESERVED1: u32 = 0x020;
pub const FVF_DIFFUSE: u32 = 0x040;
pub const FVF_SPECULAR: u32 = 0x080;
const FVF_RESERVED0: u32 = 0x001;
const FVF_RESERVED2: u32 = 0xF000;
/// Direct3D 8's D3DFVF_LASTBETA_UBYTE4: the last beta of an XYZBn
/// position is the four bytes of the indices of the world matrices.
/// Direct3D 8.1 has no D3DFVF_LASTBETA_D3DCOLOR; Direct3D 9 added it.
pub const FVF_LASTBETA_UBYTE4: u32 = 0x1000;

/// D3DVERTEX, D3DLVERTEX and D3DTLVERTEX, as FVF codes.
pub const FVF_VERTEX: u32 = 0x112;
pub const FVF_LVERTEX: u32 = 0x1E2;
pub const FVF_TLVERTEX: u32 = 0x1C4;

/// Where the parts of a vertex are in it, by its FVF code: byte offsets,
/// and the size of one vertex.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub fvf: u32,
    pub size: u32,
    /// Whether it is transformed already: x, y, z and rhw on the screen.
    pub rhw: bool,
    pub normal: Option<u32>,
    pub diffuse: Option<u32>,
    pub specular: Option<u32>,
    /// The texture coordinate sets: offset and number of floats of each.
    pub textures: usize,
    pub tex: [(u32, u32); 8],
    /// The blending weights after x, y and z: how many floats.
    pub weights: u32,
    /// Where the indices of the world matrices are, as four bytes.
    pub indices: Option<u32>,
}

impl Layout {
    /// The layout of the FVF code `fvf`, if it is one of Direct3D 7's
    /// or before.
    pub fn of(fvf: u32) -> Option<Layout> {
        if fvf & FVF_RESERVED2 != 0 {
            return None;
        }
        Layout::of_d3d8(fvf)
    }

    /// The layout of the FVF code `fvf`, if it is one of Direct3D 8's,
    /// which may have D3DFVF_LASTBETA_UBYTE4. With it the last of the
    /// XYZBn betas holds the matrix indices and the others are weights:
    /// XYZB2 has one weight and the indices. Without betas the flag has
    /// nothing to change, and is let be.
    pub fn of_d3d8(fvf: u32) -> Option<Layout> {
        if fvf & (FVF_RESERVED0 | (FVF_RESERVED2 & !FVF_LASTBETA_UBYTE4)) != 0 {
            return None;
        }
        let position = fvf & FVF_POSITION_MASK;
        let (mut at, rhw) = match position {
            FVF_XYZ => (12, false),
            FVF_XYZRHW => (16, true),
            // XYZB1 to XYZB5: x, y, z and the blending weights.
            0x6..=0xE => (12 + 4 * (position - 4) / 2, false),
            _ => return None,
        };
        let mut l = Layout {
            fvf,
            rhw,
            ..Layout::default()
        };
        if !rhw {
            let betas = (at - 12) / 4;
            l.weights = betas;
            if betas > 0 && fvf & FVF_LASTBETA_UBYTE4 != 0 {
                l.weights = betas - 1;
                l.indices = Some(at - 4);
            }
        }
        if fvf & FVF_NORMAL != 0 {
            l.normal = Some(at);
            at += 12;
        }
        if fvf & FVF_RESERVED1 != 0 {
            at += 4;
        }
        if fvf & FVF_DIFFUSE != 0 {
            l.diffuse = Some(at);
            at += 4;
        }
        if fvf & FVF_SPECULAR != 0 {
            l.specular = Some(at);
            at += 4;
        }
        let count = (fvf >> 8 & 0xF) as usize;
        if count > 8 {
            return None;
        }
        l.textures = count;
        for (i, tex) in l.tex[..count].iter_mut().enumerate() {
            let dims = match fvf >> (16 + 2 * i) & 3 {
                0 => 2,
                1 => 3,
                2 => 4,
                _ => 1,
            };
            *tex = (at, dims);
            at += 4 * dims;
        }
        l.size = at;
        Some(l)
    }

    /// The x, y and z of the vertex at the start of `bytes`, the rest of
    /// it not decoded: the first three floats of every layout.
    pub fn position(bytes: &[u8]) -> [f32; 3] {
        [0, 4, 8].map(|at| float_at(bytes, at))
    }

    /// The vertex at the start of `bytes`, which has `size` of them.
    pub fn read(&self, bytes: &[u8]) -> Vertex {
        let f = |at: u32| float_at(bytes, at as usize);
        let d = |at: u32| -> u32 {
            let at = at as usize;
            bytes
                .get(at..at + 4)
                .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let [x, y, z] = Layout::position(bytes);
        let mut v = Vertex {
            position: [x, y, z, if self.rhw { f(12) } else { 1.0 }],
            ..Vertex::default()
        };
        if let Some(at) = self.normal {
            v.normal = [f(at), f(at + 4), f(at + 8)];
        }
        for k in 0..self.weights.min(4) {
            v.weights[k as usize] = f(12 + 4 * k);
        }
        if let Some(at) = self.indices {
            v.indices = d(at).to_le_bytes();
        }
        v.diffuse = self.diffuse.map(d);
        v.specular = self.specular.map(d);
        for i in 0..self.textures {
            let (at, dims) = self.tex[i];
            for k in 0..dims {
                v.tex[i][k as usize] = f(at + 4 * k);
            }
        }
        v
    }
}

/// The float at `at` in `bytes`, 0 past their end.
fn float_at(bytes: &[u8], at: usize) -> f32 {
    bytes
        .get(at..at + 4)
        .map_or(0.0, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// A vertex as the program gave it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    /// x, y, z, and rhw for a transformed one (1 for others).
    pub position: [f32; 4],
    pub normal: [f32; 3],
    pub diffuse: Option<u32>,
    pub specular: Option<u32>,
    pub tex: [[f32; 4]; 8],
    /// The blending weights (the first four the vertex has, 0 for those
    /// it hasn't) and the indices of the world matrices they weigh.
    pub weights: [f32; 4],
    pub indices: [u8; 4],
    /// The second position and normal a declaration's vertex can have,
    /// for tweening (D3DVSDE_POSITION2 and NORMAL2).
    pub position2: Option<[f32; 3]>,
    pub normal2: Option<[f32; 3]>,
}

/// A D3DCOLOR (ARGB) as red, green, blue and alpha from 0 to 1.
pub fn rgba(c: u32) -> [f32; 4] {
    let b = |s: u32| (c >> s & 0xFF) as f32 / 255.0;
    [b(16), b(8), b(0), b(24)]
}

/// Red, green, blue and alpha as a D3DCOLOR, clamped.
pub fn color(c: [f32; 4]) -> u32 {
    alpha(c[3]) | channel(c[0]) << 16 | channel(c[1]) << 8 | channel(c[2])
}

/// The alpha of `color` alone, in its place.
pub fn alpha(a: f32) -> u32 {
    channel(a) << 24
}

/// A color's channel as a byte.
fn channel(v: f32) -> u32 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32
}

// What the device sets up.

/// How clip coordinates map to the screen: x/w, y/w and z/w inside
/// `bounds` (x from, to, y from, to, z from, to) are in view, and go to
/// sx = ox + x/w * sx, sy = oy - y/w * sy, sz = oz + z/w * sz.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewMap {
    pub ox: f32,
    pub oy: f32,
    pub oz: f32,
    pub sx: f32,
    pub sy: f32,
    pub sz: f32,
    pub bounds: [f32; 6],
}

impl ViewMap {
    /// Direct3D 7's D3DVIEWPORT7: the cube from (-1, -1, 0) to (1, 1,
    /// 1) onto the rectangle, z onto MinZ to MaxZ.
    pub fn dx7(x: u32, y: u32, w: u32, h: u32, min_z: f32, max_z: f32) -> ViewMap {
        let (w, h) = (w as f32, h as f32);
        ViewMap {
            ox: x as f32 + w / 2.0,
            oy: y as f32 + h / 2.0,
            oz: min_z,
            sx: w / 2.0,
            sy: h / 2.0,
            sz: max_z - min_z,
            bounds: [-1.0, 1.0, -1.0, 1.0, 0.0, 1.0],
        }
    }

    /// D3DVIEWPORT: x/w and y/w scaled by dvScaleX and dvScaleY from the
    /// rectangle's middle, in view to dvMaxX and dvMaxY either way.
    #[allow(clippy::too_many_arguments)]
    pub fn v1(x: u32, y: u32, w: u32, h: u32, scale: [f32; 2], max: [f32; 2]) -> ViewMap {
        ViewMap {
            ox: x as f32 + w as f32 / 2.0,
            oy: y as f32 + h as f32 / 2.0,
            oz: 0.0,
            sx: scale[0],
            sy: scale[1],
            sz: 1.0,
            bounds: [-max[0], max[0], -max[1], max[1], 0.0, 1.0],
        }
    }

    /// D3DVIEWPORT2: the clip volume from dvClipX to dvClipX +
    /// dvClipWidth, dvClipY - dvClipHeight to dvClipY and dvMinZ to
    /// dvMaxZ onto the rectangle, z onto 0 to 1.
    pub fn v2(rect: [u32; 4], clip: [f32; 4], min_z: f32, max_z: f32) -> ViewMap {
        let [x, y, w, h] = rect.map(|v| v as f32);
        let [cx, cy, mut cw, mut ch] = clip;
        if cw == 0.0 {
            cw = 1.0;
        }
        if ch == 0.0 {
            ch = 1.0;
        }
        let depth = if max_z != min_z { max_z - min_z } else { 1.0 };
        let (sx, sy) = (w / cw, h / ch);
        ViewMap {
            ox: x - cx * sx,
            oy: y + cy * sy,
            oz: -min_z / depth,
            sx,
            sy,
            sz: 1.0 / depth,
            bounds: [cx, cx + cw, cy - ch, cy, min_z, max_z],
        }
    }

    /// Where clip coordinates `c` are on the screen: x, y, z and rhw.
    pub fn screen(&self, c: [f32; 4]) -> [f32; 4] {
        let rhw = 1.0 / c[3];
        [
            self.ox + c[0] * rhw * self.sx,
            self.oy - c[1] * rhw * self.sy,
            self.oz + c[2] * rhw * self.sz,
            rhw,
        ]
    }

    /// The clip coordinates `screen` puts at `s` (x, y, z and rhw), if
    /// any do: an rhw of 0, infinite or not a number has none, and nor
    /// does a viewport with no width, height or depth.
    fn clip(&self, s: [f32; 4]) -> Option<[f32; 4]> {
        let w = 1.0 / s[3];
        if !w.is_finite() || w == 0.0 || self.sx == 0.0 || self.sy == 0.0 || self.sz == 0.0 {
            return None;
        }
        Some([
            (s[0] - self.ox) / self.sx * w,
            (self.oy - s[1]) / self.sy * w,
            (s[2] - self.oz) / self.sz * w,
            w,
        ])
    }

    /// The guard band (left, top, right, bottom on the screen) as bounds
    /// of x/w and y/w: from, to for each.
    fn guard(&self, band: [f32; 4]) -> [f32; 4] {
        let x = |s: f32| (s - self.ox) / self.sx;
        let y = |s: f32| (self.oy - s) / self.sy;
        let (x0, x1) = (x(band[0]), x(band[2]));
        let (y0, y1) = (y(band[3]), y(band[1]));
        [x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1)]
    }

    /// The viewport on the screen: x from, to, y from, to.
    pub fn rectangle(&self) -> [f32; 4] {
        let b = &self.bounds;
        [
            self.ox + b[0] * self.sx,
            self.ox + b[1] * self.sx,
            self.oy - b[3] * self.sy,
            self.oy - b[2] * self.sy,
        ]
    }

    /// Use a reported guard band for the side-plane clip codes. Four
    /// zeros mean no guard band, so the viewport remains the limit.
    pub(crate) fn set_clip_band(&mut self, band: [f32; 4]) {
        if band != [0.0; 4] {
            let sides = self.guard(band);
            self.bounds[..4].copy_from_slice(&sides);
        }
    }
}

// D3DCLIP_ flags.
pub const CLIP_LEFT: u32 = 0x1;
pub const CLIP_RIGHT: u32 = 0x2;
pub const CLIP_TOP: u32 = 0x4;
pub const CLIP_BOTTOM: u32 = 0x8;
pub const CLIP_FRONT: u32 = 0x10;
pub const CLIP_BACK: u32 = 0x20;
pub const CLIP_GEN0: u32 = 0x40;

/// A light, in world space, in Direct3D 7's terms (D3DLIGHT7).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Light {
    /// D3DLIGHT_POINT 1, SPOT 2, DIRECTIONAL 3, PARALLELPOINT 4 (and
    /// Direct3D 3's GLSPOT 5, which is a point light of a D3DLIGHT).
    pub kind: u32,
    pub diffuse: [f32; 4],
    pub specular: [f32; 4],
    pub ambient: [f32; 4],
    pub position: [f32; 3],
    pub direction: [f32; 3],
    pub range: f32,
    pub falloff: f32,
    pub attenuation: [f32; 3],
    pub theta: f32,
    pub phi: f32,
    pub law: Law,
}

/// How a light fades and shines: Direct3D 7's D3DLIGHT7 and Direct3D 8's
/// lights, or in the ways of Direct3D 3's D3DLIGHT and Direct3D 5's
/// D3DLIGHT2, which are a ToadForce's light models 1 and 2
/// (`toadforce::raster::light::Old`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Law {
    Light1,
    Light2,
    #[default]
    Light7,
}

pub const LIGHT_POINT: u32 = 1;
pub const LIGHT_SPOT: u32 = 2;
pub const LIGHT_DIRECTIONAL: u32 = 3;
pub const LIGHT_PARALLELPOINT: u32 = 4;
pub const LIGHT_GLSPOT: u32 = 5;

impl Light {
    /// The light as a ToadForce has one: its lighting is the
    /// pipeline's too (`lighting`), and the card's HAL sends it this.
    pub fn card(&self) -> card::Light {
        let light = card::Light {
            kind: self.kind,
            diffuse: self.diffuse,
            specular: self.specular,
            ambient: self.ambient,
            position: self.position,
            direction: self.direction,
            range: self.range,
            falloff: self.falloff,
            attenuation: self.attenuation,
            theta: self.theta,
            phi: self.phi,
            spot_model: 0,
            model: card::MODEL_SEVEN,
        };
        let first = match self.law {
            Law::Light7 => return light,
            Law::Light1 => true,
            Law::Light2 => false,
        };
        // A D3DLIGHT of a type that isn't one of the other three's is a
        // point light.
        let kind = match self.kind {
            LIGHT_SPOT | LIGHT_DIRECTIONAL | LIGHT_PARALLELPOINT => self.kind,
            _ if first => LIGHT_POINT,
            kind => kind,
        };
        // The numbers that a light of its model and kind doesn't go by
        // needn't be numbers in a program's structure, and a card takes
        // only finite ones: they go as 0.
        let spot = kind == LIGHT_SPOT;
        let placed = kind != LIGHT_DIRECTIONAL;
        let points = spot || kind == LIGHT_DIRECTIONAL;
        let used = |on: bool, v: f32| if on { v } else { 0.0 };
        card::Light {
            kind,
            ambient: [0.0; 4],
            position: self.position.map(|v| used(placed, v)),
            direction: self.direction.map(|v| used(points, v)),
            range: used(placed && !first, self.range),
            falloff: used(spot && !first, self.falloff),
            attenuation: self.attenuation.map(|v| used(placed, v)),
            theta: used(spot, self.theta),
            phi: used(spot, self.phi),
            model: if first {
                card::MODEL_THREE
            } else {
                card::MODEL_FIVE
            },
            ..light
        }
    }
}

/// A material (D3DMATERIAL7's colors and power).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Material {
    pub diffuse: [f32; 4],
    pub ambient: [f32; 4],
    pub specular: [f32; 4],
    pub emissive: [f32; 4],
    pub power: f32,
}

/// How vertices are lit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lighting {
    pub lights: Vec<Light>,
    pub material: Material,
    /// The ambient light (D3DRENDERSTATE_AMBIENT).
    pub ambient: [f32; 4],
    pub specular: bool,
    pub local_viewer: bool,
    /// Whether the vertex's colors stand for the material's, and which
    /// for each of diffuse, specular, ambient and emissive (`MCS_`).
    pub color_vertex: bool,
    pub sources: [u32; 4],
}

/// D3DFOG_ modes.
pub const FOG_NONE: u32 = 0;
pub const FOG_EXP: u32 = 1;
pub const FOG_EXP2: u32 = 2;
pub const FOG_LINEAR: u32 = 3;

/// Fog computed for each vertex, into its specular color's alpha.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fog {
    pub mode: u32,
    pub start: f32,
    pub end: f32,
    pub density: f32,
    pub by: FogBy,
}

/// What a vertex's fog goes by (`Fog`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FogBy {
    /// The size of its z after the world and view matrices.
    #[default]
    Depth,
    /// That z as it is, below 0 behind the eye.
    SignedDepth,
    /// Its distance from the eye.
    Range,
    /// The w that the projection matrix gives it.
    W,
    /// 0, wherever it is.
    Zero,
}

/// The size of the w that `projection` gives a vertex for each unit of
/// the size of its z in camera space. None where w takes in more than z,
/// or nothing of it.
pub fn w_of_depth(projection: &Matrix) -> Option<f32> {
    let p = projection;
    let w = p[11].abs();
    let only_z = [p[3], p[7], p[15]] == [0.0; 3];
    (only_z && w > 0.0 && w.is_finite()).then_some(w)
}

/// How much of a color is left after fog of `mode` at `depth`: 1 none
/// of it fogged, 0 all fog. Table fog uses it for each pixel.
///
/// It is the ToadForce's (`toadforce::raster::geometry::fog_factor`):
/// the exponentials come from that card's own series, so a factor is
/// the same on every host, and on a ToadForce the same whether the
/// card or the pipeline fogged the vertex.
pub fn fog_factor(mode: u32, start: f32, end: f32, density: f32, depth: f32) -> f32 {
    card_geometry::fog_factor(mode, start, end, density, depth)
}

/// Direct3D 7's D3DFOG_EXP factor of a vertex with a z below 0: above 1,
/// of which the vertex' color keeps the lowest byte, and 0 of a large one
/// (`fixtures/probe-d3d-vertex-fog`; the large ones through ProcessVertices
/// alone).
fn exp_behind_the_eye(density: f32, depth: f32) -> f32 {
    // The inverse of the factor as far in front of the eye.
    let factor = 1.0 / fog_factor(FOG_EXP, 0.0, 0.0, density, -depth);
    let scaled = (factor * 255.0).round();
    if scaled >= 2f32.powi(31) {
        return 0.0;
    }
    (scaled as i32 & 0xFF) as f32 / 255.0
}

/// Geometry blending, Direct3D 8's D3DRS_VERTEXBLEND, which the
/// runtime's software vertex processing does whatever the card can.
#[derive(Clone, Debug, PartialEq)]
pub enum Blend {
    /// Each vertex goes through the world matrices `matrices` in
    /// proportion to its weights: `count` of them (0 to 3) from the
    /// vertex, and one more that is 1 minus their sum. The position
    /// that comes out is the sum of the vertex times each matrix times
    /// its weight; the normal is that of the normal through each
    /// matrix's inverse transpose (with the view's), as Wine's
    /// `process_vertices_strided` has it. With `indexed` the vertex's
    /// indices name the matrices among `matrices`, and an index past
    /// them names the last, which the caller makes the identity that
    /// every matrix not set is; without, they are the first 4.
    Weights {
        count: usize,
        indexed: bool,
        matrices: Vec<Matrix>,
    },
    /// D3DVBF_TWEENING: the position and normal are those of the
    /// vertex's first and second, the second's share the factor
    /// (D3DRS_TWEENFACTOR): position = position1 * (1 - factor) +
    /// position2 * factor, as DirectX documents it.
    Tween(f32),
}

/// D3DCULL_ modes.
#[cfg(test)]
pub const CULL_NONE: u32 = 1;
pub const CULL_CW: u32 = 2;
pub const CULL_CCW: u32 = 3;

/// D3DFILL_ and D3DSHADE_ modes.
pub const FILL_POINT: u32 = 1;
pub const FILL_WIREFRAME: u32 = 2;
pub const SHADE_FLAT: u32 = 1;

/// With texture perspective disabled the Voodoo3 driver clips
/// before affine interpolation. Already transformed vertices in
/// vertex and execute buffers keep the guard band instead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Affine {
    Viewport,
    Buffered,
}

/// What the pipeline does with vertices and primitives: the device's
/// states as it needs them.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub world: Matrix,
    pub view: Matrix,
    pub projection: Matrix,
    pub view_map: ViewMap,
    /// The user's clip planes, in world space: a point is in when
    /// a x + b y + c z + d >= 0.
    pub planes: Vec<[f32; 4]>,
    pub lighting: Option<Lighting>,
    /// Whether the viewport of a device before Direct3D 7 has lights that a
    /// card can't light with (`old_light::card_takes`). It says so for a
    /// draw without lighting too: a second pass over a surface is often
    /// one, and meets the depths of the first only where the pipeline
    /// transforms both.
    pub own_lights: bool,
    pub fog: Option<Fog>,
    /// Whether primitives are clipped at the view volume's near and far
    /// planes and the user's (D3DRENDERSTATE_CLIPPING, D3DDP_DONOTCLIP).
    /// They are always clipped to the guard band, past which the card
    /// can't take coordinates.
    pub clip: bool,
    /// The band primitives are always clipped to: left, top, right,
    /// bottom. The card's is `hal::vertex_band`, at or a little inside
    /// the guard band the device reports.
    pub guard_band: [f32; 4],
    /// Whether transformed vertices are cut at the depths 0 and 1
    /// when the setup clips. They aren't where a program turned
    /// clipping off with the switch that its version passes over
    /// (`draw::setup_of`). A ToadForce does without: with the depth
    /// test on it leaves out each pixel whose depth is outside 0 to 1,
    /// and with it off it draws them, as Direct3D's cards were
    /// measured to with a program's own transformed vertices. The
    /// other cards limit a depth to their range, so for them the
    /// pipeline cuts, and moves a corner that the cut rounds to just
    /// past the range from the range's end (`emit_biased`).
    pub tl_depth_cut: bool,
    pub affine: Option<Affine>,
    /// D3DRENDERSTATE_LOCALVIEWER, for the texture coordinates made
    /// of a reflection: the line of sight they throw back is the one
    /// to the vertex with it, and straight ahead without, whether the
    /// vertices are lit or not.
    pub local_viewer: bool,
    pub cull: u32,
    pub fill: u32,
    /// How much nearer the vertices of a triangle are brought, whatever it
    /// is drawn as: a depth, and how many times the triangle's slope. It is
    /// what the card can't do by itself. A ToadForce takes a bias from the
    /// triangles it fills, but not from their edges and corners, which it
    /// draws as lines and points (`hal::toadforce::edge_bias`). A 3dfx card
    /// adds only whole steps, so any other polygon offset of OpenGL's is
    /// here (`hal::voodoo::vertex_bias`). 0 and 0 where there is none.
    pub vertex_bias: (f32, f32),
    pub shade: u32,
    /// What each of a processed vertex's eight slots of texture
    /// coordinates holds. For a draw, slot n is stage n's coordinates
    /// (`Coord::of`); for ProcessVertices, set n of the vertices it
    /// writes (`Setup::for_sets`).
    pub coords: [Coord; 8],
    /// D3DRENDERSTATE_NORMALIZENORMALS, for the normals that light
    /// vertices and that texture coordinates are made from.
    pub normalize: bool,
    /// The stages whose coordinates a screen vertex gets: the card's
    /// textures at once, `SCREEN_STAGES` at most. The others' are left
    /// out, so a card with two pays for two.
    pub screen_stages: usize,
    /// Whether `process` makes all eight slots of texture coordinates,
    /// as ProcessVertices writes them (`for_sets`). A draw reads only
    /// the first `screen_stages` (`screen`), so without it the others
    /// are left 0, 0, 0 and 1.
    pub every_slot: bool,
    /// Geometry blending, if the vertices are blended: `world` is then
    /// the first world matrix only for tweening.
    pub blend: Option<Blend>,
    /// D3DRENDERSTATE_WRAP0 to WRAP7, for each coordinate set its
    /// D3DWRAPCOORD_ bits: a coordinate with its bit goes the shorter
    /// way round between a primitive's vertices (`wrap`).
    pub wrap: [u8; 8],
}

impl Setup {
    /// The measured texture and viewport rules are for solid triangles.
    /// Keep other batches on their original path.
    pub(super) fn restrict_affine(self: &mut Arc<Self>, prims: &[Prim]) {
        if self.affine.is_some() && !prims.iter().all(|p| matches!(p, Prim::Triangle(..))) {
            Arc::make_mut(self).affine = None;
        }
    }
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            world: IDENTITY,
            view: IDENTITY,
            projection: IDENTITY,
            view_map: ViewMap::dx7(0, 0, 1, 1, 0.0, 1.0),
            planes: Vec::new(),
            lighting: None,
            own_lights: false,
            fog: None,
            clip: true,
            guard_band: super::hal::voodoo::VERTEX_BAND,
            tl_depth_cut: true,
            affine: None,
            local_viewer: true,
            cull: CULL_CCW,
            fill: 3,
            vertex_bias: (0.0, 0.0),
            shade: 2,
            coords: std::array::from_fn(Coord::set),
            normalize: false,
            screen_stages: SCREEN_STAGES,
            every_slot: false,
            blend: None,
            wrap: [0; 8],
        }
    }
}

/// D3DTTFF_PROJECTED in D3DTSS_TEXTURETRANSFORMFLAGS.
pub const TTFF_PROJECTED: u32 = 0x100;

/// Where the texture coordinates in a slot of a processed vertex come
/// from: a stage's D3DTSS_TEXCOORDINDEX and
/// D3DTSS_TEXTURETRANSFORMFLAGS, and its texture matrix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coord {
    /// The vertex's coordinate set.
    pub set: usize,
    /// D3DTSS_TCI_, the index's upper half: 0 for the set, or the
    /// camera-space normal (1), position (2) or reflection vector (3),
    /// or Direct3D 8's sphere map (4), which Direct3D makes the
    /// coordinates from. A transformed vertex has none of them, and
    /// keeps its set.
    pub generate: u32,
    /// The texture matrix the coordinates go through, and how many
    /// come out (D3DTTFF_COUNT1 to 4). Not for a transformed vertex.
    pub matrix: Option<(Matrix, usize)>,
    /// D3DTTFF_PROJECTED: the coordinate the others are divided by at
    /// each pixel, which is the last one counted, or the fourth with
    /// no count.
    pub projected: Option<usize>,
}

impl Coord {
    /// The vertex's set `set` as it is.
    pub fn set(set: usize) -> Coord {
        Coord {
            set,
            generate: 0,
            matrix: None,
            projected: None,
        }
    }

    /// From a stage's TEXCOORDINDEX `index`, its TEXTURETRANSFORMFLAGS
    /// `flags` and its texture matrix.
    pub fn of(index: u32, flags: u32, matrix: &Matrix) -> Coord {
        let count = (flags & 0xFF).min(4) as usize;
        Coord {
            set: (index & 7) as usize,
            generate: index >> 16,
            matrix: (count > 0).then_some((*matrix, count)),
            projected: (flags & TTFF_PROJECTED != 0).then_some(match count {
                0 => 3,
                count => count - 1,
            }),
        }
    }

    /// Whether the slot is more than a set of the vertex.
    fn made(&self) -> bool {
        self.generate != 0 || self.matrix.is_some()
    }

    /// The coordinates of the slot for the vertex `v` at `eye` in
    /// camera space with the normal `normal` there, as the ToadForce
    /// makes them (`toadforce::raster::geometry::coordinates`): the set
    /// or what is generated, with a 1 after its last number, through
    /// the matrix. Of what comes out the first `count` stay.
    fn make(
        &self,
        layout: &Layout,
        v: &Vertex,
        eye: [f32; 3],
        normal: [f32; 3],
        local_viewer: bool,
    ) -> [f32; 4] {
        // A slot that is no more than a set, as nearly every one of
        // every draw is, is a copy.
        if !self.made() {
            return self.keep(layout, v);
        }
        let matrix = self.matrix.as_ref().map(|(m, count)| (m, *count));
        let set = (v.tex[self.set & 7], self.numbers(layout));
        card_geometry::coordinates(self.generate, set, eye, normal, local_viewer, matrix)
    }

    /// How many numbers the slot's set has in a vertex of `layout`: 0
    /// for a set the vertex doesn't have.
    fn numbers(&self, layout: &Layout) -> usize {
        match self.set < layout.textures {
            true => layout.tex[self.set].1.clamp(1, 4) as usize,
            false => 0,
        }
    }

    /// The vertex's set for the slot, as a transformed vertex keeps it
    /// and as `coordinates` gives a set with no matrix: its numbers,
    /// and for those it doesn't have 0, or 1 for the fourth.
    fn keep(&self, layout: &Layout, v: &Vertex) -> [f32; 4] {
        let numbers = self.numbers(layout);
        let set = &v.tex[self.set & 7];
        let without = [0.0, 0.0, 0.0, 1.0];
        std::array::from_fn(|i| if i < numbers { set[i] } else { without[i] })
    }

    /// The coordinates `c` of the slot as a card takes a stage's: the
    /// two (or, for a cube, three) it samples at, and in the fourth
    /// what it divides them by at each pixel, 1 unless the stage is
    /// projected.
    fn sampled(&self, c: [f32; 4]) -> [f32; 4] {
        self.sampled_of(c, 0.0, 1.0)
    }

    /// `sampled` over any kind of number: `c` with `zero` and `one` of
    /// that kind.
    fn sampled_of<T: Copy>(&self, c: [T; 4], zero: T, one: T) -> [T; 4] {
        match self.projected {
            None => [c[0], c[1], c[2], one],
            Some(by) => std::array::from_fn(|i| match i {
                3 => c[by],
                i if i < by => c[i],
                _ => zero,
            }),
        }
    }

    /// Where the four numbers a card takes for the slot come from in a
    /// transformed vertex of `layout`, as `keep` and `sampled` make
    /// them of one: `screen_stage` says whether the slot is one of the
    /// stages a screen vertex has coordinates for (`Setup::screen_stages`).
    /// A caller that copies the numbers out of the program's memory
    /// gets the ones the pipeline's screen vertex has.
    pub fn screen_parts(&self, layout: &Layout, screen_stage: bool) -> [Part; 4] {
        let (zero, one) = (Part::Number(0.0), Part::Number(1.0));
        if !screen_stage {
            return [zero, zero, zero, one];
        }
        let numbers = self.numbers(layout);
        let at = layout.tex[self.set & 7].0 / 4;
        let kept = std::array::from_fn(|i| match i {
            i if i < numbers => Part::Word(at + i as u32),
            3 => one,
            _ => zero,
        });
        self.sampled_of(kept, zero, one)
    }
}

/// Where a number of a screen vertex comes from in a transformed vertex
/// as the program has it (`Coord::screen_parts`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// The vertex's 32-bit word of this number, counted from its start.
    Word(u32),
    /// The same number for every vertex.
    Number(f32),
}

impl Setup {
    /// The slots of texture coordinates `process` makes (`every_slot`).
    fn made_slots(&self) -> &[Coord] {
        match self.every_slot {
            true => &self.coords,
            false => &self.coords[..self.screen_stages.min(self.coords.len())],
        }
    }

    /// The setup for ProcessVertices, whose vertices keep their sets:
    /// slot n is set n. A stage that generates its coordinates or has
    /// a texture matrix puts them in the set its index names, where a
    /// draw of the vertices it wrote, which are transformed, finds
    /// them. The first such stage has a set.
    pub fn for_sets(mut self) -> Setup {
        self.every_slot = true;
        let stages = self.coords;
        self.coords = std::array::from_fn(Coord::set);
        for stage in stages.iter().filter(|c| c.made()) {
            let slot = &mut self.coords[stage.set & 7];
            if !slot.made() {
                *slot = Coord {
                    projected: None,
                    ..*stage
                };
            }
        }
        self
    }
}

/// A vertex through transform and lighting.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Processed {
    /// Clip coordinates; for a transformed vertex, the screen's x, y and
    /// z with w 1.
    pub clip: [f32; 4],
    /// A transformed vertex's rhw.
    pub rhw: f32,
    pub tl: bool,
    /// Its distances from the user's clip planes.
    pub planes: [f32; 6],
    pub diffuse: [f32; 4],
    /// The specular color, its alpha the fog factor.
    pub specular: [f32; 4],
    /// The texture coordinates of each slot (`Setup::coords`). Those
    /// past what the setup makes (`Setup::every_slot`) are 0, 0, 0 and 1.
    pub tex: [[f32; 4]; 8],
    /// The planes it is outside of (D3DCLIP_).
    pub code: u32,
}

impl Processed {
    /// Take the colors of `provoking`, as flat shading does: its diffuse
    /// color and the red, green and blue of its specular one. The fog
    /// factor in the specular alpha stays this vertex's own, so fog is
    /// still interpolated across the face. D3DSHADE_FLAT is documented
    /// so ("the specular alpha is interpolated"), Wine has it so (the
    /// fog coordinate, which OpenGL's flat shading leaves alone), and a
    /// Voodoo iterates fog through W or Z, never flat.
    fn take_flat_colors(&mut self, provoking: &Processed) {
        self.diffuse = provoking.diffuse;
        self.specular = self.flat_specular(provoking);
    }

    /// The specular color flat shading gives this vertex
    /// (`take_flat_colors`): the red, green and blue of `provoking`'s,
    /// and this vertex's own fog factor.
    fn flat_specular(&self, provoking: &Processed) -> [f32; 4] {
        let [r, g, b, _] = provoking.specular;
        [r, g, b, self.specular[3]]
    }

    /// Texture wrapping (D3DRENDERSTATE_WRAP0 to WRAP7) between this
    /// vertex and `base`, its primitive's base vertex (`wrap_base`):
    /// each coordinate `setup` wraps that is half a turn or more from
    /// `base`'s goes one turn towards it, a turn being 1. Direct3D
    /// documents it as "the shortest route between texture
    /// coordinates", with 0.0 and 1.0 taken as coincident, and this is
    /// what its software rasterisers were measured to do. A slot wraps
    /// as its stage's coordinate index says, which the documentation
    /// keeps for that when the coordinates are generated. It is done
    /// here, before clipping, and on a ToadForce by the card for the
    /// vertices it transforms (`toadforce::raster::wrapped`), with the
    /// same arithmetic. Only the slots a draw makes are wrapped
    /// (`Setup::made_slots`), as `screen` reads no others.
    fn wrap(&mut self, base: &Processed, setup: &Setup) {
        for (slot, coord) in setup.made_slots().iter().enumerate() {
            let bits = setup.wrap[coord.set & 7];
            for i in (0..4).filter(|i| bits >> i & 1 != 0) {
                self.tex[slot][i] =
                    crate::toadforce::raster::wrapped(base.tex[slot][i], self.tex[slot][i]);
            }
        }
    }

    /// Where the vertex is seen, across and down, for telling which of
    /// a primitive's vertices is highest: None for one that isn't in
    /// front of the eye.
    fn seen(&self) -> Option<(f32, f32)> {
        let [x, y, _, w] = self.clip;
        match self.tl {
            true => Some((x, y)),
            false => (w > 0.0).then(|| (x / w, -y / w)),
        }
    }

    fn lerp(&self, o: &Processed, t: f32) -> Processed {
        let l = |a: f32, b: f32| a + (b - a) * t;
        let l4 =
            |a: [f32; 4], b: [f32; 4]| [l(a[0], b[0]), l(a[1], b[1]), l(a[2], b[2]), l(a[3], b[3])];
        let mut p = Processed {
            clip: l4(self.clip, o.clip),
            rhw: l(self.rhw, o.rhw),
            tl: self.tl,
            diffuse: l4(self.diffuse, o.diffuse),
            specular: l4(self.specular, o.specular),
            code: 0,
            ..Processed::default()
        };
        for i in 0..6 {
            p.planes[i] = l(self.planes[i], o.planes[i]);
        }
        // Transformed vertices are cut on the screen, where the card
        // iterates the texture coordinates divided by w, and rhw: the
        // point on the edge gets the coordinates the card would have
        // drawn there. The colors, z and rhw, which the card iterates as
        // they are, come from the straight line. Cut straight, the
        // coordinates of a floor whose near corners lie far past the
        // guard band stretch across what is left of it (Omikron, #280).
        // A Voodoo3 cuts in perspective even with TEXTUREPERSPECTIVE
        // off. Only interpolation between the cuts is then affine
        // (fixtures/probe-voodoo3-rhw).
        let rhw = [self.rhw, o.rhw];
        let perspective = self.tl && o.tl && rhw.iter().all(|w| w.is_finite() && *w > 0.0);
        for i in 0..8 {
            p.tex[i] = if perspective {
                let (a, b) = (self.tex[i], o.tex[i]);
                std::array::from_fn(|k| l(a[k] * rhw[0], b[k] * rhw[1]) / p.rhw)
            } else {
                l4(self.tex[i], o.tex[i])
            };
        }
        p
    }
}

/// A vertex on the screen, as the card's triangle setup takes it: x, y,
/// z (0 to 1), rhw, the colors (the specular's alpha the fog factor),
/// and the coordinates of the textures of the first `SCREEN_STAGES`
/// stages, each with the number it is divided by at each pixel in the
/// fourth place (1 unless the stage's coordinates are projected).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreenVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rhw: f32,
    pub diffuse: u32,
    pub specular: u32,
    pub tex: [[f32; 4]; SCREEN_STAGES],
}

/// The stages whose texture coordinates a screen vertex carries: the
/// most textures a card draws with at once, the ToadForce's four. A
/// Voodoo takes those of its two units.
pub const SCREEN_STAGES: usize = 4;

/// What draws the primitives that come out of the pipeline: the card.
/// Coordinates are inside the guard band, not the viewport: the
/// rasterizer clips to the viewport's rectangle itself.
pub trait Rasterizer {
    fn triangle(&mut self, v: &[ScreenVertex; 3]);
    fn line(&mut self, v: &[ScreenVertex; 2]);
    fn point(&mut self, v: &ScreenVertex);
}

/// A rasterizer that only counts what it is given.
#[derive(Clone, Debug, Default)]
pub struct Counter {
    pub triangles: u32,
    pub lines: u32,
    pub points: u32,
}

impl Rasterizer for Counter {
    fn triangle(&mut self, _: &[ScreenVertex; 3]) {
        self.triangles += 1;
    }
    fn line(&mut self, _: &[ScreenVertex; 2]) {
        self.lines += 1;
    }
    fn point(&mut self, _: &ScreenVertex) {
        self.points += 1;
    }
}

// Transform and lighting.

/// The ToadForce's lighting for `l`, with the lights in camera space
/// by `setup`'s view matrix. The pipeline lights every vertex with
/// the card's arithmetic (`toadforce::raster::light`): the formulas
/// are Direct3D's, the cosines and powers come from the card's own
/// series, which give the same on every host, and a device on that
/// card gets the same colour for a vertex whether the card lit it or
/// the pipeline kept the draw.
fn lighting(l: &Lighting, setup: &Setup, world_view: &Matrix) -> card_light::Lighting {
    let origin = point([0.0; 3], world_view);
    let seven = |light: &&Light| light.law == Law::Light7;
    let lamps = l
        .lights
        .iter()
        .filter(seven)
        .map(|light| match light.kind {
            // A parallel point light shines on every vertex from where
            // it is as seen from the object's origin.
            LIGHT_PARALLELPOINT => {
                let position = point(light.position, &setup.view);
                card_light::Lamp::shining_from(&light.card(), normalize(sub(position, origin)))
            }
            _ => card_light::Lamp::new(&light.card(), &setup.view),
        })
        .collect();
    // Those of a D3DLIGHT or a D3DLIGHT2 shine where the object is.
    let old = l.lights.iter().filter(|light| !seven(light));
    let old = card_light::Old::of(old.map(Light::card), &setup.world, &setup.view);
    let m = &l.material;
    let material = card::Material {
        diffuse: m.diffuse,
        ambient: m.ambient,
        specular: m.specular,
        emissive: m.emissive,
        power: m.power,
    };
    // A vertex without the color a source names has the material's:
    // `Lighting::light` is given the colors the vertex has.
    let own = l.color_vertex;
    card_light::Lighting::of(
        lamps,
        old,
        material,
        [l.ambient[0], l.ambient[1], l.ambient[2]],
        l.specular,
        l.local_viewer,
        l.sources
            .map(|source| card_light::Source::of(source, own, own)),
    )
}

/// Run `input`, of `layout`, through transform, lighting and fog.
pub fn process(setup: &Setup, input: &[Vertex], layout: &Layout) -> Vec<Processed> {
    let coords = setup.made_slots();
    if layout.rhw {
        return input
            .iter()
            .map(|v| transformed(coords, v, layout))
            .collect();
    }
    let mut placer = Placer::of(setup);
    let lighting = setup
        .lighting
        .as_ref()
        .map(|l| lighting(l, setup, &placer.world_view));
    let tween = match setup.blend {
        Some(Blend::Tween(f)) => Some(f),
        _ => None,
    };
    // The normal is worked out for lighting and for the coordinates
    // made from it.
    let lit = setup.lighting.is_some();
    let normal = lit || coords.iter().any(|c| matches!(c.generate, 1 | 3 | 4));
    input
        .iter()
        .map(|v| {
            let tweened;
            let v = match tween {
                Some(f) => {
                    tweened = tween_vertex(v, f);
                    &tweened
                }
                None => v,
            };
            let (world, clip, eye, n) = placer.place(v, normal);
            let n = if setup.normalize { normalize(n) } else { n };
            let mut out = Processed {
                clip,
                tex: std::array::from_fn(|slot| match coords.get(slot) {
                    Some(c) => c.make(layout, v, eye, n, setup.local_viewer),
                    None => [0.0, 0.0, 0.0, 1.0],
                }),
                planes: plane_distances(setup, world),
                ..Processed::default()
            };
            match &lighting {
                Some(l) => {
                    let own = (v.diffuse.map(rgba), v.specular.map(rgba));
                    let [x, y, z, _] = v.position;
                    let (d, s) = l.light(eye, n, [x, y, z], v.normal, own.0, own.1, false);
                    out.diffuse = d;
                    out.specular = s;
                }
                None => {
                    out.diffuse = rgba(v.diffuse.unwrap_or(0xFFFF_FFFF));
                    out.specular = rgba(v.specular.unwrap_or(0xFF00_0000));
                }
            }
            if let Some(f) = &setup.fog {
                let depth = match f.by {
                    FogBy::Depth => eye[2].abs(),
                    FogBy::SignedDepth => eye[2],
                    FogBy::Range => length(eye),
                    FogBy::W => clip[3],
                    FogBy::Zero => 0.0,
                };
                out.specular[3] = if f.by == FogBy::SignedDepth && f.mode == FOG_EXP && depth < 0.0
                {
                    exp_behind_the_eye(f.density, depth)
                } else {
                    fog_factor(f.mode, f.start, f.end, f.density, depth)
                };
            }
            out.code = codes(setup, &out);
            out
        })
        .collect()
}

/// Where a draw's vertices go, with the matrices made once for all of
/// them.
struct Placer<'a> {
    setup: &'a Setup,
    world_view: Matrix,
    all: Matrix,
    normals: [[f32; 3]; 3],
    blended: Option<Blended<'a>>,
}

impl<'a> Placer<'a> {
    fn of(setup: &'a Setup) -> Placer<'a> {
        let world_view = multiply(&setup.world, &setup.view);
        Placer {
            setup,
            world_view,
            all: multiply(&world_view, &setup.projection),
            normals: normal_matrix(&world_view),
            blended: Blended::of(setup),
        }
    }

    /// Where the vertex `v`, tweened already, is in the world, its clip
    /// coordinates, where it is in camera space and, with `normal`, its
    /// normal there.
    fn place(&mut self, v: &Vertex, normal: bool) -> ([f32; 4], [f32; 4], [f32; 3], [f32; 3]) {
        let setup = self.setup;
        if let Some(b) = self.blended.as_mut() {
            let (w, n) = b.place(v, normal);
            let e = transform(w, &setup.view);
            return (w, transform(w, &b.view_projection), [e[0], e[1], e[2]], n);
        }
        let p = [v.position[0], v.position[1], v.position[2], 1.0];
        let n = if normal {
            times(v.normal, &self.normals)
        } else {
            [0.0; 3]
        };
        let eye = point([p[0], p[1], p[2]], &self.world_view);
        (self.world(p), transform(p, &self.all), eye, n)
    }

    /// Where the vertex `v`, tweened already, is in the world and its
    /// clip coordinates: `place` without the camera space, which the
    /// clip status doesn't need.
    fn clip(&mut self, v: &Vertex) -> ([f32; 4], [f32; 4]) {
        if let Some(b) = self.blended.as_mut() {
            let (w, _) = b.place(v, false);
            return (w, transform(w, &b.view_projection));
        }
        let p = [v.position[0], v.position[1], v.position[2], 1.0];
        (self.world(p), transform(p, &self.all))
    }

    /// Where the unblended point `p` is in the world, for the user's
    /// clip planes: left as it is when there are none.
    fn world(&self, p: [f32; 4]) -> [f32; 4] {
        if self.setup.planes.is_empty() {
            p
        } else {
            transform(p, &self.setup.world)
        }
    }
}

/// The distances of the point `world` from the user's clip planes.
fn plane_distances(setup: &Setup, world: [f32; 4]) -> [f32; 6] {
    let mut out = [0.0; 6];
    for (d, plane) in out.iter_mut().zip(&setup.planes) {
        *d = plane[0] * world[0] + plane[1] * world[1] + plane[2] * world[2] + plane[3] * world[3];
    }
    out
}

/// What the vertices `input` add to the clip status, worked out without
/// keeping them: the intersection and the union of their clip codes
/// and, with `left_out`, their extents as `extents` gives them. None for
/// no vertices.
pub fn clip_of(
    setup: &Setup,
    input: impl IntoIterator<Item = Vertex>,
    left_out: Option<u32>,
) -> Option<(u32, u32, Option<[f32; 4]>)> {
    let mut placer = Placer::of(setup);
    let tween = match setup.blend {
        Some(Blend::Tween(f)) => Some(f),
        _ => None,
    };
    let mut out: Option<(u32, u32, Option<[f32; 4]>)> = None;
    for v in input {
        let v = match tween {
            Some(f) => tween_vertex(&v, f),
            None => v,
        };
        let (world, clip) = placer.clip(&v);
        let mut p = Processed {
            clip,
            planes: plane_distances(setup, world),
            ..Processed::default()
        };
        p.code = codes(setup, &p);
        let e = left_out.and_then(|codes| extents(setup, std::slice::from_ref(&p), codes));
        out = Some(match out {
            None => (p.code, p.code, e),
            Some((intersection, union, extents)) => (
                intersection & p.code,
                union | p.code,
                merge_extents(extents, e),
            ),
        });
    }
    out
}

/// The extents of transformed vertices at `positions`, their x, y and z:
/// the least and the greatest x, then y. One with a coordinate that isn't
/// finite is left out.
pub fn transformed_extents(positions: impl Iterator<Item = [f32; 3]>) -> Option<[f32; 4]> {
    // The greatest is kept as the least of the negated, so that the four
    // can be one operation of the processor on four floats.
    let mut least = [f32::INFINITY; 4];
    positions.for_each(|[x, y, z]| {
        if x.is_finite() && y.is_finite() && z.is_finite() {
            let at = [x, -x, y, -y];
            least = std::array::from_fn(|i| if least[i] < at[i] { least[i] } else { at[i] });
        }
    });
    let [left, right, top, bottom] = least;
    // Still infinite if all were left out.
    left.is_finite().then_some([left, -right, top, -bottom])
}

/// The rectangle that takes in both `a` and `b`.
pub fn merge_extents(a: Option<[f32; 4]>, b: Option<[f32; 4]>) -> Option<[f32; 4]> {
    match (a, b) {
        (Some(a), Some(b)) => Some([
            a[0].min(b[0]),
            a[1].max(b[1]),
            a[2].min(b[2]),
            a[3].max(b[3]),
        ]),
        (a, None) => a,
        (None, b) => b,
    }
}

/// The vertex `v` tweened by `factor`: its position, and its normal,
/// moved that share of the way to its second ones. A vertex without a
/// second one keeps its first.
fn tween_vertex(v: &Vertex, factor: f32) -> Vertex {
    let mix =
        |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|k| a[k] * (1.0 - factor) + b[k] * factor);
    let mut out = *v;
    if let Some(p2) = v.position2 {
        let p = mix([v.position[0], v.position[1], v.position[2]], p2);
        out.position = [p[0], p[1], p[2], v.position[3]];
    }
    if let Some(n2) = v.normal2 {
        out.normal = mix(v.normal, n2);
    }
    out
}

/// What blending by weights needs while a draw's vertices go through
/// it: the setup's matrices, and the normal matrices of those the
/// vertices use, made when the first one does.
struct Blended<'a> {
    count: usize,
    indexed: bool,
    matrices: &'a [Matrix],
    view: Matrix,
    view_projection: Matrix,
    normals: Vec<Option<[[f32; 3]; 3]>>,
}

impl<'a> Blended<'a> {
    fn of(setup: &'a Setup) -> Option<Blended<'a>> {
        let Some(Blend::Weights {
            count,
            indexed,
            matrices,
        }) = &setup.blend
        else {
            return None;
        };
        if matrices.is_empty() {
            return None;
        }
        Some(Blended {
            count: (*count).min(3),
            indexed: *indexed,
            matrices,
            view: setup.view,
            view_projection: multiply(&setup.view, &setup.projection),
            normals: vec![None; matrices.len()],
        })
    }

    /// The vertex `v` blended: where it is in the world, and with `lit`
    /// its normal in camera space.
    fn place(&mut self, v: &Vertex, lit: bool) -> ([f32; 4], [f32; 3]) {
        let p = [v.position[0], v.position[1], v.position[2], 1.0];
        let n = self.count;
        let mut weights = [0.0f32; 4];
        weights[..n].copy_from_slice(&v.weights[..n]);
        weights[n] = v.weights[..n].iter().fold(1.0, |last, w| last - w);
        let mut world = [0.0f32; 4];
        let mut normal = [0.0f32; 3];
        for (k, &weight) in weights.iter().enumerate().take(self.count + 1) {
            // A matrix of no weight adds nothing.
            if weight == 0.0 {
                continue;
            }
            // An index past the matrices names the last (see `Blend`).
            let m = if self.indexed {
                v.indices[k] as usize
            } else {
                k
            }
            .min(self.matrices.len() - 1);
            let t = transform(p, &self.matrices[m]);
            for (w, t) in world.iter_mut().zip(t) {
                *w += weight * t;
            }
            if lit {
                let view = &self.view;
                let matrix = &self.matrices[m];
                let nm =
                    self.normals[m].get_or_insert_with(|| normal_matrix(&multiply(matrix, view)));
                let n = times(v.normal, nm);
                for (a, n) in normal.iter_mut().zip(n) {
                    *a += weight * n;
                }
            }
        }
        (world, normal)
    }
}

/// The transformed vertex `p` at the clip coordinates `clip` it was
/// transformed from, `planes` its distances from the user's clip planes,
/// so that it is clipped as a vertex the pipeline transforms is: one of
/// a vertex buffer that ProcessVertices clipped. Its colors and texture
/// coordinates stay the buffer's.
pub fn at_clip_coordinates(
    setup: &Setup,
    p: &Processed,
    clip: [f32; 4],
    planes: [f32; 6],
) -> Processed {
    let mut out = Processed {
        clip,
        planes,
        rhw: 0.0,
        tl: false,
        ..*p
    };
    out.code = codes(setup, &out);
    out
}

/// A transformed vertex, as it is, with its sets in the slots that
/// take them: those of `coords`, the slots the setup makes
/// (`Setup::made_slots`).
fn transformed(coords: &[Coord], v: &Vertex, layout: &Layout) -> Processed {
    Processed {
        clip: [v.position[0], v.position[1], v.position[2], 1.0],
        rhw: v.position[3],
        tl: true,
        diffuse: rgba(v.diffuse.unwrap_or(0xFFFF_FFFF)),
        specular: rgba(v.specular.unwrap_or(0xFF00_0000)),
        tex: std::array::from_fn(|slot| match coords.get(slot) {
            Some(c) => c.keep(layout, v),
            None => [0.0, 0.0, 0.0, 1.0],
        }),
        ..Processed::default()
    }
}

/// The planes a vertex is outside of.
pub fn codes(setup: &Setup, p: &Processed) -> u32 {
    if p.tl {
        return 0;
    }
    let [x, y, z, w] = p.clip;
    let b = setup.view_map.bounds;
    let mut code = 0;
    if x < b[0] * w {
        code |= CLIP_LEFT;
    }
    if x > b[1] * w {
        code |= CLIP_RIGHT;
    }
    if y < b[2] * w {
        code |= CLIP_BOTTOM;
    }
    if y > b[3] * w {
        code |= CLIP_TOP;
    }
    if z < b[4] * w {
        code |= CLIP_FRONT;
    }
    if z > b[5] * w {
        code |= CLIP_BACK;
    }
    for (i, &d) in p.planes.iter().enumerate().take(setup.planes.len()) {
        if d < 0.0 {
            code |= CLIP_GEN0 << i;
        }
    }
    code
}

// Primitives.

/// D3DPRIMITIVETYPE.
pub const POINTLIST: u32 = 1;
pub const LINELIST: u32 = 2;
pub const LINESTRIP: u32 = 3;
pub const TRIANGLELIST: u32 = 4;
pub const TRIANGLESTRIP: u32 = 5;
pub const TRIANGLEFAN: u32 = 6;

/// A primitive, by the places of its vertices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prim {
    Point(u32),
    /// The vertices from and to, and the one flat shading takes the
    /// colors of.
    Line(u32, u32, u32),
    /// The vertices in order, the one flat shading takes the colors of,
    /// and the edges wireframe draws (bit 0 the first to the second, 1
    /// the second to the third, 2 the third to the first).
    Triangle([u32; 3], u32, u8),
}

/// The primitives of `kind` that the vertices `order` (places in the
/// vertices) make, or None for a kind there isn't.
pub fn assemble(kind: u32, order: &[u32]) -> Option<Vec<Prim>> {
    let n = order.len();
    let mut out = Vec::new();
    match kind {
        POINTLIST => out.extend(order.iter().map(|&i| Prim::Point(i))),
        LINELIST => out.extend(
            order
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| Prim::Line(c[0], c[1], c[0])),
        ),
        LINESTRIP => out.extend(order.windows(2).map(|c| Prim::Line(c[0], c[1], c[0]))),
        TRIANGLELIST => out.extend(
            order
                .as_chunks::<3>()
                .0
                .iter()
                .map(|c| Prim::Triangle([c[0], c[1], c[2]], c[0], 7)),
        ),
        TRIANGLESTRIP => {
            for i in 0..n.saturating_sub(2) {
                let (a, b, c) = (order[i], order[i + 1], order[i + 2]);
                let v = if i % 2 == 0 { [a, b, c] } else { [b, a, c] };
                out.push(Prim::Triangle(v, a, 7));
            }
        }
        TRIANGLEFAN => {
            for i in 1..n.saturating_sub(1) {
                out.push(Prim::Triangle(
                    [order[0], order[i], order[i + 1]],
                    order[i],
                    7,
                ));
            }
        }
        _ => return None,
    }
    Some(out)
}

/// How many vertices a primitive of `kind` needs at least.
pub fn min_vertices(kind: u32) -> usize {
    match kind {
        POINTLIST => 1,
        LINELIST | LINESTRIP => 2,
        _ => 3,
    }
}

/// What a draw drew.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    pub triangles: u32,
    pub lines: u32,
    pub points: u32,
}

/// A plane of homogeneous clipping, as how far inside it a vertex is
/// (`Plane::distance`). Each kind is one expression of the clip
/// coordinates, `c` a coordinate's index and `k` a constant.
#[derive(Clone, Copy, Debug)]
enum Plane {
    /// clip[c] - k
    Above(usize, f32),
    /// k - clip[c]
    Below(usize, f32),
    /// clip[c] - k * w
    AboveW(usize, f32),
    /// k * w - clip[c]
    BelowW(usize, f32),
    /// The vertex's distance from user clip plane `i`.
    User(usize),
}

impl Plane {
    fn distance(self, p: &Processed) -> f32 {
        match self {
            Plane::Above(c, k) => p.clip[c] - k,
            Plane::Below(c, k) => k - p.clip[c],
            Plane::AboveW(c, k) => p.clip[c] - k * p.clip[3],
            Plane::BelowW(c, k) => k * p.clip[3] - p.clip[c],
            Plane::User(i) => p.planes[i],
        }
    }
}

/// The most clip planes: near, far, the 6 user planes and the guard
/// band's 4.
const MAX_PLANES: usize = 12;

/// The planes a draw clips at (`clip_planes`), kept in place.
type Planes = FixedVec<Plane, MAX_PLANES>;

fn cuts_viewport(setup: &Setup, tl: bool) -> bool {
    setup.clip && (setup.affine == Some(Affine::Viewport) || (!tl && setup.affine.is_some()))
}

/// The planes primitives are clipped at: the near and far planes and
/// the user's when the setup clips, and the guard band always. A
/// transformed vertex's near and far planes are z 0 and 1, as Wine's
/// depth_clamp_test has them on Windows, for a card that limits a
/// depth to its range (`Setup::tl_depth_cut`).
fn clip_planes(setup: &Setup, tl: bool) -> Planes {
    let mut band = setup.guard_band;
    // With affine sampling the cut itself matters: stretching
    // from the original off-screen vertex and then scissoring
    // misses the perspective correction at the viewport edge.
    if cuts_viewport(setup, tl) {
        let m = &setup.view_map;
        band[0] = band[0].max(m.ox + m.bounds[0] * m.sx);
        band[1] = band[1].max(m.oy - m.bounds[3] * m.sy);
        band[2] = band[2].min(m.ox + m.bounds[1] * m.sx);
        band[3] = band[3].min(m.oy - m.bounds[2] * m.sy);
    }
    band_planes(setup, tl, band)
}

fn band_planes(setup: &Setup, tl: bool, band: [f32; 4]) -> Planes {
    let mut planes = Planes::new(Plane::User(0));
    if tl {
        if setup.clip && setup.tl_depth_cut {
            planes.push(Plane::Above(2, 0.0));
            planes.push(Plane::Below(2, 1.0));
        }
        planes.push(Plane::Above(0, band[0]));
        planes.push(Plane::Below(0, band[2]));
        planes.push(Plane::Above(1, band[1]));
        planes.push(Plane::Below(1, band[3]));
        return planes;
    }
    let b = setup.view_map.bounds;
    if setup.clip {
        planes.push(Plane::AboveW(2, b[4]));
        planes.push(Plane::BelowW(2, b[5]));
        for i in 0..setup.planes.len().min(6) {
            planes.push(Plane::User(i));
        }
    } else {
        // Nothing behind the eye can be divided by its w.
        planes.push(Plane::Above(3, 1e-6));
    }
    let g = setup.view_map.guard(band);
    planes.push(Plane::AboveW(0, g[0]));
    planes.push(Plane::BelowW(0, g[1]));
    planes.push(Plane::AboveW(1, g[2]));
    planes.push(Plane::BelowW(1, g[3]));
    planes
}

/// The most vertices a clipped triangle keeps in place: each plane cuts
/// off a corner, adding one vertex at most, as long as the rounding of
/// the distances doesn't make the polygon cross a plane more than twice
/// (`clip_polygon` falls back to `clip_spilled` then).
const MAX_POLYGON: usize = 3 + MAX_PLANES;

/// A convex polygon, each vertex with whether the edge from it to the
/// next is to be drawn in wireframe, kept in place.
type Polygon = FixedVec<(Processed, bool), MAX_POLYGON>;

/// The two polygons a draw clips its triangles between
/// (`clip_polygon`), made once for all of them, when the first needs
/// clipping: each is a few kilobytes.
fn clip_scratch() -> [Polygon; 2] {
    [Polygon::new((Processed::default(), false)); 2]
}

/// Clip the triangle `tri` at `planes`, from one polygon of `scratch`
/// into the other and back: the polygon left. None if a plane would
/// leave more vertices than a polygon has room for: the caller clips
/// the triangle again with `clip_spilled`, which gives the same polygon.
fn clip_polygon<'a>(
    tri: &[(Processed, bool); 3],
    planes: &[Plane],
    scratch: &'a mut [Polygon; 2],
) -> Option<&'a Polygon> {
    let [poly, out] = scratch;
    let (mut poly, mut out) = (poly, out);
    poly.clear();
    poly.extend_from_slice(tri);
    for &plane in planes {
        if poly.is_empty() {
            break;
        }
        let mut d = [0.0f32; MAX_POLYGON];
        for (slot, (v, _)) in d.iter_mut().zip(poly.iter()) {
            *slot = plane.distance(v);
        }
        let d = &d[..poly.len()];
        if d.iter().all(|&d| d >= 0.0) {
            continue;
        }
        // Each vertex inside stays, and each edge across the plane adds
        // the point where it crosses.
        let kept = (0..poly.len())
            .map(|i| {
                let (inside, next) = (d[i] >= 0.0, d[(i + 1) % poly.len()] >= 0.0);
                inside as usize + (inside != next) as usize
            })
            .sum::<usize>();
        if kept > MAX_POLYGON {
            return None;
        }
        out.clear();
        for i in 0..poly.len() {
            let j = (i + 1) % poly.len();
            let (a, edge) = poly[i];
            let (b, _) = poly[j];
            let (da, db) = (d[i], d[j]);
            if da >= 0.0 {
                out.push((a, edge));
                if db < 0.0 {
                    out.push((crossing(&a, &b, da, db), false));
                }
            } else if db >= 0.0 {
                out.push((crossing(&b, &a, db, da), edge));
            }
        }
        // The references swap, not the polygons.
        std::mem::swap(&mut poly, &mut out);
    }
    Some(poly)
}

/// Where the edge from `inside`, at `d_in` from the plane, to
/// `outside`, at `d_out`, crosses it. The crossing is computed from the
/// corner inside, whichever way round the polygon walks the edge, so
/// that two triangles that share the edge (the halves of a quad) get
/// the same vertex there, to the bit, and meet with no gap: an edge
/// cut from its two ends rounds to two points.
fn crossing(inside: &Processed, outside: &Processed, d_in: f32, d_out: f32) -> Processed {
    inside.lerp(outside, d_in / (d_in - d_out))
}

/// `clip_polygon` with no limit on the vertices, for a triangle that
/// rounding makes cross a plane more than twice.
#[cold]
fn clip_spilled(mut poly: Vec<(Processed, bool)>, planes: &[Plane]) -> Vec<(Processed, bool)> {
    for &plane in planes {
        if poly.is_empty() {
            break;
        }
        let d: Vec<f32> = poly.iter().map(|(v, _)| plane.distance(v)).collect();
        if d.iter().all(|&d| d >= 0.0) {
            continue;
        }
        let mut out = Vec::with_capacity(poly.len() + 2);
        for i in 0..poly.len() {
            let j = (i + 1) % poly.len();
            let (a, edge) = poly[i];
            let (b, _) = poly[j];
            let (da, db) = (d[i], d[j]);
            if da >= 0.0 {
                out.push((a, edge));
                if db < 0.0 {
                    out.push((crossing(&a, &b, da, db), false));
                }
            } else if db >= 0.0 {
                out.push((crossing(&b, &a, db, da), edge));
            }
        }
        poly = out;
    }
    poly
}

/// Where a processed vertex is on the screen.
fn screen(setup: &Setup, p: &Processed) -> ScreenVertex {
    let [x, y, z, rhw] = if p.tl {
        [p.clip[0], p.clip[1], p.clip[2], p.rhw]
    } else {
        setup.view_map.screen(p.clip)
    };
    ScreenVertex {
        x,
        y,
        z,
        rhw,
        diffuse: color(p.diffuse),
        specular: color(p.specular),
        tex: std::array::from_fn(|stage| match stage < setup.screen_stages {
            true => setup.coords[stage].sampled(p.tex[stage]),
            false => [0.0, 0.0, 0.0, 1.0],
        }),
    }
}

/// Whether a vertex can be clipped and divided: no NaN or infinity.
fn finite(p: &Processed) -> bool {
    p.clip.iter().all(|c| c.is_finite())
}

/// The screen vertices of a draw's vertices that are inside every plane
/// of their kind, for the triangles `draw` sends whole. Each is made the
/// first time a triangle asks for it: a vertex no such triangle uses,
/// or only triangles outside the view volume do, isn't put on the
/// screen.
struct Screens {
    /// The vertex that `slot[0]` stands for.
    first: usize,
    /// For each vertex from `first` on, `UNSEEN`, `OUTSIDE`, or where in
    /// `made` its screen vertex is.
    slot: Vec<u32>,
    made: Vec<ScreenVertex>,
}

impl Screens {
    const UNSEEN: u32 = u32::MAX;
    const OUTSIDE: u32 = u32::MAX - 1;

    /// The screen vertices for the triangles of `prims` whose corners
    /// are all among the `count` vertices, or None if there is no such
    /// triangle. A draw with fewer corners than vertices can't use them
    /// all: a Direct3D 1 execute buffer draws each TRIANGLE instruction,
    /// often of one or two triangles, over the buffer's whole array of
    /// vertices, so slots for the whole array would cost each draw as
    /// much as the array, however few its triangles. Its slots run from
    /// the lowest of those corners to the highest. Any other draw takes
    /// slots for the whole array, at most three for each of its
    /// primitives, and doesn't pay for a pass over its triangles to find
    /// their span.
    fn for_triangles(prims: &[Prim], count: usize) -> Option<Screens> {
        if prims.len().saturating_mul(3) >= count {
            return prims
                .iter()
                .any(|p| matches!(p, Prim::Triangle(..)))
                .then(|| Screens {
                    first: 0,
                    slot: vec![Self::UNSEEN; count],
                    made: Vec::with_capacity(count),
                });
        }
        let mut span: Option<(u32, u32)> = None;
        let mut triangles = 0;
        for prim in prims {
            let Prim::Triangle(idx, ..) = *prim else {
                continue;
            };
            if idx.iter().any(|&i| i as usize >= count) {
                continue;
            }
            let (lo, hi) = (idx[0].min(idx[1]).min(idx[2]), idx[0].max(idx[1]).max(idx[2]));
            span = Some(span.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
            triangles += 1;
        }
        let (lo, hi) = span?;
        let len = (hi - lo) as usize + 1;
        Some(Screens {
            first: lo as usize,
            slot: vec![Self::UNSEEN; len],
            made: Vec::with_capacity(len.min(3 * triangles)),
        })
    }

    /// The screen vertex of `verts[i]`, if it has a place (`finite`) and
    /// is inside every plane of `planes`, those of its kind. `i` is a
    /// corner of a triangle whose corners are all among the vertices
    /// `for_triangles` was given.
    fn get(
        &mut self,
        setup: &Setup,
        verts: &[Processed],
        i: usize,
        planes: &[Plane],
    ) -> Option<ScreenVertex> {
        let at = i - self.first;
        if self.slot[at] == Self::UNSEEN {
            let v = &verts[i];
            self.slot[at] = if finite(v) && planes.iter().all(|p| p.distance(v) >= 0.0) {
                self.made.push(screen(setup, v));
                (self.made.len() - 1) as u32
            } else {
                Self::OUTSIDE
            };
        }
        match self.slot[at] {
            Self::OUTSIDE => None,
            k => Some(self.made[k as usize]),
        }
    }
}

/// Draw the primitives `prims` of the vertices `verts` on `raster`.
pub fn draw(
    setup: &Setup,
    verts: &[Processed],
    prims: &[Prim],
    raster: &mut dyn Rasterizer,
) -> Drawn {
    let mut drawn = Drawn::default();
    let planes = clip_planes(setup, false);
    let tl_planes = clip_planes(setup, true);
    // Made by `triangle` when a triangle first needs clipping: most draws
    // send all their triangles whole, and an execute buffer makes a draw
    // of every TRIANGLE instruction, of a triangle or two.
    let mut scratch = None;
    let flat = setup.shade == SHADE_FLAT;
    let wraps = setup.wrap != [0; 8];
    let outside = view_volume_mask(setup);
    // A triangle whose corners are of one kind and inside every plane of
    // their kind goes to the card whole, as `triangle` would send it. It
    // is sent from the screen vertices of `whole`, each made the first
    // time a triangle asks for it, so a vertex that several triangles
    // share is put on the screen once for the draw. Flat shading only
    // gives such a triangle's corners the colors of its provoking
    // vertex, which is done on the screen vertices. Wrapping moves a
    // corner's texture coordinates for its triangle, so with it every
    // triangle goes through `triangle`.
    let mut whole = match wraps {
        true => None,
        false => Screens::for_triangles(prims, verts.len()),
    };
    for prim in prims {
        match *prim {
            Prim::Point(i) => {
                let Some(v) = verts.get(i as usize) else {
                    continue;
                };
                let planes = if v.tl { &tl_planes } else { &planes };
                if !finite(v) || planes.iter().any(|p| p.distance(v) < 0.0) {
                    continue;
                }
                raster.point(&screen(setup, v));
                drawn.points += 1;
            }
            Prim::Line(a, b, provoking) => {
                let (Some(va), Some(vb)) = (verts.get(a as usize), verts.get(b as usize)) else {
                    continue;
                };
                let (mut va, mut vb) = (*va, *vb);
                if wraps {
                    match wrap_base(&[va.seen(), vb.seen()]) {
                        0 => vb.wrap(&va, setup),
                        _ => va.wrap(&vb, setup),
                    }
                }
                if flat && let Some(p) = verts.get(provoking as usize) {
                    va.take_flat_colors(p);
                    vb.take_flat_colors(p);
                }
                if line(setup, &va, &vb, &planes, &tl_planes, raster) {
                    drawn.lines += 1;
                }
            }
            Prim::Triangle(idx, provoking, edges) => {
                if idx.iter().any(|&i| i as usize >= verts.len()) {
                    continue;
                }
                let [va, vb, vc] = idx.map(|i| &verts[i as usize]);
                if let Some(whole) = &mut whole
                    && va.tl == vb.tl
                    && vb.tl == vc.tl
                {
                    // All outside one plane of the view volume: nothing
                    // to draw, as `triangle` has it, and no corner is put
                    // on the screen for it.
                    if !va.tl && va.code & vb.code & vc.code & outside != 0 {
                        continue;
                    }
                    let kind = if va.tl { &tl_planes[..] } else { &planes[..] };
                    let corners = idx.map(|i| whole.get(setup, verts, i as usize, kind));
                    if let [Some(a), Some(b), Some(c)] = corners {
                        let mut tri = [a, b, c];
                        if flat && let Some(p) = verts.get(provoking as usize) {
                            let diffuse = color(p.diffuse);
                            for (s, v) in tri.iter_mut().zip([va, vb, vc]) {
                                s.diffuse = diffuse;
                                s.specular = color(v.flat_specular(p));
                            }
                        }
                        let edge = |k: usize| edges >> k & 1 != 0;
                        screened(setup, &tri, edge, raster, &mut drawn);
                        continue;
                    }
                }
                let mut tri = idx.map(|i| verts[i as usize]);
                if wraps {
                    // The highest of the triangle's vertices on the
                    // screen, as the card has it.
                    let first = wrap_base(&tri.map(|t| t.seen()));
                    let base = tri[first];
                    for (k, t) in tri.iter_mut().enumerate() {
                        if k != first {
                            t.wrap(&base, setup);
                        }
                    }
                }
                if flat && let Some(p) = verts.get(provoking as usize) {
                    for t in tri.iter_mut() {
                        t.take_flat_colors(p);
                    }
                }
                let planes = [&planes[..], &tl_planes[..]];
                triangle(setup, tri, edges, planes, &mut scratch, raster, &mut drawn);
            }
        }
    }
    drawn
}

/// Draw a line from `a` to `b`, clipped: whether any of it was drawn.
fn line(
    setup: &Setup,
    a: &Processed,
    b: &Processed,
    planes: &[Plane],
    tl_planes: &[Plane],
    raster: &mut dyn Rasterizer,
) -> bool {
    if !finite(a) || !finite(b) {
        return false;
    }
    let ([a, b], tl) = one_kind(setup, [*a, *b]);
    let planes = if tl { tl_planes } else { planes };
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for plane in planes {
        let (da, db) = (plane.distance(&a), plane.distance(&b));
        if da < 0.0 && db < 0.0 {
            return false;
        }
        if da < 0.0 {
            t0 = t0.max(da / (da - db));
        } else if db < 0.0 {
            t1 = t1.min(da / (da - db));
        }
    }
    if t0 > t1 {
        return false;
    }
    let (ca, cb) = (a.lerp(&b, t0), a.lerp(&b, t1));
    raster.line(&[screen(setup, &ca), screen(setup, &cb)]);
    true
}

/// The vertices of a primitive as all of one kind, and whether they are
/// transformed ones. A primitive that mixes transformed vertices with
/// vertices at clip coordinates (an execute buffer's, or a vertex
/// buffer's that ProcessVertices kept) is clipped at the view volume,
/// its transformed vertices taken back to the clip coordinates the
/// viewport puts where they are: a vertex behind the eye has no screen
/// position it could be clipped on the screen from. Only when a
/// transformed vertex has no such coordinates (`ViewMap::clip`) is the
/// primitive clipped on the screen.
fn one_kind<const N: usize>(setup: &Setup, verts: [Processed; N]) -> ([Processed; N], bool) {
    let tl = verts.iter().filter(|v| v.tl).count();
    if tl == 0 || tl == N {
        return (verts, tl != 0);
    }
    let clip = verts.map(|v| as_clip(setup, &v));
    if clip.iter().all(Option::is_some) {
        return (clip.map(Option::unwrap_or_default), false);
    }
    (verts.map(|v| as_tl(setup, &v)), true)
}

/// A transformed vertex at the clip coordinates that the viewport puts
/// where it is, if it has them. Its rhw is 1/w, so the screen position
/// gives w back with its sign: a vertex behind the eye has a negative w,
/// and its clip coordinates clip like any other. It is on the user's
/// clip planes, not outside them: transformed vertices aren't clipped at
/// them.
fn as_clip(setup: &Setup, p: &Processed) -> Option<Processed> {
    if !p.tl {
        return Some(*p);
    }
    let [x, y, z, _] = p.clip;
    let clip = setup.view_map.clip([x, y, z, p.rhw])?;
    let out = at_clip_coordinates(setup, p, clip, [0.0; 6]);
    finite(&out).then_some(out)
}

/// A vertex as a transformed one, for a primitive that mixes them and
/// can't be clipped at the view volume.
fn as_tl(setup: &Setup, p: &Processed) -> Processed {
    if p.tl {
        return *p;
    }
    let s = setup.view_map.screen(p.clip);
    Processed {
        clip: [s[0], s[1], s[2], 1.0],
        rhw: s[3],
        tl: true,
        ..*p
    }
}

/// The planes of the view volume (D3DCLIP_) a triangle at clip
/// coordinates isn't drawn for when all its corners are outside one of
/// them. With no clipping, depth past the near and far planes is
/// clamped, and only the sides count.
fn view_volume_mask(setup: &Setup) -> u32 {
    match setup.clip {
        true => u32::MAX,
        false => CLIP_LEFT | CLIP_RIGHT | CLIP_TOP | CLIP_BOTTOM,
    }
}

/// Draw the triangle `tri`, clipped at `planes` (those of vertices at
/// clip coordinates, and those of transformed ones) between the
/// polygons of `scratch`, made the first time a triangle needs them.
fn triangle(
    setup: &Setup,
    tri: [Processed; 3],
    edges: u8,
    [planes, tl_planes]: [&[Plane]; 2],
    scratch: &mut Option<[Polygon; 2]>,
    raster: &mut dyn Rasterizer,
    drawn: &mut Drawn,
) {
    if !tri.iter().all(finite) {
        return;
    }
    let (tri, tl) = one_kind(setup, tri);
    // All outside one plane of the view volume: nothing to draw.
    let mask = view_volume_mask(setup);
    if !tl && tri[0].code & tri[1].code & tri[2].code & mask != 0 {
        return;
    }
    let corners = [
        (tri[0], edges & 1 != 0),
        (tri[1], edges & 2 != 0),
        (tri[2], edges & 4 != 0),
    ];
    let planes = if tl { tl_planes } else { planes };
    // Most triangles are inside every plane, which leaves them whole.
    // The planes before the first with a corner outside it leave the
    // triangle as it is, so clipping starts at that one.
    let inside = |p: &Plane| corners.iter().all(|(v, _)| p.distance(v) >= 0.0);
    let Some(first) = planes.iter().position(|p| !inside(p)) else {
        polygon(setup, &corners, raster, drawn);
        return;
    };
    let mut clipped = |planes: &[Plane], raster: &mut dyn Rasterizer, drawn: &mut Drawn| {
        match clip_polygon(&corners, planes, scratch.get_or_insert_with(clip_scratch)) {
            Some(poly) => polygon(setup, poly, raster, drawn),
            None => {
                let spilled = clip_spilled(corners.to_vec(), planes);
                polygon(setup, &spilled, raster, drawn)
            }
        }
    };
    let before = drawn.triangles;
    let area = clipped(&planes[first..], raster, drawn);
    // GetStats counted triangles surviving the guard band. A viewport
    // cut can hide one or collapse it onto an edge, losing its winding
    // and defeating the cull test. Recover the old count in either case.
    if (before == drawn.triangles || area == 0.0) && cuts_viewport(setup, tl) {
        drawn.triangles = before;
        let guard = band_planes(setup, tl, setup.guard_band);
        clipped(&guard, &mut Counter::default(), drawn);
    }
}

/// Twice the area of the polygon of `n` corners on the screen, each the
/// x and y `at` gives: above 0 for a clockwise one. Every caller that
/// culls goes by this sum, in this order, so a triangle is culled or
/// drawn the same whichever path it takes to the card.
pub fn area(n: usize, at: impl Fn(usize) -> (f32, f32)) -> f32 {
    let mut area = 0.0;
    for i in 0..n {
        let (a, b) = (at(i), at((i + 1) % n));
        area += a.0 * b.1 - b.0 * a.1;
    }
    area
}

/// Whether D3DRENDERSTATE_CULLMODE `cull` culls a polygon of `area`.
pub fn culled(cull: u32, area: f32) -> bool {
    match cull {
        CULL_CW => area > 0.0,
        CULL_CCW => area < 0.0,
        _ => false,
    }
}

/// Whether a transformed vertex at `x`, `y` and `z` is inside every
/// plane `clip_planes` gives transformed vertices with `setup`, and has
/// a place there at all (`finite`), as `triangle` tests a corner: a
/// triangle of such vertices goes to the card whole. Made once for a
/// draw, with the planes `triangle` clips its transformed vertices at,
/// and asked for each vertex.
pub fn tl_inside(setup: &Setup) -> impl FnMut([f32; 3]) -> bool {
    let planes = clip_planes(setup, true);
    let mut p = Processed {
        tl: true,
        ..Processed::default()
    };
    move |[x, y, z]| {
        p.clip = [x, y, z, 1.0];
        finite(&p) && planes.iter().all(|plane| plane.distance(&p) >= 0.0)
    }
}

/// Draw the clipped polygon `poly` of a triangle, as the fill mode says,
/// unless it is culled. Return its signed double area.
fn polygon(
    setup: &Setup,
    poly: &[(Processed, bool)],
    raster: &mut dyn Rasterizer,
    drawn: &mut Drawn,
) -> f32 {
    if poly.len() < 3 {
        return 0.0;
    }
    let mut kept = [ScreenVertex::default(); MAX_POLYGON];
    let spilled: Vec<ScreenVertex>;
    let screens = if poly.len() <= MAX_POLYGON {
        for (s, (v, _)) in kept.iter_mut().zip(poly) {
            *s = screen(setup, v);
        }
        &kept[..poly.len()]
    } else {
        spilled = poly.iter().map(|(v, _)| screen(setup, v)).collect();
        &spilled[..]
    };
    screened(setup, screens, |i| poly[i].1, raster, drawn)
}

/// The larger change of the polygon's depth from a pixel to the next, across
/// or down. It is that of its largest triangle; 0 for one with no area.
fn slope(screens: &[ScreenVertex]) -> f32 {
    let side = |i: usize| {
        let (a, b) = (&screens[0], &screens[i]);
        let across = b.x as f64 - a.x as f64;
        (across, b.y as f64 - a.y as f64, b.z as f64 - a.z as f64)
    };
    let mut largest = (0.0, 0.0);
    for i in 1..screens.len().saturating_sub(1) {
        let ((x1, y1, z1), (x2, y2, z2)) = (side(i), side(i + 1));
        let area = x1 * y2 - x2 * y1;
        if area.abs() > largest.0 {
            let (dx, dy) = ((z1 * y2 - z2 * y1) / area, (z2 * x1 - z1 * x2) / area);
            largest = (area.abs(), dx.abs().max(dy.abs()));
        }
    }
    largest.1 as f32
}

/// Draw the polygon of a triangle whose corners are `screens`, on the
/// screen, as the fill mode says, unless it is culled. `edge` tells
/// whether the edge from a corner to the next is drawn in wireframe.
/// Return the signed double area used for culling.
fn screened(
    setup: &Setup,
    screens: &[ScreenVertex],
    edge: impl Fn(usize) -> bool,
    raster: &mut dyn Rasterizer,
    drawn: &mut Drawn,
) -> f32 {
    let area = area(screens.len(), |i| (screens[i].x, screens[i].y));
    if culled(setup.cull, area) {
        return area;
    }
    if setup.vertex_bias == (0.0, 0.0) {
        emit(setup, screens, edge, raster, drawn);
    } else {
        emit_biased(setup, screens, edge, raster, drawn);
    }
    area
}

/// `emit` with the corners nearer by `Setup::vertex_bias`.
#[inline(never)]
fn emit_biased(
    setup: &Setup,
    screens: &[ScreenVertex],
    edge: impl Fn(usize) -> bool,
    raster: &mut dyn Rasterizer,
    drawn: &mut Drawn,
) {
    let (depth, factor) = setup.vertex_bias;
    // A slope past `f32`'s range times a factor of 0 would be no number.
    let by = match factor {
        0.0 => depth,
        _ => depth + factor * slope(screens),
    };
    let nearer = |v: &ScreenVertex| {
        // The near or far plane's cut can round a corner to just past the
        // range, where `raster::nearer` leaves it. A card that limits a
        // depth has that corner at the range's end, so it moves from there.
        let z = match setup.tl_depth_cut {
            true => v.z.clamp(0.0, 1.0),
            false => v.z,
        };
        ScreenVertex {
            z: crate::toadforce::raster::nearer(z, by),
            ..*v
        }
    };
    if screens.len() > MAX_POLYGON {
        let moved: Vec<ScreenVertex> = screens.iter().map(nearer).collect();
        return emit(setup, &moved, edge, raster, drawn);
    }
    let mut moved = [ScreenVertex::default(); MAX_POLYGON];
    for (to, from) in moved.iter_mut().zip(screens) {
        *to = nearer(from);
    }
    emit(setup, &moved[..screens.len()], edge, raster, drawn);
}

/// Draw the polygon of a triangle whose corners are `screens` as the fill
/// mode says, with `edge` as `screened` has it.
#[inline(always)]
fn emit(
    setup: &Setup,
    screens: &[ScreenVertex],
    edge: impl Fn(usize) -> bool,
    raster: &mut dyn Rasterizer,
    drawn: &mut Drawn,
) {
    match setup.fill {
        FILL_POINT => {
            for v in screens {
                raster.point(v);
                drawn.points += 1;
            }
        }
        FILL_WIREFRAME => {
            for i in 0..screens.len() {
                if edge(i) {
                    raster.line(&[screens[i], screens[(i + 1) % screens.len()]]);
                    drawn.lines += 1;
                }
            }
        }
        _ => {
            for i in 1..screens.len() - 1 {
                raster.triangle(&[screens[0], screens[i], screens[i + 1]]);
            }
            drawn.triangles += 1;
        }
    }
}

/// The planes all of `verts` are outside of, and those any is: for the
/// clip status.
pub fn clip_union(verts: &[Processed]) -> (u32, u32) {
    let mut union = 0;
    let mut intersection = if verts.is_empty() { 0 } else { u32::MAX };
    for v in verts {
        union |= v.code;
        intersection &= v.code;
    }
    (intersection, union)
}

/// The bounding rectangle of the vertices on the screen: x from, to, y
/// from, to. The ones with a code of `left_out` don't count. Those of
/// D3DCLIP_FRONT and BACK take in every one behind the eye: without them
/// such a vertex counts where the division by its w puts it, and one with
/// a w of 0 past the viewport's edge.
pub fn extents(setup: &Setup, verts: &[Processed], left_out: u32) -> Option<[f32; 4]> {
    let mut e: Option<[f32; 4]> = None;
    for v in verts.iter().filter(|v| v.code & left_out == 0 && finite(v)) {
        // Where `screen` puts it, without its colors and coordinates.
        let (x, y) = if v.tl {
            (v.clip[0], v.clip[1])
        } else {
            let [x, y, ..] = setup.view_map.screen(v.clip);
            (x, y)
        };
        e = merge_extents(e, Some([x, x, y, y]));
    }
    e
}

/// The bounding rectangle of the corners that clipping, at the user's
/// planes too, gives the primitives `prims` in place of the vertices with
/// a code of `left_out` (`clip_status::left_out`), which count in the clip
/// status's extents as the vertices kept do. Transformed vertices are cut
/// at the viewport's sides alone, on the screen. An execute buffer's array
/// may hold both kinds, so each primitive goes by its own vertices. A
/// corner past the viewport's edge counts on it.
pub fn cut_extents(
    setup: &Setup,
    verts: &[Processed],
    prims: &[Prim],
    left_out: u32,
) -> Option<[f32; 4]> {
    let view = setup.view_map.rectangle();
    let b = setup.view_map.bounds;
    // How far inside of the side `side` or of the user's plane 6 before it
    // `p` is, in the order of their codes' bits, for a primitive of
    // transformed vertices (`tl`) or of others. A point has its place and
    // its distances from the planes.
    type Point = ([f32; 4], [f32; 6]);
    let inside = |tl: bool, ([x, y, z, w], planes): Point, side: usize| match (side, tl) {
        (0, true) => x - view[0],
        (1, true) => view[1] - x,
        (2, true) => y - view[2],
        (3, true) => view[3] - y,
        (_, true) => 0.0,
        (0, _) => x - b[0] * w,
        (1, _) => b[1] * w - x,
        (2, _) => b[3] * w - y,
        (3, _) => y - b[2] * w,
        (4, _) => z - b[4] * w,
        (5, _) => b[5] * w - z,
        _ => planes[side - 6],
    };
    let sides = (0..12usize).filter(|side| left_out >> side & 1 != 0);
    let vertex = |i: u32| verts.get(i as usize).filter(|v| finite(v));
    let mut e = None;
    // Each corner, and whether a cut made it.
    let (mut corners, mut next) = (Vec::new(), Vec::new());
    for prim in prims {
        let ([i, j, k], n) = match *prim {
            Prim::Point(_) => continue,
            Prim::Line(a, b, _) => ([a, b, b], 2),
            Prim::Triangle(v, ..) => (v, 3),
        };
        let (Some(p), Some(q), Some(r)) = (vertex(i), vertex(j), vertex(k)) else {
            continue;
        };
        let (points, tl) = if p.tl == q.tl && q.tl == r.tl {
            ([p, q, r].map(|v| (v.clip, v.planes)), p.tl)
        } else {
            let (v, tl) = one_kind(setup, [*p, *q, *r]);
            (v.map(|v| (v.clip, v.planes)), tl)
        };
        // Wholly past one side, it isn't drawn, so nothing cuts it at
        // another: the probe's `left, one in front`.
        if !tl && p.code & q.code & r.code != 0 {
            continue;
        }
        // Most have every corner inside, and nothing to cut.
        let outside = |&p: &Point| sides.clone().any(|side| inside(tl, p, side) < 0.0);
        if !points.iter().any(outside) {
            continue;
        }
        corners.clear();
        corners.extend(points[..n].iter().map(|&p| (p, false)));
        for side in sides.clone() {
            next.clear();
            for (i, &(a, made)) in corners.iter().enumerate() {
                let b = corners[(i + 1) % corners.len()].0;
                let (da, db) = (inside(tl, a, side), inside(tl, b, side));
                if da >= 0.0 {
                    next.push((a, made));
                }
                if (da < 0.0) != (db < 0.0) {
                    let t = da / (da - db);
                    let between = |a: f32, b: f32| a + (b - a) * t;
                    let clip = std::array::from_fn(|k| between(a.0[k], b.0[k]));
                    let planes = std::array::from_fn(|k| between(a.1[k], b.1[k]));
                    next.push(((clip, planes), true));
                }
            }
            std::mem::swap(&mut corners, &mut next);
        }
        for &((p, _), _) in corners.iter().filter(|c| c.1) {
            let [x, y, ..] = if tl { p } else { setup.view_map.screen(p) };
            if x.is_finite() && y.is_finite() {
                // `+ 0.0` makes a -0 a 0.
                let x = x.max(view[0]).min(view[1]) + 0.0;
                let y = y.max(view[2]).min(view[3]) + 0.0;
                e = merge_extents(e, Some([x, x, y, y]));
            }
        }
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A triangle comes nearer by the bias's depth and its share of the
    /// slope (`fixtures/probe-d3d7-zbias`), drawn as its edges or filled,
    /// where a line of the program's own stays.
    #[test]
    fn a_triangle_comes_nearer_by_its_slope() {
        let at = |x: f32, y: f32| Processed {
            tl: true,
            clip: [x, y, 0.5 + x / 1024.0 - y / 256.0, 1.0],
            rhw: 1.0,
            ..Processed::default()
        };
        let verts = [at(0.0, 0.0), at(16.0, 0.0), at(0.0, 16.0)];
        let setup = Setup {
            cull: CULL_NONE,
            fill: FILL_WIREFRAME,
            vertex_bias: (0.125, 4.0),
            ..Setup::default()
        };
        let mut r = Recorder::default();
        draw(
            &setup,
            &verts,
            &assemble(TRIANGLELIST, &[0, 1, 2]).unwrap(),
            &mut r,
        );
        let nearer = 0.125 + 4.0 / 256.0;
        let depths: Vec<f32> = r.lines.iter().map(|l| l[0].z).collect();
        assert_eq!(depths, verts.map(|v| v.clip[2] - nearer));
        let mut r = Recorder::default();
        draw(
            &setup,
            &verts,
            &assemble(LINELIST, &[0, 1]).unwrap(),
            &mut r,
        );
        assert_eq!(r.lines[0].map(|v| v.z), [0.5, 0.5 + 16.0 / 1024.0]);
        let filled = Setup { fill: 3, ..setup };
        let mut r = Recorder::default();
        draw(
            &filled,
            &verts,
            &assemble(TRIANGLELIST, &[0, 1, 2]).unwrap(),
            &mut r,
        );
        assert_eq!(r.triangles[0].map(|v| v.z), verts.map(|v| v.clip[2] - nearer));
    }

    /// A triangle cut at the edge of the guard band has one offset for all
    /// its pieces, and no part of one goes past the range's ends. One with
    /// an endless slope and a factor of 0 keeps a depth that is a number.
    #[test]
    fn a_cut_triangle_has_one_bias_kept_to_the_range() {
        let at = |x: f32, y: f32, z: f32| Processed {
            tl: true,
            clip: [x, y, z, 1.0],
            rhw: 1.0,
            ..Processed::default()
        };
        let drawn_with = |vertex_bias, verts: &[Processed; 3]| {
            let setup = Setup {
                cull: CULL_NONE,
                guard_band: [0.0, 0.0, 64.0, 64.0],
                vertex_bias,
                ..Setup::default()
            };
            let mut r = Recorder::default();
            let prims = assemble(TRIANGLELIST, &[0, 1, 2]).unwrap();
            draw(&setup, verts, &prims, &mut r);
            r.triangles
        };
        // The depth is 1/2 + x / 1024 - y / 512.
        let slanted = [
            at(-32.0, 0.0, 0.46875),
            at(96.0, 0.0, 0.59375),
            at(32.0, 48.0, 0.4375),
        ];
        let plain = drawn_with((0.0, 0.0), &slanted);
        assert!(plain.len() > 1, "it is cut into pieces");
        for (a, b) in plain.iter().zip(drawn_with((0.0, 8.0), &slanted)) {
            assert_eq!(a.map(|v| v.z - 8.0 / 512.0), b.map(|v| v.z));
        }
        for (bias, end) in [((1.0, 0.0), 0.0), ((-1.0, 0.0), 1.0)] {
            let moved = drawn_with(bias, &slanted);
            assert!(moved.iter().flatten().all(|v| v.z == end), "{bias:?}");
        }
        let thin = f32::MIN_POSITIVE;
        let steep = [at(0.0, 0.0, 0.25), at(thin, 0.0, 0.5), at(0.0, 9.0, 0.25)];
        let moved = drawn_with((0.125, 0.0), &steep);
        assert!(moved.iter().flatten().all(|v| v.z == 0.125 || v.z == 0.375));
    }

    /// A corner that the near or far plane's cut rounds to just past the
    /// range moves with the others on a card that limits a depth to it. A
    /// ToadForce drops the pixels there by the depth without a bias, so for
    /// it the corner stays.
    #[test]
    fn a_corner_cut_just_past_the_range_has_the_bias_too() {
        let at = |x: f32, y: f32, z: f32| ScreenVertex {
            x,
            y,
            z,
            ..ScreenVertex::default()
        };
        let past = 1.0 + 1e-6;
        let corners = [at(0.0, 0.0, -1e-6), at(8.0, 0.0, 0.5), at(0.0, 8.0, past)];
        let drawn_with = |depth: f32, tl_depth_cut: bool| {
            let setup = Setup {
                cull: CULL_NONE,
                vertex_bias: (depth, 0.0),
                tl_depth_cut,
                ..Setup::default()
            };
            let mut r = Recorder::default();
            screened(&setup, &corners, |_| true, &mut r, &mut Drawn::default());
            r.triangles[0].map(|v| v.z)
        };
        assert_eq!(drawn_with(-0.25, true), [0.25, 0.75, 1.0]);
        assert_eq!(drawn_with(0.25, true), [0.0, 0.25, 0.75]);
        assert_eq!(drawn_with(0.25, false), [-1e-6, 0.25, past]);
    }

    #[derive(Default)]
    struct Recorder {
        triangles: Vec<[ScreenVertex; 3]>,
        lines: Vec<[ScreenVertex; 2]>,
        points: Vec<ScreenVertex>,
    }

    impl Rasterizer for Recorder {
        fn triangle(&mut self, v: &[ScreenVertex; 3]) {
            self.triangles.push(*v);
        }
        fn line(&mut self, v: &[ScreenVertex; 2]) {
            self.lines.push(*v);
        }
        fn point(&mut self, v: &ScreenVertex) {
            self.points.push(*v);
        }
    }

    fn vertex(x: f32, y: f32, z: f32) -> Vertex {
        Vertex {
            position: [x, y, z, 1.0],
            ..Vertex::default()
        }
    }

    /// A matrix that is 0 but for `set`: each a place and its number.
    fn sparse(set: &[(usize, f32)]) -> Matrix {
        let mut m = [0.0; 16];
        for &(at, n) in set {
            m[at] = n;
        }
        m
    }

    #[test]
    fn a_slot_takes_a_set_or_what_is_made_from_the_vertex() {
        // XYZ, a normal and one set of two coordinates.
        let layout = Layout::of(0x002 | 0x010 | 0x100).unwrap();
        let mut v = vertex(1.0, 2.0, 4.0);
        v.normal = [0.0, 0.0, -1.0];
        v.tex[0] = [0.25, 0.75, 0.0, 0.0];
        // The view moves the vertex 1 along x. The texture matrix
        // doubles what goes in and adds its fourth number, which is the
        // 1 after a position's three: a set of two has its 1 in the
        // third place, where this matrix adds nothing.
        let double = sparse(&[
            (0, 2.0),
            (5, 2.0),
            (10, 2.0),
            (12, 1.0),
            (13, 1.0),
            (14, 1.0),
        ]);
        let setup = Setup {
            view: sparse(&[(0, 1.0), (5, 1.0), (10, 1.0), (15, 1.0), (12, 1.0)]),
            coords: [
                Coord::of(0, 0, &double),
                Coord::of(0, 2, &double),
                // The camera-space position, and the normal.
                Coord::of(0x2_0000, 3, &double),
                Coord::of(0x1_0000, 0, &double),
                // A set the vertex doesn't have.
                Coord::of(1, 0, &double),
                Coord::set(5),
                Coord::set(6),
                Coord::set(7),
            ],
            ..Setup::default()
        };
        let p = process(&setup, &[v], &layout)[0];
        assert_eq!(p.tex[0], [0.25, 0.75, 0.0, 1.0]);
        assert_eq!(p.tex[1], [0.5, 1.5, 0.0, 1.0]);
        assert_eq!(p.tex[2], [5.0, 5.0, 9.0, 1.0]);
        assert_eq!(p.tex[3], [0.0, 0.0, -1.0, 1.0]);
        assert_eq!(p.tex[4], [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn a_projected_stage_gives_the_card_its_divisor_last() {
        let m = Setup::default().world;
        // D3DTTFF_COUNT3 | PROJECTED divides by the third, and
        // PROJECTED alone by the fourth.
        assert_eq!(
            Coord::of(0, 3 | 0x100, &m).sampled([2.0, 4.0, 8.0, 1.0]),
            [2.0, 4.0, 0.0, 8.0]
        );
        assert_eq!(
            Coord::of(0, 0x100, &m).sampled([2.0, 4.0, 8.0, 16.0]),
            [2.0, 4.0, 8.0, 16.0]
        );
        assert_eq!(
            Coord::of(0, 3, &m).sampled([2.0, 4.0, 8.0, 16.0]),
            [2.0, 4.0, 8.0, 1.0]
        );
    }

    #[test]
    fn process_vertices_puts_made_coordinates_in_the_set_the_stage_names() {
        let m = Setup::default().world;
        let mut stages: [Coord; 8] = std::array::from_fn(Coord::set);
        // Stage 0 takes set 1 as it is, stage 1 makes set 1 from the
        // position, and stage 2 would make it from the normal.
        stages[0] = Coord::of(1, 0, &m);
        stages[1] = Coord::of(1 | 0x2_0000, 2 | 0x100, &m);
        stages[2] = Coord::of(1 | 0x1_0000, 0, &m);
        let setup = Setup {
            coords: stages,
            ..Setup::default()
        }
        .for_sets();
        assert_eq!(setup.coords[0], Coord::set(0));
        assert_eq!(
            setup.coords[1],
            Coord {
                projected: None,
                ..stages[1]
            }
        );
        assert_eq!(setup.coords[2], Coord::set(2));
    }

    #[test]
    fn a_draw_makes_the_slots_of_its_screen_stages_and_process_vertices_all() {
        // Three sets of two coordinates, on vertices to transform and
        // on transformed ones.
        for fvf in [FVF_XYZ | 0x300, FVF_XYZRHW | 0x300] {
            let layout = Layout::of(fvf).unwrap();
            let mut v = vertex(0.0, 0.0, 0.5);
            for (set, t) in v.tex.iter_mut().take(3).enumerate() {
                *t = [0.25 * set as f32, 0.5, 0.0, 1.0];
            }
            let draw = Setup {
                screen_stages: 2,
                ..Setup::default()
            };
            let p = process(&draw, &[v], &layout)[0];
            assert_eq!(p.tex[1], [0.25, 0.5, 0.0, 1.0], "{fvf:#x}");
            assert_eq!(p.tex[2], [0.0, 0.0, 0.0, 1.0], "{fvf:#x}");
            let p = process(&draw.for_sets(), &[v], &layout)[0];
            assert_eq!(p.tex[2], [0.5, 0.5, 0.0, 1.0], "{fvf:#x}");
        }
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    /// The alpha converted alone is the one in the whole color, at each
    /// byte, halfway between two and next to it, and outside 0 to 1.
    #[test]
    fn the_alpha_alone_is_the_alpha_of_the_color() {
        let halves = (0..=510).map(|i| i as f32 / 510.0);
        let near = halves.flat_map(|v| [v.next_down(), v, v.next_up()]);
        let outside = [-1.0, -0.0, 1.5, f32::INFINITY, f32::NEG_INFINITY, f32::NAN];
        for a in near.chain(outside) {
            let whole = color([0.25, 0.5, 0.75, a]);
            assert_eq!(alpha(a), whole & 0xFF00_0000, "{a}");
        }
        assert_eq!(alpha(0.5), 0x8000_0000);
        assert_eq!(alpha(1.5), 0xFF00_0000);
        assert_eq!(alpha(f32::NAN), 0);
    }

    /// A vertex 8 behind the eye, with linear fog from 2 to 12, isn't
    /// fogged by its depth as it is, and is by that depth's size
    /// (fixtures/probe-d3d7-process-vertices).
    #[test]
    fn fog_by_the_signed_depth_has_none_behind_the_eye() {
        let layout = Layout::of(FVF_XYZ).unwrap();
        let factor = |by: FogBy| {
            let setup = Setup {
                fog: Some(Fog {
                    mode: FOG_LINEAR,
                    start: 2.0,
                    end: 12.0,
                    by,
                    ..Fog::default()
                }),
                ..Setup::default()
            };
            process(&setup, &[vertex(0.0, 0.0, -8.0)], &layout)[0].specular[3]
        };
        assert!(near(factor(FogBy::Depth), 0.4));
        assert_eq!(factor(FogBy::SignedDepth), 1.0);
    }

    #[test]
    fn layouts_of_the_old_vertex_types() {
        let v = Layout::of(FVF_VERTEX).unwrap();
        assert_eq!((v.size, v.normal, v.textures), (32, Some(12), 1));
        let l = Layout::of(FVF_LVERTEX).unwrap();
        assert_eq!(
            (l.size, l.diffuse, l.specular, l.tex[0].0),
            (32, Some(16), Some(20), 24)
        );
        let t = Layout::of(FVF_TLVERTEX).unwrap();
        assert!(t.rhw);
        assert_eq!((t.size, t.diffuse, t.tex[0].0), (32, Some(16), 24));
        assert_eq!(Layout::of(0x6).unwrap().size, 16);
        assert_eq!(Layout::of(0), None);
        assert_eq!(Layout::of(0x002 | 0x900), None);
    }

    #[test]
    fn the_viewport_maps_the_unit_cube() {
        let setup = Setup {
            view_map: ViewMap::dx7(10, 5, 246, 130, -2.0, 4.0),
            ..Setup::default()
        };
        let out = process(
            &setup,
            &[vertex(1.0, 1.0, 1.0), vertex(0.0, 0.0, 0.0)],
            &Layout::of(FVF_XYZ).unwrap(),
        );
        let s = setup.view_map.screen(out[0].clip);
        assert!(near(s[0], 256.0) && near(s[1], 5.0) && near(s[2], 4.0) && near(s[3], 1.0));
        let s = setup.view_map.screen(out[1].clip);
        assert!(near(s[0], 133.0) && near(s[1], 70.0) && near(s[2], -2.0));
    }

    /// What a cut leaves of a triangle counts in the extents: the probe's
    /// `tri xfront`, whose front corner is cut away, and `rhw xleft` and
    /// `tri xboth` on a card without a guard band
    /// (`fixtures/probe-d3d-clip-status/`). The rest is the margin's.
    #[test]
    fn cut_corners_count_in_place_of_the_vertices_outside() {
        use super::super::clip_status;
        let setup = Setup {
            view_map: ViewMap::dx7(0, 0, 64, 64, 0.0, 1.0),
            ..Setup::default()
        };
        let prims = [Prim::Triangle([0, 1, 2], 0, 7)];
        let processed = |rhw: bool, v: [[f32; 3]; 3]| {
            let input = v.map(|[x, y, z]| vertex(x, y, z));
            let fvf = if rhw { FVF_XYZRHW } else { FVF_XYZ };
            process(&setup, &input, &Layout::of(fvf).unwrap())
        };
        let of = |left_out: u32, rhw: bool, v: [[f32; 3]; 3]| {
            let verts = processed(rhw, v);
            (
                extents(&setup, &verts, left_out),
                cut_extents(&setup, &verts, &prims, left_out),
            )
        };
        let (rgb, hal) = (clip_status::DEPTHS, clip_status::SIDES);
        let front = [[-0.75, -0.5, -1.0], [0.5, -0.5, 0.5], [0.0, 0.5, 0.5]];
        let (inside, cut) = of(rgb, false, front);
        assert_eq!(inside, Some([32.0, 48.0, 16.0, 48.0]));
        let cut = cut.unwrap();
        assert!(near(cut[0], 24.0) && near(cut[3], 48.0), "{cut:?}");

        let both = [[-1.5, -0.5, 0.5], [1.5, -0.5, 0.5], [0.0, 0.5, 0.5]];
        let (inside, cut) = of(hal, false, both);
        assert_eq!(inside, Some([32.0, 32.0, 16.0, 16.0]));
        let cut = cut.unwrap();
        assert!(near(cut[0], 0.0) && near(cut[1], 64.0) && near(cut[3], 48.0));
        let left_front = [[-3.0, -0.5, -1.0], [-2.0, -0.5, 0.5], [-2.5, 0.5, 0.5]];
        let (kept, cut) = of(rgb, false, left_front);
        assert_eq!((kept, cut), (Some([-48.0, -32.0, 16.0, 48.0]), None));

        // The user's plane x >= 0 cuts what the left side made: `plane
        // x>=0, EXTENTS on, tri xleft`.
        let mut verts = processed(
            false,
            [[-1.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.0, 0.5, 0.5]],
        );
        for v in &mut verts {
            v.planes[0] = v.clip[0];
        }
        let out = hal | clip_status::PLANES;
        let cut = cut_extents(&setup, &verts, &prims, out).unwrap();
        assert!(near(cut[0], 32.0) && near(cut[3], 48.0), "{cut:?}");
        // A guard band leaves them: nothing is cut.
        let (inside, cut) = of(rgb, false, both);
        assert_eq!((inside, cut), (Some([-16.0, 80.0, 16.0, 48.0]), None));

        let left = [[-16.0, 48.0, 0.5], [48.0, 48.0, 0.5], [32.0, 16.0, 0.5]];
        let (_, cut) = of(hal, true, left);
        let cut = cut.unwrap();
        assert!(near(cut[0], 0.0) && near(cut[3], 48.0), "{cut:?}");

        // An execute buffer that copies some vertices and has Direct3D
        // transform the others has both kinds in its array. The triangle
        // at clip coordinates is cut as it is alone. Taken for places on
        // the screen, they are left of and above the viewport.
        let shown = [[16.0, 48.0, 0.5], [48.0, 48.0, 0.5], [32.0, 16.0, 0.5]];
        let array = [processed(true, shown), processed(false, front)].concat();
        let prims = [
            Prim::Triangle([0, 1, 2], 0, 7),
            Prim::Triangle([3, 4, 5], 3, 7),
        ];
        for left_out in [rgb, hal] {
            let cut = cut_extents(&setup, &array, &prims, left_out);
            assert_eq!(cut, of(left_out, false, front).1);
        }
    }

    /// Where nothing is cut, vertices behind the eye count in the extents
    /// where the division by their w puts them, and one with a w of 0 past
    /// the viewport: the probe's `w, pv behind left T|EXTENTS` and `w, pv
    /// on the eye T|EXTENTS`. A clip leaves them out. The corners of a cut
    /// count in the viewport: `w, tri across` on the RGB device.
    #[test]
    fn vertices_behind_the_eye_count_where_nothing_clips() {
        use super::super::clip_status;
        let setup = Setup {
            projection: [
                1.0,
                0.0,
                0.0,
                0.0, //
                0.0,
                1.0,
                0.0,
                0.0, //
                0.0,
                0.0,
                10.0 / 9.5,
                1.0, //
                0.0,
                0.0,
                -5.0 / 9.5,
                0.0,
            ],
            view_map: ViewMap::dx7(0, 0, 64, 64, 0.0, 1.0),
            ..Setup::default()
        };
        let prims = [Prim::Triangle([0, 1, 2], 0, 7)];
        let place = |v: [[f32; 3]; 3]| {
            let input = v.map(|[x, y, z]| vertex(x, y, z));
            process(&setup, &input, &Layout::of(FVF_XYZ).unwrap())
        };
        let left = place([[-9.0, -1.0, -2.0], [-8.0, -1.0, -2.0], [-8.0, 1.0, -2.0]]);
        assert_eq!(extents(&setup, &left, 0), Some([160.0, 176.0, 16.0, 48.0]));
        assert_eq!(extents(&setup, &left, clip_status::DEPTHS), None);

        let on_eye = place([[-1.0, -1.0, 0.0], [1.0, -1.0, 2.0], [0.0, 1.0, 2.0]]);
        let e = extents(&setup, &on_eye, 0);
        assert_eq!(e, Some([f32::NEG_INFINITY, 48.0, 16.0, f32::INFINITY]));

        let across = place([[-1.0, -1.0, -2.0], [1.0, -1.0, 2.0], [0.0, 1.0, 2.0]]);
        let cut = cut_extents(&setup, &across, &prims, clip_status::DEPTHS).unwrap();
        assert!(near(cut[0], 8.0) && cut[3] == 64.0, "{cut:?}");
    }

    #[test]
    fn a_screen_position_gives_its_clip_coordinates_back() {
        let m = ViewMap::dx7(0, 0, 100, 100, 0.0, 1.0);
        for c in [[0.5, -0.25, 1.0, 2.0], [0.5, -0.25, -1.0, -2.0]] {
            let back = m.clip(m.screen(c)).unwrap();
            assert!((0..4).all(|i| near(back[i], c[i])), "{c:?} {back:?}");
        }
        for rhw in [0.0, f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            assert_eq!(m.clip([1.0, 2.0, 0.5, rhw]), None, "rhw {rhw}");
        }
    }

    #[test]
    fn a_triangle_through_the_near_plane_is_clipped() {
        let setup = Setup {
            view_map: ViewMap::dx7(0, 0, 100, 100, 0.0, 1.0),
            cull: CULL_NONE,
            ..Setup::default()
        };
        let layout = Layout::of(FVF_XYZ).unwrap();
        let verts = process(
            &setup,
            &[
                vertex(-0.5, -0.5, -0.5),
                vertex(0.5, -0.5, 0.5),
                vertex(0.0, 0.5, 0.5),
            ],
            &layout,
        );
        let prims = assemble(TRIANGLELIST, &[0, 1, 2]).unwrap();
        let mut r = Recorder::default();
        let drawn = draw(&setup, &verts, &prims, &mut r);
        assert_eq!(drawn.triangles, 1);
        // A quadrilateral: two triangles, none of their z below 0.
        assert_eq!(r.triangles.len(), 2);
        assert!(r.triangles.iter().flatten().all(|v| v.z >= -1e-6));
    }

    /// A perspective projection, near plane 1 and far plane 10, and a
    /// triangle with a corner behind the eye: its vertices through the
    /// pipeline, and the screen vertices ProcessVertices writes of them,
    /// the last one's from a negative w.
    fn behind_the_eye() -> (Setup, Vec<Processed>, Vec<Processed>) {
        let q = 10.0 / 9.0;
        let setup = Setup {
            view_map: ViewMap::dx7(0, 0, 100, 100, 0.0, 1.0),
            projection: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, q, 1.0, 0.0, 0.0, -q, 0.0,
            ],
            cull: CULL_NONE,
            ..Setup::default()
        };
        let input = [
            vertex(-1.0, -1.0, 2.0),
            vertex(1.0, -1.0, 2.0),
            vertex(0.0, 1.0, -2.0),
        ];
        let direct = process(&setup, &input, &Layout::of(FVF_XYZ).unwrap());
        let written: Vec<Vertex> = direct
            .iter()
            .map(|p| Vertex {
                position: setup.view_map.screen(p.clip),
                ..Vertex::default()
            })
            .collect();
        let tl = process(&setup, &written, &Layout::of(FVF_XYZRHW).unwrap());
        (setup, direct, tl)
    }

    fn in_front(v: &ScreenVertex) -> bool {
        v.z >= -1e-6 && v.rhw > 0.0
    }

    #[test]
    fn processed_vertices_are_clipped_at_their_clip_coordinates() {
        let (setup, direct, tl) = behind_the_eye();
        let kept: Vec<Processed> = tl
            .iter()
            .zip(&direct)
            .map(|(p, d)| at_clip_coordinates(&setup, p, d.clip, d.planes))
            .collect();
        let prims = assemble(TRIANGLELIST, &[0, 1, 2]).unwrap();
        let (mut a, mut b) = (Recorder::default(), Recorder::default());
        draw(&setup, &direct, &prims, &mut a);
        draw(&setup, &kept, &prims, &mut b);
        // Clipped at the near plane: the part in front of the eye, as
        // the untransformed vertices draw it.
        assert!(!a.triangles.is_empty());
        assert_eq!(a.triangles, b.triangles);
        assert!(b.triangles.iter().flatten().all(in_front));
    }

    /// The triangles of `b` are those of `a`, with their vertices close,
    /// and all in front of the eye.
    fn same_triangles(a: &Recorder, b: &Recorder) {
        assert!(!a.triangles.is_empty());
        assert_eq!(a.triangles.len(), b.triangles.len());
        let close = |a: f32, b: f32| (a - b).abs() <= 1e-4 * (1.0 + a.abs());
        for (va, vb) in a
            .triangles
            .iter()
            .flatten()
            .zip(b.triangles.iter().flatten())
        {
            assert!(close(va.x, vb.x) && close(va.y, vb.y), "{va:?} {vb:?}");
            assert!(close(va.z, vb.z) && close(va.rhw, vb.rhw), "{va:?} {vb:?}");
        }
        assert!(b.triangles.iter().flatten().all(in_front));
    }

    #[test]
    fn a_triangle_mixing_screen_and_clip_vertices_is_clipped_at_the_near_plane() {
        // The first corner drawn from its screen position alone, as one
        // the program wrote over: the triangle is still clipped at the
        // near plane, as the untransformed vertices draw it.
        let (setup, direct, tl) = behind_the_eye();
        let mut mixed = vec![tl[0]];
        for (p, d) in tl.iter().zip(&direct).skip(1) {
            mixed.push(at_clip_coordinates(&setup, p, d.clip, d.planes));
        }
        let prims = assemble(TRIANGLELIST, &[0, 1, 2]).unwrap();
        let (mut a, mut b) = (Recorder::default(), Recorder::default());
        draw(&setup, &direct, &prims, &mut a);
        draw(&setup, &mixed, &prims, &mut b);
        same_triangles(&a, &b);
    }

    #[test]
    fn a_corner_behind_the_eye_from_its_screen_position_is_clipped_at_the_near_plane() {
        // The corner behind the eye, drawn from its screen position alone
        // (its rhw is negative), beside two kept at clip coordinates. Its
        // clip coordinates are the ones the viewport maps it from, so the
        // triangle is clipped at the near plane as well.
        let (setup, direct, tl) = behind_the_eye();
        assert!(tl[2].rhw < 0.0);
        let mixed = [
            at_clip_coordinates(&setup, &tl[0], direct[0].clip, direct[0].planes),
            at_clip_coordinates(&setup, &tl[1], direct[1].clip, direct[1].planes),
            tl[2],
        ];
        let prims = assemble(TRIANGLELIST, &[0, 1, 2]).unwrap();
        let (mut a, mut b) = (Recorder::default(), Recorder::default());
        draw(&setup, &direct, &prims, &mut a);
        draw(&setup, &mixed, &prims, &mut b);
        same_triangles(&a, &b);
    }

    #[test]
    fn counterclockwise_triangles_are_culled() {
        let setup = Setup {
            view_map: ViewMap::dx7(0, 0, 100, 100, 0.0, 1.0),
            ..Setup::default()
        };
        let layout = Layout::of(FVF_XYZ).unwrap();
        // Clockwise on the screen: up-left, up-right, down.
        let verts = process(
            &setup,
            &[
                vertex(-0.5, 0.5, 0.5),
                vertex(0.5, 0.5, 0.5),
                vertex(0.0, -0.5, 0.5),
            ],
            &layout,
        );
        let mut r = Recorder::default();
        draw(
            &setup,
            &verts,
            &assemble(TRIANGLELIST, &[0, 1, 2]).unwrap(),
            &mut r,
        );
        assert_eq!(r.triangles.len(), 1);
        let mut r = Recorder::default();
        draw(
            &setup,
            &verts,
            &assemble(TRIANGLELIST, &[0, 2, 1]).unwrap(),
            &mut r,
        );
        assert!(r.triangles.is_empty());
    }

    #[test]
    fn a_directional_light_lights_what_faces_it() {
        let lighting = Lighting {
            lights: vec![Light {
                kind: LIGHT_DIRECTIONAL,
                diffuse: [1.0, 0.5, 0.25, 1.0],
                direction: [0.0, 0.0, 1.0],
                ..Light::default()
            }],
            material: Material {
                diffuse: [1.0, 1.0, 1.0, 0.5],
                ..Material::default()
            },
            ..Lighting::default()
        };
        let setup = Setup {
            lighting: Some(lighting),
            ..Setup::default()
        };
        let mut v = vertex(0.0, 0.0, 0.5);
        v.normal = [0.0, 0.0, -1.0];
        let mut away = v;
        away.normal = [0.0, 0.0, 1.0];
        let out = process(
            &setup,
            &[v, away],
            &Layout::of(FVF_XYZ | FVF_NORMAL).unwrap(),
        );
        assert_eq!(color(out[0].diffuse), 0x80FF_8040);
        assert_eq!(color(out[1].diffuse), 0x8000_0000);
    }

    #[test]
    fn linear_fog_goes_from_start_to_end() {
        assert_eq!(fog_factor(FOG_LINEAR, 10.0, 20.0, 0.0, 15.0), 0.5);
        assert_eq!(fog_factor(FOG_LINEAR, 10.0, 20.0, 0.0, 30.0), 0.0);
        assert_eq!(fog_factor(FOG_EXP, 0.0, 0.0, 0.0, 30.0), 1.0);
        // Windows 98 SE's values for a z of -100 to -300.
        for (z, byte) in [
            (-100.0, 0x7C),
            (-200.0, 0x38),
            (-230.0, 0x80),
            (-300.0, 0x4F),
        ] {
            let factor = exp_behind_the_eye(0.004, z);
            assert_eq!((factor * 255.0).round() as u32, byte, "{z}");
        }
        assert_eq!(exp_behind_the_eye(0.0, -30.0), 1.0);
        // Factors past 32 bits, and one that is infinite.
        assert_eq!(exp_behind_the_eye(1.0 / 15.0, -300.0), 0.0);
        assert_eq!(exp_behind_the_eye(1.0, -300.0), 0.0);
    }

    /// Linear fog asks the start first and the end second, as
    /// Direct3D 7's and 8's vertex pipelines were measured to: fog
    /// that starts where it ends, or after, leaves what is nearer than
    /// its start and fogs the rest whole.
    #[test]
    fn linear_fog_that_starts_where_it_ends_or_after() {
        assert_eq!(fog_factor(FOG_LINEAR, 0.5, 0.5, 0.0, 0.25), 1.0);
        assert_eq!(fog_factor(FOG_LINEAR, 0.5, 0.5, 0.0, 0.5), 0.0);
        assert_eq!(fog_factor(FOG_LINEAR, 0.5, 0.5, 0.0, 0.75), 0.0);
        assert_eq!(fog_factor(FOG_LINEAR, 0.0, 0.0, 0.0, 0.0), 0.0);
        assert_eq!(fog_factor(FOG_LINEAR, 30.0, 12.0, 0.0, 8.0), 1.0);
        assert_eq!(fog_factor(FOG_LINEAR, 30.0, 12.0, 0.0, 20.0), 1.0);
        assert_eq!(fog_factor(FOG_LINEAR, 30.0, 12.0, 0.0, 30.0), 0.0);
        assert_eq!(fog_factor(FOG_LINEAR, 30.0, 12.0, 0.0, 45.0), 0.0);
    }

    #[test]
    fn strips_keep_their_winding() {
        let prims = assemble(TRIANGLESTRIP, &[0, 1, 2, 3]).unwrap();
        assert_eq!(
            prims,
            vec![
                Prim::Triangle([0, 1, 2], 0, 7),
                Prim::Triangle([2, 1, 3], 1, 7)
            ]
        );
    }

    #[test]
    fn flat_shading_takes_the_colors_but_not_the_fog() {
        let setup = Setup {
            shade: SHADE_FLAT,
            cull: CULL_NONE,
            ..Setup::default()
        };
        // Transformed vertices, each its own colors and fog factor.
        let at = |x: f32, y: f32, diffuse: u32, specular: u32| Processed {
            clip: [x, y, 0.5, 1.0],
            rhw: 1.0,
            tl: true,
            diffuse: rgba(diffuse),
            specular: rgba(specular),
            ..Processed::default()
        };
        let verts = [
            at(0.0, 0.0, 0xFFFF_0000, 0x0010_2030),
            at(10.0, 0.0, 0xFF00_FF00, 0x8040_5060),
            at(0.0, 10.0, 0xFF00_00FF, 0xFF70_8090),
        ];
        let mut r = Recorder::default();
        // A fan's triangle takes the colors of its second vertex.
        draw(
            &setup,
            &verts,
            &assemble(TRIANGLEFAN, &[0, 1, 2]).unwrap(),
            &mut r,
        );
        draw(&setup, &verts, &[Prim::Line(0, 2, 0)], &mut r);
        let colors = |v: &[ScreenVertex]| -> Vec<(u32, u32)> {
            v.iter().map(|v| (v.diffuse, v.specular)).collect()
        };
        assert_eq!(
            colors(&r.triangles[0]),
            [
                (0xFF00_FF00, 0x0040_5060),
                (0xFF00_FF00, 0x8040_5060),
                (0xFF00_FF00, 0xFF40_5060),
            ]
        );
        assert_eq!(
            colors(&r.lines[0]),
            [(0xFFFF_0000, 0x0010_2030), (0xFFFF_0000, 0xFF10_2030)]
        );
    }

    #[test]
    fn clipping_in_place_gives_the_polygons_clipping_into_vectors_gave() {
        // The guard band's planes, a near and far plane, and two user
        // planes, against random triangles, most of them across some:
        // `clip_polygon` leaves the same vertices, to the bit, as
        // `clip_spilled`, the version that clips into vectors.
        let mut planes = Planes::new(Plane::User(0));
        for plane in [
            Plane::AboveW(2, 0.0),
            Plane::BelowW(2, 1.0),
            Plane::User(0),
            Plane::User(1),
            Plane::AboveW(0, -1.5),
            Plane::BelowW(0, 1.5),
            Plane::AboveW(1, -1.25),
            Plane::BelowW(1, 1.25),
        ] {
            planes.push(plane);
        }
        let mut seed = 0x2545_F491_u32;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 6.0 - 3.0
        };
        let mut cut = 0;
        let mut scratch = clip_scratch();
        for _ in 0..20_000 {
            let mut vertex = || Processed {
                clip: [next(), next(), next(), next().abs() + 0.1],
                planes: [next(), next(), 0.0, 0.0, 0.0, 0.0],
                diffuse: [next(), next(), next(), next()],
                tex: [[next(), next(), 0.0, 0.0]; 8],
                ..Processed::default()
            };
            let corners = [(vertex(), true), (vertex(), false), (vertex(), true)];
            let spilled = clip_spilled(corners.to_vec(), &planes);
            let poly = clip_polygon(&corners, &planes, &mut scratch).expect("room");
            assert_eq!(format!("{:?}", &poly[..]), format!("{spilled:?}"));
            if format!("{spilled:?}") != format!("{:?}", &corners[..]) {
                cut += 1;
            }
        }
        assert!(cut > 1000, "{cut} cut");
    }

    #[test]
    fn two_triangles_that_share_an_edge_get_the_same_crossing_on_it() {
        // OPENGL32 draws a quad a, b, c, d as the triangles a, b, c and
        // a, c, d: the first walks the diagonal from c to a and the
        // second from a to c. Where the diagonal crosses a plane, both
        // get the same vertex there to the bit, so they meet with no
        // gap (Quake II's damage flash, #3101).
        let planes = [
            (Plane::AboveW(0, -1.5), -1.5f32),
            (Plane::BelowW(0, 1.5), 1.5),
            (Plane::AboveW(1, -1.25), -1.25),
            (Plane::BelowW(1, 1.25), 1.25),
        ];
        let mut seed = 0x9E37_79B9_u32;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32
        };
        let mut scratch = clip_scratch();
        for n in 0..20_000 {
            let (plane, k) = planes[n % planes.len()];
            let axis = n % planes.len() / 2;
            // A vertex `inside(r)` times its w inside the plane (outside
            // if below 0), for a random r from 0 to 1, anywhere along the
            // other axis.
            let mut vertex = |inside: fn(f32) -> f32| {
                let inside = inside(next());
                let w = next() * 4.0 + 0.5;
                let mut clip = [0.0, 0.0, next(), w];
                clip[1 - axis] = (next() * 4.0 - 2.0) * w;
                clip[axis] = (k - k.signum() * inside) * w;
                Processed {
                    clip,
                    diffuse: [next(), next(), next(), next()],
                    tex: [[next() * 100.0, next() * 100.0, 0.0, 1.0]; 8],
                    ..Processed::default()
                }
            };
            // b and d inside the plane, a inside and c outside it, or
            // the other way round.
            let (b, d) = (vertex(|r| r + 0.1), vertex(|r| r + 0.1));
            let (mut a, mut c) = (vertex(|r| r + 0.01), vertex(|r| -(r * 50.0 + 0.01)));
            let a_inside = n % 8 < 4;
            if !a_inside {
                std::mem::swap(&mut a, &mut c);
            }
            let first = [(a, true), (b, true), (c, true)];
            let second = [(a, true), (c, true), (d, true)];
            let one = *clip_polygon(&first, &[plane], &mut scratch).expect("room");
            let two = clip_polygon(&second, &[plane], &mut scratch).expect("room");
            // a inside: [a, b, b-c, c-a] and [a, a-c, c-d, d]. a
            // outside: [a-b, b, c, c-a] and [a-c, c, d, d-a].
            assert_eq!((one.len(), two.len()), (4, 4), "{n}");
            let (x1, x2) = (one[3].0, two[if a_inside { 1 } else { 0 }].0);
            let corners = [a.clip, b.clip, c.clip, d.clip];
            assert!(!corners.contains(&x1.clip), "{n}");
            assert_eq!(format!("{x1:?}"), format!("{x2:?}"), "{n}");
        }
    }

    #[test]
    fn a_quad_far_past_the_guard_band_keeps_its_diagonal_whole() {
        // Quake II's damage flash (#3101): a quad far larger than the
        // screen, its triangles a, b, c and a, c, d each cut at all
        // four planes of the guard band, and the diagonal at two of
        // them or more, each cut from the end the one before left.
        // What is left of the diagonal has the same two ends, to the
        // bit, in both polygons, and no other corner is in both.
        let planes = [
            Plane::AboveW(0, -1.5),
            Plane::BelowW(0, 1.5),
            Plane::AboveW(1, -1.25),
            Plane::BelowW(1, 1.25),
        ];
        let mut scratch = clip_scratch();
        for n in 0..1000 {
            let turn = n as f32 * 0.01;
            let (sin, cos) = turn.sin_cos();
            let (ox, oy) = ((n % 7) as f32 * 0.1 - 0.3, (n % 5) as f32 * 0.1 - 0.2);
            // A corner of a square 80 across in normalized device
            // coordinates, turned and moved a little, at its own w.
            let corner = |x: f32, y: f32, w: f32, i: f32| {
                let (cx, cy) = (x * cos - y * sin + ox, x * sin + y * cos + oy);
                Processed {
                    clip: [cx * w, cy * w, 0.5, w],
                    diffuse: [i * 0.3, 0.7 - i * 0.1, 0.1 + i * 0.2, 1.0],
                    tex: [[i * 13.7 + turn, 5.3 - i * 2.9, 0.0, 1.0]; 8],
                    ..Processed::default()
                }
            };
            let a = corner(-40.0, -40.0, 1.0 + turn, 0.0);
            let b = corner(40.0, -40.0, 2.5, 1.0);
            let c = corner(40.0, 40.0, 0.75 + turn * 0.5, 2.0);
            let d = corner(-40.0, 40.0, 3.0, 3.0);
            let first = [(a, true), (b, true), (c, true)];
            let second = [(a, true), (c, true), (d, true)];
            let one = *clip_polygon(&first, &planes, &mut scratch).expect("room");
            let two = clip_polygon(&second, &planes, &mut scratch).expect("room");
            let key = |v: &Processed| format!("{v:?}");
            let shared = one
                .iter()
                .filter(|s| two.iter().any(|t| key(&s.0) == key(&t.0)))
                .count();
            assert_eq!(shared, 2, "{n}");
        }
    }

    #[test]
    fn affine_sampling_starts_at_a_perspective_correct_viewport_cut() {
        let corner = |x: f32, y: f32, z: f32, rhw: f32, u: f32| {
            let mut p = Processed {
                clip: [x, y, z, 1.0],
                rhw,
                tl: true,
                ..Processed::default()
            };
            p.tex[0] = [u, 1.0 - u, 0.0, 0.0];
            p
        };
        let verts = [
            corner(0.0, 0.0, 0.25, 1.0, 0.0),
            corner(32.0, 0.0, 0.75, 4.0, 1.0),
            corner(0.0, 32.0, 0.25, 1.0, 0.0),
        ];
        let setup = Setup {
            cull: CULL_NONE,
            view_map: ViewMap::dx7(0, 0, 16, 64, 0.0, 1.0),
            affine: Some(Affine::Viewport),
            clip: true,
            ..Setup::default()
        };
        let mut r = Recorder::default();
        let prims = assemble(TRIANGLELIST, &[0, 1, 2]).unwrap();
        draw(&setup, &verts, &prims, &mut r);
        let check = |v: &ScreenVertex| {
            assert!(near(v.tex[0][0], 0.8), "{v:?}");
            assert!(near(v.tex[0][1], 0.2), "{v:?}");
            assert_eq!((v.rhw, v.z), (2.5, 0.5));
        };
        let cut = r.triangles.iter().flatten().find(|v| v.x == 16.0 && v.y == 0.0);
        check(cut.expect("triangle cut on the viewport edge"));

        let setup = Setup {
            affine: Some(Affine::Buffered),
            ..setup
        };
        let mut r = Recorder::default();
        draw(&setup, &verts, &prims, &mut r);
        assert!(r.triangles.iter().flatten().any(|v| v.x == 32.0));
    }

    #[test]
    fn a_transformed_triangle_cut_at_the_guard_band_keeps_its_texture_in_perspective() {
        // A floor's near corner far right of the guard band, as Omikron
        // draws one when the camera is close: rhw 100 times the others'.
        // Every corner of what is left has the coordinates the card would
        // iterate there across the whole triangle: u*rhw and rhw are
        // linear on the screen.
        let corner = |x: f32, y: f32, rhw: f32, u: f32| {
            let mut p = Processed {
                clip: [x, y, 0.5, 1.0],
                rhw,
                tl: true,
                diffuse: [1.0; 4],
                ..Processed::default()
            };
            p.tex[0] = [u, 1.0 - u, 0.0, 0.0];
            p
        };
        let tri = [
            corner(0.0, 0.0, 0.01, 0.0),
            corner(20000.0, 100.0, 1.0, 50.0),
            corner(0.0, 200.0, 0.01, 1.0),
        ];
        let setup = Setup {
            cull: CULL_NONE,
            ..Setup::default()
        };
        let mut r = Recorder::default();
        draw(
            &setup,
            &tri,
            &assemble(TRIANGLELIST, &[0, 1, 2]).unwrap(),
            &mut r,
        );
        assert!(!r.triangles.is_empty());
        // Barycentric weights of a point in the uncut triangle.
        let [a, b, c] = tri.map(|p| (p.clip[0], p.clip[1]));
        let area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
        let weights = |x: f32, y: f32| {
            let wb = ((x - a.0) * (c.1 - a.1) - (c.0 - a.0) * (y - a.1)) / area;
            let wc = ((b.0 - a.0) * (y - a.1) - (x - a.0) * (b.1 - a.1)) / area;
            [1.0 - wb - wc, wb, wc]
        };
        let mut cut = 0;
        for v in r.triangles.iter().flatten() {
            assert!(v.x <= setup.guard_band[2] + 0.01, "{v:?}");
            let w = weights(v.x, v.y);
            let rhw: f32 = (0..3).map(|i| w[i] * tri[i].rhw).sum();
            assert!((v.rhw - rhw).abs() <= 1e-4 * rhw.max(1.0), "{v:?}: rhw {rhw}");
            for k in 0..2 {
                let uw: f32 = (0..3).map(|i| w[i] * tri[i].tex[0][k] * tri[i].rhw).sum();
                let want = uw / rhw;
                assert!((v.tex[0][k] - want).abs() < 1e-3, "{v:?}: {k} {want}");
            }
            cut += (v.x > 1.0) as usize;
        }
        assert!(cut > 0);
    }

    fn translation(x: f32, y: f32, z: f32) -> Matrix {
        let mut m = IDENTITY;
        m[12] = x;
        m[13] = y;
        m[14] = z;
        m
    }

    fn blended(count: usize, indexed: bool, matrices: Vec<Matrix>) -> Setup {
        Setup {
            blend: Some(Blend::Weights {
                count,
                indexed,
                matrices,
            }),
            ..Setup::default()
        }
    }

    #[test]
    fn xyzb_layouts_with_ubyte4_indices() {
        // Max Payne's: XYZB2, LASTBETA_UBYTE4, NORMAL, TEX1.
        let l = Layout::of_d3d8(0x1118).unwrap();
        assert_eq!((l.weights, l.indices, l.normal), (1, Some(16), Some(20)));
        assert_eq!((l.tex[0].0, l.size), (32, 40));
        // XYZB1 with LASTBETA_UBYTE4: no weights, only the indices.
        let l = Layout::of_d3d8(0x1116).unwrap();
        assert_eq!(
            (l.weights, l.indices, l.normal, l.size),
            (0, Some(12), Some(16), 36)
        );
        // XYZB3 without: three weights.
        let l = Layout::of_d3d8(0x00A).unwrap();
        assert_eq!((l.weights, l.indices, l.size), (3, None, 24));
        // Direct3D 7 has no LASTBETA_UBYTE4.
        assert_eq!(Layout::of(0x1118), None);
        assert_eq!(Layout::of_d3d8(0x2118), None);

        let mut bytes = Vec::new();
        for f in [1.0f32, 2.0, 3.0, 0.25] {
            bytes.extend(f.to_le_bytes());
        }
        bytes.extend([7, 200, 0, 0]);
        bytes.extend([0; 20]);
        let v = Layout::of_d3d8(0x1118).unwrap().read(&bytes);
        assert_eq!(v.position, [1.0, 2.0, 3.0, 1.0]);
        assert_eq!((v.weights[0], v.indices), (0.25, [7, 200, 0, 0]));
    }

    #[test]
    fn blending_weighs_the_world_matrices() {
        // Matrix 0 moves x by 2 and matrix 1 by 4. With one weight of
        // 0.25 the second gets 0.75: x = 0.25 * 2 + 0.75 * 4 = 3.5.
        let setup = blended(
            1,
            false,
            vec![translation(2.0, 0.0, 0.0), translation(4.0, 0.0, 0.0)],
        );
        let mut v = vertex(0.0, 1.0, 0.5);
        v.weights[0] = 0.25;
        let out = process(&setup, &[v], &Layout::of_d3d8(0x6).unwrap());
        assert_eq!(out[0].clip, [3.5, 1.0, 0.5, 1.0]);
        // Three weights of 0.25, 0.25 and 0.5 leave none for matrix 3.
        let setup = blended(
            3,
            false,
            (0..4).map(|k| translation(0.0, k as f32, 0.0)).collect(),
        );
        v.weights = [0.25, 0.25, 0.5, 9.0];
        let out = process(&setup, &[v], &Layout::of_d3d8(0xC).unwrap());
        // y = 1 + 0.25 * 0 + 0.25 * 1 + 0.5 * 2.
        assert_eq!(out[0].clip[1], 2.25);
    }

    #[test]
    fn indexed_blending_takes_the_matrices_the_indices_name() {
        let mut matrices = vec![IDENTITY; 256];
        matrices[7] = translation(0.0, 1.0, 0.0);
        matrices[200] = translation(0.0, 3.0, 0.0);
        // The first weight, 0.75, is matrix 200's (the lowest byte's
        // index); the last, 0.25, matrix 7's: y = 0.75 * 3 + 0.25 * 1.
        let setup = blended(1, true, matrices.clone());
        let mut v = vertex(0.0, 0.0, 0.5);
        v.weights[0] = 0.75;
        v.indices = [200, 7, 0, 0];
        let out = process(&setup, &[v], &Layout::of_d3d8(0x1008).unwrap());
        assert_eq!(out[0].clip, [0.0, 2.5, 0.5, 1.0]);
        // D3DVBF_0WEIGHTS: the one matrix the first index names.
        let setup = blended(0, true, matrices);
        v.indices = [7, 200, 0, 0];
        let out = process(&setup, &[v], &Layout::of_d3d8(0x1006).unwrap());
        assert_eq!(out[0].clip, [0.0, 1.0, 0.5, 1.0]);
    }

    #[test]
    fn blended_normals_go_through_each_matrix_and_light_the_vertex() {
        // A light from +x. Matrix 0 turns x to y (90 degrees about z),
        // matrix 1 is the identity: half of each makes the normal (1, 0,
        // 0) into (0.5, 0.5, 0), which lights 0.5 of the diffuse color
        // as it is and 0.707 of it normalized.
        let light = Light {
            kind: LIGHT_DIRECTIONAL,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            direction: [-1.0, 0.0, 0.0],
            ..Light::default()
        };
        let lighting = Lighting {
            lights: vec![light],
            material: Material {
                diffuse: [1.0, 1.0, 1.0, 1.0],
                ..Material::default()
            },
            ..Lighting::default()
        };
        let turn = [
            0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let mut setup = blended(1, false, vec![turn, IDENTITY]);
        let mut v = vertex(0.0, 0.0, 0.5);
        v.normal = [1.0, 0.0, 0.0];
        v.weights[0] = 0.5;
        let layout = Layout::of_d3d8(0x6 | FVF_NORMAL).unwrap();
        setup.lighting = Some(lighting.clone());
        let out = process(&setup, &[v], &layout);
        assert!(near(out[0].diffuse[0], 0.5));
        setup.normalize = true;
        let out = process(&setup, &[v], &layout);
        assert!(near(out[0].diffuse[0], 0.5f32.sqrt()));

        // A normal goes through the inverse transpose: x scaled by 2
        // scales a normal's x by 0.5, which lights 0.5 of the color.
        let mut stretch = IDENTITY;
        stretch[0] = 2.0;
        let mut setup = blended(1, false, vec![stretch, IDENTITY]);
        setup.lighting = Some(lighting);
        v.weights[0] = 1.0;
        let out = process(&setup, &[v], &layout);
        assert!(near(out[0].diffuse[0], 0.5));
    }

    #[test]
    fn tweening_moves_the_factor_of_the_way_to_the_second_position() {
        let setup = Setup {
            blend: Some(Blend::Tween(0.25)),
            ..Setup::default()
        };
        let mut v = vertex(0.0, 1.0, 0.5);
        v.position2 = Some([2.0, 1.0, 0.5]);
        let out = process(&setup, &[v], &Layout::default());
        assert_eq!(out[0].clip, [0.5, 1.0, 0.5, 1.0]);
        // A vertex without a second position stays where it is.
        v.position2 = None;
        let out = process(&setup, &[v], &Layout::default());
        assert_eq!(out[0].clip, [0.0, 1.0, 0.5, 1.0]);
    }

    /// A transformed vertex with a depth outside 0 to 1 is cut by the
    /// setup that clips for a card that limits depth to its range,
    /// and left to the card that leaves such pixels out itself.
    #[test]
    fn transformed_depths_are_cut_only_for_a_card_that_limits_them() {
        for (cut, z) in [(true, -0.25), (true, 1.5), (false, -0.25), (false, 1.5)] {
            let setup = Setup {
                tl_depth_cut: cut,
                ..Setup::default()
            };
            assert!(tl_inside(&setup)([10.0, 10.0, 0.5]));
            assert_eq!(tl_inside(&setup)([10.0, 10.0, z]), !cut, "{cut} {z}");
        }
    }

    /// D3DRENDERSTATE_WRAP0: a coordinate with its bit that is half a
    /// turn or more from that of the triangle's highest vertex goes a
    /// turn towards it, 0 and 1 being the same place.
    #[test]
    fn a_wrapped_texture_coordinate_goes_the_shorter_way_round() {
        let us = |wrap: u8, order: &[u32]| {
            let mut setup = Setup {
                view_map: ViewMap::dx7(0, 0, 100, 100, 0.0, 1.0),
                cull: CULL_NONE,
                ..Setup::default()
            };
            setup.wrap[0] = wrap;
            let at = |x: f32, y: f32, u: f32| {
                let mut v = vertex(x, y, 0.5);
                v.tex[0] = [u, 0.75, 0.0, 1.0];
                v
            };
            let verts = process(
                &setup,
                &[
                    at(-0.5, 0.5, 0.9),
                    at(0.5, 0.5, 0.1),
                    at(0.0, -0.5, 0.5),
                ],
                &Layout::of(FVF_XYZ | 0x100).unwrap(),
            );
            let mut r = Recorder::default();
            draw(
                &setup,
                &verts,
                &assemble(TRIANGLELIST, order).unwrap(),
                &mut r,
            );
            r.triangles[0].map(|v| (v.tex[0][0], v.tex[0][1]))
        };
        // Unwrapped, as the vertices have them.
        assert_eq!(us(0, &[0, 1, 2]), [(0.9, 0.75), (0.1, 0.75), (0.5, 0.75)]);
        // Wrapped in u: 0.1 is nearer 0.9 as 1.1. v has no bit.
        assert_eq!(us(1, &[0, 1, 2]), [(0.9, 0.75), (1.1, 0.75), (0.5, 0.75)]);
        // The highest vertex, and of the two that high the left one,
        // is the one the others are brought near, wherever it comes in
        // the triangle: the one with 0.9 here.
        assert_eq!(us(1, &[1, 0, 2]), [(1.1, 0.75), (0.9, 0.75), (0.5, 0.75)]);
        assert_eq!(us(1, &[2, 1, 0]), [(0.5, 0.75), (1.1, 0.75), (0.9, 0.75)]);
        // v's bit alone leaves u.
        assert_eq!(us(2, &[0, 1, 2]), [(0.9, 0.75), (0.1, 0.75), (0.5, 0.75)]);
    }

    /// The pipeline lights with the ToadForce's arithmetic, so a
    /// vertex has the colours the card gives it, bit for bit.
    #[test]
    fn a_vertex_is_lit_as_a_toadforce_lights_it() {
        let lights = vec![
            Light {
                kind: LIGHT_SPOT,
                diffuse: [0.9, 0.7, 0.5, 1.0],
                specular: [0.3, 0.6, 0.9, 1.0],
                ambient: [0.05, 0.1, 0.15, 1.0],
                position: [0.5, 0.25, -2.0],
                direction: [-0.2, 0.1, 1.0],
                range: 50.0,
                falloff: 1.7,
                attenuation: [0.4, 0.2, 0.1],
                theta: 0.3,
                phi: 2.2,
                law: Law::Light7,
            },
            Light {
                kind: LIGHT_DIRECTIONAL,
                diffuse: [0.2, 0.3, 0.4, 1.0],
                specular: [0.5, 0.5, 0.5, 1.0],
                direction: [0.3, -0.4, 0.8],
                ..Light::default()
            },
        ];
        let material = Material {
            diffuse: [0.8, 0.6, 0.9, 0.7],
            ambient: [0.5, 0.4, 0.3, 1.0],
            specular: [0.9, 0.8, 0.7, 1.0],
            emissive: [0.02, 0.03, 0.04, 1.0],
            power: 12.5,
        };
        let lighting = Lighting {
            lights: lights.clone(),
            material,
            ambient: [0.1, 0.1, 0.2, 1.0],
            specular: true,
            local_viewer: true,
            ..Lighting::default()
        };
        let setup = Setup {
            lighting: Some(lighting),
            ..Setup::default()
        };
        let mut v = vertex(0.3, -0.2, 1.5);
        v.normal = [0.2, -0.3, -0.9];
        let out = process(&setup, &[v], &Layout::of(FVF_XYZ | FVF_NORMAL).unwrap());

        // The card's lighting of the same lights and material.
        let identity = Setup::default().view;
        let card = card_light::Lighting::of(
            lights
                .iter()
                .map(|l| card_light::Lamp::new(&l.card(), &identity))
                .collect(),
            None,
            crate::toadforce::level1::Material {
                diffuse: material.diffuse,
                ambient: material.ambient,
                specular: material.specular,
                emissive: material.emissive,
                power: material.power,
            },
            [0.1, 0.1, 0.2],
            true,
            true,
            [card_light::Source::Material; 4],
        );
        let (eye, n) = ([0.3, -0.2, 1.5], [0.2, -0.3, -0.9]);
        let (diffuse, specular) = card.light(eye, n, eye, n, None, None, false);
        assert_eq!(out[0].diffuse, diffuse);
        assert_eq!(out[0].specular[..3], specular[..3]);
        // Both lights reach it, and the highlight is there.
        assert!(diffuse[0] > 0.2 && specular[0] > 0.0, "{diffuse:?} {specular:?}");
    }

    /// A falloff and a specular power below 0 are raised to as they
    /// are, which brightens, and one of 0 gives the whole light: what
    /// Direct3D 8 does (and Direct3D 7, but for the powers `setup_of`
    /// keeps from the lighting).
    #[test]
    fn a_falloff_or_a_power_below_0_brightens() {
        let lit = |falloff: f32, power: f32| {
            let lighting = Lighting {
                lights: vec![Light {
                    kind: LIGHT_SPOT,
                    diffuse: [0.25; 4],
                    specular: [0.25; 4],
                    position: [0.0, 0.0, -1.0],
                    direction: [0.3, 0.0, 1.0],
                    range: 50.0,
                    falloff,
                    attenuation: [1.0, 0.0, 0.0],
                    theta: 0.2,
                    phi: 3.0,
                    ..Light::default()
                }],
                material: Material {
                    diffuse: [1.0; 4],
                    specular: [1.0; 4],
                    power,
                    ..Material::default()
                },
                specular: true,
                ..Lighting::default()
            };
            let setup = Setup {
                lighting: Some(lighting),
                ..Setup::default()
            };
            // Tilted, so the highlight's cosine is below 1.
            let mut v = vertex(0.0, 0.0, 0.5);
            v.normal = [0.0, 0.6, -0.8];
            let out = process(&setup, &[v], &Layout::of(FVF_XYZ | FVF_NORMAL).unwrap());
            (out[0].diffuse[0], out[0].specular[0])
        };
        let whole = lit(0.0, 0.0);
        assert!(whole.0 > 0.0 && whole.0 < 1.0 && whole.1 > 0.0, "{whole:?}");
        // The cone's share, below 1 here, to a power below 0 is above
        // 1, and to one above 0 below it.
        assert!(lit(-2.0, 0.0).0 > whole.0);
        assert!(lit(4.0, 0.0).0 < whole.0);
        // And so the highlight's cosine.
        assert!(lit(0.0, -3.0).1 > whole.1);
        assert!(lit(0.0, 3.0).1 < whole.1);
    }

    /// `draw` sends a triangle whose corners are all inside from the
    /// screen vertices it made once for the draw: what reaches the card,
    /// and what it counts, are what `triangle` gives each triangle on its
    /// own. The vertices are untransformed ones in front of the eye,
    /// behind it and past the guard band, transformed ones inside and
    /// outside the guard band, and one with no place, in triangles of
    /// one kind and of both, at each fill mode and cull mode, with and
    /// without clipping, shaded smooth and flat, in a draw of all the
    /// triangles and in one of a few from the middle of the array.
    #[test]
    fn whole_triangles_draw_as_triangle_draws_them() {
        let (near, far) = (1.0f32, 100.0f32);
        let q = far / (far - near);
        #[rustfmt::skip]
        let projection = [
            0.75, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, q, 1.0,
            0.0, 0.0, -q * near, 0.0,
        ];
        let base = Setup {
            projection,
            view_map: ViewMap::dx7(0, 0, 640, 480, 0.0, 1.0),
            ..Setup::default()
        };
        let mut input: Vec<Vertex> = (0..36)
            .map(|k| {
                let (u, v) = ((k % 6) as f32, (k / 6) as f32);
                let mut p = vertex(u * 1.5 - 4.0, v - 2.5, 4.0 - u * 0.9 + v * 0.3);
                p.diffuse = Some(0xFF00_0000 | k * 0x0304_05);
                p.specular = Some(k * 0x0607_0809);
                p
            })
            .collect();
        input[7].position[0] = 1.0e6;
        input[20].position[1] = f32::NAN;
        let mut verts = process(&base, &input, &Layout::of(FVF_XYZ).unwrap());
        let tl: Vec<Vertex> = (0..12)
            .map(|k| {
                let mut p = vertex(k as f32 * 70.0 - 100.0, (k % 4) as f32 * 150.0, 0.5);
                p.position[3] = 0.5;
                p.diffuse = Some(0xFF00_0000 | k * 0x0011_1315);
                p.specular = Some(k * 0x1503_0201);
                if k == 5 {
                    p.position[0] = 1.0e5;
                }
                p
            })
            .collect();
        verts.extend(process(&base, &tl, &Layout::of(FVF_XYZRHW).unwrap()));
        let mut order = Vec::new();
        for k in (0..30).filter(|k| k % 6 != 5) {
            order.extend([k, k + 6, k + 1, k + 1, k + 6, k + 7]);
        }
        order.extend([36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47]);
        order.extend([2, 36, 37, 40, 8, 9, 14, 41, 45]);
        let prims = assemble(TRIANGLELIST, &order).unwrap();
        // Triangles of each kind that go to the card whole, so that the
        // comparison covers them.
        let inside = |v: &Processed| {
            let planes = clip_planes(&base, v.tl);
            finite(v) && planes.iter().all(|p| p.distance(v) >= 0.0)
        };
        for tl in [false, true] {
            let whole = prims.iter().any(|prim| {
                let Prim::Triangle(idx, ..) = *prim else {
                    return false;
                };
                let corners = idx.map(|i| &verts[i as usize]);
                corners.iter().all(|v| v.tl == tl && inside(v))
            });
            assert!(whole, "tl {tl}");
        }
        let mut modes = Vec::new();
        for fill in [3, FILL_POINT, FILL_WIREFRAME] {
            for cull in [CULL_NONE, CULL_CW, CULL_CCW] {
                for clip in [true, false] {
                    for shade in [2, SHADE_FLAT] {
                        modes.push((fill, cull, clip, shade));
                    }
                }
            }
        }
        // A draw of a few triangles in the middle of the array, as an
        // execute buffer's TRIANGLE instruction makes one, with a triangle
        // that names a vertex past the array, which isn't drawn. It has
        // fewer corners than the array has vertices, so its screen
        // vertices cover only the span of its triangles, where those of
        // the draw of all the triangles cover the whole array.
        let mut part = prims[20..26].to_vec();
        part.push(Prim::Triangle([30, 31, verts.len() as u32], 30, 7));
        part.extend_from_slice(&prims[prims.len() - 4..]);
        let mut part_drawn = 0;
        for (fill, cull, clip, shade) in modes {
            let setup = Setup {
                fill,
                cull,
                clip,
                shade,
                ..base.clone()
            };
            for (k, prims) in [&prims[..], &part[..]].into_iter().enumerate() {
                let mut drawn_once = Recorder::default();
                let once = draw(&setup, &verts, prims, &mut drawn_once);
                let mut each = Recorder::default();
                let mut counted = Drawn::default();
                let planes = clip_planes(&setup, false);
                let tl_planes = clip_planes(&setup, true);
                let mut scratch = None;
                for prim in prims {
                    let Prim::Triangle(idx, provoking, edges) = *prim else {
                        continue;
                    };
                    if idx.iter().any(|&i| i as usize >= verts.len()) {
                        continue;
                    }
                    let mut tri = idx.map(|i| verts[i as usize]);
                    if shade == SHADE_FLAT {
                        let p = verts[provoking as usize];
                        tri.iter_mut().for_each(|t| t.take_flat_colors(&p));
                    }
                    let planes = [&planes[..], &tl_planes[..]];
                    triangle(
                        &setup,
                        tri,
                        edges,
                        planes,
                        &mut scratch,
                        &mut each,
                        &mut counted,
                    );
                }
                let case = format!("draw {k} fill {fill} cull {cull} clip {clip} shade {shade}");
                assert_eq!(once, counted, "{case}");
                let any = once.triangles + once.lines + once.points;
                match k {
                    0 => assert!(any > 0, "{case}"),
                    _ => part_drawn += any,
                }
                assert_eq!(
                    format!("{:?}", drawn_once.triangles),
                    format!("{:?}", each.triangles),
                    "{case}"
                );
                assert_eq!(
                    format!("{:?}", drawn_once.lines),
                    format!("{:?}", each.lines),
                    "{case}"
                );
                assert_eq!(
                    format!("{:?}", drawn_once.points),
                    format!("{:?}", each.points),
                    "{case}"
                );
            }
        }
        assert!(part_drawn > 0, "the partial draw drew nothing");
    }
}
