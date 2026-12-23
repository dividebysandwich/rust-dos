//! IDirect3DDevice8: the device, its swap chains, and the methods that
//! aren't about its state (`states.rs`), drawing (`draw.rs`), shaders
//! (`shader.rs`) or making resources (`resource.rs`).
//!
//! A device has a DirectDraw object of its own and a Direct3D device of
//! version 8 of that object (`inner`), which draws with the HAL. Full
//! screen, the DirectDraw object has exclusive mode and the display mode
//! of the presentation parameters, and the swap chain is the primary
//! surface's flip chain: Present flips it. In a window the back buffers
//! are render targets in video memory, and Present copies the first to
//! the window's client area on the desktop, converted to the desktop's
//! format and stretched to the size it has there, where the window can
//! be seen. The cursor SetCursorProperties gives isn't drawn.

use super::super::ddraw::d3d::device::{self as inner_device, Device as Inner, Viewport7};
use super::super::ddraw::d3d::{D3dObject, hal, shadow};
use super::super::ddraw::directdraw::{
    self, DDSCL_EXCLUSIVE, DDSCL_FULLSCREEN, DDSCL_NORMAL, DDSCL_NOWINDOWCHANGES,
};
use super::super::ddraw::surface as dd_surface;
use super::super::ddraw::{self, V_DD7, V_DEVICE7};
use super::resource::{
    self, FMT_A8R8G8B8, FMT_R5G6B5, FMT_X8R8G8B8, POOL_DEFAULT, Role, SwapChain,
    USAGE_DEPTHSTENCIL, USAGE_RENDERTARGET,
};
use super::{
    D3D_OK, D3DERR_DEVICELOST, D3DERR_DEVICENOTRESET, D3DERR_DRIVERINTERNALERROR,
    D3DERR_INVALIDCALL, D3DERR_NOTAVAILABLE, D3DERR_NOTFOUND, D3DERR_TOOMANYOPERATIONS,
    D3DERR_UNSUPPORTEDALPHAOPERATION, D3DERR_UNSUPPORTEDCOLOROPERATION, Object, V_DEVICE8,
    V_SWAPCHAIN8, add, object, of, state,
};
use crate::cpu::Cpu;
use crate::win32::com;
use crate::win32::gdi32::Rect;
use crate::win32::screen;
use std::sync::Arc;

/// D3DPRESENT_PARAMETERS' fields, by their places.
pub const PP_WIDTH: usize = 0;
pub const PP_HEIGHT: usize = 1;
pub const PP_FORMAT: usize = 2;
pub const PP_COUNT: usize = 3;
pub const PP_MULTISAMPLE: usize = 4;
pub const PP_SWAPEFFECT: usize = 5;
pub const PP_WINDOW: usize = 6;
pub const PP_WINDOWED: usize = 7;
pub const PP_AUTODEPTH: usize = 8;
pub const PP_DEPTHFORMAT: usize = 9;
pub const PP_INTERVAL: usize = 12;
pub const PARAMS: usize = 13;

const SWAPEFFECT_DISCARD: u32 = 1;
const SWAPEFFECT_COPY: u32 = 3;
const SWAPEFFECT_COPY_VSYNC: u32 = 4;
const PRESENT_INTERVAL_IMMEDIATE: u32 = 0x8000_0000;

// D3DCREATE_ flags.
pub const CREATE_SOFTWARE_VERTEXPROCESSING: u32 = 0x20;
pub const CREATE_HARDWARE_VERTEXPROCESSING: u32 = 0x40;
pub const CREATE_MIXED_VERTEXPROCESSING: u32 = 0x80;

/// D3DDEVTYPE_HAL.
pub const DEVTYPE_HAL: u32 = 1;
pub const DEVTYPE_REF: u32 = 2;

/// How many vertex shader float constants SetVertexShaderConstantF takes
/// on the device `d`: `SOFTWARE_VS_CONSTANTS` on a Direct3D 9 device of
/// software or mixed vertex processing, else `VS_CONSTANTS`. A mixed
/// device takes them whether SetSoftwareVertexProcessing set software
/// or hardware, as Windows does (Wine's test_vertex_shader_constant),
/// and a shader run in software reads what was set in hardware. The
/// device keeps them all (`Constants`).
pub fn vs_constants(d: &Device) -> usize {
    if software_vs(d) {
        SOFTWARE_VS_CONSTANTS
    } else {
        VS_CONSTANTS
    }
}

/// Whether `d` is a Direct3D 9 device of software or mixed vertex
/// processing, which takes the vertex shader constants of vs_2_sw and
/// vs_3_sw.
pub fn software_vs(d: &Device) -> bool {
    let software = CREATE_SOFTWARE_VERTEXPROCESSING | CREATE_MIXED_VERTEXPROCESSING;
    d.nine.is_some() && d.behavior & software != 0
}

/// The vertex shader float constants of a device, as their bits: shared
/// by any copy of the device, so that a device of software vertex
/// processing's 8192 (128 KB) aren't copied with it. A change copies
/// them only while such a copy is held.
#[derive(Clone, Debug, Default)]
pub struct Constants(Arc<Vec<[u32; 4]>>);

impl Constants {
    pub fn new(len: usize) -> Constants {
        Constants(Arc::new(vec![[0; 4]; len]))
    }

    /// The constants to change; the device's own once a copy shares
    /// them.
    pub fn make_mut(&mut self) -> &mut Vec<[u32; 4]> {
        Arc::make_mut(&mut self.0)
    }
}

impl std::ops::Deref for Constants {
    type Target = [[u32; 4]];
    fn deref(&self) -> &[[u32; 4]] {
        &self.0
    }
}

impl crate::savestate::State for Constants {
    fn save(&self, w: &mut crate::savestate::Writer) {
        self.0.save(w);
    }
    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        let mut v: Vec<[u32; 4]> = Vec::new();
        v.load(r)?;
        self.0 = Arc::new(v);
        Ok(())
    }
}

/// A device of Direct3D 8's.
#[derive(Clone, Debug, Default)]
pub struct Device {
    /// The IDirect3D8 it was made by, which it holds.
    pub d3d: u32,
    /// Its DirectDraw object and the IDirectDraw7 it holds of it.
    pub dd: u32,
    pub dd_iface: u32,
    /// The Direct3D device that draws, and the interface it holds of it.
    pub inner: u32,
    pub inner_iface: u32,
    /// CreateDevice's focus window, the device window, its D3DCREATE_
    /// flags and device type.
    pub focus: u32,
    pub window: u32,
    pub behavior: u32,
    pub devtype: u32,
    /// D3DPRESENT_PARAMETERS, as the device has them.
    pub params: Vec<u32>,
    /// Full screen: the primary surface (DirectDraw's) and the interface
    /// of it the device holds.
    pub front: u32,
    pub front_iface: u32,
    /// The swap chain's back buffers and the automatic depth buffer
    /// (surfaces of Direct3D 8's, implicit).
    pub backbuffers: Vec<u32>,
    pub auto_depth: u32,
    /// The render target and the depth buffer (0 for none).
    pub target: u32,
    pub depth: u32,
    pub in_scene: bool,
    /// The texture stages' states, by Direct3D 8's numbers.
    pub stages: Vec<u32>,
    /// Each stage's texture (Direct3D 8's object), 0 for none.
    pub textures: Vec<u32>,
    /// The streams' vertex buffers and strides.
    pub streams: Vec<(u32, u32)>,
    /// The index buffer and the base vertex index.
    pub indices: (u32, u32),
    /// The vertex shader (an FVF code or a shader's handle) and the
    /// pixel shader (0 for none).
    pub vertex_shader: u32,
    pub pixel_shader: u32,
    pub shaders: Vec<Option<super::shader::Shader>>,
    pub pixel_shaders: Vec<Option<Vec<u32>>>,
    pub constants: Constants,
    pub ps_constants: Vec<[u32; 4]>,
    /// The world matrices past the fourth, which the inner device
    /// hasn't: D3DTS_WORLDMATRIX(n) and the matrix.
    pub worlds: Vec<(u32, [u32; 16])>,
    /// The state blocks, by their handles less 1, and the one being
    /// recorded. A block is shared, so that applying it, or copying the
    /// device, copies no changes.
    pub blocks: Vec<Option<Arc<Vec<inner_device::Change>>>>,
    pub recording: Option<Vec<inner_device::Change>>,
    /// Whether the cursor is shown, and whether it has an image.
    pub cursor_shown: bool,
    pub cursor_set: bool,
    /// The gamma ramp: red, green and blue, 256 each.
    pub gamma: Vec<u16>,
    /// D3DCLIPSTATUS8.
    pub clip_status: [u32; 2],
    /// The palettes, 256 PALETTEENTRYs each, and the current one.
    pub palettes: Vec<Vec<u8>>,
    pub palette: u32,
    /// What a device of Direct3D 9's has that one of Direct3D 8's
    /// hasn't (`d3d9`); None for a device of Direct3D 8's.
    pub nine: crate::savestate::Since<{ super::D3D9_SAVED }, Option<crate::win32::d3d9::Nine>>,
}

