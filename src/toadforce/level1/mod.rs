//! Level 1, fixed-function 3D: the state its commands set, and those
//! commands (chapter 9 of `docs/toadforce-spec.md`).
//!
//! `decode` checks a command against everything but the state, as the
//! level 0 decoder does, and `Level1::apply` checks the rest and carries
//! it out. A command is rejected whole: one bad pair of a
//! `SET_RENDER_STATE` sets none of its states.

pub mod states;

use super::caps;
use super::format::{Format, Rect, SURFACE_WORDS, Surface};
use super::raster::pipeline::Lowered;
use super::raster::vertex::Fvf;
use super::regs::Error;
use states::{RENDER_STATES, STAGE_STATES, STAGES};
use std::collections::BTreeMap;

pub const SET_RENDER_STATE: u16 = 0x0010;
pub const SET_STAGE_STATE: u16 = 0x0011;
pub const SET_TRANSFORM: u16 = 0x0012;
pub const SET_VIEWPORT: u16 = 0x0013;
pub const SET_SCISSOR: u16 = 0x0014;
pub const SET_MATERIAL: u16 = 0x0015;
pub const SET_LIGHT: u16 = 0x0016;
pub const ENABLE_LIGHT: u16 = 0x0017;
pub const SET_CLIP_PLANE: u16 = 0x0018;
pub const SET_BACK_MATERIAL: u16 = 0x0019;
pub const SET_AMBIENT: u16 = 0x001A;
pub const SET_RENDER_TARGET: u16 = 0x0020;
pub const CLEAR: u16 = 0x0021;
pub const DEFINE_TEXTURE: u16 = 0x0022;
pub const FREE_TEXTURE: u16 = 0x0023;
pub const SET_TEXTURE: u16 = 0x0024;
pub const DRAW: u16 = 0x0030;
pub const DRAW_INDEXED: u16 = 0x0031;
pub const DRAW_BUFFER: u16 = 0x0032;
pub const DRAW_BUFFER_INDEXED: u16 = 0x0033;

/// The most vertices a draw has: what a 16-bit index reaches.
pub const DRAW_VERTICES: u32 = 0x1_0000;
/// The most indices a draw has: three for each of 65535 triangles.
pub const DRAW_INDICES: u32 = 3 * 0xFFFF;
/// The longest step from a vertex to the next in a buffer, in bytes.
pub const DRAW_STRIDE: u32 = 1024;

/// The transforms `SET_TRANSFORM` names: four world matrices (the
/// second to fourth for vertex blending), the view, the projection, and
/// one for each texture coordinate set.
pub const TRANSFORM_WORLD: u32 = 0;
pub const TRANSFORM_VIEW: u32 = 4;
pub const TRANSFORM_PROJECTION: u32 = 5;
pub const TRANSFORM_TEXTURE: u32 = 6;
pub const TRANSFORMS: usize = 14;

pub const LIGHTS: usize = caps::LIGHTS as usize;
pub const CLIP_PLANES: usize = caps::CLIP_PLANES as usize;

/// `CLEAR`'s flags.
pub const CLEAR_COLOUR: u32 = 1 << 0;
pub const CLEAR_DEPTH: u32 = 1 << 1;
pub const CLEAR_STENCIL: u32 = 1 << 2;
/// `DEFINE_TEXTURE`'s flags: bit 0, a cube map of six faces.
pub const TEXTURE_CUBE: u32 = 1 << 0;
/// `DEFINE_TEXTURE`'s flags: bit 1, the texture has a colour key.
pub const TEXTURE_KEYED: u32 = 1 << 1;
/// `DEFINE_TEXTURE`'s palette argument and `SET_RENDER_TARGET`'s depth
/// format when there is none.
pub const NONE: u32 = 0xFFFF_FFFF;

/// The kinds of light.
pub const LIGHT_POINT: u32 = 1;
pub const LIGHT_SPOT: u32 = 2;
pub const LIGHT_DIRECTIONAL: u32 = 3;

const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// The part of the render target that draws reach, and the depths they
/// are given.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewport {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub min_z: f32,
    pub max_z: f32,
}

crate::state_fields!(Viewport {
    x,
    y,
    width,
    height,
    min_z,
    max_z,
});

/// The colours of the surface that is lit: red, green, blue and alpha
/// of each, and the specular power.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Material {
    pub diffuse: [f32; 4],
    pub ambient: [f32; 4],
    pub specular: [f32; 4],
    pub emissive: [f32; 4],
    pub power: f32,
}

crate::state_fields!(Material {
    diffuse,
    ambient,
    specular,
    emissive,
    power,
});

/// A light, as Direct3D describes one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Light {
    /// `LIGHT_POINT`, `LIGHT_SPOT` or `LIGHT_DIRECTIONAL`; 0 in a slot
    /// never set.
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
    /// A spot light's formula: 0 Direct3D's (two cones and a falloff),
    /// 1 OpenGL's (the cosine to the power `falloff`, cut off at `phi`).
    pub spot_model: u32,
    /// How the light fades and shines: `MODEL_SEVEN`, `MODEL_THREE` or
    /// `MODEL_FIVE`.
    pub model: u32,
}

/// The light models: Direct3D 7's and 8's lights, which OpenGL's are made
/// of too, Direct3D 3's D3DLIGHT and Direct3D 5's D3DLIGHT2 ("Lighting" in
/// chapter 9 of `docs/toadforce-spec.md`).
pub const MODEL_SEVEN: u32 = 0;
pub const MODEL_THREE: u32 = 1;
pub const MODEL_FIVE: u32 = 2;

impl Light {
    /// The last word of `SET_LIGHT`: the spot model in bits 0 to 7 and the
    /// light model in bits 8 to 15.
    pub fn models(&self) -> u32 {
        self.spot_model | self.model << 8
    }

