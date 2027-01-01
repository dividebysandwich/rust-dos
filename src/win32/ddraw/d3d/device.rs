//! Devices: IDirect3DDevice to IDirect3DDevice7. A device draws into
//! its render target, a 16-bit surface in video memory with
//! DDSCAPS_3DDEVICE, and holds a reference on it. It has the state that
//! says how: render states, texture stages, transforms, lights and the
//! material, and the viewport (`states.rs`); and the handles Direct3D
//! 5's interfaces name matrices, materials and textures by.
//!
//! IDirect3DDevice (Direct3D 3 and 5's, with execute buffers) is made by
//! asking a surface for the HAL device's GUID; IDirect3DDevice2, 3 and 7
//! by CreateDevice. A device made through IDirect3D2 or 3 has
//! IDirect3DDevice, 2 and 3; one made through IDirect3D7 only
//! IDirect3DDevice7.

use super::super::surface::{self, DDSCAPS_SYSTEMMEMORY, DDSCAPS_ZBUFFER, MEM_CARD, MEM_VIDEO};
use super::super::{
    DDERR_ALREADYINITIALIZED, DDERR_INVALIDCAPS, DDERR_INVALIDOBJECT, DDERR_INVALIDPARAMS,
    DDERR_INVALIDPIXELFORMAT, V_D3D1, V_D3D2, V_D3D3, V_D3D7, V_DEVICE1, V_DEVICE2, V_DEVICE3,
    V_SURFACE1, V_SURFACE4, V_SURFACE7, V_VIEWPORT1, V_VIEWPORT2, V_VIEWPORT3, state,
};
use super::super::stamp::Stamped;
use super::pipeline::{IDENTITY, Matrix};
use super::{
    D3D_OK, D3DERR_NOCURRENTVIEWPORT, D3DERR_NOVIEWPORTS, D3DERR_SCENE_IN_SCENE,
    D3DERR_SCENE_NOT_IN_SCENE, D3DERR_STENCILBUFFER_NOTPRESENT, D3DERR_SURFACENOTINVIDMEM,
    D3DERR_TOOMANYOPERATIONS, D3DERR_ZBUFFER_NOTPRESENT, D3dObject, caps, probe, read_matrix,
    write_dwords, write_matrix,
};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::com;

/// What a handle names.
pub const HANDLE_MATRIX: u32 = 1;
pub const HANDLE_MATERIAL: u32 = 2;
pub const HANDLE_TEXTURE: u32 = 3;

/// A handle: what it names (`HANDLE_`, 0 for a free one), the object
/// (a material or a surface), or the matrix.
#[derive(Clone, Debug, Default)]
pub struct Handle {
    pub kind: u32,
    pub object: u32,
    pub matrix: Matrix,
}

/// Direct3D 7's viewport: the rectangle and the depth range.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewport7 {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub min_z: f32,
    pub max_z: f32,
}

/// A light Direct3D 7 has: its index, D3DLIGHT7's words, and whether it
/// is on.
#[derive(Clone, Debug, Default)]
pub struct LightSlot {
    pub index: u32,
    pub light: [u32; 26],
    pub enabled: bool,
}

/// A change a state block makes: what it is (`states::CHANGE_`), which
/// one, and the value.
#[derive(Clone, Debug, Default)]
pub struct Change {
    pub kind: u32,
    pub a: u32,
    pub b: u32,
    pub data: Vec<u32>,
}

/// Begin's primitive under way: its type, vertex format, flags, the
/// vertices given so far and, for BeginIndexed, the vertex array.
#[derive(Clone, Debug, Default)]
pub struct Begin {
    pub kind: u32,
    pub fvf: u32,
    pub flags: u32,
    pub vertices: Vec<u8>,
    pub indexed: bool,
    pub array: u32,
    pub count: u32,
    pub indices: Vec<u32>,
}

/// A device: what its draws are made from (`Drawn`, whose fields are
/// read and written as the device's own), and what it keeps beside
/// that.
///
/// The first is stamped (`stamp::Stamped`): every change to it gives
/// the device a new stamp, and what the HAL derived from the device for
/// one draw holds for the next while the stamp is the same
/// (`hal::toadforce::bind`). The fields here are the ones a draw
/// changes itself or that no draw is made from, which would otherwise
/// change the stamp with every draw.
#[derive(Clone, Debug, Default)]
pub struct Device {
    drawn: Stamped<Drawn>,
    pub in_scene: bool,
    /// D3DCLIPSTATUS's words, as `clip_status` keeps them.
    pub clip_status: super::clip_status::ClipStatus,
    /// D3DSTATS's counts: triangles, lines, points, spans, vertices.
    pub stats: [u32; 5],
    pub begin: Option<Begin>,
    /// The state blocks, by their handles less 1, and the one being
    /// recorded.
    pub blocks: Vec<Option<Vec<Change>>>,
    pub recording: Option<Vec<Change>>,
    /// The triangles that draw calls gave it, Retained Mode's Renders
    /// included, whether they face away or are out of the view. An execute
    /// buffer's aren't in it (more-win98se.txt in
    /// fixtures/probe-d3drm-device).
    pub given: Since<RETAINED_SAVED, u32>,
}

impl std::ops::Deref for Device {
    type Target = Drawn;

    fn deref(&self) -> &Drawn {
        &self.drawn
    }
}

/// Any change to what draws are made from: the device's stamp changes
/// with it.
impl std::ops::DerefMut for Device {
    fn deref_mut(&mut self) -> &mut Drawn {
        &mut self.drawn
    }
}

/// The W32 save-state version from which a device has the projection
/// that its table fog follows (`Drawn::fog_column`).
pub const PROJECTION_SET_SAVED: u16 = 199;

/// The W32 save-state version from which a device has a fog range of its
/// light states' own (`LIGHT_FOG`) and knows whether its world or view
/// matrix was set (`Drawn::view_set`).
pub const LIGHT_FOG_SAVED: u16 = 227;
/// The W32 save-state version from which a device has the triangles that
/// draw calls gave it (`Device::given`).
pub const RETAINED_SAVED: u16 = 268;

