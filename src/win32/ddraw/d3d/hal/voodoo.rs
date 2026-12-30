//! The HAL: Direct3D's drawing on the card, through the Glide layer
//! (`win32::glide::api`), as 3dfx's Direct3D driver drew on a Banshee
//! or Voodoo3.
//!
//! Before each batch of primitives `bind` puts the device's state on
//! the card: the render target and depth buffer are the surfaces' blocks
//! of the card's memory, the texture stages become the texture units'
//! and the color and alpha combine units' functions, and blending, the
//! alpha test, depth and fog become Glide's. What the card can't do is
//! done the nearest way it can, and ValidateDevice says which
//! operations those are. `Card` then takes the pipeline's screen
//! vertices and draws them with Glide's triangle setup.
//!
//! On a Voodoo Graphics or Voodoo2 add-on card (the 3dfx device of
//! `voodoo.rs`) the render target is the card's front or back buffer,
//! drawn into through Glide's render buffer, and the depth buffer is
//! its auxiliary buffer.
//!
//! On a Banshee or Voodoo3 a texture surface in video memory that the
//! card can sample as it is (565, 1555, 4444 or 8-bit paletted, a
//! power-of-two size up to 256, aspect up to 8 to 1, rows without
//! padding) is sampled where it is, with the mipmap levels that follow
//! it the way the card lays them out; its color key is the card's
//! chroma key. An 8-bit texture whose palette has alpha takes the
//! card's palette of 6 bits each of alpha, red, green and blue, unless
//! it is keyed and the chroma key can't tell the keyed entries from the
//! others there.
//!
//! Other textures are copied into a heap of the card's memory, a block
//! of video memory the HAL takes from DirectDraw when it first draws
//! (on an add-on card, each texture unit's own memory), as 565, 1555
//! or 4444, power-of-two sizes up to 256 and aspects up to 8 to 1. A
//! texture is copied again when its surface changed (its uniqueness
//! value, which Unlock, Blt and Load change), or a level that
//! AddAttachedSurface put under it, and the least recently used ones
//! make room when the heap is full. A texture with a source
//! color key, drawn with D3DRENDERSTATE_COLORKEYENABLE, is copied with
//! the keyed texels' alpha 0, and the alpha test leaves them out: as
//! 1555, or as 4444 when its alpha has steps between clear and opaque,
//! which the other texels keep. A clear one keeps alpha 0 and is left
//! out too, and any other has at least one step above 0.

use super::super::super::surface::{self, DDPF_PALETTEINDEXED8, KEY_SRC_BLT, MEM_CARD, Surface};
use super::super::super::{Format, current_pid, display, state, voodoo};
use super::super::device::{
    Device, RS_DEPTHBIAS, RS_FOGENABLE, RS_FOGTABLEMODE, RS_SLOPESCALEDEPTHBIAS, RS_SPECULARENABLE,
    RS_TEXTUREFACTOR, RS_TEXTUREMAPBLEND, RS_ZENABLE, RS_ZFUNC, RS_ZWRITEENABLE, TA_DIFFUSE,
    TA_TEXTURE, TA_TFACTOR, TOP_ADD, TOP_BLENDCURRENTALPHA, TOP_BLENDDIFFUSEALPHA,
    TOP_BLENDTEXTUREALPHA, TOP_DISABLE, TOP_MODULATE, TOP_SELECTARG1, TOP_SELECTARG2, TOP_SUBTRACT,
    TSS_ADDRESSU, TSS_ADDRESSV, TSS_ALPHAARG1, TSS_ALPHAARG2, TSS_ALPHAOP, TSS_COLORARG1,
    TSS_COLORARG2, TSS_COLOROP, TSS_MAGFILTER, TSS_MINFILTER, TSS_MIPFILTER,
    TSS_TEXTURETRANSFORMFLAGS,
};
use super::super::pipeline::{self, Rasterizer, ScreenVertex, Setup};
use super::super::shadow::Unplaced;
use super::super::texture::{has_alpha, palette_argb};
use crate::cpu::Cpu;
use crate::win32::glide::api::{self, TexInfo, TmuVertex, Vertex};
use crate::win32::glide::hw;

/// A texture in the heap: the surface it is of and its uniqueness value
/// then, what kind of copy it is (`variant`), the texture unit whose
/// memory it is in (0 on a Banshee or Voodoo3, whose units share it),
/// where it is, and when it was last drawn with.
#[derive(Clone, Debug, Default)]
pub struct Cached {
    pub surface: u32,
    pub tmu: u32,
    pub uniqueness: u32,
    pub variant: u32,
    pub start: u32,
    pub size: u32,
    pub info: [u32; 4],
    pub keyed: bool,
    pub used: u32,
}

crate::state_fields!(Cached {
    surface,
    tmu,
    uniqueness,
    variant,
    start,
    size,
    info,
    keyed,
    used
});

/// The HAL's state: the system's, as there is one card.
#[derive(Clone, Debug, Default)]
pub struct Hal {
    /// The process whose devices draw, and the texture heap's block of
    /// video memory and its size (0: none). An add-on card has no block:
    /// its texture units' memories are the heap.
    pub pid: u32,
    pub heap: u32,
    pub heap_len: u32,
    pub textures: Vec<Cached>,
    /// A count of binds, for the least recently used texture.
    pub clock: u32,
    /// The palette each texture unit has, by its hash.
    pub palettes: [u32; 2],
    /// The 16-bit shadows of 24- and 32-bit render targets and depth
    /// buffers (`shadow.rs`).
    pub shadows: Vec<super::super::shadow::Shadow>,
    /// The `Undrawn` reasons logged so far, one bit each,
    /// `GRADED_LOGGED` and `PALETTE_KEYED_LOGGED`.
    pub logged: u32,
}

/// The bit of `Hal::logged` for the first keyed copy that keeps alpha
/// between clear and opaque.
const GRADED_LOGGED: u32 = 1 << 31;

/// The bit of `Hal::logged` for the first keyed texture sampled in
/// place through the 6-6-6-6 palette, keyed by that palette's alpha.
const PALETTE_KEYED_LOGGED: u32 = 1 << 30;

crate::state_fields!(Hal {
    pid,
    heap,
    heap_len,
    textures,
    clock,
    palettes,
    shadows
} skip { logged });

/// Why the card leaves a draw, or a part of it, undone.
#[derive(Clone, Copy, Debug)]
enum Undrawn {
    /// Another process has Glide open.
    Glide,
    /// The render target isn't one the card can draw into: gone, not
    /// in its memory, or on an add-on card not a color buffer of the
    /// mode this process set.
    Target,
    /// The 24 or 32-bit render target's shadow has no room.
    TargetShadow,
    /// The depth buffer isn't in the card's memory.
    Depth,
    /// The 24 or 32-bit depth buffer's shadow has no room.
    DepthShadow,
}

/// Log, the first time for each reason, that the card can't draw into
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
        Undrawn::Glide => "another process has Glide open: draws are not drawn".to_string(),
        Undrawn::Target => format!(
            "the render target ({w}x{h}, {bits} bits) isn't one the card can draw \
             into: draws into it are not drawn"
        ),
        Undrawn::TargetShadow => format!(
            "no video memory for the 16-bit shadow of a {w}x{h} {bits}-bit render \
             target: draws into it are not drawn"
        ),
        Undrawn::Depth => format!(
            "the depth buffer ({w}x{h}, {bits} bits) isn't in the card's memory: \
             draws with it are drawn without the depth test"
        ),
        Undrawn::DepthShadow => format!(
            "no video memory for the 16-bit shadow of a {w}x{h} {bits}-bit depth \
             buffer: draws with it are drawn without the depth test"
        ),
    };
    cpu.bus
        .log_string(&format!("[W32] DDRAW: Direct3D HAL: {what}"));
}

fn hal(cpu: &mut Cpu) -> &mut Hal {
    &mut state(cpu).hal
}

// Render states the HAL reads.
pub const RS_ALPHATESTENABLE: u32 = 15;
const RS_SRCBLEND: u32 = 19;
const RS_DESTBLEND: u32 = 20;
pub const RS_ALPHAREF: u32 = 24;
const RS_ALPHAFUNC: u32 = 25;
pub const RS_DITHERENABLE: u32 = 26;
pub const RS_ALPHABLENDENABLE: u32 = 27;
pub const RS_FOGCOLOR: u32 = 34;
const RS_FOGSTART: u32 = 36;
const RS_FOGEND: u32 = 37;
const RS_FOGDENSITY: u32 = 38;
pub const RS_COLORKEYENABLE: u32 = 41;
const RS_ZBIAS: u32 = 47;

/// The heap's size at the most when it is taken, and the least worth
/// having.
const HEAP_MAX: u32 = 4 << 20;
const HEAP_MIN: u32 = 256 << 10;
/// The video memory a heap that grows leaves free (`grow`).
const GROW_RESERVE: u32 = 1 << 20;

/// How a batch of primitives is drawn: for each of the card's texture
/// units, the factors that turn a texture coordinate into Glide's (its
/// texture's size in Glide's 256 units) and the stage whose coordinates
/// it takes; whether Z or W carries the vertex fog; how the specular
/// color is added; and how far the vertices move to put a pixel's centre
/// where the card has it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Card {
    tmus: [Option<(usize, [f32; 2])>; 2],
    fog_z: bool,
    fog_w: bool,
    affine: bool,
    specular: Specular,
    centre: f32,
}

/// How the specular color is added (D3DRENDERSTATE_SPECULARENABLE).
/// The card iterates one color, so without a texture the diffuse and
/// specular colors are added at the vertices. With one, the specular
/// color is a second pass over the batch's triangles, added to what the
/// first drew: blended with the first's source factor and ONE, the fog
/// color black (which scales it by the fog's 1 - f), and where depth
/// was written, only on pixels of equal depth.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Specular {
    #[default]
    Off,
    Vertices,
    Pass {
        source: u32,
        equal: bool,
    },
}

/// The one-stage affine draws measured on Voodoo3. Both the
/// modulate and decal cases take the texture from argument 1.
/// A texture in an unused argument must not change the viewport cut.
pub(crate) fn affine_texture(d: &Device) -> bool {
    d.textures.first().is_some_and(|&texture| texture != 0)
        && d.stage(1, TSS_COLOROP) == TOP_DISABLE
        && d.stage(0, TSS_TEXTURETRANSFORMFLAGS) == 0
        && matches!(d.stage(0, TSS_COLOROP), TOP_SELECTARG1 | TOP_MODULATE)
        && d.stage(0, TSS_COLORARG1) == TA_TEXTURE
        && d.stage(0, TSS_ALPHAOP) == TOP_SELECTARG1
        && d.stage(0, TSS_ALPHAARG1) == TA_TEXTURE
}