crate::state_fields!(Device {
    d3d,
    dd,
    dd_iface,
    inner,
    inner_iface,
    focus,
    window,
    behavior,
    devtype,
    params,
    front,
    front_iface,
    backbuffers,
    auto_depth,
    target,
    depth,
    in_scene,
    stages,
    textures,
    streams,
    indices,
    vertex_shader,
    pixel_shader,
    shaders,
    pixel_shaders,
    constants,
    ps_constants,
    worlds,
    blocks,
    recording,
    cursor_shown,
    cursor_set,
    gamma,
    clip_status,
    palettes,
    palette,
    nine
});

pub const STAGES: usize = 8;
pub const STREAMS: usize = 16;
pub const VS_CONSTANTS: usize = 96;
/// The vertex shader float constants a Direct3D 9 device takes while it
/// processes vertices in software, as the runtime's software vertex
/// processing (vs_2_sw and vs_3_sw) has them.
pub const SOFTWARE_VS_CONSTANTS: usize = 8192;
pub const PS_CONSTANTS: usize = 8;

/// The device `id`.
pub fn get(cpu: &mut Cpu, id: u32) -> Option<&mut Device> {
    object(cpu, id)?.dev.as_mut()
}

/// The device of the interface `this`: a device's, or a resource's or
/// swap chain's device. An error if it is none.
pub fn device_of(cpu: &mut Cpu, this: u32) -> Result<u32, u32> {
    let (_, id) = of(cpu, this).ok_or(D3DERR_INVALIDCALL)?;
    let o = state(cpu).object(id).ok_or(D3DERR_INVALIDCALL)?;
    let device = if o.dev.is_some() { id } else { o.device };
    state(cpu)
        .object(device)
        .and_then(|o| o.dev.as_ref())
        .ok_or(D3DERR_INVALIDCALL)?;
    Ok(device)
}

/// The device `this` is: its id, an error if it is no device. A method
/// that reads the device's fields borrows them with `get` or `read`.
pub fn this_id(cpu: &mut Cpu, this: u32) -> Result<u32, u32> {
    let (vtable, id) = of(cpu, this).ok_or(D3DERR_INVALIDCALL)?;
    if vtable != V_DEVICE8 {
        return Err(D3DERR_INVALIDCALL);
    }
    get(cpu, id).ok_or(D3DERR_INVALIDCALL)?;
    Ok(id)
}

/// The device `this` is, read with `f` where it is: the device's id
/// and what `f` gives. Nothing of the device is copied but what `f`
/// takes, as a copy of it all would copy its state blocks, shaders,
/// constants and palettes on every call.
pub fn read<T>(cpu: &mut Cpu, this: u32, f: impl FnOnce(&Device) -> T) -> Result<(u32, T), u32> {
    let id = this_id(cpu, this)?;
    let d = get(cpu, id).ok_or(D3DERR_INVALIDCALL)?;
    Ok((id, f(d)))
}

/// The device `id` and its inner device, both where they are: None
/// for no device, and no inner device while its object has none, as
/// before `create` makes it or while a draw has it lent out
/// (`inner_device::lend`).
pub fn with_inner(cpu: &mut Cpu, id: u32) -> Option<(&Device, Option<&Inner>)> {
    let w = &cpu.bus.win32;
    let d = w.d3d8.object(id)?.dev.as_ref()?;
    let i = w
        .ddraw
        .object(d.inner)
        .and_then(|o| o.d3d.as_ref()?.device.as_ref());
    Some((d, i))
}

/// The inner device of the device `id`.
pub fn inner(cpu: &mut Cpu, id: u32) -> Option<&mut Inner> {
    let inner = get(cpu, id)?.inner;
    inner_device::get(cpu, inner)
}

/// The DirectDraw surface of the surface `id` of Direct3D 8's.
pub fn dd_surface_of(cpu: &mut Cpu, id: u32) -> u32 {
    state(cpu)
        .object(id)
        .and_then(|o| o.surface.as_ref())
        .map_or(0, |s| s.dd)
}

/// Whether the device `device` draws with the object `id`, or has it as
/// a part of itself: it stays while the device does then.
pub fn uses(cpu: &mut Cpu, device: u32, id: u32) -> bool {
    // A texture is drawn into while one of its levels is the target.
    let levels = state(cpu)
        .object(id)
        .and_then(|o| o.texture.as_ref())
        .map(|t| t.levels.clone())
        .unwrap_or_default();
    let Some(d) = state(cpu).object(device).and_then(|o| o.dev.as_ref()) else {
        return false;
    };
    d.target == id
        || d.depth == id
        || levels.iter().any(|&l| d.target == l || d.depth == l)
        || d.auto_depth == id
        || d.backbuffers.contains(&id)
        || d.textures.contains(&id)
        || d.streams.iter().any(|s| s.0 == id)
        || d.indices.0 == id
        || d.nine.as_ref().is_some_and(|n| n.uses(id))
}

/// The object `id` of the device `device` goes: the device forgets it.
pub fn forget(cpu: &mut Cpu, device: u32, id: u32) {
    let Some(d) = get(cpu, device) else {
        return;
    };
    for t in d.textures.iter_mut() {
        if *t == id {
            *t = 0;
        }
    }
    for s in d.streams.iter_mut() {
        if s.0 == id {
            s.0 = 0;
        }
    }
    if d.indices.0 == id {
        d.indices.0 = 0;
    }
    if d.target == id {
        d.target = 0;
    }
    if d.depth == id {
        d.depth = 0;
    }
    if let Some(n) = d.nine.as_mut() {
        n.forget(id);
    }
    super::states::forget_in_blocks(d, id);
}