/// What a device's draws are made from: its states, textures,
/// transforms, lights and viewport, and the surfaces it draws into.
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    /// The version of IDirect3D it was made through: 1 (a surface's), 2,
    /// 3 or 7.
    pub version: u32,
    /// The DirectDraw object it is of.
    pub ddraw: u32,
    /// It was made as the T&L HAL device (Direct3D 7), which its
    /// description says.
    pub tnl: bool,
    /// The color model of a software device, as its description says
    /// (D3DCOLOR_MONO for the Ramp device, D3DCOLOR_RGB for the RGB
    /// one), which the processor draws for (`hal::software`). 0 for a
    /// device of the card's HAL.
    pub model: u32,
    /// The render target, and the interface of it the device holds.
    pub target: u32,
    pub target_iface: u32,
    /// Direct3D 8's depth buffer, set apart from the render target (0
    /// for none). The others take the one attached to the target.
    pub depth: u32,
    /// The card's texture units.
    pub tmus: u32,
    /// The render states, by their number (`Device::state`, written
    /// through `Device::set_state`); the light states.
    render: Vec<u32>,
    pub light_states: Vec<u32>,
    /// What the draws take from the wrap states, worked out when one
    /// is written so that a draw only copies it (`Device::wrap`):
    /// D3DRENDERSTATE_WRAP0 to WRAP7's D3DWRAPCOORD_ bits, and
    /// Direct3D 5's and 6's WRAPU and WRAPV as the first set's u and v
    /// bits. A saved state has `render`, and a loaded device works
    /// these out again.
    wrap: [u8; 8],
    wrap_uv: u8,
    /// The texture stages' states: 32 a stage.
    pub stages: Vec<u32>,
    /// The texture interface of each stage, which the device holds.
    pub textures: Vec<u32>,
    /// The transforms, by D3DTRANSFORMSTATETYPE.
    pub transforms: Vec<Matrix>,
    /// The last column of the projection that SetTransform set last; none
    /// before it sets one. Before Direct3D 7, table fog follows it
    /// (`Drawn::fog_by_w`). MultiplyTransform doesn't change it, and nor
    /// does a matrix that an execute buffer makes the projection.
    pub fog_column: Since<PROJECTION_SET_SAVED, Option<[f32; 4]>>,
    /// Whether the program has set the world or the view matrix. Before
    /// Direct3D 7 a device that fogs vertices by z takes 0 for it until
    /// then (`fixtures/probe-d3d-vertex-fog`).
    pub view_set: Since<LIGHT_FOG_SAVED, bool>,
    /// The matrix handles execute buffers made the world, view and
    /// projection transform.
    pub bound: [u32; 3],
    pub viewport: Viewport7,
    /// D3DMATERIAL7's words.
    pub material: [u32; 17],
    pub lights: Vec<LightSlot>,
    /// The user's clip planes.
    pub planes: Vec<[f32; 4]>,
    /// The viewports added to it (objects and the interfaces it holds),
    /// and the current one.
    pub viewports: Vec<(u32, u32)>,
    pub current: (u32, u32),
    pub handles: Vec<Handle>,
    /// What OpenGL (`win32::opengl32`) draws with that Direct3D 7
    /// hasn't: the scissor box (left, top, right, bottom on the
    /// target), the steps of the 16-bit depth buffer that a 3dfx card adds
    /// to every depth for the polygon offset (`hal::voodoo::offset_steps`,
    /// above 0 away from the eye, where RS_ZBIAS goes towards it), and
    /// whether the color buffer is left as it is (glColorMask), for a card
    /// that writes all of a color or none of it. A card that masks each
    /// channel takes OpenGL's mask from RS_COLORWRITEENABLE. A ToadForce,
    /// and the vertices of a 3dfx card, take the polygon offset from the
    /// numbers of Direct3D 9's depth biases.
    pub scissor: Option<[u32; 4]>,
    pub depth_bias: i16,
    pub color_off: bool,
    /// Whether OpenGL draws through the device. Its vertices then put a
    /// pixel's centre half a pixel right of and below its integer
    /// coordinates, as OpenGL's window coordinates do, where Direct3D's
    /// are on them, and a 3dfx card dithers as 3dfx's OpenGL driver
    /// set it. OpenGL sets it for each draw, so a save state leaves it
    /// out.
    pub opengl: bool,
}

impl Drawn {
    /// Whether a card that can fog by z and by w fogs by w, with the
    /// projection matrix `projection`: where w is the distance from the
    /// eye, which Direct3D tells from the matrix' last column. Before
    /// Direct3D 7 the column is `fog_column`'s, and a device fogs by w
    /// until SetTransform sets a projection, whether Direct3D or the
    /// program transformed the vertices. Microsoft's reference
    /// rasterizer does so on Windows 98 SE
    /// (`fixtures/probe-d3d-table-fog/`).
    pub fn fog_by_w(&self, projection: &Matrix) -> bool {
        let p = projection;
        let column = if self.version < 7 {
            *self.fog_column
        } else {
            Some([p[3], p[7], p[11], p[15]])
        };
        column.is_none_or(|c| c != [0.0, 0.0, 0.0, 1.0])
    }

    /// `wrap` and `wrap_uv` from the render states.
    fn derive_wrap(&mut self) {
        let s = |r: u32| self.render.get(r as usize).copied().unwrap_or(0);
        self.wrap = std::array::from_fn(|set| (s(RS_WRAP0 + set as u32) & 0xF) as u8);
        self.wrap_uv = (s(RS_WRAPU) != 0) as u8 | ((s(RS_WRAPV) != 0) as u8) << 1;
    }
}

crate::state_fields!(Handle {
    kind,
    object,
    matrix
});
crate::state_fields!(Viewport7 {
    x,
    y,
    width,
    height,
    min_z,
    max_z
});
crate::state_fields!(LightSlot {
    index,
    light,
    enabled
});
crate::state_fields!(Change { kind, a, b, data });
crate::state_fields!(Begin {
    kind,
    fvf,
    flags,
    vertices,
    indexed,
    array,
    count,
    indices
});
// The fields in the order a device had them as one struct, which is
// the order a saved state has them in. `opengl` isn't saved (see the
// field). A loaded device has a new stamp.
impl crate::savestate::State for Device {
    fn save(&self, w: &mut crate::savestate::Writer) {
        let d: &Drawn = self;
        d.version.save(w);
        d.ddraw.save(w);
        d.target.save(w);
        d.target_iface.save(w);
        d.depth.save(w);
        d.tmus.save(w);
        self.in_scene.save(w);
        d.render.save(w);
        d.light_states.save(w);
        d.stages.save(w);
        d.textures.save(w);
        d.transforms.save(w);
        d.bound.save(w);
        d.viewport.save(w);
        d.material.save(w);
        d.lights.save(w);
        d.planes.save(w);
        self.clip_status.save(w);
        d.viewports.save(w);
        d.current.save(w);
        d.handles.save(w);
        self.stats.save(w);
        self.begin.save(w);
        self.blocks.save(w);
        self.recording.save(w);
        d.scissor.save(w);
        d.depth_bias.save(w);
        d.color_off.save(w);
        d.tnl.save(w);
        d.model.save(w);
        d.fog_column.save(w);
        d.view_set.save(w);
        self.given.save(w);
    }

    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        let Device {
            drawn,
            in_scene,
            clip_status,
            stats,
            begin,
            blocks,
            recording,
            given,
        } = self;
        let d: &mut Drawn = drawn;
        d.version.load(r)?;
        d.ddraw.load(r)?;
        d.target.load(r)?;
        d.target_iface.load(r)?;
        d.depth.load(r)?;
        d.tmus.load(r)?;
        in_scene.load(r)?;
        d.render.load(r)?;
        d.derive_wrap();
        d.light_states.load(r)?;
        d.stages.load(r)?;
        d.textures.load(r)?;
        d.transforms.load(r)?;
        d.bound.load(r)?;
        d.viewport.load(r)?;
        d.material.load(r)?;
        d.lights.load(r)?;
        d.planes.load(r)?;
        clip_status.load(r)?;
        // A state from before a device started with D3DSTATUS_DEFAULT.
        if *clip_status == [0; 8] {
            *clip_status = super::clip_status::NEW;
        }
        d.viewports.load(r)?;
        d.current.load(r)?;
        d.handles.load(r)?;
        stats.load(r)?;
        begin.load(r)?;
        blocks.load(r)?;
        recording.load(r)?;
        d.scissor.load(r)?;
        d.depth_bias.load(r)?;
        d.color_off.load(r)?;
        d.tnl.load(r)?;
        d.model.load(r)?;
        d.fog_column.load(r)?;
        d.view_set.load(r)?;
        given.load(r)?;
        // A state from before has no record of SetTransform. Take the
        // column of a projection other than the identity, unless an
        // execute buffer may have set it: IDirect3DDevice has no
        // SetTransform, and a matrix handle bound to the projection is
        // taken to mean one did, though SetTransform may have set it
        // since (#4472). An identity counts as none set.
        let executed = d.version == 1 || d.bound[2] != 0;
        if r.version().is_some_and(|v| v < PROJECTION_SET_SAVED) && !executed {
            let p = d
                .transforms
                .get(3)
                .copied()
                .unwrap_or(super::pipeline::IDENTITY);
            if p != super::pipeline::IDENTITY {
                *d.fog_column = Some([p[3], p[7], p[11], p[15]]);
            }
        }
        // A state from before has the light states' fog range in the
        // render states, and doesn't say whether a matrix was set.
        if r.version().is_some_and(|v| v < LIGHT_FOG_SAVED) {
            *d.view_set = true;
            for s in LIGHT_FOG {
                d.light_states[s as usize] = d.render[light_fog_render(s) as usize];
            }
        }
        Ok(())
    }
}

