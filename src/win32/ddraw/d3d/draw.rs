//! Drawing: DrawPrimitive and its kin (indexed, strided, from vertex
//! buffers), Begin, Vertex and End, and ComputeSphereVisibility. Each
//! reads the program's vertices, gives them with the device's state to
//! the pipeline (`pipeline.rs`), and counts what was drawn in the
//! device's statistics and clip status.
//!
//! The rasterizer is the card's (`hal`). Without a card to draw on,
//! what comes out of the pipeline is only counted (`pipeline::Counter`).

use super::super::{DDERR_INVALIDPARAMS, state};
use super::clip_status::{self, ClipStatus};
use super::device::{
    Begin, Device, RS_AMBIENT, RS_AMBIENTMATERIALSOURCE, RS_CLIPPING, RS_CLIPPLANEENABLE,
    RS_COLORVERTEX, RS_CULLMODE, RS_DIFFUSEMATERIALSOURCE, RS_EMISSIVEMATERIALSOURCE, RS_FILLMODE,
    RS_FOGDENSITY, RS_FOGENABLE, RS_FOGEND, RS_FOGSTART, RS_FOGTABLEMODE, RS_FOGVERTEXMODE,
    RS_LIGHTING, RS_LOCALVIEWER, RS_NORMALIZENORMALS, RS_SHADEMODE, RS_SPECULARENABLE,
    RS_SPECULARMATERIALSOURCE, RS_TEXTUREPERSPECTIVE, TSS_TEXCOORDINDEX, TSS_TEXTURETRANSFORMFLAGS,
    device_of, get, version,
};
use super::hal::Source;
use super::pipeline::{
    self, Blend, Fog, FogBy, Layout, Light, Lighting, Material, Prim, Processed, Setup, Vertex,
    ViewMap,
};
use super::vertexbuffer::Clipped;
use super::{
    D3D_OK, D3DERR_INBEGIN, D3DERR_INVALIDPRIMITIVETYPE, D3DERR_INVALIDVERTEXTYPE,
    D3DERR_NOTINBEGIN, D3DERR_VERTEXBUFFERLOCKED, probe, read_bytes, read_dwords,
};
use crate::bus::guest::GuestPages;
use crate::cpu::Cpu;
use crate::win32::ddraw::stamp::Stamped;
use crate::win32::trace3d::Pass;
use std::borrow::Cow;
use std::sync::Arc;

// DrawPrimitive's flags.
pub const D3DDP_DONOTCLIP: u32 = 0x4;
pub const D3DDP_DONOTUPDATEEXTENTS: u32 = 0x8;
pub const D3DDP_DONOTLIGHT: u32 = 0x10;
/// The color model of the Ramp device (`Device::model`).
const D3DCOLOR_MONO: u32 = 1;
/// D3DLIGHTSTATE_MATERIAL: the handle of the material Direct3D 3 to 6
/// light with, 0 for none.
const LIGHTSTATE_MATERIAL: usize = 1;

/// The FVF code of a vertex type: IDirect3DDevice2's D3DVERTEXTYPE, or
/// an FVF code from IDirect3DDevice3 on.
fn vertex_format(vtable: usize, vt: u32) -> Result<Layout, u32> {
    let fvf = if version(vtable) <= 2 {
        match vt {
            1 => pipeline::FVF_VERTEX,
            2 => pipeline::FVF_LVERTEX,
            3 => pipeline::FVF_TLVERTEX,
            _ => return Err(D3DERR_INVALIDVERTEXTYPE),
        }
    } else {
        vt
    };
    Layout::of(fvf).ok_or(DDERR_INVALIDPARAMS)
}

fn check_kind(kind: u32) -> Result<(), u32> {
    if (pipeline::POINTLIST..=pipeline::TRIANGLEFAN).contains(&kind) {
        Ok(())
    } else {
        Err(D3DERR_INVALIDPRIMITIVETYPE)
    }
}

/// Whether a draw may read `count` vertices of `layout` at `at`: not
/// more than Direct3D takes, and all there.
fn vertices_there(cpu: &mut Cpu, at: u32, layout: &Layout, count: u32) -> Result<(), u32> {
    let len = (layout.size as u64) * count as u64;
    if len > 0x100_0000 || count > 0 && !probe(cpu, at, len as u32, false) {
        return Err(DDERR_INVALIDPARAMS);
    }
    Ok(())
}

/// Whether a draw may read `count` indices (WORDs) at `at`.
fn indices_there(cpu: &mut Cpu, at: u32, count: u32) -> Result<(), u32> {
    if count > 0x10_0000 || count > 0 && !probe(cpu, at, count * 2, false) {
        return Err(DDERR_INVALIDPARAMS);
    }
    Ok(())
}

/// `count` vertices of `layout` at `at`.
pub fn read_vertices(
    cpu: &mut Cpu,
    at: u32,
    layout: &Layout,
    count: u32,
) -> Result<Vec<Vertex>, u32> {
    vertices_there(cpu, at, layout, count)?;
    Ok(vertices_at(cpu, at, layout, count))
}

/// `read_vertices` of vertices `vertices_there` found there.
fn vertices_at(cpu: &mut Cpu, at: u32, layout: &Layout, count: u32) -> Vec<Vertex> {
    let bytes = read_bytes(cpu, at, layout.size * count);
    bytes
        .chunks_exact(layout.size.max(1) as usize)
        .map(|v| layout.read(v))
        .collect()
}

/// `count` indices (WORDs) at `at`.
fn read_indices(cpu: &mut Cpu, at: u32, count: u32) -> Result<Vec<u32>, u32> {
    indices_there(cpu, at, count)?;
    Ok(indices_at(cpu, at, count))
}

/// `read_indices` of indices `indices_there` found there.
fn indices_at(cpu: &mut Cpu, at: u32, count: u32) -> Vec<u32> {
    let bytes = read_bytes(cpu, at, count * 2);
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes([b[0], b[1]]) as u32)
        .collect()
}

/// A D3DLIGHT7's words as the pipeline has a light.
pub fn light7(w: &[u32; 26]) -> Light {
    let f = |i: usize| f32::from_bits(w[i]);
    let c = |i: usize| [f(i), f(i + 1), f(i + 2), f(i + 3)];
    Light {
        kind: w[0],
        diffuse: c(1),
        specular: c(5),
        ambient: c(9),
        position: [f(13), f(14), f(15)],
        direction: [f(16), f(17), f(18)],
        range: f(19),
        falloff: f(20),
        attenuation: [f(21), f(22), f(23)],
        theta: f(24),
        phi: f(25),
        law: pipeline::Law::Light7,
    }
}

/// D3DMATERIAL7's words (or D3DMATERIAL's after its size) as the
/// pipeline has a material.
pub fn material(w: &[u32]) -> Material {
    let f = |i: usize| w.get(i).map_or(0.0, |&v| f32::from_bits(v));
    let c = |i: usize| [f(i), f(i + 1), f(i + 2), f(i + 3)];
    Material {
        diffuse: c(0),
        ambient: c(4),
        specular: c(8),
        emissive: c(12),
        power: f(16),
    }
}

/// The view's mapping of a device of `version`: Direct3D 7's viewport,
/// or the current viewport's for the others (the render target, if it
/// has none). Direct3D 7's viewport is drawn with no more than the
/// part of it on the render target, as Wine has it (its
/// WINED3D_LIMIT_VIEWPORT): a 640x480 viewport on a 128x128 target maps
/// the view onto the 128x128.
pub(super) fn view_map(cpu: &mut Cpu, d: &Device, version: u32, viewport: u32) -> ViewMap {
    if version < 7
        && let Some(m) = super::viewport::view_map(cpu, viewport)
    {
        return m;
    }
    let v = &d.viewport;
    let (tw, th) = super::super::state(cpu)
        .surface(d.target)
        .map_or((u32::MAX, u32::MAX), |s| (s.width, s.height));
    let limit = |size: u32, at: u32, most: u32| match most.saturating_sub(at) {
        0 => size,
        room => size.min(room),
    };
    let (w, h) = (limit(v.width, v.x, tw), limit(v.height, v.y, th));
    ViewMap::dx7(v.x, v.y, w, h, v.min_z, v.max_z)
}

/// The pipeline's setup for vertices of `layout` drawn (or processed,
/// as `pass` says) by the device `id` through an interface of `version`,
/// with DrawPrimitive's `flags`.
pub fn setup(
    cpu: &mut Cpu,
    pass: Pass,
    id: u32,
    version: u32,
    layout: &Layout,
    flags: u32,
) -> Option<Arc<Setup>> {
    let viewport = get(cpu, id)?.current.0;
    setup_in(cpu, pass, id, version, layout, flags, viewport)
}

/// The same, with the viewport `viewport` for one of Direct3D 3 to 6
/// (an execute buffer's).
pub fn setup_in(
    cpu: &mut Cpu,
    pass: Pass,
    id: u32,
    version: u32,
    layout: &Layout,
    flags: u32,
    viewport: u32,
) -> Option<Arc<Setup>> {
    // A draw's flags are the program's, which may have any bit set.
    let flags = match pass {
        Pass::Draw => flags & !LIGHT_ALWAYS,
        Pass::Process => flags,
    };
    super::device::lend(cpu, id, |cpu, d| {
        if crate::win32::trace3d::on(cpu) {
            let textures: Vec<bool> = d.textures.iter().map(|&t| t != 0).collect();
            let lights = d.lights.iter().filter(|l| l.enabled).count();
            let (render, stages) = (d.states(), &d.stages);
            crate::win32::trace3d::draw(
                cpu, pass, version, layout.fvf, render, stages, &textures, lights,
            );
        }
        kept_setup(cpu, d, id, pass, version, layout, flags, viewport)
    })
}

/// A setup and all it was made from. Many games draw one or two
/// triangles a call, with the same states for several calls in a row,
/// and making the setup is then a large part of a draw.
#[derive(Clone, Debug)]
pub struct KeptSetup {
    from: MadeFrom,
    setup: Arc<Setup>,
}

/// What `setup_of` makes a setup from.
#[derive(Clone, Debug, PartialEq)]
struct MadeFrom {
    id: u32,
    pass: Pass,
    version: u32,
    layout: Layout,
    flags: u32,
    /// The stamps of the device's states (`Device::stamp`) and of the
    /// surfaces, whose formats `vertex_bias` goes by.
    device: u64,
    objects: u64,
    /// A viewport before Direct3D 7 has no stamp, so what comes from it
    /// is here by value.
    view_map: ViewMap,
    own_lights: bool,
    kind: super::hal::Kind,
}

/// Whether a kept setup is checked by making it again, as `CHECK_KEPT`
/// in `hal::toadforce` does for a bind.
const CHECK_KEPT: bool = cfg!(debug_assertions);

/// `setup_of`, or what it gave last if this draw's would be made from
/// the same.
#[allow(clippy::too_many_arguments)]
fn kept_setup(
    cpu: &mut Cpu,
    d: &Device,
    id: u32,
    pass: Pass,
    version: u32,
    layout: &Layout,
    flags: u32,
    viewport: u32,
) -> Arc<Setup> {
    let view_map = view_map(cpu, d, version, viewport);
    let kind = super::hal::kind_of(cpu, d);
    let to_card = pass == Pass::Draw && !layout.rhw && super::hal::transforms(kind);
    let own_lights = to_card && version < 7 && own_lights(cpu, d, viewport);
    let from = MadeFrom {
        id,
        pass,
        version,
        layout: *layout,
        flags,
        device: d.stamp(),
        objects: Stamped::stamp(&state(cpu).objects),
        view_map,
        own_lights,
        kind,
    };
    let kept = state(cpu).kept_setup.as_ref();
    let kept = kept.filter(|k| k.from == from).map(|k| k.setup.clone());
    if !CHECK_KEPT && let Some(setup) = kept {
        return setup;
    }
    let made = setup_of(
        cpu, d, pass, version, layout, flags, viewport, view_map, kind,
    );
    let setup = Setup { own_lights, ..made };
    if let Some(kept) = kept {
        // Compared as text too, in which a NaN equals itself.
        assert!(
            *kept == setup || format!("{kept:?}") == format!("{setup:?}"),
            "a setup's input changed without its stamp: {kept:?} kept, {setup:?} made"
        );
        return kept;
    }
    let setup = Arc::new(setup);
    // The lights and materials before Direct3D 7 are objects without a
    // stamp.
    if version >= 7 || setup.lighting.is_none() {
        state(cpu).kept_setup = Some(KeptSetup {
            from,
            setup: setup.clone(),
        });
    }
    setup
}

/// `Setup::own_lights` for the device `d` and the lights that are on in
/// `viewport`. No card has a parallel point light, or takes more lights
/// than `caps::LIGHTS`.
fn own_lights(cpu: &mut Cpu, d: &Device, viewport: u32) -> bool {
    const MOST: usize = crate::toadforce::caps::LIGHTS as usize;
    let lights = super::light::lights_of(cpu, viewport);
    let (world, view) = (&d.transforms[1], &d.transforms[2]);
    let parallel = |l: &Light| l.kind == pipeline::LIGHT_PARALLELPOINT;
    super::old_light::as_seven(&lights, world, view)
        .is_none_or(|l| l.len() > MOST || l.iter().any(parallel))
}

/// Whether a draw of a device of `version` lights its vertices, with
/// D3DRENDERSTATE_LIGHTING on or off (`lighting`, which Direct3D 7 and 8
/// go by) and the material handle of D3DLIGHTSTATE_MATERIAL (before
/// Direct3D 7). Direct3D 3 to 6 light a vertex with a normal, unless
/// the draw says D3DDP_DONOTLIGHT, and only while the material state
/// names a material: with 0, a new device's, the vertex keeps its own
/// diffuse and specular colours, or is white without them. That holds
/// for DrawPrimitive, DrawIndexedPrimitive, Begin and Vertex, and
/// DrawPrimitiveVB (fixtures/probe-d3d-null-material, Windows 98 SE's
/// DirectX 6.1 on its RGB device). Earthworm Jim 3D draws its rooms
/// with no material. `IDirect3DDevice3` also goes by LIGHTING, as it
/// did: DirectX 6.1, which has no such state, can't show what a later
/// runtime does with it. The probe didn't draw on the Ramp device
/// (`ramp`), which keeps the rule it had: a vertex with a normal is
/// lit, and Direct3D 6 ignores DONOTLIGHT. ProcessVertices with
/// D3DVOP_LIGHT (`LIGHT_ALWAYS`) lights a vertex without a normal too,
/// which gets none of a light's color
/// (fixtures/probe-d3d6-process-vertices, from 1C4).
fn lights(
    version: u32,
    layout: &Layout,
    flags: u32,
    lighting: bool,
    material: u32,
    ramp: bool,
) -> bool {
    let asked = flags & D3DDP_DONOTLIGHT == 0 || ramp && version == 3;
    let normal = layout.normal.is_some() || flags & LIGHT_ALWAYS != 0;
    let old = normal && asked && (material != 0 || ramp);
    !layout.rhw
        && match version {
            7 | 8 => lighting,
            3 => lighting && old,
            _ => old,
        }
}

