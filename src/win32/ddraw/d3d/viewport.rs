//! Viewports: IDirect3DViewport to IDirect3DViewport3, Direct3D 3 to
//! 6's way of saying where on the render target a device draws, and
//! with which lights. A viewport is added to a device, which holds it,
//! and the device's current viewport is the one it draws with.
//!
//! D3DVIEWPORT (Direct3D 3's) scales x/w and y/w from the rectangle's
//! middle; D3DVIEWPORT2 maps a clip volume onto the rectangle. Whichever
//! was set last is the one used. D3DVIEWPORT reads back with scales
//! worked out from the clip volume, D3DVIEWPORT2 with the rectangle and
//! depths alone after a D3DVIEWPORT.

use super::super::{
    DDERR_ALREADYINITIALIZED, DDERR_INVALIDOBJECT, DDERR_INVALIDPARAMS, DDERR_UNSUPPORTED, V_LIGHT,
};
use super::device::{self, HANDLE_MATERIAL};
use super::pipeline::{ViewMap, multiply, transform};
use super::{D3D_OK, D3DERR_VIEWPORTHASNODEVICE, probe, read_dwords, write_dwords};
use crate::cpu::Cpu;
use crate::win32::com;

/// A viewport.
#[derive(Clone, Debug, Default)]
pub struct Viewport {
    /// The version of IDirect3D it was made through.
    pub version: u32,
    /// The device it was added to.
    pub device: u32,
    /// Whether D3DVIEWPORT2 was set last, and whether either was.
    pub v2: bool,
    pub set: bool,
    /// The words of D3DVIEWPORT or D3DVIEWPORT2 after the size.
    pub data: [u32; 10],
    /// Its lights, and the interfaces of them it holds.
    pub lights: Vec<(u32, u32)>,
    /// The background material's handle, and the background depth
    /// surface's interface.
    pub background: u32,
    pub depth: u32,
}

crate::state_fields!(Viewport {
    version,
    device,
    v2,
    set,
    data,
    lights,
    background,
    depth
});

/// The viewport of the interface `this`: its id.
pub fn viewport_of(cpu: &mut Cpu, this: u32) -> Result<u32, u32> {
    let (_, id) = super::of(cpu, this).ok_or(DDERR_INVALIDOBJECT)?;
    get(cpu, id).ok_or(DDERR_INVALIDOBJECT)?;
    Ok(id)
}

fn get(cpu: &mut Cpu, id: u32) -> Option<&mut Viewport> {
    super::object(cpu, id)?.viewport.as_mut()
}

/// How the viewport `id` maps clip coordinates to the screen, if it was
/// set.
pub fn view_map(cpu: &mut Cpu, id: u32) -> Option<ViewMap> {
    let v = get(cpu, id)?.clone();
    if !v.set {
        return None;
    }
    let d = v.data;
    let f = |i: usize| f32::from_bits(d[i]);
    Some(if v.v2 {
        ViewMap::v2(
            [d[0], d[1], d[2], d[3]],
            [f(4), f(5), f(6), f(7)],
            f(8),
            f(9),
        )
    } else {
        ViewMap::v1(d[0], d[1], d[2], d[3], [f(4), f(5)], [f(6), f(7)])
    })
}

/// The device that the viewport `id` was added to last, or 0.
pub fn device(cpu: &mut Cpu, id: u32) -> u32 {
    get(cpu, id).map_or(0, |v| v.device)
}

/// Whether the viewport `id` is on the device `device`.
pub fn is_on(cpu: &mut Cpu, id: u32, device: u32) -> bool {
    get(cpu, id).is_some_and(|v| v.device == device)
}