/// The device `id` goes: its objects go with it, and it lets go of its
/// Direct3D device, DirectDraw object and IDirect3D8.
pub fn destroyed(cpu: &mut Cpu, id: u32, o: &Object) {
    let Some(d) = o.dev.clone() else {
        return;
    };
    // What has no references left goes; what the program still has is
    // the device's no more.
    for other in state(cpu).ids(|o| o.device == id && o.container == 0) {
        let Some(x) = object(cpu, other) else {
            continue;
        };
        if x.refs == 0 || x.implicit {
            super::destroy(cpu, other);
        } else {
            x.device = 0;
            x.holds = false;
        }
    }
    if d.inner_iface != 0 {
        ddraw::release(cpu, d.inner_iface);
    }
    if d.front_iface != 0 {
        ddraw::release(cpu, d.front_iface);
    }
    if d.dd_iface != 0 {
        if d.params.get(PP_WINDOWED) == Some(&0) {
            // WM_DISPLAYCHANGE posted, as in `build_into`.
            directdraw::restore_display_mode_posted(cpu, &[d.dd_iface]);
            // DDSCL_NOWINDOWCHANGES, as in `build_into`: the device never
            // had DirectDraw change its window, so leaving exclusive mode
            // doesn't either.
            let flags = DDSCL_NORMAL | DDSCL_NOWINDOWCHANGES;
            directdraw::set_cooperative_level(cpu, &[d.dd_iface, d.focus, flags]);
        }
        ddraw::release(cpu, d.dd_iface);
    }
    if d.d3d != 0 {
        super::release(cpu, d.d3d);
    }
}

// Making a device.

/// The D3DFORMAT a back buffer of full screen has the display depth of:
/// its bits a pixel. The card's 16-bit modes are 565, so X1R5G5B5 is
/// none of them.
fn display_bpp(format: u32) -> Option<u32> {
    match format {
        FMT_R5G6B5 => Some(16),
        FMT_X8R8G8B8 | FMT_A8R8G8B8 => Some(32),
        _ => None,
    }
}

/// Direct3D 9's D3DPRESENT_PARAMETERS has MultiSampleQuality after
/// MultiSampleType, and its other fields in Direct3D 8's order.
const PP9_QUALITY: usize = 5;

/// Read D3DPRESENT_PARAMETERS at `at`, Direct3D 9's (`nine`) as Direct3D
/// 8's: an error if it can't be read, or if Direct3D 8 has nothing of
/// it. Direct3D 9 has no D3DSWAPEFFECT_COPY_VSYNC, takes a quality of
/// 0 only with no multisampling here, and gives a windowed device whose
/// back buffer format is D3DFMT_UNKNOWN the display's.
pub fn read_params(cpu: &mut Cpu, at: u32, nine: bool) -> Option<Vec<u32>> {
    let words = PARAMS + nine as usize;
    if at == 0 || !cpu.bus.guest_probe(at, words * 4, true) {
        return None;
    }
    let mut p: Vec<u32> = (0..words as u32)
        .map(|i| cpu.bus.guest_read_32(at + 4 * i))
        .collect();
    if nine {
        if p.remove(PP9_QUALITY) != 0 || p[PP_SWAPEFFECT] == SWAPEFFECT_COPY_VSYNC {
            return None;
        }
        if p[PP_WINDOWED] != 0 && p[PP_FORMAT] == resource::FMT_UNKNOWN {
            let (_, _, bpp, _) = ddraw::display::current(cpu);
            p[PP_FORMAT] = resource::display_format(bpp);
        }
    }
    Some(p)
}

/// Write D3DPRESENT_PARAMETERS at `at`: Direct3D 9's (`nine`) with a
/// MultiSampleQuality of 0.
pub fn write_params(cpu: &mut Cpu, at: u32, params: &[u32], nine: bool) {
    let mut p = params.to_vec();
    if nine {
        p.insert(PP9_QUALITY, 0);
    }
    for (i, w) in p.iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *w);
    }
}

/// Check presentation parameters, and fill in what they leave to the
/// device: the back buffers' count and, in a window, their size.
fn check_params(cpu: &mut Cpu, p: &mut [u32], window: u32) -> Result<(), u32> {
    let windowed = p[PP_WINDOWED] != 0;
    if p[PP_COUNT] > 3 || p[PP_MULTISAMPLE] > 1 {
        return Err(D3DERR_INVALIDCALL);
    }
    if !(SWAPEFFECT_DISCARD..=SWAPEFFECT_COPY_VSYNC).contains(&p[PP_SWAPEFFECT]) {
        return Err(D3DERR_INVALIDCALL);
    }
    if matches!(p[PP_SWAPEFFECT], SWAPEFFECT_COPY | SWAPEFFECT_COPY_VSYNC) && p[PP_COUNT] > 1 {
        return Err(D3DERR_INVALIDCALL);
    }
    if p[PP_COUNT] == 0 {
        p[PP_COUNT] = 1;
    }
    // A full-screen back buffer is a render target of the card: a Voodoo
    // has none of 32 bits (`fixtures/probe-d3d8-rt-texture`).
    let format_ok = if windowed {
        resource::window_format(p[PP_FORMAT])
    } else {
        resource::target_format(cpu, p[PP_FORMAT])
    };
    if !format_ok {
        return Err(D3DERR_INVALIDCALL);
    }
    if windowed {
        if p[PP_WIDTH] == 0 || p[PP_HEIGHT] == 0 {
            let r = cpu.bus.win32.user.screen_client(window);
            if p[PP_WIDTH] == 0 {
                p[PP_WIDTH] = (r.right - r.left).max(1) as u32;
            }
            if p[PP_HEIGHT] == 0 {
                p[PP_HEIGHT] = (r.bottom - r.top).max(1) as u32;
            }
        }
    } else {
        let bpp = display_bpp(p[PP_FORMAT]).ok_or(D3DERR_INVALIDCALL)?;
        let modes = ddraw::display::modes(cpu);
        if !modes.contains(&(p[PP_WIDTH], p[PP_HEIGHT], bpp)) {
            return Err(D3DERR_INVALIDCALL);
        }
    }
    if p[PP_AUTODEPTH] != 0 && !resource::card_depth(cpu, p[PP_DEPTHFORMAT]) {
        return Err(D3DERR_INVALIDCALL);
    }
    Ok(())
}

/// What a swap chain is made of: the primary surface for full screen
/// and its interface, the back buffers and the automatic depth buffer.
struct Chain {
    front: u32,
    front_iface: u32,
    backbuffers: Vec<u32>,
    depth: u32,
}

/// Make the device `id`'s display and swap chain for the parameters `p`:
/// the cooperative level and mode, and the surfaces. On an error what
/// was made of the chain goes again.
fn build(cpu: &mut Cpu, id: u32, p: &[u32]) -> Result<Chain, u32> {
    let mut chain = Chain {
        front: 0,
        front_iface: 0,
        backbuffers: Vec::new(),
        depth: 0,
    };
    match build_into(cpu, id, p, &mut chain) {
        Ok(()) => Ok(chain),
        Err(e) => {
            discard(cpu, &chain);
            Err(e)
        }
    }
}

/// Let go of the surfaces of a swap chain: they go if nothing else has
/// them.
fn discard(cpu: &mut Cpu, chain: &Chain) {
    let mut parts = chain.backbuffers.clone();
    if chain.depth != 0 {
        parts.push(chain.depth);
    }
    for s in parts {
        if let Some(o) = object(cpu, s) {
            o.implicit = false;
        }
        super::let_go(cpu, s);
    }
    if chain.front_iface != 0 {
        ddraw::release(cpu, chain.front_iface);
    }
}

