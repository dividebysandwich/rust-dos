//! The lowering: level 1's state as the short list of steps a fragment
//! goes through ("One pipeline description, two back ends" in
//! `docs/toadforce.md`).
//!
//! What a stage means is decided here, once: which stages run, what a
//! stage without a texture does, where the depth test goes. The steps
//! hold no numbers of a draw (factors, references, fog distances),
//! which are in `Values`, so two draws that differ in those have equal
//! steps. The software renderer runs the steps over the pixels of a
//! row (`span.rs`); the OpenGL renderer prints them as a shader
//! (`gl/shader.rs`).

use super::combine::Op;
use super::sample::{Address, Filter, Mip, Tex};
use super::texel::{self, Rgba};
use crate::toadforce::caps;
use crate::toadforce::format::Format;
use crate::toadforce::level1::states::*;
use crate::toadforce::level1::{Level1, Target, Texture, Viewport};
use crate::toadforce::regs::Error;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Where a step reads or writes a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Reg {
    Current,
    Temp,
    Diffuse,
    Specular,
    /// `TEXTUREFACTOR`.
    Factor,
    /// The sample of the stage being run.
    Texture,
}

pub const REGS: usize = 6;

/// An argument of a stage operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Arg {
    pub reg: Reg,
    pub complement: bool,
    pub replicate: bool,
}

impl Arg {
    pub const CURRENT: Arg = Arg::plain(Reg::Current);

    pub const fn plain(reg: Reg) -> Self {
        Arg {
            reg,
            complement: false,
            replicate: false,
        }
    }

    /// From a `COLORARG` or `ALPHAARG` value.
    fn from_state(value: u32) -> Self {
        Arg {
            reg: match value & 0xF {
                ARG_DIFFUSE => Reg::Diffuse,
                ARG_TEXTURE => Reg::Texture,
                ARG_TFACTOR => Reg::Factor,
                ARG_SPECULAR => Reg::Specular,
                ARG_TEMP => Reg::Temp,
                _ => Reg::Current,
            },
            complement: value & ARG_COMPLEMENT != 0,
            replicate: value & ARG_ALPHA_REPLICATE != 0,
        }
    }
}

/// A stencil test and what it does to the stencil value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Stencil {
    pub func: u32,
    pub fail: u32,
    pub zfail: u32,
    pub pass: u32,
}

/// Where table fog's distance comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fog {
    /// The factor is the specular colour's alpha.
    Vertex,
    /// `mode` is `FOGTABLEMODE`'s (1 exponential, 2 its square, 3
    /// linear), by depth or by w.
    Table { mode: u32, by_w: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Blend {
    pub src: u32,
    pub dst: u32,
    pub op: u32,
}

/// One thing done to the fragments of a row, in the order of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    /// The depth and stencil tests, and their writes. With `ranged`,
    /// which is the depth test being on (`ZENABLE` and a depth
    /// buffer), a fragment whose depth is outside 0 to 1 is dropped
    /// before either test; without, such a depth counts as the end of
    /// the range it is past.
    Depth {
        func: u32,
        write: bool,
        stencil: Option<Stencil>,
        ranged: bool,
    },
    /// The vertices' colours into `Diffuse` and `Specular`, and
    /// `Diffuse` into `Current`.
    Colours {
        specular: bool,
    },
    /// The stage's texture at coordinate set slot `slot` into
    /// `Texture`.
    Sample {
        stage: u8,
        slot: u8,
        /// The coordinate the others are divided by.
        projected: Option<u8>,
        cube: bool,
        /// Drop the fragment when its texel is the colour key.
        keyed: bool,
        /// Move the coordinates by the last `Bump`'s offsets, and with
        /// true scale the sample by its luminance.
        bumped: Option<bool>,
    },
    /// The offsets of `BUMPENVMAP` from `Texture`, for the next
    /// `Sample`.
    Bump {
        stage: u8,
        luminance: bool,
    },
    /// A stage operation, on the colour channels, the alpha channel or
    /// both.
    Combine {
        op: Op,
        args: [Arg; 3],
        /// The argument whose alpha the operation blends by or adds.
        by: Option<Arg>,
        colour: bool,
        alpha: bool,
        scale: u8,
        to: Reg,
    },
    SpecularAdd,
    Fog(Fog),
    /// Drop the fragments whose alpha fails `func` against the
    /// reference.
    AlphaTest {
        func: u32,
    },
    /// Dither `Current` for a 5-6-5 target.
    Dither,
    /// `Current` into the target, blended with what is there.
    Write {
        blend: Option<Blend>,
        mask: u8,
    },
}

/// How much nearer a depth bias brings a triangle: a part of the depth
/// buffer's range, and a count of the triangle's slopes. Below 0 it is
/// farther away.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Bias {
    pub range: f64,
    pub slopes: f32,
}

impl Bias {
    /// The bias of `ZBIAS`, `SLOPESCALEDEPTHBIAS` and `DEPTHBIAS` in a
    /// buffer of `depth`. A step of the first is one of the buffer's and,
    /// for a draw of marks (`is_mark`), a quarter of the slope
    /// (`slope_share`). The others count away from the eye.
    pub fn new(
        z_bias: u32,
        slopes: f32,
        range: f32,
        depth: Option<Format>,
        mark: bool,
    ) -> Bias {
        Bias {
            range: z_bias as f64 / depth_steps(depth) - range as f64,
            slopes: slope_share(z_bias as f32, mark) - slopes,
        }
    }

    pub fn none(&self) -> bool {
        self.range == 0.0 && self.slopes == 0.0
    }
}

/// How many times a triangle's slope `z_bias` steps of `ZBIAS` bring it
/// nearer: a quarter for each in a draw of marks (`is_mark`), and none in
/// another one.
pub fn slope_share(z_bias: f32, mark: bool) -> f32 {
    match mark {
        true => z_bias / 4.0,
        false => 0.0,
    }
}

/// Whether a draw that `writes` depth or not, with the depth test `func`,
/// is one of marks on a surface, which need a part of their slope to be
/// seen whole.
///
/// They leave the depth as it is. A draw that writes it is a surface of its
/// own. Project IGI gives its buildings a bias, whose side faces, seen
/// nearly edge-on, have slopes of thousands of steps: that part brought
/// them through the walls in front of them. A draw where the depths are
/// equal is a second pass over such a surface, whose depths it has to meet.
/// This is the card's own choice: the driver that was measured takes the
/// slope for all of them (`fixtures/probe-d3d7-zbias`).
pub fn is_mark(writes: bool, func: u32) -> bool {
    !writes && func != FUNC_EQUAL
}