/// What vertex fog goes by in a draw of the device `d` through an
/// interface of `version`, with RANGEFOGENABLE as `range` says.
///
/// On Windows 98 SE with DirectX 6.1 and 7.0
/// (fixtures/probe-d3d-vertex-fog), a device made through IDirect3D or
/// IDirect3D2 fogs by w what its execute buffers draw, and a HAL one what
/// IDirect3DDevice2 draws too. Neither looks at RANGEFOGENABLE. The rest
/// goes by z after the world and view matrices: IDirect3DDevice2 of the
/// software devices, and all interfaces of a device made through IDirect3D3
/// or IDirect3D7, and before Direct3D 7 that z counts as 0 until the
/// program sets a world or view matrix, and the distance of RANGEFOGENABLE
/// too. TEXTUREPERSPECTIVE and whether the vertices are clipped change
/// nothing. The probe's HAL is a Voodoo3's, and every other card's does the
/// same here. Direct3D 8 and OpenGL, which come here as version 8, weren't
/// in the probe, and nor was a Ramp device's fog.
fn fog_by(d: &Device, version: u32, range: bool) -> FogBy {
    if d.version <= 2 && (version == 1 || version == 2 && d.model == 0) {
        FogBy::W
    } else if d.version < 7 && !*d.view_set {
        FogBy::Zero
    } else if range {
        FogBy::Range
    } else if version >= 8 {
        FogBy::Depth
    } else {
        FogBy::SignedDepth
    }
}

/// The vertex fog that the states of the device `d` ask for through an
/// interface of `version`, whatever D3DRENDERSTATE_FOGTABLEMODE says.
fn vertex_fog(d: &Device, version: u32) -> Option<Fog> {
    // Vertex fog's range: light states before Direct3D 7.
    let range = |light: usize, render: u32| {
        if d.version < 7 {
            f32::from_bits(d.light_states[light])
        } else {
            d.state_f(render)
        }
    };
    let mode = d.state(RS_FOGVERTEXMODE);
    (d.state(RS_FOGENABLE) != 0 && mode != pipeline::FOG_NONE).then(|| Fog {
        // Before Direct3D 7 the exponential modes fog as the linear one
        // does, from the start to the end (`fog_by`'s probe).
        mode: if version < 7 {
            pipeline::FOG_LINEAR
        } else {
            mode
        },
        start: range(5, RS_FOGSTART),
        end: range(6, RS_FOGEND),
        density: range(7, RS_FOGDENSITY),
        by: fog_by(d, version, d.state(48) != 0),
    })
}

/// `fog` as a card that transforms vertices itself works it out, which
/// goes by the size of a vertex's z in camera space, or by its distance
/// from the eye with RANGEFOGENABLE (`docs/toadforce-spec.md`). Fog by w
/// is fog by z with another start and end where the `projection` makes w
/// so many times z. By any other w, such as one with the camera in it, it
/// stays `FogBy::W`, which the card doesn't have, and nor does it have
/// `FogBy::Zero`.
///
/// This card fogs a vertex behind the eye as it does one in front. On
/// Windows linear fog leaves such a vertex without fog on the devices the
/// probe ran, by z and by w: a surface that runs past the eye is lighter
/// near it there. No probe covers a card that transforms vertices.
fn on_card(fog: Fog, projection: &pipeline::Matrix) -> Fog {
    match fog.by {
        FogBy::Depth | FogBy::Range | FogBy::Zero => fog,
        FogBy::SignedDepth => Fog {
            by: FogBy::Depth,
            ..fog
        },
        FogBy::W => {
            let Some(w) = pipeline::w_of_depth(projection) else {
                return fog;
            };
            let (start, end) = (fog.start / w, fog.end / w);
            if !(start.is_finite() && end.is_finite()) {
                return fog;
            }
            Fog {
                by: FogBy::Depth,
                start,
                end,
                ..fog
            }
        }
    }
}

/// The pipeline's setup for the device `d`, as `setup_in` says, with
/// the view's mapping and the card that draws. All it reads besides is
/// in `MadeFrom`, or keeps the setup from being kept.
#[allow(clippy::too_many_arguments)]
fn setup_of(
    cpu: &mut Cpu,
    d: &Device,
    pass: Pass,
    version: u32,
    layout: &Layout,
    flags: u32,
    viewport: u32,
    view_map: ViewMap,
    kind: super::hal::Kind,
) -> Setup {
    let guard_band = super::hal::vertex_band(kind);
    let s = |r: u32| d.state(r);
    let mut planes = Vec::new();
    if version >= 7 {
        for (i, p) in d.planes.iter().enumerate() {
            if s(RS_CLIPPLANEENABLE) & 1 << i != 0 {
                planes.push(*p);
            }
        }
    }
    let handle = d.light_states[LIGHTSTATE_MATERIAL];
    let ramp = d.model == D3DCOLOR_MONO;
    let lighting = s(RS_LIGHTING) != 0 || flags & LIGHT_ALWAYS != 0;
    let lit = lights(version, layout, flags, lighting, handle, ramp);
    let lighting = if lit {
        let (lights, old, material) = if version >= 7 {
            let lights = d
                .lights
                .iter()
                .filter(|l| l.enabled)
                .map(|l| light7(&l.light))
                .collect();
            (lights, false, material(&d.material))
        } else {
            let lights = super::light::lights_of(cpu, viewport);
            let (world, view) = (&d.transforms[1], &d.transforms[2]);
            // Those that light as Direct3D 7's go its way, which a card can
            // take.
            let (lights, old) = match super::old_light::as_seven(&lights, world, view) {
                Some(lights) => (lights, false),
                None => (lights, true),
            };
            let m = super::material::of_handle(cpu, d, handle).unwrap_or_default();
            (lights, old, m)
        };
        let a = pipeline::rgba(s(RS_AMBIENT));
        Some(Lighting {
            lights,
            material,
            ambient: [a[0], a[1], a[2], 0.0],
            specular: highlights(version, s(RS_SPECULARENABLE), material.power),
            local_viewer: s(RS_LOCALVIEWER) != 0,
            color_vertex: s(RS_COLORVERTEX) != 0,
            sources: [
                s(RS_DIFFUSEMATERIALSOURCE),
                s(RS_SPECULARMATERIALSOURCE),
                s(RS_AMBIENTMATERIALSOURCE),
                s(RS_EMISSIVEMATERIALSOURCE),
            ],
            old,
        })
    } else {
        None
    };
    // A draw with table fog doesn't use the vertices' factors, and
    // execute buffers and ProcessVertices never go to the card.
    let card = pass == Pass::Draw && super::hal::transforms(kind);
    let fog = vertex_fog(d, version)
        .filter(|_| !layout.rhw && s(RS_FOGTABLEMODE) == pipeline::FOG_NONE)
        .map(|fog| {
            if card {
                on_card(fog, &d.transforms[3])
            } else {
                fog
            }
        });
    Setup {
        world: d.transforms[1],
        view: d.transforms[2],
        projection: d.transforms[3],
        view_map,
        planes,
        lighting,
        // `kept_setup` fills it in.
        own_lights: false,
        fog,
        // Direct3D 7 has a state for it and passes over the flag. The
        // versions before have the flag and pass over the state
        // (`fixtures/probe-d3d-clip-status/`).
        clip: match version {
            ..7 => flags & D3DDP_DONOTCLIP == 0,
            _ => s(RS_CLIPPING) != 0,
        },
        guard_band,
        // Not with the switch that the version passes over for `clip`:
        // Windows draws them at a depth of 2 with clipping on too (`pixels`
        // in the probe, with the depth test off).
        tl_depth_cut: !super::hal::transforms(kind)
            && match version {
                ..7 => s(RS_CLIPPING) != 0,
                _ => flags & D3DDP_DONOTCLIP == 0,
            },
        // Both host renderers consume the same Voodoo vertices.
        // Leave the guard band alone for draws without a texture.
        affine: if d.version < 7
            && !d.opengl
            && s(RS_TEXTUREPERSPECTIVE) == 0
            && super::hal::is_voodoo3(cpu, kind)
            && s(RS_FILLMODE) == 3 // D3DFILL_SOLID
            && layout.textures == 1
            && layout.tex[0].1 == 2
            && d.stage(0, TSS_TEXCOORDINDEX) == 0
            && super::hal::voodoo::affine_texture(d)
        {
            match version {
                1 => Some(pipeline::Affine::Buffered),
                3 => Some(pipeline::Affine::Viewport),
                _ => None,
            }
        } else {
            None
        },
        local_viewer: s(RS_LOCALVIEWER) != 0,
        cull: s(RS_CULLMODE),
        fill: s(RS_FILLMODE),
        vertex_bias: match kind {
            super::hal::Kind::ToadForce if draws_edges(s(RS_FILLMODE)) => {
                super::hal::toadforce::edge_bias(cpu, d)
            }
            super::hal::Kind::Voodoo => super::hal::voodoo::vertex_bias(d),
            _ => (0.0, 0.0),
        },
        shade: s(RS_SHADEMODE),
        coords: std::array::from_fn(|stage| {
            let stage = stage as u32;
            pipeline::Coord::of(
                d.stage(stage, TSS_TEXCOORDINDEX),
                d.stage(stage, TSS_TEXTURETRANSFORMFLAGS),
                &d.transforms[16 + stage as usize],
            )
        }),
        normalize: s(RS_NORMALIZENORMALS) != 0,
        screen_stages: (d.tmus as usize).min(pipeline::SCREEN_STAGES),
        // ProcessVertices asks for all eight (`Setup::for_sets`).
        every_slot: false,
        blend: vertex_blend(d, version, layout),
        wrap: d.wrap(version),
    }
}

/// Whether D3DRENDERSTATE_FILLMODE's value `fill` draws a triangle as its
/// corners or its edges. Every other value fills it, 0 too.
fn draws_edges(fill: u32) -> bool {
    matches!(fill, pipeline::FILL_POINT | pipeline::FILL_WIREFRAME)
}

/// Whether a lit draw through an interface of Direct3D `version` with
/// D3DRENDERSTATE_SPECULARENABLE `enable` and a material of `power`
/// has highlights. IDirect3DDevice3 and Direct3D 7 give a material whose
/// power is 0.001 or less none, in draws and in ProcessVertices
/// (fixtures/probe-d3d7-process-vertices), where Direct3D 8 raises to the
/// power as it is, and a power of 0 gives the whole highlight. The
/// interfaces before IDirect3DDevice3 weren't probed and are taken as
/// Direct3D 8. Once Direct3D 7 has lit with a higher power it goes on with
/// that one for such a material, which isn't done here.
fn highlights(version: u32, enable: u32, power: f32) -> bool {
    enable != 0 && (!matches!(version, 3 | 7) || power > 0.001)
}

/// D3DRENDERSTATE_VERTEXBLEND.
const RS_VERTEXBLEND: u32 = 151;

/// How Direct3D 7 blends vertices of `layout`, if the device `d` does:
/// D3DRENDERSTATE_VERTEXBLEND of D3DVBLEND_1WEIGHT to 3WEIGHTS (1 to 3)
/// weighs a vertex of D3DFVF_XYZB1 to XYZB5 through the world matrices
/// D3DTRANSFORMSTATE_WORLD and WORLD1 to WORLD3, one more than the
/// weights the state counts. Direct3D 8 says how its device blends
/// after the setup is made (`draw_blended`).
fn vertex_blend(d: &Device, version: u32, layout: &Layout) -> Option<Blend> {
    let count = d.state(RS_VERTEXBLEND);
    if version != 7 || layout.rhw || layout.weights == 0 || !(1..=3).contains(&count) {
        return None;
    }
    // D3DTRANSFORMSTATE_WORLD is 1, and WORLD1 to WORLD3 are 4 to 6.
    let matrices = [1, 4, 5, 6].map(|t| d.transforms[t]).to_vec();
    Some(Blend::Weights {
        count: count as usize,
        indexed: false,
        matrices,
    })
}

/// How the vertices of a draw or of ProcessVertices count in the clip
/// status (`clip_status`), as `fixtures/probe-d3d-clip-status/` shows.
#[derive(Clone, Copy)]
pub enum Counted {
    /// As those that DrawPrimitive and its kin draw with these D3DDP_
    /// flags, in the order of indices or as they are.
    Drawn { flags: u32, indexed: bool },
    /// The transformed vertices of a vertex buffer, drawn with these
    /// flags. ProcessVertices counted them if the program asked it to, and
    /// the draw adds to the extents alone, the corners of what it cuts of
    /// those that ProcessVertices clipped.
    Buffered(u32),
    /// As ProcessVertices does: the status with D3DVOP_CLIP, and the
    /// extents with D3DVOP_EXTENTS.
    Processed { status: bool, extents: bool },
}

/// A draw's range of vertices: decoded already, or still the bytes of
/// the program's buffer, of which a draw that uses few (`Sparse`)
/// decodes only those.
#[derive(Clone, Copy)]
pub(super) enum Range<'a> {
    Read(&'a [Vertex]),
    Bytes(&'a [u8], &'a Layout),
}