/// A new viewport on the device `device`, for Retained Mode. Its id.
pub fn add_to(cpu: &mut Cpu, device: u32) -> u32 {
    let owner = super::super::state(cpu).object(device).map_or(0, |o| o.owner);
    let made = super::D3dObject {
        viewport: Some(Viewport {
            version: 1,
            device,
            ..Viewport::default()
        }),
        ..super::D3dObject::default()
    };
    let object = super::super::Object {
        owner,
        d3d: Some(made),
        ..super::super::Object::default()
    };
    let id = super::super::add_object(cpu, object);
    let iface = super::super::iface(cpu, id, super::super::V_VIEWPORT1);
    super::super::add_ref(cpu, iface);
    if let Some(d) = super::device::get(cpu, device) {
        d.viewports.push((id, iface));
    }
    id
}

/// Give the viewport `id` the part `area` of its target, whose longer side
/// goes from -1 to 1, and the other from -`most` to `most`. These are the
/// numbers Windows 98 SE gives Retained Mode's
/// (fixtures/probe-d3drm-user).
pub fn set_area(cpu: &mut Cpu, id: u32, area: [u32; 4], most: [f32; 2]) {
    let [x, y, width, height] = area;
    let half = (width.max(height) as f32 / 2.0).to_bits();
    let [most_x, most_y] = most.map(f32::to_bits);
    if let Some(v) = get(cpu, id) {
        let (one, zero) = (1.0f32.to_bits(), 0.0f32.to_bits());
        v.data = [x, y, width, height, half, half, most_x, most_y, zero, one];
        v.v2 = false;
        v.set = true;
    }
}

/// Give the viewport `id` these lights, each D3DLIGHT's words after its
/// size, for Retained Mode. `ours` are the ones that it had from here
/// before, which are used again. The program's own stay, after these. The
/// ids of the lights.
pub fn set_lights(cpu: &mut Cpu, id: u32, ours: &[u32], lights: &[[u32; 18]]) -> Vec<u32> {
    let Some(v) = get(cpu, id) else {
        return Vec::new();
    };
    let list = std::mem::take(&mut v.lights);
    let (old, others): (Vec<_>, Vec<_>) = list.into_iter().partition(|l| ours.contains(&l.0));
    let mut old = old.into_iter();
    let mut now = Vec::with_capacity(lights.len() + others.len());
    for light in lights {
        let (lid, held) = old.next().unwrap_or_else(|| new_light(cpu, id));
        super::light::put(cpu, lid, light);
        now.push((lid, held));
    }
    for (lid, held) in old {
        if let Some(l) = super::object(cpu, lid).and_then(|o| o.light.as_mut()) {
            l.viewport = 0;
        }
        super::super::release(cpu, held);
    }
    let ids = now.iter().map(|l| l.0).collect();
    now.extend(others);
    if let Some(v) = get(cpu, id) {
        v.lights = now;
    }
    ids
}

/// A new light for the viewport `id`: its id, and its interface with a
/// reference.
fn new_light(cpu: &mut Cpu, id: u32) -> (u32, u32) {
    let owner = super::super::state(cpu).object(id).map_or(0, |o| o.owner);
    let made = super::D3dObject {
        light: Some(super::LightObject {
            version: 1,
            viewport: id,
            ..Default::default()
        }),
        ..super::D3dObject::default()
    };
    let object = super::super::Object {
        owner,
        d3d: Some(made),
        ..super::super::Object::default()
    };
    let lid = super::super::add_object(cpu, object);
    let held = super::super::iface(cpu, lid, V_LIGHT);
    super::super::add_ref(cpu, held);
    (lid, held)
}

/// Take the viewport `id` from the device `device`, which gives its
/// references up. The viewport can be on another device too.
pub fn take_from_device(cpu: &mut Cpu, id: u32, device: u32) {
    if let Some(v) = get(cpu, id)
        && v.device == device
    {
        v.device = 0;
    }
    let Some(d) = super::device::get(cpu, device) else {
        return;
    };
    let current = std::mem::take(&mut d.current);
    let current = match current.0 == id {
        true => current.1,
        false => {
            d.current = current;
            0
        }
    };
    let on = d.viewports.iter().position(|v| v.0 == id);
    let held = on.map_or(0, |i| d.viewports.remove(i).1);
    for held in [current, held] {
        if held != 0 {
            super::super::release(cpu, held);
        }
    }
}