/// `ZFUNC`'s number for a test that equal depths alone pass.
const FUNC_EQUAL: u32 = 3;

/// How many steps the range of a depth buffer of `format` has.
pub fn depth_steps(format: Option<Format>) -> f64 {
    match format {
        Some(Format::D16) => 65535.0,
        _ => 16777215.0,
    }
}

/// The numbers of a draw that the steps use.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Values {
    pub factor: Rgba,
    pub alpha_ref: u32,
    pub fog_colour: Rgba,
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_density: f32,
    pub bias: Bias,
    pub stencil_ref: u32,
    pub stencil_mask: u32,
    pub stencil_write: u32,
    /// For each stage, the bump matrix (00, 01, 10, 11) and the
    /// luminance scale and offset.
    pub bump: [[f32; 6]; STAGES],
}

/// How primitives become pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// Pixel centres at half coordinates.
    pub half_centre: bool,
    /// `CULLMODE`: 1 none, 2 clockwise, 3 counterclockwise.
    pub cull: u32,
    /// `FILLMODE`: 1 points, 2 lines, 3 filled.
    pub fill: u32,
    pub flat: bool,
    /// The last vertex of a primitive gives its flat colour.
    pub flat_last: bool,
    pub last_pixel: bool,
    pub point_size: f32,
    pub point_min: f32,
    pub point_max: f32,
    pub point_sprite: bool,
}

/// What a slot's coordinates are: where they come from, and the
/// texture matrix they go through. Two stages with the same share a
/// slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Coord {
    /// The vertex's coordinate set.
    pub set: u8,
    /// `TEXCOORDINDEX`'s upper half: 0 for the set, or what the card
    /// makes the coordinates from.
    pub generate: u8,
    /// How many coordinates the texture matrix gives, 0 for none.
    pub count: u8,
    /// The stage whose texture matrix it is, 0 without one.
    pub stage: u8,
}

/// The largest number of coordinate sets a draw interpolates: one for
/// each texture it samples.
pub const SLOTS: usize = caps::TEXTURES_AT_ONCE as usize;

/// Everything a draw's primitives are drawn with.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawState {
    pub steps: Vec<Step>,
    pub values: Values,
    pub target: Target,
    /// The pixels a draw may write: left, top, right, bottom, the last
    /// two outside.
    pub clip: [i32; 4],
    /// Each stage's texture, where a step samples it.
    pub tex: [Option<Tex>; STAGES],
    /// The coordinate set of each slot in use, which is all a vertex
    /// in screen space gives a slot.
    pub sets: Vec<u8>,
    /// What each slot's coordinates are for a vertex the card
    /// transforms.
    pub coords: Vec<Coord>,
    /// For each slot in use, `WRAP0` to `WRAP7`'s bits for its
    /// coordinate set: bit n has coordinate n go the shorter way round
    /// between a primitive's vertices (`raster::wrap`). 0 for a slot
    /// not in use.
    pub wrap: [u8; SLOTS],
    pub shape: Shape,
    /// Whether `Specular` is read.
    pub specular: bool,
    /// The draw reads card memory it also writes, and so runs on one
    /// thread.
    pub serial: bool,
    pub program: HostProgram,
}

impl DrawState {
    /// What a triangle's pixels have taken from their depths, in steps
    /// of the depth buffer, where the triangle's depth changes by `slope`
    /// of the buffer's range from a pixel to the next
    /// (`setup::Prim::slope`). It needn't be whole: a pixel's depth is
    /// rounded after it (`fixtures/probe-d3d7-zbias`, with 16 bits).
    pub fn bias(&self, slope: f64) -> f64 {
        let Bias { range, slopes } = self.values.bias;
        (range + slopes as f64 * slope) * depth_steps(self.target.depth.map(|d| d.format))
    }
}

/// Which of its programs a host draws a state with, kept beside the
/// state once the host has looked it up. Like `Lowered` it is no part
/// of the state: two states are equal whatever it holds, and a copy,
/// which may be changed, starts without.
///
/// The host's number, which is never 0, is the upper half and the
/// program's the lower. One word holds both, so a reader never has one
/// host's program with another's number.
#[derive(Default)]
pub struct HostProgram(AtomicU64);

impl HostProgram {
    /// What `host` kept. Another host's number means nothing to it: the
    /// window makes a new host with its context, and the states lowered
    /// for the old one stay.
    pub fn get(&self, host: NonZeroU32) -> Option<u32> {
        let kept = self.0.load(Ordering::Relaxed);
        ((kept >> 32) as u32 == host.get()).then_some(kept as u32)
    }

    /// Keep `program` for `host`, in place of what another host kept.
    pub fn set(&self, host: NonZeroU32, program: u32) {
        let kept = (host.get() as u64) << 32 | program as u64;
        self.0.store(kept, Ordering::Relaxed);
    }
}

impl Clone for HostProgram {
    fn clone(&self) -> Self {
        HostProgram::default()
    }
}

impl PartialEq for HostProgram {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for HostProgram {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HostProgram")
    }
}

/// A state's `DrawState`, kept beside the state while it is the
/// state's, and those of the states before it, for when the card comes
/// back to one: a program that draws a triangle or two a call goes back
/// and forth between a few. It is no part of the state: two states are
/// equal with or without it, a copy starts without, and a saved state
/// has none.
#[derive(Default)]
pub struct Lowered {
    now: Option<Arc<DrawState>>,
    /// The kept states, by `Lowered::place`. Empty until the first.
    kept: Vec<Option<Box<KeptState>>>,
    /// A hash of the render and stage states' changes: the same again when
    /// each is back at its value. It only says where to look. A kept state
    /// is taken if all it was lowered from is equal.
    hash: u64,
}

/// A state lowered, and all of `Level1` that `lower` reads.
struct KeptState {
    render: [u32; RENDER_STATES],
    stages: [[u32; STAGE_STATES]; STAGES],
    viewport: Viewport,
    scissor_on: bool,
    scissor: [u32; 4],
    target: Option<Target>,
    textures: [Option<Texture>; STAGES],
    state: Arc<DrawState>,
}

