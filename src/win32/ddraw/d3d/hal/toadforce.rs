//! The HAL on a ToadForce (`crate::toadforce`): Direct3D's drawing as
//! the card's level 1 commands. The driver here builds the words a
//! guest's driver would put in the command ring and hands them to the
//! card (`Bus::toadforce_submit`).
//!
//! Before each batch of primitives `bind` works out the state the card
//! needs for the device and sends what differs from what it sent last:
//! the render target and its depth buffer, which are the surfaces'
//! blocks of card memory, the viewport, the render states and the stage
//! states, which the card numbers as Direct3D does, and the textures.
//! Nothing here decides how a state draws: that is the card's
//! (`docs/toadforce-spec.md`).
//!
//! A draw of vertices that aren't in screen space goes to the card as
//! the program gave it (`draw_geometry`): the card has the device's
//! matrices, lights, material and clip planes, and transforms, lights,
//! clips and culls the vertices itself. The device's map from clip
//! space to the screen, which may be Direct3D 5's viewport with its
//! own scale, is folded into the projection matrix the card gets, so
//! the card's viewport is only the rectangle it draws into.
//!
//! The card also makes each stage's texture coordinates as the
//! stage's `TEXCOORDINDEX` and `TEXTURETRANSFORMFLAGS` say, generated
//! and through the texture matrix. For the draws it keeps, the
//! pipeline makes them the same way (`pipeline::Coord`) and the screen
//! vertices carry each stage's own, with what a projected stage
//! divides them by.
//!
//! The pipeline keeps the draws the card can't take (`can_transform`):
//! blended and tweened vertices, clip status and extents the program
//! reads back, a depth range outside 0 to 1, lights and values the
//! card's commands lack, vertex fog by a w that isn't so many times z
//! (Direct3D 5's, with the camera in the projection matrix), vertex fog
//! of a Direct3D 6 device before its first world or view matrix, and
//! screen vertices, which need no transform. Execute buffers and
//! ProcessVertices are the pipeline's too. For those the pipeline has
//! transformed, lit, clipped and culled the vertices, so the card gets
//! screen vertices with the sets of texture coordinates the pipeline
//! works out, one for each of the card's four stages up to the last with
//! a texture (`Card::layout`). `Raster` collects them into `DRAW`
//! commands and hands the card all of a batch's at once, which the card
//! draws on its threads.
//!
//! A texture surface in video memory whose format and size the card
//! takes is sampled where it is: `DEFINE_TEXTURE` names the surface's
//! block and those of its mipmap levels, and the card reads them when
//! it draws, so nothing is copied and nothing goes stale. A palettized
//! one is sampled there too, as the card's `P8`, through a copy of its
//! palette in a block of video memory, one block for each set of
//! entries it was drawn with (`paletted`). Other textures (in system
//! memory, of a size that is no power of two, or in a format the card
//! lacks) are copied into blocks of video memory the HAL takes from
//! DirectDraw, as they are when the card takes their format and as
//! 8-8-8-8 otherwise. A copy is made again when its surface changed,
//! and the least recently used ones make room when video memory is
//! full.

use super::super::super::surface::{
    self, DDPF_ALPHAPIXELS, DDPF_FOURCC, DDPF_PALETTEINDEXED8, DDPF_RGB, DDPF_ZBUFFER, KEY_SRC_BLT,
    MEM_VIDEO,
};
use super::super::super::stamp::Stamped;
use super::super::super::{Format as DdFormat, current_pid, display, state};
use super::super::device::{
    Device, RS_TEXTUREMAPBLEND, TA_TEXTURE, TOP_DISABLE, TOP_SELECTARG1, TSS_ALPHAARG1,
    TSS_ALPHAOP, TSS_COLOROP,
};
use super::super::draw::Range;
use super::super::pipeline::{
    self, Blend, FogBy, Layout, Matrix, Rasterizer, SHADE_FLAT, ScreenVertex, Setup, Vertex,
    ViewMap,
};
use super::{Description, Fill};
use crate::cpu::Cpu;
use crate::toadforce::command::header;
use crate::toadforce::format::{Format, Rect, Surface as CardSurface};
use crate::toadforce::level1::states::{self, Def};
use crate::toadforce::level1::{
    self, CLIP_PLANES, Depth, LIGHTS, Light, Material, TRANSFORMS, Target, Texture, Viewport,
    encode,
};
use crate::toadforce::raster::pipeline::{Bias, depth_steps, is_mark, slope_share};
use crate::toadforce::{caps, regs};
use crate::win32::screen;
use std::collections::HashMap;

mod direct;
pub use direct::Source;

/// The textures a draw has at once: the card's four
/// (`caps::TEXTURES_AT_ONCE`), which are the stages whose texture
/// coordinates the pipeline gives a screen vertex.
pub const UNITS: u32 = caps::TEXTURES_AT_ONCE;
const _: () = assert!(UNITS as usize == pipeline::SCREEN_STAGES);

/// The band the pipeline clips what the card draws to. The card takes
/// positions to 32768 pixels either side of 0.
pub const VERTEX_BAND: [f32; 4] = [-16384.0, -16384.0, 16384.0, 16384.0];

/// The lights the card transforms and lights vertices with at once.
pub const TNL_LIGHTS: u32 = caps::LIGHTS;

/// The vertex layout of a `DRAW` without texture coordinates:
/// position with 1 / w, diffuse and specular colour.
const FVF: u32 = 0x004 | 0x040 | 0x080;
const VERTEX_WORDS: usize = 6;

/// Whether the device `d`'s stage `stage` is one of the first, whose
/// coordinates the pipeline gives a screen vertex, and they are
/// projected.
fn projected(d: &Device, stage: u32) -> bool {
    stage < UNITS
        && d.stage(stage, states::TSS_TEXTURETRANSFORMFLAGS) & pipeline::TTFF_PROJECTED != 0
}

const DDPF_ALPHA: u32 = 0x2;
const DDPF_STENCILBUFFER: u32 = 0x4000;
const DDPF_LUMINANCE: u32 = 0x2_0000;
const DDPF_BUMPLUMINANCE: u32 = 0x4_0000;
const DDPF_BUMPDUDV: u32 = 0x8_0000;

/// A copy of a texture in card memory: the surface it is of and its
/// uniqueness value then, what kind of copy it is (`variant`), its
/// block of video memory, when it was last drawn with, and the copy as
/// the card's commands name it.
#[derive(Clone, Debug, Default)]
pub struct Cached {
    pub surface: u32,
    pub uniqueness: u32,
    pub variant: u32,
    pub start: u32,
    pub used: u32,
    pub texture: Texture,
}

crate::state_fields!(Cached {
    surface,
    uniqueness,
    variant,
    start,
    used,
    texture
});

/// The HAL's copies in the order they were made, with the places of
/// each surface's copies among them. A game keeps hundreds of copies,
/// and every draw looks up those of its textures: by the surface, it
/// doesn't go through all of them. A saved state has the copies alone.
#[derive(Clone, Debug, Default)]
pub struct Copies {
    list: Vec<Cached>,
    /// For each surface with copies, their places in `list`, in order.
    by_surface: HashMap<u32, Vec<usize>>,
}

impl Copies {
    /// The places of the copies of the surface `id`, in order.
    fn of(&self, id: u32) -> &[usize] {
        self.by_surface.get(&id).map_or(&[], Vec::as_slice)
    }

    fn push(&mut self, copy: Cached) {
        let place = self.list.len();
        self.by_surface.entry(copy.surface).or_default().push(place);
        self.list.push(copy);
    }

    /// Take out the copies `gone` picks, keeping the others in order.
    /// `cached` asks for a surface's old copies before it makes a new
    /// one, and a texture copied for the first time has none: a call
    /// that takes none leaves the places as they are.
    fn take(&mut self, gone: impl Fn(&Cached) -> bool) -> Vec<Cached> {
        let taken: Vec<Cached> = self.list.extract_if(.., |c| gone(c)).collect();
        if !taken.is_empty() {
            self.index();
        }
        taken
    }

    fn clear(&mut self) {
        self.list.clear();
        self.by_surface.clear();
    }

    /// The places of the copies in `list`. A surface's list of places is
    /// emptied and filled again, so that letting a copy go doesn't make
    /// every other surface's list anew.
    fn index(&mut self) {
        for places in self.by_surface.values_mut() {
            places.clear();
        }
        for (place, copy) in self.list.iter().enumerate() {
            self.by_surface.entry(copy.surface).or_default().push(place);
        }
        self.by_surface.retain(|_, places| !places.is_empty());
    }
}

impl crate::savestate::State for Copies {
    fn save(&self, w: &mut crate::savestate::Writer) {
        self.list.save(w);
    }

    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        self.list.load(r)?;
        self.index();
        Ok(())
    }
}

/// What the HAL keeps between draws.
#[derive(Clone, Debug, Default)]
pub struct Hal {
    /// The process whose devices draw: the copies are in its video
    /// memory.
    pub pid: u32,
    pub textures: Copies,
    /// A count of binds, for the least recently used copy.
    pub clock: u32,
    /// What the card has of the HAL's state, as far as the HAL knows,
    /// and the last bind while the card's state is still that bind's.
    pub told: told::Told,
    /// Binds, and those of them that found the card's state to be the
    /// one kept and sent nothing.
    pub binds: [u64; 2],
    /// The `Undrawn` reasons logged so far, one bit each.
    pub logged: u32,
    /// The textures in place the card was last found to take
    /// (`in_place`): most draws bind one of them again.
    pub taken: std::collections::HashSet<Texture>,
    /// The draws of screen vertices that went from the program's
    /// memory to the card (`direct::draw`) and their vertices, and the
    /// batches the pipeline handed the card (`Raster::finish`) and the
    /// vertices of their commands.
    pub screen_draws: [u64; 4],
    /// The draws of vertices to transform by who transformed them
    /// (`draw_geometry`): the card's draws, their vertices and those of
    /// the draws that were lit, the same three for the pipeline's, and
    /// the draws the pipeline kept for a viewport's lights
    /// (`Setup::own_lights`).
    pub geometry_draws: [u64; 7],
    /// The copies made (`cached`) and their bytes, and the palettes
    /// written for textures sampled in place (`paletted`).
    pub copies: [u64; 2],
    pub palettes: u64,
    /// OpenGL's draws by where they were transformed and lit
    /// (`opengl32::tnl::count_names`).
    pub gl_draws: [u64; crate::win32::opengl32::tnl::COUNTS],
    /// The buffers of `direct::draw`.
    pub scratch: direct::Scratch,
    /// The buffers of `bind_as`, `draw_gl` and `draw_geometry`, whose
    /// contents no later call uses: a program can change its state
    /// thousands of times a second.
    pub room: Room,
}

/// `Hal::room`.
#[derive(Clone, Debug, Default)]
pub struct Room {
    /// The commands of a bind, and the states of one of them.
    words: Vec<u32>,
    pairs: Vec<(u32, u32)>,
    /// The places of a draw's vertices, as its command has them.
    places: Vec<u16>,
    named: Named,
}

crate::state_fields!(Hal {
    pid,
    textures,
    clock
} skip { told, binds, logged, taken, screen_draws, geometry_draws, copies, palettes, gl_draws, scratch, room });

/// What the card was told, kept so that its two parts can't come apart.
mod told {
    use super::{Kept, Sent};

    /// The card's state as the HAL sent it (`Sent`), and the bind that
    /// made it so (`Kept`). The second holds only while the first is
    /// that bind's: taking the state to change it drops the bind, and
    /// only a bind puts one back, so a clear, a new device or a lost
    /// card can't leave a kept bind that names a state the card no
    /// longer has. Neither is saved: after a load there is none.
    #[derive(Clone, Debug, Default)]
    pub struct Told {
        /// In a box, since each bind takes it out and puts it back, and
        /// it has over 3 KB.
        sent: Option<Box<Sent>>,
        kept: Option<Kept>,
    }

    impl Told {
        /// The card's state, to change and `put` back. None before the
        /// first draw and after a load.
        pub(super) fn take(&mut self) -> Option<Box<Sent>> {
            self.kept = None;
            self.sent.take()
        }

        /// The card has the state `sent`, as a bind left it if `kept`.
        pub(super) fn put(&mut self, sent: Box<Sent>, kept: Option<Kept>) {
            self.sent = Some(sent);
            self.kept = kept;
        }

        /// Whether the HAL told the card anything yet.
        pub(super) fn known(&self) -> bool {
            self.sent.is_some()
        }

        /// The render target the card has, as far as the HAL knows.
        pub(super) fn target(&self) -> Option<super::Target> {
            self.sent.as_ref()?.target
        }

        /// The last bind, while the card's state is its.
        pub(super) fn kept(&self) -> Option<&Kept> {
            self.kept.as_ref()
        }

        /// The kept bind names something that went: a copy's block.
        pub(super) fn drop_kept(&mut self) {
            self.kept = None;
        }
    }
}

/// OpenGL's part of the card's state for vertices the card transforms
/// and lights: what Direct3D's device has no state for, which OpenGL's
/// layer (`opengl32::tnl`) makes of its context and hands over with a
/// draw (`draw_gl`). The matrices, the fog and the texture coordinates
/// are the device's, as for Direct3D's draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gl {
    /// The render states of `GEOMETRY` OpenGL sets, by number: those
    /// of lighting, and the vertex a flat primitive takes its colour
    /// from. One it doesn't name is the device's.
    pub states: Vec<(u32, u32)>,
    /// The lights and materials, with GL_LIGHTING on.
    pub lighting: Option<GlLighting>,
}

/// OpenGL's lights and materials as the card has them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlLighting {
    /// The front material, and the back one with two-sided lighting.
    pub material: Material,
    pub back: Option<Material>,
    /// The scene's ambient light: red, green and blue.
    pub ambient: [f32; 3],
    /// The lights that are on, which take the card's first slots.
    pub lights: Vec<Light>,
}

crate::state_fields!(Gl { states, lighting });
crate::state_fields!(GlLighting {
    material,
    back,
    ambient,
    lights
});

impl Gl {
    /// The value OpenGL gives the render state `id`, if it sets it.
    fn state(&self, id: u32) -> Option<u32> {
        self.states.iter().find(|s| s.0 == id).map(|s| s.1)
    }
}

/// A bind and what it was made from. A draw whose device, surfaces
/// and setup are these again finds the card in the state this bind
/// left, and has nothing to send (`kept`).
#[derive(Clone, Debug)]
pub struct Kept {
    /// The stamps of the device's states (`Device::stamp`) and of
    /// DirectDraw's objects (`State::objects`).
    device: u64,
    objects: u64,
    /// The process that drew.
    pid: u32,
    /// Whether the card transforms the vertices.
    lit: bool,
    /// What a bind takes from the pipeline's setup for screen vertices:
    /// the viewport, and what table fog goes by (`RS_FOG_BY_W`).
    view_map: ViewMap,
    by_w: bool,
    /// The whole setup, for vertices the card transforms, and
    /// OpenGL's part of their state.
    setup: Option<Box<Setup>>,
    gl: Option<Box<Gl>>,
    /// The textures the card has copies of, and what `stamp` gave for
    /// each: the pixels a copy is of change without the objects' stamp
    /// (`State::surface_drawn`). 0 is no surface.
    copies: [(u32, u32); UNITS as usize],
    /// The textures sampled in place through a palette's block
    /// (`paletted`), and the block's start. 0 is no surface.
    palettes: [(u32, u32); UNITS as usize],
    card: Card,
}

/// Whether a kept bind is checked by binding again: the bind must then
/// send nothing and give the same `Card`. In debug builds, which the
/// tests are, so that every draw of every test checks that no input of
/// a bind changes without its stamp.
const CHECK_KEPT: bool = cfg!(debug_assertions);

/// What `stamp` gives for the surface `id` now, 0 for none.
fn stamp_of(st: &super::super::super::State, id: u32) -> u32 {
    st.surface(id).map_or(0, |s| stamp(st, s))
}

/// The kept bind's `Card`, if the card's state is still that bind's and
/// a bind of `d` with `setup` would be made from the same: the device
/// and the objects have its stamps, the copies' surfaces their pixels,
/// and the setup's parts a bind reads are equal.
fn kept(cpu: &mut Cpu, d: &Device, setup: &Setup, lit: bool, gl: Option<&Gl>) -> Option<Card> {
    if cpu.bus.toadforce.as_ref().map_or(0, |card| card.level()) != 1 {
        return None;
    }
    let pid = current_pid(cpu);
    let st = &*state(cpu);
    let k = st.hal_toadforce.told.kept()?;
    let same = k.device == d.stamp()
        && k.objects == Stamped::stamp(&st.objects)
        && k.pid == pid
        && k.lit == lit
        && k.view_map == setup.view_map
        && k.by_w == d.fog_by_w(&setup.projection)
        && (!lit || k.setup.as_deref() == Some(setup))
        && k.gl.as_deref() == gl
        && k
            .copies
            .iter()
            .all(|&(id, stamp)| id == 0 || stamp_of(st, id) == stamp);
    same.then_some(k.card)
}

/// A kept bind's draw counts as a use of the copies and the palettes'
/// blocks it draws with, as the bind it skips would have made it
/// (`cached`, `paletted`): the clock moves on and they have its time.
/// So the least recently used copy that `room` or `paletted` lets go
/// of, and the clock and times a saved state has, are the same whether
/// a draw found its bind kept or bound again, as debug builds do
/// (`CHECK_KEPT`).
fn used_again(cpu: &mut Cpu) {
    let hal = hal(cpu);
    hal.clock = hal.clock.wrapping_add(1);
    let clock = hal.clock;
    let Some(k) = hal.told.kept() else {
        return;
    };
    let (copies, palettes) = (k.copies, k.palettes);
    let textures = &mut hal.textures;
    for (id, _) in copies.into_iter().filter(|&(id, _)| id != 0) {
        // A surface in two stages has its copy marked twice, to the
        // same time. The blocks of its palettes (`P8`) are no copy:
        // `cached` marks only the copy.
        for &place in textures.by_surface.get(&id).into_iter().flatten() {
            let c = &mut textures.list[place];
            if c.texture.format != Format::P8 {
                c.used = clock;
            }
        }
    }
    // `paletted` marks the block of the palette it found, and none of
    // the surface's others.
    for (id, start) in palettes.into_iter().filter(|&(id, _)| id != 0) {
        for &place in textures.by_surface.get(&id).into_iter().flatten() {
            let c = &mut textures.list[place];
            if c.texture.format == Format::P8 && c.start == start {
                c.used = clock;
            }
        }
    }
}