/// The viewport `id` goes: it lets go of its lights.
pub fn destroyed(cpu: &mut Cpu, _id: u32, v: Viewport) {
    for (light, iface) in v.lights {
        if let Some(l) = super::object(cpu, light).and_then(|o| o.light.as_mut()) {
            l.viewport = 0;
        }
        super::super::release(cpu, iface);
    }
}

/// Initialize(this, d3d): it was.
pub fn initialize(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(DDERR_ALREADYINITIALIZED)
}

/// D3DVIEWPORT and D3DVIEWPORT2's size.
const SIZE: u32 = 44;

/// Read a viewport structure the program gave.
fn read(cpu: &mut Cpu, at: u32) -> Result<[u32; 10], u32> {
    if !probe(cpu, at, SIZE, false) || cpu.bus.guest_read_32(at) != SIZE {
        return Err(DDERR_INVALIDPARAMS);
    }
    Ok(read_dwords::<10>(cpu, at + 4))
}

/// Where a viewport structure is to be written: an error if it can't.
fn check_out(cpu: &mut Cpu, at: u32) -> Result<(), u32> {
    if !probe(cpu, at, SIZE, true) || cpu.bus.guest_read_32(at) != SIZE {
        return Err(DDERR_INVALIDPARAMS);
    }
    Ok(())
}

/// GetViewport(this, viewport): D3DVIEWPORT. Windows keeps a viewport
/// as its clip volume and gives the scales back worked out from it, the
/// rectangle's size over the volume's, rather than the scales set: Wine's
/// d3d.c finds infinite scales for a volume of no size, whichever
/// structure set it. The depths are 0 and 1.
pub fn get_viewport(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(viewport_of(cpu, this));
    hr!(check_out(cpu, at));
    let v = get(cpu, id).cloned().unwrap_or_default();
    let mut d = v.data;
    let f = |i: usize| f32::from_bits(d[i]);
    // The volume's width and height: twice the maximum of a
    // D3DVIEWPORT, the clip size of a D3DVIEWPORT2.
    let (w, h) = if v.v2 {
        (f(6), f(7))
    } else {
        (2.0 * f(6), 2.0 * f(7))
    };
    if v.set {
        d[4] = (d[2] as f32 / w).to_bits();
        d[5] = (d[3] as f32 / h).to_bits();
        d[6] = (w / 2.0).to_bits();
        d[7] = (h / 2.0).to_bits();
        d[8] = 0.0f32.to_bits();
        d[9] = 1.0f32.to_bits();
    }
    write_dwords(cpu, at + 4, &d);
    Some(D3D_OK)
}

/// SetViewport(this, viewport): D3DVIEWPORT, whose depths are 0 to 1
/// whatever it says.
pub fn set_viewport(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(viewport_of(cpu, this));
    let mut d = hr!(read(cpu, at));
    d[8] = 0.0f32.to_bits();
    d[9] = 1.0f32.to_bits();
    if let Some(v) = get(cpu, id) {
        v.data = d;
        v.v2 = false;
        v.set = true;
    }
    Some(D3D_OK)
}

/// GetViewport2(this, viewport): D3DVIEWPORT2.
pub fn get_viewport2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(viewport_of(cpu, this));
    hr!(check_out(cpu, at));
    let v = get(cpu, id).cloned().unwrap_or_default();
    let mut d = v.data;
    if !v.v2 {
        // The rectangle and depths; no clip volume.
        d[4..8].fill(0);
    }
    write_dwords(cpu, at + 4, &d);
    Some(D3D_OK)
}

/// SetViewport2(this, viewport): D3DVIEWPORT2.
pub fn set_viewport2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(viewport_of(cpu, this));
    let d = hr!(read(cpu, at));
    if let Some(v) = get(cpu, id) {
        v.data = d;
        v.v2 = true;
        v.set = true;
    }
    Some(D3D_OK)
}