impl KeptState {
    fn new(l: &Level1, state: Arc<DrawState>) -> KeptState {
        KeptState {
            render: l.render,
            stages: l.stages,
            viewport: l.viewport,
            scissor_on: l.scissor_on,
            scissor: l.scissor,
            target: l.target,
            textures: std::array::from_fn(|stage| l.texture(stage).cloned()),
            state,
        }
    }

    /// Hold `l` and its lowered form in place of another state's, copying
    /// the textures only where they differ: a program with more states than
    /// places comes here on most of its draws.
    fn replace(&mut self, l: &Level1, state: Arc<DrawState>) {
        for (stage, texture) in self.textures.iter_mut().enumerate() {
            if texture.as_ref() != l.texture(stage) {
                *texture = l.texture(stage).cloned();
            }
        }
        self.render = l.render;
        self.stages = l.stages;
        self.viewport = l.viewport;
        (self.scissor_on, self.scissor) = (l.scissor_on, l.scissor);
        self.target = l.target;
        self.state = state;
    }

    /// Whether `lower` would read from `l` what it read for this.
    fn is_of(&self, l: &Level1) -> bool {
        let mut textures = self.textures.iter().enumerate();
        textures.all(|(stage, texture)| texture.as_ref() == l.texture(stage))
            && self.render == l.render
            && self.stages == l.stages
            && self.viewport == l.viewport
            && (self.scissor_on, self.scissor) == (l.scissor_on, l.scissor)
            && self.target == l.target
    }
}

/// The places for kept states, a power of two.
const KEPT_STATES: usize = 64;

impl Lowered {
    /// The state changed.
    pub fn forget(&mut self) {
        self.now = None;
    }

    /// A render state (`stage` None) or a stage state is about to go from
    /// `old` to `new`.
    pub fn changing(&mut self, stage: Option<usize>, id: u32, old: u32, new: u32) {
        let place = (stage.map_or(0, |stage| stage as u64 + 1) << 16 | id as u64) << 32;
        let mix = |value: u32| {
            let h = (place | value as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            (h ^ h >> 29).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        };
        self.hash ^= mix(old) ^ mix(new);
    }

    /// The lowered form of `l`, which holds this.
    pub fn of(l: &mut Level1) -> Result<Arc<DrawState>, Error> {
        if let Some(state) = &l.lowered.now {
            return Ok(state.clone());
        }
        let place = Lowered::place(l);
        let kept = l.lowered.kept.get(place).and_then(|kept| kept.as_ref());
        let state = match kept.filter(|kept| kept.is_of(l)) {
            Some(kept) => {
                // Compared as text, in which a NaN equals itself.
                debug_assert_eq!(
                    lower(l).map(|state| format!("{state:?}")),
                    Ok(format!("{:?}", kept.state)),
                    "`lower` reads more than a `KeptState` has"
                );
                kept.state.clone()
            }
            None => {
                let state = Arc::new(lower(l)?);
                let mut kept = std::mem::take(&mut l.lowered.kept);
                kept.resize_with(KEPT_STATES, || None);
                match &mut kept[place] {
                    Some(kept) => kept.replace(l, state.clone()),
                    none => *none = Some(Box::new(KeptState::new(l, state.clone()))),
                }
                l.lowered.kept = kept;
                state
            }
        };
        l.lowered.now = Some(state.clone());
        Ok(state)
    }

    /// Where the state `l` is kept: by its render and stage states, and by
    /// where the first two textures are in card memory.
    fn place(l: &Level1) -> usize {
        let at = |stage, factor: u64| {
            let image = l.texture(stage).and_then(|t| t.images.first());
            image.map_or(0, |image| (image.0 as u64 + 1).wrapping_mul(factor))
        };
        let textures = at(0, 0x9E37_79B9_7F4A_7C15) ^ at(1, 0xC2B2_AE3D_27D4_EB4F);
        // The product's high bits depend on all of an address.
        let mixed = (textures ^ l.lowered.hash).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        (mixed >> (64 - KEPT_STATES.ilog2())) as usize
    }
}

impl Clone for Lowered {
    fn clone(&self) -> Self {
        Lowered::default()
    }
}

impl PartialEq for Lowered {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for Lowered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.now.is_some() {
            "Lowered(kept)"
        } else {
            "Lowered(none)"
        })
    }
}

impl crate::savestate::State for Lowered {
    fn save(&self, _: &mut crate::savestate::Writer) {}

    fn load(&mut self, _: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        *self = Lowered::default();
        Ok(())
    }
}

/// The stage's sampling states around `texture`.
fn tex(l: &Level1, stage: usize) -> Option<Tex> {
    let texture = l.texture(stage)?.clone();
    let filter = |value: u32| {
        if value >= 2 {
            Filter::Linear
        } else {
            Filter::Point
        }
    };
    let min = l.stage(stage, TSS_MINFILTER);
    Some(Tex {
        address: [
            Address::from_state(l.stage(stage, TSS_ADDRESSU)),
            Address::from_state(l.stage(stage, TSS_ADDRESSV)),
        ],
        border: texel::border(texture.format, l.stage(stage, TSS_BORDERCOLOR)),
        mag: filter(l.stage(stage, TSS_MAGFILTER)),
        min: filter(min),
        mip: match l.stage(stage, TSS_MIPFILTER) {
            0 => Mip::None,
            1 => Mip::Point,
            _ => Mip::Linear,
        },
        lod_bias: f32::from_bits(l.stage(stage, TSS_MIPMAPLODBIAS)),
        first_level: l.stage(stage, TSS_MAXMIPLEVEL),
        anisotropy: if min == 3 {
            l.stage(stage, TSS_MAXANISOTROPY)
                .clamp(1, caps::ANISOTROPY_MAX)
        } else {
            1
        },
        key: if l.state(RS_COLORKEYENABLE) != 0 {
            texture.key
        } else {
            None
        },
        texture,
    })
}

/// One of a stage's two operations: what it computes, and from what.
#[derive(Clone, Copy, PartialEq)]
struct Half {
    op: Op,
    args: [Arg; 3],
    by: Option<Arg>,
    scale: u8,
}

impl Half {
    /// The fragment's value as it is.
    const PASS: Half = Half {
        op: Op::SelectArg1,
        args: [Arg::CURRENT; 3],
        by: None,
        scale: 1,
    };