    /// The spot model and the light model of `SET_LIGHT`'s last word, or
    /// None for a word it doesn't take. The lights of Direct3D 3 and 5
    /// have cones of their own, so they go with spot model 0 only.
    pub fn models_of(word: u32) -> Option<(u32, u32)> {
        let (spot_model, model) = (word & 0xFF, word >> 8);
        let known = spot_model <= 1 && model <= MODEL_FIVE;
        (known && (model == MODEL_SEVEN || spot_model == 0)).then_some((spot_model, model))
    }
}

/// A light is saved with its two models in one word, as `SET_LIGHT` has
/// them: the word was the spot model alone before there were light
/// models, which is what a state from then holds.
impl crate::savestate::State for Light {
    fn save(&self, w: &mut crate::savestate::Writer) {
        let Light {
            kind,
            diffuse,
            specular,
            ambient,
            position,
            direction,
            range,
            falloff,
            attenuation,
            theta,
            phi,
            spot_model: _,
            model: _,
        } = self;
        kind.save(w);
        diffuse.save(w);
        specular.save(w);
        ambient.save(w);
        position.save(w);
        direction.save(w);
        range.save(w);
        falloff.save(w);
        attenuation.save(w);
        theta.save(w);
        phi.save(w);
        self.models().save(w);
    }

    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        self.kind.load(r)?;
        self.diffuse.load(r)?;
        self.specular.load(r)?;
        self.ambient.load(r)?;
        self.position.load(r)?;
        self.direction.load(r)?;
        self.range.load(r)?;
        self.falloff.load(r)?;
        self.attenuation.load(r)?;
        self.theta.load(r)?;
        self.phi.load(r)?;
        let mut models = 0u32;
        models.load(r)?;
        (self.spot_model, self.model) = (models & 0xFF, models >> 8);
        Ok(())
    }
}

/// A depth buffer: as wide and high as the colour surface it goes with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Depth {
    pub offset: u32,
    pub pitch: u32,
    pub format: Format,
}

impl Default for Depth {
    fn default() -> Self {
        Depth {
            offset: 0,
            pitch: 0,
            format: Format::D16,
        }
    }
}

crate::state_fields!(Depth {
    offset,
    pitch,
    format,
});

/// What draws and `CLEAR` write to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Target {
    pub colour: Surface,
    pub depth: Option<Depth>,
}

crate::state_fields!(Target { colour, depth });

impl Target {
    /// The depth buffer as a surface.
    pub fn depth_surface(&self) -> Option<Surface> {
        self.depth.map(|depth| Surface {
            offset: depth.offset,
            pitch: depth.pitch,
            width: self.colour.width,
            height: self.colour.height,
            format: depth.format,
        })
    }
}

/// A texture: where its images are in card memory.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Texture {
    pub format: Format,
    /// The size of level 0. Each level after it has half the width and
    /// height of the one before, and at least 1.
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub cube: bool,
    /// The offset of the 256 words of a `P8` texture's palette.
    pub palette: Option<u32>,
    /// The pixel value that is left out of a draw with
    /// `COLORKEYENABLE` on.
    pub key: Option<u32>,
    /// The offset and pitch of each image: level 0 first, and for a
    /// cube map the six faces of a level together.
    pub images: Vec<(u32, u32)>,
}

impl Default for Texture {
    fn default() -> Self {
        Texture {
            format: Format::P8,
            width: 0,
            height: 0,
            levels: 0,
            cube: false,
            palette: None,
            key: None,
            images: Vec::new(),
        }
    }
}

crate::state_fields!(Texture {
    format,
    width,
    height,
    levels,
    cube,
    palette,
    key,
    images,
});

impl Texture {
    pub fn faces(&self) -> u32 {
        if self.cube { 6 } else { 1 }
    }

    /// The width and height of `level`.
    pub fn level_size(&self, level: u32) -> (u32, u32) {
        ((self.width >> level).max(1), (self.height >> level).max(1))
    }

    /// The offset and pitch of `face` of `level`.
    pub fn image(&self, level: u32, face: u32) -> (u32, u32) {
        self.images[(level * self.faces() + face) as usize]
    }
}

/// A command of level 1, decoded: its arguments checked against the
/// level's limits and card memory's size, and not yet against the
/// state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command<'a> {
    /// Pairs of a state's number and its value.
    RenderState(&'a [u32]),
    StageState {
        stage: usize,
        pairs: &'a [u32],
    },
    Transform {
        which: usize,
        matrix: [f32; 16],
    },
    Viewport(Viewport),
    Scissor {
        enable: bool,
        rect: [u32; 4],
    },
    Material(Material),
    BackMaterial(Material),
    /// The ambient light's red, green and blue.
    Ambient([f32; 3]),
    Light {
        slot: usize,
        light: Light,
    },
    EnableLight {
        slot: usize,
        on: bool,
    },
    ClipPlane {
        index: usize,
        plane: [f32; 4],
    },
    RenderTarget(Option<Target>),
    Clear {
        flags: u32,
        colour: u32,
        z: f32,
        stencil: u32,
        /// Left, top, width and height of each rectangle; none for the
        /// whole target.
        rects: &'a [u32],
    },
    DefineTexture {
        handle: u32,
        format: Format,
        width: u32,
        height: u32,
        levels: u32,
        cube: bool,
        palette: Option<u32>,
        key: Option<u32>,
        /// The offset and pitch of each image.
        images: &'a [u32],
    },
    FreeTexture(u32),
    SetTexture {
        stage: usize,
        /// 0 for none.
        handle: u32,
    },
    Draw(Draw<'a>),
}

impl Command<'_> {
    /// Whether the command only sets state, and neither reads nor
    /// writes card memory.
    pub fn sets_state(&self) -> bool {
        !matches!(self, Command::Clear { .. } | Command::Draw(_))
    }

    /// Whether the command sets state that only transform and lighting
    /// read: the steps a fragment goes through (`Lowered`) are made
    /// from none of it.
    fn sets_geometry_only(&self) -> bool {
        matches!(
            self,
            Command::Transform { .. }
                | Command::Material(_)
                | Command::BackMaterial(_)
                | Command::Ambient(_)
                | Command::Light { .. }
                | Command::EnableLight { .. }
                | Command::ClipPlane { .. }
        )
    }
}