/// `build`'s work, the surfaces put in `chain` as they are made.
fn build_into(cpu: &mut Cpu, id: u32, p: &[u32], chain: &mut Chain) -> Result<(), u32> {
    let d = get(cpu, id).ok_or(D3DERR_INVALIDCALL)?;
    let (dd_iface, focus) = (d.dd_iface, d.focus);
    let windowed = p[PP_WINDOWED] != 0;
    let size = (p[PP_WIDTH], p[PP_HEIGHT]);
    let ok = |hr: Option<u32>| match hr {
        Some(0) => Ok(()),
        _ => Err(D3DERR_INVALIDCALL),
    };
    // The mode is set and given back with the WM_DISPLAYCHANGE posted
    // (`directdraw::set_display_mode_posted`): the program's
    // SetDisplayMode sends it from a task, and none can start in the
    // middle of CreateDevice or Reset (#3831).
    if windowed {
        directdraw::restore_display_mode_posted(cpu, &[dd_iface]);
        let window = if p[PP_WINDOW] != 0 {
            p[PP_WINDOW]
        } else {
            focus
        };
        let flags = DDSCL_NORMAL | DDSCL_NOWINDOWCHANGES;
        ok(directdraw::set_cooperative_level(
            cpu,
            &[dd_iface, window, flags],
        ))?;
        for _ in 0..p[PP_COUNT] {
            let (ids, root) = resource::make_dd(cpu, id, Role::Target, size, p[PP_FORMAT], 0)?;
            let s = resource::new_surface(
                cpu,
                id,
                ids[0],
                root,
                p[PP_FORMAT],
                USAGE_RENDERTARGET,
                POOL_DEFAULT,
                true,
            );
            chain.backbuffers.push(s);
        }
    } else {
        // The device sets every level with DDSCL_NOWINDOWCHANGES: on
        // Windows, making and releasing a full-screen device sends the
        // focus window's procedure no message of DirectDraw's window
        // changes (Wine's d3d8 test_wndproc checks that none comes).
        // Exclusive mode on the focus window puts DirectDraw's procedure
        // in front of the focus window's until the device is released,
        // as Direct3D's is on Windows (`directdraw::window_proc`).
        // CreateDevice and Reset make the device window cover the
        // screen once the buffers are made (`cover_screen`).
        let flags = DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN | DDSCL_NOWINDOWCHANGES;
        ok(directdraw::set_cooperative_level(
            cpu,
            &[dd_iface, focus, flags],
        ))?;
        let bpp = display_bpp(p[PP_FORMAT]).ok_or(D3DERR_INVALIDCALL)?;
        ok(directdraw::set_display_mode_posted(
            cpu,
            &[dd_iface, size.0, size.1, bpp],
        ))?;
        let (ids, root) =
            resource::make_dd(cpu, id, Role::Primary(p[PP_COUNT]), size, p[PP_FORMAT], 0)?;
        chain.front = ids[0];
        chain.front_iface = root;
        for &back in &ids[1..] {
            let s = resource::new_surface(
                cpu,
                id,
                back,
                0,
                p[PP_FORMAT],
                USAGE_RENDERTARGET,
                POOL_DEFAULT,
                true,
            );
            chain.backbuffers.push(s);
        }
    }
    if p[PP_AUTODEPTH] != 0 {
        let format = p[PP_DEPTHFORMAT];
        let (ids, root) = resource::make_dd(cpu, id, Role::Depth, size, format, 0)?;
        chain.depth = resource::new_surface(
            cpu,
            id,
            ids[0],
            root,
            format,
            USAGE_DEPTHSTENCIL,
            POOL_DEFAULT,
            true,
        );
    }
    Ok(())
}

/// The device `id`'s swap chain goes.
fn drop_chain(cpu: &mut Cpu, id: u32) {
    let Some(d) = get(cpu, id) else {
        return;
    };
    let chain = Chain {
        front: std::mem::take(&mut d.front),
        front_iface: std::mem::take(&mut d.front_iface),
        backbuffers: std::mem::take(&mut d.backbuffers),
        depth: std::mem::take(&mut d.auto_depth),
    };
    discard(cpu, &chain);
}

/// Put the swap chain on the device, its first back buffer the render
/// target and its depth buffer the depth buffer.
fn use_chain(cpu: &mut Cpu, id: u32, chain: Chain, p: Vec<u32>) {
    let target = chain.backbuffers[0];
    let depth = chain.depth;
    if let Some(d) = get(cpu, id) {
        d.front = chain.front;
        d.front_iface = chain.front_iface;
        d.backbuffers = chain.backbuffers;
        d.auto_depth = chain.depth;
        d.params = p;
    }
    set_targets(cpu, id, target, depth);
}

/// Set the device's render target and depth buffer (surfaces of
/// Direct3D 8's), on the inner device too, with the viewport all of the
/// target. The ones before go if nothing has them.
pub fn set_targets(cpu: &mut Cpu, id: u32, target: u32, depth: u32) {
    let Some(d) = get(cpu, id) else {
        return;
    };
    let (old_target, old_depth) = (d.target, d.depth);
    d.target = target;
    d.depth = depth;
    let inner_id = d.inner;
    let target_dd = dd_surface_of(cpu, target);
    let depth_dd = dd_surface_of(cpu, depth);
    let iface = ddraw::iface(cpu, target_dd, ddraw::V_SURFACE7);
    let (w, h) = ddraw::state(cpu)
        .surface(target_dd)
        .map_or((0, 0), |s| (s.width, s.height));
    let old_iface = inner_device::get(cpu, inner_id).map_or(0, |i| i.target_iface);
    if iface != old_iface {
        ddraw::add_ref(cpu, iface);
    }
    if let Some(i) = inner_device::get(cpu, inner_id) {
        i.target = target_dd;
        i.target_iface = iface;
        i.depth = depth_dd;
        i.viewport = Viewport7 {
            x: 0,
            y: 0,
            width: w,
            height: h,
            min_z: 0.0,
            max_z: 1.0,
        };
    }
    if iface != old_iface && old_iface != 0 {
        ddraw::release(cpu, old_iface);
    }
    for old in [old_target, old_depth] {
        if old != 0 && old != target && old != depth {
            // A texture's level goes with its texture.
            let container = state(cpu).object(old).map_or(0, |o| o.container);
            super::let_go(cpu, if container != 0 { container } else { old });
        }
    }
}

