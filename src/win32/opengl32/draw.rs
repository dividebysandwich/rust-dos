//! Drawing: glBegin and glEnd, the vertex arrays, glClear and
//! glReadPixels.
//!
//! Before it draws, a context puts its state on its Direct3D device
//! (`apply`): the matrices as the world and projection transforms, the
//! viewport, render states and texture stages, and the scissor box,
//! depth bias and color mask the HAL takes from the device beside
//! Direct3D 7's. The vertices then go through Direct3D's pipeline as
//! DrawIndexedPrimitive's would, with the indices of glDrawElements.
//! OpenGL's primitives are assembled here (`primitives`), with the
//! vertex flat shading takes the colors of where OpenGL has it, which
//! is not where Direct3D has it.
//!
//! The vertices wait as the program gave them until their draw, which
//! knows what they make (`draw`). A card that transforms and lights
//! vertices itself then gets them so, with OpenGL's lights and
//! materials as its state (`tnl.rs`). Otherwise, with GL_LIGHTING on,
//! each vertex is lit here (`shade.rs`) and reaches the pipeline with
//! its lit color and Direct3D's lighting off. With two-sided lighting
//! a vertex has a front and a back color, and each polygon takes the
//! ones of the side it shows (`back_faces`).

use super::super::ddraw::d3d::device::{
    self as inner_device, RS_ALPHAFUNC, RS_BLENDOP, RS_CLIPPING, RS_CLIPPLANEENABLE,
    RS_COLORWRITEENABLE, RS_CULLMODE, RS_DEPTHBIAS, RS_DESTBLEND, RS_FILLMODE, RS_FOGDENSITY,
    RS_FOGENABLE, RS_FOGEND, RS_FOGSTART, RS_FOGTABLEMODE, RS_FOGVERTEXMODE, RS_LIGHTING,
    RS_SHADEMODE, RS_SLOPESCALEDEPTHBIAS, RS_SPECULARENABLE, RS_SRCBLEND, RS_ZENABLE, RS_ZFUNC,
    RS_ZWRITEENABLE, TA_CURRENT, TA_DIFFUSE, TA_TEXTURE, TOP_ADD, TOP_BLENDTEXTUREALPHA,
    TOP_DISABLE, TOP_MODULATE, TOP_SELECTARG1, TOP_SELECTARG2, TSS_ADDRESSU, TSS_ADDRESSV,
    TSS_ALPHAARG1, TSS_ALPHAARG2, TSS_ALPHAOP, TSS_COLORARG1, TSS_COLORARG2, TSS_COLOROP,
    TSS_MAGFILTER, TSS_MINFILTER, TSS_MIPFILTER, TSS_TEXCOORDINDEX,
};
use super::super::ddraw::d3d::hal::{
    RS_ALPHABLENDENABLE, RS_ALPHAREF, RS_ALPHATESTENABLE, RS_COLORKEYENABLE, RS_DITHERENABLE,
    RS_FOGCOLOR,
};
use super::super::ddraw::d3d::pipeline::{
    self, CULL_CCW, CULL_CW, FVF_DIFFUSE, FVF_NORMAL, FVF_SPECULAR, FVF_XYZ, FVF_XYZRHW, IDENTITY,
    Layout, Matrix, Prim, Vertex,
};
use super::super::ddraw::d3d::{draw as d3d_draw, hal, states};
use super::light::Lighting;
use super::matrix::{self, mul};
use super::shade::{self, Input};
use super::state::{
    GL_BACK, GL_CW, GL_EXP, GL_EXP2, GL_FLAT, GL_FRONT_AND_BACK, GL_LINE, GL_POINT,
};
use super::texgen::{self, TEXGEN_SAVED};
use super::texture::{self, GL_ADD, GL_CLAMP, GL_DECAL, GL_LINEAR, GL_REPLACE};
use super::tnl::{self, Why};
use super::{
    Array, CAP_ALPHA_TEST, CAP_BLEND, CAP_COLOR_MATERIAL, CAP_CULL_FACE, CAP_DEPTH_TEST,
    CAP_DITHER, CAP_FOG, CAP_LIGHTING, CAP_NORMALIZE, CAP_POLYGON_OFFSET_FILL,
    CAP_POLYGON_OFFSET_LINE, CAP_POLYGON_OFFSET_POINT, CAP_SCISSOR_TEST, Context, GL_INVALID_ENUM,
    GL_INVALID_OPERATION, GL_INVALID_VALUE, ImmVertex, Settings, State, Texture, UNITS, ctx,
    current, error, signed_unit, state,
};
use crate::cpu::Cpu;
use crate::savestate::Since;

// Primitives.
const GL_POINTS: u32 = 0;
const GL_LINES: u32 = 1;
const GL_LINE_LOOP: u32 = 2;
const GL_LINE_STRIP: u32 = 3;
const GL_TRIANGLES: u32 = 4;
const GL_TRIANGLE_STRIP: u32 = 5;
const GL_TRIANGLE_FAN: u32 = 6;
const GL_QUADS: u32 = 7;
const GL_QUAD_STRIP: u32 = 8;
const GL_POLYGON: u32 = 9;

// Types of arrays and indices.
const GL_BYTE: u32 = 0x1400;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_SHORT: u32 = 0x1402;
const GL_UNSIGNED_SHORT: u32 = 0x1403;
const GL_INT: u32 = 0x1404;
const GL_UNSIGNED_INT: u32 = 0x1405;
const GL_FLOAT: u32 = 0x1406;
const GL_DOUBLE: u32 = 0x140A;

// glClear's buffers.
const GL_DEPTH_BUFFER_BIT: u32 = 0x100;
const GL_STENCIL_BUFFER_BIT: u32 = 0x400;
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;

// Formats glReadPixels writes.
const GL_RGB: u32 = 0x1907;
const GL_RGBA: u32 = 0x1908;
const GL_BGR_EXT: u32 = 0x80E0;
const GL_BGRA_EXT: u32 = 0x80E1;
const GL_DEPTH_COMPONENT: u32 = 0x1902;

/// Each vertex as the pipeline takes it: a position, a diffuse color
/// and two sets of two texture coordinates.
fn layout() -> Layout {
    Layout::of(FVF_XYZ | FVF_DIFFUSE | 2 << 8).expect("a valid FVF")
}

/// Each vertex as a card that lights it takes it: with its normal.
fn lit_layout() -> Layout {
    Layout::of(FVF_XYZ | FVF_NORMAL | FVF_DIFFUSE | 2 << 8).expect("a valid FVF")
}

/// OpenGL's depth from -1 to 1 as Direct3D's from 0 to 1: z' = (z +
/// w) / 2, applied after the projection.
const DEPTH_HALF: Matrix = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 0.5, 0.0, //
    0.0, 0.0, 0.5, 1.0,
];

/// Direct3D's compare function of OpenGL's (GL_NEVER to GL_ALWAYS).
fn compare(func: u32) -> u32 {
    func.wrapping_sub(0x0200).min(7) + 1
}

/// Direct3D's blend factor of OpenGL's.
fn blend_factor(f: u32) -> u32 {
    match f {
        0 => 1,
        1 => 2,
        // GL_SRC_COLOR to GL_SRC_ALPHA_SATURATE.
        0x0300 => 3,
        0x0301 => 4,
        0x0302 => 5,
        0x0303 => 6,
        0x0304 => 7,
        0x0305 => 8,
        0x0306 => 9,
        0x0307 => 10,
        0x0308 => 11,
        _ => 2,
    }
}

/// Direct3D 8's D3DCOLORWRITEENABLE bits of glColorMask's red, green,
/// blue and alpha.
fn color_write(mask: [bool; 4]) -> u32 {
    mask.iter()
        .enumerate()
        .fold(0, |bits, (i, &on)| bits | (on as u32) << i)
}

/// D3DCOLOR (ARGB) of red, green, blue and alpha from 0 to 1.
fn argb(c: [f32; 4]) -> u32 {
    pipeline::color(c)
}

/// What lighting the vertices of one draw take from their context. The
/// modelview matrix and the lights can't change between glBegin and
/// glEnd. It borrows the lights and materials.
struct Lit<'a> {
    lighting: &'a Lighting,
    modelview: Matrix,
    normals: Option<[f32; 9]>,
    normalize: bool,
    color_material: bool,
}

impl<'a> Lit<'a> {
    /// The context's, None with GL_LIGHTING off.
    fn of(c: &'a Context) -> Option<Lit<'a>> {
        if c.caps & CAP_LIGHTING == 0 {
            return None;
        }
        let modelview = c.modelview.last().copied().unwrap_or(IDENTITY);
        Some(Lit {
            lighting: &c.lighting,
            modelview,
            normals: shade::normal_matrix(&modelview),
            normalize: c.caps & CAP_NORMALIZE != 0,
            color_material: c.caps & CAP_COLOR_MATERIAL != 0,
        })
    }

    /// The front and back colors (ARGB) of the vertex at `position` in
    /// object coordinates, with the normal `normal` and the current
    /// color `color`.
    fn colors(&self, position: [f32; 4], normal: [f32; 3], color: [f32; 4]) -> [u32; 2] {
        let input = Input {
            position: matrix::apply(&self.modelview, position),
            normal: shade::eye_normal(self.normals.as_ref(), normal, self.normalize),
            color: self.color_material.then_some(color),
        };
        shade::shade(self.lighting, &input).map(argb)
    }
}

/// The front color of a vertex of the context `c` at `position` in
/// object coordinates with the normal `normal` and the current color
/// `color`, lit as a vertex of a draw is: None with GL_LIGHTING off.
pub(super) fn lit_color(
    c: &Context,
    position: [f32; 4],
    normal: [f32; 3],
    color: [f32; 4],
) -> Option<[f32; 4]> {
    let lit = Lit::of(c)?;
    Some(pipeline::rgba(lit.colors(position, normal, color)[0]))
}

/// Whether the context's vertices have back colors of their own, which
/// they have with GL_LIGHTING on and two-sided lighting.
fn two_sided(c: &Context) -> bool {
    c.caps & CAP_LIGHTING != 0 && c.lighting.two_side
}

/// The front and back colors of a vertex: lit by `lit`, or the color
/// `color` with lighting off.
fn vertex_colors(
    lit: Option<&Lit>,
    position: [f32; 4],
    normal: [f32; 3],
    color: [f32; 4],
) -> [u32; 2] {
    match lit {
        Some(l) => l.colors(position, normal, color),
        None => [argb(color); 2],
    }
}

/// The vertex `v` as the pipeline and the card take it, with the color
/// `color` and its texture coordinates through `matrices`.
fn pipeline_vertex(v: &ImmVertex, color: u32, matrices: &[Option<&Matrix>; UNITS]) -> Vertex {
    let mut out = Vertex {
        position: homogeneous(v.position),
        normal: v.normal,
        diffuse: Some(color),
        ..Vertex::default()
    };
    for (u, m) in matrices.iter().enumerate() {
        out.tex[u] = texture_coords(*m, v.tex[u]);
    }
    out
}

/// The vertices `raw` of the context `c` as the pipeline takes them,
/// lit here with GL_LIGHTING on, and their back colors with two-sided
/// lighting. With `used`, only the vertices it marks are lit: the
/// others are drawn by no primitive.
fn shaded(
    c: &Context,
    raw: &[ImmVertex],
    used: Option<&[bool]>,
) -> (Vec<Vertex>, Option<Vec<u32>>) {
    let lit = Lit::of(c);
    let matrices = texture_matrices(c);
    let mut backs = two_sided(c).then(|| Vec::with_capacity(raw.len()));
    let mut out = Vec::with_capacity(raw.len());
    for (i, v) in raw.iter().enumerate() {
        let [color, back] = match v.lit {
            Some(colors) => colors,
            None => {
                let lit = lit.as_ref().filter(|_| used.is_none_or(|u| u[i]));
                vertex_colors(lit, v.position, v.normal, v.color)
            }
        };
        if let Some(backs) = &mut backs {
            backs.push(back);
        }
        out.push(pipeline_vertex(v, color, &matrices));
    }
    (out, backs)
}

/// Whether some of the vertices `raw` of a draw were lit before it:
/// those given before a glMaterial of their glBegin, which lights every
/// vertex given so far (`light_gathered`), so the first is one of them.
pub(super) fn lit_before(raw: &[ImmVertex]) -> bool {
    raw.first().is_some_and(|v| v.lit.is_some())
}

/// Light the vertices the context `c` has gathered since glBegin, with
/// its lights and materials as they are now: before a glMaterial
/// between glBegin and glEnd changes them for the vertices after it.
pub(super) fn light_gathered(c: &mut Context) {
    if c.caps & CAP_LIGHTING == 0 {
        return;
    }
    let mut vertices = std::mem::take(&mut c.vertices);
    let lit = Lit::of(c);
    for v in vertices.iter_mut().filter(|v| v.lit.is_none()) {
        v.lit = Some(vertex_colors(lit.as_ref(), v.position, v.normal, v.color));
    }
    c.vertices = vertices;
}

/// The scissor box as the target's rectangle (left, top, right,
/// bottom).
fn scissor_rect(c: &Settings) -> [u32; 4] {
    let [x, y, w, h] = c.scissor;
    let height = c.height as i32;
    let left = x.clamp(0, c.width as i32);
    let right = (x + w.max(0)).clamp(0, c.width as i32);
    let top = (height - (y + h.max(0))).clamp(0, height);
    let bottom = (height - y).clamp(0, height);
    [left as u32, top as u32, right as u32, bottom as u32]
}

/// The texture stage states of unit `u` drawing with `t` in the
/// environment `mode`, None for a unit that doesn't texture.
fn stage_states(mode: u32, t: &super::Texture) -> Vec<(u32, u32)> {
    let alpha = t.alpha;
    let (color_op, alpha_op) = match mode {
        GL_REPLACE => (
            TOP_SELECTARG1,
            if alpha {
                TOP_SELECTARG1
            } else {
                TOP_SELECTARG2
            },
        ),
        GL_DECAL => (
            if alpha {
                TOP_BLENDTEXTUREALPHA
            } else {
                TOP_SELECTARG1
            },
            TOP_SELECTARG2,
        ),
        GL_ADD => (TOP_ADD, if alpha { TOP_MODULATE } else { TOP_SELECTARG2 }),
        // GL_MODULATE, and GL_BLEND the nearest way the card has.
        _ => (
            TOP_MODULATE,
            if alpha { TOP_MODULATE } else { TOP_SELECTARG2 },
        ),
    };
    let linear = |f: u32| f == GL_LINEAR || f == 0x2701 || f == 0x2703;
    let mipmapped = (0x2700..=0x2703).contains(&t.min_filter);
    let complete = !t.levels.is_empty() && t.defined.count_ones() as usize == t.levels.len();
    let mip = if !mipmapped || !complete || t.levels.len() < 2 {
        1
    } else if t.min_filter >= 0x2702 {
        3
    } else {
        2
    };
    let address = |w: u32| if w == GL_CLAMP { 3 } else { 1 };
    vec![
        (TSS_COLOROP, color_op),
        (TSS_COLORARG1, TA_TEXTURE),
        (TSS_COLORARG2, TA_CURRENT),
        (TSS_ALPHAOP, alpha_op),
        (TSS_ALPHAARG1, TA_TEXTURE),
        (TSS_ALPHAARG2, TA_CURRENT),
        (TSS_MAGFILTER, if linear(t.mag_filter) { 2 } else { 1 }),
        (TSS_MINFILTER, if linear(t.min_filter) { 2 } else { 1 }),
        (TSS_MIPFILTER, mip),
        (TSS_ADDRESSU, address(t.wrap_s)),
        (TSS_ADDRESSV, address(t.wrap_t)),
    ]
}

/// A context's state as its Direct3D device's: what `put` puts on the
/// device before a draw. Made from what the context's draws are made
/// with and the textures of its group, which give the context a new
/// stamp when one changes, so it holds while the context has its
/// stamp (`applied_of`).
#[derive(Clone, Debug, Default)]
pub struct Applied {
    inner: u32,
    render: Vec<(u32, u32)>,
    stages: Vec<(u32, u32, u32)>,
    textures: [u32; UNITS],
    world: Matrix,
    projection: Matrix,
    viewport: inner_device::Viewport7,
    scissor: Option<[u32; 4]>,
    depth_bias: i16,
    color_off: bool,
    /// The clip planes that are on, in eye coordinates, which are the
    /// device's world space: its planes from the first, as many as
    /// RS_CLIPPLANEENABLE in `render` has bits.
    planes: Since<TEXGEN_SAVED, Vec<[f32; 4]>>,
}

crate::state_fields!(Applied {
    inner,
    render,
    stages,
    textures,
    world,
    projection,
    viewport,
    scissor,
    depth_bias,
    color_off,
    planes
});

impl Applied {
    /// Whether a draw with `other` is drawn as one with this: the same
    /// to the last bit.
    fn same(&self, other: &Applied) -> bool {
        let bits = |m: &Matrix| m.map(f32::to_bits);
        self.inner == other.inner
            && self.render == other.render
            && self.stages == other.stages
            && self.textures == other.textures
            && bits(&self.world) == bits(&other.world)
            && bits(&self.projection) == bits(&other.projection)
            && same_viewport(&self.viewport, &other.viewport)
            && self.scissor == other.scissor
            && self.depth_bias == other.depth_bias
            && self.color_off == other.color_off
            && self.planes.len() == other.planes.len()
            && (self.planes.iter().zip(other.planes.iter()))
                .all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits))
    }
}

