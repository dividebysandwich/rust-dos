//! The OpenGL host renderer ("The OpenGL renderer" in
//! `docs/toadforce.md`): the card's triangles drawn by the host's GPU,
//! behind `gpu::Host`.
//!
//! - **Targets.** Each surface the card draws into has a host texture:
//!   8 bits a channel for the 32-bit formats, 5-6-5 for `R5G6B5` (see
//!   `Colour`), and the host's 16-bit depth or 24-bit depth with
//!   stencil for the depth formats. A texture is filled from card
//!   memory when the card's pages say its copy is stale, and read back
//!   into the card's own bytes. One that is ahead of card memory is
//!   never filled from it. Row 0 of the surface is row 0 of the
//!   texture, so the host's window coordinates are the card's and
//!   nothing is turned over. A surface that is the top left part of
//!   another (`gpu::within`) has no texture of its own: the two are
//!   one texture, of the larger.
//! - **Textures** are decoded by the software renderer's decoders
//!   (`texture.rs`) and kept as 8 bits a channel, by the texture's
//!   description and the stamps of the memory it was read from. The
//!   host's sampler does the addressing and the filtering. An image
//!   that is a surface the host has a copy of ahead of card memory
//!   (`gpu::image_of`) is filled from the copy by a draw (`CONVERT`),
//!   which gives what the decoder gives for the bytes a read-back
//!   would write.
//! - **`CLEAR`, `FILL` and `BLT`** into a copy are the host's clear
//!   and its copy between framebuffers.
//! - **Programs.** The fragment shader is printed from the draw's
//!   steps (`shader.rs`), and kept by them. The depth and stencil
//!   tests, the blend, the write masks and the clip rectangle are the
//!   host's fixed state.
//! - **Vertices** come from the card in screen space. They are rounded
//!   to 1/256 of a pixel as `raster::setup` rounds them, and moved by
//!   half a pixel where the card's pixel centres are at whole
//!   coordinates, since the host's are at half.
//!
//! On OpenGL ES some of this goes another way (`es.rs`).
//!
//! With `toadforce_scale` above 1 the copies of the screen's size have
//! several host pixels for each of the card's (`scale.rs`).
//!
//! What it doesn't draw as the software renderer does, it declines
//! (`Host::declines`), and the software renderer draws that.
//!
//! The host is made, used and dropped on the thread whose OpenGL
//! context it was given, while that context is current.

mod es;
mod scale;
mod shader;
mod slot;
mod texture;

pub use super::{SETUP_CRASHED, SETUP_MARK};
pub use slot::HostSlot;

#[cfg(test)]
mod replay;
#[cfg(test)]
mod tests;

use super::format::{Format, Rect, Surface};
use super::gpu::{self, Batch, Clear, Decline, Host, Pages, Stamp};
use super::level1::Texture;
use super::raster::pipeline::{self, Blend, DrawState, Shape, Step, Values};
use super::raster::sample::{Address, Filter, Mip, Tex};
use super::raster::span;
use super::raster::texel::{self, Rgba};
use super::raster::vertex::ScreenVertex;
use crate::render::overlay;
use crate::render::program::{Locations, Program, compile, compile_with};
use crate::render::readback;
use crate::video::Frame;
use crate::video::shader::Glsl;
use es::Es;
use glow::HasContext;
use scale::{Held, Scaling, add_strips, pick};
use shader::{Caps, Uniforms};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

const TEXTURE_MAX_ANISOTROPY: u32 = 0x84FE;
const MAX_TEXTURE_MAX_ANISOTROPY: u32 = 0x84FF;

/// The bytes of a vertex as the host gets it: the position, the two
/// colours, and four coordinate sets (`shader::ATTRIBUTES`), which is
/// how the card queues it (`gpu::Vertex`).
const VERTEX_BYTES: usize = gpu::Vertex::BYTES;

/// The texture unit textures are bound to while they are filled, past
/// the stages' units (`shader::unit`, `shader::key_unit`).
const SCRATCH_UNIT: u32 = 2 * super::level1::states::STAGES as u32;

/// How the host keeps a colour buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Colour {
    /// `A8R8G8B8`, as it is.
    Argb,
    /// `X8R8G8B8`. The host's alpha holds the pixel's unused byte, so
    /// a read-back gives it back; a blend reads the destination's
    /// alpha as 1, and a draw writes 0 there as the software renderer
    /// does.
    Xrgb,
    /// `R5G6B5` in the host's 5-6-5 format: the host rounds what a
    /// draw writes to the format's bits, as the card does.
    Packed,
    /// `R5G6B5` in 8 bits a channel, on a host whose 5-6-5 format is
    /// missing or fails `ToadForceGl::packed_fault`. The colours are
    /// reduced when they are read back, so blended layers keep 8 bits
    /// until then.
    Wide,
}

/// A surface as the host has it.
struct Copy {
    surface: Surface,
    texture: glow::Texture,
    /// What the pages held when the texture was last what card memory
    /// has.
    stamp: Stamp,
    /// The texture has pixels card memory hasn't: a draw, a clear or a
    /// copy went into it since it was last filled or read back. The
    /// stamp says nothing then.
    ahead: bool,
    /// A number no other state of any copy has (`ToadForceGl::change`),
    /// new with each change of the pixels: what a texture filled from
    /// the copy keeps of it.
    version: u64,
    /// The host pixels along each side of one of the card's, and what
    /// is known of a scaled copy (`scale.rs`).
    scale: u32,
    held: Held,
}

/// The sampling states of a stage, as last set on a host texture.
#[derive(Clone, Copy, PartialEq)]
struct Sampling {
    address: [Address; 2],
    border: Rgba,
    mag: Filter,
    min: Filter,
    mip: Mip,
    lod_bias: u32,
    first_level: u32,
    anisotropy: u32,
}

impl Sampling {
    fn of(tex: &Tex) -> Self {
        Sampling {
            address: tex.address,
            border: tex.border,
            mag: tex.mag,
            min: tex.min,
            mip: tex.mip,
            lod_bias: tex.lod_bias.to_bits(),
            first_level: tex.first_level,
            anisotropy: tex.anisotropy,
        }
    }
}

/// What a host texture's parameters were last set for.
#[derive(Clone, Copy, PartialEq)]
enum Set {
    /// The shader reads its texels one by one (`shader::SAMPLING`).
    Fetched,
    /// The host's own filter samples it, with a stage's states.
    Native(Sampling),
}

/// A texture as the host has it, kept by the texture's description.
struct Texels {
    gl: glow::Texture,
    /// The texture that marks the texels with the colour key's value,
    /// for a texture with a key.
    key: Option<glow::Texture>,
    /// The bytes of card memory it was read from, and their stamps.
    ranges: Vec<((u32, u32), Stamp)>,
    /// For each image, level by level and face by face: the version
    /// of the host's copy of the surface the image is, when the host
    /// had one as the image was last filled.
    sources: Vec<Option<u64>>,
    /// `ToadForceGl::changes` when `sources` was last compared.
    seen: u64,
    sampling: Option<Set>,
    key_sampling: Option<Set>,
    /// The batch that last sampled it.
    used: u64,
}

/// Delete the OpenGL textures of `texels`.
///
/// # Safety
///
/// The context is current, and the textures are its.
unsafe fn delete_texels(gl: &glow::Context, texels: &Texels) {
    // SAFETY: the caller's.
    unsafe {
        gl.delete_texture(texels.gl);
        if let Some(key) = texels.key {
            gl.delete_texture(key);
        }
    }
}

/// The textures the host has, each in a slot that stays its own while
/// it is kept: a draw finds a texture's slot once (`texels`) and binds
/// by it. The map keeps the standard hasher, as a program picks what is
/// in its keys (the size, the format and where the images are).
#[derive(Default)]
struct Textures {
    index: HashMap<Texture, usize>,
    slots: Vec<Option<Texels>>,
    free: Vec<usize>,
    /// How many times `index` was looked in for a draw.
    lookups: u64,
    /// The surfaces that no texture kept reads bytes of, except as its
    /// own image (`ToadForceGl::drop_textures`): most draws are into the
    /// surfaces of the one before, and only a new texture can read them.
    apart: Vec<Surface>,
}

impl Textures {
    fn find(&mut self, texture: &Texture) -> Option<usize> {
        self.lookups += 1;
        self.index.get(texture).copied()
    }

    /// Keep `texels`, of a texture not kept yet, and give its slot.
    fn insert(&mut self, texture: Texture, texels: Texels) -> usize {
        let slot = self.free.pop().unwrap_or_else(|| {
            self.slots.push(None);
            self.slots.len() - 1
        });
        self.slots[slot] = Some(texels);
        let before = self.index.insert(texture, slot);
        debug_assert!(before.is_none(), "the texture had a slot");
        self.apart.clear();
        slot
    }

    /// The texture in `slot`, which `find` or `insert` gave, with none
    /// removed since.
    fn at(&mut self, slot: usize) -> &mut Texels {
        self.slots[slot].as_mut().expect("the slot has a texture")
    }

    fn len(&self) -> usize {
        self.index.len()
    }

    /// Give the textures `keep` says no for to `drop`, and their slots
    /// to the next ones.
    fn retain(
        &mut self,
        mut keep: impl FnMut(&Texture, &Texels) -> bool,
        mut drop: impl FnMut(Texels),
    ) {
        let (slots, free) = (&mut self.slots, &mut self.free);
        self.index.retain(|texture, slot| {
            let texels = &mut slots[*slot];
            let kept = texels.as_ref().is_some_and(|t| keep(texture, t));
            if !kept {
                free.push(*slot);
                if let Some(texels) = texels.take() {
                    drop(texels);
                }
            }
            kept
        });
    }
}

/// The programs of a key. `None` for one nothing needed yet, and
/// `Some(None)` for one the host didn't compile.
struct Programs {
    key: shader::Key,
    /// The one that draws vertices on the screen.
    screen: Option<Option<Program<Uniforms>>>,
    /// The one that transforms them (`shader::VERTEX_TNL`).
    tnl: Option<Option<Program<Uniforms>>>,
}

/// Every key seen, each with a number: its place in `list`. Nothing is
/// taken out, so a state can keep the number (`pipeline::HostProgram`).
/// The map keeps the standard hasher, as a program picks the steps in
/// its keys.
#[derive(Default)]
struct Keys {
    index: HashMap<shader::Key, usize>,
    list: Vec<Programs>,
    /// The key looked up last, kept for its list's room.
    key: shader::Key,
    /// How many keys were made and looked up.
    lookups: u64,
}

impl Keys {
    /// The number of the key `shader::set_key` gives.
    fn find(
        &mut self,
        state: &DrawState,
        filters: shader::Filters,
        special: shader::Special,
    ) -> usize {
        self.lookups += 1;
        shader::set_key(&mut self.key, state, filters, special);
        if let Some(&number) = self.index.get(&self.key) {
            return number;
        }
        let number = self.list.len();
        self.index.insert(self.key.clone(), number);
        self.list.push(Programs {
            key: self.key.clone(),
            screen: None,
            tnl: None,
        });
        number
    }
}

/// The card's compare functions (`D3DCMP`) as OpenGL's. A value that
/// names none passes everything, as `combine::compare` has it.
fn compare(func: u32) -> u32 {
    match func {
        1 => glow::NEVER,
        2 => glow::LESS,
        3 => glow::EQUAL,
        4 => glow::LEQUAL,
        5 => glow::GREATER,
        6 => glow::NOTEQUAL,
        7 => glow::GEQUAL,
        _ => glow::ALWAYS,
    }
}

/// A stencil operation (`D3DSTENCILOP`) as OpenGL's.
fn stencil_op(op: u32) -> u32 {
    match op {
        2 => glow::ZERO,
        3 => glow::REPLACE,
        4 => glow::INCR,
        5 => glow::DECR,
        6 => glow::INVERT,
        7 => glow::INCR_WRAP,
        8 => glow::DECR_WRAP,
        _ => glow::KEEP,
    }
}

/// A blend factor (`D3DBLEND`) as OpenGL's. A target without alpha
/// reads as alpha 1 (`combine::factor` on what `texel::decode` gives),
/// whatever the host's texture holds there.
fn blend_factor(factor: u32, alpha: bool) -> u32 {
    match factor {
        1 => glow::ZERO,
        3 => glow::SRC_COLOR,
        4 => glow::ONE_MINUS_SRC_COLOR,
        5 => glow::SRC_ALPHA,
        6 => glow::ONE_MINUS_SRC_ALPHA,
        7 if alpha => glow::DST_ALPHA,
        8 if alpha => glow::ONE_MINUS_DST_ALPHA,
        8 => glow::ZERO,
        9 => glow::DST_COLOR,
        10 => glow::ONE_MINUS_DST_COLOR,
        11 if alpha => glow::SRC_ALPHA_SATURATE,
        11 => glow::ZERO,
        _ => glow::ONE,
    }
}

fn blend_op(op: u32) -> u32 {
    match op {
        2 => glow::FUNC_SUBTRACT,
        3 => glow::FUNC_REVERSE_SUBTRACT,
        4 => glow::MIN,
        5 => glow::MAX,
        _ => glow::FUNC_ADD,
    }
}

fn overlap(a: (u32, u32), b: (u32, u32)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

/// The copy of the bytes `s` names, whatever format either names them
/// with (`gpu::alias`). Memory a program gave back and took again for
/// another kind of surface can have two, one colour and one depth: the
/// one that is ahead then, as it has the newer pixels, else the first.
fn alias_of<'a>(copies: &'a [Copy], s: &Surface) -> Option<&'a Copy> {
    let mut of = copies.iter().filter(|c| gpu::alias(s, &c.surface));
    of.clone().find(|c| c.ahead).or_else(|| of.next())
}

/// `pixels`, rows of `s` from its row `first` with nothing between
/// them, put where they are in `memory`.
fn put_rows(s: &Surface, first: u32, pixels: &[u8], memory: &mut [u8]) {
    let len = (s.width * s.format.bytes()) as usize;
    for (y, row) in (first..).zip(pixels.chunks_exact(len)) {
        let at = s.at(0, y);
        memory[at..at + len].copy_from_slice(row);
    }
}

/// `pixels`, four bytes each from blue to alpha, as R5G6B5 in `out`:
/// what `span::pack` gives. A frame that a program locks comes back
/// through here each time, so the arithmetic is one that the compiler
/// turns into vector code: `v * 31 / 255` and `v * 63 / 255`, each to
/// the nearest, in 16 bits without a division.
fn pack_565(pixels: &[u8], out: &mut Vec<u8>) {
    out.resize(pixels.len() / 2, 0);
    let from = pixels.as_chunks::<4>().0;
    for (to, &[b, g, r, _]) in out.as_chunks_mut::<2>().0.iter_mut().zip(from) {
        let five = |v: u8| (u16::from(v) * 249 + 1014) >> 11;
        let six = |v: u8| (u16::from(v) * 253 + 505) >> 10;
        *to = (five(r) << 11 | six(g) << 5 | five(b)).to_le_bytes();
    }
}

/// The pixels of `rect` of `s` in `memory`, a row after another with
/// nothing between them.
fn rect_rows(s: &Surface, rect: &Rect, memory: &[u8]) -> Vec<u8> {
    let len = (rect.width * s.format.bytes()) as usize;
    let mut out = Vec::with_capacity(len * rect.height as usize);
    for y in rect.top..rect.top + rect.height {
        let at = s.at(rect.left, y);
        out.extend_from_slice(&memory[at..at + len]);
    }
    out
}

/// The most runs of pixels a `BLT` through a colour key writes into
/// the host's copy of its destination, each with a call of its own. A
/// cursor or a line of text has a few hundred. A picture with more is
/// the processor's, which reads the destination back once.
const KEYED_RUNS: usize = 4096;