/// CreateDevice(this, adapter, type, focus, flags, params, out) of the
/// IDirect3D8 `d3d`. A device of full screen ends with its focus window
/// activated and its device window made to cover the screen
/// (`cover_screen`), which calls the program's window procedures.
#[allow(clippy::too_many_arguments)]
pub fn create(
    cpu: &mut Cpu,
    d3d: u32,
    adapter: u32,
    devtype: u32,
    focus: u32,
    flags: u32,
    params_at: u32,
    out: u32,
) -> Option<u32> {
    if !com::write_out(cpu, out, 0) {
        return Some(D3DERR_INVALIDCALL);
    }
    if adapter != 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    let nine = state(cpu).object(d3d).is_some_and(|o| *o.nine);
    let Some(mut p) = read_params(cpu, params_at, nine) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let vp = flags
        & (CREATE_SOFTWARE_VERTEXPROCESSING
            | CREATE_HARDWARE_VERTEXPROCESSING
            | CREATE_MIXED_VERTEXPROCESSING);
    if vp.count_ones() != 1 {
        return Some(D3DERR_INVALIDCALL);
    }
    match devtype {
        DEVTYPE_HAL => {}
        DEVTYPE_REF => return Some(D3DERR_NOTAVAILABLE),
        _ => return Some(D3DERR_INVALIDCALL),
    }
    // A Voodoo Graphics or Voodoo2 add-on card has no Direct3D 8 driver.
    let Some(kind) = super::caps::card(cpu) else {
        return Some(D3DERR_NOTAVAILABLE);
    };
    // Hardware and mixed vertex processing are of a card that
    // transforms and lights. The draws are the same with each: the
    // HAL hands the card the vertices it can transform as the pipeline
    // would, and the pipeline does the others (`hal::draw_geometry`).
    if vp != CREATE_SOFTWARE_VERTEXPROCESSING && !hal::transforms(kind) {
        return Some(D3DERR_INVALIDCALL);
    }
    let window = if p[PP_WINDOW] != 0 {
        p[PP_WINDOW]
    } else {
        focus
    };
    if !cpu.bus.win32.user.is_window(window) || p[PP_WINDOWED] == 0 && focus == 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    // Direct3D 9 on a Voodoo3 answers a full-screen back buffer of
    // A8R8G8B8, X8R8G8B8 or X1R5G5B5, which the card can't render into,
    // with D3DERR_NOTAVAILABLE, before it looks at the count of back
    // buffers, and an unknown format with D3DERR_INVALIDCALL, as
    // Direct3D 8 answers X8R8G8B8 (`fixtures/probe-d3d8-rt-texture`).
    // The other formats, and other cards, keep D3DERR_INVALIDCALL,
    // unprobed.
    let format = p[PP_FORMAT];
    let back_format = matches!(format, 21 | 22 | 24);
    let voodoo = super::caps::card(cpu) == Some(hal::Kind::Voodoo);
    if nine && voodoo && p[PP_WINDOWED] == 0 && back_format && !resource::target_format(cpu, format)
    {
        return Some(D3DERR_NOTAVAILABLE);
    }
    if let Err(e) = check_params(cpu, &mut p, window) {
        return Some(e);
    }

    // The DirectDraw object.
    let dd = directdraw::new_ddraw(cpu, true, false);
    let dd_iface = ddraw::iface(cpu, dd, V_DD7);
    if dd_iface == 0 {
        ddraw::destroy(cpu, dd);
        return Some(com::E_OUTOFMEMORY);
    }
    ddraw::add_ref(cpu, dd_iface);
    let device = Device {
        d3d,
        dd,
        dd_iface,
        focus,
        window,
        behavior: flags,
        devtype,
        params: p.clone(),
        nine: crate::savestate::Since(nine.then(crate::win32::d3d9::Nine::default)),
        ..Device::default()
    };
    let o = Object {
        dev: Some(device),
        ..Object::default()
    };
    let id = add(cpu, o, V_DEVICE8, 1);
    if id == 0 {
        ddraw::release(cpu, dd_iface);
        return Some(com::E_OUTOFMEMORY);
    }
    super::add_ref(cpu, d3d);
    let chain = match build(cpu, id, &p) {
        Ok(c) => c,
        Err(e) => {
            super::destroy(cpu, id);
            return Some(e);
        }
    };

    // The Direct3D device that draws, on the first back buffer.
    let tmus = super::super::ddraw::d3d::hal(cpu, dd).unwrap_or(1);
    let inner = Inner::new(8, dd, 0, 0, tmus);
    let inner_id = ddraw::add_object(
        cpu,
        ddraw::Object {
            owner: dd,
            d3d: Some(D3dObject {
                device: Some(inner),
                ..D3dObject::default()
            }),
            ..ddraw::Object::default()
        },
    );
    let inner_iface = ddraw::iface(cpu, inner_id, V_DEVICE7);
    ddraw::add_ref(cpu, inner_iface);
    if let Some(d) = get(cpu, id) {
        d.inner = inner_id;
        d.inner_iface = inner_iface;
    }
    hal::created(cpu, dd);
    use_chain(cpu, id, chain, p.clone());
    super::states::defaults(cpu, id);
    write_params(cpu, params_at, &p, nine);
    let iface = super::iface(cpu, id);
    com::write_out(cpu, out, iface);
    cover_screen(cpu, id, true)
}

// The methods.

/// TestCooperativeLevel(this): while the device is lost (`lost`),
/// D3DERR_DEVICELOST as long as its focus window has given up the screen
/// (`ddraw::deactivated`), and D3DERR_DEVICENOTRESET once it can be
/// reset. Windows 98 SE with DirectX 8.0a gives DEVICELOST for a
/// full-screen device while a DOS program has the activation and after,
/// while the window is minimized, and DEVICENOTRESET once it is
/// restored; a windowed device gives DEVICENOTRESET after
/// ChangeDisplaySettings (fixtures/probe-dos-child-suspended, `dosscr.c`).
pub fn test_cooperative_level(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(this_id(cpu, args[0]));
    if !lost(cpu, id) {
        return Some(D3D_OK);
    }
    let dd = get(cpu, id).map_or(0, |d| d.dd);
    Some(if ddraw::deactivated(cpu, dd) {
        D3DERR_DEVICELOST
    } else {
        D3DERR_DEVICENOTRESET
    })
}

/// Whether a full-screen Direct3D 8 device has the DirectDraw object
/// `dd`. Direct3D 9's devices are left out: no probe has shown what they
/// do.
pub fn full_screen_on(cpu: &mut Cpu, dd: u32) -> bool {
    let devices = state(cpu).ids(|o| {
        o.dev.as_ref().is_some_and(|d| {
            d.dd == dd && d.nine.is_none() && d.params.get(PP_WINDOWED) == Some(&0)
        })
    });
    !devices.is_empty()
}

/// Whether the device `id` is lost: the pixels of its back buffer went
/// with a change of the display's mode, as when a DOS program takes the
/// activation from a full-screen device or ChangeDisplaySettings changes
/// a windowed one's. Until Reset, Present and CopyRects give
/// D3DERR_DEVICELOST and ValidateDevice an error, while Clear and
/// LockRect succeed, as on Windows 98 SE with DirectX 8.0a
/// (fixtures/probe-dos-child-suspended, `dosscr.c`). GetFrontBuffer
/// succeeds there too for a full-screen device; for the windowed one the
/// probe's surface no longer had the screen's size.
pub(super) fn lost(cpu: &mut Cpu, id: u32) -> bool {
    let back = get(cpu, id).and_then(|d| d.backbuffers.first().copied());
    back.is_some_and(|back| {
        let dd = dd_surface_of(cpu, back);
        dd_surface::lost(cpu, dd)
    })
}

/// GetAvailableTextureMem(this): the video memory free, as a driver
/// says it, rounded down to a megabyte.
pub fn get_available_texture_mem(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if this_id(cpu, args[0]).is_err() {
        return Some(0);
    }
    let (_, free) = ddraw::d3d::hal::voodoo::video_memory(cpu);
    Some(free & !0xF_FFFF)
}

/// ResourceManagerDiscardBytes(this, bytes): managed textures are in
/// system memory, copied to the card as they are drawn with.
pub fn discard_bytes(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(this_id(cpu, args[0]));
    Some(D3D_OK)
}

/// GetDirect3D(this, out).
pub fn get_direct3d(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, d3d) = hr!(read(cpu, this, |d| d.d3d));
    if !super::give(cpu, d3d, out) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

/// GetDeviceCaps(this, caps).
pub fn get_device_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, behavior) = hr!(read(cpu, this, |d| d.behavior));
    let whose = super::caps::Whose::Device { behavior };
    Some(super::caps::write(cpu, at, whose))
}

/// Write D3DDISPLAYMODE at `at`: the display's mode now.
pub fn write_display_mode(cpu: &mut Cpu, at: u32) -> bool {
    if at == 0 || !cpu.bus.guest_probe(at, 16, true) {
        return false;
    }
    let (w, h, bpp, _) = ddraw::display::current(cpu);
    let (timing, _) = ddraw::display::timing(cpu);
    let hz = timing.hz().round() as u32;
    let words = [w, h, hz, resource::display_format(bpp)];
    for (i, v) in words.iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *v);
    }
    true
}