/// The state the HAL gives the card.
#[derive(Clone, Debug, PartialEq)]
pub struct Sent {
    /// The render states of `render_states`, in its order.
    render: Vec<u32>,
    /// The stage states of `states::STAGE`, in its order, a stage after
    /// another.
    stages: Vec<u32>,
    /// What each stage's states in `stages` were made from: a bind
    /// whose stage has the same has nothing to work out or send for
    /// it (`StageInput`).
    stage_inputs: [Option<StageInput>; caps::STAGES as usize],
    target: Option<Target>,
    viewport: Viewport,
    /// The texture each unit's handle is defined as, and whether the
    /// unit's stage has it.
    textures: [Option<Texture>; UNITS as usize],
    bound: [bool; UNITS as usize],
    geometry: Geometry,
    /// `WRAP0` to `WRAP7`. They are apart from `render` so that a
    /// draw that wraps nothing, as nearly every draw does, pays one
    /// comparison for the eight of them.
    wrap: [u8; 8],
}

/// What `stage_value` makes a stage's states of: the device's 32
/// states of the stage, its Direct3D version, and the bind's
/// `diffuse_alpha` (for the first stage) and `lit`. A stage's
/// states are the same for the same input.
///
/// OpenGL's draws come with a new device stamp each (OPENGL32 joins
/// the draws of one state before they reach the HAL), so their binds
/// are never kept, but most of them change a stage or two, or none:
/// this is what lets them skip the others.
#[derive(Clone, Copy, Debug, PartialEq)]
struct StageInput {
    states: [u32; 32],
    version: u32,
    diffuse_alpha: bool,
    lit: bool,
}

impl StageInput {
    fn of(d: &Device, stage: u32, diffuse_alpha: bool, lit: bool) -> StageInput {
        StageInput {
            states: d.stage_states(stage),
            version: d.version,
            diffuse_alpha: diffuse_alpha && stage == 0,
            lit,
        }
    }
}

/// What the HAL gives the card for the vertices the card transforms
/// and lights.
#[derive(Clone, Debug, PartialEq)]
struct Geometry {
    transforms: [Matrix; TRANSFORMS],
    material: Material,
    /// The back's material: `SET_MATERIAL` sets it with the front's.
    back: Material,
    /// The ambient light's numbers, while `SET_AMBIENT` was the last to
    /// set it: a write of the `AMBIENT` state replaces them.
    ambient: Option<[f32; 3]>,
    lights: [Light; LIGHTS],
    /// Bit n: light n is on.
    on: u32,
    planes: [[f32; 4]; CLIP_PLANES],
}

impl Sent {
    /// The card after a write to `LEVEL`.
    fn reset() -> Sent {
        Sent {
            render: render_states()
                .map(|id| states::render(id).map_or(0, |def| def.reset))
                .collect(),
            stages: (0..states::STAGES)
                .flat_map(|stage| {
                    states::STAGE
                        .iter()
                        .map(move |def| states::stage_reset(def, stage))
                })
                .collect(),
            stage_inputs: [None; caps::STAGES as usize],
            target: None,
            viewport: Viewport::default(),
            textures: Default::default(),
            bound: [false; UNITS as usize],
            wrap: [0; 8],
            geometry: Geometry {
                transforms: [pipeline::IDENTITY; TRANSFORMS],
                material: Material::default(),
                back: Material::default(),
                ambient: None,
                lights: [Light::default(); LIGHTS],
                on: 0,
                planes: [[0.0; 4]; CLIP_PLANES],
            },
        }
    }
}

/// The render states of the card's transform and lighting, which a
/// draw of screen vertices leaves at their reset values.
const GEOMETRY: [u32; 18] = [
    states::RS_VERTEXBLEND,
    states::RS_RANGEFOGENABLE,
    states::RS_CLIPPING,
    states::RS_LIGHTING,
    states::RS_AMBIENT,
    states::RS_FOGVERTEXMODE,
    states::RS_COLORVERTEX,
    states::RS_LOCALVIEWER,
    states::RS_NORMALIZENORMALS,
    states::RS_DIFFUSEMATERIALSOURCE,
    states::RS_SPECULARMATERIALSOURCE,
    states::RS_AMBIENTMATERIALSOURCE,
    states::RS_EMISSIVEMATERIALSOURCE,
    states::RS_CLIPPLANEENABLE,
    states::RS_FLAT_VERTEX,
    states::RS_TWO_SIDED_LIGHTING,
    states::RS_SINGLE_COLOUR,
    states::RS_COLORVERTEX_FACES,
];

/// The render states the HAL sets: the rasteriser's, and `GEOMETRY`.
/// The others stay at their reset values.
fn render_states() -> impl Iterator<Item = u32> {
    RASTER.into_iter().chain(GEOMETRY)
}

/// The rasteriser's render states the HAL sets.
const RASTER: [u32; 41] = [
    states::RS_ZENABLE,
    states::RS_FILLMODE,
    states::RS_SHADEMODE,
    states::RS_ZWRITEENABLE,
    states::RS_ALPHATESTENABLE,
    states::RS_LASTPIXEL,
    states::RS_SRCBLEND,
    states::RS_DESTBLEND,
    states::RS_CULLMODE,
    states::RS_ZFUNC,
    states::RS_ALPHAREF,
    states::RS_ALPHAFUNC,
    states::RS_DITHERENABLE,
    states::RS_ALPHABLENDENABLE,
    states::RS_FOGENABLE,
    states::RS_SPECULARENABLE,
    states::RS_FOGCOLOR,
    states::RS_FOGTABLEMODE,
    states::RS_FOGSTART,
    states::RS_FOGEND,
    states::RS_FOGDENSITY,
    states::RS_COLORKEYENABLE,
    states::RS_ZBIAS,
    states::RS_STENCILENABLE,
    states::RS_STENCILFAIL,
    states::RS_STENCILZFAIL,
    states::RS_STENCILPASS,
    states::RS_STENCILFUNC,
    states::RS_STENCILREF,
    states::RS_STENCILMASK,
    states::RS_STENCILWRITEMASK,
    states::RS_TEXTUREFACTOR,
    states::RS_POINTSIZE,
    states::RS_POINTSIZE_MIN,
    states::RS_POINTSIZE_MAX,
    states::RS_COLORWRITEENABLE,
    states::RS_BLENDOP,
    states::RS_SLOPESCALEDEPTHBIAS,
    states::RS_DEPTHBIAS,
    states::RS_PIXEL_CENTRE,
    states::RS_FOG_BY_W,
];

/// Why the card leaves a draw, or a part of it, undone.
#[derive(Clone, Copy, Debug)]
enum Undrawn {
    /// The render target isn't a surface in card memory of a format
    /// and size the card draws into.
    Target,
    /// The depth buffer isn't one the card takes under this target.
    Depth,
    /// A texture is neither one the card samples nor one the HAL can
    /// copy.
    Texture,
}

fn hal(cpu: &mut Cpu) -> &mut Hal {
    &mut state(cpu).hal_toadforce
}

/// Log, the first time for each reason, that the card can't draw with
/// the surface `id` as the program asked.
fn undrawn(cpu: &mut Cpu, why: Undrawn, id: u32) {
    let bit = 1 << why as u32;
    if hal(cpu).logged & bit != 0 {
        return;
    }
    hal(cpu).logged |= bit;
    let (w, h, bits) = state(cpu)
        .surface(id)
        .map_or((0, 0, 0), |s| (s.width, s.height, s.format.bits));
    let what = match why {
        Undrawn::Target => format!(
            "the render target ({w}x{h}, {bits} bits) isn't one the card draws \
             into: draws into it are not drawn"
        ),
        Undrawn::Depth => format!(
            "the depth buffer ({w}x{h}, {bits} bits) isn't one the card takes: \
             draws with it are drawn without the depth test"
        ),
        Undrawn::Texture => format!(
            "a texture ({w}x{h}, {bits} bits) is neither one the card samples nor \
             one the HAL copies: draws with it are drawn without it"
        ),
    };
    cpu.bus
        .log_string(&format!("[W32] DDRAW: Direct3D HAL (ToadForce): {what}"));
}

/// Whether the display adapter is a ToadForce that has level 1.
pub fn there(cpu: &Cpu) -> bool {
    cpu.bus
        .toadforce
        .as_ref()
        .is_some_and(|card| card.level_max() >= 1)
}

// What the device reports.

/// The stage operations the card draws for a device of Direct3D
/// `version`: all of that version's but PREMODULATE. MULTIPLYADD (25)
/// and LERP (26) are Direct3D 8's: they take a third argument, which
/// a device of an older version has no state for.
pub fn can_do(op: u32, version: u32) -> bool {
    states::Kind::Op.takes(op) && (op <= 24 || version >= 8)
}

fn rgb(bits: u32, a: u32, r: u32, g: u32, b: u32) -> DdFormat {
    DdFormat {
        flags: DDPF_RGB | if a != 0 { DDPF_ALPHAPIXELS } else { 0 },
        fourcc: 0,
        bits,
        r,
        g,
        b,
        a,
    }
}

/// The texture formats, the ones a program is likeliest to want first.
fn texture_formats() -> Vec<DdFormat> {
    let fourcc = |name: &[u8; 4]| DdFormat {
        flags: DDPF_FOURCC,
        fourcc: u32::from_le_bytes(*name),
        ..DdFormat::default()
    };
    let other = |flags: u32, bits: u32, r: u32, g: u32, b: u32, a: u32| DdFormat {
        flags,
        fourcc: 0,
        bits,
        r,
        g,
        b,
        a,
    };
    vec![
        rgb(16, 0, 0xF800, 0x07E0, 0x001F),
        rgb(16, 0x8000, 0x7C00, 0x03E0, 0x001F),
        rgb(16, 0xF000, 0x0F00, 0x00F0, 0x000F),
        rgb(32, 0xFF00_0000, 0xFF_0000, 0xFF00, 0xFF),
        rgb(32, 0, 0xFF_0000, 0xFF00, 0xFF),
        rgb(16, 0, 0x7C00, 0x03E0, 0x001F),
        other(DDPF_RGB | DDPF_PALETTEINDEXED8, 8, 0, 0, 0, 0),
        fourcc(b"DXT1"),
        fourcc(b"DXT2"),
        fourcc(b"DXT3"),
        fourcc(b"DXT4"),
        fourcc(b"DXT5"),
        other(DDPF_ALPHA, 8, 0, 0, 0, 0xFF),
        other(DDPF_LUMINANCE, 8, 0xFF, 0, 0, 0),
        other(DDPF_LUMINANCE | DDPF_ALPHAPIXELS, 16, 0xFF, 0, 0, 0xFF00),
        // The bump formats: du, dv and luminance where red, green and
        // blue are.
        other(DDPF_BUMPDUDV, 16, 0xFF, 0xFF00, 0, 0),
        other(
            DDPF_BUMPDUDV | DDPF_BUMPLUMINANCE,
            16,
            0x1F,
            0x3E0,
            0xFC00,
            0,
        ),
        other(
            DDPF_BUMPDUDV | DDPF_BUMPLUMINANCE,
            32,
            0xFF,
            0xFF00,
            0xFF_0000,
            0,
        ),
    ]
}

/// The depth buffer formats: 16 bits, and 24 bits above 8 of stencil or
/// of nothing. A depth buffer's format has its stencil bits where red
/// is, its depth mask where green is and its stencil mask where blue
/// is.
fn z_formats() -> Vec<DdFormat> {
    let z = |flags: u32, bits: u32, stencil: u32, mask: u32, stencil_mask: u32| DdFormat {
        flags: DDPF_ZBUFFER | flags,
        fourcc: 0,
        bits,
        r: stencil,
        g: mask,
        b: stencil_mask,
        a: 0,
    };
    vec![
        z(0, 16, 0, 0xFFFF, 0),
        z(DDPF_STENCILBUFFER, 32, 8, 0xFFFF_FF00, 0xFF),
        z(0, 32, 0, 0xFFFF_FF00, 0),
    ]
}

/// What the device description says of the card.
pub fn description() -> Description {
    Description {
        // DDBD_16 and DDBD_32. Depth buffers aren't DDBD_24: a program
        // that picks 24 from this makes a depth buffer of 3 bytes a
        // pixel, which the card has no format for. Its 24 bits of depth
        // are in a 32-bit buffer (`z_formats`).
        target_depths: 0x400 | 0x100,
        z_depths: 0x400 | 0x100,
        texture_max: caps::TEXTURE_MAX,
        // Any ratio a texture of the largest size can have, as the
        // cards of the time with no limit reported it.
        texture_aspect: caps::TEXTURE_MAX,
        // D3DPRASTERCAPS_: anisotropic filtering, table fog by w and by
        // z. No w buffer: the card's depth is z (`RS_ZENABLE`).
        raster: 0x2_0000 | 0x10_0000 | 0x20_0000,
        // D3DPTEXTURECAPS_: cube maps, projected coordinates
        // (D3DTTFF_PROJECTED), and coordinates that aren't scaled by
        // the texture's size, which every HAL says to Direct3D 7.
        texture: super::TEXTURECAPS_CUBEMAP | 0x400 | 0x40,
        // No D3DPTEXTURECAPS_COLORKEYBLEND: the card drops a keyed
        // texel's fragment and has no blend for one
        // (D3DRENDERSTATE_COLORKEYBLENDENABLE).
        texture7: 0,
        // D3DPRASTERCAPS_COLORPERSPECTIVE: colours are interpolated
        // with perspective, as texture coordinates are.
        raster8: 0x40_0000,
        // D3DTEXOPCAPS_MULTIPLYADD and LERP.
        ops8: 0x300_0000,
        // D3DPTFILTERCAPS_: anisotropic minification and magnification,
        // and a linear filter between mipmap levels.
        filter: 0x400 | 0x400_0000 | 0x2_0000,
        // D3DPTADDRESSCAPS_: the border color.
        address: 0x8,
        // D3DPBLENDCAPS_: every factor. The destination has all but
        // the two that set both (`caps.rs`).
        blend: 0x1FFF,
        guard_band: VERTEX_BAND,
        // D3DSTENCILCAPS_: all eight operations.
        stencil: 0xFF,
        // D3DTEXOPCAPS_: operations 1 to 24 but PREMODULATE (17).
        ops: 0xFF_FFFF & !(1 << 16),
        stages: caps::STAGES,
        anisotropy: caps::ANISOTROPY_MAX,
        textures: texture_formats(),
        z_formats: z_formats(),
    }
}

/// The card's format for a render target of `f`.
fn target_format(f: &DdFormat) -> Option<Format> {
    if f.flags & DDPF_RGB == 0 || f.flags & (DDPF_PALETTEINDEXED8 | DDPF_FOURCC) != 0 {
        return None;
    }
    match (f.bits, f.r, f.g, f.b, f.a) {
        (16, 0xF800, 0x07E0, 0x001F, 0) => Some(Format::R5G6B5),
        (32, 0xFF_0000, 0xFF00, 0xFF, 0) => Some(Format::X8R8G8B8),
        (32, 0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000) => Some(Format::A8R8G8B8),
        _ => None,
    }
}

/// The card's format for a depth buffer of `f`. A 32-bit one is the
/// card's whatever masks the program gave it: programs make them with
/// depth in the low 24 bits, in the high 24 and in all 32, and the card
/// keeps its depth in the high 24 for each. Only a program that locks
/// its depth buffer could tell. A stencil is 8 bits beside 24 of depth:
/// the card has no 16-bit depth buffer with one (D15S1) and no other
/// width of it (D24X4S4), whose stencil a Clear and the stencil test
/// would otherwise take as there.
fn depth_format(f: &DdFormat) -> Option<Format> {
    if f.flags & DDPF_ZBUFFER == 0 {
        return None;
    }
    let stencil = f.flags & DDPF_STENCILBUFFER != 0;
    match f.bits {
        16 if !stencil => Some(Format::D16),
        32 if stencil => (f.r == 8).then_some(Format::D24S8),
        32 => Some(Format::D24X8),
        _ => None,
    }
}

/// Whether a surface of `format` can be a render target of the card: in
/// video memory, and 5-6-5 or 8-8-8 with or without alpha.
pub fn takes_target(format: &DdFormat, video: bool) -> bool {
    video && target_format(format).is_some()
}

pub fn takes_depth(format: &DdFormat, video: bool) -> bool {
    video && depth_format(format).is_some()
}