impl Range<'_> {
    pub(super) fn len(&self) -> usize {
        match self {
            Range::Read(v) => v.len(),
            Range::Bytes(b, layout) => b.len() / layout.size.max(1) as usize,
        }
    }

    /// The vertex at `i`.
    fn get(&self, i: usize) -> Vertex {
        match self {
            Range::Read(v) => v[i],
            Range::Bytes(b, layout) => {
                let size = layout.size.max(1) as usize;
                layout.read(&b[i * size..(i + 1) * size])
            }
        }
    }

    /// The x, y and z of the vertex at `i`, the rest of it not decoded.
    #[cfg(test)]
    fn position(&self, i: usize) -> [f32; 3] {
        match self {
            Range::Read(v) => {
                let [x, y, z, _] = v[i].position;
                [x, y, z]
            }
            Range::Bytes(b, layout) => {
                let size = layout.size.max(1) as usize;
                Layout::position(&b[i * size..(i + 1) * size])
            }
        }
    }

    /// Where all of them are on the screen, transformed vertices, for a
    /// draw into `view`.
    fn on_screen(&self, view: Option<[f32; 4]>) -> OnScreen {
        match self {
            Range::Read(v) => OnScreen::of(view, || {
                v.iter().map(|v| {
                    let [x, y, z, _] = v.position;
                    [x, y, z]
                })
            }),
            Range::Bytes(b, layout) => OnScreen::of(view, || {
                b.chunks_exact(layout.size.max(1) as usize)
                    .map(Layout::position)
            }),
        }
    }

    /// All of them.
    fn all(&self) -> Cow<'_, [Vertex]> {
        match self {
            Range::Read(v) => Cow::Borrowed(v),
            Range::Bytes(..) => (0..self.len()).map(|i| self.get(i)).collect(),
        }
    }
}

/// The positions of the vertices of `size` bytes that `pages` has.
fn positions<'a>(
    pages: &'a GuestPages,
    ram: &'a [u8],
    size: usize,
    count: usize,
) -> impl Iterator<Item = [f32; 3]> + 'a {
    let mut next = 0;
    // The vertices that are in one piece in RAM, and the one after them
    // that isn't.
    let parts = std::iter::from_fn(move || {
        (next < count).then(|| {
            let run = pages.run(ram, next * size);
            let whole = run.len() / size;
            next += whole;
            let split = (next < count).then(|| {
                let mut bytes = [0; 12];
                pages.read(ram, next * size, &mut bytes);
                next += 1;
                Layout::position(&bytes)
            });
            (&run[..whole * size], split)
        })
    });
    parts
        .flat_map(move |(whole, split)| whole.chunks_exact(size).map(Layout::position).chain(split))
}

/// The extents of a draw's transformed vertices.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct OnScreen {
    /// Of all of them.
    all: Option<[f32; 4]>,
    /// Of those in the viewport, or of all where the draw doesn't leave
    /// the others out.
    inside: Option<[f32; 4]>,
}

impl OnScreen {
    /// Of the vertices at the `positions`. With `view` the draw leaves
    /// out those outside of that viewport, and they are gone through
    /// again if there are any.
    fn of<I: Iterator<Item = [f32; 3]>>(
        view: Option<[f32; 4]>,
        positions: impl Fn() -> I,
    ) -> OnScreen {
        let all = pipeline::transformed_extents(positions());
        let inside = match view {
            Some(view) if clip_status::screen_codes(all, view).1 != 0 => {
                pipeline::transformed_extents(
                    positions().filter(|p| clip_status::on_screen(view, p[0], p[1])),
                )
            }
            _ => all,
        };
        OnScreen { all, inside }
    }
}

/// What the vertices of a draw's range add to the clip status beyond
/// the ones its primitives use.
enum Rest<'a> {
    Unused(Unused<'a>),
    /// Of a draw of transformed vertices: `count` it doesn't use, and
    /// where all of its range is on the screen, if it counts.
    Transformed {
        count: usize,
        on_screen: OnScreen,
    },
}

impl Rest<'_> {
    fn count(&self) -> usize {
        match self {
            Rest::Unused(u) => u.count,
            Rest::Transformed { count, .. } => *count,
        }
    }
}

/// The vertices of a draw's range that none of its primitives uses
/// (`Sparse`), which count as the others do.
struct Unused<'a> {
    vertices: Range<'a>,
    /// Whether they are transformed already. A draw with fewer indices
    /// than a triangle has uses no vertex, so its used ones can't tell.
    rhw: bool,
    used: &'a [bool],
    count: usize,
}

/// What a draw takes the clip status's changes from.
#[derive(Clone, Copy)]
struct Counting {
    /// Whether the status changes, and whether the vertices are clipped,
    /// without which those that Direct3D transforms count as inside, and
    /// transformed ones only in the extents.
    status: bool,
    clip: bool,
    /// Whether the extents grow, and the clip codes of the vertices left
    /// out of them then.
    extents: Option<u32>,
}

/// How the draw or ProcessVertices with `setup`, whose vertices are
/// `counted`, changes the clip status of the device `id`. None where it
/// doesn't: so too while no program has asked for it
/// (`Device::keeps_clip_status`).
fn counting(cpu: &mut Cpu, id: u32, setup: &Setup, counted: Counted) -> Option<Counting> {
    let d = get(cpu, id).filter(|d| d.keeps_clip_status())?;
    let (status, clip, extents) = match counted {
        Counted::Buffered(flags) => (false, setup.clip, d.updates_extents(flags)),
        Counted::Drawn { flags, .. } => (true, setup.clip, d.updates_extents(flags)),
        Counted::Processed { status, extents } => (status, status, extents),
    };
    let guard_band = !extents || super::hal::has_guard_band(cpu, id);
    let planes = match clip && !setup.planes.is_empty() {
        true => clip_status::PLANES,
        false => 0,
    };
    Some(Counting {
        status,
        clip,
        extents: extents.then(|| clip_status::left_out(clip, guard_band) | planes),
    })
}

impl Counting {
    /// Whether a draw's transformed vertices count, and with the viewport
    /// of `setup` if the extents leave out what is outside of it.
    fn transformed(&self, setup: &Setup) -> Option<Option<[f32; 4]>> {
        let leaves = self
            .extents
            .is_some_and(|out| out & clip_status::SIDES & !clip_status::DEPTHS != 0);
        (self.clip || self.extents.is_some()).then(|| leaves.then(|| setup.view_map.rectangle()))
    }
}

/// Count what was drawn in the device's statistics, and its vertices as
/// `counted` says in its clip status: `verts` and `rest`, of which it
/// drew the primitives `prims` of `verts`.
#[allow(clippy::too_many_arguments)]
fn account_with(
    cpu: &mut Cpu,
    id: u32,
    setup: &Setup,
    verts: &[Processed],
    prims: &[Prim],
    rest: Option<Rest>,
    drawn: pipeline::Drawn,
    counted: Counted,
) {
    let Some(d) = get(cpu, id) else {
        return;
    };
    let count = verts.len() + rest.as_ref().map_or(0, Rest::count);
    d.stats[0] = d.stats[0].wrapping_add(drawn.triangles);
    d.stats[1] = d.stats[1].wrapping_add(drawn.lines);
    d.stats[2] = d.stats[2].wrapping_add(drawn.points);
    d.stats[4] = d.stats[4].wrapping_add(count as u32);
    if count == 0 {
        return;
    }
    if matches!(
        counted,
        Counted::Drawn { .. } | Counted::Processed { status: true, .. }
    ) {
        clip_status::drew(&mut d.clip_status);
    }
    let Some(counting) = counting(cpu, id, setup, counted) else {
        return;
    };
    let Some(d) = get(cpu, id) else {
        return;
    };
    if let Counted::Buffered(_) = counted {
        if let Some(left_out) = counting.extents {
            let clipped = |v: &Processed| !v.tl && v.code & left_out != 0;
            if verts.iter().any(clipped) {
                let cut = pipeline::cut_extents(setup, verts, prims, left_out);
                clip_status::grow(&mut d.clip_status, cut);
            }
        }
        return;
    }
    let old = d.version < 7;
    let plain7 = match counted {
        Counted::Drawn { indexed: false, .. } if !old => Some(d.model == 0),
        _ => None,
    };
    let transformed = match &rest {
        Some(Rest::Transformed { .. }) => true,
        Some(Rest::Unused(u)) => u.rhw,
        None => verts.first().is_some_and(|v| v.tl),
    };
    if transformed {
        add_transformed(&mut d.clip_status, setup, verts, prims, rest, counting);
    } else {
        add_vertices(
            &mut d.clip_status,
            setup,
            verts,
            prims,
            rest,
            counting,
            old,
            plain7,
        );
    }
}

/// Count vertices that Direct3D transforms in the clip status `cs`, as
/// it does `before_7` or in 7.
///
/// `plain7` is for a draw without indices by `IDirect3DDevice7`, and says
/// whether by the HAL device. Its triangles never leave an intersection
/// bit there, and on the RGB device none where a vertex is past the near
/// or far plane or one of the user's. Its indexed draws, probed without a
/// user's plane, and all draws of the interfaces before it leave the
/// vertices' own.
#[allow(clippy::too_many_arguments)]
fn add_vertices(
    cs: &mut ClipStatus,
    setup: &Setup,
    verts: &[Processed],
    prims: &[Prim],
    rest: Option<Rest>,
    counting: Counting,
    before_7: bool,
    plain7: Option<bool>,
) {
    let ((intersection, union), extents) = clip_codes(setup, verts, rest, counting.extents);
    if counting.status {
        let codes = match counting.clip {
            true => (intersection, union),
            false => (0, 0),
        };
        clip_status::add_codes(cs, codes);
        let deep = codes.1 & (clip_status::DEPTHS | clip_status::PLANES) != 0;
        if plain7.is_some_and(|hal| hal || deep)
            && matches!(prims.first(), Some(Prim::Triangle(..)))
        {
            clip_status::no_intersection(cs);
        }
    }
    let Some(left_out) = counting.extents else {
        return;
    };
    let cut = match union & left_out != 0 {
        true => pipeline::cut_extents(setup, verts, prims, left_out),
        false => None,
    };
    let view = setup.view_map.rectangle();
    clip_status::grow(cs, extents);
    // Direct3D 7 widens the rectangle by what a cut leaves too.
    if before_7 {
        clip_status::widen(cs, view);
        clip_status::grow(cs, cut);
    } else {
        clip_status::grow(cs, cut);
        clip_status::widen(cs, view);
    }
}

/// Count a draw's transformed vertices in the clip status `cs`.
fn add_transformed(
    cs: &mut ClipStatus,
    setup: &Setup,
    verts: &[Processed],
    prims: &[Prim],
    rest: Option<Rest>,
    counting: Counting,
) {
    let Some(left_out) = counting.transformed(setup) else {
        return;
    };
    let on_screen = match rest {
        Some(Rest::Transformed { on_screen, .. }) => on_screen,
        Some(Rest::Unused(u)) => u.vertices.on_screen(left_out),
        None => OnScreen::of(left_out, || {
            verts.iter().map(|v| [v.clip[0], v.clip[1], v.clip[2]])
        }),
    };
    let view = setup.view_map.rectangle();
    let codes = clip_status::screen_codes(on_screen.all, view);
    if counting.clip {
        clip_status::add_codes(cs, codes);
    }
    if counting.extents.is_some() {
        clip_status::grow(cs, on_screen.inside);
        if left_out.is_some() && codes.1 != 0 {
            let cut = pipeline::cut_extents(setup, verts, prims, clip_status::SIDES);
            clip_status::grow(cs, cut);
        }
    }
}

/// Count vertices that ProcessVertices transformed, which `counted` says
/// how to, in the device's statistics and clip status.
pub fn account_processed(
    cpu: &mut Cpu,
    id: u32,
    setup: &Setup,
    verts: &[Processed],
    counted: Counted,
) {
    let drawn = pipeline::Drawn::default();
    account_with(cpu, id, setup, verts, &[], None, drawn, counted);
}

/// The intersection and the union of the clip codes of `verts` and
/// `rest`, which Direct3D transforms, and with `left_out` their extents
/// without those with one of its codes.
fn clip_codes(
    setup: &Setup,
    verts: &[Processed],
    rest: Option<Rest>,
    left_out: Option<u32>,
) -> ((u32, u32), Option<[f32; 4]>) {
    let mut codes = (!verts.is_empty()).then(|| pipeline::clip_union(verts));
    let mut extents = left_out.and_then(|codes| pipeline::extents(setup, verts, codes));
    if let Some(Rest::Unused(u)) = rest {
        let _profile = crate::profile::zone(crate::profile::Zone::D3dVertices);
        let vertices = (0..u.used.len())
            .filter(|&k| !u.used[k])
            .map(|k| u.vertices.get(k));
        if let Some((i, un, e)) = pipeline::clip_of(setup, vertices, left_out) {
            codes = Some(match codes {
                None => (i, un),
                Some((ci, cu)) => (ci & i, cu | un),
            });
            extents = pipeline::merge_extents(extents, e);
        }
    }
    (codes.unwrap_or((0, 0)), extents)
}

/// What `ClipStatusBench` measures (`win32::clip_status_bench`): what a
/// draw of some of the `count` transformed vertices that `pages` has in
/// `ram` adds to the clip status (`draw_in_place`), as its extents.
pub(in crate::win32) fn count_in_place(
    setup: &Setup,
    pages: &GuestPages,
    ram: &[u8],
    layout: &Layout,
    count: usize,
) -> Option<[f32; 4]> {
    let mut cs = clip_status::NEW;
    let rest = Rest::Transformed {
        count,
        on_screen: OnScreen::of(None, || positions(pages, ram, layout.size as usize, count)),
    };
    let counting = Counting {
        status: true,
        clip: true,
        extents: Some(clip_status::DEPTHS),
    };
    add_transformed(&mut cs, setup, &[], &[], Some(rest), counting);
    Some([cs[2], cs[3], cs[4], cs[5]].map(f32::from_bits))
}

/// Draw `kind` primitives of `vertices` (in the order `order`, or as
/// they are) with the device `id`.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    cpu: &mut Cpu,
    id: u32,
    version: u32,
    layout: &Layout,
    kind: u32,
    vertices: &[Vertex],
    order: Option<&[u32]>,
    flags: u32,
) -> Result<(), u32> {
    draw_blended(cpu, id, version, layout, kind, vertices, order, flags, None, &[])
}

/// Draw as `draw` does, the vertices blended as `blend` says. `clipped`
/// holds the positions Direct3D 8's ProcessVertices kept, indexed by
/// their place in `vertices`.
#[allow(clippy::too_many_arguments)]
pub fn draw_blended(
    cpu: &mut Cpu,
    id: u32,
    version: u32,
    layout: &Layout,
    kind: u32,
    vertices: &[Vertex],
    order: Option<&[u32]>,
    flags: u32,
    blend: Option<Blend>,
    clipped: &[(usize, Clipped)],
) -> Result<(), u32> {
    let vertices = Range::Read(vertices);
    draw_range(cpu, id, version, layout, kind, vertices, order, flags, blend, clipped)
}