/// The pixels of `rect` of `s` that a copy through `key` writes, as
/// runs along a row: where each begins in the rectangle, and its
/// pixels. A pixel that equals the key in the bits its format defines
/// is in none (`blit::blt`). None for more than `KEYED_RUNS` of them.
fn keyed_runs(s: &Surface, rect: &Rect, key: u32, memory: &[u8]) -> Option<Vec<(u32, u32, u32)>> {
    let bytes = s.format.bytes() as usize;
    let bits = s.format.defined_bits();
    let key = key & bits;
    let mut runs = Vec::new();
    for y in 0..rect.height {
        let at = s.at(rect.left, rect.top + y);
        let row = &memory[at..at + rect.width as usize * bytes];
        let mut start = None;
        for (x, pixel) in row.chunks_exact(bytes).enumerate() {
            let mut value = [0u8; 4];
            value[..bytes].copy_from_slice(pixel);
            let kept = u32::from_le_bytes(value) & bits != key;
            match (kept, start) {
                (true, None) => start = Some(x as u32),
                (false, Some(from)) => {
                    runs.push((from, y, x as u32 - from));
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(from) = start {
            runs.push((from, y, rect.width - from));
        }
        if runs.len() > KEYED_RUNS {
            return None;
        }
    }
    Some(runs)
}

/// The whole of `s`.
fn all_of(s: &Surface) -> Rect {
    Rect {
        left: 0,
        top: 0,
        width: s.width,
        height: s.height,
    }
}

/// Fills a texture's image from the host's copy of the surface it is:
/// one triangle over the image, each pixel the copy's. `u_mode` is the
/// texture's format and how the copy is kept: 0 for `A8R8G8B8`, 1 for
/// `X8R8G8B8`, whose alpha is 1 (`texel::decode`), and for `R5G6B5` 2
/// from a copy of 8 bits a channel, rounded to the format's bits as a
/// read-back rounds it (`span::pack`), or 3 from a 5-6-5 copy. The
/// bits are widened as `texel::widen` widens them.
const CONVERT_VERTEX: &str = "
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
";
const CONVERT: &str = "
uniform sampler2D u_source;
uniform int u_mode;
uniform bool u_ramp_on;
uniform uvec4 u_ramp[64];
out vec4 o_color;
// The card's gamma ramp for an 8-bit value, as the palette has it.
uint ramp(int v) {
    return u_ramp[v >> 2][v & 3];
}
void main() {
    vec4 c = texelFetch(u_source, ivec2(gl_FragCoord.xy), 0);
    if (u_mode == 1) {
        c.a = 1.0;
    }
    if (u_mode >= 2) {
        ivec3 v = ivec3(c.rgb * vec3(31.0, 63.0, 31.0) + 0.5);
        if (u_mode == 2) {
            v = (ivec3(c.rgb * 255.0 + 0.5) * ivec3(31, 63, 31) + 127) / 255;
        }
        v = ivec3((v.r << 3) | (v.r >> 2), (v.g << 2) | (v.g >> 4), (v.b << 3) | (v.b >> 2));
        c = vec4(vec3(v) / 255.0, 1.0);
    }
    if (u_ramp_on) {
        ivec3 v = ivec3(c.rgb * 255.0 + 0.5);
        uvec3 r = uvec3(ramp(v.r) >> 16, ramp(v.g) >> 8, ramp(v.b)) & 255u;
        c.rgb = vec3(r) / 255.0;
    }
    o_color = c;
}
";

/// Where `CONVERT`'s uniforms are.
struct Convert {
    mode: Option<glow::UniformLocation>,
    /// Whether the colours go through `ramp`: only those of the
    /// picture the window shows (`composite`).
    ramp_on: Option<glow::UniformLocation>,
    /// The card's gamma ramp, four entries a vector.
    ramp: Option<glow::UniformLocation>,
    /// `u_over`, `u_times`, `u_row` and `u_pick` of
    /// `scale::convert_scaled`.
    scaled: [Option<glow::UniformLocation>; 4],
}

impl Locations for Convert {
    fn resolve(gl: &glow::Context, program: glow::Program) -> Self {
        // SAFETY: the program was linked on this context, which is
        // current.
        unsafe {
            gl.use_program(Some(program));
            let source = gl.get_uniform_location(program, "u_source");
            gl.uniform_1_i32(source.as_ref(), SCRATCH_UNIT as i32);
            Convert {
                mode: gl.get_uniform_location(program, "u_mode"),
                ramp_on: gl.get_uniform_location(program, "u_ramp_on"),
                ramp: gl.get_uniform_location(program, "u_ramp"),
                scaled: ["u_over", "u_times", "u_row", "u_pick"]
                    .map(|name| gl.get_uniform_location(program, name)),
            }
        }
    }
}

/// A position as the software renderer rounds it, to 1/256 of a pixel
/// (`setup::snap`).
fn snap(v: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    let limit = super::raster::setup::LIMIT;
    ((v.clamp(-limit, limit) as f64 * 256.0).round() / 256.0) as f32
}

/// How far the host's pixels are from the card's coordinates, in the
/// card's pixels, for a target at `scale`: the host's pixel centres
/// are at half coordinates. The picked pixel of a block samples where
/// the card's pixel does (`scale::pick`).
fn shift(half_centre: bool, scale: u32) -> f32 {
    let centre = if half_centre { 0.5 } else { 0.0 };
    let picked = pick(half_centre, scale) as f32 + 0.5;
    picked / scale as f32 - centre
}

/// The triangles of a run as the host's vertices, added to `out`:
/// the card's, with x and y where the host's pixels are, for a target
/// of `size` card pixels at `scale`, which above 1 has more of them
/// (`add_strips`). Gives how many vertices there are.
fn vertices(
    shape: &Shape,
    scale: u32,
    size: [u32; 2],
    from: &[gpu::Vertex],
    out: &mut Vec<u8>,
) -> usize {
    let shift = shift(shape.half_centre, scale);
    let first = out.len();
    out.extend_from_slice(gpu::Vertex::bytes(from));
    if scale > 1 {
        for triangle in from.as_chunks::<3>().0 {
            add_strips(triangle, shape.half_centre, size, out);
        }
    }
    let all = out[first..].as_chunks_mut::<VERTEX_BYTES>().0;
    for vertex in &mut *all {
        for number in vertex[..8].as_chunks_mut::<4>().0 {
            *number = (snap(f32::from_ne_bytes(*number)) + shift).to_ne_bytes();
        }
    }
    all.len()
}

/// Triangles of a run, as `gpu::Run::vertices` or as
/// `gpu::Geometry::indices` has them. The other one is empty.
struct Triangles {
    vertices: Range<usize>,
    indices: Range<usize>,
}

/// Triangles of a run that one program draws.
struct Piece {
    /// The run's number in its batch.
    run: usize,
    /// Its vertices in the batch's buffer (`vertices`), and its triangles
    /// in `Batch::indices` for a run the host transforms.
    first: i32,
    count: i32,
    indices: Range<usize>,
    /// The program's `shader::Special`.
    outside: bool,
    edge: bool,
}

/// What the shader takes from a depth of `state`, as a part of the
/// buffer's range: the bias in steps of the depth buffer.
fn depth_bias(state: &DrawState) -> f32 {
    let bias = state.values.z_bias;
    let (bias, steps) = match state.target.depth.map(|d| d.format) {
        Some(Format::D16) => (bias, 0xFFFF),
        _ => (bias >> 8, 0xFF_FFFF),
    };
    bias as f32 / steps as f32
}

/// The bytes of `words`, as a buffer of the host takes them.
fn words(words: &[u32]) -> &[u8] {
    // SAFETY: every byte of a `u32` is initialised, and a byte has no
    // alignment to keep. The bytes are those of `words`, borrowed as
    // long.
    unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), size_of_val(words)) }
}

/// The OpenGL host renderer.
pub struct ToadForceGl {
    gl: Rc<glow::Context>,
    glsl: Glsl,
    /// What the host has beyond OpenGL ES 3.0, and what OpenGL ES needs
    /// done another way.
    caps: Caps,
    es: Es,
    /// Whether `R5G6B5` targets are in the host's 5-6-5 format.
    packed: bool,
    /// The highest anisotropy the host filters with, or 0 where it
    /// has none.
    anisotropy: f32,
    /// The framebuffer the copies between textures and the conversions
    /// of `texels` draw into, and the one a depth buffer is read from,
    /// which has no colour.
    target: glow::Framebuffer,
    depth_only: glow::Framebuffer,
    /// The framebuffers the draws and the clears go to, and the
    /// read-backs of colour read from (`attach`), by the textures of
    /// the colour and the depth buffer, each made and checked once.
    framebuffers: HashMap<(glow::Texture, Option<glow::Texture>), glow::Framebuffer>,
    /// The framebuffers a copy between two textures reads from: one
    /// for colour, and one without colour for depth.
    from_colour: glow::Framebuffer,
    from_depth: glow::Framebuffer,
    array: glow::VertexArray,
    buffer: glow::Buffer,
    /// The vertex array, the vertices and the indices of the runs
    /// whose vertices the host transforms. The array's attributes are
    /// set for each run, by its layout.
    tnl_array: glow::VertexArray,
    tnl_buffer: glow::Buffer,
    tnl_indices: glow::Buffer,
    /// A vertex array without attributes, for `CONVERT`.
    plain: glow::VertexArray,
    /// The picture the window shows (`composite`): its framebuffer,
    /// its texture, the texture of what is drawn over it, and its size
    /// in the card's pixels with its scale.
    #[allow(clippy::type_complexity)]
    picture: Option<(
        glow::Framebuffer,
        glow::Texture,
        glow::Texture,
        ((u32, u32), u32),
    )>,
    convert: Program<Convert>,
    /// The gamma ramp `convert` has in `u_ramp`, set when the picture
    /// shown first needed another.
    ramp: Option<[u32; 256]>,
    copies: Vec<Copy>,
    scaling: Scaling,
    /// Counted up with every change of a copy's pixels: the version of
    /// the copy changed last.
    changes: u64,
    textures: Textures,
    /// This host's number, which no other of the process has: what the
    /// states it drew keep is told from another host's by it.
    id: NonZeroU32,
    /// The programs by the key of the steps they draw
    /// (`shader::set_key`): made when `declines` first sees the steps
    /// (`compiled`), and those that transform when `transforms` does
    /// (`compiled_tnl`).
    keys: RefCell<Keys>,
    /// Counted up with every batch.
    batch: u64,
    /// The bytes of a batch's vertices, kept from batch to batch for
    /// their room.
    vertex_bytes: Vec<u8>,
    /// The bytes of the last read back, kept from read to read for
    /// their room.
    read_bytes: Vec<u8>,
    /// The room `pack_565` packs a copy's pixels in.
    packed_bytes: Vec<u8>,
    /// The pixels drawn over the picture last composed, kept from one
    /// picture to the next for their room (`composite`).
    over: Vec<u8>,
    /// The texture slots of a batch's runs, kept for their room too.
    slots: Vec<usize>,
    /// For the status: the runs drawn, and the surfaces and textures
    /// copied from card memory.
    runs: u64,
    /// The runs among them whose vertices the host transformed.
    transformed: u64,
    uploads: u64,
    decodes: u64,
    /// The images of textures decoded: the levels, and the faces of a
    /// cube map.
    images_decoded: u64,
    /// The images of textures filled from a copy, and the clears,
    /// fills and copies done in the copies.
    converts: u64,
    clears: u64,
    blits: u64,
    /// The times `write` put the processor's pixels into a copy.
    writes: u64,
    /// The frames the window showed from a copy (`composite`).
    presents: u64,
    /// The rows of those frames given to compare with the machine's
    /// picture for what is drawn over it (`overlay::band`, which stops
    /// at the first and the last that differ).
    overlay_rows: u64,
    /// The framebuffers made for `framebuffers`, each asked once
    /// whether it is complete (`attach`).
    framebuffers_made: u64,
    /// Host time spent compiling programs, which the program waits for.
    compile_time: Cell<std::time::Duration>,
    /// The colour and the depth buffer attached last (`attach`), and how
    /// often they were others than the time before. A GPU that draws in
    /// tiles stores and loads the whole picture at each.
    attached: Option<(glow::Texture, Option<glow::Texture>)>,
    target_changes: u64,
    /// The times pixels were read back (`read_rows`).
    reads: u64,
    /// Whether the card's commands went to the context since it was
    /// last flushed (`submit`) or read from, which waits for them all;
    /// and the flushes, for the status. The window's picture
    /// (`composite`) doesn't count: the window's swap hands it over.
    queued: Cell<bool>,
    flushes: u64,
    /// The host has no framebuffer the card's surfaces fit: nothing is
    /// taken.
    broken: bool,
    /// What the renderer has to say for the log (`take_notes`): a
    /// format or a program the host doesn't have.
    notes: RefCell<Vec<String>>,
}

impl ToadForceGl {
    /// A host renderer on `gl`, a desktop OpenGL context of version
    /// 3.2 or above or an OpenGL ES one of 3.0 or above, that is current.
    pub fn new(gl: Rc<glow::Context>, glsl: Glsl) -> Result<Self, String> {
        // SAFETY: the caller's context is current on this thread.
        let caps = unsafe { es::caps(&gl, glsl) }?;
        Self::with_caps(gl, glsl, caps)
    }

    /// `new` with the `caps` of the context, or with fewer.
    fn with_caps(gl: Rc<glow::Context>, glsl: Glsl, caps: Caps) -> Result<Self, String> {
        // SAFETY: the caller's context is current on this thread.
        let mut host = unsafe {
            let extensions = gl.supported_extensions();
            let anisotropy = if extensions.contains("GL_EXT_texture_filter_anisotropic")
                || extensions.contains("GL_ARB_texture_filter_anisotropic")
            {
                gl.get_parameter_f32(MAX_TEXTURE_MAX_ANISOTROPY)
            } else {
                0.0
            };
            let version = gl.version();
            let packed = caps.es
                || (version.major, version.minor) >= (4, 1)
                || extensions.contains("GL_ARB_ES2_compatibility");
            let target = gl.create_framebuffer()?;
            let depth_only = gl.create_framebuffer()?;
            let from_colour = gl.create_framebuffer()?;
            let from_depth = gl.create_framebuffer()?;
            for colourless in [depth_only, from_depth] {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(colourless));
                if caps.es {
                    gl.draw_buffers(&[glow::NONE]);
                } else {
                    gl.draw_buffer(glow::NONE);
                }
                gl.read_buffer(glow::NONE);
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            let plain = gl.create_vertex_array()?;
            let convert = compile::<Convert>(&gl, glsl, "ToadForce", CONVERT_VERTEX, CONVERT, &[])?;
            gl.use_program(None);
            let array = gl.create_vertex_array()?;
            let buffer = gl.create_buffer()?;
            gl.bind_vertex_array(Some(array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
            let stride = VERTEX_BYTES as i32;
            gl.vertex_attrib_pointer_f32(0, 4, glow::FLOAT, false, stride, 0);
            // The colours' bytes as numbers from 0 to 255.
            gl.vertex_attrib_pointer_f32(1, 4, glow::UNSIGNED_BYTE, false, stride, 16);
            gl.vertex_attrib_pointer_f32(2, 4, glow::UNSIGNED_BYTE, false, stride, 20);
            for slot in 0..pipeline::SLOTS as u32 {
                let offset = 24 + 16 * slot as i32;
                gl.vertex_attrib_pointer_f32(3 + slot, 4, glow::FLOAT, false, stride, offset);
            }
            for (index, _) in shader::ATTRIBUTES {
                gl.enable_vertex_attrib_array(index);
            }
            let tnl_array = gl.create_vertex_array()?;
            let tnl_buffer = gl.create_buffer()?;
            let tnl_indices = gl.create_buffer()?;
            gl.bind_vertex_array(Some(tnl_array));
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(tnl_indices));
            gl.enable_vertex_attrib_array(0);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            ToadForceGl {
                gl,
                glsl,
                caps,
                es: Es::default(),
                packed,
                anisotropy,
                target,
                depth_only,
                framebuffers: HashMap::new(),
                from_colour,
                from_depth,
                array,
                buffer,
                tnl_array,
                tnl_buffer,
                tnl_indices,
                plain,
                picture: None,
                convert,
                ramp: None,
                copies: Vec::new(),
                scaling: Scaling::default(),
                changes: 0,
                textures: Textures::default(),
                id: {
                    static HOSTS: AtomicU32 = AtomicU32::new(1);
                    let id = HOSTS.fetch_add(1, Ordering::Relaxed);
                    NonZeroU32::new(id).expect("fewer than 2^32 hosts")
                },
                keys: RefCell::default(),
                batch: 0,
                vertex_bytes: Vec::new(),
                read_bytes: Vec::new(),
                packed_bytes: Vec::new(),
                over: Vec::new(),
                slots: Vec::new(),
                runs: 0,
                transformed: 0,
                uploads: 0,
                decodes: 0,
                images_decoded: 0,
                converts: 0,
                clears: 0,
                framebuffers_made: 0,
                compile_time: Cell::default(),
                attached: None,
                target_changes: 0,
                reads: 0,
                queued: Cell::new(false),
                flushes: 0,
                blits: 0,
                writes: 0,
                presents: 0,
                overlay_rows: 0,
                broken: false,
                notes: RefCell::default(),
            }
        };
        host.check_depths()?;
        if host.packed
            && let Some(fault) = host.packed_fault()
        {
            host.note(format!(
                "[TOADFORCE] the host's 5-6-5 targets don't hold what the card's do ({fault}): \
                 16-bit targets are drawn with 8 bits a channel"
            ));
            host.packed = false;
        }
        host.forget();
        Ok(host)
    }

    /// Keep `line` for the log. What the renderer notes is what it chose
    /// for this host (as the 5-6-5 targets drawn with 8 bits a channel
    /// on most NVIDIA cards), which the log is enough for.
    fn note(&self, line: String) {
        self.notes.borrow_mut().push(line);
    }

    /// The lines for the log since the last call.
    pub fn take_notes(&self) -> Vec<String> {
        self.notes.take()
    }

    /// Why the software renderer draws everything from now on, once the
    /// host had no framebuffer for a target of the card's (`attach`).
    pub fn problem(&self) -> Option<&'static str> {
        self.broken
            .then_some("the graphics driver has no framebuffer for the card's target")
    }