/// Whether the device `d` can be drawn by the card now, and the card's
/// state for it: None draws nothing (no card, the render target isn't
/// in its memory or its shadow has no room, or another process has
/// Glide open), and `undrawn` logs why.
pub fn bind(cpu: &mut Cpu, d: &Device, setup: &Setup) -> Option<Card> {
    let banshee = hw::banshee(cpu);
    let pid = current_pid(cpu);
    let owner = crate::win32::glide::state(cpu).owner;
    if owner != 0 && owner != pid {
        undrawn(cpu, Undrawn::Glide, d.target);
        return None;
    }
    let Some((width, height)) = state(cpu).surface(d.target).map(|s| (s.width, s.height)) else {
        undrawn(cpu, Undrawn::Target, d.target);
        return None;
    };
    if banshee {
        // A 24- or 32-bit target is drawn in its 16-bit shadow.
        let (target_at, target_pitch) = match super::super::shadow::place(cpu, d.target) {
            Ok(place) => place,
            Err(why) => {
                let why = match why {
                    Unplaced::Gone => Undrawn::Target,
                    Unplaced::NoRoom => Undrawn::TargetShadow,
                };
                undrawn(cpu, why, d.target);
                return None;
            }
        };
        super::super::shadow::drawn(cpu, d.target);
        if !crate::win32::glide::state(cpu).gc.active {
            api::attach(cpu, width, height);
        }
        api::set_render_target(cpu, target_at, target_pitch, width, height);
    } else {
        // The add-on card, open for this process by SetDisplayMode.
        let buffer = voodoo::card_buffer(cpu, d.target);
        let open = owner == pid && crate::win32::glide::state(cpu).gc.active;
        let Some(buffer) = buffer.filter(|&b| b <= api::BUFFER_BACKBUFFER && open) else {
            undrawn(cpu, Undrawn::Target, d.target);
            return None;
        };
        if hal(cpu).pid != pid {
            *hal(cpu) = Hal {
                pid,
                ..Hal::default()
            };
        }
        api::render_buffer(cpu, buffer);
    }
    hal(cpu).clock = hal(cpu).clock.wrapping_add(1);

    // The viewport's rectangle.
    let m = &setup.view_map;
    let left = (m.ox + m.bounds[0] * m.sx).max(0.0) as u32;
    let right = ((m.ox + m.bounds[1] * m.sx).max(0.0) as u32).min(width);
    let top = (m.oy - m.bounds[3] * m.sy).max(0.0) as u32;
    let bottom = ((m.oy - m.bounds[2] * m.sy).max(0.0) as u32).min(height);
    // OpenGL's scissor box cuts it down further.
    let [left, top, right, bottom] = match d.scissor {
        Some(s) => [
            left.max(s[0]),
            top.max(s[1]),
            right.min(s[2]),
            bottom.min(s[3]),
        ],
        None => [left, top, right, bottom],
    };
    api::clip_window(cpu, left, top, right.max(left), bottom.max(top));
    api::cull_mode(cpu, api::CULL_DISABLE);
    api::color_mask(cpu, !d.color_off, false);
    // Direct3D's bias and OpenGL's: a device has one of them, the other
    // is 0.
    let level = bias_level(d.state(RS_ZBIAS)).wrapping_add(d.depth_bias);
    api::depth_bias_level(cpu, level);
    api::chromakey_mode(cpu, api::CHROMAKEY_DISABLE);
    // On a Voodoo3, 3dfx's Direct3D driver sets the dithering its
    // Glide 3 does (`api::glide3_dither_mode`): the 2x2 matrix without
    // the alpha blending dither subtraction, for every draw with
    // DITHERENABLE that fixtures/probe-d3d-dither tried on Windows 98 SE.
    // A Banshee is taken to do the same, as in Glide 3. A Voodoo
    // Graphics or Voodoo2 keeps Glide 2's dithering until its driver is
    // measured (#5451).
    let dither = if d.state(RS_DITHERENABLE) != 0 {
        api::DITHER_4X4
    } else {
        api::DITHER_DISABLE
    };
    api::glide3_dither_mode(cpu, dither);

    // Fog: the table by W, or the vertices' through W, the card's W
    // being free while depth is by Z. With depth by W the vertices' fog
    // goes through Z.
    let fog_on = d.state(RS_FOGENABLE) != 0;
    let table = d.state(RS_FOGTABLEMODE);
    let zenable = d.state(RS_ZENABLE);
    let (mut fog_z, mut fog_w) = (false, false);
    if fog_on && table != pipeline::FOG_NONE {
        let (start, end) = (d.state_f(RS_FOGSTART), d.state_f(RS_FOGEND));
        let density = d.state_f(RS_FOGDENSITY);
        let entries: [u8; api::FOG_TABLE_SIZE] = std::array::from_fn(|i| {
            let w = fog_table_index_to_w(i as i32);
            let f = pipeline::fog_factor(table, start, end, density, w);
            ((1.0 - f) * 255.0) as u8
        });
        api::fog_table(cpu, &entries);
        api::fog_mode(cpu, api::FOG_WITH_TABLE);
    } else if fog_on && zenable == 2 {
        fog_z = true;
        api::fog_mode(cpu, api::FOG_WITH_ITERATED_Z);
    } else if fog_on {
        fog_w = true;
        api::fog_mode(cpu, api::FOG_WITH_ITERATED_W);
    } else {
        api::fog_mode(cpu, api::FOG_DISABLE);
    }
    api::fog_color_value(cpu, d.state(RS_FOGCOLOR) & 0xFF_FFFF);
    // The texture units' W apart from the card's when that is the fog,
    // and when a stage's coordinates are projected: its unit's W is
    // then what they are divided by, times the card's. With affine
    // coordinates the units use 1 instead of the card's reciprocal W.
    let projected = (0..2)
        .any(|stage| d.stage(stage, TSS_TEXTURETRANSFORMFLAGS) & pipeline::TTFF_PROJECTED != 0);
    let hint = if fog_w || projected || setup.affine.is_some() {
        api::STWHINT_W_DIFF_TMU0 | api::STWHINT_W_DIFF_TMU1
    } else {
        0
    };
    api::hints(cpu, api::HINT_STWHINT, hint);

    // Depth: the render target's depth buffer, Z or W. On an add-on card
    // it is the auxiliary buffer. A shadow is ahead of its surface only
    // when the card writes depth into it.
    let z = super::super::device::depth_buffer(cpu, d).and_then(|z| {
        let place = if banshee {
            super::super::shadow::place(cpu, z).map(Some)
        } else if voodoo::card_buffer(cpu, z) == Some(api::BUFFER_AUXBUFFER) {
            Ok(None)
        } else {
            Err(Unplaced::Gone)
        };
        match place {
            Ok(_) if zenable != 0 && d.state(RS_ZWRITEENABLE) != 0 => {
                super::super::shadow::drawn(cpu, z);
            }
            Err(why) if zenable != 0 => {
                let why = match why {
                    Unplaced::Gone => Undrawn::Depth,
                    Unplaced::NoRoom => Undrawn::DepthShadow,
                };
                undrawn(cpu, why, z);
            }
            _ => {}
        }
        place.ok()
    });
    match z {
        Some(place) if zenable != 0 => {
            if let Some((at, pitch)) = place {
                api::set_depth_buffer(cpu, at, pitch);
            }
            let mode = if zenable == 2 {
                api::DEPTHBUFFER_WBUFFER
            } else {
                api::DEPTHBUFFER_ZBUFFER
            };
            api::depth_buffer_mode(cpu, mode);
            api::depth_buffer_function(cpu, compare(d.state(RS_ZFUNC)));
            api::depth_mask(cpu, d.state(RS_ZWRITEENABLE) != 0);
        }
        _ => {
            api::depth_buffer_mode(cpu, api::DEPTHBUFFER_DISABLE);
            api::depth_mask(cpu, false);
        }
    }

    // Blending.
    let mut source = api::BLEND_ONE;
    if d.state(RS_ALPHABLENDENABLE) != 0 {
        let (src, dst) = blend(d.state(RS_SRCBLEND), d.state(RS_DESTBLEND));
        source = src;
        api::alpha_blend_function(cpu, src, dst, api::BLEND_ONE, api::BLEND_ZERO);
    } else {
        api::alpha_blend_function(cpu, api::BLEND_ONE, api::BLEND_ZERO, api::BLEND_ONE, 0);
    }
    let depth_written = z.is_some() && zenable != 0 && d.state(RS_ZWRITEENABLE) != 0;

    // The texture stages.
    let tmus = hw::board(cpu).map_or(1, |b| b.tmus);
    let key = d.state(RS_COLORKEYENABLE) != 0;
    let texture_of = |cpu: &mut Cpu, stage: usize| -> Option<u32> {
        let iface = *d.textures.get(stage)?;
        if iface == 0 {
            return None;
        }
        let (_, id) = super::super::super::this(cpu, iface)?;
        state(cpu).surface(id)?;
        Some(id)
    };
    // A stage whose COLOROP is DISABLE does nothing, ALPHAOP included,
    // so the texture bound to it isn't drawn. Croc 2 draws its plain
    // coloured triangles so (fixtures/probe-d3d-stage-disable).
    let uses_texture = |stage: u32| {
        if d.stage(stage, TSS_COLOROP) == TOP_DISABLE {
            return false;
        }
        let aop = d.stage(stage, TSS_ALPHAOP);
        let color = d.stage(stage, TSS_COLORARG1) & 0xF == TA_TEXTURE
            || d.stage(stage, TSS_COLORARG2) & 0xF == TA_TEXTURE;
        let alpha = aop != TOP_DISABLE
            && (d.stage(stage, TSS_ALPHAARG1) & 0xF == TA_TEXTURE
                || d.stage(stage, TSS_ALPHAARG2) & 0xF == TA_TEXTURE);
        color || alpha
    };
    let first = if uses_texture(0) {
        texture_of(cpu, 0)
    } else {
        None
    };
    let second = if first.is_some() && tmus > 1 && d.stage(1, TSS_COLOROP) != TOP_DISABLE {
        if uses_texture(1) {
            texture_of(cpu, 1)
        } else {
            None
        }
    } else {
        None
    };
    // The card, with the subpixel adjustment Glide turns on, evaluates a
    // pixel at its integer coordinates plus half a pixel. OpenGL's
    // window coordinates put the centre there too; Direct3D's put it on
    // them, so its vertices move half a pixel right and down.
    let centre = if d.opengl { 0.0 } else { 0.5 };
    let mut card = Card {
        fog_z,
        fog_w,
        affine: setup.affine.is_some(),
        centre,
        ..Card::default()
    };
    let (mut keyed, mut graded) = (false, false);
    // Stage 0 is the upstream unit (TMU1) when both are in use, TMU0
    // alone.
    let mut loaded = [false; 2];
    match (first, second) {
        (Some(t0), Some(t1)) => {
            if let Some((scale, k, g)) = load(cpu, d, 0, t0, 1, key) {
                card.tmus[1] = Some((0, scale));
                keyed |= k;
                graded |= g;
                loaded[1] = true;
            }
            if let Some((scale, k, g)) = load(cpu, d, 1, t1, 0, key) {
                card.tmus[0] = Some((1, scale));
                keyed |= k;
                graded |= g;
                loaded[0] = true;
            }
        }
        (Some(t0), None) => {
            if let Some((scale, k, g)) = load(cpu, d, 0, t0, 0, key) {
                card.tmus[0] = Some((0, scale));
                keyed |= k;
                graded |= g;
                loaded[0] = true;
            }
        }
        _ => {}
    }
    for tmu in 0..tmus.min(2) {
        if !loaded[tmu as usize] {
            api::tex_combine(cpu, tmu, 0, 0, 0, 0, false, false);
        }
    }
    let textured = loaded[0];
    // Each unit's own texture coordinates when both draw: without the
    // hint the upstream unit takes the downstream one's.
    if loaded[0] && loaded[1] {
        api::hints(cpu, api::HINT_STWHINT, hint | api::STWHINT_ST_DIFF_TMU1);
    }
    // A keyed texture on the upstream unit alone isn't drawn.
    let keyed = keyed && textured;
    // A keyed texel of stage 0 is left out by its alpha, which the product
    // of the textures' alphas has to keep.
    let modulated = modulates_diffuse(d).filter(|_| !keyed);
    if textured {
        if loaded[1] {
            api::tex_combine(cpu, 1, local(), 0, local(), 0, false, false);
            let (f, factor) = tmu_function(d.stage(1, TSS_COLOROP), d, 1, false);
            // A product with the diffuse alpha is the frame buffer unit's
            // (`stage_alpha`), of what the units give for the other one.
            let alpha_op = match modulated {
                Some(1) => TOP_SELECTARG2,
                Some(_) => TOP_SELECTARG1,
                None => d.stage(1, TSS_ALPHAOP),
            };
            let (af, afactor) = tmu_function(alpha_op, d, 1, true);
            api::tex_combine(cpu, 0, f, factor, af, afactor, false, false);
        } else {
            api::tex_combine(cpu, 0, local(), 0, local(), 0, false, false);
        }
    }
    // D3DTBLEND_MODULATE and MODULATEMASK take the diffuse alpha for a
    // texture without alpha, as Direct3D before 7 has them.
    let legacy = d.version < 7
        && matches!(d.state(RS_TEXTUREMAPBLEND), 2 | 6)
        && d.stage(0, TSS_ALPHAOP) == TOP_SELECTARG1
        && d.stage(0, TSS_ALPHAARG1) & 0xF == TA_TEXTURE;
    let diffuse_alpha = legacy && first.is_some_and(|id| !has_alpha(cpu, id));
    // The alpha test, and the keyed texels it leaves out: the program's
    // test, unless it passes every alpha (ALWAYS, GREATEREQUAL 0,
    // LESSEQUAL 255). A test that passes alpha 0 and not every alpha
    // can't also leave the keyed texels out, and stays the program's.
    let (func, reference) = (d.state(RS_ALPHAFUNC), d.state(RS_ALPHAREF) & 0xFF);
    let passes_all = func == 8 || (func == 7 && reference == 0) || (func == 4 && reference == 0xFF);
    let program_test = d.state(RS_ALPHATESTENABLE) != 0 && !(keyed && passes_all);
    if program_test {
        api::alpha_test_function(cpu, compare(func));
        api::alpha_test_reference_value(cpu, reference);
    } else if keyed {
        api::alpha_test_function(cpu, compare(5));
        api::alpha_test_reference_value(cpu, 0);
    } else {
        api::alpha_test_function(cpu, api::CMP_ALWAYS);
    }
    let tested = keyed || (d.state(RS_ALPHATESTENABLE) != 0 && !passes_all);
    // Whether the program's test passes alpha 0, which the keyed texels
    // have.
    let passes_zero = match func.clamp(1, 8) {
        1 | 5 => false,
        2 => reference > 0,
        3 | 7 => reference == 0,
        6 => reference != 0,
        _ => true,
    };
    // A keyed copy whose texels keep their alpha, under a test that
    // leaves out alpha 0: the key's, or the program's.
    let graded = keyed && graded && !(program_test && passes_zero);
    let both = loaded[0] && loaded[1];
    let alpha = stage_alpha(d, both, diffuse_alpha, modulated.is_some());
    fbi_combine(cpu, d, textured, alpha, keyed, graded, tested);
    if d.state(RS_SPECULARENABLE) != 0 {
        card.specular = if textured {
            Specular::Pass {
                source,
                equal: depth_written,
            }
        } else {
            Specular::Vertices
        };
    }
    Some(card)
}

fn local() -> u32 {
    api::COMBINE_FUNCTION_LOCAL
}

/// The card's depth bias for D3DRENDERSTATE_ZBIAS: the low 16 bits of
/// -2 * ZBIAS, signed. For 0 to 0x4000, each ZBIAS step is 2 depth
/// steps nearer. Above that the value wraps and can be farther. The
/// emulated card adds it to the depth by Z or W, clamps the sum to 0 to
/// 0xFFFF, and compares and stores that. It also adds it to the W that
/// looks up table fog, with the same clamp (`Row::biased` in
/// `src/voodoo/raster.rs`).
///
/// 3dfx's Direct3D driver for the Voodoo3 (4.11.01.1151, on Windows 98
/// SE with DirectX 7) wrote these to zaColor for 0, 1, 2, 16 and 17 by
/// Z and by W, and for 8, 32, 255 and 0xFFFFFFFE (+4) by Z. By W it
/// wrote the same for those four, but W was NaN in those draws, and
/// their program hadn't set a projection. The z and W of the logged
/// vertices didn't change with the state. The other values weren't
/// measured and follow the same formula, and so do the other cards,
/// whose drivers weren't measured.
fn bias_level(zbias: u32) -> i16 {
    zbias.wrapping_mul(2).wrapping_neg() as i16
}

/// The steps of the depth buffer that the card adds to every pixel for
/// OpenGL's polygon offset of `factor` and `units`: the units, where they
/// are all of it and the card's 16 bits hold them. It adds nothing for
/// another offset, which the vertices have whole (`vertex_bias`). Each way
/// keeps the depth to its range once, at the pixels or at the vertices, as
/// the OpenGL 1.3 specification allows (section 3.5.5). With a part in
/// each, a triangle that ends at the far plane could move the wrong way.
pub fn offset_steps([factor, units]: [f32; 2]) -> i16 {
    let steps = units as i16;
    if factor == 0.0 && steps as f32 == units { steps } else { 0 }
}

/// What the vertices of a triangle that OpenGL draws have of its polygon
/// offset (`Setup::vertex_bias`): all of it, unless the card adds it
/// (`offset_steps`). The factor counts the triangle's slopes. Direct3D has
/// no such offset for these cards.
pub fn vertex_bias(d: &Device) -> (f32, f32) {
    if !d.opengl || d.state(RS_ZENABLE) == 0 {
        return (0.0, 0.0);
    }
    let [factor, units] = [RS_SLOPESCALEDEPTHBIAS, RS_DEPTHBIAS].map(|s| d.state_f(s));
    let rest = units - offset_steps([factor, units]) as f32;
    // The offset goes away from the eye, and this towards it.
    (-rest / 65535.0, -factor)
}

/// D3DCMP_ as Glide's comparisons: one less.
fn compare(func: u32) -> u32 {
    func.clamp(1, 8) - 1
}