/// Where a draw's vertices are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Vertices<'a> {
    /// In the command, one after the other.
    Inline(&'a [u32]),
    /// `count` of them in card memory from `offset`, `stride` bytes
    /// from one to the next.
    Buffer {
        offset: u32,
        stride: u32,
        count: u32,
    },
}

/// The order a draw takes its vertices in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Indices<'a> {
    /// As they are.
    None,
    /// `count` 16-bit indices in the command, two to a word, the first
    /// in the low half.
    Inline { words: &'a [u32], count: u32 },
    /// `count` 16-bit indices in card memory from `offset`.
    Buffer { offset: u32, count: u32 },
}

/// A draw command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draw<'a> {
    /// 1 points, 2 lines, 3 a line strip, 4 triangles, 5 a triangle
    /// strip, 6 a triangle fan.
    pub primitive: u32,
    pub fvf: Fvf,
    pub vertices: Vertices<'a>,
    pub indices: Indices<'a>,
}

impl Draw<'_> {
    /// The vertices the draw has.
    pub fn vertex_count(&self) -> usize {
        match self.vertices {
            Vertices::Inline(words) => words.len() / self.fvf.words,
            Vertices::Buffer { count, .. } => count as usize,
        }
    }
}

/// The lengths `opcode`'s commands can have, if level 1 adds the
/// command: (the least, the words that repeat after it). A length is
/// the least plus a whole number of repeats, and exactly the least when
/// nothing repeats.
pub fn lengths(opcode: u16) -> Option<(usize, usize)> {
    Some(match opcode {
        SET_RENDER_STATE => (3, 2),
        SET_STAGE_STATE => (4, 2),
        SET_TRANSFORM => (18, 0),
        SET_VIEWPORT => (7, 0),
        SET_SCISSOR => (6, 0),
        SET_MATERIAL => (18, 0),
        SET_LIGHT => (29, 0),
        ENABLE_LIGHT => (3, 0),
        SET_CLIP_PLANE => (6, 0),
        SET_BACK_MATERIAL => (18, 0),
        SET_AMBIENT => (4, 0),
        SET_RENDER_TARGET => (9, 0),
        CLEAR => (5, 4),
        DEFINE_TEXTURE => (11, 2),
        FREE_TEXTURE => (2, 0),
        SET_TEXTURE => (3, 0),
        DRAW => (4, 1),
        DRAW_INDEXED => (5, 1),
        DRAW_BUFFER => (6, 0),
        DRAW_BUFFER_INDEXED => (8, 1),
        _ => return None,
    })
}

/// The finite numbers `words` hold.
fn floats<const N: usize>(words: &[u32]) -> Result<[f32; N], Error> {
    let mut out = [0.0; N];
    for (value, &word) in out.iter_mut().zip(words) {
        *value = f32::from_bits(word);
        if !value.is_finite() {
            return Err(Error::BadValue);
        }
    }
    Ok(out)
}

fn below(value: u32, limit: usize) -> Result<usize, Error> {
    ((value as usize) < limit)
        .then_some(value as usize)
        .ok_or(Error::BadValue)
}

fn flag(value: u32) -> Result<bool, Error> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(Error::BadValue),
    }
}

/// Whether a rectangle's left, top, width and height keep it within the
/// largest render target, as a viewport's and a scissor's must.
fn in_target_max(rect: &[u32]) -> bool {
    let side = |from: u32, size: u32| from as u64 + size as u64 <= caps::TARGET_MAX as u64;
    side(rect[0], rect[2]) && side(rect[1], rect[3])
}

/// A texture's handle: 1 to `caps::TEXTURE_HANDLES`.
fn handle(value: u32) -> Result<u32, Error> {
    (1..=caps::TEXTURE_HANDLES)
        .contains(&value)
        .then_some(value)
        .ok_or(Error::BadValue)
}