/// The device's state for the draws of the context `c` as it is now,
/// None when its viewport is off its buffers and nothing is drawn. It
/// is made once for each stamp of the context: a draw that follows
/// another with nothing set between them finds it made, and doesn't
/// look for its group's textures in `lists`.
fn applied_of<'a>(c: &'a mut Context, lists: &super::lists::Shared) -> Option<&'a Applied> {
    let stamp = c.stamp();
    if c.applied.as_ref().is_none_or(|(made, _)| *made != stamp) {
        let made = applied(c, lists.textures(c.lists.group));
        c.applied = Some((stamp, made));
    }
    c.applied.as_ref()?.1.as_ref()
}

/// The device's state for drawing what a context draws with `c` and
/// the textures `shared` of its group: None when its viewport is off
/// its buffers, and nothing is drawn.
fn applied(c: &Settings, shared: &[Texture]) -> Option<Applied> {
    let (viewport, fit) = super::wgl::inner_viewport(c)?;
    Some(applied_in(c, shared, viewport, fit))
}

/// `applied` with the device's viewport `viewport`, and `fit` the
/// matrix that takes OpenGL's viewport into it.
fn applied_in(
    c: &Settings,
    shared: &[Texture],
    viewport: inner_device::Viewport7,
    fit: Matrix,
) -> Applied {
    let on = |cap: u32| c.caps & cap != 0;
    let depth = on(CAP_DEPTH_TEST);
    let cull = if !on(CAP_CULL_FACE) {
        // D3DCULL_NONE.
        1
    } else {
        // Faces that are clockwise on the screen are the back ones when
        // the front ones are counter-clockwise.
        let back = c.cull_face == GL_BACK;
        let ccw_front = c.front_face != GL_CW;
        if back == ccw_front { CULL_CW } else { CULL_CCW }
    };
    let fog_mode = fog_mode(c);
    let fill = match c.polygon_mode {
        GL_POINT => 1,
        GL_LINE => 2,
        _ => 3,
    };
    let planes = c.clip.on();
    let offset = polygon_offset(c);
    let render = vec![
        (RS_ZENABLE, depth as u32),
        (RS_ZWRITEENABLE, (depth && c.depth_mask) as u32),
        (RS_ZFUNC, compare(c.depth_func)),
        (RS_ALPHATESTENABLE, on(CAP_ALPHA_TEST) as u32),
        (
            RS_ALPHAREF,
            (c.alpha_ref.clamp(0.0, 1.0) * 255.0 + 0.5) as u32,
        ),
        (RS_ALPHAFUNC, compare(c.alpha_func)),
        (RS_ALPHABLENDENABLE, on(CAP_BLEND) as u32),
        (RS_SRCBLEND, blend_factor(c.blend[0])),
        (RS_DESTBLEND, blend_factor(c.blend[1])),
        (RS_DITHERENABLE, on(CAP_DITHER) as u32),
        (RS_COLORKEYENABLE, 0),
        (RS_SPECULARENABLE, 0),
        (RS_FOGENABLE, on(CAP_FOG) as u32),
        (RS_FOGVERTEXMODE, fog_mode),
        (RS_FOGTABLEMODE, pipeline::FOG_NONE),
        (RS_FOGSTART, c.fog[1].to_bits()),
        (RS_FOGEND, c.fog[2].to_bits()),
        (RS_FOGDENSITY, c.fog[0].to_bits()),
        (RS_FOGCOLOR, argb(c.fog_color)),
        (RS_CULLMODE, cull),
        (RS_FILLMODE, fill),
        (RS_SHADEMODE, if c.shade_model == GL_FLAT { 1 } else { 2 }),
        (RS_LIGHTING, 0),
        (RS_CLIPPING, 1),
        (RS_CLIPPLANEENABLE, (1 << planes.len()) - 1),
        // A card that writes some channels of a color and not others
        // takes the color mask from here (`color_off` below is the
        // mask of one that writes all of them or none).
        (RS_COLORWRITEENABLE, color_write(c.color_mask)),
        // D3DBLENDOP_ADD: OpenGL 1.1 has no other.
        (RS_BLENDOP, 1),
        // A ToadForce takes the polygon offset from the numbers of Direct3D
        // 9's states, the units as they are.
        (RS_SLOPESCALEDEPTHBIAS, offset[0].to_bits()),
        (RS_DEPTHBIAS, offset[1].to_bits()),
    ];

    // The units that texture: the first ones, each with a texture that
    // has its level 0.
    let mut stages = Vec::new();
    let mut textures = [0; UNITS];
    let mut stage = 0;
    for unit in 0..UNITS {
        if !c.texture_2d[unit] {
            continue;
        }
        let Some(t) = texture::find(c, shared, c.bound[unit]) else {
            continue;
        };
        if t.iface == 0 || t.defined & 1 == 0 {
            continue;
        }
        for (s, v) in stage_states(c.env_mode[unit], t) {
            stages.push((stage, s, v));
        }
        stages.push((stage, TSS_TEXCOORDINDEX, unit as u32));
        textures[stage as usize] = t.iface;
        stage += 1;
    }
    if stage == 0 {
        // The vertices' color as it is.
        stages.extend([
            (0, TSS_COLOROP, TOP_SELECTARG1),
            (0, TSS_COLORARG1, TA_DIFFUSE),
            (0, TSS_ALPHAOP, TOP_SELECTARG1),
            (0, TSS_ALPHAARG1, TA_DIFFUSE),
        ]);
        stage = 1;
    }
    for s in stage..UNITS as u32 {
        stages.push((s, TSS_COLOROP, TOP_DISABLE));
        stages.push((s, TSS_ALPHAOP, TOP_DISABLE));
    }

    // A 3dfx card has one number for the polygon offset: the units, and
    // the factor as if the slope were one step.
    let depth_bias = (offset[0] + offset[1]).round().clamp(-32768.0, 32767.0) as i16;
    let projection = c.projection.last().copied().unwrap_or(IDENTITY);
    Applied {
        inner: c.inner,
        render,
        stages,
        textures,
        world: c.modelview.last().copied().unwrap_or(IDENTITY),
        projection: mul(&fit, &mul(&DEPTH_HALF, &projection)),
        viewport,
        scissor: on(CAP_SCISSOR_TEST).then(|| scissor_rect(c)),
        depth_bias,
        color_off: !c.color_mask[..3].iter().any(|&m| m),
        planes: Since(planes),
    }
}

/// The polygon offset's factor and units for the mode polygons are drawn
/// in, 0 where its switch is off (OpenGL 1.1's section 3.5.5). A number so
/// large that it reaches an end of the depth range on any slope is cut to
/// one that still does.
fn polygon_offset(c: &Settings) -> [f32; 2] {
    let switch = match c.polygon_mode {
        GL_POINT => CAP_POLYGON_OFFSET_POINT,
        GL_LINE => CAP_POLYGON_OFFSET_LINE,
        _ => CAP_POLYGON_OFFSET_FILL,
    };
    if c.caps & switch == 0 {
        return [0.0; 2];
    }
    const MOST: f32 = 16777216.0;
    let number = |v: f32| {
        if v.is_nan() {
            0.0
        } else {
            v.clamp(-MOST, MOST)
        }
    };
    c.offset.map(number)
}

/// Direct3D's vertex fog mode of the context's fog.
fn fog_mode(c: &Settings) -> u32 {
    match c.fog_mode {
        GL_EXP => pipeline::FOG_EXP,
        GL_EXP2 => pipeline::FOG_EXP2,
        _ => pipeline::FOG_LINEAR,
    }
}

/// Put the state `a` on its device, for vertices the card transforms
/// with `card`: the view matrix then turns OpenGL's eye coordinates
/// into the card's (`tnl::VIEW`). False if the device is gone.
fn put(cpu: &mut Cpu, a: &Applied, card: bool) -> bool {
    let Some(d) = inner_device::get(cpu, a.inner) else {
        return false;
    };
    // Most draws follow one with the same state. Only what differs is
    // written: a write gives the device a new stamp, and the HAL then
    // binds the card's state anew (`inner_device::Device`).
    for &(s, v) in &a.render {
        d.set_state(s, v);
    }
    for &(stage, s, v) in &a.stages {
        let at = (stage * 32 + s) as usize;
        if d.stages[at] != v {
            d.stages[at] = v;
        }
    }
    let (view, projection) = if card {
        (tnl::VIEW, tnl::projection(&a.projection))
    } else {
        (IDENTITY, a.projection)
    };
    for (which, matrix) in [(1, a.world), (2, view), (3, projection)] {
        if d.transforms[which].map(f32::to_bits) != matrix.map(f32::to_bits) {
            d.transforms[which] = matrix;
        }
    }
    if !same_viewport(&d.viewport, &a.viewport) {
        d.viewport = a.viewport;
    }
    if d.scissor != a.scissor {
        d.scissor = a.scissor;
    }
    if d.depth_bias != a.depth_bias {
        d.depth_bias = a.depth_bias;
    }
    if d.color_off != a.color_off {
        d.color_off = a.color_off;
    }
    for (i, p) in a.planes.iter().enumerate() {
        if d.planes
            .get(i)
            .is_some_and(|q| q.map(f32::to_bits) != p.map(f32::to_bits))
        {
            d.planes[i] = *p;
        }
    }
    if !d.opengl {
        d.opengl = true;
    }
    let held: Vec<u32> = d.textures.iter().take(UNITS).copied().collect();
    for (stage, &iface) in a.textures.iter().enumerate() {
        if held[stage] != iface {
            states::set_stage_texture(cpu, a.inner, stage as u32, iface);
        }
    }
    true
}

/// Whether two viewports are the same to the last bit.
fn same_viewport(a: &inner_device::Viewport7, b: &inner_device::Viewport7) -> bool {
    states::viewport_words(a) == states::viewport_words(b)
}

/// The primitives of `kind` (OpenGL's) that the vertices `order`
/// (places in the vertices) make. Each takes its flat color from the
/// vertex the OpenGL 1.1 specification gives (table 2.6): the last
/// vertex of a line, of an independent triangle and of a quad, the
/// third of each triangle of a strip or fan, and the first of a
/// polygon. Direct3D takes the first vertex of a line or triangle and
/// the second of a fan's triangle.
#[cfg(test)]
pub(super) fn primitives(kind: u32, order: &[u32]) -> Vec<Prim> {
    let mut out = Vec::new();
    add_primitives(kind, order, &mut out);
    out
}

/// Add the primitives of `kind` that the vertices `order` make to `out`.
fn add_primitives(kind: u32, order: &[u32], out: &mut Vec<Prim>) {
    let n = order.len();
    match kind {
        GL_POINTS => out.extend(order.iter().map(|&i| Prim::Point(i))),
        GL_LINES => out.extend(
            order
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&[a, b]| Prim::Line(a, b, b)),
        ),
        GL_LINE_STRIP | GL_LINE_LOOP => {
            out.extend(order.windows(2).map(|w| Prim::Line(w[0], w[1], w[1])));
            // A loop's last line goes back to the first vertex, and
            // takes its color.
            if kind == GL_LINE_LOOP && n >= 2 {
                out.push(Prim::Line(order[n - 1], order[0], order[0]));
            }
        }
        GL_TRIANGLES => out.extend(
            order
                .as_chunks::<3>()
                .0
                .iter()
                .map(|&[a, b, c]| Prim::Triangle([a, b, c], c, 7)),
        ),
        // A quad strip's vertices are a triangle strip's, two triangles
        // to a quad, both with the quad's last vertex's color. The
        // diagonal between them is no edge of the quad, so wireframe
        // leaves it out: the first triangle's second edge, the second's
        // first.
        GL_TRIANGLE_STRIP | GL_QUAD_STRIP => {
            let quads = kind == GL_QUAD_STRIP;
            let n = if quads { n & !1 } else { n };
            for i in 0..n.saturating_sub(2) {
                let (a, b, c) = (order[i], order[i + 1], order[i + 2]);
                // Every other triangle the other way round, so that all
                // wind as the first does.
                let v = if i % 2 == 0 { [a, b, c] } else { [b, a, c] };
                let (provoking, edges) = match (quads, i % 2) {
                    (true, 0) => (order[i + 3], 5),
                    (true, _) => (c, 6),
                    (false, _) => (c, 7),
                };
                out.push(Prim::Triangle(v, provoking, edges));
            }
        }
        // A polygon's wireframe is its outline: of the triangles of the
        // fan it is cut into, only the first's first edge and the last's
        // third are on it, besides each one's second.
        GL_TRIANGLE_FAN | GL_POLYGON => {
            for i in 1..n.saturating_sub(1) {
                let (provoking, edges) = if kind == GL_POLYGON {
                    let first = if i == 1 { 1 } else { 0 };
                    let last = if i + 2 == n { 4 } else { 0 };
                    (order[0], 2 | first | last)
                } else {
                    (order[i + 1], 7)
                };
                out.push(Prim::Triangle(
                    [order[0], order[i], order[i + 1]],
                    provoking,
                    edges,
                ));
            }
        }
        // Two triangles to a quad, without the diagonal in wireframe.
        GL_QUADS => {
            for &[a, b, c, d] in order.as_chunks::<4>().0 {
                out.push(Prim::Triangle([a, b, c], d, 3));
                out.push(Prim::Triangle([a, c, d], d, 6));
            }
        }
        _ => {}
    }
}