/// D3DBLEND_ source and destination factors as the card's.
fn blend(src: u32, dst: u32) -> (u32, u32) {
    const ZERO: u32 = 0;
    const SRC_ALPHA: u32 = 1;
    const COLOR: u32 = 2;
    const DST_ALPHA: u32 = 3;
    const ONE: u32 = 4;
    const OM_SRC_ALPHA: u32 = 5;
    const OM_COLOR: u32 = 6;
    const OM_DST_ALPHA: u32 = 7;
    const SATURATE: u32 = 0xF;
    match src {
        // BOTHSRCALPHA and BOTHINVSRCALPHA set both.
        12 => return (SRC_ALPHA, OM_SRC_ALPHA),
        13 => return (OM_SRC_ALPHA, SRC_ALPHA),
        _ => {}
    }
    let s = match src {
        1 => ZERO,
        5 => SRC_ALPHA,
        6 => OM_SRC_ALPHA,
        7 => DST_ALPHA,
        8 => OM_DST_ALPHA,
        9 => COLOR,
        10 => OM_COLOR,
        11 => SATURATE,
        // SRCCOLOR: the card has no source colour as a source factor.
        // With 3dfx's Voodoo3 driver (4.11.01.1151) on Windows 98,
        // Outlaw Racers' rain (SRCCOLOR, ZERO) multiplies the scene by
        // its streaks; read as ONE it was white. Code 2 (the source
        // colour as a destination factor, the destination's as a source
        // one) gives that picture. The picture alone doesn't tell it
        // from the driver swapping the pair to (ZERO, SRC_COLOR), which
        // draws the same.
        3 => COLOR,
        // INVSRCCOLOR: neither, and what the driver does with it isn't
        // known yet.
        4 => ZERO,
        _ => ONE,
    };
    let d = match dst {
        2 => ONE,
        3 => COLOR,
        4 => OM_COLOR,
        5 => SRC_ALPHA,
        6 => OM_SRC_ALPHA,
        7 => DST_ALPHA,
        8 => OM_DST_ALPHA,
        // DESTCOLOR and INVDESTCOLOR: neither as a destination factor.
        9 => ONE,
        _ => ZERO,
    };
    (s, d)
}

/// The function of the texture unit that has stage 1's texture, with
/// stage 0's result from the other unit: for its color, or its alpha.
fn tmu_function(op: u32, d: &Device, stage: u32, alpha: bool) -> (u32, u32) {
    let (a1, a2) = if alpha {
        (d.stage(stage, TSS_ALPHAARG1), d.stage(stage, TSS_ALPHAARG2))
    } else {
        (d.stage(stage, TSS_COLORARG1), d.stage(stage, TSS_COLORARG2))
    };
    let select = |arg: u32| {
        if arg & 0xF == TA_TEXTURE {
            (api::COMBINE_FUNCTION_LOCAL, api::COMBINE_FACTOR_NONE)
        } else {
            (api::COMBINE_FUNCTION_SCALE_OTHER, api::COMBINE_FACTOR_ONE)
        }
    };
    match op {
        TOP_DISABLE => (api::COMBINE_FUNCTION_SCALE_OTHER, api::COMBINE_FACTOR_ONE),
        TOP_SELECTARG1 => select(a1),
        TOP_SELECTARG2 => select(a2),
        TOP_ADD => (
            api::COMBINE_FUNCTION_SCALE_OTHER_ADD_LOCAL,
            api::COMBINE_FACTOR_ONE,
        ),
        TOP_BLENDTEXTUREALPHA => (
            api::COMBINE_FUNCTION_SCALE_OTHER_MINUS_LOCAL_ADD_LOCAL,
            api::COMBINE_FACTOR_ONE_MINUS_LOCAL_ALPHA,
        ),
        // The texture by the upstream unit's alpha, and stage 0's color
        // by the rest. That alpha is stage 0's texture's: the unit has
        // no diffuse alpha, so a stage 0 whose alpha is the diffuse
        // one's blends by the texture's alpha here (#491).
        TOP_BLENDCURRENTALPHA => (
            api::COMBINE_FUNCTION_SCALE_OTHER_MINUS_LOCAL_ADD_LOCAL,
            api::COMBINE_FACTOR_ONE_MINUS_OTHER_ALPHA,
        ),
        // MODULATE and the rest.
        _ => (api::COMBINE_FUNCTION_SCALE_OTHER, api::COMBINE_FACTOR_LOCAL),
    }
}

/// Which of stage 1's alpha arguments, 1 or 2, is the diffuse alpha that
/// it modulates the other one by.
fn modulates_diffuse(d: &Device) -> Option<u32> {
    let diffuse = |state| d.stage(1, state) & 0xF == TA_DIFFUSE;
    if d.stage(1, TSS_ALPHAOP) != TOP_MODULATE || alpha_has_factor(d) {
        return None;
    }
    match (diffuse(TSS_ALPHAARG1), diffuse(TSS_ALPHAARG2)) {
        (true, false) => Some(1),
        (false, true) => Some(2),
        _ => None,
    }
}

/// The alpha operation the frame buffer unit does, with its arguments:
/// stage 0's, on the texture units' result as the texture. `both`: the
/// two units have a texture each. `diffuse_alpha` makes stage 0's alpha
/// the diffuse one, for a stage 0 on its own: with two textures its
/// texture without alpha counts as opaque.
///
/// A stage 0 that is off leaves the diffuse alpha. With two textures so
/// does a stage 1 whose ALPHAOP is DISABLE or selects the diffuse alpha, or
/// is SELECTARG2 or MODULATE of the diffuse alpha and the texture's, in
/// this order, whatever stage 0 does. A stage 1 that modulates by the
/// diffuse alpha (`modulated`) takes no other from stage 0. An ALPHAOP of
/// DISABLE on stage 0 alone leaves the texture units' alpha, without the
/// diffuse one. 3dfx's drivers for the Voodoo3 have it so
/// (fixtures/probe-d3d-stage-disable, "two stages", whose stage 0 has
/// CURRENT for its second argument; #5072 lists what it doesn't cover). A
/// stage 0 whose alpha arguments have the texture factor keeps its
/// operation, but for the DISABLE. OpenGL's units come here too, with a
/// stage 0 that brings in the color's alpha by SELECTARG2 or MODULATE.
fn stage_alpha(d: &Device, both: bool, diffuse_alpha: bool, modulated: bool) -> (u32, u32, u32) {
    let (a1, a2) = (d.stage(0, TSS_ALPHAARG1), d.stage(0, TSS_ALPHAARG2));
    let op = d.stage(0, TSS_ALPHAOP);
    let arguments = [TSS_ALPHAARG1, TSS_ALPHAARG2].map(|state| d.stage(1, state) & 0xF);
    let takes_diffuse = !alpha_has_factor(d)
        && match d.stage(1, TSS_ALPHAOP) {
            TOP_DISABLE => true,
            TOP_SELECTARG1 => arguments[0] == TA_DIFFUSE,
            TOP_SELECTARG2 => arguments[1] == TA_DIFFUSE || arguments == [TA_DIFFUSE, TA_TEXTURE],
            TOP_MODULATE => arguments == [TA_DIFFUSE, TA_TEXTURE],
            _ => false,
        };
    if d.stage(0, TSS_COLOROP) == TOP_DISABLE || both && takes_diffuse {
        (TOP_DISABLE, a1, a2)
    } else if diffuse_alpha && !both {
        (TOP_SELECTARG2, a1, a2)
    } else if both && modulated {
        (TOP_MODULATE, TA_TEXTURE, TA_DIFFUSE)
    } else if both && op == TOP_DISABLE {
        (TOP_SELECTARG1, TA_TEXTURE, a2)
    } else {
        (op, a1, a2)
    }
}

/// Whether stage 0's alpha operation has the texture factor as an
/// argument.
fn alpha_has_factor(d: &Device) -> bool {
    d.stage(0, TSS_ALPHAOP) != TOP_DISABLE
        && [TSS_ALPHAARG1, TSS_ALPHAARG2]
            .iter()
            .any(|&state| d.stage(0, state) & 0xF == TA_TFACTOR)
}

/// The color and alpha combine units for stage 0's operations: the
/// texture units' result is the texture, the iterated color the diffuse
/// color. `alpha`: the alpha operation and its arguments (`stage_alpha`).
/// `keyed`: the texture is a keyed copy, whose keyed texels have alpha 0
/// and the others their alpha's top bit (1 for a texture without
/// alpha), and the alpha test leaves out what comes to 0.
/// `graded`: the keyed copy's other texels keep their alpha (`encode`),
/// and the alpha test, the key's or the program's, leaves out alpha 0.
/// `alpha_tested`: the alpha test can leave pixels out, for the keyed
/// texels or the program's test.
fn fbi_combine(
    cpu: &mut Cpu,
    d: &Device,
    textured: bool,
    alpha: (u32, u32, u32),
    keyed: bool,
    graded: bool,
    alpha_tested: bool,
) {
    let it = api::COMBINE_LOCAL_ITERATED;
    let (other_tex, other_it) = (api::COMBINE_OTHER_TEXTURE, api::COMBINE_OTHER_ITERATED);
    let arg_is_texture = |arg: u32| textured && arg & 0xF == TA_TEXTURE;
    // D3DTA_TFACTOR: the texture factor, the card's constant color.
    let arg_is_factor = |arg: u32| arg & 0xF == TA_TFACTOR;
    let other_of = |arg: u32| {
        if arg_is_texture(arg) {
            other_tex
        } else if arg_is_factor(arg) {
            api::COMBINE_OTHER_CONSTANT
        } else {
            other_it
        }
    };
    let local_of = |arg: u32| {
        if arg_is_factor(arg) {
            api::COMBINE_LOCAL_CONSTANT
        } else {
            it
        }
    };
    // The function, its factor, the local and the other color.
    let pick = |op: u32, a1: u32, a2: u32| -> (u32, u32, u32, u32) {
        use api::*;
        let scale = COMBINE_FUNCTION_SCALE_OTHER;
        let any_texture = arg_is_texture(a1) || arg_is_texture(a2);
        if matches!(op, TOP_SELECTARG1 | TOP_SELECTARG2) {
            let arg = if op == TOP_SELECTARG1 { a1 } else { a2 };
            return (scale, COMBINE_FACTOR_ONE, it, other_of(arg));
        }
        if op == TOP_DISABLE {
            // An ALPHAOP of DISABLE leaves the diffuse alpha, whatever its
            // arguments are (fixtures/probe-d3d-stage-disable).
            return (scale, COMBINE_FACTOR_ONE, it, other_it);
        }
        if !any_texture {
            if (arg_is_factor(a1) || arg_is_factor(a2))
                && matches!(op, TOP_MODULATE | TOP_ADD | TOP_SUBTRACT)
            {
                // The diffuse color and the texture factor, or the factor
                // twice: the first argument is the other color and the
                // second the local one, so SUBTRACT is the first less
                // the second.
                let (f, factor) = match op {
                    TOP_ADD => (COMBINE_FUNCTION_SCALE_OTHER_ADD_LOCAL, COMBINE_FACTOR_ONE),
                    TOP_SUBTRACT => (COMBINE_FUNCTION_SCALE_OTHER_MINUS_LOCAL, COMBINE_FACTOR_ONE),
                    _ => (scale, COMBINE_FACTOR_LOCAL),
                };
                return (f, factor, local_of(a2), other_of(a1));
            }
            // The diffuse color, which is the current one here too.
            return (scale, COMBINE_FACTOR_ONE, it, other_it);
        }
        // The argument that isn't the texture is the local color.
        let rest = if arg_is_texture(a1) { a2 } else { a1 };
        match op {
            TOP_ADD => (
                COMBINE_FUNCTION_SCALE_OTHER_ADD_LOCAL,
                COMBINE_FACTOR_ONE,
                local_of(rest),
                other_tex,
            ),
            // SUBTRACT: the texture less the diffuse color.
            TOP_SUBTRACT => (
                COMBINE_FUNCTION_SCALE_OTHER_MINUS_LOCAL,
                COMBINE_FACTOR_ONE,
                local_of(rest),
                other_tex,
            ),
            // BLENDDIFFUSEALPHA, and BLENDCURRENTALPHA, whose current
            // color is the diffuse one on stage 0.
            TOP_BLENDDIFFUSEALPHA | TOP_BLENDCURRENTALPHA => (
                COMBINE_FUNCTION_SCALE_OTHER_MINUS_LOCAL_ADD_LOCAL,
                COMBINE_FACTOR_LOCAL_ALPHA,
                local_of(rest),
                other_tex,
            ),
            TOP_BLENDTEXTUREALPHA => (
                COMBINE_FUNCTION_SCALE_OTHER_MINUS_LOCAL_ADD_LOCAL,
                COMBINE_FACTOR_TEXTURE_ALPHA,
                local_of(rest),
                other_tex,
            ),
            // MODULATE, MODULATE2X and 4X, and the rest.
            _ => (scale, COMBINE_FACTOR_LOCAL, local_of(rest), other_tex),
        }
    };
    let (a1, a2) = (d.stage(0, TSS_COLORARG1), d.stage(0, TSS_COLORARG2));
    let (alpha_op, aa1, aa2) = alpha;
    if [a1, a2, aa1, aa2].into_iter().any(arg_is_factor) {
        api::constant_color_value(cpu, d.state(RS_TEXTUREFACTOR));
    }
    let color = pick(d.stage(0, TSS_COLOROP), a1, a2);
    let (f, factor, local, other) = pick(alpha_op, aa1, aa2);
    // The alpha unit's factor is alpha already.
    let factor = match factor {
        api::COMBINE_FACTOR_LOCAL => api::COMBINE_FACTOR_LOCAL_ALPHA,
        f => f,
    };
    // Direct3D leaves a keyed texel out whatever the stage does with
    // alpha. When the alpha isn't the texture's scaled, it becomes the
    // texture's scaled by a factor, which is 0 for a keyed texel and,
    // as the texels the alpha test keeps have alpha 1, the stage's
    // alpha for the others: 1 for ADD and BLENDTEXTUREALPHA of the
    // texture, one less the local alpha for SUBTRACT, the selected
    // alpha for SELECTARG (the diffuse alpha of MODULATE with a texture
    // without alpha, DECALALPHA, ADD before Direct3D 7), and the local
    // alpha for the rest. The card's alpha test compares the alpha unit's
    // other alpha, the texture's then, so a test the program sets on the
    // stage's alpha sees the texture's instead.
    //
    // A graded copy's texels keep their alpha, so a factor scaled by it
    // would be wrong for them. Its test leaves out alpha 0, and with it
    // the keyed texels, whose alpha the unit's result then needn't be 0:
    // a stage whose other alpha is the texture's keeps its function, and
    // one whose alpha leaves the texture out takes the alpha above as
    // the local one, with the texture's as the other for the test. Under
    // a program's test that passes alpha 0 a graded copy takes the
    // factor, so the keyed texels come out with alpha 0 and the stage's
    // alpha comes out scaled by the texture's.
    let scales_texture =
        f == api::COMBINE_FUNCTION_SCALE_OTHER && other == api::COMBINE_OTHER_TEXTURE;
    let (f, factor, local, other) = if graded && other != api::COMBINE_OTHER_TEXTURE {
        use api::*;
        let local = match (f, factor, other) {
            (COMBINE_FUNCTION_SCALE_OTHER, COMBINE_FACTOR_ONE, COMBINE_OTHER_CONSTANT) => {
                COMBINE_LOCAL_CONSTANT
            }
            _ => local,
        };
        (
            COMBINE_FUNCTION_LOCAL,
            COMBINE_FACTOR_NONE,
            local,
            COMBINE_OTHER_TEXTURE,
        )
    } else if keyed && !graded && !scales_texture {
        use api::*;
        let (factor, local) = match (f, factor, other) {
            (COMBINE_FUNCTION_SCALE_OTHER_ADD_LOCAL, _, COMBINE_OTHER_TEXTURE)
            | (COMBINE_FUNCTION_BLEND, COMBINE_FACTOR_TEXTURE_ALPHA, COMBINE_OTHER_TEXTURE) => {
                (COMBINE_FACTOR_ONE, local)
            }
            (COMBINE_FUNCTION_SCALE_OTHER_MINUS_LOCAL, _, COMBINE_OTHER_TEXTURE) => {
                (COMBINE_FACTOR_ONE_MINUS_LOCAL_ALPHA, local)
            }
            (COMBINE_FUNCTION_SCALE_OTHER, COMBINE_FACTOR_ONE, COMBINE_OTHER_CONSTANT) => {
                (COMBINE_FACTOR_LOCAL_ALPHA, COMBINE_LOCAL_CONSTANT)
            }
            _ => (COMBINE_FACTOR_LOCAL_ALPHA, local),
        };
        (
            COMBINE_FUNCTION_SCALE_OTHER,
            factor,
            local,
            COMBINE_OTHER_TEXTURE,
        )
    } else {
        (f, factor, local, other)
    };
    // BLENDDIFFUSEALPHA and BLENDCURRENTALPHA blend the color by the
    // color unit's local alpha, which is the alpha unit's local one: it
    // has to be the diffuse alpha, not the texture factor's (#492). When
    // the alpha unit's other alpha is the diffuse one, the color unit
    // blends by its other alpha, which is that one, and the alpha unit
    // stays as it is. Otherwise the alpha unit takes the iterated alpha
    // as its local one where it can (`iterated_local`), which changes
    // its other alpha, and so not under an alpha test, which compares
    // that one.
    let (cf, mut cfactor, clocal, cother) = color;
    let mut alpha = (f, factor, local, other);
    if cfactor == api::COMBINE_FACTOR_LOCAL_ALPHA && local == api::COMBINE_LOCAL_CONSTANT {
        if other == other_it {
            cfactor = api::COMBINE_FACTOR_OTHER_ALPHA;
        } else if !alpha_tested {
            alpha = iterated_local(alpha).unwrap_or(alpha);
        }
    }
    api::color_combine(cpu, cf, cfactor, clocal, cother, false);
    let (f, factor, local, other) = alpha;
    api::alpha_combine(cpu, f, factor, local, other, false);
}