/// The version of IDirect3DDevice a vtable is.
pub fn version(vtable: usize) -> u32 {
    match vtable {
        V_DEVICE1 => 1,
        V_DEVICE2 => 2,
        V_DEVICE3 => 3,
        _ => 7,
    }
}

/// The device of the interface `this`: its vtable and id.
pub fn device_of(cpu: &mut Cpu, this: u32) -> Result<(usize, u32), u32> {
    let (vtable, id) = super::of(cpu, this).ok_or(DDERR_INVALIDOBJECT)?;
    get(cpu, id).ok_or(DDERR_INVALIDOBJECT)?;
    Ok((vtable, id))
}

pub fn get(cpu: &mut Cpu, id: u32) -> Option<&mut Device> {
    super::object(cpu, id)?.device.as_mut()
}

/// Call `f` with the device `id` lent out of its object, for code that
/// reads the device while it works on the machine, as every draw does:
/// a copy of the device would copy its states, transforms and lights
/// each time. None if there is no such device. While `f` runs the
/// object has no device, so nothing `f` calls may look this one up by
/// its id (`get`); the draw's setup and the card's binding don't.
pub fn lend<T>(cpu: &mut Cpu, id: u32, f: impl FnOnce(&mut Cpu, &Device) -> T) -> Option<T> {
    let d = super::object(cpu, id)?.device.take()?;
    let out = f(cpu, &d);
    if let Some(o) = super::object(cpu, id) {
        o.device = Some(d);
    }
    Some(out)
}

// Render states the device starts with.
pub const RS_TEXTUREHANDLE: u32 = 1;
pub const RS_TEXTUREADDRESS: u32 = 3;
pub const RS_TEXTUREPERSPECTIVE: u32 = 4;
/// D3DRENDERSTATE_WRAPU and WRAPV, Direct3D 5's and 6's wrapping of
/// the one coordinate set's u and v, and D3DRENDERSTATE_WRAP0, the
/// first of the eight states that have a set's D3DWRAPCOORD_ bits.
pub const RS_WRAPU: u32 = 5;
pub const RS_WRAPV: u32 = 6;
pub const RS_WRAP0: u32 = 128;
pub const RS_ZENABLE: u32 = 7;
pub const RS_FILLMODE: u32 = 8;
pub const RS_SHADEMODE: u32 = 9;
pub const RS_ZWRITEENABLE: u32 = 14;
pub const RS_LASTPIXEL: u32 = 16;
pub const RS_TEXTUREMAG: u32 = 17;
pub const RS_TEXTUREMIN: u32 = 18;
pub const RS_SRCBLEND: u32 = 19;
pub const RS_DESTBLEND: u32 = 20;
pub const RS_TEXTUREMAPBLEND: u32 = 21;
pub const RS_CULLMODE: u32 = 22;
pub const RS_ZFUNC: u32 = 23;
pub const RS_ALPHAFUNC: u32 = 25;
pub const RS_FOGENABLE: u32 = 28;
pub const RS_SPECULARENABLE: u32 = 29;
pub const RS_FOGTABLEMODE: u32 = 35;
pub const RS_FOGSTART: u32 = 36;
pub const RS_FOGEND: u32 = 37;
pub const RS_FOGDENSITY: u32 = 38;
pub const RS_TEXTUREADDRESSU: u32 = 44;
pub const RS_TEXTUREADDRESSV: u32 = 45;
pub const RS_STENCILFUNC: u32 = 56;
pub const RS_STENCILMASK: u32 = 58;
pub const RS_STENCILWRITEMASK: u32 = 59;
pub const RS_TEXTUREFACTOR: u32 = 60;
pub const RS_CLIPPING: u32 = 136;
pub const RS_LIGHTING: u32 = 137;
pub const RS_EXTENTS: u32 = 138;
pub const RS_AMBIENT: u32 = 139;
pub const RS_FOGVERTEXMODE: u32 = 140;
pub const RS_COLORVERTEX: u32 = 141;
pub const RS_LOCALVIEWER: u32 = 142;
pub const RS_NORMALIZENORMALS: u32 = 143;
pub const RS_DIFFUSEMATERIALSOURCE: u32 = 145;
pub const RS_SPECULARMATERIALSOURCE: u32 = 146;
pub const RS_AMBIENTMATERIALSOURCE: u32 = 147;
pub const RS_EMISSIVEMATERIALSOURCE: u32 = 148;
pub const RS_CLIPPLANEENABLE: u32 = 152;
// Direct3D 8's, which a device of version 8 has.
pub const RS_COLORWRITEENABLE: u32 = 168;
pub const RS_BLENDOP: u32 = 171;
// Direct3D 9's.
pub const RS_SLOPESCALEDEPTHBIAS: u32 = 175;
pub const RS_DEPTHBIAS: u32 = 195;
pub const RENDER_STATES: usize = 256;

// Texture stage states.
pub const TSS_COLOROP: u32 = 1;
pub const TSS_COLORARG1: u32 = 2;
pub const TSS_COLORARG2: u32 = 3;
pub const TSS_ALPHAOP: u32 = 4;
pub const TSS_ALPHAARG1: u32 = 5;
pub const TSS_ALPHAARG2: u32 = 6;
pub const TSS_TEXCOORDINDEX: u32 = 11;
pub const TSS_ADDRESS: u32 = 12;
pub const TSS_ADDRESSU: u32 = 13;
pub const TSS_ADDRESSV: u32 = 14;
pub const TSS_BORDERCOLOR: u32 = 15;
pub const TSS_MAGFILTER: u32 = 16;
pub const TSS_MINFILTER: u32 = 17;
pub const TSS_MIPFILTER: u32 = 18;
pub const TSS_MIPMAPLODBIAS: u32 = 19;
pub const TSS_MAXANISOTROPY: u32 = 21;
/// D3DTSS_TEXTURETRANSFORMFLAGS, the last of Direct3D 7's.
pub const TSS_TEXTURETRANSFORMFLAGS: u32 = 24;
pub const TSS_LAST: u32 = TSS_TEXTURETRANSFORMFLAGS;
pub const STAGES: u32 = 8;