/// How many of the triangles `primitives` makes of `kind` make one
/// OpenGL polygon: two for a quad, all of them for a polygon.
pub(super) fn polygon_triangles(kind: u32) -> usize {
    match kind {
        GL_QUADS | GL_QUAD_STRIP => 2,
        GL_POLYGON => usize::MAX,
        _ => 1,
    }
}

/// The determinant of a triangle's clip coordinates x, y and w: twice
/// its area in normalized device coordinates times the three w.
fn clip_det(a: [f64; 4], b: [f64; 4], d: [f64; 4]) -> f64 {
    a[0] * (b[1] * d[3] - d[1] * b[3]) - b[0] * (a[1] * d[3] - d[1] * a[3])
        + d[0] * (a[1] * b[3] - b[1] * a[3])
}

/// The vertices for the primitives `prims` of the context `c`, which
/// come `per` triangles to a polygon, when the vertices have the back
/// colors `backs`: `vertices` and then the same with the back colors,
/// with each polygon whose back shows taking the second ones.
///
/// Section 2.13.1 chooses by the sign of the polygon's area in window
/// coordinates. With all its corners in front of the eye (w > 0) that
/// is the sum of its triangles' areas in normalized device coordinates.
/// With one behind, each triangle takes the sign of the determinant of
/// its corners' clip coordinates x, y and w, which is the side that
/// shows of the part of it in front of the eye.
fn back_faces(
    c: &Context,
    vertices: &[Vertex],
    backs: &[u32],
    prims: &mut [Prim],
    per: usize,
) -> Vec<Vertex> {
    let modelview = c.modelview.last().copied().unwrap_or(IDENTITY);
    let projection = c.projection.last().copied().unwrap_or(IDENTITY);
    let m = mul(&projection, &modelview);
    let clip: Vec<[f64; 4]> = vertices
        .iter()
        .map(|v| matrix::apply(&m, v.position).map(|x| x as f64))
        .collect();
    let ccw_front = c.front_face != GL_CW;
    let n = vertices.len() as u32;
    let mut out = vertices.to_vec();
    out.extend(vertices.iter().zip(backs).map(|(v, &b)| Vertex {
        diffuse: Some(b),
        ..*v
    }));
    let shows_back = |area: f64| if ccw_front { area < 0.0 } else { area > 0.0 };
    for polygon in prims.chunks_mut(per) {
        let corners = |p: &Prim| match *p {
            Prim::Triangle(t, ..) => Some(t.map(|i| clip[i as usize])),
            _ => None,
        };
        let in_front = polygon
            .iter()
            .filter_map(corners)
            .all(|t| t.iter().all(|v| v[3] > 0.0));
        let area: f64 = polygon
            .iter()
            .filter_map(corners)
            .map(|[a, b, d]| clip_det(a, b, d) / (a[3] * b[3] * d[3]))
            .sum();
        for p in polygon.iter_mut() {
            let Some([a, b, d]) = corners(p) else {
                continue;
            };
            let back = if in_front {
                shows_back(area)
            } else {
                shows_back(clip_det(a, b, d))
            };
            if let Prim::Triangle(t, provoking, _) = p
                && back
            {
                *t = t.map(|i| i + n);
                *provoking += n;
            }
        }
    }
    out
}

/// Draws that wait to go to Direct3D as one: the primitives of
/// glBegin and glEnd pairs and array draws that follow each other
/// with the same state.
///
/// A program that draws a triangle or a quad at a time (Oni: 2700
/// glEnd a frame for 3450 triangles) would otherwise pay Direct3D's
/// work for a draw each time: the pipeline's setup, the card's state,
/// a command. The primitives and their order are those the program
/// gave, so the picture is the one it would be drawn one by one.
///
/// They hold everything they are drawn with by value: the device's
/// state (`Applied`), and vertices that the texture matrices and the
/// lights were applied to at their draw, or OpenGL's lights and
/// materials as the card has them (`card`) with vertices the card
/// lights. So the program may set
/// states after them and they are still drawn as they were. What they
/// hold by name is the textures and the buffers, and what they change
/// is the buffers: `flush_waiting` draws them before any function
/// runs that isn't known to leave those alone (`keeps_waiting`).
#[derive(Clone, Debug, Default)]
pub struct Waiting {
    /// The context that draws them, and its stamp when the last of
    /// them was added: a draw of the context with that stamp has their
    /// state.
    context: u32,
    stamp: u64,
    /// The stamp of the context's lighting then. Not saved: a draw
    /// after a load compares the card's state itself.
    lit_stamp: u64,
    applied: Applied,
    /// OpenGL's part of the card's state, when the card transforms and
    /// lights them (`tnl::state_of`): draws join only with the same.
    card: Option<hal::Gl>,
    /// The vertices the processor transforms.
    vertices: Vec<Vertex>,
    /// The vertices the card transforms, in the words the card takes
    /// them in (`pack`): the draw's command is made of them as they
    /// are.
    packed: Vec<u32>,
    prims: Vec<Prim>,
}

impl Waiting {
    /// Whether the card lights the vertices, and so takes their
    /// normals.
    fn lit(&self) -> bool {
        self.card.as_ref().is_some_and(|gl| gl.lighting.is_some())
    }

    /// How many vertices wait.
    fn count(&self) -> usize {
        match &self.card {
            Some(_) => self.packed.len() / packed_words(self.lit()),
            None => self.vertices.len(),
        }
    }
}

/// The words of a vertex the card transforms: its position, its
/// normal if the card lights it (`lit`), its color and two numbers
/// for each unit, which is the card's layout of `layout` and of
/// `lit_layout` (`hal::toadforce::card_layout`).
const fn packed_words(lit: bool) -> usize {
    if lit { 7 + 2 * UNITS } else { 4 + 2 * UNITS }
}

/// Add the vertex `v` to `out` as the card takes it, with the color
/// `color` and its texture coordinates through `matrices`: the words
/// `hal::toadforce::card_vertex` makes of `pipeline_vertex`'s.
fn pack(
    out: &mut Vec<u32>,
    v: &ImmVertex,
    color: u32,
    matrices: &[Option<&Matrix>; UNITS],
    lit: bool,
) {
    let [x, y, z, _] = homogeneous(v.position).map(f32::to_bits);
    let tex: [[u32; 4]; UNITS] =
        std::array::from_fn(|u| texture_coords(matrices[u], v.tex[u]).map(f32::to_bits));
    const { assert!(UNITS == 2) };
    let [s, t] = [tex[0], tex[1]];
    if lit {
        let [nx, ny, nz] = v.normal.map(f32::to_bits);
        out.extend_from_slice(&[x, y, z, nx, ny, nz, color, s[0], s[1], t[0], t[1]]);
    } else {
        out.extend_from_slice(&[x, y, z, color, s[0], s[1], t[0], t[1]]);
    }
}

/// Add the vertices `raw` of the context `c` to `out` as the card takes
/// them.
fn pack_given(out: &mut Vec<u32>, raw: &[ImmVertex], c: &Context, lit: bool) {
    let matrices = texture_matrices(c);
    out.reserve(raw.len() * packed_words(lit));
    for v in raw {
        // A vertex lit before its draw has that color, with the lights off
        // since.
        let color = v.lit.map_or(argb(v.color), |lit| lit[0]);
        pack(out, v, color, &matrices, lit);
    }
}

/// A packed vertex as a saved state has it.
fn unpacked(words: &[u32], lit: bool) -> SavedVertex {
    let number = |i: usize| f32::from_bits(words[i]);
    let rest = if lit { 6 } else { 3 };
    SavedVertex {
        position: [number(0), number(1), number(2), 1.0],
        normal: if lit {
            [number(3), number(4), number(5)]
        } else {
            [0.0; 3]
        },
        color: words[rest],
        tex: std::array::from_fn(|u| {
            [number(rest + 1 + 2 * u), number(rest + 2 + 2 * u), 0.0, 1.0]
        }),
    }
}

/// A waiting vertex in a saved state.
#[derive(Clone, Copy, Debug, Default)]
struct SavedVertex {
    position: [f32; 4],
    normal: [f32; 3],
    color: u32,
    tex: [[f32; 4]; UNITS],
}

crate::state_fields!(SavedVertex {
    position,
    normal,
    color,
    tex
});

/// The vertices that wait at most: a draw that would take them past
/// this goes after a flush.
const WAITING_VERTICES: usize = 8192;

// A saved state has the vertices as OpenGL's are (position, normal,
// color and a set of coordinates for each unit) and each primitive as
// six words.
// The stamp isn't saved: a loaded context has another.
impl crate::savestate::State for Waiting {
    fn save(&self, w: &mut crate::savestate::Writer) {
        self.context.save(w);
        self.applied.save(w);
        self.card.save(w);
        let lit = self.lit();
        let vertices: Vec<SavedVertex> = match &self.card {
            Some(_) => self
                .packed
                .chunks_exact(packed_words(lit))
                .map(|words| unpacked(words, lit))
                .collect(),
            None => self
                .vertices
                .iter()
                .map(|v| SavedVertex {
                    position: v.position,
                    normal: v.normal,
                    color: v.diffuse.unwrap_or(0),
                    tex: std::array::from_fn(|u| v.tex[u]),
                })
                .collect(),
        };
        vertices.save(w);
        let prims: Vec<[u32; 6]> = self
            .prims
            .iter()
            .map(|p| match *p {
                Prim::Point(a) => [0, a, 0, 0, 0, 0],
                Prim::Line(a, b, flat) => [1, a, b, 0, flat, 0],
                Prim::Triangle([a, b, c], flat, edges) => [2, a, b, c, flat, edges as u32],
            })
            .collect();
        prims.save(w);
    }

    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        self.context.load(r)?;
        self.applied.load(r)?;
        self.card.load(r)?;
        let mut vertices: Vec<SavedVertex> = Vec::new();
        vertices.load(r)?;
        self.vertices.clear();
        self.packed.clear();
        match &self.card {
            Some(_) => {
                let lit = self.lit();
                for saved in &vertices {
                    let v = ImmVertex {
                        position: saved.position,
                        normal: saved.normal,
                        tex: saved.tex,
                        ..ImmVertex::default()
                    };
                    pack(&mut self.packed, &v, saved.color, &[None; UNITS], lit);
                }
            }
            None => self.vertices = vertices.iter().map(waiting_vertex).collect(),
        }
        let mut prims: Vec<[u32; 6]> = Vec::new();
        prims.load(r)?;
        self.prims = prims
            .iter()
            .map(|&[kind, a, b, c, flat, edges]| match kind {
                0 => Prim::Point(a),
                1 => Prim::Line(a, b, flat),
                _ => Prim::Triangle([a, b, c], flat, edges as u8),
            })
            .collect();
        self.stamp = 0;
        Ok(())
    }
}

/// Draws that wait, of every kind of primitive, and whether two are
/// the same but for the stamp: for the test of their saved state.
#[cfg(test)]
pub fn waiting_for_tests() -> Waiting {
    // The card lights them, so they have their normals.
    let vertex = |x: f32| {
        let mut v = ImmVertex {
            position: [x, 2.0, 3.0, 1.0],
            normal: [0.0, x, 1.0],
            ..ImmVertex::default()
        };
        v.tex[1] = [0.25, 0.5, 0.0, 1.0];
        let mut words = Vec::new();
        pack(&mut words, &v, 0x8040_2010, &[None; UNITS], true);
        words
    };
    Waiting {
        context: 0,
        stamp: 77,
        lit_stamp: 0,
        applied: Applied {
            inner: 5,
            render: vec![(7, 1)],
            stages: vec![(0, 1, 4)],
            textures: std::array::from_fn(|u| u as u32 + 9),
            world: std::array::from_fn(|i| i as f32),
            projection: IDENTITY,
            scissor: Some([1, 2, 3, 4]),
            depth_bias: -3,
            color_off: true,
            ..Applied::default()
        },
        card: Some(hal::Gl {
            states: vec![(3, 1)],
            lighting: Some(hal::toadforce::GlLighting {
                ambient: [0.25, 0.5, 1.0],
                back: Some(Default::default()),
                lights: vec![Default::default(); 2],
                ..Default::default()
            }),
        }),
        vertices: Vec::new(),
        packed: (0..4).flat_map(|i| vertex(i as f32)).collect(),
        prims: vec![
            Prim::Point(3),
            Prim::Line(0, 1, 1),
            Prim::Triangle([0, 1, 2], 2, 5),
        ],
    }
}

#[cfg(test)]
pub fn same_waiting(a: &Waiting, b: &Waiting) -> bool {
    a.context == b.context
        && a.applied.same(&b.applied)
        && a.card == b.card
        && a.vertices == b.vertices
        && a.packed == b.packed
        && a.prims == b.prims
}

/// A saved waiting vertex as the pipeline takes it.
fn waiting_vertex(v: &SavedVertex) -> Vertex {
    let mut out = Vertex {
        position: v.position,
        normal: v.normal,
        diffuse: Some(v.color),
        ..Vertex::default()
    };
    out.tex[..UNITS].copy_from_slice(&v.tex);
    out
}

/// The process of the context the draws `w` wait for, None when the
/// context is gone.
pub fn waiting_pid(w: &Waiting, s: &super::State) -> Option<u32> {
    let c = s.contexts.get(w.context as usize)?.as_ref()?;
    Some(c.pid)
}

/// The primitives `prims` as the card's lists: runs of points (1),
/// lines (2) and triangles (4) in their order, with the places of
/// their vertices. The card takes a flat primitive's color from its
/// last vertex (`FLAT_VERTEX`), so with `flat` a triangle starts after
/// the vertex that gives its color, wound as it was.
///
/// The first list is made in `room`, whose contents go.
fn card_lists(prims: &[Prim], flat: bool, mut room: Vec<u32>) -> Vec<(u32, Vec<u32>)> {
    room.clear();
    let mut out: Vec<(u32, Vec<u32>)> = Vec::new();
    for p in prims {
        let (kind, places): (u32, [u32; 3]) = match *p {
            Prim::Point(a) => (1, [a; 3]),
            Prim::Line(a, b, _) => (2, [a, b, b]),
            Prim::Triangle([a, b, c], provoking, _) if flat && provoking == a => (4, [b, c, a]),
            Prim::Triangle([a, b, c], provoking, _) if flat && provoking == b => (4, [c, a, b]),
            Prim::Triangle(t, ..) => (4, t),
        };
        // Each kind's number of places by itself: with a length that isn't
        // known, the copy is a call of the C library's memcpy.
        let add = |list: &mut Vec<u32>| match kind {
            1 => list.push(places[0]),
            2 => list.extend_from_slice(&[places[0], places[1]]),
            _ => list.extend_from_slice(&places),
        };
        match out.last_mut() {
            Some((last, list)) if *last == kind => add(list),
            _ => {
                // The draws that wait are nearly always of one kind, so
                // the first list gets room for all the primitives. A
                // later list, after a change of kind, grows as it
                // fills: room for the rest in each would add up when
                // the kinds alternate.
                let mut list = std::mem::take(&mut room);
                let count = if out.is_empty() { prims.len() } else { 1 };
                list.reserve(count * (kind as usize).min(3));
                add(&mut list);
                out.push((kind, list));
            }
        }
    }
    out
}