/// The alpha unit's function, factor, local and other alpha with the
/// same result and the iterated alpha as the local one, for a local
/// that is the texture factor's alpha (the constant color's) and an
/// other alpha that isn't the iterated one, where the unit can have it.
/// The texture factor moves to the other alpha: color1, which holds the
/// same color as color0. A product can swap its operands, so MODULATE
/// of the texture or the factor by the factor has one. ADD of the
/// texture and the factor, SUBTRACT of the texture less the factor and
/// the blends with a factor need it as the local alpha along with
/// another alpha the unit can only take as its other one or its factor,
/// and have none. ADD of the factor twice needs it as both.
///
/// The other alpha is the one the card's alpha test compares, so the
/// caller leaves the units as they are under an alpha test. The card
/// rounds a product by its factor plus one, so with the operands
/// swapped the result can differ by one in 255.
fn iterated_local(alpha: (u32, u32, u32, u32)) -> Option<(u32, u32, u32, u32)> {
    use api::*;
    let (f, factor, local, other) = alpha;
    if local != COMBINE_LOCAL_CONSTANT {
        return None;
    }
    let factor = match (f, factor, other) {
        (COMBINE_FUNCTION_SCALE_OTHER, COMBINE_FACTOR_LOCAL_ALPHA, COMBINE_OTHER_TEXTURE) => {
            COMBINE_FACTOR_TEXTURE_ALPHA
        }
        (COMBINE_FUNCTION_SCALE_OTHER, COMBINE_FACTOR_LOCAL_ALPHA, COMBINE_OTHER_CONSTANT) => {
            COMBINE_FACTOR_OTHER_ALPHA
        }
        _ => return None,
    };
    Some((f, factor, COMBINE_LOCAL_ITERATED, COMBINE_OTHER_CONSTANT))
}

/// The stage operations (D3DTOP_) the HAL draws: the device
/// descriptions' TextureOpCaps (`OP_CAPS`), and what ValidateDevice
/// accepts. They are the ones of 3dfx's Voodoo3 driver (its
/// TextureOpCaps are 0x1EFA5F) that `fbi_combine` has a function for.
/// MODULATE2X and 4X aren't among them, though 3dfx's driver reports
/// MODULATE2X: the card's combine units have no doubling, and the HAL
/// draws them as MODULATE (#488). SUBTRACT and the blends take the
/// texture as their first argument. On stage 1 `tmu_function` draws
/// SUBTRACT and BLENDDIFFUSEALPHA as MODULATE: the texture unit can't
/// take its texture less the other one, and has no diffuse alpha (#491).
pub const OPS: [u32; 9] = [
    TOP_DISABLE,
    TOP_SELECTARG1,
    TOP_SELECTARG2,
    TOP_MODULATE,
    TOP_ADD,
    TOP_SUBTRACT,
    TOP_BLENDDIFFUSEALPHA,
    TOP_BLENDTEXTUREALPHA,
    TOP_BLENDCURRENTALPHA,
];

/// `OPS` as D3DTEXTUREOPCAPS_ (Direct3D 6 and 7) and D3DTEXOPCAPS_
/// (Direct3D 8), which have the same bits: D3DTOP_ value n is bit
/// n - 1.
pub const OP_CAPS: u32 = {
    let mut caps = 0;
    let mut i = 0;
    while i < OPS.len() {
        caps |= 1 << (OPS[i] - 1);
        i += 1;
    }
    caps
};

/// Whether the card can do a stage's operation, for ValidateDevice.
pub fn can_do(op: u32) -> bool {
    OPS.contains(&op)
}

/// The largest width and height of a texture on a Voodoo: 256.
pub const TEXTURE_MAX: u32 = 256;

/// What the device description says of a Voodoo, as 3dfx's Direct3D
/// driver described it: 16-bit render targets and depth buffers,
/// textures from 1 to 256 pixels a side in powers of 2 with an aspect
/// ratio of up to 8, as 565, 1555, 4444 and 8-bit palettized.
pub fn description() -> super::Description {
    use super::super::super::Format;
    use surface::{DDPF_ALPHAPIXELS, DDPF_RGB, DDPF_ZBUFFER};
    let rgb = |a: u32, r: u32, g: u32, b: u32| Format {
        flags: DDPF_RGB | if a != 0 { DDPF_ALPHAPIXELS } else { 0 },
        fourcc: 0,
        bits: 16,
        r,
        g,
        b,
        a,
    };
    super::Description {
        // DDBD_16, on every card. The 3D engine draws 16-bit color and
        // depth only, and 3dfx's Voodoo3 driver for Direct3D 7 says
        // so: a program that picks its depth from this makes a 16-bit
        // target, which the card draws where it is. A Banshee or
        // Voodoo3 draws a 24- or 32-bit one that a program makes all
        // the same through a 16-bit shadow (`shadow.rs`).
        target_depths: 0x400,
        z_depths: 0x400,
        texture_max: TEXTURE_MAX,
        texture_aspect: 8,
        // D3DPRASTERCAPS_: a w buffer, and fog by w.
        raster: 0x4_0000 | 0x10_0000,
        texture: 0,
        // D3DPTEXTURECAPS_COLORKEYBLEND.
        texture7: 0x1000,
        raster8: 0,
        ops8: 0,
        filter: 0,
        address: 0,
        blend: 0,
        guard_band: [-2048.0, -2048.0, 2048.0, 2048.0],
        stencil: 0,
        ops: OP_CAPS,
        // A stage for each texture unit; the caller knows how many.
        stages: 0,
        anisotropy: 1,
        textures: vec![
            rgb(0, 0xF800, 0x07E0, 0x001F),
            rgb(0x8000, 0x7C00, 0x03E0, 0x001F),
            rgb(0xF000, 0x0F00, 0x00F0, 0x000F),
            Format {
                flags: DDPF_RGB | DDPF_PALETTEINDEXED8,
                bits: 8,
                ..Format::default()
            },
        ],
        // The one the depth buffer depths list, 16 bits.
        z_formats: vec![Format {
            flags: DDPF_ZBUFFER,
            bits: 16,
            g: 0xFFFF,
            ..Format::default()
        }],
    }
}

/// Whether a surface of `format` can be a render target: 5-6-5, or on
/// a Banshee or Voodoo3 a 24- or 32-bit one in video memory, which is
/// drawn through its shadow.
pub fn takes_target(cpu: &mut Cpu, f: &super::super::super::Format, video: bool) -> bool {
    let wide = video && hw::banshee(cpu);
    let rgb565 = f.bits == 16 && (f.r, f.g, f.b) == (0xF800, 0x07E0, 0x001F);
    let rgb = matches!(f.bits, 24 | 32) && wide;
    f.flags & surface::DDPF_RGB != 0 && (rgb565 || rgb)
}

/// Whether a surface of `format` can be a depth buffer, the same way.
pub fn takes_depth(cpu: &mut Cpu, f: &super::super::super::Format, video: bool) -> bool {
    let wide = video && hw::banshee(cpu);
    f.bits == 16 || (matches!(f.bits, 24 | 32) && wide)
}

/// The W of fog table entry `i`, as Glide's utility library has it.
fn fog_table_index_to_w(i: i32) -> f32 {
    let e = 3.0 + (i >> 2) as f64;
    (2f64.powf(e) as f32) / (8 - (i & 3)) as f32
}

// Textures.

/// Load stage `stage`'s texture, the surface `id`, into the heap and
/// map it on texture unit `tmu`, with the stage's filtering and
/// addressing: the factors of its coordinates, whether it is a keyed
/// copy, and whether that copy's alpha has steps between clear and
/// opaque (4-4-4-4, `texture_format`).
fn load(
    cpu: &mut Cpu,
    d: &Device,
    stage: u32,
    id: u32,
    tmu: u32,
    key: bool,
) -> Option<([f32; 2], bool, bool)> {
    // A texture the device drew into is read from its surface.
    super::super::shadow::expose(cpu, id);
    let mut palette_keys = None;
    let (start, info, keyed) = match in_place(cpu, id, key) {
        Some(p) => {
            if let Some(color) = p.key {
                api::chromakey_value(cpu, color);
                api::chromakey_mode(cpu, api::CHROMAKEY_ENABLE);
            }
            if p.palette_keys.is_some() && hal(cpu).logged & PALETTE_KEYED_LOGGED == 0 {
                hal(cpu).logged |= PALETTE_KEYED_LOGGED;
                cpu.bus.log_string(&format!(
                    "[W32] DDRAW: Direct3D HAL: surface {id}, keyed, sampled in place \
                     through the 6-6-6-6 palette, keyed by its alpha"
                ));
            }
            palette_keys = p.palette_keys;
            (p.start, p.info, p.palette_keys.is_some())
        }
        None => {
            let entry = cached(cpu, id, key, tmu)?;
            let info = TexInfo {
                small_lod: entry.info[0],
                large_lod: entry.info[1],
                aspect: entry.info[2],
                format: entry.info[3],
            };
            (entry.start, info, entry.keyed)
        }
    };
    let mip = d.stage(stage, TSS_MIPFILTER) > 1 && info.small_lod > info.large_lod;
    api::tex_mipmap_mode(
        cpu,
        tmu,
        if mip {
            api::MIPMAP_NEAREST
        } else {
            api::MIPMAP_DISABLE
        },
        false,
    );
    api::tex_source(cpu, tmu, start, api::MIPMAPLEVELMASK_BOTH, &info);
    let filter = |v: u32| {
        if v >= 2 {
            api::TEXTUREFILTER_BILINEAR
        } else {
            api::TEXTUREFILTER_POINT_SAMPLED
        }
    };
    api::tex_filter_mode(
        cpu,
        tmu,
        filter(d.stage(stage, TSS_MINFILTER)),
        filter(d.stage(stage, TSS_MAGFILTER)),
    );
    let clamp = |v: u32| {
        if v == 3 || v == 4 {
            api::TEXTURECLAMP_CLAMP
        } else {
            api::TEXTURECLAMP_WRAP
        }
    };
    api::tex_clamp_mode(
        cpu,
        tmu,
        clamp(d.stage(stage, TSS_ADDRESSU)),
        clamp(d.stage(stage, TSS_ADDRESSV)),
    );
    download_palette(cpu, id, tmu, info.format, palette_keys);
    let (w, h) = api::level_size(info.aspect, 0);
    // A 6-6-6-6 palette keyed by its alpha keeps the other entries'
    // alpha, as a 4-4-4-4 copy does.
    let graded = keyed && matches!(info.format, api::TEXFMT_ARGB_4444 | api::TEXFMT_P_8_6666);
    Some(([w as f32, h as f32], keyed, graded))
}

/// Download the palette of the surface `id` to texture unit `tmu` for a
/// texture of `format`, if the unit doesn't have it: the 8-bit palette
/// of TEXFMT_P_8, or the 6-6-6-6 one of TEXFMT_P_8_6666. `keys`, the
/// color key's range of entries, keys a 6-6-6-6 palette by its alpha,
/// as `encode` keys a copy: those entries' alpha is 0, a clear entry's
/// stays 0, and every other entry's is at least the lowest step above.
fn download_palette(cpu: &mut Cpu, id: u32, tmu: u32, format: u32, keys: Option<(u32, u32)>) {
    if !matches!(format, api::TEXFMT_P_8 | api::TEXFMT_P_8_6666) {
        return;
    }
    let mut pal = palette_argb(cpu, id);
    // The keyed entries' alpha is in the words the hash covers.
    if let Some((low, high)) = keys {
        key_by_alpha(&mut pal, low, high);
    }
    // The two formats' entries differ in the same registers.
    let hash = hash_words(&pal) ^ ((format == api::TEXFMT_P_8_6666) as u32 * 0x6666_0000);
    if hal(cpu).palettes[tmu as usize] != hash {
        if format == api::TEXFMT_P_8 {
            api::tex_download_palette(cpu, tmu, &pal, 0, 255);
        } else {
            api::tex_download_palette_6666(cpu, tmu, &pal, 0, 255);
        }
        hal(cpu).palettes[tmu as usize] = hash;
    }
}