/// The card's format for a texture of `f`, if it samples one.
fn texture_format(f: &DdFormat) -> Option<Format> {
    if f.flags & DDPF_FOURCC != 0 {
        return match &f.fourcc.to_le_bytes() {
            b"DXT1" => Some(Format::DXT1),
            b"DXT2" => Some(Format::DXT2),
            b"DXT3" => Some(Format::DXT3),
            b"DXT4" => Some(Format::DXT4),
            b"DXT5" => Some(Format::DXT5),
            _ => None,
        };
    }
    if f.flags & DDPF_BUMPDUDV != 0 {
        return match (f.bits, f.r, f.g, f.b) {
            (16, 0xFF, 0xFF00, 0) => Some(Format::V8U8),
            (16, 0x1F, 0x3E0, 0xFC00) => Some(Format::L6V5U5),
            (32, 0xFF, 0xFF00, 0xFF_0000) => Some(Format::X8L8V8U8),
            _ => None,
        };
    }
    if f.flags & DDPF_LUMINANCE != 0 {
        return match (f.bits, f.r, f.a) {
            (8, 0xFF, 0) => Some(Format::L8),
            (16, 0xFF, 0xFF00) => Some(Format::A8L8),
            _ => None,
        };
    }
    if f.flags & DDPF_PALETTEINDEXED8 != 0 {
        // A palette is DirectDraw's object, which the card can't read:
        // `paletted` gives the card a copy of it.
        return None;
    }
    if f.flags & DDPF_RGB == 0 {
        return (f.flags & DDPF_ALPHA != 0 && f.bits == 8).then_some(Format::A8);
    }
    match (f.bits, f.r, f.g, f.b, f.a) {
        (16, 0xF800, 0x07E0, 0x001F, 0) => Some(Format::R5G6B5),
        (16, 0x7C00, 0x03E0, 0x001F, 0) => Some(Format::X1R5G5B5),
        (16, 0x7C00, 0x03E0, 0x001F, 0x8000) => Some(Format::A1R5G5B5),
        (16, 0x0F00, 0x00F0, 0x000F, 0xF000) => Some(Format::A4R4G4B4),
        (32, 0xFF_0000, 0xFF00, 0xFF, 0) => Some(Format::X8R8G8B8),
        (32, 0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000) => Some(Format::A8R8G8B8),
        _ => None,
    }
}

// The card's state.

/// Hand the card the commands in `words`.
fn submit(cpu: &mut Cpu, words: &[u32]) {
    if !words.is_empty() {
        cpu.bus.toadforce_submit(words);
    }
}

/// What the HAL knows the card to have, with the card at level 1: a
/// card at another level, or one the HAL knows nothing of, starts from
/// the level's defaults.
fn sent(cpu: &mut Cpu) -> Box<Sent> {
    let level = cpu.bus.toadforce.as_ref().map_or(0, |card| card.level());
    match hal(cpu).told.take() {
        Some(sent) if level == 1 => sent,
        _ => {
            cpu.bus.toadforce_register_write(regs::LEVEL, 1);
            Box::new(Sent::reset())
        }
    }
}

/// The surface `id` in card memory: where it is and its pitch.
fn in_card(cpu: &mut Cpu, id: u32) -> Option<(u32, u32)> {
    let s = state(cpu).surface(id)?;
    (s.memory == MEM_VIDEO && !s.lost.get()).then_some((s.bits, s.pitch))
}

/// What `ZBIAS` takes from the depth of a triangle's edges and corners, for
/// a device that draws into a depth buffer (`Setup::vertex_bias`): the steps
/// of the buffer and the share of the slope that the card takes from a
/// filled triangle (`DrawState::bias`).
pub fn edge_bias(cpu: &mut Cpu, d: &Device) -> (f32, f32) {
    let depth = super::super::device::depth_buffer(cpu, d)
        .and_then(|z| depth_format(&state(cpu).surface(z)?.format));
    if depth.is_none() {
        return (0.0, 0.0);
    }
    let (z_bias, [slopes, range]) = depth_biases(d, depth);
    let bias = Bias::new(z_bias, slopes, range, depth, draws_marks(d));
    (bias.range as f32, bias.slopes)
}

/// Whether the device's draws are of marks on a surface (`is_mark`), where
/// it has a depth buffer.
fn draws_marks(d: &Device) -> bool {
    let writes = d.state(states::RS_ZENABLE) != 0 && d.state(states::RS_ZWRITEENABLE) != 0;
    is_mark(writes, d.state(states::RS_ZFUNC))
}

/// The card's `ZBIAS`, and its `SLOPESCALEDEPTHBIAS` and `DEPTHBIAS`, for
/// the device `d` with a depth buffer of `depth`.
///
/// OpenGL's polygon offset goes to the last two, with its units as steps of
/// the buffer. What a Direct3D program writes to their numbers does
/// nothing: Direct3D 7 has neither state (`fixtures/probe-d3d7-zbias`), and
/// the device of version 9 has no capability for them. A `ZBIAS` past 16
/// counts on there, and goes to them too, by the rule of one up to 16 on
/// this card. FFFFFFFFh hides every triangle there, as the largest bias
/// would, since that GPU drops what goes past the near end. 3dfx's driver
/// takes FFFFFFFEh for -2, away from the eye
/// (`fixtures/probe-voodoo3-zbias`), and so is every value with the top bit
/// set taken here, which is the card's own choice.
fn depth_biases(d: &Device, depth: Option<Format>) -> (u32, [f32; 2]) {
    let range = |steps: f64| (steps / depth_steps(depth)) as f32;
    if d.opengl {
        let [factor, units] = [states::RS_SLOPESCALEDEPTHBIAS, states::RS_DEPTHBIAS]
            .map(|s| f32::from_bits(d.state(s)));
        return (0, [factor, range(units as f64)]);
    }
    let z_bias = d.state(states::RS_ZBIAS);
    if z_bias <= 16 {
        return (z_bias, [0.0; 2]);
    }
    let nearer = z_bias as i32;
    let slopes = slope_share(nearer as f32, draws_marks(d));
    (0, [0.0 - slopes, range(-(nearer as f64))])
}

/// The device's render target as the card takes it, with the depth
/// buffer if the card takes that too. None when the card can't draw
/// into the target.
fn target(cpu: &mut Cpu, d: &Device) -> Option<Target> {
    let memory = screen::memory_size(cpu);
    let colour = in_card(cpu, d.target).and_then(|(at, pitch)| {
        let s = state(cpu).surface(d.target)?;
        let format = target_format(&s.format)?;
        let words = [at, pitch, s.width, s.height, format.code()];
        CardSurface::parse(&words, caps::TARGET_FORMATS, memory).ok()
    });
    let Some(colour) = colour.filter(|c| c.width.max(c.height) <= caps::TARGET_MAX) else {
        undrawn(cpu, Undrawn::Target, d.target);
        return None;
    };
    let mut target = Target {
        colour,
        depth: None,
    };
    // The target the card has took the checks below when it was set,
    // and takes them again, as they look at nothing but the target and
    // the card's memory, whose size doesn't change. Debug builds check
    // it (`CHECK_KEPT`).
    let had = hal(cpu).told.target();
    let z = super::super::device::depth_buffer(cpu, d);
    if z.is_none() && had == Some(target) && !CHECK_KEPT {
        return Some(target);
    }
    if let Some(z) = z {
        let depth = in_card(cpu, z).and_then(|(offset, pitch)| {
            let s = state(cpu).surface(z)?;
            let format = depth_format(&s.format)?;
            (s.width >= colour.width && s.height >= colour.height).then_some(Depth {
                offset,
                pitch,
                format,
            })
        });
        let with = Target { depth, ..target };
        if depth.is_some() && had == Some(with) && !CHECK_KEPT {
            return Some(with);
        }
        // The card has the last word on what it takes.
        let taken = depth.is_some() && takes(cpu, |w| encode::render_target(w, Some(&with)));
        // `CHECK_KEPT`: the card takes the target it has again.
        assert!(
            taken || depth.is_none() || had != Some(with),
            "the card's target {with:?} isn't taken again"
        );
        if taken {
            target = with;
        } else {
            undrawn(cpu, Undrawn::Depth, z);
        }
    }
    let taken = takes(cpu, |w| encode::render_target(w, Some(&target)));
    assert!(
        taken || had != Some(target),
        "the card's target {target:?} isn't taken again"
    );
    taken.then_some(target)
}

/// Whether the card takes the command `build` writes, as far as its
/// arguments go: what `decode` checks before a command runs.
fn takes(cpu: &mut Cpu, build: impl FnOnce(&mut Vec<u32>)) -> bool {
    let mut words = Vec::new();
    build(&mut words);
    let memory = screen::memory_size(cpu);
    let opcode = (words[0] & 0xFFFF) as u16;
    level1::decode(opcode, &words, memory).is_ok()
}

/// A state's value for the card: the device's, or, when the card
/// doesn't take the device's value, 1 for a Boolean state and the
/// state's reset value for any other.
fn checked(def: &Def, value: u32) -> u32 {
    if def.kind.takes(value) {
        value
    } else if matches!(def.kind, states::Kind::Bool) {
        // Direct3D's Boolean render states are BOOLs, which a program
        // may set to any nonzero value for TRUE, as the software and
        // Voodoo HALs take them. The card's take only 0 or 1.
        1
    } else {
        def.reset
    }
}

/// The value of the render state `def` for the device `d`. With
/// `lit` the card transforms and lights the draw's vertices, with
/// OpenGL's states `gl` where the draw is OpenGL's; without, they are
/// the pipeline's screen vertices.
fn render_value(
    d: &Device,
    def: &Def,
    setup: &Setup,
    depth: Option<Format>,
    lit: bool,
    gl: Option<&Gl>,
) -> u32 {
    use states::*;
    if !lit && GEOMETRY.contains(&def.id) {
        return def.reset;
    }
    if let Some(value) = gl.and_then(|gl| gl.state(def.id)) {
        return checked(def, value);
    }
    let lighting = setup.lighting.as_ref();
    let source = |which: usize| lighting.map_or(0, |l| l.sources[which]);
    let value = match def.id {
        RS_CULLMODE if lit => setup.cull,
        RS_FILLMODE if lit => setup.fill,
        RS_SHADEMODE if lit => 2 - (setup.shade == SHADE_FLAT) as u32,
        RS_CLIPPING => setup.clip as u32,
        RS_LIGHTING => lighting.is_some() as u32,
        // A material Direct3D 7 gives no highlight (`setup_of`): the
        // card would raise to its power, and without the state its lit
        // vertices have the black specular colour the device's have.
        RS_SPECULARENABLE if lit && lighting.is_some_and(|l| !l.specular) => 0,
        RS_AMBIENT => lighting.map_or(0, |l| pipeline::color(l.ambient)),
        RS_COLORVERTEX => lighting.is_some_and(|l| l.color_vertex) as u32,
        RS_LOCALVIEWER => lighting.is_some_and(|l| l.local_viewer) as u32,
        // For the normals that light vertices and that texture
        // coordinates are made from, with lighting or without.
        RS_NORMALIZENORMALS => setup.normalize as u32,
        RS_DIFFUSEMATERIALSOURCE => source(0),
        RS_SPECULARMATERIALSOURCE => source(1),
        RS_AMBIENTMATERIALSOURCE => source(2),
        RS_EMISSIVEMATERIALSOURCE => source(3),
        RS_FOGVERTEXMODE => setup.fog.map_or(0, |f| f.mode),
        RS_RANGEFOGENABLE => setup.fog.is_some_and(|f| f.by == FogBy::Range) as u32,
        // The setup has the range in z of a device that fogs by w.
        RS_FOGSTART if lit => setup.fog.map_or(d.state(def.id), |f| f.start.to_bits()),
        RS_FOGEND if lit => setup.fog.map_or(d.state(def.id), |f| f.end.to_bits()),
        RS_CLIPPLANEENABLE => (1 << setup.planes.len().min(CLIP_PLANES)) - 1,
        // As many weights as the card's vertices have (`card_layout`).
        RS_VERTEXBLEND => blended(setup).map_or(0, |matrices| matrices.len() as u32 - 1),
        // OpenGL's, which Direct3D's device has no state for.
        RS_FLAT_VERTEX | RS_TWO_SIDED_LIGHTING | RS_SINGLE_COLOUR | RS_COLORVERTEX_FACES => {
            def.reset
        }
        // The pipeline culls, makes the lines and points of the other
        // fill modes, and gives a flat primitive's vertices one color.
        RS_CULLMODE => 1,
        RS_FILLMODE => 3,
        RS_SHADEMODE => 2,
        // Depth by w is depth by z on this card.
        RS_ZENABLE => (d.state(RS_ZENABLE) != 0 && depth.is_some()) as u32,
        RS_STENCILENABLE => (d.state(def.id) != 0 && depth == Some(Format::D24S8)) as u32,
        RS_ALPHAREF | RS_STENCILREF => d.state(def.id) & 0xFF,
        RS_ZBIAS => depth_biases(d, depth).0,
        RS_SLOPESCALEDEPTHBIAS => depth_biases(d, depth).1[0].to_bits(),
        RS_DEPTHBIAS => depth_biases(d, depth).1[1].to_bits(),
        // Direct3D 7 has neither state. A device of version 8 has both:
        // Direct3D 8 sets them, and OpenGL puts its color mask, a
        // channel at a time, and the blend operation it always has
        // there before each draw.
        RS_COLORWRITEENABLE if d.version == 8 => d.state(def.id) & 0xF,
        RS_COLORWRITEENABLE => 0xF,
        RS_BLENDOP if d.version != 8 => 1,
        RS_PIXEL_CENTRE => d.opengl as u32,
        RS_FOG_BY_W => d.fog_by_w(&setup.projection) as u32,
        // Points come out of the pipeline as the card's own, a pixel
        // each.
        RS_POINTSIZE | RS_POINTSIZE_MIN | RS_POINTSIZE_MAX => def.reset,
        id => d.state(id),
    };
    checked(def, value)
}

/// The value of stage `stage`'s state `def` for the device `d`.
/// `diffuse_alpha` gives stage 0's alpha the diffuse one (see `bind`),
/// and `lit` is `render_value`'s.
fn stage_value(d: &Device, at: u32, def: &Def, diffuse_alpha: bool, lit: bool) -> u32 {
    use states::*;
    let value = d.stage(at, def.id);
    let value = match def.id {
        // The card makes the coordinates of a vertex it transforms as
        // the device's states say.
        TSS_TEXCOORDINDEX | TSS_TEXTURETRANSFORMFLAGS if lit => value,
        // The pipeline gives each of the first stages its coordinates,
        // generated and through the texture matrix, and with them what
        // a projected stage divides them by, as the fourth.
        TSS_TEXCOORDINDEX => at.min(UNITS - 1),
        TSS_TEXTURETRANSFORMFLAGS if projected(d, at) => TRANSFORM_PROJECTED | 4,
        TSS_TEXTURETRANSFORMFLAGS => 0,
        TSS_ALPHAARG1 if at == 0 && diffuse_alpha => ARG_DIFFUSE,
        // The device has Direct3D 7's filter values: the two cubic
        // magnification filters are the linear one here, and the
        // anisotropic one is the card's third. Direct3D 8's are the
        // card's already, but for its two cubic filters (4 and 5),
        // which are the linear one here too.
        TSS_MAGFILTER if d.version != 8 => match value {
            0 | 1 => 1,
            5 => 3,
            _ => 2,
        },
        TSS_MAGFILTER | TSS_MINFILTER if value > 3 => 2,
        TSS_MAGFILTER | TSS_MINFILTER => value.clamp(1, 3),
        // The device keeps Direct3D 7's mipmap filters, from 1
        // (D3DTFP_NONE), on every version: Direct3D 8's states add 1
        // to theirs (`d3d8::states::inner_stage`).
        TSS_MIPFILTER => value.clamp(1, 3) - 1,
        TSS_MAXANISOTROPY => value.clamp(1, caps::ANISOTROPY_MAX),
        TSS_COLOR_SCALE | TSS_ALPHA_SCALE => 1,
        // Direct3D 7 has no third argument and no result register.
        TSS_COLORARG0 | TSS_ALPHAARG0 | TSS_RESULTARG if d.version != 8 => {
            stage_reset(def, at as usize)
        }
        _ => value,
    };
    if def.kind.takes(value) {
        value
    } else {
        stage_reset(def, at as usize)
    }
}

/// How a batch of primitives is drawn: nothing the card doesn't have in
/// its own state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Card {
    /// The render target, for the count of what was drawn of the
    /// picture shown.
    target: (u32, u32, u32),
    /// The rectangle drawn into: left, top, right, bottom.
    clip: [u32; 4],
    /// The stages up to the last one with a texture: a screen vertex has
    /// a set of texture coordinates for each.
    sets: usize,
    /// Whether one of those stages' coordinates are projected: the sets
    /// then have four numbers, the last what the card divides the
    /// others by.
    projected: bool,
    /// Whether one of those stages' textures is a cube map: the sets
    /// then have the three numbers of the direction it is sampled in.
    cube: bool,
}

impl Card {
    /// The numbers of each set of a screen vertex.
    fn numbers(&self) -> usize {
        match (self.projected, self.cube) {
            (true, _) => 4,
            (false, true) => 3,
            (false, false) => 2,
        }
    }

    /// The layout of the screen vertices of a draw, and its words: a
    /// set of two, three or four numbers for each stage in use.
    fn layout(&self) -> (u32, usize) {
        // D3DFVF_TEXCOORDSIZE: two numbers are 0, three 1 and four 2.
        let size = self.numbers() as u32 - 2;
        let mut fvf = FVF | (self.sets as u32) << 8;
        for set in 0..self.sets {
            fvf |= size << (16 + 2 * set);
        }
        (fvf, VERTEX_WORDS + self.sets * self.numbers())
    }
}

/// Whether the device `d` can be drawn by the card now. The card's
/// state is then the device's, for screen vertices.
pub fn bind(cpu: &mut Cpu, d: &Device, setup: &Setup) -> Option<Card> {
    bind_as(cpu, d, setup, false, None)
}