pub const TOP_DISABLE: u32 = 1;
pub const TOP_SELECTARG1: u32 = 2;
pub const TOP_SELECTARG2: u32 = 3;
pub const TOP_MODULATE: u32 = 4;
pub const TOP_ADD: u32 = 7;
pub const TOP_SUBTRACT: u32 = 10;
pub const TOP_BLENDDIFFUSEALPHA: u32 = 12;
pub const TOP_BLENDTEXTUREALPHA: u32 = 13;
pub const TOP_BLENDCURRENTALPHA: u32 = 16;
pub const TA_DIFFUSE: u32 = 0;
pub const TA_CURRENT: u32 = 1;
pub const TA_TEXTURE: u32 = 2;
pub const TA_TFACTOR: u32 = 3;

pub const TRANSFORMS: usize = 24;

/// D3DLIGHTSTATE_FOGSTART, FOGEND and FOGDENSITY: vertex fog's range
/// before Direct3D 7, 0 on a new device. Table fog has the render states of
/// the same names, which these don't change.
pub const LIGHT_FOG: std::ops::RangeInclusive<u32> = 5..=7;

/// The render state with the name of the light state `s` of `LIGHT_FOG`.
fn light_fog_render(s: u32) -> u32 {
    RS_FOGSTART + s - LIGHT_FOG.start()
}

impl Device {
    pub fn new(version: u32, ddraw: u32, target: u32, target_iface: u32, tmus: u32) -> Device {
        let mut d = Drawn {
            version,
            ddraw,
            target,
            target_iface,
            tmus,
            render: vec![0; RENDER_STATES],
            light_states: vec![0; 9],
            stages: vec![0; (STAGES * 32) as usize],
            textures: vec![0; STAGES as usize],
            transforms: vec![IDENTITY; TRANSFORMS],
            planes: vec![[0.0; 4]; 6],
            ..Drawn::default()
        };
        let one = 1.0f32.to_bits();
        let defaults = [
            (RS_TEXTUREADDRESS, 1),
            (RS_TEXTUREPERSPECTIVE, 1),
            (RS_FILLMODE, 3),
            (RS_SHADEMODE, 2),
            (RS_ZWRITEENABLE, 1),
            (RS_LASTPIXEL, 1),
            (RS_TEXTUREMAG, 1),
            (RS_TEXTUREMIN, 1),
            (RS_SRCBLEND, 2),
            (RS_DESTBLEND, 1),
            (RS_TEXTUREMAPBLEND, 2),
            (RS_CULLMODE, 3),
            (RS_ZFUNC, 4),
            (RS_ALPHAFUNC, 8),
            (RS_FOGEND, one),
            (RS_FOGDENSITY, one),
            (RS_TEXTUREADDRESSU, 1),
            (RS_TEXTUREADDRESSV, 1),
            (RS_STENCILFUNC, 8),
            (RS_STENCILMASK, 0xFFFF_FFFF),
            (RS_STENCILWRITEMASK, 0xFFFF_FFFF),
            (RS_TEXTUREFACTOR, 0xFFFF_FFFF),
            (RS_CLIPPING, 1),
            (RS_LIGHTING, 1),
            (RS_COLORVERTEX, 1),
            (RS_LOCALVIEWER, 1),
            (RS_DIFFUSEMATERIALSOURCE, 1),
            (RS_SPECULARMATERIALSOURCE, 2),
        ];
        for (s, v) in defaults {
            d.render[s as usize] = v;
        }
        // A surface's device keys textures from the start, as Wine has
        // it (D3DRENDERSTATE_COLORKEYENABLE).
        if version == 1 {
            d.render[41] = 1;
        }
        // Direct3D 8's states a device of version 8 starts with: every
        // channel written, and D3DBLENDOP_ADD.
        if version == 8 {
            d.render[RS_COLORWRITEENABLE as usize] = 0xF;
            d.render[RS_BLENDOP as usize] = 1;
        }
        // D3DCOLOR_RGB.
        d.light_states[3] = 2;
        for s in 0..STAGES {
            let first = s == 0;
            let values = [
                (TSS_COLOROP, if first { TOP_MODULATE } else { TOP_DISABLE }),
                (TSS_COLORARG1, TA_TEXTURE),
                (TSS_COLORARG2, TA_CURRENT),
                (
                    TSS_ALPHAOP,
                    if first { TOP_SELECTARG1 } else { TOP_DISABLE },
                ),
                (TSS_ALPHAARG1, TA_TEXTURE),
                (TSS_ALPHAARG2, TA_CURRENT),
                (TSS_TEXCOORDINDEX, s),
                (TSS_ADDRESS, 1),
                (TSS_ADDRESSU, 1),
                (TSS_ADDRESSV, 1),
                (TSS_MAGFILTER, 1),
                (TSS_MINFILTER, 1),
                (TSS_MIPFILTER, 1),
                (TSS_MAXANISOTROPY, 1),
            ];
            for (t, v) in values {
                d.stages[(s * 32 + t) as usize] = v;
            }
        }
        d.derive_wrap();
        Device {
            drawn: Stamped::new(d),
            clip_status: super::clip_status::NEW,
            ..Device::default()
        }
    }

    /// The render states, by their number.
    pub fn states(&self) -> &[u32] {
        &self.render
    }

    /// Set the render state `s` to `value`. A state the device hasn't
    /// got, or one that has the value already, changes nothing: the
    /// device keeps its stamp.
    pub fn set_state(&mut self, s: u32, value: u32) {
        if self.render.get(s as usize).is_none_or(|&r| r == value) {
            return;
        }
        let d: &mut Drawn = self;
        d.render[s as usize] = value;
        if matches!(s, RS_WRAPU | RS_WRAPV) || (RS_WRAP0..RS_WRAP0 + 8).contains(&s) {
            d.derive_wrap();
        }
    }

    /// Every render state 0, but those `states` gives a value.
    pub fn reset_states(&mut self, states: impl IntoIterator<Item = (u32, u32)>) {
        let d: &mut Drawn = self;
        d.render.iter_mut().for_each(|r| *r = 0);
        for (s, v) in states {
            if let Some(r) = d.render.get_mut(s as usize) {
                *r = v;
            }
        }
        d.derive_wrap();
    }

    /// The D3DWRAPCOORD_ bits of each coordinate set for a draw through
    /// an interface of Direct3D `version`: before 7 the first set's two
    /// coordinates have a state each too, which D3DRENDERSTATE_WRAP0
    /// superseded.
    pub fn wrap(&self, version: u32) -> [u8; 8] {
        let mut wrap = self.wrap;
        if version < 7 {
            wrap[0] |= self.wrap_uv;
        }
        wrap
    }