// D3DTRANSFORM_ and D3DCLIP_ flags.
const D3DTRANSFORM_CLIPPED: u32 = 0x1;
const D3DTRANSFORM_UNCLIPPED: u32 = 0x2;
const D3DCLIP_LEFT: u32 = 0x1;
const D3DCLIP_RIGHT: u32 = 0x2;
const D3DCLIP_TOP: u32 = 0x4;
const D3DCLIP_BOTTOM: u32 = 0x8;
const D3DCLIP_FRONT: u32 = 0x10;
const D3DCLIP_BACK: u32 = 0x20;

/// TransformVertices(this, count, data, flags, offscreen): transform
/// D3DTRANSFORMDATA's vertices with the device's matrices onto the
/// viewport. With D3DTRANSFORM_CLIPPED each also gets its homogeneous
/// coordinates and clip flags, and a vertex outside is left as its clip
/// coordinates; the flags of a single vertex are given at `offscreen`
/// (ported from Wine's viewport.c).
pub fn transform_vertices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, data, flags, offscreen] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(viewport_of(cpu, this));
    if flags & (D3DTRANSFORM_CLIPPED | D3DTRANSFORM_UNCLIPPED) == 0 {
        return Some(DDERR_INVALIDPARAMS);
    }
    let Some(v) = get(cpu, id).cloned() else {
        return Some(DDERR_INVALIDOBJECT);
    };
    let Some(t) = device::get(cpu, v.device).map(|d| d.transforms.clone()) else {
        return Some(D3DERR_VIEWPORTHASNODEVICE);
    };
    if !probe(cpu, data, 52, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let [_, input, in_size, output, out_size, h_out] = read_dwords::<6>(cpu, data);
    let m = multiply(&multiply(&t[1], &t[2]), &t[3]);
    let d = v.data;
    let f = |i: usize| f32::from_bits(d[i]);
    let (width, height) = (d[2] as f32, d[3] as f32);
    let (scale_x, scale_y) = if v.v2 {
        let s = |size: f32, clip: f32| if clip != 0.0 { size / clip } else { size };
        (s(width, f(6)), s(height, f(7)))
    } else {
        (f(4), f(5))
    };
    let clipped = flags & D3DTRANSFORM_CLIPPED != 0;
    let mut last_flags = 0;
    for i in 0..count {
        let src = input.wrapping_add(i.wrapping_mul(in_size));
        let dst = output.wrapping_add(i.wrapping_mul(out_size));
        let h = h_out.wrapping_add(16 * i);
        if !probe(cpu, src, 12, false)
            || !probe(cpu, dst, 16, true)
            || clipped && !probe(cpu, h, 16, true)
        {
            return Some(DDERR_INVALIDPARAMS);
        }
        let p = read_dwords::<3>(cpu, src).map(f32::from_bits);
        let [x, y, z, w] = transform([p[0], p[1], p[2], 1.0], &m);
        if clipped {
            let mut c = 0;
            if x * scale_x > width * 0.5 {
                c |= D3DCLIP_RIGHT;
            }
            if x * scale_x <= -width * 0.5 {
                c |= D3DCLIP_LEFT;
            }
            if y * scale_y > height * 0.5 {
                c |= D3DCLIP_TOP;
            }
            if y * scale_y <= -height * 0.5 {
                c |= D3DCLIP_BOTTOM;
            }
            if z < 0.0 {
                c |= D3DCLIP_FRONT;
            }
            if z > 1.0 {
                c |= D3DCLIP_BACK;
            }
            write_dwords(cpu, h, &[c, x.to_bits(), y.to_bits(), z.to_bits()]);
            last_flags = c;
            if c != 0 {
                write_dwords(cpu, dst, &[x, y, z, w].map(f32::to_bits));
                continue;
            }
        }
        let rhw = 1.0 / w;
        let out = [
            (d[2] / 2).wrapping_add(d[0]) as f32 + x * rhw * scale_x,
            (d[3] / 2).wrapping_add(d[1]) as f32 - y * rhw * scale_y,
            z * rhw,
            rhw,
        ];
        write_dwords(cpu, dst, &out.map(f32::to_bits));
    }
    if count == 1 && clipped {
        com::write_out(cpu, offscreen, last_flags);
    } else if probe(cpu, offscreen, 4, true) && cpu.bus.guest_read_32(offscreen) != 0 {
        cpu.bus.guest_write_32(offscreen, 0);
    }
    Some(D3D_OK)
}