    /// Whether `R5G6B5` targets are in the host's 5-6-5 format.
    pub fn packed(&self) -> bool {
        self.packed
    }

    /// Keep `R5G6B5` targets in 8 bits a channel from now on, as on a
    /// host whose 5-6-5 format fails the test.
    pub fn keep_wide(&mut self) {
        self.forget();
        self.packed = false;
    }

    /// What the host's 5-6-5 format gets wrong, or None where it holds
    /// what the card's does: a target filled from card memory reads
    /// back as it was, a colour written reads back as `span::pack` has
    /// it, and a blend's result is rounded to the nearest value the
    /// format holds. The format being there doesn't say so: drivers
    /// have got packed formats wrong, some put an 8-bit format in its
    /// place, and some cut a blend's result off where the card rounds
    /// it.
    fn packed_fault(&mut self) -> Option<&'static str> {
        const SIDE: u32 = 4;
        let colour = Surface {
            offset: 0,
            pitch: SIDE * 2,
            width: SIDE,
            height: SIDE,
            format: Format::R5G6B5,
        };
        let target = super::level1::Target {
            colour,
            depth: None,
        };
        let mut memory = vec![0u8; (SIDE * SIDE * 2) as usize];
        let pages = Pages::default();
        let pixel =
            |memory: &[u8], i: usize| u16::from_le_bytes([memory[2 * i], memory[2 * i + 1]]);
        // One triangle over every pixel, in one colour.
        let corner = |x: f32, y: f32, diffuse: Rgba| ScreenVertex {
            x,
            y,
            diffuse,
            ..ScreenVertex::default()
        };
        let far = 2.0 * SIDE as f32;
        let triangle = |c: Rgba| {
            [
                corner(0.0, 0.0, c),
                corner(far, 0.0, c),
                corner(0.0, far, c),
            ]
        };
        let state = |blend: Option<Blend>| {
            Arc::new(DrawState {
                steps: vec![
                    Step::Colours { specular: false },
                    Step::Write { blend, mask: 0xF },
                ],
                values: Values::default(),
                target,
                clip: [0, 0, SIDE as i32, SIDE as i32],
                tex: Default::default(),
                sets: Vec::new(),
                coords: Vec::new(),
                wrap: [0; pipeline::SLOTS],
                shape: Shape {
                    half_centre: false,
                    cull: 1,
                    fill: 3,
                    flat: false,
                    flat_last: false,
                    last_pixel: false,
                    point_size: 1.0,
                    point_min: 1.0,
                    point_max: 1.0,
                    point_sprite: false,
                },
                specular: false,
                serial: false,
                program: pipeline::HostProgram::default(),
            })
        };
        // The destination's pixels: a ramp of every field.
        let ramp: Vec<u16> = (0..SIDE * SIDE)
            .map(|i| ((i * 2) << 11 | (i * 4) << 5 | (31 - i * 2)) as u16)
            .collect();
        let fill = |memory: &mut [u8]| {
            for (i, value) in ramp.iter().enumerate() {
                memory[2 * i..2 * i + 2].copy_from_slice(&value.to_le_bytes());
            }
        };
        let blend = Blend {
            src: 5,
            dst: 6,
            op: 1,
        };
        // Channel values each side of where the 5 and the 6 bits
        // round, in different company.
        let values = [0u8, 4, 5, 12, 13, 127, 128, 131, 132, 250, 251, 255];
        for (i, &v) in values.iter().enumerate() {
            let c: Rgba = [v, values[(i + 5) % values.len()], 255 - v, 128];
            for blend in [None, Some(blend)] {
                // A new copy of the target each time, from memory.
                self.forget();
                fill(&mut memory);
                let vertices = triangle(c).map(|v| gpu::Vertex::of(&v, &[]));
                let runs = [gpu::Run {
                    state: state(blend),
                    vertices: 0..3,
                    geometry: None,
                }];
                let batch = Batch {
                    target,
                    runs: &runs,
                    vertices: &vertices,
                    words: &[],
                    indices: &[],
                };
                self.draw(&batch, &memory, &pages);
                if self.broken || !self.read_back(&colour, &mut memory, None) {
                    return Some("it is no render target");
                }
                for (i, &old) in ramp.iter().enumerate() {
                    let got = pixel(&memory, i) as u32;
                    let ok = match blend {
                        None => got == span::pack(Format::R5G6B5, c),
                        // The blend of the fields as the host has
                        // them, each of its own range. A result near
                        // the middle between two values, or near one,
                        // says nothing: the host's arithmetic may be
                        // a little off either way.
                        Some(_) => [(11, 31, texel::R), (5, 63, texel::G), (0, 31, texel::B)]
                            .into_iter()
                            .all(|(shift, max, ch)| {
                                let alpha = c[texel::A] as f64 / 255.0;
                                let src = c[ch] as f64 / 255.0;
                                let dst = (old as u32 >> shift & max) as f64 / max as f64;
                                let ideal = (src * alpha + dst * (1.0 - alpha)) * max as f64;
                                let part = ideal.fract();
                                let clear =
                                    (0.2..=0.4).contains(&part) || (0.6..=0.8).contains(&part);
                                !clear || (got >> shift & max) == ideal.round() as u32
                            }),
                    };
                    if !ok {
                        return Some(match blend {
                            None => "a colour written reads back as another",
                            Some(_) => "a blend isn't rounded to the nearest value",
                        });
                    }
                }
            }
        }
        // A target read back unchanged.
        self.forget();
        fill(&mut memory);
        let vertices = triangle([0; 4]).map(|v| gpu::Vertex::of(&v, &[]));
        let mut hidden = (*state(None)).clone();
        hidden.clip = [0, 0, 0, 0];
        let runs = [gpu::Run {
            state: Arc::new(hidden),
            vertices: 0..3,
            geometry: None,
        }];
        let batch = Batch {
            target,
            runs: &runs,
            vertices: &vertices,
            words: &[],
            indices: &[],
        };
        self.draw(&batch, &memory, &pages);
        let mut back = vec![0u8; memory.len()];
        let same = self.read_back(&colour, &mut back, None) && back == memory;
        (!same).then_some("a target doesn't read back as it was filled")
    }

    /// How the host keeps a colour buffer of `format`.
    fn colour(&self, format: Format) -> Colour {
        match format {
            Format::A8R8G8B8 => Colour::Argb,
            Format::R5G6B5 if self.packed => Colour::Packed,
            Format::R5G6B5 => Colour::Wide,
            _ => Colour::Xrgb,
        }
    }

    /// The host's format for a texture of a surface of `format`: the
    /// internal format, and the format and the type of the pixels it
    /// is filled from and read back as.
    fn formats(&self, format: Format) -> (u32, u32, u32) {
        match format {
            Format::D16 => (
                glow::DEPTH_COMPONENT16,
                glow::DEPTH_COMPONENT,
                glow::UNSIGNED_SHORT,
            ),
            Format::D24X8 | Format::D24S8 => (
                glow::DEPTH24_STENCIL8,
                glow::DEPTH_STENCIL,
                glow::UNSIGNED_INT_24_8,
            ),
            Format::R5G6B5 if self.packed => (glow::RGB565, glow::RGB, glow::UNSIGNED_SHORT_5_6_5),
            // OpenGL ES takes no pixels from blue on (`es::swap`).
            _ if self.caps.es => (glow::RGBA8, glow::RGBA, glow::UNSIGNED_BYTE),
            _ => (glow::RGBA8, glow::BGRA, glow::UNSIGNED_BYTE),
        }
    }

    /// The state every use of the context here starts from.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn enter(&self) {
        let gl = &*self.gl;
        // SAFETY: the caller's.
        unsafe {
            gl.active_texture(glow::TEXTURE0 + SCRATCH_UNIT);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.disable(glow::CULL_FACE);
            // The card's dither is the shader's.
            gl.disable(glow::DITHER);
            // OpenGL ES filters across the edges of a cube map's faces
            // whatever it is told.
            if !self.caps.es {
                gl.disable(glow::TEXTURE_CUBE_MAP_SEAMLESS);
            }
            // Depth outside 0 to 1 cuts no triangle. Without the
            // depth test it is clamped, as `span.rs` clamps it, and
            // with the test the shader drops the fragment (`draw`
            // gives a run that has such a depth that shader). A host
            // without the clamp has a shader do it (`Special::edge`).
            if self.caps.clamp {
                gl.enable(glow::DEPTH_CLAMP);
            }
        }
    }

    /// OpenGL's reset state again, for whoever uses the context next.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn leave(&self) {
        let gl = &*self.gl;
        // SAFETY: the caller's.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.use_program(None);
            gl.active_texture(glow::TEXTURE0);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
            gl.enable(glow::DITHER);
            if self.caps.clamp {
                gl.disable(glow::DEPTH_CLAMP);
            }
            for state in [
                glow::DEPTH_TEST,
                glow::STENCIL_TEST,
                glow::BLEND,
                glow::SCISSOR_TEST,
            ] {
                gl.disable(state);
            }
            gl.color_mask(true, true, true, true);
            gl.depth_mask(true);
            gl.stencil_mask(!0);
            gl.depth_func(glow::LESS);
            gl.blend_func(glow::ONE, glow::ZERO);
            gl.blend_equation(glow::FUNC_ADD);
        }
        self.queued.set(true);
    }

    /// Drop the copies of other surfaces that share a byte with
    /// `surfaces`: what the host draws there isn't counted in the
    /// card's pages (`Host::draw`). A copy of a view of one of them, or
    /// of what one is a view of, stays: it is their copy.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn drop_copies(&mut self, surfaces: &[Surface]) {
        let ranges: Vec<(u32, u32)> = surfaces.iter().map(gpu::range).collect();
        let shares = |r: (u32, u32)| ranges.iter().any(|&t| overlap(t, r));
        let mut gone = Vec::new();
        self.copies.retain(|c| {
            let own = surfaces.iter().any(|s| gpu::related(s, &c.surface));
            let keep = own || !shares(gpu::range(&c.surface));
            if !keep {
                gone.push(c.texture);
            }
            keep
        });
        // SAFETY: the caller's.
        unsafe { self.delete_copies(&gone) };
    }

    /// Delete the textures of copies, and the framebuffers they are
    /// attached to: a deleted texture's name may be given to another
    /// texture, which such a framebuffer would then draw into.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn delete_copies(&mut self, textures: &[glow::Texture]) {
        if textures.is_empty() {
            return;
        }
        let gl = &*self.gl;
        self.framebuffers.retain(|&(colour, depth), buffer| {
            let keep = !textures.iter().any(|&t| t == colour || Some(t) == depth);
            if !keep {
                // SAFETY: the framebuffer is this context's.
                unsafe { gl.delete_framebuffer(*buffer) };
            }
            keep
        });
        for &texture in textures {
            // SAFETY: the texture is this context's.
            unsafe { gl.delete_texture(texture) };
        }
        for &texture in textures {
            self.sized(texture, None);
        }
    }

    /// Drop the textures that share a byte with `surfaces`, copies the
    /// host just wrote. One with an image that is the surface exactly
    /// stays: it is filled from the copy when it is next sampled
    /// (`texels`).
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn drop_textures(&mut self, surfaces: &[Surface]) {
        /// The surfaces `apart` has at most: a frame's targets, with
        /// room for a few drawn to be sampled.
        const APART: usize = 16;
        if surfaces.iter().all(|s| self.textures.apart.contains(s)) {
            return;
        }
        let gl = &*self.gl;
        let keep = |texture: &Texture, t: &Texels| {
            surfaces.iter().all(|s| {
                let bytes = gpu::range(s);
                !t.ranges.iter().any(|&(r, _)| overlap(r, bytes))
                    || gpu::image_of(texture, s).is_some()
            })
        };
        // SAFETY: the textures are this context's.
        self.textures
            .retain(keep, |t| unsafe { delete_texels(gl, &t) });
        let apart = &mut self.textures.apart;
        if apart.len() + surfaces.len() > APART {
            apart.clear();
        }
        for s in surfaces {
            if !apart.contains(s) {
                apart.push(*s);
            }
        }
    }

    /// The host's copy `at` has new pixels, which card memory hasn't.
    fn change(&mut self, at: usize) {
        self.changes += 1;
        let copy = &mut self.copies[at];
        copy.ahead = true;
        copy.version = self.changes;
        copy.held.forget();
    }

    /// The pixels of rows `rows` (first to after last) of `surface`,
    /// whose copy is `texture`, as card memory has them, row after row
    /// with nothing between them, into `read_bytes`. The copy has
    /// `scale` host pixels a side for each of the card's, one sample a
    /// pixel, with its rows the surface's from the top, as `upload`
    /// fills it. False when the copy can't be read.
    fn read_rows(
        &mut self,
        texture: glow::Texture,
        scale: u32,
        surface: &Surface,
        rows: (u32, u32),
    ) -> bool {
        let (_, format, kind) = self.formats(surface.format);
        let depth_format = surface.format.in_mask(super::caps::DEPTH_FORMATS);
        // A scaled copy's colours are picked in 8 bits a channel.
        let wide = !depth_format
            && match scale {
                // OpenGL ES reads every colour as bytes.
                1 if self.caps.es => surface.format == Format::R5G6B5,
                1 => self.colour(surface.format) == Colour::Wide,
                _ => surface.format == Format::R5G6B5,
            };
        let (w, h) = (surface.width as i32, (rows.1 - rows.0) as i32);
        let bytes = if wide { 4 } else { surface.format.bytes() };
        let (format, kind) = match self.caps.es {
            true => (glow::RGBA, glow::UNSIGNED_BYTE),
            false => (format, kind),
        };
        self.reads += 1;
        let mut pixels = std::mem::take(&mut self.read_bytes);
        pixels.resize((surface.width * (rows.1 - rows.0) * bytes) as usize, 0);
        // SAFETY: the context is current (see the module comment), and
        // every object used is this host's.
        unsafe {
            self.enter();
            if scale > 1 {
                if !self.read_scaled((texture, scale), surface, rows, &mut pixels) {
                    self.leave();
                    self.read_bytes = pixels;
                    return false;
                }
            } else if depth_format && self.caps.es {
                let read = self.read_depth(texture, surface.format, (w, rows), &mut pixels);
                if !read {
                    self.leave();
                    self.read_bytes = pixels;
                    return false;
                }
            } else {
                if depth_format {
                    self.attach_depth(texture, surface.format);
                } else if !self.attach(texture, None) {
                    self.leave();
                    self.read_bytes = pixels;
                    return false;
                } else {
                    self.gl.read_buffer(glow::COLOR_ATTACHMENT0);
                }
                let rect = (0, rows.0 as i32, w, h);
                readback::read_rows(&self.gl, rect, format, kind, &mut pixels);
            }
            self.leave();
        }
        // The read waited for every command before it.
        self.queued.set(false);
        if self.caps.es && !depth_format {
            es::swap(&mut pixels);
        }
        if wide {
            pack_565(&pixels, &mut self.packed_bytes);
            std::mem::swap(&mut pixels, &mut self.packed_bytes);
        }
        self.read_bytes = pixels;
        true
    }

    /// Make `texture`, a depth buffer of `format`, what `depth_only`
    /// draws into and is read from.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn attach_depth(&self, texture: glow::Texture, format: Format) {
        let gl = &*self.gl;
        let (point, other) = if format == Format::D16 {
            (glow::DEPTH_ATTACHMENT, glow::DEPTH_STENCIL_ATTACHMENT)
        } else {
            (glow::DEPTH_STENCIL_ATTACHMENT, glow::DEPTH_ATTACHMENT)
        };
        // SAFETY: the caller's.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.depth_only));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, other, glow::TEXTURE_2D, None, 0);
            let kind = glow::TEXTURE_2D;
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, point, kind, Some(texture), 0);
        }
    }

    /// The pixels of `rect` of `surface` in `memory`, as the host's
    /// texture of the surface takes them.
    fn texture_rows(&self, surface: &Surface, rect: &Rect, memory: &[u8]) -> Vec<u8> {
        self.texture_pixels(surface.format, rect_rows(surface, rect, memory))
    }

    /// `pixels` of `format`, as card memory has them, as the host's
    /// texture of such a surface takes them.
    fn texture_pixels(&self, format: Format, mut pixels: Vec<u8>) -> Vec<u8> {
        if format.in_mask(super::caps::DEPTH_FORMATS) {
            return pixels;
        }
        let kept = self.colour(format);
        if kept != Colour::Wide {
            if self.caps.es && kept != Colour::Packed {
                es::swap(&mut pixels);
            }
            return pixels;
        }
        let mut pixels: Vec<u8> = pixels
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| texel::decode(Format::R5G6B5, u16::from_le_bytes(*p) as u32))
            .collect();
        if self.caps.es {
            es::swap(&mut pixels);
        }
        pixels
    }

    /// Fill the copy `at` from `memory`, which it then holds.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn upload(&mut self, at: usize, memory: &[u8], pages: &Pages) {
        let surface = self.copies[at].surface;
        if self.copies[at].scale > 1 {
            // SAFETY: the caller's.
            unsafe { self.put_changed(at, &all_of(&surface), memory, u64::MAX) };
            self.hold_all(at);
        } else {
            let pixels = self.texture_rows(&surface, &all_of(&surface), memory);
            let whole = (0, 0, surface.width, surface.height);
            let texture = self.copies[at].texture;
            // SAFETY: the caller's.
            unsafe {
                self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                self.write_part(texture, surface.format, whole, &pixels);
            }
        }
        self.uploads += 1;
        self.changes += 1;
        let copy = &mut self.copies[at];
        copy.stamp = pages.stamp(gpu::range(&surface));
        copy.ahead = false;
        copy.version = self.changes;
    }

    /// Copy rectangles between two of the host's textures of `format`:
    /// for each its place in the one, its place in the other and its
    /// size, in the card's pixels. `scales` are the textures' scales,
    /// equal or 1 for the first. Where they are one texture the
    /// rectangles share no pixel.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn blit(
        &mut self,
        format: Format,
        textures: (glow::Texture, glow::Texture),
        rects: &[[(u32, u32); 3]],
        scales: (u32, u32),
    ) {
        // SAFETY: the caller's.
        if !self.caps.parts && unsafe { self.blit_parts(format, textures, rects, scales) } {
            return;
        }
        let gl = &*self.gl;
        let (from, to) = textures;
        let depth = format.in_mask(super::caps::DEPTH_FORMATS);
        let (read, draw) = match depth {
            true => (self.from_depth, self.depth_only),
            false => (self.from_colour, self.target),
        };
        let (point, bits) = match format {
            Format::D16 => (glow::DEPTH_ATTACHMENT, glow::DEPTH_BUFFER_BIT),
            _ if depth => (
                glow::DEPTH_STENCIL_ATTACHMENT,
                glow::DEPTH_BUFFER_BIT | glow::STENCIL_BUFFER_BIT,
            ),
            _ => (glow::COLOR_ATTACHMENT0, glow::COLOR_BUFFER_BIT),
        };
        // SAFETY: the caller's.
        unsafe {
            for (binding, buffer, texture) in [
                (glow::READ_FRAMEBUFFER, read, from),
                (glow::DRAW_FRAMEBUFFER, draw, to),
            ] {
                gl.bind_framebuffer(binding, Some(buffer));
                for other in [
                    glow::COLOR_ATTACHMENT0,
                    glow::DEPTH_ATTACHMENT,
                    glow::DEPTH_STENCIL_ATTACHMENT,
                ] {
                    if other != point {
                        gl.framebuffer_texture_2d(binding, other, glow::TEXTURE_2D, None, 0);
                    }
                }
                gl.framebuffer_texture_2d(binding, point, glow::TEXTURE_2D, Some(texture), 0);
            }
            gl.disable(glow::SCISSOR_TEST);
            gl.color_mask(true, true, true, true);
            gl.depth_mask(true);
            gl.stencil_mask(0xFF);
            for &[src, dst, (w, h)] in rects {
                let [x0, y0, x1, y1] =
                    [src.0, src.1, src.0 + w, src.1 + h].map(|v| (v * scales.0) as i32);
                let [to_x0, to_y0, to_x1, to_y1] =
                    [dst.0, dst.1, dst.0 + w, dst.1 + h].map(|v| (v * scales.1) as i32);
                let filter = glow::NEAREST;
                gl.blit_framebuffer(
                    x0, y0, x1, y1, to_x0, to_y0, to_x1, to_y1, bits, filter,
                );
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
    }

    /// The host's copy of `surface`: where it is in `copies`. It is the
    /// copy of the largest surface `surface` is a view of, made larger
    /// if the host's is of a view of `surface`. One that isn't ahead is
    /// filled from `memory` if the host has none or a stale one. It has
    /// `scale` at least, where the host has room for that. With
    /// `fresh` the caller writes every pixel of `surface` next, and a
    /// copy of just that size isn't filled.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn copy(
        &mut self,
        surface: &Surface,
        memory: &[u8],
        pages: &Pages,
        fresh: bool,
        scale: u32,
    ) -> usize {
        let found = self
            .copies
            .iter()
            .position(|c| gpu::within(surface, &c.surface));
        if let Some(at) = found {
            if scale > self.copies[at].scale {
                // SAFETY: the caller's.
                unsafe { self.bring(at, scale) };
            }
            let copy = &mut self.copies[at];
            let whole =
                (copy.surface.width, copy.surface.height) == (surface.width, surface.height);
            let stale = !copy.ahead
                && !(fresh && whole)
                && pages.changed(gpu::range(&copy.surface), &mut copy.stamp);
            if stale {
                // SAFETY: the caller's.
                unsafe { self.upload(at, memory, pages) };
            }
            return at;
        }
        // The copy of a view of it, whose pixels it takes.
        let view = self
            .copies
            .iter()
            .find(|c| gpu::within(&c.surface, surface));
        let scale = view.map_or(scale, |c| c.scale.max(scale));
        let scale = if self.fits(surface, scale) { scale } else { 1 };
        // SAFETY: the caller's.
        let (texture, scale) = unsafe { self.allocate(surface, scale) };
        self.changes += 1;
        self.copies.push(Copy {
            surface: *surface,
            texture,
            stamp: Stamp::default(),
            ahead: false,
            version: self.changes,
            scale,
            held: Held::default(),
        });
        let mut at = self.copies.len() - 1;
        if !fresh {
            // SAFETY: the caller's.
            unsafe { self.upload(at, memory, pages) };
        }
        // The copy of a view of it, whose pixels are newer than card
        // memory's where it is ahead.
        let old = self
            .copies
            .iter()
            .position(|c| c.texture != texture && gpu::within(&c.surface, surface));
        if let Some(old) = old {
            let view = self.copies.remove(old);
            at -= 1;
            // SAFETY: the caller's.
            unsafe {
                if view.ahead && !fresh {
                    let size = (view.surface.width, view.surface.height);
                    let from = (view.texture, view.scale);
                    self.transfer(view.surface, from, (texture, scale), (0, 0), (0, 0), size);
                    self.change(at);
                }
                self.delete_copies(&[view.texture]);
            }
        }
        at
    }

    /// Make `colour` and `depth` what the draws go to. False where the
    /// host has no such framebuffer.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn attach(
        &mut self,
        colour: glow::Texture,
        depth: Option<(glow::Texture, Format)>,
    ) -> bool {
        if self.broken {
            return false;
        }
        let gl = &*self.gl;
        let key = (colour, depth.map(|(texture, _)| texture));
        if self.attached != Some(key) {
            self.attached = Some(key);
            self.target_changes += 1;
        }
        // A framebuffer made for these textures before was complete, and
        // stays so: a copy's texture keeps its size and format. Asking
        // the driver again would have the program wait for it to run
        // every command given so far, which a driver that runs them on
        // a thread of its own does at the next query. Asked at every
        // batch, that wait was the largest part of the renderer's time
        // on the emulation thread in Unreal on an NVIDIA driver.
        if let Some(&buffer) = self.framebuffers.get(&key) {
            // SAFETY: the caller's.
            unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer)) };
            return true;
        }
        // SAFETY: the caller's.
        unsafe {
            let complete = match gl.create_framebuffer() {
                Ok(buffer) => {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
                    let attach = |point: u32, texture: glow::Texture| {
                        let kind = glow::TEXTURE_2D;
                        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, point, kind, Some(texture), 0);
                    };
                    attach(glow::COLOR_ATTACHMENT0, colour);
                    match depth {
                        Some((texture, Format::D16)) => attach(glow::DEPTH_ATTACHMENT, texture),
                        Some((texture, _)) => attach(glow::DEPTH_STENCIL_ATTACHMENT, texture),
                        None => {}
                    }
                    self.framebuffers_made += 1;
                    let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
                    let complete = status == glow::FRAMEBUFFER_COMPLETE;
                    if complete {
                        self.framebuffers.insert(key, buffer);
                    } else {
                        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                        gl.delete_framebuffer(buffer);
                    }
                    complete
                }
                Err(_) => false,
            };
            if !complete {
                self.note(
                    "[TOADFORCE] the host has no framebuffer for the card's target: \
                     the software renderer draws"
                        .to_string(),
                );
                self.broken = true;
            }
        }
        !self.broken
    }

    /// Which samples the host's own filter can take.
    fn filters(&self) -> shader::Filters {
        shader::Filters {
            anisotropic: self.anisotropy > 0.0,
            border: self.caps.border,
        }
    }

    /// The number in `keys` of the key `state` has for vertices inside
    /// the depth range, looked up once for the state.
    fn program(&self, state: &DrawState) -> usize {
        if let Some(number) = state.program.get(self.id) {
            return number as usize;
        }
        let (filters, special) = (self.filters(), shader::Special::default());
        let number = self.keys.borrow_mut().find(state, filters, special);
        state.program.set(self.id, number as u32);
        number
    }

    /// Whether the host has the program of key `number` (`keys`),
    /// compiled now if it is new. `declines` asks first, so a state whose
    /// program doesn't compile goes to the software renderer from its
    /// first draw on, and no draw the host took is left undrawn.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn compiled(&self, number: usize) -> bool {
        let (vertex, fragment) = {
            let keys = self.keys.borrow();
            let programs = &keys.list[number];
            if let Some(made) = &programs.screen {
                return made.is_some();
            }
            let (key, caps) = (&programs.key, self.caps);
            (shader::vertex(key, caps), shader::fragment(key, caps))
        };
        let started = std::time::Instant::now();
        let made = compile::<Uniforms>(
            &self.gl,
            self.glsl,
            "ToadForce",
            &vertex,
            &fragment,
            &shader::ATTRIBUTES,
        );
        self.compile_time
            .set(self.compile_time.get() + started.elapsed());
        // `compile` leaves the program in use.
        // SAFETY: the caller's.
        unsafe { self.gl.use_program(None) };
        let made = match made {
            Ok(program) => Some(program),
            Err(e) => {
                self.note(format!(
                    "[TOADFORCE] {e}: the software renderer draws this state"
                ));
                None
            }
        };
        let compiled = made.is_some();
        self.keys.borrow_mut().list[number].screen = Some(made);
        compiled
    }

    /// Whether the host has the program that draws key `number` from
    /// vertices it transforms, compiling it at the key's first use.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn compiled_tnl(&self, number: usize) -> bool {
        let (vertex, fragment) = {
            let keys = self.keys.borrow();
            let programs = &keys.list[number];
            if let Some(made) = &programs.tnl {
                return made.is_some();
            }
            let (key, caps) = (&programs.key, self.caps);
            (shader::vertex_tnl(key, caps), shader::fragment_tnl(key, caps))
        };
        let started = std::time::Instant::now();
        let made = compile_with::<Uniforms>(
            &self.gl,
            self.glsl,
            self.caps.extensions(),
            "ToadForce",
            &vertex,
            &fragment,
            &shader::ATTRIBUTES_TNL,
        );
        self.compile_time
            .set(self.compile_time.get() + started.elapsed());
        // `compile` leaves the program in use.
        // SAFETY: the caller's.
        unsafe { self.gl.use_program(None) };
        let made = match made {
            Ok(program) => Some(program),
            Err(e) => {
                self.note(format!(
                    "[TOADFORCE] {e}: the card transforms the vertices of this state"
                ));
                None
            }
        };
        let compiled = made.is_some();
        self.keys.borrow_mut().list[number].tnl = Some(made);
        compiled
    }

    /// Point the attributes of the vertex array bound, whose buffer
    /// is bound too, at the vertices laid out as `layout` from the
    /// buffer's byte `base`. What a vertex lacks is what the card
    /// gives it: no normal, a white diffuse colour, a black specular
    /// one with no fog, and 0, 0, 0 and 1 for a coordinate set's
    /// numbers.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn layout(gl: &glow::Context, layout: &gpu::Layout, base: i32) {
        let stride = 4 * layout.words as i32;
        // SAFETY: the caller's.
        unsafe {
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, base);
            match layout.normal {
                Some(at) => {
                    let at = base + 4 * at as i32;
                    gl.enable_vertex_attrib_array(7);
                    gl.vertex_attrib_pointer_f32(7, 3, glow::FLOAT, false, stride, at);
                }
                None => {
                    gl.disable_vertex_attrib_array(7);
                    gl.vertex_attrib_3_f32(7, 0.0, 0.0, 0.0);
                }
            }
            let colours = [(1, layout.diffuse, 255.0), (2, layout.specular, 0.0)];
            for (index, at, rgb) in colours {
                match at {
                    Some(at) => {
                        let at = base + 4 * at as i32;
                        gl.enable_vertex_attrib_array(index);
                        gl.vertex_attrib_pointer_f32(
                            index,
                            4,
                            glow::UNSIGNED_BYTE,
                            false,
                            stride,
                            at,
                        );
                    }
                    None => {
                        gl.disable_vertex_attrib_array(index);
                        gl.vertex_attrib_4_f32(index, rgb, rgb, rgb, 255.0);
                    }
                }
            }
            for (slot, &(at, numbers)) in layout.sets.iter().enumerate() {
                let index = 3 + slot as u32;
                if numbers == 0 {
                    gl.disable_vertex_attrib_array(index);
                    gl.vertex_attrib_4_f32(index, 0.0, 0.0, 0.0, 1.0);
                } else {
                    let at = base + 4 * at as i32;
                    gl.enable_vertex_attrib_array(index);
                    gl.vertex_attrib_pointer_f32(
                        index,
                        numbers.min(4) as i32,
                        glow::FLOAT,
                        false,
                        stride,
                        at,
                    );
                }
            }
        }
    }

    /// Give the program `u` is of, which is in use, the lighting
    /// `lights`, with `eye` to take a vertex to camera space.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn lights(gl: &glow::Context, u: &Uniforms, lights: &gpu::Lights, eye: &[f32; 16]) {
        let lamps = &lights.lamps[..lights.lamps.len().min(8)];
        let four = |of: &dyn Fn(&gpu::Lamp) -> [f32; 4]| -> Vec<f32> {
            lamps.iter().flat_map(of).collect()
        };
        let with = |v: [f32; 3], w: f32| [v[0], v[1], v[2], w];
        let arrays = [
            four(&|l| with(l.position, l.kind as f32)),
            four(&|l| with(l.axis, l.range)),
            four(&|l| with(l.diffuse, l.falloff)),
            four(&|l| with(l.specular, l.spot_model as f32)),
            four(&|l| with(l.ambient, 0.0)),
            four(&|l| with(l.attenuation, 0.0)),
            four(&|l| [l.inner, l.outer, 0.0, 0.0]),
        ];
        // SAFETY: the caller's.
        unsafe {
            gl.uniform_1_i32(u.lights.as_ref(), lamps.len() as i32);
            gl.uniform_matrix_4_f32_slice(u.eye.as_ref(), false, eye);
            if !lamps.is_empty() {
                for (at, values) in u.lamps.iter().zip(&arrays) {
                    gl.uniform_4_f32_slice(at.as_ref(), values);
                }
            }
            gl.uniform_4_f32_slice(u.mat.as_ref(), lights.material.as_flattened());
            let [r, g, b] = lights.ambient;
            gl.uniform_4_f32(u.lmisc.as_ref(), r, g, b, lights.power);
            let [d, s, a, e] = lights.sources.map(|source| source as i32);
            gl.uniform_4_i32(u.lsrc.as_ref(), d, s, a, e);
            gl.uniform_4_i32(
                u.lflags.as_ref(),
                lights.specular as i32,
                lights.single as i32,
                lights.local_viewer as i32,
                lights.normalize as i32,
            );
            gl.uniform_matrix_3_f32_slice(u.normals.as_ref(), false, &lights.normals);
        }
    }

    /// Set the uniforms of the coordinates `t` makes, with the program
    /// `u` is of in use.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn coords(gl: &glow::Context, u: &Uniforms, t: &gpu::Transform) {
        let numbers = t.layout.sets.map(|(_, numbers)| numbers as i32);
        // SAFETY: the caller's.
        unsafe {
            let Some(coords) = &t.coords else {
                gl.uniform_4_i32(u.tgen.as_ref(), 0, 0, 0, 0);
                gl.uniform_4_i32(u.tcount.as_ref(), 0, 0, 0, 0);
                return;
            };
            let [g0, g1, g2, g3] = coords.generate.map(|g| g as i32);
            gl.uniform_4_i32(u.tgen.as_ref(), g0, g1, g2, g3);
            let [c0, c1, c2, c3] = coords.matrices.map(|m| m.map_or(0, |(_, n)| n as i32));
            gl.uniform_4_i32(u.tcount.as_ref(), c0, c1, c2, c3);
            let [n0, n1, n2, n3] = numbers;
            gl.uniform_4_i32(u.tnum.as_ref(), n0, n1, n2, n3);
            let flags = (coords.normalize as i32, coords.local_viewer as i32);
            gl.uniform_2_i32(u.tflags.as_ref(), flags.0, flags.1);
            // On the stack: this runs for every draw the host transforms.
            let mut matrices = [0.0; 16 * pipeline::SLOTS];
            for (to, m) in matrices.chunks_exact_mut(16).zip(&coords.matrices) {
                if let Some((m, _)) = m {
                    to.copy_from_slice(m);
                }
            }
            gl.uniform_matrix_4_f32_slice(u.tmat.as_ref(), false, &matrices);
            gl.uniform_matrix_3_f32_slice(u.normals.as_ref(), false, &coords.normals);
            gl.uniform_matrix_4_f32_slice(u.eye.as_ref(), false, &t.eye);
        }
    }

    /// Draw the triangles of `geometry` with the program `u` is of,
    /// which is in use, from the transforming runs' vertex array. The
    /// array of the other runs is bound again after it.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `fixed` leaves.
    unsafe fn draw_geometry(
        &self,
        u: &Uniforms,
        shape: &Shape,
        scale: u32,
        geometry: &gpu::Geometry,
        indices: Range<usize>,
    ) {
        let gl = &*self.gl;
        let t = &geometry.transform;
        // SAFETY: the caller's.
        unsafe {
            gl.uniform_matrix_4_f32_slice(u.all.as_ref(), false, &t.all);
            gl.uniform_2_f32(u.x.as_ref(), t.x[0], t.x[1]);
            gl.uniform_2_f32(u.y.as_ref(), t.y[0], t.y[1]);
            gl.uniform_3_f32(u.z.as_ref(), t.z[0], t.z[1], t.far as u8 as f32);
            gl.uniform_1_f32(u.shift.as_ref(), shift(shape.half_centre, scale));
            match &t.fog {
                Some(fog) => {
                    let mode = fog.mode as f32 + if fog.range { 4.0 } else { 0.0 };
                    gl.uniform_matrix_4_f32_slice(u.eye.as_ref(), false, &t.eye);
                    gl.uniform_4_f32(u.vfog.as_ref(), fog.start, fog.end, fog.density, mode);
                }
                None => gl.uniform_4_f32(u.vfog.as_ref(), 0.0, 0.0, 0.0, 0.0),
            }
            match &t.lights {
                Some(lights) => Self::lights(gl, u, lights, &t.eye),
                None => gl.uniform_1_i32(u.lights.as_ref(), -1),
            }
            Self::coords(gl, u, t);
            gl.bind_vertex_array(Some(self.tnl_array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.tnl_buffer));
            Self::layout(gl, &t.layout, 4 * geometry.words.start as i32);
            // The card's y goes down where the host's goes up, so a
            // triangle clockwise on the card is counterclockwise here.
            gl.front_face(glow::CCW);
            match shape.cull {
                2 => gl.cull_face(glow::FRONT),
                _ => gl.cull_face(glow::BACK),
            }
            if matches!(shape.cull, 2 | 3) {
                gl.enable(glow::CULL_FACE);
            }
            if self.caps.clamp {
                gl.enable(glow::CLIP_DISTANCE0);
                gl.enable(glow::CLIP_DISTANCE0 + 1);
            }
            gl.draw_elements(
                glow::TRIANGLES,
                indices.len() as i32,
                glow::UNSIGNED_INT,
                4 * indices.start as i32,
            );
            if self.caps.clamp {
                gl.disable(glow::CLIP_DISTANCE0);
                gl.disable(glow::CLIP_DISTANCE0 + 1);
            }
            gl.disable(glow::CULL_FACE);
            gl.bind_vertex_array(Some(self.array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
        }
    }

    /// Make sure the host has `texture` as it is now: decoded from
    /// `memory` if the host has none or a stale one, with each image
    /// that is a surface the host has ahead filled from that copy.
    /// Changes the framebuffer and the fixed state. Gives the texture's
    /// slot in `textures`.
    ///
    /// # Safety
    ///
    /// The context is current, in the state `enter` leaves.
    unsafe fn texels(&mut self, texture: &Texture, memory: &[u8], pages: &Pages) -> usize {
        let batch = self.batch;
        let changes = self.changes;
        let images = (texture.levels * texture.faces()) as usize;
        // Every image, or the ones whose bytes were written (`stale`) or
        // whose surface changed on the host.
        let mut all = false;
        let mut stale = Vec::new();
        let slot = match self.textures.find(texture) {
            Some(slot) => {
                let t = self.textures.at(slot);
                if t.used == batch {
                    return slot;
                }
                t.used = batch;
                stale.resize(images, false);
                // The palette's bytes come first where there is one, and
                // the images' in their order after
                // (`pipeline::texture_reads`). A program that writes some
                // of a texture's levels, as Unreal writes the top two of
                // a texture it animates apart from the others, has those
                // decoded and nothing else.
                let first = t.ranges.len().saturating_sub(images);
                for (i, (range, stamp)) in t.ranges.iter_mut().enumerate() {
                    if pages.changed(*range, stamp) {
                        match i.checked_sub(first) {
                            Some(image) => stale[image] = true,
                            None => all = true,
                        }
                    }
                }
                if !all && !stale.contains(&true) && t.seen == changes {
                    return slot;
                }
                slot
            }
            None => {
                all = true;
                stale.resize(images, false);
                let mut ranges = Vec::new();
                let clamp = |at: u64| at.min(u32::MAX as u64) as u32;
                pipeline::texture_reads(texture, |r| {
                    ranges.push(((clamp(r.0), clamp(r.1)), Stamp::default()));
                });
                let keyed = texture.key.is_some() && texture::has_key(texture.format);
                // SAFETY: the caller's.
                let (gl_texture, key) = unsafe {
                    let gl = &*self.gl;
                    let make = || gl.create_texture().expect("an OpenGL texture");
                    (make(), keyed.then(make))
                };
                let texels = Texels {
                    gl: gl_texture,
                    key,
                    ranges,
                    sources: vec![None; images],
                    seen: 0,
                    sampling: None,
                    key_sampling: None,
                    used: batch,
                };
                self.textures.insert(texture.clone(), texels)
            }
        };
        // The host's copies of the surfaces the images are: the copy's
        // version, its texture where it is ahead, and how it is kept.
        let mut copies = vec![None; images];
        for copy in &self.copies {
            if let Some((level, face)) = gpu::image_of(texture, &copy.surface) {
                let ahead = copy.ahead.then_some((copy.texture, copy.scale));
                let kept = self.colour(copy.surface.format);
                copies[(level * texture.faces() + face) as usize] =
                    Some((copy.version, ahead, kept));
            }
        }
        let gl = &*self.gl;
        let t = self.textures.at(slot);
        let kind = if texture.cube {
            glow::TEXTURE_CUBE_MAP
        } else {
            glow::TEXTURE_2D
        };
        let face_of = |face: u32| match texture.cube {
            true => glow::TEXTURE_CUBE_MAP_POSITIVE_X + face,
            false => glow::TEXTURE_2D,
        };
        let mut decoded = false;
        let mut converts = Vec::new();
        // SAFETY: the caller's.
        unsafe {
            // A unit no stage samples, for the textures filled here.
            gl.active_texture(glow::TEXTURE0 + SCRATCH_UNIT);
            let last = texture.levels as i32 - 1;
            for level in 0..texture.levels {
                for face in 0..texture.faces() {
                    let image = (level * texture.faces() + face) as usize;
                    let version = copies[image].map(|(version, _, _)| version);
                    if !all && !stale[image] && version == t.sources[image] {
                        continue;
                    }
                    t.sources[image] = version;
                    let (w, h) = texture.level_size(level);
                    let (w, h) = (w as i32, h as i32);
                    let (to, level) = (face_of(face), level as i32);
                    let order = if self.caps.es { glow::RGBA } else { glow::BGRA };
                    let (format, bytes) = (order, glow::UNSIGNED_BYTE);
                    let rgba = glow::RGBA8 as i32;
                    gl.bind_texture(kind, Some(t.gl));
                    if let Some((_, Some(copy), kept)) = copies[image] {
                        // The copy's pixels, by a draw once every image
                        // is there.
                        if all {
                            let none = glow::PixelUnpackData::Slice(None);
                            gl.tex_image_2d(to, level, rgba, w, h, 0, format, bytes, none);
                        }
                        converts.push((to, level, (w, h), copy, kept));
                        continue;
                    }
                    decoded = true;
                    self.images_decoded += 1;
                    let mut image = texture::decode(texture, level as u32, face, memory);
                    if self.caps.es {
                        es::swap(&mut image.texels);
                    }
                    let (w, h) = (image.width as i32, image.height as i32);
                    let data = glow::PixelUnpackData::Slice(Some(&image.texels));
                    gl.tex_image_2d(to, level, rgba, w, h, 0, format, bytes, data);
                    if let (Some(key), Some(keyed)) = (t.key, &image.keyed) {
                        gl.bind_texture(kind, Some(key));
                        let data = glow::PixelUnpackData::Slice(Some(keyed));
                        let (format, bytes) = (glow::RED, glow::UNSIGNED_BYTE);
                        gl.tex_image_2d(to, level, glow::R8 as i32, w, h, 0, format, bytes, data);
                    }
                }
            }
            if all {
                for texture in std::iter::once(t.gl).chain(t.key) {
                    gl.bind_texture(kind, Some(texture));
                    gl.tex_parameter_i32(kind, glow::TEXTURE_MAX_LEVEL, last);
                }
            }
            if !converts.is_empty() {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.target));
                for point in [glow::DEPTH_STENCIL_ATTACHMENT, glow::DEPTH_ATTACHMENT] {
                    gl.framebuffer_texture_2d(glow::FRAMEBUFFER, point, glow::TEXTURE_2D, None, 0);
                }
                for state in [
                    glow::SCISSOR_TEST,
                    glow::DEPTH_TEST,
                    glow::STENCIL_TEST,
                    glow::BLEND,
                ] {
                    gl.disable(state);
                }
                gl.color_mask(true, true, true, true);
                gl.use_program(Some(self.convert.program));
                gl.bind_vertex_array(Some(self.plain));
                // OpenGL ES has no complete framebuffer for a level before
                // the base one (4.4.4.1), which the host's filter may have
                // moved (`bind`).
                if self.caps.es && last > 0 && matches!(t.sampling, Some(Set::Native(_))) {
                    gl.bind_texture(kind, Some(t.gl));
                    gl.tex_parameter_i32(kind, glow::TEXTURE_BASE_LEVEL, 0);
                    t.sampling = None;
                }
            }
            for &(to, level, (w, h), (copy, scale), kept) in &converts {
                let colour = glow::COLOR_ATTACHMENT0;
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, colour, to, Some(t.gl), level);
                gl.viewport(0, 0, w, h);
                let mode = match (texture.format, kept) {
                    (Format::R5G6B5, Colour::Packed) => 3,
                    (Format::R5G6B5, _) => 2,
                    (Format::X8R8G8B8, _) => 1,
                    _ => 0,
                };
                if scale > 1 {
                    let Some(uniforms) = self.scaling.use_with(gl, (1, scale, 0)) else {
                        continue;
                    };
                    gl.uniform_1_i32(uniforms.mode.as_ref(), mode);
                } else {
                    gl.uniform_1_i32(self.convert.uniforms.mode.as_ref(), mode);
                }
                gl.bind_texture(glow::TEXTURE_2D, Some(copy));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
                if scale > 1 {
                    gl.use_program(Some(self.convert.program));
                }
            }
            if !converts.is_empty() {
                // The image is no attachment once it is sampled.
                let colour = glow::COLOR_ATTACHMENT0;
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, colour, glow::TEXTURE_2D, None, 0);
            }
        }
        t.seen = changes;
        self.decodes += decoded as u64;
        self.converts += converts.len() as u64;
        // The stamps of the bytes that changed. Those of the others were
        // brought up to now by `changed`.
        let first = t.ranges.len().saturating_sub(images);
        for (i, (range, stamp)) in t.ranges.iter_mut().enumerate() {
            if all || i.checked_sub(first).is_some_and(|image| stale[image]) {
                *stamp = pages.stamp(*range);
            }
        }
        slot
    }

    /// Put the host's texture of `tex`, in `slot` (`texels`), on
    /// `stage`'s units: for the shader to read texel by texel, or with
    /// `native` for the host's own filter, with the stage's sampling
    /// states.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn bind(&mut self, stage: usize, slot: usize, tex: &Tex, native: bool) {
        let gl = &*self.gl;
        let (anisotropy, caps) = (self.anisotropy, self.caps);
        let t = self.textures.at(slot);
        let kind = if tex.texture.cube {
            glow::TEXTURE_CUBE_MAP
        } else {
            glow::TEXTURE_2D
        };
        if !native {
            // Every level as it is: the shader names the level and the
            // texel of each read. A mipmapped filter, though `texelFetch`
            // filters nothing, so that no driver takes the texture for
            // its base level alone, where a fetch of another level is
            // undefined.
            let min = match tex.texture.levels {
                1 => glow::NEAREST,
                _ => glow::NEAREST_MIPMAP_NEAREST,
            };
            let fetched = |texture: glow::Texture, set: &mut Option<Set>| {
                // SAFETY: the caller's.
                unsafe {
                    gl.bind_texture(kind, Some(texture));
                    if *set != Some(Set::Fetched) {
                        gl.tex_parameter_i32(kind, glow::TEXTURE_MIN_FILTER, min as i32);
                        gl.tex_parameter_i32(kind, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
                        gl.tex_parameter_i32(kind, glow::TEXTURE_BASE_LEVEL, 0);
                        gl.tex_parameter_f32(kind, glow::TEXTURE_MIN_LOD, -1000.0);
                        if !caps.es {
                            gl.tex_parameter_f32(kind, glow::TEXTURE_LOD_BIAS, 0.0);
                        }
                        if anisotropy > 0.0 {
                            gl.tex_parameter_f32(kind, TEXTURE_MAX_ANISOTROPY, 1.0);
                        }
                        *set = Some(Set::Fetched);
                    }
                }
            };
            // SAFETY: the caller's.
            unsafe {
                gl.active_texture(glow::TEXTURE0 + shader::unit(stage));
                fetched(t.gl, &mut t.sampling);
                if let Some(key) = t.key.filter(|_| tex.key.is_some()) {
                    gl.active_texture(glow::TEXTURE0 + shader::key_unit(stage));
                    fetched(key, &mut t.key_sampling);
                }
            }
            return;
        }
        let now = Set::Native(Sampling::of(tex));
        let mipped = tex.mip != Mip::None && tex.texture.levels > 1;
        let wrap = |address: Address| match address {
            Address::Wrap => glow::REPEAT,
            Address::Mirror => glow::MIRRORED_REPEAT,
            Address::Clamp => glow::CLAMP_TO_EDGE,
            Address::Border => glow::CLAMP_TO_BORDER,
        };
        let border_colour = |colour: &[f32; 4]| {
            // SAFETY: the caller's, with the texture bound.
            unsafe {
                if caps.border {
                    gl.tex_parameter_f32_slice(kind, glow::TEXTURE_BORDER_COLOR, colour);
                }
            }
        };
        let last = tex.texture.levels - 1;
        let first = tex.first_level.min(last);
        // What the texture and the texture of its key share: where a
        // coordinate falls, and the levels.
        let common = |nearest: bool| {
            // SAFETY: the caller's, with the texture bound.
            unsafe {
                gl.tex_parameter_i32(kind, glow::TEXTURE_WRAP_S, wrap(tex.address[0]) as i32);
                gl.tex_parameter_i32(kind, glow::TEXTURE_WRAP_T, wrap(tex.address[1]) as i32);
                let filter = |filter: Filter| match filter {
                    Filter::Linear if !nearest => glow::LINEAR,
                    _ => glow::NEAREST,
                };
                let min = match (filter(tex.min), tex.mip) {
                    (min, _) if !mipped => min,
                    (glow::LINEAR, Mip::Linear) if !nearest => glow::LINEAR_MIPMAP_LINEAR,
                    (glow::LINEAR, _) => glow::LINEAR_MIPMAP_NEAREST,
                    (_, Mip::Linear) if !nearest => glow::NEAREST_MIPMAP_LINEAR,
                    _ => glow::NEAREST_MIPMAP_NEAREST,
                };
                gl.tex_parameter_i32(kind, glow::TEXTURE_MIN_FILTER, min as i32);
                gl.tex_parameter_i32(kind, glow::TEXTURE_MAG_FILTER, filter(tex.mag) as i32);
                // `MAXMIPLEVEL` limits the level the pixel's size
                // picks (`Sampler::levels`). Without mip levels in use
                // it is the one level sampled.
                let (base, least) = if mipped { (0, first) } else { (first, 0) };
                gl.tex_parameter_i32(kind, glow::TEXTURE_BASE_LEVEL, base as i32);
                gl.tex_parameter_f32(kind, glow::TEXTURE_MIN_LOD, least as f32);
                // The shader adds it on OpenGL ES.
                if !caps.es {
                    gl.tex_parameter_f32(kind, glow::TEXTURE_LOD_BIAS, tex.lod_bias);
                }
            }
        };
        // SAFETY: the caller's.
        unsafe {
            gl.active_texture(glow::TEXTURE0 + shader::unit(stage));
            gl.bind_texture(kind, Some(t.gl));
            if t.sampling != Some(now) {
                common(false);
                let border = tex.border.map(|c| c as f32 / 255.0);
                let border = [
                    border[texel::R],
                    border[texel::G],
                    border[texel::B],
                    border[texel::A],
                ];
                border_colour(&border);
                if anisotropy > 0.0 {
                    let most = (tex.anisotropy as f32).clamp(1.0, anisotropy);
                    gl.tex_parameter_f32(kind, TEXTURE_MAX_ANISOTROPY, most);
                }
                t.sampling = Some(now);
            }
            if let Some(key) = t.key.filter(|_| tex.key.is_some()) {
                gl.active_texture(glow::TEXTURE0 + shader::key_unit(stage));
                gl.bind_texture(kind, Some(key));
                if t.key_sampling != Some(now) {
                    // The nearest texel, and no key outside a border.
                    common(true);
                    border_colour(&[0.0; 4]);
                    t.key_sampling = Some(now);
                }
            }
        }
    }

    /// The picture of `surface`, which the screen shows, from the
    /// host's copy of it, with `screen`'s pixels over it where they
    /// differ from `base` (a cursor, messages): a texture of 8 bits a
    /// channel with the picture's first row first, and its size. The
    /// picture goes through the card's gamma `ramp`, if it has one,
    /// and what is drawn over it doesn't. Only the rows in `candidates`
    /// are compared (`overlay::band`). Gives the picture's scale last:
    /// its size is that many times the surface's. None without a copy
    /// of the surface.
    pub fn composite(
        &mut self,
        surface: &Surface,
        ramp: Option<&[u32; 256]>,
        screen: &Frame,
        base: &Frame,
        candidates: std::ops::Range<usize>,
    ) -> Option<(glow::Texture, (u32, u32), u32)> {
        let copy = self
            .copies
            .iter()
            .find(|c| gpu::within(surface, &c.surface))?;
        let (source, scale) = (copy.texture, copy.scale);
        let mode = match (surface.format, self.colour(copy.surface.format)) {
            (Format::R5G6B5, Colour::Packed) => 3,
            (Format::R5G6B5, _) => 2,
            _ => 1,
        };
        let size = (surface.width, surface.height);
        let (w, h) = (size.0 as i32, size.1 as i32);
        // The rows where something is drawn over the machine's picture,
        // and their pixels: opaque where the two differ.
        let compared = candidates.end.min(size.1 as usize).saturating_sub(candidates.start);
        self.overlay_rows += compared as u64;
        let over = overlay::band(screen, base, size, candidates, &mut self.over);
        self.presents += 1;
        let gl = Rc::clone(&self.gl);
        // The window draws the picture and swaps its buffers next, which
        // hands this work to the GPU: no run of the card's commands
        // flushes it (`submit`).
        let queued = self.queued.get();
        // SAFETY: the context is current (see the module comment), and
        // every object used is this host's.
        unsafe {
            self.enter();
            if self.picture.is_none_or(|(.., s)| s != (size, scale)) {
                if let Some((buffer, picture, staging, _)) = self.picture.take() {
                    gl.delete_framebuffer(buffer);
                    gl.delete_texture(picture);
                    gl.delete_texture(staging);
                }
                let Ok(buffer) = gl.create_framebuffer() else {
                    self.leave();
                    self.queued.set(queued);
                    return None;
                };
                let make = |scale: i32| {
                    let (w, h) = (w * scale, h * scale);
                    let texture = gl.create_texture().expect("an OpenGL texture");
                    gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                    let none = glow::PixelUnpackData::Slice(None);
                    let (format, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
                    let rgba = glow::RGBA8 as i32;
                    gl.tex_image_2d(glow::TEXTURE_2D, 0, rgba, w, h, 0, format, kind, none);
                    for filter in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                        gl.tex_parameter_i32(glow::TEXTURE_2D, filter, glow::NEAREST as i32);
                    }
                    for wrap in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                        gl.tex_parameter_i32(glow::TEXTURE_2D, wrap, glow::CLAMP_TO_EDGE as i32);
                    }
                    texture
                };
                let (picture, staging) = (make(scale as i32), make(1));
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
                gl.framebuffer_texture_2d(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::TEXTURE_2D,
                    Some(picture),
                    0,
                );
                self.picture = Some((buffer, picture, staging, (size, scale)));
            }
            let (buffer, picture, staging, _) = self.picture?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
            let host = scale as i32;
            gl.viewport(0, 0, w * host, h * host);
            for state in [
                glow::SCISSOR_TEST,
                glow::DEPTH_TEST,
                glow::STENCIL_TEST,
                glow::BLEND,
            ] {
                gl.disable(state);
            }
            gl.color_mask(true, true, true, true);
            gl.use_program(Some(self.convert.program));
            gl.bind_vertex_array(Some(self.plain));
            gl.uniform_1_i32(self.convert.uniforms.mode.as_ref(), mode);
            let uniforms = &self.convert.uniforms;
            if let Some(ramp) = ramp
                && self.ramp.as_ref() != Some(ramp)
            {
                gl.uniform_4_u32_slice(uniforms.ramp.as_ref(), ramp);
                self.ramp = Some(*ramp);
            }
            gl.uniform_1_i32(uniforms.ramp_on.as_ref(), ramp.is_some() as i32);
            gl.bind_texture(glow::TEXTURE_2D, Some(source));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            // The textures `CONVERT` fills, and what is drawn over the
            // picture, keep their colours.
            gl.uniform_1_i32(uniforms.ramp_on.as_ref(), 0);
            if let Some((first, rows)) = over {
                let (first, rows) = (first as i32, rows as i32);
                gl.bind_texture(glow::TEXTURE_2D, Some(staging));
                let data = glow::PixelUnpackData::Slice(Some(&self.over));
                let (format, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
                gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, first, w, rows, format, kind, data);
                // Over the picture where they are opaque, and the
                // picture stays opaque.
                gl.enable(glow::SCISSOR_TEST);
                gl.scissor(0, first * host, w * host, rows * host);
                gl.enable(glow::BLEND);
                gl.blend_equation(glow::FUNC_ADD);
                let (src, dst) = (glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                gl.blend_func_separate(src, dst, glow::ZERO, glow::ONE);
                // Each pixel over the picture as a block of the host's.
                let over = match scale {
                    1 => Some(&self.convert.uniforms),
                    _ => self.scaling.use_with(&gl, (scale, 1, 0)),
                };
                if let Some(over) = over {
                    gl.uniform_1_i32(over.mode.as_ref(), 0);
                    gl.draw_arrays(glow::TRIANGLES, 0, 3);
                }
            }
            self.leave();
            self.queued.set(queued);
            Some((picture, (size.0 * scale, size.1 * scale), scale))
        }
    }

    /// The host's fixed state for a run with `state`: the tests, the
    /// blend, the masks and the clip rectangle, on a target at `scale`.
    /// False for a run that has no pixels.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn fixed(&self, state: &DrawState, scale: u32) -> bool {
        let gl = &*self.gl;
        let surface = &state.target.colour;
        let left = state.clip[0].max(0);
        let top = state.clip[1].max(0);
        let right = state.clip[2].min(surface.width as i32);
        let bottom = state.clip[3].min(surface.height as i32);
        if left >= right || top >= bottom {
            return false;
        }
        let colour = self.colour(surface.format);
        let depth = state.steps.iter().find_map(|step| match *step {
            Step::Depth {
                func,
                write,
                stencil,
                ..
            } => Some((func, write, stencil)),
            _ => None,
        });
        let write = state.steps.iter().find_map(|step| match *step {
            Step::Write { blend, mask } => Some((blend, mask)),
            _ => None,
        });
        let values = &state.values;
        // SAFETY: the caller's.
        unsafe {
            gl.enable(glow::SCISSOR_TEST);
            let [x, y, w, h] = [left, top, right - left, bottom - top].map(|v| v * scale as i32);
            gl.scissor(x, y, w, h);
            match depth {
                Some((func, write, stencil)) => {
                    gl.enable(glow::DEPTH_TEST);
                    gl.depth_func(compare(func));
                    gl.depth_mask(write);
                    match stencil {
                        Some(s) => {
                            gl.enable(glow::STENCIL_TEST);
                            let reference = values.stencil_ref as i32;
                            gl.stencil_func(compare(s.func), reference, values.stencil_mask);
                            gl.stencil_op(
                                stencil_op(s.fail),
                                stencil_op(s.zfail),
                                stencil_op(s.pass),
                            );
                            gl.stencil_mask(values.stencil_write);
                        }
                        None => gl.disable(glow::STENCIL_TEST),
                    }
                }
                None => {
                    gl.disable(glow::DEPTH_TEST);
                    gl.disable(glow::STENCIL_TEST);
                }
            }
            let Some((blend, mask)) = write else {
                gl.color_mask(false, false, false, false);
                gl.disable(glow::BLEND);
                return true;
            };
            let on = |bit: u8| mask >> bit & 1 != 0;
            // The alpha of a target that has none: the unused byte,
            // which a draw makes 0, or nothing the card ever sees.
            let alpha = match colour {
                Colour::Argb => on(3),
                Colour::Xrgb => true,
                Colour::Packed | Colour::Wide => false,
            };
            gl.color_mask(on(0), on(1), on(2), alpha);
            let has_alpha = colour == Colour::Argb;
            let (src, dst, op) = match blend {
                Some(b) => (
                    blend_factor(b.src, has_alpha),
                    blend_factor(b.dst, has_alpha),
                    blend_op(b.op),
                ),
                None => (glow::ONE, glow::ZERO, glow::FUNC_ADD),
            };
            if colour == Colour::Xrgb {
                gl.enable(glow::BLEND);
                gl.blend_func_separate(src, dst, glow::ZERO, glow::ZERO);
                gl.blend_equation_separate(op, glow::FUNC_ADD);
            } else if blend.is_some() {
                gl.enable(glow::BLEND);
                gl.blend_func(src, dst);
                gl.blend_equation(op);
            } else {
                gl.disable(glow::BLEND);
            }
        }
        true
    }

    /// The numbers of a run's state, to the program in use. With
    /// `pack` the shader rounds the colour to a 5-6-5 target's bits.
    ///
    /// # Safety
    ///
    /// The context is current, with the program of `u` in use.
    unsafe fn uniforms(gl: &glow::Context, u: &Uniforms, state: &DrawState, pack: bool) {
        let v = &state.values;
        let surface = &state.target.colour;
        let rgba = |c: Rgba| [texel::R, texel::G, texel::B, texel::A].map(|ch| c[ch] as i32);
        // SAFETY: the caller's.
        unsafe {
            let scale = [2.0 / surface.width as f32, 2.0 / surface.height as f32];
            gl.uniform_2_f32(u.scale.as_ref(), scale[0], scale[1]);
            gl.uniform_1_i32(u.pack.as_ref(), pack as i32);
            gl.uniform_1_f32(u.bias.as_ref(), depth_bias(state));
            if u.factor.is_some() {
                let [r, g, b, a] = rgba(v.factor);
                gl.uniform_4_i32(u.factor.as_ref(), r, g, b, a);
            }
            if u.alpha_ref.is_some() {
                gl.uniform_1_i32(u.alpha_ref.as_ref(), v.alpha_ref as i32);
            }
            if u.fog_colour.is_some() {
                let [r, g, b, _] = rgba(v.fog_colour);
                gl.uniform_3_i32(u.fog_colour.as_ref(), r, g, b);
            }
            if u.fog.is_some() {
                gl.uniform_3_f32(u.fog.as_ref(), v.fog_start, v.fog_end, v.fog_density);
            }
            for (stage, tex) in state.tex.iter().enumerate() {
                let [ts, tm, ta, tl, tb] = &u.sampling[stage];
                let (Some(tex), true) = (tex, ts.is_some()) else {
                    // The bias of a sample the host's filter takes on
                    // OpenGL ES.
                    if let (Some(tex), Some(tl)) = (tex, tl) {
                        gl.uniform_2_f32(Some(tl), tex.lod_bias, 0.0);
                    }
                    continue;
                };
                let t = &tex.texture;
                gl.uniform_4_i32(
                    ts.as_ref(),
                    t.width as i32,
                    t.height as i32,
                    tex.first_level.min(i32::MAX as u32) as i32,
                    t.levels as i32 - 1,
                );
                let linear = |filter: Filter| (filter == Filter::Linear) as i32;
                let mip = match tex.mip {
                    Mip::None => 0,
                    Mip::Point => 1,
                    Mip::Linear => 2,
                };
                let needs = tex.needs_lod() as i32;
                gl.uniform_4_i32(tm.as_ref(), linear(tex.mag), linear(tex.min), mip, needs);
                let mode = |address: Address| match address {
                    Address::Wrap => 0,
                    Address::Mirror => 1,
                    Address::Clamp => 2,
                    Address::Border => 3,
                };
                gl.uniform_2_i32(ta.as_ref(), mode(tex.address[0]), mode(tex.address[1]));
                let aniso = (tex.anisotropy * tex.anisotropy) as f32;
                gl.uniform_2_f32(tl.as_ref(), tex.lod_bias, aniso);
                let [r, g, b, a] = rgba(tex.border);
                gl.uniform_4_i32(tb.as_ref(), r, g, b, a);
            }
            for (stage, m) in v.bump.iter().enumerate() {
                if u.bump[stage].is_some() {
                    gl.uniform_4_f32(u.bump[stage].as_ref(), m[0], m[1], m[2], m[3]);
                }
                if u.lum[stage].is_some() {
                    gl.uniform_2_f32(u.lum[stage].as_ref(), m[4], m[5]);
                }
            }
        }
    }

    /// Delete the textures no draw has sampled for a while, once there
    /// are many: a program's freed textures stay here until then.
    ///
    /// # Safety
    ///
    /// The context is current.
    unsafe fn prune(&mut self) {
        const MANY: usize = 4096;
        const BATCHES: u64 = 1000;
        if self.textures.len() <= MANY {
            return;
        }
        let (gl, batch) = (&*self.gl, self.batch);
        // SAFETY: the textures are this context's.
        self.textures.retain(
            |_, t| t.used + BATCHES >= batch,
            |t| unsafe { delete_texels(gl, &t) },
        );
    }
}