/// The command `words` hold, header first, with an opcode and a length
/// `lengths` allows, on a card with `memory` bytes. Values are checked
/// before ranges, as at level 0.
pub fn decode(opcode: u16, words: &[u32], memory: u32) -> Result<Command<'_>, Error> {
    Ok(match opcode {
        SET_RENDER_STATE => {
            let pairs = &words[1..];
            for pair in pairs.as_chunks::<2>().0 {
                let def = states::render(pair[0]).ok_or(Error::BadValue)?;
                if !def.kind.takes(pair[1]) {
                    return Err(Error::BadValue);
                }
            }
            Command::RenderState(pairs)
        }
        SET_STAGE_STATE => {
            let stage = below(words[1], STAGES)?;
            let pairs = &words[2..];
            for pair in pairs.as_chunks::<2>().0 {
                let def = states::stage(pair[0]).ok_or(Error::BadValue)?;
                if !def.kind.takes(pair[1]) {
                    return Err(Error::BadValue);
                }
            }
            Command::StageState { stage, pairs }
        }
        SET_TRANSFORM => Command::Transform {
            which: below(words[1], TRANSFORMS)?,
            matrix: floats(&words[2..])?,
        },
        SET_VIEWPORT => {
            let [x, y, width, height] = words[1..5] else {
                unreachable!()
            };
            let [min_z, max_z] = floats(&words[5..])?;
            let depths = 0.0 <= min_z && min_z <= max_z && max_z <= 1.0;
            if !in_target_max(&words[1..5]) || !depths {
                return Err(Error::BadValue);
            }
            Command::Viewport(Viewport {
                x,
                y,
                width,
                height,
                min_z,
                max_z,
            })
        }
        SET_SCISSOR => {
            let enable = flag(words[1])?;
            if !in_target_max(&words[2..6]) {
                return Err(Error::BadValue);
            }
            Command::Scissor {
                enable,
                rect: [words[2], words[3], words[4], words[5]],
            }
        }
        SET_MATERIAL | SET_BACK_MATERIAL => {
            let v: [f32; 17] = floats(&words[1..])?;
            let four = |at: usize| [v[at], v[at + 1], v[at + 2], v[at + 3]];
            let material = Material {
                diffuse: four(0),
                ambient: four(4),
                specular: four(8),
                emissive: four(12),
                power: v[16],
            };
            if opcode == SET_MATERIAL {
                Command::Material(material)
            } else {
                Command::BackMaterial(material)
            }
        }
        SET_AMBIENT => Command::Ambient(floats(&words[1..])?),
        SET_LIGHT => {
            let slot = below(words[1], LIGHTS)?;
            let kind = words[2];
            let v: [f32; 25] = floats(&words[3..28])?;
            let models = Light::models_of(words[28]).ok_or(Error::BadValue)?;
            let (spot_model, model) = models;
            if !(LIGHT_POINT..=LIGHT_DIRECTIONAL).contains(&kind) {
                return Err(Error::BadValue);
            }
            let four = |at: usize| [v[at], v[at + 1], v[at + 2], v[at + 3]];
            let three = |at: usize| [v[at], v[at + 1], v[at + 2]];
            Command::Light {
                slot,
                light: Light {
                    kind,
                    diffuse: four(0),
                    specular: four(4),
                    ambient: four(8),
                    position: three(12),
                    direction: three(15),
                    range: v[18],
                    falloff: v[19],
                    attenuation: three(20),
                    theta: v[23],
                    phi: v[24],
                    spot_model,
                    model,
                },
            }
        }
        ENABLE_LIGHT => Command::EnableLight {
            slot: below(words[1], LIGHTS)?,
            on: flag(words[2])?,
        },
        SET_CLIP_PLANE => Command::ClipPlane {
            index: below(words[1], CLIP_PLANES)?,
            plane: floats(&words[2..])?,
        },
        SET_RENDER_TARGET => {
            // A colour surface with no format takes the target away.
            if words[1 + SURFACE_WORDS - 1] == NONE {
                return Ok(Command::RenderTarget(None));
            }
            let colour = Surface::values(&words[1..], caps::TARGET_FORMATS)?;
            if colour.width > caps::TARGET_MAX || colour.height > caps::TARGET_MAX {
                return Err(Error::BadValue);
            }
            let depth = match words[7] {
                NONE => None,
                code => {
                    let format = Format::from_code(code)
                        .filter(|f| f.in_mask(caps::DEPTH_FORMATS))
                        .ok_or(Error::BadValue)?;
                    let pitch = words[8];
                    if (pitch as u64) < format.line_bytes(colour.width) {
                        return Err(Error::BadValue);
                    }
                    Some(Depth {
                        offset: words[6],
                        pitch,
                        format,
                    })
                }
            };
            let target = Target { colour, depth };
            colour.in_memory(memory)?;
            if let Some(depth) = target.depth_surface() {
                depth.in_memory(memory)?;
            }
            Command::RenderTarget(Some(target))
        }
        CLEAR => {
            let flags = words[1];
            let [z] = floats(&words[3..4])?;
            let stencil = words[4];
            let all = CLEAR_COLOUR | CLEAR_DEPTH | CLEAR_STENCIL;
            if flags == 0 || flags & !all != 0 || !(0.0..=1.0).contains(&z) || stencil > 0xFF {
                return Err(Error::BadValue);
            }
            // A rectangle with no pixel is a bad range on any target.
            let rects = &words[5..];
            if rects
                .as_chunks::<4>()
                .0
                .iter()
                .any(|r| r[2] == 0 || r[3] == 0)
            {
                return Err(Error::BadRange);
            }
            Command::Clear {
                flags,
                colour: words[2],
                z,
                stencil,
                rects,
            }
        }
        DEFINE_TEXTURE => {
            let handle = handle(words[1])?;
            let format = Format::from_code(words[2])
                .filter(|f| f.in_mask(caps::TEXTURE_FORMATS))
                .ok_or(Error::BadValue)?;
            let (width, height, levels, flags) = (words[3], words[4], words[5], words[6]);
            let side = |n: u32| n.is_power_of_two() && n <= caps::TEXTURE_MAX;
            if !side(width) || !side(height) || flags & !(TEXTURE_CUBE | TEXTURE_KEYED) != 0 {
                return Err(Error::BadValue);
            }
            let cube = flags & TEXTURE_CUBE != 0;
            // A key is a pixel value, which a block has none of.
            let key = match flags & TEXTURE_KEYED != 0 {
                true if format.block_bytes().is_some() => return Err(Error::BadValue),
                true if words[8] & !format.defined_bits() != 0 => return Err(Error::BadValue),
                true => Some(words[8]),
                false => None,
            };
            let most = width.max(height).ilog2() + 1;
            let images = &words[9..];
            let faces = if cube { 6 } else { 1 };
            if !(1..=most).contains(&levels)
                || images.len() as u32 != 2 * levels * faces
                || cube && width != height
            {
                return Err(Error::BadValue);
            }
            // A palette goes with `P8` and with nothing else.
            let palette = match (words[7], format == Format::P8) {
                (NONE, false) => None,
                (offset, true) if offset != NONE => Some(offset),
                _ => return Err(Error::BadValue),
            };
            let size = |level: u32| ((width >> level).max(1), (height >> level).max(1));
            for (i, image) in images.as_chunks::<2>().0.iter().enumerate() {
                let (w, _) = size(i as u32 / faces);
                if (image[1] as u64) < format.line_bytes(w) {
                    return Err(Error::BadValue);
                }
            }
            for (i, image) in images.as_chunks::<2>().0.iter().enumerate() {
                let (w, h) = size(i as u32 / faces);
                let end = image[0] as u64 + format.image_bytes(w, h, image[1]);
                if end > memory as u64 {
                    return Err(Error::BadRange);
                }
            }
            if palette.is_some_and(|offset| offset as u64 + 1024 > memory as u64) {
                return Err(Error::BadRange);
            }
            Command::DefineTexture {
                handle,
                format,
                width,
                height,
                levels,
                cube,
                palette,
                key,
                images,
            }
        }
        FREE_TEXTURE => Command::FreeTexture(handle(words[1])?),
        SET_TEXTURE => Command::SetTexture {
            stage: below(words[1], STAGES)?,
            handle: match words[2] {
                0 => 0,
                value => handle(value)?,
            },
        },
        DRAW | DRAW_INDEXED | DRAW_BUFFER | DRAW_BUFFER_INDEXED => {
            Command::Draw(draw(opcode, words, memory)?)
        }
        _ => unreachable!("an opcode with lengths has a decoder"),
    })
}