    fn reads(&self, reg: Reg) -> bool {
        let reads = self.op.reads();
        (0..3).any(|i| reads[i] && self.args[i].reg == reg) || self.by.is_some_and(|a| a.reg == reg)
    }
}

/// The colour (`alpha` false) or alpha operation of `stage`, or None
/// where the stage leaves that half of the fragment alone.
fn half(l: &Level1, stage: usize, alpha: bool) -> Option<Half> {
    let ids = if alpha {
        [
            TSS_ALPHAOP,
            TSS_ALPHAARG1,
            TSS_ALPHAARG2,
            TSS_ALPHAARG0,
            TSS_ALPHA_SCALE,
        ]
    } else {
        [
            TSS_COLOROP,
            TSS_COLORARG1,
            TSS_COLORARG2,
            TSS_COLORARG0,
            TSS_COLOR_SCALE,
        ]
    };
    let value = l.stage(stage, ids[0]);
    let args = [1, 2, 3].map(|i| Arg::from_state(l.stage(stage, ids[i])));
    let mut half = Half {
        op: Op::from_state(value)?,
        args,
        by: match value {
            12 => Some(Arg::plain(Reg::Diffuse)),
            13 | 15 => Some(Arg::plain(Reg::Texture)),
            14 => Some(Arg::plain(Reg::Factor)),
            16 => Some(Arg::CURRENT),
            18..=21 => Some(Arg {
                replicate: false,
                ..args[0]
            }),
            _ => None,
        },
        scale: l.stage(stage, ids[4]) as u8,
    };
    if alpha && !half.op.for_alpha() {
        half.op = Op::SelectArg1;
        half.by = None;
    }
    Some(half)
}