/// LightElements(this, count, data): Direct3D never had it.
pub fn light_elements(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(DDERR_UNSUPPORTED)
}

/// SetBackground(this, material): a material handle of a device of the
/// viewport's DirectDraw object, or 0.
pub fn set_background(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, h] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(viewport_of(cpu, this));
    if h != 0 {
        let owner = super::super::state(cpu).object(id).map_or(0, |o| o.owner);
        let known = super::super::state(cpu).objects.iter().flatten().any(|o| {
            o.owner == owner
                && o.d3d
                    .as_ref()
                    .and_then(|d| d.device.as_ref())
                    .is_some_and(|d| d.handle(h, HANDLE_MATERIAL).is_some())
        });
        if !known {
            return Some(DDERR_INVALIDPARAMS);
        }
    }
    if let Some(v) = get(cpu, id) {
        v.background = h;
    }
    Some(D3D_OK)
}

/// GetBackground(this, material, valid).
pub fn get_background(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, h, valid] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(viewport_of(cpu, this));
    let b = get(cpu, id).map_or(0, |v| v.background);
    if valid != 0 {
        com::write_out(cpu, valid, (b != 0) as u32);
    }
    if h != 0 {
        com::write_out(cpu, h, b);
    }
    Some(D3D_OK)
}

/// SetBackgroundDepth(this, surface), and SetBackgroundDepth2.
pub fn set_background_depth(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, surface] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(viewport_of(cpu, this));
    if let Some(v) = get(cpu, id) {
        v.depth = surface;
    }
    Some(D3D_OK)
}

/// GetBackgroundDepth(this, out, valid), and GetBackgroundDepth2.
pub fn get_background_depth(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out, valid] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(viewport_of(cpu, this));
    let depth = get(cpu, id).map_or(0, |v| v.depth);
    if !com::write_out(cpu, out, depth) {
        return Some(DDERR_INVALIDPARAMS);
    }
    if depth != 0 {
        super::super::add_ref(cpu, depth);
    }
    if valid != 0 {
        com::write_out(cpu, valid, (depth != 0) as u32);
    }
    Some(D3D_OK)
}

/// Clear(this, count, rects, flags): the viewport's rectangles to its
/// background material's color and the depth buffer to its far end.
/// D3DCLEAR_ZBUFFER on a target without a depth buffer clears the
/// target alone and succeeds, as Windows does.
pub fn clear(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, rects, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    clear_with(cpu, this, count, rects, flags, None, 1.0)
}

/// Clear2(this, count, rects, flags, color, z, stencil). A clear of a
/// buffer the target doesn't have fails, and clears nothing, as
/// IDirect3DDevice7's Clear does (`device::missing_buffer`).
pub fn clear2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, rects, flags, color, z, stencil] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let given = Some((color, stencil));
    clear_with(cpu, this, count, rects, flags, given, f32::from_bits(z))
}