/// Whether the primitives of the kind `kind` are polygons.
fn is_polygon(kind: u32) -> bool {
    matches!(
        kind,
        GL_TRIANGLES | GL_TRIANGLE_STRIP | GL_TRIANGLE_FAN | GL_QUADS | GL_QUAD_STRIP | GL_POLYGON
    )
}

/// Whether the primitives of a draw are polygons, rather than lines or
/// points: one draw has one kind.
fn polygons(prims: &[Prim]) -> bool {
    matches!(prims.first(), Some(Prim::Triangle(..)))
}

/// The bias that `bias`, a polygon offset, gives `prims` on a 3dfx card,
/// whose bias goes for all it draws: the offset moves no lines or points.
fn bias_of(bias: i16, prims: &[Prim]) -> i16 {
    match polygons(prims) {
        true => bias,
        false => 0,
    }
}

/// Draw what waits (`Waiting`), if anything does.
pub fn flush_waiting(cpu: &mut Cpu) {
    let Some(mut w) = state(cpu).waiting.take() else {
        return;
    };
    // A ToadForce knows by itself what the offset moves.
    w.applied.depth_bias = bias_of(w.applied.depth_bias, &w.prims);
    draw_waiting(cpu, &w);
    state(cpu).spare.keep(w);
}

/// Draw `w`, which waited.
fn draw_waiting(cpu: &mut Cpu, w: &Waiting) {
    let put = {
        let _profile = crate::profile::zone(crate::profile::Zone::OpenGlApply);
        put(cpu, &w.applied, w.card.is_some())
    };
    if !put {
        return;
    }
    let inner = w.applied.inner;
    let Some(gl) = &w.card else {
        let _ = d3d_draw::draw_prims(cpu, inner, 8, &layout(), &w.vertices, &w.prims, 0);
        return;
    };
    let flat = w.applied.render.contains(&(RS_SHADEMODE, 1));
    let room = std::mem::take(&mut state(cpu).spare.places);
    let mut lists = card_lists(&w.prims, flat, room);
    let layout = if gl.lighting.is_some() {
        lit_layout()
    } else {
        layout()
    };
    let count = w.count() as u32;
    if !d3d_draw::draw_gl(cpu, inner, &layout, &w.packed, count, gl, &lists) {
        // `tnl::checks` gave the card a draw it doesn't take, or the
        // target isn't in card memory, where Direct3D's pipeline draws
        // nothing either (`d3d::draw::rasterize`). The count shows it.
        static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        hal::toadforce::count_gl(cpu, tnl::COUNT_REFUSED, 1);
        if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            cpu.bus
                .log_string("[W32] OPENGL32: the card refused draws it was to transform");
        }
    }
    if let Some((_, places)) = lists.first_mut() {
        state(cpu).spare.places = std::mem::take(places);
    }
}

/// Memory of draws that waited and are drawn, for the next ones: a
/// program that changes its state often makes thousands of them a second.
/// What is in it is of no use to them, and is cleared before they use it.
#[derive(Clone, Debug, Default)]
pub struct Spare {
    packed: Vec<u32>,
    prims: Vec<Prim>,
    /// `card_lists`' first list.
    places: Vec<u32>,
}

impl Spare {
    /// Keep the memory of `w`. A list that never got any doesn't take the
    /// place of one that has some.
    fn keep(&mut self, w: Waiting) {
        fn emptied<T>(kept: &mut Vec<T>, mut list: Vec<T>) {
            if list.capacity() > kept.capacity() {
                list.clear();
                *kept = list;
            }
        }
        emptied(&mut self.packed, w.packed);
        emptied(&mut self.prims, w.prims);
    }
}

/// The vertices of a draw: those glBegin and glEnd, a display list or
/// a rectangle made, or the elements of the arrays a glDrawArrays or a
/// glDrawElements reads.
enum Source<'a> {
    Vertices(&'a [ImmVertex]),
    Arrays(&'a Arrays),
}

impl Source<'_> {
    fn len(&self) -> usize {
        match self {
            Source::Vertices(v) => v.len(),
            Source::Arrays(a) => a.n,
        }
    }
}

/// Draw `kind` primitives (OpenGL's) of the vertices of `source`, as
/// the program gave them, in the order `order` or as they are. With
/// `order`, the vertices it doesn't name aren't lit.
///
/// The card transforms and lights them where `tnl::checks` says it
/// does as the processor would; otherwise they are lit here and go
/// through Direct3D's pipeline. Either way they join the draws that
/// wait if those have the context's state and go the same way, and
/// wait themselves otherwise, after those are drawn. The arrays'
/// vertices go to the card in its words straight from their bytes
/// (`Arrays::pack_from`) where nothing else needs them as
/// `ImmVertex`es: no texture coordinates generated, and the card
/// transforming them.
fn draw(cpu: &mut Cpu, kind: u32, source: Source<'_>, order: Option<&[u32]>) {
    draw_or_join(cpu, kind, source, order, false);
}

/// `draw`, but with `joining` only if the draw joins those that wait, or
/// draws nothing: false, with nothing drawn or changed, if it doesn't.
fn draw_or_join(
    cpu: &mut Cpu,
    kind: u32,
    source: Source<'_>,
    order: Option<&[u32]>,
    joining: bool,
) -> bool {
    let mut scratch = std::mem::take(&mut state(cpu).scratch);
    let done = draw_in(cpu, kind, source, order, &mut scratch, joining);
    scratch.prims.clear();
    state(cpu).scratch = scratch;
    done
}

/// Memory for a draw's work, kept from one to the next: a program that
/// draws a triangle or a quad at a time makes thousands of draws a frame.
#[derive(Clone, Debug, Default)]
pub struct Scratch {
    /// 0, 1, 2 and so on: the order of a draw that gives none.
    counting: Vec<u32>,
    /// The draw's primitives.
    prims: Vec<Prim>,
}

impl Scratch {
    /// 0 to `count` - 1, and the primitives' memory.
    fn split(&mut self, count: usize) -> (&[u32], &mut Vec<Prim>) {
        if self.counting.len() < count {
            self.counting
                .extend(self.counting.len() as u32..count as u32);
        }
        (&self.counting[..count], &mut self.prims)
    }

    /// `first` and the numbers after it, `count` of them.
    fn order(&mut self, first: usize, count: usize) -> &[u32] {
        &self.split(first + count).0[first..]
    }
}

/// `draw_or_join`, working in `scratch`, whose primitives are empty.
fn draw_in(
    cpu: &mut Cpu,
    kind: u32,
    source: Source<'_>,
    order: Option<&[u32]>,
    scratch: &mut Scratch,
    joining: bool,
) -> bool {
    let count = source.len();
    if count == 0 {
        return true;
    }
    let _profile = crate::profile::zone(crate::profile::Zone::OpenGl);
    let Some((index, _)) = current(cpu) else {
        return true;
    };
    let Some(Some(c)) = state(cpu).contexts.get(index) else {
        return true;
    };
    if c.target == 0 {
        return true;
    }
    let dd = c.dd;
    let transforms = hal::transforms_gl(cpu, dd);
    let st = state(cpu);
    let Some(Some(c)) = st.contexts.get_mut(index) else {
        return true;
    };
    let faces = !(c.caps & CAP_CULL_FACE != 0 && c.cull_face == GL_FRONT_AND_BACK);
    // The order a glDrawElements gives, whose vertices are the only
    // ones the processor lights.
    let named = order;
    let (all, prims) = scratch.split(count);
    let order = order.unwrap_or(all);
    let triangles = is_polygon(kind);
    if triangles && !faces {
        return true;
    }
    add_primitives(kind, order, prims);
    // Nothing is drawn with a viewport off the buffers.
    if prims.is_empty() || applied_of(c, &st.lists).is_none() {
        return true;
    }
    // The arrays' vertices are made only where something takes them
    // as `ImmVertex`es: the texture coordinates generated below, or
    // the processor's way. None is lit before its draw.
    let made: Vec<ImmVertex>;
    let (raw, arrays) = match source {
        Source::Vertices(v) => (v, None),
        Source::Arrays(a) if texgen::generates(c) => {
            made = a.vertices();
            (&made[..], None)
        }
        Source::Arrays(a) => (&[][..], Some(a)),
    };
    // The texture coordinates the context generates take the place of
    // the vertices' own from here, on the card's way and the
    // processor's, for a draw that draws something.
    let generated = texgen::generate(c, raw);
    let raw = generated.as_deref().unwrap_or(raw);
    let per = polygon_triangles(kind);
    let path = match transforms {
        Ok(()) => match tnl::state_of(c) {
            Ok(_) => tnl::checks(c, per, prims.len(), arrays.is_none() && lit_before(raw)),
            Err(why) => Err(*why),
        },
        Err(true) => Err(Why::Asked),
        Err(false) => Err(Why::NoCard),
    };
    let stamp = c.stamp();
    let lit_stamp = super::Stamped::stamp(&c.lighting);
    let on_card = path.is_ok();
    // The draws that wait take this one if they are the context's, go
    // the same way and have its state: its stamp, or the state made
    // anew and equal.
    // The card's state is the context's copy (`tnl::state_of`), which
    // the two stamps stand for.
    let joins = st.waiting.as_ref().is_some_and(|w| {
        w.context == index as u32
            && w.card.is_some() == on_card
            && w.count() + count <= WAITING_VERTICES
            && ((w.stamp == stamp && w.lit_stamp == lit_stamp)
                || (applied_of(c, &st.lists).is_some_and(|a| a.same(&w.applied))
                    && (!on_card || w.card.as_ref() == card_of(c))))
            && bias_of(w.applied.depth_bias, &w.prims) == bias_of(w.applied.depth_bias, prims)
    });
    if joining && !joins {
        return false;
    }
    // `counter` is the place of the ToadForce's count the draw adds to.
    let (vertices, counter) = match path {
        // The card's vertices go to those that wait as they are
        // packed, below.
        Ok(()) => (Vec::new(), tnl::COUNT_CARD),
        Err(why) => {
            let made: Vec<ImmVertex>;
            let raw = match arrays {
                Some(a) => {
                    made = a.vertices();
                    &made[..]
                }
                None => raw,
            };
            let used = named.map(|order| {
                let mut used = vec![false; count];
                for &i in order {
                    used[i as usize] = true;
                }
                used
            });
            let (vertices, backs) = shaded(c, raw, used.as_deref());
            // Points and lines take the front colors.
            let vertices = match backs {
                Some(backs) if triangles => back_faces(c, &vertices, &backs, prims, per),
                _ => vertices,
            };
            (vertices, tnl::count_of(why))
        }
    };
    c.drawn = true;
    let n = count as u64;
    // The card's vertices as it takes them, added to `packed`.
    let lit = on_card && card_of(c).is_some_and(|gl| gl.lighting.is_some());
    let pack_all = |c: &Context, packed: &mut Vec<u32>| match arrays {
        Some(a) => a.pack_from(packed, &texture_matrices(c), lit),
        None => pack_given(packed, raw, c, lit),
    };
    if let Some(w) = st.waiting.as_mut().filter(|_| joins) {
        let first = w.count() as u32;
        w.stamp = stamp;
        w.lit_stamp = lit_stamp;
        match on_card {
            true => pack_all(c, &mut w.packed),
            false => w.vertices.extend_from_slice(&vertices),
        }
        w.prims.extend(prims.iter().map(|p| match *p {
            Prim::Point(a) => Prim::Point(a + first),
            Prim::Line(a, b, flat) => Prim::Line(a + first, b + first, flat + first),
            Prim::Triangle(t, flat, edges) => {
                Prim::Triangle(t.map(|i| i + first), flat + first, edges)
            }
        }));
    } else {
        let Some(applied) = applied_of(c, &st.lists).cloned() else {
            return true;
        };
        let card = if on_card { card_of(c).cloned() } else { None };
        let mut packed = Vec::new();
        if on_card {
            packed = std::mem::take(&mut st.spare.packed);
            pack_all(c, &mut packed);
        }
        let spare = std::mem::take(&mut st.spare.prims);
        let waiting = Waiting {
            context: index as u32,
            stamp,
            lit_stamp,
            applied,
            card,
            vertices,
            packed,
            prims: std::mem::replace(prims, spare),
        };
        flush_waiting(cpu);
        state(cpu).waiting = Some(waiting);
    }
    hal::toadforce::count_gl(cpu, counter, 1);
    if on_card {
        hal::toadforce::count_gl(cpu, tnl::COUNT_VERTICES, n);
    }
    true
}

/// The card's state of the context `c`, when it has one that is made
/// for its stamps.
fn card_of(c: &Context) -> Option<&hal::Gl> {
    let stamps = (c.stamp(), super::Stamped::stamp(&c.lighting));
    match &c.card {
        Some((a, b, Ok(gl))) if (*a, *b) == stamps => Some(gl),
        _ => None,
    }
}

// Fragments that aren't a primitive's.

/// A rectangle of fragments of one color and depth: pixels of a bitmap
/// or of a copy of pixels (`raster.rs`), from (`x`, `y`) of the window
/// from the bottom left, `width` by `height` of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fragments {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// ARGB.
    pub color: u32,
    /// The window's depth, from 0 to 1.
    pub z: f32,
}

/// The rectangles of fragments drawn with one call at most.
const FRAGMENTS_AT_ONCE: usize = 0x4000;

/// Each corner of a rectangle of fragments as the pipeline takes it:
/// where it is in the target with its depth and rhw, a color, the fog
/// factor as the specular color's alpha, and two sets of two texture
/// coordinates.
fn fragment_layout() -> Layout {
    Layout::of(FVF_XYZRHW | FVF_DIFFUSE | FVF_SPECULAR | 2 << 8).expect("a valid FVF")
}