impl Host for ToadForceGl {
    fn name(&self) -> &str {
        "OpenGL"
    }

    fn declines(&self, state: &DrawState) -> Option<Decline> {
        use Format::*;
        if self.broken {
            return Some(Decline::HostBroken);
        }
        if state.serial {
            return Some(Decline::Serial);
        }
        if !matches!(state.target.colour.format, R5G6B5 | X8R8G8B8 | A8R8G8B8) {
            return Some(Decline::TargetFormat);
        }
        for step in &state.steps {
            match *step {
                Step::Sample {
                    stage,
                    cube,
                    keyed,
                    bumped,
                    ..
                } => {
                    let Some(tex) = &state.tex[stage as usize] else {
                        return Some(Decline::NoTexture);
                    };
                    let filters = self.filters();
                    let native = shader::native(tex, filters);
                    // The bump offsets move a cube map's coordinates on
                    // the face they picked, which the host's cube
                    // sampler has no way to say.
                    if cube && bumped.is_some() {
                        return Some(Decline::BumpedCube);
                    }
                    // A block format's pixels have no value to compare
                    // with the key. `DEFINE_TEXTURE` refuses such a
                    // texture; this keeps the shader from a key texture
                    // the host doesn't make.
                    if keyed && !texture::has_key(tex.texture.format) {
                        return Some(Decline::KeyOnBlock);
                    }
                    // A texture whose texels the shader reads on one
                    // stage and the host's filter samples on another
                    // has one set of the host's parameters for both.
                    let mixed = state.tex.iter().flatten().any(|other| {
                        other.texture == tex.texture && shader::native(other, filters) != native
                    });
                    if mixed {
                        return Some(Decline::SampledBothWays);
                    }
                    // What follows is where the host's own filter goes
                    // another way than the card; the shader's reads of
                    // the texels (`shader::SAMPLING`) go the card's.
                    if !native {
                        continue;
                    }
                    // OpenGL ES samples a cube map across the edges of its
                    // faces whatever the address modes are, so no sample
                    // gets the border colour (3.8.9.1 in version 3.0.6 of
                    // its specification), with the border's extension too.
                    if cube && self.caps.es && shader::bordered(tex) {
                        return Some(Decline::CubeBorder);
                    }
                    // With `MAXMIPLEVEL` the software renderer still
                    // magnifies by the pixel's size in texels of level
                    // 0; the host goes by the level it limits to, and
                    // the two filters would change over elsewhere.
                    let first = tex.first_level.min(tex.texture.levels.saturating_sub(1));
                    if first > 0 && tex.mag != tex.min {
                        return Some(Decline::FirstLevelTwoFilters);
                    }
                    let mipped = tex.mip != Mip::None && tex.texture.levels > 1;
                    // OpenGL magnifies up to a level of detail of 0.5
                    // where the magnification filter is linear and the
                    // minification filter takes a level's nearest texel
                    // ("c" in its rules for magnification); the card
                    // minifies from 0 on.
                    if mipped && tex.mag == Filter::Linear && tex.min == Filter::Point {
                        return Some(Decline::LinearMagPointMin);
                    }
                    // The key is looked up in the level a sample reads
                    // first, the lower of the two it blends
                    // (`Sampler::keyed`); the host's lookup of the
                    // nearest level takes the closer one.
                    if keyed && mipped && tex.mip == Mip::Linear {
                        return Some(Decline::KeyLinearMip);
                    }
                    // A stage's sampling states are set on the host's
                    // texture, which another stage sampling the same
                    // texture with other states would change for both.
                    let now = Sampling::of(tex);
                    let shared =
                        state.tex.iter().flatten().any(|other| {
                            other.texture == tex.texture && Sampling::of(other) != now
                        });
                    if shared {
                        return Some(Decline::TwoSamplings);
                    }
                }
                // `SRCALPHASAT` for the destination is OpenGL 3.3's.
                Step::Write {
                    blend: Some(Blend { dst: 11, .. }),
                    ..
                } => return Some(Decline::SrcAlphaSatDestination),
                _ => {}
            }
        }
        // SAFETY: the context is current (see the module comment).
        if unsafe { self.compiled(self.program(state)) } {
            None
        } else {
            Some(Decline::ProgramFailed)
        }
    }