    /// The stamp of what the device's draws are made from: the same
    /// for as long as none of it changed.
    pub fn stamp(&self) -> u64 {
        Stamped::stamp(&self.drawn)
    }

    /// Whether a program has set or read the clip status, so that each
    /// draw adds its vertices' clip codes and extents to it
    /// (`clip_status::ClipStatus`). Its draws then go through the
    /// pipeline, which works those out.
    pub fn keeps_clip_status(&self) -> bool {
        self.clip_status[0] != 0
    }

    /// Whether a draw with DrawPrimitive's `flags` adds to the clip
    /// status's extents. Direct3D 7 has a state for it, off until the
    /// program sets it, and passes over the flag, and the versions
    /// before have the flag and pass over the state
    /// (`fixtures/probe-d3d-clip-status/`).
    pub fn updates_extents(&self, flags: u32) -> bool {
        if self.version >= 7 {
            self.state(RS_EXTENTS) != 0
        } else {
            flags & super::draw::D3DDP_DONOTUPDATEEXTENTS == 0
        }
    }

    pub fn stage(&self, stage: u32, kind: u32) -> u32 {
        self.stages
            .get((stage * 32 + kind) as usize)
            .copied()
            .unwrap_or(0)
    }

    /// The 32 states of stage `stage`, each as `Device::stage` gives
    /// it, in one copy.
    pub fn stage_states(&self, stage: u32) -> [u32; 32] {
        let at = stage as usize * 32;
        self.stages
            .get(at..at + 32)
            .and_then(|states| states.try_into().ok())
            .unwrap_or_else(|| std::array::from_fn(|kind| self.stage(stage, kind as u32)))
    }

    pub fn state(&self, s: u32) -> u32 {
        self.render.get(s as usize).copied().unwrap_or(0)
    }

    pub fn state_f(&self, s: u32) -> f32 {
        f32::from_bits(self.state(s))
    }

    /// The handle `h` of `kind`.
    pub fn handle(&self, h: u32, kind: u32) -> Option<&Handle> {
        let handle = self.handles.get(h.checked_sub(1)? as usize)?;
        (handle.kind == kind).then_some(handle)
    }

    pub fn handle_mut(&mut self, h: u32, kind: u32) -> Option<&mut Handle> {
        let handle = self.handles.get_mut(h.checked_sub(1)? as usize)?;
        (handle.kind == kind).then_some(handle)
    }

    /// A new handle for `kind` and `object`.
    pub fn new_handle(&mut self, kind: u32, object: u32) -> u32 {
        let handle = Handle {
            kind,
            object,
            matrix: [0.0; 16],
        };
        match self.handles.iter().position(|h| h.kind == 0) {
            Some(i) => {
                self.handles[i] = handle;
                i as u32 + 1
            }
            None => {
                self.handles.push(handle);
                self.handles.len() as u32
            }
        }
    }

    /// The handle of `object` as a `kind`, made if it has none.
    pub fn handle_of(&mut self, kind: u32, object: u32) -> u32 {
        match self
            .handles
            .iter()
            .position(|h| h.kind == kind && h.object == object)
        {
            Some(i) => i as u32 + 1,
            None => self.new_handle(kind, object),
        }
    }
}

/// Whether `id` can be a render target: an error if it can't, as the
/// HAL's driver had it. The surface is 16-bit 565 in video memory (or
/// an add-on card's buffer) with DDSCAPS_3DDEVICE, and its depth buffer,
/// if it has one, is 16-bit. A Banshee or Voodoo3 also draws into 24-
/// and 32-bit targets with 24- or 32-bit depth buffers, through 16-bit
/// shadows of them (`shadow.rs`). A software device draws into a
/// target and a depth buffer wherever they are.
pub fn check_target(cpu: &mut Cpu, kind: super::hal::Kind, id: u32) -> Result<(), u32> {
    let s = state(cpu).surface(id).cloned().ok_or(DDERR_INVALIDPARAMS)?;
    if s.caps[0] & surface::DDSCAPS_3DDEVICE == 0 {
        return Err(DDERR_INVALIDCAPS);
    }
    let video = s.memory == MEM_VIDEO || s.memory == MEM_CARD;
    let software = kind == super::hal::Kind::Software;
    if !software && (!video || s.caps[0] & DDSCAPS_SYSTEMMEMORY != 0) {
        return Err(D3DERR_SURFACENOTINVIDMEM);
    }
    // The card's HAL says which formats it draws into.
    let in_video = s.memory == MEM_VIDEO;
    if !super::hal::takes_target(cpu, kind, &s.format, in_video) {
        return Err(DDERR_INVALIDPIXELFORMAT);
    }
    if let Some(z) = z_buffer(cpu, id) {
        let Some(z) = state(cpu).surface(z).cloned() else {
            return Err(DDERR_INVALIDPIXELFORMAT);
        };
        if !super::hal::takes_depth(cpu, kind, &z.format, in_video && z.memory == MEM_VIDEO) {
            return Err(DDERR_INVALIDPIXELFORMAT);
        }
    }
    Ok(())
}

/// What the HAL of the device `id`'s card offers, or a software
/// device.
pub fn offer_of(cpu: &mut Cpu, id: u32) -> super::hal::Offer {
    let (dd, units, model) = get(cpu, id).map_or((0, 1, 0), |d| (d.ddraw, d.tmus, d.model));
    if model != 0 {
        return super::hal::software();
    }
    super::hal::card(cpu, dd).unwrap_or(super::hal::Offer {
        kind: super::hal::Kind::Voodoo,
        units,
    })
}

/// The depth buffer attached to the surface `id`.
pub fn z_buffer(cpu: &mut Cpu, id: u32) -> Option<u32> {
    let s = state(cpu).surface(id)?;
    let list: Vec<u32> = s.attached.iter().map(|l| l.to()).collect();
    list.into_iter().find(|&a| {
        state(cpu)
            .surface(a)
            .is_some_and(|z| z.caps[0] & DDSCAPS_ZBUFFER != 0)
    })
}

/// The depth buffer the device `d` draws with: Direct3D 8's own, or
/// the one attached to its render target.
pub fn depth_buffer(cpu: &mut Cpu, d: &Device) -> Option<u32> {
    if d.version == 8 {
        return (d.depth != 0 && state(cpu).surface(d.depth).is_some()).then_some(d.depth);
    }
    z_buffer(cpu, d.target)
}