/// `bind`, with `lit` for vertices the card transforms and lights:
/// the card then has the device's matrices, lights, material and clip
/// planes too, which `can_transform` found it to take. With `gl`
/// the draw is OpenGL's, and the lights and materials are those.
///
/// Most draws follow one with the same states, textures and target.
/// The card's state is then right already, and finding that out costs
/// a comparison of stamps (`kept`) where a bind looks every state and
/// every texture up again.
fn bind_as(
    cpu: &mut Cpu,
    d: &Device,
    setup: &Setup,
    lit: bool,
    gl: Option<&Gl>,
) -> Option<Card> {
    hal(cpu).binds[0] += 1;
    let kept = kept(cpu, d, setup, lit, gl);
    if kept.is_some() {
        hal(cpu).binds[1] += 1;
        if !CHECK_KEPT {
            used_again(cpu);
            return kept;
        }
    }
    let target = {
        let _profile = crate::profile::zone(crate::profile::Zone::D3dBindTarget);
        target(cpu, d)
    };
    let Some(target) = target else {
        // `CHECK_KEPT`: a kept bind draws, so this one must as well.
        assert!(kept.is_none(), "a bind's target changed without its stamp: {kept:?} kept");
        return None;
    };
    let pid = current_pid(cpu);
    if hal(cpu).pid != pid {
        // The copies are in the video memory of the process that drew
        // last, which may still be running: their blocks go back.
        forget(cpu, |_| true);
        hal(cpu).pid = pid;
    }
    hal(cpu).clock = hal(cpu).clock.wrapping_add(1);
    let mut sent = sent(cpu);
    let mut words = std::mem::take(&mut hal(cpu).room.words);
    let asked_lit = lit;
    // The numbers OpenGL's ambient light has, sent after the states.
    let mut ambient = None;

    if sent.target != Some(target) {
        encode::render_target(&mut words, Some(&target));
        sent.target = Some(target);
    }

    // The viewport's rectangle, which the card clips to, cut down by
    // OpenGL's scissor box.
    let (width, height) = (target.colour.width, target.colour.height);
    let m = &setup.view_map;
    let left = (m.ox + m.bounds[0] * m.sx).max(0.0) as u32;
    let right = ((m.ox + m.bounds[1] * m.sx).max(0.0) as u32).min(width);
    let top = (m.oy - m.bounds[3] * m.sy).max(0.0) as u32;
    let bottom = ((m.oy - m.bounds[2] * m.sy).max(0.0) as u32).min(height);
    let [left, top, right, bottom] = match d.scissor {
        Some(s) => [
            left.max(s[0]),
            top.max(s[1]),
            right.min(s[2]),
            bottom.min(s[3]),
        ],
        None => [left, top, right, bottom],
    };
    let (left, top) = (left.min(width), top.min(height));
    let mut viewport = Viewport {
        x: left,
        y: top,
        width: right.saturating_sub(left),
        height: bottom.saturating_sub(top),
        min_z: 0.0,
        max_z: 1.0,
    };
    let lit = lit && viewport.width != 0 && viewport.height != 0;
    if lit {
        // The card's viewport is the rectangle it draws into, which
        // the scissor box may have cut down, and the depths are the
        // device's.
        (viewport.min_z, viewport.max_z) = (m.oz, m.oz + m.sz);
    }
    if sent.viewport != viewport {
        encode::viewport(&mut words, &viewport);
        sent.viewport = viewport;
    }
    if lit {
        // The card puts clip x and y of -1 to 1 on its viewport. The
        // device's map from clip space to the screen comes first, as
        // a last step of the projection that undoes the card's.
        let (w, h) = (viewport.width as f32, viewport.height as f32);
        let mut fold = pipeline::IDENTITY;
        fold[0] = 2.0 * m.sx / w;
        fold[5] = 2.0 * m.sy / h;
        fold[12] = 2.0 * (m.ox - left as f32) / w - 1.0;
        fold[13] = 2.0 * (top as f32 - m.oy) / h + 1.0;
        let projection = pipeline::multiply(&setup.projection, &fold);
        let g = &mut sent.geometry;
        let mut transforms = vec![
            (level1::TRANSFORM_WORLD, setup.world),
            (level1::TRANSFORM_VIEW, setup.view),
            (level1::TRANSFORM_PROJECTION, projection),
        ];
        // The world matrices a blended vertex's weights weigh, the
        // first of which is the world matrix.
        for (k, matrix) in blended(setup).into_iter().flatten().enumerate() {
            transforms.push((level1::TRANSFORM_WORLD + k as u32, *matrix));
        }
        for stage in matrix_stages(d) {
            let matrix = d.transforms[TS_TEXTURE0 + stage as usize];
            transforms.push((level1::TRANSFORM_TEXTURE + stage, matrix));
        }
        for (which, matrix) in transforms {
            if g.transforms[which as usize] != matrix {
                encode::transform(&mut words, which, &matrix);
                g.transforms[which as usize] = matrix;
            }
        }
        if let Some(l) = &setup.lighting {
            let m = &l.material;
            let material = Material {
                diffuse: m.diffuse,
                ambient: m.ambient,
                specular: m.specular,
                emissive: m.emissive,
                power: m.power,
            };
            if g.material != material {
                encode::material(&mut words, &material);
                g.material = material;
                g.back = material;
            }
            let lights: Vec<Light> = l.lights.iter().map(|light| light.card()).collect();
            send_lights(&mut words, g, &lights);
        } else if let Some(l) = gl.and_then(|gl| gl.lighting.as_ref()) {
            if g.material != l.material {
                encode::material(&mut words, &l.material);
                g.material = l.material;
                g.back = l.material;
            }
            if let Some(back) = l.back
                && g.back != back
            {
                encode::back_material(&mut words, &back);
                g.back = back;
            }
            send_lights(&mut words, g, &l.lights);
            ambient = Some(l.ambient);
        }
        for (i, plane) in setup.planes.iter().take(CLIP_PLANES).enumerate() {
            if g.planes[i] != *plane {
                encode::clip_plane(&mut words, i as u32, plane);
                g.planes[i] = *plane;
            }
        }
    }

    // The textures of the stages in use.
    let profile = crate::profile::zone(crate::profile::Zone::D3dBindTextures);
    let stages = (0..caps::STAGES)
        .take_while(|&s| d.stage(s, TSS_COLOROP) != TOP_DISABLE)
        .count() as u32;
    let mut first_alpha = None;
    // The stages up to the last with a texture: only a stage with one
    // samples, so the screen vertices carry no sets past it.
    let mut sets = 0;
    let mut cube = false;
    let key = d.state(super::RS_COLORKEYENABLE) != 0;
    let mut copies = [(0, 0); UNITS as usize];
    let mut palettes = [(0, 0); UNITS as usize];
    for unit in 0..UNITS {
        let surface = (unit < stages)
            .then(|| texture_of(cpu, d, unit as usize))
            .flatten();
        let texture = surface.and_then(|id| {
            let texture = in_place(cpu, id)
                .or_else(|| {
                    let texture = paletted(cpu, id, key)?;
                    // A kept bind uses the palette's block again.
                    palettes[unit as usize] = (id, texture.palette.unwrap_or(0));
                    Some(texture)
                })
                .or_else(|| {
                    // A copy is of the surface's pixels as they are now.
                    copies[unit as usize] = (id, stamp_of(state(cpu), id));
                    cached(cpu, id, key)
                });
            if texture.is_none() {
                undrawn(cpu, Undrawn::Texture, id);
            }
            texture
        });
        if unit == 0 {
            first_alpha = surface
                .filter(|&id| state(cpu).surface(id).is_some())
                .map(|id| super::super::texture::has_alpha(cpu, id));
        }
        let (i, handle) = (unit as usize, unit + 1);
        match texture {
            Some(texture) => {
                sets = i + 1;
                cube |= texture.cube;
                if sent.textures[i].as_ref() != Some(&texture) {
                    encode::define_texture(&mut words, handle, &texture);
                    // A handle defined anew stays in its stage.
                    sent.textures[i] = Some(texture);
                }
                if !sent.bound[i] {
                    encode::set_texture(&mut words, unit, handle);
                    sent.bound[i] = true;
                }
            }
            None if sent.bound[i] => {
                encode::set_texture(&mut words, unit, 0);
                sent.bound[i] = false;
            }
            None => {}
        }
    }

    // D3DTBLEND_MODULATE and MODULATEMASK take the diffuse alpha for a
    // texture without alpha, as Direct3D before 7 has them.
    let diffuse_alpha = d.version < 7
        && matches!(d.state(RS_TEXTUREMAPBLEND), 2 | 6)
        && d.stage(0, TSS_ALPHAOP) == TOP_SELECTARG1
        && d.stage(0, TSS_ALPHAARG1) & 0xF == TA_TEXTURE
        && first_alpha == Some(false);

    // The states that differ from the card's.
    drop(profile);
    let profile = crate::profile::zone(crate::profile::Zone::D3dBindStates);
    let depth = target.depth.map(|depth| depth.format);
    let mut pairs = std::mem::take(&mut hal(cpu).room.pairs);
    for (have, id) in sent.render.iter_mut().zip(render_states()) {
        let Some(def) = states::render(id) else {
            continue;
        };
        let want = render_value(d, def, setup, depth, lit, gl);
        if *have != want {
            pairs.push((id, want));
            *have = want;
            // A write of `AMBIENT` replaces `SET_AMBIENT`'s numbers.
            if id == states::RS_AMBIENT {
                sent.geometry.ambient = None;
            }
        }
    }
    // The ambient light is the last of the two that was sent: the
    // state's colour for Direct3D, which is sent again over OpenGL's
    // numbers, and the numbers for OpenGL.
    let lighting = lit && (setup.lighting.is_some() || ambient.is_some());
    if lighting && ambient.is_none() && sent.geometry.ambient.take().is_some() {
        let at = render_states().position(|id| id == states::RS_AMBIENT);
        if let Some(at) = at
            && !pairs.iter().any(|p| p.0 == states::RS_AMBIENT)
        {
            pairs.push((states::RS_AMBIENT, sent.render[at]));
        }
    }
    // Each coordinate set's wrapping, which the setup has with
    // Direct3D 5's two states for the first set in it. The card wraps
    // the vertices it transforms; the pipeline has wrapped those it
    // keeps before it clipped them, so the card gets none for them.
    let wrap = if lit { setup.wrap } else { [0; 8] };
    if sent.wrap != wrap {
        for (set, (have, want)) in sent.wrap.iter_mut().zip(wrap).enumerate() {
            if *have != want {
                pairs.push((states::RS_WRAP0 + set as u32, want as u32));
                *have = want;
            }
        }
    }
    if !pairs.is_empty() {
        encode::render_state(&mut words, &pairs);
    }
    if lighting
        && let Some(ambient) = ambient
        && sent.geometry.ambient != Some(ambient)
    {
        encode::ambient(&mut words, &ambient);
        sent.geometry.ambient = Some(ambient);
    }
    let per_stage = states::STAGE.len();
    for stage in 0..caps::STAGES {
        let input = StageInput::of(d, stage, diffuse_alpha, lit);
        let known = sent.stage_inputs[stage as usize] == Some(input);
        if known && !CHECK_KEPT {
            continue;
        }
        pairs.clear();
        let have = &mut sent.stages[stage as usize * per_stage..][..per_stage];
        for (have, def) in have.iter_mut().zip(states::STAGE) {
            let want = stage_value(d, stage, def, diffuse_alpha, lit);
            if *have != want {
                pairs.push((def.id, want));
                *have = want;
            }
        }
        // `CHECK_KEPT`: a stage with the input it had has its states.
        assert!(
            !known || pairs.is_empty(),
            "stage {stage}'s states changed without its input: {pairs:?}"
        );
        if !pairs.is_empty() {
            encode::stage_state(&mut words, stage, &pairs);
        }
        sent.stage_inputs[stage as usize] = Some(input);
    }
    drop(profile);
    submit(cpu, &words);
    let card = Card {
        target: (
            target.colour.offset,
            target.colour.pitch,
            target.colour.format.bytes(),
        ),
        clip: [left, top, right.max(left), bottom.max(top)],
        sets,
        projected: !lit && (0..sets as u32).any(|stage| projected(d, stage)),
        cube,
    };
    if let Some(kept) = kept {
        // `CHECK_KEPT`: the bind found kept is the one just made.
        assert!(
            words.is_empty() && kept == card,
            "a bind's input changed without its stamp: {} words sent, {kept:?} kept, {card:?} bound",
            words.len(),
        );
    }
    words.clear();
    pairs.clear();
    let room = &mut hal(cpu).room;
    (room.words, room.pairs) = (words, pairs);
    let bind = Kept {
        device: d.stamp(),
        objects: Stamped::stamp(&state(cpu).objects),
        pid,
        lit: asked_lit,
        view_map: setup.view_map,
        by_w: d.fog_by_w(&setup.projection),
        setup: asked_lit.then(|| Box::new(setup.clone())),
        gl: gl.map(|gl| Box::new(gl.clone())),
        copies,
        palettes,
        card,
    };
    hal(cpu).told.put(sent, Some(bind));
    Some(card)
}

// Textures.

/// The surface of the texture in stage `stage`.
fn texture_of(cpu: &mut Cpu, d: &Device, stage: usize) -> Option<u32> {
    let iface = *d.textures.get(stage)?;
    if iface == 0 {
        return None;
    }
    let (_, id) = super::super::super::this(cpu, iface)?;
    state(cpu).surface(id)?;
    Some(id)
}

/// The surfaces of the texture `id`'s images in the card's order:
/// level by level, and within a level a cube map's six faces. The
/// levels are those every face has. With them, how many a level has:
/// one or six. None for a cube map made without one of its faces, which
/// the card has no texture for.
fn images_of(cpu: &mut Cpu, id: u32) -> Option<(Vec<u32>, usize)> {
    use super::super::texture::{cube_face, halving_levels};
    if state(cpu).surface(id)?.caps[1] & surface::DDSCAPS2_CUBEMAP == 0 {
        return Some((halving_levels(cpu, id), 1));
    }
    let chains: Option<Vec<Vec<u32>>> = (0..6)
        .map(|face| cube_face(cpu, id, face).map(|face| halving_levels(cpu, face)))
        .collect();
    let chains = chains?;
    let levels = chains.iter().map(Vec::len).min()?;
    let images = (0..levels).flat_map(|level| chains.iter().map(move |chain| chain[level]));
    Some((images.collect(), chains.len()))
}

/// The surface `id` as a texture where it is: in card memory, in a
/// format the card samples, a power of two each way, with the levels
/// that are there the same way. A cube map's level is there when all
/// six of its faces are.
fn in_place(cpu: &mut Cpu, id: u32) -> Option<Texture> {
    in_card(cpu, id)?;
    let (f, key) = {
        let s = state(cpu).surface(id)?;
        let key = (s.key_set & 1 << KEY_SRC_BLT != 0).then_some(s.keys[KEY_SRC_BLT].0);
        (s.format, key)
    };
    let format = texture_format(&f)?;
    let (mut texture, _) = placed(cpu, id, format)?;
    texture.key = key
        .filter(|_| format.block_bytes().is_none())
        .map(|key| key & format.defined_bits());
    taken(cpu, texture)
}

/// The surface `id`, in card memory, as a texture of `format` where it
/// is, with no palette and no key: the levels that are there, and with
/// them whether all of them are.
fn placed(cpu: &mut Cpu, id: u32, format: Format) -> Option<(Texture, bool)> {
    let (width, height, cube) = {
        let s = state(cpu).surface(id)?;
        let cube = s.caps[1] & surface::DDSCAPS2_CUBEMAP != 0;
        (s.width, s.height, cube)
    };
    let block = format.block_bytes();
    let (all, faces) = images_of(cpu, id)?;
    let mut images = Vec::with_capacity(all.len());
    for (i, &s) in all.iter().enumerate() {
        let Some((offset, pitch)) = in_card(cpu, s) else {
            break;
        };
        // A block format's surface has its size where the pitch is.
        let pitch = match block {
            Some(_) => format.line_bytes((width >> (i / faces)).max(1)) as u32,
            None => pitch,
        };
        images.push((offset, pitch));
    }
    // A level is there with all of its faces.
    let levels = (images.len() / faces) as u32;
    images.truncate(levels as usize * faces);
    if levels == 0 {
        return None;
    }
    let texture = Texture {
        format,
        width,
        height,
        levels,
        cube,
        palette: None,
        key: None,
        images,
    };
    let whole = texture.images.len() == all.len();
    Some((texture, whole))
}

/// `texture` if the card takes its description, which the card is
/// asked once: `Hal::taken` keeps those it took.
fn taken(cpu: &mut Cpu, texture: Texture) -> Option<Texture> {
    // The card's check of the command is of the description alone,
    // so one that passed passes again.
    if hal(cpu).taken.contains(&texture) {
        return Some(texture);
    }
    if !takes(cpu, |w| encode::define_texture(w, 1, &texture)) {
        return None;
    }
    let taken = &mut hal(cpu).taken;
    if taken.len() >= TAKEN {
        taken.clear();
    }
    taken.insert(texture.clone());
    Some(texture)
}

/// The descriptions `Hal::taken` keeps, more than a frame's textures: a
/// scene that draws with more than there is room for would ask the card
/// for each one again.
const TAKEN: usize = 4096;