/// Decode one of the four draw commands. The layout and the counts say
/// how long the command is, so they are checked before its length.
fn draw(opcode: u16, words: &[u32], memory: u32) -> Result<Draw<'_>, Error> {
    let primitive = words[1];
    let fvf = Fvf::parse(words[2]).ok_or(Error::BadValue)?;
    if !(1..=6).contains(&primitive) {
        return Err(Error::BadValue);
    }
    let at_most = |value: u32, most: u32| {
        if value <= most {
            Ok(value)
        } else {
            Err(Error::BadValue)
        }
    };
    let stride = |value: u32| {
        if (fvf.words as u32 * 4..=DRAW_STRIDE).contains(&value) {
            Ok(value)
        } else {
            Err(Error::BadValue)
        }
    };
    // Vertices in a buffer: the last one ends inside card memory.
    let buffer = |offset: u32, stride: u32, count: u32| {
        let end = match count {
            0 => offset as u64,
            n => offset as u64 + (n as u64 - 1) * stride as u64 + fvf.words as u64 * 4,
        };
        if end > memory as u64 {
            return Err(Error::BadRange);
        }
        Ok(Vertices::Buffer {
            offset,
            stride,
            count,
        })
    };
    let (vertices, indices) = match opcode {
        DRAW => {
            let count = at_most(words[3], DRAW_VERTICES)? as usize;
            let body = &words[4..];
            if body.len() != count * fvf.words {
                return Err(Error::BadLength);
            }
            (Vertices::Inline(body), Indices::None)
        }
        DRAW_INDEXED => {
            let vertex_words = at_most(words[3], DRAW_VERTICES)? as usize * fvf.words;
            let count = at_most(words[4], DRAW_INDICES)?;
            let body = &words[5..];
            if body.len() != vertex_words + count.div_ceil(2) as usize {
                return Err(Error::BadLength);
            }
            let (vertices, indices) = body.split_at(vertex_words);
            (
                Vertices::Inline(vertices),
                Indices::Inline {
                    words: indices,
                    count,
                },
            )
        }
        DRAW_BUFFER => {
            let stride = stride(words[3])?;
            let count = at_most(words[5], DRAW_VERTICES)?;
            (buffer(words[4], stride, count)?, Indices::None)
        }
        _ => {
            let stride = stride(words[3])?;
            let vertex_count = at_most(words[5], DRAW_VERTICES)?;
            let count = at_most(words[7], DRAW_INDICES)?;
            let body = &words[8..];
            let indices = if words[6] == NONE {
                if body.len() != count.div_ceil(2) as usize {
                    return Err(Error::BadLength);
                }
                Indices::Inline { words: body, count }
            } else {
                if !body.is_empty() {
                    return Err(Error::BadLength);
                }
                if words[6] as u64 + 2 * count as u64 > memory as u64 {
                    return Err(Error::BadRange);
                }
                Indices::Buffer {
                    offset: words[6],
                    count,
                }
            };
            (buffer(words[4], stride, vertex_count)?, indices)
        }
    };
    Ok(Draw {
        primitive,
        fvf,
        vertices,
        indices,
    })
}

/// The state the commands of level 1 set.
#[derive(Clone, Debug, PartialEq)]
pub struct Level1 {
    /// The render states, by number. Numbers no state has stay 0.
    pub render: [u32; RENDER_STATES],
    /// The stage states of each stage, by number.
    pub stages: [[u32; STAGE_STATES]; STAGES],
    pub transforms: [[f32; 16]; TRANSFORMS],
    pub viewport: Viewport,
    pub scissor_on: bool,
    /// Left, top, width and height.
    pub scissor: [u32; 4],
    pub material: Material,
    /// The material of a triangle's back, where both sides are lit:
    /// `SET_MATERIAL`'s too, until `SET_BACK_MATERIAL` gives another.
    pub material_back: Material,
    /// The ambient light's red, green and blue: `AMBIENT`'s channels,
    /// or `SET_AMBIENT`'s numbers, whichever came last.
    pub ambient: [f32; 3],
    pub lights: [Light; LIGHTS],
    /// Bit n: light n is on.
    pub lights_on: u32,
    pub clip_planes: [[f32; 4]; CLIP_PLANES],
    pub target: Option<Target>,
    /// The textures defined, by handle.
    pub textures: BTreeMap<u32, Texture>,
    /// The state as the renderer draws with it, kept from one draw to
    /// the next while no command changes the state.
    pub lowered: Lowered,
    /// The handle of each stage's texture, 0 for none.
    pub bound: [u32; STAGES],
}