/// Draw the fragments `rects` of the current context, each with the
/// texture coordinates `tex` and at `distance` from the eye: those of
/// the current raster position (OpenGL 1.1, sections 3.6.4 and 4.3.3).
/// They go through the per-fragment operations a primitive's pixels go
/// through: texturing, fog, the scissor, alpha, stencil and depth
/// tests, blending, dithering and the color mask, the card's as for
/// any draw, on a 3dfx card and on a ToadForce. None of a polygon's
/// own state applies (culling, the polygon mode, polygon offset), nor
/// the viewport, which only placed the raster position, nor the clip
/// planes, which only decided whether it is valid.
///
/// Each rectangle, cut to the buffers, is two triangles of vertices on
/// the screen, which cover its pixels' centres and none other
/// (`Drawn::opengl`), drawn through Direct3D's pipeline as the
/// processor's vertices are. The draws that wait are drawn first.
pub(super) fn draw_fragments(
    cpu: &mut Cpu,
    rects: &[Fragments],
    tex: &[[f32; 4]; UNITS],
    distance: f32,
) {
    if rects.is_empty() {
        return;
    }
    let Some((index, _)) = current(cpu) else {
        return;
    };
    flush_waiting(cpu);
    let st = state(cpu);
    let Some(Some(c)) = st.contexts.get_mut(index) else {
        return;
    };
    if c.target == 0 || c.width == 0 || c.height == 0 {
        return;
    }
    // The part of each rectangle on the buffers, worked out in 64 bits:
    // glBitmap's moves can take the raster position anywhere, and a
    // rectangle far off the buffers has none.
    let (buffer_w, buffer_h) = (i64::from(c.width), i64::from(c.height));
    let rects: Vec<Fragments> = rects
        .iter()
        .filter_map(|r| {
            let (x, y) = (i64::from(r.x), i64::from(r.y));
            let (left, right) = (x.max(0), (x + i64::from(r.width)).min(buffer_w));
            let (bottom, top) = (y.max(0), (y + i64::from(r.height)).min(buffer_h));
            (left < right && bottom < top).then(|| Fragments {
                x: left as i32,
                y: bottom as i32,
                width: (right - left) as i32,
                height: (top - bottom) as i32,
                ..*r
            })
        })
        .collect();
    if rects.is_empty() {
        return;
    }
    let whole = inner_device::Viewport7 {
        x: 0,
        y: 0,
        width: c.width,
        height: c.height,
        min_z: 0.0,
        max_z: 1.0,
    };
    let mut applied = applied_in(c, st.lists.textures(c.lists.group), whole, IDENTITY);
    for (s, v) in &mut applied.render {
        *v = match *s {
            // D3DCULL_NONE, D3DFILL_SOLID, D3DSHADE_FLAT.
            RS_CULLMODE => 1,
            RS_FILLMODE => 3,
            RS_SHADEMODE => 1,
            // The clip planes cut the raster position, not its fragments.
            RS_CLIPPLANEENABLE => 0,
            // Nor does the polygon offset move them.
            RS_SLOPESCALEDEPTHBIAS | RS_DEPTHBIAS => 0,
            _ => *v,
        };
    }
    applied.planes = Since(Vec::new());
    applied.depth_bias = 0;
    // Fog by the raster position's distance, as the vertices' fog
    // factor; without fog, none of it.
    let fog = (c.caps & CAP_FOG != 0).then(|| {
        let [density, start, end] = c.fog;
        pipeline::fog_factor(fog_mode(c), start, end, density, distance)
    });
    let specular = fog.map_or(0xFF00_0000, |f| {
        ((f.clamp(0.0, 1.0) * 255.0 + 0.5) as u32) << 24
    });
    let tex = tex.map(|t| texture_coords(None, t));
    let height = c.height as f32;
    c.drawn = true;
    let layout = fragment_layout();
    for chunk in rects.chunks(FRAGMENTS_AT_ONCE) {
        let mut vertices = Vec::with_capacity(4 * chunk.len());
        let mut prims = Vec::with_capacity(2 * chunk.len());
        for r in chunk {
            let (left, right) = (r.x as f32, (r.x + r.width) as f32);
            let top = height - (r.y + r.height) as f32;
            let bottom = height - r.y as f32;
            let first = vertices.len() as u32;
            for (x, y) in [(left, top), (right, top), (right, bottom), (left, bottom)] {
                let mut v = Vertex {
                    position: [x, y, r.z, 1.0],
                    diffuse: Some(r.color),
                    specular: Some(specular),
                    ..Vertex::default()
                };
                v.tex[..UNITS].copy_from_slice(&tex);
                vertices.push(v);
            }
            let [a, b, c, d] = [first, first + 1, first + 2, first + 3];
            prims.push(Prim::Triangle([a, b, c], c, 7));
            prims.push(Prim::Triangle([a, c, d], d, 7));
        }
        if !put(cpu, &applied, false) {
            return;
        }
        let _ = d3d_draw::draw_prims(cpu, applied.inner, 8, &layout, &vertices, &prims, 0);
    }
}

/// Whether a primitive is one there is.
pub(super) fn valid_kind(kind: u32) -> bool {
    kind <= GL_POLYGON
}

// Immediate mode.

/// glBegin(mode).
pub fn begin(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !valid_kind(args[0]) {
        error(cpu, GL_INVALID_ENUM);
        return Some(0);
    }
    let Some(c) = ctx(cpu) else {
        return Some(0);
    };
    // A glBegin between glBegin and glEnd doesn't get here: the calls
    // are refused there (`lists::refused`).
    start(c, args[0]);
    Some(0)
}

/// Gather the vertices of a primitive of the kind `kind` from here on.
#[inline]
pub(super) fn start(c: &mut Context, kind: u32) {
    c.begin = Some(kind);
    c.vertices.clear();
}

/// glEnd().
pub fn end(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let profile = crate::profile::zone(crate::profile::Zone::OpenGlEnd);
    let Some(c) = ctx(cpu) else {
        return Some(0);
    };
    let Some(kind) = c.begin.take() else {
        error(cpu, GL_INVALID_OPERATION);
        return Some(0);
    };
    let mut gathered = std::mem::take(&mut c.vertices);
    drop(profile);
    draw(cpu, kind, Source::Vertices(&gathered), None);
    // The next glBegin's vertices go in the same memory.
    if let Some(c) = ctx(cpu) {
        gathered.clear();
        c.vertices = gathered;
    }
    Some(0)
}

/// Whether glEnd's draw in the context at `index` looks like one that
/// joins the draws that wait: they are the same context's and have its
/// state, and there is room. That is nearly every glEnd of a game that
/// gives each triangle a glBegin and glEnd of its own.
pub(super) fn end_may_join(cpu: &mut Cpu, index: usize) -> bool {
    let st = state(cpu);
    let Some(Some(c)) = st.contexts.get(index) else {
        return false;
    };
    c.begin.is_some()
        && st.waiting.as_ref().is_some_and(|w| {
            w.context as usize == index
                && w.stamp == c.stamp()
                && w.lit_stamp == super::Stamped::stamp(&c.lighting)
                && w.count() + c.vertices.len() <= WAITING_VERTICES
        })
}

/// glEnd in the context at `index` where `end_may_join` said yes and the
/// card transforms the vertices: the draws that wait have the context's
/// state, so all that is left to look at is what this draw's vertices and
/// primitives ask for, and they go straight to those that wait. Gives the
/// vertices added, 0 where they make no primitive. None, with nothing
/// changed, where `draw_in` has to look at the draw.
fn join(st: &mut State, index: usize) -> Option<usize> {
    let c = st.contexts.get_mut(index)?.as_mut()?;
    let w = st.waiting.as_mut()?;
    let kind = c.begin?;
    let raw = &c.vertices[..];
    let triangles = is_polygon(kind);
    let culled = c.caps & CAP_CULL_FACE != 0 && c.cull_face == GL_FRONT_AND_BACK;
    if w.card.is_none()
        || raw.is_empty()
        || lit_before(raw)
        || triangles && culled
        || texgen::generates(c)
        // The offset moves polygons alone (`bias_of`).
        || w.applied.depth_bias != 0 && triangles != polygons(&w.prims)
    {
        return None;
    }
    // The primitives built and joined count as `draw_in`'s do.
    let _profile = crate::profile::zone(crate::profile::Zone::OpenGl);
    let before = w.prims.len();
    add_primitives(kind, st.scratch.order(w.count(), raw.len()), &mut w.prims);
    let added = w.prims.len() - before;
    if added != 0 {
        if tnl::checks(c, polygon_triangles(kind), added, false).is_err() {
            w.prims.truncate(before);
            return None;
        }
        let lit = w.lit();
        pack_given(&mut w.packed, raw, c, lit);
    }
    let vertices = if added != 0 { raw.len() } else { 0 };
    c.drawn |= added != 0;
    c.begin = None;
    c.vertices.clear();
    Some(vertices)
}

/// glEnd in the running thread's context, which is at `index`, if its
/// draw joins the draws that wait: false, with nothing changed, if it
/// doesn't, and `end` has to run.
pub(super) fn end_joining(cpu: &mut Cpu, index: usize) -> bool {
    let _profile = crate::profile::zone(crate::profile::Zone::OpenGlEnd);
    fn context(cpu: &mut Cpu, index: usize) -> Option<&mut Context> {
        state(cpu).contexts.get_mut(index)?.as_mut()
    }
    // Only draws that wait for the card can take this one the short way.
    // Where the processor transforms them, as it does every draw on a 3dfx
    // card, the card is asked for once, by `draw_in`.
    let st = state(cpu);
    let for_card = st.waiting.as_ref().is_some_and(|w| w.card.is_some());
    let dd = match st.contexts.get(index) {
        Some(Some(c)) if for_card => Some(c.dd),
        _ => None,
    };
    if let Some(dd) = dd
        && hal::transforms_gl(cpu, dd).is_ok()
        && let Some(vertices) = join(state(cpu), index)
    {
        if vertices != 0 {
            hal::toadforce::count_gl(cpu, tnl::COUNT_CARD, 1);
            hal::toadforce::count_gl(cpu, tnl::COUNT_VERTICES, vertices as u64);
        }
        return true;
    }
    let Some(c) = context(cpu, index) else {
        return false;
    };
    let Some(kind) = c.begin.take() else {
        return false;
    };
    let mut gathered = std::mem::take(&mut c.vertices);
    let done = draw_or_join(cpu, kind, Source::Vertices(&gathered), None, true);
    if let Some(c) = context(cpu, index) {
        if done {
            gathered.clear();
        } else {
            c.begin = Some(kind);
        }
        c.vertices = gathered;
    }
    done
}

/// The texture matrices of the context's units that aren't the
/// identity.
fn texture_matrices(c: &Context) -> [Option<&Matrix>; UNITS] {
    std::array::from_fn(|u| c.texture_matrix[u].last().filter(|m| **m != IDENTITY))
}

/// Texture coordinates through a texture matrix, and divided by q.
fn texture_coords(m: Option<&Matrix>, t: [f32; 4]) -> [f32; 4] {
    let t = match m {
        Some(m) => matrix::apply(m, t),
        None => t,
    };
    if t[3] != 1.0 && t[3] != 0.0 {
        [t[0] / t[3], t[1] / t[3], t[2] / t[3], 1.0]
    } else {
        t
    }
}

/// A vertex of glVertex: one with the current color and texture
/// coordinates, between glBegin and glEnd.
pub fn vertex(cpu: &mut Cpu, position: [f32; 4]) {
    let _profile = crate::profile::zone(crate::profile::Zone::OpenGlVertex);
    if let Some(c) = ctx(cpu) {
        add_vertex(c, position);
    }
}

/// `vertex` in the context `c`.
#[inline]
pub(super) fn add_vertex(c: &mut Context, position: [f32; 4]) {
    if c.begin.is_none() {
        return;
    }
    let v = ImmVertex {
        position,
        normal: c.normal,
        color: c.color,
        lit: None,
        tex: c.tex_coord,
    };
    c.vertices.push(v);
}

/// A position with w divided in, as the pipeline takes (x, y, z, 1).
fn homogeneous(p: [f32; 4]) -> [f32; 4] {
    if p[3] != 1.0 && p[3] != 0.0 {
        [p[0] / p[3], p[1] / p[3], p[2] / p[3], 1.0]
    } else {
        p
    }
}

// Vertex arrays.

/// The bytes of one value of `kind`.
pub(super) fn type_size(kind: u32) -> Option<u32> {
    Some(match kind {
        GL_BYTE | GL_UNSIGNED_BYTE => 1,
        GL_SHORT | GL_UNSIGNED_SHORT => 2,
        GL_INT | GL_UNSIGNED_INT | GL_FLOAT => 4,
        GL_DOUBLE => 8,
        _ => return None,
    })
}

/// Set an array's pointer: `sizes` are the sizes it may have.
fn pointer(cpu: &mut Cpu, which: fn(&mut Context) -> &mut Array, args: [u32; 4], sizes: &[u32]) {
    let [size, kind, stride, at] = args;
    if !sizes.contains(&size) || (stride as i32) < 0 {
        error(cpu, GL_INVALID_VALUE);
        return;
    }
    if type_size(kind).is_none() {
        error(cpu, GL_INVALID_ENUM);
        return;
    }
    if let Some(c) = ctx(cpu) {
        let a = which(c);
        a.size = size;
        a.kind = kind;
        a.stride = stride;
        a.at = at;
    }
}

/// glVertexPointer(size, type, stride, pointer).
pub fn vertex_pointer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let a = [args[0], args[1], args[2], args[3]];
    pointer(cpu, |c| &mut c.vertex_array, a, &[2, 3, 4]);
    Some(0)
}

/// glColorPointer(size, type, stride, pointer).
pub fn color_pointer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let a = [args[0], args[1], args[2], args[3]];
    pointer(cpu, |c| &mut c.color_array, a, &[3, 4]);
    Some(0)
}

/// glTexCoordPointer(size, type, stride, pointer), for the client's
/// active unit.
pub fn tex_coord_pointer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let a = [args[0], args[1], args[2], args[3]];
    pointer(
        cpu,
        |c| &mut c.tex_array[c.client_unit as usize],
        a,
        &[1, 2, 3, 4],
    );
    Some(0)
}

/// glNormalPointer(type, stride, pointer): of signed types only.
pub fn normal_pointer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if ![GL_BYTE, GL_SHORT, GL_INT, GL_FLOAT, GL_DOUBLE].contains(&args[0]) {
        error(cpu, GL_INVALID_ENUM);
        return Some(0);
    }
    let a = [3, args[0], args[1], args[2]];
    pointer(cpu, |c| &mut c.normal_array, a, &[3]);
    Some(0)
}