/// Make a device of the DirectDraw object `dd` on the render target
/// `target` (the program's interface `target_iface` of it), and give the
/// program its interface `vtable` at `out`. `model` is a software
/// device's color model (`Drawn::model`), 0 for the card's HAL device.
#[allow(clippy::too_many_arguments)]
pub fn create(
    cpu: &mut Cpu,
    version: u32,
    dd: u32,
    target_iface: u32,
    vtable: usize,
    out: u32,
    tnl: bool,
    model: u32,
) -> u32 {
    let Some((view, target)) = super::super::this(cpu, target_iface) else {
        return DDERR_INVALIDPARAMS;
    };
    let offer = match model {
        0 => super::hal::card(cpu, dd),
        _ => Some(super::hal::software()),
    };
    let Some(offer) = offer else {
        return com::E_OUTOFMEMORY;
    };
    let tmus = offer.units;
    if let Err(e) = check_target(cpu, offer.kind, target) {
        return e;
    }
    let mut device = Device::new(version, dd, target, target_iface, tmus);
    device.tnl = tnl;
    device.model = model;
    let (w, h, z) = {
        let z = z_buffer(cpu, target).is_some();
        let s = state(cpu).surface(target);
        (s.map_or(0, |s| s.width), s.map_or(0, |s| s.height), z)
    };
    device.render[RS_ZENABLE as usize] = z as u32;
    device.viewport = Viewport7 {
        x: 0,
        y: 0,
        width: w,
        height: h,
        min_z: 0.0,
        max_z: 1.0,
    };
    let object = D3dObject {
        device: Some(device),
        ..D3dObject::default()
    };
    // Even on failure, add runs the destructor, which drops the
    // target. Take our own reference before giving out the device.
    super::super::add_ref(cpu, target_iface);
    match super::add(cpu, dd, object, vtable, out) {
        Ok(id) => {
            // A HAL or RGB device queried on Surface1 shares its
            // creator's count. The hold above covers the first
            // reference. See probe-d3d-surface-device.
            if version == 1
                && view == V_SURFACE1
                && matches!(model, 0 | super::hal::software::MODEL_RGB)
                && let Some(object) = state(cpu).object_mut(id)
            {
                object.creator = target_iface;
            }
            if model == 0 {
                super::hal::created(cpu, dd);
            }
            D3D_OK
        }
        Err(e) => e,
    }
}

/// The device `id` goes: it lets go of its render target, textures and
/// viewports.
pub fn destroyed(cpu: &mut Cpu, id: u32, d: Device) {
    let mut held: Vec<u32> = d.textures.iter().copied().filter(|&t| t != 0).collect();
    // A surface-created device drops the target with each Release,
    // including the last. Older objects without a creator keep the
    // original single hold until destruction.
    if d.target_iface != 0
        && (d.version != 1 || state(cpu).object(id).is_none_or(|o| o.creator == 0))
    {
        held.push(d.target_iface);
    }
    held.extend(d.viewports.iter().map(|v| v.1));
    if d.current.1 != 0 {
        held.push(d.current.1);
    }
    for (vp, _) in &d.viewports {
        if let Some(v) = super::object(cpu, *vp).and_then(|o| o.viewport.as_mut())
            && v.device == id
        {
            v.device = 0;
        }
    }
    for iface in held {
        super::super::release(cpu, iface);
    }
    super::hal::release(cpu, id);
}

/// Every device forgets the handles of `kind` of `object`, which went.
pub fn forget_handles(cpu: &mut Cpu, kind: u32, object: u32) {
    for o in state(cpu).objects.iter_mut().flatten() {
        let Some(d) = o.d3d.as_mut().and_then(|d| d.device.as_mut()) else {
            continue;
        };
        // Built-in DirectDraw tears down a whole flip chain when
        // its root goes. Stop forwarding references to a destroyed
        // child before its slot or interface address can be reused.
        if kind == HANDLE_TEXTURE && d.version == 1 && o.creator != 0 && d.target == object {
            o.creator = 0;
            d.target = 0;
            d.target_iface = 0;
        }
        for h in d.handles.iter_mut() {
            if h.kind == kind && h.object == object {
                *h = Handle::default();
            }
        }
    }
}

// The methods.

/// Initialize(this, d3d, guid, desc): it was.
pub fn initialize(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(DDERR_ALREADYINITIALIZED)
}

/// GetCaps(this, hal, hel) of IDirect3DDevice to 3.
pub fn get_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, hal, hel] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    let offer = offer_of(cpu, id);
    let mut sizes = [0; 2];
    for (i, at) in [hal, hel].into_iter().enumerate() {
        if !probe(cpu, at, 4, true) {
            return Some(DDERR_INVALIDPARAMS);
        }
        let size = cpu.bus.guest_read_32(at);
        if ![caps::DESC_V1, caps::DESC_V2, caps::DESC_V3].contains(&size)
            || !probe(cpu, at, size, true)
        {
            return Some(DDERR_INVALIDPARAMS);
        }
        sizes[i] = size;
    }
    // A software device's description is the HEL's.
    match get(cpu, id).map_or(0, |d| d.model) {
        0 => {
            caps::write_hal_descs(cpu, hal, hel, sizes, offer);
            if !caps::uses_voodoo3_limits(cpu, offer.kind) {
                return Some(D3D_OK);
            }
        }
        model => {
            caps::write_empty_desc(cpu, hal, sizes[0]);
            caps::write_software_desc(cpu, hel, sizes[1], model);
        }
    }
    // Win98 SE copies only the requested bytes but returns Direct3D
    // 6's full descriptor size (fixtures/probe-d3d-limits).
    cpu.bus.guest_write_32(hal, caps::DESC_V3);
    cpu.bus.guest_write_32(hel, caps::DESC_V3);
    Some(D3D_OK)
}

/// GetCaps(this, desc) of IDirect3DDevice7.
pub fn get_caps7(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, desc] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    if !probe(cpu, desc, caps::DESC7, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let offer = offer_of(cpu, id);
    let tnl = get(cpu, id).is_some_and(|d| d.tnl);
    caps::write_desc7(cpu, desc, offer, tnl);
    Some(D3D_OK)
}

/// SwapTextureHandles(this, texture1, texture2): the two textures swap
/// their handles.
pub fn swap_texture_handles(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, a, b] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    let (Some((_, ta)), Some((_, tb))) = (super::super::this(cpu, a), super::super::this(cpu, b))
    else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let Some(d) = get(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    let ha = d.handle_of(HANDLE_TEXTURE, ta);
    let hb = d.handle_of(HANDLE_TEXTURE, tb);
    d.handles[ha as usize - 1].object = tb;
    d.handles[hb as usize - 1].object = ta;
    Some(D3D_OK)
}

/// GetStats(this, stats).
pub fn get_stats(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    if !probe(cpu, at, 24, true) || cpu.bus.guest_read_32(at) != 24 {
        return Some(DDERR_INVALIDPARAMS);
    }
    let stats = get(cpu, id).map_or([0; 5], |d| d.stats);
    write_dwords(cpu, at + 4, &stats);
    Some(D3D_OK)
}

/// The viewport interface of a device's version.
fn viewport_vtable(version: u32) -> usize {
    match version {
        1 => V_VIEWPORT1,
        2 => V_VIEWPORT2,
        _ => V_VIEWPORT3,
    }
}

/// AddViewport(this, viewport).
pub fn add_viewport(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, vp] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    let Ok(vid) = super::viewport::viewport_of(cpu, vp) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    if get(cpu, id).is_some_and(|d| d.viewports.iter().any(|v| v.0 == vid)) {
        return Some(DDERR_INVALIDPARAMS);
    }
    super::super::add_ref(cpu, vp);
    if let Some(d) = get(cpu, id) {
        d.viewports.push((vid, vp));
    }
    if let Some(v) = super::object(cpu, vid).and_then(|o| o.viewport.as_mut()) {
        v.device = id;
    }
    Some(D3D_OK)
}