crate::state_fields!(Level1 {
    render,
    stages,
    transforms,
    viewport,
    scissor_on,
    scissor,
    material,
    lights,
    lights_on,
    clip_planes,
    target,
    textures,
    bound,
    lowered,
    material_back,
    ambient,
});

impl Default for Level1 {
    /// The state after a reset, and after a write to `LEVEL`.
    fn default() -> Self {
        let mut render = [0; RENDER_STATES];
        for def in states::RENDER {
            render[def.id as usize] = def.reset;
        }
        let mut stages = [[0; STAGE_STATES]; STAGES];
        for (stage, values) in stages.iter_mut().enumerate() {
            for def in states::STAGE {
                values[def.id as usize] = states::stage_reset(def, stage);
            }
        }
        Level1 {
            render,
            stages,
            transforms: [IDENTITY; TRANSFORMS],
            viewport: Viewport::default(),
            scissor_on: false,
            scissor: [0; 4],
            material: Material::default(),
            material_back: Material::default(),
            ambient: [0.0; 3],
            lights: [Light::default(); LIGHTS],
            lights_on: 0,
            clip_planes: [[0.0; 4]; CLIP_PLANES],
            target: None,
            textures: BTreeMap::new(),
            bound: [0; STAGES],
            lowered: Lowered::default(),
        }
    }
}

impl Level1 {
    /// A render state's value.
    pub fn state(&self, id: u32) -> u32 {
        self.render[id as usize]
    }

    /// A render state's value, of a state that holds a number.
    pub fn state_f(&self, id: u32) -> f32 {
        f32::from_bits(self.render[id as usize])
    }

    /// A stage state's value.
    pub fn stage(&self, stage: usize, id: u32) -> u32 {
        self.stages[stage][id as usize]
    }

    /// The texture of `stage`, if it has one.
    pub fn texture(&self, stage: usize) -> Option<&Texture> {
        self.textures.get(&self.bound[stage])
    }

    /// Carry out `command` on the state. The two commands that write
    /// card memory are the card's: it hands a draw to its renderer, and
    /// writes a `CLEAR` where `Level1::clear` says, on the host or the
    /// processor (`ToadForce::execute`).
    pub fn apply(&mut self, command: Command) -> Result<(), Error> {
        // `CLEAR` leaves the state as it is, and a frame starts with one.
        // A matrix, a material or a light is read by transform and
        // lighting alone, and a program sets them between most draws.
        if command.sets_state() && !command.sets_geometry_only() {
            self.lowered.forget();
        }
        match command {
            Command::Draw(_) | Command::Clear { .. } => {}
            Command::RenderState(pairs) => {
                for pair in pairs.as_chunks::<2>().0 {
                    let state = &mut self.render[pair[0] as usize];
                    self.lowered.changing(None, pair[0], *state, pair[1]);
                    *state = pair[1];
                    if pair[0] == states::RS_AMBIENT {
                        let [r, g, b, _] = super::raster::geometry::colour(pair[1]);
                        self.ambient = [r, g, b];
                    }
                }
            }
            Command::StageState { stage, pairs } => {
                for pair in pairs.as_chunks::<2>().0 {
                    let state = &mut self.stages[stage][pair[0] as usize];
                    self.lowered.changing(Some(stage), pair[0], *state, pair[1]);
                    *state = pair[1];
                }
            }
            Command::Transform { which, matrix } => self.transforms[which] = matrix,
            Command::Viewport(viewport) => self.viewport = viewport,
            Command::Scissor { enable, rect } => {
                self.scissor_on = enable;
                self.scissor = rect;
            }
            Command::Material(material) => {
                self.material = material;
                self.material_back = material;
            }
            Command::BackMaterial(material) => self.material_back = material,
            Command::Ambient(ambient) => self.ambient = ambient,
            Command::Light { slot, light } => self.lights[slot] = light,
            Command::EnableLight { slot, on } => {
                // A light that was never set has nothing to shine with.
                if on && self.lights[slot].kind == 0 {
                    return Err(Error::BadState);
                }
                self.lights_on = self.lights_on & !(1 << slot) | (on as u32) << slot;
            }
            Command::ClipPlane { index, plane } => self.clip_planes[index] = plane,
            Command::RenderTarget(target) => self.target = target,
            Command::DefineTexture {
                handle,
                format,
                width,
                height,
                levels,
                cube,
                palette,
                key,
                images,
            } => {
                let texture = Texture {
                    format,
                    width,
                    height,
                    levels,
                    cube,
                    palette,
                    key,
                    images: images
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|i| (i[0], i[1]))
                        .collect(),
                };
                self.textures.insert(handle, texture);
            }
            Command::FreeTexture(handle) => {
                self.textures.remove(&handle).ok_or(Error::BadHandle)?;
                for bound in &mut self.bound {
                    if *bound == handle {
                        *bound = 0;
                    }
                }
            }
            Command::SetTexture { stage, handle } => {
                if handle != 0 && !self.textures.contains_key(&handle) {
                    return Err(Error::BadHandle);
                }
                self.bound[stage] = handle;
            }
        }
        Ok(())
    }

    /// What a `CLEAR` writes: the rectangles of the render target, and
    /// for each buffer a flag names (the colour buffer, the depth
    /// buffer) the pixel value and the bits of a pixel it replaces
    /// (`gpu::Clear`).
    #[allow(clippy::type_complexity)]
    pub fn clear(
        &self,
        flags: u32,
        colour: u32,
        z: f32,
        stencil: u32,
        rects: &[u32],
    ) -> Result<(Vec<Rect>, Vec<(Surface, u32, u32)>), Error> {
        // Without a target there is nothing to check the rectangles
        // against. With one, ranges come before the state, as chapter 5
        // orders them.
        let target = self.target.ok_or(Error::BadState)?;
        let whole = [0, 0, target.colour.width, target.colour.height];
        let rects = if rects.is_empty() { &whole } else { rects };
        let rects: Vec<Rect> = rects
            .as_chunks::<4>()
            .0
            .iter()
            .map(|r| Rect::parse(r))
            .collect();
        if !rects.iter().all(|rect| target.colour.holds(rect)) {
            return Err(Error::BadRange);
        }
        let depth = target.depth_surface();
        let has_stencil = depth.is_some_and(|d| d.format == Format::D24S8);
        // A buffer the target lacks can't be cleared.
        if flags & CLEAR_DEPTH != 0 && depth.is_none() || flags & CLEAR_STENCIL != 0 && !has_stencil
        {
            return Err(Error::BadState);
        }
        let mut buffers = Vec::new();
        if flags & CLEAR_COLOUR != 0 {
            let format = target.colour.format;
            buffers.push((target.colour, format.pack(colour), 0xFFFF_FFFF));
        }
        if let Some(depth) = depth.filter(|_| flags & (CLEAR_DEPTH | CLEAR_STENCIL) != 0) {
            // The bits of a depth pixel each flag writes.
            let (value, mask) = depth_bits(depth.format, flags, z, stencil);
            buffers.push((depth, value, mask));
        }
        Ok((rects, buffers))
    }
}

