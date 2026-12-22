//! What a Retained Mode viewport draws on Windows 98 SE.
//!
//! The scene goes through the immediate mode device that the program made
//! the Retained Mode device from. The vertices are lit here, and Direct3D
//! gets their colors. See fixtures/probe-d3drm-render.

use super::visual::{Group, Texture};
use super::{BAD_VALUE, Cpu, D3DRMERR_BADVALUE, frame, light, scene, viewport, visual};
use crate::win32::ddraw;
use crate::win32::ddraw::d3d::device as d3d;
use crate::win32::ddraw::d3d::pipeline::{self, Vertex};
use crate::win32::ddraw::d3d::{draw, hal, states};
use crate::win32::ddraw::surface;

type Matrix = [f32; 16];

/// The device and the part of its target that a viewport draws in.
pub(super) struct View {
    /// The immediate mode device's id.
    pub device: u32,
    pub quality: u32,
    /// Device2's SetRenderMode.
    pub mode: u32,
    pub area: [u32; 4],
    /// From the scene to the camera, and on to Direct3D's clip space.
    pub view: Matrix,
    pub projection: Matrix,
}

/// Clear's flags: the target, the depth buffer.
const CLEAR_TARGET: u32 = 1;
const CLEAR_DEPTH: u32 = 2;