/// `draw_blended` for vertices that are read or still the program's
/// bytes: a card that transforms them takes them straight from those.
#[allow(clippy::too_many_arguments)]
fn draw_range(
    cpu: &mut Cpu,
    id: u32,
    version: u32,
    layout: &Layout,
    kind: u32,
    vertices: Range,
    order: Option<&[u32]>,
    flags: u32,
    blend: Option<Blend>,
    clipped: &[(usize, Clipped)],
) -> Result<(), u32> {
    check_kind(kind)?;
    // One setup for the card and the pipeline both: making it records
    // the draw in a 3D trace.
    let Some(mut setup) = setup(cpu, Pass::Draw, id, version, layout, flags) else {
        return Err(DDERR_INVALIDPARAMS);
    };
    let n = order.map_or(vertices.len(), <[u32]>::len);
    count_given(cpu, id, kind, n);
    if blend.is_some() {
        Arc::make_mut(&mut setup).blend = blend;
    }
    // A card that transforms blends between its world matrices too,
    // and leaves the pipeline the blending it doesn't have.
    if !layout.rhw && draw_on_card(cpu, id, &setup, layout, kind, vertices, order) {
        return Ok(());
    }
    let prims = primitives(kind, order, vertices.len())?;
    let clip = (setup.clip && !clipped.is_empty()).then_some(Clip::D3d8(clipped));
    let vertices = vertices.all();
    let range = Range::Read(&vertices);
    let sparse = Sparse::of(&prims, range.len());
    let indexed = order.is_some();
    let counted = Counted::Drawn { flags, indexed };
    draw_set_up(
        cpu, id, &mut setup, layout, range, clip, &prims, sparse, counted,
    );
    Ok(())
}

/// Count the triangles that a draw of `n` vertices as `kind` gives the
/// device `id` (`Device::given`).
fn count_given(cpu: &mut Cpu, id: u32, kind: u32, n: usize) {
    let triangles = match kind {
        pipeline::POINTLIST | pipeline::LINELIST | pipeline::LINESTRIP => return,
        pipeline::TRIANGLELIST => n / 3,
        _ => n.saturating_sub(2),
    };
    if let Some(d) = get(cpu, id) {
        *d.given = d.given.wrapping_add(triangles as u32);
    }
}

/// Draw `kind` primitives of the vertices of `layout` at `from` in the
/// program's memory with the device `id`, as `draw` draws them once
/// they are read.
///
/// Transformed vertices go from there to a card that takes them so
/// (`hal::draw_screen`), which most draws of them do: the pipeline has
/// nothing to work out for a triangle that needs no cutting. The
/// others, and every draw of vertices to transform, are drawn by
/// `draw`'s path. It decodes the latter's bytes only where the card
/// doesn't transform them.
#[allow(clippy::too_many_arguments)]
fn draw_from(
    cpu: &mut Cpu,
    id: u32,
    version: u32,
    layout: &Layout,
    kind: u32,
    from: &Source,
    flags: u32,
    buffered: bool,
) -> Result<(), u32> {
    vertices_there(cpu, from.at, layout, from.count)?;
    if let Some((at, count)) = from.indices {
        indices_there(cpu, at, count)?;
    }
    if !layout.rhw {
        let mut room = std::mem::take(&mut state(cpu).draw_room);
        room.read(cpu, layout, from);
        let vertices = Range::Bytes(&room.vertices, layout);
        let order = from.indices.map(|_| &room.order[..]);
        let drawn =
            draw_range(cpu, id, version, layout, kind, vertices, order, flags, None, &[]);
        state(cpu).draw_room = room.kept();
        return drawn;
    }
    check_kind(kind)?;
    let Some(mut setup) = setup(cpu, Pass::Draw, id, version, layout, flags) else {
        return Err(DDERR_INVALIDPARAMS);
    };
    let n = from.indices.map_or(from.count, |(_, count)| count);
    count_given(cpu, id, kind, n as usize);
    if buffered && setup.affine.is_some() {
        Arc::make_mut(&mut setup).affine = Some(pipeline::Affine::Buffered);
    }
    let drawn = {
        let _profile = crate::profile::zone(crate::profile::Zone::D3dDraw);
        super::device::lend(cpu, id, |cpu, d| {
            super::hal::draw_screen(cpu, d, &setup, layout, kind, from)
        })
        .flatten()
    };
    if let Some(triangles) = drawn {
        let Some(d) = get(cpu, id) else {
            return Ok(());
        };
        d.stats[0] = d.stats[0].wrapping_add(triangles);
        d.stats[4] = d.stats[4].wrapping_add(from.count);
        if !buffered {
            clip_status::drew(&mut d.clip_status);
        }
        // The target's pixels changed, for a texture made of it.
        let target = d.target;
        super::super::surface::changed(cpu, target);
        return Ok(());
    }
    let order = from.indices.map(|(at, count)| indices_at(cpu, at, count));
    let count = from.count as usize;
    let prims = primitives(kind, order.as_deref(), count)?;
    let sparse = Sparse::of(&prims, count);
    let counted = match buffered {
        true => Counted::Buffered(flags),
        false => Counted::Drawn {
            flags,
            indexed: from.indices.is_some(),
        },
    };
    if let Some(sparse) = &sparse
        && draw_in_place(cpu, id, &mut setup, layout, from, &prims, sparse, counted)
    {
        return Ok(());
    }
    // Read as bytes: a draw that uses few of them decodes only those.
    let bytes = read_bytes(cpu, from.at, layout.size * from.count);
    let range = Range::Bytes(&bytes, layout);
    draw_set_up(
        cpu, id, &mut setup, layout, range, None, &prims, sparse, counted,
    );
    Ok(())
}

/// What the vertices and indices of draws are read into, kept from one
/// to the next for its room.
#[derive(Clone, Debug, Default)]
pub struct Room {
    vertices: Vec<u8>,
    /// The indices as the program has them, and as numbers.
    indices: Vec<u8>,
    order: Vec<u32>,
}

impl Room {
    /// The vertices of `layout` and the indices at `from`, which the
    /// caller has probed, so they are read without probing again.
    fn read(&mut self, cpu: &mut Cpu, layout: &Layout, from: &Source) {
        let mut bytes = |to: &mut Vec<u8>, at: u32, len: u32| {
            to.clear();
            to.resize(len as usize, 0);
            cpu.bus.guest_read_bytes(at, to);
        };
        bytes(&mut self.vertices, from.at, layout.size * from.count);
        self.order.clear();
        if let Some((at, count)) = from.indices {
            bytes(&mut self.indices, at, 2 * count);
            let indices = self.indices.as_chunks::<2>().0.iter();
            self.order
                .extend(indices.map(|b| u16::from_le_bytes(*b) as u32));
        }
    }

    /// The room for the next draw: none of a rare large one's, which can
    /// have 16 MB of vertices.
    fn kept(self) -> Room {
        const MOST: usize = 1 << 20;
        let sizes = [
            self.vertices.capacity(),
            self.indices.capacity(),
            4 * self.order.capacity(),
        ];
        match sizes.iter().all(|&size| size <= MOST) {
            true => self,
            false => Room::default(),
        }
    }
}

/// Draw `prims`, which use few of the transformed vertices at `from`
/// (`sparse`), if all of those are in plain RAM: only the vertices used
/// are read, and the others are looked through where they are for the
/// clip status, if the program asked for it. (Project IGI draws a few
/// dozen triangles of ranges of 15,000 vertices.) False, with nothing
/// done, where some of them are elsewhere.
#[allow(clippy::too_many_arguments)]
fn draw_in_place(
    cpu: &mut Cpu,
    id: u32,
    setup: &mut Arc<Setup>,
    layout: &Layout,
    from: &Source,
    prims: &[Prim],
    sparse: &Sparse,
    counted: Counted,
) -> bool {
    let (size, count) = (layout.size as usize, from.count as usize);
    let Some(pages) = cpu.bus.guest_ram_pages(from.at, size * count) else {
        return false;
    };
    setup.restrict_affine(prims);
    // A buffer's vertices that ProcessVertices didn't clip, which come here,
    // add nothing.
    let wants = match counted {
        Counted::Buffered(_) => None,
        _ => counting(cpu, id, setup, counted).and_then(|c| c.transformed(setup)),
    };
    let (processed, on_screen) = {
        let _profile = crate::profile::zone(crate::profile::Zone::D3dVertices);
        let ram = cpu.bus.ram();
        let mut bytes = vec![0; size];
        let kept: Vec<Vertex> = sparse
            .kept
            .iter()
            .map(|&i| {
                pages.read(ram, i * size, &mut bytes);
                layout.read(&bytes)
            })
            .collect();
        let on_screen = wants
            .map(|view| OnScreen::of(view, || positions(&pages, ram, size, count)))
            .unwrap_or_default();
        (pipeline::process(setup, &kept, layout), on_screen)
    };
    let drawn = rasterize(cpu, id, setup, &processed, &sparse.prims);
    let rest = Rest::Transformed {
        count: count - processed.len(),
        on_screen,
    };
    let prims = &sparse.prims;
    account_with(
        cpu,
        id,
        setup,
        &processed,
        prims,
        Some(rest),
        drawn,
        counted,
    );
    true
}

/// Draw on a card that transforms and lights vertices itself, which
/// gets them as the program gave them. False when the device's card
/// doesn't, or can't for this draw (`hal::draw_geometry`).
fn draw_on_card(
    cpu: &mut Cpu,
    id: u32,
    setup: &Setup,
    layout: &Layout,
    kind: u32,
    vertices: Range,
    order: Option<&[u32]>,
) -> bool {
    let drawn = super::device::lend(cpu, id, |cpu, d| {
        // A program that asks for the clip status or the extents gets
        // them from the pipeline's vertices.
        d.clip_status[0] == 0
            && super::hal::draw_geometry(cpu, d, setup, layout, vertices, kind, order)
    });
    if drawn != Some(true) {
        return false;
    }
    let n = order.map_or(vertices.len(), |o| o.len()) as u32;
    let Some(d) = get(cpu, id) else {
        return true;
    };
    let (stat, primitives) = match kind {
        pipeline::POINTLIST => (2, n),
        pipeline::LINELIST => (1, n / 2),
        pipeline::LINESTRIP => (1, n.saturating_sub(1)),
        pipeline::TRIANGLELIST => (0, n / 3),
        _ => (0, n.saturating_sub(2)),
    };
    d.stats[stat] = d.stats[stat].wrapping_add(primitives);
    d.stats[4] = d.stats[4].wrapping_add(vertices.len() as u32);
    clip_status::drew(&mut d.clip_status);
    // The target's pixels changed, for a texture made of it.
    let target = d.target;
    super::super::surface::changed(cpu, target);
    true
}

/// Draw OpenGL's primitives `lists` of the `count` vertices `packed`,
/// which are in the card's layout for `layout`, with the device `id`
/// on a card that transforms and lights vertices itself, with OpenGL's
/// lights and materials `gl` (`hal::draw_gl`). False, with nothing
/// drawn, when the device's card doesn't or can't.
pub fn draw_gl(
    cpu: &mut Cpu,
    id: u32,
    layout: &Layout,
    packed: &[u32],
    count: u32,
    gl: &super::hal::Gl,
    lists: &[(u32, Vec<u32>)],
) -> bool {
    let made = {
        let _profile = crate::profile::zone(crate::profile::Zone::D3dSetup);
        setup(cpu, Pass::Draw, id, 8, layout, 0)
    };
    let Some(setup) = made else {
        return false;
    };
    let drawn = {
        let _profile = crate::profile::zone(crate::profile::Zone::D3dDraw);
        super::device::lend(cpu, id, |cpu, d| {
            super::hal::draw_gl(cpu, d, &setup, gl, layout, packed, lists)
        })
    };
    if drawn != Some(true) {
        return false;
    }
    let Some(d) = get(cpu, id) else {
        return true;
    };
    for (kind, order) in lists {
        let n = order.len() as u32;
        let (stat, primitives) = match kind {
            1 => (2, n),
            2 => (1, n / 2),
            _ => (0, n / 3),
        };
        d.stats[stat] = d.stats[stat].wrapping_add(primitives);
    }
    d.stats[4] = d.stats[4].wrapping_add(count);
    clip_status::drew(&mut d.clip_status);
    // The target's pixels changed, for a texture made of it.
    let target = d.target;
    super::super::surface::changed(cpu, target);
    true
}

/// The `kind` primitives of `count` vertices, in the order `order` or
/// as they are.
fn primitives(kind: u32, order: Option<&[u32]>, count: usize) -> Result<Vec<Prim>, u32> {
    check_kind(kind)?;
    let all: Vec<u32>;
    let order = match order {
        Some(o) => o,
        None => {
            all = (0..count as u32).collect();
            &all
        }
    };
    pipeline::assemble(kind, order).ok_or(D3DERR_INVALIDPRIMITIVETYPE)
}

/// Draw the primitives `prims` of `vertices` with the device `id`: for
/// a caller that assembles its primitives itself, such as OpenGL, whose
/// primitives take their flat colors from other vertices than
/// Direct3D's.
pub fn draw_prims(
    cpu: &mut Cpu,
    id: u32,
    version: u32,
    layout: &Layout,
    vertices: &[Vertex],
    prims: &[Prim],
    flags: u32,
) -> Result<(), u32> {
    draw_clipped(cpu, id, version, layout, vertices, None, prims, flags, None)
}