/// DeleteViewport(this, viewport).
pub fn delete_viewport(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, vp] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    let Ok(vid) = super::viewport::viewport_of(cpu, vp) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let Some(d) = get(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if !d.viewports.iter().any(|v| v.0 == vid) {
        return Some(DDERR_INVALIDPARAMS);
    }
    super::viewport::take_from_device(cpu, vid, id);
    Some(D3D_OK)
}

/// NextViewport(this, viewport, out, flags): D3DNEXT_NEXT (1) the one
/// after `viewport`, D3DNEXT_HEAD (2) the first, D3DNEXT_TAIL (4) the
/// last.
pub fn next_viewport(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, vp, out, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(device_of(cpu, this));
    if !com::write_out(cpu, out, 0) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let list = get(cpu, id)
        .map(|d| d.viewports.clone())
        .unwrap_or_default();
    if list.is_empty() {
        return Some(D3DERR_NOVIEWPORTS);
    }
    let next = match flags {
        2 => list.first().copied(),
        4 => list.last().copied(),
        1 => {
            let Ok(vid) = super::viewport::viewport_of(cpu, vp) else {
                return Some(DDERR_INVALIDPARAMS);
            };
            let Some(i) = list.iter().position(|v| v.0 == vid) else {
                return Some(DDERR_INVALIDPARAMS);
            };
            list.get(i + 1).copied()
        }
        _ => return Some(DDERR_INVALIDPARAMS),
    };
    if let Some((vid, _)) = next {
        let address = super::super::iface(cpu, vid, viewport_vtable(version(vtable)));
        com::write_out(cpu, out, address);
    }
    Some(D3D_OK)
}

/// Pick(this, buffer, viewport, flags, rect): nothing is picked.
pub fn pick(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(device_of(cpu, args[0]));
    Some(D3D_OK)
}

/// GetPickRecords(this, count, records): there are none.
pub fn get_pick_records(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, _] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    hr!(device_of(cpu, this));
    if !com::write_out(cpu, count, 0) {
        return Some(DDERR_INVALIDPARAMS);
    }
    Some(D3D_OK)
}