    fn transforms(&self, state: &DrawState) -> bool {
        if self.broken {
            return false;
        }
        // SAFETY: the context is current (see the module comment).
        unsafe { self.compiled_tnl(self.program(state)) }
    }

    fn status(&self) -> serde_json::Value {
        let keys = self.keys.borrow();
        let screen = |made: fn(&Option<Program<Uniforms>>) -> bool| {
            let is = |p: &&Programs| p.screen.as_ref().is_some_and(made);
            keys.list.iter().filter(is).count()
        };
        let tnl = keys
            .list
            .iter()
            .filter(|p| matches!(p.tnl, Some(Some(_))))
            .count();
        serde_json::json!({
            "batches": self.batch,
            "runs": self.runs,
            "surface_uploads": self.uploads,
            "texture_uploads": self.decodes,
            "texture_images": self.images_decoded,
            "programs": screen(Option::is_some),
            "transforming_programs": tnl,
            "program_lookups": keys.lookups,
            "texture_lookups": self.textures.lookups,
            "transformed_runs": self.transformed,
            "failed_programs": screen(Option::is_none),
            "surfaces": self.copies.len(),
            "textures": self.textures.len(),
            "texture_converts": self.converts,
            "clears": self.clears,
            "blits": self.blits,
            "writes": self.writes,
            "presents": self.presents,
            "overlay_rows": self.overlay_rows,
            "framebuffers_made": self.framebuffers_made,
            "compile_ms": self.compile_time.get().as_millis() as u64,
            "flushes": self.flushes,
            "framebuffers": self.framebuffers.len(),
            "packed_565": self.packed,
            "target_changes": self.target_changes,
            "reads": self.reads,
            "gles": self.es_status(),
            "scaling": self.scaling_status(),
        })
    }