/// GetDisplayMode(this, mode).
pub fn get_display_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(this_id(cpu, this));
    Some(if write_display_mode(cpu, at) {
        D3D_OK
    } else {
        D3DERR_INVALIDCALL
    })
}

/// GetCreationParameters(this, params): D3DDEVICE_CREATION_PARAMETERS.
pub fn get_creation_parameters(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, words) = hr!(read(cpu, this, |d| [0, d.devtype, d.focus, d.behavior]));
    if at == 0 || !cpu.bus.guest_probe(at, 16, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    for (i, v) in words.iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *v);
    }
    Some(D3D_OK)
}

/// SetCursorProperties(this, x, y, surface): the cursor's image, which
/// isn't drawn.
pub fn set_cursor_properties(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, _, _, surface] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_id(cpu, this));
    if surface == 0 || resource::surface_of(cpu, surface).is_err() {
        return Some(D3DERR_INVALIDCALL);
    }
    if let Some(d) = get(cpu, id) {
        d.cursor_set = true;
    }
    Some(D3D_OK)
}

/// SetCursorPosition(this, x, y, flags).
pub fn set_cursor_position(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// ShowCursor(this, show): whether it was shown. It is only with an
/// image.
pub fn show_cursor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(id) = this_id(cpu, args[0]) else {
        return Some(0);
    };
    let Some(d) = get(cpu, id) else {
        return Some(0);
    };
    let was = d.cursor_shown;
    d.cursor_shown = args[1] != 0 && d.cursor_set;
    Some(was as u32)
}

/// CreateAdditionalSwapChain(this, params, out): in a window.
pub fn create_additional_swap_chain(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, (nine, full_screen, focus)) = hr!(read(cpu, this, |d| {
        let full_screen = d.params.get(PP_WINDOWED) == Some(&0);
        (d.nine.is_some(), full_screen, d.focus)
    }));
    if !com::write_out(cpu, out, 0) {
        return Some(D3DERR_INVALIDCALL);
    }
    let Some(mut p) = read_params(cpu, at, nine) else {
        return Some(D3DERR_INVALIDCALL);
    };
    if p[PP_WINDOWED] == 0 || full_screen {
        return Some(D3DERR_INVALIDCALL);
    }
    let window = if p[PP_WINDOW] != 0 {
        p[PP_WINDOW]
    } else {
        focus
    };
    hr!(check_params(cpu, &mut p, window));
    let chain = Object {
        device: id,
        chain: Some(SwapChain {
            backbuffers: Vec::new(),
            params: p.clone(),
        }),
        ..Object::default()
    };
    let chain_id = add(cpu, chain, V_SWAPCHAIN8, 1);
    if chain_id == 0 {
        return Some(com::E_OUTOFMEMORY);
    }
    let size = (p[PP_WIDTH], p[PP_HEIGHT]);
    for _ in 0..p[PP_COUNT] {
        let made = resource::make_dd(cpu, id, Role::Target, size, p[PP_FORMAT], 0);
        let (ids, root) = match made {
            Ok(m) => m,
            Err(e) => {
                super::release(cpu, chain_id);
                return Some(e);
            }
        };
        let s = resource::new_surface(
            cpu,
            id,
            ids[0],
            root,
            p[PP_FORMAT],
            USAGE_RENDERTARGET,
            POOL_DEFAULT,
            true,
        );
        if let Some(o) = object(cpu, s) {
            o.swapchain = chain_id;
        }
        if let Some(c) = object(cpu, chain_id).and_then(|o| o.chain.as_mut()) {
            c.backbuffers.push(s);
        }
    }
    write_params(cpu, at, &p, nine);
    let iface = super::iface(cpu, chain_id);
    com::write_out(cpu, out, iface);
    Some(D3D_OK)
}

/// Reset(this, params): the swap chain made again, and the state as a
/// new device's. The program has to have let go of every resource in
/// D3DPOOL_DEFAULT first.
pub fn reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, (nine, focus, old)) = hr!(read(cpu, this, |d| {
        (d.nine.is_some(), d.focus, d.params.clone())
    }));
    let Some(mut p) = read_params(cpu, at, nine) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let window = if p[PP_WINDOW] != 0 {
        p[PP_WINDOW]
    } else {
        focus
    };
    if p[PP_WINDOWED] == 0 && focus == 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    hr!(check_params(cpu, &mut p, window));
    let in_default = state(cpu).ids(|o| {
        o.device == id
            && o.refs > 0
            && o.container == 0
            && !o.implicit
            && (o.surface.as_ref().is_some_and(|s| s.pool == POOL_DEFAULT)
                || o.texture.as_ref().is_some_and(|t| t.pool == POOL_DEFAULT)
                || o.buffer.as_ref().is_some_and(|b| b.pool == POOL_DEFAULT))
    });
    if !in_default.is_empty() {
        return Some(D3DERR_INVALIDCALL);
    }
    super::states::unbind(cpu, id);
    set_targets(cpu, id, 0, 0);
    drop_chain(cpu, id);
    let chain = match build(cpu, id, &p) {
        Ok(c) => c,
        Err(_) => {
            // Back as it was, if it can be.
            if let Ok(c) = build(cpu, id, &old) {
                use_chain(cpu, id, c, old);
                super::states::defaults(cpu, id);
            }
            return Some(D3DERR_INVALIDCALL);
        }
    };
    if let Some(dev) = get(cpu, id) {
        dev.window = window;
        dev.in_scene = false;
    }
    use_chain(cpu, id, chain, p.clone());
    super::states::defaults(cpu, id);
    write_params(cpu, at, &p, nine);
    cover_screen(cpu, id, false)
}

/// CreateDevice or Reset made the device `id`'s buffers: in full screen
/// its device window covers the screen of the mode it took, after
/// CreateDevice (`created`) activates the focus window
/// (`directdraw::cover_screen_with`). D3D_OK.
fn cover_screen(cpu: &mut Cpu, id: u32, created: bool) -> Option<u32> {
    match get(cpu, id) {
        Some(d) if d.params.get(PP_WINDOWED) == Some(&0) => {
            let (window, focus) = (d.window, d.focus);
            directdraw::cover_screen_with(cpu, window, focus, created)
        }
        _ => Some(D3D_OK),
    }
}

/// The rectangle (left, top, right, bottom) at `at`, if there is one.
pub fn read_rect(cpu: &mut Cpu, at: u32) -> Option<Rect> {
    if at == 0 || !cpu.bus.guest_probe(at, 16, false) {
        return None;
    }
    Some(Rect::read(cpu, at))
}