/// A depth from 0 to 1 as a depth buffer of `format` stores it: rounded
/// to the nearest of its steps.
pub fn depth_value(format: Format, z: f32) -> u32 {
    let steps = if format == Format::D16 {
        0xFFFF
    } else {
        0xFF_FFFF
    };
    (z as f64 * steps as f64).round() as u32
}

/// `depth_value` of a `z` from 0 to 1, as the depth test computes it for
/// each pixel. `round` is a call into the C library on hosts without a
/// rounding instruction; here the depth is rounded by adding a half and
/// cutting off the fraction, which is the same: z times the steps is exact
/// in double precision (24 bits of z times at most 24 of the steps), and so
/// is that plus a half for every product of a half and above, while a
/// product below a half stays below 1 when a half is added.
///
/// That half is `round`, less the steps a depth bias brings the pixel
/// nearer, so a part of a step counts too. A depth below 0 or one that is
/// no number is 0, as the cast gives it, and one past the range is the
/// farthest.
#[inline]
pub fn depth_value_unit(format: Format, z: f32, round: f64) -> u32 {
    let steps = if format == Format::D16 {
        0xFFFF
    } else {
        0xFF_FFFF
    };
    ((z as f64 * steps as f64 + round) as u32).min(steps)
}

/// What `CLEAR` writes to a pixel of a depth buffer of `format`, and
/// the bits of the pixel it writes.
fn depth_bits(format: Format, flags: u32, z: f32, stencil: u32) -> (u32, u32) {
    let depth = depth_value(format, z);
    if format == Format::D16 {
        return (depth, 0xFFFF);
    }
    let (mut value, mut mask) = (0, 0);
    if flags & CLEAR_DEPTH != 0 {
        value |= depth << 8;
        mask |= 0xFFFF_FF00;
    }
    if flags & CLEAR_STENCIL != 0 {
        value |= stencil;
        mask |= 0xFF;
    }
    // The unused byte of `D24X8` is written with the depth.
    if format == Format::D24X8 {
        mask = 0xFFFF_FFFF;
    }
    (value, mask)
}

/// The words of level 1's commands, for the emulator's own drivers and
/// the tests.
pub mod encode {
    use super::super::command::header;
    use super::*;

    pub fn render_state(out: &mut Vec<u32>, pairs: &[(u32, u32)]) {
        out.push(header(SET_RENDER_STATE, 1 + 2 * pairs.len()));
        out.extend(pairs.iter().flat_map(|&(id, value)| [id, value]));
    }

    pub fn stage_state(out: &mut Vec<u32>, stage: u32, pairs: &[(u32, u32)]) {
        out.extend([header(SET_STAGE_STATE, 2 + 2 * pairs.len()), stage]);
        out.extend(pairs.iter().flat_map(|&(id, value)| [id, value]));
    }

    pub fn transform(out: &mut Vec<u32>, which: u32, matrix: &[f32; 16]) {
        out.extend([header(SET_TRANSFORM, 18), which]);
        out.extend(matrix.iter().map(|v| v.to_bits()));
    }

    pub fn viewport(out: &mut Vec<u32>, v: &Viewport) {
        let (min_z, max_z) = (v.min_z.to_bits(), v.max_z.to_bits());
        out.extend([header(SET_VIEWPORT, 7), v.x, v.y, v.width, v.height]);
        out.extend([min_z, max_z]);
    }

    pub fn scissor(out: &mut Vec<u32>, enable: bool, rect: [u32; 4]) {
        out.extend([header(SET_SCISSOR, 6), enable as u32]);
        out.extend(rect);
    }

    pub fn material(out: &mut Vec<u32>, m: &Material) {
        out.push(header(SET_MATERIAL, 18));
        let colours = [m.diffuse, m.ambient, m.specular, m.emissive];
        out.extend(colours.iter().flatten().map(|v| v.to_bits()));
        out.push(m.power.to_bits());
    }