/// Clear() fills the viewport with the background color of the scene that
/// its camera is in, and clears the depth buffer. Viewport2 has flags for
/// the two. Windows fills it with the scene's background image if there
/// is one, which this doesn't yet.
pub(super) fn clear(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = viewport::block(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let flags = args.get(1).copied().unwrap_or(CLEAR_TARGET | CLEAR_DEPTH);
    let Some(view) = viewport::view_of(cpu, at) else {
        return Some(BAD_VALUE);
    };
    let camera = viewport::camera_of(cpu, at);
    let top = frame::top(cpu, camera);
    let color = scene::with(cpu, top, |f| f.background);
    let [x, y, w, h] = view.area.map(|v| v as i32);
    let fill = hal::Fill {
        target: (flags & CLEAR_TARGET != 0).then_some(0xff00_0000 | color),
        depth: (flags & CLEAR_DEPTH != 0).then_some(1.0),
        stencil: None,
    };
    d3d::lend(cpu, view.device, |cpu, d| {
        hal::clear(cpu, d, &[[x, y, x + w, y + h]], fill);
    });
    Some(0)
}

/// A light of the scene, at its place in it.
struct Lamp {
    kind: u32,
    color: [f32; 3],
    position: [f32; 3],
    direction: [f32; 3],
    cone: [f32; 2],
}

/// A group of a mesh in the scene, with the color and the texture's
/// surface that count for it.
struct Shown {
    place: Matrix,
    color: u32,
    surface: u32,
    mesh: u32,
    group: usize,
}

// D3DRMLIGHTTYPE.
const AMBIENT: u32 = 0;
const POINT: u32 = 1;
const SPOT: u32 = 2;
const DIRECTIONAL: u32 = 3;

/// Render(frame): the frame and all under it. It clears nothing.
pub(super) fn render(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = viewport::block(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let top = match frame::argument(cpu, args[1]) {
        Ok(top) => top,
        Err(error) => return Some(error),
    };
    if viewport::view_of(cpu, at).is_none() {
        return Some(BAD_VALUE);
    }
    // Render brings every place in the scene up to date.
    let root = frame::top(cpu, top);
    let all = tree(cpu, root);
    for &(node, _) in &all {
        frame::transform::refresh(cpu, node);
    }
    let view = viewport::view_of(cpu, at)?;
    // The lights of the whole scene count, also when only a part of it
    // is drawn.
    let mut lamps = Vec::new();
    let there = places(cpu, &all, IDENTITY)?;
    for (&(node, _), place) in all.iter().zip(&there) {
        for lamp in light::lights_of(cpu, node) {
            let (kind, color) = light::kind_and_color(cpu, lamp);
            let cone = light::cone(cpu, lamp);
            lamps.push(Lamp {
                kind,
                color,
                position: [place[12], place[13], place[14]],
                direction: normal([place[8], place[9], place[10]]),
                cone,
            });
        }
    }
    let above = match frame::above(cpu, top) {
        0 => IDENTITY,
        parent => frame::transform::camera(cpu, parent).0,
    };
    let order = tree(cpu, top);
    let places = places(cpu, &order, above)?;
    let mut shown = Vec::new();
    for (&(node, above), &place) in order.iter().zip(&places) {
        let visuals = scene::visuals(cpu, node);
        if visuals.is_empty() {
            continue;
        }
        let own = material(cpu, &order, node, above);
        for at in visuals {
            let groups: Vec<(u32, u32)> = scene::state(cpu, |s| {
                let groups = s.meshes.get(&at).map(|mesh| mesh.groups.iter());
                let groups = groups.into_iter().flatten();
                groups.map(|g| (g.color, g.texture)).collect()
            });
            for (group, its) in groups.into_iter().enumerate() {
                let (color, texture) = own.unwrap_or(its);
                let surface = texture_surface(cpu, &view, texture);
                shown.push(Shown {
                    place,
                    color,
                    surface,
                    mesh: at,
                    group,
                });
            }
        }
    }
    // The call runs again after a missing page. Nothing is drawn yet.
    if cpu.bus.guest_faulted() {
        return None;
    }
    let saved = begin(cpu, &view);
    for shown in &shown {
        // The group is out of its mesh while it is drawn, which saves a
        // copy of its vertices.
        let swap = |cpu: &mut Cpu, group: &mut Group| {
            scene::state(cpu, |s| {
                let mesh = s.meshes.get_mut(&shown.mesh);
                if let Some(at) = mesh.and_then(|m| m.groups.get_mut(shown.group)) {
                    std::mem::swap(at, group);
                }
            });
        };
        let mut group = Group::default();
        swap(cpu, &mut group);
        draw_group(cpu, &view, &lamps, shown, &group);
        swap(cpu, &mut group);
    }
    end(cpu, &view, saved);
    Some(0)
}

/// A frame and all it shows: the frames under it, its frames among the
/// visuals, and what those show. Each has the index of the one above. A
/// frame can be there more than once, but not under itself.
fn tree(cpu: &mut Cpu, top: u32) -> Vec<(u32, Option<usize>)> {
    let mut order = vec![(top, None)];
    let mut i = 0;
    while i < order.len() && order.len() < 1 << 16 {
        let node = order[i].0;
        for child in frame::children(cpu, node) {
            order.push((child, Some(i)));
        }
        for child in scene::visual_frames(cpu, node) {
            let mut up = Some(i);
            while let Some(at) = up
                && order[at].0 != child
            {
                up = order[at].1;
            }
            if up.is_none() {
                order.push((child, Some(i)));
            }
        }
        i += 1;
    }
    order
}

/// The place in the scene of each frame of a `tree`, the first of which is
/// under `above`. A frame among another's visuals moves with that one.
fn places(cpu: &mut Cpu, order: &[(u32, Option<usize>)], above: Matrix) -> Option<Vec<Matrix>> {
    let mut places: Vec<Matrix> = Vec::with_capacity(order.len());
    for &(node, up) in order {
        let above = up.map_or(above, |i| places[i]);
        places.push(frame::transform::under(cpu, node, &above)?);
    }
    Some(places)
}

/// The color and the texture that a frame gives its visuals in place of
/// their own, as its material mode says: the frame's (2), those of the
/// frame above it (1), or none (0).
fn material(
    cpu: &mut Cpu,
    order: &[(u32, Option<usize>)],
    mut node: u32,
    mut above: Option<usize>,
) -> Option<(u32, u32)> {
    loop {
        let (mode, color, texture) =
            scene::with(cpu, node, |f| (f.material_mode, f.color, f.textures[0]));
        match (mode, above) {
            (2, _) => return Some((color, texture)),
            (1, Some(i)) => (node, above) = order[i],
            _ => return None,
        }
    }
}

/// What a render changes on the device and puts back.
struct Saved {
    transforms: [Matrix; 3],
    viewport: d3d::Viewport7,
    current: (u32, u32),
    texture: u32,
    in_scene: bool,
}

/// The render states a render leaves on the device. They agree with the
/// probe's log, where only 4, 27, 29 and 41 change, and 4 was read after a
/// group with the mapping 4 only.
const STATES: [(u32, u32); 12] = [
    (d3d::RS_TEXTUREPERSPECTIVE, 1),
    (d3d::RS_ZENABLE, 1),
    (d3d::RS_ZWRITEENABLE, 1),
    (d3d::RS_SRCBLEND, 2),
    (d3d::RS_DESTBLEND, 1),
    (d3d::RS_TEXTUREMAPBLEND, 2),
    (d3d::RS_CULLMODE, 3),
    (d3d::RS_ZFUNC, 4),
    (RS_ALPHABLEND, 1),
    (d3d::RS_FOGENABLE, 0),
    (d3d::RS_SPECULARENABLE, 0),
    (RS_COLORKEY, 1),
];
const RS_ALPHABLEND: u32 = 27;
const RS_COLORKEY: u32 = 41;

fn set_state(cpu: &mut Cpu, device: u32, state: u32, value: u32) {
    states::set(cpu, device, states::render_change(state, value));
}

fn begin(cpu: &mut Cpu, view: &View) -> Option<Saved> {
    for (state, value) in STATES {
        set_state(cpu, view.device, state, value);
    }
    let d = d3d::get(cpu, view.device)?;
    let saved = Saved {
        transforms: [d.transforms[1], d.transforms[2], d.transforms[3]],
        viewport: d.viewport,
        current: d.current,
        texture: d.textures[0],
        in_scene: d.in_scene,
    };
    let [x, y, width, height] = view.area;
    d.viewport = d3d::Viewport7 {
        x,
        y,
        width,
        height,
        min_z: 0.0,
        max_z: 1.0,
    };
    // Without a Direct3D viewport the one above counts.
    d.current = (0, 0);
    d.transforms[2] = view.view;
    d.transforms[3] = view.projection;
    d.in_scene = true;
    if saved.texture != 0 {
        ddraw::add_ref(cpu, saved.texture);
    }
    Some(saved)
}

fn end(cpu: &mut Cpu, view: &View, saved: Option<Saved>) {
    let Some(saved) = saved else {
        return;
    };
    states::set_stage_texture(cpu, view.device, 0, saved.texture);
    if saved.texture != 0 {
        ddraw::release(cpu, saved.texture);
    }
    if let Some(d) = d3d::get(cpu, view.device) {
        for (to, from) in d.transforms[1..4].iter_mut().zip(saved.transforms) {
            *to = from;
        }
        d.viewport = saved.viewport;
        d.current = saved.current;
        d.in_scene = saved.in_scene;
    }
}

/// D3DRMLIGHT_ON, in a group's quality.
const LIGHT_ON: u32 = 8;
/// The fill modes there: points, wireframe and solid.
const FILL: u32 = 0x1c0;
const SHADE: u32 = 7;

fn draw_group(cpu: &mut Cpu, view: &View, lamps: &[Lamp], shown: &Shown, group: &Group) {
    let Shown {
        place,
        color,
        surface,
        ..
    } = shown;
    let color = *color;
    let lit = group.quality & LIGHT_ON != 0;
    let base = [16, 8, 0].map(|shift| (color >> shift & 0xff) as f32);
    let origin = [place[12], place[13], place[14]];
    let vertices: Vec<Vertex> = group
        .vertices
        .iter()
        .map(|v| {
            let v = v.map(f32::from_bits);
            let at = frame::transform::moved([v[0], v[1], v[2]], place);
            let light = if lit {
                shine(lamps, at, turned([v[3], v[4], v[5]], place), origin)
            } else {
                [0.0; 3]
            };
            let mut tex = [[0.0; 4]; 8];
            tex[0] = [v[6], v[7], 0.0, 1.0];
            let [r, g, b]: [u32; 3] = std::array::from_fn(|i| channel(base[i], light[i]));
            Vertex {
                position: [at[0], at[1], at[2], 1.0],
                diffuse: Some(color & 0xff00_0000 | r << 16 | g << 8 | b),
                tex,
                ..Vertex::default()
            }
        })
        .collect();
    let order = triangles(group);
    if order.is_empty() {
        return;
    }
    states::set_stage_texture(cpu, view.device, 0, *surface);
    let filter = view.quality + 1;
    // Mode 0 draws every group solid. 1 to 3 blend one by its alpha.
    let through = view.mode & 3 != 0 && color >> 24 != 0xff;
    let fill = match group.quality & FILL {
        0 => 1,
        0x40 => 2,
        _ => 3,
    };
    let shade = if group.quality & SHADE == 0 { 1 } else { 2 };
    for (state, value) in [
        (d3d::RS_TEXTUREMAG, filter),
        (d3d::RS_TEXTUREMIN, filter),
        (d3d::RS_FILLMODE, fill),
        (d3d::RS_SHADEMODE, shade),
        (d3d::RS_WRAPU, group.mapping & 1),
        (d3d::RS_WRAPV, group.mapping >> 1 & 1),
        (d3d::RS_SRCBLEND, if through { 5 } else { 2 }),
        (d3d::RS_DESTBLEND, if through { 6 } else { 1 }),
    ] {
        set_state(cpu, view.device, state, value);
    }
    if let Some(d) = d3d::get(cpu, view.device) {
        d.transforms[1] = IDENTITY;
    }
    let format = pipeline::FVF_XYZ | pipeline::FVF_DIFFUSE | FVF_TEX1;
    let Some(layout) = pipeline::Layout::of(format) else {
        return;
    };
    let kind = pipeline::TRIANGLELIST;
    let _ = draw::draw(
        cpu,
        view.device,
        2,
        &layout,
        kind,
        &vertices,
        Some(&order),
        0,
    );
}

/// A channel of a group's color under that much light, rounded up, which
/// every lit color of the logs agrees with.
fn channel(color: f32, light: f32) -> u32 {
    (color * light - 1e-3).ceil().min(255.0) as u32
}

const FVF_TEX1: u32 = 0x100;
#[rustfmt::skip]
const IDENTITY: Matrix = [
    1., 0., 0., 0.,
    0., 1., 0., 0.,
    0., 0., 1., 0.,
    0., 0., 0., 1.,
];

/// A group's faces as triangles. Each face is a fan. Those that name a
/// vertex the group doesn't have aren't drawn.
fn triangles(group: &Group) -> Vec<u32> {
    let mut order = Vec::new();
    let mut face = |corners: &[u32]| {
        for i in 2..corners.len() {
            let triangle = [corners[0], corners[i - 1], corners[i]];
            if triangle
                .iter()
                .all(|&v| (v as usize) < group.vertices.len())
            {
                order.extend(triangle);
            }
        }
    };
    if group.per_face != 0 {
        group
            .data
            .chunks_exact(group.per_face as usize)
            .for_each(face);
        return order;
    }
    let mut rest = &group.data[..];
    while let Some((&count, data)) = rest.split_first() {
        let (corners, next) = data.split_at(data.len().min(count as usize));
        face(corners);
        rest = next;
    }
    order
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normal(v: [f32; 3]) -> [f32; 3] {
    let length = dot(v, v).sqrt();
    if length == 0.0 {
        v
    } else {
        v.map(|c| c / length)
    }
}

/// A normal of the frame in the scene. Its length counts. The log shows
/// that a frame's scale of a half doesn't.
fn turned(n: [f32; 3], place: &Matrix) -> [f32; 3] {
    let axes = [0, 4, 8].map(|i| normal([place[i], place[i + 1], place[i + 2]]));
    std::array::from_fn(|c| n[0] * axes[0][c] + n[1] * axes[1][c] + n[2] * axes[2][c])
}

/// How much of a spot light is left at an angle of this cosine from its
/// middle: all inside the umbra, nothing outside the penumbra, and
/// evenly less between them. The logs only show that a new light leaves a
/// corner at 23 degrees black, so the rest is a choice of rust-dos.
fn cone(cosine: f32, angles: [f32; 2]) -> f32 {
    let [inner, outer] = angles.map(|a| (a / 2.0).cos());
    if cosine >= inner {
        1.0
    } else if cosine <= outer {
        0.0
    } else {
        (cosine - outer) / (inner - outer)
    }
}

/// How much of each channel the lights give a vertex, 1 at most. The
/// vertex belongs to a frame at `origin`: a parallel point light doesn't
/// shine when it is there itself. That it shines the way from the light
/// to there otherwise isn't in the logs.
fn shine(lamps: &[Lamp], at: [f32; 3], normal_there: [f32; 3], origin: [f32; 3]) -> [f32; 3] {
    let mut sum = [0.0f32; 3];
    for lamp in lamps {
        let to = match lamp.kind {
            POINT | SPOT => at,
            _ => origin,
        };
        let away = std::array::from_fn(|i| lamp.position[i] - to[i]);
        let to_light = normal(away);
        let amount = match lamp.kind {
            AMBIENT => 1.0,
            POINT => dot(normal_there, to_light),
            SPOT => dot(normal_there, to_light) * cone(-dot(lamp.direction, to_light), lamp.cone),
            DIRECTIONAL => -dot(normal_there, lamp.direction),
            _ => dot(normal_there, to_light),
        };
        for (sum, color) in sum.iter_mut().zip(lamp.color) {
            *sum += color * amount.max(0.0);
        }
    }
    sum.map(|v| v.min(1.0))
}

/// The DirectDraw texture with the pixels of the texture `at`, made from
/// the program's image when it is first drawn and after Changed: its
/// interface, or 0 without one.
fn texture_surface(cpu: &mut Cpu, view: &View, at: u32) -> u32 {
    let device = view.device;
    let Some(mut texture) = scene::state(cpu, |s| s.textures.get(&at).cloned()) else {
        return 0;
    };
    let kept = *texture.surface;
    // The first draw with a quality that wants mipmaps takes up the
    // image's palette again.
    let again = view.quality >= 2 && !*texture.mipmapped;
    if again {
        texture.palette.clear();
    }
    let lost = match ddraw::this(cpu, kept) {
        Some((_, id)) => surface::lost(cpu, id),
        None => true,
    };
    if kept != 0 && !lost && !again && !*texture.stale {
        return kept;
    }
    let Some((width, height, pixels, colors)) = picture(cpu, &texture) else {
        return 0;
    };
    let old = ddraw::this(cpu, kept);
    // The program can have changed the image's size.
    let fits = !lost
        && old.is_some_and(|(_, id)| {
            let s = ddraw::state(cpu).surface(id);
            s.is_some_and(|s| (s.width, s.height) == (width, height))
        });
    let (interface, id) = match old {
        Some((_, id)) if fits => (kept, id),
        old => {
            if old.is_some() {
                ddraw::release(cpu, kept);
            }
            let Some(made) = make_surface(cpu, device, width, height) else {
                scene::state(cpu, |s| {
                    if let Some(t) = s.textures.get_mut(&at) {
                        *t.surface = 0;
                    }
                });
                return 0;
            };
            made
        }
    };
    // The color key is taken when the surface is made, as the palette is.
    if !fits
        && texture.transparent != 0
        && let Some(s) = ddraw::state(cpu).surface_mut(id)
    {
        let key = u32::from(rgb565(texture.transparent_color));
        s.keys[surface::KEY_SRC_BLT] = (key, key);
        s.key_set |= 1 << surface::KEY_SRC_BLT;
    }
    let Some(s) = ddraw::state(cpu).surface(id).cloned() else {
        return 0;
    };
    let row = 2 * width as usize;
    let bytes: Vec<u8> = pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
    for y in 0..height {
        let from = y as usize * row;
        surface::write_bytes(cpu, &s, y * s.pitch, &bytes[from..from + row]);
    }
    surface::changed(cpu, id);
    // The call runs again after a missing page and writes the rest.
    let partly = cpu.bus.guest_faulted();
    scene::state(cpu, |s| {
        if let Some(t) = s.textures.get_mut(&at) {
            *t.surface = interface;
            *t.palette = colors;
            *t.mipmapped |= again && !partly;
            *t.stale = partly;
        }
    });
    interface
}

/// Give back the surface of a texture that goes.
pub(super) fn forget(cpu: &mut Cpu, texture: &Texture) {
    if ddraw::this(cpu, *texture.surface).is_some() {
        ddraw::release(cpu, *texture.surface);
    }
}

fn make_surface(cpu: &mut Cpu, device: u32, width: u32, height: u32) -> Option<(u32, u32)> {
    let dd = d3d::get(cpu, device)?.ddraw;
    let desc = surface::Desc {
        flags: surface::DDSD_CAPS
            | surface::DDSD_HEIGHT
            | surface::DDSD_WIDTH
            | surface::DDSD_PIXELFORMAT,
        width,
        height,
        format: surface::rgb_format(16),
        caps: [surface::DDSCAPS_TEXTURE, 0, 0, 0],
        ..surface::Desc::default()
    };
    let id = *surface::make(cpu, dd, 1, 0, &desc).ok()?.first()?;
    let interface = ddraw::iface(cpu, id, ddraw::V_SURFACE1);
    if interface == 0 {
        return None;
    }
    ddraw::add_ref(cpu, interface);
    Some((interface, id))
}

fn rgb565(color: u32) -> u16 {
    let [r, g, b] = [16, 8, 0].map(|shift| color >> shift & 0xff);
    ((r >> 3) << 11 | (g >> 2) << 5 | b >> 3) as u16
}

/// The largest side of a texture on the card.
const LARGEST: u32 = 256;

type Picture = (u32, u32, Vec<u16>, Vec<u32>);

/// The program's image as 16-bit pixels, with sides that are a power of
/// two, and the palette it was read with: the texture's, if it has one.
fn picture(cpu: &mut Cpu, texture: &Texture) -> Option<Picture> {
    let at = texture.image;
    if !cpu.bus.guest_probe(at, visual::IMAGE_SIZE, false) {
        return None;
    }
    let mut word = |i: u32| cpu.bus.guest_read_32(at + 4 * i);
    let [w, h, depth, rgb, pitch, buffer] = [0, 1, 4, 5, 6, 7].map(&mut word);
    let [red, green, blue, count, palette] = [9, 10, 11, 13, 14].map(&mut word);
    let bytes = match depth {
        8 => 1,
        16 => 2,
        24 => 3,
        32 => 4,
        _ => return None,
    };
    if w == 0 || h == 0 || w > 4096 || h > 4096 || pitch < w * bytes {
        return None;
    }
    let size = pitch.checked_mul(h)?;
    if !cpu.bus.guest_probe(buffer, size as usize, false) {
        return None;
    }
    let mut colors = texture.palette.0.clone();
    if rgb == 0 && colors.is_empty() {
        let count = count.min(256);
        if !cpu.bus.guest_probe(palette, 4 * count as usize, false) {
            return None;
        }
        colors = (0..count)
            .map(|i| {
                let entry = cpu.bus.guest_read_32(palette + 4 * i);
                (entry & 0xff) << 16 | entry & 0xff00 | entry >> 16 & 0xff
            })
            .collect();
    }
    let side = |n: u32| n.next_power_of_two().min(LARGEST);
    let (width, height) = (side(w), side(h));
    let channel = |value: u32, mask: u32| {
        if mask == 0 {
            0
        } else {
            u64::from(value & mask) * 255 / u64::from(mask)
        }
    };
    let mut pixels = Vec::with_capacity((width * height) as usize);
    let mut row = vec![0; (w * bytes) as usize];
    for y in 0..height {
        cpu.bus
            .guest_read_bytes(buffer + y * h / height * pitch, &mut row);
        for x in 0..width {
            let from = (x * w / width * bytes) as usize;
            let mut value = [0; 4];
            value[..bytes as usize].copy_from_slice(&row[from..from + bytes as usize]);
            let value = u32::from_le_bytes(value);
            let color = if rgb == 0 {
                colors.get(value as usize).copied().unwrap_or(0)
            } else {
                let [r, g, b] = [red, green, blue].map(|mask| channel(value, mask) as u32);
                r << 16 | g << 8 | b
            };
            pixels.push(rgb565(color));
        }
    }
    Some((width, height, pixels, colors))
}

#[cfg(test)]
mod tests {
    use super::channel;

    /// The Voodoo3 cuts a color to 5, 6 and 5 bits. Its pixels in
    /// more-win98se.txt ("ambient changed", c408) and
    /// render-win98se.txt ("ambient half", 8204) need these at least.
    #[test]
    fn half_steps_of_a_lit_color_round_up() {
        assert_eq!(channel(255.0, 0.75), 192);
        assert_eq!(channel(255.0, 0.5), 128);
        assert_eq!(channel(127.0, 0.5), 64);
        assert_eq!(channel(255.0, 1.0), 255);
        assert_eq!(channel(255.0, 0.0), 0);
    }
}