/// Present (or a swap chain's Present) of the device `device`'s back
/// buffer `back` (a surface of Direct3D 8's) with the parameters `p`.
#[allow(clippy::too_many_arguments)]
pub fn present_buffer(
    cpu: &mut Cpu,
    device: u32,
    back: u32,
    p: &[u32],
    src: u32,
    dst: u32,
    override_window: u32,
) -> Option<u32> {
    let Some((front, front_iface, focus)) =
        get(cpu, device).map(|d| (d.front, d.front_iface, d.focus))
    else {
        return Some(D3DERR_INVALIDCALL);
    };
    let back_dd = dd_surface_of(cpu, back);
    if dd_surface::lost(cpu, back_dd) {
        return Some(D3DERR_DEVICELOST);
    }
    if p[PP_WINDOWED] == 0 {
        // Full screen: the flip chain goes round, at the next frame but
        // for D3DPRESENT_INTERVAL_IMMEDIATE. Flip waits for the frame
        // rate cap's turn whatever the flags (`surface::frame_held`). An
        // immediate one doesn't wait for a swap still waiting on the card.
        let flags = if p[PP_INTERVAL] == PRESENT_INTERVAL_IMMEDIATE {
            dd_surface::DDFLIP_NOVSYNC | dd_surface::DDFLIP_DONOTWAIT
        } else {
            dd_surface::DDFLIP_WAIT
        };
        let copy = matches!(p[PP_SWAPEFFECT], SWAPEFFECT_COPY | SWAPEFFECT_COPY_VSYNC);
        let hr = dd_surface::flip_waiting(cpu, &[front_iface, 0, flags], false)?;
        if hr != 0 {
            return Some(if hr == ddraw::DDERR_WASSTILLDRAWING {
                D3D_OK
            } else {
                D3DERR_INVALIDCALL
            });
        }
        if copy {
            // The back buffer keeps what it had: the front's pixels now.
            super::copy::copy_all(cpu, front, back_dd);
        }
        return Some(D3D_OK);
    }
    // A window shows the frame at once, when the frame rate cap lets it.
    let now = cpu.bus.clock.now_ns();
    let at = match crate::win32::pace::turn(cpu, now, None, D3D_OK) {
        Ok(at) => at,
        Err(wait) => return wait,
    };
    crate::win32::pace::shown(cpu, at);
    shadow::expose(cpu, back_dd);
    let window = if override_window != 0 {
        override_window
    } else if p[PP_WINDOW] != 0 {
        p[PP_WINDOW]
    } else {
        focus
    };
    let src = read_rect(cpu, src);
    let dst = read_rect(cpu, dst);
    super::copy::present_window(cpu, back_dd, src, dst, window);
    Some(D3D_OK)
}

/// Present(this, source rect, dest rect, window override, dirty region).
pub fn present(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, src, dst, window, _] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, first) = hr!(read(cpu, this, |d| {
        Some((*d.backbuffers.first()?, d.params.clone()))
    }));
    let Some((back, p)) = first else {
        return Some(D3DERR_INVALIDCALL);
    };
    present_buffer(cpu, id, back, &p, src, dst, window)
}

/// The back buffer `index` of the device's swap chain or of an
/// additional one, given at `out` with a reference.
pub fn give_back_buffer(cpu: &mut Cpu, list: &[u32], index: u32, kind: u32, out: u32) -> u32 {
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return D3DERR_INVALIDCALL;
    }
    // D3DBACKBUFFER_TYPE_MONO.
    if kind != 0 {
        return D3DERR_INVALIDCALL;
    }
    let Some(&b) = list.get(index as usize) else {
        return D3DERR_INVALIDCALL;
    };
    super::give(cpu, b, out);
    D3D_OK
}

/// GetBackBuffer(this, index, type, out).
pub fn get_back_buffer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, index, kind, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, backs) = hr!(read(cpu, this, |d| d.backbuffers.clone()));
    Some(give_back_buffer(cpu, &backs, index, kind, out))
}

/// GetRasterStatus(this, status): D3DRASTER_STATUS.
pub fn get_raster_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, dd_iface) = hr!(read(cpu, this, |d| d.dd_iface));
    if at == 0 || !cpu.bus.guest_probe(at, 8, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    let hr = directdraw::get_scan_line(cpu, &[dd_iface, at + 4]).unwrap_or(0);
    let blank = hr == ddraw::DDERR_VERTICALBLANKINPROGRESS;
    cpu.bus.guest_write_32(at, blank as u32);
    if blank {
        cpu.bus.guest_write_32(at + 4, 0);
    }
    Some(D3D_OK)
}

/// The identity ramp.
pub fn identity_gamma() -> Vec<u16> {
    (0..768).map(|i| ((i % 256) * 257) as u16).collect()
}

/// SetGammaRamp(this, flags, ramp): kept, and the display's on a
/// full-screen device where the display has a ramp
/// (`screen::set_gamma_ramp`). On Windows it changes nothing on a
/// windowed device.
pub fn set_gamma_ramp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, _, at] = args[..] else {
        return Some(0);
    };
    let Ok(id) = this_id(cpu, this) else {
        return Some(0);
    };
    if at == 0 || !cpu.bus.guest_probe(at, 1536, false) {
        return Some(0);
    }
    let ramp: screen::GammaRamp = std::array::from_fn(|i| cpu.bus.guest_read_16(at + 2 * i as u32));
    let Some(d) = get(cpu, id) else {
        return Some(0);
    };
    d.gamma = ramp.to_vec();
    if d.params.get(PP_WINDOWED) == Some(&0) {
        screen::set_gamma_ramp(cpu, &ramp);
    }
    Some(0)
}

/// GetGammaRamp(this, ramp): a full-screen device's is the display's
/// where the display has one (`screen::gamma_ramp`), so that after a
/// `Reset`, whose mode set brings the identity back, it is the one the
/// screen shows, as on Windows, where it is the display driver's. Other
/// devices give back the ramp they were given.
pub fn get_gamma_ramp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(0);
    };
    let full_screen = read(cpu, this, |d| d.params.get(PP_WINDOWED) == Some(&0));
    let Ok((id, full_screen)) = full_screen else {
        return Some(0);
    };
    if at == 0 || !cpu.bus.guest_probe(at, 1536, true) {
        return Some(0);
    }
    let ramp = match full_screen.then(|| screen::gamma_ramp(cpu)).flatten() {
        Some(display) => display.to_vec(),
        None => match get(cpu, id) {
            Some(d) if d.gamma.len() == 768 => d.gamma.clone(),
            _ => identity_gamma(),
        },
    };
    for (i, v) in ramp.iter().enumerate() {
        cpu.bus.guest_write_16(at + 2 * i as u32, *v);
    }
    Some(0)
}

/// SetRenderTarget(this, target, depth): a NULL target keeps the one
/// there is; a NULL depth buffer draws without one.
pub fn set_render_target(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, target, depth] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_id(cpu, this));
    let new_target = if target != 0 {
        let (t, s) = hr!(resource::surface_of(cpu, target));
        if s.usage & USAGE_RENDERTARGET == 0 {
            return Some(D3DERR_INVALIDCALL);
        }
        t
    } else {
        get(cpu, id).map_or(0, |d| d.target)
    };
    let new_depth = if depth != 0 {
        let (z, s) = hr!(resource::surface_of(cpu, depth));
        if s.usage & USAGE_DEPTHSTENCIL == 0 {
            return Some(D3DERR_INVALIDCALL);
        }
        z
    } else {
        0
    };
    let size = |cpu: &mut Cpu, id: u32| {
        state(cpu)
            .object(id)
            .and_then(|o| o.surface.as_ref())
            .map_or((0, 0), |s| (s.width, s.height))
    };
    if new_depth != 0 {
        let (tw, th) = size(cpu, new_target);
        let (zw, zh) = size(cpu, new_depth);
        if zw < tw || zh < th {
            return Some(D3DERR_INVALIDCALL);
        }
    }
    set_targets(cpu, id, new_target, new_depth);
    Some(D3D_OK)
}

/// GetRenderTarget(this, out).
pub fn get_render_target(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, target) = hr!(read(cpu, this, |d| d.target));
    if target == 0 {
        com::write_out(cpu, out, 0);
        return Some(D3DERR_NOTFOUND);
    }
    if !super::give(cpu, target, out) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

/// GetDepthStencilSurface(this, out).
pub fn get_depth_stencil_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, depth) = hr!(read(cpu, this, |d| d.depth));
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    if depth == 0 {
        com::write_out(cpu, out, 0);
        return Some(D3DERR_NOTFOUND);
    }
    super::give(cpu, depth, out);
    Some(D3D_OK)
}