/// Draw the primitives `prims` of `vertices`, and with `clip` what
/// ProcessVertices kept of each it clipped (`VertexBuffer::clipped`). A
/// vertex is drawn from its clip coordinates only while the viewport
/// puts them where the buffer has it; after a change of viewport, or
/// once the program wrote over it, it is drawn where the buffer says,
/// as before, and a primitive that mixes the two is clipped as
/// `pipeline::one_kind` says. The vertices are blended as `blend` says.
#[allow(clippy::too_many_arguments)]
fn draw_clipped(
    cpu: &mut Cpu,
    id: u32,
    version: u32,
    layout: &Layout,
    vertices: &[Vertex],
    clip: Option<&[Option<Clipped>]>,
    prims: &[Prim],
    flags: u32,
    blend: Option<Blend>,
) -> Result<(), u32> {
    let made = {
        let _profile = crate::profile::zone(crate::profile::Zone::D3dSetup);
        setup(cpu, Pass::Draw, id, version, layout, flags)
    };
    let Some(mut setup) = made else {
        return Err(DDERR_INVALIDPARAMS);
    };
    if blend.is_some() {
        Arc::make_mut(&mut setup).blend = blend;
    }
    if clip.is_some() && setup.affine.is_some() {
        Arc::make_mut(&mut setup).affine = Some(pipeline::Affine::Buffered);
    }
    let sparse = clip
        .is_none()
        .then(|| Sparse::of(prims, vertices.len()))
        .flatten();
    let vertices = Range::Read(vertices);
    let counted = match clip {
        Some(_) => Counted::Buffered(flags),
        None => Counted::Drawn {
            flags,
            indexed: true,
        },
    };
    let clip = clip.map(Clip::D3d7);
    draw_set_up(
        cpu, id, &mut setup, layout, vertices, clip, prims, sparse, counted,
    );
    Ok(())
}

#[derive(Clone, Copy)]
enum Clip<'a> {
    D3d7(&'a [Option<Clipped>]),
    D3d8(&'a [(usize, Clipped)]),
}

/// `draw_clipped` with the pipeline's setup made already, of the
/// vertices `range`, over only those of `sparse` if the draw has one:
/// `Sparse::of`, but none with Direct3D 7's clip coordinates.
#[allow(clippy::too_many_arguments)]
fn draw_set_up(
    cpu: &mut Cpu,
    id: u32,
    setup: &mut Arc<Setup>,
    layout: &Layout,
    range: Range,
    clip: Option<Clip<'_>>,
    prims: &[Prim],
    sparse: Option<Sparse>,
    counted: Counted,
) {
    setup.restrict_affine(prims);
    if let Some(sparse) = sparse {
        let kept: Vec<Vertex> = sparse.kept.iter().map(|&i| range.get(i)).collect();
        let processed = {
            let _profile = crate::profile::zone(crate::profile::Zone::D3dVertices);
            let mut processed = pipeline::process(setup, &kept, layout);
            if let Some(Clip::D3d8(clipped)) = clip {
                for (p, &index) in processed.iter_mut().zip(&sparse.kept) {
                    if let Ok(i) = clipped.binary_search_by_key(&index, |&(i, _)| i) {
                        let c = clipped[i].1;
                        *p = pipeline::at_clip_coordinates(setup, p, c.clip, c.planes);
                    }
                }
            }
            processed
        };
        let drawn = rasterize(cpu, id, setup, &processed, &sparse.prims);
        let unused = Unused {
            vertices: range,
            rhw: layout.rhw,
            used: &sparse.used,
            count: range.len() - kept.len(),
        };
        let (prims, rest) = (&sparse.prims, Some(Rest::Unused(unused)));
        account_with(cpu, id, setup, &processed, prims, rest, drawn, counted);
        return;
    }
    let vertices = range.all();
    let vertices = &vertices[..];
    let mut processed = {
        let _profile = crate::profile::zone(crate::profile::Zone::D3dVertices);
        let mut processed = pipeline::process(setup, vertices, layout);
        if let Some(Clip::D3d8(clipped)) = clip {
            for &(i, c) in clipped {
                processed[i] =
                    pipeline::at_clip_coordinates(setup, &processed[i], c.clip, c.planes);
            }
        }
        processed
    };
    if let Some(Clip::D3d7(clip)) = clip {
        for ((p, v), c) in processed.iter_mut().zip(vertices).zip(clip) {
            if let Some(c) = c
                && setup.view_map.screen(c.clip).map(f32::to_bits) == v.position.map(f32::to_bits)
            {
                *p = pipeline::at_clip_coordinates(setup, p, c.clip, c.planes);
            }
        }
    }
    let drawn = rasterize(cpu, id, setup, &processed, prims);
    account_with(cpu, id, setup, &processed, prims, None, drawn, counted);
}

/// The primitives of a draw that uses fewer than half of its vertices,
/// over only those it uses. An indexed draw may name a range far larger
/// than its indices use: Project IGI draws a few dozen triangles of
/// ranges of 15,000 transformed vertices. Only the vertices used are
/// decoded, from the program's memory (`draw_in_place`) or a copy of the
/// range (`Range`), and go through the pipeline; the others count for
/// the clip status alone, when the program asked for it (`Rest`), as
/// Direct3D, which transforms the whole range, counts them.
struct Sparse {
    /// The places of the vertices used, in order.
    kept: Vec<usize>,
    /// Which vertices are used.
    used: Vec<bool>,
    /// The primitives, with places in `kept`.
    prims: Vec<Prim>,
}

impl Sparse {
    fn of(prims: &[Prim], count: usize) -> Option<Sparse> {
        let mut used = vec![false; count];
        let mut mark = |i: u32| {
            if let Some(u) = used.get_mut(i as usize) {
                *u = true;
            }
        };
        for prim in prims {
            match *prim {
                Prim::Point(i) => mark(i),
                Prim::Line(a, b, provoking) => [a, b, provoking].into_iter().for_each(&mut mark),
                Prim::Triangle(v, provoking, _) => {
                    v.into_iter().chain([provoking]).for_each(&mut mark)
                }
            }
        }
        // Counted first, so a draw that uses most of its vertices, as
        // most do, leaves without the lists made.
        if used.iter().filter(|&&u| u).count() * 2 >= count {
            return None;
        }
        let kept: Vec<usize> = (0..count).filter(|&i| used[i]).collect();
        // A vertex past the range stays past it, and isn't drawn.
        let mut to = vec![u32::MAX; count];
        for (new, &old) in kept.iter().enumerate() {
            to[old] = new as u32;
        }
        let at = |i: u32| to.get(i as usize).copied().unwrap_or(u32::MAX);
        let prims = prims
            .iter()
            .map(|prim| match *prim {
                Prim::Point(i) => Prim::Point(at(i)),
                Prim::Line(a, b, provoking) => Prim::Line(at(a), at(b), at(provoking)),
                Prim::Triangle(v, provoking, edges) => {
                    Prim::Triangle(v.map(at), at(provoking), edges)
                }
            })
            .collect();
        Some(Sparse { kept, used, prims })
    }
}

/// Draw `prims` of `verts` on the card, if the device can draw there,
/// or only count them.
fn rasterize(
    cpu: &mut Cpu,
    id: u32,
    setup: &Setup,
    verts: &[Processed],
    prims: &[Prim],
) -> pipeline::Drawn {
    let card = {
        let _profile = crate::profile::zone(crate::profile::Zone::D3dBind);
        super::device::lend(cpu, id, |cpu, d| super::hal::bind(cpu, d, setup)).flatten()
    };
    let _profile = crate::profile::zone(crate::profile::Zone::D3dDraw);
    match card {
        Some(card) => {
            let mut raster = super::hal::Raster::new(cpu, card);
            let drawn = pipeline::draw(setup, verts, prims, &mut raster);
            raster.finish();
            // The target's pixels changed, for a texture made of it.
            if let Some(target) = get(cpu, id).map(|d| d.target) {
                super::super::surface::changed(cpu, target);
            }
            drawn
        }
        None => pipeline::draw(setup, verts, prims, &mut pipeline::Counter::default()),
    }
}

/// Draw primitives of vertices already through the pipeline (an execute
/// buffer's, or a vertex buffer's after ProcessVertices).
pub fn draw_processed(
    cpu: &mut Cpu,
    id: u32,
    setup: &Setup,
    verts: &[Processed],
    prims: &[Prim],
) -> pipeline::Drawn {
    let drawn = rasterize(cpu, id, setup, verts, prims);
    if let Some(d) = get(cpu, id) {
        d.stats[0] = d.stats[0].wrapping_add(drawn.triangles);
        d.stats[1] = d.stats[1].wrapping_add(drawn.lines);
        d.stats[2] = d.stats[2].wrapping_add(drawn.points);
    }
    drawn
}

fn in_begin(cpu: &mut Cpu, id: u32) -> bool {
    get(cpu, id).is_some_and(|d| d.begin.is_some())
}

/// DrawPrimitive(this, type, vertex type, vertices, count, flags).
pub fn draw_primitive(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, vt, at, count, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(device_of(cpu, this));
    if in_begin(cpu, id) {
        return Some(D3DERR_INBEGIN);
    }
    let layout = hr!(vertex_format(vtable, vt));
    let from = Source {
        at,
        count,
        indices: None,
    };
    let version = version(vtable);
    hr!(draw_from(cpu, id, version, &layout, kind, &from, flags, false));
    Some(D3D_OK)
}

/// DrawIndexedPrimitive(this, type, vertex type, vertices, count,
/// indices, index count, flags).
pub fn draw_indexed_primitive(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, vt, at, count, indices, icount, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(device_of(cpu, this));
    if in_begin(cpu, id) {
        return Some(D3DERR_INBEGIN);
    }
    let layout = hr!(vertex_format(vtable, vt));
    let from = Source {
        at,
        count,
        indices: Some((indices, icount)),
    };
    let version = version(vtable);
    hr!(draw_from(cpu, id, version, &layout, kind, &from, flags, false));
    Some(D3D_OK)
}

/// The vertices of D3DDRAWPRIMITIVESTRIDEDDATA at `at`: each part of a
/// vertex from its own array, `count` of them.
pub fn read_strided_vertices(
    cpu: &mut Cpu,
    at: u32,
    layout: &Layout,
    count: u32,
) -> Result<Vec<Vertex>, u32> {
    if !probe(cpu, at, 96, false) || count > 0x10_0000 {
        return Err(DDERR_INVALIDPARAMS);
    }
    let words = read_dwords::<24>(cpu, at);
    let part = |i: usize| (words[2 * i], words[2 * i + 1]);
    let read =
        |cpu: &mut Cpu, (ptr, stride): (u32, u32), i: u32, len: u32| -> Result<Vec<u8>, u32> {
            let at = ptr.wrapping_add(stride.wrapping_mul(i));
            if !probe(cpu, at, len, false) {
                return Err(DDERR_INVALIDPARAMS);
            }
            Ok(read_bytes(cpu, at, len))
        };
    let f = |b: &[u8], i: usize| {
        f32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]])
    };
    let d = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let mut out = Vec::with_capacity(count.min(0x1_0000) as usize);
    for i in 0..count {
        let n = if layout.rhw { 4 } else { 3 };
        let p = read(cpu, part(0), i, 4 * n)?;
        let mut v = Vertex {
            position: [
                f(&p, 0),
                f(&p, 1),
                f(&p, 2),
                if layout.rhw { f(&p, 3) } else { 1.0 },
            ],
            ..Vertex::default()
        };
        if layout.normal.is_some() {
            let b = read(cpu, part(1), i, 12)?;
            v.normal = [f(&b, 0), f(&b, 1), f(&b, 2)];
        }
        if layout.diffuse.is_some() {
            v.diffuse = Some(d(&read(cpu, part(2), i, 4)?));
        }
        if layout.specular.is_some() {
            v.specular = Some(d(&read(cpu, part(3), i, 4)?));
        }
        for t in 0..layout.textures {
            let dims = layout.tex[t].1;
            let b = read(cpu, part(4 + t), i, 4 * dims)?;
            for (k, n) in v.tex[t][..dims as usize].iter_mut().enumerate() {
                *n = f(&b, k);
            }
        }
        out.push(v);
    }
    Ok(out)
}

/// DrawPrimitiveStrided(this, type, fvf, data, count, flags).
pub fn draw_primitive_strided(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, fvf, at, count, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(device_of(cpu, this));
    let layout = hr!(vertex_format(vtable, fvf));
    let vertices = hr!(read_strided_vertices(cpu, at, &layout, count));
    hr!(draw(
        cpu,
        id,
        version(vtable),
        &layout,
        kind,
        &vertices,
        None,
        flags
    ));
    Some(D3D_OK)
}

/// DrawIndexedPrimitiveStrided(this, type, fvf, data, count, indices,
/// index count, flags).
pub fn draw_indexed_primitive_strided(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, fvf, at, count, indices, icount, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(device_of(cpu, this));
    let layout = hr!(vertex_format(vtable, fvf));
    let vertices = hr!(read_strided_vertices(cpu, at, &layout, count));
    let order = hr!(read_indices(cpu, indices, icount));
    hr!(draw(
        cpu,
        id,
        version(vtable),
        &layout,
        kind,
        &vertices,
        Some(&order),
        flags
    ));
    Some(D3D_OK)
}

/// Draw `kind` primitives of the vertices `start` to `start + count`
/// of the vertex buffer `vb`, in the order of the `indices` (where
/// they are and how many) or as they are.
#[allow(clippy::too_many_arguments)]
fn draw_buffer(
    cpu: &mut Cpu,
    id: u32,
    version: u32,
    vb: u32,
    (start, count): (u32, u32),
    kind: u32,
    indices: Option<(u32, u32)>,
    flags: u32,
) -> Result<(), u32> {
    let (_, bid) = super::vertexbuffer::buffer_of(cpu, vb)?;
    let b = super::object(cpu, bid)
        .and_then(|o| o.buffer.clone())
        .ok_or(DDERR_INVALIDPARAMS)?;
    if b.locked {
        return Err(D3DERR_VERTEXBUFFERLOCKED);
    }
    let layout = Layout::of(b.fvf).ok_or(DDERR_INVALIDPARAMS)?;
    if start.checked_add(count).is_none_or(|end| end > b.count) {
        return Err(DDERR_INVALIDPARAMS);
    }
    let at = b.memory + start * layout.size;
    // ProcessVertices keeps clip coordinates only in a buffer of
    // transformed vertices, and a draw takes them only where it kept
    // some: the others draw as any draw of the program's vertices
    // does, from where they are.
    let range = start as usize..(start + count) as usize;
    let kept = layout.rhw
        && b.clipped
            .get(range.clone())
            .is_some_and(|kept| kept.iter().any(Option::is_some));
    if !kept {
        let from = Source { at, count, indices };
        return draw_from(cpu, id, version, &layout, kind, &from, flags, true);
    }
    // The transformed vertices, clipped at their clip coordinates
    // where ProcessVertices kept them.
    let vertices = read_vertices(cpu, at, &layout, count)?;
    let order = match indices {
        Some((at, count)) => Some(read_indices(cpu, at, count)?),
        None => None,
    };
    let prims = primitives(kind, order.as_deref(), vertices.len())?;
    let clip = b.clipped.get(range);
    draw_clipped(cpu, id, version, &layout, &vertices, clip, &prims, flags, None)
}