/// Key the ARGB palette `pal` by its alpha, the entries `low` to `high`
/// the key's: their alpha 0, a clear entry's 0, and every other entry's
/// at least 4, the lowest that the 6-6-6-6 palette's top 6 bits keep
/// above 0.
fn key_by_alpha(pal: &mut [u32; 256], low: u32, high: u32) {
    for (i, c) in (0u32..).zip(pal.iter_mut()) {
        let a = if (low..=high).contains(&i) || *c >> 24 == 0 {
            0
        } else {
            (*c >> 24).max(4)
        };
        *c = a << 24 | *c & 0xFF_FFFF;
    }
}

/// A texture surface in the card's memory, sampled where it is: the
/// address of its top level, the color its color key is, for the card's
/// chroma key, or, for a 6-6-6-6 palette, the range of entries its
/// color key gives alpha 0 (`download_palette`).
struct InPlace {
    info: TexInfo,
    start: u32,
    key: Option<u32>,
    palette_keys: Option<(u32, u32)>,
}

/// The surface `id` as a texture where it is, as 3dfx's driver drew
/// textures in video memory: on a Banshee or Voodoo3, whose texture
/// units read all of its memory, for a size and format the card
/// samples, rows without padding. Its mipmap levels are the ones
/// DirectDraw put where the card looks for them, each right after the
/// one before (a Banshee has one base address for all of them).
fn in_place(cpu: &mut Cpu, id: u32, key: bool) -> Option<InPlace> {
    if !hw::banshee(cpu) {
        return None;
    }
    let (_, pitch) = surface::card_memory(cpu, id)?;
    // The fields it needs, without a copy of the surface's lists: this
    // runs at every draw that samples a texture on these cards.
    let (w, h, f, key_set, (key_low, key_high)) = {
        let s = state(cpu).surface(id)?;
        (s.width, s.height, s.format, s.key_set, s.keys[KEY_SRC_BLT])
    };
    if !w.is_power_of_two() || !h.is_power_of_two() || w.max(h) > 256 || w.max(h) < 2 {
        return None;
    }
    if w > 8 * h || h > 8 * w {
        return None;
    }
    let paletted = f.flags & DDPF_PALETTEINDEXED8 != 0;
    // A palette with alpha (made with DDPCAPS_ALPHA, an entry that isn't
    // opaque) is the card's 6-6-6-6 palette, whose entries have alpha;
    // only such a palette's entries are read here.
    let alpha_palette = paletted && has_alpha(cpu, id) && translucent(&palette_argb(cpu, id));
    let format = in_place_format(&f, alpha_palette)?;
    let bpp = f.bits / 8;
    if pitch != w * bpp {
        return None;
    }
    let large_lod = 8 - w.max(h).trailing_zeros();
    let aspect = if w >= h {
        3 - (w / h).trailing_zeros()
    } else {
        3 + (h / w).trailing_zeros()
    };
    let start = surface::card_memory(cpu, id)?.0;
    let mut small_lod = large_lod;
    let mut next = start;
    let (mut level, mut lod) = (id, large_lod);
    while let Some((addr, p)) = surface::card_memory(cpu, level) {
        let (lw, lh) = api::level_size(aspect, lod);
        let fits = state(cpu)
            .surface(level)
            .is_some_and(|l| (l.width, l.height) == (lw, lh) && l.format == f);
        // A level of one row has no padding to step over, whatever its
        // pitch says: a 16-bit 1x1 level's is 4.
        if !fits || (lh > 1 && p != lw * bpp) || addr != next {
            break;
        }
        // The card's level sizes, at least 4 texels.
        next = addr + (lw * lh).max(4) * bpp;
        small_lod = lod;
        if lod == api::LOD_1 {
            break;
        }
        match super::super::texture::next_level(cpu, level) {
            Some(n) => (level, lod) = (n, lod + 1),
            None => break,
        }
    }
    let keyed = key && key_set & 1 << KEY_SRC_BLT != 0;
    let (key, palette_keys) = in_place_key(keyed, alpha_palette, (key_low, key_high), || {
        if paletted {
            palette_argb(cpu, id)[(key_low & 0xFF) as usize] & 0xFF_FFFF
        } else {
            expanded(key_low, &f)
        }
    });
    Some(InPlace {
        info: TexInfo {
            small_lod,
            large_lod,
            aspect,
            format,
        },
        start,
        key,
        palette_keys,
    })
}

/// The card's format for a texture of format `f` sampled where it is,
/// if it samples that format: an 8-bit one through the 6-6-6-6 palette
/// if its palette has alpha (`alpha_palette`).
fn in_place_format(f: &Format, alpha_palette: bool) -> Option<u32> {
    let paletted = f.flags & DDPF_PALETTEINDEXED8 != 0;
    Some(match (paletted, f.bits, f.r, f.a) {
        (true, 8, _, _) if alpha_palette => api::TEXFMT_P_8_6666,
        (true, 8, _, _) => api::TEXFMT_P_8,
        (false, 16, 0xF800, 0) => api::TEXFMT_RGB_565,
        (false, 16, 0x0F00, 0xF000) => api::TEXFMT_ARGB_4444,
        (false, 16, 0x7C00, _) => api::TEXFMT_ARGB_1555,
        _ => return None,
    })
}

/// How a texture sampled in place is keyed, if `keyed`: the color for
/// the card's chroma key (`color`, the key's color as the card samples
/// it), or for a 6-6-6-6 palette, the range of entries `keys` whose alpha
/// `download_palette` makes 0. The chroma key compares the color that
/// palette gives, while Direct3D keys a palettized texture by its index,
/// and entries that differ only in alpha or below the top 6 bits of each
/// channel look alike there. The alpha test leaves out the texels of the
/// clear entries, as it does a keyed copy's. The range is the key's
/// values as they are, as `image` and Blt compare them: a key above
/// 0xFF keys no entry.
fn in_place_key(
    keyed: bool,
    alpha_palette: bool,
    (low, high): (u32, u32),
    color: impl FnOnce() -> u32,
) -> (Option<u32>, Option<(u32, u32)>) {
    if !keyed {
        (None, None)
    } else if alpha_palette {
        (None, Some((low, high.max(low))))
    } else {
        (Some(color()), None)
    }
}

/// A 16-bit texel as the texture unit makes it 8 bits a channel: each
/// channel's bits again below them. 0RGB.
fn expanded(raw: u32, f: &Format) -> u32 {
    let channel = |mask: u32| {
        // A mask past the texel's 16 bits is the program's mistake.
        let mask = mask & 0xFFFF;
        if mask == 0 {
            return 0;
        }
        let bits = mask.count_ones();
        let v = (raw & mask) >> mask.trailing_zeros();
        let mut out = 0;
        let mut have = 0;
        while have < 8 {
            out = out << bits | v;
            have += bits;
        }
        out >> (have - 8)
    };
    channel(f.r) << 16 | channel(f.g) << 8 | channel(f.b)
}

fn hash_words(words: &[u32]) -> u32 {
    let mut h = 0x811C_9DC5u32;
    for w in words {
        h = (h ^ w).wrapping_mul(0x0100_0193);
    }
    h | 1
}

/// Whether a palette has an entry that isn't opaque.
fn translucent(pal: &[u32; 256]) -> bool {
    pal.iter().any(|&c| c >> 24 != 0xFF)
}

/// The heap's copy of the surface `id`, made if it has none that is
/// up to date.
fn cached(cpu: &mut Cpu, id: u32, key: bool, tmu: u32) -> Option<Cached> {
    let (key_set, flags, uniqueness) = {
        let st = &*state(cpu);
        let s = st.surface(id)?;
        // The copy has the levels that AddAttachedSurface put under it.
        let attached = super::super::texture::attached_stamp(st, s);
        (s.key_set, s.format.flags, s.uniqueness ^ attached)
    };
    let keyed = key && key_set & 1 << KEY_SRC_BLT != 0;
    let paletted = flags & DDPF_PALETTEINDEXED8 != 0;
    let variant = if paletted {
        hash_words(&palette_argb(cpu, id)) ^ keyed as u32
    } else {
        keyed as u32
    };
    let (unit, room) = if hw::banshee(cpu) {
        if !heap(cpu) {
            return None;
        }
        let h = hal(cpu);
        (0, (h.heap, h.heap_len))
    } else {
        (tmu, (0, hw::texture_memory(cpu, tmu).1))
    };
    let clock = hal(cpu).clock;
    if let Some(c) = hal(cpu).textures.iter_mut().find(|c| {
        c.surface == id && c.tmu == unit && c.uniqueness == uniqueness && c.variant == variant
    }) {
        c.used = clock;
        return Some(c.clone());
    }
    hal(cpu)
        .textures
        .retain(|c| c.surface != id || c.tmu != unit);
    let image = image(cpu, id, keyed)?;
    if keyed && image.info.format == api::TEXFMT_ARGB_4444 && hal(cpu).logged & GRADED_LOGGED == 0 {
        hal(cpu).logged |= GRADED_LOGGED;
        cpu.bus.log_string(&format!(
            "[W32] DDRAW: Direct3D HAL: surface {id}, keyed, with alpha between clear and \
             opaque, copied as 4444"
        ));
    }
    let size = (image.data.len() as u32).next_multiple_of(16);
    let start = place(cpu, unit, room, size)?;
    api::tex_download_mipmap(
        cpu,
        unit,
        start,
        api::MIPMAPLEVELMASK_BOTH,
        &image.info,
        &image.data,
    );
    let c = Cached {
        surface: id,
        tmu: unit,
        uniqueness,
        variant,
        start,
        size,
        info: [
            image.info.small_lod,
            image.info.large_lod,
            image.info.aspect,
            image.info.format,
        ],
        keyed,
        used: clock,
    };
    hal(cpu).textures.push(c.clone());
    Some(c)
}

/// The heap there, taken from video memory if it isn't (or video
/// memory was lost since).
fn heap(cpu: &mut Cpu) -> bool {
    // Only these: a copy of all of it would copy the texture list, at
    // every draw that samples a texture from the heap.
    let (at, heap_len, owner) = {
        let h = hal(cpu);
        (h.heap, h.heap_len, h.pid)
    };
    let pid = current_pid(cpu);
    if heap_len != 0 {
        let there = heap_there(cpu);
        if there && owner == pid {
            return true;
        }
        if there {
            display::free(cpu, at);
        }
    }
    let (_, free) = display::video_memory(cpu);
    let len = (free / 2).min(HEAP_MAX) & !0xFFFF;
    let h = hal(cpu);
    h.textures.clear();
    h.heap_len = 0;
    h.palettes = [0; 2];
    if len < HEAP_MIN {
        return false;
    }
    let Ok(at) = display::alloc(cpu, len) else {
        return false;
    };
    let h = hal(cpu);
    h.heap = at;
    h.heap_len = len;
    h.pid = pid;
    true
}

/// Room for `size` bytes in texture unit `unit`'s heap, `room` (its
/// start and length): its card address. On a Banshee or Voodoo3 a full
/// heap first grows into the free video memory (`grow`); then the least
/// recently used textures go until there is room.
fn place(cpu: &mut Cpu, unit: u32, room: (u32, u32), size: u32) -> Option<u32> {
    let mut room = room;
    let mut grown = false;
    loop {
        let (heap, heap_len) = room;
        let h = hal(cpu);
        let mut used: Vec<(u32, u32)> = h
            .textures
            .iter()
            .filter(|c| c.tmu == unit)
            .map(|c| (c.start, c.size))
            .collect();
        used.sort();
        let mut at = heap;
        for (start, len) in used {
            if start >= at + size {
                break;
            }
            at = at.max(start + len);
        }
        if at + size <= heap + heap_len {
            return Some(at);
        }
        if !grown && hw::banshee(cpu) {
            grown = true;
            if let Some(more) = grow(cpu) {
                room = more;
                continue;
            }
        }
        if size > room.1 {
            return None;
        }
        let h = hal(cpu);
        let oldest = h
            .textures
            .iter()
            .enumerate()
            .filter(|(_, c)| c.tmu == unit)
            .min_by_key(|(_, c)| c.used)
            .map(|(i, _)| i)?;
        h.textures.remove(oldest);
    }
}

/// A Banshee's or Voodoo3's heap, full, made longer where it is by the
/// free video memory after it, leaving `GROW_RESERVE` of video memory
/// free, when that at least doubles it: its start and new length.
/// Direct3D keeps a program's managed textures in the video memory the
/// program leaves free. The heap is taken smaller at the device's
/// creation (`heap`), before a program fills video memory with its own
/// textures, as Unreal does, and grows once the program draws more
/// textures than it holds: Project IGI's first mission draws more than
/// 4 MB of them a frame, and with the heap at 4 MB downloaded about
/// 4 MB again every frame. A program's own allocation that finds no
/// room takes the grown part back (`alloc`).
///
/// Only a heap taken at `HEAP_MAX` grows, so that a heap longer than
/// that is one that grew and `HEAP_MAX` the size it goes back to. It
/// grows in place and keeps every texture in it: a heap moved to free
/// memory elsewhere would lose them all, the ones this draw placed
/// already among them, and its new block could cover theirs.
fn grow(cpu: &mut Cpu) -> Option<(u32, u32)> {
    let (at, len) = {
        let h = hal(cpu);
        (h.heap, h.heap_len)
    };
    if len < HEAP_MAX || hal(cpu).pid != current_pid(cpu) {
        return None;
    }
    let (_, free) = display::video_memory(cpu);
    let after = display::room_after(cpu, at)?;
    let want = (len + after.min(free.saturating_sub(GROW_RESERVE))) & !0xFFFF;
    if want < 2 * len || !resize_heap(cpu, want) {
        return None;
    }
    Some((at, want))
}

/// The heap made `len` bytes long where it is (`display::resize`):
/// whether there was room. The textures still inside it stay.
fn resize_heap(cpu: &mut Cpu, len: u32) -> bool {
    let at = hal(cpu).heap;
    if !display::resize(cpu, at, len) {
        return false;
    }
    let h = hal(cpu);
    h.textures.retain(|c| c.start + c.size <= at + len);
    h.heap_len = len;
    true
}

/// Whether the heap's block of video memory is still there: a program
/// may have freed it, and a mode change takes every block back
/// (`video_memory_lost`), after which another surface's block may start
/// where the heap's did.
fn heap_there(cpu: &mut Cpu) -> bool {
    let (at, len) = {
        let h = hal(cpu);
        (h.heap, h.heap_len)
    };
    len != 0
        && state(cpu)
            .display
            .blocks
            .iter()
            .any(|&(block, block_len)| block == at && block_len >= len)
}