/// glEdgeFlagPointer, glIndexPointer: kept nowhere, as nothing draws
/// with them.
pub fn ignore_pointer(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// glInterleavedArrays(format, stride, pointer).
pub fn interleaved_arrays(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [format, stride, at] = [args[0], args[1], args[2]];
    // Each format: texture coordinates, color (size, type), normal and
    // vertex sizes, as the table of the specification has them.
    let (t, color, n, v): (u32, Option<(u32, u32)>, bool, u32) = match format {
        0x2A20 => (0, None, false, 2),
        0x2A21 => (0, None, false, 3),
        0x2A22 => (0, Some((4, GL_UNSIGNED_BYTE)), false, 2),
        0x2A23 => (0, Some((4, GL_UNSIGNED_BYTE)), false, 3),
        0x2A24 => (0, Some((3, GL_FLOAT)), false, 3),
        0x2A25 => (0, None, true, 3),
        0x2A26 => (0, Some((4, GL_FLOAT)), true, 3),
        0x2A27 => (2, None, false, 3),
        0x2A28 => (4, None, false, 4),
        0x2A29 => (2, Some((4, GL_UNSIGNED_BYTE)), false, 3),
        0x2A2A => (2, Some((3, GL_FLOAT)), false, 3),
        0x2A2B => (2, None, true, 3),
        0x2A2C => (2, Some((4, GL_FLOAT)), true, 3),
        0x2A2D => (4, Some((4, GL_FLOAT)), true, 4),
        _ => {
            error(cpu, GL_INVALID_ENUM);
            return Some(0);
        }
    };
    let color_bytes = color.map_or(0, |(s, k)| if k == GL_FLOAT { 4 * s } else { 4 });
    let size = 4 * t + color_bytes + if n { 12 } else { 0 } + 4 * v;
    let stride = if stride == 0 { size } else { stride };
    let Some(c) = ctx(cpu) else {
        return Some(0);
    };
    let unit = c.client_unit as usize;
    let mut offset = 0;
    c.tex_array[unit] = Array {
        enabled: t > 0,
        size: t,
        kind: GL_FLOAT,
        stride,
        at: at + offset,
    };
    offset += 4 * t;
    c.color_array = match color {
        Some((s, k)) => Array {
            enabled: true,
            size: s,
            kind: k,
            stride,
            at: at + offset,
        },
        None => Array::default(),
    };
    offset += color_bytes;
    c.normal_array = Array {
        enabled: n,
        size: 3,
        kind: GL_FLOAT,
        stride,
        at: at + offset,
    };
    offset += if n { 12 } else { 0 };
    c.vertex_array = Array {
        enabled: true,
        size: v,
        kind: GL_FLOAT,
        stride,
        at: at + offset,
    };
    Some(0)
}

/// The bytes of one element of the array `a`, and from one to the
/// next. A display list reads the arrays' elements by it too (`lists`).
pub(super) fn element_size(a: &Array) -> Option<(u32, u32)> {
    let bytes = a.size.checked_mul(type_size(a.kind)?)?;
    Some((bytes, if a.stride == 0 { bytes } else { a.stride }))
}

/// An array's bytes for the elements `first` to `last`, and the stride
/// they are at in them. None if they aren't all in memory.
fn array_bytes(cpu: &mut Cpu, a: &Array, first: u32, last: u32) -> Option<(Vec<u8>, usize)> {
    let (elem, stride) = element_size(a)?;
    let start = a.at.checked_add(first.checked_mul(stride)?)?;
    let len = ((last - first) as usize) * stride as usize + elem as usize;
    if a.at == 0 || len > 0x1000_0000 || !cpu.bus.guest_probe(start, len, false) {
        return None;
    }
    let mut bytes = vec![0u8; len];
    cpu.bus.guest_read_bytes(start, &mut bytes);
    Some((bytes, stride as usize))
}

/// The `size` values of `kind` at the start of `b`, as floats; colors
/// of integers are 0 to 1.
fn values(b: &[u8], kind: u32, size: u32, normalize: bool) -> [f32; 4] {
    let mut out = [0.0; 4];
    for (i, o) in out.iter_mut().enumerate().take(size as usize) {
        *o = match kind {
            GL_FLOAT => {
                let at = 4 * i;
                f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
            }
            GL_DOUBLE => {
                let at = 8 * i;
                let mut d = [0u8; 8];
                d.copy_from_slice(&b[at..at + 8]);
                f64::from_le_bytes(d) as f32
            }
            GL_UNSIGNED_BYTE => {
                let v = b[i] as f32;
                if normalize { v / 255.0 } else { v }
            }
            GL_BYTE => {
                let v = b[i] as i8 as f32;
                if normalize { v / 127.0 } else { v }
            }
            GL_UNSIGNED_SHORT => {
                let v = u16::from_le_bytes([b[2 * i], b[2 * i + 1]]) as f32;
                if normalize { v / 65535.0 } else { v }
            }
            GL_SHORT => {
                let v = i16::from_le_bytes([b[2 * i], b[2 * i + 1]]) as f32;
                if normalize { v / 32767.0 } else { v }
            }
            GL_UNSIGNED_INT => {
                let v = u32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]);
                if normalize {
                    v as f32 / u32::MAX as f32
                } else {
                    v as f32
                }
            }
            _ => {
                let v = i32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]);
                if normalize {
                    v as f32 / i32::MAX as f32
                } else {
                    v as f32
                }
            }
        };
    }
    out
}

/// A normal of an array as table 2.6 converts it: signed integers to
/// (2c + 1) / (2^b - 1).
fn normal_values(b: &[u8], kind: u32) -> [f32; 3] {
    let v = values(b, kind, 3, false);
    let bits = match kind {
        GL_BYTE => 8,
        GL_SHORT => 16,
        GL_INT => 32,
        _ => return [v[0], v[1], v[2]],
    };
    [v[0], v[1], v[2]].map(|x| signed_unit(x as f64, bits))
}

/// One array's bytes for the elements of a draw (`array_bytes`), with
/// the array's size and type.
#[derive(Clone, Debug)]
struct ArrayBytes {
    bytes: Vec<u8>,
    stride: usize,
    size: u32,
    kind: u32,
}

impl ArrayBytes {
    fn read(cpu: &mut Cpu, a: &Array, first: u32, last: u32) -> Option<ArrayBytes> {
        let (bytes, stride) = array_bytes(cpu, a, first, last)?;
        Some(ArrayBytes {
            bytes,
            stride,
            size: a.size,
            kind: a.kind,
        })
    }

    /// The bytes of element `i` on.
    fn at(&self, i: usize) -> &[u8] {
        &self.bytes[i * self.stride..]
    }

    /// Element `i` as a color (`values`): 0 to 1, alpha 1 where the
    /// array has none.
    fn color(&self, i: usize) -> [f32; 4] {
        let mut v = values(self.at(i), self.kind, self.size, true);
        if self.size < 4 {
            v[3] = 1.0;
        }
        v
    }

    /// Element `i` as a color in the card's ARGB: `argb` of `color`.
    /// Four unsigned bytes, the colors games give most, are the
    /// card's bytes as they are: `argb` gives each byte back from its
    /// value / 255.
    fn argb(&self, i: usize) -> u32 {
        if self.kind == GL_UNSIGNED_BYTE && self.size == 4 {
            let b = self.at(i);
            u32::from(b[3]) << 24 | u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2])
        } else {
            argb(self.color(i))
        }
    }

    /// Element `i` as texture coordinates: q is 1 where the array has
    /// none.
    fn tex(&self, i: usize) -> [f32; 4] {
        let mut t = values(self.at(i), self.kind, self.size, false);
        if self.size != 4 {
            t[3] = 1.0;
        }
        t
    }
}

/// The elements `first` to `last` of the current context's arrays as
/// a draw reads them: the bytes of each array it takes, and the
/// current color, normal and texture coordinates, which stand in for
/// the arrays it doesn't (`read`). A draw on the card packs its words
/// from them (`pack_from`); one on the processor makes `ImmVertex`es
/// of them (`vertex`).
#[derive(Clone, Debug)]
struct Arrays {
    n: usize,
    positions: ArrayBytes,
    colors: Option<ArrayBytes>,
    normals: Option<ArrayBytes>,
    texs: [Option<ArrayBytes>; UNITS],
    color: [f32; 4],
    normal: [f32; 3],
    tex: [[f32; 4]; UNITS],
}

impl Arrays {
    /// Read the elements `first` to `last` of the current context's
    /// arrays. None without a vertex array, or with its elements not
    /// all in memory. Another array that is on and whose elements
    /// aren't all in memory counts as off. So does the normal array
    /// where nothing takes normals.
    fn read(cpu: &mut Cpu, first: u32, last: u32) -> Option<Arrays> {
        let c = ctx(cpu)?;
        let (va, ca, na, ta) = (c.vertex_array, c.color_array, c.normal_array, c.tex_array);
        // Lighting takes the normals, and so do sphere maps, with
        // lighting off too.
        let reads_normals = na.enabled && (c.caps & CAP_LIGHTING != 0 || texgen::takes_normals(c));
        if !va.enabled || last < first {
            return None;
        }
        let positions = ArrayBytes::read(cpu, &va, first, last)?;
        let colors = if ca.enabled {
            ArrayBytes::read(cpu, &ca, first, last)
        } else {
            None
        };
        let normals = if reads_normals {
            ArrayBytes::read(cpu, &na, first, last)
        } else {
            None
        };
        let texs: [Option<ArrayBytes>; UNITS] = std::array::from_fn(|u| {
            if ta[u].enabled {
                ArrayBytes::read(cpu, &ta[u], first, last)
            } else {
                None
            }
        });
        let c = ctx(cpu)?;
        Some(Arrays {
            n: (last - first + 1) as usize,
            positions,
            colors,
            normals,
            texs,
            color: c.color,
            normal: c.normal,
            tex: c.tex_coord,
        })
    }

    /// The position of vertex `i`: z 0 and w 1 where the array has
    /// none.
    fn position(&self, i: usize) -> [f32; 4] {
        let a = &self.positions;
        let mut p = values(a.at(i), a.kind, a.size, false);
        if a.size < 4 {
            p[3] = 1.0;
        }
        if a.size < 3 {
            p[2] = 0.0;
        }
        p
    }

    fn normal(&self, i: usize) -> [f32; 3] {
        match &self.normals {
            Some(a) => normal_values(a.at(i), a.kind),
            None => self.normal,
        }
    }

    /// Vertex `i` as the arrays give it.
    fn vertex(&self, i: usize) -> ImmVertex {
        ImmVertex {
            position: self.position(i),
            normal: self.normal(i),
            color: self.colors.as_ref().map_or(self.color, |a| a.color(i)),
            lit: None,
            tex: std::array::from_fn(|u| self.texs[u].as_ref().map_or(self.tex[u], |a| a.tex(i))),
        }
    }

    /// All the vertices.
    fn vertices(&self) -> Vec<ImmVertex> {
        (0..self.n).map(|i| self.vertex(i)).collect()
    }

    /// Add the vertices to `out` as the card takes them, the words
    /// `pack` makes of `vertices` (none is lit before its draw),
    /// without making those first. What an array that is off gives
    /// is the same for every vertex, and is worked out once.
    fn pack_from(&self, out: &mut Vec<u32>, matrices: &[Option<&Matrix>; UNITS], lit: bool) {
        const { assert!(UNITS == 2) };
        let color = argb(self.color);
        let tex: [Option<[u32; 4]>; UNITS] = std::array::from_fn(|u| {
            self.texs[u]
                .is_none()
                .then(|| texture_coords(matrices[u], self.tex[u]).map(f32::to_bits))
        });
        out.reserve(self.n * packed_words(lit));
        for i in 0..self.n {
            let [x, y, z, _] = homogeneous(self.position(i)).map(f32::to_bits);
            let color = self.colors.as_ref().map_or(color, |a| a.argb(i));
            let [s, t]: [[u32; 4]; UNITS] =
                std::array::from_fn(|u| match (&self.texs[u], tex[u]) {
                    (Some(a), _) => texture_coords(matrices[u], a.tex(i)).map(f32::to_bits),
                    (None, t) => t.unwrap_or_default(),
                });
            if lit {
                let [nx, ny, nz] = self.normal(i).map(f32::to_bits);
                out.extend_from_slice(&[x, y, z, nx, ny, nz, color, s[0], s[1], t[0], t[1]]);
            } else {
                out.extend_from_slice(&[x, y, z, color, s[0], s[1], t[0], t[1]]);
            }
        }
    }
}

/// The vertices `first` to `last` of the current context's arrays, as
/// they are there, with the current color, normal and texture
/// coordinates where an array is off. None without a vertex array.
fn gather(cpu: &mut Cpu, first: u32, last: u32) -> Option<Vec<ImmVertex>> {
    Arrays::read(cpu, first, last).map(|a| a.vertices())
}

/// glArrayElement(i): a vertex of the arrays, between glBegin and
/// glEnd.
pub fn array_element(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let i = args[0];
    let Some(vertices) = gather(cpu, i, i) else {
        return Some(0);
    };
    let Some(&v) = vertices.first() else {
        return Some(0);
    };
    let Some(c) = ctx(cpu) else {
        return Some(0);
    };
    if c.begin.is_some() {
        c.vertices.push(v);
    }
    Some(0)
}

/// glDrawArrays(mode, first, count).
pub fn draw_arrays(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [kind, first, count] = [args[0], args[1], args[2]];
    if !valid_kind(kind) {
        error(cpu, GL_INVALID_ENUM);
        return Some(0);
    }
    if (count as i32) < 0 {
        error(cpu, GL_INVALID_VALUE);
        return Some(0);
    }
    if count == 0 {
        return Some(0);
    }
    // A range past the end of the address space is a program's error.
    let Some(last) = first.checked_add(count - 1) else {
        return Some(0);
    };
    if let Some(a) = Arrays::read(cpu, first, last) {
        draw(cpu, kind, Source::Arrays(&a), None);
    }
    Some(0)
}

/// glDrawElements(mode, count, type, indices).
pub fn draw_elements(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [kind, count, index_kind, at] = [args[0], args[1], args[2], args[3]];
    if !valid_kind(kind) {
        error(cpu, GL_INVALID_ENUM);
        return Some(0);
    }
    if (count as i32) < 0 {
        error(cpu, GL_INVALID_VALUE);
        return Some(0);
    }
    let size = match index_kind {
        GL_UNSIGNED_BYTE => 1,
        GL_UNSIGNED_SHORT => 2,
        GL_UNSIGNED_INT => 4,
        _ => {
            error(cpu, GL_INVALID_ENUM);
            return Some(0);
        }
    };
    if count == 0 {
        return Some(0);
    }
    let len = count as usize * size;
    if at == 0 || !cpu.bus.guest_probe(at, len, false) {
        return Some(0);
    }
    let mut bytes = vec![0u8; len];
    cpu.bus.guest_read_bytes(at, &mut bytes);
    // The indices, made into places among the elements `first` to
    // `last` below.
    let mut order: Vec<u32> = match size {
        1 => bytes.iter().map(|&b| b as u32).collect(),
        2 => bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&b| u16::from_le_bytes(b) as u32)
            .collect(),
        _ => bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&b| u32::from_le_bytes(b))
            .collect(),
    };
    let first = order.iter().copied().min().unwrap_or(0);
    let last = order.iter().copied().max().unwrap_or(0);
    // A range far wider than the indices is a program's error.
    if last - first > 0x10_0000 {
        return Some(0);
    }
    let Some(a) = Arrays::read(cpu, first, last) else {
        return Some(0);
    };
    for i in &mut order {
        *i -= first;
    }
    draw(cpu, kind, Source::Arrays(&a), Some(&order));
    Some(0)
}

/// A vertex with everything glVertex takes from the current values:
/// its position, and the normal, color and texture coordinates in
/// force when it was given. None of them is through a matrix or the
/// lights.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Whole {
    pub position: [f32; 4],
    pub normal: [f32; 3],
    pub color: [f32; 4],
    pub tex: [[f32; 4]; UNITS],
}

/// How many of a run's first vertices were given before the run set
/// a color, a normal and each unit's texture coordinates: those take
/// the current values of when the run is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Inherit {
    pub color: u32,
    pub normal: u32,
    pub tex: [u32; UNITS],
}

/// Draw `kind` primitives of `vertices`, a glBegin to glEnd run that
/// a display list kept as its vertices, as glEnd draws those it
/// gathered: each is the vertex glVertex would have made, with the
/// current values where the run set none before it, and `draw`
/// transforms and lights them on the card or here. False, with
/// nothing drawn, without a context or between a glBegin and its
/// glEnd, where the run's own glBegin is an error.
pub(super) fn draw_run(cpu: &mut Cpu, kind: u32, vertices: &[Whole], inherit: &Inherit) -> bool {
    let Some(c) = ctx(cpu) else {
        return false;
    };
    if c.begin.is_some() {
        return false;
    }
    let profile = crate::profile::zone(crate::profile::Zone::OpenGlEnd);
    // As glBegin leaves them.
    c.vertices.clear();
    let (color, normal, tex) = (c.color, c.normal, c.tex_coord);
    let out: Vec<ImmVertex> = vertices
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let i = i as u32;
            ImmVertex {
                position: v.position,
                normal: if i < inherit.normal { normal } else { v.normal },
                color: if i < inherit.color { color } else { v.color },
                lit: None,
                tex: std::array::from_fn(|u| if i < inherit.tex[u] { tex[u] } else { v.tex[u] }),
            }
        })
        .collect();
    drop(profile);
    draw(cpu, kind, Source::Vertices(&out), None);
    true
}