/// Clear the rectangles of the viewport's device's render target
/// (D3DCLEAR_TARGET) with a color, the given one or the background
/// material's diffuse color, of its depth buffer (D3DCLEAR_ZBUFFER)
/// with `z`, and of its stencil buffer (D3DCLEAR_STENCIL) with the
/// given value. `given` is Clear2's color and stencil value; Clear2
/// fails on a buffer the target doesn't have, and Clear skips the
/// missing depth buffer.
fn clear_with(
    cpu: &mut Cpu,
    this: u32,
    count: u32,
    rects: u32,
    flags: u32,
    given: Option<(u32, u32)>,
    z: f32,
) -> Option<u32> {
    let id = hr!(viewport_of(cpu, this));
    let Some(v) = get(cpu, id).cloned().filter(|v| v.device != 0) else {
        return Some(D3DERR_VIEWPORTHASNODEVICE);
    };
    if count != 0 && !probe(cpu, rects, count.saturating_mul(16), false) {
        return Some(DDERR_INVALIDPARAMS);
    }
    if let Some(held) = super::device::clear_held(cpu, v.device, flags) {
        return held;
    }
    // The device is lent, not copied: neither `missing_buffer`, the
    // material's lookup nor a HAL's clear looks it up by its id.
    let hr = super::device::lend(cpu, v.device, |cpu, d| {
        if given.is_some()
            && let Some(hr) = super::device::missing_buffer(cpu, d, flags)
        {
            return hr;
        }
        let stencil = given.map(|(_, stencil)| stencil);
        let color = given.map(|(color, _)| color).unwrap_or_else(|| {
            super::material::of_handle(cpu, d, v.background)
                .map_or(0, |m| super::pipeline::color(m.diffuse))
        });
        let area = [v.data[0], v.data[1], v.data[2], v.data[3]];
        let list = super::device::read_rects(cpu, rects, count);
        let list = super::device::clip_rects(list, if v.set { area } else { [0; 4] });
        if count != 0 && list.is_empty() {
            return D3D_OK;
        }
        let fill = super::hal::Fill {
            target: (flags & super::device::CLEAR_TARGET != 0).then_some(color),
            depth: (flags & super::device::CLEAR_ZBUFFER != 0).then_some(z),
            stencil: stencil.filter(|_| flags & super::device::CLEAR_STENCIL != 0),
        };
        super::hal::clear(cpu, d, &list, fill);
        D3D_OK
    });
    Some(hr.unwrap_or(D3D_OK))
}

/// AddLight(this, light): up to 8 lights a viewport.
pub fn add_light(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, light] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(viewport_of(cpu, this));
    let Ok(lid) = super::light::light_of(cpu, light) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    if super::object(cpu, lid)
        .and_then(|o| o.light.as_ref())
        .is_some_and(|l| l.viewport != 0)
    {
        return Some(super::D3DERR_LIGHTHASVIEWPORT);
    }
    if get(cpu, id).is_none_or(|v| v.lights.len() >= 8) {
        return Some(DDERR_INVALIDPARAMS);
    }
    super::super::add_ref(cpu, light);
    if let Some(v) = get(cpu, id) {
        v.lights.push((lid, light));
    }
    if let Some(l) = super::object(cpu, lid).and_then(|o| o.light.as_mut()) {
        l.viewport = id;
    }
    Some(D3D_OK)
}

/// DeleteLight(this, light).
pub fn delete_light(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, light] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(viewport_of(cpu, this));
    let Ok(lid) = super::light::light_of(cpu, light) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let Some(v) = get(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    let Some(i) = v.lights.iter().position(|l| l.0 == lid) else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, held) = v.lights.remove(i);
    if let Some(l) = super::object(cpu, lid).and_then(|o| o.light.as_mut()) {
        l.viewport = 0;
    }
    super::super::release(cpu, held);
    Some(D3D_OK)
}

/// NextLight(this, light, out, flags): D3DNEXT_NEXT (1), HEAD (2) or
/// TAIL (4), with a reference.
pub fn next_light(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, light, out, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let id = hr!(viewport_of(cpu, this));
    if !com::write_out(cpu, out, 0) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let list = get(cpu, id).map(|v| v.lights.clone()).unwrap_or_default();
    let next = match flags {
        2 => list.first().copied(),
        4 => list.last().copied(),
        1 => {
            let Ok(lid) = super::light::light_of(cpu, light) else {
                return Some(DDERR_INVALIDPARAMS);
            };
            list.iter()
                .position(|l| l.0 == lid)
                .and_then(|i| list.get(i + 1).copied())
        }
        _ => None,
    };
    match next {
        Some((lid, _)) => Some(super::super::give(cpu, lid, V_LIGHT, out)),
        None => Some(DDERR_INVALIDPARAMS),
    }
}