/// How much of the heap is past `HEAP_MAX` (`grow`): 0 on an add-on
/// card, for a heap that didn't grow, and for one whose block went with
/// a mode change.
fn grown(cpu: &mut Cpu) -> u32 {
    let len = hal(cpu).heap_len;
    if !hw::banshee(cpu) || len <= HEAP_MAX || !heap_there(cpu) {
        return 0;
    }
    len - HEAP_MAX
}

/// A block of `len` bytes of video memory (`display::alloc`), for which
/// a heap grown past `HEAP_MAX` (`grow`) goes back to that size when
/// there is no room otherwise: a program that fills video memory, and
/// the shadows of the HAL's 24- and 32-bit targets, still find the room
/// they found before the heap grew.
pub fn alloc(cpu: &mut Cpu, len: u32) -> Result<u32, u32> {
    display::alloc(cpu, len).or_else(|e| {
        if give_back(cpu, len) {
            display::alloc(cpu, len)
        } else {
            Err(e)
        }
    })
}

/// Video memory for surfaces and how much of it is free
/// (`display::video_memory`), counting the part of a heap grown past
/// `HEAP_MAX` (`grow`) as free, since `alloc` gives it back: a program
/// sees as much free memory as before the heap grew.
pub fn video_memory(cpu: &mut Cpu) -> (u32, u32) {
    let (total, free) = display::video_memory(cpu);
    (total, free + grown(cpu))
}

/// Whether the heap was grown past `HEAP_MAX` and went back to that, for
/// a block of `need` bytes that the other free memory had no room for.
/// It goes back only when that leaves room for the block after it: a
/// request that wouldn't fit either way leaves the heap and its
/// textures as they are.
fn give_back(cpu: &mut Cpu, need: u32) -> bool {
    let grown = grown(cpu);
    if grown == 0 {
        return false;
    }
    let at = hal(cpu).heap;
    let after = display::room_after(cpu, at).unwrap_or(0);
    if grown + after < need {
        return false;
    }
    resize_heap(cpu, HEAP_MAX)
}

/// A device is made: on a Banshee or Voodoo3 the heap is taken now,
/// before the program fills video memory with its textures, as Unreal
/// does until there is no more room. Taken at the first draw, there is
/// none left for it then.
pub fn created(cpu: &mut Cpu) {
    if hw::banshee(cpu) {
        heap(cpu);
    }
}

/// The device `gone` goes: if it was the last, the heap goes back to
/// video memory.
pub fn release(cpu: &mut Cpu, gone: u32) {
    let devices = state(cpu).ids(|o| o.d3d.as_ref().is_some_and(|d| d.device.is_some()));
    if devices.iter().any(|&id| id != gone) {
        return;
    }
    super::super::shadow::forget_all(cpu);
    let (at, owner) = (hal(cpu).heap, hal(cpu).pid);
    if heap_there(cpu) && owner == current_pid(cpu) {
        display::free(cpu, at);
    }
    *hal(cpu) = Hal::default();
    if hw::banshee(cpu) && crate::win32::glide::state(cpu).owner == 0 {
        api::set_render_target(cpu, 0, 0, 0, 0);
    }
}

/// A process ended: the heap it had is gone with its video memory.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    // The shadows of its surfaces go even when it never had the heap,
    // as when video memory was too full for one.
    let gone: Vec<u32> = {
        let s = state(cpu);
        s.hal
            .shadows
            .iter()
            .filter(|sh| s.object(sh.surface).is_none_or(|o| o.pid == pid))
            .map(|sh| sh.at)
            .collect()
    };
    for &at in &gone {
        display::free(cpu, at);
    }
    hal(cpu).shadows.retain(|sh| !gone.contains(&sh.at));
    if hal(cpu).pid == pid {
        let there = heap_there(cpu);
        let h = hal(cpu).clone();
        if there {
            display::free(cpu, h.heap);
        }
        for sh in &h.shadows {
            display::free(cpu, sh.at);
        }
        *hal(cpu) = Hal::default();
    }
}

/// Video memory was lost (a mode was set): the heap's and the shadows'
/// blocks went with it and may be other surfaces' now, so they are
/// dropped without giving them back. The next draw takes a heap again
/// (`heap`), and the shadows again (`shadow::place`).
pub fn video_memory_lost(cpu: &mut Cpu) {
    let h = hal(cpu);
    h.heap_len = 0;
    h.textures.clear();
    h.shadows.clear();
}

/// A texture as the card takes it.
struct Image {
    info: TexInfo,
    data: Vec<u8>,
}

/// The largest power of two up to `n`, 256 at the most.
fn pow2(n: u32) -> u32 {
    let n = n.clamp(1, 256);
    1 << (31 - n.leading_zeros())
}

/// The surface `id` and its mipmap levels as a texture of the card.
fn image(cpu: &mut Cpu, id: u32, keyed: bool) -> Option<Image> {
    let s = state(cpu).surface(id)?.clone();
    let (mut w, mut h) = (pow2(s.width), pow2(s.height));
    // A texture unit whose largest level is the 1x1 one (LODMIN 8) is
    // off, which is how Glide turns one off, so a 1x1 texture is drawn
    // as a 2x2 one.
    if w.max(h) == 1 {
        (w, h) = (2, 2);
    }
    if w > 8 * h {
        h = w / 8;
    }
    if h > 8 * w {
        w = h / 8;
    }
    let exact = w == s.width && h == s.height;
    // The other HALs take these levels too, and `in_place` stops at one of
    // another format as this does.
    let levels = if exact {
        super::super::texture::halving_levels(cpu, id)
    } else {
        vec![id]
    };
    let big = w.max(h);
    let large_lod = 8 - big.trailing_zeros();
    let aspect = if w >= h {
        3 - (w / h).trailing_zeros()
    } else {
        3 + (h / w).trailing_zeros()
    };
    let small_lod = (large_lod + levels.len() as u32 - 1).min(api::LOD_1);
    let levels = &levels[..(small_lod - large_lod + 1) as usize];
    let pal = palette_argb(cpu, id);
    let format = texture_format(&s, keyed, &pal);
    let mut data = Vec::new();
    for (n, &level) in levels.iter().enumerate() {
        let l = state(cpu).surface(level)?.clone();
        let (lw, lh) = api::level_size(aspect, large_lod + n as u32);
        let src = level_texels(cpu, &l);
        for y in 0..lh {
            for x in 0..lw {
                let sx = (x * l.width / lw).min(l.width.saturating_sub(1));
                let sy = (y * l.height / lh).min(l.height.saturating_sub(1));
                let raw = src.get((sy * l.width + sx) as usize).copied().unwrap_or(0);
                let key = keyed.then(|| {
                    let (low, high) = l.keys[KEY_SRC_BLT];
                    (low..=high.max(low)).contains(&raw)
                });
                encode(&mut data, format, raw, &l, &pal, key);
            }
        }
    }
    Some(Image {
        info: TexInfo {
            small_lod,
            large_lod,
            aspect,
            format,
        },
        data,
    })
}

/// The format the card takes a surface's texels in. A palettized one
/// is 5-6-5 when its palette `pal` is opaque, 1-5-5-5 when each entry
/// is opaque or clear, and 4-4-4-4 when some are in between. A keyed
/// copy (`keyed`) has the keyed texels' alpha 0: it is 4-4-4-4 when
/// the texture's alpha has steps between clear and opaque, which the
/// others keep, and 1-5-5-5 otherwise.
fn texture_format(s: &Surface, keyed: bool, pal: &[u32; 256]) -> u32 {
    let f = &s.format;
    if keyed {
        return match texture_format(s, false, pal) {
            api::TEXFMT_ARGB_4444 => api::TEXFMT_ARGB_4444,
            _ => api::TEXFMT_ARGB_1555,
        };
    }
    if f.flags & DDPF_PALETTEINDEXED8 != 0 {
        return match pal.iter().map(|c| c >> 24).all(|a| a == 0xFF) {
            true => api::TEXFMT_RGB_565,
            false if pal.iter().all(|c| matches!(c >> 24, 0 | 0xFF)) => api::TEXFMT_ARGB_1555,
            false => api::TEXFMT_ARGB_4444,
        };
    }
    match (f.bits, f.r, f.a) {
        (16, 0xF800, _) => api::TEXFMT_RGB_565,
        (16, 0x0F00, 0xF000) => api::TEXFMT_ARGB_4444,
        (16, 0x7C00, _) => api::TEXFMT_ARGB_1555,
        (_, _, a) if a != 0 => api::TEXFMT_ARGB_4444,
        _ => api::TEXFMT_RGB_565,
    }
}

/// A level's texels as raw values, row after row.
pub(super) fn level_texels(cpu: &mut Cpu, s: &Surface) -> Vec<u32> {
    let bpp = s.bytes_per_pixel().max(1);
    let mut row = vec![0u8; (s.width * bpp) as usize];
    let mut out = Vec::with_capacity((s.width * s.height) as usize);
    for y in 0..s.height {
        surface::read_bytes(cpu, s, y * s.pitch, &mut row);
        for x in 0..s.width as usize {
            let b = &row[x * bpp as usize..(x + 1) * bpp as usize];
            let mut v = [0u8; 4];
            v[..b.len().min(4)].copy_from_slice(&b[..b.len().min(4)]);
            out.push(u32::from_le_bytes(v));
        }
    }
    out
}

/// A raw texel of `s` as ARGB, 8 bits each.
pub(super) fn argb(raw: u32, s: &Surface, pal: &[u32; 256]) -> u32 {
    let f = &s.format;
    if f.flags & DDPF_PALETTEINDEXED8 != 0 {
        return pal[(raw & 0xFF) as usize];
    }
    let channel = |mask: u32, default: u32| {
        if mask == 0 {
            return default;
        }
        let v = (raw & mask) >> mask.trailing_zeros();
        let max = mask >> mask.trailing_zeros();
        (v as u64 * 255 / max as u64) as u32
    };
    channel(f.a, 255) << 24 | channel(f.r, 0) << 16 | channel(f.g, 0) << 8 | channel(f.b, 0)
}

/// Put a texel in `format` at the end of `data`. `key` is None for a
/// copy without the color key, and for a keyed copy whether the texel
/// is keyed. A keyed texel's alpha is 0. In a 4-4-4-4 keyed copy the
/// others keep their alpha. A clear one stays 0, so that the alpha test
/// leaves it out, as a program's test or blend by its alpha does in
/// Direct3D. Any other has at least one step above 0, so that the test
/// keeps it.
fn encode(
    data: &mut Vec<u8>,
    format: u32,
    raw: u32,
    s: &Surface,
    pal: &[u32; 256],
    key: Option<bool>,
) {
    let keyed = key == Some(true);
    let same = match format {
        api::TEXFMT_RGB_565 => s.format.bits == 16 && s.format.r == 0xF800,
        api::TEXFMT_ARGB_4444 => s.format.bits == 16 && s.format.a == 0xF000 && key.is_none(),
        api::TEXFMT_ARGB_1555 => s.format.bits == 16 && s.format.a == 0x8000 && !keyed,
        _ => false,
    };
    let v = if same {
        raw as u16
    } else {
        let c = argb(raw, s, pal);
        let [b, g, r, a] = c.to_le_bytes().map(u32::from);
        (match format {
            api::TEXFMT_RGB_565 => (r >> 3) << 11 | (g >> 2) << 5 | b >> 3,
            api::TEXFMT_ARGB_4444 => {
                let alpha = match key {
                    None => a >> 4,
                    Some(true) => 0,
                    Some(false) if a == 0 => 0,
                    Some(false) => (a >> 4).max(1),
                };
                alpha << 12 | (r >> 4) << 8 | (g >> 4) << 4 | b >> 4
            }
            _ => {
                let alpha = if keyed { 0 } else { (a >= 0x80) as u32 };
                alpha << 15 | (r >> 3) << 10 | (g >> 3) << 5 | b >> 3
            }
        }) as u16
    };
    data.extend_from_slice(&v.to_le_bytes());
}

// Drawing.

/// The band on the screen the pipeline clips what the card draws to:
/// left, top, right and bottom. The card's vertex registers hold 12.4
/// fixed point, -2048 to 2047.9375, and a coordinate past either end
/// wraps round to the other, so a triangle clipped at 2048 would have
/// its vertices there drawn at -2048. A pixel in from the low end
/// leaves room for the half pixel lines are drawn out by, two from the
/// high end for that and the half pixel Direct3D's vertices move by
/// (`Card::centre`).
pub const VERTEX_BAND: [f32; 4] = [-2047.0, -2047.0, 2046.0, 2046.0];

/// The card as the pipeline's rasterizer.
pub struct Raster<'a> {
    pub cpu: &'a mut Cpu,
    pub card: Card,
    /// The triangles of the specular pass, their colors the specular
    /// ones.
    pub second: Vec<[Vertex; 3]>,
}

impl Raster<'_> {
    fn vertex(&self, v: &ScreenVertex) -> Vertex {
        let rhw = if v.rhw.is_finite() && v.rhw > 0.0 {
            v.rhw
        } else {
            1.0
        };
        let [mut b, mut g, mut r, a] = v.diffuse.to_le_bytes().map(f32::from);
        if self.card.specular == Specular::Vertices {
            let [sb, sg, sr, _] = v.specular.to_le_bytes().map(f32::from);
            (r, g, b) = (
                (r + sr).min(255.0),
                (g + sg).min(255.0),
                (b + sb).min(255.0),
            );
        }
        // How much of the fog color: 1 less the vertex's fog factor, in
        // Z's top 8 bits or as W's integer part.
        let fog = 1.0 - (v.specular >> 24) as f32 / 255.0;
        let ooz = if self.card.fog_z {
            fog * 65535.0
        } else {
            v.z.clamp(0.0, 1.0) * 65535.0
        };
        let oow = if self.card.fog_w { fog * 255.0 } else { rhw };
        // The Voodoo3 driver honors TEXTUREPERSPECTIVE off. Giving
        // just the texture units a constant W keeps depth and fog
        // independent and avoids rounding a large RHW's reciprocal
        // even on flat sprites (Caesars Palace 2000, #4849).
        let tex_rhw = if self.card.affine { 1.0 } else { rhw };
        let mut tmu = [TmuVertex::default(); 2];
        for (t, slot) in tmu.iter_mut().zip(self.card.tmus) {
            if let Some((stage, [sw, sh])) = slot {
                // What the stage's coordinates are divided by goes
                // into the unit's own 1/w.
                let [u, vv, _, q] = v.tex[stage];
                *t = TmuVertex {
                    sow: u * sw * tex_rhw,
                    tow: vv * sh * tex_rhw,
                    oow: q * tex_rhw,
                };
            } else {
                t.oow = rhw;
            }
        }
        // Moved to where the card has a pixel's centre (`Card::centre`).
        // Edges at whole pixels cover the same pixels either way. Left
        // where Direct3D has them, the last column of a texture mapped a
        // texel's centre to a pixel's (Drakan's menu sky, its tiles 256
        // pixels wide) samples the texture's edge, and wraps to its first.
        Vertex {
            x: v.x + self.card.centre,
            y: v.y + self.card.centre,
            z: v.z,
            r,
            g,
            b,
            ooz,
            a,
            oow,

            tmu,
        }
    }
}