/// glLockArraysEXT(first, count) and glUnlockArraysEXT(): the arrays
/// are read as they are drawn either way.
pub fn lock_arrays(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// glRectf(x1, y1, x2, y2) and the others, as floats.
fn rect(cpu: &mut Cpu, r: [f32; 4]) {
    let Some(c) = ctx(cpu) else {
        return;
    };
    // A rectangle is a polygon of four vertices, lit as glVertex's are.
    let corners = [[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]];
    let vertices = corners.map(|[x, y]| ImmVertex {
        position: [x, y, 0.0, 1.0],
        normal: c.normal,
        color: c.color,
        lit: None,
        tex: c.tex_coord,
    });
    draw(cpu, GL_POLYGON, Source::Vertices(&vertices), None);
}

/// glRectf(x1, y1, x2, y2).
pub fn rectf(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    rect(cpu, std::array::from_fn(|i| super::f(args, i)));
    Some(0)
}

/// glRectd(x1, y1, x2, y2).
pub fn rectd(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    rect(cpu, std::array::from_fn(|i| super::d(args, 2 * i) as f32));
    Some(0)
}

/// glRecti(x1, y1, x2, y2).
pub fn recti(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    rect(cpu, std::array::from_fn(|i| args[i] as i32 as f32));
    Some(0)
}

/// glRects(x1, y1, x2, y2): shorts, whose words' top halves the caller
/// may leave as they were.
pub fn rects(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    rect(cpu, std::array::from_fn(|i| args[i] as u16 as i16 as f32));
    Some(0)
}

/// glRectfv(v1, v2).
pub fn rectfv(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if let (Some(a), Some(b)) = (
        super::read_floats(cpu, args[0], 2),
        super::read_floats(cpu, args[1], 2),
    ) {
        rect(cpu, [a[0], a[1], b[0], b[1]]);
    }
    Some(0)
}

// Clearing.

/// Clear the context at `index`'s color buffer, depth buffer, or both,
/// in the scissor box if it is on and `whole` isn't asked for.
fn clear_in(cpu: &mut Cpu, index: usize, color: bool, depth: bool, whole: bool) {
    let Some(Some(c)) = state(cpu).contexts.get(index) else {
        return;
    };
    if c.target == 0 {
        return;
    }
    let rects = if !whole && c.caps & CAP_SCISSOR_TEST != 0 {
        let [l, t, r, b] = scissor_rect(c);
        vec![[l as i32, t as i32, r as i32, b as i32]]
    } else {
        Vec::new()
    };
    let fill_color = (color && c.color_mask[..3].iter().any(|&m| m)).then(|| argb(c.clear_color));
    let fill_depth = (depth && c.depth_mask).then_some(c.clear_depth.clamp(0.0, 1.0));
    let inner = c.inner;
    if !rects.is_empty() && rects[0][0] >= rects[0][2] {
        return;
    }
    let Some(d) = inner_device::get(cpu, inner).cloned() else {
        return;
    };
    let fill = hal::Fill {
        target: fill_color,
        depth: fill_depth,
        stencil: None,
    };
    hal::clear(cpu, &d, &rects, fill);
}

/// Clear the whole of the context at `index`'s buffers, as new ones
/// are.
pub fn clear_buffers(cpu: &mut Cpu, index: usize, color: bool, depth: bool) {
    clear_in(cpu, index, color, depth, true);
}

/// glClear(mask).
pub fn clear(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mask = args[0];
    if mask & !(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT | GL_STENCIL_BUFFER_BIT | 0x200) != 0 {
        error(cpu, GL_INVALID_VALUE);
        return Some(0);
    }
    let Some((index, _)) = current(cpu) else {
        return Some(0);
    };
    clear_in(
        cpu,
        index,
        mask & GL_COLOR_BUFFER_BIT != 0,
        mask & GL_DEPTH_BUFFER_BIT != 0,
        false,
    );
    if let Some(c) = ctx(cpu) {
        c.drawn = true;
    }
    Some(0)
}

// Finishing.

/// glFlush() and glFinish(): a single-buffered context's drawing is
/// shown.
pub fn flush(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let Some((index, _)) = current(cpu) else {
        return Some(0);
    };
    let show = state(cpu).contexts[index]
        .as_ref()
        .is_some_and(|c| c.drawn && !super::wgl::double_buffered(c.format));
    if show {
        super::wgl::present(cpu, index);
    }
    Some(0)
}

/// glReadPixels(x, y, width, height, format, type, pixels).
pub fn read_pixels(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [x, y, width, height, format, kind, at] = [
        args[0], args[1], args[2], args[3], args[4], args[5], args[6],
    ];
    let (w, h) = (width as i32, height as i32);
    if w < 0 || h < 0 {
        error(cpu, GL_INVALID_VALUE);
        return Some(0);
    }
    let components = match format {
        GL_RGB | GL_BGR_EXT => 3,
        GL_RGBA | GL_BGRA_EXT => 4,
        GL_DEPTH_COMPONENT => return read_depth(cpu, [x, y, width, height], kind, at),
        _ => {
            error(cpu, GL_INVALID_ENUM);
            return Some(0);
        }
    };
    // GL_UNSIGNED_BYTE, or a packed type the driver takes, with a
    // format of as many components (`texture::pixel_layout`): a type
    // that texels may come in comes back too.
    let packed = if kind == GL_UNSIGNED_BYTE {
        None
    } else {
        let types = super::wgl::packed_pixels(cpu);
        match texture::pixel_layout(format, kind, types) {
            Ok((_, _, Some(packed))) => Some(packed),
            Ok(_) => {
                error(cpu, GL_INVALID_ENUM);
                return Some(0);
            }
            Err(e) => {
                error(cpu, e);
                return Some(0);
            }
        }
    };
    // The bytes of a pixel.
    let components = packed.map_or(components, |p| p.0);
    if w == 0 || h == 0 || at == 0 {
        return Some(0);
    }
    let Some((stride, start)) = pack_place(cpu, width, height, components, at) else {
        return Some(0);
    };
    let Some(pixels) = texture::read_frame(cpu, x as i32, y as i32, width, height) else {
        return Some(0);
    };
    let mut row = Vec::with_capacity((width * components) as usize);
    for r in 0..height {
        row.clear();
        for p in &pixels[(r * width) as usize..((r + 1) * width) as usize] {
            let [red, g, b, a] = *p;
            if let Some(packed) = packed {
                let v = texture::pack_pixel(*p, format, packed).to_le_bytes();
                row.extend_from_slice(&v[..packed.0 as usize]);
                continue;
            }
            match format {
                GL_RGB => row.extend_from_slice(&[red, g, b]),
                GL_BGR_EXT => row.extend_from_slice(&[b, g, red]),
                GL_BGRA_EXT => row.extend_from_slice(&[b, g, red, a]),
                _ => row.extend_from_slice(&[red, g, b, a]),
            }
        }
        cpu.bus.guest_write_bytes(start + r * stride, &row);
    }
    Some(0)
}

/// Where glReadPixels writes a `width` by `height` rectangle of pixels
/// of `bytes` bytes into the program's buffer at `at`, as the pack
/// settings (glPixelStorei) lay it out: the distance from one row to the
/// next and the first pixel's address. None if the buffer can't hold
/// it, or isn't all writable memory: nothing is read then.
fn pack_place(cpu: &mut Cpu, width: u32, height: u32, bytes: u32, at: u32) -> Option<(u32, u32)> {
    let pack = ctx(cpu).map_or([4, 0, 0, 0], |c| c.pack);
    let row_pixels = if pack[1] > 0 { pack[1] } else { width };
    let stride = row_pixels
        .checked_mul(bytes)?
        .checked_next_multiple_of(pack[0].max(1))?;
    let skip = pack[2]
        .checked_mul(stride)?
        .checked_add(pack[3].checked_mul(bytes)?)?;
    let len = stride
        .checked_mul(height - 1)?
        .checked_add(width.checked_mul(bytes)?)?;
    let start = at.checked_add(skip)?;
    cpu.bus
        .guest_probe(start, len as usize, true)
        .then_some((stride, start))
}

/// glReadPixels of GL_DEPTH_COMPONENT: the depth buffer's values in
/// `kind`. The buffer holds 16 bits, `z`, for a depth of z / 65535, which
/// a float gets as it is and an integer as OpenGL 1.1 converts a
/// component for the program (section 4.3.2, the inverse of table 2.6):
/// (2^b - 1) * depth for an unsigned type of b bits, ((2^b - 1) * depth -
/// 1) / 2 for a signed one, cut toward zero. GL_DEPTH_SCALE and
/// GL_DEPTH_BIAS are 1 and 0, as glPixelTransfer doesn't set them.
fn read_depth(cpu: &mut Cpu, [x, y, width, height]: [u32; 4], kind: u32, at: u32) -> Option<u32> {
    let bytes = match kind {
        GL_BYTE | GL_UNSIGNED_BYTE => 1,
        GL_SHORT | GL_UNSIGNED_SHORT => 2,
        GL_INT | GL_UNSIGNED_INT | GL_FLOAT => 4,
        _ => {
            error(cpu, GL_INVALID_ENUM);
            return Some(0);
        }
    };
    if width == 0 || height == 0 || at == 0 {
        return Some(0);
    }
    let Some((stride, start)) = pack_place(cpu, width, height, bytes, at) else {
        return Some(0);
    };
    let Some(depths) = texture::read_depth(cpu, x as i32, y as i32, width, height) else {
        return Some(0);
    };
    let mut row = Vec::with_capacity((width * bytes) as usize);
    for (r, line) in depths.chunks(width as usize).enumerate() {
        row.clear();
        for &z in line {
            let z = u32::from(z);
            match kind {
                GL_UNSIGNED_BYTE => row.push((z / 257) as u8),
                GL_BYTE => row.push((((z / 257) as i32 - 1) / 2) as i8 as u8),
                GL_UNSIGNED_SHORT => row.extend_from_slice(&(z as u16).to_le_bytes()),
                GL_SHORT => row.extend_from_slice(&(((z as i32 - 1) / 2) as i16).to_le_bytes()),
                GL_UNSIGNED_INT => row.extend_from_slice(&(z * 65537).to_le_bytes()),
                GL_INT => {
                    let v = ((i64::from(z) * 65537 - 1) / 2) as i32;
                    row.extend_from_slice(&v.to_le_bytes());
                }
                _ => row.extend_from_slice(&(z as f32 / 65535.0).to_le_bytes()),
            }
        }
        cpu.bus.guest_write_bytes(start + r as u32 * stride, &row);
    }
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_functions_map_in_order() {
        // GL_NEVER is D3DCMP_NEVER, GL_LEQUAL D3DCMP_LESSEQUAL.
        assert_eq!(compare(0x0200), 1);
        assert_eq!(compare(0x0203), 4);
        assert_eq!(compare(0x0207), 8);
    }

    /// Each way of drawing polygons has its own switch for the offset, and
    /// the device gets the two numbers as they are.
    #[test]
    fn the_polygon_offset_goes_by_the_switch_of_the_polygon_mode() {
        let mut c = super::super::new_context(0, 0, 1);
        c.offset = [-1.0, 2.5];
        let modes = [
            (super::super::state::GL_FILL, CAP_POLYGON_OFFSET_FILL),
            (GL_LINE, CAP_POLYGON_OFFSET_LINE),
            (GL_POINT, CAP_POLYGON_OFFSET_POINT),
        ];
        for (mode, _) in modes {
            for (_, on) in modes {
                c.polygon_mode = mode;
                c.caps = on;
                let mine = modes.contains(&(mode, on));
                let want = if mine { c.offset } else { [0.0; 2] };
                assert_eq!(polygon_offset(&c), want, "{mode:x} {on:x}");
            }
        }
        c.offset = [f32::NAN, f32::NEG_INFINITY];
        assert_eq!(polygon_offset(&c), [0.0, -16777216.0]);
    }

    /// Lines and points of a 3dfx card get no polygon offset, so they
    /// aren't drawn together with triangles that have one.
    #[test]
    fn a_polygon_offset_is_the_triangles_alone() {
        let triangle = primitives(GL_TRIANGLES, &[0, 1, 2]);
        let line = primitives(GL_LINES, &[0, 1]);
        let point = primitives(GL_POINTS, &[0]);
        assert_eq!(
            [&triangle, &line, &point].map(|p| bias_of(-3, p)),
            [-3, 0, 0]
        );
        assert_eq!([&triangle, &line, &point].map(|p| bias_of(0, p)), [0; 3]);
    }

    #[test]
    fn a_viewport_past_the_left_edge_keeps_its_place() {
        let mut c = super::super::new_context(0, 0, 1);
        c.width = 640;
        c.height = 480;
        c.viewport = [-100, 0, 700, 480];
        let (v, fit) = super::super::wgl::inner_viewport(&c).expect("on the buffers");
        assert_eq!((v.x, v.width), (0, 600));
        // OpenGL's left edge, x -1, is 100 pixels left of the buffers.
        let x = matrix::apply(&fit, [-1.0, 0.0, 0.0, 1.0])[0];
        let pixel = (x + 1.0) / 2.0 * v.width as f32 + v.x as f32;
        assert!((pixel + 100.0).abs() < 1e-3);
        // One inside the buffers is drawn as it is.
        c.viewport = [10, 20, 300, 200];
        let (v, fit) = super::super::wgl::inner_viewport(&c).expect("on the buffers");
        assert_eq!((v.x, v.y, v.width, v.height), (10, 260, 300, 200));
        assert_eq!(fit, IDENTITY);
    }

    /// The vertex each primitive takes its flat color from.
    fn provoking(kind: u32, n: u32) -> Vec<u32> {
        let order: Vec<u32> = (0..n).collect();
        primitives(kind, &order)
            .iter()
            .map(|p| match *p {
                Prim::Point(i) => i,
                Prim::Line(_, _, p) | Prim::Triangle(_, p, _) => p,
            })
            .collect()
    }

    #[test]
    fn flat_colors_come_from_the_vertices_opengl_gives() {
        // Table 2.6 of the OpenGL 1.1 specification, counting from 0.
        assert_eq!(provoking(GL_POINTS, 3), [0, 1, 2]);
        assert_eq!(provoking(GL_LINES, 5), [1, 3]);
        assert_eq!(provoking(GL_LINE_STRIP, 4), [1, 2, 3]);
        assert_eq!(provoking(GL_LINE_LOOP, 3), [1, 2, 0]);
        assert_eq!(provoking(GL_TRIANGLES, 7), [2, 5]);
        assert_eq!(provoking(GL_TRIANGLE_STRIP, 5), [2, 3, 4]);
        assert_eq!(provoking(GL_TRIANGLE_FAN, 5), [2, 3, 4]);
        assert_eq!(provoking(GL_QUADS, 9), [3, 3, 7, 7]);
        assert_eq!(provoking(GL_QUAD_STRIP, 7), [3, 3, 5, 5]);
        assert_eq!(provoking(GL_POLYGON, 5), [0, 0, 0]);
    }

    #[test]
    fn primitives_keep_their_winding() {
        assert_eq!(
            primitives(GL_TRIANGLE_STRIP, &[0, 1, 2, 3]),
            [
                Prim::Triangle([0, 1, 2], 2, 7),
                Prim::Triangle([2, 1, 3], 3, 7),
            ]
        );
        assert_eq!(
            primitives(GL_QUADS, &[0, 1, 2, 3]),
            [
                Prim::Triangle([0, 1, 2], 3, 3),
                Prim::Triangle([0, 2, 3], 3, 6),
            ]
        );
        // Too few vertices make nothing, a loop of one no line.
        assert!(primitives(GL_LINE_LOOP, &[0]).is_empty());
        assert!(primitives(GL_TRIANGLE_FAN, &[0, 1]).is_empty());
    }

    #[test]
    fn the_cards_first_list_has_room_for_every_primitive() {
        let triangles: Vec<Prim> = (0..100)
            .map(|i| Prim::Triangle([3 * i, 3 * i + 1, 3 * i + 2], 3 * i + 2, 7))
            .collect();
        let lists = card_lists(&triangles, false, Vec::new());
        assert_eq!(lists, [(4, (0..300).collect::<Vec<u32>>())]);
        // The room it was made with: a list that grew to its 300 places
        // would have more.
        let room = Vec::<u32>::with_capacity(300).capacity();
        assert_eq!(lists[0].1.capacity(), room);

        // Kinds that alternate keep their order, and only the first
        // list has room for them all.
        let mixed: Vec<Prim> = (0..100)
            .flat_map(|i| [Prim::Point(i), Prim::Line(i, i + 1, i + 1)])
            .collect();
        let lists = card_lists(&mixed, false, vec![9; 3]);
        assert_eq!(lists.len(), 200);
        for (i, pair) in lists.as_chunks::<2>().0.iter().enumerate() {
            let i = i as u32;
            assert_eq!(*pair, [(1, vec![i]), (2, vec![i, i + 1])]);
        }
        assert!(lists[0].1.capacity() >= 200);
        assert!(lists[1..].iter().all(|(_, list)| list.capacity() < 200));
    }

    #[test]
    fn wireframe_leaves_out_the_diagonals_of_quads_and_polygons() {
        let edges = |kind: u32, n: u32| -> Vec<u8> {
            let order: Vec<u32> = (0..n).collect();
            primitives(kind, &order)
                .iter()
                .map(|p| match *p {
                    Prim::Triangle(_, _, e) => e,
                    _ => 0,
                })
                .collect()
        };
        assert_eq!(edges(GL_QUADS, 4), [3, 6]);
        assert_eq!(edges(GL_QUAD_STRIP, 6), [5, 6, 5, 6]);
        assert_eq!(edges(GL_POLYGON, 3), [7]);
        assert_eq!(edges(GL_POLYGON, 5), [3, 2, 6]);
        // A strip's and a fan's triangles are each drawn whole.
        assert_eq!(edges(GL_TRIANGLE_STRIP, 4), [7, 7]);
        assert_eq!(edges(GL_TRIANGLE_FAN, 4), [7, 7]);
    }

    #[test]
    fn a_polygon_shows_one_side_whatever_its_triangles_do() {
        let c = super::super::new_context(0, 0, 1);
        // A concave quad, counterclockwise as a whole, whose second
        // triangle (0, 2, 3) is clockwise.
        let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.5, 0.4]];
        let vertices: Vec<Vertex> = corners
            .iter()
            .map(|&[x, y]| Vertex {
                position: [x, y, 0.0, 1.0],
                ..Vertex::default()
            })
            .collect();
        let backs = [0; 4];
        let showing = |kind: u32| {
            let mut prims = primitives(kind, &[0, 1, 2, 3]);
            back_faces(&c, &vertices, &backs, &mut prims, polygon_triangles(kind));
            prims
                .iter()
                .map(|p| match *p {
                    Prim::Triangle(t, ..) => t[0] >= 4,
                    _ => false,
                })
                .collect::<Vec<_>>()
        };
        // Section 2.13.1: the quad's area, positive, shows the front of
        // both its triangles.
        assert_eq!(showing(GL_QUADS), [false, false]);
        assert_eq!(showing(GL_POLYGON), [false, false]);
        // As separate triangles each shows its own side.
        assert_eq!(showing(GL_TRIANGLE_FAN), [false, true]);
    }

    /// A packed vertex is the words the card's layout has for the
    /// vertex Direct3D's pipeline takes, with and without its normal,
    /// and comes back from a saved state as it went.
    #[test]
    fn a_packed_vertex_is_the_cards_layout_of_the_pipelines() {
        let v = ImmVertex {
            position: [2.0, -4.0, 6.0, 2.0],
            normal: [0.0, 0.6, 0.8],
            tex: [[0.25, 0.5, 0.0, 1.0], [3.0, 1.0, 0.0, 2.0]],
            ..ImmVertex::default()
        };
        let mut turned = IDENTITY;
        turned[12] = 0.5;
        let matrices = [Some(&turned), None];
        for (lit, layout) in [(false, layout()), (true, lit_layout())] {
            let mut packed = Vec::new();
            pack(&mut packed, &v, 0x8040_2010, &matrices, lit);
            let (_, size) = hal::toadforce::card_layout(&layout, 0);
            assert_eq!(packed_words(lit), size);
            let mut words = Vec::new();
            let vertex = pipeline_vertex(&v, 0x8040_2010, &matrices);
            hal::toadforce::card_vertex(&mut words, &layout, 0, &vertex);
            assert_eq!(packed, words, "lit {lit}");
            let saved = unpacked(&packed, lit);
            let again = ImmVertex {
                position: saved.position,
                normal: saved.normal,
                tex: saved.tex,
                ..ImmVertex::default()
            };
            let mut loaded = Vec::new();
            pack(&mut loaded, &again, saved.color, &[None; UNITS], lit);
            assert_eq!(loaded, packed, "lit {lit}");
        }
    }

    /// Whether the first context and the draws that wait are the same in
    /// `a` and `b` after a glEnd.
    fn same_after_end(a: &State, b: &State) -> bool {
        let left = |s: &State| {
            let c = s.contexts[0].as_ref().expect("a context");
            (c.begin, c.vertices.clone(), c.drawn, c.error)
        };
        let waiting = match (&a.waiting, &b.waiting) {
            (Some(a), Some(b)) => same_waiting(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        waiting && left(a) == left(b)
    }

    /// A glEnd that goes the short way (`end_joining`) leaves the draws
    /// that wait, the context and the counts as `end` does. Each kind of
    /// primitive comes after each other one, whole, with too few vertices
    /// or none, and with some lit before the draw by a glMaterial, in
    /// contexts whose draws the card takes, takes in part or draws none of.
    #[test]
    fn a_glend_that_joins_leaves_what_end_does() {
        use crate::video::adapter::{Adapter, VideoSetup};
        fn light(c: &mut Context) {
            c.caps |= CAP_LIGHTING;
            c.lighting.enabled = 1;
        }
        fn counts(cpu: &Cpu) -> [u64; tnl::COUNTS] {
            cpu.bus.win32.ddraw.hal_toadforce.gl_draws
        }
        // What the context has set, and whether every draw joins the one
        // before it, as the card takes them all.
        let settings: [(&str, fn(&mut Context), bool); 9] = [
            ("nothing", |_| {}, true),
            (
                "a texture matrix",
                |c| c.texture_matrix[1][0][12] = 0.5,
                true,
            ),
            ("GL_TEXTURE_GEN_S", |c| c.texgen[0].enabled = 1, true),
            ("GL_LIGHTING", light, true),
            (
                "two sides",
                |c| {
                    light(c);
                    c.lighting.two_side = true;
                },
                false,
            ),
            ("GL_FLAT", |c| c.shade_model = GL_FLAT, false),
            ("GL_LINE", |c| c.polygon_mode = GL_LINE, false),
            (
                "a polygon offset",
                |c| {
                    c.caps |= CAP_POLYGON_OFFSET_FILL;
                    c.offset = [0.0, 2.0];
                },
                false,
            ),
            (
                "no faces",
                |c| {
                    c.caps |= CAP_CULL_FACE;
                    c.cull_face = GL_FRONT_AND_BACK;
                },
                false,
            ),
        ];
        let raw = |n: u32, early: bool| -> Vec<ImmVertex> {
            (0..n)
                .map(|i| ImmVertex {
                    position: [i as f32 / 8.0, (i % 2) as f32, 0.5, 1.0],
                    normal: [0.0, 0.6, 0.8],
                    color: [i as f32 / 8.0, 0.5, 0.25, 1.0],
                    lit: (early && i < 2).then_some([0xFF10_2030, 0xFF40_5060]),
                    tex: [[i as f32, 0.5, 0.0, 1.0], [0.25, i as f32, 0.0, 2.0]],
                })
                .collect()
        };
        let gather = |cpu: &mut Cpu, kind: u32, vertices: Vec<ImmVertex>| {
            let c = ctx(cpu).expect("a context");
            start(c, kind);
            c.vertices = vertices;
            c.drawn = false;
        };
        // A glEnd after the draws of `before`, the short way if it can with
        // `short`: what it leaves, what it counts and whether it joined.
        let glend = |cpu: &mut Cpu, before: &State, kind, vertices, short: bool| {
            *state(cpu) = before.clone();
            gather(cpu, kind, vertices);
            let old = counts(cpu);
            let joined = short && end_may_join(cpu, 0) && end_joining(cpu, 0);
            if !joined {
                end(cpu, &[]);
            }
            let new = counts(cpu);
            let added: [u64; tnl::COUNTS] = std::array::from_fn(|i| new[i] - old[i]);
            (state(cpu).clone(), added, joined)
        };
        let mut cpu = Cpu::new(".".into());
        let setup = VideoSetup {
            adapter: Adapter::ToadForce,
            ..Default::default()
        };
        crate::video::bios::install(&mut cpu.bus, setup);
        let tid = super::super::super::user32::current_tid(&cpu);
        for (name, set, joins) in settings {
            // A context with buffers and without a Direct3D device: its
            // draws wait, and those that are flushed are gone.
            let mut c = super::super::new_context(0, 0, 1);
            c.target = 1;
            c.width = 64;
            c.height = 64;
            c.viewport = [0, 0, 64, 64];
            set(&mut c);
            let mut fresh = State::default();
            fresh.contexts.push(Some(c));
            fresh.current.push((tid, super::super::hglrc(0), 0));
            for first in GL_POINTS..=GL_POLYGON {
                *state(&mut cpu) = fresh.clone();
                gather(&mut cpu, first, raw(7, false));
                end(&mut cpu, &[]);
                let before = state(&mut cpu).clone();
                for kind in GL_POINTS..=GL_POLYGON {
                    for (n, early) in [(7, false), (7, true), (2, false), (0, false)] {
                        let vertices = raw(n, early);
                        let (usual, counted, _) =
                            glend(&mut cpu, &before, kind, vertices.clone(), false);
                        let (short, short_counted, joined) =
                            glend(&mut cpu, &before, kind, vertices, true);
                        let case = format!("{name}: {kind} of {n} after {first}, early {early}");
                        assert!(same_after_end(&usual, &short), "{case}");
                        assert_eq!(counted, short_counted, "{case}");
                        assert!(joined || early || !joins, "{case}: it didn't join");
                    }
                }
            }
        }
    }

    /// `size` values of `kind` for each of `n` elements, `stride`
    /// bytes apart, from a simple generator of bytes.
    fn array(n: usize, size: u32, kind: u32, stride: usize, seed: u32) -> ArrayBytes {
        let mut x = seed;
        let mut bytes = vec![0u8; n * stride + 8];
        let elem = (size * type_size(kind).unwrap()) as usize;
        for i in 0..n {
            for j in 0..elem {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                bytes[i * stride + j] = (x >> 24) as u8;
            }
            if kind == GL_FLOAT {
                // Floats a program gives: small, and w 1 or not.
                for k in 0..size as usize {
                    let at = i * stride + 4 * k;
                    let v = (bytes[at] as f32 - 128.0) / 16.0;
                    let v = if k == 3 && i % 2 == 0 { 1.0 } else { v };
                    bytes[at..at + 4].copy_from_slice(&v.to_le_bytes());
                }
            }
        }
        ArrayBytes {
            bytes,
            stride,
            size,
            kind,
        }
    }

    #[test]
    fn arrays_pack_as_their_vertices_do() {
        let n = 9;
        let mut scale = IDENTITY;
        scale[0] = 2.0;
        scale[13] = 0.5;
        let colors = [
            None,
            Some(array(n, 4, GL_UNSIGNED_BYTE, 16, 1)),
            Some(array(n, 3, GL_UNSIGNED_BYTE, 3, 2)),
            Some(array(n, 4, GL_FLOAT, 16, 3)),
            Some(array(n, 4, GL_SHORT, 8, 4)),
            Some(array(n, 4, GL_BYTE, 4, 9)),
        ];
        for (k, colors) in colors.into_iter().enumerate() {
            for positions in [array(n, 3, GL_FLOAT, 12, 5), array(n, 4, GL_FLOAT, 24, 6)] {
                // With a matrix on the unit whose array is on, and on
                // the one whose array is off.
                for matrices in [[None, None], [Some(&scale), None], [None, Some(&scale)]] {
                    // Coordinates of two numbers, and of four with a q.
                    let size = if k < 3 { 2 } else { 4 };
                    let arrays = Arrays {
                        n,
                        positions: positions.clone(),
                        colors: colors.clone(),
                        normals: (k % 2 == 0).then(|| array(n, 3, GL_SHORT, 6, 7)),
                        texs: [Some(array(n, size, GL_FLOAT, 16, 8)), None],
                        color: [0.25, 0.5, 1.5, 0.75],
                        normal: [0.0, 0.0, 1.0],
                        tex: [[0.0; 4], [0.5, 0.25, 0.0, 2.0]],
                    };
                    for lit in [false, true] {
                        let mut direct = Vec::new();
                        arrays.pack_from(&mut direct, &matrices, lit);
                        let mut made = Vec::new();
                        for v in arrays.vertices() {
                            pack(&mut made, &v, argb(v.color), &matrices, lit);
                        }
                        assert_eq!(direct, made, "colors {k} lit {lit}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_byte_color_is_its_own_argb() {
        for b in 0..=255u8 {
            let a = ArrayBytes {
                bytes: vec![b, 255 - b, b / 2, b ^ 0x5A],
                stride: 4,
                size: 4,
                kind: GL_UNSIGNED_BYTE,
            };
            assert_eq!(a.argb(0), argb(a.color(0)), "{b}");
        }
    }

    #[test]
    fn depth_goes_from_minus_one_to_zero() {
        let near = matrix::apply(&DEPTH_HALF, [0.0, 0.0, -1.0, 1.0]);
        let far = matrix::apply(&DEPTH_HALF, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(near[2], 0.0);
        assert_eq!(far[2], 1.0);
    }
}