/// Whether the ranges `a` and `b` of card memory share a byte.
fn overlap(a: (u64, u64), b: (u64, u64)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

/// Whether the range `r` of card memory shares a byte with what a draw
/// into `target` writes: its colour buffer or its depth buffer.
pub fn writes(target: &Target, r: (u64, u64)) -> bool {
    let colour = (target.colour.offset as u64, target.colour.end());
    overlap(r, colour)
        || target
            .depth_surface()
            .is_some_and(|d| overlap(r, (d.offset as u64, d.end())))
}

/// The bytes of card memory a draw that samples `t` reads: its
/// palette and its images.
pub fn texture_reads(t: &Texture, mut f: impl FnMut((u64, u64))) {
    if let Some(palette) = t.palette {
        f((palette as u64, palette as u64 + 1024));
    }
    for level in 0..t.levels {
        let (w, h) = t.level_size(level);
        for face in 0..t.faces() {
            let (offset, pitch) = t.image(level, face);
            f((
                offset as u64,
                offset as u64 + t.format.image_bytes(w, h, pitch),
            ));
        }
    }
}

/// The bytes of card memory a draw with `state` reads besides its
/// target, added to `reads`: its textures.
pub fn reads(state: &DrawState, reads: &mut Vec<(u32, u32)>) {
    let clamp = |at: u64| at.min(u32::MAX as u64) as u32;
    for t in state.tex.iter().flatten() {
        texture_reads(&t.texture, |r| reads.push((clamp(r.0), clamp(r.1))));
    }
}

/// Lower the state `l`. `BadState` when it has no render target, or
/// samples more textures than the card has at once.
pub fn lower(l: &Level1) -> Result<DrawState, Error> {
    let target = l.target.ok_or(Error::BadState)?;
    let mut steps = Vec::new();
    let mut texs: [Option<Tex>; STAGES] = Default::default();
    let mut coords: Vec<Coord> = Vec::new();
    let mut keyed_any = false;
    let mut bumped: Option<bool> = None;
    let mut stage_steps = Vec::new();

    // The stage's number names its states and its texture alike.
    #[allow(clippy::needless_range_loop)]
    for stage in 0..STAGES {
        let cop = l.stage(stage, TSS_COLOROP);
        if cop == OP_DISABLE {
            break;
        }
        let texture = tex(l, stage);
        let mut sample = |steps: &mut Vec<Step>, bumped: Option<bool>| -> Result<(), Error> {
            let t = texture.clone().ok_or(Error::BadState)?;
            let index = l.stage(stage, TSS_TEXCOORDINDEX);
            let flags = l.stage(stage, TSS_TEXTURETRANSFORMFLAGS);
            let count = (flags & 0xFF) as u8;
            let coord = Coord {
                set: (index & 0xFFFF) as u8,
                generate: (index >> 16) as u8,
                count,
                stage: if count > 0 { stage as u8 } else { 0 },
            };
            let slot = match coords.iter().position(|&c| c == coord) {
                Some(slot) => slot,
                None => {
                    coords.push(coord);
                    coords.len() - 1
                }
            };
            let keyed = t.key.is_some();
            keyed_any |= keyed;
            steps.push(Step::Sample {
                stage: stage as u8,
                slot: slot as u8,
                projected: (flags & TRANSFORM_PROJECTED != 0).then(|| match flags & 0xFF {
                    0 => 3,
                    count => count as u8 - 1,
                }),
                cube: t.texture.cube,
                keyed,
                bumped,
            });
            texs[stage] = Some(t);
            Ok(())
        };

        // The two bump operations move the next stage's coordinates and
        // leave the fragment alone.
        if cop == 22 || cop == 23 {
            if texture.is_some() {
                sample(&mut stage_steps, None)?;
                stage_steps.push(Step::Bump {
                    stage: stage as u8,
                    luminance: cop == 23,
                });
                bumped = Some(cop == 23);
            } else {
                bumped = None;
            }
            continue;
        }

        // An operation that reads a texture the stage hasn't got passes
        // the fragment through.
        let usable = |half: Option<Half>| match half {
            Some(h) if h.reads(Reg::Texture) && texture.is_none() => Some(Half::PASS),
            other => other,
        };
        let colour = usable(half(l, stage, false)).unwrap_or(Half::PASS);
        let alpha = usable(half(l, stage, true));
        let dot3 = colour.op == Op::DotProduct3;
        let reads_texture =
            colour.reads(Reg::Texture) || (!dot3 && alpha.is_some_and(|a| a.reads(Reg::Texture)));
        let offsets = bumped.take();
        if reads_texture {
            sample(&mut stage_steps, offsets)?;
        }
        let to = if l.stage(stage, TSS_RESULTARG) == ARG_TEMP {
            Reg::Temp
        } else {
            Reg::Current
        };
        let combine = |h: Half, colour: bool, alpha: bool| Step::Combine {
            op: h.op,
            args: h.args,
            by: h.by,
            colour,
            alpha,
            scale: h.scale,
            to,
        };
        if dot3 || alpha == Some(colour) {
            // The dot product goes to every channel, alpha too.
            stage_steps.push(combine(colour, true, true));
        } else {
            // The colour first: it may read the alpha this stage is
            // about to change.
            stage_steps.push(combine(colour, true, false));
            if let Some(alpha) = alpha {
                stage_steps.push(combine(alpha, false, true));
            }
        }
    }
    if coords.len() > SLOTS || texs.iter().flatten().count() > SLOTS {
        return Err(Error::BadState);
    }

    let on = |id: u32| l.state(id) != 0;
    let fog = on(RS_FOGENABLE).then(|| match l.state(RS_FOGTABLEMODE) {
        0 => Fog::Vertex,
        mode => Fog::Table {
            mode,
            by_w: on(RS_FOG_BY_W),
        },
    });
    let alpha_func = l.state(RS_ALPHAFUNC);
    let alpha_test = on(RS_ALPHATESTENABLE) && alpha_func != 8;
    let depth_format = target.depth.map(|d| d.format);
    let z_on = on(RS_ZENABLE) && depth_format.is_some();
    let stencil_on = on(RS_STENCILENABLE) && depth_format == Some(Format::D24S8);
    let depth = (z_on || stencil_on).then(|| Step::Depth {
        func: if z_on { l.state(RS_ZFUNC) } else { 8 },
        write: z_on && on(RS_ZWRITEENABLE),
        stencil: stencil_on.then(|| Stencil {
            func: l.state(RS_STENCILFUNC),
            fail: l.state(RS_STENCILFAIL),
            zfail: l.state(RS_STENCILZFAIL),
            pass: l.state(RS_STENCILPASS),
        }),
        ranged: z_on,
    });
    let mask = (l.state(RS_COLORWRITEENABLE) & 0xF) as u8;
    let kills = alpha_test || keyed_any;
    let specular_add = on(RS_SPECULARENABLE);
    let reads_specular = stage_steps.iter().any(|step| match step {
        Step::Combine { op, args, by, .. } => {
            let reads = op.reads();
            (0..3).any(|i| reads[i] && args[i].reg == Reg::Specular)
                || by.is_some_and(|a| a.reg == Reg::Specular)
        }
        _ => false,
    });
    let specular = specular_add || fog == Some(Fog::Vertex) || reads_specular;

    // Nothing drops a fragment between its depth test and its colour:
    // the test goes first, and saves the colour of what fails it.
    if !kills {
        steps.extend(depth);
    }
    if mask != 0 || kills {
        steps.push(Step::Colours { specular });
        steps.append(&mut stage_steps);
        if specular_add {
            steps.push(Step::SpecularAdd);
        }
        steps.extend(fog.map(Step::Fog));
        if alpha_test {
            steps.push(Step::AlphaTest { func: alpha_func });
        }
    } else {
        texs = Default::default();
        coords.clear();
    }
    if kills {
        steps.extend(depth);
    }
    if mask != 0 {
        if on(RS_DITHERENABLE) && target.colour.format == Format::R5G6B5 {
            steps.push(Step::Dither);
        }
        let blend = on(RS_ALPHABLENDENABLE).then(|| {
            let (src, dst) = match l.state(RS_SRCBLEND) {
                12 => (5, 6),
                13 => (6, 5),
                // The two as the pixel's factor, which Direct3D has
                // for the fragment only, leave nothing of the pixel:
                // Microsoft's rasterisers were measured to.
                src => match l.state(RS_DESTBLEND) {
                    12 | 13 => (src, 1),
                    dst => (src, dst),
                },
            };
            Blend {
                src,
                dst,
                op: l.state(RS_BLENDOP),
            }
        });
        steps.push(Step::Write { blend, mask });
    }

    let mut values = Values {
        factor: texel::from_word(l.state(RS_TEXTUREFACTOR)),
        alpha_ref: l.state(RS_ALPHAREF) & 0xFF,
        fog_colour: texel::from_word(l.state(RS_FOGCOLOR)),
        fog_start: l.state_f(RS_FOGSTART),
        fog_end: l.state_f(RS_FOGEND),
        fog_density: l.state_f(RS_FOGDENSITY),
        bias: Bias::new(
            l.state(RS_ZBIAS),
            l.state_f(RS_SLOPESCALEDEPTHBIAS),
            l.state_f(RS_DEPTHBIAS),
            depth_format,
            is_mark(z_on && on(RS_ZWRITEENABLE), l.state(RS_ZFUNC)),
        ),
        stencil_ref: l.state(RS_STENCILREF) & 0xFF,
        stencil_mask: l.state(RS_STENCILMASK) & 0xFF,
        stencil_write: l.state(RS_STENCILWRITEMASK) & 0xFF,
        bump: [[0.0; 6]; STAGES],
    };
    for (stage, bump) in values.bump.iter_mut().enumerate() {
        let m = TSS_BUMPENVMAT00;
        let ids = [
            m,
            m + 1,
            m + 2,
            m + 3,
            TSS_BUMPENVLSCALE,
            TSS_BUMPENVLOFFSET,
        ];
        for (value, id) in bump.iter_mut().zip(ids) {
            *value = f32::from_bits(l.stage(stage, id));
        }
    }

    // The viewport, the target and the scissor rectangle together.
    let v = &l.viewport;
    let mut clip = [
        v.x as i32,
        v.y as i32,
        (v.x + v.width).min(target.colour.width) as i32,
        (v.y + v.height).min(target.colour.height) as i32,
    ];
    if l.scissor_on {
        let [left, top, width, height] = l.scissor;
        clip[0] = clip[0].max(left.min(i32::MAX as u32) as i32);
        clip[1] = clip[1].max(top.min(i32::MAX as u32) as i32);
        clip[2] = clip[2].min((left as u64 + width as u64).min(i32::MAX as u64) as i32);
        clip[3] = clip[3].min((top as u64 + height as u64).min(i32::MAX as u64) as i32);
    }

    // What the draw writes against what it reads.
    let colour = (target.colour.offset as u64, target.colour.end());
    let mut serial = target
        .depth_surface()
        .is_some_and(|d| overlap(colour, (d.offset as u64, d.end())));
    for t in texs.iter().flatten() {
        texture_reads(&t.texture, |r| serial |= writes(&target, r));
    }

    let size = |id: u32| l.state_f(id).clamp(0.0, caps::POINT_SIZE_MAX as f32);
    Ok(DrawState {
        steps,
        values,
        target,
        clip,
        tex: texs,
        sets: coords.iter().map(|c| c.set).collect(),
        wrap: std::array::from_fn(|slot| {
            coords.get(slot).map_or(0, |c: &Coord| {
                (l.state(RS_WRAP0 + c.set as u32 % 8) & 0xF) as u8
            })
        }),
        coords,
        shape: Shape {
            half_centre: on(RS_PIXEL_CENTRE),
            cull: l.state(RS_CULLMODE),
            fill: l.state(RS_FILLMODE),
            flat: l.state(RS_SHADEMODE) == 1,
            flat_last: on(RS_FLAT_VERTEX),
            last_pixel: on(RS_LASTPIXEL),
            point_size: size(RS_POINTSIZE),
            point_min: size(RS_POINTSIZE_MIN),
            point_max: size(RS_POINTSIZE_MAX),
            point_sprite: on(RS_POINTSPRITEENABLE),
        },
        specular,
        serial,
        program: HostProgram::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toadforce::format::Surface;
    use crate::toadforce::level1::{Command, Depth, Texture, Viewport};

    /// A state with a 64x32 target with a `D24S8` buffer, and a
    /// viewport of all of it.
    fn state() -> Level1 {
        Level1 {
            target: Some(Target {
                colour: Surface {
                    offset: 0x1000,
                    pitch: 128,
                    width: 64,
                    height: 32,
                    format: Format::R5G6B5,
                },
                depth: Some(Depth {
                    offset: 0x4000,
                    pitch: 256,
                    format: Format::D24S8,
                }),
            }),
            viewport: Viewport {
                width: 64,
                height: 32,
                max_z: 1.0,
                ..Viewport::default()
            },
            ..Level1::default()
        }
    }

    /// Bind a 4x4 texture at `offset` to `stage`.
    fn bind(l: &mut Level1, stage: usize, offset: u32) {
        let handle = stage as u32 + 1;
        l.textures.insert(
            handle,
            Texture {
                format: Format::A8R8G8B8,
                width: 4,
                height: 4,
                levels: 1,
                images: vec![(offset, 16)],
                ..Texture::default()
            },
        );
        l.bound[stage] = handle;
    }

    /// A state the card comes back to is the one lowered before, and only
    /// then: whatever the commands change, and in any order, a draw gets
    /// what `lower` gives for the state as it is.
    #[test]
    fn a_state_the_card_comes_back_to_is_the_one_lowered_before() {
        fn define(l: &mut Level1, handle: u32, offset: u32, format: Format, key: Option<u32>) {
            l.apply(Command::DefineTexture {
                handle,
                format,
                width: 4,
                height: 4,
                levels: 1,
                cube: false,
                palette: None,
                key,
                images: &[offset, 16],
            })
            .unwrap();
        }
        let set = |l: &mut Level1, stage, handle| {
            l.apply(Command::SetTexture { stage, handle }).unwrap();
        };
        let blend = |l: &mut Level1, on: u32| {
            l.apply(Command::RenderState(&[RS_ALPHABLENDENABLE, on]))
                .unwrap();
        };
        let same = |a: &Arc<DrawState>, l: &mut Level1| Arc::ptr_eq(a, &Lowered::of(l).unwrap());
        let argb = Format::A8R8G8B8;
        let mut l = state();
        define(&mut l, 1, 0x8000, argb, None);
        define(&mut l, 2, 0x9000, argb, None);
        set(&mut l, 0, 1);
        let first = Lowered::of(&mut l).unwrap();
        set(&mut l, 0, 2);
        let second = Lowered::of(&mut l).unwrap();
        assert!(first != second);
        set(&mut l, 0, 1);
        assert!(same(&first, &mut l));
        blend(&mut l, 1);
        assert!(!same(&first, &mut l));
        blend(&mut l, 0);
        assert!(same(&first, &mut l));
        // The handle's texture is the other one now, and then none.
        define(&mut l, 1, 0x9000, argb, None);
        assert!(same(&second, &mut l));
        l.apply(Command::FreeTexture(1)).unwrap();
        assert!(!same(&second, &mut l) && !same(&first, &mut l));

        let mut seed = 0x1234_5678_u32;
        let mut next = |n: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % n
        };
        // How often a state was one kept.
        let mut again = 0;
        for round in 0..20_000 {
            match next(16) {
                0 | 1 => blend(&mut l, next(2)),
                2 => {
                    let def = &RENDER[next(RENDER.len() as u32) as usize];
                    let value = [def.reset, 1, 2][next(3) as usize];
                    // Some take fewer values: the decoder's to refuse.
                    if def.id != RS_COLORWRITEENABLE {
                        l.apply(Command::RenderState(&[def.id, value])).unwrap();
                    }
                }
                3 => {
                    let def = &STAGE[next(STAGE.len() as u32) as usize];
                    let stage = next(2) as usize;
                    let pairs = [def.id, stage_reset(def, stage)];
                    let pairs = &pairs;
                    l.apply(Command::StageState { stage, pairs }).unwrap();
                }
                4 => {
                    let pairs = [TSS_ADDRESSU, 1 + next(3)];
                    let stage = next(2) as usize;
                    let pairs = &pairs;
                    l.apply(Command::StageState { stage, pairs }).unwrap();
                }
                5 => {
                    let format = [argb, Format::R5G6B5][next(2) as usize];
                    let key = (next(2) == 1).then_some(7);
                    let offset = 0x8000 + 0x1000 * next(4);
                    define(&mut l, 1 + next(2), offset, format, key);
                }
                6 => {
                    // Freed, if it is there.
                    let _ = l.apply(Command::FreeTexture(1 + next(2)));
                }
                7 => {
                    let mut target = l.target.unwrap();
                    target.colour.offset = 0x1000 + 0x100 * next(2);
                    target.depth = target.depth.filter(|_| next(8) != 0).or(state()
                        .target
                        .unwrap()
                        .depth
                        .filter(|_| next(2) == 0));
                    l.apply(Command::RenderTarget(Some(target))).unwrap();
                }
                8 => {
                    let viewport = Viewport {
                        width: 32 + next(2),
                        ..l.viewport
                    };
                    l.apply(Command::Viewport(viewport)).unwrap();
                }
                9 => {
                    let rect = [next(2), 0, 16, 16];
                    let enable = next(2) == 0;
                    l.apply(Command::Scissor { enable, rect }).unwrap();
                }
                10 => {
                    let ambient = [next(2) as f32; 3];
                    l.apply(Command::Ambient(ambient)).unwrap();
                }
                _ => {
                    // A texture that isn't defined is refused, and changes
                    // nothing.
                    let (stage, handle) = (next(2) as usize, next(3));
                    let _ = l.apply(Command::SetTexture { stage, handle });
                }
            }
            let place = Lowered::place(&l);
            let kept = l.lowered.kept.get(place).and_then(|k| k.as_ref());
            again += (l.lowered.now.is_none() && kept.is_some_and(|k| k.is_of(&l))) as u32;
            let got = Lowered::of(&mut l).map(|state| format!("{state:?}"));
            let want = lower(&l).map(|state| format!("{state:?}"));
            assert_eq!(got, want, "round {round}");
        }
        assert!(again > 500, "{again} states came back");
    }

    /// Textures near each other in card memory, on either stage, spread
    /// over the places: a program's lightmaps would push each other out.
    #[test]
    fn states_that_differ_in_a_near_texture_have_places_of_their_own() {
        for stage in 0..2 {
            for step in [0x400, 0x8000, 0x40_0000] {
                let mut l = state();
                bind(&mut l, 0, 0x100_0000);
                let mut places = std::collections::BTreeSet::new();
                for i in 0..64 {
                    bind(&mut l, stage, 0x200_0000 + i * step);
                    places.insert(Lowered::place(&l));
                }
                let places = places.len();
                assert!(places >= 24, "stage {stage}, {step:X}: {places}");
            }
        }
    }

    /// A loaded state is lowered anew, whatever was kept for the state it
    /// replaces, and so is a copy.
    #[test]
    fn a_loaded_state_takes_nothing_lowered_before() {
        use crate::savestate::{Reader, State, Writer};
        let mut other = state();
        bind(&mut other, 0, 0x9000);
        let mut w = Writer::new();
        other.save(&mut w);
        let mut l = state();
        bind(&mut l, 0, 0x8000);
        let before = Lowered::of(&mut l).unwrap();
        l.load(&mut Reader::new(&w.buf)).unwrap();
        let loaded = Lowered::of(&mut l).unwrap();
        assert!(loaded != before);
        assert_eq!(*loaded, lower(&other).unwrap());
        assert!(l.clone().lowered.now.is_none());
    }

    const PASS: Step = Step::Combine {
        op: Op::SelectArg1,
        args: [Arg::CURRENT; 3],
        by: None,
        colour: true,
        alpha: true,
        scale: 1,
        to: Reg::Current,
    };
    const WRITE: Step = Step::Write {
        blend: None,
        mask: 0xF,
    };
    const TEXTURE: Arg = Arg::plain(Reg::Texture);
    const COLOURS: Step = Step::Colours { specular: false };

    /// The program kept with a state is for the host that kept it, and is
    /// no part of the state.
    #[test]
    fn a_kept_program_is_one_hosts_and_no_part_of_the_state() {
        let [first, second] = [1, 2].map(|n| NonZeroU32::new(n).unwrap());
        let kept = HostProgram::default();
        assert_eq!(kept.get(first), None);
        // Program 0 is one like the others.
        kept.set(first, 0);
        assert_eq!((kept.get(first), kept.get(second)), (Some(0), None));
        // A second host keeps its own in place of the first's.
        kept.set(second, 9);
        assert_eq!((kept.get(first), kept.get(second)), (None, Some(9)));
        assert_eq!(kept.clone().get(second), None);
        assert_eq!(kept, HostProgram::default());
    }

    #[test]
    fn a_draw_needs_a_render_target() {
        assert_eq!(lower(&Level1::default()), Err(Error::BadState));
    }

    #[test]
    fn a_stage_without_its_texture_passes_the_fragment_through() {
        // After a reset stage 0 modulates the texture with the diffuse
        // colour, and has no texture.
        let s = lower(&state()).unwrap();
        assert_eq!(s.steps, [COLOURS, PASS, WRITE]);
        assert_eq!(s.clip, [0, 0, 64, 32]);
        assert!(s.tex.iter().all(Option::is_none));
        assert!(!s.serial && !s.specular);
    }

    #[test]
    fn a_textured_stage_samples_and_runs_its_two_operations() {
        let mut l = state();
        bind(&mut l, 0, 0x8000);
        l.stages[0][TSS_TEXCOORDINDEX as usize] = 5;
        let s = lower(&l).unwrap();
        let sample = Step::Sample {
            stage: 0,
            slot: 0,
            projected: None,
            cube: false,
            keyed: false,
            bumped: None,
        };
        let colour = Step::Combine {
            op: Op::Modulate,
            args: [TEXTURE, Arg::CURRENT, Arg::CURRENT],
            by: None,
            colour: true,
            alpha: false,
            scale: 1,
            to: Reg::Current,
        };
        let alpha = Step::Combine {
            op: Op::SelectArg1,
            args: [TEXTURE, Arg::CURRENT, Arg::CURRENT],
            by: None,
            colour: false,
            alpha: true,
            scale: 1,
            to: Reg::Current,
        };
        assert_eq!(s.steps, [COLOURS, sample, colour, alpha, WRITE]);
        assert_eq!(s.sets, [5]);
        assert!(s.tex[0].is_some());
    }

    #[test]
    fn the_depth_test_goes_first_unless_a_fragment_can_be_dropped() {
        let mut l = state();
        l.render[RS_ZENABLE as usize] = 1;
        let depth = Step::Depth {
            func: 4,
            write: true,
            stencil: None,
            ranged: true,
        };
        assert_eq!(lower(&l).unwrap().steps, [depth, COLOURS, PASS, WRITE]);
        // With an alpha test the depth is written only for what passes
        // it.
        l.render[RS_ALPHATESTENABLE as usize] = 1;
        l.render[RS_ALPHAFUNC as usize] = 5;
        let test = Step::AlphaTest { func: 5 };
        assert_eq!(
            lower(&l).unwrap().steps,
            [COLOURS, PASS, test, depth, WRITE]
        );
        // A test that always passes is none.
        l.render[RS_ALPHAFUNC as usize] = 8;
        assert_eq!(lower(&l).unwrap().steps, [depth, COLOURS, PASS, WRITE]);
        // With no colour written, only the depth is left.
        l.render[RS_COLORWRITEENABLE as usize] = 0;
        assert_eq!(lower(&l).unwrap().steps, [depth]);
        // The stencil test rides with it, without the depth test too.
        l.render[RS_ZENABLE as usize] = 0;
        l.render[RS_STENCILENABLE as usize] = 1;
        l.render[RS_STENCILPASS as usize] = 3;
        let stencil = Step::Depth {
            func: 8,
            write: false,
            stencil: Some(Stencil {
                func: 8,
                fail: 1,
                zfail: 1,
                pass: 3,
            }),
            ranged: false,
        };
        assert_eq!(lower(&l).unwrap().steps, [stencil]);
    }

    /// `DESTBLEND` 12 or 13 beside another `SRCBLEND` leaves nothing
    /// of the pixel, and as `SRCBLEND` either sets both factors.
    #[test]
    fn the_factors_that_set_both_are_zero_as_the_destination() {
        let blend = |src: u32, dst: u32| {
            let mut l = state();
            l.render[RS_ALPHABLENDENABLE as usize] = 1;
            l.render[RS_SRCBLEND as usize] = src;
            l.render[RS_DESTBLEND as usize] = dst;
            lower(&l).unwrap().steps.iter().find_map(|step| match *step {
                Step::Write { blend, .. } => blend.map(|b| (b.src, b.dst)),
                _ => None,
            })
        };
        assert_eq!(blend(2, 12), Some((2, 1)));
        assert_eq!(blend(5, 13), Some((5, 1)));
        assert_eq!(blend(12, 2), Some((5, 6)));
        assert_eq!(blend(13, 12), Some((6, 5)));
        assert_eq!(blend(5, 6), Some((5, 6)));
    }

    #[test]
    fn what_follows_the_stages_comes_in_the_cards_order() {
        let mut l = state();
        for id in [
            RS_SPECULARENABLE,
            RS_FOGENABLE,
            RS_DITHERENABLE,
            RS_ALPHABLENDENABLE,
        ] {
            l.render[id as usize] = 1;
        }
        l.render[RS_SRCBLEND as usize] = 13;
        l.render[RS_COLORWRITEENABLE as usize] = 7;
        let s = lower(&l).unwrap();
        let blend = Blend {
            src: 6,
            dst: 5,
            op: 1,
        };
        assert_eq!(
            s.steps,
            [
                Step::Colours { specular: true },
                PASS,
                Step::SpecularAdd,
                Step::Fog(Fog::Vertex),
                Step::Dither,
                Step::Write {
                    blend: Some(blend),
                    mask: 7
                },
            ]
        );
        l.render[RS_FOGTABLEMODE as usize] = 3;
        l.render[RS_FOG_BY_W as usize] = 1;
        let fog = Fog::Table {
            mode: 3,
            by_w: true,
        };
        assert!(lower(&l).unwrap().steps.contains(&Step::Fog(fog)));
    }

    #[test]
    fn a_bump_stage_moves_the_next_stages_coordinates() {
        let mut l = state();
        bind(&mut l, 0, 0x8000);
        bind(&mut l, 1, 0x9000);
        l.stages[0][TSS_COLOROP as usize] = 23;
        l.stages[1][TSS_COLOROP as usize] = OP_SELECT_ARG1;
        l.stages[1][TSS_COLORARG1 as usize] = ARG_TEXTURE;
        l.stages[1][TSS_ALPHAOP as usize] = OP_SELECT_ARG1;
        l.stages[1][TSS_ALPHAARG1 as usize] = ARG_TEXTURE;
        let s = lower(&l).unwrap();
        let sample = |stage: u8, bumped| Step::Sample {
            stage,
            slot: stage,
            projected: None,
            cube: false,
            keyed: false,
            bumped,
        };
        let select = Step::Combine {
            op: Op::SelectArg1,
            args: [TEXTURE, Arg::CURRENT, Arg::CURRENT],
            by: None,
            colour: true,
            alpha: true,
            scale: 1,
            to: Reg::Current,
        };
        let bump = Step::Bump {
            stage: 0,
            luminance: true,
        };
        assert_eq!(
            s.steps,
            [
                COLOURS,
                sample(0, None),
                bump,
                sample(1, Some(true)),
                select,
                WRITE
            ]
        );
        assert_eq!(s.sets, [0, 1]);
    }

    #[test]
    fn five_textures_are_one_too_many_and_a_texture_in_the_target_is_serial() {
        let mut l = state();
        let textured = |l: &mut Level1, stage: usize, offset: u32| {
            bind(l, stage, offset);
            l.stages[stage][TSS_COLOROP as usize] = OP_MODULATE;
            l.stages[stage][TSS_COLORARG1 as usize] = ARG_TEXTURE;
        };
        for stage in 0..4 {
            textured(&mut l, stage, 0x8000 + 0x100 * stage as u32);
        }
        let s = lower(&l).unwrap();
        assert_eq!(s.tex.iter().flatten().count(), 4);
        assert!(!s.serial);
        textured(&mut l, 4, 0x9000);
        assert_eq!(lower(&l), Err(Error::BadState));
        // A texture inside the colour surface, and one inside the depth
        // buffer.
        l.stages[4][TSS_COLOROP as usize] = OP_DISABLE;
        bind(&mut l, 3, 0x1800);
        assert!(lower(&l).unwrap().serial);
        bind(&mut l, 3, 0x4010);
        assert!(lower(&l).unwrap().serial);
        bind(&mut l, 3, 0x8300);
        assert!(!lower(&l).unwrap().serial);
    }

    #[test]
    fn the_scissor_and_the_target_bound_the_viewport() {
        let mut l = state();
        l.viewport.x = 8;
        l.viewport.width = 100;
        assert_eq!(lower(&l).unwrap().clip, [8, 0, 64, 32]);
        l.scissor_on = true;
        l.scissor = [16, 4, 8, 100];
        assert_eq!(lower(&l).unwrap().clip, [16, 4, 24, 32]);
    }
}