impl Raster<'_> {
    /// The card as the rasterizer of a batch, as `bind` set it up.
    pub fn new(cpu: &mut Cpu, card: Card) -> Raster<'_> {
        Raster {
            cpu,
            card,
            second: Vec::new(),
        }
    }

    /// The end of the batch: its specular pass, if it has one.
    pub fn finish(self) {
        let Specular::Pass { source, equal } = self.card.specular else {
            return;
        };
        if self.second.is_empty() {
            return;
        }
        let cpu = self.cpu;
        api::color_combine(
            cpu,
            api::COMBINE_FUNCTION_SCALE_OTHER,
            api::COMBINE_FACTOR_ONE,
            api::COMBINE_LOCAL_ITERATED,
            api::COMBINE_OTHER_ITERATED,
            false,
        );
        api::alpha_blend_function(cpu, source, api::BLEND_ONE, api::BLEND_ONE, api::BLEND_ZERO);
        api::fog_color_value(cpu, 0);
        if equal {
            api::depth_buffer_function(cpu, compare(3));
            api::depth_mask(cpu, false);
        }
        for [a, b, c] in &self.second {
            api::draw_triangle(cpu, a, b, c);
        }
    }
}

impl Rasterizer for Raster<'_> {
    fn triangle(&mut self, v: &[ScreenVertex; 3]) {
        let [a, b, c] = v.map(|v| self.vertex(&v));
        api::draw_triangle(self.cpu, &a, &b, &c);
        if matches!(self.card.specular, Specular::Pass { .. })
            // 010101 is what Direct3D 6's ProcessVertices writes for no
            // color. A pass for it would change nothing one can see.
            && v.iter().any(|v| !matches!(v.specular & 0xFF_FFFF, 0 | 0x01_0101))
        {
            let lit = |mut p: Vertex, s: &ScreenVertex| {
                let [sb, sg, sr, _] = s.specular.to_le_bytes().map(f32::from);
                (p.r, p.g, p.b) = (sr, sg, sb);
                p
            };
            self.second
                .push([lit(a, &v[0]), lit(b, &v[1]), lit(c, &v[2])]);
        }
    }

    fn line(&mut self, v: &[ScreenVertex; 2]) {
        let [a, b] = v.map(|v| self.vertex(&v));
        api::draw_line(self.cpu, &a, &b);
    }

    fn point(&mut self, v: &ScreenVertex) {
        let mut p = self.vertex(v);
        // A point lights the pixel whose centre is nearest. Glide's point
        // lights the pixel the vertex is in, which for a Direct3D vertex
        // moved half a pixel is that pixel, except half way between two,
        // where 3dfx's Direct3D driver lights the left or upper one: 10.5
        // lights 10 and 10.6 lights 11 (on a Voodoo 3 with its driver
        // 4.12.01.0666). OpenGL's window coordinates take the pixel the
        // vertex is in.
        if self.card.centre != 0.0 {
            p.x = (p.x - 1.0).ceil();
            p.y = (p.y - 1.0).ceil();
        }
        api::draw_point(self.cpu, &p);
    }
}

// Clearing.

/// Fill `rects` of the 16-bit surface `s` (`id`) in a Banshee's or
/// Voodoo3's memory with `value` by the card's fastfill, as the Voodoo3's
/// HAL clears: the 3D engine fills it after what it drew before, and with
/// the OpenGL renderer the GPU does, where the software renderer would
/// otherwise draw all that first to have the memory to write into. A
/// depth buffer gets `value` as zaColor's depth, a render target as
/// color1, the 5-6-5 value's channels widened and not dithered, which
/// the fill takes back to `value`. A depth buffer becomes the card's
/// depth buffer and stays it. `clear` fills only the device's, which
/// the device's drawing with the depth test on gives the card as well,
/// but a game that clears it every frame and draws with the test off,
/// as Oni's menus do, never gives the card it, or leaves the card one it
/// had before (another device's, or a released one's). A Blt's fill
/// (`blt::depth_fill`) may be of a depth buffer that isn't the device's;
/// `bind` points the card back at the device's at its next draw with the
/// depth test on, and with the test off the card neither reads nor
/// writes the depth. Pointing the card at the buffer for each fill and
/// back would move it in the OpenGL renderer's layout, which reads the
/// buffer back each time. False, with nothing done, while the card
/// isn't set up for the HAL's drawing (Glide closed or another
/// process's, or for a render target, none of the HAL's given to it
/// yet) or the surface isn't in its memory.
pub(in crate::win32::ddraw) fn card_fill(
    cpu: &mut Cpu,
    s: &Surface,
    id: u32,
    rects: &[[i32; 4]],
    value: u16,
) -> bool {
    use crate::voodoo::banshee::render3d::{COL_BUFFER_ADDR, COL_BUFFER_STRIDE};
    use crate::voodoo::regs::{
        CLIP_LEFT_RIGHT, CLIP_LOW_Y_HIGH_Y, COLOR1, FASTFILL_CMD, FBZ_MODE, ZA_COLOR,
    };
    const ENRECTCLIP: u32 = 1;
    const RGBWRMASK: u32 = 1 << 9;
    const ZAWRMASK: u32 = 1 << 10;
    const DRAWBUFFER: u32 = 3 << 14;
    if !hw::banshee(cpu) {
        return false;
    }
    let pid = current_pid(cpu);
    let glide = crate::win32::glide::state(cpu);
    let (owner, g) = (glide.owner, glide.gc.clone());
    if !g.active || (owner != 0 && owner != pid) {
        return false;
    }
    let depth = s.format.flags & surface::DDPF_ZBUFFER != 0;
    if !depth && g.target[1] == 0 {
        return false;
    }
    let Some((at, pitch)) = surface::card_memory(cpu, id) else {
        return false;
    };
    // The register the fill's value takes the place of, and its value,
    // put back after it, as are the render target's buffer registers.
    let (fbz, value_reg, fill, saved) = if depth {
        api::set_depth_buffer(cpu, at, pitch);
        let fill = g.za_color & !0xFFFF | value as u32;
        (ENRECTCLIP | ZAWRMASK, ZA_COLOR, fill, g.za_color)
    } else {
        hw::write(cpu, hw::ALL, COL_BUFFER_ADDR, at);
        hw::write(cpu, hw::ALL, COL_BUFFER_STRIDE, pitch);
        let rgb = crate::win32::screen::from_565(value);
        let fbz = ENRECTCLIP | RGBWRMASK | g.fbz_mode & DRAWBUFFER;
        (fbz, COLOR1, rgb, g.color1)
    };
    hw::write(cpu, hw::ALL, FBZ_MODE, fbz);
    hw::write(cpu, hw::ALL, value_reg, fill);
    let whole = [[0, 0, s.width as i32, s.height as i32]];
    for r in if rects.is_empty() { &whole[..] } else { rects } {
        let x = |v: i32| v.clamp(0, s.width as i32) as u32;
        let y = |v: i32| v.clamp(0, s.height as i32) as u32;
        let (left, right, top, bottom) = (x(r[0]), x(r[2]), y(r[1]), y(r[3]));
        if left >= right || top >= bottom {
            continue;
        }
        hw::write(cpu, hw::ALL, CLIP_LEFT_RIGHT, left << 16 | right);
        hw::write(cpu, hw::ALL, CLIP_LOW_Y_HIGH_Y, top << 16 | bottom);
        hw::write(cpu, hw::ALL, FASTFILL_CMD, 1);
    }
    if !depth {
        hw::write(cpu, hw::ALL, COL_BUFFER_ADDR, g.target[0]);
        hw::write(cpu, hw::ALL, COL_BUFFER_STRIDE, g.target[1]);
    }
    hw::write(cpu, hw::ALL, FBZ_MODE, g.fbz_mode);
    hw::write(cpu, hw::ALL, value_reg, saved);
    hw::write(cpu, hw::ALL, CLIP_LEFT_RIGHT, g.clip_left_right);
    hw::write(cpu, hw::ALL, CLIP_LOW_Y_HIGH_Y, g.clip_bottom_top);
    true
}