/// The 8-bit palettized surface `id` as a texture where it is, in card
/// memory, sampled through a copy of its palette in a block of card
/// memory: the card's `P8`. The block has the palette's entries. For a
/// keyed bind (`key`) it has what a keyed copy (`image`) has, the key's
/// entries 0 and the others at least 1, and the card's key is the key's
/// index, so the card draws what it draws from the copy. An unkeyed
/// copy raises an entry of 0 to 1 as well; the block keeps the entry,
/// which is what the program gave. A palette that changes goes to
/// another block; the blocks are kept by their entries, so a program
/// that swaps a texture's palettes, or loads them again, as Final
/// Fantasy VIII does each frame, draws from the blocks it had. None
/// where a copy is needed: a surface in system memory, a size that
/// isn't a power of two or that the card lacks, a level not in card
/// memory, a key of more than one entry, which the card's one value
/// can't be, or a keyed bind whose levels have other keys than the
/// top one.
fn paletted(cpu: &mut Cpu, id: u32, key: bool) -> Option<Texture> {
    in_card(cpu, id)?;
    let (fits, keys) = {
        let s = state(cpu).surface(id)?;
        let f = &s.format;
        if f.flags & DDPF_PALETTEINDEXED8 == 0 || f.flags & DDPF_FOURCC != 0 || f.bits != 8 {
            return None;
        }
        let fits = s.width.is_power_of_two()
            && s.height.is_power_of_two()
            && s.width.max(s.height) <= caps::TEXTURE_MAX;
        let keys = (key && s.key_set & 1 << KEY_SRC_BLT != 0).then_some(s.keys[KEY_SRC_BLT]);
        (fits, keys)
    };
    if !fits {
        return None;
    }
    // The card keys every level by one index, and a copy (`image`) each
    // level by its own surface's key: levels keyed otherwise are copied.
    if let Some(top) = keys {
        let (levels, _) = images_of(cpu, id)?;
        let st = state(cpu);
        let same = levels.iter().all(|&level| {
            st.surface(level)
                .is_some_and(|l| l.keys[KEY_SRC_BLT] == top)
        });
        if !same {
            return None;
        }
    }
    let (mut texture, all) = placed(cpu, id, Format::P8)?;
    if !all {
        return None;
    }
    let pal = super::super::texture::palette_argb(cpu, id);
    let (pal, key) = keyed_palette(pal, keys)?;
    texture.key = key;
    let mut bytes = [0u8; PALETTE_BYTES as usize];
    for (word, c) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(pal) {
        *word = c.to_le_bytes();
    }
    let variant = hash(
        pal.iter()
            .copied()
            .chain([texture.key.map_or(0, |k| k + 1)]),
    );
    let clock = hal(cpu).clock;
    let start = match palette_block(cpu, id, variant, &bytes) {
        Some(place) => {
            let c = &mut hal(cpu).textures.list[place];
            c.used = clock;
            c.start
        }
        None => {
            let start = room(cpu, PALETTE_BYTES)?;
            // The block is one no queued draw samples.
            screen::write_taken(cpu, start, &bytes);
            texture.palette = Some(start);
            // A surface keeps the palettes it was last drawn with.
            let mine: Vec<u32> = {
                let t = &hal(cpu).textures;
                t.of(id)
                    .iter()
                    .map(|&place| &t.list[place])
                    .filter(|c| c.texture.format == Format::P8)
                    .map(|c| c.used)
                    .collect()
            };
            if mine.len() >= PALETTES_KEPT
                && let Some(oldest) = mine.into_iter().min()
            {
                forget(cpu, |c| {
                    c.surface == id && c.texture.format == Format::P8 && c.used == oldest
                });
            }
            let h = hal(cpu);
            h.palettes += 1;
            h.textures.push(Cached {
                surface: id,
                uniqueness: 0,
                variant,
                start,
                used: clock,
                texture: texture.clone(),
            });
            start
        }
    };
    texture.palette = Some(start);
    taken(cpu, texture)
}

/// The palette `pal` of a texture sampled in place, and the card's key,
/// for a bind keyed by the color key's range of entries `keys`, or
/// unkeyed: what a copy (`image`) has for each entry. A keyed copy's
/// texels of the key are 0 and its others at least 1, so the entries
/// are those, and the card keys the key's index. None for a key of more
/// than one entry, as the card's key is one value. A key above 0xFF
/// keys no entry, as it keys no texel of a copy.
fn keyed_palette(
    mut pal: [u32; 256],
    keys: Option<(u32, u32)>,
) -> Option<([u32; 256], Option<u32>)> {
    let Some((low, high)) = keys else {
        return Some((pal, None));
    };
    let high = high.max(low);
    if low <= 0xFF && high > low {
        return None;
    }
    for (i, c) in (0u32..).zip(pal.iter_mut()) {
        *c = if (low..=high).contains(&i) {
            0
        } else {
            (*c).max(1)
        };
    }
    Some((pal, (low <= 0xFF).then_some(low)))
}

/// The place among the HAL's copies of the surface `id`'s palette block
/// (`paletted`) with the hash `variant` and the entries `bytes`. The
/// hash only picks the blocks to look at: sets of entries that differ
/// only in their alpha have one hash about once in 256, as `hash`
/// carries no word's high bits into lower ones. Only `paletted` writes
/// a palette's block, with `write_taken`, and no command draws there,
/// so video memory has what it wrote, which `peek` reads without having
/// the card's queue drawn first.
fn palette_block(
    cpu: &Cpu,
    id: u32,
    variant: u32,
    bytes: &[u8; PALETTE_BYTES as usize],
) -> Option<usize> {
    let textures = &cpu.bus.win32.ddraw.hal_toadforce.textures;
    let mut block = [0u8; PALETTE_BYTES as usize];
    textures.of(id).iter().copied().find(|&place| {
        let c = &textures.list[place];
        if c.texture.format != Format::P8 || c.variant != variant {
            return false;
        }
        screen::peek(cpu, c.start, &mut block);
        block == *bytes
    })
}

/// The bytes of a `P8` texture's palette: 256 words.
const PALETTE_BYTES: u32 = 1024;

/// The palettes `paletted` keeps for a surface.
const PALETTES_KEPT: usize = 64;

fn hash_words(words: &[u32]) -> u32 {
    hash(words.iter().copied())
}

fn hash(words: impl Iterator<Item = u32>) -> u32 {
    let mut h = 0x811C_9DC5u32;
    for w in words {
        h = (h ^ w).wrapping_mul(0x0100_0193);
    }
    h | 1
}

/// The HAL's copy of the surface `id`, made if it has none that is up
/// to date. `key`: the copy leaves out the texels of the surface's
/// color key, for D3DRENDERSTATE_COLORKEYENABLE.
fn cached(cpu: &mut Cpu, id: u32, key: bool) -> Option<Texture> {
    let (uniqueness, paletted, key) = {
        let st = &*state(cpu);
        let s = st.surface(id)?;
        let paletted =
            s.format.flags & DDPF_PALETTEINDEXED8 != 0 && s.format.flags & DDPF_FOURCC == 0;
        let key = match key && s.key_set & 1 << KEY_SRC_BLT != 0 {
            true => [1, s.keys[KEY_SRC_BLT].0, s.keys[KEY_SRC_BLT].1],
            false => [0; 3],
        };
        (stamp(st, s), paletted, key)
    };
    // What a copy has besides the surface's pixels: a palettized
    // texture's has the palette's colors, and a keyed copy the color key.
    let mut variant = key.to_vec();
    if paletted {
        variant.extend(super::super::texture::palette_argb(cpu, id));
    }
    let variant = hash_words(&variant);
    let clock = hal(cpu).clock;
    let textures = &mut hal(cpu).textures;
    let found = textures.of(id).iter().copied().find(|&place| {
        let c = &textures.list[place];
        c.texture.format != Format::P8 && c.uniqueness == uniqueness && c.variant == variant
    });
    if let Some(place) = found {
        let c = &mut textures.list[place];
        c.used = clock;
        return Some(c.texture.clone());
    }
    forget(cpu, |c| c.surface == id);
    let image = image(cpu, id, key[0] != 0)?;
    let copies = &mut hal(cpu).copies;
    copies[0] += 1;
    copies[1] += image.data.len() as u64;
    let start = room(cpu, image.data.len() as u32)?;
    // The block is one no queued draw samples, so they stay queued.
    screen::write_taken(cpu, start, &image.data);
    let mut texture = image.texture;
    for (offset, _) in &mut texture.images {
        *offset += start;
    }
    if !takes(cpu, |w| encode::define_texture(w, 1, &texture)) {
        display::free(cpu, start);
        return None;
    }
    hal(cpu).textures.push(Cached {
        surface: id,
        uniqueness,
        variant,
        start,
        used: clock,
        texture: texture.clone(),
    });
    Some(texture)
}

/// What changes when the pixels of the texture `s` do, in any of the
/// levels and faces made with it or attached to it: a copy is of all of
/// them.
fn stamp(st: &super::super::super::State, s: &surface::Surface) -> u32 {
    let attached = super::super::texture::attached_stamp(st, s);
    if s.children.is_empty() {
        return s.uniqueness ^ attached;
    }
    let subs = s.children.iter().filter_map(|&id| st.surface(id));
    hash(std::iter::once(s.uniqueness).chain(subs.map(|sub| sub.uniqueness))) ^ attached
}

/// Drop the copies `gone` picks, and give their blocks back.
fn forget(cpu: &mut Cpu, gone: impl Fn(&Cached) -> bool) {
    // A kept bind may name one of them.
    hal(cpu).told.drop_kept();
    for c in hal(cpu).textures.take(gone) {
        display::free(cpu, c.start);
    }
}

/// A block of `len` bytes of video memory for a copy, the least
/// recently used copies going until there is one. A copy this bind
/// took for another stage stays: its block is where the card samples
/// that stage's texture.
fn room(cpu: &mut Cpu, len: u32) -> Option<u32> {
    let clock = hal(cpu).clock;
    loop {
        if let Ok(at) = display::alloc_past_queue(cpu, len.max(4)) {
            return Some(at);
        }
        let textures = &hal(cpu).textures.list;
        let oldest = textures
            .iter()
            .map(|c| c.used)
            .filter(|&u| u != clock)
            .min()?;
        forget(cpu, |c| c.used == oldest);
    }
}

/// A copy before it has a place: the texture with its images' offsets
/// from the start of `data`.
struct Image {
    texture: Texture,
    data: Vec<u8>,
}

/// The surface `id` and its mipmap levels as a copy for the card: its
/// own bytes when the card takes its format and size, and 8-8-8-8 at
/// the next power of two otherwise. `keyed`: the copy has the surface's
/// color key.
fn image(cpu: &mut Cpu, id: u32, keyed: bool) -> Option<Image> {
    // A surface in video memory, which the queued draws may draw on, is
    // read through `screen::read`, which has them drawn first.
    let s = state(cpu).surface(id)?.clone();
    let pow2 = s.width.is_power_of_two() && s.height.is_power_of_two();
    let fits = s.width.max(s.height) <= caps::TEXTURE_MAX;
    let cube = s.caps[1] & surface::DDSCAPS2_CUBEMAP != 0;
    // The levels, each the surface of the level, or of the level of
    // each face of a cube map.
    let (mut levels, faces) = images_of(cpu, id)?;
    let mut data = Vec::new();
    if let Some(format) = texture_format(&s.format).filter(|_| pow2 && fits) {
        // The surface's bytes, each level's rows without padding.
        let mut images = Vec::new();
        for (n, level) in levels.chunks(faces).enumerate() {
            for &face in level {
                let l = state(cpu).surface(face)?.clone();
                let (w, h) = ((s.width >> n).max(1), (s.height >> n).max(1));
                let line = format.line_bytes(w) as u32;
                let lines = format.lines(h);
                // A block format's surface is its blocks, one after
                // another.
                let step = if l.compressed() { line } else { l.pitch };
                images.push((data.len() as u32, line));
                let mut row = vec![0u8; line as usize];
                surface::will_read_rows(cpu, &l, 0, step, lines, row.len());
                for y in 0..lines {
                    surface::read_bytes(cpu, &l, y * step, &mut row);
                    data.extend_from_slice(&row);
                }
            }
        }
        let key = (keyed && format.block_bytes().is_none())
            .then(|| s.keys[KEY_SRC_BLT].0 & format.defined_bits());
        return Some(Image {
            texture: Texture {
                format,
                width: s.width,
                height: s.height,
                levels: (levels.len() / faces) as u32,
                cube,
                palette: None,
                key,
                images,
            },
            data,
        });
    }
    if s.compressed() {
        return None;
    }
    // Converted: the nearest texel of the surface for each of the
    // copy's. In a keyed copy the texels of the color key are 0, which
    // no other texel of the copy is.
    let size = |n: u32| {
        n.clamp(1, caps::TEXTURE_MAX)
            .next_power_of_two()
            .min(caps::TEXTURE_MAX)
    };
    let (w, h) = (size(s.width), size(s.height));
    if !(pow2 && fits) {
        // The top level alone: the levels below it halve another size.
        levels.truncate(faces);
    }
    let pal = super::super::texture::palette_argb(cpu, id);
    let mut images = Vec::new();
    for (n, level) in levels.chunks(faces).enumerate() {
        for &face in level {
            let l = state(cpu).surface(face)?.clone();
            let (lw, lh) = ((w >> n).max(1), (h >> n).max(1));
            let src = super::voodoo::level_texels(cpu, &l);
            images.push((data.len() as u32, lw * 4));
            for y in 0..lh {
                for x in 0..lw {
                    let sx = (x * l.width / lw).min(l.width.saturating_sub(1));
                    let sy = (y * l.height / lh).min(l.height.saturating_sub(1));
                    let raw = src.get((sy * l.width + sx) as usize).copied().unwrap_or(0);
                    let (low, high) = l.keys[KEY_SRC_BLT];
                    let texel = if keyed && (low..=high.max(low)).contains(&raw) {
                        0
                    } else {
                        super::voodoo::argb(raw, &l, &pal).max(1)
                    };
                    data.extend_from_slice(&texel.to_le_bytes());
                }
            }
        }
    }
    Some(Image {
        texture: Texture {
            format: Format::A8R8G8B8,
            width: w,
            height: h,
            levels: (levels.len() / faces) as u32,
            cube,
            palette: None,
            key: keyed.then_some(0),
            images,
        },
        data,
    })
}

// The devices' lives.

/// A device is made: the card goes to level 1.
pub fn created(cpu: &mut Cpu) {
    let sent = sent(cpu);
    hal(cpu).told.put(sent, None);
}

/// The device `gone` goes: with the last one the copies' blocks go back
/// to video memory, and the card lets go of the surfaces.
pub fn release(cpu: &mut Cpu, gone: u32) {
    let devices = state(cpu).ids(|o| o.d3d.as_ref().is_some_and(|d| d.device.is_some()));
    if devices.iter().any(|&id| id != gone) || !there(cpu) {
        return;
    }
    // A process that ended or lost its video memory has no copies left,
    // so the blocks given back are the copies' still.
    forget(cpu, |_| true);
    let known = hal(cpu).told.known();
    *hal(cpu) = Hal::default();
    if known {
        // The level's defaults: no render target and no texture.
        cpu.bus.toadforce_register_write(regs::LEVEL, 1);
    }
}

/// A process ended: the blocks of its copies go back to video memory,
/// which gives back only its surfaces' itself.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    // What it had queued is drawn: the pictures it leaves are whole.
    screen::settle(cpu);
    if hal(cpu).pid == pid {
        forget(cpu, |_| true);
        hal(cpu).pid = 0;
    }
}

/// The surface `id` goes: the blocks of its copies go back to video
/// memory now. Kept until `room` let go of them, they would hold memory
/// that the surfaces made next, such as an OpenGL context's buffers for
/// a larger window, can't take from them.
pub fn surface_destroyed(cpu: &mut Cpu, id: u32) {
    if !hal(cpu).textures.of(id).is_empty() {
        forget(cpu, |c| c.surface == id);
    }
}

/// Video memory was lost: the copies' blocks went with it, and may be
/// other surfaces' now, so the copies are dropped without giving them
/// back. The textures are copied again when they are next drawn with.
pub fn video_memory_lost(cpu: &mut Cpu) {
    // The queued draws are for the surfaces that were there.
    screen::settle(cpu);
    hal(cpu).textures.clear();
    hal(cpu).told.drop_kept();
}

// Drawing.

/// The card as the pipeline's rasterizer: the batch's primitives as
/// `DRAW` commands, handed to the card together at its end.
pub struct Raster<'a> {
    pub cpu: &'a mut Cpu,
    card: Card,
    /// The card's layout of the batch's vertices, and the words of one
    /// (`Card::layout`).
    fvf: u32,
    vertex_words: usize,
    /// The commands so far.
    words: Vec<u32>,
    /// The primitive of the command being filled (0 for none), and
    /// where its header is.
    primitive: u32,
    header: usize,
    /// The vertices of the commands closed so far.
    vertices: u64,
}

impl Raster<'_> {
    pub fn new(cpu: &mut Cpu, card: Card) -> Raster<'_> {
        let (fvf, vertex_words) = card.layout();
        Raster {
            cpu,
            card,
            fvf,
            vertex_words,
            words: Vec::new(),
            primitive: 0,
            header: 0,
            vertices: 0,
        }
    }

    /// Close the command being filled: its length and count are known.
    fn close(&mut self) {
        if self.primitive == 0 {
            return;
        }
        let len = self.words.len() - self.header;
        let count = (len - 4) / self.vertex_words;
        self.words[self.header] = crate::toadforce::command::header(level1::DRAW, len);
        self.words[self.header + 3] = count as u32;
        self.vertices += count as u64;
        self.primitive = 0;
    }

    /// Add `vertices` to a command of `primitive`, a new one if the one
    /// being filled is of another or has no room for them. A command
    /// stays within `COMMAND_WORDS`, whatever the words of a vertex: up
    /// to 22 with four sets of four numbers.
    fn add(&mut self, primitive: u32, vertices: &[ScreenVertex]) {
        let adding = vertices.len() * self.vertex_words;
        let full = self.words.len() - self.header + adding > COMMAND_WORDS;
        if self.primitive != primitive || full {
            self.close();
            self.primitive = primitive;
            self.header = self.words.len();
            self.words.extend([0, primitive, self.fvf, 0]);
        }
        let (sets, numbers) = (self.card.sets, self.card.numbers());
        for v in vertices {
            self.words.extend([
                v.x.to_bits(),
                v.y.to_bits(),
                v.z.to_bits(),
                v.rhw.to_bits(),
                v.diffuse,
                v.specular,
            ]);
            for set in &v.tex[..sets] {
                self.words
                    .extend(set[..numbers].iter().map(|n| n.to_bits()));
            }
        }
    }

    /// The end of the batch: the card draws it.
    pub fn finish(mut self) {
        self.close();
        if self.words.is_empty() {
            return;
        }
        let counts = &mut hal(self.cpu).screen_draws;
        counts[2] += 1;
        counts[3] += self.vertices;
        submit(self.cpu, &self.words);
        drew(self.cpu, &self.card);
    }
}