    fn draw(&mut self, batch: &Batch, memory: &[u8], pages: &Pages) -> Vec<Surface> {
        self.batch += 1;
        self.runs += batch.runs.len() as u64;
        let colour = batch.target.colour;
        let depth = batch.target.depth_surface();
        let surfaces: Vec<Surface> = std::iter::once(colour).chain(depth).collect();
        // SAFETY: the context is current (see the module comment), and
        // every object used is this host's.
        unsafe {
            self.enter();
            self.drop_copies(&surfaces);
            let mut scale = self.draw_scale(&colour, depth.as_ref());
            let target = self.copy(&colour, memory, pages, false, scale);
            let mut target = self.copies[target].texture;
            let mut depth = depth.map(|d| {
                let at = self.copy(&d, memory, pages, false, scale);
                (self.copies[at].texture, d.format)
            });
            if self.scaling.wanted > 1 {
                let surface = batch.target.depth_surface();
                scale = self.level(&colour, surface.as_ref(), scale);
                let texture = |s: &Surface| {
                    let mut copies = self.copies.iter();
                    copies.find(|c| gpu::within(s, &c.surface)).map(|c| c.texture)
                };
                target = texture(&colour).unwrap_or(target);
                depth = surface.and_then(|s| Some((texture(&s)?, s.format)));
            }
            // The copies drawn into, which may be of larger surfaces.
            let mut drawn = Vec::with_capacity(2);
            for at in 0..self.copies.len() {
                let texture = self.copies[at].texture;
                if texture == target || depth.is_some_and(|(depth, _)| depth == texture) {
                    self.change(at);
                    drawn.push(self.copies[at].surface);
                }
            }
            self.drop_textures(&drawn);
            // The textures first: one filled from a copy is drawn.
            // The slot of each texture of each run, in this order.
            let mut slots = std::mem::take(&mut self.slots);
            slots.clear();
            for run in batch.runs {
                for tex in run.state.tex.iter().flatten() {
                    slots.push(self.texels(&tex.texture, memory, pages));
                }
            }
            // The textures were picked where the draws before this one
            // sampled. From here on the picks go by this one's.
            if scale > 1
                && let Some(run) = batch.runs.last()
            {
                self.scaling.half_centre = run.state.shape.half_centre;
            }
            let mut stood = None;
            if !self.caps.mixed
                && let Some(own) = depth
            {
                stood = self.stand_in(target, own, (colour.width * scale, colour.height * scale));
                depth = Some((stood.as_ref().map_or(own.0, |s| s.by), own.1));
            }
            if !self.attach(target, depth) {
                self.slots = slots;
                self.leave();
                return drawn;
            }
            let gl = Rc::clone(&self.gl);
            let host = scale as i32;
            gl.viewport(0, 0, colour.width as i32 * host, colour.height as i32 * host);
            // Every run's vertices in one buffer.
            let mut bytes = std::mem::take(&mut self.vertex_bytes);
            bytes.clear();
            // The triangles that one program draws, in the runs' order.
            let mut pieces = Vec::with_capacity(batch.runs.len());
            let mut first = 0;
            for (number, run) in batch.runs.iter().enumerate() {
                // Whether the shader leaves out a depth outside 0 to 1
                // (`shader::set_key`): only a vertex outside it makes one.
                // A pixel's depth goes linearly between those of the
                // vertices, which the host clamps to the range.
                let ranged = run
                    .state
                    .steps
                    .iter()
                    .any(|step| matches!(step, Step::Depth { ranged: true, .. }));
                let mut piece = |triangles: Triangles, edge| {
                    let from = &batch.vertices[triangles.vertices];
                    let size = [colour.width, colour.height];
                    let count = vertices(&run.state.shape, scale, size, from, &mut bytes);
                    let outside =
                        ranged && from.iter().any(|v| v.place[2] < 0.0 || v.place[2] > 1.0);
                    pieces.push(Piece {
                        run: number,
                        first: first as i32,
                        count: count as i32,
                        indices: triangles.indices,
                        outside,
                        edge,
                    });
                    first += count;
                };
                let whole = Triangles {
                    vertices: run.vertices.clone(),
                    indices: run.geometry.as_ref().map_or(0..0, |g| g.indices.clone()),
                };
                // A host without `Caps::clamp` has the shader do it for
                // the triangles with pixels it would clamp or cut.
                match self.caps.clamp {
                    true => piece(whole, false),
                    false => self.at_the_edge(run, batch, whole, piece),
                }
            }
            gl.bind_vertex_array(Some(self.array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes, glow::STREAM_DRAW);
            self.vertex_bytes = bytes;
            if !batch.words.is_empty() {
                gl.bind_vertex_array(Some(self.tnl_array));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.tnl_buffer));
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, words(batch.words), glow::STREAM_DRAW);
                gl.buffer_data_u8_slice(
                    glow::ELEMENT_ARRAY_BUFFER,
                    words(batch.indices),
                    glow::STREAM_DRAW,
                );
                gl.bind_vertex_array(Some(self.array));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
            }
            let mut rest = &slots[..];
            let mut left = &pieces[..];
            for (number, run) in batch.runs.iter().enumerate() {
                let mine = left.iter().take_while(|p| p.run == number).count();
                let (pieces, later) = left.split_at(mine);
                left = later;
                let state = &*run.state;
                let textures = state.tex.iter().flatten().count();
                let (mine, others) = rest.split_at(textures);
                rest = others;
                let geometry = run.geometry.as_ref().filter(|g| !g.indices.is_empty());
                let none = pieces.iter().all(|piece| piece.count == 0);
                if (none && geometry.is_none()) || !self.fixed(state, scale) {
                    continue;
                }
                let ordinary = self.program(state);
                // The same for the one whose dither has a cell for each
                // block of a scaled target.
                let dithered =
                    scale > 1 && state.steps.iter().any(|s| matches!(s, Step::Dither));
                // The same for every key of the state.
                let native = self.keys.borrow().list[ordinary].key.native;
                let sampled = state.tex.iter().enumerate();
                let sampled = sampled.filter_map(|(stage, tex)| Some((stage, tex.as_ref()?)));
                for ((stage, tex), &slot) in sampled.zip(mine) {
                    self.bind(stage, slot, tex, native.has(stage));
                }
                self.transformed += geometry.is_some() as u64;
                for piece in pieces {
                    // `declines` compiled the program without the range's
                    // `discard`. The one with it is compiled when a run
                    // first needs it; were it to fail, the run is drawn
                    // without, with its pixels outside the range.
                    let mut number = ordinary;
                    if piece.outside || dithered || piece.edge {
                        let filters = self.filters();
                        let special = shader::Special {
                            outside: piece.outside,
                            edge: piece.edge,
                            cell: if dithered { scale } else { 1 },
                        };
                        // `compiled` borrows the keys too.
                        let mut keys = self.keys.borrow_mut();
                        let special = keys.find(state, filters, special);
                        drop(keys);
                        let made = match geometry {
                            Some(_) => self.compiled_tnl(special),
                            None => self.compiled(special),
                        };
                        if made {
                            number = special;
                        }
                    }
                    let made = match geometry {
                        Some(_) => self.compiled_tnl(number),
                        None => self.compiled(number),
                    };
                    if !made {
                        continue;
                    }
                    let keys = self.keys.borrow();
                    let programs = &keys.list[number];
                    let program = match geometry {
                        Some(_) => &programs.tnl,
                        None => &programs.screen,
                    };
                    let Some(Some(program)) = program else {
                        continue;
                    };
                    gl.use_program(Some(program.program));
                    // A write without a blend into a 5-6-5 target.
                    let plain = state
                        .steps
                        .iter()
                        .any(|step| matches!(step, Step::Write { blend: None, .. }));
                    let pack = plain && colour.format == Format::R5G6B5;
                    let (uniforms, shape) = (&program.uniforms, &state.shape);
                    Self::uniforms(&gl, uniforms, state, pack);
                    match geometry {
                        Some(geometry) => {
                            let indices = piece.indices.clone();
                            self.draw_geometry(uniforms, shape, scale, geometry, indices);
                        }
                        None => gl.draw_arrays(glow::TRIANGLES, piece.first, piece.count),
                    }
                }
            }
            if let Some(stood) = &stood {
                self.put_back(stood);
            }
            self.slots = slots;
            self.prune();
            self.leave();
            drawn
        }
    }

    fn clear(&mut self, clear: &Clear, memory: &[u8], pages: &Pages) -> Option<Surface> {
        let surface = clear.surface;
        if self.broken {
            return None;
        }
        // A copy that is what card memory holds, or newer. A clear of
        // every bit of every pixel of the copy needs neither.
        let found = self
            .copies
            .iter_mut()
            .find(|c| gpu::within(&surface, &c.surface));
        let (whole, current) = match found {
            Some(c) => (
                (c.surface.width, c.surface.height) == (surface.width, surface.height),
                c.ahead || !pages.changed(gpu::range(&c.surface), &mut c.stamp),
            ),
            None => (true, false),
        };
        let fresh = whole && clear.whole() && clear.rects.contains(&all_of(&surface));
        if !current && !fresh {
            return None;
        }
        let depth_format = surface.format.in_mask(super::caps::DEPTH_FORMATS);
        let d16 = surface.format == Format::D16;
        // The depth a clear writes, and whether it is one the host's
        // clear writes exactly: its conversion of the nearest and the
        // farthest depth is certain, and of the others it isn't.
        let (depth, most) = if d16 {
            (clear.value, 0xFFFF)
        } else {
            (clear.value >> 8, 0xFF_FFFF)
        };
        let writes_depth = depth_format && (d16 || clear.mask & 0xFFFF_FF00 != 0);
        // The unused byte of a `D24X8` pixel is the host's stencil, which
        // is cleared with the depth: a GPU that draws in tiles would load
        // the buffer to keep it.
        let unused = surface.format == Format::D24X8 && writes_depth;
        let writes_stencil = depth_format && !d16 && (unused || clear.mask & 0xFF != 0);
        let exact = !writes_depth || depth == 0 || depth == most;
        if depth_format && !exact && !clear.whole() {
            return None;
        }
        let colour = self.colour(surface.format);
        self.clears += 1;
        // SAFETY: the context is current (see the module comment), and
        // every object used is this host's.
        unsafe {
            self.enter();
            self.drop_copies(&[surface]);
            let scale = self.scale_of(&surface);
            let at = self.copy(&surface, memory, pages, fresh, scale);
            self.change(at);
            let Copy { texture, scale, .. } = self.copies[at];
            let written = self.copies[at].surface;
            self.drop_textures(&[written]);
            let gl = Rc::clone(&self.gl);
            if depth_format && !exact {
                // Every bit of the pixels, as the pixels themselves.
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                for rect in clear.rects {
                    let bytes = &clear.value.to_le_bytes()[..surface.format.bytes() as usize];
                    let pixels =
                        bytes.repeat((rect.width * rect.height * scale * scale) as usize);
                    let [x, y, w, h] =
                        [rect.left, rect.top, rect.width, rect.height].map(|v| v * scale);
                    self.write_part(texture, surface.format, (x, y, w, h), &pixels);
                }
                self.leave();
                return Some(written);
            }
            // The target's other buffer too, if its copy has the same
            // size, so that the clear is in the pass of the draws.
            let beside = clear.beside.and_then(|b| {
                let (size, scale) = (self.copies[at].surface, scale);
                let same = |c: &&Copy| {
                    (c.surface.width, c.surface.height) == (size.width, size.height)
                        && c.scale == scale
                        && gpu::within(&b, &c.surface)
                };
                let texture = self.copies.iter().find(same)?.texture;
                Some((texture, b.format))
            });
            let bits = if depth_format {
                match beside {
                    Some((colour, _)) => {
                        if !self.attach(colour, Some((texture, surface.format))) {
                            self.leave();
                            return None;
                        }
                    }
                    None => self.attach_depth(texture, surface.format),
                }
                gl.depth_mask(true);
                gl.stencil_mask(0xFF);
                if self.caps.es {
                    gl.clear_depth_f32(if depth == 0 { 0.0 } else { 1.0 });
                } else {
                    gl.clear_depth_f64(if depth == 0 { 0.0 } else { 1.0 });
                }
                gl.clear_stencil((clear.value & 0xFF) as i32);
                let depth = if writes_depth {
                    glow::DEPTH_BUFFER_BIT
                } else {
                    0
                };
                let stencil = if writes_stencil {
                    glow::STENCIL_BUFFER_BIT
                } else {
                    0
                };
                depth | stencil
            } else {
                if !self.attach(texture, beside) {
                    self.leave();
                    return None;
                }
                // The pixel value's fields, each of its own range.
                let v = clear.value;
                let rgba = match colour {
                    Colour::Packed => [
                        (v >> 11 & 31) as f32 / 31.0,
                        (v >> 5 & 63) as f32 / 63.0,
                        (v & 31) as f32 / 31.0,
                        1.0,
                    ],
                    Colour::Wide => {
                        let c = texel::decode(Format::R5G6B5, v);
                        [texel::R, texel::G, texel::B, texel::A].map(|ch| c[ch] as f32 / 255.0)
                    }
                    Colour::Argb | Colour::Xrgb => {
                        [v >> 16, v >> 8, v, v >> 24].map(|c| (c & 0xFF) as f32 / 255.0)
                    }
                };
                gl.color_mask(true, true, true, colour != Colour::Wide);
                gl.clear_color(rgba[0], rgba[1], rgba[2], rgba[3]);
                glow::COLOR_BUFFER_BIT
            };
            gl.enable(glow::SCISSOR_TEST);
            for rect in clear.rects {
                let [x, y, w, h] = [rect.left, rect.top, rect.width, rect.height]
                    .map(|v| (v * scale) as i32);
                gl.scissor(x, y, w, h);
                gl.clear(bits);
            }
            self.leave();
            Some(written)
        }
    }

    fn fill(
        &mut self,
        dst: &Surface,
        rect: &Rect,
        value: u32,
        memory: &[u8],
        pages: &Pages,
    ) -> Option<Surface> {
        // The copy that is ahead, as `Gpu::fill` found one: another
        // copy of the bytes under another format is older, and the
        // clear drops it.
        let copy = self
            .copies
            .iter()
            .find(|c| c.ahead && gpu::fills(dst, &c.surface))?;
        // The copy's pixels are kept by its own format, and every bit
        // of a pixel is written: a depth buffer's as `clear` writes
        // one, its depth and its stencil or unused bits.
        let clear = Clear {
            surface: copy.surface,
            rects: std::slice::from_ref(rect),
            value,
            mask: 0xFFFF_FFFF,
            beside: None,
        };
        self.clear(&clear, memory, pages)
    }

    fn blt(
        &mut self,
        dst: &Surface,
        dst_rect: &Rect,
        src: &Surface,
        src_rect: &Rect,
        key: Option<u32>,
        memory: &[u8],
        pages: &Pages,
    ) -> Option<Surface> {
        let size = (src_rect.width, src_rect.height);
        if self.broken
            || size != (dst_rect.width, dst_rect.height)
            || dst.format.bytes() != src.format.bytes()
        {
            return None;
        }
        // The copies of the bytes the two name, whatever format the
        // command names them with: a `BLT` copies bits, and a copy's
        // format says what the bits are.
        let alias = |s: &Surface| alias_of(&self.copies, s);
        // The source on the host, when it is newer there than in card
        // memory. One that isn't is copied from card memory.
        let ahead = alias(src).filter(|c| c.ahead);
        let to = alias(dst);
        if ahead.is_none() && !to.is_some_and(|c| c.ahead) {
            return None;
        }
        // The two as the host keeps them: the bits go between textures
        // of one kind, and to a destination with no copy as the
        // source's kind.
        let kept = |c: &Copy| c.surface.format;
        let format = to.map(kept).or(ahead.map(kept)).unwrap_or(dst.format);
        let depth = format.in_mask(super::caps::DEPTH_FORMATS);
        let colour = matches!(format, Format::R5G6B5 | Format::X8R8G8B8 | Format::A8R8G8B8);
        let kind = |f: Format| self.formats(f).0;
        if !(colour || depth) || ahead.is_some_and(|c| kind(kept(c)) != kind(format)) {
            return None;
        }
        let from = ahead.map(|c| c.texture);
        let ahead_scale = ahead.map_or(1, |c| c.scale);
        let (dst, src) = (&Surface { format, ..*dst }, &Surface { format, ..*src });
        // Through a colour key the host writes the runs of pixels the
        // key lets through, from card memory, which has to hold the
        // source: the key's test is of card memory's bits.
        let runs = match key {
            Some(_) if from.is_some() || depth => return None,
            Some(key) => Some(keyed_runs(src, src_rect, key, memory)?),
            None => None,
        };
        // A source over other bytes of the destination's, which the
        // host drops below as it writes the destination. A depth
        // buffer in card memory is copied from a copy the host makes
        // of it, so it counts as one the host has.
        let shared = !gpu::related(src, dst) && overlap(gpu::range(src), gpu::range(dst));
        let hosted = from.is_some() || depth;
        if hosted && shared {
            return None;
        }
        // Views of one another are one texture once the destination
        // has its copy (`copy`), and the host's copy between two
        // framebuffers has no result where the rectangles share pixels
        // of one texture.
        let one = gpu::related(src, dst) || (from.is_some() && from == to.map(|c| c.texture));
        let apart = src_rect.left + size.0 <= dst_rect.left
            || dst_rect.left + size.0 <= src_rect.left
            || src_rect.top + size.1 <= dst_rect.top
            || dst_rect.top + size.1 <= src_rect.top;
        if hosted && one && !apart {
            return None;
        }
        let fresh = runs.is_none() && *dst_rect == all_of(dst);
        self.blits += 1;
        // SAFETY: the context is current (see the module comment), and
        // every object used is this host's.
        unsafe {
            self.enter();
            self.drop_copies(&[*dst]);
            // A scaled source's detail goes along, as in a scene kept to
            // be put back every frame.
            let scale = self.scale_of(dst).max(ahead_scale);
            let at = self.copy(dst, memory, pages, fresh, scale);
            self.change(at);
            let Copy {
                surface,
                texture,
                scale,
                ..
            } = self.copies[at];
            self.drop_textures(&[surface]);
            // A depth buffer in card memory gets a copy of its own,
            // filled now if card memory changed since the last: a game
            // that keeps a scene's depth to put back every frame has
            // it copied on the GPU from then on. That copy is the
            // source, whatever other copy the bytes have. Otherwise the
            // source's copy is looked up now: a copy of a view of the
            // destination gave way to the destination's, with its
            // pixels. The destination's copy stays as it was: the
            // source's isn't a view of it.
            let from = if depth && from.is_none() && !one {
                let own = self.scale_of(src);
                let at = self.copy(src, memory, pages, false, own);
                Some((self.copies[at].texture, self.copies[at].scale))
            } else if from.is_some() || depth {
                alias_of(&self.copies, src).map(|c| (c.texture, c.scale))
            } else {
                None
            };
            let place = (dst_rect.left, dst_rect.top);
            match from {
                Some(from) => {
                    let source = (src_rect.left, src_rect.top);
                    let read = Surface {
                        format: surface.format,
                        ..*src
                    };
                    self.transfer(read, from, (texture, scale), source, place, size);
                }
                None => {
                    let named = Surface {
                        format: surface.format,
                        ..*src
                    };
                    let pixels = self.texture_rows(&named, src_rect, memory);
                    // The whole rectangle, or each run of pixels the key
                    // lets through: its left, top, width and height in
                    // the rectangle, and its rows, which follow each
                    // other in `pixels`.
                    let parts: Vec<(u32, u32, u32, u32)> = match &runs {
                        None => vec![(0, 0, size.0, size.1)],
                        Some(runs) => runs.iter().map(|&(l, t, len)| (l, t, len, 1)).collect(),
                    };
                    self.put(surface.format, (texture, scale), place, size, &parts, &pixels);
                }
            }
            self.leave();
            Some(surface)
        }
    }

    fn write(&mut self, surface: &Surface, rects: &[Rect], memory: &[u8]) -> bool {
        let found = self
            .copies
            .iter()
            .position(|c| c.ahead && gpu::within(surface, &c.surface));
        let Some(at) = found.filter(|_| !self.broken) else {
            return false;
        };
        let Copy {
            surface,
            texture,
            scale,
            ..
        } = self.copies[at];
        self.writes += 1;
        if scale > 1 {
            // SAFETY: the context is current (see the module comment).
            unsafe {
                self.enter();
                for rect in rects {
                    self.put_changed(at, rect, memory, u64::MAX);
                }
                self.leave();
            }
            let held = std::mem::take(&mut self.copies[at].held);
            self.change(at);
            self.copies[at].held = held;
            return true;
        }
        // SAFETY: the context is current (see the module comment), and
        // the texture is this host's.
        unsafe {
            self.enter();
            self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for rect in rects {
                let pixels = self.texture_rows(&surface, rect, memory);
                let part = (rect.left, rect.top, rect.width, rect.height);
                self.write_part(texture, surface.format, part, &pixels);
            }
            self.leave();
        }
        // The textures made from these bytes are stale by the card's
        // pages, which counted the processor's writes. One that is the
        // surface is filled from the copy again.
        self.change(at);
        true
    }

    fn screen(&mut self, size: Option<(u32, u32)>) {
        self.set_screen(size);
    }

    fn shows(&mut self, surface: &Surface, memory: &[u8], pages: &Pages) -> bool {
        let found = self
            .copies
            .iter()
            .position(|c| gpu::within(surface, &c.surface));
        let Some(at) = found.filter(|_| !surface.format.in_mask(super::caps::DEPTH_FORMATS)) else {
            return false;
        };
        let c = &mut self.copies[at];
        if c.ahead || !pages.changed(gpu::range(&c.surface), &mut c.stamp) {
            return true;
        }
        // The scaled scene with what was written over it since.
        c.scale > 1 && !self.broken && self.refresh(at, memory, pages)
    }

    fn read_back(&mut self, surface: &Surface, memory: &mut [u8], pages: Option<&Pages>) -> bool {
        let found = self
            .copies
            .iter()
            .position(|c| gpu::within(surface, &c.surface));
        let Some(at) = found else {
            return false;
        };
        let copy = &mut self.copies[at];
        if let Some(pages) = pages
            && (copy.surface.width, copy.surface.height) == (surface.width, surface.height)
        {
            // Card memory has every pixel of the copy from now on.
            copy.ahead = false;
            copy.stamp = pages.stamp(gpu::range(&copy.surface));
        }
        let (texture, scale) = (copy.texture, copy.scale);
        if !self.read_rows(texture, scale, surface, (0, surface.height)) {
            return false;
        }
        self.hold_read(at, surface, (0, surface.height));
        put_rows(surface, 0, &self.read_bytes, memory);
        true
    }

    fn read_back_rows(&mut self, surface: &Surface, rows: (u32, u32), memory: &mut [u8]) -> bool {
        let found = self
            .copies
            .iter()
            .position(|c| gpu::within(surface, &c.surface));
        let Some(at) = found else {
            return false;
        };
        let Copy { texture, scale, .. } = self.copies[at];
        let rows = (rows.0, rows.1.min(surface.height));
        if rows.0 >= rows.1 {
            return true;
        }
        if !self.read_rows(texture, scale, surface, rows) {
            return false;
        }
        self.hold_read(at, surface, rows);
        put_rows(surface, rows.0, &self.read_bytes, memory);
        true
    }

    fn submit(&mut self) {
        if self.queued.replace(false) {
            self.flushes += 1;
            // SAFETY: the context is current (see the module comment).
            unsafe { self.gl.flush() };
        }
    }

    fn forget(&mut self) {
        let gl = &*self.gl;
        // SAFETY: the context is current (see the module comment), and
        // the textures are this host's.
        unsafe {
            if let Some((buffer, picture, staging, _)) = self.picture.take() {
                gl.delete_framebuffer(buffer);
                gl.delete_texture(picture);
                gl.delete_texture(staging);
            }
            for (_, buffer) in self.framebuffers.drain() {
                gl.delete_framebuffer(buffer);
            }
            for copy in self.copies.drain(..) {
                gl.delete_texture(copy.texture);
            }
            self.textures
                .retain(|_, _| false, |t| delete_texels(gl, &t));
        }
    }
}

impl Drop for ToadForceGl {
    fn drop(&mut self) {
        self.forget();
        // SAFETY: the context is current (see the module comment).
        unsafe {
            self.delete_scaling();
            self.es.delete(&self.gl);
        }
        let gl = &*self.gl;
        // SAFETY: the context is current (see the module comment), and
        // the objects are this host's.
        unsafe {
            for programs in self.keys.get_mut().list.drain(..) {
                let made = [programs.screen, programs.tnl];
                for program in made.into_iter().flatten().flatten() {
                    gl.delete_program(program.program);
                }
            }
            gl.delete_program(self.convert.program);
            for buffer in [
                self.target,
                self.depth_only,
                self.from_colour,
                self.from_depth,
            ] {
                gl.delete_framebuffer(buffer);
            }
            gl.delete_vertex_array(self.plain);
            gl.delete_vertex_array(self.array);
            gl.delete_buffer(self.buffer);
            gl.delete_vertex_array(self.tnl_array);
            gl.delete_buffer(self.tnl_buffer);
            gl.delete_buffer(self.tnl_indices);
        }
    }
}