/// Fill rectangles (left, top, right, bottom) of the device `d`'s render
/// target with `color` (ARGB) and of its depth buffer with `z`, as
/// `target` and `depth` say, or the whole target with no rectangles.
/// The depth buffer is filled where it is under the target: a texture's
/// depth buffer may be larger than the texture (see
/// `surface::add_attached_surface`), and its pixels past the texture's
/// stay as they are.
pub fn clear(
    cpu: &mut Cpu,
    d: &Device,
    rects: &[[i32; 4]],
    target: Option<u32>,
    depth: Option<f32>,
) {
    // With no target surface to keep to, the depth buffer is filled as
    // the rectangles say, or all of it.
    let size = state(cpu).surface(d.target).map(|s| (s.width, s.height));
    let rects: Vec<[i32; 4]> = match size {
        Some((width, height)) => {
            let (width, height) = (width.min(0x7FFF) as i32, height.min(0x7FFF) as i32);
            let whole = [[0, 0, width, height]];
            let rects = if rects.is_empty() { &whole[..] } else { rects };
            let list: Vec<_> = rects
                .iter()
                .map(|r| [r[0].max(0), r[1].max(0), r[2].min(width), r[3].min(height)])
                .filter(|r| r[0] < r[2] && r[1] < r[3])
                .collect();
            // Rectangles all past the target clear nothing; an empty
            // list would be the whole of each buffer below.
            if list.is_empty() {
                return;
            }
            list
        }
        None => rects.to_vec(),
    };
    let rects = &rects[..];
    let fill = |cpu: &mut Cpu, id: u32, value: u16| {
        let Some(s) = state(cpu).surface(id).cloned() else {
            return;
        };
        if s.format.bits != 16 {
            return;
        }
        let whole = [[0, 0, s.width as i32, s.height as i32]];
        let rects = if rects.is_empty() { &whole[..] } else { rects };
        if s.memory == MEM_CARD {
            // The add-on card's buffers, by its fastfill.
            let list: Vec<_> = rects
                .iter()
                .map(|r| crate::win32::gdi32::Rect {
                    left: r[0],
                    top: r[1],
                    right: r[2],
                    bottom: r[3],
                })
                .collect();
            voodoo::fill(cpu, &s, &list, value as u32);
            surface::changed(cpu, id);
            return;
        }
        if card_fill(cpu, &s, id, rects, value) {
            surface::changed(cpu, id);
            return;
        }

        for r in rects {
            let x0 = r[0].clamp(0, s.width as i32) as u32;
            let x1 = r[2].clamp(0, s.width as i32) as u32;
            let y0 = r[1].clamp(0, s.height as i32) as u32;
            let y1 = r[3].clamp(0, s.height as i32) as u32;
            if x1 <= x0 {
                continue;
            }
            let row: Vec<u8> = (x0..x1).flat_map(|_| value.to_le_bytes()).collect();
            for y in y0..y1 {
                surface::write_bytes(cpu, &s, y * s.pitch + x0 * 2, &row);
            }
        }
        surface::changed(cpu, id);
    };
    // A 24- or 32-bit surface takes the exact value, its shadow the
    // 16-bit one.
    let shadow = super::super::shadow::fill;
    if let Some(c) = target
        && let Some(s) = state(cpu).surface(d.target).cloned()
    {
        let (exact, v) = super::super::shadow::color_values(&s, c);
        if !shadow(cpu, d.target, rects, exact, v) {
            fill(cpu, d.target, v);
        }
    }
    if let (Some(z), Some(zid)) = (depth, super::super::device::depth_buffer(cpu, d))
        && let Some(s) = state(cpu).surface(zid).cloned()
    {
        let (exact, v) = super::super::shadow::depth_values(&s, z);
        if !shadow(cpu, zid, rects, exact, v) {
            fill(cpu, zid, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voodoo::{Board, Voodoo};
    use crate::win32::ddraw::DDERR_OUTOFVIDEOMEMORY;

    /// A Voodoo3 whose heap holds textures of 64 KB from its start to
    /// its end.
    fn full_heap() -> Box<Cpu> {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.voodoo = Some(Voodoo::with_workers(Board::Voodoo3, 0));
        assert!(heap(&mut cpu));
        let h = hal(&mut cpu);
        assert_eq!(h.heap_len, HEAP_MAX, "taken at its first size");
        let (at, len) = (h.heap, h.heap_len);
        for (i, start) in (at..at + len).step_by(0x1_0000).enumerate() {
            h.textures.push(Cached {
                surface: i as u32 + 1,
                start,
                size: 0x1_0000,
                used: i as u32,
                ..Cached::default()
            });
        }
        cpu
    }

    /// The card adds whole units that its 16 bits hold and that are all of
    /// OpenGL's polygon offset, and the vertices have any other offset.
    /// Without a depth test, and for Direct3D, they stay.
    #[test]
    fn the_vertices_have_the_polygon_offset_that_the_card_cant_add() {
        let mut d = Device::new(7, 0, 0, 0, 2);
        d.set_state(RS_ZENABLE, 1);
        for (factor, units, steps, rest) in [
            (0.0f32, 0.0f32, 0i16, 0.0f32),
            (0.0, -2.0, -2, 0.0),
            (0.0, 32767.0, 32767, 0.0),
            (-1.0, -2.0, 0, -2.0),
            (0.0, 1.75, 0, 1.75),
            (0.0, 40000.0, 0, 40000.0),
            (2.0, -40000.0, 0, -40000.0),
        ] {
            d.set_state(RS_SLOPESCALEDEPTHBIAS, factor.to_bits());
            d.set_state(RS_DEPTHBIAS, units.to_bits());
            assert_eq!(offset_steps([factor, units]), steps, "{units}");
            d.opengl = true;
            assert_eq!(vertex_bias(&d), (-rest / 65535.0, -factor), "{units}");
            d.opengl = false;
            assert_eq!(vertex_bias(&d), (0.0, 0.0));
        }
        d.opengl = true;
        d.set_state(RS_ZENABLE, 0);
        assert_eq!(vertex_bias(&d), (0.0, 0.0));
    }

    #[test]
    fn the_depth_bias_is_what_3dfxs_driver_wrote() {
        // What the driver put in zaColor's low 16 bits for each ZBIAS
        // (`bias_level`).
        let measured = [
            (0, 0),
            (1, -2),
            (2, -4),
            (8, -16),
            (16, -32),
            (17, -34),
            (32, -64),
            (255, -510),
            (0xFFFF_FFFE, 4),
        ];
        for (zbias, level) in measured {
            assert_eq!(bias_level(zbias), level, "ZBIAS {zbias:#X}");
        }
    }

    /// These values weren't measured. They're what our formula gives,
    /// worked out by hand: the low 16 bits of -2 * ZBIAS, signed.
    #[test]
    fn zbias_from_0x4000_is_our_formulas() {
        let unmeasured = [(0x4000, -32768), (0x4001, 32766), (0x7FFF, 2), (0x8000, 0)];
        for (zbias, level) in unmeasured {
            assert_eq!(bias_level(zbias), level, "ZBIAS {zbias:#X}");
        }
    }

    #[test]
    fn a_full_heap_grows_into_free_video_memory_and_keeps_its_textures() {
        // Project IGI draws more textures a frame than 4 MB holds: with
        // the heap at its first size, it downloaded them all again
        // every frame. The heap grows where it is instead, and nothing
        // has to go.
        let mut cpu = full_heap();
        let (at, len) = (hal(&mut cpu).heap, hal(&mut cpu).heap_len);
        let room = (at, len);
        let placed = place(&mut cpu, 0, room, 0x1_0000).expect("room");
        let h = hal(&mut cpu);
        assert_eq!(h.heap, at);
        assert!(h.heap_len >= 2 * len, "grown to {:#X}", h.heap_len);
        assert_eq!(placed, at + len, "after the textures it had");
        assert_eq!(h.textures.len() as u32, len / 0x1_0000, "none went");
        let (_, free) = display::video_memory(&mut cpu);
        assert!(free >= GROW_RESERVE, "{free:#X} left free");
        assert!(free < 2 * GROW_RESERVE, "{free:#X} left free");
    }

    #[test]
    fn a_grown_heap_goes_back_to_its_first_size_for_the_programs_surfaces() {
        // The program's own surfaces find the room they found before
        // the heap grew; the textures past its first size go.
        let mut cpu = full_heap();
        let (at, len) = (hal(&mut cpu).heap, hal(&mut cpu).heap_len);
        let before = video_memory(&mut cpu);
        place(&mut cpu, 0, (at, len), 0x1_0000).expect("room");
        assert_eq!(video_memory(&mut cpu), before, "what the program is told");
        let (_, free) = display::video_memory(&mut cpu);
        assert!(display::alloc(&mut cpu, free + 0x1_0000).is_err());
        let block = alloc(&mut cpu, free + 0x1_0000).expect("given back");
        assert!(block >= at + len, "{block:#X}");
        let h = hal(&mut cpu);
        assert_eq!((h.heap, h.heap_len), (at, HEAP_MAX));
        assert_eq!(h.textures.len() as u32, len / 0x1_0000);
        assert!(h.textures.iter().all(|c| c.start + c.size <= at + len));
        // A heap at its first size has nothing to give back.
        assert_eq!(alloc(&mut cpu, 16 << 20), Err(DDERR_OUTOFVIDEOMEMORY));
    }

    #[test]
    fn a_grown_heap_stays_for_a_block_that_would_not_fit_either_way() {
        let mut cpu = full_heap();
        let (at, len) = (hal(&mut cpu).heap, hal(&mut cpu).heap_len);
        place(&mut cpu, 0, (at, len), 0x1_0000).expect("room");
        let grown = hal(&mut cpu).heap_len;
        let (_, free) = video_memory(&mut cpu);
        assert_eq!(alloc(&mut cpu, free + 0x1_0000), Err(DDERR_OUTOFVIDEOMEMORY));
        let h = hal(&mut cpu);
        assert_eq!(h.heap_len, grown, "kept its textures");
        assert_eq!(h.textures.len() as u32, len / 0x1_0000);
    }

    #[test]
    fn a_grown_heap_whose_block_went_with_a_mode_change_gives_nothing_back() {
        // A mode change takes every block back, the heap's too, and the
        // program's next surface can start where the heap did.
        let mut cpu = full_heap();
        let (at, len) = (hal(&mut cpu).heap, hal(&mut cpu).heap_len);
        place(&mut cpu, 0, (at, len), 0x1_0000).expect("room");
        video_memory_lost(&mut cpu);
        state(&mut cpu).display.blocks.clear();
        let (_, free) = display::video_memory(&mut cpu);
        assert_eq!(video_memory(&mut cpu).1, free, "nothing more is free");
        let surface = display::alloc(&mut cpu, free - 0x1_0000).expect("room");
        assert_eq!(surface, at);
        assert!(alloc(&mut cpu, 0x2_0000).is_err());
        let blocks = &state(&mut cpu).display.blocks;
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0], (at, free - 0x1_0000), "the surface's block");
    }

    /// A palettized texture keeps its palette's alpha (DDPCAPS_ALPHA):
    /// clear entries leave the texels out, as Lemmings Revolution's
    /// sprites need, and a palette without alpha stays 5-6-5.
    #[test]
    fn a_palettes_alpha_reaches_the_cards_texels() {
        let s = Surface {
            format: Format {
                flags: surface::DDPF_RGB | DDPF_PALETTEINDEXED8,
                bits: 8,
                ..Format::default()
            },
            ..Surface::default()
        };
        // DDPCAPS_8BIT | DDPCAPS_ALPHA: entry 0 clear, entry 1 opaque
        // red, entry 2 half-clear green.
        let mut entries = vec![0u8; 1024];
        entries[4..8].copy_from_slice(&[0xFF, 0, 0, 0xFF]);
        entries[8..12].copy_from_slice(&[0, 0xFF, 0, 0x80]);
        let pal = super::super::super::texture::argb_entries(0x404, &entries);
        assert_eq!(argb(0, &s, &pal) >> 24, 0);
        assert_eq!(argb(1, &s, &pal), 0xFFFF_0000);
        assert_eq!(texture_format(&s, false, &pal), api::TEXFMT_ARGB_4444);
        let mut binary = pal;
        binary[2] = 0xFF00_FF00;
        assert_eq!(texture_format(&s, false, &binary), api::TEXFMT_ARGB_1555);
        let mut data = Vec::new();
        encode(&mut data, api::TEXFMT_ARGB_1555, 0, &s, &binary, None);
        encode(&mut data, api::TEXFMT_ARGB_1555, 1, &s, &binary, None);
        assert_eq!(data, [0x00, 0x00, 0x00, 0xFC]);
        // Without DDPCAPS_ALPHA the fourth bytes are flags, not alpha.
        let opaque = super::super::super::texture::argb_entries(0x4, &entries);
        assert_eq!(texture_format(&s, false, &opaque), api::TEXFMT_RGB_565);
        assert_eq!(argb(0, &s, &opaque), 0xFF00_0000);
    }

    /// An 8-bit texture in video memory whose palette has alpha is
    /// sampled where it is, through the card's 6-6-6-6 palette, keyed by
    /// that palette's alpha, as the chroma key can't tell entries apart
    /// that differ in alpha or in the low bits. Final Fantasy VIII's
    /// textures all have such palettes, and changed palettes each frame
    /// had them copied again each frame.
    #[test]
    fn a_palette_with_alpha_is_sampled_in_place_through_the_6666_palette() {
        let f = Format {
            flags: surface::DDPF_RGB | DDPF_PALETTEINDEXED8,
            bits: 8,
            ..Format::default()
        };
        assert_eq!(in_place_format(&f, true), Some(api::TEXFMT_P_8_6666));
        assert_eq!(in_place_format(&f, false), Some(api::TEXFMT_P_8));
        assert_eq!(api::pack_6666(0x7FFF_FFFF), 0x7F_FFFF);
        assert_eq!(api::expand_6666(0x7F_FFFF), 0x7DFF_FFFF);
        // Keyed by the palette's alpha, with no chroma key; the key's
        // color isn't looked at.
        let color = || panic!("no chroma key");
        assert_eq!(
            in_place_key(true, true, (0, 0), color),
            (None, Some((0, 0)))
        );
        assert_eq!(
            in_place_key(true, true, (3, 1), color),
            (None, Some((3, 3)))
        );
        // A key above 0xFF stays as it is, so that it keys no entry, as
        // it keys no texel of a copy.
        assert_eq!(
            in_place_key(true, true, (0x105, 0x105), color),
            (None, Some((0x105, 0x105)))
        );
        assert_eq!(in_place_key(false, true, (0, 0), color), (None, None));
        // Without alpha, the chroma key.
        let key = in_place_key(true, false, (0, 0), || 0x12_34_56);
        assert_eq!(key, (Some(0x12_34_56), None));
    }

    /// Keyed by its alpha, a 6-6-6-6 palette leaves out the key's entries
    /// alone: an opaque entry of the key's color stays, a clear one that
    /// isn't the key's stays clear, and alpha too low for 6 bits keeps
    /// the lowest step.
    #[test]
    fn a_palette_keyed_by_alpha_keeps_entries_like_the_key() {
        let mut pal = [0xFF00_0000; 256];
        pal[0] = 0;
        pal[1] = 0x7F00_0000;
        pal[2] = 0x0012_3456;
        pal[3] = 0x0300_0000;
        pal[4] = 0x7F12_3456;
        key_by_alpha(&mut pal, 0, 1);
        let alpha = |i: usize| api::pack_6666(pal[i]) >> 18;
        assert_eq!((alpha(0), alpha(1)), (0, 0));
        assert_eq!((alpha(2), alpha(3)), (0, 1));
        assert_eq!((alpha(4), alpha(5)), (0x1F, 0x3F));
        assert_eq!(pal[4] & 0xFF_FFFF, 0x12_3456);
        // A key above 0xFF keys none of them.
        let mut pal = [0x7F00_0000; 256];
        key_by_alpha(&mut pal, 0x105, 0x105);
        assert!(pal.iter().all(|&c| c == 0x7F00_0000));
    }

    /// A keyed copy of a texture whose palette has alpha between clear
    /// and opaque keeps it: Final Fantasy VIII's cursor, whose entries
    /// have alpha 0x7F, would lose every texel to the key's alpha test
    /// in a 1-5-5-5 copy.
    #[test]
    fn a_keyed_copy_keeps_alpha_below_half() {
        let s = Surface {
            format: Format {
                flags: surface::DDPF_RGB | DDPF_PALETTEINDEXED8,
                bits: 8,
                ..Format::default()
            },
            ..Surface::default()
        };
        // Entry 0, the key, black; entry 1 white with alpha 0x7F; entry
        // 2 black and clear, which stays clear; entry 3 white with alpha
        // 0x0F, which keeps one step.
        let mut entries = vec![0u8; 1024];
        entries[4..8].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0x7F]);
        entries[12..16].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0x0F]);
        let pal = super::super::super::texture::argb_entries(0x404, &entries);
        assert_eq!(texture_format(&s, true, &pal), api::TEXFMT_ARGB_4444);
        let mut data = Vec::new();
        encode(&mut data, api::TEXFMT_ARGB_4444, 0, &s, &pal, Some(true));
        for raw in 1..4 {
            encode(&mut data, api::TEXFMT_ARGB_4444, raw, &s, &pal, Some(false));
        }
        assert_eq!(data, [0x00, 0x00, 0xFF, 0x7F, 0x00, 0x00, 0xFF, 0x1F]);
        // Clear or opaque entries alone stay 1-5-5-5, as before.
        let mut binary = pal;
        (binary[1], binary[3]) = (0xFFFF_FFFF, 0xFFFF_FFFF);
        assert_eq!(texture_format(&s, true, &binary), api::TEXFMT_ARGB_1555);
        let opaque = super::super::super::texture::argb_entries(0x4, &entries);
        assert_eq!(texture_format(&s, true, &opaque), api::TEXFMT_ARGB_1555);
    }

    /// Stage 0's texture has no alpha, under TEXTUREMAPBLEND's MODULATE
    /// (`diffuse_alpha`). On its own the texture takes the diffuse alpha.
    /// With a second texture the units' alpha stays, and 3dfx's drivers
    /// for the Voodoo3 bring in the diffuse one only where stage 1 asks for
    /// it (fixtures/probe-d3d-stage-disable, "without alpha").
    #[test]
    fn an_opaque_texture_takes_the_diffuse_alpha_only_on_its_own() {
        let mut d = Device::new(6, 0, 0, 0, 2);
        let mut set = |n: u32, op, a1, a2| {
            for (kind, value) in [(TSS_ALPHAOP, op), (TSS_ALPHAARG1, a1), (TSS_ALPHAARG2, a2)] {
                d.stages[(n * 32 + kind) as usize] = value;
            }
            d.stages[(n * 32 + TSS_COLOROP) as usize] = TOP_MODULATE;
        };
        const CURRENT: u32 = 1;
        let alpha = |d: &Device, both| stage_alpha(d, both, true, modulates_diffuse(d).is_some());
        set(0, TOP_SELECTARG1, TA_TEXTURE, CURRENT);
        set(1, TOP_SELECTARG1, TA_TEXTURE, CURRENT);
        assert_eq!(alpha(&d, false).0, TOP_SELECTARG2);
        let texture = (TOP_SELECTARG1, TA_TEXTURE, CURRENT);
        assert_eq!(alpha(&d, true), texture);
        d.stages[(32 + TSS_ALPHAOP) as usize] = TOP_MODULATE;
        assert_eq!(alpha(&d, true), texture);
        d.stages[(32 + TSS_ALPHAARG2) as usize] = TA_DIFFUSE;
        let product = (TOP_MODULATE, TA_TEXTURE, TA_DIFFUSE);
        assert_eq!(alpha(&d, true), product);
    }

    /// OpenGL's two units with textures without alpha, a wall and its
    /// light map under GL_MODULATE: the pixel's alpha is glColor's.
    #[test]
    fn two_opaque_units_of_opengl_keep_the_colors_alpha() {
        const CURRENT: u32 = 1;
        let mut d = Device::new(6, 0, 0, 0, 2);
        for unit in [0, 32] {
            d.stages[(unit + TSS_COLOROP) as usize] = TOP_MODULATE;
            d.stages[(unit + TSS_ALPHAOP) as usize] = TOP_SELECTARG2;
            d.stages[(unit + TSS_ALPHAARG1) as usize] = TA_TEXTURE;
            d.stages[(unit + TSS_ALPHAARG2) as usize] = CURRENT;
        }
        let alpha = (TOP_SELECTARG2, TA_TEXTURE, CURRENT);
        assert_eq!(stage_alpha(&d, true, false, false), alpha);
    }
}