/// The card drew into the rectangle of `card`, in its memory itself,
/// past `screen::write`.
fn drew(cpu: &mut Cpu, card: &Card) {
    let [left, top, right, bottom] = card.clip;
    let (at, pitch, bytes) = card.target;
    let rect = crate::win32::gdi32::Rect {
        left: left as i32,
        top: top as i32,
        right: right as i32,
        bottom: bottom as i32,
    };
    screen::drew_rects(cpu, at, pitch, bytes, &[rect], true);
}

// Vertices the card transforms and lights.

/// D3DTRANSFORMSTATE_TEXTURE0, the first of the device's texture
/// matrices.
const TS_TEXTURE0: usize = 16;

/// The words of a command at most, with room to spare under the
/// 65535 its length field holds.
const COMMAND_WORDS: usize = 60000;

/// The stages whose texture coordinates go through their stage's
/// texture matrix.
fn matrix_stages(d: &Device) -> impl Iterator<Item = u32> + '_ {
    (0..caps::STAGES)
        .filter(|&stage| d.stage(stage, states::TSS_TEXTURETRANSFORMFLAGS) & 0xFF != 0)
}

/// Put `lights` in the card's first slots and turn those on, and the
/// others off: the commands for what differs from what the card has
/// (`g`).
fn send_lights(words: &mut Vec<u32>, g: &mut Geometry, lights: &[Light]) {
    for (slot, light) in lights.iter().enumerate() {
        if g.lights[slot] != *light {
            encode::light(words, slot as u32, light);
            g.lights[slot] = *light;
        }
    }
    let on = (1u32 << lights.len()) - 1;
    for slot in 0..LIGHTS as u32 {
        if (g.on ^ on) >> slot & 1 != 0 {
            encode::enable_light(words, slot, on >> slot & 1 != 0);
        }
    }
    g.on = on;
}

/// The world matrices the card blends the vertices of a draw with
/// `setup` between, one more than the weights it takes from each
/// vertex: None for a draw that isn't blended, or is blended in a way
/// the card doesn't have (`can_transform`). Blending with no weight
/// puts every vertex through the first matrix alone.
fn blended(setup: &Setup) -> Option<&[Matrix]> {
    match &setup.blend {
        Some(Blend::Weights {
            count,
            indexed: false,
            matrices,
        }) if *count < matrices.len() => Some(&matrices[..count + 1]),
        _ => None,
    }
}

/// Whether the card blends the vertices of `layout` as `setup` says,
/// or the draw isn't blended. The card has `caps::BLEND_MATRICES`
/// world matrices and weighs a vertex through the first of them by
/// the vertex's weights and what they leave of 1, which is what the
/// pipeline does when each vertex has the weights the state counts.
/// Matrices picked by the vertex's indices and tweening aren't the
/// card's, and a vertex with fewer weights than the state counts gets
/// the last matrix from the pipeline and the one after its weights
/// from the card.
fn can_blend(setup: &Setup, layout: &Layout) -> bool {
    let finite = |matrix: &Matrix| matrix.iter().all(|n| n.is_finite());
    match (&setup.blend, blended(setup)) {
        (None, _) => true,
        (Some(_), Some(matrices)) => {
            let weights = matrices.len() - 1;
            matrices.len() <= caps::BLEND_MATRICES as usize
                && weights <= layout.weights as usize
                && matrices.iter().all(finite)
        }
        (Some(_), None) => false,
    }
}

/// Whether the card can transform and light a draw of vertices of
/// `layout` with `setup` as the pipeline would: its state then holds
/// everything the pipeline goes by, in values the card's commands
/// take.
fn can_transform(d: &Device, setup: &Setup, layout: &Layout) -> bool {
    let finite = |numbers: &[f32]| numbers.iter().all(|n| n.is_finite());
    let m = &setup.view_map;
    // The card cuts at z of 0 to w, and its depths are 0 to 1.
    let depths = m.bounds[4] == 0.0
        && m.bounds[5] == 1.0
        && (0.0..=1.0).contains(&m.oz)
        && (0.0..=1.0).contains(&(m.oz + m.sz))
        && m.sz >= 0.0;
    // A texture matrix no stage uses doesn't go to the card.
    let textures = matrix_stages(d).map(|stage| &d.transforms[TS_TEXTURE0 + stage as usize]);
    let matrices = [setup.world, setup.view, setup.projection]
        .iter()
        .chain(textures)
        .all(|matrix| finite(matrix));
    let lighting = setup.lighting.as_ref().is_none_or(|l| {
        let m = &l.material;
        l.lights.len() <= LIGHTS
            && finite(&[m.diffuse, m.ambient, m.specular, m.emissive].concat())
            && m.power.is_finite()
            && l.lights.iter().all(|light| {
                let l = light.card();
                (level1::LIGHT_POINT..=level1::LIGHT_DIRECTIONAL).contains(&l.kind)
                    && finite(&[l.diffuse, l.specular, l.ambient].concat())
                    && finite(&[l.position, l.direction, l.attenuation].concat())
                    && finite(&[l.range, l.falloff, l.theta, l.phi])
            })
    });
    // The states the card gets as the device has them.
    let stages = (0..caps::STAGES).all(|stage| {
        [states::TSS_TEXCOORDINDEX, states::TSS_TEXTURETRANSFORMFLAGS]
            .iter()
            .all(|&id| {
                let def = states::STAGE.iter().find(|def| def.id == id);
                def.is_some_and(|def| def.kind.takes(d.stage(stage, id)))
            })
    });
    // The card can't fog by the w of a device of Direct3D 3 or 5 where it
    // isn't so many times z, nor by the 0 that a Direct3D 6 device takes
    // for z before its first matrix (`FogBy::Zero`). The draws of such a
    // device that have no fog stay with the pipeline too: the OpenGL
    // renderer gives a surface the same depths twice only where both draws
    // go the same way (#1132), and a decal or a second pass is often drawn
    // without fog.
    let own_fog = match d.version {
        0..=2 => pipeline::w_of_depth(&setup.projection).is_none(),
        3..=6 => !*d.view_set,
        _ => false,
    } && d.state(states::RS_FOGVERTEXMODE) != 0
        && d.state(states::RS_FOGTABLEMODE) == 0;
    let modes = (1..=3).contains(&setup.cull)
        && (1..=3).contains(&setup.fill)
        && !own_fog
        && setup
            .fog
            .is_none_or(|f| f.mode <= 3 && matches!(f.by, FogBy::Depth | FogBy::Range))
        && setup
            .lighting
            .as_ref()
            .is_none_or(|l| l.sources.iter().all(|&source| source <= 2));
    // Lights before Direct3D 7 that the card can't light with keep every draw
    // of their viewport with the pipeline, for the reason the fog does.
    can_blend(setup, layout)
        && !setup.own_lights
        && stages
        && modes
        && depths
        && finite(&[m.ox, m.oy, m.sx, m.sy])
        && matrices
        && lighting
        && setup.planes.iter().all(|plane| finite(plane))
}

/// The card's layout for vertices of `layout` with `weights` blending
/// weights after the position (0 to 3), and the words of one.
pub fn card_layout(layout: &Layout, weights: usize) -> (u32, usize) {
    // The position alone, or with one to three weights.
    let mut fvf = [0x002, 0x006, 0x008, 0x00A][weights];
    let mut words = 3 + weights;
    for (present, bit, size) in [
        (layout.normal.is_some(), 0x010, 3),
        (layout.diffuse.is_some(), 0x040, 1),
        (layout.specular.is_some(), 0x080, 1),
    ] {
        if present {
            fvf |= bit;
            words += size;
        }
    }
    fvf |= (layout.textures as u32) << 8;
    for (set, &(_, numbers)) in layout.tex.iter().enumerate().take(layout.textures) {
        // Two numbers are size 0, three 1, four 2 and one 3.
        fvf |= [3, 0, 1, 2][numbers.clamp(1, 4) as usize - 1] << (16 + 2 * set);
        words += numbers.clamp(1, 4) as usize;
    }
    (fvf, words)
}

/// The words of the vertex `v` in the card's layout for `layout`
/// with `weights` blending weights.
pub fn card_vertex(words: &mut Vec<u32>, layout: &Layout, weights: usize, v: &Vertex) {
    words.extend(v.position[..3].iter().map(|n| n.to_bits()));
    words.extend(v.weights[..weights].iter().map(|n| n.to_bits()));
    if layout.normal.is_some() {
        words.extend(v.normal.iter().map(|n| n.to_bits()));
    }
    if layout.diffuse.is_some() {
        words.push(v.diffuse.unwrap_or(0xFFFF_FFFF));
    }
    if layout.specular.is_some() {
        words.push(v.specular.unwrap_or(0xFF00_0000));
    }
    for (set, &(_, numbers)) in layout.tex.iter().enumerate().take(layout.textures) {
        let numbers = numbers.clamp(1, 4) as usize;
        words.extend(v.tex[set][..numbers].iter().map(|n| n.to_bits()));
    }
}

/// The vertices of each primitive of a draw of `kind` over `n`
/// vertices, as a list: every point by itself, every line's two and
/// every triangle's three, the one that gives a flat triangle its
/// colour first. With them the list's kind and the vertices of one.
fn as_list(kind: u32, n: usize) -> (u32, usize, Vec<usize>) {
    use pipeline::{LINELIST, LINESTRIP, POINTLIST, TRIANGLELIST, TRIANGLESTRIP};
    let mut list = Vec::new();
    match kind {
        POINTLIST => list.extend(0..n),
        LINELIST => list.extend(0..n - n % 2),
        LINESTRIP => (1..n).for_each(|i| list.extend([i - 1, i])),
        TRIANGLELIST => list.extend(0..n - n % 3),
        // Every other triangle of a strip is wound the other way.
        TRIANGLESTRIP => (2..n).for_each(|i| match i % 2 {
            0 => list.extend([i - 2, i - 1, i]),
            _ => list.extend([i - 2, i, i - 1]),
        }),
        _ => (2..n).for_each(|i| list.extend([i - 1, i, 0])),
    }
    match kind {
        POINTLIST => (POINTLIST, 1, list),
        LINELIST | LINESTRIP => (LINELIST, 2, list),
        _ => (TRIANGLELIST, 3, list),
    }
}

/// Whether the environment asks for every draw to be transformed and
/// lit by the pipeline (`RUST_DOS_TOADFORCE_TNL=pipeline`): the way to
/// tell what the card's transform and lighting changes in a scene, by
/// drawing it both ways.
pub fn pipeline_transforms() -> bool {
    static PIPELINE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PIPELINE.get_or_init(|| {
        std::env::var("RUST_DOS_TOADFORCE_TNL").is_ok_and(|v| v.eq_ignore_ascii_case("pipeline"))
    })
}

/// Where the words of a card vertex are in the program's (`card_vertex`
/// for vertices still in its memory): the card's layout has the parts of
/// the program's in the same order, each of the same dwords, and leaves
/// out the weights a draw doesn't use, the matrices' indices and what
/// Direct3D reserves.
struct Places {
    /// The byte each word is at.
    at: [u8; VERTEX_MOST],
    words: usize,
    /// The program's vertex is the card's, word for word.
    same: bool,
}

/// The words of a vertex the card transforms at most: the position, three
/// weights, the normal, two colours and eight sets of four numbers.
const VERTEX_MOST: usize = 3 + 3 + 3 + 2 + 8 * 4;

impl Places {
    /// For vertices of `layout`, which has `weights` weights or more.
    fn new(layout: &Layout, weights: usize) -> Places {
        debug_assert!(weights <= layout.weights as usize);
        let mut places = Places {
            at: [0; VERTEX_MOST],
            words: 0,
            same: false,
        };
        let mut add = |at: u32, numbers: usize| {
            for k in 0..numbers {
                places.at[places.words] = (at as usize + 4 * k) as u8;
                places.words += 1;
            }
        };
        add(0, 3 + weights);
        for (at, numbers) in [(layout.normal, 3), (layout.diffuse, 1), (layout.specular, 1)] {
            if let Some(at) = at {
                add(at, numbers);
            }
        }
        for &(at, numbers) in &layout.tex[..layout.textures] {
            add(at, numbers as usize);
        }
        places.same = 4 * places.words == layout.size as usize;
        places
    }

    /// Add the card's vertex of the program's in `vertex` to `words`.
    #[inline]
    fn gather(&self, words: &mut Vec<u32>, vertex: &[u8]) {
        let vertex = vertex.as_chunks::<4>().0;
        if self.same {
            words.extend(vertex.iter().map(|word| u32::from_le_bytes(*word)));
        } else {
            let places = self.at[..self.words].iter();
            words.extend(places.map(|&at| u32::from_le_bytes(vertex[at as usize / 4])));
        }
    }
}

/// Add the draw commands for `kind` primitives of `vertices` in the
/// order `order`, whose places are all among them, or as they are, to
/// `out`: one command where it has at most `limit` words, and otherwise
/// lists of the draw's primitives in commands of at most that. Each
/// vertex has `weights` blending weights.
#[allow(clippy::too_many_arguments)]
fn geometry_words(
    out: &mut Vec<u32>,
    named: &mut Named,
    layout: &Layout,
    weights: usize,
    vertices: Range,
    kind: u32,
    order: Option<&[u32]>,
    limit: usize,
) {
    let (fvf, size) = card_layout(layout, weights);
    let count = vertices.len();
    match vertices {
        Range::Read(vertices) => {
            let put =
                |words: &mut Vec<u32>, i: usize| card_vertex(words, layout, weights, &vertices[i]);
            words_of(out, named, fvf, size, count, put, kind, order, limit);
        }
        Range::Bytes(bytes, layout) => {
            let places = Places::new(layout, weights);
            debug_assert_eq!(places.words, size);
            let step = layout.size as usize;
            let put =
                |words: &mut Vec<u32>, i: usize| places.gather(words, &bytes[i * step..][..step]);
            words_of(out, named, fvf, size, count, put, kind, order, limit);
        }
    }
}

/// What `words_of` works in. `draw_geometry` keeps it from draw to draw
/// for its room.
#[derive(Clone, Debug, Default)]
struct Named {
    /// The place each of the draw's vertices has in the command, or
    /// `u32::MAX` for one the indices don't name.
    places: Vec<u32>,
    /// The command's indices.
    indices: Vec<u16>,
}

/// `geometry_words` for `count` vertices of `size` words in the card's
/// layout `fvf`, of which `put` adds the one at a place.
#[allow(clippy::too_many_arguments)]
fn words_of(
    words: &mut Vec<u32>,
    named: &mut Named,
    fvf: u32,
    size: usize,
    count: usize,
    put: impl Fn(&mut Vec<u32>, usize),
    kind: u32,
    order: Option<&[u32]>,
    limit: usize,
) {
    // The draw in one command, where it fits: all the vertices of a
    // draw without indices, and of an indexed one those the indices
    // name, each once, since a program often draws a few triangles
    // of a large buffer.
    let start = words.len();
    let whole = match order {
        None => {
            let len = 4 + count * size;
            let fits = count <= 0x1_0000 && len < limit;
            if fits {
                words.reserve(len);
                words.extend([header(level1::DRAW, len), kind, fvf, count as u32]);
                for i in 0..count {
                    put(words, i);
                }
            }
            fits
        }
        Some(order) => {
            let Named { places, indices } = named;
            places.clear();
            places.resize(count, u32::MAX);
            indices.clear();
            let mut named = 0u32;
            words.extend([0; 5]);
            let first = words.len();
            for &i in order {
                let place = &mut places[i as usize];
                if *place == u32::MAX {
                    *place = named;
                    named += 1;
                    // Past what one command holds, the rest isn't
                    // needed.
                    if named as usize * size <= limit {
                        put(words, i as usize);
                    }
                }
                indices.push(*place as u16);
            }
            let held = words.len() - first;
            let len = 5 + held + indices.len().div_ceil(2);
            let fits = named <= 0x1_0000 && len <= limit && held == named as usize * size;
            if fits {
                encode::indices(words, indices);
                let head = [header(level1::DRAW_INDEXED, len), kind, fvf, named];
                words[start..start + 4].copy_from_slice(&head);
                words[start + 4] = indices.len() as u32;
            } else {
                words.truncate(start);
            }
            fits
        }
    };
    if !whole {
        // A list of its primitives, in commands of as many as fit,
        // each with the vertices its primitives name.
        let (kind, each, list) = as_list(kind, order.map_or(count, |o| o.len()));
        let place = |i: usize| order.map_or(i, |o| o[i] as usize);
        let mut all = Vec::new();
        let mut indexed: Vec<u16> = Vec::new();
        let mut places = std::collections::HashMap::new();
        let flush = |words: &mut Vec<u32>, all: &mut Vec<u32>, indexed: &mut Vec<u16>| {
            if !indexed.is_empty() {
                let count = (all.len() / size) as u32;
                encode::draw_indexed(words, kind, fvf, count, all, indexed);
            }
            all.clear();
            indexed.clear();
        };
        for primitive in list.chunks_exact(each) {
            let room = 5 + all.len() + each * size + (indexed.len() + each).div_ceil(2);
            if room > limit {
                flush(words, &mut all, &mut indexed);
                places.clear();
            }
            for &i in primitive {
                let at = place(i);
                let next = places.len() as u16;
                let index = *places.entry(at).or_insert_with(|| {
                    put(&mut all, at);
                    next
                });
                indexed.push(index);
            }
        }
        flush(words, &mut all, &mut indexed);
    }
}