/// DrawPrimitiveVB(this, type, buffer, start, count, flags).
pub fn draw_primitive_vb(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, vb, start, count, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(device_of(cpu, this));
    let version = version(vtable);
    let range = (start, count);
    hr!(draw_buffer(cpu, id, version, vb, range, kind, None, flags));
    Some(D3D_OK)
}

/// DrawIndexedPrimitiveVB(this, type, buffer, indices, index count,
/// flags) of IDirect3DDevice3: indices into the whole buffer.
pub fn draw_indexed_primitive_vb3(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, vb, indices, icount, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(device_of(cpu, this));
    let (_, bid) = hr!(super::vertexbuffer::buffer_of(cpu, vb));
    let count = super::object(cpu, bid)
        .and_then(|o| o.buffer.as_ref().map(|b| b.count))
        .unwrap_or(0);
    let (version, order) = (version(vtable), Some((indices, icount)));
    let range = (0, count);
    hr!(draw_buffer(cpu, id, version, vb, range, kind, order, flags));
    Some(D3D_OK)
}

/// DrawIndexedPrimitiveVB(this, type, buffer, start, count, indices,
/// index count, flags) of IDirect3DDevice7: indices from `start` on.
pub fn draw_indexed_primitive_vb7(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, vb, start, count, indices, icount, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(device_of(cpu, this));
    let (version, order) = (version(vtable), Some((indices, icount)));
    let range = (start, count);
    hr!(draw_buffer(cpu, id, version, vb, range, kind, order, flags));
    Some(D3D_OK)
}

/// Begin(this, type, vertex type, flags).
pub fn begin(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, vt, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    start_begin(cpu, this, kind, vt, flags, None)
}

/// BeginIndexed(this, type, vertex type, vertices, count, flags).
pub fn begin_indexed(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, vt, at, count, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    start_begin(cpu, this, kind, vt, flags, Some((at, count)))
}

fn start_begin(
    cpu: &mut Cpu,
    this: u32,
    kind: u32,
    vt: u32,
    flags: u32,
    array: Option<(u32, u32)>,
) -> Option<u32> {
    let (vtable, id) = hr!(device_of(cpu, this));
    if in_begin(cpu, id) {
        return Some(D3DERR_INBEGIN);
    }
    hr!(check_kind(kind));
    let layout = hr!(vertex_format(vtable, vt));
    if let Some((at, count)) = array {
        let len = layout.size.saturating_mul(count);
        if count > 0 && !probe(cpu, at, len, false) {
            return Some(DDERR_INVALIDPARAMS);
        }
    }
    let (array, count) = array.unwrap_or((0, 0));
    if let Some(d) = get(cpu, id) {
        d.begin = Some(Begin {
            kind,
            fvf: layout.fvf,
            flags,
            indexed: array != 0,
            array,
            count,
            ..Begin::default()
        });
    }
    Some(D3D_OK)
}

/// Vertex(this, vertex): one more vertex of Begin's primitive.
pub fn vertex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    let Some(b) = get(cpu, id).and_then(|d| d.begin.clone()) else {
        return Some(D3DERR_NOTINBEGIN);
    };
    let size = Layout::of(b.fvf).map_or(0, |l| l.size);
    if !probe(cpu, at, size, false) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let bytes = read_bytes(cpu, at, size);
    if let Some(b) = get(cpu, id).and_then(|d| d.begin.as_mut()) {
        b.vertices.extend_from_slice(&bytes);
    }
    Some(D3D_OK)
}

/// Index(this, index): one more index of BeginIndexed's primitive.
pub fn index(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, i] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    let Some(b) = get(cpu, id).and_then(|d| d.begin.as_mut()) else {
        return Some(D3DERR_NOTINBEGIN);
    };
    b.indices.push(i & 0xFFFF);
    Some(D3D_OK)
}

/// End(this, flags): draw Begin's primitive.
pub fn end(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, _] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(device_of(cpu, this));
    let Some(b) = get(cpu, id).and_then(|d| d.begin.take()) else {
        return Some(D3DERR_NOTINBEGIN);
    };
    let Some(layout) = Layout::of(b.fvf) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vertices, order) = if b.indexed {
        let v = hr!(read_vertices(cpu, b.array, &layout, b.count));
        (v, Some(b.indices))
    } else {
        let v: Vec<Vertex> = b
            .vertices
            .chunks_exact(layout.size as usize)
            .map(|v| layout.read(v))
            .collect();
        (v, None)
    };
    if vertices.len() < pipeline::min_vertices(b.kind) && !b.indexed {
        return Some(D3D_OK);
    }
    hr!(draw(
        cpu,
        id,
        version(vtable),
        &layout,
        b.kind,
        &vertices,
        order.as_deref(),
        b.flags
    ));
    Some(D3D_OK)
}

/// D3DSTATUS_CLIPUNIONLEFT and D3DSTATUS_CLIPINTERSECTIONLEFT, shifted
/// for the other planes.
const UNION_LEFT: u32 = 0x1;
const INTERSECTION_LEFT: u32 = 0x1000;

/// Where a sphere is to a plane (normal, distance from the origin): in
/// part outside, all outside or inside (ported from Wine's in_plane).
fn in_plane(plane: u32, normal: [f32; 3], origin: f32, center: [f32; 3], radius: f32) -> u32 {
    let norm = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
    let distance =
        (origin + normal[0] * center[0] + normal[1] * center[1] + normal[2] * center[2]) / norm;
    if distance.abs() < radius {
        UNION_LEFT << plane
    } else if distance < -radius {
        (UNION_LEFT | INTERSECTION_LEFT) << plane
    } else {
        0
    }
}

/// ComputeSphereVisibility(this, centers, radii, count, flags, out):
/// for each sphere, the planes of the view volume it is in part and all
/// outside of.
pub fn compute_sphere_visibility(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, centers, radii, count, _, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    if count > 0x10_0000
        || count > 0
            && (!probe(cpu, centers, count * 12, false)
                || !probe(cpu, radii, count * 4, false)
                || !probe(cpu, out, count * 4, true))
    {
        return Some(DDERR_INVALIDPARAMS);
    }
    let Some(d) = get(cpu, id).map(|d| d.transforms.clone()) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let m = pipeline::multiply(&pipeline::multiply(&d[1], &d[2]), &d[3]);
    // m[4 * (row - 1) + (column - 1)] is _row column.
    let e = |r: usize, c: usize| m[4 * (r - 1) + (c - 1)];
    let col = |c: usize| [e(1, c), e(2, c), e(3, c)];
    let add = |a: [f32; 3], b: [f32; 3]| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let planes = [
        (add(col(4), col(1)), e(4, 4) + e(4, 1)),
        (sub(col(4), col(1)), e(4, 4) - e(4, 1)),
        (sub(col(4), col(2)), e(4, 4) - e(4, 2)),
        (add(col(4), col(2)), e(4, 4) + e(4, 2)),
        (col(3), e(4, 3)),
        (sub(col(4), col(3)), e(4, 4) - e(4, 3)),
    ];
    for i in 0..count {
        let c = read_dwords::<3>(cpu, centers + 12 * i).map(f32::from_bits);
        let r = super::read_f32(cpu, radii + 4 * i);
        let mut result = 0;
        for (j, (normal, origin)) in planes.iter().enumerate() {
            result |= in_plane(j as u32, *normal, *origin, c, r);
        }
        cpu.bus.guest_write_32(out + 4 * i, result);
    }
    Some(D3D_OK)
}

/// D3DDP_ flag of this module's own, for ProcessVertices with D3DVOP_LIGHT:
/// Direct3D 7 lights the vertices whatever D3DRENDERSTATE_LIGHTING says
/// (fixtures/probe-d3d7-process-vertices), and Direct3D 6 those without a
/// normal too (`lights`). `setup_in` takes it out of a draw's flags.
const LIGHT_ALWAYS: u32 = 0x8000_0000;

/// The version of the device interface that ProcessVertices is given.
pub fn device_version(cpu: &mut Cpu, device_iface: u32) -> Result<u32, u32> {
    let (vtable, _) = device_of(cpu, device_iface).map_err(|_| DDERR_INVALIDPARAMS)?;
    Ok(version(vtable))
}

/// The device whose state ProcessVertices uses, by its interface: its id
/// and the setup, with lighting if `lit`. With table fog on too, Direct3D
/// still writes the vertex fog's factor, which a later draw without table
/// fog takes (fixtures/probe-d3d7-process-vertices and
/// probe-d3d6-process-vertices, as for the other rules here).
/// Transforms and lights a vertex with an rhw as one without.
pub fn device_setup(
    cpu: &mut Cpu,
    device_iface: u32,
    layout: &Layout,
    lit: bool,
) -> Result<(u32, Setup), u32> {
    let (vtable, id) = device_of(cpu, device_iface).map_err(|_| DDERR_INVALIDPARAMS)?;
    let flags = if lit { LIGHT_ALWAYS } else { D3DDP_DONOTLIGHT };
    let rhw = layout.rhw;
    let layout = &Layout {
        rhw: false,
        ..*layout
    };
    let setup =
        setup(cpu, Pass::Process, id, version(vtable), layout, flags).ok_or(DDERR_INVALIDPARAMS)?;
    // A copy of its own: the kept setup stays as it was made.
    let mut setup = Arc::unwrap_or_clone(setup);
    setup.lighting = setup.lighting.filter(|_| lit);
    let old = version(vtable) < 7;
    setup.fog = get(cpu, id).and_then(|d| vertex_fog(d, version(vtable)));
    for (set, c) in setup.coords.iter_mut().enumerate() {
        if old {
            // They keep the sets whatever the stages' states say.
            *c = pipeline::Coord::set(set);
        } else if rhw {
            // A vertex with an rhw has none made for it, but its sets go
            // through the texture matrices.
            c.generate = 0;
        }
    }
    Ok((id, setup.for_sets()))
}

#[cfg(test)]
mod tests {
    use super::super::device::{RS_WRAP0, RS_WRAPU, RS_WRAPV};
    use super::*;
    use crate::savestate::{Reader, State, Writer};

    /// A ToadForce takes the bias from a triangle it fills, so the pipeline
    /// has it only for the two modes that draw edges and corners: for a
    /// number that is none of Direct3D's it would come off twice.
    #[test]
    fn only_two_fill_modes_draw_a_triangles_edges() {
        let edges = [0, 1, 2, 3, 4, u32::MAX].map(draws_edges);
        assert_eq!(edges, [false, true, true, false, false, false]);
    }

    /// Draws made from the same share one setup, and any change of what it
    /// is made from makes another. The lights and materials before
    /// Direct3D 7 change unseen, so a lit draw there keeps none.
    #[test]
    fn a_setup_is_kept_until_what_it_is_made_from_changes() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let screen = Layout::of(pipeline::FVF_TLVERTEX).unwrap();
        let lit = Layout::of(pipeline::FVF_VERTEX).unwrap();
        let mut d = Device::new(3, 0, 0, 0, 2);
        let draw = |cpu: &mut Cpu, d: &Device, layout: &Layout, flags: u32| {
            kept_setup(cpu, d, 1, Pass::Draw, 3, layout, flags, 0)
        };
        let first = draw(&mut cpu, &d, &screen, 0);
        assert!(Arc::ptr_eq(&first, &draw(&mut cpu, &d, &screen, 0)));
        assert!(!Arc::ptr_eq(&first, &draw(&mut cpu, &d, &screen, D3DDP_DONOTCLIP)));

        let before = draw(&mut cpu, &d, &screen, 0);
        d.set_state(RS_CULLMODE, pipeline::CULL_CW);
        let after = draw(&mut cpu, &d, &screen, 0);
        assert_ne!(before.cull, after.cull);
        assert_eq!(after.cull, pipeline::CULL_CW);
        // A surface changed: another format, another depth buffer, gone.
        let _ = &mut *state(&mut cpu).objects;
        assert!(!Arc::ptr_eq(&after, &draw(&mut cpu, &d, &screen, 0)));
        // Another device with the same states, another version of the
        // interface, ProcessVertices.
        let mut makes = |id, pass, version| {
            let made = kept_setup(&mut cpu, &d, id, pass, version, &screen, 0, 0);
            let first = kept_setup(&mut cpu, &d, 1, Pass::Draw, 3, &screen, 0, 0);
            !Arc::ptr_eq(&made, &first)
        };
        assert!(makes(2, Pass::Draw, 3) && makes(1, Pass::Draw, 2));
        assert!(makes(1, Pass::Process, 3) && !makes(1, Pass::Draw, 3));
        // The same device loaded from a saved state.
        let mut w = Writer::new();
        d.save(&mut w);
        let kept = draw(&mut cpu, &d, &screen, 0);
        d.load(&mut Reader::new(&w.buf)).unwrap();
        assert!(!Arc::ptr_eq(&kept, &draw(&mut cpu, &d, &screen, 0)));

        // Another layout, with nothing else changed.
        let first = draw(&mut cpu, &d, &screen, 0);
        let other = Layout::of(pipeline::FVF_LVERTEX).unwrap();
        assert!(!Arc::ptr_eq(&first, &draw(&mut cpu, &d, &other, 0)));
        // A viewport before Direct3D 7 that changes, which no stamp shows.
        let made = crate::win32::ddraw::d3d::D3dObject {
            viewport: Some(Default::default()),
            ..Default::default()
        };
        let object = crate::win32::ddraw::Object {
            d3d: Some(made),
            ..Default::default()
        };
        let view = crate::win32::ddraw::add_object(&mut cpu, object);
        let mut in_view = |area| {
            crate::win32::ddraw::d3d::viewport::set_area(&mut cpu, view, area, [1.0; 2]);
            let objects = Stamped::stamp(&state(&mut cpu).objects);
            let made = kept_setup(&mut cpu, &d, 1, Pass::Draw, 3, &other, 0, view);
            (made, objects)
        };
        let (first, objects) = in_view([0, 0, 640, 480]);
        assert!(Arc::ptr_eq(&first, &in_view([0, 0, 640, 480]).0));
        let (moved, after) = in_view([10, 0, 320, 240]);
        assert_eq!(objects, after);
        assert!(!Arc::ptr_eq(&first, &moved));