    pub fn back_material(out: &mut Vec<u32>, m: &Material) {
        let at = out.len();
        material(out, m);
        out[at] = header(SET_BACK_MATERIAL, 18);
    }

    pub fn ambient(out: &mut Vec<u32>, ambient: &[f32; 3]) {
        out.push(header(SET_AMBIENT, 4));
        out.extend(ambient.map(f32::to_bits));
    }

    pub fn light(out: &mut Vec<u32>, slot: u32, l: &Light) {
        out.extend([header(SET_LIGHT, 29), slot, l.kind]);
        let colours = [l.diffuse, l.specular, l.ambient];
        out.extend(colours.iter().flatten().map(|v| v.to_bits()));
        let vectors = [l.position, l.direction];
        out.extend(vectors.iter().flatten().map(|v| v.to_bits()));
        out.extend([l.range, l.falloff].map(f32::to_bits));
        out.extend(l.attenuation.map(f32::to_bits));
        out.extend([l.theta, l.phi].map(f32::to_bits));
        out.push(l.models());
    }

    pub fn enable_light(out: &mut Vec<u32>, slot: u32, on: bool) {
        out.extend([header(ENABLE_LIGHT, 3), slot, on as u32]);
    }

    pub fn clip_plane(out: &mut Vec<u32>, index: u32, plane: &[f32; 4]) {
        out.extend([header(SET_CLIP_PLANE, 6), index]);
        out.extend(plane.map(f32::to_bits));
    }

    pub fn render_target(out: &mut Vec<u32>, target: Option<&Target>) {
        out.push(header(SET_RENDER_TARGET, 9));
        let Some(target) = target else {
            out.extend([0, 0, 0, 0, NONE, 0, NONE, 0]);
            return;
        };
        let c = &target.colour;
        out.extend([c.offset, c.pitch, c.width, c.height, c.format.code()]);
        match target.depth {
            Some(depth) => out.extend([depth.offset, depth.format.code(), depth.pitch]),
            None => out.extend([0, NONE, 0]),
        }
    }

    pub fn clear(
        out: &mut Vec<u32>,
        flags: u32,
        colour: u32,
        z: f32,
        stencil: u32,
        rects: &[Rect],
    ) {
        out.push(header(CLEAR, 5 + 4 * rects.len()));
        out.extend([flags, colour, z.to_bits(), stencil]);
        for r in rects {
            out.extend([r.left, r.top, r.width, r.height]);
        }
    }

    pub fn define_texture(out: &mut Vec<u32>, handle: u32, t: &Texture) {
        out.push(header(DEFINE_TEXTURE, 9 + 2 * t.images.len()));
        let cube = if t.cube { TEXTURE_CUBE } else { 0 };
        let keyed = if t.key.is_some() { TEXTURE_KEYED } else { 0 };
        out.extend([handle, t.format.code(), t.width, t.height, t.levels]);
        out.extend([cube | keyed, t.palette.unwrap_or(NONE), t.key.unwrap_or(0)]);
        out.extend(t.images.iter().flat_map(|&(offset, pitch)| [offset, pitch]));
    }

    pub fn free_texture(out: &mut Vec<u32>, handle: u32) {
        out.extend([header(FREE_TEXTURE, 2), handle]);
    }

    /// `DRAW` of the vertices in `vertices`, laid out as `fvf`.
    pub fn draw(out: &mut Vec<u32>, primitive: u32, fvf: u32, count: u32, vertices: &[u32]) {
        out.extend([header(DRAW, 4 + vertices.len()), primitive, fvf, count]);
        out.extend(vertices);
    }

    /// 16-bit indices, two to a word.
    pub fn indices(out: &mut Vec<u32>, indices: &[u16]) {
        out.extend(
            indices
                .chunks(2)
                .map(|pair| pair[0] as u32 | (pair.get(1).copied().unwrap_or(0) as u32) << 16),
        );
    }

    pub fn draw_indexed(
        out: &mut Vec<u32>,
        primitive: u32,
        fvf: u32,
        count: u32,
        vertices: &[u32],
        index: &[u16],
    ) {
        let len = 5 + vertices.len() + index.len().div_ceil(2);
        out.extend([header(DRAW_INDEXED, len), primitive, fvf, count]);
        out.push(index.len() as u32);
        out.extend(vertices);
        indices(out, index);
    }

    pub fn draw_buffer(
        out: &mut Vec<u32>,
        primitive: u32,
        fvf: u32,
        stride: u32,
        offset: u32,
        count: u32,
    ) {
        out.extend([
            header(DRAW_BUFFER, 6),
            primitive,
            fvf,
            stride,
            offset,
            count,
        ]);
    }

    /// `DRAW_BUFFER_INDEXED` with its indices in card memory at
    /// `Ok(offset)`, `count` of them, or in the command.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_buffer_indexed(
        out: &mut Vec<u32>,
        primitive: u32,
        fvf: u32,
        stride: u32,
        offset: u32,
        vertices: u32,
        index: Result<(u32, u32), &[u16]>,
    ) {
        let inline = index.err().unwrap_or(&[]);
        let len = 8 + inline.len().div_ceil(2);
        out.extend([header(DRAW_BUFFER_INDEXED, len), primitive, fvf, stride]);
        out.extend([offset, vertices]);
        match index {
            Ok((at, count)) => out.extend([at, count]),
            Err(inline) => out.extend([NONE, inline.len() as u32]),
        }
        indices(out, inline);
    }

    pub fn set_texture(out: &mut Vec<u32>, stage: u32, handle: u32) {
        out.extend([header(SET_TEXTURE, 3), stage, handle]);
    }
}

#[cfg(test)]
mod tests;