/// CreateMatrix(this, out): a handle of a matrix of zeros.
pub fn create_matrix(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    if !probe(cpu, out, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let h = get(cpu, id).map_or(0, |d| d.new_handle(HANDLE_MATRIX, 0));
    cpu.bus.guest_write_32(out, h);
    Some(D3D_OK)
}

/// SetMatrix(this, handle, matrix). A matrix an execute buffer made a
/// transform is that transform again.
pub fn set_matrix(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, h, at] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    if !probe(cpu, at, 64, false) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let m = read_matrix(cpu, at);
    let Some(d) = get(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    let Some(handle) = d.handle_mut(h, HANDLE_MATRIX) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    handle.matrix = m;
    for i in 0..3 {
        if d.bound[i] == h {
            d.transforms[i + 1] = m;
        }
    }
    Some(D3D_OK)
}

/// GetMatrix(this, handle, matrix).
pub fn get_matrix(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, h, at] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    if !probe(cpu, at, 64, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let Some(m) = get(cpu, id).and_then(|d| d.handle(h, HANDLE_MATRIX).map(|h| h.matrix)) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    write_matrix(cpu, at, &m);
    Some(D3D_OK)
}

/// DeleteMatrix(this, handle).
pub fn delete_matrix(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, h] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    let Some(d) = get(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    let Some(handle) = d.handle_mut(h, HANDLE_MATRIX) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    *handle = Handle::default();
    for b in d.bound.iter_mut() {
        if *b == h {
            *b = 0;
        }
    }
    Some(D3D_OK)
}

/// What drawing by device `id` comes to while a flip holds its target
/// (`surface::drawing_held`). S3's drivers wait in EndScene, where Windows
/// gives them the scene. A scene is drawn call by call here, so it waits
/// before the first.
pub fn held(cpu: &mut Cpu, id: u32) -> Option<Option<u32>> {
    let target = get(cpu, id)?.target;
    surface::drawing_held(cpu, target, true)
}

/// `held` for a Clear with `flags`: one of the depth buffer alone waits for
/// no flip (`fixtures/probe-flip-pending`).
pub fn clear_held(cpu: &mut Cpu, id: u32, flags: u32) -> Option<Option<u32>> {
    (flags & CLEAR_TARGET != 0).then(|| held(cpu, id))?
}

/// BeginScene(this).
pub fn begin_scene(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(device_of(cpu, args[0]));
    let Some(d) = get(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if d.in_scene {
        return Some(D3DERR_SCENE_IN_SCENE);
    }
    if let Some(held) = held(cpu, id) {
        return held;
    }
    if let Some(d) = get(cpu, id) {
        d.in_scene = true;
    }
    Some(D3D_OK)
}

/// EndScene(this).
pub fn end_scene(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(device_of(cpu, args[0]));
    let Some(d) = get(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if !d.in_scene {
        return Some(D3DERR_SCENE_NOT_IN_SCENE);
    }
    d.in_scene = false;
    let target = d.target;
    super::shadow::expose(cpu, target);
    Some(D3D_OK)
}

/// GetDirect3D(this, out): the IDirect3D of the device's version.
pub fn get_direct3d(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(device_of(cpu, this));
    if !com::write_out(cpu, out, 0) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let dd = get(cpu, id).map_or(0, |d| d.ddraw);
    let v = match version(vtable) {
        1 => V_D3D1,
        2 => V_D3D2,
        3 => V_D3D3,
        _ => V_D3D7,
    };
    Some(super::super::give(cpu, dd, v, out))
}

/// SetCurrentViewport(this, viewport): one added to the device.
pub fn set_current_viewport(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, vp] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    let Ok(vid) = super::viewport::viewport_of(cpu, vp) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let Some(d) = get(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if !d.viewports.iter().any(|v| v.0 == vid) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let old = std::mem::replace(&mut d.current, (vid, vp));
    super::super::add_ref(cpu, vp);
    if old.1 != 0 {
        super::super::release(cpu, old.1);
    }
    Some(D3D_OK)
}

/// GetCurrentViewport(this, out).
pub fn get_current_viewport(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(device_of(cpu, this));
    if !com::write_out(cpu, out, 0) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let current = get(cpu, id).map_or(0, |d| d.current.0);
    if current == 0 {
        return Some(D3DERR_NOCURRENTVIEWPORT);
    }
    Some(super::super::give(
        cpu,
        current,
        viewport_vtable(version(vtable)),
        out,
    ))
}

/// SetRenderTarget(this, surface, flags). The viewport and the render
/// states stay as they are: D3DRENDERSTATE_ZENABLE keeps its value on a
/// target without a depth buffer, where the device draws without the
/// depth test, and the test is back when the device returns to a
/// target with one. DirectX 7 on Windows 98 SE with a Voodoo3 does
/// this.
pub fn set_render_target(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, target, _] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    let Some((_, sid)) = super::super::this(cpu, target) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    if state(cpu).surface(sid).is_none() {
        return Some(DDERR_INVALIDPARAMS);
    }
    let kind = offer_of(cpu, id).kind;
    hr!(check_target(cpu, kind, sid));
    super::super::add_ref(cpu, target);
    let Some(d) = get(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    let old = d.target_iface;
    d.target = sid;
    d.target_iface = target;
    super::super::release(cpu, old);
    Some(D3D_OK)
}

/// GetRenderTarget(this, out): the surface interface of the device's
/// version.
pub fn get_render_target(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(device_of(cpu, this));
    if !com::write_out(cpu, out, 0) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let target = get(cpu, id).map_or(0, |d| d.target);
    let v = match version(vtable) {
        7 => V_SURFACE7,
        3 => V_SURFACE4,
        _ => V_SURFACE1,
    };
    Some(super::super::give(cpu, target, v, out))
}

// D3DCLEAR_ flags.
pub const CLEAR_TARGET: u32 = 1;
pub const CLEAR_ZBUFFER: u32 = 2;
pub const CLEAR_STENCIL: u32 = 4;

/// Clear(this, count, rects, flags, color, z, stencil). A clear of a
/// buffer the target doesn't have fails as `missing_buffer` says, and
/// clears nothing.
pub fn clear(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, rects, flags, color, z, stencil] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    if count != 0 && !probe(cpu, rects, count.saturating_mul(16), false) {
        return Some(DDERR_INVALIDPARAMS);
    }
    if let Some(held) = clear_held(cpu, id, flags) {
        return held;
    }
    // The device is lent, not copied: neither `missing_buffer` nor a
    // HAL's clear looks it up by its id.
    let hr = lend(cpu, id, |cpu, d| {
        if let Some(hr) = missing_buffer(cpu, d, flags) {
            return hr;
        }
        let v = &d.viewport;
        let list = clip_rects(read_rects(cpu, rects, count), [v.x, v.y, v.width, v.height]);
        if count != 0 && list.is_empty() {
            return D3D_OK;
        }
        let fill = super::hal::Fill {
            target: (flags & CLEAR_TARGET != 0).then_some(color),
            depth: (flags & CLEAR_ZBUFFER != 0).then_some(f32::from_bits(z)),
            stencil: (flags & CLEAR_STENCIL != 0).then_some(stencil),
        };
        super::hal::clear(cpu, d, &list, fill);
        D3D_OK
    });
    Some(hr.unwrap_or(DDERR_INVALIDOBJECT))
}

/// The error of a Clear (IDirect3DDevice7) or Clear2
/// (IDirect3DViewport3) of `flags` on the device `d` that asks for a
/// buffer its target doesn't have. D3DCLEAR_ZBUFFER or D3DCLEAR_STENCIL
/// without a depth buffer attached fails with D3DERR_ZBUFFER_NOTPRESENT,
/// D3DCLEAR_STENCIL with one fails with D3DERR_STENCILBUFFER_NOTPRESENT
/// unless it has stencil bits and the card's HAL draws stencil (a
/// ToadForce's; a Voodoo's has none). The call then clears nothing, the
/// target included. DirectX 7 does this on Windows 95 with a Voodoo3,
/// with the HAL and the RGB device alike, and so does Windows 11.
pub fn missing_buffer(cpu: &mut Cpu, d: &Device, flags: u32) -> Option<u32> {
    if flags & (CLEAR_ZBUFFER | CLEAR_STENCIL) == 0 {
        return None;
    }
    let Some(z) = depth_buffer(cpu, d) else {
        return Some(D3DERR_ZBUFFER_NOTPRESENT);
    };
    // DDPF_STENCILBUFFER: the depth buffer has stencil bits.
    let drawn = super::hal::description(super::hal::kind_of(cpu, d)).stencil != 0;
    let stencil = drawn
        && state(cpu)
            .surface(z)
            .is_some_and(|z| z.format.flags & surface::DDPF_STENCILBUFFER != 0);
    (flags & CLEAR_STENCIL != 0 && !stencil).then_some(D3DERR_STENCILBUFFER_NOTPRESENT)
}

/// Clear keeps to the viewport (x, y, width, height): the rectangles
/// are cut to it, and no rectangles are the whole of it. A viewport
/// with no size leaves them as they are.
pub fn clip_rects(rects: Vec<[i32; 4]>, viewport: [u32; 4]) -> Vec<[i32; 4]> {
    let [x, y, w, h] = viewport.map(|v| v.min(0x7FFF) as i32);
    if w == 0 || h == 0 {
        return rects;
    }
    let area = [x, y, x + w, y + h];
    if rects.is_empty() {
        return vec![area];
    }
    rects
        .into_iter()
        .map(|r| {
            [
                r[0].max(area[0]),
                r[1].max(area[1]),
                r[2].min(area[2]),
                r[3].min(area[3]),
            ]
        })
        .filter(|r| r[0] < r[2] && r[1] < r[3])
        .collect()
}

/// `count` D3DRECTs at `at`, which the caller has probed.
pub fn read_rects(cpu: &mut Cpu, at: u32, count: u32) -> Vec<[i32; 4]> {
    (0..count.min(0x1000))
        .map(|i| super::read_dwords::<4>(cpu, at + 16 * i).map(|v| v as i32))
        .collect()
}

/// PreLoad(this, texture): textures are loaded when they are drawn
/// with.
pub fn preload(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(device_of(cpu, args[0]));
    Some(D3D_OK)
}

/// ValidateDevice(this, passes): one pass, if the stages in use are no
/// more than the blend stages the device reports, and only the first
/// of them, one for each texture unit, take a texture.
pub fn validate_device(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, passes] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(device_of(cpu, this));
    let Some(d) = get(cpu, id).cloned() else {
        return Some(DDERR_INVALIDOBJECT);
    };
    let used = (0..STAGES)
        .take_while(|&s| d.stage(s, TSS_COLOROP) != TOP_DISABLE)
        .count() as u32;
    let kind = super::hal::kind_of(cpu, &d);
    // A card with a stage for each texture unit says 0 stages.
    let stages = match super::hal::description(kind).stages {
        0 => d.tmus,
        stages => stages,
    };
    let texture = |s: u32, op: u32, args: [u32; 2]| {
        d.stage(s, op) != TOP_DISABLE && args.iter().any(|&a| d.stage(s, a) & 0xF == TA_TEXTURE)
    };
    let textured = |s: u32| {
        texture(s, TSS_COLOROP, [TSS_COLORARG1, TSS_COLORARG2])
            || texture(s, TSS_ALPHAOP, [TSS_ALPHAARG1, TSS_ALPHAARG2])
    };
    if used > stages || (d.tmus..used).any(textured) {
        return Some(D3DERR_TOOMANYOPERATIONS);
    }
    for s in 0..used {
        if !super::hal::can_do(kind, d.stage(s, TSS_COLOROP), 7) {
            return Some(super::D3DERR_UNSUPPORTEDCOLOROPERATION);
        }
        let alpha = d.stage(s, TSS_ALPHAOP);
        if alpha != TOP_DISABLE && !super::hal::can_do(kind, alpha, 7) {
            return Some(super::D3DERR_UNSUPPORTEDALPHAOPERATION);
        }
    }
    if !com::write_out(cpu, passes, 1) {
        return Some(DDERR_INVALIDPARAMS);
    }
    Some(D3D_OK)
}

/// GetInfo(this, id, data, size): there is no information.
pub fn get_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(device_of(cpu, args[0]));
    Some(com::S_FALSE)
}