        d.light_states[LIGHTSTATE_MATERIAL] = 1;
        let first = draw(&mut cpu, &d, &lit, 0);
        assert!(first.lighting.is_some());
        assert!(!Arc::ptr_eq(&first, &draw(&mut cpu, &d, &lit, 0)));
    }

    /// A light that a card can't light with keeps the draws of its viewport
    /// off the card while it is on, whatever they are lit by. A second pass
    /// without lighting would miss the depths of the first there (#1132).
    #[test]
    fn a_light_the_card_lacks_keeps_its_viewports_draws_off_it() {
        use crate::win32::ddraw::d3d::{D3dObject, LightObject, Viewport};
        use crate::win32::ddraw::{Object, add_object};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut add = |d3d: D3dObject| {
            let object = Object {
                d3d: Some(d3d),
                ..Object::default()
            };
            add_object(&mut cpu, object)
        };
        // A white light that is on, of a D3DLIGHT (`first`) or a D3DLIGHT2.
        let mut light = |kind: u32, first: bool| {
            let mut data = [0; 19];
            (data[0], data[18]) = (kind, 1);
            data[1..5].fill(1f32.to_bits());
            add(D3dObject {
                light: Some(LightObject {
                    set: true,
                    data,
                    first: crate::savestate::Since(Some(first)),
                    ..LightObject::default()
                }),
                ..D3dObject::default()
            })
        };
        let old = light(pipeline::LIGHT_POINT, true);
        let parallel = light(pipeline::LIGHT_PARALLELPOINT, false);
        let sun = light(pipeline::LIGHT_DIRECTIONAL, false);
        let viewport = |lights: Vec<u32>| {
            add(D3dObject {
                viewport: Some(Viewport {
                    lights: lights.into_iter().map(|id| (id, 0)).collect(),
                    ..Viewport::default()
                }),
                ..D3dObject::default()
            })
        };
        let viewports = [
            vec![old],
            vec![parallel],
            vec![sun],
            vec![],
            vec![sun; 8],
            vec![sun; 9],
        ]
        .map(viewport);
        let mut d = Device::new(3, 0, 0, 0, 2);
        let own = |cpu: &mut Cpu, d: &Device| viewports.map(|v| own_lights(cpu, d, v));
        assert_eq!(own(&mut cpu, &d), [true, true, false, false, false, true]);
        // An object scaled along x.
        d.transforms[1][0] = 2.0;
        assert_eq!(own(&mut cpu, &d), [true, true, true, false, true, true]);
    }

    /// D3DRENDERSTATE_WRAPU and WRAPV are the first set's u and v
    /// bits before Direct3D 7, and no state of Direct3D 7's.
    #[test]
    fn the_legacy_wrap_states_are_the_first_sets_bits() {
        let wrap = |version: u32, pairs: &[(u32, u32)]| {
            let mut d = Device::new(version, 0, 0, 0, 2);
            for &(s, v) in pairs {
                d.set_state(s, v);
            }
            d.wrap(version)
        };
        assert_eq!(wrap(6, &[(RS_WRAPU, 1)]), [1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(wrap(6, &[(RS_WRAPV, 1)]), [2, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            wrap(6, &[(RS_WRAPU, 1), (RS_WRAP0, 8), (RS_WRAP0 + 3, 0x16)]),
            [9, 0, 0, 6, 0, 0, 0, 0]
        );
        assert_eq!(
            wrap(7, &[(RS_WRAPU, 1), (RS_WRAPV, 1), (RS_WRAP0 + 7, 3)]),
            [0, 0, 0, 0, 0, 0, 0, 3]
        );
        // A state written back to 0 takes its bits away.
        assert_eq!(wrap(6, &[(RS_WRAP0, 3), (RS_WRAP0, 0)]), [0; 8]);
    }

    /// What vertex fog goes by, as Windows 98 SE has it for each device
    /// and interface (fixtures/probe-d3d-vertex-fog).
    #[test]
    fn vertex_fog_goes_by_w_for_execute_buffers_and_direct3d_5s_hal() {
        let by = |made: u32, model: u32, version: u32, range: bool| {
            let mut d = Device::new(made, 0, 0, 0, 2);
            d.model = model;
            *d.view_set = true;
            fog_by(&d, version, range)
        };
        let (hal, rgb) = (0, 2);
        for (made, model, version) in [(1, hal, 1), (2, hal, 2), (2, hal, 1), (2, rgb, 1)] {
            for range in [false, true] {
                assert_eq!(
                    by(made, model, version, range),
                    FogBy::W,
                    "{made} {version}"
                );
            }
        }
        for (made, model, version) in [
            (2, rgb, 2),
            (3, hal, 1),
            (3, rgb, 1),
            (3, hal, 2),
            (3, hal, 3),
            (3, rgb, 3),
            (7, hal, 7),
        ] {
            assert_eq!(by(made, model, version, false), FogBy::SignedDepth);
            assert_eq!(by(made, model, version, true), FogBy::Range);
        }
        // Direct3D 8 and OpenGL.
        assert_eq!(by(8, hal, 8, false), FogBy::Depth);
    }

    /// A new Direct3D 6 device takes 0 for every vertex's z until its world
    /// or view matrix is set. Its fog starts and ends at 0, whatever the
    /// render states of table fog's range say. Direct3D 5's HAL, which fogs
    /// by w, doesn't wait, and nor does Direct3D 7, whose range is in the
    /// render states (fixtures/probe-d3d-vertex-fog).
    #[test]
    fn vertex_fog_waits_for_a_matrix_and_has_its_own_range() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let layout = Layout::of(pipeline::FVF_LVERTEX).unwrap();
        let mut fog = |version: u32, set: bool| {
            let mut d = Device::new(version, 0, 0, 0, 2);
            d.set_state(RS_FOGENABLE, 1);
            d.set_state(RS_FOGVERTEXMODE, pipeline::FOG_EXP);
            d.set_state(RS_FOGSTART, 100f32.to_bits());
            *d.view_set = set;
            let setup = kept_setup(&mut cpu, &d, 0, Pass::Draw, version, &layout, 0, 0);
            setup.fog.map(|f| (f.by, f.start, f.end))
        };
        assert_eq!(fog(3, false), Some((FogBy::Zero, 0.0, 0.0)));
        assert_eq!(fog(3, true), Some((FogBy::SignedDepth, 0.0, 0.0)));
        assert_eq!(fog(2, false), Some((FogBy::W, 0.0, 0.0)));
        assert_eq!(fog(7, false), Some((FogBy::SignedDepth, 100.0, 1.0)));
    }

    /// A ToadForce fogs the draws it transforms by the size of z. Fog by w
    /// is that with another range where w is so many times z, and stays
    /// fog by w with the camera in the projection. Execute buffers and
    /// ProcessVertices never go to the card, and fog as they do with every
    /// other card.
    #[test]
    fn a_toadforce_fogs_by_the_size_of_z_only_what_it_draws_itself() {
        use crate::video::adapter::{Adapter, VideoSetup};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let setup = VideoSetup {
            adapter: Adapter::ToadForce,
            ..Default::default()
        };
        crate::video::bios::install(&mut cpu.bus, setup);
        let layout = Layout::of(pipeline::FVF_LVERTEX).unwrap();
        // The projection's w is `z` times the depth, and `camera`.
        let mut fog = |pass: Pass, version: u32, [z, camera]: [f32; 2]| {
            let mut d = Device::new(version, 0, 0, 0, 2);
            d.set_state(RS_FOGENABLE, 1);
            d.set_state(RS_FOGVERTEXMODE, pipeline::FOG_LINEAR);
            if version < 7 {
                d.light_states[5] = 100f32.to_bits();
                d.light_states[6] = 200f32.to_bits();
            } else {
                d.set_state(RS_FOGSTART, 100f32.to_bits());
                d.set_state(RS_FOGEND, 200f32.to_bits());
            }
            (d.transforms[3][11], d.transforms[3][15]) = (z, camera);
            *d.view_set = true;
            let setup = kept_setup(&mut cpu, &d, 0, pass, version, &layout, 0, 0);
            let f = setup.fog.as_ref().unwrap();
            (f.by, f.start, f.end)
        };
        let (draw, process) = (Pass::Draw, Pass::Process);
        assert_eq!(fog(draw, 2, [1.0, 0.0]), (FogBy::Depth, 100.0, 200.0));
        assert_eq!(fog(draw, 2, [0.5, 0.0]), (FogBy::Depth, 200.0, 400.0));
        assert_eq!(fog(draw, 2, [-0.5, 0.0]), (FogBy::Depth, 200.0, 400.0));
        assert_eq!(fog(draw, 2, [1.0, -50.0]), (FogBy::W, 100.0, 200.0));
        assert_eq!(fog(draw, 2, [0.0, 1.0]), (FogBy::W, 100.0, 200.0));
        assert_eq!(fog(draw, 7, [0.5, 0.0]), (FogBy::Depth, 100.0, 200.0));
        assert_eq!(fog(process, 1, [1.0, 0.0]), (FogBy::W, 100.0, 200.0));
        assert_eq!(
            fog(process, 7, [1.0, 0.0]),
            (FogBy::SignedDepth, 100.0, 200.0)
        );
    }

    /// IDirect3DDevice3 and Direct3D 7 have no highlight for a power of
    /// 0.001 or less; the interfaces before them and Direct3D 8 have it.
    #[test]
    fn a_power_up_to_a_thousandth_has_no_highlight_in_direct3d_6_and_7() {
        assert!(highlights(7, 1, 0.0011));
        assert!(!highlights(7, 1, 0.001));
        assert!(!highlights(7, 1, 0.0));
        assert!(!highlights(7, 1, -2.0));
        assert!(!highlights(3, 1, 0.001));
        assert!(highlights(3, 1, 0.0011));
        for version in [1, 2, 8] {
            assert!(highlights(version, 1, 0.0));
        }
        assert!(!highlights(8, 0, 10.0));
    }

    /// The draws' wrap bits are worked out when a state is written, and
    /// a device that is reset or loaded from a saved state works them
    /// out again.
    #[test]
    fn a_reset_or_loaded_device_has_its_wrap_states_bits() {
        let mut d = Device::new(6, 0, 0, 0, 2);
        d.set_state(RS_WRAP0 + 2, 5);
        d.set_state(RS_WRAPV, 1);
        let mut w = Writer::new();
        d.save(&mut w);
        let mut loaded = Device::default();
        loaded.load(&mut Reader::new(&w.buf)).unwrap();
        assert_eq!(loaded.wrap(6), [2, 0, 5, 0, 0, 0, 0, 0]);
        loaded.reset_states([(RS_WRAP0 + 1, 1)]);
        assert_eq!(loaded.wrap(6), [0, 1, 0, 0, 0, 0, 0, 0]);
    }

    /// What a rasterizer is given, in order.
    #[derive(Default)]
    struct Recorder(Vec<pipeline::ScreenVertex>);

    impl pipeline::Rasterizer for Recorder {
        fn triangle(&mut self, v: &[pipeline::ScreenVertex; 3]) {
            self.0.extend(v);
        }
        fn line(&mut self, v: &[pipeline::ScreenVertex; 2]) {
            self.0.extend(v);
        }
        fn point(&mut self, v: &pipeline::ScreenVertex) {
            self.0.push(*v);
        }
    }

    /// Before Direct3D 7 a vertex with a normal is lit only while the
    /// material state names a material, and never in a draw with
    /// D3DDP_DONOTLIGHT, which Direct3D 6 honours too.
    #[test]
    fn old_devices_light_only_with_a_material_and_without_donotlight() {
        let normal = Layout::of(0x2 | 0x10 | 0x40).unwrap();
        let plain = Layout::of(0x2 | 0x40).unwrap();
        for v in [1, 2, 3] {
            let lit = |layout, flags, material| lights(v, layout, flags, true, material, false);
            assert!(!lit(&normal, 0, 0), "v{v} no material");
            assert!(lit(&normal, 0, 7), "v{v} a material");
            assert!(!lit(&normal, D3DDP_DONOTLIGHT, 7), "v{v} D3DDP_DONOTLIGHT");
            assert!(!lit(&plain, 0, 7), "v{v} no normal");
        }
        assert!(!lights(3, &normal, 0, false, 7, false), "LIGHTING off");
        // ProcessVertices with D3DVOP_LIGHT doesn't ask for a normal.
        assert!(lights(3, &plain, LIGHT_ALWAYS, true, 7, false));
        assert!(!lights(3, &plain, LIGHT_ALWAYS, true, 0, false));
        // Direct3D 7 goes by LIGHTING alone.
        assert!(lights(7, &normal, 0, true, 0, false));
        assert!(lights(7, &plain, D3DDP_DONOTLIGHT, true, 0, false));
        // The Ramp device, which the probe didn't draw on, lights as it
        // did.
        assert!(lights(2, &normal, 0, true, 0, true));
        assert!(!lights(2, &normal, D3DDP_DONOTLIGHT, true, 0, true));
        assert!(lights(3, &normal, D3DDP_DONOTLIGHT, true, 0, true));
    }

    #[test]
    fn a_draw_of_few_of_its_vertices_keeps_only_those() {
        let prims = pipeline::assemble(pipeline::TRIANGLELIST, &[5, 6, 7, 6, 7, 12]).unwrap();
        let sparse = Sparse::of(&prims, 10).unwrap();
        assert_eq!(sparse.kept, [5, 6, 7]);
        // The vertex past the range stays past it.
        assert_eq!(
            sparse.prims,
            pipeline::assemble(pipeline::TRIANGLELIST, &[0, 1, 2, 1, 2, u32::MAX]).unwrap()
        );
        assert_eq!(sparse.used.iter().filter(|&&u| u).count(), 3);
        // One that uses half or more of them goes through whole.
        let dense = pipeline::assemble(pipeline::TRIANGLELIST, &[0, 1, 2]).unwrap();
        assert!(Sparse::of(&dense, 6).is_none());
    }

    /// A draw over the vertices it uses draws the same as one over its
    /// whole range, and the vertices it doesn't use add the same clip
    /// codes and extents.
    fn a_sparse_draw_draws_as_the_whole_range(layout: &Layout, range: Range) {
        let setup = Setup {
            view_map: ViewMap::dx7(0, 0, 100, 100, 0.0, 1.0),
            ..Setup::default()
        };
        let input = range.all();
        let prims = pipeline::assemble(pipeline::TRIANGLELIST, &[9, 10, 11, 11, 10, 12]).unwrap();
        let sparse = Sparse::of(&prims, range.len()).unwrap();
        let all = pipeline::process(&setup, &input, layout);
        let kept: Vec<Vertex> = sparse.kept.iter().map(|&i| range.get(i)).collect();
        let some = pipeline::process(&setup, &kept, layout);
        let (mut a, mut b) = (Recorder::default(), Recorder::default());
        pipeline::draw(&setup, &all, &prims, &mut a);
        pipeline::draw(&setup, &some, &sparse.prims, &mut b);
        assert!(!a.0.is_empty());
        assert_eq!(a.0, b.0);
        let unused: Vec<Processed> = all
            .iter()
            .enumerate()
            .filter(|&(i, _)| !sparse.used[i])
            .map(|(_, p)| *p)
            .collect();
        let (intersection, union) = pipeline::clip_union(&unused);
        if layout.rhw {
            return;
        }
        assert_ne!(union, 0);
        let rest = (0..input.len())
            .filter(|&i| !sparse.used[i])
            .map(|i| input[i]);
        let out = clip_status::SIDES;
        assert_eq!(
            pipeline::clip_of(&setup, rest.clone(), Some(out)),
            Some((intersection, union, pipeline::extents(&setup, &unused, out)))
        );
        assert_eq!(
            pipeline::clip_of(&setup, rest, None),
            Some((intersection, union, None))
        );
        // The used and the unused together add to the clip status what
        // the whole range does, with the extents and without.
        let rest = || {
            Rest::Unused(Unused {
                vertices: range,
                rhw: layout.rhw,
                used: &sparse.used,
                count: input.len() - kept.len(),
            })
        };
        assert_eq!(
            clip_codes(&setup, &some, Some(rest()), Some(0)),
            (
                pipeline::clip_union(&all),
                pipeline::extents(&setup, &all, 0)
            )
        );
        assert_eq!(
            clip_codes(&setup, &some, Some(rest()), None),
            (pipeline::clip_union(&all), None)
        );
    }

    #[test]
    fn the_vertices_a_draw_uses_draw_as_the_whole_range_does() {
        let layout = Layout::of(pipeline::FVF_XYZ | pipeline::FVF_DIFFUSE).unwrap();
        let input: Vec<Vertex> = (0..20)
            .map(|i| Vertex {
                position: [i as f32 * 0.2 - 2.0, (i % 3) as f32 * 0.4 - 0.4, 0.5, 1.0],
                diffuse: Some(0xFF00_0000 | i * 0x0A_0B0C),
                ..Vertex::default()
            })
            .collect();
        a_sparse_draw_draws_as_the_whole_range(&layout, Range::Read(&input));
    }

    /// Transformed vertices decoded from the program's bytes: those used
    /// are decoded alone, each a whole vertex further on with its colors
    /// and texture coordinates, and those unused add no clip codes but
    /// their extents.
    #[test]
    fn the_transformed_vertices_a_draw_uses_draw_as_the_whole_range_does() {
        // D3DFVF_TLVERTEX: x, y, z, rhw, diffuse, specular, one set of
        // two texture coordinates.
        let layout = Layout::of(pipeline::FVF_TLVERTEX).unwrap();
        assert_eq!(layout.size, 32);
        let mut bytes = Vec::new();
        for i in 0..20u32 {
            let p = [i as f32 * 7.0 - 30.0, (i % 3) as f32 * 30.0 + 5.0, 0.5, 2.0];
            for f in p {
                bytes.extend_from_slice(&f.to_le_bytes());
            }
            bytes.extend_from_slice(&(0xFF00_0000 | i * 0x0A_0B0C).to_le_bytes());
            bytes.extend_from_slice(&(0xFF00_0000 | i).to_le_bytes());
            for f in [i as f32 / 16.0, 1.0 - i as f32 / 16.0] {
                bytes.extend_from_slice(&f.to_le_bytes());
            }
        }
        let range = Range::Bytes(&bytes, &layout);
        assert_eq!(range.len(), 20);
        let v = range.get(3);
        assert_eq!(v.position, [-9.0, 5.0, 0.5, 2.0]);
        assert_eq!(v.diffuse, Some(0xFF00_0000 | 3 * 0x0A_0B0C));
        assert_eq!(v.specular, Some(0xFF00_0003));
        assert_eq!(v.tex[0][..2], [0.1875, 0.8125]);
        a_sparse_draw_draws_as_the_whole_range(&layout, range);
    }

    /// Transformed vertices of which 0 and 1 are used: 1 isn't finite,
    /// nor is 3, which isn't used.
    fn transformed_range() -> (Layout, Vec<u8>) {
        let layout = Layout::of(pipeline::FVF_TLVERTEX).unwrap();
        let points = [
            [900.0, 20.0, 0.5, 1.0],
            [f32::NAN, 400.0, 0.5, 1.0],
            [-5.0, 30.0, 0.5, 1.0],
            [5000.0, 30.0, f32::INFINITY, 1.0],
            [60.0, -2.0, 0.25, 0.5],
            [30.0, 10.0, 0.25, 0.5],
        ];
        let bytes = points
            .iter()
            .flat_map(|p| p.iter().flat_map(|f| f.to_le_bytes()).chain([0; 16]))
            .collect();
        (layout, bytes)
    }

    /// The extents of transformed vertices, read from their x, y and z
    /// alone, are those `pipeline::extents` gives the vertices `process`
    /// makes of them whole: one with a coordinate that isn't finite is
    /// left out. With a viewport those outside of it are too.
    #[test]
    fn transformed_vertices_are_placed_from_their_bytes() {
        let (layout, bytes) = transformed_range();
        let range = Range::Bytes(&bytes, &layout);
        let setup = Setup::default();
        let all = pipeline::process(&setup, &range.all(), &layout);
        let whole = Some([-5.0, 900.0, -2.0, 30.0]);
        assert_eq!(pipeline::extents(&setup, &all, 0), whole);
        for range in [range, Range::Read(&range.all())] {
            let placed = range.on_screen(None);
            assert_eq!((placed.all, placed.inside), (whole, whole));
            let placed = range.on_screen(Some([0.0, 100.0, 0.0, 100.0]));
            let inside = Some([30.0, 30.0, 10.0, 10.0]);
            assert_eq!((placed.all, placed.inside), (whole, inside));
        }
        let none = Range::Bytes(&[], &layout).on_screen(None);
        assert_eq!(none, OnScreen::default());
    }

    /// The transformed vertices of a draw that uses none of them, such as
    /// DrawIndexedPrimitiveStrided with two indices, count by the
    /// viewport's sides. Put through the matrices, these two are above the
    /// view volume too.
    #[test]
    fn a_draw_that_uses_no_vertex_counts_transformed_ones_on_the_screen() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut device = Device::new(3, 0, 0, 0, 1);
        // The RGB device.
        device.model = 2;
        clip_status::keep(&mut device.clip_status);
        let d3d = crate::win32::ddraw::d3d::D3dObject {
            device: Some(device),
            ..Default::default()
        };
        let object = crate::win32::ddraw::Object {
            d3d: Some(d3d),
            ..Default::default()
        };
        let id = crate::win32::ddraw::add_object(&mut cpu, object);
        let setup = Setup {
            view_map: ViewMap::dx7(0, 0, 64, 64, 0.0, 1.0),
            clip: true,
            ..Setup::default()
        };
        let vertices = [16.0, 48.0].map(|y| Vertex {
            position: [-16.0, y, 0.5, 1.0],
            ..Vertex::default()
        });
        let rest = Rest::Unused(Unused {
            vertices: Range::Read(&vertices),
            rhw: true,
            used: &[false; 2],
            count: 2,
        });
        let (drawn, counted) = (
            pipeline::Drawn::default(),
            Counted::Drawn {
                flags: 0,
                indexed: true,
            },
        );
        account_with(&mut cpu, id, &setup, &[], &[], Some(rest), drawn, counted);
        let cs = get(&mut cpu, id).unwrap().clip_status;
        assert_eq!(cs[1], 0x0100_1001);
        let extents = [cs[2], cs[3], cs[4], cs[5]].map(f32::from_bits);
        assert_eq!(extents, [-16.0, 0.0, 16.0, 48.0]);
    }

    /// What one triangle of `corners`, counted as `counted`, leaves of the
    /// intersection bits and of an empty rectangle, by a device of the
    /// interface `version`: the HAL's or the RGB one.
    fn counted_triangle(
        version: u32,
        hal: bool,
        corners: [[f32; 3]; 3],
        counted: Counted,
    ) -> (u32, [f32; 4]) {
        const EMPTY: f32 = 1_000_000.0;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        // Its HAL device reports no guard band.
        *cpu.bus.vga.adapter = crate::video::adapter::Adapter::Voodoo3;
        let mut device = Device::new(version, 0, 0, 0, 1);
        device.model = if hal { 0 } else { 2 };
        device.set_state(crate::win32::ddraw::d3d::device::RS_EXTENTS, 1);
        let e = [EMPTY, -EMPTY, EMPTY, -EMPTY].map(f32::to_bits);
        device.clip_status = [1, 0x00FF_F000, e[0], e[1], e[2], e[3], 0, 0];
        let d3d = crate::win32::ddraw::d3d::D3dObject {
            device: Some(device),
            ..Default::default()
        };
        let object = crate::win32::ddraw::Object {
            d3d: Some(d3d),
            ..Default::default()
        };
        let id = crate::win32::ddraw::add_object(&mut cpu, object);
        let setup = Setup {
            view_map: ViewMap::dx7(0, 0, 64, 64, 0.0, 1.0),
            clip: true,
            ..Setup::default()
        };
        let vertices = corners.map(|[x, y, z]| Vertex {
            position: [x, y, z, 1.0],
            ..Vertex::default()
        });
        let layout = Layout::of(pipeline::FVF_XYZ).unwrap();
        let verts = pipeline::process(&setup, &vertices, &layout);
        let prims = [Prim::Triangle([0, 1, 2], 0, 7)];
        let drawn = pipeline::Drawn::default();
        account_with(&mut cpu, id, &setup, &verts, &prims, None, drawn, counted);
        let cs = get(&mut cpu, id).unwrap().clip_status;
        (cs[1], [cs[2], cs[3], cs[4], cs[5]].map(f32::from_bits))
    }

    const LEFT: [[f32; 3]; 3] = [[-3.0, -0.5, 0.5], [-2.0, -0.5, 0.5], [-2.5, 0.5, 0.5]];
    const FRONT: [[f32; 3]; 3] = [[-0.5, -0.5, -1.0], [0.5, -0.5, -1.0], [0.0, 0.5, -1.0]];

    /// The probe's `tri left from 0fff000`, `tri front from 0fff000`,
    /// `indexed left` and `left, one in front`: a draw without indices by
    /// `IDirect3DDevice7` leaves no intersection bit on the HAL device, and
    /// on the RGB one those of the sides alone, where its indexed draws, the
    /// interface before it, and ProcessVertices, leave all.
    #[test]
    fn draws_by_device_7_leave_fewer_intersection_bits() {
        let pv = Counted::Processed {
            status: true,
            extents: false,
        };
        let of = |indexed: bool| Counted::Drawn { flags: 0, indexed };
        let (draw, indexed) = (of(false), of(true));
        let one_in_front = [[-3.0, -0.5, -1.0], LEFT[1], LEFT[2]];
        for (version, hal, corners, counted, status) in [
            (3, true, LEFT, draw, 0x1001),
            (3, true, FRONT, draw, 0x10010),
            (7, true, LEFT, draw, 0x1),
            (7, true, LEFT, indexed, 0x1001),
            (7, true, LEFT, pv, 0x1001),
            (7, false, LEFT, draw, 0x1001),
            (7, false, FRONT, draw, 0x10),
            (7, false, FRONT, pv, 0x10010),
            (7, false, FRONT, indexed, 0x10010),
            (7, false, one_in_front, draw, 0x11),
            (7, false, one_in_front, indexed, 0x1011),
        ] {
            let got = counted_triangle(version, hal, corners, counted).0;
            assert_eq!(got, status, "{version} {hal} {corners:?}");
        }
    }

    /// The probe's `vb indexed xleft` on the HAL device: a draw of a
    /// buffer's vertices, which ProcessVertices clipped, adds the corners
    /// of the cut to the extents, and nothing to the status.
    #[test]
    fn a_draw_of_a_buffer_adds_the_corners_of_its_cut() {
        let xleft = [[-1.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.0, 0.5, 0.5]];
        let (status, e) = counted_triangle(3, true, xleft, Counted::Buffered(0));
        assert_eq!(status, 0x00FF_F000);
        assert_eq!((e[0], e[1], e[3]), (0.0, 0.0, 48.0));
        assert!((e[2] - 37.33).abs() < 0.01, "{e:?}");
    }

    #[test]
    fn vertices_are_found_where_pages_split_them() {
        // Vertices of 32 bytes in pages out of order in RAM but for the
        // last two: from 20 bytes into their first page, so every page's
        // end splits one, and from the page's start, so none does.
        for first in [20, 0] {
            vertices_are_found_from(first);
        }
    }

    fn vertices_are_found_from(first: usize) {
        let layout = Layout::of(pipeline::FVF_TLVERTEX).unwrap();
        let size = layout.size as usize;
        let count = 420;
        let bytes: Vec<u8> = (0..count * size / 4)
            .flat_map(|k| ((k * 7 % 1000) as f32).to_le_bytes())
            .collect();
        let pages = GuestPages {
            first,
            len: bytes.len(),
            pages: vec![0x5000, 0x1000, 0x3000, 0x4000],
        };
        let mut ram = vec![0xFF; 0x6000];
        for (k, b) in bytes.iter().enumerate() {
            let at = first + k;
            ram[pages.pages[at / 0x1000] + at % 0x1000] = *b;
        }
        let range = Range::Bytes(&bytes, &layout);
        let found: Vec<_> = positions(&pages, &ram, size, count).collect();
        let expected: Vec<_> = (0..count).map(|i| range.position(i)).collect();
        assert_eq!(found, expected);
        for i in 0..count {
            let mut vertex = vec![0; size];
            pages.read(&ram, i * size, &mut vertex);
            assert_eq!(vertex, bytes[i * size..(i + 1) * size], "vertex {i}");
        }
        assert_eq!(
            OnScreen::of(None, || positions(&pages, &ram, size, count)),
            range.on_screen(None)
        );
    }
}