/// Draw `kind` primitives of `vertices`, which aren't in screen space,
/// in the order `order` or as they are: the card transforms and lights
/// them. False when the card can't draw the device, or can't as the
/// pipeline would: the pipeline then does.
pub(super) fn draw_geometry(
    cpu: &mut Cpu,
    d: &Device,
    setup: &Setup,
    layout: &Layout,
    vertices: Range,
    kind: u32,
    order: Option<&[u32]>,
) -> bool {
    let count = vertices.len();
    // A program that asks for the clip status or the extents gets them from
    // the pipeline's vertices.
    let taken = !d.keeps_clip_status()
        && !pipeline_transforms()
        && can_transform(d, setup, layout)
        && !order.is_some_and(|o| o.iter().any(|&i| i as usize >= count));
    let card = if taken {
        bind_as(cpu, d, setup, true, None)
    } else {
        None
    };
    let counts = &mut hal(cpu).geometry_draws;
    let at = if card.is_some() { 0 } else { 3 };
    let lit = setup.lighting.is_some() as u64;
    counts[at] += 1;
    counts[at + 1] += count as u64;
    counts[at + 2] += count as u64 * lit;
    counts[6] += (card.is_none() && setup.own_lights) as u64;
    let Some(card) = card else {
        return false;
    };
    if card.clip[0] == card.clip[2] || card.clip[1] == card.clip[3] {
        return true;
    }
    let weights = blended(setup).map_or(0, |matrices| matrices.len() - 1);
    let limit = COMMAND_WORDS;
    let mut named = std::mem::take(&mut hal(cpu).room.named);
    let any = cpu.bus.toadforce_submit_with(|_, words| {
        let before = words.len();
        geometry_words(words, &mut named, layout, weights, vertices, kind, order, limit);
        words.len() != before
    });
    // Not a rare large draw's, which can have millions of vertices.
    if named.places.capacity().max(named.indices.capacity()) <= 1 << 18 {
        hal(cpu).room.named = named;
    }
    if any {
        drew(cpu, &card);
    }
    true
}

/// Count `n` more of OpenGL's draws at `place`
/// (`opengl32::tnl::count_names`).
pub fn count_gl(cpu: &mut Cpu, place: usize, n: u64) {
    hal(cpu).gl_draws[place] += n;
}

/// Whether the card takes the numbers of OpenGL's lights and
/// materials: all finite, and no more lights than it has slots.
pub fn can_light(gl: &Gl) -> bool {
    let finite = |numbers: &[f32]| numbers.iter().all(|n| n.is_finite());
    let material = |m: &Material| {
        finite(&[m.diffuse, m.ambient, m.specular, m.emissive].concat()) && m.power.is_finite()
    };
    gl.lighting.as_ref().is_none_or(|l| {
        l.lights.len() <= LIGHTS
            && material(&l.material)
            && l.back.as_ref().is_none_or(material)
            && finite(&l.ambient)
            && l.lights.iter().all(|l| {
                finite(&[l.diffuse, l.specular, l.ambient].concat())
                    && finite(&[l.position, l.direction, l.attenuation].concat())
                    && finite(&[l.range, l.falloff, l.theta, l.phi])
            })
    })
}

/// Draw OpenGL's primitives of the vertices `packed`, which aren't in
/// screen space and are in the card's layout for `layout` already
/// (`card_layout`, `card_vertex`), with the card transforming and
/// lighting them by the device `d`'s matrices and OpenGL's lights and
/// materials `gl`. `lists` are
/// the primitives in their order, as lists of points (1), lines (2)
/// or triangles (4) with the places of their vertices. False, with
/// nothing drawn, when the card can't take the state: OpenGL's layer
/// decides which draws come here (`opengl32::tnl`), and sends none
/// that this refuses.
pub fn draw_gl(
    cpu: &mut Cpu,
    d: &Device,
    setup: &Setup,
    gl: &Gl,
    layout: &Layout,
    packed: &[u32],
    lists: &[(u32, Vec<u32>)],
) -> bool {
    let (fvf, size) = card_layout(layout, 0);
    let count = packed.len() / size;
    let inside = |order: &[u32]| order.iter().all(|&i| (i as usize) < count);
    if setup.lighting.is_some()
        || !can_transform(d, setup, layout)
        || !can_light(gl)
        || !lists.iter().all(|(_, order)| inside(order))
    {
        return false;
    }
    let Some(card) = bind_as(cpu, d, setup, true, Some(gl)) else {
        return false;
    };
    if card.clip[0] == card.clip[2] || card.clip[1] == card.clip[3] {
        return true;
    }
    let kind_of = |kind: u32| match kind {
        1 => pipeline::POINTLIST,
        2 => pipeline::LINELIST,
        _ => pipeline::TRIANGLELIST,
    };
    match lists {
        // One list that fits a command with all the vertices, as most
        // do, is the words as they are and the places: the card
        // transforms a vertex only if a place names it. They go straight
        // to the end of the card's queue.
        [(kind, order)]
            if count <= 0x1_0000
                && 5 + packed.len() + order.len().div_ceil(2) <= COMMAND_WORDS =>
        {
            let mut places = std::mem::take(&mut hal(cpu).room.places);
            places.extend(order.iter().map(|&i| i as u16));
            cpu.bus.toadforce_submit_with(|_, words| {
                words.reserve(5 + packed.len() + places.len().div_ceil(2));
                encode::draw_indexed(words, kind_of(*kind), fvf, count as u32, packed, &places);
            });
            places.clear();
            hal(cpu).room.places = places;
            drew(cpu, &card);
        }
        _ => {
            let mut words = Vec::new();
            let put = |words: &mut Vec<u32>, i: usize| {
                words.extend_from_slice(&packed[i * size..][..size])
            };
            let mut named = Named::default();
            for (kind, order) in lists {
                let (kind, order) = (kind_of(*kind), Some(order.as_slice()));
                let limit = COMMAND_WORDS;
                words_of(&mut words, &mut named, fvf, size, count, put, kind, order, limit);
            }
            if !words.is_empty() {
                submit(cpu, &words);
                drew(cpu, &card);
            }
        }
    }
    true
}

/// Draw `kind` primitives of the device `d`'s transformed vertices of
/// `layout` at `from` in the program's memory, from there to the
/// card's queue (`direct`): the triangles drawn, or None for a draw
/// the pipeline keeps, with nothing drawn.
pub fn draw_screen(
    cpu: &mut Cpu,
    d: &Device,
    setup: &Setup,
    layout: &Layout,
    kind: u32,
    from: &Source,
) -> Option<u32> {
    let drawn = direct::draw(cpu, d, setup, layout, kind, from);
    if drawn.is_some() {
        let counts = &mut hal(cpu).screen_draws;
        counts[0] += 1;
        counts[1] += from.count as u64;
    }
    drawn
}

impl Rasterizer for Raster<'_> {
    fn triangle(&mut self, v: &[ScreenVertex; 3]) {
        self.add(4, v);
    }

    fn line(&mut self, v: &[ScreenVertex; 2]) {
        self.add(2, v);
    }

    fn point(&mut self, v: &ScreenVertex) {
        self.add(1, std::slice::from_ref(v));
    }
}