/// BeginScene(this).
pub fn begin_scene(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(this_id(cpu, args[0]));
    let Some(d) = get(cpu, id) else {
        return Some(D3DERR_INVALIDCALL);
    };
    if d.in_scene {
        return Some(D3DERR_INVALIDCALL);
    }
    d.in_scene = true;
    Some(D3D_OK)
}

/// EndScene(this): what the card drew is in the render target.
pub fn end_scene(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(this_id(cpu, args[0]));
    let Some(d) = get(cpu, id) else {
        return Some(D3DERR_INVALIDCALL);
    };
    if !d.in_scene {
        return Some(D3DERR_INVALIDCALL);
    }
    d.in_scene = false;
    let target = d.target;
    let target = dd_surface_of(cpu, target);
    shadow::expose(cpu, target);
    Some(D3D_OK)
}

// D3DCLEAR_ flags.
const CLEAR_TARGET: u32 = 1;
const CLEAR_ZBUFFER: u32 = 2;
const CLEAR_STENCIL: u32 = 4;

/// Clear(this, count, rects, flags, color, z, stencil): the rectangles
/// (D3DRECTs), or all of the viewport.
pub fn clear(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, rects_at, flags, color, z, stencil] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_id(cpu, this));
    if flags & !(CLEAR_TARGET | CLEAR_ZBUFFER | CLEAR_STENCIL) != 0 || flags == 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    let depth = get(cpu, id).map_or(0, |d| d.depth);
    if flags & (CLEAR_ZBUFFER | CLEAR_STENCIL) != 0 && depth == 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    // A stencil is cleared where the depth buffer has one.
    let has_stencil = state(cpu)
        .object(depth)
        .and_then(|o| o.surface.as_ref())
        .is_some_and(|s| s.format == resource::FMT_D24S8);
    if flags & CLEAR_STENCIL != 0 && !has_stencil {
        return Some(D3DERR_INVALIDCALL);
    }
    let Some(inner_id) = get(cpu, id).map(|d| d.inner) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let Some((v, scissor)) = inner_device::get(cpu, inner_id).map(|i| (i.viewport, i.scissor))
    else {
        return Some(D3DERR_INVALIDCALL);
    };
    let mut view = [
        v.x as i32,
        v.y as i32,
        (v.x + v.width) as i32,
        (v.y + v.height) as i32,
    ];
    // Direct3D 9's scissor test cuts a clear down too
    // (`d3d9::states::sync_scissor`).
    if let Some(s) = scissor {
        let s = s.map(|v| v as i32);
        view = [
            view[0].max(s[0]),
            view[1].max(s[1]),
            view[2].min(s[2]),
            view[3].min(s[3]),
        ];
        if view[0] >= view[2] || view[1] >= view[3] {
            return Some(D3D_OK);
        }
    }
    let mut rects = Vec::new();
    if count > 0 && rects_at != 0 {
        if count > 0x1_0000 || !cpu.bus.guest_probe(rects_at, count as usize * 16, false) {
            return Some(D3DERR_INVALIDCALL);
        }
        for i in 0..count {
            let r: [i32; 4] = std::array::from_fn(|k| {
                cpu.bus.guest_read_32(rects_at + 16 * i + 4 * k as u32) as i32
            });
            let c = [
                r[0].max(view[0]),
                r[1].max(view[1]),
                r[2].min(view[2]),
                r[3].min(view[3]),
            ];
            if c[0] < c[2] && c[1] < c[3] {
                rects.push(c);
            }
        }
        if rects.is_empty() {
            return Some(D3D_OK);
        }
    } else {
        rects.push(view);
    }
    let fill = hal::Fill {
        target: (flags & CLEAR_TARGET != 0).then_some(color),
        depth: (flags & CLEAR_ZBUFFER != 0).then(|| f32::from_bits(z).clamp(0.0, 1.0)),
        stencil: (flags & CLEAR_STENCIL != 0).then_some(stencil),
    };
    // The inner device is lent, not copied: no HAL's clear looks it up
    // by its id (`inner_device::lend`).
    inner_device::lend(cpu, inner_id, |cpu, dev| hal::clear(cpu, dev, &rects, fill));
    Some(D3D_OK)
}

/// ValidateDevice(this, passes): whether the card draws with the
/// texture stages as they are, in one pass: no more stages than the
/// caps' MaxTextureBlendStages, and a texture only in the first
/// MaxSimultaneousTextures of them, as Direct3D 7's ValidateDevice
/// has it.
pub fn validate_device(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, (dd, stages_now)) = hr!(read(cpu, this, |d| (d.dd, d.stages.clone())));
    // A lost device's, with the Voodoo3's driver on Windows 98 SE
    // (`lost`).
    if lost(cpu, id) {
        return Some(D3DERR_DRIVERINTERNALERROR);
    }
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    let offer = hal::card(cpu, dd);
    let tmus = offer.map_or(1, |offer| offer.units) as usize;
    let kind = offer.map_or(hal::Kind::Voodoo, |offer| offer.kind);
    // A card with a stage for each texture unit says 0 stages.
    let stages = match hal::description(kind).stages {
        0 => tmus,
        stages => stages as usize,
    };
    let stage = |s: usize, t: usize| stages_now[s * 32 + t];
    // D3DTA_TEXTURE in one of the arguments of the stage's colour
    // (COLORARG1, 2 and 0) or alpha (ALPHAARG1, 2 and 0) operation.
    let texture = |s: usize, op: usize, args: [usize; 3]| {
        stage(s, op) != 1 && args.iter().any(|&a| stage(s, a) & 0xF == 2)
    };
    let textured = |s: usize| texture(s, 1, [2, 3, 26]) || texture(s, 4, [5, 6, 27]);
    let mut used = 0;
    for s in 0..STAGES {
        let (op, aop) = (stage(s, 1), stage(s, 4));
        if op == 1 {
            break;
        }
        if !hal::can_do(kind, op, 8) {
            return Some(D3DERR_UNSUPPORTEDCOLOROPERATION);
        }
        if aop != 1 && !hal::can_do(kind, aop, 8) {
            return Some(D3DERR_UNSUPPORTEDALPHAOPERATION);
        }
        used += 1;
    }
    if used > stages || (tmus..used).any(textured) {
        return Some(D3DERR_TOOMANYOPERATIONS);
    }
    cpu.bus.guest_write_32(out, 1);
    Some(D3D_OK)
}

/// GetInfo(this, id, info, size): the driver has none of the queries.
pub fn get_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(this_id(cpu, args[0]));
    Some(com::S_FALSE)
}

// IDirect3DSwapChain8.

/// The swap chain `this` is.
fn chain_of(cpu: &mut Cpu, this: u32) -> Result<(u32, SwapChain, u32), u32> {
    let (vtable, id) = of(cpu, this).ok_or(D3DERR_INVALIDCALL)?;
    if vtable != V_SWAPCHAIN8 {
        return Err(D3DERR_INVALIDCALL);
    }
    let o = state(cpu).object(id).cloned().ok_or(D3DERR_INVALIDCALL)?;
    let c = o.chain.ok_or(D3DERR_INVALIDCALL)?;
    Ok((id, c, o.device))
}

/// Present(this, source rect, dest rect, window override, dirty region).
pub fn swap_chain_present(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, src, dst, window, _] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, c, device) = hr!(chain_of(cpu, this));
    let Some(&back) = c.backbuffers.first() else {
        return Some(D3DERR_INVALIDCALL);
    };
    present_buffer(cpu, device, back, &c.params, src, dst, window)
}

/// GetBackBuffer(this, index, type, out).
pub fn swap_chain_get_back_buffer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, index, kind, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, c, _) = hr!(chain_of(cpu, this));
    Some(give_back_buffer(cpu, &c.backbuffers, index, kind, out))
}