/// Fill rectangles (left, top, right, bottom) of the device `d`'s render
/// target and depth buffer as `fill` says, or the whole target with no
/// rectangles: the card's `CLEAR`.
pub fn clear(cpu: &mut Cpu, d: &Device, rects: &[[i32; 4]], fill: Fill) {
    let Some(target) = target(cpu, d) else {
        return;
    };
    let (width, height) = (target.colour.width as i32, target.colour.height as i32);
    let list: Vec<Rect> = rects
        .iter()
        .map(|r| [r[0].max(0), r[1].max(0), r[2].min(width), r[3].min(height)])
        .filter(|r| r[0] < r[2] && r[1] < r[3])
        .map(|r| Rect {
            left: r[0] as u32,
            top: r[1] as u32,
            width: (r[2] - r[0]) as u32,
            height: (r[3] - r[1]) as u32,
        })
        .collect();
    // Rectangles all past the target clear nothing; an empty list is
    // the whole of each buffer.
    if list.is_empty() && !rects.is_empty() {
        return;
    }
    let depth = target.depth.map(|depth| depth.format);
    let mut flags = 0;
    if fill.target.is_some() {
        flags |= level1::CLEAR_COLOUR;
    }
    if fill.depth.is_some() && depth.is_some() {
        flags |= level1::CLEAR_DEPTH;
    }
    if fill.stencil.is_some() && depth == Some(Format::D24S8) {
        flags |= level1::CLEAR_STENCIL;
    }
    if flags == 0 {
        return;
    }
    let z = fill.depth.unwrap_or(1.0);
    let z = if z.is_finite() {
        z.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let mut sent = sent(cpu);
    let mut words = Vec::new();
    if sent.target != Some(target) {
        encode::render_target(&mut words, Some(&target));
        sent.target = Some(target);
    }
    encode::clear(
        &mut words,
        flags,
        fill.target.unwrap_or(0),
        z,
        fill.stencil.unwrap_or(0) & 0xFF,
        &list,
    );
    submit(cpu, &words);
    hal(cpu).told.put(sent, None);
    let c = target.colour;
    if flags & level1::CLEAR_COLOUR != 0 {
        let whole = [crate::win32::gdi32::Rect {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        }];
        let drawn: Vec<_> = list
            .iter()
            .map(|r| crate::win32::gdi32::Rect {
                left: r.left as i32,
                top: r.top as i32,
                right: (r.left + r.width) as i32,
                bottom: (r.top + r.height) as i32,
            })
            .collect();
        let drawn = if drawn.is_empty() { &whole[..] } else { &drawn };
        screen::drew_rects(cpu, c.offset, c.pitch, c.format.bytes(), drawn, true);
        surface::changed(cpu, d.target);
    }
    if flags & (level1::CLEAR_DEPTH | level1::CLEAR_STENCIL) != 0
        && let Some(z) = super::super::device::depth_buffer(cpu, d)
    {
        surface::changed(cpu, z);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toadforce::command;
    use crate::toadforce::level1::{Command, Indices, Vertices};

    /// A copy of the surface `surface`, told apart by `start`.
    fn copy(surface: u32, start: u32) -> Cached {
        Cached {
            surface,
            start,
            ..Cached::default()
        }
    }

    /// The `start`s of the copies of `surface`, by `Copies::of`.
    fn starts(copies: &Copies, surface: u32) -> Vec<u32> {
        copies.of(surface).iter().map(|&place| copies.list[place].start).collect()
    }

    /// A device of Direct3D 5 whose fog goes by a w with the camera in it
    /// leaves the pipeline all its draws, the ones without fog too, so that
    /// a second pass over a surface meets the depths of the first (#1132).
    /// So does one of Direct3D 6 before its first world or view matrix. The
    /// setups here have no fog.
    #[test]
    fn a_device_whose_fog_the_card_lacks_has_all_its_draws_in_the_pipeline() {
        let layout = Layout::of(pipeline::FVF_LVERTEX).unwrap();
        let set = |version: u32, mode: u32, camera: f32, view_set: bool| {
            let mut d = Device::new(version, 0, 0, 0, 2);
            *d.view_set = view_set;
            d.set_state(states::RS_FOGVERTEXMODE, mode);
            let mut setup = Setup::default();
            (setup.projection[11], setup.projection[15]) = (0.5, camera);
            can_transform(&d, &setup, &layout)
        };
        let takes = |version, mode, camera| set(version, mode, camera, true);
        let linear = pipeline::FOG_LINEAR;
        assert!(!set(3, linear, 0.0, false));
        assert!(set(3, pipeline::FOG_NONE, 0.0, false));
        assert!(set(7, linear, 0.0, false));
        assert!(takes(2, linear, 0.0));
        assert!(!takes(2, linear, -50.0));
        assert!(takes(2, pipeline::FOG_NONE, -50.0));
        // Direct3D 6 and 7 fog by z.
        assert!(takes(3, linear, -50.0));
        assert!(takes(7, linear, -50.0));
    }

    /// Lights of a viewport that the card can't light with keep the draws
    /// without lighting off the card too, as the fog above does.
    #[test]
    fn lights_the_card_lacks_keep_unlit_draws_in_the_pipeline() {
        let layout = Layout::of(pipeline::FVF_LVERTEX).unwrap();
        let mut d = Device::new(3, 0, 0, 0, 2);
        *d.view_set = true;
        let takes = |own_lights: bool| {
            let setup = Setup {
                own_lights,
                ..Setup::default()
            };
            can_transform(&d, &setup, &layout)
        };
        assert!(takes(false));
        assert!(!takes(true));
    }

    /// The card lights with a D3DLIGHT and a D3DLIGHT2 itself, as its light
    /// models 1 and 2, on an object scaled in any way, and gets each in a
    /// command that says which it is. The numbers that such a light doesn't
    /// go by needn't be numbers. A D3DLIGHT's parallel point light stays
    /// the pipeline's.
    #[test]
    fn the_card_lights_with_the_lights_before_direct3d_7() {
        use pipeline::{Law, Lighting};
        let layout = Layout::of(pipeline::FVF_VERTEX).unwrap();
        let mut d = Device::new(3, 0, 0, 0, 2);
        *d.view_set = true;
        let light = |law: Law, kind: u32| pipeline::Light {
            law,
            kind,
            diffuse: [1.0; 4],
            position: [1.0, 2.0, 3.0],
            direction: [0.0, 0.0, 1.0],
            attenuation: [1.0, 0.0, 0.0],
            range: if law == Law::Light1 { f32::NAN } else { 50.0 },
            falloff: if law == Law::Light1 { f32::NAN } else { 1.0 },
            theta: 0.5,
            phi: 1.0,
            ..pipeline::Light::default()
        };
        let mut stretched = pipeline::IDENTITY;
        stretched[5] = 3.0;
        let setup = |lights: Vec<pipeline::Light>| Setup {
            world: stretched,
            lighting: Some(Lighting {
                lights,
                ..Lighting::default()
            }),
            ..Setup::default()
        };
        let old = vec![
            light(Law::Light1, pipeline::LIGHT_POINT),
            light(Law::Light1, pipeline::LIGHT_SPOT),
            light(Law::Light1, pipeline::LIGHT_GLSPOT),
            light(Law::Light2, pipeline::LIGHT_SPOT),
            light(Law::Light2, pipeline::LIGHT_DIRECTIONAL),
        ];
        assert!(can_transform(&d, &setup(old.clone()), &layout));
        let parallel = light(Law::Light1, pipeline::LIGHT_PARALLELPOINT);
        assert!(!can_transform(&d, &setup(vec![parallel]), &layout));
        // What the card is sent.
        let mut words = Vec::new();
        let mut sent = Sent::reset();
        let lights: Vec<Light> = old.iter().map(|light| light.card()).collect();
        send_lights(&mut words, &mut sent.geometry, &lights);
        let commands: Vec<&[u32]> = words.chunks(29).take(old.len()).collect();
        let models: Vec<(u32, u32)> = commands.iter().map(|c| (c[2], c[28])).collect();
        let (three, five) = (level1::MODEL_THREE << 8, level1::MODEL_FIVE << 8);
        let kinds = [
            (level1::LIGHT_POINT, three),
            (level1::LIGHT_SPOT, three),
            (level1::LIGHT_POINT, three),
            (level1::LIGHT_SPOT, five),
            (level1::LIGHT_DIRECTIONAL, five),
        ];
        assert_eq!(models, kinds);
        for command in commands {
            let opcode = command[0] as u16;
            assert!(level1::decode(opcode, command, 0).is_ok(), "{command:X?}");
        }
    }

    #[test]
    fn a_keyed_palette_has_the_keyed_copy_s_entries_and_the_key_s_index() {
        let mut pal = [0x8012_3456; 256];
        pal[7] = 0;
        // Unkeyed: the palette as it is.
        assert_eq!(keyed_palette(pal, None), Some((pal, None)));
        // Keyed by entry 3: it is 0, a clear black entry 1, and the card
        // keys index 3.
        let (keyed, key) = keyed_palette(pal, Some((3, 3))).unwrap();
        assert_eq!(
            (keyed[3], keyed[7], keyed[4], key),
            (0, 1, 0x8012_3456, Some(3))
        );
        // A high value below the low one is the low one.
        assert_eq!(keyed_palette(pal, Some((3, 1))).unwrap().1, Some(3));
        // A range of entries: the card can't key it.
        assert_eq!(keyed_palette(pal, Some((3, 4))), None);
        // A key above 0xFF keys nothing, and the card keys nothing.
        let (keyed, key) = keyed_palette(pal, Some((0x105, 0x105))).unwrap();
        assert_eq!((keyed[5], keyed[7], key), (0x8012_3456, 1, None));
    }

    /// A copy has the levels that AddAttachedSurface put under its
    /// texture, as long as each halves and has the format of the top,
    /// and is out of date when one of them changes or goes.
    #[test]
    fn a_copy_has_the_levels_attached_to_its_texture() {
        use crate::win32::ddraw::d3d::texture::halving_levels;
        use crate::win32::ddraw::{Object, add_object};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let ids: Vec<u32> = (0..3)
            .map(|level| {
                let s = surface::Surface {
                    caps: [surface::DDSCAPS_TEXTURE | surface::DDSCAPS_MIPMAP, 0, 0, 0],
                    width: 4 >> level,
                    height: 4 >> level,
                    format: surface::rgb_format(16),
                    mipmaps: 3 - level,
                    ..surface::Surface::default()
                };
                let object = Object {
                    surface: Some(s),
                    ..Object::default()
                };
                add_object(&mut cpu, object)
            })
            .collect();
        for (above, level) in [(ids[0], ids[1]), (ids[1], ids[2])] {
            crate::win32::ddraw::links::add(state(&mut cpu), above, level, 8, false);
        }
        assert_eq!(halving_levels(&mut cpu, ids[0]), ids);
        let before = stamp_of(state(&mut cpu), ids[0]);
        assert_eq!(stamp_of(state(&mut cpu), ids[0]), before);
        surface::changed(&mut cpu, ids[2]);
        let after = stamp_of(state(&mut cpu), ids[0]);
        assert_ne!(after, before);
        state(&mut cpu).surface_mut(ids[2]).unwrap().format = surface::rgb_format(32);
        assert_eq!(halving_levels(&mut cpu, ids[0]), ids[..2]);
        let top = state(&mut cpu).surface_mut(ids[0]).unwrap();
        top.attached.clear();
        top.mipmaps = 1;
        assert_ne!(stamp_of(state(&mut cpu), ids[0]), after);
        assert_eq!(halving_levels(&mut cpu, ids[0]), ids[..1]);
    }

    /// A copy of the texture of `surface` as a converted copy has it.
    fn converted(surface: u32, start: u32) -> Cached {
        let mut c = copy(surface, start);
        c.texture.format = Format::A8R8G8B8;
        c
    }

    /// A block of `surface`'s palette, with the hash `variant`.
    fn palette(surface: u32, start: u32, variant: u32) -> Cached {
        let mut c = copy(surface, start);
        c.texture.format = Format::P8;
        c.variant = variant;
        c
    }

    #[test]
    fn a_palette_s_block_is_found_by_its_entries_as_well_as_its_hash() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        // Two sets of entries with one hash: they differ only in the
        // top bit of two entries' alpha.
        let one: [u32; 256] = std::array::from_fn(|i| 0x7F00_0000 | i as u32);
        let mut two = one;
        two[3] ^= 0x8000_0000;
        two[7] ^= 0x8000_0000;
        let variant = hash(one.iter().copied().chain([0]));
        assert_eq!(hash(two.iter().copied().chain([0])), variant);
        let bytes = |pal: [u32; 256]| -> [u8; PALETTE_BYTES as usize] {
            std::array::from_fn(|i| pal[i / 4].to_le_bytes()[i % 4])
        };
        for (start, pal) in [(0x1000, one), (0x2000, two), (0x3000, one)] {
            cpu.bus.vbe.vram[start..start + 1024].copy_from_slice(&bytes(pal));
        }
        let copies = &mut hal(&mut cpu).textures;
        // A copy with the hash and the bytes is no palette's block.
        let mut copy = converted(5, 0x3000);
        copy.variant = variant;
        copies.push(copy);
        copies.push(palette(5, 0x1000, variant));
        copies.push(palette(5, 0x2000, variant));
        let found = |cpu: &Cpu, pal, variant| {
            let place = palette_block(cpu, 5, variant, &bytes(pal))?;
            Some(cpu.bus.win32.ddraw.hal_toadforce.textures.list[place].start)
        };
        assert_eq!(found(&cpu, one, variant), Some(0x1000));
        assert_eq!(found(&cpu, two, variant), Some(0x2000));
        // Entries no block has, and a hash no block has.
        let mut three = one;
        three[0] = 0;
        assert_eq!(found(&cpu, three, variant), None);
        assert_eq!(found(&cpu, one, variant ^ 2), None);
    }

    /// A kept bind marks what the bind it skips would have: the copy of
    /// a texture it copies, and the block of the palette it samples a
    /// texture through, not the surface's other blocks.
    #[test]
    fn a_kept_bind_uses_its_copies_and_its_palettes_blocks_again() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let h = hal(&mut cpu);
        h.clock = 10;
        h.textures.push(converted(5, 0x1000));
        h.textures.push(palette(5, 0x2000, 1));
        h.textures.push(palette(6, 0x3000, 1));
        h.textures.push(palette(6, 0x4000, 1));
        let mut copies = [(0, 0); UNITS as usize];
        copies[0] = (5, 1);
        let mut palettes = [(0, 0); UNITS as usize];
        palettes[1] = (6, 0x4000);
        let kept = Kept {
            device: 0,
            objects: 0,
            pid: 0,
            lit: false,
            view_map: ViewMap::default(),
            by_w: false,
            setup: None,
            gl: None,
            copies,
            palettes,
            card: Card::default(),
        };
        h.told.put(Box::new(Sent::reset()), Some(kept));
        used_again(&mut cpu);
        let used: Vec<(u32, u32)> = hal(&mut cpu)
            .textures
            .list
            .iter()
            .map(|c| (c.start, c.used))
            .collect();
        assert_eq!(used, [(0x1000, 11), (0x2000, 0), (0x3000, 0), (0x4000, 11)]);
    }

    #[test]
    fn copies_find_each_surface_s_copies_in_order_after_any_change() {
        let mut copies = Copies::default();
        for (surface, start) in [(7, 1), (9, 2), (7, 3), (5, 4), (9, 5)] {
            copies.push(copy(surface, start));
        }
        assert_eq!(starts(&copies, 7), [1, 3]);
        assert_eq!(starts(&copies, 9), [2, 5]);
        assert_eq!(starts(&copies, 8), [] as [u32; 0]);
        let taken = copies.take(|c| c.start == 2 || c.surface == 5);
        let taken: Vec<u32> = taken.iter().map(|c| c.start).collect();
        assert_eq!(taken, [2, 4]);
        assert_eq!(starts(&copies, 7), [1, 3]);
        assert_eq!(starts(&copies, 9), [5]);
        assert_eq!(starts(&copies, 5), [] as [u32; 0]);
        // A saved state has the list, and its places come back with it.
        let mut w = crate::savestate::Writer::new();
        crate::savestate::State::save(&copies, &mut w);
        let mut loaded = Copies::default();
        loaded.push(copy(1, 99));
        crate::savestate::State::load(&mut loaded, &mut crate::savestate::Reader::new(&w.buf))
            .expect("the copies load back");
        assert_eq!(starts(&loaded, 7), [1, 3]);
        assert_eq!(starts(&loaded, 9), [5]);
        assert_eq!(starts(&loaded, 1), [] as [u32; 0]);
        loaded.clear();
        assert_eq!(starts(&loaded, 7), [] as [u32; 0]);
    }

    #[test]
    fn nonzero_boolean_render_states_enable_the_toadforce_state() {
        let blend = states::render(states::RS_ALPHABLENDENABLE).unwrap();
        let z_write = states::render(states::RS_ZWRITEENABLE).unwrap();
        let src_blend = states::render(states::RS_SRCBLEND).unwrap();
        for state in [blend, z_write] {
            assert_eq!(checked(state, 0), 0);
            assert_eq!(checked(state, 1), 1);
            assert_eq!(checked(state, 2), 1);
            assert_eq!(checked(state, 3), 1);
            assert_eq!(checked(state, u32::MAX), 1);
        }
        assert_eq!(checked(src_blend, 5), 5);
        assert_eq!(checked(src_blend, u32::MAX), src_blend.reset);
    }

    /// The card gets the factor and the units of OpenGL's polygon offset
    /// as they are, with their signs, and what Direct3D 7 has no state for
    /// stays off the card.
    #[test]
    fn a_polygon_offset_keeps_its_factor_and_units_apart() {
        let numbers = [
            states::RS_ZBIAS,
            states::RS_SLOPESCALEDEPTHBIAS,
            states::RS_DEPTHBIAS,
        ];
        let card = |d: &Device, depth| {
            numbers.map(|s| {
                let def = states::render(s).unwrap();
                render_value(d, def, &Setup::default(), Some(depth), false, None)
            })
        };
        for (factor, units) in [
            (-1.0f32, 2.0f32),
            (1.0, -2.0),
            (0.0, -16.0),
            (-1.5, -4000.0),
        ] {
            let mut d = Device::new(7, 0, 0, 0, 2);
            d.set_state(states::RS_SLOPESCALEDEPTHBIAS, factor.to_bits());
            d.set_state(states::RS_DEPTHBIAS, units.to_bits());
            assert_eq!(card(&d, Format::D16), [0; 3]);
            d.opengl = true;
            for (depth, steps) in [(Format::D16, 65535.0f32), (Format::D24S8, 16777215.0)] {
                let want = [0, factor.to_bits(), (units / steps).to_bits()];
                assert_eq!(card(&d, depth), want, "{factor} {units} {depth:?}");
            }
        }
        let mut d = Device::new(7, 0, 0, 0, 2);
        for (state, want) in [(0, [0; 3]), (2, [2, 0, 0]), (16, [16, 0, 0])] {
            d.set_state(states::RS_ZBIAS, state);
            assert_eq!(card(&d, Format::D16), want);
        }
        // Past 16, the same rule in the other two states: a part of the
        // slope only for marks, which write no depth and don't ask for
        // an equal one.
        for (state, nearer) in [(17, 17.0f32), (32, 32.0), (u32::MAX, -1.0)] {
            d.set_state(states::RS_ZBIAS, state);
            for (writes, func) in [(0, 4), (1, 4), (0, 3)] {
                d.set_state(states::RS_ZWRITEENABLE, writes);
                d.set_state(states::RS_ZFUNC, func);
                d.set_state(states::RS_ZENABLE, 1);
                let slopes = if (writes, func) == (0, 4) { -nearer / 4.0 } else { 0.0 };
                let [z_bias, scale, range] = card(&d, Format::D16);
                assert_eq!((z_bias, f32::from_bits(scale)), (0, slopes));
                assert_eq!(range, (-nearer / 65535.0).to_bits());
            }
        }
    }

    /// The triangles the commands in `words` draw, each as its
    /// vertices' x coordinates, which number the vertices here.
    fn triangles(words: &[u32]) -> Vec<[u32; 3]> {
        let mut found = Vec::new();
        let mut at = 0;
        while at < words.len() {
            let len = command::length(words[at]);
            let Ok(command::Command::Level1(Command::Draw(draw))) =
                command::decode(&words[at..at + len], 1, 1 << 24)
            else {
                panic!("not a draw at word {at}");
            };
            at += len;
            let Vertices::Inline(vertices) = draw.vertices else {
                panic!("vertices in a buffer");
            };
            let x = |i: usize| f32::from_bits(vertices[i * draw.fvf.words]) as u32;
            let order: Vec<usize> = match draw.indices {
                Indices::None => (0..draw.vertex_count()).collect(),
                Indices::Inline { words, count } => (0..count as usize)
                    .map(|i| (words[i / 2] >> (16 * (i % 2)) & 0xFFFF) as usize)
                    .collect(),
                Indices::Buffer { .. } => panic!("indices in a buffer"),
            };
            // As the card takes a list, a strip and a fan
            // (`raster::pieces`), turned so that the vertex a flat
            // triangle gets its colour from is first.
            let n = order.len();
            let of = |t: [usize; 3]| t.map(|i| x(order[i]));
            match draw.primitive {
                4 => found.extend((0..n / 3).map(|i| of([3 * i, 3 * i + 1, 3 * i + 2]))),
                5 => found.extend((2..n).map(|i| match i % 2 {
                    0 => of([i - 2, i - 1, i]),
                    _ => of([i - 2, i, i - 1]),
                })),
                6 => found.extend((2..n).map(|i| of([i - 1, i, 0]))),
                kind => panic!("primitive {kind}"),
            }
        }
        found
    }

    fn numbered(n: usize) -> Vec<Vertex> {
        (0..n)
            .map(|i| Vertex {
                position: [i as f32, 0.0, 0.0, 1.0],
                ..Vertex::default()
            })
            .collect()
    }

    /// `geometry_words`' commands by themselves, made after others: it
    /// adds to what is there, in memory another draw used.
    fn words(
        layout: &Layout,
        weights: usize,
        vertices: Range,
        kind: u32,
        order: Option<&[u32]>,
        limit: usize,
    ) -> Vec<u32> {
        let mut out = vec![7; 3];
        let mut named = Named {
            places: vec![1; 9],
            indices: vec![2; 9],
        };
        geometry_words(&mut out, &mut named, layout, weights, vertices, kind, order, limit);
        assert_eq!(out[..3], [7; 3]);
        out.split_off(3)
    }

    /// Vertices taken straight from the program's bytes are the card's
    /// words of the same vertices read first, whatever is in them: for
    /// every position with its weights, every part there and not, sets
    /// of one to four numbers, and what the card has no part for (the
    /// matrices' indices and the reserved dword), in one command and in
    /// several.
    #[test]
    fn a_vertex_goes_from_the_programs_bytes_to_the_card_as_if_read_first() {
        let mut next = 0x2545_F491_4F6C_DD1Du64;
        let mut random = || {
            next ^= next << 13;
            next ^= next >> 7;
            next ^= next << 17;
            (next >> 16) as u32
        };
        let order: Vec<u32> = (0..30).map(|i| i * 7 % 24).collect();
        let mut layouts = 0;
        // XYZ and XYZB1 to B5, and those with the matrices' indices.
        let positions = [0x002, 0x006, 0x008, 0x00A, 0x00C, 0x00E]
            .into_iter()
            .chain([0x1006, 0x1008, 0x100A, 0x100C, 0x100E]);
        for position in positions {
            // The normal, the reserved dword and the two colours.
            for parts in 0..16 {
                for sets in 0..=8 {
                    // How many numbers each set has.
                    let sizes = random() << 16;
                    let fvf = position | parts << 4 | sets << 8 | sizes;
                    let Some(layout) = Layout::of_d3d8(fvf) else {
                        continue;
                    };
                    layouts += 1;
                    let bytes: Vec<u8> = (0..layout.size / 4 * 24)
                        .flat_map(|_| random().to_le_bytes())
                        .collect();
                    let read: Vec<Vertex> = bytes
                        .chunks_exact(layout.size as usize)
                        .map(|vertex| layout.read(vertex))
                        .collect();
                    for weights in 0..=layout.weights.min(3) as usize {
                        for order in [None, Some(&order[..])] {
                            for limit in [COMMAND_WORDS, 300] {
                                let kind = pipeline::TRIANGLELIST;
                                let of = |v| words(&layout, weights, v, kind, order, limit);
                                let straight = of(Range::Bytes(&bytes, &layout));
                                assert!(command::framed(&straight), "{fvf:X}");
                                assert_eq!(straight, of(Range::Read(&read)), "{fvf:X}");
                            }
                        }
                    }
                }
            }
        }
        assert!(layouts > 1000, "{layouts}");
    }

    #[test]
    fn a_draw_too_large_for_one_command_goes_as_lists_of_the_same_triangles() {
        let layout = Layout::of(0x002).unwrap();
        let vertices = numbered(40);
        let order: Vec<u32> = (0..60).map(|i| (i * 7 % 40) as u32).collect();
        for kind in [
            pipeline::TRIANGLELIST,
            pipeline::TRIANGLESTRIP,
            pipeline::TRIANGLEFAN,
        ] {
            for order in [None, Some(&order[..])] {
                let words = |limit| words(&layout, 0, Range::Read(&vertices), kind, order, limit);
                let whole = words(COMMAND_WORDS);
                assert_eq!(command::length(whole[0]), whole.len(), "one command");
                // A command of 30 words holds few triangles.
                let split = words(30);
                assert!(command::framed(&split));
                let mut at = 0;
                let mut commands = 0;
                while at < split.len() {
                    assert!(command::length(split[at]) <= 30);
                    at += command::length(split[at]);
                    commands += 1;
                }
                assert!(commands > 3, "{commands} commands");
                assert_eq!(triangles(&split), triangles(&whole), "kind {kind}");
            }
        }
    }

    #[test]
    fn an_indexed_draw_sends_the_vertices_its_indices_name() {
        let layout = Layout::of(0x002).unwrap();
        let vertices = numbered(1000);
        let order = [998, 3, 500, 3, 500, 999];
        let words = words(
            &layout,
            0,
            Range::Read(&vertices),
            pipeline::TRIANGLELIST,
            Some(&order),
            COMMAND_WORDS,
        );
        // The header, the kind, the layout and the two counts, four
        // vertices of three words and six indices in three.
        assert_eq!(words.len(), 5 + 4 * 3 + 3);
        assert_eq!(triangles(&words), [[998, 3, 500], [3, 500, 999]]);
    }

    /// The `DRAW` commands a batch of `n` triangles of screen vertices
    /// numbered by x becomes, drawn with `card`.
    fn screen_draws(card: Card, n: usize) -> Vec<u32> {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut raster = Raster::new(&mut cpu, card);
        for t in 0..n {
            let v = |i: usize| ScreenVertex {
                x: (3 * t + i) as f32,
                tex: std::array::from_fn(|set| [set as f32, 1.0, 2.0, 3.0]),
                ..ScreenVertex::default()
            };
            raster.triangle(&[v(0), v(1), v(2)]);
        }
        raster.close();
        std::mem::take(&mut raster.words)
    }

    #[test]
    fn screen_vertices_carry_a_set_of_two_or_four_numbers_for_each_stage() {
        for sets in 0..=UNITS as usize {
            for projected in [false, true] {
                let card = Card {
                    sets,
                    projected,
                    ..Card::default()
                };
                let words = screen_draws(card, 1);
                let Ok(command::Command::Level1(Command::Draw(draw))) =
                    command::decode(&words, 1, 1 << 24)
                else {
                    panic!("{sets} sets, projected {projected}: not a draw the card takes");
                };
                let numbers = if projected { 4 } else { 2 };
                assert_eq!(draw.fvf.words, 6 + sets * numbers);
                assert_eq!(draw.fvf.words, card.layout().1);
                for (set, &(at, n)) in draw.fvf.sets[..sets].iter().enumerate() {
                    assert_eq!((at as usize, n as usize), (6 + set * numbers, numbers));
                }
                assert_eq!(draw.fvf.sets[sets], (0, 0));
            }
        }
    }

    #[test]
    fn a_large_batch_goes_in_commands_the_length_field_holds() {
        // Four sets of four numbers: 22 words a vertex, so 9000
        // vertices are three times what a command holds.
        let card = Card {
            sets: UNITS as usize,
            projected: true,
            ..Card::default()
        };
        let words = screen_draws(card, 3000);
        assert!(command::framed(&words));
        let mut at = 0;
        let mut commands = 0;
        while at < words.len() {
            let len = command::length(words[at]);
            assert!(len <= COMMAND_WORDS, "{len} words");
            at += len;
            commands += 1;
        }
        assert!(commands >= 4, "{commands} commands");
        let want: Vec<[u32; 3]> = (0..3000)
            .map(|t| [3 * t, 3 * t + 1, 3 * t + 2].map(|i| i as u32))
            .collect();
        assert_eq!(triangles(&words), want);
    }
}
